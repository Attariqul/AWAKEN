use crate::anim::{exp_smooth, smoothstep, Spring, SCROLL_SMOOTH, UI_SNAPPY};
use crate::app_core::IslandSettings;
use crate::events::ConsoleTab;
use crate::gfx::{
    copy_premul_rgba_to_bgra, format_compact_rupiah, format_compact_tokens, format_rupiah,
    format_usd, point_in, provider_color, provider_short_label, rasterize_qr_pixmap,
    today_weekday_1_7, weekday_short_id, Canvas, FontBook, FontFace, IconKind, Rgba, ThemePalette,
};
use crate::models::{
    AiUsageSnapshot, AppSnapshot, DiscoveredPeer, FinanceChartBucket, FinanceTimelineSeries,
    PairingSessionInfo,
};
use crate::screen_time::{format_duration_id, AppUsageItem, ScreenTimePoint, ScreenTimeSummary};
use crate::win_sys::MemoryMetrics;
use std::path::Path;
use tiny_skia::{PathBuilder, Pixmap};

pub const SIDEBAR_W: f32 = 224.0;
pub const DEFAULT_CONSOLE_W: f32 = 1160.0;
pub const DEFAULT_CONSOLE_H: f32 = 740.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotifFilter {
    All,
    NotchOn,
    NotchOff,
    Exclusive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormKind {
    None,
    AddWallet,
    AddTransaction,
    AddBudget,
    AddHabit,
    AddAlarm,
    AddSchedule,
    AddAiAccount,
    PairManual,
    BackupExport,
    BackupImport,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldId {
    F0,
    F1,
    F2,
    F3,
    F4,
    Search,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConsoleAction {
    Nav(ConsoleTab),
    FocusSearch,
    Refresh,
    SyncAll,
    ToggleTheme,
    SetNotchMode(bool),
    CycleMonitorMode,
    ToggleFullscreenHide,
    ToggleAutostart,
    ToggleAutoLyrics,
    ToggleLyricsTranslate,
    ToggleDiscordJockieLyrics,
    ToggleHudOsd,
    ToggleDownloadsPill,
    OpenExplorer,
    ToggleCustomTaskbar,
    ToggleTaskbarHideWindows,
    ToggleTaskbarSysStats,
    RestoreWindowsTaskbar,
    QuitAll,
    // Finance
    SetTimeline(&'static str),
    PeriodShift(i32),
    PeriodReset,
    ExportCsv,
    DeleteWallet(String),
    DeleteTx(String),
    DeleteBudget(String),
    // Habits
    LogHabit(String, &'static str),
    DeleteHabit(String),
    // Alarms & Schedule
    ToggleAlarm(String, bool),
    TestAlarm(String),
    DeleteAlarm(String),
    ToggleQuietHours,
    ToggleQuietDay(i32),
    ImportScheduleFile,
    DeleteSchedule(String),
    // Notifications
    SetNotifFilter(NotifFilter),
    ScanNotifApps,
    RequestNotifAccess,
    RegisterSparse,
    OpenWinNotifSettings,
    ToggleNotifRule(String, &'static str),
    SimulateNotif(String),
    // AI Tokens
    RefreshAllAi,
    RefreshAi(String),
    SelectAiHistory(String),
    DeleteAi(String),
    // Sync LAN & Backup
    ToggleHost,
    OpenPairing,
    DiscoverPeers,
    PairDiscovered(String, u16),
    SyncPeer(String),
    ToggleWs(String, bool),
    RemovePeer(String),
    // Forms
    OpenForm(FormKind),
    CloseForm,
    FocusField(FieldId),
    SubmitForm,
    TestAiForm,
    ToggleFormOption,
    SelectScreenTimeDay(usize),
    SelectDashActivityTab(usize),
}

#[derive(Clone, Debug)]
pub struct ConsoleHit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: ConsoleAction,
}

#[derive(Clone, Debug)]
pub struct ConsoleVm {
    pub tab: ConsoleTab,
    pub snapshot: Option<AppSnapshot>,
    pub settings: IslandSettings,
    pub memory: MemoryMetrics,
    pub timeline: &'static str,
    pub period_offset: i32,
    pub finance_series: Option<FinanceTimelineSeries>,
    pub notif_filter: NotifFilter,
    pub notif_search: String,
    pub selected_ai_id: Option<String>,
    pub ai_history: Vec<AiUsageSnapshot>,
    pub pairing: Option<PairingSessionInfo>,
    pub discovered: Vec<DiscoveredPeer>,
    pub form: FormKind,
    pub fields: [String; 5],
    pub form_flag: bool,
    pub focused_field: Option<FieldId>,
    pub toast: Option<String>,
    pub scroll_y: f32,
    pub scroll_target_y: f32,
    pub scroll_spring: Spring,
    pub nav_pill_y: Spring,
    pub tab_anim: f32,
    last_tab: ConsoleTab,
    pub hover_pos: Option<(f32, f32)>,
    pub screen_time: Option<ScreenTimeSummary>,
    pub screen_time_selected_idx: Option<usize>,
    pub screen_time_hover_idx: Option<usize>,
    pub st_idx_spring: Spring,
    st_idx_inited: bool,
    pub dash_activity_tab: usize,
    pub dash_tab_spring: Spring,
    pub dash_seg_spring: Spring,
    pub toggle_springs: [Spring; 10],
    pub form_anim: Spring,
    last_form: FormKind,
}

impl ConsoleVm {
    pub fn nav_item_y(tab: ConsoleTab) -> f32 {
        match tab {
            ConsoleTab::Dashboard => 122.0,
            ConsoleTab::Finance => 157.0,
            ConsoleTab::Habits => 192.0,
            ConsoleTab::Alarms => 227.0,
            ConsoleTab::Notifications => 262.0,
            ConsoleTab::AiTokens => 297.0,
            ConsoleTab::Sync => 366.0,
            ConsoleTab::Settings => 401.0,
        }
    }

    pub fn new(settings: IslandSettings) -> Self {
        let mut vm = Self {
            tab: ConsoleTab::Dashboard,
            snapshot: None,
            settings,
            memory: MemoryMetrics::default(),
            timeline: "monthly",
            period_offset: 0,
            finance_series: None,
            notif_filter: NotifFilter::All,
            notif_search: String::new(),
            selected_ai_id: None,
            ai_history: Vec::new(),
            pairing: None,
            discovered: Vec::new(),
            form: FormKind::None,
            fields: [
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ],
            form_flag: false,
            focused_field: None,
            toast: None,
            scroll_y: 0.0,
            scroll_target_y: 0.0,
            scroll_spring: Spring::new(0.0),
            nav_pill_y: Spring::new(Self::nav_item_y(ConsoleTab::Dashboard)),
            tab_anim: 1.0,
            last_tab: ConsoleTab::Dashboard,
            hover_pos: None,
            screen_time: None,
            screen_time_selected_idx: None,
            screen_time_hover_idx: None,
            st_idx_spring: Spring::new(0.0),
            st_idx_inited: false,
            dash_activity_tab: 0,
            dash_tab_spring: Spring::new(0.0),
            dash_seg_spring: Spring::new(0.25),
            toggle_springs: [Spring::new(0.0); 10],
            form_anim: Spring::new(0.0),
            last_form: FormKind::None,
        };
        vm.snap_animations();
        vm
    }

    pub fn toggle_targets(&self) -> [f32; 10] {
        [
            if self.settings.hud_osd { 1.0 } else { 0.0 },
            if self.settings.auto_lyrics { 1.0 } else { 0.0 },
            if self.settings.lyrics_translate { 1.0 } else { 0.0 },
            if self.settings.discord_jockie_lyrics { 1.0 } else { 0.0 },
            if self.settings.show_downloads_pill { 1.0 } else { 0.0 },
            if self.settings.fullscreen_auto_hide { 1.0 } else { 0.0 },
            if self.settings.auto_start { 1.0 } else { 0.0 },
            if self.settings.custom_taskbar_enabled { 1.0 } else { 0.0 },
            if self.settings.taskbar_hide_windows_bar { 1.0 } else { 0.0 },
            if self.settings.taskbar_show_sys_stats { 1.0 } else { 0.0 },
        ]
    }

    pub fn active_screen_time_target_idx(&self) -> Option<usize> {
        let points = &self.screen_time.as_ref()?.points;
        if points.is_empty() {
            return None;
        }
        let n = points.len();
        self.screen_time_hover_idx
            .filter(|&i| i < n)
            .or_else(|| self.screen_time_selected_idx.filter(|&i| i < n))
            .or_else(|| points.iter().rposition(|p| p.active_seconds > 0).or(Some(n - 1)))
    }

    pub fn dash_seg_target(&self) -> f32 {
        if let Some(ref snap) = self.snapshot {
            let habit_total = snap.habits.len();
            let habit_done = snap
                .habits
                .iter()
                .filter(|h| snap.habit_streaks.get(&h.id).is_some_and(|s| s.today_status == "done"))
                .count();
            let wd = today_weekday_1_7();
            let has_sched = snap
                .schedule_items
                .iter()
                .any(|s| s.deleted_at.is_none() && s.day_of_week == wd);
            let has_alarm = snap
                .alarms
                .iter()
                .any(|a| a.deleted_at.is_none() && a.enabled);
            match self.dash_activity_tab {
                0 if habit_total > 0 => (habit_done as f32 / habit_total as f32).clamp(0.08, 1.0),
                1 if has_sched => 1.0,
                2 if has_alarm => 0.65,
                _ => 0.25,
            }
        } else {
            0.25
        }
    }

    pub fn snap_animations(&mut self) {
        self.scroll_spring.snap(self.scroll_target_y);
        self.scroll_y = self.scroll_target_y;
        self.nav_pill_y.snap(Self::nav_item_y(self.tab));
        self.last_tab = self.tab;
        self.tab_anim = 1.0;
        if let Some(idx) = self.active_screen_time_target_idx() {
            self.st_idx_spring.snap(idx as f32);
            self.st_idx_inited = true;
        }
        self.dash_tab_spring.snap(self.dash_activity_tab as f32);
        self.dash_seg_spring.snap(self.dash_seg_target());
        let toggles = self.toggle_targets();
        for i in 0..10 {
            self.toggle_springs[i].snap(toggles[i]);
        }
        self.last_form = self.form;
        self.form_anim.snap(if self.form != FormKind::None { 1.0 } else { 0.0 });
    }

    pub fn is_animating(&self) -> bool {
        let nav_t = Self::nav_item_y(self.tab);
        let form_t = if self.form != FormKind::None { 1.0 } else { 0.0 };
        let toggles = self.toggle_targets();
        let st_anim = self
            .active_screen_time_target_idx()
            .is_some_and(|i| !self.st_idx_inited || !self.st_idx_spring.is_settled(i as f32, 0.005, 0.02));
        !self.scroll_spring.is_settled(self.scroll_target_y, 0.25, 1.0)
            || !self.nav_pill_y.is_settled(nav_t, 0.15, 0.5)
            || self.tab_anim < 0.995
            || self.tab != self.last_tab
            || st_anim
            || !self.dash_tab_spring.is_settled(self.dash_activity_tab as f32, 0.005, 0.02)
            || !self.dash_seg_spring.is_settled(self.dash_seg_target(), 0.005, 0.02)
            || (0..10).any(|i| !self.toggle_springs[i].is_settled(toggles[i], 0.005, 0.02))
            || !self.form_anim.is_settled(form_t, 0.005, 0.02)
            || self.form != self.last_form
    }

    pub fn step_animation(&mut self, dt_sec: f32) {
        let dt = dt_sec.clamp(0.001, 0.05);
        if self.tab != self.last_tab {
            self.last_tab = self.tab;
            self.tab_anim = 0.0;
        }
        if self.form != self.last_form {
            self.last_form = self.form;
            if self.form != FormKind::None {
                self.form_anim.snap(0.0);
            }
        }

        self.scroll_spring.step_spec(self.scroll_target_y, SCROLL_SMOOTH, dt);
        self.scroll_spring.settle_if_close(self.scroll_target_y, 0.25, 1.0);
        self.scroll_y = self.scroll_spring.value.max(0.0);

        let nav_t = Self::nav_item_y(self.tab);
        self.nav_pill_y.step_spec(nav_t, UI_SNAPPY, dt);
        self.nav_pill_y.settle_if_close(nav_t, 0.15, 0.5);

        self.tab_anim = exp_smooth(self.tab_anim, 1.0, 18.0, dt);
        if self.tab_anim >= 0.995 {
            self.tab_anim = 1.0;
        }

        if let Some(idx) = self.active_screen_time_target_idx() {
            let t = idx as f32;
            if !self.st_idx_inited {
                self.st_idx_spring.snap(t);
                self.st_idx_inited = true;
            } else {
                self.st_idx_spring.step_spec(t, UI_SNAPPY, dt);
                self.st_idx_spring.settle_if_close(t, 0.005, 0.02);
            }
        }

        let dt_t = self.dash_activity_tab as f32;
        self.dash_tab_spring.step_spec(dt_t, UI_SNAPPY, dt);
        self.dash_tab_spring.settle_if_close(dt_t, 0.005, 0.02);

        let ds_t = self.dash_seg_target();
        self.dash_seg_spring.step_spec(ds_t, UI_SNAPPY, dt);
        self.dash_seg_spring.settle_if_close(ds_t, 0.005, 0.02);

        let toggles = self.toggle_targets();
        for i in 0..10 {
            self.toggle_springs[i].step_spec(toggles[i], UI_SNAPPY, dt);
            self.toggle_springs[i].settle_if_close(toggles[i], 0.005, 0.02);
        }

        let form_t = if self.form != FormKind::None { 1.0 } else { 0.0 };
        self.form_anim.step_spec(form_t, UI_SNAPPY, dt);
        self.form_anim.settle_if_close(form_t, 0.005, 0.02);
    }

    pub fn active_field_mut(&mut self) -> Option<&mut String> {
        match self.focused_field? {
            FieldId::F0 => Some(&mut self.fields[0]),
            FieldId::F1 => Some(&mut self.fields[1]),
            FieldId::F2 => Some(&mut self.fields[2]),
            FieldId::F3 => Some(&mut self.fields[3]),
            FieldId::F4 => Some(&mut self.fields[4]),
            FieldId::Search => Some(&mut self.notif_search),
        }
    }
}

pub struct ConsoleRenderer {
    pub fonts: FontBook,
    pixmap: Option<Pixmap>,
    qr_cache: Option<(String, u32, Pixmap)>,
}

impl Default for ConsoleRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl ConsoleRenderer {
    pub fn new() -> Self {
        Self {
            fonts: FontBook::new(),
            pixmap: None,
            qr_cache: None,
        }
    }

    pub fn release(&mut self) {
        self.pixmap = None;
        self.qr_cache = None;
        self.fonts.clear_cache();
    }

    pub fn render_to_bgra(
        &mut self,
        vm: &ConsoleVm,
        logical_w: f32,
        logical_h: f32,
        dpi: f32,
        dst_bgra: &mut [u8],
        fb_w: u32,
        fb_h: u32,
        hits: &mut Vec<ConsoleHit>,
    ) {
        hits.clear();
        if fb_w < 32 || fb_h < 32 {
            return;
        }
        let need = self
            .pixmap
            .as_ref()
            .map(|p| p.width() != fb_w || p.height() != fb_h)
            .unwrap_or(true);
        let mut pm = if need {
            match Pixmap::new(fb_w, fb_h) {
                Some(p) => p,
                None => return,
            }
        } else {
            self.pixmap.take().unwrap()
        };

        let pal = ThemePalette::from_mode(&vm.settings.theme_mode);
        let mut c = Canvas::new(&mut pm, dpi);
        c.fill_all(pal.canvas);

        let content_x = SIDEBAR_W;
        let content_w = (logical_w - SIDEBAR_W).max(320.0);

        // Draw page body first so scrolled content clips cleanly behind opaque header and sidebar.
        let tab_alpha = smoothstep(0.0, 1.0, vm.tab_anim);
        let body_x = content_x + 24.0;
        let body_y = 66.0 - vm.scroll_y + (1.0 - tab_alpha) * 8.0;
        let body_w = (content_w - 48.0).max(280.0);

        c.set_alpha_mul(tab_alpha);
        match vm.tab {
            ConsoleTab::Dashboard => self.draw_dashboard(&mut c, vm, &pal, body_x, body_y, body_w, hits),
            ConsoleTab::Finance => self.draw_finance(&mut c, vm, &pal, body_x, body_y, body_w, hits),
            ConsoleTab::Habits => self.draw_habits(&mut c, vm, &pal, body_x, body_y, body_w, hits),
            ConsoleTab::Alarms => self.draw_alarms(&mut c, vm, &pal, body_x, body_y, body_w, hits),
            ConsoleTab::Notifications => self.draw_notifications(&mut c, vm, &pal, body_x, body_y, body_w, hits),
            ConsoleTab::AiTokens => self.draw_ai_tokens(&mut c, vm, &pal, body_x, body_y, body_w, hits),
            ConsoleTab::Sync => self.draw_sync(&mut c, vm, &pal, body_x, body_y, body_w, hits),
            ConsoleTab::Settings => self.draw_settings(&mut c, vm, &pal, body_x, body_y, body_w, hits),
        }
        c.set_alpha_mul(1.0);

        // Discard hits covered by header so clicks on Refresh/Sync never hit scrolled cards underneath.
        hits.retain(|h| h.y + h.h > 54.0 && h.x + h.w > SIDEBAR_W);
        let content_bottom = hits
            .iter()
            .filter(|h| h.x + h.w > SIDEBAR_W)
            .map(|h| h.y + h.h)
            .fold(logical_h, f32::max);
        let content_h = (content_bottom - (66.0 - vm.scroll_y)).max(logical_h - 54.0);
        self.draw_header(&mut c, vm, &pal, content_x, content_w, hits);
        if vm.scroll_y > 0.5 && logical_h > 80.0 {
            let track_x = logical_w - 6.0;
            let track_y = 58.0;
            let track_h = (logical_h - track_y - 6.0).max(20.0);
            let max_scroll = (content_h - (logical_h - 66.0)).max(vm.scroll_y);
            let thumb_h = (track_h * (track_h / content_h.max(track_h + 1.0))).clamp(24.0, track_h);
            let frac = (vm.scroll_y / max_scroll.max(1.0)).clamp(0.0, 1.0);
            let thumb_y = track_y + (track_h - thumb_h) * frac;
            c.fill_rrect(track_x, track_y, 3.0, track_h, 1.5, pal.border.with_alpha(110));
            c.fill_rrect(track_x, thumb_y, 3.0, thumb_h, 1.5, pal.border_strong.with_alpha(210));
        }
        self.draw_sidebar(&mut c, vm, &pal, logical_h, hits);

        if vm.form != FormKind::None {
            self.draw_form_overlay(&mut c, vm, &pal, logical_w, logical_h, hits);
        }

        copy_premul_rgba_to_bgra(pm.data(), dst_bgra);
        self.pixmap = Some(pm);
    }

    fn draw_sidebar(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &ConsoleVm,
        pal: &ThemePalette,
        h: f32,
        hits: &mut Vec<ConsoleHit>,
    ) {
        c.fill_rrect(0.0, 0.0, SIDEBAR_W, h, 0.0, pal.sidebar);
        c.draw_line(SIDEBAR_W, 0.0, SIDEBAR_W, h, 1.0, pal.border);

        // Top brand bar (monochrome AWAKEN mark + compact sidebar/refresh icon)
        c.fill_rrect(16.0, 14.0, 28.0, 28.0, 8.0, pal.surface_elevated);
        c.stroke_rrect(16.0, 14.0, 28.0, 28.0, 8.0, 1.0, pal.border_strong);
        c.draw_icon(IconKind::AwakenMark, 30.0, 28.5, 16.5, pal.text_primary);
        c.draw_text(&mut self.fonts, "AWAKEN", 52.0, 32.5, FontFace::GeistSemi, 14.0, pal.text_primary);
        c.draw_icon(IconKind::SidebarToggle, SIDEBAR_W - 24.0, 28.0, 15.0, pal.text_muted);
        hits.push(ConsoleHit {
            x: SIDEBAR_W - 38.0,
            y: 14.0,
            w: 28.0,
            h: 28.0,
            action: ConsoleAction::Refresh,
        });

        // Search pill ("Cari...  Ctrl K")
        let sx = 14.0;
        let sy = 56.0;
        let sw = SIDEBAR_W - 28.0;
        c.fill_rrect(sx, sy, sw, 32.0, 9.0, pal.surface_subtle);
        c.stroke_rrect(sx, sy, sw, 32.0, 9.0, 1.0, pal.border);
        c.draw_icon(IconKind::Search, sx + 15.0, sy + 16.0, 12.5, pal.text_muted);
        c.draw_text(&mut self.fonts, "Cari...", sx + 28.0, sy + 20.0, FontFace::InterReg, 11.5, pal.text_muted);
        c.fill_rrect(sx + sw - 46.0, sy + 7.0, 24.0, 18.0, 5.0, pal.surface_elevated);
        c.draw_text_centered(&mut self.fonts, "Ctrl", sx + sw - 34.0, sy + 19.3, FontFace::InterSemi, 8.6, pal.text_muted);
        c.fill_rrect(sx + sw - 19.0, sy + 7.0, 14.0, 18.0, 5.0, pal.surface_elevated);
        c.draw_text_centered(&mut self.fonts, "K", sx + sw - 12.0, sy + 19.3, FontFace::InterSemi, 8.6, pal.text_muted);
        hits.push(ConsoleHit {
            x: sx,
            y: sy,
            w: sw,
            h: 32.0,
            action: ConsoleAction::FocusSearch,
        });

        let draw_section_label = |c: &mut Canvas<'_>, fonts: &mut FontBook, lbl: &str, y: f32| {
            c.draw_text(fonts, lbl, 18.0, y, FontFace::InterSemi, 9.8, pal.text_muted);
        };
        // Smooth sliding active pill behind the 8 nav items.
        let pill_y = vm.nav_pill_y.value;
        c.fill_rrect(12.0, pill_y, SIDEBAR_W - 24.0, 32.0, 9.0, pal.surface_elevated);
        c.stroke_rrect(12.0, pill_y, SIDEBAR_W - 24.0, 32.0, 9.0, 0.9, pal.border);

        let mut draw_nav_item = |c: &mut Canvas<'_>, fonts: &mut FontBook, tab: ConsoleTab, label: &str, icon: IconKind, ny: f32| {
            let active = vm.tab == tab;
            let hov = point_in(vm.hover_pos, 12.0, ny, SIDEBAR_W - 24.0, 32.0);
            if !active && hov {
                c.fill_rrect(12.0, ny, SIDEBAR_W - 24.0, 32.0, 9.0, pal.surface_subtle);
            }
            let fg = if active { pal.text_primary } else { pal.text_secondary };
            c.draw_icon(icon, 28.0, ny + 16.0, 14.5, fg);
            c.draw_text(fonts, label, 45.0, ny + 20.0, if active { FontFace::InterSemi } else { FontFace::InterMed }, 12.0, fg);
            hits.push(ConsoleHit {
                x: 12.0,
                y: ny,
                w: SIDEBAR_W - 24.0,
                h: 32.0,
                action: ConsoleAction::Nav(tab),
            });
        };

        draw_section_label(c, &mut self.fonts, "UTAMA", 112.0);
        let mut ny = 122.0;
        for (tab, label, icon) in [
            (ConsoleTab::Dashboard, "Dasbor", IconKind::GridDashboard),
            (ConsoleTab::Finance, "Keuangan", IconKind::Wallet),
            (ConsoleTab::Habits, "Habit & Streak", IconKind::Flame),
            (ConsoleTab::Alarms, "Alarm & Jadwal", IconKind::Alarm),
            (ConsoleTab::Notifications, "Notifikasi", IconKind::Bell),
            (ConsoleTab::AiTokens, "AI Token", IconKind::Cpu),
        ] {
            draw_nav_item(c, &mut self.fonts, tab, label, icon, ny);
            ny += 35.0;
        }

        draw_section_label(c, &mut self.fonts, "SISTEM", 356.0);
        let mut sy_nav = 366.0;
        for (tab, label, icon) in [
            (ConsoleTab::Sync, "Sync LAN", IconKind::Wifi),
            (ConsoleTab::Settings, "Pengaturan", IconKind::Settings),
        ] {
            draw_nav_item(c, &mut self.fonts, tab, label, icon, sy_nav);
            sy_nav += 35.0;
        }
        // Quick-launch Standalone File Explorer
        let exp_hov = point_in(vm.hover_pos, 12.0, sy_nav, SIDEBAR_W - 24.0, 32.0);
        if exp_hov {
            c.fill_rrect(12.0, sy_nav, SIDEBAR_W - 24.0, 32.0, 9.0, pal.surface_subtle);
        }
        c.draw_icon(IconKind::Folder, 28.0, sy_nav + 16.0, 14.5, pal.text_secondary);
        c.draw_text(&mut self.fonts, "File Explorer", 45.0, sy_nav + 20.0, FontFace::InterMed, 12.0, pal.text_secondary);
        hits.push(ConsoleHit {
            x: 12.0,
            y: sy_nav,
            w: SIDEBAR_W - 24.0,
            h: 32.0,
            action: ConsoleAction::OpenExplorer,
        });
        sy_nav += 35.0;

        // Bottom "Status Sistem" card — guard height so it never overlaps the theme toggle button.
        let by = h - 46.0;
        let card_w = SIDEBAR_W - 28.0;
        if sy_nav + 14.0 + 108.0 + 12.0 <= by {
            let card_y = (by - 12.0 - 108.0).max(sy_nav + 14.0);
            c.fill_rrect(14.0, card_y, card_w, 108.0, 12.0, pal.surface);
            c.stroke_rrect(14.0, card_y, card_w, 108.0, 12.0, 1.0, pal.border);
            c.draw_icon(IconKind::AwakenMark, 28.0, card_y + 20.0, 11.5, pal.text_secondary);
            c.draw_text(&mut self.fonts, "Status Sistem", 39.0, card_y + 23.5, FontFace::InterSemi, 11.0, pal.text_primary);
            let island_lbl = if vm.settings.notch_mode { "Flush Notch" } else { "Dynamic Pill" };
            let host_lbl = if vm.snapshot.as_ref().is_some_and(|s| s.host_active) {
                "Aktif"
            } else {
                "Siaga"
            };
            for (i, txt) in [
                format!("Island: {island_lbl}"),
                format!("Sync LAN: {host_lbl}"),
                format!("RAM: {:.1} MB · v{}", vm.memory.private_mb, env!("CARGO_PKG_VERSION")),
            ]
            .iter()
            .enumerate()
            {
                let ly = card_y + 44.0 + i as f32 * 20.0;
                c.fill_circle(27.0, ly - 3.0, 1.9, pal.text_muted);
                c.draw_text_ellipsized(&mut self.fonts, txt, 36.0, ly, FontFace::InterReg, 10.2, card_w - 30.0, pal.text_secondary);
            }
        } else if sy_nav + 14.0 + 28.0 <= by {
            let pill_y = by - 8.0 - 24.0;
            c.fill_rrect(14.0, pill_y, card_w, 24.0, 8.0, pal.surface);
            c.stroke_rrect(14.0, pill_y, card_w, 24.0, 8.0, 1.0, pal.border);
            let compact_txt = format!("v{} · RAM {:.1} MB", env!("CARGO_PKG_VERSION"), vm.memory.private_mb);
            c.draw_text_centered(&mut self.fonts, &compact_txt, 14.0 + card_w * 0.5, pill_y + 15.5, FontFace::InterMed, 10.0, pal.text_secondary);
        }

        self.btn(c, vm, pal, 14.0, by, card_w, 32.0, if pal.is_dark { "Mode Terang" } else { "Mode Gelap" }, false, ConsoleAction::ToggleTheme, hits);
    }

    fn draw_header(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &ConsoleVm,
        pal: &ThemePalette,
        x: f32,
        w: f32,
        hits: &mut Vec<ConsoleHit>,
    ) {
        c.fill_rrect(x, 0.0, w, 54.0, 0.0, pal.canvas);
        let title = match vm.tab {
            ConsoleTab::Dashboard => "Dasbor",
            ConsoleTab::Finance => "Keuangan & 4 Timeline",
            ConsoleTab::Habits => "Habit & Streak Engine",
            ConsoleTab::Alarms => "Alarm & Jadwal Mingguan",
            ConsoleTab::Notifications => "Filter Notifikasi Desktop",
            ConsoleTab::AiTokens => "AI Token & Kuota Tracker",
            ConsoleTab::Sync => "Sync LAN Terenkripsi & Backup",
            ConsoleTab::Settings => "Pengaturan Island & Aplikasi",
        };
        c.draw_text(&mut self.fonts, title, x + 24.0, 34.0, FontFace::GeistSemi, 18.0, pal.text_primary);

        if let Some(ref msg) = vm.toast {
            let tw = self.fonts.measure(msg, FontFace::InterMed, 11.0) + 22.0;
            let tx = x + w - 216.0 - tw;
            if tx > x + 260.0 {
                c.fill_rrect(tx, 14.0, tw, 26.0, 8.0, pal.accent_soft);
                c.draw_text(&mut self.fonts, msg, tx + 11.0, 31.0, FontFace::InterMed, 11.0, pal.accent);
            }
        }

        self.btn(c, vm, pal, x + w - 202.0, 13.0, 84.0, 28.0, "Refresh", false, ConsoleAction::Refresh, hits);
        self.btn(c, vm, pal, x + w - 110.0, 13.0, 86.0, 28.0, "Sync LAN", true, ConsoleAction::SyncAll, hits);
    }

    fn draw_dashboard(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &ConsoleVm,
        pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        hits: &mut Vec<ConsoleHit>,
    ) {
        let Some(ref snap) = vm.snapshot else {
            return;
        };
        let gap = 14.0;
        let kw = (w - gap * 2.0) / 3.0;

        // Top 3 KPI cards aligned with AWAKEN pillars (Keuangan · Habit · AI Token / Agenda)
        let income = snap.cash_flow.monthly_income.max(0);
        let net = snap.cash_flow.net_cash_flow;
        let savings_pct = if income > 0 {
            ((net as f64 / income as f64) * 100.0).clamp(-99.0, 99.0)
        } else {
            0.0
        };
        let net_inline = if net >= 0 {
            format!("+{}", format_compact_rupiah(net))
        } else {
            format_compact_rupiah(net)
        };

        let habit_total = snap.habits.len();
        let habit_done = snap
            .habits
            .iter()
            .filter(|h| snap.habit_streaks.get(&h.id).is_some_and(|s| s.today_status == "done"))
            .count();
        let avg_rate = if habit_total > 0 {
            snap.habits
                .iter()
                .map(|h| snap.habit_streaks.get(&h.id).map(|s| s.completion_rate_30d * 100.0).unwrap_or(0.0))
                .sum::<f64>()
                / habit_total as f64
        } else {
            0.0
        };
        let best_streak = snap
            .habits
            .iter()
            .filter_map(|h| snap.habit_streaks.get(&h.id).map(|s| s.current_streak))
            .max()
            .unwrap_or(0);

        let wd = today_weekday_1_7();
        let today_scheds: Vec<_> = snap
            .schedule_items
            .iter()
            .filter(|s| s.deleted_at.is_none() && s.day_of_week == wd)
            .collect();
        let active_alarms: Vec<_> = snap
            .alarms
            .iter()
            .filter(|a| a.deleted_at.is_none() && a.enabled)
            .collect();

        let (k3_title, k3_val, k3_badge, k3_pos, k3_inline, k3_sub, k3_tab) =
            if let Some(primary_ai) = snap
                .ai_accounts
                .iter()
                .filter(|a| a.account.enabled)
                .min_by(|a, b| {
                    let pa = a.latest.as_ref().and_then(|l| l.remaining_pct).unwrap_or(999.0);
                    let pb = b.latest.as_ref().and_then(|l| l.remaining_pct).unwrap_or(999.0);
                    pa.partial_cmp(&pb).unwrap_or(std::cmp::Ordering::Equal)
                })
                .or_else(|| snap.ai_accounts.first())
            {
                let pct = primary_ai.latest.as_ref().and_then(|l| l.remaining_pct).unwrap_or(0.0);
                let usd = primary_ai
                    .latest
                    .as_ref()
                    .and_then(|l| l.balance_usd)
                    .map(|b| format_usd(Some(b)))
                    .unwrap_or_else(|| format!("{} akun", snap.ai_accounts.len()));
                (
                    "Sisa Kuota AI",
                    format!("{:.0}%", pct.clamp(0.0, 100.0)),
                    format!("{:.0}%", pct.clamp(0.0, 100.0)),
                    pct > 25.0,
                    usd,
                    format!("· {}", primary_ai.account.label),
                    ConsoleTab::AiTokens,
                )
            } else {
                (
                    "Agenda & Alarm",
                    format!("{}j", today_scheds.len()),
                    format!("{} aktif", active_alarms.len()),
                    true,
                    format!("+{}", active_alarms.len()),
                    "alarm aktif hari ini".to_string(),
                    ConsoleTab::Alarms,
                )
            };

        let kpi_defs: [(&str, String, String, bool, String, String, ConsoleTab, bool); 3] = [
            (
                "Saldo Total",
                format_compact_rupiah(snap.cash_flow.total_balance),
                format!("{:.1}%", savings_pct.abs()),
                net >= 0,
                net_inline,
                "bulan ini".to_string(),
                ConsoleTab::Finance,
                false,
            ),
            (
                "Konsistensi Habit",
                format!("{avg_rate:.0}%"),
                format!("{best_streak}h"),
                habit_done > 0 || avg_rate >= 50.0,
                format!("+{habit_done}/{habit_total}"),
                "selesai hari ini".to_string(),
                ConsoleTab::Habits,
                false,
            ),
            (k3_title, k3_val, k3_badge, k3_pos, k3_inline, k3_sub, k3_tab, true),
        ];

        for (i, (title, val, badge, pos, inline_hi, sub, nav_tab, show_info)) in kpi_defs.into_iter().enumerate() {
            let kx = x + i as f32 * (kw + gap);
            let hov = point_in(vm.hover_pos, kx, y, kw, 90.0);
            c.fill_rrect(kx, y, kw, 90.0, 12.0, if hov { pal.surface_elevated } else { pal.surface });
            c.stroke_rrect(kx, y, kw, 90.0, 12.0, 1.0, if hov { pal.border_strong } else { pal.border });
            c.draw_text(&mut self.fonts, title, kx + 18.0, y + 27.0, FontFace::InterMed, 11.5, pal.text_secondary);
            if show_info {
                let tw = self.fonts.measure(title, FontFace::InterMed, 11.5);
                c.draw_icon(IconKind::InfoCircle, kx + 28.0 + tw, y + 23.0, 11.5, pal.text_muted);
            }
            c.draw_delta_badge(&mut self.fonts, kx + kw - 18.0, y + 23.0, &badge, pos);
            c.draw_text(&mut self.fonts, &val, kx + 18.0, y + 66.0, FontFace::GeistSemi, 22.0, pal.text_primary);
            let vw = self.fonts.measure(&val, FontFace::GeistSemi, 22.0);
            let hi_col = if pos { pal.accent } else { pal.danger };
            c.draw_text(&mut self.fonts, &inline_hi, kx + 26.0 + vw, y + 65.0, FontFace::InterSemi, 11.0, hi_col);
            let hw = self.fonts.measure(&inline_hi, FontFace::InterSemi, 11.0);
            c.draw_text_ellipsized(&mut self.fonts, &sub, kx + 32.0 + vw + hw, y + 65.0, FontFace::InterReg, 10.5, kw - 48.0 - vw - hw, pal.text_muted);
            hits.push(ConsoleHit { x: kx, y, w: kw, h: 90.0, action: ConsoleAction::Nav(nav_tab) });
        }

        // Row 2: Centerpiece "Durasi Penggunaan Layar" Monochrome Gradient Area Chart
        let r2_y = y + 104.0;
        let r2_h = 276.0;
        self.card(c, pal, x, r2_y, w, r2_h);

        let st = vm.screen_time.as_ref();
        let total_14d = st.map(|s| s.total_14d_seconds).unwrap_or(0);
        let today_sec = st.map(|s| s.today_seconds).unwrap_or(0);
        let delta_pct = st.map(|s| s.delta_pct).unwrap_or(0.0);
        c.draw_text(&mut self.fonts, "Durasi Penggunaan Layar", x + 20.0, r2_y + 28.0, FontFace::InterMed, 12.0, pal.text_secondary);
        let title_w = self.fonts.measure("Durasi Penggunaan Layar", FontFace::InterMed, 12.0);
        c.draw_icon(IconKind::InfoCircle, x + 31.0 + title_w, r2_y + 24.0, 12.0, pal.text_muted);
        c.draw_text(&mut self.fonts, &format_duration_id(total_14d), x + 20.0, r2_y + 58.0, FontFace::GeistSemi, 24.0, pal.text_primary);
        let hero_w = self.fonts.measure(&format_duration_id(total_14d), FontFace::GeistSemi, 24.0);
        c.draw_text(
            &mut self.fonts,
            &format!("Hari ini {} · 14 hari terakhir", format_duration_id(today_sec)),
            x + 32.0 + hero_w,
            r2_y + 56.0,
            FontFace::InterReg,
            11.0,
            pal.text_muted,
        );
        c.draw_delta_badge(
            &mut self.fonts,
            x + w - 20.0,
            r2_y + 51.0,
            &format!("{:.1}% vs minggu lalu", delta_pct.abs()),
            delta_pct <= 5.0,
        );

        let plot_x = x + 56.0;
        let plot_y = r2_y + 84.0;
        let plot_w = w - 80.0;
        let plot_h = 152.0;
        let plot_bottom = plot_y + plot_h;

        let empty_pts: Vec<ScreenTimePoint> = Vec::new();
        let points = st.map(|s| &s.points).unwrap_or(&empty_pts);
        let max_sec = points
            .iter()
            .map(|p| p.active_seconds)
            .max()
            .unwrap_or(0);
        let max_hours = ((max_sec as f32 / 3600.0).ceil().max(4.0) / 2.0).ceil() * 2.0;
        let y_max = max_hours * 3600.0;

        // Horizontal hairline gridlines + Y-axis hour ticks
        for step in 0..=4 {
            let frac = step as f32 / 4.0;
            let gy = plot_bottom - frac * plot_h;
            c.draw_line(plot_x, gy, plot_x + plot_w, gy, 1.0, if pal.is_dark { Rgba::hex(0x1F1F24, 255) } else { Rgba::hex(0xE4E4E7, 255) });
            let h_val = (max_hours * frac).round() as i32;
            let lbl = format!("{h_val}j");
            let lw = self.fonts.measure(&lbl, FontFace::GeistReg, 10.0);
            c.draw_text(&mut self.fonts, &lbl, plot_x - 10.0 - lw, gy + 3.5, FontFace::GeistReg, 10.0, pal.text_muted);
        }

        if points.len() >= 2 {
            let n = points.len();
            let mut coords: Vec<(f32, f32)> = Vec::with_capacity(n);
            for (i, pt) in points.iter().enumerate() {
                let px = plot_x + (i as f32 / (n - 1) as f32) * plot_w;
                let norm = (pt.active_seconds as f32 / y_max).clamp(0.0, 1.0);
                let py = plot_bottom - norm * (plot_h - 6.0);
                coords.push((px, py));
            }

            // Build gradient fill path under polyline
            let s = c.scale;
            let mut area = PathBuilder::new();
            area.move_to(coords[0].0 * s, plot_bottom * s);
            for &(px, py) in &coords {
                area.line_to(px * s, py * s);
            }
            area.line_to(coords[n - 1].0 * s, plot_bottom * s);
            area.close();
            if let Some(area_path) = area.finish() {
                let top_col = if pal.is_dark { Rgba::new(255, 255, 255, 44) } else { Rgba::new(9, 9, 11, 28) };
                let bot_col = if pal.is_dark { Rgba::new(255, 255, 255, 0) } else { Rgba::new(9, 9, 11, 0) };
                c.fill_vertical_gradient_path(&area_path, plot_y, plot_bottom, top_col, bot_col);
            }

            let mut line_pb = PathBuilder::new();
            for (i, &(px, py)) in coords.iter().enumerate() {
                if i == 0 {
                    line_pb.move_to(px * s, py * s);
                } else {
                    line_pb.line_to(px * s, py * s);
                }
            }
            if let Some(lp) = line_pb.finish() {
                let stroke_col = if pal.is_dark { Rgba::hex(0xE4E4E7, 255) } else { Rgba::hex(0x18181B, 255) };
                c.stroke_path_round(&lp, 1.8, stroke_col);
            }

            // Selected point crosshair, marker, tooltip popover, & X-axis labels (gliding smoothly!)
            let target_idx = vm
                .active_screen_time_target_idx()
                .unwrap_or(n - 1);
            let f = if vm.st_idx_inited {
                vm.st_idx_spring.value.clamp(0.0, (n - 1) as f32)
            } else {
                target_idx as f32
            };
            let lo = f.floor() as usize;
            let hi = (lo + 1).min(n - 1);
            let frac = f - lo as f32;
            let sx_pt = coords[lo].0 + (coords[hi].0 - coords[lo].0) * frac;
            let sy_pt = coords[lo].1 + (coords[hi].1 - coords[lo].1) * frac;
            let sel_idx = (f.round() as usize).min(n - 1);

            c.draw_line(sx_pt, plot_y, sx_pt, plot_bottom, 1.0, if pal.is_dark { Rgba::hex(0x52525B, 220) } else { Rgba::hex(0xA1A1AA, 220) });
            c.fill_circle(sx_pt, sy_pt, 7.0, if pal.is_dark { Rgba::new(255, 255, 255, 36) } else { Rgba::new(9, 9, 11, 24) });
            c.fill_circle(sx_pt, sy_pt, 4.2, pal.text_primary);
            c.stroke_circle(sx_pt, sy_pt, 4.2, 1.2, pal.surface);

            // X-axis sparse labels + active pure-white pill gliding smoothly with sx_pt
            let step_w = plot_w / (n - 1) as f32;
            for (i, pt) in points.iter().enumerate() {
                let lx = coords[i].0;
                hits.push(ConsoleHit {
                    x: lx - step_w * 0.5,
                    y: plot_y,
                    w: step_w,
                    h: plot_h + 28.0,
                    action: ConsoleAction::SelectScreenTimeDay(i),
                });
                if i != sel_idx && (i == 0 || i == n - 1 || i % 3 == 0) && (lx - sx_pt).abs() > 68.0 {
                    c.draw_text_centered(&mut self.fonts, &pt.short_label, lx, plot_bottom + 21.0, FontFace::InterReg, 10.0, pal.text_muted);
                }
            }
            let sel_pt = &points[sel_idx];
            let pill_w = self.fonts.measure(&sel_pt.short_label, FontFace::InterSemi, 10.0) + 20.0;
            let pill_x = (sx_pt - pill_w * 0.5).clamp(plot_x, plot_x + plot_w - pill_w);
            let pill_bg = if pal.is_dark { Rgba::hex(0xFAFAFA, 255) } else { Rgba::hex(0x09090B, 255) };
            let pill_fg = if pal.is_dark { Rgba::hex(0x09090B, 255) } else { Rgba::hex(0xFFFFFF, 255) };
            c.fill_rrect(pill_x, plot_bottom + 7.0, pill_w, 22.0, 11.0, pill_bg);
            c.draw_text_centered(&mut self.fonts, &sel_pt.short_label, pill_x + pill_w * 0.5, plot_bottom + 21.5, FontFace::InterSemi, 10.0, pill_fg);

            // Floating popover tooltip (smart flip so it never clips outside card)
            let tip_w = 152.0;
            let tip_h = if sel_pt.top_app.is_empty() { 50.0 } else { 64.0 };
            let tip_x = if sx_pt + 14.0 + tip_w <= plot_x + plot_w {
                sx_pt + 14.0
            } else {
                (sx_pt - 14.0 - tip_w).max(plot_x)
            };
            let tip_y = (sy_pt - tip_h * 0.5).clamp(plot_y + 2.0, plot_bottom - tip_h - 4.0);
            c.fill_rrect(tip_x, tip_y, tip_w, tip_h, 10.0, if pal.is_dark { Rgba::hex(0x18181B, 248) } else { Rgba::hex(0xFFFFFF, 250) });
            c.stroke_rrect(tip_x, tip_y, tip_w, tip_h, 10.0, 1.0, pal.border_strong);
            c.draw_text(&mut self.fonts, &sel_pt.full_label, tip_x + 12.0, tip_y + 18.0, FontFace::InterSemi, 10.5, pal.text_primary);
            c.fill_circle(tip_x + 16.0, tip_y + 33.0, 3.0, pal.text_primary);
            c.draw_text(&mut self.fonts, "Layar", tip_x + 25.0, tip_y + 36.5, FontFace::InterReg, 10.5, pal.text_secondary);
            let dur_str = format_duration_id(sel_pt.active_seconds);
            let dw = self.fonts.measure(&dur_str, FontFace::GeistSemi, 11.0);
            c.draw_text(&mut self.fonts, &dur_str, tip_x + tip_w - 12.0 - dw, tip_y + 36.5, FontFace::GeistSemi, 11.0, pal.text_primary);
            if !sel_pt.top_app.is_empty() {
                c.draw_text_ellipsized(&mut self.fonts, &format!("Terlama: {}", sel_pt.top_app), tip_x + 12.0, tip_y + 53.0, FontFace::InterReg, 9.8, tip_w - 24.0, pal.text_secondary);
            }
        } else {
            c.draw_text_centered(
                &mut self.fonts,
                "Pelacak layar aktif — data otomatis terkumpul setiap 30 detik.",
                plot_x + plot_w * 0.5,
                plot_y + plot_h * 0.5,
                FontFace::InterMed,
                12.0,
                pal.text_muted,
            );
        }

        // Row 3: 2-Column Bottom Row ("Aktivitas Hari Ini" + "Distribusi Layar")
        let r3_y = r2_y + r2_h + 14.0;
        let r3_h = 256.0;
        let left_w = ((w - gap) * 0.54).round();
        let right_w = w - gap - left_w;

        // Left: Aktivitas Hari Ini (underlined tabs: Habit | Jadwal | Alarm)
        self.card(c, pal, x, r3_y, left_w, r3_h);
        c.draw_text(&mut self.fonts, "Aktivitas Hari Ini", x + 20.0, r3_y + 28.0, FontFace::InterSemi, 12.5, pal.text_primary);

        let tabs_y = r3_y + 56.0;
        let tab_w = (left_w - 40.0) / 3.0;
        c.draw_line(x + 20.0, tabs_y + 10.0, x + 20.0 + left_w - 40.0, tabs_y + 10.0, 1.0, pal.border);
        for (idx, lbl) in ["Habit", "Jadwal", "Alarm"].iter().enumerate() {
            let tx = x + 20.0 + idx as f32 * tab_w;
            let active = vm.dash_activity_tab == idx;
            c.draw_text_centered(
                &mut self.fonts,
                lbl,
                tx + tab_w * 0.5,
                tabs_y,
                if active { FontFace::InterSemi } else { FontFace::InterMed },
                11.5,
                if active { pal.text_primary } else { pal.text_muted },
            );
            hits.push(ConsoleHit {
                x: tx,
                y: tabs_y - 18.0,
                w: tab_w,
                h: 32.0,
                action: ConsoleAction::SelectDashActivityTab(idx),
            });
        }
        // Smooth sliding underline indicator
        let ind_x = x + 20.0 + vm.dash_tab_spring.value.clamp(0.0, 2.0) * tab_w;
        c.draw_line(ind_x, tabs_y + 10.0, ind_x + tab_w, tabs_y + 10.0, 2.0, pal.text_primary);

        // Segmented thin progress bar right under tabs
        let seg_y = tabs_y + 18.0;
        let seg_fill = (left_w - 40.0) * vm.dash_seg_spring.value.clamp(0.08, 1.0);
        c.fill_rrect(x + 20.0, seg_y, left_w - 40.0, 4.0, 2.0, pal.surface_elevated);
        c.fill_rrect(x + 20.0, seg_y, seg_fill, 4.0, 2.0, pal.text_secondary);

        let mut ry = seg_y + 14.0;
        match vm.dash_activity_tab {
            0 => {
                for h in snap.habits.iter().take(3) {
                    let s_rep = snap.habit_streaks.get(&h.id);
                    let done = s_rep.is_some_and(|s| s.today_status == "done");
                    let streak = s_rep.map(|s| s.current_streak).unwrap_or(0);
                    c.fill_rrect(x + 18.0, ry, left_w - 36.0, 40.0, 9.0, pal.surface_subtle);
                    c.stroke_rrect(x + 18.0, ry, left_w - 36.0, 40.0, 9.0, 1.0, pal.border);
                    c.draw_text_ellipsized(&mut self.fonts, &h.title, x + 30.0, ry + 24.0, FontFace::InterSemi, 11.8, left_w - 190.0, pal.text_primary);
                    c.draw_text(&mut self.fonts, &format!("{streak}h"), x + left_w - 126.0, ry + 24.0, FontFace::GeistSemi, 10.5, pal.text_muted);
                    if done {
                        c.draw_text(&mut self.fonts, "Selesai", x + left_w - 78.0, ry + 24.0, FontFace::InterSemi, 10.5, pal.accent);
                    } else {
                        self.btn(c, vm, pal, x + left_w - 86.0, ry + 8.0, 58.0, 24.0, "Tandai", true, ConsoleAction::LogHabit(h.id.clone(), "done"), hits);
                    }
                    ry += 48.0;
                }
                if snap.habits.is_empty() {
                    c.draw_text(&mut self.fonts, "Belum ada habit hari ini.", x + 22.0, ry + 22.0, FontFace::InterReg, 11.5, pal.text_muted);
                }
            }
            1 => {
                for sc in today_scheds.iter().take(3) {
                    c.fill_rrect(x + 18.0, ry, left_w - 36.0, 40.0, 9.0, pal.surface_subtle);
                    c.stroke_rrect(x + 18.0, ry, left_w - 36.0, 40.0, 9.0, 1.0, pal.border);
                    c.draw_text(&mut self.fonts, &sc.start_time, x + 30.0, ry + 24.0, FontFace::GeistSemi, 11.0, pal.text_primary);
                    c.draw_text_ellipsized(&mut self.fonts, &sc.title, x + 78.0, ry + 24.0, FontFace::InterSemi, 11.8, left_w - 180.0, pal.text_primary);
                    c.draw_text_ellipsized(&mut self.fonts, &sc.location, x + left_w - 94.0, ry + 24.0, FontFace::InterReg, 10.2, 68.0, pal.text_muted);
                    ry += 48.0;
                }
                if today_scheds.is_empty() {
                    c.draw_text(&mut self.fonts, "Tidak ada jadwal hari ini.", x + 22.0, ry + 22.0, FontFace::InterReg, 11.5, pal.text_muted);
                }
            }
            _ => {
                for al in active_alarms.iter().take(3) {
                    c.fill_rrect(x + 18.0, ry, left_w - 36.0, 40.0, 9.0, pal.surface_subtle);
                    c.stroke_rrect(x + 18.0, ry, left_w - 36.0, 40.0, 9.0, 1.0, pal.border);
                    c.draw_icon(IconKind::Alarm, x + 34.0, ry + 20.0, 13.0, pal.warning);
                    c.draw_text(&mut self.fonts, &al.time_hhmm, x + 48.0, ry + 24.0, FontFace::GeistSemi, 11.5, pal.text_primary);
                    c.draw_text_ellipsized(&mut self.fonts, &al.title, x + 98.0, ry + 24.0, FontFace::InterSemi, 11.8, left_w - 140.0, pal.text_secondary);
                    ry += 48.0;
                }
                if active_alarms.is_empty() {
                    c.draw_text(&mut self.fonts, "Tidak ada alarm aktif.", x + 22.0, ry + 22.0, FontFace::InterReg, 11.5, pal.text_muted);
                }
            }
        }

        // Right: Distribusi Layar (today total + monochrome bar chart of top apps)
        let rx = x + left_w + gap;
        self.card(c, pal, rx, r3_y, right_w, r3_h);
        c.draw_text(&mut self.fonts, "Distribusi Layar", rx + 20.0, r3_y + 28.0, FontFace::InterSemi, 12.5, pal.text_primary);
        c.draw_icon(IconKind::MoreDots, rx + right_w - 24.0, r3_y + 24.0, 14.0, pal.text_muted);

        let today_lbl = format_duration_id(today_sec);
        let vs_avg = st.map(|s| s.today_vs_avg_pct).unwrap_or(0.0);
        c.draw_text(&mut self.fonts, &today_lbl, rx + 20.0, r3_y + 62.0, FontFace::GeistSemi, 21.0, pal.text_primary);
        let tlw = self.fonts.measure(&today_lbl, FontFace::GeistSemi, 21.0);
        let vs_col = if vs_avg <= 10.0 { pal.accent } else { pal.danger };
        c.draw_text(&mut self.fonts, &format!("{vs_avg:+.0}%"), rx + 28.0 + tlw, r3_y + 61.0, FontFace::InterSemi, 10.8, vs_col);
        let vsw = self.fonts.measure(&format!("{vs_avg:+.0}%"), FontFace::InterSemi, 10.8);
        c.draw_text(&mut self.fonts, "vs rata-rata", rx + 34.0 + tlw + vsw, r3_y + 61.0, FontFace::InterReg, 10.2, pal.text_muted);

        let empty_apps: Vec<AppUsageItem> = Vec::new();
        let top_apps = st
            .map(|s| if !s.top_apps_today.is_empty() { &s.top_apps_today } else { &s.top_apps_14d })
            .unwrap_or(&empty_apps);
        let bar_shades = [
            if pal.is_dark { Rgba::hex(0xFAFAFA, 235) } else { Rgba::hex(0x18181B, 235) },
            if pal.is_dark { Rgba::hex(0xA1A1AA, 225) } else { Rgba::hex(0x52525B, 225) },
            if pal.is_dark { Rgba::hex(0x71717A, 220) } else { Rgba::hex(0x71717A, 220) },
            if pal.is_dark { Rgba::hex(0x52525B, 215) } else { Rgba::hex(0xA1A1AA, 215) },
            if pal.is_dark { Rgba::hex(0x3F3F46, 210) } else { Rgba::hex(0xD4D4D8, 210) },
        ];

        // Monochrome square legend row
        let mut leg_x = rx + 20.0;
        let leg_y = r3_y + 84.0;
        for (i, app) in top_apps.iter().take(4).enumerate() {
            c.fill_rrect(leg_x, leg_y - 6.0, 6.5, 6.5, 1.8, bar_shades[i]);
            let name = self.fonts.ellipsis(&app.app_name, FontFace::InterReg, 9.8, 72.0);
            c.draw_text(&mut self.fonts, &name, leg_x + 10.0, leg_y, FontFace::InterReg, 9.8, pal.text_secondary);
            leg_x += self.fonts.measure(&name, FontFace::InterReg, 9.8) + 22.0;
            if leg_x > rx + right_w - 60.0 {
                break;
            }
        }

        // Sleek vertical rounded bar chart
        let chart_x = rx + 22.0;
        let chart_w = right_w - 44.0;
        let chart_top = r3_y + 108.0;
        let chart_bot = r3_y + r3_h - 32.0;
        let chart_h = (chart_bot - chart_top).max(40.0);
        c.draw_line(chart_x, chart_bot, chart_x + chart_w, chart_bot, 1.0, pal.border);

        if top_apps.is_empty() {
            c.draw_text_centered(&mut self.fonts, "Belum ada data aplikasi hari ini", chart_x + chart_w * 0.5, chart_top + chart_h * 0.5, FontFace::InterReg, 11.0, pal.text_muted);
        } else {
            let max_app = top_apps.iter().map(|a| a.active_seconds).max().unwrap_or(1).max(1) as f32;
            let count = top_apps.len().min(5);
            let slot_w = chart_w / count as f32;
            let bw = (slot_w * 0.44).clamp(16.0, 34.0);
            for (i, app) in top_apps.iter().take(count).enumerate() {
                let cx = chart_x + slot_w * (i as f32 + 0.5);
                let bh = ((app.active_seconds as f32 / max_app) * (chart_h - 18.0)).max(6.0);
                c.fill_rrect(cx - bw * 0.5, chart_bot - bh, bw, bh, 5.0, bar_shades[i % bar_shades.len()]);
                c.draw_text_centered(
                    &mut self.fonts,
                    &format_duration_id(app.active_seconds),
                    cx,
                    chart_bot - bh - 5.0,
                    FontFace::GeistSemi,
                    9.2,
                    pal.text_secondary,
                );
                let lbl = self.fonts.ellipsis(&app.app_name, FontFace::InterReg, 9.6, slot_w - 6.0);
                c.draw_text_centered(&mut self.fonts, &lbl, cx, chart_bot + 16.0, FontFace::InterReg, 9.6, pal.text_muted);
            }
        }
    }

    fn draw_finance(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &ConsoleVm,
        pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        hits: &mut Vec<ConsoleHit>,
    ) {
        let Some(ref snap) = vm.snapshot else {
            return;
        };
        // Timeline bar + actions
        let mut tx = x;
        for (id, lbl) in [("daily", "Harian"), ("weekly", "Mingguan"), ("monthly", "Bulanan"), ("yearly", "Tahunan")] {
            let act = vm.timeline == id;
            let bw = 78.0;
            self.btn(c, vm, pal, tx, y, bw, 30.0, lbl, act, ConsoleAction::SetTimeline(id), hits);
            tx += bw + 6.0;
        }
        self.btn(c, vm, pal, tx + 10.0, y, 30.0, 30.0, "<", false, ConsoleAction::PeriodShift(-1), hits);
        self.btn(c, vm, pal, tx + 44.0, y, 52.0, 30.0, "Kini", false, ConsoleAction::PeriodReset, hits);
        self.btn(c, vm, pal, tx + 100.0, y, 30.0, 30.0, ">", false, ConsoleAction::PeriodShift(1), hits);

        self.btn(c, vm, pal, x + w - 92.0, y, 92.0, 30.0, "Ekspor CSV", false, ConsoleAction::ExportCsv, hits);
        self.btn(c, vm, pal, x + w - 200.0, y, 102.0, 30.0, "+ Transaksi", true, ConsoleAction::OpenForm(FormKind::AddTransaction), hits);

        // Charts Row: Bar Chart (64%) + Donut Chart (36%)
        let cy = y + 44.0;
        let gap = 14.0;
        let bar_w = (w - gap) * 0.64;
        let donut_w = (w - gap) * 0.36;
        let chart_h = 228.0;

        self.card(c, pal, x, cy, bar_w, chart_h);
        let ptitle = vm.finance_series.as_ref().map(|s| s.period_title.as_str()).unwrap_or("Arus Kas");
        c.draw_text(&mut self.fonts, ptitle, x + 16.0, cy + 26.0, FontFace::InterBold, 13.0, pal.text_primary);
        c.fill_circle(x + bar_w - 138.0, cy + 21.0, 4.5, pal.accent);
        c.draw_text(&mut self.fonts, "Masuk", x + bar_w - 128.0, cy + 25.0, FontFace::InterMed, 10.0, pal.text_muted);
        c.fill_circle(x + bar_w - 76.0, cy + 21.0, 4.5, pal.danger);
        c.draw_text(&mut self.fonts, "Keluar", x + bar_w - 66.0, cy + 25.0, FontFace::InterMed, 10.0, pal.text_muted);

        if let Some(ref series) = vm.finance_series {
            self.draw_grouped_bar_chart(c, pal, &series.buckets, x + 18.0, cy + 44.0, bar_w - 36.0, chart_h - 68.0);
        }

        let dx = x + bar_w + gap;
        self.card(c, pal, dx, cy, donut_w, chart_h);
        c.draw_text(&mut self.fonts, "Distribusi Pengeluaran", dx + 16.0, cy + 26.0, FontFace::InterBold, 13.0, pal.text_primary);
        let mut cats: Vec<_> = snap.cash_flow.expense_by_category.iter().map(|(k, v)| (k.clone(), *v)).collect();
        cats.sort_by(|a, b| b.1.cmp(&a.1));
        self.draw_donut_chart(c, pal, &cats, dx + 14.0, cy + 48.0, donut_w - 28.0, chart_h - 60.0);

        // Wallets & Budgets Row
        let r2_y = cy + chart_h + gap;
        let half = (w - gap) * 0.5;
        self.card(c, pal, x, r2_y, half, 178.0);
        c.draw_text(&mut self.fonts, "Dompet", x + 16.0, r2_y + 26.0, FontFace::InterBold, 13.0, pal.text_primary);
        self.btn(c, vm, pal, x + half - 96.0, r2_y + 10.0, 82.0, 24.0, "+ Dompet", false, ConsoleAction::OpenForm(FormKind::AddWallet), hits);
        let mut wy = r2_y + 42.0;
        for wallet in snap.wallets.iter().take(4) {
            let bal = snap.wallet_balances.get(&wallet.id).copied().unwrap_or(0);
            c.fill_rrect(x + 14.0, wy, half - 28.0, 28.0, 7.0, pal.surface_subtle);
            c.draw_text_ellipsized(&mut self.fonts, &wallet.name, x + 22.0, wy + 18.0, FontFace::InterSemi, 11.0, half - 170.0, pal.text_primary);
            c.draw_text(&mut self.fonts, &format_compact_rupiah(bal), x + half - 122.0, wy + 18.0, FontFace::GeistSemi, 11.0, pal.accent);
            self.btn(c, vm, pal, x + half - 46.0, wy + 4.0, 26.0, 20.0, "X", false, ConsoleAction::DeleteWallet(wallet.id.clone()), hits);
            wy += 32.0;
        }

        let bx = x + half + gap;
        self.card(c, pal, bx, r2_y, half, 178.0);
        c.draw_text(&mut self.fonts, "Anggaran", bx + 16.0, r2_y + 26.0, FontFace::InterBold, 13.0, pal.text_primary);
        self.btn(c, vm, pal, bx + half - 96.0, r2_y + 10.0, 82.0, 24.0, "+ Budget", false, ConsoleAction::OpenForm(FormKind::AddBudget), hits);
        let mut by = r2_y + 42.0;
        for bp in snap.budget_progresses.iter().take(3) {
            let col = match bp.health.as_str() {
                "exceeded" => pal.danger,
                "warning" => pal.warning,
                _ => pal.accent,
            };
            c.fill_rrect(bx + 14.0, by, half - 28.0, 36.0, 7.0, pal.surface_subtle);
            c.draw_text_ellipsized(&mut self.fonts, &format!("{} ({:.0}%)", bp.category, bp.ratio * 100.0), bx + 22.0, by + 16.0, FontFace::InterSemi, 11.0, half - 120.0, pal.text_primary);
            c.fill_rrect(bx + 22.0, by + 23.0, half - 82.0, 5.0, 2.5, pal.border);
            c.fill_rrect(bx + 22.0, by + 23.0, (half - 82.0) * (bp.ratio as f32).clamp(0.02, 1.0), 5.0, 2.5, col);
            self.btn(c, vm, pal, bx + half - 46.0, by + 8.0, 26.0, 20.0, "X", false, ConsoleAction::DeleteBudget(bp.budget_id.clone()), hits);
            by += 41.0;
        }

        // Recent Transactions
        let r3_y = r2_y + 192.0;
        self.card(c, pal, x, r3_y, w, 190.0);
        c.draw_text(&mut self.fonts, "Transaksi Terbaru", x + 16.0, r3_y + 26.0, FontFace::InterBold, 13.0, pal.text_primary);
        let mut ty = r3_y + 42.0;
        if snap.transactions.is_empty() {
            c.draw_text_centered(&mut self.fonts, "Belum ada transaksi tercatat — klik '+ Transaksi' untuk mulai.", x + w * 0.5, ty + 54.0, FontFace::InterMed, 12.0, pal.text_muted);
        }
        for t in snap.transactions.iter().take(4) {
            let col = if t.tx_type == "income" { pal.accent } else if t.tx_type == "expense" { pal.danger } else { pal.primary };
            c.fill_rrect(x + 14.0, ty, w - 28.0, 30.0, 7.0, pal.surface_subtle);
            c.draw_text(&mut self.fonts, &t.tx_date, x + 22.0, ty + 19.0, FontFace::GeistSemi, 10.5, pal.text_muted);
            c.draw_text_ellipsized(&mut self.fonts, &format!("{} · {}", t.category, t.note), x + 114.0, ty + 19.0, FontFace::InterMed, 11.0, w - 310.0, pal.text_primary);
            c.draw_text(&mut self.fonts, &format_rupiah(t.amount), x + w - 168.0, ty + 19.0, FontFace::GeistSemi, 11.0, col);
            self.btn(c, vm, pal, x + w - 48.0, ty + 5.0, 26.0, 20.0, "X", false, ConsoleAction::DeleteTx(t.id.clone()), hits);
            ty += 34.0;
        }
    }

    fn draw_grouped_bar_chart(
        &mut self,
        c: &mut Canvas<'_>,
        pal: &ThemePalette,
        buckets: &[FinanceChartBucket],
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    ) {
        if buckets.is_empty() {
            c.draw_text_centered(&mut self.fonts, "Belum ada data transaksi", x + w * 0.5, y + h * 0.5, FontFace::InterReg, 12.0, pal.text_muted);
            return;
        }
        let max_val = buckets
            .iter()
            .map(|b| b.income.max(b.expense))
            .max()
            .unwrap_or(1)
            .max(1);
        let max_f = max_val as f32;
        let left_pad = 54.0;
        let px = x + left_pad;
        let pw = (w - left_pad).max(40.0);
        let plot_h = (h - 22.0).max(24.0);
        let base_y = y + plot_h;
        for g in 0..=3 {
            let ratio = g as f32 / 3.0;
            let gy = base_y - plot_h * ratio;
            c.draw_line(px, gy, px + pw, gy, 1.0, pal.border.with_alpha(120));
            let tick_val = ((max_val as f64) * (ratio as f64)).round() as i64;
            let tick_lbl = format_compact_rupiah(tick_val).replace("Rp ", "");
            c.draw_text(&mut self.fonts, &tick_lbl, x, gy + 3.5, FontFace::GeistSemi, 9.0, pal.text_muted);
        }
        let slot_w = pw / buckets.len() as f32;
        let bar_w = (slot_w * 0.30).clamp(4.0, 18.0);
        for (i, b) in buckets.iter().enumerate() {
            let cx = px + slot_w * (i as f32 + 0.5);
            let ih = (b.income as f32 / max_f) * (plot_h - 6.0);
            let eh = (b.expense as f32 / max_f) * (plot_h - 6.0);
            if ih > 0.5 {
                c.fill_rrect(cx - bar_w - 1.5, base_y - ih, bar_w, ih, 3.0, pal.accent);
            }
            if eh > 0.5 {
                c.fill_rrect(cx + 1.5, base_y - eh, bar_w, eh, 3.0, pal.danger);
            }
            c.draw_text_centered(&mut self.fonts, &b.label, cx, base_y + 15.0, FontFace::InterMed, 9.5, pal.text_muted);
        }
    }

    fn draw_donut_chart(
        &mut self,
        c: &mut Canvas<'_>,
        pal: &ThemePalette,
        cats: &[(String, i64)],
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    ) {
        let total: i64 = cats.iter().map(|(_, v)| *v).sum();
        if total <= 0 {
            c.draw_text_centered(&mut self.fonts, "Belum ada pengeluaran", x + w * 0.5, y + h * 0.5, FontFace::InterReg, 11.5, pal.text_muted);
            return;
        }
        let colors = [
            Rgba::hex(0x3B82F6, 255),
            Rgba::hex(0x10B981, 255),
            Rgba::hex(0xF59E0B, 255),
            Rgba::hex(0xEF4444, 255),
            Rgba::hex(0x8B5CF6, 255),
        ];
        let r = (h * 0.34).min(w * 0.24).max(24.0);
        let cx = x + r + 18.0;
        let cy = y + h * 0.48;
        let mut ang = -std::f32::consts::FRAC_PI_2;
        for (i, (_, v)) in cats.iter().take(5).enumerate() {
            let sweep = (*v as f32 / total as f32) * std::f32::consts::TAU;
            c.fill_arc_ring(cx, cy, r, 15.0, ang, ang + sweep - 0.02, colors[i % colors.len()]);
            ang += sweep;
        }
        c.draw_text_centered(&mut self.fonts, &format_compact_rupiah(total), cx, cy + 4.0, FontFace::GeistSemi, 10.5, pal.text_primary);

        let lx = cx + r + 24.0;
        let mut ly = y + 18.0;
        for (i, (name, v)) in cats.iter().take(5).enumerate() {
            let pct = (*v as f64 / total as f64) * 100.0;
            c.fill_circle(lx + 4.0, ly - 3.5, 4.0, colors[i % colors.len()]);
            c.draw_text_ellipsized(&mut self.fonts, &format!("{name} {pct:.0}%"), lx + 14.0, ly, FontFace::InterMed, 10.5, (x + w - lx - 16.0).max(40.0), pal.text_secondary);
            ly += 24.0;
        }
    }

    fn draw_habits(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &ConsoleVm,
        pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        hits: &mut Vec<ConsoleHit>,
    ) {
        let Some(ref snap) = vm.snapshot else { return; };
        c.draw_text(&mut self.fonts, &format!("{} habit aktif", snap.habits.len()), x, y + 18.0, FontFace::InterMed, 12.0, pal.text_muted);
        self.btn(c, vm, pal, x + w - 120.0, y - 4.0, 120.0, 30.0, "+ Tambah Habit", true, ConsoleAction::OpenForm(FormKind::AddHabit), hits);
        let mut hy = y + 38.0;
        for h in &snap.habits {
            let st = snap.habit_streaks.get(&h.id);
            let cur = st.map(|s| s.current_streak).unwrap_or(0);
            let best = st.map(|s| s.best_streak).unwrap_or(0);
            let rate = st.map(|s| (s.completion_rate_30d * 100.0).round() as i32).unwrap_or(0);
            let freeze_rem = st.map(|s| s.freezes_remaining).unwrap_or(0);
            let today_st = st.map(|s| s.today_status.as_str()).unwrap_or("pending");

            self.card(c, pal, x, hy, w, 74.0);
            c.draw_text_ellipsized(&mut self.fonts, &h.title, x + 16.0, hy + 26.0, FontFace::InterBold, 13.0, w - 340.0, pal.text_primary);
            c.draw_text(
                &mut self.fonts,
                &format!("{} · Streak {cur}h (Best {best}h) · {rate}% · Freeze {freeze_rem}", h.schedule_type),
                x + 16.0,
                hy + 46.0,
                FontFace::InterMed,
                10.5,
                pal.text_muted,
            );
            // 14-day mini heatmap
            for d in 0..14 {
                let col = if d >= 14 - (cur.min(14) as usize) { pal.accent } else { pal.surface_subtle };
                c.fill_rrect(x + 16.0 + d as f32 * 13.0, hy + 54.0, 10.0, 10.0, 2.5, col);
            }
            self.btn(c, vm, pal, x + w - 252.0, hy + 22.0, 62.0, 28.0, "Done", today_st == "done", ConsoleAction::LogHabit(h.id.clone(), "done"), hits);
            self.btn(c, vm, pal, x + w - 184.0, hy + 22.0, 62.0, 28.0, "Freeze", today_st == "frozen", ConsoleAction::LogHabit(h.id.clone(), "frozen"), hits);
            self.btn(c, vm, pal, x + w - 116.0, hy + 22.0, 58.0, 28.0, "Skip", today_st == "skipped", ConsoleAction::LogHabit(h.id.clone(), "skipped"), hits);
            self.btn(c, vm, pal, x + w - 50.0, hy + 22.0, 34.0, 28.0, "X", false, ConsoleAction::DeleteHabit(h.id.clone()), hits);
            hy += 86.0;
        }
    }

    fn draw_alarms(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &ConsoleVm,
        pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        hits: &mut Vec<ConsoleHit>,
    ) {
        let Some(ref snap) = vm.snapshot else { return; };
        let gap = 14.0;
        let half = (w - gap) * 0.5;

        // Quiet hours card
        self.card(c, pal, x, y, w, 86.0);
        c.draw_text(&mut self.fonts, "Jam Hening (Quiet Hours)", x + 16.0, y + 26.0, FontFace::InterBold, 13.0, pal.text_primary);
        c.draw_text(
            &mut self.fonts,
            &format!("{} - {} · Membisukan alarm otomatis", snap.quiet_hours.start_hhmm, snap.quiet_hours.end_hhmm),
            x + 16.0,
            y + 46.0,
            FontFace::InterMed,
            11.0,
            pal.text_muted,
        );
        self.btn(c, vm, pal, x + w - 108.0, y + 14.0, 92.0, 26.0, if snap.quiet_hours.enabled { "Aktif" } else { "Nonaktif" }, snap.quiet_hours.enabled, ConsoleAction::ToggleQuietHours, hits);
        for d in 1..=7 {
            let active = snap.quiet_hours.weekdays.contains(&d);
            self.btn(c, vm, pal, x + 16.0 + (d - 1) as f32 * 48.0, y + 54.0, 42.0, 22.0, weekday_short_id(d as i64), active, ConsoleAction::ToggleQuietDay(d), hits);
        }

        // Alarms column
        let r2_y = y + 100.0;
        self.card(c, pal, x, r2_y, half, 420.0);
        c.draw_text(&mut self.fonts, "Alarm", x + 16.0, r2_y + 26.0, FontFace::InterBold, 13.0, pal.text_primary);
        self.btn(c, vm, pal, x + half - 102.0, r2_y + 10.0, 88.0, 26.0, "+ Alarm", true, ConsoleAction::OpenForm(FormKind::AddAlarm), hits);
        let mut ay = r2_y + 46.0;
        for a in snap.alarms.iter().take(7) {
            c.fill_rrect(x + 14.0, ay, half - 28.0, 46.0, 9.0, pal.surface_subtle);
            c.draw_text(&mut self.fonts, &a.time_hhmm, x + 22.0, ay + 24.0, FontFace::GeistSemi, 15.0, if a.enabled { pal.warning } else { pal.text_muted });
            c.draw_text_ellipsized(&mut self.fonts, &a.title, x + 78.0, ay + 20.0, FontFace::InterSemi, 11.5, half - 240.0, pal.text_primary);
            c.draw_text(&mut self.fonts, &a.repeat_rule, x + 78.0, ay + 36.0, FontFace::InterReg, 9.5, pal.text_muted);
            self.btn(c, vm, pal, x + half - 150.0, ay + 11.0, 42.0, 24.0, if a.enabled { "ON" } else { "OFF" }, a.enabled, ConsoleAction::ToggleAlarm(a.id.clone(), !a.enabled), hits);
            self.btn(c, vm, pal, x + half - 102.0, ay + 11.0, 42.0, 24.0, "Uji", false, ConsoleAction::TestAlarm(a.id.clone()), hits);
            self.btn(c, vm, pal, x + half - 54.0, ay + 11.0, 28.0, 24.0, "X", false, ConsoleAction::DeleteAlarm(a.id.clone()), hits);
            ay += 52.0;
        }

        // Schedule column
        let sx = x + half + gap;
        self.card(c, pal, sx, r2_y, half, 420.0);
        c.draw_text(&mut self.fonts, "Jadwal Mingguan", sx + 16.0, r2_y + 26.0, FontFace::InterBold, 13.0, pal.text_primary);
        self.btn(c, vm, pal, sx + half - 206.0, r2_y + 10.0, 108.0, 26.0, "Impor Excel", false, ConsoleAction::ImportScheduleFile, hits);
        self.btn(c, vm, pal, sx + half - 92.0, r2_y + 10.0, 78.0, 26.0, "+ Jadwal", true, ConsoleAction::OpenForm(FormKind::AddSchedule), hits);
        let mut sy = r2_y + 46.0;
        for s in snap.schedule_items.iter().take(7) {
            c.fill_rrect(sx + 14.0, sy, half - 28.0, 46.0, 9.0, pal.surface_subtle);
            c.draw_text(&mut self.fonts, &format!("{} {}", weekday_short_id(s.day_of_week), s.start_time), sx + 22.0, sy + 20.0, FontFace::GeistSemi, 10.5, pal.primary);
            c.draw_text_ellipsized(&mut self.fonts, &s.title, sx + 102.0, sy + 20.0, FontFace::InterSemi, 11.5, half - 170.0, pal.text_primary);
            c.draw_text_ellipsized(&mut self.fonts, &format!("{} · {}", s.end_time, s.location), sx + 102.0, sy + 36.0, FontFace::InterReg, 9.5, half - 170.0, pal.text_muted);
            self.btn(c, vm, pal, sx + half - 54.0, sy + 11.0, 28.0, 24.0, "X", false, ConsoleAction::DeleteSchedule(s.id.clone()), hits);
            sy += 52.0;
        }
    }

    fn draw_notifications(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &ConsoleVm,
        pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        hits: &mut Vec<ConsoleHit>,
    ) {
        let Some(ref snap) = vm.snapshot else { return; };
        let acc = &snap.notification_access;
        self.card(c, pal, x, y, w, 74.0);
        let st_col = if acc.access_status == "allowed" { pal.accent } else { pal.warning };
        c.fill_circle(x + 22.0, y + 26.0, 5.0, st_col);
        c.draw_text(&mut self.fonts, &format!("Status WinRT: {} · Sparse Identity: {}", acc.access_status, if acc.has_package_identity { "Aktif" } else { "Belum" }), x + 36.0, y + 30.0, FontFace::InterBold, 12.0, pal.text_primary);
        c.draw_text_ellipsized(&mut self.fonts, &acc.detail, x + 36.0, y + 50.0, FontFace::InterReg, 10.5, w - 420.0, pal.text_muted);

        self.btn(c, vm, pal, x + w - 376.0, y + 22.0, 96.0, 28.0, "Aktifkan Sparse", !acc.has_package_identity, ConsoleAction::RegisterSparse, hits);
        self.btn(c, vm, pal, x + w - 274.0, y + 22.0, 84.0, 28.0, "Minta Izin", false, ConsoleAction::RequestNotifAccess, hits);
        self.btn(c, vm, pal, x + w - 184.0, y + 22.0, 74.0, 28.0, "Pindai", false, ConsoleAction::ScanNotifApps, hits);
        self.btn(c, vm, pal, x + w - 104.0, y + 22.0, 90.0, 28.0, "Setelan Win", false, ConsoleAction::OpenWinNotifSettings, hits);

        // Filter row + search
        let fy = y + 88.0;
        let mut fx = x;
        for (f, lbl) in [
            (NotifFilter::All, "Semua"),
            (NotifFilter::NotchOn, "Notch ON"),
            (NotifFilter::NotchOff, "Notch OFF"),
            (NotifFilter::Exclusive, "Eksklusif"),
        ] {
            self.btn(c, vm, pal, fx, fy, 88.0, 28.0, lbl, vm.notif_filter == f, ConsoleAction::SetNotifFilter(f), hits);
            fx += 94.0;
        }
        let sw = (w - (fx - x) - 10.0).max(120.0);
        let sx = x + w - sw;
        c.fill_rrect(sx, fy, sw, 28.0, 7.0, pal.surface_subtle);
        c.stroke_rrect(sx, fy, sw, 28.0, 7.0, 1.0, if vm.focused_field == Some(FieldId::Search) { pal.primary } else { pal.border });
        let q = if vm.notif_search.is_empty() { "Cari aplikasi..." } else { &vm.notif_search };
        c.draw_text_ellipsized(&mut self.fonts, q, sx + 10.0, fy + 18.0, FontFace::InterReg, 11.0, sw - 20.0, if vm.notif_search.is_empty() { pal.text_muted } else { pal.text_primary });
        hits.push(ConsoleHit { x: sx, y: fy, w: sw, h: 28.0, action: ConsoleAction::FocusField(FieldId::Search) });

        let q_low = vm.notif_search.trim().to_ascii_lowercase();
        let filtered: Vec<_> = snap
            .notification_rules
            .iter()
            .filter(|r| match vm.notif_filter {
                NotifFilter::All => true,
                NotifFilter::NotchOn => r.show_in_notch,
                NotifFilter::NotchOff => !r.show_in_notch,
                NotifFilter::Exclusive => r.show_in_notch && !r.allow_windows_banner,
            })
            .filter(|r| q_low.is_empty() || r.display_name.to_ascii_lowercase().contains(&q_low) || r.app_id.to_ascii_lowercase().contains(&q_low))
            .collect();

        let mut ry = fy + 42.0;
        for r in filtered.iter().take(9) {
            self.card(c, pal, x, ry, w, 46.0);
            c.draw_text_ellipsized(&mut self.fonts, &r.display_name, x + 16.0, ry + 21.0, FontFace::InterSemi, 12.0, w - 420.0, pal.text_primary);
            c.draw_text_ellipsized(&mut self.fonts, &r.app_id, x + 16.0, ry + 36.0, FontFace::InterReg, 9.5, w - 420.0, pal.text_muted);

            self.btn(c, vm, pal, x + w - 384.0, ry + 11.0, 74.0, 24.0, "Notch", r.show_in_notch, ConsoleAction::ToggleNotifRule(r.app_id.clone(), "notch"), hits);
            self.btn(c, vm, pal, x + w - 304.0, ry + 11.0, 82.0, 24.0, "Banner Win", r.allow_windows_banner, ConsoleAction::ToggleNotifRule(r.app_id.clone(), "banner"), hits);
            self.btn(c, vm, pal, x + w - 216.0, ry + 11.0, 76.0, 24.0, "Auto-Peek", r.auto_peek, ConsoleAction::ToggleNotifRule(r.app_id.clone(), "peek"), hits);
            self.btn(c, vm, pal, x + w - 134.0, ry + 11.0, 68.0, 24.0, "Hapus AC", r.clear_from_action_center, ConsoleAction::ToggleNotifRule(r.app_id.clone(), "clear"), hits);
            self.btn(c, vm, pal, x + w - 60.0, ry + 11.0, 46.0, 24.0, "Uji", false, ConsoleAction::SimulateNotif(r.app_id.clone()), hits);
            ry += 52.0;
        }
    }

    fn draw_ai_tokens(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &ConsoleVm,
        pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        hits: &mut Vec<ConsoleHit>,
    ) {
        let Some(ref snap) = vm.snapshot else { return; };
        let total_bal: f64 = snap.ai_accounts.iter().filter_map(|a| a.latest.as_ref().and_then(|l| l.balance_usd)).sum();
        let total_spent: f64 = snap.ai_accounts.iter().filter_map(|a| a.latest.as_ref().and_then(|l| l.spent_usd)).sum();

        c.draw_text(&mut self.fonts, &format!("{} akun · Saldo ${total_bal:.2} · Spend ${total_spent:.2}", snap.ai_accounts.len()), x, y + 18.0, FontFace::InterSemi, 12.5, pal.text_primary);
        self.btn(c, vm, pal, x + w - 236.0, y - 4.0, 114.0, 30.0, "Refresh Semua", false, ConsoleAction::RefreshAllAi, hits);
        self.btn(c, vm, pal, x + w - 114.0, y - 4.0, 114.0, 30.0, "+ Tambah Akun", true, ConsoleAction::OpenForm(FormKind::AddAiAccount), hits);

        // Area chart of selected account history
        let ch_y = y + 36.0;
        self.card(c, pal, x, ch_y, w, 172.0);
        c.draw_text(&mut self.fonts, "Riwayat Sisa Kuota (%)", x + 16.0, ch_y + 24.0, FontFace::InterBold, 12.5, pal.text_primary);
        let plot_x = x + 48.0;
        let plot_y = ch_y + 40.0;
        let plot_w = w - 68.0;
        let plot_h = 98.0;
        for tick in [0.0f32, 50.0, 100.0] {
            let gy = plot_y + plot_h - (tick / 100.0) * (plot_h - 8.0);
            c.draw_line(plot_x, gy, plot_x + plot_w, gy, 1.0, pal.border.with_alpha(if tick == 0.0 { 220 } else { 110 }));
            c.draw_text(&mut self.fonts, &format!("{tick:.0}%"), x + 16.0, gy + 3.5, FontFace::GeistSemi, 9.0, pal.text_muted);
        }
        if vm.ai_history.len() >= 2 {
            let pts: Vec<(f32, f32)> = vm
                .ai_history
                .iter()
                .rev()
                .enumerate()
                .map(|(i, s)| {
                    let px = plot_x + (i as f32 / (vm.ai_history.len() - 1) as f32) * plot_w;
                    let pct = s.remaining_pct.unwrap_or(0.0).clamp(0.0, 100.0) as f32;
                    let py = plot_y + plot_h - (pct / 100.0) * (plot_h - 8.0);
                    (px, py)
                })
                .collect();
            c.draw_polyline_area(&pts, plot_y + plot_h, pal.primary, pal.primary.with_alpha(48), 2.0);
            for (i, &(px, py)) in pts.iter().enumerate() {
                c.fill_circle(px, py, 3.2, pal.primary);
                c.draw_text_centered(&mut self.fonts, &format!("#{}", i + 1), px, plot_y + plot_h + 14.0, FontFace::InterMed, 9.0, pal.text_muted);
            }
        } else {
            c.draw_text_centered(&mut self.fonts, "Pilih akun AI untuk melihat tren riwayat kuota", x + w * 0.5, plot_y + plot_h * 0.5, FontFace::InterReg, 11.5, pal.text_muted);
        }

        // Provider cards grid (2 columns)
        let gap = 14.0;
        let cw = (w - gap) * 0.5;
        let start_y = ch_y + 188.0;
        for (i, item) in snap.ai_accounts.iter().enumerate() {
            let col = (i % 2) as f32;
            let row = (i / 2) as f32;
            let cx = x + col * (cw + gap);
            let cy = start_y + row * 124.0;
            let pcol = provider_color(&item.account.provider);
            let pct = item.latest.as_ref().and_then(|l| l.remaining_pct).unwrap_or(0.0);
            self.card(c, pal, cx, cy, cw, 112.0);
            c.draw_ai_provider_icon(&item.account.provider, cx + 26.0, cy + 28.0, 20.0, true);
            c.draw_text_ellipsized(&mut self.fonts, &item.account.label, cx + 48.0, cy + 25.0, FontFace::InterBold, 13.0, cw - 150.0, pal.text_primary);
            c.draw_text(&mut self.fonts, &format!("{} · {}", provider_short_label(&item.account.provider), item.account.api_key_masked), cx + 48.0, cy + 41.0, FontFace::InterReg, 10.0, pal.text_muted);

            let stat_str = if let Some(ref l) = item.latest {
                format!(
                    "Saldo {} · Spend {} · Token {}",
                    format_usd(l.balance_usd),
                    format_usd(l.spent_usd),
                    format_compact_tokens(l.tokens_remaining.or(l.tokens_used))
                )
            } else {
                "Belum ada snapshot".into()
            };
            c.draw_text_ellipsized(&mut self.fonts, &stat_str, cx + 16.0, cy + 68.0, FontFace::InterMed, 10.5, cw - 32.0, pal.text_secondary);
            c.fill_rrect(cx + 16.0, cy + 78.0, cw - 160.0, 6.0, 3.0, pal.surface_subtle);
            c.fill_rrect(cx + 16.0, cy + 78.0, (cw - 160.0) * (pct as f32 / 100.0).clamp(0.02, 1.0), 6.0, 3.0, pcol);
            self.btn(c, vm, pal, cx + cw - 134.0, cy + 72.0, 46.0, 24.0, "Tren", vm.selected_ai_id.as_deref() == Some(&item.account.id), ConsoleAction::SelectAiHistory(item.account.id.clone()), hits);
            self.btn(c, vm, pal, cx + cw - 82.0, cy + 72.0, 36.0, 24.0, "↻", false, ConsoleAction::RefreshAi(item.account.id.clone()), hits);
            self.btn(c, vm, pal, cx + cw - 40.0, cy + 72.0, 26.0, 24.0, "X", false, ConsoleAction::DeleteAi(item.account.id.clone()), hits);
        }
    }

    fn draw_sync(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &ConsoleVm,
        pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        hits: &mut Vec<ConsoleHit>,
    ) {
        let Some(ref snap) = vm.snapshot else { return; };
        let gap = 14.0;
        let half = (w - gap) * 0.5;

        // Left: Host & QR Pairing
        self.card(c, pal, x, y, half, 310.0);
        c.draw_text(&mut self.fonts, "Host & QR Pairing LAN", x + 16.0, y + 26.0, FontFace::InterBold, 13.0, pal.text_primary);
        self.btn(c, vm, pal, x + half - 102.0, y + 10.0, 88.0, 26.0, if snap.host_active { "Host ON" } else { "Host OFF" }, snap.host_active, ConsoleAction::ToggleHost, hits);
        self.btn(c, vm, pal, x + 16.0, y + 44.0, 128.0, 28.0, "Buka Sesi QR", true, ConsoleAction::OpenPairing, hits);
        self.btn(c, vm, pal, x + 152.0, y + 44.0, 114.0, 28.0, "Pair Manual", false, ConsoleAction::OpenForm(FormKind::PairManual), hits);

        if let Some(ref p) = vm.pairing {
            let qr_px = (174.0 * c.scale).round().max(32.0) as u32;
            let cache_hit = self
                .qr_cache
                .as_ref()
                .is_some_and(|(payload, sz, _)| payload == &p.qr_payload && *sz == qr_px);
            if !cache_hit {
                self.qr_cache = rasterize_qr_pixmap(&p.qr_payload, qr_px)
                    .map(|pm| (p.qr_payload.clone(), qr_px, pm));
            }
            if let Some((_, _, ref qr_pm)) = self.qr_cache {
                c.draw_rounded_premul_rgba(
                    qr_pm.data(),
                    qr_pm.width(),
                    qr_pm.height(),
                    x + 16.0,
                    y + 86.0,
                    174.0,
                    174.0,
                    10.0,
                );
            } else {
                c.draw_qr_code(&p.qr_payload, x + 16.0, y + 86.0, 174.0);
            }
            c.draw_text(&mut self.fonts, &format!("PIN: {}", p.pin), x + 206.0, y + 114.0, FontFace::GeistSemi, 18.0, pal.primary);
            c.draw_text(&mut self.fonts, &format!("Sisa: {} dtk", p.remaining_seconds), x + 206.0, y + 136.0, FontFace::InterMed, 11.0, pal.text_muted);
            c.draw_text(&mut self.fonts, &format!("Port: {}", p.port), x + 206.0, y + 156.0, FontFace::InterMed, 11.0, pal.text_muted);
            for (i, ip) in p.host_ips.iter().take(3).enumerate() {
                c.draw_text(&mut self.fonts, ip, x + 206.0, y + 180.0 + i as f32 * 18.0, FontFace::GeistSemi, 11.0, pal.text_secondary);
            }
        } else {
            c.fill_rrect(x + 16.0, y + 88.0, half - 32.0, 170.0, 10.0, pal.surface_subtle);
            c.draw_text_centered(&mut self.fonts, "Klik 'Buka Sesi QR' untuk pairing Android", x + half * 0.5, y + 178.0, FontFace::InterMed, 11.5, pal.text_muted);
        }
        if vm.pairing.is_none() {
            c.draw_text_ellipsized(&mut self.fonts, &format!("IP LAN: {}", snap.local_ips.join(", ")), x + 16.0, y + 292.0, FontFace::InterReg, 10.5, half - 32.0, pal.text_muted);
        }

        // Right: Paired Devices & Discovery
        let rx = x + half + gap;
        self.card(c, pal, rx, y, half, 310.0);
        c.draw_text(&mut self.fonts, "Perangkat Terpasang", rx + 16.0, y + 26.0, FontFace::InterBold, 13.0, pal.text_primary);
        self.btn(c, vm, pal, rx + half - 110.0, y + 10.0, 96.0, 26.0, "Cari Peer LAN", false, ConsoleAction::DiscoverPeers, hits);
        let mut dy = y + 46.0;
        if snap.paired_devices.is_empty() && vm.discovered.is_empty() {
            c.fill_rrect(rx + 14.0, dy + 42.0, half - 28.0, 120.0, 10.0, pal.surface_subtle);
            c.draw_text_centered(&mut self.fonts, "Belum ada perangkat terpasang", rx + half * 0.5, dy + 96.0, FontFace::InterSemi, 11.5, pal.text_secondary);
            c.draw_text_centered(&mut self.fonts, "Scan QR di Android atau klik 'Cari Peer LAN'", rx + half * 0.5, dy + 116.0, FontFace::InterReg, 10.2, pal.text_muted);
        }
        for d in snap.paired_devices.iter().take(4) {
            let ws_on = snap.connected_ws_peer_id.as_deref() == Some(&d.device_id);
            c.fill_rrect(rx + 14.0, dy, half - 28.0, 48.0, 9.0, pal.surface_subtle);
            c.draw_text_ellipsized(&mut self.fonts, &d.device_name, rx + 22.0, dy + 21.0, FontFace::InterSemi, 11.5, half - 200.0, pal.text_primary);
            c.draw_text_ellipsized(&mut self.fonts, &format!("{}:{}", d.last_ip.as_deref().unwrap_or("-"), d.last_port), rx + 22.0, dy + 37.0, FontFace::InterReg, 9.5, half - 200.0, pal.text_muted);
            self.btn(c, vm, pal, rx + half - 154.0, dy + 12.0, 48.0, 24.0, "Sync", true, ConsoleAction::SyncPeer(d.device_id.clone()), hits);
            self.btn(c, vm, pal, rx + half - 100.0, dy + 12.0, 42.0, 24.0, "WS", ws_on, ConsoleAction::ToggleWs(d.device_id.clone(), !ws_on), hits);
            self.btn(c, vm, pal, rx + half - 52.0, dy + 12.0, 26.0, 24.0, "X", false, ConsoleAction::RemovePeer(d.device_id.clone()), hits);
            dy += 54.0;
        }
        for p in vm.discovered.iter().take(2) {
            c.fill_rrect(rx + 14.0, dy, half - 28.0, 34.0, 8.0, pal.primary_soft);
            c.draw_text_ellipsized(&mut self.fonts, &format!("{} ({})", p.device_name, p.ip), rx + 22.0, dy + 21.0, FontFace::InterMed, 11.0, half - 120.0, pal.text_primary);
            self.btn(c, vm, pal, rx + half - 76.0, dy + 6.0, 52.0, 22.0, "Pair", true, ConsoleAction::PairDiscovered(p.ip.clone(), p.port), hits);
            dy += 40.0;
        }

        // Bottom: Encrypted Backup JSON
        let by = y + 324.0;
        self.card(c, pal, x, by, w, 86.0);
        c.draw_text(&mut self.fonts, "Backup Portabel Terenkripsi (PBKDF2 + AES-256-GCM)", x + 16.0, by + 28.0, FontFace::InterBold, 13.0, pal.text_primary);
        c.draw_text(&mut self.fonts, "Semua tabel produktivitas lokal dicadangkan ke JSON terenkripsi di Drive D:. API Key tidak disertakan.", x + 16.0, by + 50.0, FontFace::InterReg, 11.0, pal.text_muted);
        self.btn(c, vm, pal, x + w - 252.0, by + 26.0, 112.0, 32.0, "Ekspor Backup", true, ConsoleAction::OpenForm(FormKind::BackupExport), hits);
        self.btn(c, vm, pal, x + w - 130.0, by + 26.0, 112.0, 32.0, "Impor Backup", false, ConsoleAction::OpenForm(FormKind::BackupImport), hits);
    }

    fn draw_settings(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &ConsoleVm,
        pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        hits: &mut Vec<ConsoleHit>,
    ) {
        let is_dark = pal.canvas.r < 128;
        let top_y = y;
        let gap = 14.0;
        let card_w = (w - gap) * 0.5;
        let card_h = 98.0;

        // Top side-by-side visual shape preview cards (Dynamic Pill vs Flush Notch)
        for (i, (is_notch, title, sub)) in [
            (false, "Dynamic Pill", "Kapsul melayang di tengah atas"),
            (true, "Flush Notch", "Menempel rata di tepi atas"),
        ]
        .into_iter()
        .enumerate()
        {
            let sx = x + i as f32 * (card_w + gap);
            let selected = vm.settings.notch_mode == is_notch;
            let hov = point_in(vm.hover_pos, sx, top_y, card_w, card_h);
            c.fill_rrect(
                sx,
                top_y,
                card_w,
                card_h,
                12.0,
                if hov && !selected { pal.surface_elevated } else { pal.surface },
            );
            let active_border = if is_dark { Rgba::hex(0xF8FAFC, 235) } else { Rgba::hex(0x0F172A, 235) };
            c.stroke_rrect(
                sx,
                top_y,
                card_w,
                card_h,
                12.0,
                if selected { 1.8 } else { 1.0 },
                if selected { active_border } else { pal.border },
            );

            // Mini desktop preview bar
            let mx = sx + 14.0;
            let my = top_y + 11.0;
            let mw = card_w - 28.0;
            let mh = 42.0;
            let screen_bg = if is_dark { Rgba::hex(0x09090B, 255) } else { Rgba::hex(0xF4F4F5, 255) };
            let screen_dot = if is_dark { Rgba::hex(0x27272A, 255) } else { Rgba::hex(0xD4D4D8, 255) };
            c.fill_rrect(mx, my, mw, mh, 8.0, screen_bg);
            c.stroke_rrect(mx, my, mw, mh, 8.0, 1.0, pal.border);
            c.fill_circle(mx + 12.0, my + 9.0, 2.2, screen_dot);
            c.fill_circle(mx + 20.0, my + 9.0, 2.2, screen_dot);
            c.fill_rrect(mx + mw - 30.0, my + 7.0, 20.0, 4.0, 2.0, screen_dot);

            let pill_w = 92.0;
            let px = mx + (mw - pill_w) * 0.5;
            let pill_col = Rgba::hex(0x18181B, 255);
            if is_notch {
                c.fill_rrect(px, my, pill_w, 19.0, 7.0, pill_col);
                c.fill_rrect(px, my, pill_w, 8.0, 0.0, pill_col);
                c.fill_circle(px + pill_w - 13.0, my + 9.5, 2.4, Rgba::hex(0x3F3F46, 255));
            } else {
                c.fill_rrect(px, my + 6.0, pill_w, 18.0, 9.0, pill_col);
                c.fill_circle(px + pill_w - 13.0, my + 15.0, 2.4, Rgba::hex(0x3F3F46, 255));
            }

            c.draw_text(&mut self.fonts, title, sx + 14.0, top_y + 71.0, FontFace::InterBold, 12.5, pal.text_primary);
            c.draw_text(&mut self.fonts, sub, sx + 14.0, top_y + 87.0, FontFace::InterReg, 10.6, pal.text_muted);

            if selected {
                let bx = sx + card_w - 24.0;
                let by = top_y + 76.0;
                let badge_bg = if is_dark { Rgba::hex(0xFAFAFA, 255) } else { Rgba::hex(0x09090B, 255) };
                let badge_fg = if is_dark { Rgba::hex(0x09090B, 255) } else { Rgba::hex(0xFFFFFF, 255) };
                c.fill_circle(bx, by, 9.0, badge_bg);
                c.draw_icon(IconKind::Check, bx, by, 10.5, badge_fg);
            }
            hits.push(ConsoleHit {
                x: sx,
                y: top_y,
                w: card_w,
                h: card_h,
                action: ConsoleAction::SetNotchMode(is_notch),
            });
        }

        // Grouped toggle list with sleek monochrome pill switches
        let gy = top_y + card_h + 12.0;
        let row_h = 42.0;
        let toggles: [(&str, &str, bool, ConsoleAction); 7] = [
            ("HUD Island", "Suara, perangkat audio, charger & kecerahan tanpa popup Windows", vm.settings.hud_osd, ConsoleAction::ToggleHudOsd),
            ("Lirik Sinkron", "Lirik berjalan multi-versi dengan offset tersimpan tiap lagu", vm.settings.auto_lyrics, ConsoleAction::ToggleAutoLyrics),
            ("Terjemahan Lirik Asing", "Tampilkan terjemahan halus di bawah lirik asing (cache Drive D:)", vm.settings.lyrics_translate, ConsoleAction::ToggleLyricsTranslate),
            ("Deteksi Lirik Discord (Jockie)", "Otomatis tampilkan lirik sinkron dari bot Jockie Music di Discord", vm.settings.discord_jockie_lyrics, ConsoleAction::ToggleDiscordJockieLyrics),
            ("Pantau Unduhan di Pill", "Hanya tampilkan unduhan browser yang sedang aktif berjalan", vm.settings.show_downloads_pill, ConsoleAction::ToggleDownloadsPill),
            ("Sembunyi saat Fullscreen", "Otomatis hilang (0 FPS) saat game atau video layar penuh", vm.settings.fullscreen_auto_hide, ConsoleAction::ToggleFullscreenHide),
            ("Jalankan saat Windows Nyala", "Aktif otomatis di latar belakang saat Windows boot (HKCU Run)", vm.settings.auto_start, ConsoleAction::ToggleAutostart),
        ];
        let gh = row_h * toggles.len() as f32;
        self.card(c, pal, x, gy, w, gh);
        for (i, (title, desc, _on, act)) in toggles.into_iter().enumerate() {
            let ry = gy + i as f32 * row_h;
            if i > 0 {
                c.draw_line(x + 16.0, ry, x + w - 16.0, ry, 1.0, pal.border);
            }
            c.draw_text(&mut self.fonts, title, x + 16.0, ry + 17.5, FontFace::InterSemi, 12.0, pal.text_primary);
            c.draw_text(&mut self.fonts, desc, x + 16.0, ry + 32.5, FontFace::InterReg, 10.2, pal.text_muted);
            c.draw_toggle_switch_animated(x + w - 54.0, ry + 10.0, vm.toggle_springs[i].value, pal);
            hits.push(ConsoleHit { x, y: ry, w, h: row_h, action: act });
        }

        // Custom Taskbar (AppBar) & File Explorer card
        let tb_y = gy + gh + 12.0;
        let tb_toggles: [(&str, &str, usize, ConsoleAction); 3] = [
            ("Custom Taskbar (AppBar)", "Gantikan taskbar bawah Windows (4 lapis failsafe pemulihan)", 7, ConsoleAction::ToggleCustomTaskbar),
            ("Sembunyikan Taskbar Windows", "Otomatis sembunyikan Shell_TrayWnd saat Custom Taskbar aktif", 8, ConsoleAction::ToggleTaskbarHideWindows),
            ("Statistik CPU/RAM di Taskbar", "Tampilkan pill pemakaian CPU & RAM di sisi kanan taskbar", 9, ConsoleAction::ToggleTaskbarSysStats),
        ];
        let tb_count = tb_toggles.len();
        let tb_h = row_h * tb_count as f32 + 52.0;
        self.card(c, pal, x, tb_y, w, tb_h);
        for (idx, (title, desc, sp_idx, act)) in tb_toggles.into_iter().enumerate() {
            let ry = tb_y + idx as f32 * row_h;
            if idx > 0 {
                c.draw_line(x + 16.0, ry, x + w - 16.0, ry, 1.0, pal.border);
            }
            c.draw_text(&mut self.fonts, title, x + 16.0, ry + 17.5, FontFace::InterSemi, 12.0, pal.text_primary);
            c.draw_text(&mut self.fonts, desc, x + 16.0, ry + 32.5, FontFace::InterReg, 10.2, pal.text_muted);
            c.draw_toggle_switch_animated(x + w - 54.0, ry + 10.0, vm.toggle_springs[sp_idx].value, pal);
            hits.push(ConsoleHit { x, y: ry, w, h: row_h, action: act });
        }
        let tb_act_y = tb_y + row_h * tb_count as f32;
        c.draw_line(x + 16.0, tb_act_y, x + w - 16.0, tb_act_y, 1.0, pal.border);
        c.draw_icon(IconKind::TaskbarLayout, x + 28.0, tb_act_y + 26.0, 15.0, pal.text_secondary);
        c.draw_text(&mut self.fonts, "Aksi Cepat Desktop & Pemulihan", x + 46.0, tb_act_y + 29.5, FontFace::InterMed, 11.4, pal.text_secondary);
        self.btn(c, vm, pal, x + w - 332.0, tb_act_y + 11.0, 134.0, 30.0, "Buka File Explorer", true, ConsoleAction::OpenExplorer, hits);
        self.btn(c, vm, pal, x + w - 190.0, tb_act_y + 11.0, 174.0, 30.0, "Pulihkan Taskbar Windows", false, ConsoleAction::RestoreWindowsTaskbar, hits);

        // Display, Theme & Version card
        let fy = tb_y + tb_h + 12.0;
        self.card(c, pal, x, fy, w, 104.0);
        c.draw_text(&mut self.fonts, "Tema Antarmuka", x + 16.0, fy + 21.0, FontFace::InterSemi, 12.2, pal.text_primary);
        c.draw_text(&mut self.fonts, "Selaraskan Island & Console dengan palet Gelap/Terang", x + 16.0, fy + 37.0, FontFace::InterReg, 10.5, pal.text_muted);
        let theme_lbl = if vm.settings.theme_mode == "light" { "Terang" } else { "Gelap" };
        self.btn(c, vm, pal, x + w - 144.0, fy + 11.0, 128.0, 30.0, theme_lbl, false, ConsoleAction::ToggleTheme, hits);

        c.draw_line(x + 16.0, fy + 52.0, x + w - 16.0, fy + 52.0, 1.0, pal.border);
        c.draw_text(&mut self.fonts, "Layar Tampilan", x + 16.0, fy + 73.0, FontFace::InterSemi, 12.2, pal.text_primary);
        c.draw_text(&mut self.fonts, "Penempatan multi-monitor (Utama, Ikuti Kursor, atau Monitor ke-N)", x + 16.0, fy + 89.0, FontFace::InterReg, 10.5, pal.text_muted);
        let mon_lbl = match vm.settings.monitor_mode.as_str() {
            "primary" => "Utama".to_string(),
            "cursor" => "Ikuti Kursor".to_string(),
            other => {
                if let Some(n) = other.strip_prefix("monitor_") {
                    format!("Monitor {n}")
                } else {
                    other.to_string()
                }
            }
        };
        self.btn(c, vm, pal, x + w - 144.0, fy + 63.0, 128.0, 30.0, &mon_lbl, false, ConsoleAction::CycleMonitorMode, hits);

        let ay = fy + 116.0;
        self.card(c, pal, x, ay, w, 66.0);
        c.draw_icon(IconKind::AwakenMark, x + 32.0, ay + 33.0, 20.0, pal.text_primary);
        c.draw_text(&mut self.fonts, &format!("AWAKEN Native v{}", env!("CARGO_PKG_VERSION")), x + 52.0, ay + 28.0, FontFace::InterBold, 12.8, pal.text_primary);
        c.draw_text(
            &mut self.fonts,
            &format!("Pure Rust + Win32 + tiny-skia · Private {:.1} MB · Working Set {:.1} MB · Zero WebView2", vm.memory.private_mb, vm.memory.working_set_mb),
            x + 52.0,
            ay + 46.0,
            FontFace::InterReg,
            10.5,
            pal.text_muted,
        );
        self.btn(c, vm, pal, x + w - 144.0, ay + 18.0, 128.0, 30.0, "Keluar AWAKEN", false, ConsoleAction::QuitAll, hits);
    }

    fn draw_form_overlay(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &ConsoleVm,
        pal: &ThemePalette,
        win_w: f32,
        win_h: f32,
        hits: &mut Vec<ConsoleHit>,
    ) {
        let f = vm.form_anim.value.clamp(0.0, 1.0);
        c.fill_rrect(0.0, 0.0, win_w, win_h, 0.0, Rgba::new(0, 0, 0, (145.0 * f) as u8));
        let (title, labels, opt_label): (&str, Vec<&str>, Option<&str>) = match vm.form {
            FormKind::AddWallet => ("Tambah Dompet", vec!["Nama Dompet", "Jenis (cash/bank/ewallet)", "Saldo Awal (Rp)"], None),
            FormKind::AddTransaction => ("Tambah Transaksi", vec!["Nominal (Rp)", "Kategori", "Catatan", "Tanggal (YYYY-MM-DD)"], Some(if vm.form_flag { "Tipe: Pemasukan" } else { "Tipe: Pengeluaran" })),
            FormKind::AddBudget => ("Tambah Anggaran", vec!["Kategori", "Batas (Rp)", "Periode (monthly/weekly)"], None),
            FormKind::AddHabit => ("Tambah Habit", vec!["Judul Habit", "Kategori", "Jadwal (daily/alternate_day)"], None),
            FormKind::AddAlarm => ("Buat Alarm", vec!["Judul Alarm", "Waktu (HH:MM)", "Ulang (daily/weekdays/once)", "Snooze (menit)"], Some(if vm.form_flag { "Sync Dismiss: YA" } else { "Sync Dismiss: TIDAK" })),
            FormKind::AddSchedule => ("Tambah Jadwal", vec!["Judul", "Hari (1-7)", "Mulai (HH:MM)", "Selesai (HH:MM)", "Lokasi"], None),
            FormKind::AddAiAccount => ("Tambah / Ubah Akun AI", vec!["Provider (openrouter/deepseek/openai_admin/anthropic_admin/gemini/groq)", "Label Akun", "API Key", "Budget USD (opsional)"], None),
            FormKind::PairManual => ("Pair Manual LAN", vec!["IP Host", "Port (54321)", "PIN 6 Digit"], None),
            FormKind::BackupExport => ("Ekspor Backup Terenkripsi", vec!["Passphrase Backup"], None),
            FormKind::BackupImport => ("Impor Backup Terenkripsi", vec!["Passphrase Backup", "Path file .json"], None),
            FormKind::None => return,
        };
        // Clear underlying page/sidebar/header hits so modal backdrop blocks click-through.
        hits.clear();

        let fw = 440.0;
        let fh = 128.0 + labels.len() as f32 * 56.0 + if opt_label.is_some() { 38.0 } else { 0.0 };
        let fx = (win_w - fw) * 0.5;
        let fy = (win_h - fh) * 0.5 + (1.0 - f) * 12.0;
        let prev_alpha = c.alpha_mul;
        c.set_alpha_mul(prev_alpha * f);
        c.fill_rrect(fx, fy, fw, fh, 14.0, pal.surface);
        c.stroke_rrect(fx, fy, fw, fh, 14.0, 1.5, pal.border_strong);
        c.draw_text(&mut self.fonts, title, fx + 20.0, fy + 30.0, FontFace::InterBold, 15.0, pal.text_primary);
        self.btn(c, vm, pal, fx + fw - 44.0, fy + 14.0, 26.0, 26.0, "X", false, ConsoleAction::CloseForm, hits);

        let fids = [FieldId::F0, FieldId::F1, FieldId::F2, FieldId::F3, FieldId::F4];
        let mut cy = fy + 48.0;
        for (i, lbl) in labels.iter().enumerate() {
            let fid = fids[i];
            let focused = vm.focused_field == Some(fid);
            c.draw_text(&mut self.fonts, lbl, fx + 20.0, cy + 12.0, FontFace::InterSemi, 10.5, pal.text_muted);
            c.fill_rrect(fx + 20.0, cy + 18.0, fw - 40.0, 32.0, 8.0, pal.surface_subtle);
            c.stroke_rrect(fx + 20.0, cy + 18.0, fw - 40.0, 32.0, 8.0, if focused { 1.8 } else { 1.0 }, if focused { pal.primary } else { pal.border });
            let val = &vm.fields[i];
            let base_display = if matches!(vm.form, FormKind::BackupExport | FormKind::BackupImport) && i == 0 || (vm.form == FormKind::AddAiAccount && i == 2) {
                "*".repeat(val.chars().count())
            } else {
                val.clone()
            };
            let display = if focused {
                format!("{base_display}|")
            } else {
                base_display
            };
            c.draw_text_ellipsized(&mut self.fonts, &display, fx + 30.0, cy + 38.0, FontFace::InterMed, 12.0, fw - 60.0, pal.text_primary);
            hits.push(ConsoleHit { x: fx + 20.0, y: cy + 18.0, w: fw - 40.0, h: 32.0, action: ConsoleAction::FocusField(fid) });
            cy += 56.0;
        }
        if let Some(olbl) = opt_label {
            self.btn(c, vm, pal, fx + 20.0, cy + 4.0, fw - 40.0, 28.0, olbl, vm.form_flag, ConsoleAction::ToggleFormOption, hits);
            cy += 38.0;
        }

        if vm.form == FormKind::AddAiAccount {
            self.btn(c, vm, pal, fx + 20.0, cy + 16.0, 108.0, 32.0, "Uji Koneksi", false, ConsoleAction::TestAiForm, hits);
        }
        self.btn(c, vm, pal, fx + fw - 116.0, cy + 16.0, 96.0, 32.0, "Simpan", true, ConsoleAction::SubmitForm, hits);
        self.btn(c, vm, pal, fx + fw - 216.0, cy + 16.0, 92.0, 32.0, "Batal", false, ConsoleAction::CloseForm, hits);
        c.set_alpha_mul(prev_alpha);
    }

    fn card(&self, c: &mut Canvas<'_>, pal: &ThemePalette, x: f32, y: f32, w: f32, h: f32) {
        c.fill_rrect(x, y, w, h, 12.0, pal.surface);
        c.stroke_rrect(x, y, w, h, 12.0, 1.0, pal.border);
    }

    #[allow(clippy::too_many_arguments)]
    fn btn(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &ConsoleVm,
        pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        primary: bool,
        action: ConsoleAction,
        hits: &mut Vec<ConsoleHit>,
    ) {
        let hov = point_in(vm.hover_pos, x, y, w, h);
        let bg = if primary {
            if hov { pal.primary.mul_alpha(0.9) } else { pal.primary }
        } else if hov {
            pal.surface_elevated
        } else {
            pal.surface_subtle
        };
        let fg = if primary {
            if pal.is_dark {
                Rgba::hex(0x09090B, 255)
            } else {
                Rgba::hex(0xFFFFFF, 255)
            }
        } else {
            pal.text_primary
        };
        c.fill_rrect(x, y, w, h, 8.0, bg);
        if !primary {
            c.stroke_rrect(x, y, w, h, 8.0, 1.0, if hov { pal.border_strong } else { pal.border });
        }
        c.draw_text_centered(&mut self.fonts, label, x + w * 0.5, y + h * 0.5 + 3.8, FontFace::InterSemi, 11.0, fg);
        hits.push(ConsoleHit { x, y, w, h, action });
    }
}

pub fn hit_test(hits: &[ConsoleHit], x: f32, y: f32) -> Option<ConsoleAction> {
    // Search in reverse so modal/overlay buttons intercept clicks first
    for h in hits.iter().rev() {
        if x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h {
            return Some(h.action.clone());
        }
    }
    None
}

pub fn render_console_previews(out_dir: &Path, snap: &AppSnapshot) -> Result<(), String> {
    let mut renderer = ConsoleRenderer::new();
    let mut hits = Vec::new();
    let dpi = 1.5f32;
    let lw = DEFAULT_CONSOLE_W;
    let lh = DEFAULT_CONSOLE_H;
    let fb_w = (lw * dpi).round() as u32;
    let fb_h = (lh * dpi).round() as u32;
    let mut bgra = vec![0u8; (fb_w * fb_h * 4) as usize];
    let mut rgba = vec![0u8; bgra.len()];

    let mut vm = ConsoleVm::new(IslandSettings {
        theme_mode: "dark".into(),
        notch_mode: true,
        monitor_mode: "primary".into(),
        fullscreen_auto_hide: true,
        auto_start: false,
        ..Default::default()
    });
    vm.snapshot = Some(snap.clone());
    vm.memory = MemoryMetrics {
        private_bytes: 9_800_000,
        working_set_bytes: 4_500_000,
        private_mb: 9.3,
        working_set_mb: 4.3,
    };
    vm.finance_series = Some(FinanceTimelineSeries {
        timeline: "monthly".into(),
        period_title: "Tahun 2026".into(),
        range_start_ymd: "2026-01-01".into(),
        range_end_ymd: "2026-12-31".into(),
        buckets: (1..=12)
            .map(|m| FinanceChartBucket {
                key: format!("{m}"),
                label: format!("B{m}"),
                sub_label: None,
                full_label: format!("Bulan {m}"),
                start_date_ymd: String::new(),
                end_date_ymd: String::new(),
                income: 3_500_000 + (m as i64 % 4) * 650_000,
                expense: 1_800_000 + (m as i64 % 3) * 480_000,
                net: 1_700_000,
                transaction_count: 8,
            })
            .collect(),
        total_income: 52_000_000,
        total_expense: 27_000_000,
        total_net: 25_000_000,
        expense_by_category: snap.cash_flow.expense_by_category.clone(),
        active_bucket_index: Some(11),
    });
    vm.ai_history = vec![74.0, 79.0, 82.0, 88.0, 91.0, 95.0]
        .into_iter()
        .enumerate()
        .map(|(i, p)| AiUsageSnapshot {
            id: format!("h{i}"),
            account_id: "ai-1".into(),
            fetched_at: String::new(),
            status: "ok".into(),
            metric_kind: "balance_usd".into(),
            balance_usd: Some(25.0 * p / 100.0),
            spent_usd: None,
            limit_usd: Some(25.0),
            tokens_used: None,
            tokens_remaining: None,
            tokens_limit: None,
            requests_remaining: None,
            requests_limit: None,
            remaining_pct: Some(p),
            reset_at: None,
            error_message: None,
        })
        .collect();
    vm.selected_ai_id = Some("ai-1".into());
    vm.pairing = Some(PairingSessionInfo {
        pin: "482910".into(),
        expires_at: String::new(),
        remaining_seconds: 54,
        attempts_used: 0,
        max_attempts: 3,
        is_locked: false,
        host_device_id: "pc-preview".into(),
        host_device_name: "AWAKEN Desktop".into(),
        host_platform: "windows".into(),
        port: 54321,
        host_ips: vec!["192.168.1.42".into()],
        qr_payload: r#"{"v":1,"ip":"192.168.1.42","port":54321,"pin":"482910"}"#.into(),
    });

    let screen_hours: [(i64, &str, &str, &str); 14] = [
        (16200, "15 Des", "Sel, 15 Des", "VS Code"),
        (18900, "16 Des", "Rab, 16 Des", "Chrome"),
        (14400, "17 Des", "Kam, 17 Des", "VS Code"),
        (21600, "18 Des", "Jum, 18 Des", "VS Code"),
        (17100, "19 Des", "Sab, 19 Des", "Spotify"),
        (15300, "20 Des", "Min, 20 Des", "Chrome"),
        (19800, "21 Des", "Sen, 21 Des", "VS Code"),
        (18000, "22 Des", "Sel, 22 Des", "VS Code"),
        (21900, "23 Des", "Rab, 23 Des", "VS Code"),
        (19200, "24 Des", "Kam, 24 Des", "Terminal"),
        (23100, "25 Des", "Jum, 25 Des", "VS Code"),
        (18600, "26 Des", "Sab, 26 Des", "Chrome"),
        (16800, "27 Des", "Min, 27 Des", "Spotify"),
        (16920, "28 Des", "Sen, 28 Des", "VS Code"),
    ];
    let total_14d: i64 = screen_hours.iter().map(|(s, ..)| *s).sum();
    let prev_7: i64 = screen_hours[..7].iter().map(|(s, ..)| *s).sum();
    let last_7: i64 = screen_hours[7..].iter().map(|(s, ..)| *s).sum();
    vm.screen_time = Some(ScreenTimeSummary {
        total_14d_seconds: total_14d,
        today_seconds: 16920,
        avg_daily_seconds: total_14d / 14,
        delta_pct: ((last_7 - prev_7) as f64 / prev_7 as f64) * 100.0,
        today_vs_avg_pct: -8.0,
        points: screen_hours
            .iter()
            .enumerate()
            .map(|(i, &(secs, sl, fl, top))| ScreenTimePoint {
                date_ymd: format!("2026-12-{:02}", 15 + i),
                short_label: sl.into(),
                full_label: fl.into(),
                active_seconds: secs,
                top_app: top.into(),
            })
            .collect(),
        top_apps_today: vec![
            AppUsageItem { app_name: "VS Code".into(), active_seconds: 7560 },
            AppUsageItem { app_name: "Chrome".into(), active_seconds: 4320 },
            AppUsageItem { app_name: "Terminal".into(), active_seconds: 2880 },
            AppUsageItem { app_name: "Spotify".into(), active_seconds: 2160 },
        ],
        top_apps_14d: vec![],
    });
    vm.screen_time_selected_idx = Some(8);

    for (tab, file) in [
        (ConsoleTab::Dashboard, "11-console-dashboard.png"),
        (ConsoleTab::Finance, "12-console-finance.png"),
        (ConsoleTab::AiTokens, "13-console-ai-tokens.png"),
        (ConsoleTab::Sync, "14-console-sync-qr.png"),
        (ConsoleTab::Settings, "21-console-settings.png"),
    ] {
        vm.tab = tab;
        vm.snap_animations();
        renderer.render_to_bgra(&vm, lw, lh, dpi, &mut bgra, fb_w, fb_h, &mut hits);
        crate::gfx::copy_premul_bgra_to_straight_rgba(&bgra, &mut rgba);
        image::save_buffer(out_dir.join(file), &rgba, fb_w, fb_h, image::ColorType::Rgba8)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
