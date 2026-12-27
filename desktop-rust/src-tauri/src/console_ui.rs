use crate::app_core::IslandSettings;
use crate::events::ConsoleTab;
use crate::gfx::{
    copy_premul_rgba_to_bgra, format_compact_rupiah, format_compact_tokens, format_rupiah,
    format_usd, provider_color, provider_short_label, today_weekday_1_7, weekday_short_id, Canvas,
    FontBook, FontFace, IconKind, Rgba, ThemePalette,
};
use crate::models::{
    AiUsageSnapshot, AppSnapshot, DiscoveredPeer, FinanceChartBucket, FinanceTimelineSeries,
    PairingSessionInfo,
};
use crate::win_sys::MemoryMetrics;
use std::path::Path;
use tiny_skia::Pixmap;

pub const SIDEBAR_W: f32 = 216.0;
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
    Refresh,
    SyncAll,
    ToggleTheme,
    ToggleNotchMode,
    SetNotchMode(bool),
    CycleMonitorMode,
    ToggleFullscreenHide,
    ToggleAutostart,
    ToggleAutoLyrics,
    ToggleLyricsTranslate,
    ToggleHudOsd,
    ToggleDownloadsPill,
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
    pub hover_pos: Option<(f32, f32)>,
}

impl ConsoleVm {
    pub fn new(settings: IslandSettings) -> Self {
        Self {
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
            hover_pos: None,
        }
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
        }
    }

    pub fn release(&mut self) {
        self.pixmap = None;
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

        self.draw_sidebar(&mut c, vm, &pal, logical_h, hits);

        let content_x = SIDEBAR_W;
        let content_w = (logical_w - SIDEBAR_W).max(320.0);
        self.draw_header(&mut c, vm, &pal, content_x, content_w, hits);

        let body_x = content_x + 24.0;
        let body_y = 66.0 - vm.scroll_y;
        let body_w = (content_w - 48.0).max(280.0);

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

        // Brand (monochrome rounded squircle + geometric AWAKEN mark, Luna Land style)
        c.fill_rrect(16.0, 16.0, 32.0, 32.0, 9.0, pal.surface_elevated);
        c.stroke_rrect(16.0, 16.0, 32.0, 32.0, 9.0, 1.0, pal.border_strong);
        c.draw_icon(IconKind::AwakenMark, 32.0, 32.5, 19.0, pal.text_primary);
        c.draw_text(&mut self.fonts, "AWAKEN", 58.0, 32.0, FontFace::GeistSemi, 15.0, pal.text_primary);
        c.draw_text(
            &mut self.fonts,
            &format!("v{} · Native", env!("CARGO_PKG_VERSION")),
            58.0,
            46.0,
            FontFace::InterMed,
            10.0,
            pal.text_muted,
        );

        let nav: [(ConsoleTab, &str, IconKind); 8] = [
            (ConsoleTab::Dashboard, "Dasbor", IconKind::Home),
            (ConsoleTab::Finance, "Keuangan", IconKind::Wallet),
            (ConsoleTab::Habits, "Habit & Streak", IconKind::Flame),
            (ConsoleTab::Alarms, "Alarm & Jadwal", IconKind::Alarm),
            (ConsoleTab::Notifications, "Filter Notifikasi", IconKind::Bell),
            (ConsoleTab::AiTokens, "AI Token", IconKind::Cpu),
            (ConsoleTab::Sync, "Sync LAN", IconKind::Wifi),
            (ConsoleTab::Settings, "Pengaturan", IconKind::Settings),
        ];

        let mut ny = 74.0;
        for (tab, label, icon) in nav {
            let active = vm.tab == tab;
            let hov = point_in(vm.hover_pos, 12.0, ny, SIDEBAR_W - 24.0, 36.0);
            if active {
                c.fill_rrect(12.0, ny, SIDEBAR_W - 24.0, 36.0, 10.0, pal.primary_soft);
            } else if hov {
                c.fill_rrect(12.0, ny, SIDEBAR_W - 24.0, 36.0, 10.0, pal.surface_elevated);
            }
            let fg = if active {
                if pal.is_dark { Rgba::hex(0x93C5FD, 255) } else { pal.primary }
            } else {
                pal.text_secondary
            };
            c.draw_icon(icon, 30.0, ny + 18.0, 15.0, fg);
            c.draw_text(&mut self.fonts, label, 48.0, ny + 22.0, FontFace::InterSemi, 12.0, fg);
            hits.push(ConsoleHit {
                x: 12.0,
                y: ny,
                w: SIDEBAR_W - 24.0,
                h: 36.0,
                action: ConsoleAction::Nav(tab),
            });
            ny += 42.0;
        }

        // Bottom info & Theme toggle
        let fy = (h - 92.0).max(ny + 16.0);
        c.fill_rrect(14.0, fy, SIDEBAR_W - 28.0, 34.0, 9.0, pal.surface_subtle);
        c.draw_text(
            &mut self.fonts,
            &format!("RAM {:.1} MB · WS {:.1} MB", vm.memory.private_mb, vm.memory.working_set_mb),
            24.0,
            fy + 21.0,
            FontFace::GeistSemi,
            10.0,
            pal.text_muted,
        );

        let by = fy + 42.0;
        self.btn(c, vm, pal, 14.0, by, SIDEBAR_W - 28.0, 34.0, if pal.is_dark { "Mode Terang" } else { "Mode Gelap" }, false, ConsoleAction::ToggleTheme, hits);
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
        c.fill_rrect(x, 0.0, w, 54.0, 0.0, pal.surface);
        c.draw_line(x, 54.0, x + w, 54.0, 1.0, pal.border);
        let title = match vm.tab {
            ConsoleTab::Dashboard => "Dasbor Utama",
            ConsoleTab::Finance => "Keuangan & 4 Timeline",
            ConsoleTab::Habits => "Habit & Streak Engine",
            ConsoleTab::Alarms => "Alarm & Jadwal Mingguan",
            ConsoleTab::Notifications => "Filter Notifikasi Desktop",
            ConsoleTab::AiTokens => "AI Token & Kuota Tracker",
            ConsoleTab::Sync => "Sync LAN Terenkripsi & Backup",
            ConsoleTab::Settings => "Pengaturan Island & Aplikasi",
        };
        c.draw_text(&mut self.fonts, title, x + 24.0, 33.0, FontFace::GeistSemi, 17.0, pal.text_primary);

        if let Some(ref msg) = vm.toast {
            let tw = self.fonts.measure(msg, FontFace::InterMed, 11.0) + 22.0;
            let tx = x + w - 210.0 - tw;
            if tx > x + 260.0 {
                c.fill_rrect(tx, 14.0, tw, 26.0, 8.0, pal.accent_soft);
                c.draw_text(&mut self.fonts, msg, tx + 11.0, 31.0, FontFace::InterMed, 11.0, pal.accent);
            }
        }

        self.btn(c, vm, pal, x + w - 196.0, 12.0, 86.0, 30.0, "Refresh", false, ConsoleAction::Refresh, hits);
        self.btn(c, vm, pal, x + w - 102.0, 12.0, 86.0, 30.0, "Sync LAN", true, ConsoleAction::SyncAll, hits);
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
        let kw = (w - gap * 3.0) / 4.0;
        let kpis: [(&str, String, Rgba); 4] = [
            ("TOTAL SALDO", format_rupiah(snap.cash_flow.total_balance), pal.primary),
            ("PEMASUKAN BULAN INI", format_rupiah(snap.cash_flow.monthly_income), pal.accent),
            ("PENGELUARAN BULAN INI", format_rupiah(snap.cash_flow.monthly_expense), pal.danger),
            ("ARUS KAS BERSIH", format_rupiah(snap.cash_flow.net_cash_flow), if snap.cash_flow.net_cash_flow >= 0 { pal.accent } else { pal.warning }),
        ];
        for (i, (lbl, val, col)) in kpis.into_iter().enumerate() {
            let kx = x + i as f32 * (kw + gap);
            self.card(c, pal, kx, y, kw, 86.0);
            c.draw_text(&mut self.fonts, lbl, kx + 14.0, y + 24.0, FontFace::InterSemi, 9.5, pal.text_muted);
            c.draw_text_ellipsized(&mut self.fonts, &val, kx + 14.0, y + 54.0, FontFace::GeistSemi, 18.0, kw - 28.0, pal.text_primary);
            c.fill_rrect(kx + 14.0, y + 68.0, 32.0, 3.5, 1.8, col);
        }

        let r2_y = y + 102.0;
        let half = (w - gap) * 0.5;

        // Habits Today
        self.card(c, pal, x, r2_y, half, 220.0);
        c.draw_text(&mut self.fonts, "Habit Hari Ini", x + 16.0, r2_y + 26.0, FontFace::InterBold, 13.0, pal.text_primary);
        let mut hy = r2_y + 42.0;
        for h in snap.habits.iter().take(4) {
            let st = snap.habit_streaks.get(&h.id);
            let done = st.map(|s| s.today_status == "done").unwrap_or(false);
            let streak_n = st.map(|s| s.current_streak).unwrap_or(0);
            c.fill_rrect(x + 14.0, hy, half - 28.0, 36.0, 9.0, pal.surface_subtle);
            c.draw_text_ellipsized(&mut self.fonts, &h.title, x + 24.0, hy + 22.0, FontFace::InterSemi, 12.0, half - 170.0, pal.text_primary);
            c.draw_text(&mut self.fonts, &format!("{streak_n}h streak"), x + half - 140.0, hy + 22.0, FontFace::InterMed, 10.5, pal.warning);
            if done {
                c.draw_text(&mut self.fonts, "Selesai", x + half - 68.0, hy + 22.0, FontFace::InterSemi, 10.5, pal.accent);
            } else {
                self.btn(c, vm, pal, x + half - 78.0, hy + 6.0, 56.0, 24.0, "Tandai", true, ConsoleAction::LogHabit(h.id.clone(), "done"), hits);
            }
            hy += 42.0;
        }
        if snap.habits.is_empty() {
            c.draw_text(&mut self.fonts, "Belum ada habit.", x + 16.0, hy + 18.0, FontFace::InterReg, 12.0, pal.text_muted);
        }

        // AI Token summary
        let ax = x + half + gap;
        self.card(c, pal, ax, r2_y, half, 220.0);
        c.draw_text(&mut self.fonts, "AI Token & Kuota Aktif", ax + 16.0, r2_y + 26.0, FontFace::InterBold, 13.0, pal.text_primary);
        self.btn(c, vm, pal, ax + half - 90.0, r2_y + 10.0, 74.0, 24.0, "Kelola", false, ConsoleAction::Nav(ConsoleTab::AiTokens), hits);
        let mut ay = r2_y + 44.0;
        for item in snap.ai_accounts.iter().take(4) {
            let pcol = provider_color(&item.account.provider);
            let pct = item.latest.as_ref().and_then(|l| l.remaining_pct).unwrap_or(0.0);
            c.fill_rrect(ax + 14.0, ay, half - 28.0, 38.0, 9.0, pal.surface_subtle);
            c.draw_ai_provider_icon(&item.account.provider, ax + 32.0, ay + 19.0, 15.0, true);
            c.draw_text_ellipsized(&mut self.fonts, &item.account.label, ax + 50.0, ay + 23.0, FontFace::InterSemi, 11.5, half - 180.0, pal.text_primary);
            let right_lbl = item
                .latest
                .as_ref()
                .and_then(|l| l.balance_usd)
                .map(|b| format_usd(Some(b)))
                .unwrap_or_else(|| format!("{pct:.0}%"));
            c.draw_text(&mut self.fonts, &right_lbl, ax + half - 92.0, ay + 23.0, FontFace::GeistSemi, 12.0, pcol);
            ay += 44.0;
        }
        if snap.ai_accounts.is_empty() {
            c.draw_text(&mut self.fonts, "Belum ada provider AI dikonfigurasi.", ax + 16.0, ay + 18.0, FontFace::InterReg, 12.0, pal.text_muted);
        }

        // Row 3: Today schedule + Alarms
        let r3_y = r2_y + 236.0;
        self.card(c, pal, x, r3_y, w, 190.0);
        c.draw_text(&mut self.fonts, "Agenda Hari Ini & Alarm Terdekat", x + 16.0, r3_y + 26.0, FontFace::InterBold, 13.0, pal.text_primary);
        let wd = today_weekday_1_7();
        let mut sy = r3_y + 42.0;
        let today_scheds: Vec<_> = snap.schedule_items.iter().filter(|s| s.deleted_at.is_none() && s.day_of_week == wd).collect();
        for s in today_scheds.iter().take(3) {
            c.fill_rrect(x + 14.0, sy, w - 28.0, 32.0, 8.0, pal.surface_subtle);
            c.draw_text(&mut self.fonts, &format!("{} - {}", s.start_time, s.end_time), x + 24.0, sy + 20.0, FontFace::GeistSemi, 11.0, pal.primary);
            c.draw_text_ellipsized(&mut self.fonts, &s.title, x + 130.0, sy + 20.0, FontFace::InterSemi, 12.0, w - 260.0, pal.text_primary);
            c.draw_text_ellipsized(&mut self.fonts, &s.location, x + w - 120.0, sy + 20.0, FontFace::InterReg, 11.0, 96.0, pal.text_muted);
            sy += 38.0;
        }
        if today_scheds.is_empty() {
            c.draw_text(&mut self.fonts, "Tidak ada jadwal tercatat untuk hari ini.", x + 16.0, sy + 16.0, FontFace::InterReg, 12.0, pal.text_muted);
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
            c.draw_qr_code(&p.qr_payload, x + 16.0, y + 86.0, 174.0);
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
            let screen_bg = if is_dark { Rgba::hex(0x0F172A, 255) } else { Rgba::hex(0xF2F2ED, 255) };
            let screen_dot = if is_dark { Rgba::hex(0x334155, 255) } else { Rgba::hex(0xCECEC8, 255) };
            c.fill_rrect(mx, my, mw, mh, 8.0, screen_bg);
            c.stroke_rrect(mx, my, mw, mh, 8.0, 1.0, pal.border);
            c.fill_circle(mx + 12.0, my + 9.0, 2.2, screen_dot);
            c.fill_circle(mx + 20.0, my + 9.0, 2.2, screen_dot);
            c.fill_rrect(mx + mw - 30.0, my + 7.0, 20.0, 4.0, 2.0, screen_dot);

            let pill_w = 92.0;
            let px = mx + (mw - pill_w) * 0.5;
            let pill_col = Rgba::hex(0x020305, 255);
            if is_notch {
                c.fill_rrect(px, my, pill_w, 19.0, 7.0, pill_col);
                c.fill_rrect(px, my, pill_w, 8.0, 0.0, pill_col);
                c.fill_circle(px + pill_w - 13.0, my + 9.5, 2.4, Rgba::hex(0x475569, 255));
            } else {
                c.fill_rrect(px, my + 6.0, pill_w, 18.0, 9.0, pill_col);
                c.fill_circle(px + pill_w - 13.0, my + 15.0, 2.4, Rgba::hex(0x475569, 255));
            }

            c.draw_text(&mut self.fonts, title, sx + 14.0, top_y + 71.0, FontFace::InterBold, 12.5, pal.text_primary);
            c.draw_text(&mut self.fonts, sub, sx + 14.0, top_y + 87.0, FontFace::InterReg, 10.6, pal.text_muted);

            if selected {
                let bx = sx + card_w - 24.0;
                let by = top_y + 76.0;
                let badge_bg = if is_dark { Rgba::hex(0xF8FAFC, 255) } else { Rgba::hex(0x0F172A, 255) };
                let badge_fg = if is_dark { Rgba::hex(0x0F172A, 255) } else { Rgba::hex(0xFFFFFF, 255) };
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
        let gy = top_y + card_h + 14.0;
        let row_h = 46.0;
        let toggles: [(&str, &str, bool, ConsoleAction); 6] = [
            ("HUD Island", "Suara, perangkat audio, charger & kecerahan tanpa popup Windows", vm.settings.hud_osd, ConsoleAction::ToggleHudOsd),
            ("Lirik Sinkron", "Lirik berjalan multi-versi dengan offset tersimpan tiap lagu", vm.settings.auto_lyrics, ConsoleAction::ToggleAutoLyrics),
            ("Terjemahan Lirik Asing", "Tampilkan terjemahan halus di bawah lirik asing (cache Drive D:)", vm.settings.lyrics_translate, ConsoleAction::ToggleLyricsTranslate),
            ("Pantau Unduhan di Pill", "Hanya tampilkan unduhan browser yang sedang aktif berjalan", vm.settings.show_downloads_pill, ConsoleAction::ToggleDownloadsPill),
            ("Sembunyi saat Fullscreen", "Otomatis hilang (0 FPS) saat game atau video layar penuh", vm.settings.fullscreen_auto_hide, ConsoleAction::ToggleFullscreenHide),
            ("Jalankan saat Windows Nyala", "Aktif otomatis di latar belakang saat Windows boot (HKCU Run)", vm.settings.auto_start, ConsoleAction::ToggleAutostart),
        ];
        let gh = row_h * toggles.len() as f32;
        self.card(c, pal, x, gy, w, gh);
        for (i, (title, desc, on, act)) in toggles.into_iter().enumerate() {
            let ry = gy + i as f32 * row_h;
            if i > 0 {
                c.draw_line(x + 16.0, ry, x + w - 16.0, ry, 1.0, pal.border);
            }
            c.draw_text(&mut self.fonts, title, x + 16.0, ry + 19.0, FontFace::InterSemi, 12.2, pal.text_primary);
            c.draw_text(&mut self.fonts, desc, x + 16.0, ry + 35.0, FontFace::InterReg, 10.5, pal.text_muted);
            c.draw_toggle_switch(x + w - 54.0, ry + 12.0, on, pal);
            hits.push(ConsoleHit { x, y: ry, w, h: row_h, action: act });
        }

        // Display, Theme & Version card
        let fy = gy + gh + 14.0;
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

        let ay = fy + 118.0;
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
        c.fill_rrect(0.0, 0.0, win_w, win_h, 0.0, Rgba::new(0, 0, 0, 145));
        let (title, labels, opt_label): (&str, Vec<&str>, Option<&str>) = match vm.form {
            FormKind::AddWallet => ("Tambah Dompet", vec!["Nama Dompet", "Jenis (cash/bank/ewallet)", "Saldo Awal (Rp)"], None),
            FormKind::AddTransaction => ("Tambah Transaksi", vec!["Nominal (Rp)", "Kategori", "Catatan", "Tanggal (YYYY-MM-DD)"], Some(if vm.form_flag { "Tipe: Pemasukan" } else { "Tipe: Pengeluaran" })),
            FormKind::AddBudget => ("Tambah Anggaran", vec!["Kategori", "Batas (Rp)", "Periode (monthly/weekly)"], None),
            FormKind::AddHabit => ("Tambah Habit", vec!["Judul Habit", "Kategori", "Jadwal (daily/alternate_day)"], None),
            FormKind::AddAlarm => ("Buat Alarm", vec!["Judul Alarm", "Waktu (HH:MM)", "Ulang (daily/weekdays/once)", "Snooze (menit)"], Some(if vm.form_flag { "Sync Dismiss: YA" } else { "Sync Dismiss: TIDAK" })),
            FormKind::AddSchedule => ("Tambah Jadwal", vec!["Judul", "Hari (1-7)", "Mulai (HH:MM)", "Selesai (HH:MM)", "Lokasi"], None),
            FormKind::AddAiAccount => ("Tambah / Ubah Akun AI", vec!["Provider (openrouter/deepseek/gemini/groq)", "Label Akun", "API Key", "Budget USD (opsional)"], None),
            FormKind::PairManual => ("Pair Manual LAN", vec!["IP Host", "Port (54321)", "PIN 6 Digit"], None),
            FormKind::BackupExport => ("Ekspor Backup Terenkripsi", vec!["Passphrase Backup"], None),
            FormKind::BackupImport => ("Impor Backup Terenkripsi", vec!["Passphrase Backup", "Path file .json"], None),
            FormKind::None => return,
        };

        let fw = 440.0;
        let fh = 128.0 + labels.len() as f32 * 56.0 + if opt_label.is_some() { 38.0 } else { 0.0 };
        let fx = (win_w - fw) * 0.5;
        let fy = (win_h - fh) * 0.5;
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
            c.stroke_rrect(fx + 20.0, cy + 18.0, fw - 40.0, 32.0, 8.0, 1.2, if focused { pal.primary } else { pal.border });
            let val = &vm.fields[i];
            let display = if matches!(vm.form, FormKind::BackupExport | FormKind::BackupImport) && i == 0 || (vm.form == FormKind::AddAiAccount && i == 2) {
                "*".repeat(val.chars().count())
            } else {
                val.clone()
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
        let fg = if primary { Rgba::hex(0xFFFFFF, 255) } else { pal.text_primary };
        c.fill_rrect(x, y, w, h, 8.0, bg);
        if !primary {
            c.stroke_rrect(x, y, w, h, 8.0, 1.0, if hov { pal.border_strong } else { pal.border });
        }
        c.draw_text_centered(&mut self.fonts, label, x + w * 0.5, y + h * 0.5 + 3.8, FontFace::InterSemi, 11.0, fg);
        hits.push(ConsoleHit { x, y, w, h, action });
    }
}

fn point_in(pt: Option<(f32, f32)>, x: f32, y: f32, w: f32, h: f32) -> bool {
    match pt {
        Some((px, py)) => px >= x && px <= x + w && py >= y && py <= y + h,
        None => false,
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

    for (tab, file) in [
        (ConsoleTab::Dashboard, "11-console-dashboard.png"),
        (ConsoleTab::Finance, "12-console-finance.png"),
        (ConsoleTab::AiTokens, "13-console-ai-tokens.png"),
        (ConsoleTab::Sync, "14-console-sync-qr.png"),
        (ConsoleTab::Settings, "21-console-settings.png"),
    ] {
        vm.tab = tab;
        renderer.render_to_bgra(&vm, lw, lh, dpi, &mut bgra, fb_w, fb_h, &mut hits);
        crate::gfx::copy_premul_bgra_to_straight_rgba(&bgra, &mut rgba);
        image::save_buffer(out_dir.join(file), &rgba, fb_w, fb_h, image::ColorType::Rgba8)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
