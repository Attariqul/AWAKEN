use crate::anim::{
    exp_smooth, smoothstep, Spring, ISLAND_COLLAPSE, ISLAND_EXPAND, SCROLL_SMOOTH, UI_SNAPPY,
};
use crate::app_core::IslandSettings;
use crate::events::{ConsoleTab, HudKind};
use crate::gfx::{
    copy_premul_rgba_to_bgra, date_label_id, format_compact_rupiah, format_usd, hhmm_now,
    hhmmss_now, provider_color, provider_short_label, today_weekday_1_7, weekday_short_id, Canvas,
    FontBook, FontFace, IconKind, Rgba, ThemePalette,
};
use crate::lyrics::{active_lyric_index, LyricLine};
use crate::models::{
    AiAccountWithLatest, Alarm, AppSnapshot, IslandNotificationItem, MediaPrivacyStatus,
    NotchToastPayload, ScheduleItem,
};
use crate::win_audio::AudioOutputDevice;
use crate::win_media::{format_track_time, DecodedCover, MediaSnapshot};
use crate::win_sys::{format_bytes, ActiveDownload, MemoryMetrics, SystemStats};
use tiny_skia::Pixmap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CanvasMode {
    Compact,
    LyricsStrip,
    Toast,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IslandTab {
    Overview = 0,
    Music = 1,
    Notifications = 2,
    Upcoming = 3,
    Controls = 4,
    QuickSettings = 5,
}

impl IslandTab {
    pub const ALL: [IslandTab; 6] = [
        IslandTab::Overview,
        IslandTab::Music,
        IslandTab::Notifications,
        IslandTab::Upcoming,
        IslandTab::Controls,
        IslandTab::QuickSettings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            IslandTab::Overview => "Ikhtisar",
            IslandTab::Music => "Musik",
            IslandTab::Notifications => "Notifikasi",
            IslandTab::Upcoming => "Mendatang",
            IslandTab::Controls => "Kontrol",
            IslandTab::QuickSettings => "Cepat",
        }
    }

    pub fn next(self, dir: i32) -> IslandTab {
        let len = Self::ALL.len() as i32;
        let idx = (self as i32 + dir).rem_euclid(len) as usize;
        Self::ALL[idx]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlSubTab {
    System,
    Audio,
    Downloads,
}

pub const PING_HOSTS: [&str; 3] = ["1.1.1.1", "8.8.8.8", "github.com"];

#[derive(Clone, Debug, PartialEq)]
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
    ToggleAutoLyrics,
    ToggleLyricsTranslate,
    ToggleLyricsLang,
    ToggleDiscordJockieLyrics,
    ToggleHudOsd,
    ToggleDownloadsPill,
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    MediaSeekBar,
    RedetectDiscordSong,
    LyricsOffsetDelta(f64),
    LyricsNextCandidate,
    SelectControlSubTab(ControlSubTab),
    CyclePingHost,
    RunPingNow,
    SelectAudioOutput(String),
    RefreshAudioOutputs,
    VolumeStep(f32),
    ToggleMasterMute,
    OpenDownloadsFolder,
    PowerLock,
    PowerSleep,
    PowerRestart,
    PowerShutdown,
    CancelPowerConfirm,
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
    pub w_spring: Spring,
    pub h_spring: Spring,
    pub r_spring: Spring,
    pub notch_blend: Spring,
    pub tab_pill_idx: Spring,
    pub tab_fade: f32,
    last_tab: IslandTab,
    pub scroll_target_y: f32,
    pub scroll_spring: Spring,
    pub hud_fill: Spring,
    pub hud_enter: f32,
    pub toast_enter: f32,
    pub lyric_slide: f32,
    last_lyric_idx: Option<usize>,
    pub eq_bars: [f32; 6],
    pub anim_phase: f32,
    // Phase 2: Media SMTC + Lyrics + Translation
    pub media: MediaSnapshot,
    pub media_pos: f64,
    pub album_cover: Option<DecodedCover>,
    pub lyric_lines: Vec<LyricLine>,
    pub lyric_translations: Vec<String>,
    pub lyric_active_idx: Option<usize>,
    pub lyric_candidates_count: usize,
    pub lyric_candidate_idx: usize,
    pub lyric_source: String,
    pub lyric_offset: f64,
    pub lyric_loading: bool,
    // Phase 2: HUD & Controls
    pub active_hud: Option<HudKind>,
    pub hud_progress: f32,
    pub control_subtab: ControlSubTab,
    pub sys_stats: SystemStats,
    pub battery_pct: Option<u8>,
    pub ac_plugged: bool,
    pub ping_host_idx: usize,
    pub ping_ms: Option<Result<u32, String>>,
    pub ping_busy: bool,
    pub audio_devices: Vec<AudioOutputDevice>,
    pub master_vol_pct: Option<u8>,
    pub master_muted: bool,
    pub active_downloads: Vec<ActiveDownload>,
    pub confirm_power: Option<&'static str>,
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
            w_spring: Spring::new(284.0),
            h_spring: Spring::new(36.0),
            r_spring: Spring::new(18.0),
            notch_blend: Spring::new(1.0),
            tab_pill_idx: Spring::new(0.0),
            tab_fade: 1.0,
            last_tab: IslandTab::Overview,
            scroll_target_y: 0.0,
            scroll_spring: Spring::new(0.0),
            hud_fill: Spring::new(0.0),
            hud_enter: 1.0,
            toast_enter: 1.0,
            lyric_slide: 0.0,
            last_lyric_idx: None,
            eq_bars: [0.0; 6],
            anim_phase: 0.0,
            media: MediaSnapshot::default(),
            media_pos: 0.0,
            album_cover: None,
            lyric_lines: Vec::new(),
            lyric_translations: Vec::new(),
            lyric_active_idx: None,
            lyric_candidates_count: 0,
            lyric_candidate_idx: 0,
            lyric_source: String::new(),
            lyric_offset: 0.0,
            lyric_loading: false,
            active_hud: None,
            hud_progress: 0.0,
            control_subtab: ControlSubTab::System,
            sys_stats: SystemStats::default(),
            battery_pct: None,
            ac_plugged: false,
            ping_host_idx: 0,
            ping_ms: None,
            ping_busy: false,
            audio_devices: Vec::new(),
            master_vol_pct: None,
            master_muted: false,
            active_downloads: Vec::new(),
            confirm_power: None,
        };
        vm.snap_animations();
        vm
    }

    fn target_hud_fill(&self) -> f32 {
        match self.active_hud {
            Some(HudKind::Volume { pct, muted }) => {
                if muted { 0.0 } else { (pct as f32 / 100.0).clamp(0.0, 1.0) }
            }
            Some(HudKind::Brightness { pct }) => (pct as f32 / 100.0).clamp(0.0, 1.0),
            _ => 0.0,
        }
    }

    fn eq_target_levels(phase: f32, playing: bool) -> [f32; 6] {
        let offsets = [0.3f32, 1.4, 2.55, 3.65, 4.8, 5.9];
        let env = [0.55f32, 0.92, 1.0, 0.78, 0.95, 0.52];
        let mut out = [0.0f32; 6];
        if playing {
            for i in 0..6 {
                out[i] = env[i] * (0.24 + 0.76 * (phase * 1.15 + offsets[i]).sin().abs());
            }
        }
        out
    }

    pub fn snap_animations(&mut self) {
        let (w, h, r) = self.target_geometry();
        self.w_spring.snap(w);
        self.h_spring.snap(h);
        self.r_spring.snap(r);
        self.cur_w = w;
        self.cur_h = h;
        self.cur_r = r;
        self.notch_blend.snap(if self.settings.notch_mode { 1.0 } else { 0.0 });
        self.tab_pill_idx.snap(self.active_tab as usize as f32);
        self.last_tab = self.active_tab;
        self.tab_fade = 1.0;
        self.scroll_spring.snap(self.scroll_target_y);
        self.scroll_y = self.scroll_target_y;
        self.hud_fill.snap(self.target_hud_fill());
        self.hud_enter = 1.0;
        self.toast_enter = 1.0;
        self.lyric_slide = 0.0;
        self.last_lyric_idx = self.lyric_active_idx;
        self.eq_bars = Self::eq_target_levels(self.anim_phase, self.media.playing && !self.ultra_mini);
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

    pub fn active_lyric_pair(&self) -> Option<(&str, Option<&str>)> {
        let idx = self.lyric_active_idx?;
        let line = self.lyric_lines.get(idx)?;
        let text = line.text.trim();
        if text.is_empty() {
            return None;
        }
        let tr = if self.settings.lyrics_translate {
            self.lyric_translations
                .get(idx)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
        } else {
            None
        };
        Some((text, tr))
    }

    pub fn recompute_active_lyric(&mut self) {
        let new_idx = active_lyric_index(&self.lyric_lines, self.media_pos + self.lyric_offset);
        if new_idx != self.last_lyric_idx {
            if let (Some(old), Some(new)) = (self.last_lyric_idx, new_idx) {
                self.lyric_slide = if new > old { 1.0 } else { -1.0 };
            } else if new_idx.is_some() {
                self.lyric_slide = 0.7;
            } else {
                self.lyric_slide = 0.0;
            }
            self.last_lyric_idx = new_idx;
        }
        self.lyric_active_idx = new_idx;
    }

    pub fn active_lyric_progress(&self) -> f32 {
        let Some(idx) = self.lyric_active_idx else {
            return 1.0;
        };
        let Some(cur) = self.lyric_lines.get(idx) else {
            return 1.0;
        };
        let span = self
            .lyric_lines
            .get(idx + 1)
            .map(|n| n.seconds - cur.seconds)
            .unwrap_or(4.0)
            .clamp(1.2, 8.0);
        let elapsed = (self.media_pos + self.lyric_offset) - cur.seconds;
        (elapsed / span).clamp(0.08, 1.0) as f32
    }

    pub fn push_hud(&mut self, hud: HudKind) {
        let was_none = self.active_hud.is_none();
        self.active_hud = Some(hud);
        self.hud_progress = 1.0;
        if was_none {
            self.hud_enter = 0.0;
            self.hud_fill.snap(0.0);
        }
    }

    pub fn shows_lyrics_strip(&self) -> bool {
        !self.expanded
            && self.active_alarm.is_none()
            && self.active_toast().is_none()
            && self.active_hud.is_none()
            && !self.hovered
            && !self.ultra_mini
            && self.media.playing
            && self.settings.auto_lyrics
            && self.active_lyric_pair().is_some()
    }

    pub fn target_geometry(&self) -> (f32, f32, f32) {
        if self.active_alarm.is_some() {
            (414.0, 128.0, 26.0)
        } else if self.expanded {
            (560.0, 366.0, 26.0)
        } else if self.active_toast().is_some() {
            (396.0, 118.0, 24.0)
        } else if self.active_hud.is_some() {
            (336.0, 48.0, 22.0)
        } else if self.hovered {
            (368.0, 82.0, 22.0)
        } else if self.ultra_mini {
            (78.0, 9.0, 4.5)
        } else if let Some((_, tr)) = self.shows_lyrics_strip().then(|| self.active_lyric_pair()).flatten() {
            if tr.is_some() {
                (464.0, 56.0, 22.0)
            } else {
                (464.0, 40.0, 20.0)
            }
        } else if self.media.playing {
            (316.0, 36.0, 18.0)
        } else if self.settings.show_downloads_pill && !self.active_downloads.is_empty() {
            (306.0, 36.0, 18.0)
        } else {
            (284.0, 36.0, 18.0)
        }
    }

    pub fn target_canvas_mode(&self) -> CanvasMode {
        if self.expanded {
            CanvasMode::Full
        } else if self.active_alarm.is_some()
            || self.active_toast().is_some()
            || self.hovered
        {
            CanvasMode::Toast
        } else if self.shows_lyrics_strip() || self.active_hud.is_some() {
            CanvasMode::LyricsStrip
        } else {
            CanvasMode::Compact
        }
    }

    pub fn canvas_mode(&self) -> CanvasMode {
        let cur_mode = if self.cur_h > 145.0 {
            CanvasMode::Full
        } else if self.cur_h > 64.0 {
            CanvasMode::Toast
        } else if self.cur_w > 330.0 || self.cur_h > 39.0 {
            CanvasMode::LyricsStrip
        } else {
            CanvasMode::Compact
        };
        self.target_canvas_mode().max(cur_mode)
    }

    pub fn canvas_logical_size(mode: CanvasMode) -> (f32, f32) {
        match mode {
            CanvasMode::Compact => (440.0, 56.0),
            CanvasMode::LyricsStrip => (520.0, 76.0),
            CanvasMode::Toast => (480.0, 152.0),
            CanvasMode::Full => (616.0, 400.0),
        }
    }

    pub fn is_animating(&self) -> bool {
        let (tw, th, tr) = self.target_geometry();
        let notch_t = if self.settings.notch_mode { 1.0 } else { 0.0 };
        let tab_t = self.active_tab as usize as f32;
        !self.w_spring.is_settled(tw, 0.08, 0.5)
            || !self.h_spring.is_settled(th, 0.08, 0.5)
            || !self.r_spring.is_settled(tr, 0.08, 0.5)
            || !self.notch_blend.is_settled(notch_t, 0.005, 0.02)
            || !self.tab_pill_idx.is_settled(tab_t, 0.005, 0.02)
            || self.tab_fade < 0.995
            || !self.scroll_spring.is_settled(self.scroll_target_y, 0.25, 1.0)
            || self.lyric_slide.abs() > 0.008
            || self.active_alarm.is_some()
            || self.active_hud.is_some()
            || (self.media.playing && !self.ultra_mini)
            || self.eq_bars.iter().any(|&v| v > 0.015)
            || (!self.toast_paused && self.active_toast().is_some())
            || (self.active_toast().is_some() && self.toast_enter < 0.995)
    }

    pub fn step_animation(&mut self, dt_sec: f32) {
        let dt = dt_sec.clamp(0.001, 0.05);
        if self.active_tab != self.last_tab {
            self.last_tab = self.active_tab;
            self.tab_fade = 0.0;
        }
        let (tw, th, tr) = self.target_geometry();
        let expanding = tw > self.w_spring.value + 1.0 || th > self.h_spring.value + 1.0;
        let spec = if expanding { ISLAND_EXPAND } else { ISLAND_COLLAPSE };
        self.w_spring.step_spec(tw, spec, dt);
        self.h_spring.step_spec(th, spec, dt);
        self.r_spring.step_spec(tr, spec, dt);
        self.w_spring.settle_if_close(tw, 0.08, 0.5);
        self.h_spring.settle_if_close(th, 0.08, 0.5);
        self.r_spring.settle_if_close(tr, 0.08, 0.5);
        self.cur_w = self.w_spring.value;
        self.cur_h = self.h_spring.value;
        self.cur_r = self.r_spring.value;

        let notch_t = if self.settings.notch_mode { 1.0 } else { 0.0 };
        self.notch_blend.step_spec(notch_t, UI_SNAPPY, dt);
        self.notch_blend.settle_if_close(notch_t, 0.005, 0.02);

        let tab_t = self.active_tab as usize as f32;
        self.tab_pill_idx.step_spec(tab_t, UI_SNAPPY, dt);
        self.tab_pill_idx.settle_if_close(tab_t, 0.005, 0.02);

        self.scroll_spring.step_spec(self.scroll_target_y, SCROLL_SMOOTH, dt);
        self.scroll_spring.settle_if_close(self.scroll_target_y, 0.25, 1.0);
        self.scroll_y = self.scroll_spring.value.max(0.0);

        let hud_t = self.target_hud_fill();
        self.hud_fill.step_spec(hud_t, UI_SNAPPY, dt);
        self.hud_fill.settle_if_close(hud_t, 0.002, 0.01);

        self.tab_fade = exp_smooth(self.tab_fade, 1.0, 18.0, dt);
        if self.tab_fade >= 0.995 {
            self.tab_fade = 1.0;
        }
        self.hud_enter = exp_smooth(self.hud_enter, 1.0, 18.0, dt);
        if self.hud_enter >= 0.995 {
            self.hud_enter = 1.0;
        }
        self.toast_enter = exp_smooth(self.toast_enter, 1.0, 16.0, dt);
        if self.toast_enter >= 0.995 {
            self.toast_enter = 1.0;
        }
        self.lyric_slide = exp_smooth(self.lyric_slide, 0.0, 15.0, dt);
        if self.lyric_slide.abs() <= 0.008 {
            self.lyric_slide = 0.0;
        }

        self.anim_phase = (self.anim_phase + dt * 5.0) % (std::f32::consts::TAU * 10.0);
        let eq_targets = Self::eq_target_levels(self.anim_phase, self.media.playing && !self.ultra_mini);
        for i in 0..6 {
            self.eq_bars[i] = exp_smooth(self.eq_bars[i], eq_targets[i], 18.0, dt);
            if !self.media.playing && self.eq_bars[i] < 0.015 {
                self.eq_bars[i] = 0.0;
            }
        }

        if self.active_hud.is_some() && self.active_alarm.is_none() && !self.expanded {
            self.hud_progress -= dt / 2.5;
            if self.hud_progress <= 0.0 {
                self.active_hud = None;
                self.hud_progress = 0.0;
            }
        }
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
            self.toast_enter = 0.0;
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
            self.toast_enter = 0.0;
        }
    }

    pub fn capsule_bounds(&self, mode: CanvasMode) -> (f32, f32, f32, f32) {
        let (cw, ch) = Self::canvas_logical_size(mode);
        let w = self.cur_w.clamp(48.0, cw - 28.0);
        let h = self.cur_h.clamp(8.0, ch - 10.0);
        let x = (cw - w) * 0.5;
        let y = 6.0 * (1.0 - self.notch_blend.value.clamp(0.0, 1.0));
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

        let nb = vm.notch_blend.value.clamp(0.0, 1.0);
        if nb > 0.05 {
            let ear = (h * 0.28).clamp(4.0, 12.0) * nb;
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
            c.set_alpha_mul(smoothstep(92.0, 124.0, h));
            self.draw_alarm_alert(&mut c, vm, &pal, x, y, w, h, hits);
            c.set_alpha_mul(1.0);
        } else if vm.expanded && w >= 420.0 && h >= 220.0 {
            c.set_alpha_mul(smoothstep(220.0, 345.0, h));
            self.draw_expanded(&mut c, vm, &pal, x, y, w, h, hits);
            c.set_alpha_mul(1.0);
        } else if !vm.expanded && h > 155.0 && vm.active_alarm.is_none() && vm.active_toast().is_none() {
            // Smooth fade-out of the expanded dashboard while collapsing instead of flashing empty black.
            let fade = smoothstep(155.0, 325.0, h);
            if fade > 0.02 {
                let mut dead_hits = Vec::new();
                c.set_alpha_mul(fade);
                self.draw_expanded(&mut c, vm, &pal, x, y, w, h, &mut dead_hits);
                c.set_alpha_mul(1.0);
            }
        } else if vm.active_toast().is_some() && w >= 280.0 && h >= 82.0 {
            let morph_a = smoothstep(82.0, 114.0, h);
            let enter_a = smoothstep(0.0, 1.0, vm.toast_enter);
            c.set_alpha_mul(morph_a * enter_a);
            self.draw_toast(&mut c, vm, &pal, x, y + (1.0 - enter_a) * 6.0, w, h, hits);
            c.set_alpha_mul(1.0);
        } else if vm.active_hud.is_some() && w >= 220.0 && h >= 34.0 {
            let morph_a = smoothstep(34.0, 46.0, h);
            let enter_a = smoothstep(0.0, 1.0, vm.hud_enter);
            let exit_a = smoothstep(0.0, 0.14, vm.hud_progress);
            c.set_alpha_mul(morph_a * enter_a * exit_a);
            self.draw_hud(&mut c, vm, x, y, w, h);
            c.set_alpha_mul(1.0);
        } else if vm.hovered && w >= 280.0 && h >= 54.0 {
            c.set_alpha_mul(smoothstep(54.0, 78.0, h));
            self.draw_peek(&mut c, vm, &pal, x, y, w, h, hits);
            c.set_alpha_mul(1.0);
        } else if h <= 16.0 || vm.ultra_mini {
            self.draw_ultra_mini(&mut c, vm, x, y, w, h);
        } else if vm.shows_lyrics_strip() && w >= 300.0 && h >= 32.0 {
            c.set_alpha_mul(smoothstep(300.0, 420.0, w));
            self.draw_lyrics_strip(&mut c, vm, x, y, w, h, hits);
            c.set_alpha_mul(1.0);
        } else if vm.media.playing && w >= 220.0 && h >= 26.0 {
            c.set_alpha_mul(smoothstep(220.0, 280.0, w));
            self.draw_now_playing_compact(&mut c, vm, x, y, w, h, hits);
            c.set_alpha_mul(1.0);
        } else if vm.settings.show_downloads_pill
            && !vm.active_downloads.is_empty()
            && w >= 220.0
            && h >= 26.0
        {
            c.set_alpha_mul(smoothstep(220.0, 280.0, w));
            self.draw_download_compact(&mut c, vm, x, y, w, h, hits);
            c.set_alpha_mul(1.0);
        } else if w >= 180.0 && h >= 26.0 {
            c.set_alpha_mul(smoothstep(180.0, 250.0, w));
            self.draw_compact(&mut c, vm, &pal, x, y, w, h, hits);
            c.set_alpha_mul(1.0);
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
        let bar_w = 24.0;
        let bar_h = 2.6;
        let bar_col = if vm.active_alarm.is_some() {
            Rgba::hex(0xF59E0B, 255)
        } else if vm.unread_count() > 0 {
            Rgba::hex(0x60A5FA, 240)
        } else if vm.hovered {
            Rgba::hex(0xFFFFFF, 224)
        } else {
            Rgba::hex(0xFFFFFF, 128)
        };
        c.fill_rrect(x + (w - bar_w) * 0.5, cy - bar_h * 0.5, bar_w, bar_h, bar_h * 0.5, bar_col);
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

        // Left: monochrome rounded AWAKEN geometric mark (mirrors Luna Land idle pill)
        let mark_col = if vm.hovered {
            Rgba::hex(0xFFFFFF, 255)
        } else {
            Rgba::hex(0xFFFFFF, 232)
        };
        c.draw_icon(IconKind::AwakenMark, x + 20.0, cy, 17.5, mark_col);

        // Center: compact AI quota pill if available
        let cx = x + w * 0.5;
        if let Some(ai) = vm.primary_ai_account() {
            let pct_text = ai
                .latest
                .as_ref()
                .and_then(|l| l.remaining_pct)
                .map(|p| format!("{:.0}%", p.clamp(0.0, 100.0)))
                .unwrap_or_else(|| "AI".to_string());
            let pct_w = self.fonts.measure(&pct_text, FontFace::InterSemi, 11.2);
            let group_w = 19.0 + pct_w;
            let gx = cx - group_w * 0.5;
            c.draw_ai_provider_icon(&ai.account.provider, gx + 6.0, cy, 11.5, true);
            c.draw_text(
                &mut self.fonts,
                &pct_text,
                gx + 19.0,
                text_base - 0.3,
                FontFace::InterSemi,
                11.2,
                provider_color(&ai.account.provider),
            );
        }

        // Right: crisp clock (+ compact unread badge beside it if any)
        let clk_w = self.fonts.measure(&vm.clock_hhmm, FontFace::GeistSemi, 12.5);
        let clk_x = x + w - 15.0 - clk_w;
        c.draw_text(
            &mut self.fonts,
            &vm.clock_hhmm,
            clk_x,
            text_base,
            FontFace::GeistSemi,
            12.5,
            Rgba::hex(0xFFFFFF, 240),
        );

        let unread = vm.unread_count();
        if unread > 0 {
            let badge = if unread > 9 {
                "9+".into()
            } else {
                unread.to_string()
            };
            let bw = self.fonts.measure(&badge, FontFace::InterBold, 9.2) + 9.0;
            let bx = clk_x - 6.0 - bw;
            c.fill_rrect(bx, cy - 7.5, bw, 15.0, 7.5, Rgba::hex(0x2A2A32, 255));
            c.draw_text_centered(
                &mut self.fonts,
                &badge,
                bx + bw * 0.5,
                cy + 3.1,
                FontFace::InterBold,
                9.2,
                Rgba::hex(0xFFFFFF, 255),
            );
        }

        hits.push(HitRect {
            x,
            y,
            w,
            h,
            action: IslandAction::Expand,
        });
    }

    fn draw_eq_bars(&self, c: &mut Canvas<'_>, x: f32, cy: f32, phase: f32, color: Rgba, playing: bool) {
        for i in 0..3 {
            let amp = if playing {
                0.35 + 0.65 * ((phase * 1.15 + i as f32 * 1.7).sin() * 0.5 + 0.5)
            } else {
                0.28
            };
            let bh = (4.0 + amp * 9.0).clamp(3.0, 13.0);
            c.fill_rrect(x + i as f32 * 4.2, cy - bh * 0.5, 2.6, bh, 1.3, color);
        }
    }

    fn draw_cover_or_music(
        &self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        x: f32,
        y: f32,
        size: f32,
        r: f32,
    ) {
        if let Some(ref cover) = vm.album_cover {
            c.draw_rounded_premul_rgba(
                &cover.premul_rgba,
                cover.width,
                cover.height,
                x,
                y,
                size,
                size,
                r,
            );
            c.stroke_rrect(x, y, size, size, r, 0.8, Rgba::hex(0xFFFFFF, 35));
        } else {
            c.fill_rrect(x, y, size, size, r, Rgba::hex(0x1F1F24, 240));
            c.draw_icon(
                IconKind::Music,
                x + size * 0.5,
                y + size * 0.5,
                size * 0.5,
                Rgba::hex(0x34D399, 255),
            );
        }
    }

    fn draw_hud(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    ) {
        let Some(ref hud) = vm.active_hud else {
            return;
        };
        let cy = y + h * 0.5;
        match hud {
            HudKind::Volume { pct, muted } => {
                let col = if *muted || *pct == 0 {
                    Rgba::hex(0xF87171, 255)
                } else {
                    Rgba::hex(0x38BDF8, 255)
                };
                c.draw_icon(
                    if *muted || *pct == 0 {
                        IconKind::VolumeMute
                    } else {
                        IconKind::Volume
                    },
                    x + 24.0,
                    cy,
                    16.0,
                    col,
                );
                let bx = x + 46.0;
                let bw = (w - 108.0).max(80.0);
                c.fill_rrect(bx, cy - 3.5, bw, 7.0, 3.5, Rgba::hex(0x1F1F24, 255));
                let fill = vm.hud_fill.value.clamp(0.0, 1.0);
                if fill > 0.01 {
                    c.fill_rrect(bx, cy - 3.5, (bw * fill).max(6.0), 7.0, 3.5, col);
                }
                let lbl = if *muted {
                    "Mute".to_string()
                } else {
                    format!("{pct}%")
                };
                c.draw_text_centered(&mut self.fonts, &lbl, x + w - 34.0, cy + 4.0, FontFace::GeistSemi, 12.0, Rgba::hex(0xF8FAFC, 255));
            }
            HudKind::Brightness { pct } => {
                let col = Rgba::hex(0xFBBF24, 255);
                c.draw_icon(IconKind::Brightness, x + 24.0, cy, 16.0, col);
                let bx = x + 46.0;
                let bw = (w - 108.0).max(80.0);
                c.fill_rrect(bx, cy - 3.5, bw, 7.0, 3.5, Rgba::hex(0x1F1F24, 255));
                let fill = vm.hud_fill.value.clamp(0.0, 1.0);
                if fill > 0.01 {
                    c.fill_rrect(bx, cy - 3.5, (bw * fill).max(6.0), 7.0, 3.5, col);
                }
                c.draw_text_centered(&mut self.fonts, &format!("{pct}%"), x + w - 34.0, cy + 4.0, FontFace::GeistSemi, 12.0, Rgba::hex(0xF8FAFC, 255));
            }
            HudKind::Charger { plugged, battery_pct } => {
                let col = if *plugged {
                    Rgba::hex(0x34D399, 255)
                } else {
                    Rgba::hex(0xF59E0B, 255)
                };
                c.draw_icon(
                    if *plugged { IconKind::Bolt } else { IconKind::Battery },
                    x + 24.0,
                    cy,
                    16.0,
                    col,
                );
                let title = if *plugged {
                    "Mengisi Daya"
                } else {
                    "Mode Baterai"
                };
                c.draw_text(&mut self.fonts, title, x + 46.0, cy + 4.0, FontFace::InterSemi, 12.0, Rgba::hex(0xF8FAFC, 255));
                if let Some(p) = battery_pct {
                    c.draw_text_centered(&mut self.fonts, &format!("{p}%"), x + w - 36.0, cy + 4.0, FontFace::GeistSemi, 12.0, col);
                }
            }
            HudKind::AudioDevice { name, is_bluetooth, battery_pct } => {
                let col = if *is_bluetooth {
                    Rgba::hex(0x60A5FA, 255)
                } else {
                    Rgba::hex(0x34D399, 255)
                };
                c.fill_circle(x + 25.0, cy, 12.0, col.with_alpha(45));
                c.draw_icon(
                    if *is_bluetooth { IconKind::Bluetooth } else { IconKind::Speaker },
                    x + 25.0,
                    cy,
                    14.0,
                    col,
                );
                c.draw_text_ellipsized(&mut self.fonts, name, x + 46.0, cy + 0.5, FontFace::InterSemi, 11.5, w - 108.0, Rgba::hex(0xF8FAFC, 255));
                let sub = if *is_bluetooth {
                    "Bluetooth Terhubung"
                } else {
                    "Output Audio Aktif"
                };
                c.draw_text(&mut self.fonts, sub, x + 46.0, cy + 13.5, FontFace::InterReg, 9.5, Rgba::hex(0x94A3B8, 255));
                if let Some(p) = battery_pct {
                    c.fill_rrect(x + w - 54.0, cy - 9.0, 40.0, 18.0, 9.0, Rgba::hex(0x1F1F24, 255));
                    c.draw_text_centered(&mut self.fonts, &format!("{p}%"), x + w - 34.0, cy + 3.5, FontFace::GeistSemi, 10.0, col);
                }
            }
            HudKind::Download { name, bytes, count } => {
                let col = Rgba::hex(0x38BDF8, 255);
                c.draw_icon(IconKind::Download, x + 24.0, cy, 15.0, col);
                let label = if *count > 1 {
                    format!("{name} (+{})", count - 1)
                } else {
                    name.clone()
                };
                c.draw_text_ellipsized(&mut self.fonts, &label, x + 44.0, cy + 4.0, FontFace::InterSemi, 11.5, w - 122.0, Rgba::hex(0xF8FAFC, 255));
                c.draw_text_centered(&mut self.fonts, &format_bytes(*bytes), x + w - 42.0, cy + 4.0, FontFace::GeistSemi, 10.5, col);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_lyrics_strip(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        hits: &mut Vec<HitRect>,
    ) {
        let cy = y + h * 0.5;
        let cover_sz = 26.0f32.min(h - 12.0);
        self.draw_cover_or_music(c, vm, x + 12.0, cy - cover_sz * 0.5, cover_sz, 7.0);

        let text_x = x + 12.0 + cover_sz + 10.0;
        let text_w = (w - (text_x - x) - 42.0).max(80.0);
        let prog = vm.active_lyric_progress();
        let prev_alpha = c.alpha_mul;
        let lyr_dy = vm.lyric_slide * 9.0;
        let lyr_a = (1.0 - vm.lyric_slide.abs() * 0.5).clamp(0.35, 1.0);
        c.set_alpha_mul(prev_alpha * lyr_a);
        if let Some((line, tr)) = vm.active_lyric_pair() {
            if let Some(tr_text) = tr {
                c.draw_karaoke_text_ellipsized(
                    &mut self.fonts,
                    line,
                    text_x,
                    cy - 3.0 + lyr_dy,
                    FontFace::InterSemi,
                    11.6,
                    text_w,
                    prog,
                    Rgba::hex(0xFFFFFF, 255),
                    Rgba::hex(0xCBD5E1, 235),
                    Rgba::hex(0x6B7280, 215),
                );
                c.draw_text_ellipsized(
                    &mut self.fonts,
                    tr_text,
                    text_x,
                    cy + 12.5 + lyr_dy,
                    FontFace::InterMed,
                    10.0,
                    text_w,
                    Rgba::hex(0x94A3B8, 255),
                );
            } else {
                c.draw_karaoke_text_ellipsized(
                    &mut self.fonts,
                    line,
                    text_x,
                    cy + 4.0 + lyr_dy,
                    FontFace::InterSemi,
                    11.8,
                    text_w,
                    prog,
                    Rgba::hex(0xFFFFFF, 255),
                    Rgba::hex(0xCBD5E1, 235),
                    Rgba::hex(0x6B7280, 215),
                );
            }
        }
        c.set_alpha_mul(prev_alpha);
        c.draw_waveform_6_bars(x + w - 34.0, cy, &vm.eq_bars, 0.95);
        hits.push(HitRect {
            x,
            y,
            w,
            h,
            action: IslandAction::SelectTab(IslandTab::Music),
        });
        hits.push(HitRect {
            x,
            y,
            w,
            h,
            action: IslandAction::Expand,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_now_playing_compact(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        hits: &mut Vec<HitRect>,
    ) {
        let cy = y + h * 0.5;
        self.draw_cover_or_music(c, vm, x + 10.0, cy - 11.0, 22.0, 6.0);
        let label = if vm.media.title.is_empty() {
            "Media Diputar".to_string()
        } else if vm.media.artist.is_empty() {
            vm.media.title.clone()
        } else {
            format!("{} · {}", vm.media.title, vm.media.artist)
        };
        c.draw_text_ellipsized(
            &mut self.fonts,
            &label,
            x + 40.0,
            cy + 4.0,
            FontFace::InterSemi,
            11.0,
            (w - 116.0).max(80.0),
            Rgba::hex(0xF8FAFC, 255),
        );
        c.draw_waveform_6_bars(x + w - 76.0, cy, &vm.eq_bars, 0.9);
        c.draw_text(
            &mut self.fonts,
            &vm.clock_hhmm,
            x + w - 46.0,
            cy + 4.0,
            FontFace::GeistSemi,
            11.0,
            Rgba::hex(0xCBD5E1, 255),
        );
        hits.push(HitRect {
            x,
            y,
            w,
            h,
            action: IslandAction::Expand,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_download_compact(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        hits: &mut Vec<HitRect>,
    ) {
        let cy = y + h * 0.5;
        if let Some(dl) = vm.active_downloads.first() {
            c.draw_icon(IconKind::Download, x + 19.0, cy, 13.5, Rgba::hex(0x38BDF8, 255));
            c.draw_text_ellipsized(
                &mut self.fonts,
                &dl.name,
                x + 34.0,
                cy + 4.0,
                FontFace::InterMed,
                11.0,
                (w - 110.0).max(80.0),
                Rgba::hex(0xF8FAFC, 255),
            );
            c.draw_text_centered(
                &mut self.fonts,
                &format_bytes(dl.bytes),
                x + w - 40.0,
                cy + 4.0,
                FontFace::GeistSemi,
                10.5,
                Rgba::hex(0x38BDF8, 255),
            );
        }
        hits.push(HitRect {
            x,
            y,
            w,
            h,
            action: IslandAction::OpenDownloadsFolder,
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
        if vm.media.available {
            let cy = y + h * 0.5;
            self.draw_cover_or_music(c, vm, x + 16.0, cy - 22.0, 44.0, 10.0);
            let tx = x + 70.0;
            let max_w = (w - 188.0).max(60.0);
            c.draw_text_ellipsized(
                &mut self.fonts,
                if vm.media.title.is_empty() { "Media" } else { &vm.media.title },
                tx,
                y + 30.0,
                FontFace::InterBold,
                12.0,
                max_w,
                Rgba::hex(0xF8FAFC, 255),
            );
            let sub = if vm.media.artist.is_empty() {
                crate::win_media::clean_app_name(&vm.media.app)
            } else {
                vm.media.artist.clone()
            };
            c.draw_text_ellipsized(
                &mut self.fonts,
                &sub,
                tx,
                y + 46.0,
                FontFace::InterReg,
                10.5,
                max_w,
                Rgba::hex(0x94A3B8, 255),
            );
            // Thin progress bar
            let px = tx;
            let pw = max_w;
            let py = y + 58.0;
            c.fill_rrect(px, py, pw, 3.0, 1.5, Rgba::hex(0x1F1F24, 255));
            if vm.media.duration > 0.5 {
                let frac = (vm.media_pos / vm.media.duration).clamp(0.0, 1.0) as f32;
                c.fill_rrect(px, py, (pw * frac).max(3.0), 3.0, 1.5, Rgba::hex(0x34D399, 255));
            }
            // Prev / Play-Pause / Next buttons
            let by = cy - 13.0;
            let bx_next = x + w - 40.0;
            let bx_pp = bx_next - 32.0;
            let bx_prev = bx_pp - 32.0;
            self.draw_icon_btn(c, vm.hover_pos, bx_prev, by, 26.0, IconKind::SkipPrev, Rgba::hex(0x1F1F24, 220), Rgba::hex(0xE2E8F0, 255));
            hits.push(HitRect { x: bx_prev, y: by, w: 26.0, h: 26.0, action: IslandAction::MediaPrev });
            self.draw_icon_btn(
                c,
                vm.hover_pos,
                bx_pp,
                by,
                26.0,
                if vm.media.playing { IconKind::Pause } else { IconKind::Play },
                Rgba::hex(0x2A2A32, 240),
                Rgba::hex(0xFFFFFF, 255),
            );
            hits.push(HitRect { x: bx_pp, y: by, w: 26.0, h: 26.0, action: IslandAction::MediaPlayPause });
            self.draw_icon_btn(c, vm.hover_pos, bx_next, by, 26.0, IconKind::SkipNext, Rgba::hex(0x1F1F24, 220), Rgba::hex(0xE2E8F0, 255));
            hits.push(HitRect { x: bx_next, y: by, w: 26.0, h: 26.0, action: IslandAction::MediaNext });
            hits.push(HitRect { x, y, w: w - 116.0, h, action: IslandAction::Expand });
            return;
        }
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
            Rgba::hex(0x1F1F24, 230),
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
            Rgba::hex(0x27272C, 230),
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
        c.fill_circle(x + pad + 5.0, y + 21.0, 4.5, Rgba::hex(0xFAFAFA, 255));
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
            Rgba::hex(0x1F1F24, 220),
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
                Rgba::hex(0x1F1F24, 220),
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
                Rgba::hex(0x1F1F24, 220),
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
                    Rgba::hex(0x2A2A32, 220)
                } else {
                    Rgba::hex(0x1F1F24, 210)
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
        c.fill_rrect(x + pad, y + h - 9.0, bar_w, 3.0, 1.5, Rgba::hex(0x1F1F24, 220));
        c.fill_rrect(
            x + pad,
            y + h - 9.0,
            bar_w * vm.toast_progress.clamp(0.0, 1.0),
            3.0,
            1.5,
            if vm.toast_paused {
                Rgba::hex(0xF59E0B, 255)
            } else {
                Rgba::hex(0xFAFAFA, 255)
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
        c.fill_rrect(x1, by, bw, bh, 12.0, Rgba::hex(0x1F1F24, 255));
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

        let unread = vm.unread_count();
        let mut tab_rects = [(0.0f32, 0.0f32); 6];
        let mut tx = x + pad;
        for (i, tab) in IslandTab::ALL.iter().copied().enumerate() {
            let lbl = tab.label();
            let extra = if tab == IslandTab::Notifications && unread > 0 {
                15.0
            } else {
                0.0
            };
            let tw = self.fonts.measure(lbl, FontFace::InterSemi, 10.5) + 15.0 + extra;
            tab_rects[i] = (tx, tw);
            let hov = point_in(vm.hover_pos, tx, top_y, tw, 26.0);
            let bg = if hov && tab != vm.active_tab {
                Rgba::hex(0x1F1F24, 235)
            } else {
                Rgba::hex(0x141417, 200)
            };
            c.fill_rrect(tx, top_y, tw, 26.0, 9.0, bg);
            tx += tw + 5.0;
        }

        // Sliding active tab pill indicator interpolated smoothly between the 6 tab rects.
        let p = vm.tab_pill_idx.value.clamp(0.0, 5.0);
        let lo = p.floor() as usize;
        let hi = (lo + 1).min(5);
        let frac = p - lo as f32;
        let pill_x = tab_rects[lo].0 + (tab_rects[hi].0 - tab_rects[lo].0) * frac;
        let pill_w = tab_rects[lo].1 + (tab_rects[hi].1 - tab_rects[lo].1) * frac;
        c.fill_rrect(pill_x, top_y, pill_w, 26.0, 9.0, Rgba::hex(0x2A2A32, 245));

        for (i, tab) in IslandTab::ALL.iter().copied().enumerate() {
            let (tab_x, tw) = tab_rects[i];
            let active = tab == vm.active_tab;
            c.draw_text(
                &mut self.fonts,
                tab.label(),
                tab_x + 7.5,
                top_y + 16.5,
                FontFace::InterSemi,
                10.5,
                if active {
                    Rgba::hex(0xFFFFFF, 255)
                } else {
                    Rgba::hex(0xCBD5E1, 255)
                },
            );
            if tab == IslandTab::Notifications && unread > 0 {
                c.fill_circle(tab_x + tw - 9.5, top_y + 13.0, 5.2, Rgba::hex(0xEF4444, 255));
                c.draw_text_centered(
                    &mut self.fonts,
                    &unread.min(9).to_string(),
                    tab_x + tw - 9.5,
                    top_y + 16.0,
                    FontFace::InterBold,
                    8.0,
                    Rgba::hex(0xFFFFFF, 255),
                );
            }
            hits.push(HitRect {
                x: tab_x,
                y: top_y,
                w: tw,
                h: 26.0,
                action: IslandAction::SelectTab(tab),
            });
        }

        let col_x = x + w - pad - 26.0;
        self.draw_icon_btn(
            c,
            vm.hover_pos,
            col_x,
            top_y,
            26.0,
            IconKind::ChevronUp,
            Rgba::hex(0x1F1F24, 220),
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
            Rgba::hex(0x27272C, 230),
            Rgba::hex(0xE4E4E7, 255),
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
            Rgba::hex(0x1F1F24, 255),
        );

        let cx = x + pad;
        let tab_a = smoothstep(0.0, 1.0, vm.tab_fade);
        let cy = top_y + 44.0 + (1.0 - tab_a) * 5.0;
        let cw = w - pad * 2.0;
        let ch = h - ((top_y + 44.0) - y) - 14.0;

        let prev_alpha = c.alpha_mul;
        c.set_alpha_mul(prev_alpha * tab_a);
        match vm.active_tab {
            IslandTab::Overview => self.draw_tab_overview(c, vm, cx, cy, cw, ch, hits),
            IslandTab::Music => self.draw_tab_music(c, vm, cx, cy, cw, ch, hits),
            IslandTab::Notifications => self.draw_tab_notifications(c, vm, cx, cy, cw, ch, hits),
            IslandTab::Upcoming => self.draw_tab_upcoming(c, vm, cx, cy, cw, ch, hits),
            IslandTab::Controls => self.draw_tab_controls(c, vm, cx, cy, cw, ch, hits),
            IslandTab::QuickSettings => self.draw_tab_quick_settings(c, vm, cx, cy, cw, ch, hits),
        }
        c.set_alpha_mul(prev_alpha);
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
        c.fill_rrect(x, y, w, 34.0, 10.0, Rgba::hex(0x141417, 235));
        c.stroke_rrect(x, y, w, 34.0, 10.0, 1.0, Rgba::hex(0x27272C, 180));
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

        c.fill_rrect(x, row2_y, half, card_h, 12.0, Rgba::hex(0x141417, 240));
        c.stroke_rrect(x, row2_y, half, card_h, 12.0, 1.0, Rgba::hex(0x27272C, 200));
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
        c.fill_rrect(ax, row2_y, half, card_h, 12.0, Rgba::hex(0x141417, 240));
        c.stroke_rrect(ax, row2_y, half, card_h, 12.0, 1.0, Rgba::hex(0x27272C, 200));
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
            c.fill_rrect(ax + 12.0, row2_y + 57.0, bar_w, 5.0, 2.5, Rgba::hex(0x1F1F24, 255));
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
        c.fill_rrect(x, row3_y, half, row3_h, 12.0, Rgba::hex(0x141417, 240));
        c.stroke_rrect(x, row3_y, half, row3_h, 12.0, 1.0, Rgba::hex(0x27272C, 200));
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
                        Rgba::hex(0x0E0E11, 220)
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

        c.fill_rrect(ax, row3_y, half, row3_h, 12.0, Rgba::hex(0x141417, 240));
        c.stroke_rrect(ax, row3_y, half, row3_h, 12.0, 1.0, Rgba::hex(0x27272C, 200));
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
                c.fill_rrect(ax + 10.0, sy, half - 20.0, 26.0, 7.0, Rgba::hex(0x0E0E11, 220));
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
        c.fill_rrect(clr_x, y, 72.0, 22.0, 7.0, Rgba::hex(0x1F1F24, 230));
        c.draw_text_centered(&mut self.fonts, "Bersihkan", clr_x + 36.0, y + 14.5, FontFace::InterMed, 10.0, Rgba::hex(0xCBD5E1, 255));
        hits.push(HitRect {
            x: clr_x,
            y,
            w: 72.0,
            h: 22.0,
            action: IslandAction::ClearNotifs,
        });

        let rd_x = clr_x - 86.0;
        c.fill_rrect(rd_x, y, 80.0, 22.0, 7.0, Rgba::hex(0x27272C, 220));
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
            c.fill_rrect(x, list_y + 12.0, w, 90.0, 12.0, Rgba::hex(0x141417, 180));
            c.draw_icon(IconKind::Bell, x + w * 0.5, list_y + 42.0, 22.0, Rgba::hex(0x475569, 255));
            c.draw_text_centered(&mut self.fonts, "Tidak ada notifikasi baru", x + w * 0.5, list_y + 72.0, FontFace::InterMed, 12.0, Rgba::hex(0x94A3B8, 255));
            return;
        }

        let prev_alpha = c.alpha_mul;
        let mut ry = list_y - vm.scroll_y;
        for n in &vm.notifications {
            if ry + 44.0 < list_y {
                ry += 49.0;
                continue;
            }
            if ry > list_y + max_rows_h {
                break;
            }
            let top_fade = smoothstep(list_y - 26.0, list_y + 4.0, ry);
            let bot_fade = smoothstep(list_y + max_rows_h + 14.0, list_y + max_rows_h - 40.0, ry);
            let row_a = (top_fade * bot_fade).clamp(0.0, 1.0);
            if row_a <= 0.02 {
                ry += 49.0;
                continue;
            }
            c.set_alpha_mul(prev_alpha * row_a);
            let bg = if n.is_read {
                Rgba::hex(0x0E0E11, 210)
            } else {
                Rgba::hex(0x1E1E23, 240)
            };
            c.fill_rrect(x, ry, w, 44.0, 9.0, bg);
            if !n.is_read {
                c.fill_circle(x + 10.0, ry + 22.0, 3.0, Rgba::hex(0xFAFAFA, 255));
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
                Rgba::hex(0x1F1F24, 180),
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
        c.set_alpha_mul(prev_alpha);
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
                c.fill_rrect(x, cy, w, 30.0, 8.0, Rgba::hex(0x141417, 235));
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
            c.fill_rrect(x, cy, w, 28.0, 8.0, Rgba::hex(0x141417, 235));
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
    fn draw_tab_music(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        hits: &mut Vec<HitRect>,
    ) {
        // Pure OLED Luna Land-inspired music panel:
        // Header (cover + title/artist + 6-bar mint waveform + ID/EN pill)
        self.draw_cover_or_music(c, vm, x + 2.0, y + 4.0, 58.0, 12.0);
        c.stroke_rrect(x + 2.0, y + 4.0, 58.0, 58.0, 12.0, 1.2, Rgba::hex(0xFFFFFF, 46));

        let tx = x + 74.0;
        let info_w = (w - 150.0).max(120.0);
        if vm.media.available {
            c.draw_text_ellipsized(
                &mut self.fonts,
                if vm.media.title.is_empty() { "Tanpa Judul" } else { &vm.media.title },
                tx,
                y + 26.0,
                FontFace::InterBold,
                15.0,
                info_w,
                Rgba::hex(0xFFFFFF, 255),
            );
            let app = crate::win_media::clean_app_name(&vm.media.app);
            let sub = match (vm.media.artist.is_empty(), app.is_empty()) {
                (false, false) => format!("{} · {}", vm.media.artist, app),
                (false, true) => vm.media.artist.clone(),
                (true, false) => app,
                (true, true) => "SMTC Aktif".into(),
            };
            c.draw_text_ellipsized(
                &mut self.fonts,
                &sub,
                tx,
                y + 46.0,
                FontFace::InterMed,
                11.8,
                info_w,
                Rgba::hex(0x9CA3AF, 255),
            );
        } else {
            c.draw_text(&mut self.fonts, "Tidak Ada Media Diputar", tx, y + 28.0, FontFace::InterBold, 14.0, Rgba::hex(0xCBD5E1, 255));
            c.draw_text(&mut self.fonts, "Putar musik di Spotify, browser, atau VLC", tx, y + 47.0, FontFace::InterReg, 11.0, Rgba::hex(0x64748B, 255));
        }

        // Top-right 6-bar mint waveform + compact language badge
        c.draw_waveform_6_bars(x + w - 34.0, y + 18.0, &vm.eq_bars, 1.15);
        let lang_lbl = if vm.settings.lyrics_lang == "en" { "EN" } else { "ID" };
        let lx = x + w - 42.0;
        let ly_btn = y + 36.0;
        c.fill_rrect(lx, ly_btn, 40.0, 22.0, 11.0, Rgba::hex(0xFFFFFF, 28));
        c.stroke_rrect(lx, ly_btn, 40.0, 22.0, 11.0, 1.0, Rgba::hex(0xFFFFFF, 42));
        c.draw_text_centered(&mut self.fonts, lang_lbl, lx + 20.0, ly_btn + 14.8, FontFace::InterBold, 10.0, Rgba::hex(0xFFFFFF, 240));
        hits.push(HitRect { x: lx, y: ly_btn, w: 40.0, h: 22.0, action: IslandAction::ToggleLyricsLang });

        // Synced karaoke lyrics block (matches Luna Land's expanded music panel)
        let lyr_top = y + 76.0;
        let lyr_h = (h - 166.0).max(96.0);
        if vm.lyric_loading {
            c.draw_text_centered(
                &mut self.fonts,
                "Mencari lirik sinkron (LRCLIB / NetEase)...",
                x + w * 0.5,
                lyr_top + lyr_h * 0.5,
                FontFace::InterMed,
                12.0,
                Rgba::hex(0x94A3B8, 255),
            );
        } else if vm.lyric_lines.is_empty() {
            c.draw_text_centered(
                &mut self.fonts,
                "Belum ada lirik sinkron untuk lagu ini.",
                x + w * 0.5,
                lyr_top + lyr_h * 0.5,
                FontFace::InterMed,
                12.0,
                Rgba::hex(0x64748B, 255),
            );
        } else {
            let cur = vm.lyric_active_idx.unwrap_or(0) as isize;
            let prog = vm.active_lyric_progress();
            let mid_y = lyr_top + lyr_h * 0.45;
            if let Some(prev) = (cur >= 1).then(|| &vm.lyric_lines[(cur - 1) as usize]) {
                c.draw_text_ellipsized(
                    &mut self.fonts,
                    &prev.text,
                    x + 2.0,
                    mid_y - 26.0,
                    FontFace::InterMed,
                    12.0,
                    w - 4.0,
                    Rgba::hex(0x9CA3AF, 155),
                );
            }
            if let Some(active_line) = vm.lyric_lines.get(cur as usize) {
                let prev_alpha = c.alpha_mul;
                let lyr_dy = vm.lyric_slide * 9.0;
                let lyr_a = (1.0 - vm.lyric_slide.abs() * 0.5).clamp(0.35, 1.0);
                c.set_alpha_mul(prev_alpha * lyr_a);
                c.draw_karaoke_text_ellipsized(
                    &mut self.fonts,
                    &active_line.text,
                    x + 2.0,
                    mid_y + lyr_dy,
                    FontFace::InterBold,
                    16.5,
                    w - 4.0,
                    prog,
                    Rgba::hex(0xFFFFFF, 255),
                    Rgba::hex(0xCBD5E1, 230),
                    Rgba::hex(0x6B7280, 210),
                );
                if vm.settings.lyrics_translate {
                    if let Some(tr) = vm
                        .lyric_translations
                        .get(cur as usize)
                        .filter(|s| !s.trim().is_empty())
                    {
                        c.draw_text_ellipsized(
                            &mut self.fonts,
                            tr,
                            x + 2.0,
                            mid_y + 19.0 + lyr_dy,
                            FontFace::InterMed,
                            11.5,
                            w - 4.0,
                            Rgba::hex(0x5EEAD4, 230),
                        );
                    }
                }
                c.set_alpha_mul(prev_alpha);
            }
            let next_y = if vm.settings.lyrics_translate { mid_y + 42.0 } else { mid_y + 26.0 };
            if let Some(next_line) = vm.lyric_lines.get((cur + 1) as usize) {
                c.draw_text_ellipsized(
                    &mut self.fonts,
                    &next_line.text,
                    x + 2.0,
                    next_y,
                    FontFace::InterMed,
                    12.0,
                    w - 4.0,
                    Rgba::hex(0x9CA3AF, 140),
                );
            }
        }

        // Sleek monochrome progress bar (elapsed left, remaining -m:ss right)
        let prog_y = y + h - 72.0;
        let elapsed_lbl = format_track_time(vm.media_pos);
        let rem = (vm.media.duration - vm.media_pos).max(0.0);
        let rem_lbl = format!("-{}", format_track_time(rem));
        c.draw_text(&mut self.fonts, &elapsed_lbl, x + 2.0, prog_y + 4.0, FontFace::GeistSemi, 10.5, Rgba::hex(0x9CA3AF, 255));
        let rem_w = self.fonts.measure(&rem_lbl, FontFace::GeistSemi, 10.5);
        c.draw_text(&mut self.fonts, &rem_lbl, x + w - 2.0 - rem_w, prog_y + 4.0, FontFace::GeistSemi, 10.5, Rgba::hex(0x9CA3AF, 255));

        let bar_x = x + 46.0;
        let bar_w = (w - 98.0).max(120.0);
        c.fill_rrect(bar_x, prog_y - 2.0, bar_w, 5.0, 2.5, Rgba::hex(0xFFFFFF, 46));
        if vm.media.duration > 0.5 {
            let frac = (vm.media_pos / vm.media.duration).clamp(0.0, 1.0) as f32;
            c.fill_rrect(bar_x, prog_y - 2.0, (bar_w * frac).max(5.0), 5.0, 2.5, Rgba::hex(0xFFFFFF, 245));
            if point_in(vm.hover_pos, bar_x - 4.0, prog_y - 10.0, bar_w + 8.0, 20.0) {
                c.fill_circle(bar_x + bar_w * frac, prog_y + 0.5, 5.0, Rgba::hex(0xFFFFFF, 255));
            }
            hits.push(HitRect {
                x: bar_x,
                y: prog_y - 10.0,
                w: bar_w,
                h: 20.0,
                action: IslandAction::MediaSeekBar,
            });
        }

        // Bottom monochrome transport & lyrics icon bar (matches Screenshot 2)
        let ctl_y = y + h - 28.0;
        let icon_off = Rgba::hex(0x9CA3AF, 225);
        let icon_on = Rgba::hex(0xFFFFFF, 255);

        // Left: Auto-lyrics bubble + offset minus / readout / plus
        let bx_lyr = x + 14.0;
        c.draw_icon(IconKind::LyricsBubble, bx_lyr, ctl_y, 16.0, if vm.settings.auto_lyrics { icon_on } else { icon_off });
        hits.push(HitRect { x: bx_lyr - 14.0, y: ctl_y - 14.0, w: 28.0, h: 28.0, action: IslandAction::ToggleAutoLyrics });

        let bx_min = bx_lyr + 30.0;
        c.draw_icon(IconKind::Minus, bx_min, ctl_y, 13.5, icon_off);
        hits.push(HitRect { x: bx_min - 12.0, y: ctl_y - 14.0, w: 24.0, h: 28.0, action: IslandAction::LyricsOffsetDelta(-0.2) });

        let off_col = if vm.lyric_offset.abs() >= 0.05 {
            Rgba::hex(0x5EEAD4, 245)
        } else {
            Rgba::hex(0x9CA3AF, 220)
        };
        let off_lbl = if vm.lyric_offset.abs() < 0.05 {
            "0.0s".to_string()
        } else {
            format!("{:+.1}s", vm.lyric_offset)
        };
        c.draw_text_centered(&mut self.fonts, &off_lbl, bx_min + 26.0, ctl_y + 3.5, FontFace::GeistSemi, 9.5, off_col);

        let bx_plus = bx_min + 52.0;
        c.draw_icon(IconKind::Plus, bx_plus, ctl_y, 13.5, icon_off);
        hits.push(HitRect { x: bx_plus - 12.0, y: ctl_y - 14.0, w: 24.0, h: 28.0, action: IslandAction::LyricsOffsetDelta(0.2) });

        // Center: crisp Apple/Luna monochrome transport controls (<<  ||  >>)
        let cx = x + w * 0.5;
        let prev_x = cx - 54.0;
        let next_x = cx + 54.0;
        c.draw_icon(IconKind::SkipPrev, prev_x, ctl_y, 20.0, Rgba::hex(0xFFFFFF, 240));
        hits.push(HitRect { x: prev_x - 18.0, y: ctl_y - 16.0, w: 36.0, h: 32.0, action: IslandAction::MediaPrev });
        c.draw_icon(
            if vm.media.playing { IconKind::Pause } else { IconKind::Play },
            cx,
            ctl_y,
            24.0,
            Rgba::hex(0xFFFFFF, 255),
        );
        hits.push(HitRect { x: cx - 20.0, y: ctl_y - 18.0, w: 40.0, h: 36.0, action: IslandAction::MediaPlayPause });
        c.draw_icon(IconKind::SkipNext, next_x, ctl_y, 20.0, Rgba::hex(0xFFFFFF, 240));
        hits.push(HitRect { x: next_x - 18.0, y: ctl_y - 16.0, w: 36.0, h: 32.0, action: IslandAction::MediaNext });

        // Right: Translation toggle + Candidate version switcher (+ 1-click Discord re-detect)
        let rx_more = x + w - 18.0;
        let show_redetect = vm.media.app.contains("Jockie") || !vm.media.available;
        if vm.lyric_candidates_count > 0 {
            c.draw_icon(IconKind::SwitchArrows, rx_more, ctl_y, 15.5, icon_on);
            hits.push(HitRect { x: rx_more - 14.0, y: ctl_y - 14.0, w: 28.0, h: 28.0, action: IslandAction::LyricsNextCandidate });
            let tag = format!("{}/{}", vm.lyric_candidate_idx + 1, vm.lyric_candidates_count);
            let tw = self.fonts.measure(&tag, FontFace::GeistSemi, 9.2);
            c.draw_text(&mut self.fonts, &tag, rx_more - 18.0 - tw, ctl_y + 3.2, FontFace::GeistSemi, 9.2, Rgba::hex(0x9CA3AF, 230));
        } else {
            c.draw_icon(IconKind::MoreDots, rx_more, ctl_y, 16.0, icon_off);
        }

        let rx_tr = rx_more - 58.0;
        c.draw_icon(
            IconKind::Translate,
            rx_tr,
            ctl_y,
            16.0,
            if vm.settings.lyrics_translate { Rgba::hex(0x5EEAD4, 255) } else { icon_off },
        );
        hits.push(HitRect { x: rx_tr - 14.0, y: ctl_y - 14.0, w: 28.0, h: 28.0, action: IslandAction::ToggleLyricsTranslate });

        if show_redetect {
            let rx_scan = rx_tr - 30.0;
            c.draw_icon(IconKind::Refresh, rx_scan, ctl_y, 14.5, Rgba::hex(0xCBD5E1, 230));
            hits.push(HitRect { x: rx_scan - 14.0, y: ctl_y - 14.0, w: 28.0, h: 28.0, action: IslandAction::RedetectDiscordSong });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_controls(
        &mut self,
        c: &mut Canvas<'_>,
        vm: &IslandViewModel,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        hits: &mut Vec<HitRect>,
    ) {
        // Sub-tab bar
        let sub_tabs = [
            (ControlSubTab::System, "Sistem"),
            (ControlSubTab::Audio, "Audio"),
            (ControlSubTab::Downloads, "Downloads"),
        ];
        let mut sx = x;
        for (st, lbl) in sub_tabs {
            let active = vm.control_subtab == st;
            let sw = self.fonts.measure(lbl, FontFace::InterSemi, 10.5) + 22.0;
            c.fill_rrect(
                sx,
                y,
                sw,
                25.0,
                8.0,
                if active { Rgba::hex(0x27272C, 245) } else { Rgba::hex(0x141417, 220) },
            );
            c.stroke_rrect(
                sx,
                y,
                sw,
                25.0,
                8.0,
                1.0,
                if active { Rgba::hex(0xFAFAFA, 200) } else { Rgba::hex(0x27272C, 160) },
            );
            c.draw_text_centered(&mut self.fonts, lbl, sx + sw * 0.5, y + 16.0, FontFace::InterSemi, 10.5, if active { Rgba::hex(0xFFFFFF, 255) } else { Rgba::hex(0xCBD5E1, 255) });
            hits.push(HitRect { x: sx, y, w: sw, h: 25.0, action: IslandAction::SelectControlSubTab(st) });
            sx += sw + 6.0;
        }

        // Right quick volume indicator (flush right with content container)
        if let Some(vp) = vm.master_vol_pct {
            let vl = if vm.master_muted { "Vol: Mute".to_string() } else { format!("Vol: {vp}%") };
            let vw = self.fonts.measure(&vl, FontFace::GeistSemi, 10.5);
            c.draw_text(&mut self.fonts, &vl, x + w - vw, y + 16.0, FontFace::GeistSemi, 10.5, Rgba::hex(0x94A3B8, 255));
        }

        let cy = y + 36.0;
        let ch = h - 36.0;
        match vm.control_subtab {
            ControlSubTab::System => {
                let gap = 10.0;
                let half = (w - gap) * 0.5;
                // CPU Card
                c.fill_rrect(x, cy, half, 66.0, 11.0, Rgba::hex(0x141417, 240));
                c.stroke_rrect(x, cy, half, 66.0, 11.0, 1.0, Rgba::hex(0x27272C, 180));
                c.draw_icon(IconKind::Cpu, x + 22.0, cy + 23.0, 15.0, Rgba::hex(0x38BDF8, 255));
                c.draw_text(&mut self.fonts, "CPU", x + 36.0, cy + 27.0, FontFace::InterSemi, 11.5, Rgba::hex(0xCBD5E1, 255));
                c.draw_text(&mut self.fonts, &format!("{}%", vm.sys_stats.cpu_pct), x + half - 46.0, cy + 28.0, FontFace::GeistSemi, 14.0, Rgba::hex(0xF8FAFC, 255));
                c.fill_rrect(x + 14.0, cy + 44.0, half - 28.0, 8.0, 4.0, Rgba::hex(0x1F1F24, 255));
                let cw_fill = ((half - 28.0) * vm.sys_stats.cpu_pct as f32 / 100.0).max(4.0);
                c.fill_rrect(x + 14.0, cy + 44.0, cw_fill, 8.0, 4.0, Rgba::hex(0x38BDF8, 255));

                // RAM Card
                let rx = x + half + gap;
                c.fill_rrect(rx, cy, half, 66.0, 11.0, Rgba::hex(0x141417, 240));
                c.stroke_rrect(rx, cy, half, 66.0, 11.0, 1.0, Rgba::hex(0x27272C, 180));
                c.draw_text(&mut self.fonts, &format!("RAM · {:.1}/{:.0} GB", vm.sys_stats.ram_used_gb, vm.sys_stats.ram_total_gb), rx + 14.0, cy + 27.0, FontFace::InterSemi, 11.0, Rgba::hex(0xCBD5E1, 255));
                c.draw_text(&mut self.fonts, &format!("{}%", vm.sys_stats.ram_pct), rx + half - 46.0, cy + 28.0, FontFace::GeistSemi, 14.0, Rgba::hex(0xF8FAFC, 255));
                c.fill_rrect(rx + 14.0, cy + 44.0, half - 28.0, 8.0, 4.0, Rgba::hex(0x1F1F24, 255));
                let rw_fill = ((half - 28.0) * vm.sys_stats.ram_pct as f32 / 100.0).max(4.0);
                c.fill_rrect(rx + 14.0, cy + 44.0, rw_fill, 8.0, 4.0, Rgba::hex(0xA78BFA, 255));

                // Ping & Mic row
                let py = cy + 78.0;
                let host = PING_HOSTS[vm.ping_host_idx % PING_HOSTS.len()];
                c.fill_rrect(x, py, w - 122.0, 52.0, 11.0, Rgba::hex(0x141417, 240));
                c.stroke_rrect(x, py, w - 122.0, 52.0, 11.0, 1.0, Rgba::hex(0x27272C, 180));
                c.draw_icon(IconKind::Wifi, x + 22.0, py + 26.0, 15.0, Rgba::hex(0x34D399, 255));
                c.draw_text(&mut self.fonts, &format!("Ping · {host}"), x + 40.0, py + 21.0, FontFace::InterSemi, 11.0, Rgba::hex(0xF8FAFC, 255));
                let ping_sub = if vm.ping_busy {
                    "Mengukur latensi...".to_string()
                } else {
                    match &vm.ping_ms {
                        Some(Ok(ms)) => format!("{ms} ms · klik host untuk ganti"),
                        Some(Err(e)) => format!("Gagal: {e}"),
                        None => "Klik Uji untuk ICMP Echo".to_string(),
                    }
                };
                c.draw_text_ellipsized(&mut self.fonts, &ping_sub, x + 40.0, py + 38.0, FontFace::InterReg, 10.0, w - 246.0, Rgba::hex(0x94A3B8, 255));
                hits.push(HitRect { x, y: py, w: w - 188.0, h: 52.0, action: IslandAction::CyclePingHost });
                let pbx = x + w - 182.0;
                c.fill_rrect(pbx, py + 12.0, 50.0, 28.0, 8.0, Rgba::hex(0x27272C, 240));
                c.draw_text_centered(&mut self.fonts, "Uji", pbx + 25.0, py + 29.5, FontFace::InterSemi, 10.5, Rgba::hex(0xFFFFFF, 255));
                hits.push(HitRect { x: pbx, y: py + 12.0, w: 50.0, h: 28.0, action: IslandAction::RunPingNow });

                // Mic mute card
                let mx = x + w - 112.0;
                let mic_on = !vm.privacy.mic_muted;
                c.fill_rrect(mx, py, 112.0, 52.0, 11.0, if mic_on { Rgba::hex(0x0B1F16, 240) } else { Rgba::hex(0x451A1A, 240) });
                c.stroke_rrect(mx, py, 112.0, 52.0, 11.0, 1.0, if mic_on { Rgba::hex(0x10B981, 180) } else { Rgba::hex(0xEF4444, 180) });
                c.draw_icon(if mic_on { IconKind::Mic } else { IconKind::MicOff }, mx + 24.0, py + 26.0, 15.0, if mic_on { Rgba::hex(0x34D399, 255) } else { Rgba::hex(0xF87171, 255) });
                c.draw_text(&mut self.fonts, if mic_on { "Mic ON" } else { "Mic Mute" }, mx + 40.0, py + 30.0, FontFace::InterSemi, 11.0, Rgba::hex(0xF8FAFC, 255));
                hits.push(HitRect { x: mx, y: py, w: 112.0, h: 52.0, action: IslandAction::ToggleMicMute });

                // Power shortcuts row (2-click confirm for Restart/Shutdown)
                let pwy = py + 66.0;
                if let Some(target) = vm.confirm_power {
                    c.fill_rrect(x, pwy, w, 58.0, 11.0, Rgba::hex(0x451A1A, 245));
                    c.stroke_rrect(x, pwy, w, 58.0, 11.0, 1.2, Rgba::hex(0xEF4444, 220));
                    let msg = if target == "restart" { "Konfirmasi Restart PC sekarang?" } else { "Konfirmasi Matikan (Shutdown) PC?" };
                    c.draw_text(&mut self.fonts, msg, x + 16.0, pwy + 33.0, FontFace::InterBold, 12.0, Rgba::hex(0xFEE2E2, 255));
                    let cx_btn = x + w - 164.0;
                    c.fill_rrect(cx_btn, pwy + 15.0, 68.0, 28.0, 8.0, Rgba::hex(0x1F1F24, 245));
                    c.draw_text_centered(&mut self.fonts, "Batal", cx_btn + 34.0, pwy + 32.5, FontFace::InterSemi, 10.5, Rgba::hex(0xE2E8F0, 255));
                    hits.push(HitRect { x: cx_btn, y: pwy + 15.0, w: 68.0, h: 28.0, action: IslandAction::CancelPowerConfirm });
                    let ok_btn = x + w - 88.0;
                    c.fill_rrect(ok_btn, pwy + 15.0, 74.0, 28.0, 8.0, Rgba::hex(0xDC2626, 255));
                    c.draw_text_centered(&mut self.fonts, "Lanjutkan", ok_btn + 37.0, pwy + 32.5, FontFace::InterBold, 10.5, Rgba::hex(0xFFFFFF, 255));
                    hits.push(HitRect {
                        x: ok_btn,
                        y: pwy + 15.0,
                        w: 74.0,
                        h: 28.0,
                        action: if target == "restart" { IslandAction::PowerRestart } else { IslandAction::PowerShutdown },
                    });
                } else {
                    let bw = (w - 24.0) / 4.0;
                    let btns = [
                        ("Kunci", IconKind::Lock, Rgba::hex(0x38BDF8, 255), IslandAction::PowerLock),
                        ("Tidur", IconKind::Sleep, Rgba::hex(0xA78BFA, 255), IslandAction::PowerSleep),
                        ("Restart", IconKind::Restart, Rgba::hex(0xFBBF24, 255), IslandAction::PowerRestart),
                        ("Matikan", IconKind::Power, Rgba::hex(0xF87171, 255), IslandAction::PowerShutdown),
                    ];
                    for (i, (lbl, ic, col, act)) in btns.into_iter().enumerate() {
                        let bx = x + i as f32 * (bw + 8.0);
                        c.fill_rrect(bx, pwy, bw, 58.0, 11.0, Rgba::hex(0x141417, 240));
                        c.stroke_rrect(bx, pwy, bw, 58.0, 11.0, 1.0, Rgba::hex(0x27272C, 180));
                        c.draw_icon(ic, bx + bw * 0.5, pwy + 22.0, 16.0, col);
                        c.draw_text_centered(&mut self.fonts, lbl, bx + bw * 0.5, pwy + 45.0, FontFace::InterSemi, 10.5, Rgba::hex(0xE2E8F0, 255));
                        hits.push(HitRect { x: bx, y: pwy, w: bw, h: 58.0, action: act });
                    }
                }

                // Battery footer info
                let by_foot = pwy + 72.0;
                if let Some(pct) = vm.battery_pct {
                    c.draw_icon(if vm.ac_plugged { IconKind::Bolt } else { IconKind::Battery }, x + 12.0, by_foot + 10.0, 13.0, Rgba::hex(0x34D399, 255));
                    c.draw_text(
                        &mut self.fonts,
                        &format!("Baterai {pct}% · {}", if vm.ac_plugged { "Charger Terhubung" } else { "Menggunakan Baterai" }),
                        x + 26.0,
                        by_foot + 14.0,
                        FontFace::InterMed,
                        10.5,
                        Rgba::hex(0x94A3B8, 255),
                    );
                } else {
                    c.draw_text(&mut self.fonts, "Daya AC Desktop · Klik Restart/Matikan 2× untuk konfirmasi", x + 4.0, by_foot + 14.0, FontFace::InterReg, 10.0, Rgba::hex(0x94A3B8, 255));
                }
            }
            ControlSubTab::Audio => {
                // Master volume control row
                c.fill_rrect(x, cy, w, 44.0, 11.0, Rgba::hex(0x141417, 240));
                c.stroke_rrect(x, cy, w, 44.0, 11.0, 1.0, Rgba::hex(0x27272C, 180));
                let vp = vm.master_vol_pct.unwrap_or(0);
                c.draw_icon(if vm.master_muted { IconKind::VolumeMute } else { IconKind::Volume }, x + 22.0, cy + 22.0, 15.0, if vm.master_muted { Rgba::hex(0xF87171, 255) } else { Rgba::hex(0x38BDF8, 255) });
                hits.push(HitRect { x: x + 8.0, y: cy + 8.0, w: 28.0, h: 28.0, action: IslandAction::ToggleMasterMute });
                let bx = x + 44.0;
                let bw = w - 210.0;
                c.fill_rrect(bx, cy + 18.5, bw, 7.0, 3.5, Rgba::hex(0x1F1F24, 255));
                let fill = if vm.master_muted { 0.0 } else { vp as f32 / 100.0 };
                if fill > 0.01 {
                    c.fill_rrect(bx, cy + 18.5, (bw * fill).max(6.0), 7.0, 3.5, Rgba::hex(0x38BDF8, 255));
                }
                let vx = x + w - 156.0;
                for (i, (lbl, act)) in [
                    ("-5%", IslandAction::VolumeStep(-0.05)),
                    ("Mute", IslandAction::ToggleMasterMute),
                    ("+5%", IslandAction::VolumeStep(0.05)),
                ].into_iter().enumerate() {
                    let bxx = vx + i as f32 * 49.0;
                    c.fill_rrect(bxx, cy + 10.0, 44.0, 24.0, 7.0, Rgba::hex(0x1F1F24, 245));
                    c.draw_text_centered(&mut self.fonts, lbl, bxx + 22.0, cy + 25.5, FontFace::InterSemi, 9.8, Rgba::hex(0xE2E8F0, 255));
                    hits.push(HitRect { x: bxx, y: cy + 10.0, w: 44.0, h: 24.0, action: act });
                }

                // Output list header + refresh
                let hy = cy + 54.0;
                c.draw_text(&mut self.fonts, "Perangkat Output Audio (1-klik pindah)", x + 2.0, hy + 14.0, FontFace::InterSemi, 11.0, Rgba::hex(0x94A3B8, 255));
                self.draw_icon_btn(c, vm.hover_pos, x + w - 26.0, hy, 24.0, IconKind::Refresh, Rgba::hex(0x1F1F24, 235), Rgba::hex(0xCBD5E1, 255));
                hits.push(HitRect { x: x + w - 26.0, y: hy, w: 24.0, h: 24.0, action: IslandAction::RefreshAudioOutputs });

                let mut ry = hy + 30.0;
                if vm.audio_devices.is_empty() {
                    c.fill_rrect(x, ry, w, 64.0, 11.0, Rgba::hex(0x141417, 220));
                    c.draw_text_centered(&mut self.fonts, "Tidak ada perangkat output ditemukan. Klik Segarkan.", x + w * 0.5, ry + 36.0, FontFace::InterMed, 11.0, Rgba::hex(0x64748B, 255));
                } else {
                    for dev in vm.audio_devices.iter().take(4) {
                        c.fill_rrect(
                            x,
                            ry,
                            w,
                            40.0,
                            10.0,
                            if dev.is_default { Rgba::hex(0x0B253A, 245) } else { Rgba::hex(0x141417, 235) },
                        );
                        c.stroke_rrect(
                            x,
                            ry,
                            w,
                            40.0,
                            10.0,
                            1.0,
                            if dev.is_default { Rgba::hex(0x38BDF8, 200) } else { Rgba::hex(0x27272C, 160) },
                        );
                        let ic_col = if dev.is_bluetooth { Rgba::hex(0x60A5FA, 255) } else { Rgba::hex(0x34D399, 255) };
                        c.draw_icon(if dev.is_bluetooth { IconKind::Bluetooth } else { IconKind::Speaker }, x + 20.0, ry + 20.0, 14.0, ic_col);
                        c.draw_text_ellipsized(&mut self.fonts, &dev.name, x + 38.0, ry + 24.0, FontFace::InterSemi, 11.2, w - 134.0, Rgba::hex(0xF8FAFC, 255));
                        if dev.is_bluetooth {
                            c.fill_rrect(x + w - 92.0, ry + 11.0, 32.0, 18.0, 6.0, Rgba::hex(0x27272C, 230));
                            c.draw_text_centered(&mut self.fonts, "BT", x + w - 76.0, ry + 23.2, FontFace::InterBold, 9.0, Rgba::hex(0x93C5FD, 255));
                        }
                        if dev.is_default {
                            c.fill_rrect(x + w - 54.0, ry + 11.0, 44.0, 18.0, 6.0, Rgba::hex(0x065F46, 240));
                            c.draw_text_centered(&mut self.fonts, "Aktif", x + w - 32.0, ry + 23.2, FontFace::InterBold, 9.0, Rgba::hex(0x6EE7B7, 255));
                        }
                        hits.push(HitRect { x, y: ry, w, h: 40.0, action: IslandAction::SelectAudioOutput(dev.id.clone()) });
                        ry += 46.0;
                    }
                }
            }
            ControlSubTab::Downloads => {
                c.draw_text(&mut self.fonts, "Unduhan Browser Aktif (.crdownload / .part)", x + 2.0, cy + 16.0, FontFace::InterSemi, 11.0, Rgba::hex(0x94A3B8, 255));
                let ob_x = x + w - 108.0;
                c.fill_rrect(ob_x, cy, 108.0, 24.0, 7.0, Rgba::hex(0x27272C, 240));
                c.draw_text_centered(&mut self.fonts, "Buka Folder", ob_x + 54.0, cy + 15.5, FontFace::InterSemi, 10.0, Rgba::hex(0xFFFFFF, 255));
                hits.push(HitRect { x: ob_x, y: cy, w: 108.0, h: 24.0, action: IslandAction::OpenDownloadsFolder });

                let mut ry = cy + 34.0;
                if vm.active_downloads.is_empty() {
                    c.fill_rrect(x, ry, w, (ch - 44.0).max(80.0), 12.0, Rgba::hex(0x141417, 225));
                    c.draw_icon(IconKind::Download, x + w * 0.5, ry + 48.0, 22.0, Rgba::hex(0x475569, 255));
                    c.draw_text_centered(&mut self.fonts, "Tidak ada unduhan aktif saat ini.", x + w * 0.5, ry + 78.0, FontFace::InterMed, 11.5, Rgba::hex(0x94A3B8, 255));
                    c.draw_text_centered(&mut self.fonts, "File sementara basi (>45 dtk tanpa progres) diabaikan otomatis.", x + w * 0.5, ry + 96.0, FontFace::InterReg, 9.8, Rgba::hex(0x64748B, 255));
                } else {
                    for dl in vm.active_downloads.iter().take(4) {
                        c.fill_rrect(x, ry, w, 44.0, 10.0, Rgba::hex(0x141417, 240));
                        c.stroke_rrect(x, ry, w, 44.0, 10.0, 1.0, Rgba::hex(0x27272C, 180));
                        c.draw_icon(IconKind::Download, x + 22.0, ry + 22.0, 15.0, Rgba::hex(0x38BDF8, 255));
                        c.draw_text_ellipsized(&mut self.fonts, &dl.name, x + 40.0, ry + 26.0, FontFace::InterSemi, 11.5, w - 128.0, Rgba::hex(0xF8FAFC, 255));
                        c.draw_text_centered(&mut self.fonts, &format_bytes(dl.bytes), x + w - 44.0, ry + 26.0, FontFace::GeistSemi, 11.0, Rgba::hex(0x38BDF8, 255));
                        hits.push(HitRect { x, y: ry, w, h: 44.0, action: IslandAction::OpenDownloadsFolder });
                        ry += 50.0;
                    }
                }
            }
        }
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
        let gap = 8.0;
        let half = (w - gap) * 0.5;
        let lang_val = if vm.settings.lyrics_translate {
            if vm.settings.lyrics_lang == "en" {
                "Aktif (ke EN)"
            } else {
                "Aktif (ke ID)"
            }
        } else {
            "Nonaktif"
        };
        let mon_val = match vm.settings.monitor_mode.as_str() {
            "primary" => "Primary".to_string(),
            "cursor" => "Follow Cursor".to_string(),
            other => {
                if let Some(n) = other.strip_prefix("monitor_") {
                    format!("Monitor {n}")
                } else {
                    other.to_string()
                }
            }
        };
        let tiles: [(&str, &str, bool, IslandAction); 10] = [
            (
                "Bentuk Island",
                if vm.settings.notch_mode { "Flush Notch" } else { "Dynamic Pill" },
                vm.settings.notch_mode,
                IslandAction::ToggleNotchMode,
            ),
            (
                "Tema Tampilan",
                if vm.settings.theme_mode == "light" { "Mode Terang" } else { "Mode Gelap" },
                vm.settings.theme_mode == "dark",
                IslandAction::ToggleTheme,
            ),
            (
                "Monitor Target",
                &mon_val,
                true,
                IslandAction::CycleMonitorMode,
            ),
            (
                "Fullscreen Hide",
                if vm.settings.fullscreen_auto_hide { "Sembunyi Auto" } else { "Selalu Tampil" },
                vm.settings.fullscreen_auto_hide,
                IslandAction::ToggleFullscreenHide,
            ),
            (
                "Jalankan Saat Boot",
                if vm.settings.auto_start { "Aktif (HKCU)" } else { "Nonaktif" },
                vm.settings.auto_start,
                IslandAction::ToggleAutostart,
            ),
            (
                "Auto Lirik SMTC",
                if vm.settings.auto_lyrics { "LRCLIB / NetEase" } else { "Nonaktif" },
                vm.settings.auto_lyrics,
                IslandAction::ToggleAutoLyrics,
            ),
            (
                "Terjemahan Lirik",
                lang_val,
                vm.settings.lyrics_translate,
                IslandAction::ToggleLyricsTranslate,
            ),
            (
                "System HUD & OSD",
                if vm.settings.hud_osd { "Ganti OSD Windows" } else { "Nonaktif" },
                vm.settings.hud_osd,
                IslandAction::ToggleHudOsd,
            ),
            (
                "Downloads Pill",
                if vm.settings.show_downloads_pill { "Tampil Saat Unduh" } else { "Nonaktif" },
                vm.settings.show_downloads_pill,
                IslandAction::ToggleDownloadsPill,
            ),
            (
                "Lirik Discord",
                if vm.settings.discord_jockie_lyrics { "Bot Jockie Music" } else { "Nonaktif" },
                vm.settings.discord_jockie_lyrics,
                IslandAction::ToggleDiscordJockieLyrics,
            ),
        ];

        for (i, (title, val, on, act)) in tiles.into_iter().enumerate() {
            let col = (i % 2) as f32;
            let row = (i / 2) as f32;
            let tx = x + col * (half + gap);
            let ty = y + row * 45.0;
            let hov = point_in(vm.hover_pos, tx, ty, half, 39.0);
            c.fill_rrect(
                tx,
                ty,
                half,
                39.0,
                9.0,
                if hov { Rgba::hex(0x1F1F24, 250) } else { Rgba::hex(0x141417, 240) },
            );
            c.stroke_rrect(
                tx,
                ty,
                half,
                39.0,
                9.0,
                1.0,
                if on { Rgba::hex(0x52525B, 210) } else { Rgba::hex(0x27272C, 180) },
            );
            c.draw_text(&mut self.fonts, title, tx + 11.0, ty + 16.5, FontFace::InterSemi, 10.6, Rgba::hex(0xF8FAFC, 255));
            c.draw_text_ellipsized(&mut self.fonts, val, tx + 11.0, ty + 31.0, FontFace::InterReg, 9.5, half - 42.0, Rgba::hex(0x94A3B8, 255));
            c.fill_circle(
                tx + half - 16.0,
                ty + 19.5,
                4.5,
                if on { Rgba::hex(0x10B981, 255) } else { Rgba::hex(0x475569, 255) },
            );
            hits.push(HitRect { x: tx, y: ty, w: half, h: 39.0, action: act });
        }

        let by = y + 230.0;
        c.fill_rrect(x, by, w, 34.0, 9.0, Rgba::hex(0x0E0E11, 235));
        c.draw_text(
            &mut self.fonts,
            &format!(
                "RAM Private {:.1} MB · WS {:.1} MB · v{}",
                vm.memory.private_mb,
                vm.memory.working_set_mb,
                env!("CARGO_PKG_VERSION")
            ),
            x + 11.0,
            by + 21.0,
            FontFace::GeistSemi,
            10.0,
            Rgba::hex(0x94A3B8, 255),
        );
        let sync_x = x + w - 160.0;
        c.fill_rrect(sync_x, by + 6.0, 72.0, 22.0, 6.0, Rgba::hex(0x1F1F24, 255));
        c.draw_text_centered(&mut self.fonts, "Sync LAN", sync_x + 36.0, by + 20.5, FontFace::InterSemi, 9.8, Rgba::hex(0xE2E8F0, 255));
        hits.push(HitRect { x: sync_x, y: by + 6.0, w: 72.0, h: 22.0, action: IslandAction::SyncNow });

        let con_x = x + w - 80.0;
        c.fill_rrect(con_x, by + 6.0, 72.0, 22.0, 6.0, Rgba::hex(0x2A2A32, 255));
        c.draw_text_centered(&mut self.fonts, "Console", con_x + 36.0, by + 20.5, FontFace::InterSemi, 9.8, Rgba::hex(0xFFFFFF, 255));
        hits.push(HitRect { x: con_x, y: by + 6.0, w: 72.0, h: 22.0, action: IslandAction::OpenConsole(None) });

        let qy = by + 43.0;
        c.draw_text(
            &mut self.fonts,
            "Double-click pill Ultra-Mini · Esc tutup · Ctrl+Alt+W Console",
            x + 2.0,
            qy + 11.0,
            FontFace::InterReg,
            9.2,
            Rgba::hex(0x94A3B8, 255),
        );
        let qx = x + w - 52.0;
        c.draw_text(&mut self.fonts, "Keluar", qx + 8.0, qy + 11.0, FontFace::InterSemi, 9.8, Rgba::hex(0xF87171, 255));
        hits.push(HitRect { x: qx, y: qy, w: 52.0, h: 16.0, action: IslandAction::Quit });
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
