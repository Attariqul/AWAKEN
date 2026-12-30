use crate::events::{AppEvent, EventBus, ShortcutAction};
use crate::win_sys::is_windows_shell_overlay_class;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Arc;

static ALARM_RINGING_FLAG: AtomicBool = AtomicBool::new(false);
static CTRL_PLUS_HELD: AtomicBool = AtomicBool::new(false);
static HUD_OSD_ENABLED: AtomicBool = AtomicBool::new(true);
static HOOK_MSG_HWND: AtomicIsize = AtomicIsize::new(0);
static MAIN_APP_HWND: AtomicIsize = AtomicIsize::new(0);
static CONSOLE_APP_HWND: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_APP_HWND: AtomicIsize = AtomicIsize::new(0);
static EXPLORER_APP_HWND: AtomicIsize = AtomicIsize::new(0);
static LAUNCHER_APP_HWND: AtomicIsize = AtomicIsize::new(0);
static START_MENU_APP_HWND: AtomicIsize = AtomicIsize::new(0);

#[cfg(windows)]
const WM_ALARM_CTRL_PLUS: u32 = 0x8000 + 201; // WM_APP + 201
#[cfg(windows)]
const WM_VOL_HUD_EVENT: u32 = 0x8000 + 202; // WM_APP + 202
#[cfg(windows)]
const LLKHF_INJECTED: u32 = 0x0000_0010;

#[cfg(windows)]
const HOTKEY_TOGGLE_EXPAND: i32 = 1001;
#[cfg(windows)]
const HOTKEY_TOGGLE_MODE: i32 = 1002;
#[cfg(windows)]
const HOTKEY_SYNC_NOW: i32 = 1003;
#[cfg(windows)]
const HOTKEY_NOTIFICATIONS: i32 = 1004;
#[cfg(windows)]
const HOTKEY_SNOOZE: i32 = 1005;
#[cfg(windows)]
const HOTKEY_OPEN_EXPLORER: i32 = 1006;
#[cfg(windows)]
const HOTKEY_TOGGLE_TASKBAR: i32 = 1007;
#[cfg(windows)]
const HOTKEY_OPEN_LAUNCHER: i32 = 1008;

pub fn set_alarm_ringing_flag(ringing: bool) {
    ALARM_RINGING_FLAG.store(ringing, Ordering::SeqCst);
    CTRL_PLUS_HELD.store(false, Ordering::SeqCst);
}

pub fn set_hud_osd_enabled(enabled: bool) {
    HUD_OSD_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn register_main_hwnd(hwnd_raw: isize) {
    MAIN_APP_HWND.store(hwnd_raw, Ordering::SeqCst);
}

pub fn register_console_hwnd(hwnd_raw: isize) {
    CONSOLE_APP_HWND.store(hwnd_raw, Ordering::SeqCst);
}

pub fn register_taskbar_hwnd(hwnd_raw: isize) {
    TASKBAR_APP_HWND.store(hwnd_raw, Ordering::SeqCst);
}

pub fn register_explorer_hwnd(hwnd_raw: isize) {
    EXPLORER_APP_HWND.store(hwnd_raw, Ordering::SeqCst);
}

pub fn register_launcher_hwnd(hwnd_raw: isize) {
    LAUNCHER_APP_HWND.store(hwnd_raw, Ordering::SeqCst);
}

pub fn register_start_menu_hwnd(hwnd_raw: isize) {
    START_MENU_APP_HWND.store(hwnd_raw, Ordering::SeqCst);
}

fn is_own_hwnd(raw: isize) -> bool {
    raw != 0
        && (raw == MAIN_APP_HWND.load(Ordering::SeqCst)
            || raw == CONSOLE_APP_HWND.load(Ordering::SeqCst)
            || raw == TASKBAR_APP_HWND.load(Ordering::SeqCst)
            || raw == EXPLORER_APP_HWND.load(Ordering::SeqCst)
            || raw == LAUNCHER_APP_HWND.load(Ordering::SeqCst)
            || raw == START_MENU_APP_HWND.load(Ordering::SeqCst))
}

pub fn start_shortcut_thread(events: EventBus, stop_flag: Arc<AtomicBool>) {
    #[cfg(windows)]
    {
        std::thread::spawn(move || run_win32_hotkey_loop(events, stop_flag));
    }
    #[cfg(not(windows))]
    {
        let _ = (events, stop_flag);
    }
}

pub fn stop_shortcut_thread() {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_QUIT};
        let h = HOOK_MSG_HWND.load(Ordering::SeqCst);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(HWND(h as *mut c_void), WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }
}

pub fn is_fullscreen_or_busy_active() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        };
        use windows::Win32::UI::Shell::{
            SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE,
            QUNS_RUNNING_D3D_FULL_SCREEN,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GetClassNameW, GetForegroundWindow, GetWindowRect, IsIconic, IsWindowVisible,
        };
        use windows::Win32::Foundation::RECT;

        let fg = GetForegroundWindow();
        if !fg.0.is_null() && is_own_hwnd(fg.0 as isize) {
            return false;
        }

        if let Ok(state) = SHQueryUserNotificationState() {
            if state == QUNS_BUSY
                || state == QUNS_RUNNING_D3D_FULL_SCREEN
                || state == QUNS_PRESENTATION_MODE
            {
                return true;
            }
        }

        if !fg.0.is_null() && IsWindowVisible(fg).as_bool() && !IsIconic(fg).as_bool() {
            let mut cls_buf = [0u16; 128];
            let cls_len = GetClassNameW(fg, &mut cls_buf);
            let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
            if !is_windows_shell_overlay_class(&cls) {
                let mut win_rect = RECT::default();
                let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetWindowRect(fg, &mut win_rect).is_ok()
                    && GetMonitorInfoW(mon, &mut mi).as_bool()
                {
                    if win_rect.left <= mi.rcMonitor.left
                        && win_rect.top <= mi.rcMonitor.top
                        && win_rect.right >= mi.rcMonitor.right
                        && win_rect.bottom >= mi.rcMonitor.bottom
                    {
                        return true;
                    }
                }
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
fn should_suppress_shortcuts() -> bool {
    if is_fullscreen_or_busy_active() {
        return true;
    }
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        };

        let fg = GetForegroundWindow();
        if !fg.0.is_null() && is_own_hwnd(fg.0 as isize) {
            return false;
        }
        if !fg.0.is_null() && IsWindowVisible(fg).as_bool() && !IsIconic(fg).as_bool() {
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(fg, Some(&mut pid));
            if let Some(base) = crate::win_sys::process_basename_from_pid(pid) {
                let lower = base.to_ascii_lowercase();
                const BLOCKED_OFFICE: [&str; 13] = [
                    "winword.exe",
                    "excel.exe",
                    "powerpnt.exe",
                    "outlook.exe",
                    "onenote.exe",
                    "msaccess.exe",
                    "mspub.exe",
                    "visio.exe",
                    "olk.exe",
                    "soffice.bin",
                    "wps.exe",
                    "et.exe",
                    "wpp.exe",
                ];
                if BLOCKED_OFFICE.contains(&lower.as_str()) {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(windows)]
unsafe extern "system" fn low_level_keyboard_proc(
    n_code: i32,
    w_param: windows::Win32::Foundation::WPARAM,
    l_param: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use std::ffi::c_void;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_ADD, VK_CONTROL, VK_OEM_PLUS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, PostMessageW, HHOOK, KBDLLHOOKSTRUCT, WM_KEYDOWN, WM_KEYUP,
        WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    if n_code >= 0 {
        let kbd = &*(l_param.0 as *const KBDLLHOOKSTRUCT);
        if (kbd.flags.0 & LLKHF_INJECTED) == 0 {
            let wp = w_param.0 as u32;
            if HUD_OSD_ENABLED.load(Ordering::Relaxed)
                && (wp == WM_KEYDOWN || wp == WM_SYSKEYDOWN)
                && matches!(kbd.vkCode, 0xAD | 0xAE | 0xAF)
            {
                let msg_hwnd = HOOK_MSG_HWND.load(Ordering::SeqCst);
                if msg_hwnd != 0 {
                    let _ = PostMessageW(
                        HWND(msg_hwnd as *mut c_void),
                        WM_VOL_HUD_EVENT,
                        WPARAM(kbd.vkCode as usize),
                        LPARAM(0),
                    );
                }
            }
            if ALARM_RINGING_FLAG.load(Ordering::SeqCst) {
                let is_plus_key = kbd.vkCode == VK_OEM_PLUS.0 as u32 || kbd.vkCode == VK_ADD.0 as u32;
                if is_plus_key {
                    if wp == WM_KEYUP || wp == WM_SYSKEYUP {
                        CTRL_PLUS_HELD.store(false, Ordering::SeqCst);
                    } else if wp == WM_KEYDOWN || wp == WM_SYSKEYDOWN {
                        let ctrl_down = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                        if ctrl_down && !CTRL_PLUS_HELD.swap(true, Ordering::SeqCst) {
                            let msg_hwnd = HOOK_MSG_HWND.load(Ordering::SeqCst);
                            if msg_hwnd != 0 {
                                let _ = PostMessageW(
                                    HWND(msg_hwnd as *mut c_void),
                                    WM_ALARM_CTRL_PLUS,
                                    WPARAM(0),
                                    LPARAM(0),
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    CallNextHookEx(HHOOK::default(), n_code, w_param, l_param)
}

#[cfg(windows)]
fn run_win32_hotkey_loop(events: EventBus, stop_flag: Arc<AtomicBool>) {
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, RegisterClassW,
        SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, MSG, WH_KEYBOARD_LL, WM_HOTKEY,
        WNDCLASSW,
    };

    unsafe {
        let h_inst = GetModuleHandleW(None).unwrap_or_default();
        let cls_name: Vec<u16> = "AwakenHotkeySinkClass\0".encode_utf16().collect();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(hotkey_wnd_proc),
            hInstance: h_inst.into(),
            lpszClassName: windows::core::PCWSTR(cls_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let msg_hwnd = CreateWindowExW(
            Default::default(),
            windows::core::PCWSTR(cls_name.as_ptr()),
            windows::core::PCWSTR(cls_name.as_ptr()),
            Default::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            h_inst,
            None,
        )
        .unwrap_or_default();

        if msg_hwnd.0.is_null() {
            return;
        }
        HOOK_MSG_HWND.store(msg_hwnd.0 as isize, Ordering::SeqCst);

        let mods = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_NOREPEAT.0);
        let _ = RegisterHotKey(msg_hwnd, HOTKEY_TOGGLE_EXPAND, mods, b'I' as u32);
        let _ = RegisterHotKey(msg_hwnd, HOTKEY_TOGGLE_MODE, mods, b'W' as u32);
        let _ = RegisterHotKey(msg_hwnd, HOTKEY_SYNC_NOW, mods, b'S' as u32);
        let _ = RegisterHotKey(msg_hwnd, HOTKEY_NOTIFICATIONS, mods, b'N' as u32);
        let _ = RegisterHotKey(msg_hwnd, HOTKEY_SNOOZE, mods, b'Z' as u32);
        let _ = RegisterHotKey(msg_hwnd, HOTKEY_OPEN_EXPLORER, mods, b'E' as u32);
        let _ = RegisterHotKey(msg_hwnd, HOTKEY_TOGGLE_TASKBAR, mods, b'T' as u32);
        let alt_only = HOT_KEY_MODIFIERS(MOD_ALT.0 | MOD_NOREPEAT.0);
        let _ = RegisterHotKey(msg_hwnd, HOTKEY_OPEN_LAUNCHER, alt_only, 0x20);

        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), h_inst, 0).ok();

        let mut msg = MSG::default();
        while !stop_flag.load(Ordering::SeqCst) && GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                if !should_suppress_shortcuts() {
                    let action = match msg.wParam.0 as i32 {
                        HOTKEY_TOGGLE_EXPAND => Some(ShortcutAction::ToggleExpand),
                        HOTKEY_TOGGLE_MODE => Some(ShortcutAction::ToggleConsole),
                        HOTKEY_SYNC_NOW => Some(ShortcutAction::SyncNow),
                        HOTKEY_NOTIFICATIONS => Some(ShortcutAction::OpenNotifications),
                        HOTKEY_SNOOZE => Some(ShortcutAction::SnoozeAlarm),
                        HOTKEY_OPEN_EXPLORER => Some(ShortcutAction::OpenExplorer),
                        HOTKEY_TOGGLE_TASKBAR => Some(ShortcutAction::ToggleTaskbar),
                        HOTKEY_OPEN_LAUNCHER => Some(ShortcutAction::OpenLauncher),
                        _ => None,
                    };
                    if let Some(act) = action {
                        events.emit(AppEvent::Shortcut(act));
                    }
                }
            } else if msg.message == WM_ALARM_CTRL_PLUS {
                if ALARM_RINGING_FLAG.load(Ordering::SeqCst) && !should_suppress_shortcuts() {
                    events.emit(AppEvent::Shortcut(ShortcutAction::DismissAlarm));
                }
            } else if msg.message == WM_VOL_HUD_EVENT {
                if HUD_OSD_ENABLED.load(Ordering::Relaxed) {
                    let _ = crate::win_sys::suppress_legacy_osd_window();
                    events.emit(AppEvent::VolumeKeyPressed);
                }
            } else {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        if let Some(h) = hook {
            let _ = UnhookWindowsHookEx(h);
        }
        let _ = UnregisterHotKey(msg_hwnd, HOTKEY_TOGGLE_EXPAND);
        let _ = UnregisterHotKey(msg_hwnd, HOTKEY_TOGGLE_MODE);
        let _ = UnregisterHotKey(msg_hwnd, HOTKEY_SYNC_NOW);
        let _ = UnregisterHotKey(msg_hwnd, HOTKEY_NOTIFICATIONS);
        let _ = UnregisterHotKey(msg_hwnd, HOTKEY_SNOOZE);
        let _ = UnregisterHotKey(msg_hwnd, HOTKEY_OPEN_EXPLORER);
        let _ = UnregisterHotKey(msg_hwnd, HOTKEY_TOGGLE_TASKBAR);
        let _ = UnregisterHotKey(msg_hwnd, HOTKEY_OPEN_LAUNCHER);
        let _ = DestroyWindow(msg_hwnd);
        HOOK_MSG_HWND.store(0, Ordering::SeqCst);
    }
}

#[cfg(windows)]
unsafe extern "system" fn hotkey_wnd_proc(
    hwnd: windows::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    windows::Win32::UI::WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam)
}
