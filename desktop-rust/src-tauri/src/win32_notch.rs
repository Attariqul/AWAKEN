use crate::models::NotchHitRect;
use std::ffi::c_void;
use std::sync::{
    atomic::{AtomicBool, AtomicIsize, Ordering},
    Arc, Mutex,
};
use tauri::{AppHandle, Emitter, Manager, Size, WebviewWindow};

#[cfg(windows)]
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY},
    System::LibraryLoader::GetModuleHandleW,
    System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION},
    UI::HiDpi::GetDpiForWindow,
    UI::Input::KeyboardAndMouse::{GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VK_ADD, VK_CONTROL, VK_OEM_PLUS},
    UI::Shell::{SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN},
    UI::WindowsAndMessaging::{
        CallNextHookEx, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClassNameW,
        GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowLongPtrW, GetWindowRect,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, RegisterClassW,
        SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW,
        TranslateMessage, UnhookWindowsHookEx, GWL_EXSTYLE, HHOOK, HWND_NOTOPMOST,
        HWND_TOPMOST, KBDLLHOOKSTRUCT, MSG, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_SHOWWINDOW, WH_KEYBOARD_LL, WM_APP, WM_HOTKEY, WM_KEYDOWN, WM_KEYUP,
        WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    },
};

pub const NOTCH_CANVAS_W: f64 = 620.0;
pub const NOTCH_CANVAS_H: f64 = 400.0;

static ALARM_RINGING_FLAG: AtomicBool = AtomicBool::new(false);
static CTRL_PLUS_HELD: AtomicBool = AtomicBool::new(false);
static HOOK_MSG_HWND: AtomicIsize = AtomicIsize::new(0);
static MAIN_APP_HWND: AtomicIsize = AtomicIsize::new(0);

#[cfg(windows)]
const WM_ALARM_CTRL_PLUS: u32 = WM_APP + 201;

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

#[derive(Clone)]
pub struct NotchController {
    pub in_notch_mode: Arc<AtomicBool>,
    pub force_exit: Arc<AtomicBool>,
    pub hit_rect: Arc<Mutex<NotchHitRect>>,
    pub normal_bounds: Arc<Mutex<Option<(i32, i32, u32, u32)>>>,
    last_ignore_cursor: Arc<AtomicBool>,
    last_hover_state: Arc<AtomicBool>,
}

impl NotchController {
    pub fn new() -> Self {
        Self {
            in_notch_mode: Arc::new(AtomicBool::new(true)),
            force_exit: Arc::new(AtomicBool::new(false)),
            hit_rect: Arc::new(Mutex::new(NotchHitRect {
                left: (NOTCH_CANVAS_W - 300.0) / 2.0,
                top: 0.0,
                width: 300.0,
                height: 36.0,
            })),
            normal_bounds: Arc::new(Mutex::new(None)),
            last_ignore_cursor: Arc::new(AtomicBool::new(false)),
            last_hover_state: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn update_hit_rect(&self, rect: NotchHitRect) {
        if let Ok(mut g) = self.hit_rect.lock() {
            *g = rect;
        }
    }

    pub fn enter_notch_mode(&self, window: &WebviewWindow) -> Result<(), String> {
        if !self.in_notch_mode.load(Ordering::SeqCst) {
            if let (Ok(pos), Ok(size)) = (window.outer_position(), window.outer_size()) {
                if size.width >= 600 && size.height >= 420 {
                    if let Ok(mut g) = self.normal_bounds.lock() {
                        *g = Some((pos.x, pos.y, size.width, size.height));
                    }
                }
            }
        }

        self.in_notch_mode.store(true, Ordering::SeqCst);
        self.last_hover_state.store(false, Ordering::SeqCst);
        self.last_ignore_cursor.store(false, Ordering::SeqCst);
        let _ = window.set_skip_taskbar(true);
        let _ = window.set_resizable(false);

        position_flush_top_center(window)?;
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.app_handle().emit("awaken://window-mode-changed", "notch");
        Ok(())
    }

    pub fn enter_full_window_mode(&self, window: &WebviewWindow) -> Result<(), String> {
        self.in_notch_mode.store(false, Ordering::SeqCst);
        self.last_hover_state.store(false, Ordering::SeqCst);
        self.last_ignore_cursor.store(false, Ordering::SeqCst);
        let _ = window.set_ignore_cursor_events(false);
        let _ = window.set_skip_taskbar(false);
        let _ = window.set_resizable(true);

        restore_normal_window(window, &self.normal_bounds)?;
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _ = window.app_handle().emit("awaken://window-mode-changed", "full");
        Ok(())
    }

    pub fn toggle_window_mode(&self, window: &WebviewWindow) -> Result<(), String> {
        if self.in_notch_mode.load(Ordering::SeqCst) {
            self.enter_full_window_mode(window)
        } else {
            self.enter_notch_mode(window)
        }
    }

    pub fn start_cursor_tracker(&self, app: AppHandle) {
        let ctrl = self.clone();
        std::thread::spawn(move || {
            let mut hover_active = false;
            let mut outside_streak: u8 = 0;

            loop {
                std::thread::sleep(std::time::Duration::from_millis(16));
                if ctrl.force_exit.load(Ordering::SeqCst) {
                    break;
                }
                if !ctrl.in_notch_mode.load(Ordering::SeqCst) {
                    hover_active = false;
                    outside_streak = 0;
                    continue;
                }
                let Some(window) = app.get_webview_window("main") else {
                    continue;
                };
                #[cfg(windows)]
                {
                    let raw_inside = is_cursor_inside_notch(&window, &ctrl.hit_rect, hover_active);
                    let effective_inside = if raw_inside {
                        outside_streak = 0;
                        hover_active = true;
                        true
                    } else if hover_active {
                        outside_streak = outside_streak.saturating_add(1);
                        // Grace 3 tick (~48ms) mencegah flicker saat notch sedang berekspansi dari compact -> peek
                        if outside_streak >= 3 {
                            hover_active = false;
                            false
                        } else {
                            true
                        }
                    } else {
                        false
                    };

                    // Kirim event hover terlebih dahulu ke WebView2 agar frame pertama animasi spring
                    // langsung berjalan tanpa tertahan sinkronisasi SetWindowLongPtrW di main thread.
                    if ctrl.last_hover_state.swap(effective_inside, Ordering::SeqCst) != effective_inside {
                        let _ = app.emit("awaken://notch-hover", effective_inside);
                    }
                    let should_ignore = !effective_inside;
                    if ctrl.last_ignore_cursor.swap(should_ignore, Ordering::SeqCst) != should_ignore {
                        let _ = window.set_ignore_cursor_events(should_ignore);
                    }
                }
            }
        });
    }

    pub fn start_shortcut_thread(&self, app: AppHandle) {
        #[cfg(windows)]
        {
            std::thread::spawn(move || run_win32_hotkey_loop(app));
        }
        #[cfg(not(windows))]
        let _ = app;
    }
}

pub fn set_alarm_ringing_flag(ringing: bool) {
    ALARM_RINGING_FLAG.store(ringing, Ordering::SeqCst);
    CTRL_PLUS_HELD.store(false, Ordering::SeqCst);
}

pub fn register_main_hwnd(window: &WebviewWindow) {
    #[cfg(windows)]
    if let Ok(h) = window.hwnd() {
        MAIN_APP_HWND.store(h.0 as isize, Ordering::SeqCst);
    }
    #[cfg(not(windows))]
    let _ = window;
}

fn position_flush_top_center(window: &WebviewWindow) -> Result<(), String> {
    #[cfg(windows)]
    {
        let raw_hwnd = window.hwnd().map_err(|e| e.to_string())?;
        let hwnd = HWND(raw_hwnd.0 as *mut c_void);
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(
                hwnd,
                GWL_EXSTYLE,
                ex | (WS_EX_TOPMOST.0 as isize) | (WS_EX_TOOLWINDOW.0 as isize),
            );
            let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(mon, &mut mi).as_bool() {
                let dpi = GetDpiForWindow(hwnd);
                let scale = if dpi > 0 { dpi as f64 / 96.0 } else { 1.0 };
                let w_px = (NOTCH_CANVAS_W * scale).round() as i32;
                let h_px = (NOTCH_CANVAS_H * scale).round() as i32;
                let mon_w = mi.rcMonitor.right - mi.rcMonitor.left;
                let x_px = mi.rcMonitor.left + (mon_w - w_px) / 2;
                // Directly flush at y = monitor top edge (0px gap!)
                let y_px = mi.rcMonitor.top;
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    x_px,
                    y_px,
                    w_px,
                    h_px,
                    SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                return Ok(());
            }
        }
    }
    let _ = window.set_size(Size::Logical(tauri::LogicalSize::new(
        NOTCH_CANVAS_W,
        NOTCH_CANVAS_H,
    )));
    Ok(())
}

fn restore_normal_window(
    window: &WebviewWindow,
    saved: &Arc<Mutex<Option<(i32, i32, u32, u32)>>>,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        let raw_hwnd = window.hwnd().map_err(|e| e.to_string())?;
        let hwnd = HWND(raw_hwnd.0 as *mut c_void);
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(
                hwnd,
                GWL_EXSTYLE,
                ex & !(WS_EX_TOPMOST.0 as isize) & !(WS_EX_TOOLWINDOW.0 as isize),
            );

            let mut target_bounds: Option<(i32, i32, i32, i32)> =
                saved.lock().ok().and_then(|g| *g).map(|(x, y, w, h)| (x, y, w as i32, h as i32));

            if target_bounds.is_none() {
                let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(mon, &mut mi).as_bool() {
                    let dpi = GetDpiForWindow(hwnd);
                    let scale = if dpi > 0 { dpi as f64 / 96.0 } else { 1.0 };
                    let w_px = (1280.0 * scale).round() as i32;
                    let h_px = (720.0 * scale).round() as i32;
                    let work_w = mi.rcWork.right - mi.rcWork.left;
                    let work_h = mi.rcWork.bottom - mi.rcWork.top;
                    let x = mi.rcWork.left + ((work_w - w_px) / 2).max(0);
                    let y = mi.rcWork.top + ((work_h - h_px) / 2).max(0);
                    target_bounds = Some((x, y, w_px, h_px));
                }
            }

            if let Some((x, y, w_px, h_px)) = target_bounds {
                let _ = SetWindowPos(
                    hwnd,
                    HWND_NOTOPMOST,
                    x,
                    y,
                    w_px,
                    h_px,
                    SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                );
                return Ok(());
            }

            let _ = SetWindowPos(
                hwnd,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
            );
        }
    }

    let _ = window.set_size(Size::Logical(tauri::LogicalSize::new(1280.0, 720.0)));
    let _ = window.center();
    Ok(())
}

#[cfg(windows)]
fn is_cursor_inside_notch(
    window: &WebviewWindow,
    rect_lock: &Arc<Mutex<NotchHitRect>>,
    currently_hovered: bool,
) -> bool {
    let Ok(raw_hwnd) = window.hwnd() else {
        return false;
    };
    let hwnd = HWND(raw_hwnd.0 as *mut c_void);
    let hit = rect_lock.lock().map(|g| *g).unwrap_or(NotchHitRect {
        left: 136.0,
        top: 0.0,
        width: 248.0,
        height: 36.0,
    });

    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_err() {
            return false;
        }
        let mut win_rect = RECT::default();
        if GetWindowRect(hwnd, &mut win_rect).is_err() {
            return false;
        }
        let dpi = GetDpiForWindow(hwnd);
        let scale = if dpi > 0 { dpi as f64 / 96.0 } else { 1.0 };

        let lx = (pt.x - win_rect.left) as f64 / scale;
        let ly = (pt.y - win_rect.top) as f64 / scale;

        // Hysteresis spasial: zona keluar sedikit lebih lega daripada zona masuk
        // agar tepi notch tidak bergetar (bounce) ketika kursor menyentuh pinggiran notch idle.
        let pad_x = if currently_hovered { 14.0 } else { 6.0 };
        let pad_y = if currently_hovered { 10.0 } else { 3.0 };

        lx >= (hit.left - pad_x)
            && lx <= (hit.left + hit.width + pad_x)
            && ly >= 0.0
            && ly <= (hit.top + hit.height + pad_y)
    }
}

#[cfg(windows)]
unsafe extern "system" fn low_level_keyboard_proc(n_code: i32, w_param: WPARAM, l_param: LPARAM) -> LRESULT {
    if n_code >= 0 && ALARM_RINGING_FLAG.load(Ordering::SeqCst) {
        let kbd = &*(l_param.0 as *const KBDLLHOOKSTRUCT);
        let is_plus_key = kbd.vkCode == VK_OEM_PLUS.0 as u32 || kbd.vkCode == VK_ADD.0 as u32;
        if is_plus_key {
            let wp = w_param.0 as u32;
            if wp == WM_KEYUP || wp == WM_SYSKEYUP {
                CTRL_PLUS_HELD.store(false, Ordering::SeqCst);
            } else if wp == WM_KEYDOWN || wp == WM_SYSKEYDOWN {
                let ctrl_down = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                if ctrl_down && !should_suppress_shortcuts() && !CTRL_PLUS_HELD.swap(true, Ordering::SeqCst) {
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
    CallNextHookEx(HHOOK::default(), n_code, w_param, l_param)
}

pub fn is_fullscreen_or_busy_active() -> bool {
    #[cfg(windows)]
    unsafe {
        let fg = GetForegroundWindow();
        let main_hwnd = MAIN_APP_HWND.load(Ordering::SeqCst);
        if main_hwnd != 0 && fg.0 as isize == main_hwnd {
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
            let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]).to_lowercase();
            let is_shell = matches!(
                cls.as_str(),
                "shell_traywnd" | "shell_secondarytraywnd" | "progman" | "workerw"
            );
            if !is_shell {
                let mut win_rect = RECT::default();
                let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetWindowRect(fg, &mut win_rect).is_ok() && GetMonitorInfoW(mon, &mut mi).as_bool() {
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
        let fg = GetForegroundWindow();
        let main_hwnd = MAIN_APP_HWND.load(Ordering::SeqCst);
        if main_hwnd != 0 && fg.0 as isize == main_hwnd {
            return false;
        }
        if !fg.0.is_null() && IsWindowVisible(fg).as_bool() && !IsIconic(fg).as_bool() {
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(fg, Some(&mut pid));
            if pid != 0 {
                if let Ok(proc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                    let mut path_buf = [0u16; 512];
                    let mut len = path_buf.len() as u32;
                    let ok = QueryFullProcessImageNameW(
                        proc,
                        PROCESS_NAME_WIN32,
                        windows::core::PWSTR(path_buf.as_mut_ptr()),
                        &mut len,
                    )
                    .is_ok();
                    let _ = windows::Win32::Foundation::CloseHandle(proc);
                    if ok {
                        let full = String::from_utf16_lossy(&path_buf[..len as usize]).to_lowercase();
                        let base = full.rsplit(['\\', '/']).next().unwrap_or("");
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
                        if BLOCKED_OFFICE.contains(&base) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}

#[cfg(windows)]
fn run_win32_hotkey_loop(app: AppHandle) {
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

        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), h_inst, 0).ok();

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                if !should_suppress_shortcuts() {
                    let action = match msg.wParam.0 as i32 {
                        HOTKEY_TOGGLE_EXPAND => Some("toggle_island_expand"),
                        HOTKEY_TOGGLE_MODE => Some("toggle_window_mode"),
                        HOTKEY_SYNC_NOW => Some("sync_now"),
                        HOTKEY_NOTIFICATIONS => Some("open_notifications"),
                        HOTKEY_SNOOZE => Some("snooze_alarm"),
                        _ => None,
                    };
                    if let Some(act) = action {
                        let _ = app.emit("awaken://shortcut", act);
                    }
                }
            } else if msg.message == WM_ALARM_CTRL_PLUS {
                if ALARM_RINGING_FLAG.load(Ordering::SeqCst) && !should_suppress_shortcuts() {
                    let _ = app.emit("awaken://shortcut", "dismiss_alarm");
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
    }
}

#[cfg(windows)]
unsafe extern "system" fn hotkey_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
