use crate::app_core::AppCore;
use std::sync::Arc;

#[cfg(windows)]
mod host {
    use super::*;
    use crate::console_win;
    use crate::events::{AppEvent, ConsoleTab, WM_APP_EVENT};
    use crate::explorer_win;
    use crate::taskbar_sys::{self, AppBarRect, TaskbarItem};
    use crate::taskbar_ui::{hit_test, TaskbarAction, TaskbarHit, TaskbarRenderer, TaskbarViewModel};
    use crate::win32_notch;
    use crate::win_audio;
    use crate::win_sys::{self, CpuSampler};
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::sync::mpsc::Receiver;
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, EndPaint, GetDC, PAINTSTRUCT, ReleaseDC, SRCCOPY, ValidateRect,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
    use windows_sys::Win32::UI::Shell::{ABN_FULLSCREENAPP, ABN_POSCHANGED};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        DispatchMessageW, GWLP_USERDATA, GetCursorPos, GetMessageW, GetWindowLongPtrW, IDC_ARROW,
        KillTimer, LoadCursorW, MF_SEPARATOR, MF_STRING, MSG, PM_REMOVE, PeekMessageW,
        PostMessageW, PostQuitMessage, RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE,
        SetForegroundWindow, SetTimer, SetWindowLongPtrW, ShowWindow, TPM_BOTTOMALIGN,
        TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage,
        WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ENDSESSION, WM_ERASEBKGND,
        WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONUP,
        WM_TIMER, WNDCLASSEXW, WS_CLIPCHILDREN, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST, WS_POPUP,
    };

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmFlush() -> i32;
    }

    const WM_MOUSELEAVE: u32 = 0x02A3;
    const WM_APP_APPBAR: u32 = 0x8000 + 60;
    const WM_APP_WIN_EVENT: u32 = 0x8000 + 61;
    const WM_APP_SYNC_SETTINGS: u32 = 0x8000 + 62;
    const TIMER_TICK: usize = 1;
    const TIMER_WIN_DEBOUNCE: usize = 2;

    const MENU_EXPLORER: usize = 1;
    const MENU_CONSOLE: usize = 2;
    const MENU_SETTINGS: usize = 3;
    const MENU_RESTORE_WIN: usize = 4;
    const MENU_PIN_TOGGLE: usize = 10;
    const MENU_MINIMIZE_APP: usize = 11;
    const MENU_CLOSE_APP: usize = 12;

    static TASKBAR_HWND: AtomicIsize = AtomicIsize::new(0);
    static TASKBAR_STARTING: AtomicBool = AtomicBool::new(false);

    unsafe extern "system" fn win_event_cb(
        _hook: HWINEVENTHOOK,
        _event: u32,
        _hwnd: HWND,
        id_object: i32,
        _id_child: i32,
        _thread: u32,
        _time: u32,
    ) {
        if id_object != 0 {
            return;
        }
        let h = TASKBAR_HWND.load(Ordering::SeqCst);
        if h != 0 {
            let _ = PostMessageW(h as *mut c_void as HWND, WM_APP_WIN_EVENT, 0, 0);
        }
    }

    enum DeferredOp {
        None,
        DestroyWindow,
        ContextMenu { app_key: Option<String> },
    }

    struct TaskbarState {
        core: Arc<AppCore>,
        rx: Receiver<AppEvent>,
        hwnd: HWND,
        vm: TaskbarViewModel,
        renderer: TaskbarRenderer,
        dib: Option<win_sys::DibSurface>,
        hits: Vec<TaskbarHit>,
        dpi: f32,
        rect: AppBarRect,
        hidden_by_fs: bool,
        fs_from_appbar: bool,
        appbar_registered: bool,
        needs_redraw: bool,
        was_animating: bool,
        last_frame: Instant,
        cpu_sampler: CpuSampler,
        hooks: Vec<HWINEVENTHOOK>,
    }

    impl TaskbarState {
        fn logical_dims(&self) -> (f32, f32) {
            let dpi = self.dpi.max(1.0);
            (
                self.rect.width() as f32 / dpi,
                self.rect.height() as f32 / dpi,
            )
        }

        fn apply_appbar_and_shell(&mut self) {
            let s = self.core.settings();
            self.vm.is_dark = s.theme_mode != "light";
            self.vm.show_sys_stats = s.taskbar_show_sys_stats;
            let mon = win_sys::resolve_target_monitor(&s.monitor_mode, None);
            let dpi = win_sys::monitor_dpi_scale(&mon, self.hwnd);
            self.dpi = dpi;
            let h_px = ((s.taskbar_height.clamp(38, 64) as f32) * dpi).round() as i32;

            if !self.appbar_registered {
                self.appbar_registered = taskbar_sys::register_appbar(self.hwnd as isize, WM_APP_APPBAR);
            }
            self.rect = taskbar_sys::update_appbar_pos(self.hwnd as isize, mon, h_px);
            if s.taskbar_hide_windows_bar {
                taskbar_sys::hide_windows_taskbar();
            } else {
                taskbar_sys::restore_windows_taskbar();
            }
            self.needs_redraw = true;
        }

        fn refresh_windows(&mut self) {
            let s = self.core.settings();
            let running = taskbar_sys::enumerate_taskbar_windows(&[self.hwnd as isize]);
            self.vm.items = taskbar_sys::group_taskbar_items(&s.taskbar_pinned_apps, &running);
            self.vm.unread_notifications = self
                .core
                .alarm
                .get_notifications()
                .iter()
                .filter(|n| !n.is_read)
                .count();
            self.needs_redraw = true;
        }

        fn refresh_status(&mut self) {
            self.vm.refresh_clock();
            if self.vm.show_sys_stats {
                self.vm.sys_stats = win_sys::sample_system_stats(&mut self.cpu_sampler);
            }
            let (bat, ac) = win_sys::battery_status();
            self.vm.battery_pct = bat;
            self.vm.ac_plugged = ac;
            if let Some((lvl, muted)) = win_audio::get_master_volume() {
                self.vm.volume_pct = Some((lvl * 100.0).round() as u8);
                self.vm.muted = muted;
            }
            self.needs_redraw = true;
        }

        fn update_fullscreen(&mut self) {
            let s = self.core.settings();
            let should_hide = s.fullscreen_auto_hide
                && (self.fs_from_appbar || win32_notch::is_fullscreen_or_busy_active());
            self.core.set_fullscreen_game_mode(should_hide);
            if should_hide && !self.hidden_by_fs {
                self.hidden_by_fs = true;
                unsafe {
                    ShowWindow(self.hwnd, SW_HIDE);
                }
            } else if !should_hide && self.hidden_by_fs {
                self.hidden_by_fs = false;
                unsafe {
                    ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
                self.needs_redraw = true;
            }
        }

        fn render_and_present(&mut self) {
            if self.hidden_by_fs {
                return;
            }
            let fb_w = self.rect.width().max(64) as u32;
            let fb_h = self.rect.height().max(32) as u32;
            let need_dib = self
                .dib
                .as_ref()
                .map(|d| d.w != fb_w || d.h != fb_h)
                .unwrap_or(true);
            if need_dib {
                self.dib = unsafe { win_sys::DibSurface::new(fb_w, fb_h) };
            }
            let (lw, lh) = self.logical_dims();
            let Some(dib) = self.dib.as_mut() else {
                return;
            };
            self.renderer.render_to_bgra(
                &mut self.vm,
                lw,
                lh,
                self.dpi,
                dib.slice_mut(),
                fb_w,
                fb_h,
                &mut self.hits,
            );
            unsafe {
                let hdc = GetDC(self.hwnd);
                if !hdc.is_null() {
                    BitBlt(hdc, 0, 0, fb_w as i32, fb_h as i32, dib.hdc, 0, 0, SRCCOPY);
                    ReleaseDC(self.hwnd, hdc);
                }
                let _ = ValidateRect(self.hwnd, ptr::null());
            }
        }

        fn handle_action(&mut self, action: TaskbarAction) {
            match action {
                TaskbarAction::StartConsole => {
                    crate::start_menu::toggle_popup(self.core.clone(), self.rect);
                }
                TaskbarAction::OpenExplorer => {
                    explorer_win::open_or_focus(self.core.clone(), None);
                }
                TaskbarAction::Search => {
                    crate::launcher::toggle_popup(self.core.clone());
                }
                TaskbarAction::Notifications => {
                    console_win::open_or_focus(self.core.clone(), Some(ConsoleTab::Notifications));
                }
                TaskbarAction::ToggleMute => {
                    if let Some((lvl, muted)) = win_audio::toggle_master_mute() {
                        self.vm.volume_pct = Some((lvl * 100.0).round() as u8);
                        self.vm.muted = muted;
                        self.needs_redraw = true;
                    }
                }
                TaskbarAction::ShowDesktop => {
                    taskbar_sys::toggle_show_desktop();
                }
                TaskbarAction::AppClick(key) => {
                    if key == "awaken:console" {
                        console_win::open_or_focus(self.core.clone(), None);
                    } else if key == "awaken:explorer" {
                        explorer_win::open_or_focus(self.core.clone(), None);
                    } else if let Some(item) = self.vm.items.iter().find(|i| i.app_key == key) {
                        if let Some(first) = item
                            .windows
                            .iter()
                            .find(|w| w.is_active)
                            .or_else(|| item.windows.first())
                        {
                            taskbar_sys::focus_or_toggle_window(first.hwnd);
                        } else if !item.exe_path.is_empty() {
                            taskbar_sys::launch_exe(&item.exe_path);
                        }
                    }
                }
                _ => {}
            }
        }

        fn cleanup(&mut self) {
            for hook in self.hooks.drain(..) {
                unsafe {
                    let _ = UnhookWinEvent(hook);
                }
            }
            if self.appbar_registered {
                taskbar_sys::unregister_appbar(self.hwnd as isize);
                self.appbar_registered = false;
            }
            taskbar_sys::restore_windows_taskbar();
            win32_notch::register_taskbar_hwnd(0);
            self.core.events.unsubscribe_taskbar();
        }
    }

    unsafe fn state_cell(hwnd: HWND) -> Option<&'static RefCell<TaskbarState>> {
        let ptr_val = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        if ptr_val == 0 {
            None
        } else {
            Some(&*(ptr_val as *const RefCell<TaskbarState>))
        }
    }

    unsafe fn show_context_menu(hwnd: HWND, cell: &RefCell<TaskbarState>, app_key: Option<String>) {
        let (core, item_snap): (Arc<AppCore>, Option<TaskbarItem>) = {
            let Ok(st) = cell.try_borrow() else { return; };
            let it = app_key
                .as_ref()
                .and_then(|k| st.vm.items.iter().find(|i| &i.app_key == k).cloned());
            (st.core.clone(), it)
        };
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let add = |id: usize, text: &str| {
            let w = win_sys::wide(text);
            AppendMenuW(menu, MF_STRING, id, w.as_ptr());
        };
        if let Some(ref it) = item_snap {
            add(MENU_PIN_TOGGLE, if it.pinned { "Lepas Sematan (Unpin)" } else { "Sematkan ke Taskbar (Pin)" });
            if !it.windows.is_empty() {
                add(MENU_MINIMIZE_APP, "Minimalkan");
                add(MENU_CLOSE_APP, "Tutup Jendela");
            }
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        }
        add(MENU_EXPLORER, "Buka File Explorer (Ctrl+Alt+E)");
        add(MENU_CONSOLE, "Buka AWAKEN Console");
        add(MENU_SETTINGS, "Pengaturan Taskbar");
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        add(MENU_RESTORE_WIN, "Pulihkan Taskbar Windows");

        let mut pt = POINT { x: 0, y: 0 };
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_LEFTALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            ptr::null(),
        ) as usize;
        DestroyMenu(menu);

        match cmd {
            MENU_EXPLORER => explorer_win::open_or_focus(core, None),
            MENU_CONSOLE => console_win::open_or_focus(core, None),
            MENU_SETTINGS => console_win::open_or_focus(core, Some(ConsoleTab::Settings)),
            MENU_RESTORE_WIN => {
                taskbar_sys::restore_windows_taskbar_emergency();
                let _ = core.update_settings(|s| s.custom_taskbar_enabled = false);
            }
            MENU_PIN_TOGGLE => {
                if let Some(it) = item_snap {
                    let _ = core.update_settings(|s| {
                        let norm = taskbar_sys::normalize_app_key(&it.app_key);
                        if it.pinned {
                            s.taskbar_pinned_apps
                                .retain(|p| taskbar_sys::normalize_app_key(p) != norm);
                        } else {
                            let val = if !it.exe_path.is_empty() {
                                it.exe_path.clone()
                            } else {
                                it.app_key.clone()
                            };
                            s.taskbar_pinned_apps.push(val);
                        }
                    });
                }
            }
            MENU_MINIMIZE_APP => {
                if let Some(it) = item_snap {
                    for w in &it.windows {
                        taskbar_sys::minimize_window(w.hwnd);
                    }
                }
            }
            MENU_CLOSE_APP => {
                if let Some(it) = item_snap {
                    for w in &it.windows {
                        taskbar_sys::close_window(w.hwnd);
                    }
                }
            }
            _ => {}
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let Some(cell) = state_cell(hwnd) else {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        };

        let mut deferred = DeferredOp::None;
        let ret = match msg {
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let hdc = BeginPaint(hwnd, &mut ps);
                if let Ok(mut st) = cell.try_borrow_mut() {
                    if st.dib.is_none() {
                        st.render_and_present();
                    } else if let Some(ref dib) = st.dib {
                        BitBlt(hdc, 0, 0, dib.w as i32, dib.h as i32, dib.hdc, 0, 0, SRCCOPY);
                    }
                }
                EndPaint(hwnd, &mut ps);
                0
            }
            WM_APP_EVENT | WM_APP_SYNC_SETTINGS => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    while let Ok(ev) = st.rx.try_recv() {
                        match ev {
                            AppEvent::RequestExit => {
                                deferred = DeferredOp::DestroyWindow;
                                break;
                            }
                            AppEvent::TaskbarSettingsChanged | AppEvent::SettingsChanged => {
                                if !st.core.settings().custom_taskbar_enabled {
                                    deferred = DeferredOp::DestroyWindow;
                                    break;
                                }
                                st.apply_appbar_and_shell();
                                st.refresh_windows();
                            }
                            AppEvent::NotificationsUpdated(_) | AppEvent::DataChanged => {
                                st.refresh_windows();
                            }
                            _ => {}
                        }
                    }
                }
                0
            }
            WM_APP_WIN_EVENT => {
                SetTimer(hwnd, TIMER_WIN_DEBOUNCE, 60, None);
                0
            }
            WM_APP_APPBAR => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    match wparam as u32 {
                        ABN_POSCHANGED => {
                            st.apply_appbar_and_shell();
                        }
                        ABN_FULLSCREENAPP => {
                            st.fs_from_appbar = lparam != 0;
                            st.update_fullscreen();
                        }
                        _ => {}
                    }
                }
                0
            }
            WM_TIMER => {
                if wparam == TIMER_WIN_DEBOUNCE {
                    KillTimer(hwnd, TIMER_WIN_DEBOUNCE);
                    if let Ok(mut st) = cell.try_borrow_mut() {
                        st.refresh_windows();
                        st.update_fullscreen();
                    }
                } else if wparam == TIMER_TICK {
                    if let Ok(mut st) = cell.try_borrow_mut() {
                        st.refresh_status();
                        st.update_fullscreen();
                    }
                }
                0
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    st.apply_appbar_and_shell();
                    st.refresh_windows();
                }
                0
            }
            WM_ENDSESSION => {
                if wparam != 0 {
                    taskbar_sys::restore_windows_taskbar_emergency();
                }
                0
            }
            WM_MOUSEMOVE => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    let lx = (lparam & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    st.vm.hover_pos = Some((lx, ly));
                    st.needs_redraw = true;
                }
                0
            }
            WM_MOUSELEAVE => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    st.vm.hover_pos = None;
                    st.needs_redraw = true;
                }
                0
            }
            WM_LBUTTONDOWN => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    let lx = (lparam & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    if let Some(act) = hit_test(&st.hits, lx, ly) {
                        st.handle_action(act);
                    }
                }
                0
            }
            WM_MBUTTONDOWN => {
                if let Ok(st) = cell.try_borrow() {
                    let lx = (lparam & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    if let Some(TaskbarAction::AppClick(key)) = hit_test(&st.hits, lx, ly) {
                        if let Some(item) = st.vm.items.iter().find(|i| i.app_key == key) {
                            if key == "awaken:explorer" {
                                explorer_win::open_or_focus(st.core.clone(), None);
                            } else if key == "awaken:console" {
                                console_win::open_or_focus(st.core.clone(), None);
                            } else if !item.exe_path.is_empty() {
                                taskbar_sys::launch_exe(&item.exe_path);
                            }
                        }
                    }
                }
                0
            }
            WM_RBUTTONUP => {
                let app_key = {
                    let Ok(st) = cell.try_borrow() else { return 0; };
                    let lx = (lparam & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    match hit_test(&st.hits, lx, ly) {
                        Some(TaskbarAction::AppClick(k)) => Some(k),
                        _ => None,
                    }
                };
                deferred = DeferredOp::ContextMenu { app_key };
                0
            }
            WM_MOUSEWHEEL => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    let delta = ((wparam >> 16) as i16) as f32;
                    let mut pt = POINT {
                        x: (lparam & 0xFFFF) as i16 as i32,
                        y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
                    };
                    let _ = windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);
                    let lx = pt.x as f32 / st.dpi.max(1.0);
                    let (vx0, vx1) = st.vm.volume_zone_x;
                    if lx >= vx0 - 8.0 && lx <= vx1 + 8.0 {
                        let step = if delta > 0.0 { 0.04 } else { -0.04 };
                        if let Some((lvl, muted)) = win_audio::step_master_volume(step) {
                            st.vm.volume_pct = Some((lvl * 100.0).round() as u8);
                            st.vm.muted = muted;
                            st.needs_redraw = true;
                        }
                    }
                }
                0
            }
            WM_DESTROY => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    st.cleanup();
                }
                TASKBAR_HWND.store(0, Ordering::SeqCst);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        };

        match deferred {
            DeferredOp::None => {}
            DeferredOp::DestroyWindow => {
                DestroyWindow(hwnd);
            }
            DeferredOp::ContextMenu { app_key } => {
                show_context_menu(hwnd, cell, app_key);
            }
        }
        ret
    }

    pub fn start_or_sync(core: Arc<AppCore>) {
        if !core.settings().custom_taskbar_enabled {
            shutdown_and_restore();
            return;
        }
        let existing = TASKBAR_HWND.load(Ordering::SeqCst);
        if existing != 0 {
            unsafe {
                let _ = PostMessageW(existing as *mut c_void as HWND, WM_APP_SYNC_SETTINGS, 0, 0);
            }
            return;
        }
        if TASKBAR_STARTING.swap(true, Ordering::SeqCst) {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("awaken-taskbar".into())
            .spawn(move || {
                run_taskbar_thread(core);
                TASKBAR_STARTING.store(false, Ordering::SeqCst);
            });
    }

    pub fn shutdown_and_restore() {
        let existing = TASKBAR_HWND.load(Ordering::SeqCst);
        if existing != 0 {
            unsafe {
                let _ = PostMessageW(existing as *mut c_void as HWND, WM_APP_SYNC_SETTINGS, 0, 0);
            }
        }
        taskbar_sys::restore_windows_taskbar_emergency();
    }

    fn run_taskbar_thread(core: Arc<AppCore>) {
        unsafe {
            let hinst = GetModuleHandleW(ptr::null());
            let cls_name = win_sys::wide("AWAKEN_Taskbar_Wnd");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: ptr::null_mut(),
                hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                hbrBackground: ptr::null_mut(),
                lpszMenuName: ptr::null(),
                lpszClassName: cls_name.as_ptr(),
                hIconSm: ptr::null_mut(),
            };
            RegisterClassExW(&wc);

            let mon = win_sys::resolve_target_monitor(&core.settings().monitor_mode, None);
            let title = win_sys::wide("AWAKEN Taskbar");
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                cls_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP | WS_CLIPCHILDREN,
                mon.left,
                mon.bottom - 46,
                mon.width(),
                46,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null(),
            );
            if hwnd.is_null() {
                return;
            }

            let rx = core.events.subscribe_taskbar();
            core.events.set_taskbar_hwnd(hwnd as isize);
            win32_notch::register_taskbar_hwnd(hwnd as isize);
            TASKBAR_HWND.store(hwnd as isize, Ordering::SeqCst);

            let mut hooks = Vec::new();
            for (min_ev, max_ev) in [(0x0003u32, 0x0003u32), (0x8000u32, 0x8001u32)] {
                let h = SetWinEventHook(min_ev, max_ev, ptr::null_mut(), Some(win_event_cb), 0, 0, 0);
                if !h.is_null() {
                    hooks.push(h);
                }
            }

            let mut st = TaskbarState {
                core,
                rx,
                hwnd,
                vm: TaskbarViewModel::default(),
                renderer: TaskbarRenderer::new(),
                dib: None,
                hits: Vec::with_capacity(32),
                dpi: 1.0,
                rect: taskbar_sys::compute_appbar_rect(mon, 46),
                hidden_by_fs: false,
                fs_from_appbar: false,
                appbar_registered: false,
                needs_redraw: true,
                was_animating: false,
                last_frame: Instant::now(),
                cpu_sampler: CpuSampler::default(),
                hooks,
            };
            st.apply_appbar_and_shell();
            st.refresh_windows();
            st.refresh_status();
            st.render_and_present();

            let raw_cell = Box::into_raw(Box::new(RefCell::new(st)));
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_cell as isize);
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SetTimer(hwnd, TIMER_TICK, 1000, None);

            let mut msg: MSG = std::mem::zeroed();
            loop {
                let should_poll = {
                    let s = (*raw_cell).borrow();
                    !s.hidden_by_fs && (s.needs_redraw || s.was_animating)
                };
                if should_poll {
                    let mut quit = false;
                    while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                        if msg.message == 0x0012 {
                            quit = true;
                            break;
                        }
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    if quit {
                        break;
                    }
                    let animating = {
                        let mut s = (*raw_cell).borrow_mut();
                        let now = Instant::now();
                        let dt = now.duration_since(s.last_frame).as_secs_f32().clamp(0.001, 0.033);
                        s.last_frame = now;
                        let hovered = s.vm.hovered_app_key(&s.hits);
                        let anim = s.vm.step_animations(dt, hovered.as_deref());
                        s.needs_redraw = false;
                        s.render_and_present();
                        s.was_animating = anim;
                        anim
                    };
                    if animating {
                        let _ = DwmFlush();
                    }
                } else {
                    let res = GetMessageW(&mut msg, ptr::null_mut(), 0, 0);
                    if res <= 0 {
                        break;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let mut st = Box::from_raw(raw_cell).into_inner();
            st.cleanup();
            TASKBAR_HWND.store(0, Ordering::SeqCst);
        }
    }
}

#[cfg(windows)]
pub use host::{shutdown_and_restore, start_or_sync};

#[cfg(target_os = "linux")]
pub use crate::linux_wayland::{
    shutdown_and_restore_taskbar as shutdown_and_restore,
    start_or_sync_taskbar as start_or_sync,
};

#[cfg(not(any(windows, target_os = "linux")))]
pub fn start_or_sync(_core: Arc<AppCore>) {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn shutdown_and_restore() {}
