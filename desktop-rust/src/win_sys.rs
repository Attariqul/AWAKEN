use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MonitorRect {
    pub index: usize,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub is_primary: bool,
}

impl MonitorRect {
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(320)
    }

    #[allow(dead_code)]
    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(240)
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct MemoryMetrics {
    pub private_bytes: u64,
    pub working_set_bytes: u64,
    pub private_mb: f64,
    pub working_set_mb: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemStats {
    pub cpu_pct: u8,
    pub ram_pct: u8,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CpuSampler {
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    initialized: bool,
}

#[derive(Clone, Debug)]
pub struct ActiveDownload {
    pub name: String,
    pub bytes: u64,
}

/// Only treat a `.crdownload` or `.part` file as an active browser download if it was
/// modified recently (<= 45s) OR its byte size actually grew since the previous poll.
/// Prevents stale/abandoned partial files in `Downloads` from hijacking the idle pill.
pub fn is_active_download_file(
    name: &str,
    bytes: u64,
    prev_bytes: Option<u64>,
    modified_age_secs: Option<u64>,
) -> bool {
    let lower = name.to_ascii_lowercase();
    if !(lower.ends_with(".crdownload") || lower.ends_with(".part")) {
        return false;
    }
    let growing = prev_bytes.is_some_and(|prev| bytes > prev);
    if growing {
        return true;
    }
    modified_age_secs.is_some_and(|age| age <= 45)
}

pub fn format_bytes(bytes: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut val = bytes as f64;
    let mut u = 0;
    while val >= 1024.0 && u + 1 < units.len() {
        val /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.1} {}", units[u])
    }
}

pub fn downloads_dir() -> Option<std::path::PathBuf> {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let p = std::path::PathBuf::from(profile).join("Downloads");
        if p.is_dir() {
            return Some(p);
        }
    }
    None
}

pub fn scan_active_downloads(
    prev_sizes: &mut std::collections::HashMap<String, u64>,
) -> Vec<ActiveDownload> {
    let Some(dir) = downloads_dir() else {
        prev_sizes.clear();
        return Vec::new();
    };
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let now = std::time::SystemTime::now();
    let mut next_sizes = std::collections::HashMap::new();
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_ascii_lowercase();
        if !(lower.ends_with(".crdownload") || lower.ends_with(".part")) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let bytes = meta.len();
        let age = meta
            .modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .map(|d| d.as_secs());
        let prev = prev_sizes.get(&name).copied();
        next_sizes.insert(name.clone(), bytes);
        if is_active_download_file(&name, bytes, prev, age) {
            let clean = name
                .strip_suffix(".crdownload")
                .or_else(|| name.strip_suffix(".part"))
                .unwrap_or(&name)
                .to_string();
            out.push(ActiveDownload {
                name: clean,
                bytes,
            });
        }
    }
    *prev_sizes = next_sizes;
    out.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    out
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct SystemGlyph {
    pub xmin: i32,
    pub ymin: i32,
    pub width: usize,
    pub height: usize,
    pub advance_width: f32,
    pub bitmap: Vec<u8>,
}

pub fn is_windows_shell_overlay_class(name: &str) -> bool {
    let low = name.trim().to_ascii_lowercase();
    matches!(
        low.as_str(),
        "xamlexplorerhostislandwindow"
            | "multitaskingviewframe"
            | "taskswitcherwnd"
            | "foregroundstaging"
            | "windows.ui.core.corewindow"
            | "shell_traywnd"
            | "shell_secondarytraywnd"
            | "progman"
            | "workerw"
            | "notifyiconoverflowwindow"
            | "topLevelwindowforoverflowxamlisland"
            | "toplevelwindowforoverflowxamlisland"
    )
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
mod imp {
    use super::{wide, CpuSampler, MemoryMetrics, MonitorRect, SystemGlyph, SystemStats};
    use std::ffi::c_void;
    use std::net::{Ipv4Addr, ToSocketAddrs};
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::ptr;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use windows_sys::Win32::Foundation::{
        CloseHandle, FILETIME, GlobalFree, HWND, INVALID_HANDLE_VALUE, LPARAM, POINT, RECT,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS,
        CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS,
        DeleteDC, DeleteObject, EnumDisplayMonitors, FIXED, GDI_ERROR,
        GGI_MARK_NONEXISTING_GLYPHS, GGO_GRAY8_BITMAP, GLYPHMETRICS, GetDC, GetGlyphIndicesW,
        GetGlyphOutlineW, GetMonitorInfoW, HBITMAP, HDC, HMONITOR, MAT2, MONITOR_DEFAULTTONEAREST,
        MONITORINFO, MonitorFromPoint, MonitorFromWindow, OUT_TT_PRECIS, ReleaseDC, SelectObject,
    };
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        ICMP_ECHO_REPLY, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho,
    };
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GetProcessHeap, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
        HeapCompact, SetProcessWorkingSetSizeEx,
    };
    use windows_sys::Win32::System::Power::{
        GetSystemPowerStatus, SYSTEM_POWER_STATUS, SetSuspendState,
    };
    use windows_sys::Win32::System::ProcessStatus::{
        K32EmptyWorkingSet, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegCreateKeyExW,
        RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows_sys::Win32::System::Shutdown::LockWorkStation;
    use windows_sys::Win32::System::SystemInformation::{
        GlobalMemoryStatusEx, MEMORYSTATUSEX,
    };
    use windows_sys::Win32::System::Threading::{
        CreateMutexW, GetCurrentProcess, GetSystemTimes, OpenMutexW,
        SYNCHRONIZATION_ACCESS_RIGHTS,
    };
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_KEYUP, keybd_event};
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, FindWindowW, GetClassNameW, GetWindowRect, GetWindowTextLengthW,
        IsWindowVisible, PostMessageW, SW_HIDE, SW_SHOWNORMAL, ShowWindow,
    };

    pub struct DibSurface {
        pub hdc: HDC,
        hbmp: HBITMAP,
        prev: *mut c_void,
        bits: *mut u8,
        pub w: u32,
        pub h: u32,
    }

    impl DibSurface {
        pub unsafe fn new(w: u32, h: u32) -> Option<Self> {
            let screen = GetDC(ptr::null_mut());
            let hdc = CreateCompatibleDC(screen);
            ReleaseDC(ptr::null_mut(), screen);
            if hdc.is_null() {
                return None;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // Top-down DIB matches tiny-skia
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [std::mem::zeroed(); 1],
            };
            let mut bits: *mut c_void = ptr::null_mut();
            let hbmp = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            if hbmp.is_null() || bits.is_null() {
                DeleteDC(hdc);
                return None;
            }
            let prev = SelectObject(hdc, hbmp);
            Some(Self {
                hdc,
                hbmp,
                prev,
                bits: bits as *mut u8,
                w,
                h,
            })
        }

        pub fn slice_mut(&mut self) -> &mut [u8] {
            unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize) }
        }
    }

    impl Drop for DibSurface {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.hdc, self.prev);
                DeleteObject(self.hbmp);
                DeleteDC(self.hdc);
            }
        }
    }

    pub struct ComGuard(bool);

    impl ComGuard {
        pub fn init_sta() -> Self {
            use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            Self(hr.is_ok())
        }

        pub fn init_mta() -> Self {
            use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            Self(hr.is_ok())
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { windows::Win32::System::Com::CoUninitialize() };
            }
        }
    }

    pub fn process_basename_from_pid(pid: u32) -> Option<String> {
        use windows::core::PWSTR;
        use windows::Win32::Foundation::CloseHandle as WinCloseHandle;
        use windows::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        };
        if pid == 0 {
            return None;
        }
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
            .is_ok();
            let _ = WinCloseHandle(handle);
            if !ok || len == 0 {
                return None;
            }
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            let base = full.rsplit(['\\', '/']).next().unwrap_or(&full).trim();
            (!base.is_empty()).then(|| base.to_string())
        }
    }

    const CF_UNICODETEXT: u32 = 13;
    const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const AUTOSTART_VALUE: &str = "AWAKEN";
    const SINGLE_INSTANCE_MUTEX: &str = r"Local\AWAKEN_Desktop_SingleInstance";
    const SYNCHRONIZE_FLAG: SYNCHRONIZATION_ACCESS_RIGHTS = 0x0010_0000;
    const ERROR_ALREADY_EXISTS: u32 = 183;

    static INSTANCE_MUTEX: AtomicIsize = AtomicIsize::new(0);

    pub fn try_acquire_single_instance() -> bool {
        unsafe {
            let name = wide(SINGLE_INSTANCE_MUTEX);
            let h = CreateMutexW(ptr::null(), 1, name.as_ptr());
            if h.is_null() {
                return true;
            }
            if windows_sys::Win32::Foundation::GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(h);
                return false;
            }
            INSTANCE_MUTEX.store(h as isize, Ordering::SeqCst);
            true
        }
    }

    pub fn focus_existing_instance(open_console: bool) -> bool {
        unsafe {
            let cls = wide("AWAKENNativeIslandClass");
            let hwnd = FindWindowW(cls.as_ptr(), ptr::null());
            if !hwnd.is_null() {
                let msg = if open_console {
                    0x8000 + 21 // WM_APP_OPEN_CONSOLE
                } else {
                    0x8000 + 20 // WM_APP_SHOW_ISLAND
                };
                let _ = PostMessageW(hwnd, msg, 0, 0);
                return true;
            }
            false
        }
    }

    pub fn wait_for_previous_instance_exit(max_wait_ms: u64) {
        let start = std::time::Instant::now();
        let name = wide(SINGLE_INSTANCE_MUTEX);
        while start.elapsed().as_millis() < max_wait_ms as u128 {
            unsafe {
                let h = OpenMutexW(SYNCHRONIZE_FLAG, 0, name.as_ptr());
                if h.is_null() {
                    break;
                }
                CloseHandle(h);
            }
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
    }

    pub fn memory_metrics() -> MemoryMetrics {
        unsafe {
            let mut pmc: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
            pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            let ok = K32GetProcessMemoryInfo(
                GetCurrentProcess(),
                &mut pmc as *mut _ as *mut _,
                pmc.cb,
            );
            if ok == 0 {
                return MemoryMetrics::default();
            }
            let private_bytes = pmc.PrivateUsage as u64;
            let working_set_bytes = pmc.WorkingSetSize as u64;
            MemoryMetrics {
                private_bytes,
                working_set_bytes,
                private_mb: private_bytes as f64 / (1024.0 * 1024.0),
                working_set_mb: working_set_bytes as f64 / (1024.0 * 1024.0),
            }
        }
    }

    pub fn trim_working_set() {
        unsafe {
            let proc = GetCurrentProcess();
            let _ = HeapCompact(GetProcessHeap(), 0);
            let _ = K32EmptyWorkingSet(proc);
            let _ = SetProcessWorkingSetSizeEx(proc, usize::MAX, usize::MAX, 0);
        }
    }

    unsafe extern "system" fn enum_mon_proc(
        hmon: HMONITOR,
        _hdc: HDC,
        _rc: *mut RECT,
        data: LPARAM,
    ) -> i32 {
        let out = &mut *(data as *mut Vec<MonitorRect>);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            out.push(MonitorRect {
                index: out.len() + 1,
                left: mi.rcMonitor.left,
                top: mi.rcMonitor.top,
                right: mi.rcMonitor.right,
                bottom: mi.rcMonitor.bottom,
                is_primary: (mi.dwFlags & 1) != 0,
            });
        }
        1
    }

    pub fn enumerate_monitors() -> Vec<MonitorRect> {
        let mut list: Vec<MonitorRect> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(
                ptr::null_mut(),
                ptr::null(),
                Some(enum_mon_proc),
                &mut list as *mut Vec<MonitorRect> as LPARAM,
            );
        }
        if list.is_empty() {
            list.push(MonitorRect {
                index: 1,
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
                is_primary: true,
            });
        }
        list
    }

    pub fn resolve_target_monitor(mode: &str, cursor_pt: Option<(i32, i32)>) -> MonitorRect {
        if mode == "cursor" {
            let pt = if let Some((x, y)) = cursor_pt {
                POINT { x, y }
            } else {
                let mut p = POINT { x: 0, y: 0 };
                unsafe {
                    let _ = windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p);
                }
                p
            };
            let hmon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
            let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if unsafe { GetMonitorInfoW(hmon, &mut mi) } != 0 {
                return MonitorRect {
                    index: 1,
                    left: mi.rcMonitor.left,
                    top: mi.rcMonitor.top,
                    right: mi.rcMonitor.right,
                    bottom: mi.rcMonitor.bottom,
                    is_primary: (mi.dwFlags & 1) != 0,
                };
            }
        }
        let mons = enumerate_monitors();
        if let Some(rest) = mode.strip_prefix("monitor_") {
            if let Ok(idx) = rest.parse::<usize>() {
                if let Some(m) = mons.iter().find(|m| m.index == idx) {
                    return *m;
                }
            }
        }
        mons.iter()
            .copied()
            .find(|m| m.is_primary)
            .unwrap_or(mons[0])
    }

    pub fn monitor_dpi_scale(mon: &MonitorRect, fallback_hwnd: HWND) -> f32 {
        unsafe {
            let pt = POINT {
                x: mon.left + mon.width() / 2,
                y: mon.top + 32,
            };
            let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut dx = 96u32;
            let mut dy = 96u32;
            if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 && dx >= 72 {
                return (dx as f32 / 96.0).clamp(1.0, 3.0);
            }
            if !fallback_hwnd.is_null() {
                let d = GetDpiForWindow(fallback_hwnd);
                if d >= 72 {
                    return (d as f32 / 96.0).clamp(1.0, 3.0);
                }
                let hm = MonitorFromWindow(fallback_hwnd, MONITOR_DEFAULTTONEAREST);
                if GetDpiForMonitor(hm, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 && dx >= 72 {
                    return (dx as f32 / 96.0).clamp(1.0, 3.0);
                }
            }
            1.0
        }
    }

    pub fn shell_open(target: &str) -> bool {
        let op = wide("open");
        let wtarget = wide(target);
        unsafe {
            let res = ShellExecuteW(
                ptr::null_mut(),
                op.as_ptr(),
                wtarget.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            );
            (res as isize) > 32
        }
    }

    pub fn clipboard_set_text(text: &str) -> bool {
        unsafe {
            if OpenClipboard(ptr::null_mut()) == 0 {
                return false;
            }
            let _ = EmptyClipboard();
            let utf16 = wide(text);
            let byte_len = utf16.len() * 2;
            let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
            if hmem.is_null() {
                let _ = CloseClipboard();
                return false;
            }
            let dst = GlobalLock(hmem) as *mut u16;
            if !dst.is_null() {
                ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
                let _ = GlobalUnlock(hmem);
                let ok = !SetClipboardData(CF_UNICODETEXT, hmem).is_null();
                if !ok {
                    let _ = GlobalFree(hmem);
                }
                let _ = CloseClipboard();
                return ok;
            }
            let _ = GlobalFree(hmem);
            let _ = CloseClipboard();
            false
        }
    }

    pub fn clipboard_get_text() -> Option<String> {
        unsafe {
            if OpenClipboard(ptr::null_mut()) == 0 {
                return None;
            }
            let hdata = GetClipboardData(CF_UNICODETEXT);
            if hdata.is_null() {
                let _ = CloseClipboard();
                return None;
            }
            let ptr16 = GlobalLock(hdata) as *const u16;
            if ptr16.is_null() {
                let _ = CloseClipboard();
                return None;
            }
            let max_u16 = (GlobalSize(hdata) / 2).min(65536);
            let mut len = 0usize;
            while len < max_u16 && *ptr16.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr16, len);
            let s = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(hdata);
            let _ = CloseClipboard();
            Some(s)
        }
    }

    pub fn pick_open_file(owner: isize, title: &str, filter_pairs: &[(&str, &str)]) -> Option<PathBuf> {
        let mut filter_u16: Vec<u16> = Vec::new();
        for (label, pattern) in filter_pairs {
            filter_u16.extend(label.encode_utf16());
            filter_u16.push(0);
            filter_u16.extend(pattern.encode_utf16());
            filter_u16.push(0);
        }
        filter_u16.push(0);
        let title_u16 = wide(title);
        let mut buf = vec![0u16; 1024];

        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner as *mut c_void as HWND;
        ofn.lpstrFilter = filter_u16.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrTitle = title_u16.as_ptr();
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

        let ok = unsafe { GetOpenFileNameW(&mut ofn) };
        if ok == 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let path_str = String::from_utf16_lossy(&buf[..end]);
        (!path_str.is_empty()).then(|| PathBuf::from(path_str))
    }

    pub fn is_autostart_enabled() -> bool {
        unsafe {
            let subkey = wide(RUN_SUBKEY);
            let val_name = wide(AUTOSTART_VALUE);
            let mut hkey: HKEY = ptr::null_mut();
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
                return false;
            }
            let mut ty: u32 = 0;
            let mut sz: u32 = 0;
            let ok = RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                ptr::null_mut(),
                &mut ty,
                ptr::null_mut(),
                &mut sz,
            ) == 0;
            let _ = RegCloseKey(hkey);
            ok && ty == REG_SZ && sz > 2
        }
    }

    pub fn set_autostart_enabled(enabled: bool) -> Result<(), String> {
        unsafe {
            let subkey = wide(RUN_SUBKEY);
            let val_name = wide(AUTOSTART_VALUE);
            let mut hkey: HKEY = ptr::null_mut();
            let rc = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                ptr::null(),
                0,
                KEY_SET_VALUE,
                ptr::null(),
                &mut hkey,
                ptr::null_mut(),
            );
            if rc != 0 {
                return Err(format!("Gagal membuka registry autostart (kode {rc})"));
            }
            if enabled {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                let cmd = format!("\"{}\" --background", exe.to_string_lossy());
                let cmd_u16 = wide(&cmd);
                let byte_len = (cmd_u16.len() * 2) as u32;
                let rc2 = RegSetValueExW(
                    hkey,
                    val_name.as_ptr(),
                    0,
                    REG_SZ,
                    cmd_u16.as_ptr() as *const u8,
                    byte_len,
                );
                let _ = RegCloseKey(hkey);
                if rc2 != 0 {
                    return Err(format!("Gagal menulis nilai autostart (kode {rc2})"));
                }
            } else {
                let _ = RegDeleteValueW(hkey, val_name.as_ptr());
                let _ = RegCloseKey(hkey);
            }
            Ok(())
        }
    }

    pub fn rasterize_system_glyph(ch: char, px_size: f32, weight: u16) -> Option<SystemGlyph> {
        const FALLBACK_FACES: &[&str] = &[
            "Segoe UI",
            "Microsoft YaHei UI",
            "Meiryo UI",
            "Malgun Gothic",
            "Segoe UI Symbol",
        ];
        let mut buf = [0u16; 2];
        let encoded = ch.encode_utf16(&mut buf);
        if encoded.len() != 1 {
            return None;
        }
        let code = encoded[0];
        let height = -(px_size.round().clamp(8.0, 96.0) as i32);
        let fw = weight.clamp(300, 900) as i32;
        let mat = MAT2 {
            eM11: FIXED { fract: 0, value: 1 },
            eM12: FIXED { fract: 0, value: 0 },
            eM21: FIXED { fract: 0, value: 0 },
            eM22: FIXED { fract: 0, value: 1 },
        };

        unsafe {
            let hdc = CreateCompatibleDC(ptr::null_mut());
            if hdc.is_null() {
                return None;
            }
            for face in FALLBACK_FACES {
                let face_u16 = wide(face);
                let hfont = CreateFontW(
                    height,
                    0,
                    0,
                    0,
                    fw,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    OUT_TT_PRECIS as u32,
                    CLIP_DEFAULT_PRECIS as u32,
                    ANTIALIASED_QUALITY as u32,
                    0,
                    face_u16.as_ptr(),
                );
                if hfont.is_null() {
                    continue;
                }
                let prev = SelectObject(hdc, hfont);
                let mut glyph_idx = 0u16;
                let gok = GetGlyphIndicesW(
                    hdc,
                    &code,
                    1,
                    &mut glyph_idx,
                    GGI_MARK_NONEXISTING_GLYPHS,
                );
                let gdi_err = GDI_ERROR as u32;
                if gok == gdi_err || glyph_idx == 0xFFFF {
                    SelectObject(hdc, prev);
                    DeleteObject(hfont);
                    continue;
                }

                let mut gm: GLYPHMETRICS = std::mem::zeroed();
                let need = GetGlyphOutlineW(
                    hdc,
                    code as u32,
                    GGO_GRAY8_BITMAP,
                    &mut gm,
                    0,
                    ptr::null_mut(),
                    &mat,
                );
                if need == gdi_err {
                    SelectObject(hdc, prev);
                    DeleteObject(hfont);
                    continue;
                }
                let mut gw = gm.gmBlackBoxX as usize;
                let mut gh = gm.gmBlackBoxY as usize;
                let mut bitmap = Vec::new();
                if need > 0 && gw > 0 && gh > 0 {
                    let Some(expected) = gw.checked_mul(gh) else {
                        SelectObject(hdc, prev);
                        DeleteObject(hfont);
                        continue;
                    };
                    let mut raw = vec![0u8; need as usize];
                    let got = GetGlyphOutlineW(
                        hdc,
                        code as u32,
                        GGO_GRAY8_BITMAP,
                        &mut gm,
                        need,
                        raw.as_mut_ptr() as *mut c_void,
                        &mat,
                    );
                    if got == gdi_err {
                        SelectObject(hdc, prev);
                        DeleteObject(hfont);
                        continue;
                    }
                    let stride = (gw + 3) & !3;
                    bitmap.resize(expected, 0);
                    for row in 0..gh {
                        let src_off = row * stride;
                        let dst_off = row * gw;
                        if src_off + gw <= raw.len() {
                            for col in 0..gw {
                                let v = raw[src_off + col] as u16;
                                bitmap[dst_off + col] = ((v * 255 + 32) / 64).min(255) as u8;
                            }
                        }
                    }
                } else {
                    gw = 0;
                    gh = 0;
                }
                if bitmap.len() < gw.saturating_mul(gh) {
                    gw = 0;
                    gh = 0;
                    bitmap.clear();
                }
                SelectObject(hdc, prev);
                DeleteObject(hfont);
                DeleteDC(hdc);
                return Some(SystemGlyph {
                    xmin: gm.gmptGlyphOrigin.x,
                    ymin: gm.gmptGlyphOrigin.y - gh as i32,
                    width: gw,
                    height: gh,
                    advance_width: gm.gmCellIncX as f32,
                    bitmap,
                });
            }
            DeleteDC(hdc);
            None
        }
    }

    pub fn battery_status() -> (Option<u8>, bool) {
        unsafe {
            let mut status: SYSTEM_POWER_STATUS = std::mem::zeroed();
            if GetSystemPowerStatus(&mut status) != 0 {
                let pct = (status.BatteryLifePercent <= 100).then_some(status.BatteryLifePercent);
                return (pct, status.ACLineStatus == 1);
            }
        }
        (None, false)
    }

    fn ft_to_u64(ft: FILETIME) -> u64 {
        ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
    }

    pub fn sample_system_stats(sampler: &mut CpuSampler) -> SystemStats {
        let mut stats = SystemStats::default();
        unsafe {
            let mut idle: FILETIME = std::mem::zeroed();
            let mut kernel: FILETIME = std::mem::zeroed();
            let mut user: FILETIME = std::mem::zeroed();
            if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
                let i = ft_to_u64(idle);
                let k = ft_to_u64(kernel);
                let u = ft_to_u64(user);
                if sampler.initialized {
                    let di = i.saturating_sub(sampler.prev_idle);
                    let dk = k.saturating_sub(sampler.prev_kernel);
                    let du = u.saturating_sub(sampler.prev_user);
                    let total = dk.saturating_add(du);
                    if total > 0 {
                        let busy = total.saturating_sub(di);
                        stats.cpu_pct = ((busy.saturating_mul(100)) / total).min(100) as u8;
                    }
                }
                sampler.prev_idle = i;
                sampler.prev_kernel = k;
                sampler.prev_user = u;
                sampler.initialized = true;
            }

            let mut mem: MEMORYSTATUSEX = std::mem::zeroed();
            mem.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut mem) != 0 {
                stats.ram_pct = mem.dwMemoryLoad.min(100) as u8;
                let gb = 1024.0 * 1024.0 * 1024.0;
                stats.ram_total_gb = (mem.ullTotalPhys as f64 / gb) as f32;
                stats.ram_used_gb =
                    ((mem.ullTotalPhys.saturating_sub(mem.ullAvailPhys)) as f64 / gb) as f32;
            }
        }
        stats
    }

    pub fn ping_host(host: &str) -> Result<u32, String> {
        let ipv4: Ipv4Addr = if let Ok(ip) = host.parse() {
            ip
        } else {
            (host, 80)
                .to_socket_addrs()
                .map_err(|_| format!("DNS gagal: {host}"))?
                .find_map(|addr| match addr {
                    std::net::SocketAddr::V4(v4) => Some(*v4.ip()),
                    _ => None,
                })
                .ok_or_else(|| format!("Tanpa IPv4: {host}"))?
        };
        let dest = u32::from_ne_bytes(ipv4.octets());
        let payload = b"awaken-ping-echo";
        let mut reply_buf = vec![0u8; std::mem::size_of::<ICMP_ECHO_REPLY>() + payload.len() + 32];
        unsafe {
            let handle = IcmpCreateFile();
            if handle.is_null() || handle == INVALID_HANDLE_VALUE {
                return Err("ICMP tidak tersedia".into());
            }
            let count = IcmpSendEcho(
                handle,
                dest,
                payload.as_ptr() as *const c_void,
                payload.len() as u16,
                ptr::null(),
                reply_buf.as_mut_ptr() as *mut c_void,
                reply_buf.len() as u32,
                1400,
            );
            IcmpCloseHandle(handle);
            if count == 0 || reply_buf.len() < std::mem::size_of::<ICMP_ECHO_REPLY>() {
                return Err("Timeout".into());
            }
            let reply = std::ptr::read_unaligned(reply_buf.as_ptr() as *const ICMP_ECHO_REPLY);
            if reply.Status != 0 {
                return Err(format!("ICMP err {}", reply.Status));
            }
            Ok(reply.RoundTripTime)
        }
    }

    pub fn suppress_osd_hwnd(hwnd_raw: isize) -> bool {
        let hwnd = hwnd_raw as *mut c_void as HWND;
        if hwnd.is_null() {
            return false;
        }
        unsafe {
            if GetWindowTextLengthW(hwnd) != 0 {
                return false;
            }
            let mut cls = [0u16; 64];
            let len = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32);
            if len <= 0 {
                return false;
            }
            let name = String::from_utf16_lossy(&cls[..len as usize]);
            let is_win11_osd = name == "XamlExplorerHostIslandWindow";
            let is_win10_osd = name == "NativeHWNDHost";
            if !is_win11_osd && !is_win10_osd {
                return false;
            }
            let mut wr: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut wr) == 0 {
                return false;
            }
            let w = wr.right - wr.left;
            let h = wr.bottom - wr.top;
            if !(110..=520).contains(&w) || !(32..=180).contains(&h) {
                return false;
            }
            if is_win11_osd {
                let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let mut mi: MONITORINFO = std::mem::zeroed();
                mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(hmon, &mut mi) != 0 {
                    let mw = mi.rcMonitor.right - mi.rcMonitor.left;
                    let mh = mi.rcMonitor.bottom - mi.rcMonitor.top;
                    let cx = (wr.left + wr.right) / 2;
                    let mcx = mi.rcMonitor.left + mw / 2;
                    let rel_top = wr.top - mi.rcMonitor.top;
                    if mw > 0 && mh > 0 && ((cx - mcx).abs() > mw / 5 || rel_top < (mh * 55) / 100) {
                        return false;
                    }
                }
            }
            if IsWindowVisible(hwnd) != 0 {
                ShowWindow(hwnd, SW_HIDE);
            }
            true
        }
    }

    pub fn suppress_legacy_osd_window() -> bool {
        let mut hid_any = false;
        for cls_name in ["XamlExplorerHostIslandWindow", "NativeHWNDHost"] {
            let cls = wide(cls_name);
            let mut cur: HWND = ptr::null_mut();
            loop {
                cur = unsafe { FindWindowExW(ptr::null_mut(), cur, cls.as_ptr(), ptr::null()) };
                if cur.is_null() {
                    break;
                }
                if suppress_osd_hwnd(cur as isize) {
                    hid_any = true;
                }
            }
        }
        hid_any
    }

    pub fn send_vk(vk: u8) {
        unsafe {
            keybd_event(vk, 0, 0, 0);
            keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
        }
    }

    pub fn lock_workstation() {
        unsafe {
            let _ = LockWorkStation();
        }
    }

    pub fn sleep_system() {
        unsafe {
            let _ = SetSuspendState(false, false, false);
        }
    }

    pub fn restart_system() {
        let _ = std::process::Command::new("shutdown.exe")
            .args(["/r", "/t", "0"])
            .creation_flags(0x0800_0000)
            .spawn();
    }

    pub fn shutdown_system() {
        let _ = std::process::Command::new("shutdown.exe")
            .args(["/s", "/t", "0"])
            .creation_flags(0x0800_0000)
            .spawn();
    }
}

#[cfg(windows)]
#[allow(unused_imports)]
pub use imp::{
    ComGuard, DibSurface, battery_status, clipboard_get_text, clipboard_set_text,
    enumerate_monitors, focus_existing_instance, is_autostart_enabled, lock_workstation,
    memory_metrics, monitor_dpi_scale, pick_open_file, ping_host, process_basename_from_pid,
    rasterize_system_glyph, resolve_target_monitor, restart_system, sample_system_stats, send_vk,
    set_autostart_enabled, shell_open, shutdown_system, sleep_system, suppress_legacy_osd_window,
    suppress_osd_hwnd, trim_working_set, try_acquire_single_instance,
    wait_for_previous_instance_exit,
};

#[cfg(target_os = "linux")]
pub use crate::linux_sys::{
    battery_status, clipboard_get_text, clipboard_set_text, enumerate_monitors,
    focus_existing_instance, is_autostart_enabled, lock_workstation, memory_metrics, ping_host,
    restart_system, sample_system_stats, set_autostart_enabled, shell_open, shutdown_system,
    sleep_system, trim_working_set, try_acquire_single_instance, wait_for_previous_instance_exit,
};
#[cfg(target_os = "linux")]
pub fn resolve_target_monitor(_mode: &str, _cursor_pt: Option<(i32, i32)>) -> MonitorRect {
    enumerate_monitors()[0]
}
#[cfg(target_os = "linux")]
pub fn monitor_dpi_scale(_mon: &MonitorRect, _fallback_hwnd: isize) -> f32 {
    1.0
}
#[cfg(target_os = "linux")]
pub fn pick_open_file(
    _owner: isize,
    title: &str,
    _filter_pairs: &[(&str, &str)],
) -> Option<std::path::PathBuf> {
    crate::linux_sys::pick_open_file(title)
}
#[cfg(target_os = "linux")]
pub fn rasterize_system_glyph(_ch: char, _px_size: f32, _weight: u16) -> Option<SystemGlyph> {
    None
}
#[cfg(target_os = "linux")]
pub fn suppress_osd_hwnd(_hwnd_raw: isize) -> bool {
    false
}
#[cfg(target_os = "linux")]
pub fn suppress_legacy_osd_window() -> bool {
    false
}
#[cfg(target_os = "linux")]
pub fn send_vk(_vk: u8) {}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn try_acquire_single_instance() -> bool {
    true
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn focus_existing_instance(_open_console: bool) -> bool {
    false
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn wait_for_previous_instance_exit(_max_wait_ms: u64) {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn memory_metrics() -> MemoryMetrics {
    MemoryMetrics::default()
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn trim_working_set() {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn enumerate_monitors() -> Vec<MonitorRect> {
    vec![MonitorRect {
        index: 1,
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
        is_primary: true,
    }]
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn resolve_target_monitor(_mode: &str, _cursor_pt: Option<(i32, i32)>) -> MonitorRect {
    enumerate_monitors()[0]
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn monitor_dpi_scale(_mon: &MonitorRect, _fallback_hwnd: isize) -> f32 {
    1.0
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn shell_open(_target: &str) -> bool {
    false
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn clipboard_set_text(_text: &str) -> bool {
    false
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn clipboard_get_text() -> Option<String> {
    None
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn pick_open_file(_owner: isize, _title: &str, _filter_pairs: &[(&str, &str)]) -> Option<std::path::PathBuf> {
    None
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn is_autostart_enabled() -> bool {
    false
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn set_autostart_enabled(_enabled: bool) -> Result<(), String> {
    Ok(())
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn rasterize_system_glyph(_ch: char, _px_size: f32, _weight: u16) -> Option<SystemGlyph> {
    None
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn battery_status() -> (Option<u8>, bool) {
    (None, false)
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn sample_system_stats(_sampler: &mut CpuSampler) -> SystemStats {
    SystemStats::default()
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn ping_host(_host: &str) -> Result<u32, String> {
    Err("Unsupported".into())
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn suppress_osd_hwnd(_hwnd_raw: isize) -> bool {
    false
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn suppress_legacy_osd_window() -> bool {
    false
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn send_vk(_vk: u8) {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn lock_workstation() {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn sleep_system() {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn restart_system() {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn shutdown_system() {}
