use crate::app_core::AppCore;
use crate::console_ui;
use crate::discord_jockie::DiscordJockieSession;
use crate::events::HudKind;
use crate::gfx::{date_label_id, hhmm_now, hhmmss_now};
use crate::island_ui::{
    CanvasMode, ControlSubTab, HitRect, IslandAction, IslandRenderer, IslandTab, IslandViewModel,
    PING_HOSTS,
};
use crate::lyrics::{self, LyricCandidate, LyricSyncStore};
use crate::models::{
    AiAccountWithLatest, AiProviderAccount, AiUsageSnapshot, Alarm, AppSnapshot, BudgetProgress,
    CashFlowSummary, Habit, HabitStreakReport, MediaPrivacyStatus, NotchToastPayload,
    NotificationAccessInfo, NotificationAppRule, ScheduleItem,
};
use crate::win_audio::{self, AudioOutputDevice};
use crate::win_media::{self, DecodedCover, MediaClock, MediaSnapshot};
use crate::win_sys::{self, CpuSampler};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

#[cfg(windows)]
mod host {
    use super::*;
    use crate::console_win;
    use crate::events::{AppEvent, ShortcutAction, WM_APP_EVENT};
    use crate::win32_notch;
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, GetDC, ReleaseDC};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Power::{
        RegisterPowerSettingNotification, UnregisterPowerSettingNotification,
    };
    use windows_sys::Win32::UI::Accessibility::{
        HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent,
    };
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
        MF_SEPARATOR, MF_STRING, MSG, PM_REMOVE, PeekMessageW, PostMessageW, PostQuitMessage,
        RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetForegroundWindow,
        SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
        TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, ULW_ALPHA,
        UpdateLayeredWindow, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_KEYDOWN,
        WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONUP, WM_TIMER,
        WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };
    use windows_sys::core::GUID;

    const WM_MOUSELEAVE: u32 = 0x02A3;
    const WM_POWERBROADCAST: u32 = 0x0218;
    const PBT_APMPOWERSTATUSCHANGE: usize = 0x000A;
    const PBT_POWERSETTINGCHANGE: usize = 0x8013;

    // GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS = {ADED5E82-B909-4619-9949-F5D71DAC0BCB}
    const GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS: GUID =
        GUID::from_u128(0xaded5e82_b909_4619_9949_f5d71dac0bcb);

    fn guid_eq(a: &GUID, b: &GUID) -> bool {
        a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
    }

    #[repr(C)]
    struct PowerBroadcastSetting {
        power_setting: GUID,
        data_length: u32,
        data: [u8; 4],
    }

    static OSD_SUPPRESS_ACTIVE: AtomicBool = AtomicBool::new(true);

    unsafe extern "system" fn osd_win_event_proc(
        _hook: HWINEVENTHOOK,
        event: u32,
        hwnd: HWND,
        id_object: i32,
        _id_child: i32,
        _thread: u32,
        _time: u32,
    ) {
        if event == 0x8002 && id_object == 0 && OSD_SUPPRESS_ACTIVE.load(Ordering::Relaxed) {
            let _ = win_sys::suppress_osd_hwnd(hwnd as isize);
        }
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmFlush() -> i32;
    }

    const WM_TRAY_ICON: u32 = 0x8000 + 18;
    const WM_APP_SHOW_ISLAND: u32 = 0x8000 + 20;
    const WM_APP_OPEN_CONSOLE: u32 = 0x8000 + 21;
    const WM_APP_MEDIA_WAKE: u32 = 0x8000 + 22;
    const WM_APP_PHASE2_ASYNC: u32 = 0x8000 + 23;
    const TIMER_CLOCK_FS: usize = 1;
    const TIMER_HOVER_LEAVE: usize = 2;
    const TIMER_HUD_CHECK: usize = 3;
    const TIMER_DOWNLOADS_AUDIO: usize = 4;

    enum Phase2AsyncMsg {
        Media(MediaSnapshot),
        Lyrics {
            track_key: String,
            candidates: Vec<LyricCandidate>,
        },
        Translations {
            track_key: String,
            candidate_idx: usize,
            lang: String,
            lines: Vec<String>,
        },
        PingResult {
            host_idx: usize,
            res: Result<u32, String>,
        },
        AudioList {
            devices: Vec<AudioOutputDevice>,
            vol: Option<(f32, bool)>,
        },
        DownloadsAudio {
            downloads: Vec<win_sys::ActiveDownload>,
            default_audio: Option<AudioOutputDevice>,
        },
    }

    struct MenuSnapshot {
        notch_mode: bool,
        ultra_mini: bool,
        monitor_mode: String,
        is_dark: bool,
        fullscreen_auto_hide: bool,
        auto_start: bool,
    }

    const MENU_CONSOLE: usize = 1001;
    const MENU_SHAPE: usize = 1002;
    const MENU_MONITOR: usize = 1003;
    const MENU_THEME: usize = 1004;
    const MENU_FS_HIDE: usize = 1005;
    const MENU_AUTOSTART: usize = 1006;
    const MENU_SYNC: usize = 1007;
    const MENU_MINI: usize = 1008;
    const MENU_QUIT: usize = 1009;
    const MENU_EXPLORER: usize = 1010;
    const MENU_RESTORE_TASKBAR: usize = 1011;

    struct IslandHost {
        core: Arc<AppCore>,
        rx: Receiver<AppEvent>,
        p2_tx: Sender<Phase2AsyncMsg>,
        p2_rx: Receiver<Phase2AsyncMsg>,
        hwnd: HWND,
        vm: IslandViewModel,
        renderer: IslandRenderer,
        dib: Option<win_sys::DibSurface>,
        hits: Vec<HitRect>,
        dpi: f32,
        cached_monitor: Option<(win_sys::MonitorRect, f32)>,
        last_mode: CanvasMode,
        last_frame: Instant,
        was_animating: bool,
        needs_redraw: bool,
        started_at: Instant,
        tray_added: bool,
        hidden_by_fs: bool,
        tracking_mouse: bool,
        // Phase 2 runtime state
        smtc_media: MediaSnapshot,
        jockie_session: DiscordJockieSession,
        media_clock: MediaClock,
        media_poll_inflight: bool,
        current_track_key: String,
        lyric_candidates: Vec<LyricCandidate>,
        lyric_sync_store: LyricSyncStore,
        cpu_sampler: CpuSampler,
        last_default_audio_id: String,
        last_ac_plugged: Option<bool>,
        last_brightness_pct: Option<u8>,
        power_notify: isize,
        win_event_hook: HWINEVENTHOOK,
    }

    impl IslandHost {
        fn send_p2(tx: &Sender<Phase2AsyncMsg>, hwnd_raw: isize, msg: Phase2AsyncMsg) {
            if tx.send(msg).is_ok() && hwnd_raw != 0 {
                unsafe {
                    let _ = PostMessageW(hwnd_raw as *mut c_void as HWND, WM_APP_PHASE2_ASYNC, 0, 0);
                }
            }
        }

        fn trigger_media_poll(&mut self) {
            if self.media_poll_inflight {
                return;
            }
            self.media_poll_inflight = true;
            let cached_sig = self.vm.album_cover.as_ref().map(|c| c.sig);
            let tx = self.p2_tx.clone();
            let hwnd_raw = self.hwnd as isize;
            let sent = win_media::request_media_poll(cached_sig, move |snap| {
                Self::send_p2(&tx, hwnd_raw, Phase2AsyncMsg::Media(snap));
            });
            if !sent {
                self.media_poll_inflight = false;
            }
        }

        fn apply_selected_lyric_candidate(&mut self, spawn_translate: bool) {
            let Some(cand) = self.lyric_candidates.get(self.vm.lyric_candidate_idx) else {
                self.vm.lyric_lines.clear();
                self.vm.lyric_translations.clear();
                self.vm.lyric_source.clear();
                self.vm.lyric_active_idx = None;
                return;
            };
            self.vm.lyric_lines = lyrics::parse_lrc(&cand.lrc);
            self.vm.lyric_source = cand.source.clone();
            self.vm.lyric_translations = vec![String::new(); self.vm.lyric_lines.len()];
            self.vm.recompute_active_lyric();
            if spawn_translate && self.vm.settings.lyrics_translate && !self.vm.lyric_lines.is_empty() {
                self.spawn_lyric_translation();
            }
        }

        fn spawn_lyric_translation(&self) {
            if self.vm.lyric_lines.is_empty() {
                return;
            }
            let lines: Vec<String> = self.vm.lyric_lines.iter().map(|l| l.text.clone()).collect();
            let lang = self.vm.settings.lyrics_lang.clone();
            let cache_dir = self.core.db.data_dir.clone();
            let track_key = self.current_track_key.clone();
            let cand_idx = self.vm.lyric_candidate_idx;
            let cache_key = format!("{track_key}::v{cand_idx}");
            let tx = self.p2_tx.clone();
            let hwnd_raw = self.hwnd as isize;
            self.core.rt.spawn(async move {
                let translated =
                    lyrics::translate_lrc_lines(&lines, &lang, Some(&cache_dir), &cache_key).await;
                Self::send_p2(
                    &tx,
                    hwnd_raw,
                    Phase2AsyncMsg::Translations {
                        track_key,
                        candidate_idx: cand_idx,
                        lang,
                        lines: translated,
                    },
                );
            });
        }

        fn spawn_lyrics_fetch(&mut self) {
            if !self.vm.settings.auto_lyrics || !self.vm.media.available || self.vm.media.title.trim().is_empty() {
                self.vm.lyric_loading = false;
                return;
            }
            self.vm.lyric_loading = true;
            let title = self.vm.media.title.clone();
            let artist = self.vm.media.artist.clone();
            let album = self.vm.media.album.clone();
            let dur = self.vm.media.duration;
            let track_key = self.current_track_key.clone();
            let tx = self.p2_tx.clone();
            let hwnd_raw = self.hwnd as isize;
            self.core.rt.spawn(async move {
                let candidates =
                    lyrics::fetch_auto_lyrics_candidates(&title, &artist, &album, dur).await;
                Self::send_p2(
                    &tx,
                    hwnd_raw,
                    Phase2AsyncMsg::Lyrics {
                        track_key,
                        candidates,
                    },
                );
            });
        }

        fn spawn_audio_refresh(&self) {
            let tx = self.p2_tx.clone();
            let hwnd_raw = self.hwnd as isize;
            std::thread::spawn(move || {
                let devices = win_audio::list_audio_outputs();
                let vol = win_audio::get_master_volume();
                Self::send_p2(&tx, hwnd_raw, Phase2AsyncMsg::AudioList { devices, vol });
            });
        }

        fn spawn_ping(&mut self) {
            if self.vm.ping_busy {
                return;
            }
            self.vm.ping_busy = true;
            let host_idx = self.vm.ping_host_idx % PING_HOSTS.len();
            let host = PING_HOSTS[host_idx];
            let tx = self.p2_tx.clone();
            let hwnd_raw = self.hwnd as isize;
            std::thread::spawn(move || {
                let res = win_sys::ping_host(host);
                Self::send_p2(&tx, hwnd_raw, Phase2AsyncMsg::PingResult { host_idx, res });
            });
        }

        fn is_jockie_active(&self) -> bool {
            self.jockie_session.active
                && self.vm.settings.discord_jockie_lyrics
                && self.vm.settings.auto_lyrics
                && !(self.smtc_media.available && self.smtc_media.playing)
        }

        fn resolve_and_apply_media(&mut self) {
            let snap = if self.smtc_media.available && self.smtc_media.playing {
                self.smtc_media.clone()
            } else if self.jockie_session.active
                && self.vm.settings.discord_jockie_lyrics
                && self.vm.settings.auto_lyrics
            {
                self.jockie_session.to_media_snapshot(Instant::now())
            } else {
                self.smtc_media.clone()
            };
            self.apply_resolved_media(snap);
        }

        fn apply_resolved_media(&mut self, snap: MediaSnapshot) {
            let new_key = if snap.available && !snap.title.trim().is_empty() {
                LyricSyncStore::normalize_key(&snap.title, &snap.artist)
            } else {
                String::new()
            };
            let track_changed = new_key != self.current_track_key;
            if let Some(ref raw) = snap.thumbnail_raw {
                if self.vm.album_cover.as_ref().map(|c| c.sig) != Some(snap.thumb_sig) {
                    if let Some(cover) = win_media::decode_album_cover(snap.thumb_sig, raw) {
                        self.vm.album_cover = Some(cover);
                    }
                }
            } else if !snap.available || track_changed {
                self.vm.album_cover = None;
            }
            let now = Instant::now();
            if !snap.available {
                self.media_clock.reset(now);
                self.vm.media_pos = 0.0;
            } else {
                self.media_clock.apply(&snap, track_changed, now);
                self.vm.media_pos = self.media_clock.position(now, snap.duration);
            }
            self.vm.media = snap;

            if track_changed {
                self.current_track_key = new_key.clone();
                self.lyric_candidates.clear();
                self.vm.lyric_lines.clear();
                self.vm.lyric_translations.clear();
                self.vm.lyric_active_idx = None;
                self.vm.lyric_candidates_count = 0;
                self.vm.lyric_candidate_idx = 0;
                self.vm.lyric_source.clear();
                if !new_key.is_empty() {
                    if let Some(pref) = self
                        .lyric_sync_store
                        .get(&self.vm.media.title, &self.vm.media.artist)
                    {
                        self.vm.lyric_offset = pref.offset;
                        self.vm.lyric_candidate_idx = pref.candidate_idx;
                    } else {
                        self.vm.lyric_offset = 0.0;
                        self.vm.lyric_candidate_idx = 0;
                    }
                    self.spawn_lyrics_fetch();
                } else {
                    self.vm.lyric_offset = 0.0;
                    self.vm.lyric_loading = false;
                }
            } else {
                self.vm.recompute_active_lyric();
            }
        }

        fn drain_phase2_async(&mut self) {
            let mut dirty = false;
            while let Ok(msg) = self.p2_rx.try_recv() {
                dirty = true;
                match msg {
                    Phase2AsyncMsg::Media(snap) => {
                        self.media_poll_inflight = false;
                        self.core.set_smtc_playing(snap.available && snap.playing);
                        self.smtc_media = snap;
                        self.resolve_and_apply_media();
                    }
                    Phase2AsyncMsg::Lyrics {
                        track_key,
                        candidates,
                    } => {
                        if track_key != self.current_track_key {
                            continue;
                        }
                        self.vm.lyric_loading = false;
                        self.vm.lyric_candidates_count = candidates.len();
                        if !candidates.is_empty() {
                            self.vm.lyric_candidate_idx =
                                self.vm.lyric_candidate_idx.min(candidates.len() - 1);
                        } else {
                            self.vm.lyric_candidate_idx = 0;
                        }
                        self.lyric_candidates = candidates;
                        self.apply_selected_lyric_candidate(true);
                        if self.is_jockie_active() {
                            if let Some(dur) = self
                                .lyric_candidates
                                .get(self.vm.lyric_candidate_idx)
                                .map(|c| c.duration)
                            {
                                if self.jockie_session.hydrate_duration(dur) {
                                    self.vm.media.duration = dur;
                                }
                            }
                        }
                    }
                    Phase2AsyncMsg::Translations {
                        track_key,
                        candidate_idx,
                        lang,
                        lines,
                    } => {
                        if track_key == self.current_track_key
                            && candidate_idx == self.vm.lyric_candidate_idx
                            && lang == self.vm.settings.lyrics_lang
                            && lines.len() == self.vm.lyric_lines.len()
                        {
                            self.vm.lyric_translations = lines;
                            self.vm.recompute_active_lyric();
                        }
                    }
                    Phase2AsyncMsg::PingResult { host_idx, res } => {
                        self.vm.ping_busy = false;
                        if host_idx == self.vm.ping_host_idx {
                            self.vm.ping_ms = Some(res);
                        } else {
                            self.spawn_ping();
                        }
                    }
                    Phase2AsyncMsg::DownloadsAudio {
                        downloads,
                        default_audio,
                    } => {
                        let prev_count = self.vm.active_downloads.len();
                        self.vm.active_downloads = downloads;
                        let changed_dl = self.vm.active_downloads.len() != prev_count
                            || !self.vm.active_downloads.is_empty();
                        if let Some(def) = default_audio {
                            if !self.last_default_audio_id.is_empty()
                                && self.last_default_audio_id != def.id
                            {
                                self.last_default_audio_id = def.id.clone();
                                self.spawn_audio_refresh();
                                if self.vm.settings.hud_osd {
                                    self.vm.push_hud(HudKind::AudioDevice {
                                        name: def.name,
                                        is_bluetooth: def.is_bluetooth,
                                        battery_pct: def.battery_pct,
                                    });
                                }
                            } else if self.last_default_audio_id.is_empty() {
                                self.last_default_audio_id = def.id;
                            }
                        }
                        if !changed_dl && !(self.vm.expanded && self.vm.active_tab == IslandTab::Controls) {
                            dirty = false;
                        }
                    }
                    Phase2AsyncMsg::AudioList { devices, vol } => {
                        if let Some(def) = devices.iter().find(|d| d.is_default) {
                            if !self.last_default_audio_id.is_empty()
                                && self.last_default_audio_id != def.id
                                && self.vm.settings.hud_osd
                            {
                                self.vm.push_hud(HudKind::AudioDevice {
                                    name: def.name.clone(),
                                    is_bluetooth: def.is_bluetooth,
                                    battery_pct: def.battery_pct,
                                });
                            }
                            self.last_default_audio_id = def.id.clone();
                        }
                        self.vm.audio_devices = devices;
                        if let Some((lvl, muted)) = vol {
                            self.vm.master_vol_pct = Some((lvl * 100.0).round() as u8);
                            self.vm.master_muted = muted;
                        }
                    }
                }
            }
            if dirty {
                self.needs_redraw = true;
            }
        }

        fn save_lyric_sync_pref(&mut self) {
            if self.vm.media.title.trim().is_empty() {
                return;
            }
            self.lyric_sync_store.set(
                &self.vm.media.title,
                &self.vm.media.artist,
                self.vm.lyric_offset,
                self.vm.lyric_candidate_idx,
            );
            let _ = self.lyric_sync_store.save(&self.core.db.data_dir);
        }

        fn sync_snapshot(&mut self) {
            if let Ok(snap) = self.core.snapshot() {
                self.vm.snapshot = Some(snap);
            }
            self.vm.notifications = self.core.alarm.get_notifications();
            self.vm.privacy = self.core.privacy.current();
            self.vm.settings = self.core.settings();
            OSD_SUPPRESS_ACTIVE.store(self.vm.settings.hud_osd, Ordering::Relaxed);
            self.vm.memory = win_sys::memory_metrics();
            let (bat, ac) = win_sys::battery_status();
            self.vm.battery_pct = bat;
            self.vm.ac_plugged = ac;
        }

        fn reposition_and_render(&mut self) {
            let desired = self.vm.canvas_mode();
            // Grow immediately on expand (allocates envelope ONCE on frame 0);
            // only shrink back down once the collapse spring settles at rest!
            let mode = if desired > self.last_mode {
                desired
            } else if desired < self.last_mode && !self.vm.is_animating() {
                desired
            } else {
                self.last_mode
            };
            let (lw, lh) = IslandViewModel::canvas_logical_size(mode);
            let (mon, dpi) = match self.cached_monitor {
                Some(cached) => cached,
                None => {
                    let m = win_sys::resolve_target_monitor(&self.vm.settings.monitor_mode, None);
                    let d = win_sys::monitor_dpi_scale(&m, self.hwnd);
                    self.cached_monitor = Some((m, d));
                    (m, d)
                }
            };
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
                self.dib = unsafe { win_sys::DibSurface::new(fb_w, fb_h) };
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

        fn menu_snapshot(&self) -> MenuSnapshot {
            MenuSnapshot {
                notch_mode: self.vm.settings.notch_mode,
                ultra_mini: self.vm.ultra_mini,
                monitor_mode: self.vm.settings.monitor_mode.clone(),
                is_dark: self.vm.settings.theme_mode != "light",
                fullscreen_auto_hide: self.vm.settings.fullscreen_auto_hide,
                auto_start: self.vm.settings.auto_start,
            }
        }

        fn dispatch_menu_cmd(&mut self, cmd: usize) {
            match cmd {
                MENU_CONSOLE => console_win::open_or_focus(self.core.clone(), None),
                MENU_EXPLORER => crate::explorer_win::open_or_focus(self.core.clone(), None),
                MENU_RESTORE_TASKBAR => {
                    crate::taskbar_sys::restore_windows_taskbar_emergency();
                    let _ = self.core.update_settings(|s| s.custom_taskbar_enabled = false);
                }
                MENU_SHAPE => self.perform_action(IslandAction::ToggleNotchMode),
                MENU_MINI => {
                    self.vm.ultra_mini = !self.vm.ultra_mini;
                    self.needs_redraw = true;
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

        fn perform_action(&mut self, action: IslandAction) {
            match action {
                IslandAction::SelectTab(tab) => {
                    self.vm.ultra_mini = false;
                    self.vm.expanded = true;
                    self.vm.active_tab = tab;
                    self.vm.scroll_target_y = 0.0;
                    self.vm.scroll_spring.snap(0.0);
                    self.vm.scroll_y = 0.0;
                    self.vm.confirm_power = None;
                    if tab == IslandTab::Notifications {
                        self.core.alarm.mark_all_notifications_read();
                    } else if tab == IslandTab::Controls {
                        self.vm.sys_stats = win_sys::sample_system_stats(&mut self.cpu_sampler);
                        let (bat, ac) = win_sys::battery_status();
                        self.vm.battery_pct = bat;
                        self.vm.ac_plugged = ac;
                        if self.vm.control_subtab == ControlSubTab::Audio {
                            self.spawn_audio_refresh();
                        }
                    } else if tab == IslandTab::Music {
                        self.trigger_media_poll();
                    }
                }
                IslandAction::Expand => {
                    self.vm.ultra_mini = false;
                    self.vm.expanded = true;
                    self.vm.memory = win_sys::memory_metrics();
                    if self.vm.active_tab == IslandTab::Controls {
                        self.vm.sys_stats = win_sys::sample_system_stats(&mut self.cpu_sampler);
                    }
                }
                IslandAction::Collapse => {
                    self.vm.expanded = false;
                    self.vm.hovered = false;
                    self.vm.scroll_target_y = 0.0;
                    self.vm.scroll_spring.snap(0.0);
                    self.vm.scroll_y = 0.0;
                    self.vm.confirm_power = None;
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
                    self.cached_monitor = None;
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
                IslandAction::ToggleAutoLyrics => {
                    let _ = self.core.update_settings(|s| s.auto_lyrics = !s.auto_lyrics);
                    self.vm.settings = self.core.settings();
                    if self.vm.settings.auto_lyrics && self.vm.lyric_lines.is_empty() && !self.current_track_key.is_empty() {
                        self.spawn_lyrics_fetch();
                    }
                }
                IslandAction::ToggleLyricsTranslate => {
                    let _ = self.core.update_settings(|s| s.lyrics_translate = !s.lyrics_translate);
                    self.vm.settings = self.core.settings();
                    if self.vm.settings.lyrics_translate && !self.vm.lyric_lines.is_empty() {
                        self.spawn_lyric_translation();
                    }
                }
                IslandAction::ToggleLyricsLang => {
                    let _ = self.core.update_settings(|s| {
                        s.lyrics_lang = if s.lyrics_lang == "en" { "id" } else { "en" }.into();
                    });
                    self.vm.settings = self.core.settings();
                    if self.vm.settings.lyrics_translate && !self.vm.lyric_lines.is_empty() {
                        self.vm.lyric_translations = vec![String::new(); self.vm.lyric_lines.len()];
                        self.spawn_lyric_translation();
                    }
                }
                IslandAction::ToggleDiscordJockieLyrics => {
                    let _ = self.core.update_settings(|s| {
                        s.discord_jockie_lyrics = !s.discord_jockie_lyrics;
                    });
                    self.vm.settings = self.core.settings();
                    if !self.vm.settings.discord_jockie_lyrics {
                        self.jockie_session.stop();
                    }
                    self.resolve_and_apply_media();
                }
                IslandAction::ToggleHudOsd => {
                    let _ = self.core.update_settings(|s| s.hud_osd = !s.hud_osd);
                    self.vm.settings = self.core.settings();
                    OSD_SUPPRESS_ACTIVE.store(self.vm.settings.hud_osd, Ordering::Relaxed);
                }
                IslandAction::ToggleDownloadsPill => {
                    let _ = self.core.update_settings(|s| s.show_downloads_pill = !s.show_downloads_pill);
                    self.vm.settings = self.core.settings();
                }
                IslandAction::MediaPrev => {
                    if self.is_jockie_active() {
                        self.jockie_session.nudge(-5.0, Instant::now());
                        self.resolve_and_apply_media();
                    } else {
                        win_media::media_prev();
                    }
                }
                IslandAction::MediaPlayPause => {
                    if self.is_jockie_active() {
                        self.jockie_session.toggle_pause(Instant::now());
                        self.resolve_and_apply_media();
                    } else {
                        win_media::media_play_pause();
                    }
                }
                IslandAction::MediaNext => {
                    if self.is_jockie_active() {
                        self.jockie_session.nudge(5.0, Instant::now());
                        self.resolve_and_apply_media();
                    } else {
                        win_media::media_next();
                    }
                }
                IslandAction::MediaSeekBar => {}
                IslandAction::RedetectDiscordSong => {
                    self.core.request_discord_song_reprobe();
                    self.vm.lyric_loading = true;
                }
                IslandAction::LyricsOffsetDelta(delta) => {
                    self.vm.lyric_offset = ((self.vm.lyric_offset + delta) * 10.0).round() / 10.0;
                    self.vm.lyric_offset = self.vm.lyric_offset.clamp(-10.0, 10.0);
                    self.vm.recompute_active_lyric();
                    self.save_lyric_sync_pref();
                }
                IslandAction::LyricsNextCandidate => {
                    if !self.lyric_candidates.is_empty() {
                        self.vm.lyric_candidate_idx =
                            (self.vm.lyric_candidate_idx + 1) % self.lyric_candidates.len();
                        self.apply_selected_lyric_candidate(true);
                        self.save_lyric_sync_pref();
                    }
                }
                IslandAction::SelectControlSubTab(st) => {
                    self.vm.control_subtab = st;
                    self.vm.confirm_power = None;
                    if st == ControlSubTab::Audio {
                        self.spawn_audio_refresh();
                    } else if st == ControlSubTab::System {
                        self.vm.sys_stats = win_sys::sample_system_stats(&mut self.cpu_sampler);
                    }
                }
                IslandAction::CyclePingHost => {
                    self.vm.ping_host_idx = (self.vm.ping_host_idx + 1) % PING_HOSTS.len();
                    self.vm.ping_ms = None;
                    self.spawn_ping();
                }
                IslandAction::RunPingNow => {
                    self.spawn_ping();
                }
                IslandAction::SelectAudioOutput(id) => {
                    if win_audio::set_default_audio_output(&id) {
                        self.spawn_audio_refresh();
                    }
                }
                IslandAction::RefreshAudioOutputs => {
                    self.spawn_audio_refresh();
                }
                IslandAction::VolumeStep(delta) => {
                    if let Some((lvl, muted)) = win_audio::step_master_volume(delta) {
                        let pct = (lvl * 100.0).round() as u8;
                        self.vm.master_vol_pct = Some(pct);
                        self.vm.master_muted = muted;
                    }
                }
                IslandAction::ToggleMasterMute => {
                    if let Some((lvl, muted)) = win_audio::toggle_master_mute() {
                        let pct = (lvl * 100.0).round() as u8;
                        self.vm.master_vol_pct = Some(pct);
                        self.vm.master_muted = muted;
                    }
                }
                IslandAction::OpenDownloadsFolder => {
                    if let Some(dir) = win_sys::downloads_dir() {
                        let _ = win_sys::shell_open(&dir.to_string_lossy());
                    }
                }
                IslandAction::PowerLock => {
                    self.vm.expanded = false;
                    win_sys::lock_workstation();
                }
                IslandAction::PowerSleep => {
                    self.vm.expanded = false;
                    win_sys::sleep_system();
                }
                IslandAction::PowerRestart => {
                    if self.vm.confirm_power == Some("restart") {
                        self.vm.confirm_power = None;
                        win_sys::restart_system();
                    } else {
                        self.vm.confirm_power = Some("restart");
                    }
                }
                IslandAction::PowerShutdown => {
                    if self.vm.confirm_power == Some("shutdown") {
                        self.vm.confirm_power = None;
                        win_sys::shutdown_system();
                    } else {
                        self.vm.confirm_power = Some("shutdown");
                    }
                }
                IslandAction::CancelPowerConfirm => {
                    self.vm.confirm_power = None;
                }
                IslandAction::SyncNow => {
                    self.core.sync_all_peers_async(|_| {});
                }
                IslandAction::Quit => {
                    self.core.request_exit();
                }
            }
            self.needs_redraw = true;
        }

        fn drain_events(&mut self) -> bool {
            let mut dirty = false;
            while let Ok(ev) = self.rx.try_recv() {
                match ev {
                    AppEvent::DataChanged | AppEvent::AiTokensUpdated | AppEvent::RemoteDataUpdated => {
                        self.sync_snapshot();
                        dirty = true;
                    }
                    AppEvent::ScreenTimeUpdated => {}
                    AppEvent::SettingsChanged => {
                        self.vm.settings = self.core.settings();
                        self.cached_monitor = None;
                        OSD_SUPPRESS_ACTIVE.store(self.vm.settings.hud_osd, Ordering::Relaxed);
                        dirty = true;
                    }
                    AppEvent::TaskbarSettingsChanged => {
                        self.vm.settings = self.core.settings();
                        crate::taskbar_win::start_or_sync(self.core.clone());
                        dirty = true;
                    }
                    AppEvent::VolumeKeyPressed => {
                        if self.vm.settings.hud_osd {
                            unsafe {
                                let _ = SetTimer(self.hwnd, TIMER_HUD_CHECK, 45, None);
                            }
                        }
                    }
                    AppEvent::DiscordJockie(evt) => {
                        if self.vm.settings.discord_jockie_lyrics && self.vm.settings.auto_lyrics {
                            if self.jockie_session.apply_event(evt, Instant::now()) {
                                self.resolve_and_apply_media();
                                dirty = true;
                            }
                        }
                    }
                    AppEvent::MediaPrivacyChanged(p) => {
                        self.vm.privacy = p;
                        dirty = true;
                    }
                    AppEvent::AlarmRing(alarm) => {
                        self.vm.active_alarm = Some(alarm);
                        self.vm.ultra_mini = false;
                        self.show_window();
                        dirty = true;
                    }
                    AppEvent::AlarmCleared(alarm_id) => {
                        if self.vm.active_alarm.as_ref().map(|a| a.id.as_str())
                            == Some(alarm_id.as_str())
                        {
                            self.vm.active_alarm = None;
                        }
                        self.sync_snapshot();
                        dirty = true;
                    }
                    AppEvent::RemoteAlarmDismissed(alarm_id) => {
                        // Actually stop audio & reset AlarmEngine state (not just hide UI!).
                        self.core.dismiss_alarm_by_id(&alarm_id, true);
                        if self.vm.active_alarm.as_ref().map(|a| a.id.as_str())
                            == Some(alarm_id.as_str())
                        {
                            self.vm.active_alarm = None;
                        }
                        self.sync_snapshot();
                        dirty = true;
                    }
                    AppEvent::NotificationsUpdated(list) => {
                        self.vm.notifications = list;
                        dirty = true;
                    }
                    AppEvent::NotchToast(toast) => {
                        self.vm.push_toast(toast);
                        self.vm.ultra_mini = false;
                        dirty = true;
                    }
                    AppEvent::NotificationAccessChanged | AppEvent::NotificationRulesUpdated => {
                        self.sync_snapshot();
                        dirty = true;
                    }
                    AppEvent::Shortcut(act) => {
                        match act {
                            ShortcutAction::ToggleExpand => {
                                self.vm.ultra_mini = false;
                                self.vm.expanded = !self.vm.expanded;
                                if self.vm.settings.monitor_mode == "cursor" {
                                    self.cached_monitor = None;
                                }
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
                            ShortcutAction::OpenExplorer => {
                                crate::explorer_win::open_or_focus(self.core.clone(), None);
                            }
                            ShortcutAction::ToggleTaskbar => {
                                let _ = self.core.update_settings(|s| {
                                    s.custom_taskbar_enabled = !s.custom_taskbar_enabled;
                                });
                                self.vm.settings = self.core.settings();
                                crate::taskbar_win::start_or_sync(self.core.clone());
                            }
                            ShortcutAction::OpenLauncher => {
                                if self.vm.settings.launcher_hotkey_enabled {
                                    crate::launcher::toggle_popup(self.core.clone());
                                }
                            }
                        }
                        dirty = true;
                    }
                    AppEvent::RequestExit => {
                        return false;
                    }
                }
            }
            if dirty {
                self.needs_redraw = true;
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
            let fs_now = win32_notch::is_fullscreen_or_busy_active();
            self.core.set_fullscreen_game_mode(fs_now);
            let should_hide = self.vm.settings.fullscreen_auto_hide
                && self.vm.active_alarm.is_none()
                && !self.vm.expanded
                && fs_now;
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

    unsafe fn host_cell(hwnd: HWND) -> Option<&'static RefCell<IslandHost>> {
        let ptr_val = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        if ptr_val == 0 {
            None
        } else {
            Some(&*(ptr_val as *const RefCell<IslandHost>))
        }
    }

    unsafe fn run_context_menu(hwnd: HWND, cell: &RefCell<IslandHost>) {
        let snap = {
            let Ok(host) = cell.try_borrow() else { return; };
            host.menu_snapshot()
        };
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
        add(MENU_EXPLORER, "Buka File Explorer (Ctrl+Alt+E)", false);
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        add(MENU_SHAPE, "Mode Flush Notch (vs Pill)", snap.notch_mode);
        add(MENU_MINI, "Mode Ultra-Mini", snap.ultra_mini);
        add(MENU_MONITOR, &format!("Ganti Monitor ({})", snap.monitor_mode), false);
        add(MENU_THEME, "Mode Gelap", snap.is_dark);
        add(MENU_FS_HIDE, "Fullscreen Auto-Hide", snap.fullscreen_auto_hide);
        add(MENU_AUTOSTART, "Jalankan Saat Boot", snap.auto_start);
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        add(MENU_SYNC, "Sinkronisasi LAN Sekarang", false);
        add(MENU_RESTORE_TASKBAR, "Pulihkan Taskbar Windows", false);
        add(MENU_QUIT, "Keluar AWAKEN", false);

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

        if cmd != 0 {
            if let Some(c2) = host_cell(hwnd) {
                if let Ok(mut host) = c2.try_borrow_mut() {
                    host.dispatch_menu_cmd(cmd);
                }
            }
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let Some(cell) = host_cell(hwnd) else {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        };

        match msg {
            WM_APP_EVENT => {
                let should_destroy = {
                    let Ok(mut host) = cell.try_borrow_mut() else {
                        return 0;
                    };
                    !host.drain_events()
                };
                if should_destroy {
                    DestroyWindow(hwnd);
                }
                return 0;
            }
            WM_APP_MEDIA_WAKE => {
                if let Ok(mut host) = cell.try_borrow_mut() {
                    host.trigger_media_poll();
                }
                return 0;
            }
            WM_APP_PHASE2_ASYNC => {
                if let Ok(mut host) = cell.try_borrow_mut() {
                    host.drain_phase2_async();
                }
                return 0;
            }
            WM_POWERBROADCAST => {
                if let Ok(mut host) = cell.try_borrow_mut() {
                    if host.vm.settings.hud_osd && host.started_at.elapsed().as_millis() > 600 {
                        if wparam == PBT_APMPOWERSTATUSCHANGE {
                            let (bat, ac) = win_sys::battery_status();
                            host.vm.battery_pct = bat;
                            host.vm.ac_plugged = ac;
                            if host.last_ac_plugged != Some(ac) {
                                host.last_ac_plugged = Some(ac);
                                host.vm.push_hud(HudKind::Charger {
                                    plugged: ac,
                                    battery_pct: bat,
                                });
                                host.needs_redraw = true;
                            }
                        } else if wparam == PBT_POWERSETTINGCHANGE && lparam != 0 {
                            let pbs = &*(lparam as *const PowerBroadcastSetting);
                            if guid_eq(&pbs.power_setting, &GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS)
                                && pbs.data_length >= 1
                            {
                                let pct = pbs.data[0].min(100);
                                if host.last_brightness_pct != Some(pct) {
                                    host.last_brightness_pct = Some(pct);
                                    host.vm.push_hud(HudKind::Brightness { pct });
                                    host.needs_redraw = true;
                                }
                            }
                        }
                    }
                }
                return 1;
            }
            WM_APP_SHOW_ISLAND => {
                if let Ok(mut host) = cell.try_borrow_mut() {
                    host.show_window();
                    host.needs_redraw = true;
                }
                return 0;
            }
            WM_APP_OPEN_CONSOLE => {
                let core = {
                    let Ok(host) = cell.try_borrow() else { return 0; };
                    host.core.clone()
                };
                console_win::open_or_focus(core, None);
                return 0;
            }
            WM_TIMER => {
                if wparam == TIMER_HUD_CHECK {
                    KillTimer(hwnd, TIMER_HUD_CHECK);
                    if let Some((lvl, muted)) = win_audio::get_master_volume() {
                        if let Ok(mut host) = cell.try_borrow_mut() {
                            let pct = (lvl * 100.0).round() as u8;
                            host.vm.master_vol_pct = Some(pct);
                            host.vm.master_muted = muted;
                            if host.vm.settings.hud_osd {
                                let _ = win_sys::suppress_legacy_osd_window();
                                host.vm.push_hud(HudKind::Volume { pct, muted });
                                host.needs_redraw = true;
                            }
                        }
                    }
                } else if wparam == TIMER_DOWNLOADS_AUDIO {
                    // Downloads scan & COM default audio check run on a background worker thread.
                    if let Ok(mut host) = cell.try_borrow_mut() {
                        if host.vm.expanded && host.vm.active_tab == IslandTab::Controls {
                            host.vm.sys_stats = win_sys::sample_system_stats(&mut host.cpu_sampler);
                            host.needs_redraw = true;
                        }
                    }
                } else if wparam == TIMER_CLOCK_FS {
                    if let Ok(mut host) = cell.try_borrow_mut() {
                        let prev_min = host.vm.clock_hhmm.clone();
                        host.vm.refresh_clock();
                        if host.vm.settings.monitor_mode == "cursor" {
                            host.cached_monitor = None;
                        }
                        host.update_fullscreen_visibility();
                        if host.vm.hovered || host.vm.expanded || prev_min != host.vm.clock_hhmm {
                            host.vm.memory = win_sys::memory_metrics();
                            host.needs_redraw = true;
                        }
                    }
                } else if wparam == TIMER_HOVER_LEAVE {
                    KillTimer(hwnd, TIMER_HOVER_LEAVE);
                    if let Ok(mut host) = cell.try_borrow_mut() {
                        let mut pt = POINT { x: 0, y: 0 };
                        let _ = GetCursorPos(&mut pt);
                        let mut rc = std::mem::zeroed();
                        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rc);
                        let lx = (pt.x - rc.left) as f32 / host.dpi;
                        let ly = (pt.y - rc.top) as f32 / host.dpi;
                        let (bx, by, bw, bh) = host.vm.interactive_bounds(host.last_mode);
                        let still_in =
                            lx >= bx - 6.0 && lx <= bx + bw + 6.0 && ly >= by && ly <= by + bh + 8.0;
                        if !still_in {
                            host.vm.hovered = false;
                            host.vm.toast_paused = false;
                            host.vm.hover_pos = None;
                            if host.vm.expanded {
                                host.vm.expanded = false;
                            }
                            host.needs_redraw = true;
                        }
                    }
                }
                return 0;
            }
            WM_MOUSEMOVE => {
                if let Ok(mut host) = cell.try_borrow_mut() {
                    let lx = (lparam & 0xFFFF) as i16 as f32 / host.dpi;
                    let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / host.dpi;
                    let (bx, by, bw, bh) = host.vm.interactive_bounds(host.last_mode);
                    let inside =
                        lx >= bx - 4.0 && lx <= bx + bw + 4.0 && ly >= by && ly <= by + bh + 4.0;
                    host.vm.hover_pos = Some((lx, ly));
                    let mut hovered_changed = false;
                    if inside && !host.vm.hovered {
                        host.vm.hovered = true;
                        host.vm.toast_paused = true;
                        hovered_changed = true;
                        if host.vm.settings.monitor_mode == "cursor" {
                            host.cached_monitor = None;
                        }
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
                    if hovered_changed || inside || host.vm.expanded {
                        host.needs_redraw = true;
                    }
                }
                return 0;
            }
            WM_MOUSELEAVE => {
                if let Ok(mut host) = cell.try_borrow_mut() {
                    host.tracking_mouse = false;
                }
                SetTimer(hwnd, TIMER_HOVER_LEAVE, 120, None);
                return 0;
            }
            WM_LBUTTONDOWN => {
                if let Ok(mut host) = cell.try_borrow_mut() {
                    let lx = (lparam & 0xFFFF) as i16 as f32 / host.dpi;
                    let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / host.dpi;
                    if let Some(rect) = host
                        .hits
                        .iter()
                        .find(|h| lx >= h.x && lx <= h.x + h.w && ly >= h.y && ly <= h.y + h.h)
                        .cloned()
                    {
                        if rect.action == IslandAction::MediaSeekBar {
                            if host.is_jockie_active() {
                                let ratio = ((lx - rect.x) / rect.w.max(1.0)).clamp(0.0, 1.0);
                                host.jockie_session.seek_ratio(ratio, Instant::now());
                                host.resolve_and_apply_media();
                                host.needs_redraw = true;
                            }
                        } else {
                            host.perform_action(rect.action);
                        }
                    }
                }
                return 0;
            }
            WM_LBUTTONDBLCLK => {
                if let Ok(mut host) = cell.try_borrow_mut() {
                    if !host.vm.expanded && host.vm.active_alarm.is_none() {
                        host.vm.ultra_mini = !host.vm.ultra_mini;
                        host.vm.hovered = false;
                        host.needs_redraw = true;
                    }
                }
                return 0;
            }
            WM_RBUTTONUP => {
                run_context_menu(hwnd, cell);
                return 0;
            }
            WM_MOUSEWHEEL => {
                if let Ok(mut host) = cell.try_borrow_mut() {
                    if host.vm.expanded {
                        let delta = ((wparam >> 16) & 0xFFFF) as i16 as f32;
                        host.vm.scroll_target_y =
                            (host.vm.scroll_target_y - delta * 0.55).clamp(0.0, 600.0);
                        host.needs_redraw = true;
                    }
                }
                return 0;
            }
            WM_KEYDOWN => {
                let vk = wparam as u32;
                if let Ok(mut host) = cell.try_borrow_mut() {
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
                }
                return 0;
            }
            WM_TRAY_ICON => {
                let evt = (lparam & 0xFFFF) as u32;
                if evt == 0x0202 {
                    let core = {
                        let Ok(host) = cell.try_borrow() else { return 0; };
                        host.core.clone()
                    };
                    console_win::open_or_focus(core, None);
                } else if evt == 0x0205 {
                    run_context_menu(hwnd, cell);
                }
                return 0;
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                if let Ok(mut host) = cell.try_borrow_mut() {
                    host.cached_monitor = None;
                    host.reposition_and_render();
                }
                return 0;
            }
            WM_DESTROY => {
                KillTimer(hwnd, TIMER_CLOCK_FS);
                KillTimer(hwnd, TIMER_HOVER_LEAVE);
                KillTimer(hwnd, TIMER_HUD_CHECK);
                KillTimer(hwnd, TIMER_DOWNLOADS_AUDIO);
                if let Ok(mut host) = cell.try_borrow_mut() {
                    if host.power_notify != 0 {
                        let _ = UnregisterPowerSettingNotification(host.power_notify);
                        host.power_notify = 0;
                    }
                    if !host.win_event_hook.is_null() {
                        let _ = UnhookWinEvent(host.win_event_hook);
                        host.win_event_hook = ptr::null_mut();
                    }
                    host.remove_tray();
                }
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
            let (p2_tx, p2_rx) = mpsc::channel();
            core.events.set_island_hwnd(hwnd as isize);
            win32_notch::register_main_hwnd(hwnd as isize);
            win_media::set_media_wakeup(hwnd as usize, WM_APP_MEDIA_WAKE);

            let power_notify = RegisterPowerSettingNotification(
                hwnd as HANDLE,
                &GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS,
                0,
            );
            let win_event_hook =
                SetWinEventHook(0x8002, 0x8002, ptr::null_mut(), Some(osd_win_event_proc), 0, 0, 0);
            let (_, init_ac) = win_sys::battery_status();
            let init_audio_id = win_audio::current_default_audio_output()
                .map(|d| d.id)
                .unwrap_or_default();
            let lyric_sync_store = LyricSyncStore::load(&core.db.data_dir);

            let worker_tx = p2_tx.clone();
            let worker_stop = core.force_exit.clone();
            let worker_hwnd = hwnd as isize;
            std::thread::Builder::new()
                .name("awaken-dl-audio".into())
                .spawn(move || {
                    let mut prev_sizes: HashMap<String, u64> = HashMap::new();
                    while !worker_stop.load(Ordering::Relaxed) {
                        let downloads = win_sys::scan_active_downloads(&mut prev_sizes);
                        let default_audio = win_audio::current_default_audio_output();
                        IslandHost::send_p2(
                            &worker_tx,
                            worker_hwnd,
                            Phase2AsyncMsg::DownloadsAudio {
                                downloads,
                                default_audio,
                            },
                        );
                        std::thread::sleep(std::time::Duration::from_millis(1500));
                    }
                })
                .ok();

            let mut host = IslandHost {
                core: core.clone(),
                rx,
                p2_tx,
                p2_rx,
                hwnd,
                vm: IslandViewModel::new(core.settings()),
                renderer: IslandRenderer::new(),
                dib: None,
                hits: Vec::with_capacity(48),
                dpi: 1.0,
                cached_monitor: None,
                last_mode: CanvasMode::Compact,
                last_frame: Instant::now(),
                was_animating: false,
                needs_redraw: false,
                started_at: Instant::now(),
                tray_added: false,
                hidden_by_fs: false,
                tracking_mouse: false,
                smtc_media: MediaSnapshot::default(),
                jockie_session: DiscordJockieSession::default(),
                media_clock: MediaClock::default(),
                media_poll_inflight: false,
                current_track_key: String::new(),
                lyric_candidates: Vec::new(),
                lyric_sync_store,
                cpu_sampler: CpuSampler::default(),
                last_default_audio_id: init_audio_id,
                last_ac_plugged: Some(init_ac),
                last_brightness_pct: None,
                power_notify,
                win_event_hook,
            };
            host.sync_snapshot();
            host.add_tray();
            host.reposition_and_render();
            let raw_cell = Box::into_raw(Box::new(RefCell::new(host)));
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_cell as isize);
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SetTimer(hwnd, TIMER_CLOCK_FS, 1000, None);
            SetTimer(hwnd, TIMER_DOWNLOADS_AUDIO, 1500, None);
            {
                let mut h = (*raw_cell).borrow_mut();
                h.trigger_media_poll();
                h.spawn_audio_refresh();
            }
            win_sys::trim_working_set();

            if open_console_on_start {
                console_win::open_or_focus(core.clone(), None);
            }
            crate::taskbar_win::start_or_sync(core.clone());

            let mut msg: MSG = std::mem::zeroed();
            loop {
                let should_poll = {
                    let h = (*raw_cell).borrow();
                    !h.hidden_by_fs && (h.vm.is_animating() || h.needs_redraw)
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
                        let mut h = (*raw_cell).borrow_mut();
                        let now = Instant::now();
                        let dt = if !h.was_animating {
                            1.0 / 120.0
                        } else {
                            now.duration_since(h.last_frame).as_secs_f32().clamp(0.001, 0.033)
                        };
                        h.last_frame = now;
                        if h.vm.is_animating() {
                            if h.vm.media.playing {
                                h.vm.media_pos = h
                                    .media_clock
                                    .position(now, h.vm.media.duration);
                                h.vm.recompute_active_lyric();
                                if h.is_jockie_active()
                                    && h.jockie_session.duration > 15.0
                                    && h.media_clock.raw_position(now)
                                        >= h.jockie_session.duration + 3.0
                                {
                                    h.jockie_session.stop();
                                    h.resolve_and_apply_media();
                                }
                            }
                            h.vm.step_animation(dt);
                        }
                        h.needs_redraw = false;
                        h.reposition_and_render();
                        h.was_animating = h.vm.is_animating();
                        if !h.was_animating && h.last_mode != h.vm.canvas_mode() {
                            h.reposition_and_render();
                        }
                        h.was_animating
                    };
                    if animating {
                        let _ = DwmFlush();
                    }
                } else {
                    {
                        let mut h = (*raw_cell).borrow_mut();
                        h.was_animating = false;
                        h.last_frame = Instant::now();
                    }
                    let res = GetMessageW(&mut msg, ptr::null_mut(), 0, 0);
                    if res <= 0 {
                        break;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            crate::taskbar_win::shutdown_and_restore();
            drop(Box::from_raw(raw_cell));
            Ok(())
        }
    }
}

#[cfg(windows)]
pub use host::run;

#[cfg(target_os = "linux")]
pub use crate::linux_wayland::run_island as run;

#[cfg(not(any(windows, target_os = "linux")))]
pub fn run(_core: Arc<AppCore>, _open_console_on_start: bool) -> Result<(), String> {
    Err("Native Dynamic Island hanya didukung di Windows dan Linux Wayland.".into())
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
        ..Default::default()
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

    vm.snap_animations();
    save(&mut renderer, &vm, &mut hits, "01-island-compact-notch.png")?;

    vm.settings.notch_mode = false;
    vm.privacy = snap.media_privacy.clone();
    vm.snap_animations();
    save(&mut renderer, &vm, &mut hits, "02-island-pill-privacy.png")?;

    vm.settings.notch_mode = true;
    vm.privacy = MediaPrivacyStatus::default();
    vm.ultra_mini = true;
    vm.snap_animations();
    save(&mut renderer, &vm, &mut hits, "03-island-ultra-mini.png")?;

    vm.ultra_mini = false;
    vm.hovered = true;
    vm.snap_animations();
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
    vm.snap_animations();
    save(&mut renderer, &vm, &mut hits, "05-island-toast.png")?;

    vm.toast_queue.clear();
    vm.active_alarm = snap.alarms.first().cloned();
    vm.anim_phase = 1.2;
    vm.snap_animations();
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
    for (tab, file) in [
        (IslandTab::Overview, "07-island-tab-overview.png"),
        (IslandTab::Notifications, "08-island-tab-notifications.png"),
        (IslandTab::Upcoming, "09-island-tab-upcoming.png"),
        (IslandTab::QuickSettings, "10-island-tab-settings.png"),
    ] {
        vm.active_tab = tab;
        vm.snap_animations();
        save(&mut renderer, &vm, &mut hits, file)?;
    }

    // Phase 2 preview fixtures (deterministic offline album cover, lyrics, HUD, controls)
    let mut cover_px = vec![0u8; 64 * 64 * 4];
    for yy in 0..64u32 {
        for xx in 0..64u32 {
            let idx = ((yy * 64 + xx) * 4) as usize;
            let r = (30 + xx * 3).min(255) as u8;
            let g = (95 + yy * 2).min(255) as u8;
            let b = (180 + (63 - xx)).min(255) as u8;
            cover_px[idx] = r;
            cover_px[idx + 1] = g;
            cover_px[idx + 2] = b;
            cover_px[idx + 3] = 255;
        }
    }
    vm.album_cover = Some(DecodedCover {
        sig: 42,
        width: 64,
        height: 64,
        premul_rgba: cover_px,
    });
    vm.media = MediaSnapshot {
        available: true,
        title: "Nights".into(),
        artist: "Frank Ocean".into(),
        album: "Blonde".into(),
        app: "Spotify.exe".into(),
        duration: 307.0,
        playing: true,
        playback_rate: 1.0,
        has_timeline: true,
        ..Default::default()
    };
    vm.media_pos = 94.0;
    vm.lyric_lines = lyrics::parse_lrc(
        "[01:28.00]Round your city, round the clock\n[01:32.00]Everybody needs you\n[01:36.00]No, you can't make everybody equal\n[01:41.00]Although you got beaucoup family\n",
    );
    vm.lyric_translations = vec![
        "Mengelilingi kotamu, sepanjang waktu".into(),
        "Semua orang membutuhkanmu".into(),
        "Tidak, kau tak bisa menyamakan semua orang".into(),
        "Meski kau punya banyak keluarga".into(),
    ];
    vm.settings.auto_lyrics = true;
    vm.settings.lyrics_translate = true;
    vm.settings.lyrics_lang = "id".into();
    vm.lyric_source = "LRCLIB".into();
    vm.lyric_candidates_count = 3;
    vm.lyric_candidate_idx = 0;
    vm.recompute_active_lyric();
    vm.anim_phase = 0.9;

    // 15: Live synced lyrics strip with translation
    vm.expanded = false;
    vm.hovered = false;
    vm.active_hud = None;
    vm.snap_animations();
    save(&mut renderer, &vm, &mut hits, "15-island-media-lyrics.png")?;

    // 16: Volume HUD
    vm.push_hud(HudKind::Volume { pct: 68, muted: false });
    vm.snap_animations();
    save(&mut renderer, &vm, &mut hits, "16-island-hud-volume.png")?;

    // 17: Audio Device Bluetooth HUD
    vm.push_hud(HudKind::AudioDevice {
        name: "Sony WH-1000XM5".into(),
        is_bluetooth: true,
        battery_pct: Some(82),
    });
    vm.snap_animations();
    save(&mut renderer, &vm, &mut hits, "17-island-hud-audio-bt.png")?;

    // 18: Expanded Music Tab with synced lyrics + translation
    vm.active_hud = None;
    vm.expanded = true;
    vm.active_tab = IslandTab::Music;
    vm.snap_animations();
    save(&mut renderer, &vm, &mut hits, "18-island-tab-music.png")?;

    // 19: Expanded Controls -> System sub-tab
    vm.active_tab = IslandTab::Controls;
    vm.control_subtab = ControlSubTab::System;
    vm.sys_stats = win_sys::SystemStats {
        cpu_pct: 24,
        ram_pct: 58,
        ram_used_gb: 9.3,
        ram_total_gb: 16.0,
    };
    vm.battery_pct = Some(86);
    vm.ac_plugged = true;
    vm.ping_ms = Some(Ok(18));
    vm.master_vol_pct = Some(68);
    vm.snap_animations();
    save(&mut renderer, &vm, &mut hits, "19-island-tab-controls-system.png")?;

    // 20: Expanded Controls -> Audio sub-tab
    vm.control_subtab = ControlSubTab::Audio;
    vm.audio_devices = vec![
        AudioOutputDevice {
            id: "dev-1".into(),
            name: "Sony WH-1000XM5".into(),
            is_default: true,
            is_bluetooth: true,
            battery_pct: Some(82),
        },
        AudioOutputDevice {
            id: "dev-2".into(),
            name: "Realtek(R) Audio Speakers".into(),
            is_default: false,
            is_bluetooth: false,
            battery_pct: None,
        },
        AudioOutputDevice {
            id: "dev-3".into(),
            name: "LG UltraGear HDMI Audio".into(),
            is_default: false,
            is_bluetooth: false,
            battery_pct: None,
        },
    ];
    vm.snap_animations();
    save(&mut renderer, &vm, &mut hits, "20-island-tab-controls-audio.png")?;

    console_ui::render_console_previews(out_dir, &snap)?;
    crate::taskbar_ui::render_taskbar_previews(out_dir)?;
    crate::explorer_ui::render_explorer_previews(out_dir)?;
    crate::launcher::render_launcher_previews(out_dir)?;
    crate::start_menu::render_start_menu_previews(out_dir)?;
    Ok(())
}
