use crate::models::{Alarm, IslandNotificationItem, MediaPrivacyStatus, NotchToastPayload};
use std::sync::{
    atomic::{AtomicIsize, Ordering},
    mpsc::{self, Receiver, Sender},
    Arc, Mutex,
};

#[cfg(windows)]
pub const WM_APP_EVENT: u32 = 0x8000 + 10; // WM_APP + 10
#[cfg(not(windows))]
pub const WM_APP_EVENT: u32 = 0x8000 + 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    ToggleExpand,
    ToggleConsole,
    SyncNow,
    OpenNotifications,
    SnoozeAlarm,
    DismissAlarm,
    OpenExplorer,
    ToggleTaskbar,
    OpenLauncher,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleTab {
    Dashboard,
    Finance,
    Habits,
    Alarms,
    Notifications,
    AiTokens,
    Sync,
    Settings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HudKind {
    Volume { pct: u8, muted: bool },
    Brightness { pct: u8 },
    Charger { plugged: bool, battery_pct: Option<u8> },
    AudioDevice { name: String, is_bluetooth: bool, battery_pct: Option<u8> },
}

#[derive(Debug, Clone)]
pub enum AppEvent {
    DataChanged,
    ScreenTimeUpdated,
    AiTokensUpdated,
    MediaPrivacyChanged(MediaPrivacyStatus),
    AlarmRing(Alarm),
    AlarmCleared(String),
    NotificationsUpdated(Vec<IslandNotificationItem>),
    NotchToast(NotchToastPayload),
    NotificationAccessChanged,
    NotificationRulesUpdated,
    RemoteAlarmDismissed(String),
    RemoteDataUpdated,
    Shortcut(ShortcutAction),
    SettingsChanged,
    TaskbarSettingsChanged,
    VolumeKeyPressed,
    DiscordJockie(crate::discord_jockie::DiscordJockieEvent),
    RequestExit,
}

struct SubSlot {
    tx: Mutex<Option<Sender<AppEvent>>>,
    hwnd: AtomicIsize,
}

impl SubSlot {
    fn new() -> Self {
        Self {
            tx: Mutex::new(None),
            hwnd: AtomicIsize::new(0),
        }
    }

    fn send(&self, event: &AppEvent) {
        let delivered = if let Ok(guard) = self.tx.lock() {
            if let Some(ref tx) = *guard {
                tx.send(event.clone()).is_ok()
            } else {
                false
            }
        } else {
            false
        };
        if delivered {
            let h = self.hwnd.load(Ordering::SeqCst);
            if h != 0 {
                post_wake(h);
            }
        }
    }
}

struct EventBusInner {
    island: SubSlot,
    console: SubSlot,
    taskbar: SubSlot,
    explorer: SubSlot,
}

#[derive(Clone)]
pub struct EventBus {
    inner: Arc<EventBusInner>,
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl EventBus {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(EventBusInner {
                island: SubSlot::new(),
                console: SubSlot::new(),
                taskbar: SubSlot::new(),
                explorer: SubSlot::new(),
            }),
        }
    }

    pub fn subscribe_island(&self) -> Receiver<AppEvent> {
        let (tx, rx) = mpsc::channel();
        if let Ok(mut g) = self.inner.island.tx.lock() {
            *g = Some(tx);
        }
        rx
    }

    pub fn set_island_hwnd(&self, hwnd: isize) {
        self.inner.island.hwnd.store(hwnd, Ordering::SeqCst);
    }

    pub fn subscribe_console(&self) -> Receiver<AppEvent> {
        let (tx, rx) = mpsc::channel();
        if let Ok(mut g) = self.inner.console.tx.lock() {
            *g = Some(tx);
        }
        rx
    }

    pub fn set_console_hwnd(&self, hwnd: isize) {
        self.inner.console.hwnd.store(hwnd, Ordering::SeqCst);
    }

    pub fn unsubscribe_console(&self) {
        self.inner.console.hwnd.store(0, Ordering::SeqCst);
        if let Ok(mut g) = self.inner.console.tx.lock() {
            *g = None;
        }
    }

    pub fn subscribe_taskbar(&self) -> Receiver<AppEvent> {
        let (tx, rx) = mpsc::channel();
        if let Ok(mut g) = self.inner.taskbar.tx.lock() {
            *g = Some(tx);
        }
        rx
    }

    pub fn set_taskbar_hwnd(&self, hwnd: isize) {
        self.inner.taskbar.hwnd.store(hwnd, Ordering::SeqCst);
    }

    pub fn unsubscribe_taskbar(&self) {
        self.inner.taskbar.hwnd.store(0, Ordering::SeqCst);
        if let Ok(mut g) = self.inner.taskbar.tx.lock() {
            *g = None;
        }
    }

    pub fn subscribe_explorer(&self) -> Receiver<AppEvent> {
        let (tx, rx) = mpsc::channel();
        if let Ok(mut g) = self.inner.explorer.tx.lock() {
            *g = Some(tx);
        }
        rx
    }

    pub fn set_explorer_hwnd(&self, hwnd: isize) {
        self.inner.explorer.hwnd.store(hwnd, Ordering::SeqCst);
    }

    pub fn unsubscribe_explorer(&self) {
        self.inner.explorer.hwnd.store(0, Ordering::SeqCst);
        if let Ok(mut g) = self.inner.explorer.tx.lock() {
            *g = None;
        }
    }

    pub fn emit(&self, event: AppEvent) {
        self.inner.island.send(&event);
        self.inner.console.send(&event);
        self.inner.taskbar.send(&event);
        self.inner.explorer.send(&event);
    }
}

#[cfg(windows)]
fn post_wake(hwnd_raw: isize) {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;
    unsafe {
        let _ = PostMessageW(hwnd_raw as *mut c_void as HWND, WM_APP_EVENT, 0 as WPARAM, 0 as LPARAM);
    }
}

#[cfg(not(windows))]
fn post_wake(_hwnd_raw: isize) {}
