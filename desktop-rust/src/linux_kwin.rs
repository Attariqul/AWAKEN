//! Native KDE Plasma 6 / KWin / SNI / Network / Bluetooth / Brightness backend.
//!
//! Pure data structs and CLI/D-Bus parsers are always compiled so unit tests run
//! on both Windows and Linux. D-Bus & command adapters compile only on Linux.

use tiny_skia::Pixmap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualDesktopInfo {
    pub index: u32,
    pub id: String,
    pub name: String,
    pub is_current: bool,
}

#[derive(Clone, Debug)]
pub struct SniTrayItem {
    pub service: String,
    pub object_path: String,
    pub id: String,
    pub title: String,
    pub icon_name: String,
    pub status: String,
    pub icon_pixmap: Option<Pixmap>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum NetworkKind {
    #[default]
    Offline,
    Wifi,
    Ethernet,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct NetworkStatus {
    pub kind: NetworkKind,
    pub ssid: String,
    pub wifi_enabled: bool,
    pub signal_pct: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal: u8,
    pub secured: bool,
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BtDevice {
    pub mac: String,
    pub name: String,
    pub connected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BluetoothStatus {
    pub powered: bool,
    pub connected_name: Option<String>,
    pub devices: Vec<BtDevice>,
}

/// Derives a stable, normalized `app_key` for KWin windows.
pub fn parse_kwin_desktop_file_app_key(
    desktop_file: &str,
    resource_class: &str,
    exe_path: &str,
) -> String {
    let df = desktop_file.trim();
    let rc = resource_class.trim();
    if df == "id.awaken.desktop" || rc == "id.awaken.desktop" {
        return "awaken:console".to_string();
    }
    if df == "id.awaken.explorer" || rc == "id.awaken.explorer" {
        return "awaken:explorer".to_string();
    }
    if !df.is_empty() {
        return df
            .trim_end_matches(".desktop")
            .to_ascii_lowercase();
    }
    if !rc.is_empty() {
        return rc.to_ascii_lowercase();
    }
    exe_path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("app")
        .to_ascii_lowercase()
}

/// Parses `nmcli -t -f TYPE,STATE,CONNECTION dev` output.
pub fn parse_nmcli_dev_status(output: &str, wifi_enabled: bool) -> NetworkStatus {
    let mut best = NetworkStatus {
        kind: NetworkKind::Offline,
        ssid: String::new(),
        wifi_enabled,
        signal_pct: 0,
    };
    for raw in output.lines() {
        let parts: Vec<&str> = raw.split(':').collect();
        if parts.len() < 3 {
            continue;
        }
        let dev_type = parts[0].trim();
        let state = parts[1].trim();
        let conn = parts[2..].join(":").trim().to_string();
        if state == "connected" {
            if dev_type == "ethernet" {
                return NetworkStatus {
                    kind: NetworkKind::Ethernet,
                    ssid: if conn.is_empty() {
                        "Ethernet".into()
                    } else {
                        conn
                    },
                    wifi_enabled,
                    signal_pct: 100,
                };
            }
            if dev_type == "wifi" {
                best = NetworkStatus {
                    kind: NetworkKind::Wifi,
                    ssid: conn,
                    wifi_enabled: true,
                    signal_pct: 75,
                };
            }
        }
    }
    best
}

/// Parses `nmcli -t -f IN-USE,SIGNAL,SECURITY,SSID dev wifi list` output.
pub fn parse_nmcli_wifi_list(output: &str) -> Vec<WifiNetwork> {
    let mut out: Vec<WifiNetwork> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for raw in output.lines() {
        let parts: Vec<&str> = raw.split(':').collect();
        if parts.len() < 4 {
            continue;
        }
        let active = parts[0].trim() == "*";
        let signal = parts[1].trim().parse::<u8>().unwrap_or(0).min(100);
        let security = parts[2].trim();
        let ssid = parts[3..].join(":").replace("\\:", ":").trim().to_string();
        if ssid.is_empty() || !seen.insert(ssid.clone()) {
            continue;
        }
        out.push(WifiNetwork {
            ssid,
            signal,
            secured: !security.is_empty() && security != "--",
            active,
        });
    }
    out.sort_by(|a, b| b.active.cmp(&a.active).then_with(|| b.signal.cmp(&a.signal)));
    out.truncate(12);
    out
}

/// Parses `bluetoothctl show` output to detect adapter power state.
pub fn parse_bluetoothctl_show(output: &str) -> bool {
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Powered:") {
            return rest.trim().eq_ignore_ascii_case("yes");
        }
    }
    false
}

/// Parses `bluetoothctl devices` + `bluetoothctl devices Connected` outputs.
pub fn parse_bluetoothctl_devices(all_output: &str, connected_output: &str) -> Vec<BtDevice> {
    let mut connected_macs = std::collections::HashSet::new();
    for line in connected_output.lines() {
        if let Some(rest) = line.trim().strip_prefix("Device ") {
            if let Some((mac, _)) = rest.split_once(' ') {
                connected_macs.insert(mac.trim().to_ascii_uppercase());
            }
        }
    }
    let mut out = Vec::new();
    for line in all_output.lines() {
        if let Some(rest) = line.trim().strip_prefix("Device ") {
            if let Some((mac, name)) = rest.split_once(' ') {
                let mac_u = mac.trim().to_ascii_uppercase();
                let name = name.trim().to_string();
                if !mac_u.is_empty() && !name.is_empty() {
                    out.push(BtDevice {
                        connected: connected_macs.contains(&mac_u),
                        mac: mac_u,
                        name,
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| b.connected.cmp(&a.connected).then_with(|| a.name.cmp(&b.name)));
    out.truncate(10);
    out
}

/// Escapes a string safely for inclusion inside a JavaScript single-quoted literal.
pub fn escape_js_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use crate::linux_icons::{
        argb32_be_to_premul_pixmap, resolve_desktop_file_path, rgba_bytes_to_premul_pixmap,
        store_kwin_icon_name, store_kwin_window_icon,
    };
    use crate::linux_sys::KdotoolIdMap;
    use crate::taskbar_sys::RunningWindow;
    use dbus::arg::{PropMap, RefArg};
    use dbus::blocking::Connection;
    use dbus::channel::{MatchingReceiver, Sender};
    use std::collections::HashMap;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;

    const DBUS_TIMEOUT: Duration = Duration::from_millis(800);

    #[derive(Default)]
    struct KWinWindowCache {
        ids: KdotoolIdMap,
        uuid_to_hwnd: HashMap<String, isize>,
        maximized: HashMap<String, bool>,
        active_uuid: String,
        active_friendly_app: Option<String>,
        any_fullscreen: bool,
    }

    static KWIN_CACHE: OnceLock<Mutex<KWinWindowCache>> = OnceLock::new();
    static TRACKER_STOP: AtomicBool = AtomicBool::new(false);
    static TRACKER_STARTED: AtomicBool = AtomicBool::new(false);
    static SCRIPT_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    fn cache() -> &'static Mutex<KWinWindowCache> {
        KWIN_CACHE.get_or_init(|| Mutex::new(KWinWindowCache::default()))
    }

    fn run_cmd_out(bin: &str, args: &[&str]) -> Option<String> {
        let out = Command::new(bin)
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        Some(String::from_utf8_lossy(&out.stdout).to_string())
    }

    fn prop_str(map: &PropMap, key: &str) -> String {
        map.get(key)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    }

    fn prop_bool(map: &PropMap, key: &str) -> bool {
        map.get(key)
            .and_then(|v| v.as_u64())
            .map(|n| n != 0)
            .unwrap_or(false)
    }

    fn prop_i64(map: &PropMap, key: &str) -> i64 {
        map.get(key).and_then(|v| v.as_i64()).unwrap_or(0)
    }

    fn decode_krunner_icon_data(props: &PropMap, target_sz: u32) -> Option<Pixmap> {
        let var = props.get("icon-data")?;
        let mut fields = var.0.as_iter()?;
        let w = fields.next()?.as_u64()? as u32;
        let h = fields.next()?.as_u64()? as u32;
        let rowstride = fields.next()?.as_u64()? as usize;
        let _has_alpha = fields.next()?.as_u64().unwrap_or(1) != 0;
        let _bits_per_sample = fields.next()?.as_u64().unwrap_or(8);
        let channels = fields.next()?.as_u64().unwrap_or(4);
        if channels != 4 {
            return None;
        }
        let bytes_arg = fields.next()?;
        let bytes: Vec<u8> = bytes_arg
            .as_iter()?
            .filter_map(|v| v.as_u64().map(|n| n as u8))
            .collect();
        rgba_bytes_to_premul_pixmap(w, h, rowstride, &bytes, target_sz)
    }

    /// Starts a lightweight background D-Bus listener that receives active-window
    /// updates directly from KWin 6's `workspace.windowActivated` signal.
    pub fn start_kwin_active_window_tracker() {
        if TRACKER_STARTED.swap(true, Ordering::SeqCst) {
            return;
        }
        TRACKER_STOP.store(false, Ordering::SeqCst);
        let _ = std::thread::Builder::new()
            .name("awaken-kwin-active".into())
            .spawn(|| {
                let Ok(conn) = Connection::new_session() else {
                    return;
                };
                let _ = conn.request_name("id.awaken.Desktop", false, true, false);
                let bus_name = conn.unique_name().to_string();
                let script_path = std::env::temp_dir().join("awaken-active-tracker.js");
                let escaped_name = escape_js_string(&bus_name);
                let js = format!(
                    "function send(w) {{ var id = w ? w.internalId.toString() : ''; callDBus('{escaped_name}', '/AwakenKWin', 'id.awaken.KWinBridge', 'ActiveChanged', id); }}\n\
                     if (workspace.activeWindow) {{ send(workspace.activeWindow); }}\n\
                     workspace.windowActivated.connect(send);\n"
                );
                let _ = std::fs::write(&script_path, js);
                let proxy = conn.with_proxy("org.kde.KWin", "/Scripting", DBUS_TIMEOUT);
                let _: Result<(bool,), _> =
                    proxy.method_call("org.kde.kwin.Scripting", "unloadScript", ("awaken-active-tracker",));
                let load_res: Result<(i32,), _> = proxy.method_call(
                    "org.kde.kwin.Scripting",
                    "loadScript",
                    (script_path.to_string_lossy().to_string(), "awaken-active-tracker"),
                );
                if load_res.is_ok() {
                    let _: Result<(), _> = proxy.method_call("org.kde.kwin.Scripting", "start", ());
                }

                // Listen for incoming method calls on `/AwakenKWin`
                let rule = dbus::message::MatchRule::new_method_call()
                    .with_path("/AwakenKWin")
                    .with_interface("id.awaken.KWinBridge")
                    .with_member("ActiveChanged");
                let _ = conn.start_receive(
                    rule,
                    Box::new(|msg, c| {
                        if let Some(uuid) = msg.get1::<String>() {
                            if let Ok(mut cache_guard) = cache().lock() {
                                cache_guard.active_uuid = uuid.trim().to_string();
                            }
                        }
                        if !msg.get_no_reply() {
                            let _ = c.send(msg.method_return());
                        }
                        true
                    }),
                );

                // Direct D-Bus control endpoint for KWin ModifierOnlyShortcuts (Meta) & external triggers
                let ctrl_rule = dbus::message::MatchRule::new_method_call()
                    .with_path("/AwakenControl")
                    .with_interface("id.awaken.Desktop");
                let _ = conn.start_receive(
                    ctrl_rule,
                    Box::new(|msg, c| {
                        match msg.member().as_deref() {
                            Some("ToggleStartMenu") => {
                                let _ = crate::linux_sys::send_ipc_command("toggle_start_menu");
                            }
                            Some("ToggleLauncher") => {
                                let _ = crate::linux_sys::send_ipc_command("toggle_launcher");
                            }
                            Some("ToggleConsole") => {
                                let _ = crate::linux_sys::send_ipc_command("toggle_console");
                            }
                            Some("OpenExplorer") => {
                                if let Some(p) = msg.get1::<String>().filter(|s| !s.is_empty()) {
                                    let _ = crate::linux_sys::send_ipc_command(&format!(
                                        "open_explorer:{p}"
                                    ));
                                } else {
                                    let _ = crate::linux_sys::send_ipc_command("open_explorer");
                                }
                            }
                            _ => {}
                        }
                        if !msg.get_no_reply() {
                            let _ = c.send(msg.method_return());
                        }
                        true
                    }),
                );

                while !TRACKER_STOP.load(Ordering::Relaxed) {
                    let _ = conn.process(Duration::from_millis(250));
                }

                let _ = conn.release_name("id.awaken.Desktop");

                let proxy_end = conn.with_proxy("org.kde.KWin", "/Scripting", DBUS_TIMEOUT);
                let _: Result<(bool,), _> = proxy_end.method_call(
                    "org.kde.kwin.Scripting",
                    "unloadScript",
                    ("awaken-active-tracker",),
                );
                let _ = std::fs::remove_file(&script_path);
            });
    }

    pub fn stop_kwin_active_window_tracker() {
        TRACKER_STOP.store(true, Ordering::SeqCst);
        TRACKER_STARTED.store(false, Ordering::SeqCst);
    }

    fn run_transient_kwin_script(js: &str) -> bool {
        let Ok(conn) = Connection::new_session() else {
            return false;
        };
        let seq = SCRIPT_COUNTER.fetch_add(1, Ordering::Relaxed);
        let plugin = format!("awaken-act-{seq}");
        let script_path = std::env::temp_dir().join(format!("{plugin}.js"));
        if std::fs::write(&script_path, js).is_err() {
            return false;
        }
        let proxy = conn.with_proxy("org.kde.KWin", "/Scripting", DBUS_TIMEOUT);
        let load_res: Result<(i32,), _> = proxy.method_call(
            "org.kde.kwin.Scripting",
            "loadScript",
            (script_path.to_string_lossy().to_string(), plugin.as_str()),
        );
        let ok = if load_res.is_ok() {
            let start_res: Result<(), _> =
                proxy.method_call("org.kde.kwin.Scripting", "start", ());
            start_res.is_ok()
        } else {
            false
        };
        let _: Result<(bool,), _> =
            proxy.method_call("org.kde.kwin.Scripting", "unloadScript", (plugin.as_str(),));
        let _ = std::fs::remove_file(&script_path);
        ok
    }

    pub fn enumerate_kwin_windows() -> Vec<RunningWindow> {
        let Ok(conn) = Connection::new_session() else {
            return crate::linux_sys::enumerate_kdotool_windows();
        };
        let wr = conn.with_proxy("org.kde.KWin", "/WindowsRunner", DBUS_TIMEOUT);
        type MatchTuple = (String, String, String, i32, f64, PropMap);
        let Ok((matches,)): Result<(Vec<MatchTuple>,), _> =
            wr.method_call("org.kde.krunner1", "Match", ("window",))
        else {
            return crate::linux_sys::enumerate_kdotool_windows();
        };

        let kwin = conn.with_proxy("org.kde.KWin", "/KWin", DBUS_TIMEOUT);
        let active_uuid = cache()
            .lock()
            .map(|c| c.active_uuid.clone())
            .unwrap_or_default();

        let mut out = Vec::new();
        let mut new_ids = KdotoolIdMap::default();
        let mut new_u2h = HashMap::new();
        let mut new_max = HashMap::new();
        let mut any_fs = false;
        let mut active_friendly: Option<String> = None;

        for (idx, (match_id, caption_hint, icon_name, _cat, _rel, props)) in
            matches.into_iter().enumerate()
        {
            let uuid = match_id
                .split_once('_')
                .map(|(_, u)| u)
                .unwrap_or(match_id.as_str())
                .trim()
                .to_string();
            if !uuid.starts_with('{') {
                continue;
            }
            let Ok((info,)): Result<(PropMap,), _> =
                kwin.method_call("org.kde.KWin", "getWindowInfo", (uuid.as_str(),))
            else {
                continue;
            };
            if prop_bool(&info, "skipTaskbar") {
                continue;
            }
            let res_class = prop_str(&info, "resourceClass");
            let lower_rc = res_class.to_ascii_lowercase();
            if matches!(
                lower_rc.as_str(),
                "plasmashell"
                    | "kwin_wayland"
                    | "awaken-taskbar"
                    | "awaken-island"
                    | "awaken-launcher"
                    | "awaken-start"
                    | "org.kde.xwaylandvideobridge"
            ) {
                continue;
            }
            let title = {
                let c = prop_str(&info, "caption");
                if c.is_empty() {
                    caption_hint
                } else {
                    c
                }
            };
            if title.trim().is_empty() {
                continue;
            }
            let is_fs = prop_bool(&info, "fullscreen");
            if is_fs {
                any_fs = true;
            }
            let desktop_file = prop_str(&info, "desktopFile");
            let pid = prop_i64(&info, "pid").max(0) as u32;
            let minimized = prop_bool(&info, "minimized");
            let max_h = prop_i64(&info, "maximizeHorizontal") != 0;
            let max_v = prop_i64(&info, "maximizeVertical") != 0;
            let proc_exe = if pid > 0 {
                std::fs::read_link(format!("/proc/{pid}/exe"))
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let app_key = parse_kwin_desktop_file_app_key(&desktop_file, &res_class, &proc_exe);
            let launch_target = if !desktop_file.trim().is_empty() {
                resolve_desktop_file_path(&desktop_file)
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| proc_exe.clone())
            } else {
                proc_exe.clone()
            };

            if !app_key.starts_with("awaken:") {
                if let Some(pm) = decode_krunner_icon_data(&props, 32) {
                    store_kwin_window_icon(&app_key, pm);
                } else if !icon_name.trim().is_empty() {
                    store_kwin_icon_name(&app_key, &icon_name);
                }
            }

            let hwnd = new_ids.register(&uuid, idx);
            new_u2h.insert(uuid.clone(), hwnd);
            new_max.insert(uuid.clone(), max_h && max_v);
            let is_active = !active_uuid.is_empty() && uuid == active_uuid && !minimized;
            if is_active {
                let raw_name = if !desktop_file.is_empty() {
                    desktop_file.trim_end_matches(".desktop").to_string()
                } else {
                    proc_exe
                        .rsplit('/')
                        .next()
                        .unwrap_or(&res_class)
                        .to_string()
                };
                active_friendly = Some(crate::screen_time::friendly_process_name(&raw_name));
            }
            out.push(RunningWindow {
                hwnd,
                pid,
                title,
                exe_path: launch_target,
                app_key,
                is_minimized: minimized,
                is_active,
            });
        }

        if let Ok(mut c) = cache().lock() {
            c.ids = new_ids;
            c.uuid_to_hwnd = new_u2h;
            c.maximized = new_max;
            c.any_fullscreen = any_fs;
            c.active_friendly_app = active_friendly;
        }
        out
    }

    pub fn any_fullscreen_window() -> bool {
        cache().lock().map(|c| c.any_fullscreen).unwrap_or(false)
    }

    pub fn active_window_friendly_name() -> Option<String> {
        cache().lock().ok()?.active_friendly_app.clone()
    }

    fn resolve_uuid(hwnd: isize) -> Option<String> {
        cache().lock().ok()?.ids.resolve(hwnd)
    }

    pub fn activate_window(hwnd: isize) {
        let Some(uuid) = resolve_uuid(hwnd) else {
            return;
        };
        if let Ok(conn) = Connection::new_session() {
            let wr = conn.with_proxy("org.kde.KWin", "/WindowsRunner", DBUS_TIMEOUT);
            let match_id = format!("0_{uuid}");
            let _: Result<(), _> =
                wr.method_call("org.kde.krunner1", "Run", (match_id.as_str(), ""));
        }
    }

    pub fn focus_or_toggle_window(hwnd: isize) {
        let (uuid, is_active) = cache()
            .lock()
            .ok()
            .map(|c| {
                let u = c.ids.resolve(hwnd);
                let act = u.as_deref() == Some(c.active_uuid.as_str()) && !c.active_uuid.is_empty();
                (u, act)
            })
            .unwrap_or((None, false));
        let Some(u) = uuid else {
            return;
        };
        if is_active {
            minimize_window_uuid(&u);
        } else {
            activate_window(hwnd);
        }
    }

    fn minimize_window_uuid(uuid: &str) {
        let esc = escape_js_string(uuid);
        let js = format!(
            "workspace.windowList().forEach(function(w) {{ if (w.internalId.toString() === '{esc}') {{ w.minimized = true; }} }});"
        );
        let _ = run_transient_kwin_script(&js);
    }

    pub fn minimize_window(hwnd: isize) {
        if let Some(uuid) = resolve_uuid(hwnd) {
            minimize_window_uuid(&uuid);
        }
    }

    pub fn toggle_maximize_window(hwnd: isize) {
        let (uuid, is_max) = cache()
            .lock()
            .ok()
            .map(|c| {
                let u = c.ids.resolve(hwnd);
                let m = u
                    .as_ref()
                    .and_then(|k| c.maximized.get(k).copied())
                    .unwrap_or(false);
                (u, m)
            })
            .unwrap_or((None, false));
        let Some(u) = uuid else {
            return;
        };
        let esc = escape_js_string(&u);
        let target = if is_max { "false" } else { "true" };
        let js = format!(
            "workspace.windowList().forEach(function(w) {{ if (w.internalId.toString() === '{esc}') {{ w.setMaximize({target}, {target}); }} }});"
        );
        let _ = run_transient_kwin_script(&js);
        if let Ok(mut c) = cache().lock() {
            c.maximized.insert(u, !is_max);
        }
    }

    pub fn close_window(hwnd: isize) {
        let Some(uuid) = resolve_uuid(hwnd) else {
            return;
        };
        let esc = escape_js_string(&uuid);
        let js = format!(
            "workspace.windowList().forEach(function(w) {{ if (w.internalId.toString() === '{esc}') {{ w.closeWindow(); }} }});"
        );
        let _ = run_transient_kwin_script(&js);
    }

    // ---- Virtual Desktops ----

    pub fn list_virtual_desktops() -> Vec<VirtualDesktopInfo> {
        let Ok(conn) = Connection::new_session() else {
            return Vec::new();
        };
        let proxy = conn.with_proxy("org.kde.KWin", "/VirtualDesktopManager", DBUS_TIMEOUT);
        use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
        let current: String = proxy
            .get("org.kde.KWin.VirtualDesktopManager", "current")
            .unwrap_or_default();
        let raw: Vec<(u32, String, String)> = proxy
            .get("org.kde.KWin.VirtualDesktopManager", "desktops")
            .unwrap_or_default();
        raw.into_iter()
            .map(|(pos, id, name)| VirtualDesktopInfo {
                index: pos + 1,
                is_current: id == current,
                id,
                name,
            })
            .collect()
    }

    pub fn switch_virtual_desktop(id: &str) {
        let Ok(conn) = Connection::new_session() else {
            return;
        };
        let proxy = conn.with_proxy("org.kde.KWin", "/VirtualDesktopManager", DBUS_TIMEOUT);
        use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
        let _ = proxy.set(
            "org.kde.KWin.VirtualDesktopManager",
            "current",
            id.to_string(),
        );
    }

    pub fn step_virtual_desktop(next: bool) {
        let Ok(conn) = Connection::new_session() else {
            return;
        };
        let proxy = conn.with_proxy("org.kde.KWin", "/KWin", DBUS_TIMEOUT);
        let method = if next {
            "nextDesktop"
        } else {
            "previousDesktop"
        };
        let _: Result<(), _> = proxy.method_call("org.kde.KWin", method, ());
    }

    pub fn create_virtual_desktop() {
        let Ok(conn) = Connection::new_session() else {
            return;
        };
        let proxy = conn.with_proxy("org.kde.KWin", "/VirtualDesktopManager", DBUS_TIMEOUT);
        use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
        let count: u32 = proxy
            .get("org.kde.KWin.VirtualDesktopManager", "count")
            .unwrap_or(1);
        let name = format!("Desktop {}", count + 1);
        let _: Result<(), _> = proxy.method_call(
            "org.kde.KWin.VirtualDesktopManager",
            "createDesktop",
            (count, name.as_str()),
        );
    }

    // ---- StatusNotifierItem (SNI) System Tray ----

    pub fn list_sni_items() -> Vec<SniTrayItem> {
        let Ok(conn) = Connection::new_session() else {
            return Vec::new();
        };
        let watcher = conn.with_proxy(
            "org.kde.StatusNotifierWatcher",
            "/StatusNotifierWatcher",
            DBUS_TIMEOUT,
        );
        use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
        let registered: Vec<String> = watcher
            .get(
                "org.kde.StatusNotifierWatcher",
                "RegisteredStatusNotifierItems",
            )
            .unwrap_or_default();

        let mut out = Vec::new();
        for entry in registered.into_iter().take(12) {
            let (service, object_path) = if let Some((s, p)) = entry.split_once('/') {
                (s.to_string(), format!("/{p}"))
            } else {
                (entry.clone(), "/StatusNotifierItem".to_string())
            };
            let proxy = conn.with_proxy(service.as_str(), object_path.as_str(), DBUS_TIMEOUT);
            let status: String = proxy
                .get("org.kde.StatusNotifierItem", "Status")
                .unwrap_or_else(|_| "Active".into());
            if status.eq_ignore_ascii_case("Passive") {
                continue;
            }
            let id: String = proxy
                .get("org.kde.StatusNotifierItem", "Id")
                .unwrap_or_default();
            let title: String = proxy
                .get("org.kde.StatusNotifierItem", "Title")
                .unwrap_or_else(|_| id.clone());
            let icon_name: String = proxy
                .get("org.kde.StatusNotifierItem", "IconName")
                .unwrap_or_default();
            let icon_pixmap = proxy
                .get::<Vec<(i32, i32, Vec<u8>)>>("org.kde.StatusNotifierItem", "IconPixmap")
                .ok()
                .and_then(|list| {
                    list.into_iter()
                        .max_by_key(|(w, h, _)| w.saturating_mul(*h))
                        .and_then(|(w, h, bytes)| {
                            if w > 0 && h > 0 {
                                argb32_be_to_premul_pixmap(w as u32, h as u32, &bytes, 24)
                            } else {
                                None
                            }
                        })
                })
                .or_else(|| crate::linux_icons::resolve_icon_name_to_pixmap(&icon_name, 24));

            out.push(SniTrayItem {
                service,
                object_path,
                id,
                title,
                icon_name,
                status,
                icon_pixmap,
            });
            if out.len() >= 6 {
                break;
            }
        }
        out
    }

    pub fn sni_activate(service: &str, object_path: &str, x: i32, y: i32) {
        if let Ok(conn) = Connection::new_session() {
            let proxy = conn.with_proxy(service, object_path, DBUS_TIMEOUT);
            let _: Result<(), _> =
                proxy.method_call("org.kde.StatusNotifierItem", "Activate", (x, y));
        }
    }

    pub fn sni_context_menu(service: &str, object_path: &str, x: i32, y: i32) {
        if let Ok(conn) = Connection::new_session() {
            let proxy = conn.with_proxy(service, object_path, DBUS_TIMEOUT);
            let _: Result<(), _> =
                proxy.method_call("org.kde.StatusNotifierItem", "ContextMenu", (x, y));
        }
    }

    // ---- Brightness (PowerDevil D-Bus + /sys/class/backlight fallback) ----

    pub fn get_brightness_pct() -> Option<u8> {
        if let Ok(conn) = Connection::new_session() {
            let proxy = conn.with_proxy(
                "org.kde.Solid.PowerManagement",
                "/org/kde/Solid/PowerManagement/Actions/BrightnessControl",
                DBUS_TIMEOUT,
            );
            let cur: Result<(i32,), _> = proxy.method_call(
                "org.kde.Solid.PowerManagement.Actions.BrightnessControl",
                "brightness",
                (),
            );
            let max: Result<(i32,), _> = proxy.method_call(
                "org.kde.Solid.PowerManagement.Actions.BrightnessControl",
                "brightnessMax",
                (),
            );
            if let (Ok((c,)), Ok((m,))) = (cur, max) {
                if m > 0 {
                    return Some(((c as f64 / m as f64) * 100.0).round().clamp(0.0, 100.0) as u8);
                }
            }
        }
        let rd = std::fs::read_dir("/sys/class/backlight").ok()?;
        for entry in rd.flatten() {
            let p = entry.path();
            let cur: f64 = std::fs::read_to_string(p.join("brightness"))
                .ok()?
                .trim()
                .parse()
                .ok()?;
            let max: f64 = std::fs::read_to_string(p.join("max_brightness"))
                .ok()?
                .trim()
                .parse()
                .ok()?;
            if max > 0.0 {
                return Some(((cur / max) * 100.0).round().clamp(0.0, 100.0) as u8);
            }
        }
        None
    }

    pub fn set_brightness_pct(pct: u8) -> Option<u8> {
        let clamped = pct.clamp(5, 100);
        if let Ok(conn) = Connection::new_session() {
            let proxy = conn.with_proxy(
                "org.kde.Solid.PowerManagement",
                "/org/kde/Solid/PowerManagement/Actions/BrightnessControl",
                DBUS_TIMEOUT,
            );
            let max: Result<(i32,), _> = proxy.method_call(
                "org.kde.Solid.PowerManagement.Actions.BrightnessControl",
                "brightnessMax",
                (),
            );
            if let Ok((m,)) = max {
                if m > 0 {
                    let target = ((clamped as f64 / 100.0) * m as f64).round() as i32;
                    let _: Result<(), _> = proxy.method_call(
                        "org.kde.Solid.PowerManagement.Actions.BrightnessControl",
                        "setBrightness",
                        (target,),
                    );
                    return Some(clamped);
                }
            }
        }
        None
    }

    // ---- Network (nmcli) & Bluetooth (bluetoothctl) ----

    pub fn poll_network_status() -> NetworkStatus {
        let wifi_enabled = run_cmd_out("nmcli", &["radio", "wifi"])
            .map(|s| s.trim().eq_ignore_ascii_case("enabled"))
            .unwrap_or(false);
        let out = run_cmd_out("nmcli", &["-t", "-f", "TYPE,STATE,CONNECTION", "dev"])
            .unwrap_or_default();
        parse_nmcli_dev_status(&out, wifi_enabled)
    }

    pub fn scan_wifi_networks() -> Vec<WifiNetwork> {
        let out = run_cmd_out(
            "nmcli",
            &[
                "-t",
                "-f",
                "IN-USE,SIGNAL,SECURITY,SSID",
                "dev",
                "wifi",
                "list",
            ],
        )
        .unwrap_or_default();
        parse_nmcli_wifi_list(&out)
    }

    pub fn toggle_wifi(enable: bool) -> bool {
        let state = if enable { "on" } else { "off" };
        Command::new("nmcli")
            .args(["radio", "wifi", state])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    pub fn connect_wifi(ssid: &str) -> Result<(), String> {
        let status = Command::new("nmcli")
            .args(["dev", "wifi", "connect", ssid])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| e.to_string())?;
        if status.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&status.stderr).trim().to_string();
            Err(if err.is_empty() {
                "Gagal terhubung ke Wi-Fi".into()
            } else {
                err
            })
        }
    }

    pub fn poll_bluetooth_status() -> BluetoothStatus {
        let show = run_cmd_out("bluetoothctl", &["show"]).unwrap_or_default();
        let powered = parse_bluetoothctl_show(&show);
        if !powered {
            return BluetoothStatus {
                powered: false,
                connected_name: None,
                devices: Vec::new(),
            };
        }
        let all = run_cmd_out("bluetoothctl", &["devices"]).unwrap_or_default();
        let conn = run_cmd_out("bluetoothctl", &["devices", "Connected"]).unwrap_or_default();
        let devices = parse_bluetoothctl_devices(&all, &conn);
        let connected_name = devices.iter().find(|d| d.connected).map(|d| d.name.clone());
        BluetoothStatus {
            powered,
            connected_name,
            devices,
        }
    }

    pub fn toggle_bluetooth(enable: bool) -> bool {
        let state = if enable { "on" } else { "off" };
        Command::new("bluetoothctl")
            .args(["power", state])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    pub fn set_bt_device_connected(mac: &str, connect: bool) -> bool {
        let cmd = if connect { "connect" } else { "disconnect" };
        Command::new("bluetoothctl")
            .args([cmd, mac])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    pub fn set_master_volume_pct(pct: u8) -> Option<(f32, bool)> {
        let clamped = pct.min(100);
        let arg = format!("{clamped}%");
        let _ = run_cmd_out("wpctl", &["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", &arg]);
        crate::linux_sys::get_master_volume()
    }
}

#[cfg(target_os = "linux")]
#[allow(unused_imports)]
pub use imp::*;
