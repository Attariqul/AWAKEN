use crate::crypto::{self, EncryptedEnvelope, EphemeralKeyPair};
use crate::db::AppDatabase;
use crate::events::{AppEvent, EventBus};
use crate::models::{DiscoveredPeer, PairedDevice, PairingSessionInfo, SyncResultDto};
use axum::{
    extract::{
        ws::{Message, WebSocket},
        ConnectInfo, Query, State, WebSocketUpgrade,
    },
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use chrono::{DateTime, Duration, SecondsFormat, Utc};
use futures_util::{SinkExt, StreamExt};
use rand::Rng;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::{connect_async, tungstenite::Message as WsMsg};

pub const DEFAULT_SYNC_PORT: u16 = 54321;
pub const DISCOVERY_UDP_PORT: u16 = 54322;
pub const UDP_PROBE_PAYLOAD: &str = "AWAKEN_DISCOVER_V1";
pub const UDP_REPLY_PREFIX: &str = "AWAKEN_HERE_V1";

struct ActivePairing {
    pin: String,
    keypair: EphemeralKeyPair,
    expires_at: DateTime<Utc>,
    attempts_used: i64,
    is_locked: bool,
    host_ips: Vec<String>,
}

#[derive(Clone)]
pub struct SyncManager {
    pub db: AppDatabase,
    pub events: EventBus,
    inner: Arc<Mutex<SyncInner>>,
    host_active: Arc<AtomicBool>,
}

struct SyncInner {
    pairing: Option<ActivePairing>,
    used_nonces: HashMap<String, DateTime<Utc>>,
    server_shutdown: Option<oneshot::Sender<()>>,
    udp_stop: Option<Arc<AtomicBool>>,
    bound_port: Option<u16>,
    ws_server_clients: HashMap<String, mpsc::UnboundedSender<String>>,
    ws_client_tx: Option<(String, mpsc::UnboundedSender<String>)>,
}

impl SyncManager {
    pub fn new(db: AppDatabase, events: EventBus) -> Self {
        Self {
            db,
            events,
            inner: Arc::new(Mutex::new(SyncInner {
                pairing: None,
                used_nonces: HashMap::new(),
                server_shutdown: None,
                udp_stop: None,
                bound_port: None,
                ws_server_clients: HashMap::new(),
                ws_client_tx: None,
            })),
            host_active: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn is_host_active(&self) -> bool {
        self.host_active.load(Ordering::SeqCst)
    }

    pub fn connected_ws_peer_id(&self) -> Option<String> {
        self.inner
            .lock()
            .ok()
            .and_then(|g| g.ws_client_tx.as_ref().map(|(id, _)| id.clone()))
    }

    pub fn get_local_lan_ips(&self) -> Vec<String> {
        let mut entries: Vec<(u8, String)> = Vec::new();
        if let Ok(ifaces) = if_addrs::get_if_addrs() {
            for iface in ifaces {
                if iface.is_loopback() {
                    continue;
                }
                if let if_addrs::IfAddr::V4(v4) = iface.addr {
                    let ip = v4.ip.to_string();
                    if ip.starts_with("127.") || ip.starts_with("169.254.") {
                        continue;
                    }
                    let octets = v4.ip.octets();
                    let name_lower = iface.name.to_lowercase();
                    let is_virtual_name = [
                        "virtual", "vbox", "vmware", "hyper-v", "vethernet", "wsl", "npcap",
                        "docker", "tailscale", "loopback",
                    ]
                    .iter()
                    .any(|k| name_lower.contains(k));
                    let is_virtual_ip = ip.starts_with("192.168.56.")
                        || (octets[0] == 172 && (16..=31).contains(&octets[1]));
                    let rank = if is_virtual_name || is_virtual_ip { 1 } else { 0 };
                    entries.push((rank, ip));
                }
            }
        }
        entries.sort();
        let mut ips = Vec::new();
        for (_, ip) in entries {
            if !ips.contains(&ip) {
                ips.push(ip);
            }
        }
        ips
    }

    pub async fn start_host(&self, port: u16) -> Result<u16, String> {
        if self.is_host_active() {
            let bound = self
                .inner
                .lock()
                .map_err(|e| e.to_string())?
                .bound_port
                .unwrap_or(port);
            return Ok(bound);
        }

        let addr = SocketAddr::from(([0, 0, 0, 0], port));
        let listener = TcpListener::bind(addr)
            .await
            .map_err(|e| format!("Gagal membuka server sync port {port}: {e}"))?;
        let bound_port = listener.local_addr().map(|a| a.port()).unwrap_or(port);

        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let udp_stop = Arc::new(AtomicBool::new(false));

        {
            let mut guard = self.inner.lock().map_err(|e| e.to_string())?;
            guard.server_shutdown = Some(shutdown_tx);
            guard.udp_stop = Some(udp_stop.clone());
            guard.bound_port = Some(bound_port);
        }
        self.host_active.store(true, Ordering::SeqCst);

        let router = Router::new()
            .route("/api/v1/health", get(handle_health))
            .route("/api/v1/pair/challenge", get(handle_pair_challenge))
            .route(
                "/api/v1/pair",
                post(handle_pair).route_layer(axum::extract::DefaultBodyLimit::max(16 * 1024)),
            )
            .route(
                "/api/v1/sync",
                post(handle_sync)
                    .route_layer(axum::extract::DefaultBodyLimit::max(10 * 1024 * 1024)),
            )
            .route("/api/v1/ws", get(handle_ws))
            .layer(axum::middleware::from_fn(http_timeout_mw))
            .with_state(self.clone());

        let events_clone = self.events.clone();
        let active_flag = self.host_active.clone();
        tokio::spawn(async move {
            let svc = router.into_make_service_with_connect_info::<SocketAddr>();
            let _ = axum::serve(listener, svc)
                .with_graceful_shutdown(async move {
                    let _ = shutdown_rx.await;
                })
                .await;
            active_flag.store(false, Ordering::SeqCst);
            events_clone.emit(AppEvent::DataChanged);
        });

        // Start UDP broadcast responder (port 54322)
        let dev_id = self.db.local_device_id.clone();
        let dev_name = self.db.local_device_name.replace('|', " ");
        let dev_platform = self.db.local_platform.clone();
        std::thread::spawn(move || {
            if let Ok(sock) = UdpSocket::bind(("0.0.0.0", DISCOVERY_UDP_PORT)) {
                let _ = sock.set_broadcast(true);
                let _ = sock.set_read_timeout(Some(std::time::Duration::from_millis(400)));
                let reply = format!(
                    "{UDP_REPLY_PREFIX}|{dev_id}|{dev_name}|{dev_platform}|{bound_port}"
                );
                let mut buf = [0u8; 512];
                while !udp_stop.load(Ordering::SeqCst) {
                    if let Ok((len, src)) = sock.recv_from(&mut buf) {
                        let msg = String::from_utf8_lossy(&buf[..len]).trim().to_string();
                        if msg == UDP_PROBE_PAYLOAD {
                            let _ = sock.send_to(reply.as_bytes(), src);
                        }
                    }
                }
            }
        });

        Ok(bound_port)
    }

    pub fn stop_host(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            if let Some(tx) = guard.server_shutdown.take() {
                let _ = tx.send(());
            }
            if let Some(flag) = guard.udp_stop.take() {
                flag.store(true, Ordering::SeqCst);
            }
            guard.pairing = None;
            guard.bound_port = None;
            guard.ws_server_clients.clear();
        }
        self.host_active.store(false, Ordering::SeqCst);
    }

    pub async fn open_pairing_window(&self) -> Result<PairingSessionInfo, String> {
        if !self.is_host_active() {
            self.start_host(DEFAULT_SYNC_PORT).await?;
        }
        let ips = self.get_local_lan_ips();
        let pin: String = (0..6)
            .map(|_| rand::thread_rng().gen_range(0..10).to_string())
            .collect();
        let keypair = crypto::generate_ephemeral_keypair();
        let expires_at = Utc::now() + Duration::seconds(60);

        let port = {
            let mut guard = self.inner.lock().map_err(|e| e.to_string())?;
            let port = guard.bound_port.unwrap_or(DEFAULT_SYNC_PORT);
            guard.pairing = Some(ActivePairing {
                pin: pin.clone(),
                keypair,
                expires_at,
                attempts_used: 0,
                is_locked: false,
                host_ips: ips.clone(),
            });
            port
        };

        self.build_pairing_dto(&pin, expires_at, 0, false, port, &ips)
    }

    pub fn get_pairing_session(&self) -> Option<PairingSessionInfo> {
        let guard = self.inner.lock().ok()?;
        let p = guard.pairing.as_ref()?;
        if Utc::now() > p.expires_at || p.is_locked {
            return None;
        }
        let port = guard.bound_port.unwrap_or(DEFAULT_SYNC_PORT);
        self.build_pairing_dto(&p.pin, p.expires_at, p.attempts_used, p.is_locked, port, &p.host_ips)
            .ok()
    }

    fn build_pairing_dto(
        &self,
        pin: &str,
        expires_at: DateTime<Utc>,
        attempts_used: i64,
        is_locked: bool,
        port: u16,
        host_ips: &[String],
    ) -> Result<PairingSessionInfo, String> {
        let primary_ip = host_ips.first().map(String::as_str).unwrap_or("127.0.0.1");
        let qr = serde_json::json!({
            "v": 1,
            "ip": primary_ip,
            "port": port,
            "pin": pin,
            "device_id": self.db.local_device_id,
            "device_name": self.db.local_device_name,
        })
        .to_string();
        let rem = (expires_at - Utc::now()).num_seconds().max(0);
        Ok(PairingSessionInfo {
            pin: pin.to_string(),
            expires_at: expires_at.to_rfc3339_opts(SecondsFormat::Millis, true),
            remaining_seconds: rem,
            attempts_used,
            max_attempts: 3,
            is_locked,
            host_device_id: self.db.local_device_id.clone(),
            host_device_name: self.db.local_device_name.clone(),
            host_platform: self.db.local_platform.clone(),
            port,
            host_ips: host_ips.to_vec(),
            qr_payload: qr,
        })
    }

    pub async fn discover_peers(&self) -> Vec<DiscoveredPeer> {
        let local_id = self.db.local_device_id.clone();
        tokio::task::spawn_blocking(move || {
            let mut peers = Vec::new();
            if let Ok(sock) = UdpSocket::bind(("0.0.0.0", 0)) {
                let _ = sock.set_broadcast(true);
                let _ = sock.set_read_timeout(Some(std::time::Duration::from_millis(1200)));
                let _ = sock.send_to(UDP_PROBE_PAYLOAD.as_bytes(), ("255.255.255.255", DISCOVERY_UDP_PORT));

                let mut buf = [0u8; 512];
                let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1400);
                while std::time::Instant::now() < deadline {
                    match sock.recv_from(&mut buf) {
                        Ok((len, src)) => {
                            let msg = String::from_utf8_lossy(&buf[..len]);
                            let parts: Vec<&str> = msg.trim().split('|').collect();
                            if parts.len() >= 5 && parts[0] == UDP_REPLY_PREFIX {
                                let dev_id = parts[1].to_string();
                                if dev_id == local_id {
                                    continue;
                                }
                                let port = parts[4].parse::<u16>().unwrap_or(DEFAULT_SYNC_PORT);
                                if !peers.iter().any(|p: &DiscoveredPeer| p.device_id == dev_id) {
                                    peers.push(DiscoveredPeer {
                                        device_id: dev_id,
                                        device_name: parts[2].to_string(),
                                        platform: parts[3].to_string(),
                                        ip: src.ip().to_string(),
                                        port,
                                    });
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
            peers
        })
        .await
        .unwrap_or_default()
    }

    pub async fn pair_with_host(&self, host: &str, port: u16, pin: &str) -> Result<PairedDevice, String> {
        let base = format!("http://{host}:{port}");
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(6))
            .build()
            .map_err(|e| e.to_string())?;

        let ch_res = client
            .get(format!("{base}/api/v1/pair/challenge"))
            .send()
            .await
            .map_err(|e| format!("Gagal terhubung ke host: {e}"))?;
        if !ch_res.status().is_success() {
            let txt = ch_res.text().await.unwrap_or_default();
            return Err(format!("Challenge pairing ditolak: {txt}"));
        }
        let ch: Value = ch_res.json().await.map_err(|e| e.to_string())?;
        let host_pub_b64 = ch["host_public_key_b64"]
            .as_str()
            .ok_or_else(|| "Kunci publik host tidak ditemukan.".to_string())?;
        let host_pub = STANDARD
            .decode(host_pub_b64)
            .map_err(|_| "Kunci publik host tidak valid.".to_string())?;

        let own_kp = crypto::generate_ephemeral_keypair();
        let shared = crypto::derive_pairing_shared_secret(&own_kp.secret, &host_pub, pin)?;
        let proof = crypto::compute_pair_proof(&shared, &self.db.local_device_id, pin);

        let pair_req = serde_json::json!({
            "device_id": self.db.local_device_id,
            "device_name": self.db.local_device_name,
            "platform": self.db.local_platform,
            "client_public_key_b64": STANDARD.encode(own_kp.public_bytes),
            "proof_b64": proof,
        });

        let pair_res = client
            .post(format!("{base}/api/v1/pair"))
            .json(&pair_req)
            .send()
            .await
            .map_err(|e| format!("Gagal mengirim pairing: {e}"))?;
        if !pair_res.status().is_success() {
            let txt = pair_res.text().await.unwrap_or_default();
            return Err(format!("Pairing gagal: {txt}"));
        }
        let body: Value = pair_res.json().await.map_err(|e| e.to_string())?;
        let peer_id = body["device_id"].as_str().ok_or("device_id host hilang")?.to_string();
        let raw_peer_name = body["device_name"].as_str().unwrap_or("");
        let peer_platform = body["platform"].as_str().unwrap_or("android").to_string();
        let peer_name = normalize_peer_name(raw_peer_name, &peer_platform);
        let host_proof = body["host_proof_b64"].as_str().unwrap_or("");
        if !crypto::verify_pair_proof(&shared, &peer_id, pin, host_proof) {
            return Err("Verifikasi proof host gagal (kemungkinan MITM/PIN salah).".into());
        }

        crypto::save_peer_secret(&self.db.secrets_fallback_path(), &peer_id, &shared)?;
        let peer = PairedDevice {
            device_id: peer_id,
            device_name: peer_name,
            platform: peer_platform,
            last_ip: Some(host.to_string()),
            last_port: port as i64,
            last_sync_at: None,
            paired_at: AppDatabase::now_utc_iso(),
        };
        self.db.upsert_paired_device(&peer)?;
        Ok(peer)
    }

    pub async fn sync_with_peer(&self, peer_id: &str) -> Result<SyncResultDto, String> {
        let peers = self.db.get_paired_devices()?;
        let peer = peers
            .into_iter()
            .find(|p| p.device_id == peer_id)
            .ok_or_else(|| "Perangkat tidak ditemukan.".to_string())?;
        let host = peer
            .last_ip
            .as_deref()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Alamat IP perangkat tidak tersedia.".to_string())?;
        let secret = crypto::read_peer_secret(&self.db.secrets_fallback_path(), &peer.device_id)
            .ok_or_else(|| "Kunci rahasia perangkat tidak ditemukan; lakukan pairing ulang.".to_string())?;

        let sync_since = apply_watermark_overlap(peer.last_sync_at.as_deref(), 35);
        let local_delta = self.db.get_local_delta(sync_since.as_deref())?;
        let pushed_count = count_rows(&local_delta);

        let payload = serde_json::json!({
            "since_utc": peer.last_sync_at,
            "client_time_utc": AppDatabase::now_utc_iso(),
            "tables": local_delta,
        })
        .to_string();

        let now_sec = Utc::now().timestamp();
        let envelope = crypto::encrypt_and_sign(&secret, "POST", "/api/v1/sync", &payload, now_sec)?;

        let client = crate::ai_tokens::shared_http_client()?;

        let res = client
            .post(format!("http://{host}:{}/api/v1/sync", peer.last_port))
            .header("X-Awaken-Device-Id", &self.db.local_device_id)
            .json(&envelope)
            .send()
            .await
            .map_err(|e| format!("Gagal menghubungi {}: {e}", peer.device_name))?;

        if !res.status().is_success() {
            let status = res.status();
            let err_txt = res.text().await.unwrap_or_default();
            let _ = self.db.add_sync_log(&peer.device_id, pushed_count, 0, "error", &err_txt);
            return Err(format!("HTTP {status}: {err_txt}"));
        }

        let resp_env: EncryptedEnvelope = res.json().await.map_err(|e| e.to_string())?;
        let clear = crypto::verify_and_decrypt(&secret, "POST", "/api/v1/sync", &resp_env)?;
        let resp_val: Value = serde_json::from_str(&clear).map_err(|e| e.to_string())?;
        let tables_val = resp_val
            .get("tables")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();

        let incoming = normalize_tables(&tables_val);
        let pulled_count = count_rows(&incoming);
        let (inserted, updated, skipped) = self.db.merge_tables(&incoming)?;

        let watermark = resp_val["server_watermark_utc"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(AppDatabase::now_utc_iso);
        self.db.update_peer_last_sync(&peer.device_id, &watermark, Some(host), Some(peer.last_port))?;

        let detail = format!("Sync: +{inserted} / ~{updated} / ={skipped}");
        self.db.add_sync_log(&peer.device_id, pushed_count, pulled_count, "success", &detail)?;
        self.events.emit(AppEvent::DataChanged);

        Ok(SyncResultDto {
            pushed_count,
            pulled_count,
            merged_inserted: inserted,
            merged_updated: updated,
            detail,
        })
    }

    pub async fn connect_ws(&self, peer_id: &str) -> Result<(), String> {
        let peers = self.db.get_paired_devices()?;
        let peer = peers
            .into_iter()
            .find(|p| p.device_id == peer_id)
            .ok_or_else(|| "Perangkat tidak ditemukan.".to_string())?;
        let host = peer.last_ip.ok_or("IP peer tidak tersedia")?;
        let secret = crypto::read_peer_secret(&self.db.secrets_fallback_path(), &peer.device_id)
            .ok_or("Secret perangkat tidak ditemukan")?;

        let ts = Utc::now().timestamp();
        let nonce = crypto::generate_nonce(16);
        let token = crypto::compute_ws_token(&secret, &self.db.local_device_id, ts, &nonce);
        let url = format!(
            "ws://{host}:{}/api/v1/ws?device_id={}&ts={ts}&nonce={nonce}&token={token}",
            peer.last_port, self.db.local_device_id
        );

        let (ws_stream, _) = connect_async(&url)
            .await
            .map_err(|e| format!("Gagal terhubung WebSocket: {e}"))?;
        let (mut write, mut read) = ws_stream.split();
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();

        {
            let mut guard = self.inner.lock().map_err(|e| e.to_string())?;
            guard.ws_client_tx = Some((peer.device_id.clone(), tx));
        }

        let mgr = self.clone();
        let pid = peer.device_id.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    msg = rx.recv() => {
                        let Some(out_msg) = msg else {
                            let _ = write.send(WsMsg::Close(None)).await;
                            break;
                        };
                        if write.send(WsMsg::Text(out_msg.into())).await.is_err() {
                            break;
                        }
                    }
                    in_res = read.next() => {
                        match in_res {
                            Some(Ok(WsMsg::Text(txt))) => {
                                mgr.handle_incoming_ws_payload(&pid, secret, &txt);
                            }
                            Some(Ok(WsMsg::Close(_))) | None => break,
                            Some(Err(_)) => break,
                            _ => {}
                        }
                    }
                }
            }
            if let Ok(mut g) = mgr.inner.lock() {
                if g.ws_client_tx.as_ref().map(|(id, _)| id == &pid).unwrap_or(false) {
                    g.ws_client_tx = None;
                }
            }
            mgr.events.emit(AppEvent::DataChanged);
        });
        Ok(())
    }

    pub fn disconnect_ws(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.ws_client_tx = None;
        }
    }

    pub fn disconnect_peer_ws(&self, peer_id: &str) {
        if let Ok(mut g) = self.inner.lock() {
            g.ws_server_clients.remove(peer_id);
            if g.ws_client_tx.as_ref().map(|(id, _)| id == peer_id).unwrap_or(false) {
                g.ws_client_tx = None;
            }
        }
    }

    pub fn broadcast_alarm_dismissed(&self, alarm_id: &str, dismissed_at_utc: &str) {
        let payload = serde_json::json!({
            "type": "alarm_dismissed",
            "alarm_id": alarm_id,
            "dismissed_at_utc": dismissed_at_utc,
        })
        .to_string();
        self.send_ws_event_to_all(&payload, None);
    }

    pub fn broadcast_data_updated(&self, exclude_peer_id: Option<&str>) {
        let payload = serde_json::json!({ "type": "data_updated" }).to_string();
        self.send_ws_event_to_all(&payload, exclude_peer_id);
    }

    fn send_ws_event_to_all(&self, plaintext: &str, exclude_peer_id: Option<&str>) {
        let now_sec = Utc::now().timestamp();
        let targets: Vec<(String, mpsc::UnboundedSender<String>)> = {
            let Ok(g) = self.inner.lock() else { return; };
            let mut list: Vec<_> = g
                .ws_server_clients
                .iter()
                .filter(|(k, _)| exclude_peer_id != Some(k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            if let Some((cid, ctx)) = &g.ws_client_tx {
                if exclude_peer_id != Some(cid.as_str()) {
                    list.push((cid.clone(), ctx.clone()));
                }
            }
            list
        };
        for (peer_id, tx) in targets {
            if let Some(secret) = crypto::read_peer_secret(&self.db.secrets_fallback_path(), &peer_id) {
                if let Ok(env) = crypto::encrypt_and_sign(&secret, "WS", "/api/v1/ws", plaintext, now_sec) {
                    if let Ok(raw) = serde_json::to_string(&env) {
                        let _ = tx.send(raw);
                    }
                }
            }
        }
    }

    fn handle_incoming_ws_payload(&self, peer_id: &str, secret: [u8; 32], raw: &str) {
        let Ok(env) = serde_json::from_str::<EncryptedEnvelope>(raw) else { return; };
        let Ok(clear) = crypto::verify_and_decrypt(&secret, "WS", "/api/v1/ws", &env) else { return; };
        let now_sec = Utc::now().timestamp();
        if (now_sec - env.ts).abs() > 60 {
            return;
        }
        if !self.mark_nonce_if_fresh(&format!("wsmsg:{peer_id}:{}", env.nonce)) {
            return;
        }
        let Ok(val) = serde_json::from_str::<Value>(&clear) else { return; };
        let kind = val["type"].as_str().unwrap_or("");
        if kind == "alarm_dismissed" {
            if let Some(alarm_id) = val["alarm_id"].as_str() {
                let dismissed_at = val["dismissed_at_utc"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(AppDatabase::now_utc_iso);
                let _ = self.db.mark_alarm_dismissed(alarm_id, &dismissed_at);
                self.events.emit(AppEvent::RemoteAlarmDismissed(alarm_id.to_string()));
                self.events.emit(AppEvent::DataChanged);
            }
        } else if kind == "data_updated" {
            self.events.emit(AppEvent::RemoteDataUpdated);
        }
    }

    fn mark_nonce_if_fresh(&self, key: &str) -> bool {
        let Ok(mut g) = self.inner.lock() else { return false; };
        let now = Utc::now();
        g.used_nonces.retain(|_, exp| *exp > now);
        if g.used_nonces.contains_key(key) {
            return false;
        }
        if g.used_nonces.len() >= 4096 {
            if let Some(oldest_key) = g
                .used_nonces
                .iter()
                .min_by_key(|(_, exp)| **exp)
                .map(|(k, _)| k.clone())
            {
                g.used_nonces.remove(&oldest_key);
            }
        }
        g.used_nonces.insert(key.to_string(), now + Duration::seconds(120));
        true
    }

    #[cfg(test)]
    pub(crate) fn test_insert_ws_client(&self, peer_id: &str, tx: mpsc::UnboundedSender<String>) {
        if let Ok(mut g) = self.inner.lock() {
            g.ws_server_clients.insert(peer_id.to_string(), tx);
        }
    }

    #[cfg(test)]
    pub(crate) fn test_ws_client_count(&self) -> usize {
        self.inner.lock().map(|g| g.ws_server_clients.len()).unwrap_or(0)
    }

    #[cfg(test)]
    pub(crate) fn test_mark_nonce_if_fresh(&self, key: &str) -> bool {
        self.mark_nonce_if_fresh(key)
    }
}

// -------------------------------------------------------------------------
// Axum HTTP & WebSocket Handlers (compatible with Flutter Android LanSyncClient)
// -------------------------------------------------------------------------

pub(crate) fn apply_watermark_overlap(since_utc: Option<&str>, overlap_secs: i64) -> Option<String> {
    let raw = since_utc.map(str::trim).filter(|s| !s.is_empty())?;
    let dt = chrono::DateTime::parse_from_rfc3339(raw).ok()?.with_timezone(&Utc);
    Some(
        (dt - Duration::seconds(overlap_secs))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    )
}

async fn http_timeout_mw(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    if req.uri().path() == "/api/v1/ws" {
        return next.run(req).await;
    }
    match tokio::time::timeout(std::time::Duration::from_secs(15), next.run(req)).await {
        Ok(resp) => resp,
        Err(_) => StatusCode::REQUEST_TIMEOUT.into_response(),
    }
}

async fn handle_health(State(mgr): State<SyncManager>) -> impl IntoResponse {
    let pairing_open = mgr
        .inner
        .lock()
        .ok()
        .and_then(|g| g.pairing.as_ref().map(|p| !p.is_locked && Utc::now() <= p.expires_at))
        .unwrap_or(false);

    Json(serde_json::json!({
        "device_id": mgr.db.local_device_id,
        "device_name": mgr.db.local_device_name,
        "platform": mgr.db.local_platform,
        "protocol_version": 1,
        "server_time_utc": AppDatabase::now_utc_iso(),
        "pairing_open": pairing_open,
    }))
}

async fn handle_pair_challenge(State(mgr): State<SyncManager>) -> impl IntoResponse {
    let guard = mgr.inner.lock().unwrap();
    let Some(session) = guard.pairing.as_ref() else {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({"error": "Jendela pairing tidak aktif."})),
        );
    };
    if session.is_locked {
        return (
            StatusCode::LOCKED,
            Json(serde_json::json!({"error": "Pairing terkunci karena 3x percobaan PIN gagal.", "locked": true})),
        );
    }
    if Utc::now() > session.expires_at {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({"error": "Jendela pairing telah kedaluwarsa."})),
        );
    }
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "device_id": mgr.db.local_device_id,
            "device_name": mgr.db.local_device_name,
            "platform": mgr.db.local_platform,
            "protocol_version": 1,
            "host_public_key_b64": STANDARD.encode(session.keypair.public_bytes),
            "expires_at_utc": session.expires_at.to_rfc3339_opts(SecondsFormat::Millis, true),
        })),
    )
}

#[derive(Deserialize)]
struct PairRequest {
    device_id: String,
    device_name: String,
    platform: String,
    client_public_key_b64: String,
    proof_b64: String,
}

async fn handle_pair(
    State(mgr): State<SyncManager>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(body): Json<PairRequest>,
) -> impl IntoResponse {
    let client_pub = match STANDARD.decode(&body.client_public_key_b64) {
        Ok(b) => b,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"error": "Public key base64 tidak valid."})),
            )
        }
    };

    let (shared, pin, locked, attempts) = {
        let mut guard = mgr.inner.lock().unwrap();
        let Some(session) = guard.pairing.as_mut() else {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({"error": "Jendela pairing tidak aktif."})),
            );
        };
        if session.is_locked {
            return (
                StatusCode::LOCKED,
                Json(serde_json::json!({"error": "Pairing terkunci.", "locked": true})),
            );
        }
        if Utc::now() > session.expires_at {
            guard.pairing = None;
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({"error": "Jendela pairing kedaluwarsa."})),
            );
        }

        let Ok(secret) = crypto::derive_pairing_shared_secret(&session.keypair.secret, &client_pub, &session.pin) else {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"error": "Kunci X25519 tidak valid."})),
            );
        };

        if !crypto::verify_pair_proof(&secret, &body.device_id, &session.pin, &body.proof_b64) {
            session.attempts_used += 1;
            if session.attempts_used >= 3 {
                session.is_locked = true;
            }
            let _ = mgr.db.add_sync_log(
                &body.device_id,
                0,
                0,
                "rejected",
                &format!("Pairing PIN/proof gagal ({}/3)", session.attempts_used),
            );
            let status = if session.is_locked {
                StatusCode::LOCKED
            } else {
                StatusCode::UNAUTHORIZED
            };
            return (
                status,
                Json(serde_json::json!({
                    "error": "PIN pairing tidak cocok.",
                    "attempts_used": session.attempts_used,
                    "locked": session.is_locked
                })),
            );
        }

        let pin_copy = session.pin.clone();
        let used = session.attempts_used;
        let is_locked = session.is_locked;
        guard.pairing = None;
        (secret, pin_copy, is_locked, used)
    };
    let _ = (locked, attempts);

    let host_proof = crypto::compute_pair_proof(&shared, &mgr.db.local_device_id, &pin);
    let paired_at = AppDatabase::now_utc_iso();
    if let Err(e) = crypto::save_peer_secret(&mgr.db.secrets_fallback_path(), &body.device_id, &shared) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": e})),
        );
    }
    let normalized_name = normalize_peer_name(&body.device_name, &body.platform);
    let _ = mgr.db.upsert_paired_device(&PairedDevice {
        device_id: body.device_id,
        device_name: normalized_name,
        platform: body.platform,
        last_ip: Some(addr.ip().to_string()),
        last_port: DEFAULT_SYNC_PORT as i64,
        last_sync_at: None,
        paired_at: paired_at.clone(),
    });
    mgr.events.emit(AppEvent::DataChanged);

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "device_id": mgr.db.local_device_id,
            "device_name": mgr.db.local_device_name,
            "platform": mgr.db.local_platform,
            "host_proof_b64": host_proof,
            "paired_at_utc": paired_at,
        })),
    )
}

fn normalize_peer_name(name: &str, platform: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("localhost") {
        if platform.eq_ignore_ascii_case("android") {
            "AWAKEN Android".to_string()
        } else {
            "AWAKEN Peer".to_string()
        }
    } else {
        trimmed.to_string()
    }
}

async fn handle_sync(
    State(mgr): State<SyncManager>,
    headers: HeaderMap,
    Json(envelope): Json<EncryptedEnvelope>,
) -> impl IntoResponse {
    let peer_id = headers
        .get("x-awaken-device-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    if peer_id.is_empty() {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({"error": "Header X-Awaken-Device-Id wajib diisi."})),
        );
    }

    let Some(secret) = crypto::read_peer_secret(&mgr.db.secrets_fallback_path(), &peer_id) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({"error": "Perangkat belum terpasang."})),
        );
    };

    let plaintext = match crypto::verify_and_decrypt(&secret, "POST", "/api/v1/sync", &envelope) {
        Ok(p) => p,
        Err(e) => {
            let _ = mgr.db.add_sync_log(&peer_id, 0, 0, "rejected", &e);
            return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({"error": e})));
        }
    };

    let now_sec = Utc::now().timestamp();
    let skew = (now_sec - envelope.ts).abs();
    if skew > 60 {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({"error": "replay_window_exceeded"})),
        );
    }
    if skew > 30 {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({"error": "clock_skew", "skew_seconds": skew})),
        );
    }

    if !mgr.mark_nonce_if_fresh(&format!("{peer_id}:{}", envelope.nonce)) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({"error": "replay_detected"})),
        );
    }

    let payload: Value = serde_json::from_str(&plaintext).unwrap_or(Value::Null);
    let since_utc = apply_watermark_overlap(payload["since_utc"].as_str(), 35);
    let incoming_obj = payload["tables"].as_object().cloned().unwrap_or_default();
    let incoming = normalize_tables(&incoming_obj);
    let incoming_count = count_rows(&incoming);

    // Stamp watermark BEFORE get_local_delta so concurrent host writes aren't missed on next pull.
    let watermark = AppDatabase::now_utc_iso();
    let server_delta = match mgr.db.get_local_delta(since_utc.as_deref()) {
        Ok(d) => d,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": e})),
            )
        }
    };
    let server_delta_count = count_rows(&server_delta);

    let (inserted, updated, skipped) = match mgr.db.merge_tables(&incoming) {
        Ok(s) => s,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": e})),
            )
        }
    };

    let _ = mgr.db.update_peer_last_sync(&peer_id, &watermark, None, None);
    let _ = mgr.db.add_sync_log(
        &peer_id,
        server_delta_count,
        incoming_count,
        "success",
        &format!("Host merge: +{inserted} / ~{updated} / ={skipped}"),
    );
    if inserted + updated > 0 {
        mgr.events.emit(AppEvent::DataChanged);
        mgr.broadcast_data_updated(Some(&peer_id));
    }

    let resp_payload = serde_json::json!({
        "server_watermark_utc": watermark,
        "merge_summary": {
            "inserted": inserted,
            "updated": updated,
            "skipped": skipped,
        },
        "tables": server_delta,
    })
    .to_string();

    match crypto::encrypt_and_sign(&secret, "POST", "/api/v1/sync", &resp_payload, Utc::now().timestamp()) {
        Ok(env) => (StatusCode::OK, Json(serde_json::to_value(env).unwrap())),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": e})),
        ),
    }
}

#[derive(Deserialize)]
struct WsQuery {
    device_id: String,
    ts: i64,
    nonce: String,
    token: String,
}

async fn handle_ws(
    State(mgr): State<SyncManager>,
    Query(q): Query<WsQuery>,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    let Some(secret) = crypto::read_peer_secret(&mgr.db.secrets_fallback_path(), &q.device_id) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if (Utc::now().timestamp() - q.ts).abs() > 60 {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !crypto::verify_ws_token(&secret, &q.device_id, q.ts, &q.nonce, &q.token) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !mgr.mark_nonce_if_fresh(&format!("ws:{}:{}", q.device_id, q.nonce)) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let peer_id = q.device_id;
    ws.on_upgrade(move |socket| run_server_ws(mgr, peer_id, secret, socket))
        .into_response()
}

async fn run_server_ws(mgr: SyncManager, peer_id: String, secret: [u8; 32], socket: WebSocket) {
    let (mut sender, mut receiver) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let tx_id = tx.clone();
    if let Ok(mut g) = mgr.inner.lock() {
        g.ws_server_clients.insert(peer_id.clone(), tx);
    }

    loop {
        tokio::select! {
            msg = rx.recv() => {
                let Some(msg) = msg else {
                    let _ = sender.send(Message::Close(None)).await;
                    break;
                };
                if sender.send(Message::Text(msg)).await.is_err() {
                    break;
                }
            }
            in_res = receiver.next() => {
                match in_res {
                    Some(Ok(Message::Text(txt))) => {
                        mgr.handle_incoming_ws_payload(&peer_id, secret, &txt);
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }

    if let Ok(mut g) = mgr.inner.lock() {
        if g.ws_server_clients
            .get(&peer_id)
            .is_some_and(|existing| existing.same_channel(&tx_id))
        {
            g.ws_server_clients.remove(&peer_id);
        }
    }
}

fn normalize_tables(obj: &Map<String, Value>) -> HashMap<String, Vec<Map<String, Value>>> {
    let mut map = HashMap::new();
    for (table, val) in obj {
        if let Some(arr) = val.as_array() {
            let rows = arr.iter().filter_map(|v| v.as_object().cloned()).collect();
            map.insert(table.clone(), rows);
        }
    }
    map
}

fn count_rows(map: &HashMap<String, Vec<Map<String, Value>>>) -> i64 {
    map.values().map(|v| v.len() as i64).sum()
}
