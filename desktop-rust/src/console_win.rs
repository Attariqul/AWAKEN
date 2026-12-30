use crate::app_core::AppCore;
use crate::events::ConsoleTab;
use std::sync::Arc;

#[cfg(windows)]
mod host {
    use super::*;
    use crate::console_ui::{
        hit_test, ConsoleAction, ConsoleHit, ConsoleRenderer, ConsoleVm, FieldId, FormKind,
        DEFAULT_CONSOLE_H, DEFAULT_CONSOLE_W,
    };
    use crate::events::{AppEvent, WM_APP_EVENT};
    use crate::finance;
    use crate::models::{AiProviderAccountInput, DiscoveredPeer, ScheduleItemInput};
    use crate::win32_notch;
    use crate::win_sys;
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, EndPaint, GetDC, PAINTSTRUCT, ReleaseDC, SRCCOPY, ValidateRect,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA,
        GetClientRect, GetMessageW, GetWindowLongPtrW, IDC_ARROW, IsIconic, LoadCursorW,
        LoadIconW, MSG, PM_REMOVE, PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassExW,
        SW_RESTORE, SW_SHOW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, TranslateMessage,
        WM_CHAR, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
        WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SIZE, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
    };

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmFlush() -> i32;
    }

    const WM_MOUSELEAVE: u32 = 0x02A3;

    static CONSOLE_HWND: AtomicIsize = AtomicIsize::new(0);
    const WM_APP_SET_TAB: u32 = 0x8000 + 30;
    const WM_APP_ASYNC_MSG: u32 = 0x8000 + 31;

    enum AsyncUiMsg {
        Toast(String),
        Discovered(Vec<DiscoveredPeer>),
    }

    enum DeferredConsoleOp {
        None,
        DestroyWindow,
        PickScheduleFile,
        PickBackupImportFile,
    }

    struct ConsoleState {
        core: Arc<AppCore>,
        rx: Receiver<AppEvent>,
        async_tx: Sender<AsyncUiMsg>,
        async_rx: Receiver<AsyncUiMsg>,
        hwnd: HWND,
        vm: ConsoleVm,
        renderer: ConsoleRenderer,
        dib: Option<win_sys::DibSurface>,
        hits: Vec<ConsoleHit>,
        dpi: f32,
        logical_w: f32,
        logical_h: f32,
        last_frame: Instant,
        was_animating: bool,
        needs_redraw: bool,
        tracking_mouse: bool,
        last_hover_hit_idx: Option<usize>,
    }

    impl ConsoleState {
        fn refresh_all(&mut self) {
            if let Ok(snap) = self.core.snapshot() {
                if self.vm.selected_ai_id.is_none() {
                    self.vm.selected_ai_id = snap.ai_accounts.first().map(|a| a.account.id.clone());
                }
                self.vm.snapshot = Some(snap);
            }
            self.vm.settings = self.core.settings();
            self.vm.memory = win_sys::memory_metrics();
            self.vm.pairing = self.core.get_pairing_session();
            if let Ok(st) = self.core.screen_time_summary() {
                self.vm.screen_time = Some(st);
            }
            if let Ok(series) = self
                .core
                .finance_timeline(self.vm.timeline, None, self.vm.period_offset)
            {
                self.vm.finance_series = Some(series);
            }
            if let Some(ref aid) = self.vm.selected_ai_id {
                if let Ok(hist) = self.core.get_ai_usage_history(aid, 30) {
                    self.vm.ai_history = hist;
                }
            }
        }

        fn toast(&mut self, msg: impl Into<String>) {
            self.vm.toast = Some(msg.into());
        }

        fn invalidate(&mut self) {
            self.needs_redraw = true;
        }

        fn present_now(&mut self) {
            self.render_into_dib();
            unsafe {
                let hdc = GetDC(self.hwnd);
                if !hdc.is_null() {
                    if let Some(ref dib) = self.dib {
                        BitBlt(hdc, 0, 0, dib.w as i32, dib.h as i32, dib.hdc, 0, 0, SRCCOPY);
                    }
                    ReleaseDC(self.hwnd, hdc);
                }
                let _ = ValidateRect(self.hwnd, ptr::null());
            }
        }

        fn render_into_dib(&mut self) {
            let mut rc: RECT = unsafe { std::mem::zeroed() };
            unsafe {
                GetClientRect(self.hwnd, &mut rc);
            }
            let fb_w = (rc.right - rc.left).max(0) as u32;
            let fb_h = (rc.bottom - rc.top).max(0) as u32;
            if fb_w < 32 || fb_h < 32 {
                return;
            }
            self.logical_w = fb_w as f32 / self.dpi;
            self.logical_h = fb_h as f32 / self.dpi;

            let need = self
                .dib
                .as_ref()
                .map(|d| d.w != fb_w || d.h != fb_h)
                .unwrap_or(true);
            if need {
                self.dib = unsafe { win_sys::DibSurface::new(fb_w, fb_h) };
            }
            let Some(dib) = self.dib.as_mut() else {
                return;
            };
            self.renderer.render_to_bgra(
                &self.vm,
                self.logical_w,
                self.logical_h,
                self.dpi,
                dib.slice_mut(),
                fb_w,
                fb_h,
                &mut self.hits,
            );
        }

        fn open_form(&mut self, kind: FormKind) {
            self.vm.form = kind;
            self.vm.fields = [
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ];
            self.vm.form_flag = false;
            self.vm.focused_field = Some(FieldId::F0);
            match kind {
                FormKind::AddWallet => {
                    self.vm.fields[1] = "bank".into();
                    self.vm.fields[2] = "0".into();
                }
                FormKind::AddTransaction => {
                    self.vm.fields[1] = "Makan".into();
                    self.vm.fields[3] = finance::today_local_ymd();
                }
                FormKind::AddBudget => {
                    self.vm.fields[0] = "Makan".into();
                    self.vm.fields[2] = "monthly".into();
                }
                FormKind::AddHabit => {
                    self.vm.fields[1] = "Kesehatan".into();
                    self.vm.fields[2] = "daily".into();
                }
                FormKind::AddAlarm => {
                    self.vm.fields[1] = "07:00".into();
                    self.vm.fields[2] = "daily".into();
                    self.vm.fields[3] = "5".into();
                    self.vm.form_flag = true;
                }
                FormKind::AddSchedule => {
                    self.vm.fields[1] = crate::gfx::today_weekday_1_7().to_string();
                    self.vm.fields[2] = "08:00".into();
                    self.vm.fields[3] = "09:40".into();
                }
                FormKind::AddAiAccount => {
                    self.vm.fields[0] = "openrouter".into();
                }
                FormKind::PairManual => {
                    self.vm.fields[1] = "54321".into();
                }
                _ => {}
            }
        }

        fn submit_form(&mut self) {
            let f = self.vm.fields.clone();
            let flag = self.vm.form_flag;
            let form = self.vm.form;
            match form {
                FormKind::AddWallet => {
                    let bal = f[2].trim().parse::<i64>().unwrap_or(0);
                    match self.core.create_wallet(f[0].trim(), f[1].trim(), bal) {
                        Ok(_) => {
                            self.toast("Dompet ditambahkan");
                            self.vm.form = FormKind::None;
                        }
                        Err(e) => self.toast(e),
                    }
                }
                FormKind::AddTransaction => {
                    let wallet_id = self
                        .vm
                        .snapshot
                        .as_ref()
                        .and_then(|s| s.wallets.first())
                        .map(|w| w.id.clone());
                    let Some(wid) = wallet_id else {
                        self.toast("Buat dompet terlebih dahulu");
                        return;
                    };
                    let amount = f[0].trim().parse::<i64>().unwrap_or(0);
                    if amount <= 0 {
                        self.toast("Nominal harus > 0");
                        return;
                    }
                    let tx_type = if flag { "income" } else { "expense" };
                    let date = if f[3].trim().is_empty() {
                        finance::today_local_ymd()
                    } else {
                        f[3].trim().to_string()
                    };
                    match self
                        .core
                        .create_transaction(&wid, None, tx_type, f[1].trim(), amount, &date, f[2].trim())
                    {
                        Ok(_) => {
                            self.toast("Transaksi dicatat");
                            self.vm.form = FormKind::None;
                        }
                        Err(e) => self.toast(e),
                    }
                }
                FormKind::AddBudget => {
                    let lim = f[1].trim().parse::<i64>().unwrap_or(0);
                    match self.core.create_budget(f[0].trim(), f[2].trim(), lim) {
                        Ok(_) => {
                            self.toast("Anggaran dibuat");
                            self.vm.form = FormKind::None;
                        }
                        Err(e) => self.toast(e),
                    }
                }
                FormKind::AddHabit => {
                    match self.core.create_habit(f[0].trim(), f[1].trim(), f[2].trim(), vec![], 2) {
                        Ok(_) => {
                            self.toast("Habit dibuat");
                            self.vm.form = FormKind::None;
                        }
                        Err(e) => self.toast(e),
                    }
                }
                FormKind::AddAlarm => {
                    let snooze = f[3].trim().parse::<i64>().unwrap_or(5);
                    match self
                        .core
                        .create_alarm(f[0].trim(), f[1].trim(), f[2].trim(), vec![], snooze, flag, None)
                    {
                        Ok(_) => {
                            self.toast("Alarm dibuat");
                            self.vm.form = FormKind::None;
                        }
                        Err(e) => self.toast(e),
                    }
                }
                FormKind::AddSchedule => {
                    let day = f[1].trim().parse::<i64>().unwrap_or(1).clamp(1, 7);
                    let input = ScheduleItemInput {
                        title: f[0].trim().to_string(),
                        day_of_week: day,
                        start_time: f[2].trim().to_string(),
                        end_time: f[3].trim().to_string(),
                        category: "Jadwal".into(),
                        location: f[4].trim().to_string(),
                        note: String::new(),
                        source: "manual".into(),
                        linked_alarm_id: None,
                    };
                    match self.core.create_schedule_item(input) {
                        Ok(_) => {
                            self.toast("Jadwal ditambahkan");
                            self.vm.form = FormKind::None;
                        }
                        Err(e) => self.toast(e),
                    }
                }
                FormKind::AddAiAccount => {
                    let budget = f[3].trim().parse::<f64>().ok();
                    let input = AiProviderAccountInput {
                        id: None,
                        provider: f[0].trim().to_lowercase(),
                        label: f[1].trim().to_string(),
                        api_key: Some(f[2].trim().to_string()),
                        base_url: None,
                        org_or_project_id: None,
                        monthly_budget_usd: budget,
                        token_quota_limit: None,
                        alert_threshold_pct: Some(20.0),
                        refresh_interval_sec: Some(300),
                        enabled: Some(true),
                    };
                    self.vm.form = FormKind::None;
                    self.toast("Menyimpan akun AI...");
                    let hwnd_raw = self.hwnd as isize;
                    let tx = self.async_tx.clone();
                    self.core.save_ai_account_async(input, move |res| {
                        let msg = match res {
                            Ok(acc) => format!("Akun AI '{}' tersimpan", acc.label),
                            Err(e) => format!("Gagal simpan AI: {e}"),
                        };
                        let _ = tx.send(AsyncUiMsg::Toast(msg));
                        unsafe {
                            PostMessageW(hwnd_raw as *mut c_void as HWND, WM_APP_ASYNC_MSG, 0, 0);
                        }
                    });
                }
                FormKind::PairManual => {
                    let port = f[1].trim().parse::<u16>().unwrap_or(54321);
                    let hwnd_raw = self.hwnd as isize;
                    let tx = self.async_tx.clone();
                    self.vm.form = FormKind::None;
                    self.toast("Menghubungkan peer...");
                    self.core.pair_with_host_async(f[0].trim().into(), port, f[2].trim().into(), move |res| {
                        let msg = match res {
                            Ok(dev) => format!("Terpasang dengan {}", dev.device_name),
                            Err(e) => format!("Pairing gagal: {e}"),
                        };
                        let _ = tx.send(AsyncUiMsg::Toast(msg));
                        unsafe {
                            PostMessageW(hwnd_raw as *mut c_void as HWND, WM_APP_ASYNC_MSG, 0, 0);
                        }
                    });
                }
                FormKind::BackupExport => {
                    match self.core.export_encrypted_backup(f[0].trim()) {
                        Ok(p) => {
                            let _ = win_sys::clipboard_set_text(&p);
                            self.toast("Backup disimpan (path disalin)");
                            self.vm.form = FormKind::None;
                        }
                        Err(e) => self.toast(e),
                    }
                }
                FormKind::BackupImport => {
                    match self.core.import_encrypted_backup(f[0].trim(), f[1].trim()) {
                        Ok(msg) => {
                            self.toast(msg);
                            self.vm.form = FormKind::None;
                        }
                        Err(e) => self.toast(e),
                    }
                }
                FormKind::None => {}
            }
            self.refresh_all();
        }

        fn focus_search(&mut self) {
            self.vm.tab = ConsoleTab::Notifications;
            self.vm.scroll_target_y = 0.0;
            self.vm.scroll_spring.snap(0.0);
            self.vm.scroll_y = 0.0;
            self.vm.screen_time_hover_idx = None;
            self.vm.form = FormKind::None;
            self.vm.focused_field = Some(FieldId::Search);
            self.refresh_all();
            self.invalidate();
        }

        fn handle_action(&mut self, action: ConsoleAction) -> DeferredConsoleOp {
            let hwnd_raw = self.hwnd as isize;
            match action {
                ConsoleAction::Nav(tab) => {
                    self.vm.tab = tab;
                    self.vm.scroll_target_y = 0.0;
                    self.vm.scroll_spring.snap(0.0);
                    self.vm.scroll_y = 0.0;
                    self.vm.screen_time_hover_idx = None;
                    self.vm.form = FormKind::None;
                    self.refresh_all();
                }
                ConsoleAction::FocusSearch => {
                    self.focus_search();
                }
                ConsoleAction::Refresh => {
                    self.refresh_all();
                    self.toast("Data diperbarui");
                }
                ConsoleAction::SyncAll => {
                    self.toast("Menyinkronkan LAN...");
                    let tx = self.async_tx.clone();
                    self.core.sync_all_peers_async(move |msg| {
                        let _ = tx.send(AsyncUiMsg::Toast(msg));
                        unsafe {
                            PostMessageW(hwnd_raw as *mut c_void as HWND, WM_APP_ASYNC_MSG, 0, 0);
                        }
                    });
                }
                ConsoleAction::ToggleTheme => {
                    let _ = self.core.update_settings(|s| {
                        s.theme_mode = if s.theme_mode == "light" { "dark" } else { "light" }.into();
                    });
                    self.vm.settings = self.core.settings();
                }
                ConsoleAction::SetNotchMode(is_notch) => {
                    if self.vm.settings.notch_mode != is_notch {
                        let _ = self.core.update_settings(|s| s.notch_mode = is_notch);
                        self.vm.settings = self.core.settings();
                    }
                }
                ConsoleAction::CycleMonitorMode => {
                    let _ = self.core.cycle_monitor_mode();
                    self.vm.settings = self.core.settings();
                }
                ConsoleAction::ToggleFullscreenHide => {
                    let _ = self.core.update_settings(|s| s.fullscreen_auto_hide = !s.fullscreen_auto_hide);
                    self.vm.settings = self.core.settings();
                }
                ConsoleAction::ToggleAutostart => {
                    let _ = self.core.update_settings(|s| s.auto_start = !s.auto_start);
                    self.vm.settings = self.core.settings();
                }
                ConsoleAction::ToggleAutoLyrics => {
                    let _ = self.core.update_settings(|s| s.auto_lyrics = !s.auto_lyrics);
                    self.vm.settings = self.core.settings();
                }
                ConsoleAction::ToggleLyricsTranslate => {
                    let _ = self.core.update_settings(|s| s.lyrics_translate = !s.lyrics_translate);
                    self.vm.settings = self.core.settings();
                }
                ConsoleAction::ToggleDiscordJockieLyrics => {
                    let _ = self.core.update_settings(|s| {
                        s.discord_jockie_lyrics = !s.discord_jockie_lyrics;
                    });
                    self.vm.settings = self.core.settings();
                }
                ConsoleAction::ToggleHudOsd => {
                    let _ = self.core.update_settings(|s| s.hud_osd = !s.hud_osd);
                    self.vm.settings = self.core.settings();
                }
                ConsoleAction::ToggleDownloadsPill => {
                    let _ = self.core.update_settings(|s| s.show_downloads_pill = !s.show_downloads_pill);
                    self.vm.settings = self.core.settings();
                }
                ConsoleAction::OpenExplorer => {
                    crate::explorer_win::open_or_focus(self.core.clone(), None);
                }
                ConsoleAction::ToggleCustomTaskbar => {
                    let _ = self.core.update_settings(|s| {
                        s.custom_taskbar_enabled = !s.custom_taskbar_enabled;
                    });
                    self.vm.settings = self.core.settings();
                    crate::taskbar_win::start_or_sync(self.core.clone());
                }
                ConsoleAction::ToggleTaskbarHideWindows => {
                    let _ = self.core.update_settings(|s| {
                        s.taskbar_hide_windows_bar = !s.taskbar_hide_windows_bar;
                    });
                    self.vm.settings = self.core.settings();
                }
                ConsoleAction::ToggleTaskbarSysStats => {
                    let _ = self.core.update_settings(|s| {
                        s.taskbar_show_sys_stats = !s.taskbar_show_sys_stats;
                    });
                    self.vm.settings = self.core.settings();
                }
                ConsoleAction::RestoreWindowsTaskbar => {
                    crate::taskbar_sys::restore_windows_taskbar_emergency();
                    let _ = self.core.update_settings(|s| {
                        s.custom_taskbar_enabled = false;
                    });
                    self.vm.settings = self.core.settings();
                    self.toast("Taskbar Windows dipulihkan");
                }
                ConsoleAction::QuitAll => {
                    self.core.request_exit();
                    return DeferredConsoleOp::DestroyWindow;
                }
                ConsoleAction::SetTimeline(tl) => {
                    self.vm.timeline = tl;
                    self.vm.period_offset = 0;
                    self.refresh_all();
                }
                ConsoleAction::PeriodShift(d) => {
                    self.vm.period_offset += d;
                    self.refresh_all();
                }
                ConsoleAction::PeriodReset => {
                    self.vm.period_offset = 0;
                    self.refresh_all();
                }
                ConsoleAction::ExportCsv => match self.core.export_transactions_csv() {
                    Ok(p) => {
                        let _ = win_sys::clipboard_set_text(&p);
                        self.toast("CSV diekspor (path disalin)");
                    }
                    Err(e) => self.toast(e),
                },
                ConsoleAction::DeleteWallet(id) => {
                    let _ = self.core.delete_wallet(&id);
                    self.refresh_all();
                }
                ConsoleAction::DeleteTx(id) => {
                    let _ = self.core.delete_transaction(&id);
                    self.refresh_all();
                }
                ConsoleAction::DeleteBudget(id) => {
                    let _ = self.core.delete_budget(&id);
                    self.refresh_all();
                }
                ConsoleAction::LogHabit(hid, status) => {
                    let today = finance::today_local_ymd();
                    let _ = self.core.log_habit(&hid, &today, status, "");
                    self.refresh_all();
                }
                ConsoleAction::DeleteHabit(id) => {
                    let _ = self.core.delete_habit(&id);
                    self.refresh_all();
                }
                ConsoleAction::ToggleAlarm(id, en) => {
                    let _ = self.core.toggle_alarm_enabled(&id, en);
                    self.refresh_all();
                }
                ConsoleAction::TestAlarm(id) => {
                    if let Err(e) = self.core.trigger_test_alarm(&id) {
                        self.toast(e);
                    }
                }
                ConsoleAction::DeleteAlarm(id) => {
                    let _ = self.core.delete_alarm(&id);
                    self.refresh_all();
                }
                ConsoleAction::ToggleQuietHours => {
                    if let Some(ref s) = self.vm.snapshot {
                        let mut q = s.quiet_hours.clone();
                        q.enabled = !q.enabled;
                        let _ = self.core.save_quiet_hours(&q);
                        self.refresh_all();
                    }
                }
                ConsoleAction::ToggleQuietDay(day) => {
                    if let Some(ref s) = self.vm.snapshot {
                        let mut q = s.quiet_hours.clone();
                        if q.weekdays.contains(&day) {
                            q.weekdays.retain(|&d| d != day);
                        } else {
                            q.weekdays.push(day);
                            q.weekdays.sort();
                        }
                        let _ = self.core.save_quiet_hours(&q);
                        self.refresh_all();
                    }
                }
                ConsoleAction::ImportScheduleFile => {
                    return DeferredConsoleOp::PickScheduleFile;
                }
                ConsoleAction::DeleteSchedule(id) => {
                    let _ = self.core.delete_schedule_item(&id);
                    self.refresh_all();
                }
                ConsoleAction::SetNotifFilter(f) => {
                    self.vm.notif_filter = f;
                }
                ConsoleAction::ScanNotifApps => {
                    match self.core.scan_windows_notification_apps() {
                        Ok(list) => self.toast(format!("{} aplikasi terdeteksi", list.len())),
                        Err(e) => self.toast(e),
                    }
                    self.refresh_all();
                }
                ConsoleAction::RequestNotifAccess => match self.core.request_notification_access() {
                    Ok(info) => self.toast(format!("Akses WinRT: {}", info.access_status)),
                    Err(e) => self.toast(e),
                },
                ConsoleAction::RegisterSparse => match self.core.register_sparse_package_identity(false) {
                    Ok(_) => self.toast("Sparse MSIX terdaftar"),
                    Err(e) => self.toast(e),
                },
                ConsoleAction::OpenWinNotifSettings => {
                    let _ = self.core.open_windows_notification_settings();
                }
                ConsoleAction::ToggleNotifRule(app_id, field) => {
                    if let Some(mut rule) = self
                        .vm
                        .snapshot
                        .as_ref()
                        .and_then(|s| s.notification_rules.iter().find(|r| r.app_id == app_id).cloned())
                    {
                        match field {
                            "notch" => rule.show_in_notch = !rule.show_in_notch,
                            "banner" => rule.allow_windows_banner = !rule.allow_windows_banner,
                            "peek" => rule.auto_peek = !rule.auto_peek,
                            "clear" => rule.clear_from_action_center = !rule.clear_from_action_center,
                            _ => {}
                        }
                        match self.core.update_notification_app_rule(&rule) {
                            Ok(_) => self.refresh_all(),
                            Err(e) => self.toast(e),
                        }
                    }
                }
                ConsoleAction::SimulateNotif(app_id) => {
                    match self.core.simulate_app_notification(&app_id) {
                        Ok(msg) => self.toast(msg),
                        Err(e) => self.toast(e),
                    }
                }
                ConsoleAction::RefreshAllAi => {
                    self.toast("Memperbarui semua AI...");
                    let tx = self.async_tx.clone();
                    self.core.refresh_all_ai_accounts_async(move |res| {
                        let msg = match res {
                            Ok(n) => format!("{n} akun AI diperbarui"),
                            Err(e) => format!("Refresh AI gagal: {e}"),
                        };
                        let _ = tx.send(AsyncUiMsg::Toast(msg));
                        unsafe {
                            PostMessageW(hwnd_raw as *mut c_void as HWND, WM_APP_ASYNC_MSG, 0, 0);
                        }
                    });
                }
                ConsoleAction::RefreshAi(id) => {
                    self.toast("Memperbarui akun AI...");
                    let tx = self.async_tx.clone();
                    self.core.refresh_ai_account_async(id, move |res| {
                        let msg = match res {
                            Ok(snap) if snap.status == "ok" => "Kuota AI diperbarui".to_string(),
                            Ok(snap) => snap.error_message.unwrap_or_else(|| "Status AI tidak OK".into()),
                            Err(e) => format!("Refresh gagal: {e}"),
                        };
                        let _ = tx.send(AsyncUiMsg::Toast(msg));
                        unsafe {
                            PostMessageW(hwnd_raw as *mut c_void as HWND, WM_APP_ASYNC_MSG, 0, 0);
                        }
                    });
                }
                ConsoleAction::SelectAiHistory(id) => {
                    self.vm.selected_ai_id = Some(id);
                    self.refresh_all();
                }
                ConsoleAction::DeleteAi(id) => {
                    let _ = self.core.delete_ai_account(&id);
                    self.vm.selected_ai_id = None;
                    self.refresh_all();
                }
                ConsoleAction::ToggleHost => {
                    let next = !self.vm.snapshot.as_ref().map(|s| s.host_active).unwrap_or(false);
                    let tx = self.async_tx.clone();
                    self.core.toggle_host_mode_async(next, move |res| {
                        let msg = match res {
                            Ok(true) => "Host LAN aktif (54321)".to_string(),
                            Ok(false) => "Host LAN dimatikan".to_string(),
                            Err(e) => format!("Gagal ubah Host: {e}"),
                        };
                        let _ = tx.send(AsyncUiMsg::Toast(msg));
                        unsafe {
                            PostMessageW(hwnd_raw as *mut c_void as HWND, WM_APP_ASYNC_MSG, 0, 0);
                        }
                    });
                }
                ConsoleAction::OpenPairing => {
                    let tx = self.async_tx.clone();
                    self.core.open_pairing_window_async(move |res| {
                        let msg = match res {
                            Ok(p) => format!("Sesi QR aktif · PIN {}", p.pin),
                            Err(e) => format!("Gagal buka QR: {e}"),
                        };
                        let _ = tx.send(AsyncUiMsg::Toast(msg));
                        unsafe {
                            PostMessageW(hwnd_raw as *mut c_void as HWND, WM_APP_ASYNC_MSG, 0, 0);
                        }
                    });
                }
                ConsoleAction::DiscoverPeers => {
                    self.toast("Memindai peer LAN...");
                    let tx = self.async_tx.clone();
                    self.core.discover_lan_peers_async(move |peers| {
                        let count = peers.len();
                        let _ = tx.send(AsyncUiMsg::Discovered(peers));
                        let _ = tx.send(AsyncUiMsg::Toast(format!("{count} peer LAN ditemukan")));
                        unsafe {
                            PostMessageW(hwnd_raw as *mut c_void as HWND, WM_APP_ASYNC_MSG, 0, 0);
                        }
                    });
                }
                ConsoleAction::PairDiscovered(ip, port) => {
                    self.open_form(FormKind::PairManual);
                    self.vm.fields[0] = ip;
                    self.vm.fields[1] = port.to_string();
                    self.vm.focused_field = Some(FieldId::F2);
                }
                ConsoleAction::SyncPeer(pid) => {
                    self.toast("Menyinkronkan perangkat...");
                    let tx = self.async_tx.clone();
                    self.core.sync_with_peer_async(pid, move |res| {
                        let msg = match res {
                            Ok(r) => r.detail,
                            Err(e) => format!("Sync gagal: {e}"),
                        };
                        let _ = tx.send(AsyncUiMsg::Toast(msg));
                        unsafe {
                            PostMessageW(hwnd_raw as *mut c_void as HWND, WM_APP_ASYNC_MSG, 0, 0);
                        }
                    });
                }
                ConsoleAction::ToggleWs(pid, connect) => {
                    let tx = self.async_tx.clone();
                    self.core.toggle_peer_ws_async(pid, connect, move |res| {
                        let msg = match res {
                            Ok(()) if connect => "WebSocket terhubung".to_string(),
                            Ok(()) => "WebSocket diputus".to_string(),
                            Err(e) => format!("WS gagal: {e}"),
                        };
                        let _ = tx.send(AsyncUiMsg::Toast(msg));
                        unsafe {
                            PostMessageW(hwnd_raw as *mut c_void as HWND, WM_APP_ASYNC_MSG, 0, 0);
                        }
                    });
                }
                ConsoleAction::RemovePeer(pid) => {
                    let _ = self.core.remove_paired_device(&pid);
                    self.refresh_all();
                }
                ConsoleAction::OpenForm(kind) => {
                    self.open_form(kind);
                    if kind == FormKind::BackupImport {
                        self.invalidate();
                        return DeferredConsoleOp::PickBackupImportFile;
                    }
                }
                ConsoleAction::CloseForm => {
                    self.vm.form = FormKind::None;
                    self.vm.focused_field = None;
                }
                ConsoleAction::FocusField(fid) => {
                    self.vm.focused_field = Some(fid);
                }
                ConsoleAction::SubmitForm => {
                    self.submit_form();
                }
                ConsoleAction::TestAiForm => {
                    let f = self.vm.fields.clone();
                    let budget = f[3].trim().parse::<f64>().ok();
                    let input = AiProviderAccountInput {
                        id: None,
                        provider: f[0].trim().to_lowercase(),
                        label: f[1].trim().to_string(),
                        api_key: Some(f[2].trim().to_string()),
                        base_url: None,
                        org_or_project_id: None,
                        monthly_budget_usd: budget,
                        token_quota_limit: None,
                        alert_threshold_pct: Some(20.0),
                        refresh_interval_sec: Some(300),
                        enabled: Some(true),
                    };
                    self.toast("Menguji koneksi AI...");
                    let tx = self.async_tx.clone();
                    self.core.test_ai_account_async(input, move |res| {
                        let msg = match res {
                            Ok(snap) if snap.status == "ok" => {
                                let pct = snap.remaining_pct.map(|p| format!("{p:.0}%")).unwrap_or_else(|| "OK".into());
                                format!("Koneksi OK ({pct})")
                            }
                            Ok(snap) => format!("Uji gagal: {}", snap.error_message.unwrap_or_else(|| "error".into())),
                            Err(e) => format!("Uji gagal: {e}"),
                        };
                        let _ = tx.send(AsyncUiMsg::Toast(msg));
                        unsafe {
                            PostMessageW(hwnd_raw as *mut c_void as HWND, WM_APP_ASYNC_MSG, 0, 0);
                        }
                    });
                }
                ConsoleAction::ToggleFormOption => {
                    self.vm.form_flag = !self.vm.form_flag;
                }
                ConsoleAction::SelectScreenTimeDay(idx) => {
                    self.vm.screen_time_selected_idx = Some(idx);
                }
                ConsoleAction::SelectDashActivityTab(t) => {
                    self.vm.dash_activity_tab = t;
                }
            }
            self.invalidate();
            DeferredConsoleOp::None
        }
    }

    unsafe fn state_cell(hwnd: HWND) -> Option<&'static RefCell<ConsoleState>> {
        let ptr_val = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        if ptr_val == 0 {
            None
        } else {
            Some(&*(ptr_val as *const RefCell<ConsoleState>))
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

        match msg {
            WM_APP_EVENT | WM_APP_ASYNC_MSG => {
                let should_destroy = {
                    let Ok(mut st) = cell.try_borrow_mut() else {
                        return 0;
                    };
                    let mut need_destroy = false;
                    let mut need_full = false;
                    let mut need_screen_time = false;
                    while let Ok(ev) = st.rx.try_recv() {
                        match ev {
                            AppEvent::RequestExit => {
                                need_destroy = true;
                                break;
                            }
                            AppEvent::ScreenTimeUpdated => {
                                need_screen_time = true;
                            }
                            _ => {
                                need_full = true;
                            }
                        }
                    }
                    if !need_destroy {
                        while let Ok(amsg) = st.async_rx.try_recv() {
                            need_full = true;
                            match amsg {
                                AsyncUiMsg::Toast(m) => st.vm.toast = Some(m),
                                AsyncUiMsg::Discovered(peers) => st.vm.discovered = peers,
                            }
                        }
                        if need_full {
                            st.refresh_all();
                            st.invalidate();
                        } else if need_screen_time {
                            if let Ok(summary) = st.core.screen_time_summary() {
                                st.vm.screen_time = Some(summary);
                            }
                            if st.vm.tab == ConsoleTab::Dashboard {
                                st.invalidate();
                            }
                        }
                    }
                    need_destroy
                };
                if should_destroy {
                    DestroyWindow(hwnd);
                }
                return 0;
            }
            WM_APP_SET_TAB => {
                if wparam < 8 {
                    if let Ok(mut st) = cell.try_borrow_mut() {
                        let tabs = [
                            ConsoleTab::Dashboard,
                            ConsoleTab::Finance,
                            ConsoleTab::Habits,
                            ConsoleTab::Alarms,
                            ConsoleTab::Notifications,
                            ConsoleTab::AiTokens,
                            ConsoleTab::Sync,
                            ConsoleTab::Settings,
                        ];
                        st.vm.tab = tabs[wparam];
                        st.vm.scroll_target_y = 0.0;
                        st.vm.scroll_spring.snap(0.0);
                        st.vm.scroll_y = 0.0;
                        st.vm.screen_time_hover_idx = None;
                        st.refresh_all();
                        st.invalidate();
                    }
                }
                return 0;
            }
            WM_ERASEBKGND => {
                return 1;
            }
            WM_SIZE => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    st.needs_redraw = true;
                    st.present_now();
                }
                return 0;
            }
            WM_DPICHANGED => {
                let d = (wparam & 0xFFFF) as f32;
                if d >= 72.0 {
                    if let Ok(mut st) = cell.try_borrow_mut() {
                        st.dpi = d / 96.0;
                        st.invalidate();
                    }
                }
                return 0;
            }
            WM_MOUSEMOVE => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    if !st.tracking_mouse {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        TrackMouseEvent(&mut tme);
                        st.tracking_mouse = true;
                    }
                    let lx = (lparam & 0xFFFF) as i16 as f32 / st.dpi;
                    let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / st.dpi;
                    st.vm.hover_pos = Some((lx, ly));
                    let hit_idx = st.hits.iter().rposition(|h| {
                        lx >= h.x && lx <= h.x + h.w && ly >= h.y && ly <= h.y + h.h
                    });
                    let new_st_hover = hit_idx.and_then(|idx| match st.hits[idx].action {
                        ConsoleAction::SelectScreenTimeDay(day_idx) => Some(day_idx),
                        _ => None,
                    });
                    let st_hover_changed = new_st_hover != st.vm.screen_time_hover_idx;
                    st.vm.screen_time_hover_idx = new_st_hover;
                    if hit_idx != st.last_hover_hit_idx || st_hover_changed {
                        st.last_hover_hit_idx = hit_idx;
                        st.invalidate();
                    }
                }
                return 0;
            }
            WM_MOUSELEAVE => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    st.tracking_mouse = false;
                    st.vm.hover_pos = None;
                    st.vm.screen_time_hover_idx = None;
                    st.last_hover_hit_idx = None;
                    st.invalidate();
                }
                return 0;
            }
            WM_LBUTTONDOWN => {
                let deferred = {
                    let Ok(mut st) = cell.try_borrow_mut() else {
                        return 0;
                    };
                    let lx = (lparam & 0xFFFF) as i16 as f32 / st.dpi;
                    let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / st.dpi;
                    if let Some(act) = hit_test(&st.hits, lx, ly) {
                        st.handle_action(act)
                    } else {
                        st.vm.focused_field = None;
                        st.invalidate();
                        DeferredConsoleOp::None
                    }
                };
                // Execute modal dialogs / DestroyWindow AFTER dropping RefMut to prevent re-entrancy UB.
                match deferred {
                    DeferredConsoleOp::None => {}
                    DeferredConsoleOp::DestroyWindow => {
                        DestroyWindow(hwnd);
                    }
                    DeferredConsoleOp::PickScheduleFile => {
                        if let Some(path) = win_sys::pick_open_file(
                            hwnd as isize,
                            "Pilih File Jadwal Excel / CSV",
                            &[("Excel/CSV", "*.xlsx;*.xls;*.csv"), ("Semua File", "*.*")],
                        ) {
                            if let Some(c2) = state_cell(hwnd) {
                                if let Ok(mut st) = c2.try_borrow_mut() {
                                    match st.core.import_schedule_file(&path) {
                                        Ok((ins, skip)) => {
                                            st.toast(format!("Impor: +{ins}, lewati {skip}"))
                                        }
                                        Err(e) => st.toast(e),
                                    }
                                    st.refresh_all();
                                    st.invalidate();
                                }
                            }
                        }
                    }
                    DeferredConsoleOp::PickBackupImportFile => {
                        if let Some(p) = win_sys::pick_open_file(
                            hwnd as isize,
                            "Pilih File Backup JSON",
                            &[("JSON", "*.json"), ("Semua File", "*.*")],
                        ) {
                            if let Some(c2) = state_cell(hwnd) {
                                if let Ok(mut st) = c2.try_borrow_mut() {
                                    st.vm.fields[1] = p.to_string_lossy().into_owned();
                                    st.invalidate();
                                }
                            }
                        }
                    }
                }
                return 0;
            }
            WM_MOUSEWHEEL => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    let delta = ((wparam >> 16) & 0xFFFF) as i16 as f32;
                    st.vm.scroll_target_y = (st.vm.scroll_target_y - delta * 0.55).clamp(0.0, 900.0);
                    st.invalidate();
                }
                return 0;
            }
            WM_CHAR => {
                let ch_code = wparam as u32;
                if ch_code >= 32 {
                    if let Some(ch) = char::from_u32(ch_code) {
                        if let Ok(mut st) = cell.try_borrow_mut() {
                            if let Some(buf) = st.vm.active_field_mut() {
                                if buf.len() + ch.len_utf8() <= 512 {
                                    buf.push(ch);
                                    st.invalidate();
                                }
                            }
                        }
                    }
                }
                return 0;
            }
            WM_KEYDOWN => {
                let vk = wparam as u32;
                let ctrl = (GetKeyState(0x11) as u16 & 0x8000) != 0;
                let mut should_destroy = false;
                if let Ok(mut st) = cell.try_borrow_mut() {
                    if vk == 0x08 {
                        if let Some(buf) = st.vm.active_field_mut() {
                            buf.pop();
                            st.invalidate();
                        }
                    } else if vk == 0x0D && st.vm.form != FormKind::None {
                        st.submit_form();
                        st.invalidate();
                    } else if vk == 0x1B {
                        if st.vm.form != FormKind::None {
                            st.vm.form = FormKind::None;
                            st.invalidate();
                        } else {
                            should_destroy = true;
                        }
                    } else if ctrl && vk == b'K' as u32 && st.vm.form == FormKind::None {
                        st.focus_search();
                    } else if ctrl && vk == b'V' as u32 {
                        if let Some(clip) = win_sys::clipboard_get_text() {
                            if let Some(buf) = st.vm.active_field_mut() {
                                let mut changed = false;
                                for ch in clip.trim().chars() {
                                    if ch == '\r' || ch == '\n' {
                                        continue;
                                    }
                                    if buf.len() + ch.len_utf8() > 512 {
                                        break;
                                    }
                                    buf.push(ch);
                                    changed = true;
                                }
                                if changed {
                                    st.invalidate();
                                }
                            }
                        }
                    } else if ctrl && vk == b'A' as u32 {
                        if let Some(buf) = st.vm.active_field_mut() {
                            buf.clear();
                            st.invalidate();
                        }
                    }
                }
                if should_destroy {
                    DestroyWindow(hwnd);
                }
                return 0;
            }
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let hdc = BeginPaint(hwnd, &mut ps);
                if let Ok(mut st) = cell.try_borrow_mut() {
                    st.render_into_dib();
                    if let Some(ref dib) = st.dib {
                        BitBlt(hdc, 0, 0, dib.w as i32, dib.h as i32, dib.hdc, 0, 0, SRCCOPY);
                    }
                }
                EndPaint(hwnd, &ps);
                return 0;
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                return 0;
            }
            WM_DESTROY => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    st.core.events.unsubscribe_console();
                    st.renderer.release();
                    st.dib = None;
                }
                CONSOLE_HWND.store(0, Ordering::SeqCst);
                win32_notch::register_console_hwnd(0);
                PostQuitMessage(0);
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    pub fn open_or_focus(core: Arc<AppCore>, initial_tab: Option<ConsoleTab>) {
        let existing = CONSOLE_HWND.load(Ordering::SeqCst);
        if existing != 0 {
            let hwnd = existing as *mut c_void as HWND;
            unsafe {
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
                if let Some(tab) = initial_tab {
                    let _ = PostMessageW(hwnd, WM_APP_SET_TAB, tab as usize, 0);
                }
            }
            return;
        }

        std::thread::Builder::new()
            .name("awaken-console".into())
            .spawn(move || unsafe {
                let hinst = GetModuleHandleW(ptr::null());
                let cls = win_sys::wide("AWAKENNativeConsoleClass");
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: 0,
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

                let mon = win_sys::resolve_target_monitor("primary", None);
                let dpi = win_sys::monitor_dpi_scale(&mon, ptr::null_mut());
                let ww = (DEFAULT_CONSOLE_W * dpi).round() as i32;
                let wh = (DEFAULT_CONSOLE_H * dpi).round() as i32;
                let wx = mon.left + ((mon.width() - ww) / 2).max(20);
                let wy = mon.top + ((mon.height() - wh) / 2).max(20);

                let hwnd = CreateWindowExW(
                    0,
                    cls.as_ptr(),
                    win_sys::wide("AWAKEN Console").as_ptr(),
                    WS_OVERLAPPEDWINDOW,
                    wx,
                    wy,
                    ww,
                    wh,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    hinst,
                    ptr::null_mut(),
                );
                if hwnd.is_null() {
                    return;
                }
                let actual_dpi = {
                    let d = GetDpiForWindow(hwnd);
                    if d >= 72 { d as f32 / 96.0 } else { dpi }
                };

                let rx = core.events.subscribe_console();
                core.events.set_console_hwnd(hwnd as isize);
                CONSOLE_HWND.store(hwnd as isize, Ordering::SeqCst);
                win32_notch::register_console_hwnd(hwnd as isize);

                let mut vm = ConsoleVm::new(core.settings());
                if let Some(tab) = initial_tab {
                    vm.tab = tab;
                }
                let (async_tx, async_rx) = mpsc::channel();
                let mut state = ConsoleState {
                    core: core.clone(),
                    rx,
                    async_tx,
                    async_rx,
                    hwnd,
                    vm,
                    renderer: ConsoleRenderer::new(),
                    dib: None,
                    hits: Vec::with_capacity(64),
                    dpi: actual_dpi,
                    logical_w: DEFAULT_CONSOLE_W,
                    logical_h: DEFAULT_CONSOLE_H,
                    last_frame: Instant::now(),
                    was_animating: false,
                    needs_redraw: true,
                    tracking_mouse: false,
                    last_hover_hit_idx: None,
                };
                state.refresh_all();
                state.vm.snap_animations();
                let raw_cell = Box::into_raw(Box::new(RefCell::new(state)));
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_cell as isize);
                ShowWindow(hwnd, SW_SHOW);
                SetForegroundWindow(hwnd);
                {
                    let mut st = (*raw_cell).borrow_mut();
                    st.present_now();
                    st.needs_redraw = false;
                }

                let mut msg: MSG = std::mem::zeroed();
                loop {
                    let should_poll = IsIconic(hwnd) == 0 && {
                        let st = (*raw_cell).borrow();
                        st.vm.is_animating() || st.needs_redraw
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
                            let mut st = (*raw_cell).borrow_mut();
                            let now = Instant::now();
                            let dt = if !st.was_animating {
                                1.0 / 120.0
                            } else {
                                now.duration_since(st.last_frame).as_secs_f32().clamp(0.001, 0.033)
                            };
                            st.last_frame = now;
                            if st.vm.is_animating() {
                                st.vm.step_animation(dt);
                            }
                            st.needs_redraw = false;
                            st.present_now();
                            st.was_animating = st.vm.is_animating();
                            st.was_animating
                        };
                        if animating {
                            let _ = DwmFlush();
                        }
                    } else {
                        {
                            let mut st = (*raw_cell).borrow_mut();
                            st.was_animating = false;
                            st.last_frame = Instant::now();
                        }
                        if GetMessageW(&mut msg, ptr::null_mut(), 0, 0) <= 0 {
                            break;
                        }
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(raw_cell));
                // Reclaim console pixmap + glyph cache memory immediately after closing!
                win_sys::trim_working_set();
            })
            .ok();
    }
}

#[cfg(windows)]
pub use host::open_or_focus;

#[cfg(target_os = "linux")]
pub use crate::linux_wayland::open_console as open_or_focus;

#[cfg(not(any(windows, target_os = "linux")))]
pub fn open_or_focus(_core: Arc<AppCore>, _initial_tab: Option<ConsoleTab>) {}
