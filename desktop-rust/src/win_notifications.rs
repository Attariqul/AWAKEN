use crate::alarm::{self, AlarmEngine};
use crate::db::AppDatabase;
use crate::events::{AppEvent, EventBus};
use crate::models::{NotchToastPayload, NotificationAccessInfo, NotificationAppRule};
use crate::win32_notch;
use chrono::Local;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};
use std::time::Duration;

const NOTIF_SETTINGS_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotificationRouteOutcome {
    pub add_to_notch_inbox: bool,
    pub trigger_auto_peek: bool,
    pub remove_from_action_center: bool,
}

/// Evaluasi murni aturan routing per-aplikasi sesuai PRD Bagian 4.1 & 4.2:
/// - `show_in_notch == false` -> diabaikan penuh dari Dynamic Notch.
/// - `show_in_notch == true` -> masuk ke tab Notifikasi; `auto_peek` ditahan bila
///   aplikasi/game Fullscreen aktif atau sedang dalam Jam Hening (Quiet Hours).
pub fn evaluate_notification_routing(
    rule: &NotificationAppRule,
    is_fullscreen_or_busy: bool,
    is_quiet_hours: bool,
) -> NotificationRouteOutcome {
    if !rule.show_in_notch {
        return NotificationRouteOutcome {
            add_to_notch_inbox: false,
            trigger_auto_peek: false,
            remove_from_action_center: false,
        };
    }
    NotificationRouteOutcome {
        add_to_notch_inbox: true,
        trigger_auto_peek: rule.auto_peek && !is_fullscreen_or_busy && !is_quiet_hours,
        remove_from_action_center: rule.clear_from_action_center,
    }
}

/// Mengecek apakah suatu AUMID merupakan identitas AWAKEN sendiri atau entri internal kosong
/// yang tidak relevan ditampilkan di daftar aplikasi pengguna.
pub fn should_ignore_aumid(aumid: &str) -> bool {
    let trimmed = aumid.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.contains("nerium.awaken")
        || lower == "com.nerium.awaken.desktop"
        || lower.starts_with("awaken-desktop")
}

/// Mengubah AUMID mentah (UWP/MSIX PackageFamilyName!App, path Win32, atau Squirrel ID)
/// menjadi nama aplikasi yang bersih dan mudah dibaca pengguna.
pub fn friendly_name_from_aumid(aumid: &str) -> String {
    let trimmed = aumid.trim();
    if trimmed.is_empty() {
        return "Aplikasi Windows".to_string();
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("whatsapp") {
        return "WhatsApp".to_string();
    }
    if lower == "chrome" || lower.contains("google.chrome") || lower.ends_with("\\chrome.exe") {
        return "Google Chrome".to_string();
    }
    if lower == "msedge"
        || lower.contains("microsoft.microsoftedge")
        || lower.ends_with("\\msedge.exe")
    {
        return "Microsoft Edge".to_string();
    }
    if lower.contains("discord") {
        return "Discord".to_string();
    }
    if lower.contains("telegram") {
        return "Telegram Desktop".to_string();
    }
    if lower.contains("spotify") {
        return "Spotify".to_string();
    }
    if lower.contains("msteams") || lower.contains("microsoft.teams") {
        return "Microsoft Teams".to_string();
    }
    if lower.contains("slack") {
        return "Slack".to_string();
    }
    if lower.contains("firefox") || lower.starts_with("308046b0af4a39cb") {
        return "Mozilla Firefox".to_string();
    }
    if lower.contains("vscode") || lower.contains("visualstudiocode") {
        return "Visual Studio Code".to_string();
    }
    if lower == "microsoft.windows.explorer" {
        return "File Explorer".to_string();
    }
    if lower.contains("microsoft.screensketch") {
        return "Snipping Tool".to_string();
    }
    if lower.contains("microsoft.windowsstore") {
        return "Microsoft Store".to_string();
    }
    if lower.contains("windowsterminal") {
        return "Windows Terminal".to_string();
    }
    if lower.starts_with("windows.systemtoast.") {
        let tail = trimmed.strip_prefix("Windows.SystemToast.").unwrap_or(trimmed);
        return format!("Sistem Windows · {}", split_camel_case(tail));
    }

    // Path executable Win32 (mis. C:\Program Files\App\App.exe atau {GUID}\...\App.exe)
    if trimmed.contains('\\') || trimmed.contains('/') {
        let file = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed);
        let stem = file
            .strip_suffix(".exe")
            .or_else(|| file.strip_suffix(".EXE"))
            .unwrap_or(file);
        if !stem.is_empty() {
            return split_camel_case(stem);
        }
    }

    // Format MSIX/UWP: Publisher.AppName_8wekyb3d8bbwe!App
    let without_bang = trimmed.split('!').next().unwrap_or(trimmed);
    let without_hash = if let Some((left, right)) = without_bang.rsplit_once('_') {
        if right.len() >= 10 && right.chars().all(|c| c.is_ascii_alphanumeric()) {
            left
        } else {
            without_bang
        }
    } else {
        without_bang
    };

    // com.squirrel.App.App atau Microsoft.AppName -> ambil segmen bermakna terakhir
    let segment = without_hash
        .rsplit('.')
        .find(|s| {
            let l = s.to_ascii_lowercase();
            !s.is_empty() && l != "app" && l != "desktop" && l != "exe"
        })
        .or_else(|| without_hash.rsplit('.').next())
        .unwrap_or(without_hash);

    let pretty = split_camel_case(segment);
    if pretty.is_empty() {
        trimmed.to_string()
    } else {
        pretty
    }
}

fn split_camel_case(input: &str) -> String {
    let cleaned = input.replace(['_', '-'], " ");
    let mut out = String::with_capacity(cleaned.len() + 4);
    let chars: Vec<char> = cleaned.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if i > 0 && ch.is_ascii_uppercase() {
            let prev = chars[i - 1];
            let next_is_lower = chars.get(i + 1).map(|c| c.is_ascii_lowercase()).unwrap_or(false);
            if prev.is_ascii_lowercase() || (prev.is_ascii_uppercase() && next_is_lower) {
                if !out.ends_with(' ') {
                    out.push(' ');
                }
            }
        }
        out.push(ch);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(windows)]
struct RoGuard(bool);

#[cfg(windows)]
impl RoGuard {
    fn init_mta() -> Self {
        use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
        let hr = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        // Call RoUninitialize only if S_OK or S_FALSE (never on RPC_E_CHANGED_MODE).
        Self(hr.is_ok())
    }
}

#[cfg(windows)]
impl Drop for RoGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { windows::Win32::System::WinRT::RoUninitialize() };
        }
    }
}

#[derive(Clone)]
pub struct WinNotificationRouter {
    db: AppDatabase,
    alarm: AlarmEngine,
    listener_active: Arc<AtomicBool>,
    latest_access: Arc<Mutex<NotificationAccessInfo>>,
    wake_tx: Arc<Mutex<Option<mpsc::Sender<()>>>>,
    discord_jockie_enabled: Arc<AtomicBool>,
}

impl WinNotificationRouter {
    pub fn new(db: AppDatabase, alarm: AlarmEngine) -> Self {
        // Avoid WinRT RoInitialize/probe on the main UI thread; worker thread populates cache.
        Self {
            db,
            alarm,
            listener_active: Arc::new(AtomicBool::new(false)),
            latest_access: Arc::new(Mutex::new(NotificationAccessInfo::default())),
            wake_tx: Arc::new(Mutex::new(None)),
            discord_jockie_enabled: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn with_discord_jockie_flag(mut self, flag: Arc<AtomicBool>) -> Self {
        self.discord_jockie_enabled = flag;
        self
    }

    pub fn start(&self, events: EventBus, stop_flag: Arc<AtomicBool>) {
        // Pindai awal daftar aplikasi dari Registry pada startup
        let _ = self.scan_and_sync_registry_apps();

        let (tx, rx) = mpsc::channel::<()>();
        if let Ok(mut g) = self.wake_tx.lock() {
            *g = Some(tx.clone());
        }

        let router = self.clone();
        std::thread::spawn(move || {
            router.run_listener_loop(events, stop_flag, tx, rx);
        });
    }

    pub fn notify_wake(&self) {
        if let Ok(g) = self.wake_tx.lock() {
            if let Some(ref tx) = *g {
                let _ = tx.send(());
            }
        }
    }

    pub fn access_info(&self) -> NotificationAccessInfo {
        self.latest_access
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn refresh_access_cache(&self) -> NotificationAccessInfo {
        let running = self.listener_active.load(Ordering::SeqCst);
        let fresh = probe_notification_access(running);
        if let Ok(mut g) = self.latest_access.lock() {
            *g = fresh.clone();
        }
        fresh
    }

    pub fn request_access(&self, events: &EventBus) -> Result<NotificationAccessInfo, String> {
        #[cfg(windows)]
        {
            let current = self.refresh_access_cache();
            if !current.has_package_identity {
                return Err(
                    "Identitas Sparse MSIX belum aktif pada proses ini. Klik 'Aktifkan Identitas Sparse' terlebih dahulu."
                        .to_string(),
                );
            }

            let status_res = std::thread::spawn(|| -> Result<String, String> {
                use windows::UI::Notifications::Management::{
                    UserNotificationListener, UserNotificationListenerAccessStatus,
                };
                let _ro = RoGuard::init_mta();
                let listener = UserNotificationListener::Current()
                    .map_err(|e| format!("Gagal membuka UserNotificationListener: {e}"))?;
                let async_op = listener
                    .RequestAccessAsync()
                    .map_err(|e| format!("Gagal meminta izin notifikasi Windows: {e}"))?;
                let status = async_op
                    .get()
                    .map_err(|e| format!("Permintaan izin notifikasi dibatalkan/gagal: {e}"))?;
                Ok(match status {
                    UserNotificationListenerAccessStatus::Allowed => "allowed".to_string(),
                    UserNotificationListenerAccessStatus::Denied => "denied".to_string(),
                    _ => "unspecified".to_string(),
                })
            })
            .join()
            .map_err(|_| "Worker thread RequestAccessAsync berhenti tak terduga.".to_string())??;

            let _ = status_res;
            self.notify_wake();
            let updated = self.refresh_access_cache();
            events.emit(AppEvent::NotificationAccessChanged);
            Ok(updated)
        }
        #[cfg(not(windows))]
        {
            let _ = events;
            Err("UserNotificationListener hanya didukung di Windows 10/11.".into())
        }
    }

    /// Memindai `HKCU\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\*`
    /// dan mendaftarkan AUMID baru ke SQLite dengan `show_in_notch = false` (Opt-in).
    pub fn scan_and_sync_registry_apps(&self) -> Result<Vec<NotificationAppRule>, String> {
        for discovered in scan_registry_notification_entries() {
            if should_ignore_aumid(&discovered.app_id) {
                continue;
            }
            let _ = self.db.ensure_notification_app_discovered(
                &discovered.app_id,
                &discovered.display_name,
                Some(discovered.allow_windows_banner),
            );
        }
        self.db.get_notification_app_rules()
    }

    /// Menyimpan perubahan toggle aturan aplikasi dari pengguna sekaligus menyelaraskan
    /// nilai DWORD `ShowBanner` & `Enabled` di Registry Windows untuk AUMID terkait.
    pub fn save_rule_and_apply_registry(
        &self,
        events: &EventBus,
        rule: &NotificationAppRule,
    ) -> Result<NotificationAppRule, String> {
        set_registry_app_banner(&rule.app_id, rule.allow_windows_banner, rule.show_in_notch)?;
        let saved = self.db.upsert_notification_app_rule(rule)?;
        if self.db.get_notification_app_rules().is_ok() {
            events.emit(AppEvent::NotificationRulesUpdated);
        }
        events.emit(AppEvent::DataChanged);
        Ok(saved)
    }

    /// Memproses satu notifikasi aplikasi yang masuk (baik dari WinRT Listener maupun tombol Uji Routing).
    pub fn route_incoming_notification(
        &self,
        events: &EventBus,
        app_id: &str,
        raw_display_name: Option<&str>,
        title: &str,
        body: &str,
    ) -> Result<(NotificationAppRule, NotificationRouteOutcome), String> {
        // Intercept Jockie Music song announcements from Discord even when Discord's
        // toast rule (`show_in_notch`) is OFF, so synced lyrics appear automatically!
        if self.discord_jockie_enabled.load(Ordering::Relaxed)
            && crate::discord_jockie::is_discord_app_id(app_id)
        {
            if let Some(ev) = crate::discord_jockie::parse_jockie_text(title, body) {
                events.emit(AppEvent::DiscordJockie(ev));
            }
        }

        let fallback_name = raw_display_name
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('@'))
            .map(str::to_string)
            .unwrap_or_else(|| friendly_name_from_aumid(app_id));

        let reg_banner = read_registry_app_banner(app_id);
        let (rule, is_new) =
            self.db
                .ensure_notification_app_discovered(app_id, &fallback_name, reg_banner)?;

        if is_new && self.db.get_notification_app_rules().is_ok() {
            events.emit(AppEvent::NotificationRulesUpdated);
        }

        let is_fullscreen = win32_notch::is_fullscreen_or_busy_active();
        let quiet_cfg = self.db.get_quiet_hours().unwrap_or_default();
        let is_quiet = alarm::is_quiet_time(&quiet_cfg, Local::now().naive_local());

        let outcome = evaluate_notification_routing(&rule, is_fullscreen, is_quiet);
        if outcome.add_to_notch_inbox {
            let clean_title = if title.trim().is_empty() {
                rule.display_name.clone()
            } else {
                title.trim().to_string()
            };
            let clean_body = body.trim();
            let inbox_title = if clean_title.eq_ignore_ascii_case(&rule.display_name) {
                clean_title.clone()
            } else {
                format!("{} · {}", rule.display_name, clean_title)
            };
            let inbox_sub = if clean_body.is_empty() {
                "Notifikasi baru diterima".to_string()
            } else {
                clean_body.to_string()
            };

            let created =
                self.alarm
                    .push_app_notification(&rule.display_name, &inbox_title, &inbox_sub);

            if outcome.trigger_auto_peek {
                let toast = NotchToastPayload {
                    id: created.id,
                    app_id: rule.app_id.clone(),
                    app_name: rule.display_name.clone(),
                    title: clean_title,
                    body: inbox_sub,
                    timestamp: created.timestamp,
                };
                events.emit(AppEvent::NotchToast(toast));
            }
        }

        Ok((rule, outcome))
    }

    fn run_listener_loop(
        &self,
        events: EventBus,
        stop_flag: Arc<AtomicBool>,
        wake_tx: mpsc::Sender<()>,
        wake_rx: mpsc::Receiver<()>,
    ) {
        #[cfg(windows)]
        {
            use windows::Foundation::TypedEventHandler;
            use windows::UI::Notifications::Management::{
                UserNotificationListener, UserNotificationListenerAccessStatus,
            };
            use windows::UI::Notifications::{NotificationKinds, UserNotificationChangedEventArgs};

            let _ro = RoGuard::init_mta();

            let mut seen_ids: HashSet<u32> = HashSet::new();
            let mut baseline_seeded = false;
            let mut event_registered = false;
            let mut last_access_code = String::new();

            loop {
                if stop_flag.load(Ordering::SeqCst) {
                    break;
                }

                let has_identity = has_current_package_identity().is_some();
                if !has_identity {
                    self.listener_active.store(false, Ordering::SeqCst);
                    let info = self.refresh_access_cache();
                    if info.access_status != last_access_code {
                        last_access_code = info.access_status.clone();
                        events.emit(AppEvent::NotificationAccessChanged);
                    }
                    let _ = wake_rx.recv_timeout(Duration::from_millis(2500));
                    continue;
                }

                let Ok(listener) = UserNotificationListener::Current() else {
                    self.listener_active.store(false, Ordering::SeqCst);
                    let _ = wake_rx.recv_timeout(Duration::from_millis(2500));
                    continue;
                };

                let access = listener
                    .GetAccessStatus()
                    .unwrap_or(UserNotificationListenerAccessStatus::Unspecified);

                if access != UserNotificationListenerAccessStatus::Allowed {
                    self.listener_active.store(false, Ordering::SeqCst);
                    let info = self.refresh_access_cache();
                    if info.access_status != last_access_code {
                        last_access_code = info.access_status.clone();
                        events.emit(AppEvent::NotificationAccessChanged);
                    }
                    let _ = wake_rx.recv_timeout(Duration::from_millis(2000));
                    continue;
                }

                self.listener_active.store(true, Ordering::SeqCst);
                if last_access_code != "allowed" {
                    last_access_code = "allowed".to_string();
                    let _info = self.refresh_access_cache();
                    events.emit(AppEvent::NotificationAccessChanged);
                }

                if !event_registered {
                    let tx_evt = wake_tx.clone();
                    let handler = TypedEventHandler::<
                        UserNotificationListener,
                        UserNotificationChangedEventArgs,
                    >::new(move |_, _| {
                        let _ = tx_evt.send(());
                        Ok(())
                    });
                    if listener.NotificationChanged(&handler).is_ok() {
                        event_registered = true;
                    }
                }

                if let Ok(op) = listener.GetNotificationsAsync(NotificationKinds::Toast) {
                    if let Ok(list) = op.get() {
                        let count = list.Size().unwrap_or(0);
                        let mut current_ids = HashSet::with_capacity(count as usize);

                        for idx in 0..count {
                            let Ok(notif) = list.GetAt(idx) else {
                                continue;
                            };
                            let Ok(nid) = notif.Id() else {
                                continue;
                            };
                            current_ids.insert(nid);

                            let (aumid, disp_name) = extract_notif_app_identity(&notif);
                            if should_ignore_aumid(&aumid) {
                                seen_ids.insert(nid);
                                continue;
                            }

                            if !baseline_seeded {
                                // Seed awal saat startup: daftarkan aplikasi ke daftar (Notch = OFF)
                                // tanpa membanjiri Notch menggunakan notifikasi lama di Action Center.
                                let reg_banner = read_registry_app_banner(&aumid);
                                let _ = self.db.ensure_notification_app_discovered(
                                    &aumid,
                                    &disp_name,
                                    reg_banner,
                                );
                                seen_ids.insert(nid);
                                continue;
                            }

                            if seen_ids.insert(nid) {
                                let (title, body) = extract_notif_toast_texts(&notif, &disp_name);
                                if let Ok((_, outcome)) = self.route_incoming_notification(
                                    &events,
                                    &aumid,
                                    Some(&disp_name),
                                    &title,
                                    &body,
                                ) {
                                    if outcome.remove_from_action_center {
                                        let _ = listener.RemoveNotification(nid);
                                    }
                                }
                            }
                        }

                        // Jaga ukuran seen_ids agar tidak membesar tanpa batas selama sesi panjang
                        if seen_ids.len() > 2048 {
                            seen_ids.retain(|id| current_ids.contains(id));
                        }
                        baseline_seeded = true;
                    }
                }

                let _ = wake_rx.recv_timeout(Duration::from_millis(1100));
                while wake_rx.try_recv().is_ok() {}
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (events, stop_flag, wake_tx, wake_rx);
        }
    }
}

#[cfg(windows)]
fn extract_notif_app_identity(
    notif: &windows::UI::Notifications::UserNotification,
) -> (String, String) {
    if let Ok(app_info) = notif.AppInfo() {
        let aumid = app_info
            .AppUserModelId()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let display = app_info
            .DisplayInfo()
            .and_then(|d| d.DisplayName())
            .map(|s| s.to_string())
            .unwrap_or_default();
        let clean_id = if aumid.trim().is_empty() {
            "windows.unknown.app".to_string()
        } else {
            aumid
        };
        let clean_name = if display.trim().is_empty() || display.starts_with('@') {
            friendly_name_from_aumid(&clean_id)
        } else {
            display
        };
        (clean_id, clean_name)
    } else {
        (
            "windows.system.toast".to_string(),
            "Notifikasi Windows".to_string(),
        )
    }
}

#[cfg(windows)]
fn extract_notif_toast_texts(
    notif: &windows::UI::Notifications::UserNotification,
    fallback_title: &str,
) -> (String, String) {
    use windows::UI::Notifications::KnownNotificationBindings;

    let mut texts: Vec<String> = Vec::new();
    if let Ok(inner) = notif.Notification() {
        if let Ok(visual) = inner.Visual() {
            let binding_opt = KnownNotificationBindings::ToastGeneric()
                .and_then(|tpl| visual.GetBinding(&tpl))
                .ok()
                .or_else(|| {
                    visual
                        .Bindings()
                        .ok()
                        .and_then(|b| if b.Size().unwrap_or(0) > 0 { b.GetAt(0).ok() } else { None })
                });

            if let Some(binding) = binding_opt {
                if let Ok(elements) = binding.GetTextElements() {
                    let len = elements.Size().unwrap_or(0);
                    for i in 0..len {
                        if let Ok(el) = elements.GetAt(i) {
                            if let Ok(t) = el.Text() {
                                let s = t.to_string().trim().to_string();
                                if !s.is_empty() {
                                    texts.push(s);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if texts.is_empty() {
        (fallback_title.to_string(), String::new())
    } else if texts.len() == 1 {
        (texts.remove(0), String::new())
    } else {
        let title = texts.remove(0);
        let body = texts.join(" · ");
        (title, body)
    }
}

pub fn has_current_package_identity() -> Option<String> {
    #[cfg(windows)]
    {
        use windows::ApplicationModel::Package;
        let pkg = Package::Current().ok()?;
        let fam = pkg
            .Id()
            .ok()
            .and_then(|id| id.FamilyName().ok())
            .map(|s| s.to_string())
            .unwrap_or_else(|| "Nerium.AWAKEN.Desktop".to_string());
        Some(fam)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub fn probe_notification_access(listener_running: bool) -> NotificationAccessInfo {
    #[cfg(windows)]
    {
        use windows::UI::Notifications::Management::{
            UserNotificationListener, UserNotificationListenerAccessStatus,
        };

        let Some(family_name) = has_current_package_identity() else {
            let registered_pfn = detect_registered_sparse_pfn_from_registry();
            let detail = if let Some(ref pfn) = registered_pfn {
                format!(
                    "Paket Sparse MSIX ({pfn}) sudah terdaftar di sistem, tetapi sesi AWAKEN saat ini dijalankan tanpa identitas paket. Klik 'Jalankan dengan Identitas Sparse' untuk mengaktifkan listener real-time."
                )
            } else {
                "Identitas Sparse MSIX belum didaftarkan. Klik 'Aktifkan Identitas Sparse' agar Windows mengizinkan akses UserNotificationListener (binary & data tetap di Drive D:)."
                    .to_string()
            };
            return NotificationAccessInfo {
                has_package_identity: false,
                package_family_name: registered_pfn,
                access_status: "no_identity".to_string(),
                listener_running: false,
                detail,
            };
        };

        let _ro = RoGuard::init_mta();

        match UserNotificationListener::Current().and_then(|l| l.GetAccessStatus()) {
            Ok(UserNotificationListenerAccessStatus::Allowed) => NotificationAccessInfo {
                has_package_identity: true,
                package_family_name: Some(family_name),
                access_status: "allowed".to_string(),
                listener_running,
                detail: "Akses Notifikasi Windows Aktif · Listener memfilter notifikasi secara real-time."
                    .to_string(),
            },
            Ok(UserNotificationListenerAccessStatus::Denied) => NotificationAccessInfo {
                has_package_identity: true,
                package_family_name: Some(family_name),
                access_status: "denied".to_string(),
                listener_running: false,
                detail: "Akses notifikasi ditolak di Pengaturan Privasi Windows. Buka Pengaturan Notifikasi Windows untuk mengizinkan AWAKEN."
                    .to_string(),
            },
            Ok(_) => NotificationAccessInfo {
                has_package_identity: true,
                package_family_name: Some(family_name),
                access_status: "unspecified".to_string(),
                listener_running: false,
                detail: "Identitas Sparse MSIX aktif. Klik 'Minta Izin Akses Notifikasi' untuk mengizinkan AWAKEN membaca toast aplikasi."
                    .to_string(),
            },
            Err(e) => NotificationAccessInfo {
                has_package_identity: true,
                package_family_name: Some(family_name),
                access_status: "unspecified".to_string(),
                listener_running: false,
                detail: format!("UserNotificationListener belum siap: {e}"),
            },
        }
    }
    #[cfg(not(windows))]
    {
        let _ = listener_running;
        NotificationAccessInfo {
            has_package_identity: false,
            package_family_name: None,
            access_status: "unsupported".to_string(),
            listener_running: false,
            detail: "Platform non-Windows.".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
struct DiscoveredRegistryApp {
    app_id: String,
    display_name: String,
    allow_windows_banner: bool,
}

#[cfg(windows)]
struct RegKeyGuard(windows::Win32::System::Registry::HKEY);

#[cfg(windows)]
impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = windows::Win32::System::Registry::RegCloseKey(self.0);
            }
        }
    }
}

#[cfg(windows)]
fn detect_registered_sparse_pfn_from_registry() -> Option<String> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegEnumKeyExW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    };

    let subpath =
        r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";
    let wide: Vec<u16> = subpath.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey = HKEY::default();
    let res = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(wide.as_ptr()), 0, KEY_READ, &mut hkey) };
    if res != ERROR_SUCCESS {
        return None;
    }
    let guard = RegKeyGuard(hkey);
    let mut idx = 0u32;
    loop {
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let er = unsafe {
            RegEnumKeyExW(
                guard.0,
                idx,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
                None,
                PWSTR::null(),
                None,
                None,
            )
        };
        if er != ERROR_SUCCESS {
            break;
        }
        idx += 1;
        let name = String::from_utf16_lossy(&buf[..len as usize]);
        if name.starts_with("Nerium.AWAKEN.Desktop_") {
            return Some(name);
        }
    }
    None
}

fn scan_registry_notification_entries() -> Vec<DiscoveredRegistryApp> {
    #[cfg(windows)]
    {
        use windows::core::{PCWSTR, PWSTR};
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::{
            RegEnumKeyExW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        };

        let mut list = Vec::new();
        let wide_path: Vec<u16> = NOTIF_SETTINGS_SUBKEY
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut parent = HKEY::default();
        let res = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(wide_path.as_ptr()),
                0,
                KEY_READ,
                &mut parent,
            )
        };
        if res != ERROR_SUCCESS {
            return list;
        }
        let parent_guard = RegKeyGuard(parent);

        let mut idx = 0u32;
        loop {
            let mut name_buf = [0u16; 512];
            let mut name_len = name_buf.len() as u32;
            let er = unsafe {
                RegEnumKeyExW(
                    parent_guard.0,
                    idx,
                    PWSTR(name_buf.as_mut_ptr()),
                    &mut name_len,
                    None,
                    PWSTR::null(),
                    None,
                    None,
                )
            };
            if er != ERROR_SUCCESS {
                break;
            }
            idx += 1;

            let aumid = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            if should_ignore_aumid(&aumid) {
                continue;
            }

            let child_wide: Vec<u16> = aumid.encode_utf16().chain(std::iter::once(0)).collect();
            let mut child = HKEY::default();
            let open_res = unsafe {
                RegOpenKeyExW(
                    parent_guard.0,
                    PCWSTR(child_wide.as_ptr()),
                    0,
                    KEY_READ,
                    &mut child,
                )
            };
            if open_res != ERROR_SUCCESS {
                continue;
            }
            let child_guard = RegKeyGuard(child);

            let enabled = read_reg_dword(child_guard.0, "Enabled").unwrap_or(1) != 0;
            let show_banner = read_reg_dword(child_guard.0, "ShowBanner").unwrap_or(1) != 0;

            let reg_display = read_reg_string(child_guard.0, "DisplayName")
                .filter(|s| !s.trim().is_empty() && !s.trim().starts_with('@'))
                .or_else(|| lookup_aumid_class_display_name(&aumid));

            // Abaikan GUID murni tak bernama yang tidak memiliki DisplayName sama sekali
            if reg_display.is_none() && aumid.starts_with('{') && aumid.ends_with('}') {
                continue;
            }

            let display_name = reg_display.unwrap_or_else(|| friendly_name_from_aumid(&aumid));
            list.push(DiscoveredRegistryApp {
                app_id: aumid,
                display_name,
                allow_windows_banner: enabled && show_banner,
            });
        }
        list
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(windows)]
fn lookup_aumid_class_display_name(aumid: &str) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ,
    };

    let trimmed = aumid.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return None;
    }
    let sub = format!(r"Software\Classes\AppUserModelId\{trimmed}");
    let wide: Vec<u16> = sub.encode_utf16().chain(std::iter::once(0)).collect();
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut hkey = HKEY::default();
        if unsafe { RegOpenKeyExW(root, PCWSTR(wide.as_ptr()), 0, KEY_READ, &mut hkey) }
            == ERROR_SUCCESS
        {
            let guard = RegKeyGuard(hkey);
            if let Some(val) = read_reg_string(guard.0, "DisplayName") {
                let t = val.trim();
                if !t.is_empty() && !t.starts_with('@') {
                    return Some(t.to_string());
                }
            }
        }
    }
    None
}

pub fn read_registry_app_banner(app_id: &str) -> Option<bool> {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::{
            RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        };

        let trimmed = app_id.trim();
        if trimmed.is_empty() || trimmed.contains('\0') {
            return None;
        }
        let sub = format!(r"{NOTIF_SETTINGS_SUBKEY}\{trimmed}");
        let wide: Vec<u16> = sub.encode_utf16().chain(std::iter::once(0)).collect();
        let mut hkey = HKEY::default();
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(wide.as_ptr()), 0, KEY_READ, &mut hkey) }
            != ERROR_SUCCESS
        {
            return None;
        }
        let guard = RegKeyGuard(hkey);
        let enabled = read_reg_dword(guard.0, "Enabled").unwrap_or(1) != 0;
        let show_banner = read_reg_dword(guard.0, "ShowBanner").unwrap_or(1) != 0;
        Some(enabled && show_banner)
    }
    #[cfg(not(windows))]
    {
        let _ = app_id;
        None
    }
}

/// Menulis preferensi `ShowBanner` ke Registry Windows tanpa mematikan saluran `Enabled`
/// selama `show_in_notch` atau `allow_windows_banner` bernilai ON, sehingga
/// `UserNotificationListener` tetap menerima notifikasi aplikasi walaupun popup Windows disembunyikan.
pub fn set_registry_app_banner(
    app_id: &str,
    allow_windows_banner: bool,
    show_in_notch: bool,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::{
            RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE,
            REG_DWORD, REG_OPTION_NON_VOLATILE,
        };

        let trimmed = app_id.trim();
        if trimmed.is_empty() || trimmed.contains('\0') {
            return Err("AUMID aplikasi kosong atau tidak valid.".into());
        }
        let sub = format!(r"{NOTIF_SETTINGS_SUBKEY}\{trimmed}");
        let wide_sub: Vec<u16> = sub.encode_utf16().chain(std::iter::once(0)).collect();
        let mut hkey = HKEY::default();
        let res = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(wide_sub.as_ptr()),
                0,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_READ | KEY_WRITE,
                None,
                &mut hkey,
                None,
            )
        };
        if res != ERROR_SUCCESS {
            return Err(format!(
                "Gagal membuka kunci Registry notifikasi untuk {trimmed}: {:?}",
                res
            ));
        }
        let guard = RegKeyGuard(hkey);

        // Bila Notch ON atau Banner Windows ON, pastikan Enabled != 0 agar aliran toast tidak mati di WNP
        if show_in_notch || allow_windows_banner {
            if read_reg_dword(guard.0, "Enabled") == Some(0) {
                let enabled_val: u32 = 1;
                let enabled_name: Vec<u16> = "Enabled\0".encode_utf16().collect();
                let _ = unsafe {
                    RegSetValueExW(
                        guard.0,
                        PCWSTR(enabled_name.as_ptr()),
                        0,
                        REG_DWORD,
                        Some(&enabled_val.to_le_bytes()),
                    )
                };
            }
        }

        let banner_val: u32 = if allow_windows_banner { 1 } else { 0 };
        let banner_name: Vec<u16> = "ShowBanner\0".encode_utf16().collect();
        let write_res = unsafe {
            RegSetValueExW(
                guard.0,
                PCWSTR(banner_name.as_ptr()),
                0,
                REG_DWORD,
                Some(&banner_val.to_le_bytes()),
            )
        };
        if write_res != ERROR_SUCCESS {
            return Err(format!(
                "Gagal menulis ShowBanner Registry untuk {trimmed}: {:?}",
                write_res
            ));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (app_id, allow_windows_banner, show_in_notch);
        Ok(())
    }
}

#[cfg(windows)]
fn read_reg_dword(hkey: windows::Win32::System::Registry::HKEY, value_name: &str) -> Option<u32> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegQueryValueExW, REG_DWORD, REG_VALUE_TYPE};

    let wide_name: Vec<u16> = value_name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut val_type = REG_VALUE_TYPE::default();
    let mut data = [0u8; 4];
    let mut size = data.len() as u32;
    let res = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(wide_name.as_ptr()),
            None,
            Some(&mut val_type),
            Some(data.as_mut_ptr()),
            Some(&mut size),
        )
    };
    if res == ERROR_SUCCESS && val_type == REG_DWORD && size == 4 {
        Some(u32::from_le_bytes(data))
    } else {
        None
    }
}

#[cfg(windows)]
fn read_reg_string(
    hkey: windows::Win32::System::Registry::HKEY,
    value_name: &str,
) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegQueryValueExW, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
    };

    let wide_name: Vec<u16> = value_name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut val_type = REG_VALUE_TYPE::default();
    let mut byte_len: u32 = 0;
    let probe = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(wide_name.as_ptr()),
            None,
            Some(&mut val_type),
            None,
            Some(&mut byte_len),
        )
    };
    if probe != ERROR_SUCCESS
        || (val_type != REG_SZ && val_type != REG_EXPAND_SZ)
        || byte_len < 2
        || byte_len > 4096
    {
        return None;
    }
    let mut buf = vec![0u8; byte_len as usize];
    let res = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(wide_name.as_ptr()),
            None,
            Some(&mut val_type),
            Some(buf.as_mut_ptr()),
            Some(&mut byte_len),
        )
    };
    if res != ERROR_SUCCESS {
        return None;
    }
    let u16_slice: Vec<u16> = buf[..byte_len as usize]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&ch| ch != 0)
        .collect();
    let s = String::from_utf16_lossy(&u16_slice).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

pub fn open_windows_notification_settings_uri() -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let op: Vec<u16> = "open\0".encode_utf16().collect();
        let uri: Vec<u16> = "ms-settings:notifications\0".encode_utf16().collect();
        let res = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(op.as_ptr()),
                PCWSTR(uri.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (res.0 as isize) <= 32 {
            return Err("Gagal membuka ms-settings:notifications.".into());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("Hanya didukung pada Windows.".into())
    }
}

fn resolve_sparse_script_path() -> Result<PathBuf, String> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        // target/{release|debug}/awaken-desktop.exe -> naik 2 level ke desktop-rust/sparse
        if let Some(target_mode_dir) = exe.parent() {
            candidates.push(target_mode_dir.join("sparse").join("register_sparse_identity.ps1"));
            if let Some(target_dir) = target_mode_dir.parent() {
                if let Some(desktop_root) = target_dir.parent() {
                    candidates.push(desktop_root.join("sparse").join("register_sparse_identity.ps1"));
                }
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("sparse").join("register_sparse_identity.ps1"));
        candidates.push(
            cwd.join("desktop-rust")
                .join("sparse")
                .join("register_sparse_identity.ps1"),
        );
    }
    #[cfg(debug_assertions)]
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("sparse")
            .join("register_sparse_identity.ps1"),
    );

    for cand in candidates {
        if cand.exists() {
            return Ok(cand);
        }
    }
    Err("Skrip register_sparse_identity.ps1 tidak ditemukan di folder sparse Drive D:.".into())
}

pub fn run_sparse_identity_registration(relaunch_with_identity: bool) -> Result<String, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let script = resolve_sparse_script_path()?;
        let mut cmd = std::process::Command::new("powershell.exe");
        cmd.creation_flags(CREATE_NO_WINDOW)
            .arg("-NoProfile")
            .arg("-ExecutionPolicy")
            .arg("Bypass")
            .arg("-File")
            .arg(&script)
            .arg("-EnsureSelfSignedCert");

        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                cmd.arg("-ExternalLocation").arg(dir);
            }
        }

        let output = cmd
            .output()
            .map_err(|e| format!("Gagal menjalankan PowerShell registrasi Sparse MSIX: {e}"))?;

        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if !output.status.success() {
            return Err(format!(
                "Registrasi Sparse MSIX gagal: {}",
                if stderr.is_empty() { stdout } else { stderr }
            ));
        }

        if relaunch_with_identity {
            if let Some(pfn) = detect_registered_sparse_pfn_from_registry() {
                let aumid = format!(r"shell:AppsFolder\{pfn}!AwakenDesktop");
                let _ = std::process::Command::new("explorer.exe")
                    .arg(&aumid)
                    .spawn();
            }
        }

        Ok(if stdout.is_empty() {
            "Identitas Sparse MSIX berhasil didaftarkan.".to_string()
        } else {
            stdout
        })
    }
    #[cfg(not(windows))]
    {
        let _ = relaunch_with_identity;
        Err("Registrasi Sparse MSIX hanya didukung pada Windows 10/11.".into())
    }
}
