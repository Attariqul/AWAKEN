use crate::db::AppDatabase;
use crate::events::{AppEvent, EventBus};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenTimePoint {
    pub date_ymd: String,
    pub short_label: String,
    pub full_label: String,
    pub active_seconds: i64,
    pub top_app: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUsageItem {
    pub app_name: String,
    pub active_seconds: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScreenTimeSummary {
    pub total_14d_seconds: i64,
    pub today_seconds: i64,
    pub avg_daily_seconds: i64,
    pub delta_pct: f64,
    pub today_vs_avg_pct: f64,
    pub points: Vec<ScreenTimePoint>,
    pub top_apps_today: Vec<AppUsageItem>,
    pub top_apps_14d: Vec<AppUsageItem>,
}

pub fn format_duration_id(secs: i64) -> String {
    let total = secs.max(0);
    let hours = total / 3600;
    let mins = (total % 3600) / 60;
    if hours > 0 && mins > 0 {
        format!("{hours}j {mins}m")
    } else if hours > 0 {
        format!("{hours}j")
    } else {
        format!("{mins}m")
    }
}

pub fn friendly_process_name(exe_name: &str) -> String {
    let base = exe_name
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(exe_name)
        .trim();
    let lower = base.to_ascii_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    match stem {
        "code" | "code - insiders" => "VS Code".to_string(),
        "chrome" => "Chrome".to_string(),
        "msedge" => "Edge".to_string(),
        "firefox" => "Firefox".to_string(),
        "brave" => "Brave".to_string(),
        "spotify" => "Spotify".to_string(),
        "discord" => "Discord".to_string(),
        "windowsterminal" | "wt" => "Terminal".to_string(),
        "powershell" | "pwsh" | "cmd" => "Terminal".to_string(),
        "explorer" => "Explorer".to_string(),
        "whatsapp" | "whatsapp.root" => "WhatsApp".to_string(),
        "telegram" => "Telegram".to_string(),
        "winword" => "Word".to_string(),
        "excel" => "Excel".to_string(),
        "powerpnt" => "PowerPoint".to_string(),
        "notion" => "Notion".to_string(),
        "obsidian" => "Obsidian".to_string(),
        "figma" => "Figma".to_string(),
        "awaken-desktop" | "awaken" => "AWAKEN".to_string(),
        "devenv" => "Visual Studio".to_string(),
        "antigravity" => "Antigravity".to_string(),
        other if !other.is_empty() => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => "Lainnya".to_string(),
            }
        }
        _ => "Lainnya".to_string(),
    }
}

#[cfg(windows)]
pub fn sample_active_foreground_app(idle_threshold_ms: u32) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    unsafe {
        let mut lii = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if GetLastInputInfo(&mut lii) == 0 {
            return None;
        }
        let now_tick = GetTickCount();
        let idle_ms = now_tick.wrapping_sub(lii.dwTime);
        if idle_ms > idle_threshold_ms {
            return None;
        }

        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let Ok(proc_h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return None;
        };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            proc_h,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(proc_h);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        Some(friendly_process_name(&full))
    }
}

#[cfg(not(windows))]
pub fn sample_active_foreground_app(_idle_threshold_ms: u32) -> Option<String> {
    None
}

#[derive(Clone)]
pub struct ScreenTimeTracker {
    db: AppDatabase,
}

impl ScreenTimeTracker {
    pub fn new(db: AppDatabase) -> Self {
        Self { db }
    }

    pub fn start(&self, events: EventBus, stop_flag: Arc<AtomicBool>) {
        let db = self.db.clone();
        std::thread::Builder::new()
            .name("awaken-screen-time".into())
            .spawn(move || {
                let sample_every = Duration::from_secs(5);
                let flush_every = Duration::from_secs(30);
                let idle_limit_ms = 120_000u32;

                let mut pending_secs: i64 = 0;
                let mut pending_apps: HashMap<String, i64> = HashMap::new();
                let mut pending_date = Local::now().format("%Y-%m-%d").to_string();
                let mut last_flush = Instant::now();

                while !stop_flag.load(Ordering::Relaxed) {
                    std::thread::sleep(sample_every);
                    if stop_flag.load(Ordering::Relaxed) {
                        break;
                    }
                    let today = Local::now().format("%Y-%m-%d").to_string();
                    if today != pending_date && pending_secs > 0 {
                        let _ = db.add_screen_time(&pending_date, pending_secs, &pending_apps);
                        pending_secs = 0;
                        pending_apps.clear();
                        events.emit(AppEvent::DataChanged);
                        last_flush = Instant::now();
                    }
                    pending_date = today;

                    if let Some(app_name) = sample_active_foreground_app(idle_limit_ms) {
                        pending_secs += 5;
                        *pending_apps.entry(app_name).or_insert(0) += 5;
                    }

                    if last_flush.elapsed() >= flush_every && pending_secs > 0 {
                        let _ = db.add_screen_time(&pending_date, pending_secs, &pending_apps);
                        pending_secs = 0;
                        pending_apps.clear();
                        events.emit(AppEvent::DataChanged);
                        last_flush = Instant::now();
                    }
                }

                if pending_secs > 0 {
                    let _ = db.add_screen_time(&pending_date, pending_secs, &pending_apps);
                }
            })
            .ok();
    }
}
