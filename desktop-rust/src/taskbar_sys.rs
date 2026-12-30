use crate::win_sys::MonitorRect;
use std::collections::{HashMap, HashSet};
use tiny_skia::Pixmap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppBarRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl AppBarRect {
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(1)
    }

    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(1)
    }
}

pub fn compute_appbar_rect(mon: MonitorRect, height_px: i32) -> AppBarRect {
    let h = height_px.clamp(32, 96).min((mon.bottom - mon.top).max(32));
    AppBarRect {
        left: mon.left,
        top: mon.bottom - h,
        right: mon.right,
        bottom: mon.bottom,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningWindow {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    pub exe_path: String,
    pub app_key: String,
    pub is_minimized: bool,
    pub is_active: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskbarItem {
    pub app_key: String,
    pub display_name: String,
    pub exe_path: String,
    pub pinned: bool,
    pub windows: Vec<RunningWindow>,
    pub active: bool,
}

pub fn normalize_app_key(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with("awaken:") {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.replace('/', "\\").to_ascii_lowercase()
    }
}

pub fn display_name_from_app_key(app_key: &str, fallback_title: Option<&str>) -> String {
    match app_key {
        "awaken:console" => return "AWAKEN".to_string(),
        "awaken:explorer" => return "File Explorer".to_string(),
        _ => {}
    }
    let stem = app_key
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(app_key)
        .trim_end_matches(".exe")
        .trim();
    if !stem.is_empty() {
        let mut chars = stem.chars();
        if let Some(first) = chars.next() {
            return format!("{}{}", first.to_uppercase(), chars.as_str());
        }
    }
    fallback_title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Aplikasi")
        .to_string()
}

pub fn group_taskbar_items(pinned: &[String], running: &[RunningWindow]) -> Vec<TaskbarItem> {
    let mut items: Vec<TaskbarItem> = Vec::new();
    let mut key_to_idx: HashMap<String, usize> = HashMap::new();
    let mut seen_pinned: HashSet<String> = HashSet::new();

    for p in pinned {
        let key = normalize_app_key(p);
        if key.is_empty() || !seen_pinned.insert(key.clone()) {
            continue;
        }
        let exe_path = if key.starts_with("awaken:") {
            String::new()
        } else {
            p.trim().to_string()
        };
        key_to_idx.insert(key.clone(), items.len());
        items.push(TaskbarItem {
            display_name: display_name_from_app_key(&key, None),
            app_key: key,
            exe_path,
            pinned: true,
            windows: Vec::new(),
            active: false,
        });
    }

    for win in running {
        let key = normalize_app_key(&win.app_key);
        if let Some(&idx) = key_to_idx.get(&key) {
            let item = &mut items[idx];
            if item.exe_path.is_empty() && !win.exe_path.is_empty() {
                item.exe_path = win.exe_path.clone();
            }
            if win.is_active {
                item.active = true;
            }
            item.windows.push(win.clone());
        } else {
            key_to_idx.insert(key.clone(), items.len());
            items.push(TaskbarItem {
                display_name: display_name_from_app_key(&key, Some(&win.title)),
                app_key: key,
                exe_path: win.exe_path.clone(),
                pinned: false,
                active: win.is_active,
                windows: vec![win.clone()],
            });
        }
    }

    items
}

pub struct IconCache {
    map: HashMap<String, Option<Pixmap>>,
}

impl Default for IconCache {
    fn default() -> Self {
        Self::new()
    }
}

impl IconCache {
    pub fn new() -> Self {
        Self {
            map: HashMap::new(),
        }
    }

    pub fn get_or_load(&mut self, app_key: &str, hwnd: isize, exe_path: &str) -> Option<&Pixmap> {
        if app_key.starts_with("awaken:") {
            return None;
        }
        if !self.map.contains_key(app_key) {
            if self.map.len() >= 128 {
                if let Some(oldest) = self.map.keys().next().cloned() {
                    self.map.remove(&oldest);
                }
            }
            #[cfg(target_os = "linux")]
            let pm = crate::linux_icons::resolve_app_icon(app_key, exe_path);
            #[cfg(not(target_os = "linux"))]
            let pm = extract_app_icon_pixmap(hwnd, exe_path);
            self.map.insert(app_key.to_string(), pm);
        }
        self.map.get(app_key).and_then(|o| o.as_ref())
    }
}

#[cfg(windows)]
mod imp {
    use super::{compute_appbar_rect, normalize_app_key, AppBarRect, RunningWindow};
    use crate::win_sys::{is_windows_shell_overlay_class, wide, MonitorRect};
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use tiny_skia::Pixmap;
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows_sys::Win32::Graphics::Gdi::{
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, GetDIBits,
    };
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        KEYEVENTF_KEYUP, VK_D, VK_LWIN, keybd_event,
    };
    use windows_sys::Win32::UI::Shell::{
        ABE_BOTTOM, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA, SHAppBarMessage,
        SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, EnumWindows, FindWindowExW, FindWindowW, GCLP_HICON, GCLP_HICONSM,
        GW_OWNER, GWL_EXSTYLE, GetClassLongPtrW, GetClassNameW, GetForegroundWindow,
        GetIconInfo, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, HICON, HWND_TOPMOST, ICONINFO, ICON_BIG, ICON_SMALL,
        ICON_SMALL2, IsIconic, IsWindowVisible, PostMessageW, SMTO_ABORTIFHUNG, SW_HIDE,
        SW_MINIMIZE, SW_RESTORE, SW_SHOW, SWP_NOACTIVATE, SendMessageTimeoutW,
        SetForegroundWindow, SetWindowPos, ShowWindow, WM_CLOSE, WM_GETICON, WS_EX_APPWINDOW,
        WS_EX_TOOLWINDOW,
    };

    static WINDOWS_TASKBAR_HIDDEN: AtomicBool = AtomicBool::new(false);
    static REGISTERED_APPBAR_HWND: AtomicIsize = AtomicIsize::new(0);

    pub fn register_appbar(hwnd_raw: isize, callback_msg: u32) -> bool {
        if hwnd_raw == 0 {
            return false;
        }
        unsafe {
            let mut abd: APPBARDATA = std::mem::zeroed();
            abd.cbSize = size_of::<APPBARDATA>() as u32;
            abd.hWnd = hwnd_raw as *mut c_void as HWND;
            abd.uCallbackMessage = callback_msg;
            let ok = SHAppBarMessage(ABM_NEW, &mut abd) != 0;
            if ok {
                REGISTERED_APPBAR_HWND.store(hwnd_raw, Ordering::SeqCst);
            }
            ok
        }
    }

    pub fn update_appbar_pos(hwnd_raw: isize, mon: MonitorRect, height_px: i32) -> AppBarRect {
        let desired = compute_appbar_rect(mon, height_px);
        if hwnd_raw == 0 {
            return desired;
        }
        let hwnd = hwnd_raw as *mut c_void as HWND;
        unsafe {
            let mut abd: APPBARDATA = std::mem::zeroed();
            abd.cbSize = size_of::<APPBARDATA>() as u32;
            abd.hWnd = hwnd;
            abd.uEdge = ABE_BOTTOM;
            abd.rc = RECT {
                left: desired.left,
                top: desired.top,
                right: desired.right,
                bottom: desired.bottom,
            };
            SHAppBarMessage(ABM_QUERYPOS, &mut abd);
            let h = desired.height();
            abd.rc.top = abd.rc.bottom - h;
            SHAppBarMessage(ABM_SETPOS, &mut abd);
            let final_rect = AppBarRect {
                left: abd.rc.left,
                top: abd.rc.top,
                right: abd.rc.right,
                bottom: abd.rc.bottom,
            };
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                final_rect.left,
                final_rect.top,
                final_rect.width(),
                final_rect.height(),
                SWP_NOACTIVATE,
            );
            final_rect
        }
    }

    pub fn unregister_appbar(hwnd_raw: isize) {
        if hwnd_raw == 0 {
            return;
        }
        unsafe {
            let mut abd: APPBARDATA = std::mem::zeroed();
            abd.cbSize = size_of::<APPBARDATA>() as u32;
            abd.hWnd = hwnd_raw as *mut c_void as HWND;
            let _ = SHAppBarMessage(ABM_REMOVE, &mut abd);
        }
        let _ = REGISTERED_APPBAR_HWND.compare_exchange(
            hwnd_raw,
            0,
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
    }

    fn set_windows_taskbar_visibility(show: bool) {
        let cmd = if show { SW_SHOW } else { SW_HIDE };
        unsafe {
            let primary_cls = wide("Shell_TrayWnd");
            let tray = FindWindowW(primary_cls.as_ptr(), ptr::null());
            if !tray.is_null() {
                let _ = ShowWindow(tray, cmd);
            }
            let sec_cls = wide("Shell_SecondaryTrayWnd");
            let mut cur: HWND = ptr::null_mut();
            loop {
                cur = FindWindowExW(ptr::null_mut(), cur, sec_cls.as_ptr(), ptr::null());
                if cur.is_null() {
                    break;
                }
                let _ = ShowWindow(cur, cmd);
            }
        }
    }

    pub fn hide_windows_taskbar() {
        if !WINDOWS_TASKBAR_HIDDEN.swap(true, Ordering::SeqCst) {
            set_windows_taskbar_visibility(false);
        }
    }

    pub fn restore_windows_taskbar() {
        if WINDOWS_TASKBAR_HIDDEN.swap(false, Ordering::SeqCst) {
            set_windows_taskbar_visibility(true);
        }
    }

    pub fn restore_windows_taskbar_emergency() {
        let h = REGISTERED_APPBAR_HWND.swap(0, Ordering::SeqCst);
        if h != 0 {
            unsafe {
                let mut abd: APPBARDATA = std::mem::zeroed();
                abd.cbSize = size_of::<APPBARDATA>() as u32;
                abd.hWnd = h as *mut c_void as HWND;
                let _ = SHAppBarMessage(ABM_REMOVE, &mut abd);
            }
        }
        WINDOWS_TASKBAR_HIDDEN.store(false, Ordering::SeqCst);
        set_windows_taskbar_visibility(true);
    }

    fn query_process_exe_path(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) != 0;
            let _ = CloseHandle(handle);
            if !ok || len == 0 {
                return None;
            }
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    fn window_title(hwnd: HWND) -> String {
        unsafe {
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return String::new();
            }
            let mut buf = vec![0u16; len as usize + 1];
            let got = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if got <= 0 {
                String::new()
            } else {
                String::from_utf16_lossy(&buf[..got as usize]).trim().to_string()
            }
        }
    }

    struct EnumCtx<'a> {
        out: Vec<RunningWindow>,
        exclude: &'a [isize],
        fg: isize,
    }

    unsafe extern "system" fn enum_windows_cb(hwnd: HWND, lparam: LPARAM) -> i32 {
        let ctx = &mut *(lparam as *mut EnumCtx<'_>);
        let raw = hwnd as isize;
        if ctx.exclude.contains(&raw) {
            return 1;
        }
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let is_app_win = (ex_style & WS_EX_APPWINDOW) != 0;
        let is_tool_win = (ex_style & WS_EX_TOOLWINDOW) != 0;
        if is_tool_win && !is_app_win {
            return 1;
        }
        let owner = windows_sys::Win32::UI::WindowsAndMessaging::GetWindow(hwnd, GW_OWNER);
        if !owner.is_null() && !is_app_win {
            return 1;
        }
        let mut cloaked: u32 = 0;
        let hr = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast::<c_void>(),
            size_of::<u32>() as u32,
        );
        if hr == 0 && cloaked != 0 {
            return 1;
        }
        let mut cls_buf = [0u16; 96];
        let cls_len = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
        if cls_len > 0 {
            let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
            if is_windows_shell_overlay_class(&cls) {
                return 1;
            }
            if cls == "AWAKENNativeIslandClass" || cls == "AWAKEN_Taskbar_Wnd" {
                return 1;
            }
        }
        let title = window_title(hwnd);
        if title.is_empty() {
            return 1;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let exe_path = query_process_exe_path(pid).unwrap_or_default();
        let app_key = if cls_len > 0
            && String::from_utf16_lossy(&cls_buf[..cls_len as usize]) == "AWAKEN_Explorer_Wnd"
        {
            "awaken:explorer".to_string()
        } else if cls_len > 0
            && String::from_utf16_lossy(&cls_buf[..cls_len as usize]) == "AWAKENConsoleWindowClass"
        {
            "awaken:console".to_string()
        } else if !exe_path.is_empty() {
            normalize_app_key(&exe_path)
        } else {
            format!("pid:{pid}")
        };
        ctx.out.push(RunningWindow {
            hwnd: raw,
            pid,
            title,
            exe_path,
            app_key,
            is_minimized: IsIconic(hwnd) != 0,
            is_active: raw == ctx.fg,
        });
        1
    }

    pub fn enumerate_taskbar_windows(exclude_hwnds: &[isize]) -> Vec<RunningWindow> {
        unsafe {
            let fg = GetForegroundWindow() as isize;
            let mut ctx = EnumCtx {
                out: Vec::with_capacity(16),
                exclude: exclude_hwnds,
                fg,
            };
            let _ = EnumWindows(Some(enum_windows_cb), (&mut ctx as *mut EnumCtx<'_>) as LPARAM);
            ctx.out
        }
    }

    pub fn focus_or_toggle_window(hwnd_raw: isize) {
        if hwnd_raw == 0 {
            return;
        }
        let hwnd = hwnd_raw as *mut c_void as HWND;
        unsafe {
            let fg = GetForegroundWindow();
            if IsIconic(hwnd) != 0 {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            } else if fg == hwnd {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            } else {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }

    pub fn minimize_window(hwnd_raw: isize) {
        if hwnd_raw != 0 {
            unsafe {
                let _ = ShowWindow(hwnd_raw as *mut c_void as HWND, SW_MINIMIZE);
            }
        }
    }

    pub fn close_window(hwnd_raw: isize) {
        if hwnd_raw != 0 {
            unsafe {
                let _ = PostMessageW(hwnd_raw as *mut c_void as HWND, WM_CLOSE, 0, 0);
            }
        }
    }

    pub fn launch_exe(exe_path: &str) {
        if exe_path.trim().is_empty() {
            return;
        }
        let _ = crate::win_sys::shell_open(exe_path.trim());
    }

    pub fn toggle_show_desktop() {
        unsafe {
            keybd_event(VK_LWIN as u8, 0, 0, 0);
            keybd_event(VK_D as u8, 0, 0, 0);
            keybd_event(VK_D as u8, 0, KEYEVENTF_KEYUP, 0);
            keybd_event(VK_LWIN as u8, 0, KEYEVENTF_KEYUP, 0);
        }
    }

    unsafe fn hicon_to_pixmap(hicon: HICON, target_sz: u32) -> Option<Pixmap> {
        let mut ii: ICONINFO = std::mem::zeroed();
        if GetIconInfo(hicon, &mut ii) == 0 {
            return None;
        }
        let hbm_color = ii.hbmColor;
        let hbm_mask = ii.hbmMask;
        let result = (|| -> Option<Pixmap> {
            if hbm_color.is_null() {
                return None;
            }
            let hdc = CreateCompatibleDC(ptr::null_mut());
            if hdc.is_null() {
                return None;
            }
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = target_sz as i32;
            bmi.bmiHeader.biHeight = -(target_sz as i32); // top-down
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;
            let mut bgra = vec![0u8; (target_sz * target_sz * 4) as usize];
            let rows = GetDIBits(
                hdc,
                hbm_color,
                0,
                target_sz,
                bgra.as_mut_ptr().cast::<c_void>(),
                &mut bmi,
                DIB_RGB_COLORS,
            );
            DeleteDC(hdc);
            if rows == 0 {
                return None;
            }
            let mut any_alpha = false;
            for px in bgra.chunks_exact(4) {
                if px[3] != 0 {
                    any_alpha = true;
                    break;
                }
            }
            let mut pm = Pixmap::new(target_sz, target_sz)?;
            let dst = pm.data_mut();
            for (s, d) in bgra.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
                let b = s[0] as u32;
                let g = s[1] as u32;
                let r = s[2] as u32;
                let a = if any_alpha {
                    s[3] as u32
                } else if r == 0 && g == 0 && b == 0 {
                    0
                } else {
                    255
                };
                d[0] = ((r * a + 127) / 255) as u8;
                d[1] = ((g * a + 127) / 255) as u8;
                d[2] = ((b * a + 127) / 255) as u8;
                d[3] = a as u8;
            }
            Some(pm)
        })();
        if !hbm_color.is_null() {
            DeleteObject(hbm_color);
        }
        if !hbm_mask.is_null() {
            DeleteObject(hbm_mask);
        }
        result
    }

    pub fn extract_app_icon_pixmap(hwnd_raw: isize, exe_path: &str) -> Option<Pixmap> {
        unsafe {
            if hwnd_raw != 0 {
                let hwnd = hwnd_raw as *mut c_void as HWND;
                for kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
                    let mut res: usize = 0;
                    if SendMessageTimeoutW(
                        hwnd,
                        WM_GETICON,
                        kind as usize,
                        0,
                        SMTO_ABORTIFHUNG,
                        40,
                        &mut res,
                    ) != 0
                        && res != 0
                    {
                        if let Some(pm) = hicon_to_pixmap(res as *mut c_void as HICON, 32) {
                            return Some(pm);
                        }
                    }
                }
                for idx in [GCLP_HICON, GCLP_HICONSM] {
                    let h = GetClassLongPtrW(hwnd, idx);
                    if h != 0 {
                        if let Some(pm) = hicon_to_pixmap(h as *mut c_void as HICON, 32) {
                            return Some(pm);
                        }
                    }
                }
            }
            if !exe_path.trim().is_empty() {
                let wp = wide(exe_path.trim());
                let mut sfi: SHFILEINFOW = std::mem::zeroed();
                let got = SHGetFileInfoW(
                    wp.as_ptr(),
                    FILE_ATTRIBUTE_NORMAL,
                    &mut sfi,
                    size_of::<SHFILEINFOW>() as u32,
                    SHGFI_ICON | SHGFI_LARGEICON,
                );
                if got != 0 && !sfi.hIcon.is_null() {
                    let pm = hicon_to_pixmap(sfi.hIcon, 32);
                    DestroyIcon(sfi.hIcon);
                    return pm;
                }
            }
            None
        }
    }
}

#[cfg(windows)]
pub use imp::{
    close_window, enumerate_taskbar_windows, extract_app_icon_pixmap, focus_or_toggle_window,
    hide_windows_taskbar, launch_exe, minimize_window, register_appbar, restore_windows_taskbar,
    restore_windows_taskbar_emergency, toggle_show_desktop, unregister_appbar, update_appbar_pos,
};

#[cfg(target_os = "linux")]
pub fn register_appbar(_hwnd_raw: isize, _callback_msg: u32) -> bool {
    true
}
#[cfg(target_os = "linux")]
pub fn update_appbar_pos(_hwnd_raw: isize, mon: MonitorRect, height_px: i32) -> AppBarRect {
    compute_appbar_rect(mon, height_px)
}
#[cfg(target_os = "linux")]
pub fn unregister_appbar(_hwnd_raw: isize) {}
#[cfg(target_os = "linux")]
pub fn hide_windows_taskbar() {
    crate::linux_sys::hide_kde_panels();
}
#[cfg(target_os = "linux")]
pub fn restore_windows_taskbar() {
    crate::linux_sys::restore_kde_panels();
}
#[cfg(target_os = "linux")]
pub fn restore_windows_taskbar_emergency() {
    crate::linux_sys::restore_kde_panels();
}
#[cfg(target_os = "linux")]
pub fn enumerate_taskbar_windows(_exclude_hwnds: &[isize]) -> Vec<RunningWindow> {
    crate::linux_kwin::enumerate_kwin_windows()
}
#[cfg(target_os = "linux")]
pub fn focus_or_toggle_window(hwnd_raw: isize) {
    crate::linux_kwin::focus_or_toggle_window(hwnd_raw);
}
#[cfg(target_os = "linux")]
pub fn minimize_window(hwnd_raw: isize) {
    crate::linux_kwin::minimize_window(hwnd_raw);
}
#[cfg(target_os = "linux")]
pub fn maximize_or_restore_window(hwnd_raw: isize) {
    crate::linux_kwin::toggle_maximize_window(hwnd_raw);
}
#[cfg(target_os = "linux")]
pub fn close_window(hwnd_raw: isize) {
    crate::linux_kwin::close_window(hwnd_raw);
}
#[cfg(target_os = "linux")]
pub fn launch_exe(exe_path: &str) {
    crate::linux_sys::launch_app(exe_path);
}
#[cfg(target_os = "linux")]
pub fn toggle_show_desktop() {
    crate::linux_sys::toggle_show_desktop();
}
#[cfg(target_os = "linux")]
pub fn extract_app_icon_pixmap(_hwnd_raw: isize, exe_path: &str) -> Option<Pixmap> {
    crate::linux_icons::resolve_app_icon(exe_path, exe_path)
}

#[cfg(windows)]
pub fn maximize_or_restore_window(_hwnd_raw: isize) {}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn maximize_or_restore_window(_hwnd_raw: isize) {}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn register_appbar(_hwnd_raw: isize, _callback_msg: u32) -> bool {
    false
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn update_appbar_pos(_hwnd_raw: isize, mon: MonitorRect, height_px: i32) -> AppBarRect {
    compute_appbar_rect(mon, height_px)
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn unregister_appbar(_hwnd_raw: isize) {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn hide_windows_taskbar() {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn restore_windows_taskbar() {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn restore_windows_taskbar_emergency() {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn enumerate_taskbar_windows(_exclude_hwnds: &[isize]) -> Vec<RunningWindow> {
    Vec::new()
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn focus_or_toggle_window(_hwnd_raw: isize) {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn minimize_window(_hwnd_raw: isize) {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn close_window(_hwnd_raw: isize) {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn launch_exe(_exe_path: &str) {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn toggle_show_desktop() {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn extract_app_icon_pixmap(_hwnd_raw: isize, _exe_path: &str) -> Option<Pixmap> {
    None
}
