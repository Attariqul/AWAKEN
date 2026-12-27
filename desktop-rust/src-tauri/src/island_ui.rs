use crate::app_core::IslandSettings;
use crate::events::ConsoleTab;
use crate::gfx::{
    copy_premul_rgba_to_bgra, date_label_id, format_compact_rupiah, format_usd, hhmm_now,
    hhmmss_now, provider_color, provider_short_label, today_weekday_1_7, weekday_short_id, Canvas,
    FontBook, FontFace, IconKind, Rgba, ThemePalette,
};
use crate::models::{
    AiAccountWithLatest, Alarm, AppSnapshot, IslandNotificationItem, MediaPrivacyStatus,
    NotchToastPayload, ScheduleItem,
};
use crate::win_sys::MemoryMetrics;
use tiny_skia::Pixmap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasMode {
    Compact,
    Toast,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IslandTab {
    Overview = 0,
    Notifications = 1,
    Upcoming = 2,
    QuickSettings = 3,
}

impl IslandTab {
    pub const ALL: [IslandTab; 4] = [
        IslandTab::Overview,
        IslandTab::Notifications,
        IslandTab::Upcoming,
        IslandTab::QuickSettings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            IslandTab::Overview => "Ikhtisar",
            IslandTab::Notifications => "Notifikasi",
            IslandTab::Upcoming => "Mendatang",
            IslandTab::QuickSettings => "Cepat",
        }
    }

    pub fn next(self, dir: i32) -> IslandTab {
        let len = Self::ALL.len() as i32;
        let idx = (self as i32 + dir).rem_euclid(len) as usize;
        Self::ALL[idx]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IslandAction {
    SelectTab(IslandTab),
    Expand,
    Collapse,
    OpenConsole(Option<ConsoleTab>),
    ToggleMicMute,
    DismissAlarm { mark_habit: bool },
    SnoozeAlarm,
    ToastPrev,
    ToastNext,
    ToastDismiss,
    ToastJump(Option<IslandTab>, Option<ConsoleTab>),
    LogHabitDone(String),
    MarkAllRead,
    DismissNotif(String),
    ClearNotifs,
    ToggleNotchMode,
    CycleMonitorMode,
    ToggleTheme,
    ToggleFullscreenHide,
    ToggleAutostart,
    SyncNow,
    Quit,
}

#[derive(Clone, Debug)]
pub struct HitRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: IslandAction,
}

#[derive(Clone, Debug)]
pub struct IslandViewModel {
    pub snapshot: Option<AppSnapshot>,
    pub notifications: Vec<IslandNotificationItem>,
    pub toast_queue: Vec<NotchToastPayload>,
    pub toast_idx: usize,
    pub toast_progress: f32,
    pub toast_paused: bool,
    pub active_alarm: Option<Alarm>,
    pub privacy: MediaPrivacyStatus,
    pub settings: IslandSettings,
    pub memory: MemoryMetrics,
    pub clock_hhmm: String,
    pub clock_hhmmss: String,
    pub date_label: String,
    pub ultra_mini: bool,
    pub hovered: bool,
    pub expanded: bool,
    pub active_tab: IslandTab,
    pub scroll_y: f32,
    pub hover_pos: Option<(f32, f32)>,
    pub cur_w: f32,
    pub cur_h: f32,
    pub cur_r: f32,
    pub anim_phase: f32,
}

impl Default for IslandViewModel {
    fn default() -> Self {
        Self::new(IslandSettings::default())
    }
}

impl IslandViewModel {
    pub fn new(settings: IslandSettings) -> Self {
        let mut vm = Self {
            snapshot: None,
            notifications: Vec::new(),
            toast_queue: Vec::new(),
            toast_idx: 0,
            toast_progress: 1.0,
            toast_paused: false,
            active_alarm: None,
            privacy: MediaPrivacyStatus::default(),
            settings,
            memory: MemoryMetrics::default(),
            clock_hhmm: hhmm_now(),
            clock_hhmmss: hhmmss_now(),
            date_label: date_label_id(),
            ultra_mini: false,
            hovered: false,
            expanded: false,
            active_tab: IslandTab::Overview,
            scroll_y: 0.0,
            hover_pos: None,
            cur_w: 284.0,
            cur_h: 36.0,
            cur_r: 18.0,
            anim_phase: 0.0,
        };
        let (w, h, r) = vm.target_geometry();
        vm.cur_w = w;
        vm.cur_h = h;
        vm.cur_r = r;
        vm
    }

    pub fn refresh_clock(&mut self) {
        self.clock_hhmm = hhmm_now();
        self.clock_hhmmss = hhmmss_now();
        self.date_label = date_label_id();
    }

    pub fn active_toast(&self) -> Option<&NotchToastPayload> {
        if self.toast_queue.is_empty() {
            None
        } else {
            self.toast_queue
                .get(self.toast_idx.min(self.toast_queue.len() - 1))
        }
    }

    pub fn unread_count(&self) -> usize {
        self.notifications.iter().filter(|n| !n.is_read).count()
    }

    pub fn primary_ai_account(&self) -> Option<&AiAccountWithLatest> {
        let snap = self.snapshot.as_ref()?;
        snap.ai_accounts
            .iter()
            .filter(|a| a.account.enabled)
            .min_by(|a, b| {
                let pa = a
                    .latest
                    .as_ref()
                    .and_then(|l| l.remaining_pct)
                    .unwrap_or(999.0);
                let pb = b
                    .latest
                    .as_ref()
                    .and_then(|l| l.remaining_pct)
                    .unwrap_or(999.0);
                pa.partial_cmp(&pb).unwrap_or(std::cmp::Ordering::Equal)
            })
            .or_else(|| snap.ai_accounts.first())
    }

    pub fn next_schedule_today(&self) -> Option<&ScheduleItem> {
        let snap = self.snapshot.as_ref()?;
        let wd = today_weekday_1_7();
        let now_hhmm = self.clock_hhmm.as_str();
        snap.schedule_items
            .iter()
            .filter(|s| {
                s.deleted_at.is_none() && s.day_of_week == wd && s.end_time.as_str() >= now_hhmm
            })
            .min_by(|a, b| a.start_time.cmp(&b.start_time))
    }

    pub fn target_geometry(&self) -> (f32, f32, f32) {
        if self.active_alarm.is_some() {
            (414.0, 128.0, 26.0)
        } else if self.expanded {
            (544.0, 346.0, 26.0)
        } else if self.active_toast().is_some() {
            (396.0, 118.0, 24.0)
        } else if self.hovered {
            (360.0, 76.0, 22.0)
        } else if self.ultra_mini {
            (78.0, 9.0, 4.5)
        } else {
            (284.0, 36.0, 18.0)
        }
    }

    pub fn canvas_mode(&self) -> CanvasMode {
        if self.expanded || self.cur_h > 145.0 {
            CanvasMode::Full
        } else if self.active_alarm.is_some()
            || self.active_toast().is_some()
            || self.hovered
            || self.cur_h > 50.0
        {
            CanvasMode::Toast
        } else {
            CanvasMode::Compact
        }
    }

    pub fn canvas_logical_size(mode: CanvasMode) -> (f32, f32) {
        match mode {
            CanvasMode::Compact => (440.0, 56.0),
            CanvasMode::Toast => (480.0, 152.0),
            CanvasMode::Full => (600.0, 380.0),
        }
    }

    pub fn is_animating(&self) -> bool {
        let (tw, th, tr) = self.target_geometry();
        (self.cur_w - tw).abs() > 0.35
            || (self.cur_h - th).abs() > 0.35
            || (self.cur_r - tr).abs() > 0.35
            || self.active_alarm.is_some()
            || (!self.toast_paused && self.active_toast().is_some())
    }

    pub fn step_animation(&mut self, dt_sec: f32) {
        let dt = dt_sec.clamp(0.001, 0.05);
        let (tw, th, tr) = self.target_geometry();
        let k = 1.0 - (-18.0 * dt).exp();
        self.cur_w += (tw - self.cur_w) * k;
        self.cur_h += (th - self.cur_h) * k;
        self.cur_r += (tr - self.cur_r) * k;
        if (self.cur_w - tw).abs() <= 0.35 {
            self.cur_w = tw;
        }
        if (self.cur_h - th).abs() <= 0.35 {
            self.cur_h = th;
        }
        if (self.cur_r - tr).abs() <= 0.35 {
            self.cur_r = tr;
        }
        self.anim_phase = (self.anim_phase + dt * 5.0) % (std::f32::consts::TAU * 10.0);
        if self.active_alarm.is_none()
            && !self.expanded
            && !self.toast_paused
            && !self.toast_queue.is_empty()
        {
            self.toast_progress -= dt / 5.0;
            if self.toast_progress <= 0.0 {
                self.advance_or_dismiss_toast();
            }
        }
    }

    pub fn push_toast(&mut self, toast: NotchToastPayload) {
        self.toast_queue.push(toast);
        if self.toast_queue.len() > 10 {
            self.toast_queue.remove(0);
            if self.toast_idx > 0 {
                self.toast_idx -= 1;
            }
        }
        if self.toast_queue.len() == 1 {
            self.toast_idx = 0;
            self.toast_progress = 1.0;
        }
    }

    pub fn advance_or_dismiss_toast(&mut self) {
        if self.toast_queue.is_empty() {
            return;
        }
        let idx = self.toast_idx.min(self.toast_queue.len() - 1);
        self.toast_queue.remove(idx);
        if self.toast_queue.is_empty() {
            self.toast_idx = 0;
            self.toast_progress = 1.0;
        } else {
            self.toast_idx = idx.min(self.toast_queue.len() - 1);
            self.toast_progress = 1.0;
        }
    }

    pub fn capsule_bounds(&self, mode: CanvasMode) -> (f32, f32, f32, f32) {
        let (cw, ch) = Self::canvas_logical_size(mode);
        let w = self.cur_w.clamp(48.0, cw - 28.0);
        let h = self.cur_h.clamp(8.0, ch - 10.0);
        let x = (cw - w) * 0.5;
        let y = if self.settings.notch_mode { 0.0 } else { 6.0 };
        (x, y, w, h)
    }

    pub fn interactive_bounds(&self, mode: CanvasMode) -> (f32, f32, f32, f32) {
        let (x, y, w, h) = self.capsule_bounds(mode);
        let mut right = x + w;
        if self.privacy.mic_active {
            right += 34.0;
        }
        if self.privacy.camera_active {
            right += 34.0;
        }
        let ear = if self.settings.notch_mode { 10.0 } else { 0.0 };
        (x - ear, y, right - (x - ear), h)
    }
}

pub struct IslandRenderer {
    pub fonts: FontBook,
    pixmap: Option<Pixmap>,
}

impl Default for IslandRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl IslandRenderer {
    pub fn new() -> Self {
        Self {
            fonts: FontBook::new(),
            pixmap: None,
        }
    }

    pub fn release_surface(&mut self) {
        self.pixmap = None;
        self.fonts.clear_cache();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_to_bgra(
        &mut self,
        vm: &IslandViewModel,
        dpi: f32,
        mode: CanvasMode,
        dst_bgra: &mut [u8],
        fb_w: u32,
        fb_h: u32,
        hits: &mut Vec<HitRect>,
    ) {
        hits.clear();
        if fb_w < 8 || fb_h < 8 {
            return;
        }
        let need_new = self
            .pixmap
            .as_ref()
            .map(|p| p.width() != fb_w || p.height() != fb_h)
            .unwrap_or(true);
        let mut pm = if need_new {
            match Pixmap::new(fb_w, fb_h) {
                Some(p) => p,
                None => return,
            }
        } else {
            self.pixmap.take().unwrap()
        };
        pm.fill(tiny_skia::Color::TRANSPARENT);

        let pal = ThemePalette::from_mode(&vm.settings.theme_mode);
        let (x, y, w, h) = vm.capsule_bounds(mode);
        let r = vm.cur_r.min(h * 0.5).min(w * 0.5);
        let mut c = Canvas::new(&mut pm, dpi);

        let border_col = if vm.active_alarm.is_some() {
            let pulse = vm.anim_phase.sin() * 0.5 + 0.5;
            Rgba::hex(0xF59E0B, (150.0 + pulse * 100.0) as u8)
        } else {
            pal.notch_border
        };
        let border_w = if vm.active_alarm.is_some() { 1.8 } else { 1.0 };

        if vm.settings.notch_mode {
            let ear = (h * 0.28).clamp(4.0, 12.0);
            for (expand, alpha) in [(3.5f32, 16u8), (2.0, 26), (0.8, 34)] {
                c.fill_notch(x - expand, w + expand * 2.0, h + expand * 1.4, r + expand * 0.7, ear, Rgba::new(0, 0, 0, alpha));
            }
            c.fill_notch(x, w, h, r, ear, pal.notch_bg);
            c.stroke_notch(x, w, h, r, ear, border_w, border_col);
        } else {
            for (expand, alpha) in [(4.0f32, 14u8), (2.2, 24), (0.8, 32)] {
                c.fill_rrect(x - expand, y + expand * 0.5, w + expand * 2.0, h + expand * 1.2, r + expand * 0.7, Rgba::new(0, 0, 0, alpha));
            }
            c.fill_rrect(x, y, w, h, r, pal.notch_bg);
            c.stroke_rrect(x, y, w, h, r, border_w, border_col);
        }

        if !vm.expanded && w >= 60.0 {
            self.draw_privacy_satellites(&mut c, vm, x + w, y, h, hits);
        }

        if vm.active_alarm.is_some() && w >= 300.0 && h >= 92.0 {
            self.draw_alarm_alert(&mut c, vm, &pal, x, y, w, h, hits);
        } else if vm.expanded && w >= 420.0 && h >= 240.0 {
            self.draw_expanded(&mut c, vm, &pal, x, y, w, h, hits);
        } else if vm.active_toast().is_some() && w >= 280.0 && h >= 86.0 {
            self.draw_toast(&mut c, vm, &pal, x, y, w, h, hits);
        } else if vm.hovered && w >= 280.0 && h >= 58.0 {
            self.draw_peek(&mut c, vm, &pal, x, y, w, h, hits);
        } else if h <= 16.0 || vm.ultra_mini {
            self.draw_ultra_mini(&mut c, vm, x, y, w, h);
        } else if w >= 180.0 && h >= 26.0 {
            self.draw_compact(&mut c, vm, &pal, x, y, w, h, hits);
        }

        copy_premul_rgba_to_bgra(pm.data(), dst_bgra);
        self.pixmap = Some(pm);
    }

    fn draw_privacy_satellites(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        capsule_right: f32,
        capsule_y: f32,
        capsule_h: f32,
        hits: &mut Vec<HitRect>,
    ) {
        let sat_sz = 26.0f32.min(capsule_h.max(20.0));
        let mut sx = capsule_right + 8.0;
        let sy = capsule_y + (capsule_h.min(36.0) - sat_sz) * 0.5;
        if vm.privacy.mic_active {
            let bg = if vm.privacy.mic_muted {
                Rgba::hex(0x451A1A, 240)
            } else {
                Rgba::hex(0x0B1F16, 240)
            };
            let fg = if vm.privacy.mic_muted {
                Rgba::hex(0xF87171, 255)
            } else {
                Rgba::hex(0x34D399, 255)
            };
            c.fill_circle(sx + sat_sz * 0.5, sy + sat_sz * 0.5, sat_sz * 0.5, bg);
            c.stroke_circle(
                sx + sat_sz * 0.5,
                sy + sat_sz * 0.5,
                sat_sz * 0.5,
                1.0,
                fg.with_alpha(170),
            );
            c.draw_icon(
                if vm.privacy.mic_muted {
                    IconKind::MicOff
                } else {
                    IconKind::Mic
                },
                sx + sat_sz * 0.5,
                sy + sat_sz * 0.5,
                13.0,
                fg,
            );
            hits.push(HitRect {
                x: sx,
                y: sy,
                w: sat_sz,
                h: sat_sz,
                action: IslandAction::ToggleMicMute,
            });
            sx += sat_sz + 6.0;
        }
        if vm.privacy.camera_active {
            let bg = Rgba::hex(0x0B1F16, 240);
            let fg = Rgba::hex(0x10B981, 255);
            c.fill_circle(sx + sat_sz * 0.5, sy + sat_sz * 0.5, sat_sz * 0.5, bg);
            c.stroke_circle(
                sx + sat_sz * 0.5,
                sy + sat_sz * 0.5,
                sat_sz * 0.5,
                1.0,
                fg.with_alpha(180),
            );
            c.draw_icon(
                IconKind::Camera,
                sx + sat_sz * 0.5,
                sy + sat_sz * 0.5,
                13.0,
                fg,
            );
        }
    }

    fn draw_ultra_mini(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    ) {
        let cy = y + h * 0.5;
        let dot_col = if vm.active_alarm.is_some() {
            Rgba::hex(0xF59E0B, 255)
        } else if vm.unread_count() > 0 {
            Rgba::hex(0x3B82F6, 255)
        } else if let Some(ai) = vm.primary_ai_account() {
            provider_color(&ai.account.provider)
        } else {
            Rgba::hex(0x475569, 200)
        };
        c.fill_circle(x + w * 0.5, cy, 2.3, dot_col);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_compact(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        _pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        hits: &mut Vec<HitRect>,
    ) {
        let cy = y + h * 0.5;
        let text_base = cy + 4.3;

        c.draw_text(
            &mut self.fonts,
            &vm.clock_hhmm,
            x + 15.0,
            text_base,
            FontFace::GeistSemi,
            12.5,
            Rgba::hex(0xF8FAFC, 255),
        );

        let cx = x + w * 0.5;
        if let Some(ai) = vm.primary_ai_account() {
            let pct_text = ai
                .latest
                .as_ref()
                .and_then(|l| l.remaining_pct)
                .map(|p| format!("{:.0}%", p.clamp(0.0, 100.0)))
                .unwrap_or_else(|| "AI".to_string());
            let pct_w = self.fonts.measure(&pct_text, FontFace::InterSemi, 11.5);
            let group_w = 22.0 + pct_w;
            let gx = cx - group_w * 0.5;
            c.draw_ai_provider_icon(&ai.account.provider, gx + 6.5, cy, 12.0, true);
            c.draw_text(
                &mut self.fonts,
                &pct_text,
                gx + 22.0,
                text_base - 0.3,
                FontFace::InterSemi,
                11.5,
                provider_color(&ai.account.provider),
            );
        } else {
            c.draw_icon(IconKind::Sparkles, cx, cy, 12.0, Rgba::hex(0x60A5FA, 210));
        }

        let unread = vm.unread_count();
        if unread > 0 {
            let badge = if unread > 9 {
                "9+".into()
            } else {
                unread.to_string()
            };
            let bw = self.fonts.measure(&badge, FontFace::InterBold, 10.0) + 11.0;
            let bx = x + w - 12.0 - bw;
            c.fill_rrect(bx, cy - 8.5, bw, 17.0, 8.5, Rgba::hex(0x2563EB, 255));
            c.draw_text_centered(
                &mut self.fonts,
                &badge,
                bx + bw * 0.5,
                cy + 3.5,
                FontFace::InterBold,
                10.0,
                Rgba::hex(0xFFFFFF, 255),
            );
        } else if let Some(next_s) = vm.next_schedule_today() {
            let tw = self
                .fonts
                .measure(&next_s.start_time, FontFace::InterMed, 11.0);
            c.draw_text(
                &mut self.fonts,
                &next_s.start_time,
                x + w - 14.0 - tw,
                text_base - 0.4,
                FontFace::InterMed,
                11.0,
                Rgba::hex(0xCBD5E1, 255),
            );
        } else {
            c.fill_circle(x + w - 16.0, cy, 3.0, Rgba::hex(0x10B981, 220));
        }

        hits.push(HitRect {
            x,
            y,
            w,
            h,
            action: IslandAction::Expand,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_peek(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        _pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        hits: &mut Vec<HitRect>,
    ) {
        c.draw_text(
            &mut self.fonts,
            &vm.date_label,
            x + 18.0,
            y + 24.0,
            FontFace::InterSemi,
            11.5,
            Rgba::hex(0x94A3B8, 255),
        );
        c.draw_text(
            &mut self.fonts,
            &vm.clock_hhmmss,
            x + 18.0,
            y + 49.0,
            FontFace::GeistSemi,
            20.0,
            Rgba::hex(0xF8FAFC, 255),
        );

        let info_x = x + 132.0;
        let max_info_w = (w - 132.0 - 78.0).max(60.0);
        if let Some(sched) = vm.next_schedule_today() {
            c.draw_text_ellipsized(
                &mut self.fonts,
                &format!("{} · {}", sched.start_time, sched.title),
                info_x,
                y + 28.0,
                FontFace::InterSemi,
                11.5,
                max_info_w,
                Rgba::hex(0xE2E8F0, 255),
            );
        } else if let Some(ref snap) = vm.snapshot {
            c.draw_text_ellipsized(
                &mut self.fonts,
                &format!("Saldo {}", format_compact_rupiah(snap.cash_flow.total_balance)),
                info_x,
                y + 28.0,
                FontFace::InterSemi,
                11.5,
                max_info_w,
                Rgba::hex(0x34D399, 255),
            );
        }

        if let Some(ai) = vm.primary_ai_account() {
            let pct = ai
                .latest
                .as_ref()
                .and_then(|l| l.remaining_pct)
                .map(|p| format!("{:.0}%", p.clamp(0.0, 100.0)))
                .unwrap_or_else(|| "Aktif".into());
            c.draw_ai_provider_icon(&ai.account.provider, info_x + 6.0, y + 46.0, 11.5, true);
            c.draw_text_ellipsized(
                &mut self.fonts,
                &format!("{} · {pct}", ai.account.label),
                info_x + 17.0,
                y + 50.0,
                FontFace::InterMed,
                10.5,
                max_info_w - 18.0,
                Rgba::hex(0xCBD5E1, 255),
            );
        } else {
            c.draw_text(
                &mut self.fonts,
                "Klik untuk buka Hub",
                info_x,
                y + 50.0,
                FontFace::InterReg,
                10.5,
                Rgba::hex(0x64748B, 255),
            );
        }

        let btn_y = y + (h - 26.0) * 0.5;
        let console_x = x + w - 38.0;
        let expand_x = console_x - 32.0;

        self.draw_icon_btn(
            c,
            vm.hover_pos,
            expand_x,
            btn_y,
            26.0,
            IconKind::Plus,
            Rgba::hex(0x1E293B, 230),
            Rgba::hex(0xF8FAFC, 255),
        );
        hits.push(HitRect {
            x: expand_x,
            y: btn_y,
            w: 26.0,
            h: 26.0,
            action: IslandAction::Expand,
        });

        self.draw_icon_btn(
            c,
            vm.hover_pos,
            console_x,
            btn_y,
            26.0,
            IconKind::Expand,
            Rgba::hex(0x1E3A8A, 230),
            Rgba::hex(0x93C5FD, 255),
        );
        hits.push(HitRect {
            x: console_x,
            y: btn_y,
            w: 26.0,
            h: 26.0,
            action: IslandAction::OpenConsole(None),
        });

        hits.push(HitRect {
            x,
            y,
            w: w - 76.0,
            h,
            action: IslandAction::Expand,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_toast(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        _pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        hits: &mut Vec<HitRect>,
    ) {
        let Some(toast) = vm.active_toast() else {
            return;
        };
        let pad = 16.0;
        c.fill_circle(x + pad + 5.0, y + 21.0, 4.5, Rgba::hex(0x3B82F6, 255));
        c.draw_text_ellipsized(
            &mut self.fonts,
            &toast.app_name,
            x + pad + 15.0,
            y + 25.0,
            FontFace::InterSemi,
            11.0,
            w - 130.0,
            Rgba::hex(0x93C5FD, 255),
        );

        let mut rx = x + w - pad - 20.0;
        self.draw_icon_btn(
            c,
            vm.hover_pos,
            rx,
            y + 11.0,
            20.0,
            IconKind::Close,
            Rgba::hex(0x1E293B, 220),
            Rgba::hex(0xCBD5E1, 255),
        );
        hits.push(HitRect {
            x: rx,
            y: y + 11.0,
            w: 20.0,
            h: 20.0,
            action: IslandAction::ToastDismiss,
        });

        if vm.toast_queue.len() > 1 {
            rx -= 24.0;
            self.draw_icon_btn(
                c,
                vm.hover_pos,
                rx,
                y + 11.0,
                20.0,
                IconKind::ChevronRight,
                Rgba::hex(0x1E293B, 220),
                Rgba::hex(0xE2E8F0, 255),
            );
            hits.push(HitRect {
                x: rx,
                y: y + 11.0,
                w: 20.0,
                h: 20.0,
                action: IslandAction::ToastNext,
            });
            let pos_lbl = format!("{}/{}", vm.toast_idx + 1, vm.toast_queue.len());
            let pw = self.fonts.measure(&pos_lbl, FontFace::InterMed, 10.0);
            rx -= pw + 8.0;
            c.draw_text(
                &mut self.fonts,
                &pos_lbl,
                rx + 3.0,
                y + 24.5,
                FontFace::InterMed,
                10.0,
                Rgba::hex(0x94A3B8, 255),
            );
            rx -= 24.0;
            self.draw_icon_btn(
                c,
                vm.hover_pos,
                rx,
                y + 11.0,
                20.0,
                IconKind::ChevronLeft,
                Rgba::hex(0x1E293B, 220),
                Rgba::hex(0xE2E8F0, 255),
            );
            hits.push(HitRect {
                x: rx,
                y: y + 11.0,
                w: 20.0,
                h: 20.0,
                action: IslandAction::ToastPrev,
            });
        }

        c.draw_text_ellipsized(
            &mut self.fonts,
            &toast.title,
            x + pad,
            y + 46.0,
            FontFace::InterSemi,
            13.0,
            w - pad * 2.0,
            Rgba::hex(0xF8FAFC, 255),
        );
        c.draw_text_ellipsized(
            &mut self.fonts,
            &toast.body,
            x + pad,
            y + 65.0,
            FontFace::InterReg,
            11.5,
            w - pad * 2.0,
            Rgba::hex(0xCBD5E1, 255),
        );

        let by = y + 78.0;
        let jumps: [(&str, Option<IslandTab>, Option<ConsoleTab>); 4] = [
            ("Notifikasi", Some(IslandTab::Notifications), None),
            ("Ikhtisar", Some(IslandTab::Overview), None),
            ("Mendatang", Some(IslandTab::Upcoming), None),
            ("Filter", None, Some(ConsoleTab::Notifications)),
        ];
        let mut bx = x + pad;
        for (lbl, tab, console) in jumps {
            let bw = self.fonts.measure(lbl, FontFace::InterMed, 10.0) + 18.0;
            let hov = point_in(vm.hover_pos, bx, by, bw, 22.0);
            c.fill_rrect(
                bx,
                by,
                bw,
                22.0,
                8.0,
                if hov {
                    Rgba::hex(0x2563EB, 220)
                } else {
                    Rgba::hex(0x1E293B, 210)
                },
            );
            c.draw_text_centered(
                &mut self.fonts,
                lbl,
                bx + bw * 0.5,
                by + 14.5,
                FontFace::InterMed,
                10.0,
                Rgba::hex(0xE2E8F0, 255),
            );
            hits.push(HitRect {
                x: bx,
                y: by,
                w: bw,
                h: 22.0,
                action: IslandAction::ToastJump(tab, console),
            });
            bx += bw + 6.0;
        }

        let bar_w = (w - pad * 2.0).max(10.0);
        c.fill_rrect(x + pad, y + h - 9.0, bar_w, 3.0, 1.5, Rgba::hex(0x1E293B, 220));
        c.fill_rrect(
            x + pad,
            y + h - 9.0,
            bar_w * vm.toast_progress.clamp(0.0, 1.0),
            3.0,
            1.5,
            if vm.toast_paused {
                Rgba::hex(0xF59E0B, 255)
            } else {
                Rgba::hex(0x3B82F6, 255)
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_alarm_alert(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        _pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        _h: f32,
        hits: &mut Vec<HitRect>,
    ) {
        let Some(alarm) = vm.active_alarm.as_ref() else {
            return;
        };
        let pad = 18.0;
        let wave_x = x + pad;
        for i in 0..5 {
            let phase = vm.anim_phase * 2.2 + i as f32 * 0.9;
            let bar_h = 8.0 + (phase.sin() * 0.5 + 0.5) * 18.0;
            c.fill_rrect(
                wave_x + i as f32 * 6.0,
                y + 34.0 - bar_h * 0.5,
                4.0,
                bar_h,
                2.0,
                Rgba::hex(0xF59E0B, 255),
            );
        }

        c.draw_text_ellipsized(
            &mut self.fonts,
            &alarm.title,
            x + pad + 42.0,
            y + 30.0,
            FontFace::InterBold,
            15.0,
            w - 140.0,
            Rgba::hex(0xFEF3C7, 255),
        );
        c.draw_text(
            &mut self.fonts,
            &format!("{} · Alarm Berdering", alarm.time_hhmm),
            x + pad + 42.0,
            y + 49.0,
            FontFace::InterMed,
            11.0,
            Rgba::hex(0xFBBF24, 235),
        );

        let by = y + 72.0;
        let bh = 36.0;
        let has_habit = alarm
            .linked_habit_id
            .as_deref()
            .is_some_and(|s| !s.is_empty());
        let gap = 8.0;
        let n_btns = if has_habit { 3.0 } else { 2.0 };
        let bw = (w - pad * 2.0 - gap * (n_btns - 1.0)) / n_btns;

        let x0 = x + pad;
        c.fill_rrect(x0, by, bw, bh, 12.0, Rgba::hex(0xDC2626, 255));
        c.draw_text_centered(
            &mut self.fonts,
            "Matikan",
            x0 + bw * 0.5,
            by + 22.0,
            FontFace::InterSemi,
            12.0,
            Rgba::hex(0xFFFFFF, 255),
        );
        hits.push(HitRect {
            x: x0,
            y: by,
            w: bw,
            h: bh,
            action: IslandAction::DismissAlarm { mark_habit: false },
        });

        let x1 = x0 + bw + gap;
        c.fill_rrect(x1, by, bw, bh, 12.0, Rgba::hex(0x1E293B, 255));
        c.stroke_rrect(x1, by, bw, bh, 12.0, 1.0, Rgba::hex(0x475569, 255));
        c.draw_text_centered(
            &mut self.fonts,
            &format!("Tunda {}m", alarm.snooze_min),
            x1 + bw * 0.5,
            by + 22.0,
            FontFace::InterSemi,
            12.0,
            Rgba::hex(0xF8FAFC, 255),
        );
        hits.push(HitRect {
            x: x1,
            y: by,
            w: bw,
            h: bh,
            action: IslandAction::SnoozeAlarm,
        });

        if has_habit {
            let x2 = x1 + bw + gap;
            c.fill_rrect(x2, by, bw, bh, 12.0, Rgba::hex(0x059669, 255));
            c.draw_text_centered(
                &mut self.fonts,
                "+ Habit Selesai",
                x2 + bw * 0.5,
                by + 22.0,
                FontFace::InterSemi,
                11.5,
                Rgba::hex(0xFFFFFF, 255),
            );
            hits.push(HitRect {
                x: x2,
                y: by,
                w: bw,
                h: bh,
                action: IslandAction::DismissAlarm { mark_habit: true },
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_expanded(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        _pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        hits: &mut Vec<HitRect>,
    ) {
        let pad = 16.0;
        let top_y = y + 12.0;

        let mut tx = x + pad;
        let unread = vm.unread_count();
        for tab in IslandTab::ALL {
            let active = tab == vm.active_tab;
            let lbl = tab.label();
            let extra = if tab == IslandTab::Notifications && unread > 0 {
                16.0
            } else {
                0.0
            };
            let tw = self.fonts.measure(lbl, FontFace::InterSemi, 11.0) + 20.0 + extra;
            let hov = point_in(vm.hover_pos, tx, top_y, tw, 26.0);
            let bg = if active {
                Rgba::hex(0x2563EB, 240)
            } else if hov {
                Rgba::hex(0x1E293B, 235)
            } else {
                Rgba::hex(0x131C31, 200)
            };
            c.fill_rrect(tx, top_y, tw, 26.0, 9.0, bg);
            c.draw_text(
                &mut self.fonts,
                lbl,
                tx + 10.0,
                top_y + 17.0,
                FontFace::InterSemi,
                11.0,
                if active {
                    Rgba::hex(0xFFFFFF, 255)
                } else {
                    Rgba::hex(0xCBD5E1, 255)
                },
            );
            if tab == IslandTab::Notifications && unread > 0 {
                c.fill_circle(tx + tw - 11.0, top_y + 13.0, 5.5, Rgba::hex(0xEF4444, 255));
                c.draw_text_centered(
                    &mut self.fonts,
                    &unread.min(9).to_string(),
                    tx + tw - 11.0,
                    top_y + 16.2,
                    FontFace::InterBold,
                    8.5,
                    Rgba::hex(0xFFFFFF, 255),
                );
            }
            hits.push(HitRect {
                x: tx,
                y: top_y,
                w: tw,
                h: 26.0,
                action: IslandAction::SelectTab(tab),
            });
            tx += tw + 6.0;
        }

        let col_x = x + w - pad - 26.0;
        self.draw_icon_btn(
            c,
            vm.hover_pos,
            col_x,
            top_y,
            26.0,
            IconKind::ChevronUp,
            Rgba::hex(0x1E293B, 220),
            Rgba::hex(0xE2E8F0, 255),
        );
        hits.push(HitRect {
            x: col_x,
            y: top_y,
            w: 26.0,
            h: 26.0,
            action: IslandAction::Collapse,
        });

        let con_x = col_x - 32.0;
        self.draw_icon_btn(
            c,
            vm.hover_pos,
            con_x,
            top_y,
            26.0,
            IconKind::Expand,
            Rgba::hex(0x1E3A8A, 230),
            Rgba::hex(0x93C5FD, 255),
        );
        hits.push(HitRect {
            x: con_x,
            y: top_y,
            w: 26.0,
            h: 26.0,
            action: IslandAction::OpenConsole(None),
        });

        c.draw_line(
            x + pad,
            top_y + 34.0,
            x + w - pad,
            top_y + 34.0,
            1.0,
            Rgba::hex(0x1E293B, 255),
        );

        let cx = x + pad;
        let cy = top_y + 44.0;
        let cw = w - pad * 2.0;
        let ch = h - (cy - y) - 14.0;

        match vm.active_tab {
            IslandTab::Overview => self.draw_tab_overview(c, vm, cx, cy, cw, ch, hits),
            IslandTab::Notifications => self.draw_tab_notifications(c, vm, cx, cy, cw, ch, hits),
            IslandTab::Upcoming => self.draw_tab_upcoming(c, vm, cx, cy, cw, ch, hits),
            IslandTab::QuickSettings => self.draw_tab_quick_settings(c, vm, cx, cy, cw, ch, hits),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_overview(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        x: f32,
        y: f32,
        w: f32,
        _h: f32,
        hits: &mut Vec<HitRect>,
    ) {
        c.fill_rrect(x, y, w, 34.0, 10.0, Rgba::hex(0x131C31, 235));
        c.stroke_rrect(x, y, w, 34.0, 10.0, 1.0, Rgba::hex(0x26334D, 180));
        let mic_fg = if vm.privacy.mic_muted {
            Rgba::hex(0xF87171, 255)
        } else if vm.privacy.mic_active {
            Rgba::hex(0x34D399, 255)
        } else {
            Rgba::hex(0x94A3B8, 255)
        };
        c.draw_icon(
            if vm.privacy.mic_muted {
                IconKind::MicOff
            } else {
                IconKind::Mic
            },
            x + 18.0,
            y + 17.0,
            14.0,
            mic_fg,
        );
        let mic_lbl = if vm.privacy.mic_muted {
            "Mic Dibisukan"
        } else if vm.privacy.mic_active {
            "Mic Aktif"
        } else {
            "Mic Siaga"
        };
        c.draw_text(&mut self.fonts, mic_lbl, x + 31.0, y + 21.0, FontFace::InterMed, 11.0, mic_fg);
        hits.push(HitRect {
            x: x + 4.0,
            y: y + 2.0,
            w: 120.0,
            h: 30.0,
            action: IslandAction::ToggleMicMute,
        });

        let cam_fg = if vm.privacy.camera_active {
            Rgba::hex(0x34D399, 255)
        } else {
            Rgba::hex(0x94A3B8, 255)
        };
        c.draw_icon(IconKind::Camera, x + 150.0, y + 17.0, 14.0, cam_fg);
        c.draw_text(
            &mut self.fonts,
            if vm.privacy.camera_active {
                "Kamera Aktif"
            } else {
                "Kamera Off"
            },
            x + 164.0,
            y + 21.0,
            FontFace::InterMed,
            11.0,
            cam_fg,
        );
        let cw_clock = self.fonts.measure(&vm.clock_hhmmss, FontFace::GeistSemi, 11.5);
        c.draw_text(
            &mut self.fonts,
            &vm.clock_hhmmss,
            x + w - 12.0 - cw_clock,
            y + 21.0,
            FontFace::GeistSemi,
            11.5,
            Rgba::hex(0xCBD5E1, 255),
        );

        let row2_y = y + 44.0;
        let half = (w - 10.0) * 0.5;
        let card_h = 88.0;

        c.fill_rrect(x, row2_y, half, card_h, 12.0, Rgba::hex(0x131C31, 240));
        c.stroke_rrect(x, row2_y, half, card_h, 12.0, 1.0, Rgba::hex(0x26334D, 200));
        c.draw_icon(IconKind::Wallet, x + 18.0, row2_y + 18.0, 13.0, Rgba::hex(0x60A5FA, 255));
        c.draw_text(&mut self.fonts, "SALDO TOTAL", x + 31.0, row2_y + 22.0, FontFace::InterSemi, 9.5, Rgba::hex(0x94A3B8, 255));
        let (bal_str, inc_str, exp_str) = if let Some(ref s) = vm.snapshot {
            (
                format_compact_rupiah(s.cash_flow.total_balance),
                format_compact_rupiah(s.cash_flow.monthly_income),
                format_compact_rupiah(s.cash_flow.monthly_expense),
            )
        } else {
            ("Rp 0".into(), "Rp 0".into(), "Rp 0".into())
        };
        c.draw_text_ellipsized(&mut self.fonts, &bal_str, x + 12.0, row2_y + 50.0, FontFace::GeistSemi, 19.0, half - 24.0, Rgba::hex(0xF8FAFC, 255));
        c.draw_text_ellipsized(
            &mut self.fonts,
            &format!("+{inc_str}  ·  -{exp_str}"),
            x + 12.0,
            row2_y + 72.0,
            FontFace::InterMed,
            10.0,
            half - 24.0,
            Rgba::hex(0xCBD5E1, 255),
        );
        hits.push(HitRect {
            x,
            y: row2_y,
            w: half,
            h: card_h,
            action: IslandAction::OpenConsole(Some(ConsoleTab::Finance)),
        });

        let ax = x + half + 10.0;
        c.fill_rrect(ax, row2_y, half, card_h, 12.0, Rgba::hex(0x131C31, 240));
        c.stroke_rrect(ax, row2_y, half, card_h, 12.0, 1.0, Rgba::hex(0x26334D, 200));
        if let Some(ai) = vm.primary_ai_account() {
            let pcol = provider_color(&ai.account.provider);
            c.draw_ai_provider_icon(&ai.account.provider, ax + 18.0, row2_y + 18.0, 11.5, true);
            c.draw_text(
                &mut self.fonts,
                provider_short_label(&ai.account.provider),
                ax + 32.0,
                row2_y + 22.0,
                FontFace::InterSemi,
                10.0,
                pcol,
            );
            let pct = ai.latest.as_ref().and_then(|l| l.remaining_pct).unwrap_or(0.0);
            let main_val = ai
                .latest
                .as_ref()
                .and_then(|l| l.balance_usd)
                .map(|b| format_usd(Some(b)))
                .unwrap_or_else(|| format!("{pct:.0}%"));
            c.draw_text(&mut self.fonts, &main_val, ax + 12.0, row2_y + 49.0, FontFace::GeistSemi, 19.0, Rgba::hex(0xF8FAFC, 255));
            let bar_w = half - 24.0;
            c.fill_rrect(ax + 12.0, row2_y + 57.0, bar_w, 5.0, 2.5, Rgba::hex(0x1E293B, 255));
            c.fill_rrect(
                ax + 12.0,
                row2_y + 57.0,
                bar_w * (pct as f32 / 100.0).clamp(0.02, 1.0),
                5.0,
                2.5,
                pcol,
            );
            c.draw_text_ellipsized(&mut self.fonts, &ai.account.label, ax + 12.0, row2_y + 75.0, FontFace::InterMed, 9.8, bar_w, Rgba::hex(0xCBD5E1, 255));
        } else {
            c.draw_icon(IconKind::Cpu, ax + 18.0, row2_y + 18.0, 13.0, Rgba::hex(0x94A3B8, 255));
            c.draw_text(&mut self.fonts, "AI TOKEN", ax + 31.0, row2_y + 22.0, FontFace::InterSemi, 9.5, Rgba::hex(0x94A3B8, 255));
            c.draw_text(&mut self.fonts, "Belum Ada Akun", ax + 12.0, row2_y + 49.0, FontFace::InterSemi, 13.0, Rgba::hex(0xCBD5E1, 255));
            c.draw_text(&mut self.fonts, "Klik untuk tambah provider", ax + 12.0, row2_y + 68.0, FontFace::InterReg, 10.0, Rgba::hex(0x64748B, 255));
        }
        hits.push(HitRect {
            x: ax,
            y: row2_y,
            w: half,
            h: card_h,
            action: IslandAction::OpenConsole(Some(ConsoleTab::AiTokens)),
        });

        let row3_y = row2_y + card_h + 10.0;
        let row3_h = 128.0;
        c.fill_rrect(x, row3_y, half, row3_h, 12.0, Rgba::hex(0x131C31, 240));
        c.stroke_rrect(x, row3_y, half, row3_h, 12.0, 1.0, Rgba::hex(0x26334D, 200));
        c.draw_icon(IconKind::Flame, x + 18.0, row3_y + 18.0, 13.0, Rgba::hex(0xF59E0B, 255));
        c.draw_text(&mut self.fonts, "HABIT HARI INI", x + 31.0, row3_y + 22.0, FontFace::InterSemi, 9.5, Rgba::hex(0x94A3B8, 255));

        if let Some(ref snap) = vm.snapshot {
            let mut hy = row3_y + 34.0;
            if snap.habits.is_empty() {
                c.draw_text(&mut self.fonts, "Belum ada habit.", x + 12.0, hy + 16.0, FontFace::InterReg, 11.0, Rgba::hex(0x64748B, 255));
            }
            for h in snap.habits.iter().take(3) {
                let done = snap
                    .habit_streaks
                    .get(&h.id)
                    .map(|r| r.today_status == "done")
                    .unwrap_or(false);
                c.fill_rrect(
                    x + 10.0,
                    hy,
                    half - 20.0,
                    26.0,
                    7.0,
                    if done {
                        Rgba::hex(0x064E3B, 170)
                    } else {
                        Rgba::hex(0x0F172A, 220)
                    },
                );
                c.draw_text_ellipsized(
                    &mut self.fonts,
                    &h.title,
                    x + 18.0,
                    hy + 17.0,
                    FontFace::InterMed,
                    11.0,
                    half - 64.0,
                    if done {
                        Rgba::hex(0x6EE7B7, 255)
                    } else {
                        Rgba::hex(0xE2E8F0, 255)
                    },
                );
                let bx = x + half - 36.0;
                if done {
                    c.fill_rrect(bx, hy + 5.0, 18.0, 16.0, 5.0, Rgba::hex(0x059669, 255));
                    c.draw_icon(IconKind::Check, bx + 9.0, hy + 13.0, 10.5, Rgba::hex(0xFFFFFF, 255));
                } else {
                    c.stroke_rrect(bx, hy + 5.0, 18.0, 16.0, 5.0, 1.2, Rgba::hex(0x64748B, 255));
                    hits.push(HitRect {
                        x: bx,
                        y: hy + 3.0,
                        w: 22.0,
                        h: 20.0,
                        action: IslandAction::LogHabitDone(h.id.clone()),
                    });
                }
                hy += 30.0;
            }
        }

        c.fill_rrect(ax, row3_y, half, row3_h, 12.0, Rgba::hex(0x131C31, 240));
        c.stroke_rrect(ax, row3_y, half, row3_h, 12.0, 1.0, Rgba::hex(0x26334D, 200));
        c.draw_icon(IconKind::Calendar, ax + 18.0, row3_y + 18.0, 13.0, Rgba::hex(0x38BDF8, 255));
        c.draw_text(&mut self.fonts, "JADWAL HARI INI", ax + 31.0, row3_y + 22.0, FontFace::InterSemi, 9.5, Rgba::hex(0x94A3B8, 255));
        if let Some(ref snap) = vm.snapshot {
            let wd = today_weekday_1_7();
            let mut items: Vec<_> = snap
                .schedule_items
                .iter()
                .filter(|s| s.deleted_at.is_none() && s.day_of_week == wd)
                .collect();
            items.sort_by(|a, b| a.start_time.cmp(&b.start_time));
            let mut sy = row3_y + 34.0;
            if items.is_empty() {
                c.draw_text(&mut self.fonts, "Tidak ada jadwal hari ini.", ax + 12.0, sy + 16.0, FontFace::InterReg, 11.0, Rgba::hex(0x64748B, 255));
            }
            for s in items.into_iter().take(3) {
                c.fill_rrect(ax + 10.0, sy, half - 20.0, 26.0, 7.0, Rgba::hex(0x0F172A, 220));
                c.draw_text(&mut self.fonts, &s.start_time, ax + 17.0, sy + 17.0, FontFace::GeistSemi, 10.0, Rgba::hex(0x38BDF8, 255));
                c.draw_text_ellipsized(&mut self.fonts, &s.title, ax + 54.0, sy + 17.0, FontFace::InterMed, 10.5, half - 74.0, Rgba::hex(0xE2E8F0, 255));
                sy += 30.0;
            }
        }
        hits.push(HitRect {
            x: ax,
            y: row3_y,
            w: half,
            h: row3_h,
            action: IslandAction::OpenConsole(Some(ConsoleTab::Alarms)),
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_notifications(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        hits: &mut Vec<HitRect>,
    ) {
        c.draw_text(
            &mut self.fonts,
            &format!("{} notifikasi · {} belum dibaca", vm.notifications.len(), vm.unread_count()),
            x,
            y + 15.0,
            FontFace::InterMed,
            11.0,
            Rgba::hex(0x94A3B8, 255),
        );
        let clr_x = x + w - 72.0;
        c.fill_rrect(clr_x, y, 72.0, 22.0, 7.0, Rgba::hex(0x1E293B, 230));
        c.draw_text_centered(&mut self.fonts, "Bersihkan", clr_x + 36.0, y + 14.5, FontFace::InterMed, 10.0, Rgba::hex(0xCBD5E1, 255));
        hits.push(HitRect {
            x: clr_x,
            y,
            w: 72.0,
            h: 22.0,
            action: IslandAction::ClearNotifs,
        });

        let rd_x = clr_x - 86.0;
        c.fill_rrect(rd_x, y, 80.0, 22.0, 7.0, Rgba::hex(0x1E3A8A, 220));
        c.draw_text_centered(&mut self.fonts, "Tandai Baca", rd_x + 40.0, y + 14.5, FontFace::InterMed, 10.0, Rgba::hex(0x93C5FD, 255));
        hits.push(HitRect {
            x: rd_x,
            y,
            w: 80.0,
            h: 22.0,
            action: IslandAction::MarkAllRead,
        });

        let list_y = y + 30.0;
        let max_rows_h = h - 32.0;
        if vm.notifications.is_empty() {
            c.fill_rrect(x, list_y + 12.0, w, 90.0, 12.0, Rgba::hex(0x131C31, 180));
            c.draw_icon(IconKind::Bell, x + w * 0.5, list_y + 42.0, 22.0, Rgba::hex(0x475569, 255));
            c.draw_text_centered(&mut self.fonts, "Tidak ada notifikasi baru", x + w * 0.5, list_y + 72.0, FontFace::InterMed, 12.0, Rgba::hex(0x94A3B8, 255));
            return;
        }

        let start = (vm.scroll_y / 48.0).floor().max(0.0) as usize;
        let mut ry = list_y;
        for n in vm.notifications.iter().skip(start) {
            if ry + 44.0 > list_y + max_rows_h {
                break;
            }
            let bg = if n.is_read {
                Rgba::hex(0x0F172A, 210)
            } else {
                Rgba::hex(0x1B2742, 240)
            };
            c.fill_rrect(x, ry, w, 44.0, 9.0, bg);
            if !n.is_read {
                c.fill_circle(x + 10.0, ry + 22.0, 3.0, Rgba::hex(0x3B82F6, 255));
            }
            let tx = x + 20.0;
            c.draw_text_ellipsized(&mut self.fonts, &n.title, tx, ry + 18.0, FontFace::InterSemi, 11.5, w - 58.0, Rgba::hex(0xF8FAFC, 255));
            c.draw_text_ellipsized(&mut self.fonts, &n.subtitle, tx, ry + 34.0, FontFace::InterReg, 10.2, w - 58.0, Rgba::hex(0x94A3B8, 255));

            self.draw_icon_btn(
                c,
                vm.hover_pos,
                x + w - 26.0,
                ry + 12.0,
                20.0,
                IconKind::Close,
                Rgba::hex(0x1E293B, 180),
                Rgba::hex(0x94A3B8, 255),
            );
            hits.push(HitRect {
                x: x + w - 26.0,
                y: ry + 12.0,
                w: 20.0,
                h: 20.0,
                action: IslandAction::DismissNotif(n.id.clone()),
            });
            ry += 49.0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_upcoming(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        hits: &mut Vec<HitRect>,
    ) {
        let Some(ref snap) = vm.snapshot else {
            return;
        };
        let mut cy = y;
        c.draw_text(&mut self.fonts, "ALARM AKTIF", x, cy + 12.0, FontFace::InterSemi, 9.5, Rgba::hex(0x94A3B8, 255));
        cy += 18.0;
        let active_alarms: Vec<_> = snap
            .alarms
            .iter()
            .filter(|a| a.enabled && a.deleted_at.is_none())
            .collect();
        if active_alarms.is_empty() {
            c.draw_text(&mut self.fonts, "Tidak ada alarm aktif.", x, cy + 14.0, FontFace::InterReg, 11.0, Rgba::hex(0x64748B, 255));
            cy += 24.0;
        } else {
            for a in active_alarms.into_iter().take(2) {
                c.fill_rrect(x, cy, w, 30.0, 8.0, Rgba::hex(0x131C31, 235));
                c.draw_icon(IconKind::Alarm, x + 15.0, cy + 15.0, 13.0, Rgba::hex(0xF59E0B, 255));
                c.draw_text(&mut self.fonts, &a.time_hhmm, x + 28.0, cy + 19.0, FontFace::GeistSemi, 12.0, Rgba::hex(0xFEF3C7, 255));
                c.draw_text_ellipsized(&mut self.fonts, &a.title, x + 78.0, cy + 19.0, FontFace::InterMed, 11.0, w - 120.0, Rgba::hex(0xE2E8F0, 255));
                cy += 34.0;
            }
        }

        cy += 8.0;
        c.draw_text(&mut self.fonts, "AGENDA TERDEKAT", x, cy + 12.0, FontFace::InterSemi, 9.5, Rgba::hex(0x94A3B8, 255));
        cy += 18.0;
        let mut scheds: Vec<_> = snap
            .schedule_items
            .iter()
            .filter(|s| s.deleted_at.is_none())
            .collect();
        let today = today_weekday_1_7();
        scheds.sort_by_key(|s| ((s.day_of_week - today + 7) % 7, s.start_time.clone()));
        for s in scheds.into_iter().take(4) {
            if cy + 32.0 > y + h {
                break;
            }
            c.fill_rrect(x, cy, w, 28.0, 8.0, Rgba::hex(0x131C31, 235));
            c.draw_text(
                &mut self.fonts,
                &format!("{} {}", weekday_short_id(s.day_of_week), s.start_time),
                x + 12.0,
                cy + 18.0,
                FontFace::GeistSemi,
                10.5,
                Rgba::hex(0x38BDF8, 255),
            );
            c.draw_text_ellipsized(&mut self.fonts, &s.title, x + 92.0, cy + 18.0, FontFace::InterMed, 11.0, w - 106.0, Rgba::hex(0xE2E8F0, 255));
            cy += 32.0;
        }
        hits.push(HitRect {
            x,
            y,
            w,
            h,
            action: IslandAction::OpenConsole(Some(ConsoleTab::Alarms)),
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_quick_settings(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        x: f32,
        y: f32,
        w: f32,
        _h: f32,
        hits: &mut Vec<HitRect>,
    ) {
        let gap = 10.0;
        let half = (w - gap) * 0.5;
        let tiles: [(&str, &str, bool, IslandAction); 5] = [
            (
                "Bentuk Island",
                if vm.settings.notch_mode {
                    "Flush Notch (y=0)"
                } else {
                    "Dynamic Pill"
                },
                vm.settings.notch_mode,
                IslandAction::ToggleNotchMode,
            ),
            (
                "Tema Tampilan",
                if vm.settings.theme_mode == "light" {
                    "Mode Terang"
                } else {
                    "Mode Gelap"
                },
                vm.settings.theme_mode == "dark",
                IslandAction::ToggleTheme,
            ),
            (
                "Monitor Target",
                &vm.settings.monitor_mode,
                true,
                IslandAction::CycleMonitorMode,
            ),
            (
                "Fullscreen Hide",
                if vm.settings.fullscreen_auto_hide {
                    "Sembunyi Otomatis"
                } else {
                    "Selalu Tampil"
                },
                vm.settings.fullscreen_auto_hide,
                IslandAction::ToggleFullscreenHide,
            ),
            (
                "Jalankan Saat Boot",
                if vm.settings.auto_start {
                    "Aktif (HKCU Run)"
                } else {
                    "Nonaktif"
                },
                vm.settings.auto_start,
                IslandAction::ToggleAutostart,
            ),
        ];

        for (i, (title, val, on, act)) in tiles.into_iter().enumerate() {
            let col = (i % 2) as f32;
            let row = (i / 2) as f32;
            let tx = x + col * (half + gap);
            let ty = y + row * 56.0;
            let hov = point_in(vm.hover_pos, tx, ty, half, 48.0);
            c.fill_rrect(
                tx,
                ty,
                half,
                48.0,
                10.0,
                if hov {
                    Rgba::hex(0x1E293B, 250)
                } else {
                    Rgba::hex(0x131C31, 240)
                },
            );
            c.stroke_rrect(
                tx,
                ty,
                half,
                48.0,
                10.0,
                1.0,
                if on {
                    Rgba::hex(0x3B82F6, 170)
                } else {
                    Rgba::hex(0x26334D, 180)
                },
            );
            c.draw_text(&mut self.fonts, title, tx + 12.0, ty + 20.0, FontFace::InterSemi, 11.0, Rgba::hex(0xF8FAFC, 255));
            c.draw_text_ellipsized(&mut self.fonts, val, tx + 12.0, ty + 37.0, FontFace::InterReg, 10.0, half - 46.0, Rgba::hex(0x94A3B8, 255));
            c.fill_circle(
                tx + half - 18.0,
                ty + 24.0,
                5.0,
                if on {
                    Rgba::hex(0x10B981, 255)
                } else {
                    Rgba::hex(0x475569, 255)
                },
            );
            hits.push(HitRect {
                x: tx,
                y: ty,
                w: half,
                h: 48.0,
                action: act,
            });
        }

        let by = y + 186.0;
        c.fill_rrect(x, by, w, 40.0, 10.0, Rgba::hex(0x0F172A, 235));
        c.draw_text(
            &mut self.fonts,
            &format!(
                "RAM Private {:.1} MB · WS {:.1} MB · v{}",
                vm.memory.private_mb,
                vm.memory.working_set_mb,
                env!("CARGO_PKG_VERSION")
            ),
            x + 12.0,
            by + 24.0,
            FontFace::GeistSemi,
            10.5,
            Rgba::hex(0x94A3B8, 255),
        );
        let sync_x = x + w - 164.0;
        c.fill_rrect(sync_x, by + 8.0, 74.0, 24.0, 7.0, Rgba::hex(0x1E293B, 255));
        c.draw_text_centered(&mut self.fonts, "Sync LAN", sync_x + 37.0, by + 23.5, FontFace::InterSemi, 10.0, Rgba::hex(0xE2E8F0, 255));
        hits.push(HitRect {
            x: sync_x,
            y: by + 8.0,
            w: 74.0,
            h: 24.0,
            action: IslandAction::SyncNow,
        });

        let con_x = x + w - 82.0;
        c.fill_rrect(con_x, by + 8.0, 74.0, 24.0, 7.0, Rgba::hex(0x2563EB, 255));
        c.draw_text_centered(&mut self.fonts, "Console", con_x + 37.0, by + 23.5, FontFace::InterSemi, 10.0, Rgba::hex(0xFFFFFF, 255));
        hits.push(HitRect {
            x: con_x,
            y: by + 8.0,
            w: 74.0,
            h: 24.0,
            action: IslandAction::OpenConsole(None),
        });

        let qy = by + 50.0;
        c.draw_text(
            &mut self.fonts,
            "Double-click pill untuk Ultra-Mini · Esc tutup · Ctrl+Alt+W Console",
            x + 2.0,
            qy + 12.0,
            FontFace::InterReg,
            9.5,
            Rgba::hex(0x94A3B8, 255),
        );
        let qx = x + w - 54.0;
        c.draw_text(&mut self.fonts, "Keluar", qx + 8.0, qy + 12.0, FontFace::InterSemi, 10.0, Rgba::hex(0xF87171, 255));
        hits.push(HitRect {
            x: qx,
            y: qy,
            w: 54.0,
            h: 18.0,
            action: IslandAction::Quit,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_icon_btn(
        &self,
        c: &mut Canvas<'_>,
        hover: Option<(f32, f32)>,
        x: f32,
        y: f32,
        sz: f32,
        icon: IconKind,
        bg: Rgba,
        fg: Rgba,
    ) {
        let hov = point_in(hover, x, y, sz, sz);
        c.fill_rrect(
            x,
            y,
            sz,
            sz,
            sz * 0.35,
            if hov { bg.with_alpha(255) } else { bg },
        );
        c.draw_icon(icon, x + sz * 0.5, y + sz * 0.5, sz * 0.52, fg);
    }
}

fn point_in(pt: Option<(f32, f32)>, x: f32, y: f32, w: f32, h: f32) -> bool {
    match pt {
        Some((px, py)) => px >= x && px <= x + w && py >= y && py <= y + h,
        None => false,
    }
}

pub fn hit_test(hits: &[HitRect], x: f32, y: f32) -> Option<IslandAction> {
    for h in hits {
        if x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h {
            return Some(h.action.clone());
        }
    }
    None
}
