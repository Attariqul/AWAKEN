use crate::app_core::AppCore;
use crate::console_ui;
use crate::gfx::{date_label_id, hhmm_now, hhmmss_now};
use crate::island_ui::{CanvasMode, HitRect, IslandAction, IslandRenderer, IslandTab, IslandViewModel};
use crate::models::{
    AiAccountWithLatest, AiProviderAccount, AiUsageSnapshot, Alarm, AppSnapshot, BudgetProgress,
    CashFlowSummary, Habit, HabitStreakReport, MediaPrivacyStatus, NotchToastPayload,
    NotificationAccessInfo, NotificationAppRule, ScheduleItem,
};
use crate::win_sys;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

#[cfg(windows)]
mod host {
    use super::*;
    use crate::console_win;
    use crate::events::{AppEvent, ShortcutAction, WM_APP_EVENT};
    use crate::island_ui::hit_test;
    use crate::win32_notch;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::mpsc::Receiver;
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
        CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
        HBITMAP, HDC, ReleaseDC, SelectObject,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    };
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CS_DBLCLKS, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
        DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetCursorPos, GetMessageW,
        GetWindowLongPtrW, HWND_TOPMOST, IDC_ARROW, KillTimer, LoadCursorW, LoadIconW, MF_CHECKED,
        MF_SEPARATOR, MF_STRING, MSG, PM_REMOVE, PeekMessageW, PostQuitMessage, RegisterClassExW,
        SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetForegroundWindow, SetTimer,
        SetWindowLongPtrW, SetWindowPos, ShowWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
        TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, ULW_ALPHA,
        UpdateLayeredWindow, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_KEYDOWN,
        WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL,
        WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST, WS_POPUP,
    };

    const WM_MOUSELEAVE: u32 = 0x02A3;

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmFlush() -> i32;
    }

    const WM_TRAY_ICON: u32 = 0x8000 + 18;
    const WM_APP_SHOW_ISLAND: u32 = 0x8000 + 20;
    const WM_APP_OPEN_CONSOLE: u32 = 0x8000 + 21;
    const TIMER_CLOCK_FS: usize = 1;
    const TIMER_HOVER_LEAVE: usize = 2;

    const MENU_CONSOLE: usize = 1001;
    const MENU_SHAPE: usize = 1002;
    const MENU_MONITOR: usize = 1003;
    const MENU_THEME: usize = 1004;
    const MENU_FS_HIDE: usize = 1005;
    const MENU_AUTOSTART: usize = 1006;
    const MENU_SYNC: usize = 1007;
    const MENU_MINI: usize = 1008;
    const MENU_QUIT: usize = 1009;

    struct DibSurface {
        hdc: HDC,
        hbmp: HBITMAP,
        prev: *mut c_void,
        bits: *mut u8,
        w: u32,
        h: u32,
    }

    impl DibSurface {
        unsafe fn new(w: u32, h: u32) -> Option<Self> {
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

        fn slice_mut(&mut self) -> &mut [u8] {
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

    struct IslandHost {
        core: Arc<AppCore>,
        rx: Receiver<AppEvent>,
        hwnd: HWND,
        vm: IslandViewModel,
        renderer: IslandRenderer,
        dib: Option<DibSurface>,
        hits: Vec<HitRect>,
        dpi: f32,
        last_mode: CanvasMode,
        last_frame: Instant,
        tray_added: bool,
        hidden_by_fs: bool,
        tracking_mouse: bool,
    }

    impl IslandHost {
        fn sync_snapshot(&mut self) {
            if let Ok(snap) = self.core.snapshot() {
                self.vm.snapshot = Some(snap);
            }
            self.vm.notifications = self.core.alarm.get_notifications();
            self.vm.privacy = self.core.privacy.current();
            self.vm.settings = self.core.settings();
            self.vm.memory = win_sys::memory_metrics();
        }

        fn reposition_and_render(&mut self) {
            let mode = self.vm.canvas_mode();
            let (lw, lh) = IslandViewModel::canvas_logical_size(mode);
            let mon = win_sys::resolve_target_monitor(&self.vm.settings.monitor_mode, None);
            let dpi = win_sys::monitor_dpi_scale(&mon, self.hwnd);
            self.dpi = dpi;
            let fb_w = ((lw * dpi).round() as u32).max(16);
            let fb_h = ((lh * dpi).round() as u32).max(16);

            let mode_changed = mode != self.last_mode;
            if mode_changed && mode == CanvasMode::Compact {
                // Release expanded buffers immediately when collapsing back to idle pill
                self.renderer.release_surface();
                self.dib = None;
            }
            self.last_mode = mode;

            let need_dib = self
                .dib
                .as_ref()
                .map(|d| d.w != fb_w || d.h != fb_h)
                .unwrap_or(true);
            if need_dib {
                self.dib = unsafe { DibSurface::new(fb_w, fb_h) };
            }
            let Some(dib) = self.dib.as_mut() else {
                return;
            };

            self.renderer.render_to_bgra(
                &self.vm,
                dpi,
                mode,
                dib.slice_mut(),
                fb_w,
                fb_h,
                &mut self.hits,
            );

            let x = mon.left + (mon.width() - fb_w as i32) / 2;
            let y = mon.top;
            let mut dst_pt = POINT { x, y };
            let mut src_pt = POINT { x: 0, y: 0 };
            let mut size = SIZE {
                cx: fb_w as i32,
                cy: fb_h as i32,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            unsafe {
                let screen = GetDC(ptr::null_mut());
                let _ = UpdateLayeredWindow(
                    self.hwnd,
                    screen,
                    &mut dst_pt,
                    &mut size,
                    dib.hdc,
                    &mut src_pt,
                    0,
                    &blend,
                    ULW_ALPHA,
                );
                ReleaseDC(ptr::null_mut(), screen);
            }

            if mode_changed && mode == CanvasMode::Compact {
                win_sys::trim_working_set();
            }
        }

        fn add_tray(&mut self) {
            unsafe {
                let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
                nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                nid.hWnd = self.hwnd;
                nid.uID = 1;
                nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
                nid.uCallbackMessage = WM_TRAY_ICON;
                let hinst = GetModuleHandleW(ptr::null());
                nid.hIcon = LoadIconW(hinst, 1 as *const u16);
                let tip = win_sys::wide("AWAKEN · Native Dynamic Island");
                let n = tip.len().min(nid.szTip.len());
                nid.szTip[..n].copy_from_slice(&tip[..n]);
                self.tray_added = Shell_NotifyIconW(NIM_ADD, &nid) != 0;
            }
        }

        fn remove_tray(&mut self) {
            if self.tray_added {
                unsafe {
                    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
                    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                    nid.hWnd = self.hwnd;
                    nid.uID = 1;
                    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                }
                self.tray_added = false;
            }
        }

        fn show_context_menu(&mut self) {
            unsafe {
                let menu = CreatePopupMenu();
                if menu.is_null() {
                    return;
                }
                let add = |id: usize, text: &str, checked: bool| {
                    let w = win_sys::wide(text);
                    let flags = MF_STRING | if checked { MF_CHECKED } else { 0 };
                    AppendMenuW(menu, flags, id, w.as_ptr());
                };
                add(MENU_CONSOLE, "Buka Console Penuh", false);
                AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
                add(MENU_SHAPE, "Mode Flush Notch (vs Pill)", self.vm.settings.notch_mode);
                add(MENU_MINI, "Mode Ultra-Mini", self.vm.ultra_mini);
                add(MENU_MONITOR, &format!("Ganti Monitor ({})", self.vm.settings.monitor_mode), false);
                add(MENU_THEME, "Mode Gelap", self.vm.settings.theme_mode != "light");
                add(MENU_FS_HIDE, "Fullscreen Auto-Hide", self.vm.settings.fullscreen_auto_hide);
                add(MENU_AUTOSTART, "Jalankan Saat Boot", self.vm.settings.auto_start);
                AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
                add(MENU_SYNC, "Sinkronisasi LAN Sekarang", false);
                add(MENU_QUIT, "Keluar AWAKEN", false);

                let mut pt = POINT { x: 0, y: 0 };
                let _ = GetCursorPos(&mut pt);
                let _ = SetForegroundWindow(self.hwnd);
                let cmd = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_LEFTALIGN,
                    pt.x,
                    pt.y,
                    0,
                    self.hwnd,
                    ptr::null(),
                ) as usize;
                DestroyMenu(menu);

                match cmd {
                    MENU_CONSOLE => console_win::open_or_focus(self.core.clone(), None),
                    MENU_SHAPE => self.perform_action(IslandAction::ToggleNotchMode),
                    MENU_MINI => {
                        self.vm.ultra_mini = !self.vm.ultra_mini;
                        self.reposition_and_render();
                    }
                    MENU_MONITOR => self.perform_action(IslandAction::CycleMonitorMode),
                    MENU_THEME => self.perform_action(IslandAction::ToggleTheme),
                    MENU_FS_HIDE => self.perform_action(IslandAction::ToggleFullscreenHide),
                    MENU_AUTOSTART => self.perform_action(IslandAction::ToggleAutostart),
                    MENU_SYNC => self.perform_action(IslandAction::SyncNow),
                    MENU_QUIT => self.perform_action(IslandAction::Quit),
                    _ => {}
                }
            }
        }

        fn perform_action(&mut self, action: IslandAction) {
            match action {
                IslandAction::SelectTab(tab) => {
                    self.vm.active_tab = tab;
                    self.vm.scroll_y = 0.0;
                    if tab == IslandTab::Notifications {
                        self.core.alarm.mark_all_notifications_read();
                    }
                }
                IslandAction::Expand => {
                    self.vm.ultra_mini = false;
                    self.vm.expanded = true;
                    self.vm.memory = win_sys::memory_metrics();
                }
                IslandAction::Collapse => {
                    self.vm.expanded = false;
                    self.vm.hovered = false;
                    self.vm.scroll_y = 0.0;
                }
                IslandAction::OpenConsole(tab) => {
                    self.vm.expanded = false;
                    self.vm.hovered = false;
                    console_win::open_or_focus(self.core.clone(), tab);
                }
                IslandAction::ToggleMicMute => {
                    let _ = self.core.toggle_mic_mute();
                }
                IslandAction::DismissAlarm { mark_habit } => {
                    let _ = self.core.dismiss_active_alarm(mark_habit, false);
                    self.vm.active_alarm = None;
                }
                IslandAction::SnoozeAlarm => {
                    let _ = self.core.snooze_active_alarm();
                    self.vm.active_alarm = None;
                }
                IslandAction::ToastPrev => {
                    if !self.vm.toast_queue.is_empty() {
                        self.vm.toast_idx = if self.vm.toast_idx == 0 {
                            self.vm.toast_queue.len() - 1
                        } else {
                            self.vm.toast_idx - 1
                        };
                        self.vm.toast_progress = 1.0;
                    }
                }
                IslandAction::ToastNext => {
                    if !self.vm.toast_queue.is_empty() {
                        self.vm.toast_idx = (self.vm.toast_idx + 1) % self.vm.toast_queue.len();
                        self.vm.toast_progress = 1.0;
                    }
                }
                IslandAction::ToastDismiss => {
                    self.vm.advance_or_dismiss_toast();
                }
                IslandAction::ToastJump(tab, console) => {
                    self.vm.advance_or_dismiss_toast();
                    if let Some(ct) = console {
                        self.vm.expanded = false;
                        console_win::open_or_focus(self.core.clone(), Some(ct));
                    } else if let Some(it) = tab {
                        self.vm.expanded = true;
                        self.vm.active_tab = it;
                    }
                }
                IslandAction::LogHabitDone(hid) => {
                    let today = crate::finance::today_local_ymd();
                    let _ = self.core.log_habit(&hid, &today, "done", "");
                    self.sync_snapshot();
                }
                IslandAction::MarkAllRead => {
                    self.core.alarm.mark_all_notifications_read();
                }
                IslandAction::DismissNotif(id) => {
                    self.core.alarm.dismiss_notification(&id);
                }
                IslandAction::ClearNotifs => {
                    self.core.alarm.clear_all_notifications();
                }
                IslandAction::ToggleNotchMode => {
                    let _ = self.core.update_settings(|s| s.notch_mode = !s.notch_mode);
                    self.vm.settings = self.core.settings();
                }
                IslandAction::CycleMonitorMode => {
                    let _ = self.core.cycle_monitor_mode();
                    self.vm.settings = self.core.settings();
                }
                IslandAction::ToggleTheme => {
                    let _ = self.core.update_settings(|s| {
                        s.theme_mode = if s.theme_mode == "light" { "dark" } else { "light" }.to_string();
                    });
                    self.vm.settings = self.core.settings();
                }
                IslandAction::ToggleFullscreenHide => {
                    let _ = self.core.update_settings(|s| s.fullscreen_auto_hide = !s.fullscreen_auto_hide);
                    self.vm.settings = self.core.settings();
                }
                IslandAction::ToggleAutostart => {
                    let _ = self.core.update_settings(|s| s.auto_start = !s.auto_start);
                    self.vm.settings = self.core.settings();
                }
                IslandAction::SyncNow => {
                    self.core.sync_all_peers_async(|_| {});
                }
                IslandAction::Quit => {
                    self.core.request_exit();
                }
            }
            self.reposition_and_render();
        }

        fn drain_events(&mut self) -> bool {
            let mut dirty = false;
            while let Ok(ev) = self.rx.try_recv() {
                dirty = true;
                match ev {
                    AppEvent::DataChanged | AppEvent::AiTokensUpdated | AppEvent::RemoteDataUpdated => {
                        self.sync_snapshot();
                    }
                    AppEvent::SettingsChanged => {
                        self.vm.settings = self.core.settings();
                    }
                    AppEvent::MediaPrivacyChanged(p) => {
                        self.vm.privacy = p;
                    }
                    AppEvent::AlarmRing(alarm) => {
                        self.vm.active_alarm = Some(alarm);
                        self.vm.ultra_mini = false;
                        self.show_window();
                    }
                    AppEvent::AlarmCleared(_) | AppEvent::RemoteAlarmDismissed(_) => {
                        self.vm.active_alarm = None;
                        self.sync_snapshot();
                    }
                    AppEvent::NotificationAdded(_) => {}
                    AppEvent::NotificationsUpdated(list) => {
                        self.vm.notifications = list;
                    }
                    AppEvent::NotchToast(toast) => {
                        self.vm.push_toast(toast);
                        self.vm.ultra_mini = false;
                    }
                    AppEvent::NotificationAccessChanged(_) | AppEvent::NotificationRulesUpdated(_) => {
                        self.sync_snapshot();
                    }
                    AppEvent::Shortcut(act) => match act {
                        ShortcutAction::ToggleExpand => {
                            self.vm.ultra_mini = false;
                            self.vm.expanded = !self.vm.expanded;
                        }
                        ShortcutAction::ToggleConsole => {
                            console_win::open_or_focus(self.core.clone(), None);
                        }
                        ShortcutAction::SyncNow => {
                            self.core.sync_all_peers_async(|_| {});
                        }
                        ShortcutAction::OpenNotifications => {
                            self.vm.ultra_mini = false;
                            self.vm.expanded = true;
                            self.vm.active_tab = IslandTab::Notifications;
                        }
                        ShortcutAction::SnoozeAlarm => {
                            let _ = self.core.snooze_active_alarm();
                            self.vm.active_alarm = None;
                        }
                        ShortcutAction::DismissAlarm => {
                            let _ = self.core.dismiss_active_alarm(false, false);
                            self.vm.active_alarm = None;
                        }
                    },
                    AppEvent::OpenConsole(tab) => {
                        console_win::open_or_focus(self.core.clone(), tab);
                    }
                    AppEvent::RequestExit => {
                        unsafe {
                            DestroyWindow(self.hwnd);
                        }
                        return false;
                    }
                }
            }
            if dirty {
                self.reposition_and_render();
            }
            true
        }

        fn show_window(&mut self) {
            unsafe {
                ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | 0x0001 | 0x0002,
                );
            }
            self.hidden_by_fs = false;
        }

        fn update_fullscreen_visibility(&mut self) {
            let should_hide = self.vm.settings.fullscreen_auto_hide
                && self.vm.active_alarm.is_none()
                && !self.vm.expanded
                && win32_notch::is_fullscreen_or_busy_active();
            if should_hide && !self.hidden_by_fs {
                self.hidden_by_fs = true;
                unsafe {
                    ShowWindow(self.hwnd, SW_HIDE);
                }
            } else if !should_hide && self.hidden_by_fs {
                self.show_window();
                self.reposition_and_render();
            }
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let ptr_val = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        if ptr_val == 0 {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let host = &mut *(ptr_val as *mut IslandHost);

        match msg {
            WM_APP_EVENT => {
                host.drain_events();
                return 0;
            }
            WM_APP_SHOW_ISLAND => {
                host.show_window();
                host.reposition_and_render();
                return 0;
            }
            WM_APP_OPEN_CONSOLE => {
                console_win::open_or_focus(host.core.clone(), None);
                return 0;
            }
            WM_TIMER => {
                if wparam == TIMER_CLOCK_FS {
                    let prev_min = host.vm.clock_hhmm.clone();
                    host.vm.refresh_clock();
                    host.update_fullscreen_visibility();
                    if host.vm.hovered || host.vm.expanded || prev_min != host.vm.clock_hhmm {
                        host.vm.memory = win_sys::memory_metrics();
                        host.reposition_and_render();
                    }
                } else if wparam == TIMER_HOVER_LEAVE {
                    KillTimer(hwnd, TIMER_HOVER_LEAVE);
                    let mut pt = POINT { x: 0, y: 0 };
                    let _ = GetCursorPos(&mut pt);
                    let mut rc = std::mem::zeroed();
                    windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rc);
                    let lx = (pt.x - rc.left) as f32 / host.dpi;
                    let ly = (pt.y - rc.top) as f32 / host.dpi;
                    let (bx, by, bw, bh) = host.vm.interactive_bounds(host.last_mode);
                    let still_in = lx >= bx - 6.0 && lx <= bx + bw + 6.0 && ly >= by && ly <= by + bh + 8.0;
                    if !still_in {
                        host.vm.hovered = false;
                        host.vm.toast_paused = false;
                        host.vm.hover_pos = None;
                        if host.vm.expanded {
                            host.vm.expanded = false;
                        }
                        host.reposition_and_render();
                    }
                }
                return 0;
            }
            WM_MOUSEMOVE => {
                let lx = (lparam & 0xFFFF) as i16 as f32 / host.dpi;
                let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / host.dpi;
                let (bx, by, bw, bh) = host.vm.interactive_bounds(host.last_mode);
                let inside = lx >= bx - 4.0 && lx <= bx + bw + 4.0 && ly >= by && ly <= by + bh + 4.0;
                host.vm.hover_pos = Some((lx, ly));
                if inside && !host.vm.hovered {
                    host.vm.hovered = true;
                    host.vm.toast_paused = true;
                    KillTimer(hwnd, TIMER_HOVER_LEAVE);
                } else if !inside && host.vm.hovered {
                    SetTimer(hwnd, TIMER_HOVER_LEAVE, 120, None);
                }
                if !host.tracking_mouse {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tme);
                    host.tracking_mouse = true;
                }
                if inside || host.vm.expanded {
                    host.reposition_and_render();
                }
                return 0;
            }
            WM_MOUSELEAVE => {
                host.tracking_mouse = false;
                SetTimer(hwnd, TIMER_HOVER_LEAVE, 120, None);
                return 0;
            }
            WM_LBUTTONDOWN => {
                let lx = (lparam & 0xFFFF) as i16 as f32 / host.dpi;
                let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / host.dpi;
                if let Some(act) = hit_test(&host.hits, lx, ly) {
                    host.perform_action(act);
                }
                return 0;
            }
            WM_LBUTTONDBLCLK => {
                if !host.vm.expanded && host.vm.active_alarm.is_none() {
                    host.vm.ultra_mini = !host.vm.ultra_mini;
                    host.vm.hovered = false;
                    host.reposition_and_render();
                }
                return 0;
            }
            WM_RBUTTONUP => {
                host.show_context_menu();
                return 0;
            }
            WM_MOUSEWHEEL => {
                if host.vm.expanded {
                    let delta = ((wparam >> 16) & 0xFFFF) as i16 as f32;
                    host.vm.scroll_y = (host.vm.scroll_y - delta * 0.4).max(0.0);
                    host.reposition_and_render();
                }
                return 0;
            }
            WM_KEYDOWN => {
                let vk = wparam as u32;
                if vk == 0x1B && host.vm.expanded {
                    host.perform_action(IslandAction::Collapse);
                } else if vk == 0x09 && host.vm.expanded {
                    let ctrl = (GetKeyState(0x11) as u16 & 0x8000) != 0;
                    let shift = (GetKeyState(0x10) as u16 & 0x8000) != 0;
                    if ctrl {
                        let next = host.vm.active_tab.next(if shift { -1 } else { 1 });
                        host.perform_action(IslandAction::SelectTab(next));
                    }
                }
                return 0;
            }
            WM_TRAY_ICON => {
                let evt = (lparam & 0xFFFF) as u32;
                if evt == 0x0202 {
                    console_win::open_or_focus(host.core.clone(), None);
                } else if evt == 0x0205 {
                    host.show_context_menu();
                }
                return 0;
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                host.reposition_and_render();
                return 0;
            }
            WM_DESTROY => {
                KillTimer(hwnd, TIMER_CLOCK_FS);
                KillTimer(hwnd, TIMER_HOVER_LEAVE);
                host.remove_tray();
                PostQuitMessage(0);
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    pub fn run(core: Arc<AppCore>, open_console_on_start: bool) -> Result<(), String> {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let hinst = GetModuleHandleW(ptr::null());
            let cls = win_sys::wide("AWAKENNativeIslandClass");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_DBLCLKS,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: LoadIconW(hinst, 1 as *const u16),
                hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                hbrBackground: ptr::null_mut(),
                lpszMenuName: ptr::null(),
                lpszClassName: cls.as_ptr(),
                hIconSm: LoadIconW(hinst, 1 as *const u16),
            };
            RegisterClassExW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                cls.as_ptr(),
                win_sys::wide("AWAKEN").as_ptr(),
                WS_POPUP,
                0,
                0,
                440,
                56,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null_mut(),
            );
            if hwnd.is_null() {
                return Err("Gagal membuat jendela Dynamic Island Win32.".into());
            }

            let rx = core.events.subscribe_island();
            core.events.set_island_hwnd(hwnd as isize);
            win32_notch::register_main_hwnd(hwnd as isize);

            let mut host = Box::new(IslandHost {
                core: core.clone(),
                rx,
                hwnd,
                vm: IslandViewModel::new(core.settings()),
                renderer: IslandRenderer::new(),
                dib: None,
                hits: Vec::with_capacity(32),
                dpi: 1.0,
                last_mode: CanvasMode::Compact,
                last_frame: Instant::now(),
                tray_added: false,
                hidden_by_fs: false,
                tracking_mouse: false,
            });
            host.sync_snapshot();
            host.add_tray();
            host.reposition_and_render();
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&mut *host) as *mut IslandHost as isize);
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SetTimer(hwnd, TIMER_CLOCK_FS, 1000, None);
            win_sys::trim_working_set();

            if open_console_on_start {
                console_win::open_or_focus(core.clone(), None);
            }

            let mut msg: MSG = std::mem::zeroed();
            loop {
                if host.vm.is_animating() {
                    while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                        if msg.message == 0x0012 {
                            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                            return Ok(());
                        }
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    let now = Instant::now();
                    let dt = now.duration_since(host.last_frame).as_secs_f32();
                    host.last_frame = now;
                    host.vm.step_animation(dt);
                    host.reposition_and_render();
                    let _ = DwmFlush();
                } else {
                    host.last_frame = Instant::now();
                    let res = GetMessageW(&mut msg, ptr::null_mut(), 0, 0);
                    if res <= 0 {
                        break;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            Ok(())
        }
    }
}

#[cfg(windows)]
pub use host::run;

#[cfg(not(windows))]
pub fn run(_core: Arc<AppCore>, _open_console_on_start: bool) -> Result<(), String> {
    Err("Native Dynamic Island hanya didukung di Windows.".into())
}

// ---------------------------------------------------------------------------
// Headless Preview Suite (--render-preview <dir>)
// ---------------------------------------------------------------------------

pub fn mock_snapshot() -> AppSnapshot {
    let mut balances = HashMap::new();
    balances.insert("w1".into(), 4_850_000);
    balances.insert("w2".into(), 1_250_000);
    let mut streaks = HashMap::new();
    streaks.insert(
        "h1".into(),
        HabitStreakReport {
            habit_id: "h1".into(),
            current_streak: 14,
            best_streak: 21,
            freezes_used_this_month: 0,
            freezes_remaining: 2,
            today_status: "done".into(),
            completion_rate_30d: 0.92,
        },
    );
    streaks.insert(
        "h2".into(),
        HabitStreakReport {
            habit_id: "h2".into(),
            current_streak: 6,
            best_streak: 10,
            freezes_used_this_month: 1,
            freezes_remaining: 1,
            today_status: "pending".into(),
            completion_rate_30d: 0.78,
        },
    );

    let ai = AiAccountWithLatest {
        account: AiProviderAccount {
            id: "ai-1".into(),
            provider: "openrouter".into(),
            label: "OpenRouter Main".into(),
            base_url: None,
            org_or_project_id: None,
            monthly_budget_usd: Some(25.0),
            token_quota_limit: None,
            alert_threshold_pct: 20.0,
            refresh_interval_sec: 300,
            enabled: true,
            api_key_masked: "sk-o••••8f21".into(),
            last_alerted_date: None,
            created_at: String::new(),
            updated_at: String::new(),
        },
        latest: Some(AiUsageSnapshot {
            id: "s1".into(),
            account_id: "ai-1".into(),
            fetched_at: "2026-12-27T15:00:00Z".into(),
            status: "ok".into(),
            metric_kind: "balance_usd".into(),
            balance_usd: Some(18.50),
            spent_usd: Some(6.50),
            limit_usd: Some(25.0),
            tokens_used: Some(124_000),
            tokens_remaining: Some(876_000),
            tokens_limit: Some(1_000_000),
            requests_remaining: Some(28),
            requests_limit: Some(30),
            remaining_pct: Some(74.0),
            reset_at: None,
            error_message: None,
        }),
    };

    let ai2 = AiAccountWithLatest {
        account: AiProviderAccount {
            id: "ai-2".into(),
            provider: "gemini".into(),
            label: "Gemini Pro".into(),
            base_url: None,
            org_or_project_id: None,
            monthly_budget_usd: Some(10.0),
            token_quota_limit: Some(2_000_000),
            alert_threshold_pct: 15.0,
            refresh_interval_sec: 300,
            enabled: true,
            api_key_masked: "AIza••••9c4a".into(),
            last_alerted_date: None,
            created_at: String::new(),
            updated_at: String::new(),
        },
        latest: Some(AiUsageSnapshot {
            id: "s2".into(),
            account_id: "ai-2".into(),
            fetched_at: "2026-12-27T15:00:00Z".into(),
            status: "ok".into(),
            metric_kind: "rate_limit".into(),
            balance_usd: None,
            spent_usd: None,
            limit_usd: None,
            tokens_used: Some(320_000),
            tokens_remaining: Some(1_680_000),
            tokens_limit: Some(2_000_000),
            requests_remaining: Some(55),
            requests_limit: Some(60),
            remaining_pct: Some(84.0),
            reset_at: None,
            error_message: None,
        }),
    };

    let mut cat = HashMap::new();
    cat.insert("Makan".into(), 920_000);
    cat.insert("Transport".into(), 410_000);
    cat.insert("Belanja".into(), 630_000);
    cat.insert("Tagihan".into(), 380_000);

    let today_wd = crate::gfx::today_weekday_1_7();
    AppSnapshot {
        device_id: "pc-preview".into(),
        device_name: "AWAKEN Desktop".into(),
        platform: "windows".into(),
        app_version: env!("CARGO_PKG_VERSION").into(),
        local_ips: vec!["192.168.1.42".into()],
        wallets: vec![
            crate::models::Wallet {
                id: "w1".into(),
                name: "BCA Utama".into(),
                wallet_type: "bank".into(),
                initial_balance: 4_850_000,
                is_archived: false,
                created_at: String::new(),
                updated_at: String::new(),
                deleted_at: None,
                updated_by_device: "pc-preview".into(),
            },
            crate::models::Wallet {
                id: "w2".into(),
                name: "GoPay".into(),
                wallet_type: "ewallet".into(),
                initial_balance: 1_250_000,
                is_archived: false,
                created_at: String::new(),
                updated_at: String::new(),
                deleted_at: None,
                updated_by_device: "pc-preview".into(),
            },
        ],
        wallet_balances: balances,
        transactions: vec![],
        budgets: vec![],
        budget_progresses: vec![BudgetProgress {
            budget_id: "b1".into(),
            category: "Makan".into(),
            period_type: "monthly".into(),
            spent: 920_000,
            limit: 1_200_000,
            ratio: 0.766,
            health: "warning".into(),
            period_start: "2026-12-01".into(),
            period_end: "2026-12-31".into(),
        }],
        cash_flow: CashFlowSummary {
            total_balance: 6_100_000,
            monthly_income: 5_500_000,
            monthly_expense: 2_340_000,
            net_cash_flow: 3_160_000,
            expense_by_category: cat,
        },
        habits: vec![
            Habit {
                id: "h1".into(),
                title: "Olahraga Pagi 30m".into(),
                category: "Kesehatan".into(),
                schedule_type: "daily".into(),
                schedule_config: serde_json::json!({}),
                start_date: "2026-12-01".into(),
                freeze_quota: 2,
                is_archived: false,
                created_at: String::new(),
                updated_at: String::new(),
                deleted_at: None,
                updated_by_device: "pc-preview".into(),
            },
            Habit {
                id: "h2".into(),
                title: "Baca Buku Teknis".into(),
                category: "Belajar".into(),
                schedule_type: "daily".into(),
                schedule_config: serde_json::json!({}),
                start_date: "2026-12-01".into(),
                freeze_quota: 2,
                is_archived: false,
                created_at: String::new(),
                updated_at: String::new(),
                deleted_at: None,
                updated_by_device: "pc-preview".into(),
            },
        ],
        habit_logs: vec![],
        habit_streaks: streaks,
        alarms: vec![Alarm {
            id: "a1".into(),
            title: "Bangun & Olahraga".into(),
            time_hhmm: "05:30".into(),
            repeat_rule: "daily".into(),
            repeat_config: serde_json::json!({}),
            enabled: true,
            snooze_min: 5,
            sync_dismiss: true,
            linked_habit_id: Some("h1".into()),
            last_dismissed_at: None,
            created_at: String::new(),
            updated_at: String::new(),
            deleted_at: None,
            updated_by_device: "pc-preview".into(),
        }],
        quiet_hours: Default::default(),
        schedule_items: vec![
            ScheduleItem {
                id: "sc1".into(),
                title: "Arsitektur Komputer".into(),
                day_of_week: today_wd,
                start_time: "08:00".into(),
                end_time: "09:40".into(),
                category: "Kuliah".into(),
                location: "R.302".into(),
                note: String::new(),
                source: "excel".into(),
                linked_alarm_id: None,
                created_at: String::new(),
                updated_at: String::new(),
                deleted_at: None,
                updated_by_device: "pc-preview".into(),
            },
            ScheduleItem {
                id: "sc2".into(),
                title: "Review Sprint AWAKEN".into(),
                day_of_week: today_wd,
                start_time: "23:15".into(),
                end_time: "23:55".into(),
                category: "Proyek".into(),
                location: "Online".into(),
                note: String::new(),
                source: "manual".into(),
                linked_alarm_id: None,
                created_at: String::new(),
                updated_at: String::new(),
                deleted_at: None,
                updated_by_device: "pc-preview".into(),
            },
        ],
        paired_devices: vec![],
        sync_logs: vec![],
        host_active: true,
        connected_ws_peer_id: None,
        theme_mode: "dark".into(),
        media_privacy: MediaPrivacyStatus {
            mic_active: true,
            mic_muted: false,
            has_mic_device: true,
            mic_apps: vec!["Discord".into()],
            camera_active: true,
            camera_apps: vec!["OBS".into()],
        },
        notification_rules: vec![NotificationAppRule {
            app_id: "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App".into(),
            display_name: "WhatsApp".into(),
            show_in_notch: true,
            auto_peek: true,
            allow_windows_banner: false,
            clear_from_action_center: false,
            updated_at: String::new(),
        }],
        notification_access: NotificationAccessInfo {
            has_package_identity: true,
            package_family_name: Some("Nerium.AWAKEN.Desktop".into()),
            access_status: "allowed".into(),
            listener_running: true,
            detail: "Listener aktif.".into(),
        },
        ai_accounts: vec![ai, ai2],
    }
}

pub fn render_preview_suite(out_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let mut renderer = IslandRenderer::new();
    let mut hits = Vec::new();
    let dpi = 2.0f32;

    let save = |renderer: &mut IslandRenderer, vm: &IslandViewModel, hits: &mut Vec<HitRect>, name: &str| -> Result<(), String> {
        let mode = vm.canvas_mode();
        let (lw, lh) = IslandViewModel::canvas_logical_size(mode);
        let fb_w = (lw * dpi).round() as u32;
        let fb_h = (lh * dpi).round() as u32;
        let mut bgra = vec![0u8; (fb_w * fb_h * 4) as usize];
        renderer.render_to_bgra(vm, dpi, mode, &mut bgra, fb_w, fb_h, hits);
        let mut rgba = vec![0u8; bgra.len()];
        crate::gfx::copy_premul_bgra_to_straight_rgba(&bgra, &mut rgba);
        image::save_buffer(out_dir.join(name), &rgba, fb_w, fb_h, image::ColorType::Rgba8)
            .map_err(|e| e.to_string())
    };

    let snap = mock_snapshot();
    let mut vm = IslandViewModel::new(crate::app_core::IslandSettings {
        theme_mode: "dark".into(),
        notch_mode: true,
        monitor_mode: "primary".into(),
        fullscreen_auto_hide: true,
        auto_start: false,
    });
    vm.snapshot = Some(snap.clone());
    vm.clock_hhmm = hhmm_now();
    vm.clock_hhmmss = hhmmss_now();
    vm.date_label = date_label_id();
    vm.memory = win_sys::MemoryMetrics {
        private_bytes: 6_200_000,
        working_set_bytes: 2_100_000,
        private_mb: 5.9,
        working_set_mb: 2.0,
    };

    save(&mut renderer, &vm, &mut hits, "01-island-compact-notch.png")?;

    vm.settings.notch_mode = false;
    vm.privacy = snap.media_privacy.clone();
    save(&mut renderer, &vm, &mut hits, "02-island-pill-privacy.png")?;

    vm.settings.notch_mode = true;
    vm.privacy = MediaPrivacyStatus::default();
    vm.ultra_mini = true;
    let (w, h, r) = vm.target_geometry();
    vm.cur_w = w; vm.cur_h = h; vm.cur_r = r;
    save(&mut renderer, &vm, &mut hits, "03-island-ultra-mini.png")?;

    vm.ultra_mini = false;
    vm.hovered = true;
    let (w, h, r) = vm.target_geometry();
    vm.cur_w = w; vm.cur_h = h; vm.cur_r = r;
    save(&mut renderer, &vm, &mut hits, "04-island-peek.png")?;

    vm.hovered = false;
    vm.push_toast(NotchToastPayload {
        id: "t1".into(),
        app_id: "WhatsApp".into(),
        app_name: "WhatsApp".into(),
        title: "Budi Santoso".into(),
        body: "Jadwal rapat sprint dipindahkan ke jam 14.00 WIB.".into(),
        timestamp: String::new(),
    });
    vm.push_toast(NotchToastPayload {
        id: "t2".into(),
        app_id: "AWAKEN AI".into(),
        app_name: "AWAKEN AI".into(),
        title: "Kuota Menipis".into(),
        body: "OpenRouter tersisa 18%.".into(),
        timestamp: String::new(),
    });
    vm.toast_progress = 0.68;
    let (w, h, r) = vm.target_geometry();
    vm.cur_w = w; vm.cur_h = h; vm.cur_r = r;
    save(&mut renderer, &vm, &mut hits, "05-island-toast.png")?;

    vm.toast_queue.clear();
    vm.active_alarm = snap.alarms.first().cloned();
    vm.anim_phase = 1.2;
    let (w, h, r) = vm.target_geometry();
    vm.cur_w = w; vm.cur_h = h; vm.cur_r = r;
    save(&mut renderer, &vm, &mut hits, "06-island-alarm.png")?;

    vm.active_alarm = None;
    vm.expanded = true;
    vm.notifications = vec![crate::models::IslandNotificationItem {
        id: "n1".into(),
        kind: "app_notification".into(),
        title: "WhatsApp · Budi Santoso".into(),
        subtitle: "Rapat sprint jam 14.00 WIB".into(),
        timestamp: String::new(),
        is_read: false,
        alarm: None,
        linked_habit_id: None,
        source_app: Some("WhatsApp".into()),
    }];
    let (w, h, r) = vm.target_geometry();
    vm.cur_w = w; vm.cur_h = h; vm.cur_r = r;
    for (tab, file) in [
        (IslandTab::Overview, "07-island-tab-overview.png"),
        (IslandTab::Notifications, "08-island-tab-notifications.png"),
        (IslandTab::Upcoming, "09-island-tab-upcoming.png"),
        (IslandTab::QuickSettings, "10-island-tab-settings.png"),
    ] {
        vm.active_tab = tab;
        save(&mut renderer, &vm, &mut hits, file)?;
    }

    console_ui::render_console_previews(out_dir, &snap)?;
    Ok(())
}
