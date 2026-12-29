use std::time::Instant;

#[derive(Clone, Debug)]
pub struct MediaSnapshot {
    pub available: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub app: String,
    pub duration: f64,
    pub playing: bool,
    pub playback_rate: f64,
    pub thumbnail_raw: Option<Vec<u8>>,
    pub thumb_sig: u64,
    pub sampled_at: Instant,
    pub raw_position: f64,
    pub last_updated_ticks: i64,
    pub sampled_utc_ticks: i64,
    pub has_timeline: bool,
}

impl Default for MediaSnapshot {
    fn default() -> Self {
        Self {
            available: false,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            app: String::new(),
            duration: 0.0,
            playing: false,
            playback_rate: 1.0,
            thumbnail_raw: None,
            thumb_sig: 0,
            sampled_at: Instant::now(),
            raw_position: 0.0,
            last_updated_ticks: 0,
            sampled_utc_ticks: 0,
            has_timeline: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct DecodedCover {
    pub sig: u64,
    pub width: u32,
    pub height: u32,
    pub premul_rgba: Vec<u8>,
}

/// Decode raw PNG/JPEG SMTC thumbnail bytes into a compact 64x64 premultiplied RGBA buffer
/// suitable for `tiny-skia::PixmapRef`.
pub fn decode_album_cover(sig: u64, raw: &[u8]) -> Option<DecodedCover> {
    if raw.is_empty() {
        return None;
    }
    let img = image::load_from_memory(raw).ok()?;
    let resized = img
        .resize_to_fill(64, 64, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let width = resized.width();
    let height = resized.height();
    let mut premul_rgba = resized.into_raw();
    for px in premul_rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if a < 255 {
            px[0] = ((px[0] as u32 * a + 127) / 255) as u8;
            px[1] = ((px[1] as u32 * a + 127) / 255) as u8;
            px[2] = ((px[2] as u32 * a + 127) / 255) as u8;
        }
    }
    Some(DecodedCover {
        sig,
        width,
        height,
        premul_rgba,
    })
}

/// Steady playhead clock modeled on Luna Land's SMTC sync engine.
/// Prevents pause/resume time-warps when players resend a stale `(Position, LastUpdatedTime)` tuple,
/// resets to `0.0` when track changes before timeline updates, ignores tiny jitter (<= 0.25s),
/// and snaps cleanly on seeks, state transitions, or >0.25s drift.
#[derive(Clone, Debug)]
pub struct MediaClock {
    last_timeline_key: Option<(i64, i64)>,
    pub base_pos: f64,
    pub base_at: Instant,
    pub playing: bool,
    pub rate: f64,
}

impl Default for MediaClock {
    fn default() -> Self {
        Self {
            last_timeline_key: None,
            base_pos: 0.0,
            base_at: Instant::now(),
            playing: false,
            rate: 1.0,
        }
    }
}

impl MediaClock {
    pub const TOLERANCE_SEC: f64 = 0.25;

    pub fn raw_position(&self, now: Instant) -> f64 {
        if !self.playing {
            return self.base_pos.max(0.0);
        }
        let dt = now.saturating_duration_since(self.base_at).as_secs_f64();
        (self.base_pos + dt * self.rate).max(0.0)
    }

    pub fn position(&self, now: Instant, duration: f64) -> f64 {
        let p = self.raw_position(now);
        if duration.is_finite() && duration > 0.0 {
            p.clamp(0.0, duration)
        } else {
            p
        }
    }

    pub fn reset(&mut self, now: Instant) {
        self.last_timeline_key = None;
        self.base_pos = 0.0;
        self.base_at = now;
        self.playing = false;
        self.rate = 1.0;
    }

    /// Apply a new SMTC snapshot. Returns `true` if the playhead was re-anchored.
    pub fn apply(&mut self, snap: &MediaSnapshot, track_changed: bool, now: Instant) -> bool {
        let safe_rate = if snap.playback_rate.is_finite() && (0.25..=4.0).contains(&snap.playback_rate)
        {
            snap.playback_rate
        } else {
            1.0
        };
        let timeline_key = if snap.has_timeline {
            Some(((snap.raw_position * 1000.0).round() as i64, snap.last_updated_ticks))
        } else {
            None
        };
        let prev_key = self.last_timeline_key;
        let prev_ticks = prev_key.map(|(_, t)| t).unwrap_or(0);
        let timeline_changed = timeline_key.is_some() && timeline_key != prev_key;
        let fresh = timeline_changed;
        self.last_timeline_key = timeline_key;

        let cur_raw = if track_changed {
            0.0
        } else {
            self.raw_position(now)
        };
        let resuming = !self.playing && snap.playing && !track_changed;
        let ticks_advanced = snap.last_updated_ticks != prev_ticks;

        let mut reported_pos = if fresh {
            let mut p = snap.raw_position.max(0.0);
            if snap.playing
                && snap.last_updated_ticks > 125_911_584_000_000_000
                && snap.sampled_utc_ticks >= snap.last_updated_ticks
                && (ticks_advanced || track_changed)
            {
                let elapsed =
                    (snap.sampled_utc_ticks - snap.last_updated_ticks) as f64 / 10_000_000.0;
                let stale_resume = resuming && elapsed > 2.0;
                let stale_track_start =
                    track_changed && snap.raw_position < 0.05 && elapsed > 2.5;
                if !stale_resume && !stale_track_start && (0.0..3600.0).contains(&elapsed) {
                    p += elapsed * safe_rate;
                }
            }
            if snap.playing {
                let handoff = now.saturating_duration_since(snap.sampled_at).as_secs_f64();
                if handoff > 0.0 && handoff < 10.0 {
                    p += handoff * safe_rate;
                }
            }
            p
        } else {
            cur_raw
        };

        if !reported_pos.is_finite() {
            reported_pos = 0.0;
        }
        if snap.duration.is_finite() && snap.duration > 0.0 {
            reported_pos = reported_pos.clamp(0.0, snap.duration);
        } else {
            reported_pos = reported_pos.max(0.0);
        }

        let state_changed = track_changed
            || snap.playing != self.playing
            || (safe_rate - self.rate).abs() > 0.01;
        let drifted = fresh && (reported_pos - cur_raw).abs() > Self::TOLERANCE_SEC;

        if state_changed || drifted {
            self.base_pos = reported_pos;
            self.base_at = now;
            self.playing = snap.playing;
            self.rate = safe_rate;
            true
        } else {
            false
        }
    }
}

pub fn clean_app_name(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let lower = raw.to_ascii_lowercase();
    if lower.contains("jockie") {
        return "Discord · Jockie".into();
    }
    if lower.contains("discord") {
        return "Discord".into();
    }
    if lower.contains("spotify") {
        return "Spotify".into();
    }
    if lower.contains("chrome") {
        return "Chrome".into();
    }
    if lower.contains("msedge") || lower.contains("edge") {
        return "Edge".into();
    }
    if lower.contains("firefox") {
        return "Firefox".into();
    }
    if lower.contains("brave") {
        return "Brave".into();
    }
    if lower.contains("applemusic") {
        return "Apple Music".into();
    }
    if lower.contains("vlc") {
        return "VLC".into();
    }
    raw.split(['!', '.', '\\', '/'])
        .rfind(|seg| !seg.is_empty() && !seg.eq_ignore_ascii_case("exe"))
        .unwrap_or(raw)
        .to_string()
}

pub fn format_track_time(sec: f64) -> String {
    if !sec.is_finite() || sec < 0.0 {
        return "0:00".into();
    }
    let total = sec.floor() as u64;
    let m = total / 60;
    let s = total % 60;
    format!("{m}:{s:02}")
}

#[cfg(windows)]
mod imp {
    use super::MediaSnapshot;
    use std::hash::{Hash, Hasher};
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
    use std::sync::mpsc::{self, SyncSender};
    use std::sync::{Arc, OnceLock};
    use std::time::Instant;
    use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
    use windows::Media::Control::{
        CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession,
        GlobalSystemMediaTransportControlsSessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus, MediaPropertiesChangedEventArgs,
        PlaybackInfoChangedEventArgs, SessionsChangedEventArgs, TimelinePropertiesChangedEventArgs,
    };
    use windows::Storage::Streams::{DataReader, InputStreamOptions};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

    static WAKE_HWND: AtomicIsize = AtomicIsize::new(0);
    static WAKE_MSG: AtomicU32 = AtomicU32::new(0);

    pub fn set_media_wakeup(hwnd_raw: usize, msg: u32) {
        WAKE_HWND.store(hwnd_raw as isize, Ordering::Release);
        WAKE_MSG.store(msg, Ordering::Release);
    }

    fn notify_ui_wake() {
        let hwnd = WAKE_HWND.load(Ordering::Acquire) as HWND;
        let msg = WAKE_MSG.load(Ordering::Acquire);
        if !hwnd.is_null() && msg != 0 {
            unsafe {
                let _ = PostMessageW(hwnd, msg, 0, 0);
            }
        }
    }

    enum MediaControlCmd {
        PlayPause,
        Next,
        Prev,
    }

    enum WorkerCmd {
        Poll {
            cached_thumb_sig: Option<u64>,
            reply: Box<dyn FnOnce(MediaSnapshot) + Send>,
        },
        Control(MediaControlCmd),
    }

    struct WorkerState {
        manager: Option<GlobalSystemMediaTransportControlsSessionManager>,
        manager_token: Option<EventRegistrationToken>,
        sessions_token: Option<EventRegistrationToken>,
        session: Option<GlobalSystemMediaTransportControlsSession>,
        props_token: Option<EventRegistrationToken>,
        timeline_token: Option<EventRegistrationToken>,
        playback_token: Option<EventRegistrationToken>,
        session_dirty: Arc<AtomicBool>,
        props_dirty: Arc<AtomicBool>,
        cached_app: String,
        cached_title: String,
        cached_artist: String,
        cached_album: String,
        cached_thumb_sig: u64,
        cached_duration: f64,
        last_position: f64,
        last_raw_pos: f64,
        last_updated_ticks: i64,
    }

    impl WorkerState {
        fn new() -> Self {
            Self {
                manager: None,
                manager_token: None,
                sessions_token: None,
                session: None,
                props_token: None,
                timeline_token: None,
                playback_token: None,
                session_dirty: Arc::new(AtomicBool::new(true)),
                props_dirty: Arc::new(AtomicBool::new(true)),
                cached_app: String::new(),
                cached_title: String::new(),
                cached_artist: String::new(),
                cached_album: String::new(),
                cached_thumb_sig: 0,
                cached_duration: -1.0,
                last_position: 0.0,
                last_raw_pos: 0.0,
                last_updated_ticks: 0,
            }
        }

        fn detach_session(&mut self) {
            if let Some(sess) = self.session.take() {
                if let Some(tok) = self.props_token.take() {
                    let _ = sess.RemoveMediaPropertiesChanged(tok);
                }
                if let Some(tok) = self.timeline_token.take() {
                    let _ = sess.RemoveTimelinePropertiesChanged(tok);
                }
                if let Some(tok) = self.playback_token.take() {
                    let _ = sess.RemovePlaybackInfoChanged(tok);
                }
            } else {
                self.props_token = None;
                self.timeline_token = None;
                self.playback_token = None;
            }
            self.cached_app.clear();
            self.cached_title.clear();
            self.cached_artist.clear();
            self.cached_album.clear();
            self.cached_thumb_sig = 0;
            self.cached_duration = -1.0;
            self.last_position = 0.0;
            self.last_raw_pos = 0.0;
            self.last_updated_ticks = 0;
            self.props_dirty.store(true, Ordering::Release);
        }

        fn detach_manager(&mut self) {
            self.detach_session();
            if let Some(mgr) = self.manager.take() {
                if let Some(tok) = self.manager_token.take() {
                    let _ = mgr.RemoveCurrentSessionChanged(tok);
                }
                if let Some(tok) = self.sessions_token.take() {
                    let _ = mgr.RemoveSessionsChanged(tok);
                }
            } else {
                self.manager_token = None;
                self.sessions_token = None;
            }
            self.session_dirty.store(true, Ordering::Release);
        }

        fn choose_best_session(
            mgr: &GlobalSystemMediaTransportControlsSessionManager,
        ) -> Option<GlobalSystemMediaTransportControlsSession> {
            let current = mgr.GetCurrentSession().ok();
            let current_app = current
                .as_ref()
                .and_then(|s| s.SourceAppUserModelId().ok())
                .map(|s| s.to_string_lossy());

            let score_session = |s: &GlobalSystemMediaTransportControlsSession| -> u8 {
                let playing = s
                    .GetPlaybackInfo()
                    .ok()
                    .and_then(|p| p.PlaybackStatus().ok())
                    .map(|st| {
                        st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
                    })
                    .unwrap_or(false);
                let has_tl = s
                    .GetTimelineProperties()
                    .ok()
                    .and_then(|t| Some(t.EndTime().ok()?.Duration > t.StartTime().ok()?.Duration))
                    .unwrap_or(false);
                let is_cur = current_app
                    .as_deref()
                    .zip(
                        s.SourceAppUserModelId()
                            .ok()
                            .map(|v| v.to_string_lossy())
                            .as_deref(),
                    )
                    .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b));
                let mut sc = 0u8;
                if playing {
                    sc += 8;
                }
                if has_tl {
                    sc += 4;
                }
                if is_cur {
                    sc += 2;
                }
                sc
            };

            let mut best: Option<(u8, GlobalSystemMediaTransportControlsSession)> = None;
            if let Ok(list) = mgr.GetSessions() {
                let n = list.Size().unwrap_or(0);
                for i in 0..n {
                    if let Ok(s) = list.GetAt(i) {
                        let sc = score_session(&s);
                        if best.as_ref().is_none_or(|(bs, _)| sc > *bs) {
                            best = Some((sc, s));
                        }
                    }
                }
            }
            best.map(|(_, s)| s).or(current)
        }

        fn ensure_session(&mut self) -> Option<GlobalSystemMediaTransportControlsSession> {
            if self.manager.is_none() {
                let op = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().ok()?;
                let mgr = op.get().ok()?;
                let sd = self.session_dirty.clone();
                let pd = self.props_dirty.clone();
                let handler = TypedEventHandler::<
                    GlobalSystemMediaTransportControlsSessionManager,
                    CurrentSessionChangedEventArgs,
                >::new(move |_, _| {
                    sd.store(true, Ordering::Release);
                    pd.store(true, Ordering::Release);
                    notify_ui_wake();
                    Ok(())
                });
                self.manager_token = mgr.CurrentSessionChanged(&handler).ok();

                let sd2 = self.session_dirty.clone();
                let sh = TypedEventHandler::<
                    GlobalSystemMediaTransportControlsSessionManager,
                    SessionsChangedEventArgs,
                >::new(move |_, _| {
                    sd2.store(true, Ordering::Release);
                    notify_ui_wake();
                    Ok(())
                });
                self.sessions_token = mgr.SessionsChanged(&sh).ok();

                self.manager = Some(mgr);
                self.session_dirty.store(true, Ordering::Release);
            }

            if self.session_dirty.swap(false, Ordering::AcqRel) || self.session.is_none() {
                let mgr = self.manager.as_ref()?;
                let Some(chosen) = Self::choose_best_session(mgr) else {
                    self.detach_session();
                    return None;
                };
                let chosen_app = chosen
                    .SourceAppUserModelId()
                    .map(|s| s.to_string_lossy())
                    .unwrap_or_default();
                let same_session = match self.session.as_ref() {
                    Some(cur) => {
                        use windows::core::{IUnknown, Interface};
                        match (cur.cast::<IUnknown>(), chosen.cast::<IUnknown>()) {
                            (Ok(a), Ok(b)) => a == b,
                            _ => {
                                !chosen_app.is_empty()
                                    && chosen_app.eq_ignore_ascii_case(&self.cached_app)
                            }
                        }
                    }
                    None => false,
                };
                if !same_session {
                    self.detach_session();
                    let pd = self.props_dirty.clone();
                    let handler = TypedEventHandler::<
                        GlobalSystemMediaTransportControlsSession,
                        MediaPropertiesChangedEventArgs,
                    >::new(move |_, _| {
                        pd.store(true, Ordering::Release);
                        notify_ui_wake();
                        Ok(())
                    });
                    self.props_token = chosen.MediaPropertiesChanged(&handler).ok();

                    let tl_handler = TypedEventHandler::<
                        GlobalSystemMediaTransportControlsSession,
                        TimelinePropertiesChangedEventArgs,
                    >::new(move |_, _| {
                        notify_ui_wake();
                        Ok(())
                    });
                    self.timeline_token = chosen.TimelinePropertiesChanged(&tl_handler).ok();

                    let sd_pb = self.session_dirty.clone();
                    let pb_handler = TypedEventHandler::<
                        GlobalSystemMediaTransportControlsSession,
                        PlaybackInfoChangedEventArgs,
                    >::new(move |_, _| {
                        sd_pb.store(true, Ordering::Release);
                        notify_ui_wake();
                        Ok(())
                    });
                    self.playback_token = chosen.PlaybackInfoChanged(&pb_handler).ok();

                    self.cached_app = chosen_app;
                    self.session = Some(chosen);
                    self.props_dirty.store(true, Ordering::Release);
                }
            }

            self.session.clone()
        }

        fn send_control(&mut self, cmd: MediaControlCmd) {
            let fallback_vk = match cmd {
                MediaControlCmd::PlayPause => 0xB3u8,
                MediaControlCmd::Next => 0xB0u8,
                MediaControlCmd::Prev => 0xB1u8,
            };
            let ok = if let Some(sess) = self.ensure_session() {
                match cmd {
                    MediaControlCmd::PlayPause => sess
                        .TryTogglePlayPauseAsync()
                        .and_then(|op| op.get())
                        .unwrap_or(false),
                    MediaControlCmd::Next => sess
                        .TrySkipNextAsync()
                        .and_then(|op| op.get())
                        .unwrap_or(false),
                    MediaControlCmd::Prev => sess
                        .TrySkipPreviousAsync()
                        .and_then(|op| op.get())
                        .unwrap_or(false),
                }
            } else {
                false
            };
            if !ok {
                crate::win_sys::send_vk(fallback_vk);
            }
            notify_ui_wake();
        }

        fn query(&mut self, caller_thumb_sig: Option<u64>) -> MediaSnapshot {
            let Some(session) = self.ensure_session() else {
                return MediaSnapshot::default();
            };

            let playback_info = match session.GetPlaybackInfo() {
                Ok(p) => Some(p),
                Err(_) => {
                    self.detach_manager();
                    let Some(s2) = self.ensure_session() else {
                        return MediaSnapshot::default();
                    };
                    s2.GetPlaybackInfo().ok()
                }
            };
            let Some(session) = self.session.clone() else {
                return MediaSnapshot::default();
            };

            let playing = playback_info
                .as_ref()
                .and_then(|p| p.PlaybackStatus().ok())
                .map(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
                .unwrap_or(false);
            let playback_rate = playback_info
                .as_ref()
                .and_then(|p| p.PlaybackRate().ok())
                .and_then(|r| r.GetDouble().ok())
                .filter(|&v| v.is_finite() && (0.25..=4.0).contains(&v))
                .unwrap_or(1.0);

            let mut position = 0.0f64;
            let mut raw_position = 0.0f64;
            let mut duration = 0.0f64;
            let mut last_updated_ticks = 0i64;
            let sampled_at = Instant::now();
            let sampled_utc_ticks = win_utc_ticks();
            if let Ok(timeline) = session.GetTimelineProperties() {
                let start_sec = timeline
                    .StartTime()
                    .map(|s| (s.Duration as f64) / 10_000_000.0)
                    .unwrap_or(0.0)
                    .max(0.0);
                if let Ok(pos) = timeline.Position() {
                    raw_position = ((pos.Duration as f64) / 10_000_000.0 - start_sec).max(0.0);
                    position = raw_position;
                }
                if let Ok(end) = timeline.EndTime() {
                    duration = ((end.Duration as f64) / 10_000_000.0 - start_sec).max(0.0);
                }
                if let Ok(updated) = timeline.LastUpdatedTime() {
                    last_updated_ticks = updated.UniversalTime;
                    if playing
                        && updated.UniversalTime > 125_911_584_000_000_000
                        && sampled_utc_ticks > updated.UniversalTime
                    {
                        let elapsed =
                            (sampled_utc_ticks - updated.UniversalTime) as f64 / 10_000_000.0;
                        let suspicious_stale_zero = raw_position < 0.05
                            && elapsed > 12.0
                            && self.props_dirty.load(Ordering::Acquire);
                        if !suspicious_stale_zero && elapsed > 0.0 && elapsed < 3600.0 {
                            position += elapsed * playback_rate;
                        }
                    }
                    self.last_updated_ticks = updated.UniversalTime;
                }
                self.last_raw_pos = raw_position;
            }
            let has_timeline = duration.is_finite() && duration > 0.0;
            if !position.is_finite() {
                position = 0.0;
            }
            if !duration.is_finite() {
                duration = 0.0;
            }
            if duration > 0.0 {
                position = position.clamp(0.0, duration);
            }

            let duration_changed =
                self.cached_duration >= 0.0 && (duration - self.cached_duration).abs() > 1.5;
            let pos_jumped_back = position + 3.0 < self.last_position;
            self.last_position = position;
            let need_props = self.props_dirty.swap(false, Ordering::AcqRel)
                || self.cached_title.is_empty()
                || duration_changed
                || pos_jumped_back
                || (self.cached_thumb_sig != 0 && caller_thumb_sig != Some(self.cached_thumb_sig));

            let mut thumbnail_raw = None;
            if need_props {
                if let Ok(props_op) = session.TryGetMediaPropertiesAsync() {
                    if let Ok(props) = props_op.get() {
                        let title = props.Title().map(|s| s.to_string_lossy()).unwrap_or_default();
                        let artist =
                            props.Artist().map(|s| s.to_string_lossy()).unwrap_or_default();
                        let album = props
                            .AlbumTitle()
                            .map(|s| s.to_string_lossy())
                            .unwrap_or_default();
                        let same_meta = !title.is_empty()
                            && title == self.cached_title
                            && artist == self.cached_artist
                            && album == self.cached_album
                            && self.cached_thumb_sig != 0
                            && caller_thumb_sig == Some(self.cached_thumb_sig);
                        if !same_meta {
                            let mut thumb_size = 0u64;
                            if let Ok(thumb_ref) = props.Thumbnail() {
                                if let Ok(stream_op) = thumb_ref.OpenReadAsync() {
                                    if let Ok(stream) = stream_op.get() {
                                        let size = stream.Size().unwrap_or(0);
                                        thumb_size = size;
                                        let sig_now = hash_sig(&title, &artist, thumb_size);
                                        if caller_thumb_sig != Some(sig_now)
                                            && size > 0
                                            && size <= 512 * 1024
                                        {
                                            if let Ok(input) = stream.GetInputStreamAt(0) {
                                                if let Ok(reader) =
                                                    DataReader::CreateDataReader(&input)
                                                {
                                                    let _ = reader.SetInputStreamOptions(
                                                        InputStreamOptions::ReadAhead,
                                                    );
                                                    if let Ok(load_op) =
                                                        reader.LoadAsync(size as u32)
                                                    {
                                                        if let Ok(loaded) = load_op.get() {
                                                            let mut buf = vec![0u8; loaded as usize];
                                                            if reader.ReadBytes(&mut buf).is_ok() {
                                                                thumbnail_raw = Some(buf);
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            self.cached_title = title;
                            self.cached_artist = artist;
                            self.cached_album = album;
                            // Do not cache a non-zero sig for skipped (>512KB) or empty covers;
                            // otherwise the UI never receives it and re-polls properties every tick.
                            self.cached_thumb_sig = if thumb_size > 0
                                && thumb_size <= 512 * 1024
                                && (thumbnail_raw.is_some()
                                    || caller_thumb_sig
                                        == Some(hash_sig(
                                            &self.cached_title,
                                            &self.cached_artist,
                                            thumb_size,
                                        )))
                            {
                                hash_sig(&self.cached_title, &self.cached_artist, thumb_size)
                            } else {
                                0
                            };
                        }
                    }
                }
                self.cached_duration = duration;
            }

            MediaSnapshot {
                available: !self.cached_title.is_empty() || playing,
                title: self.cached_title.clone(),
                artist: self.cached_artist.clone(),
                album: self.cached_album.clone(),
                app: self.cached_app.clone(),
                duration,
                playing,
                playback_rate,
                thumbnail_raw,
                thumb_sig: self.cached_thumb_sig,
                sampled_at,
                raw_position,
                last_updated_ticks,
                sampled_utc_ticks,
                has_timeline,
            }
        }
    }

    static WORKER_TX: OnceLock<SyncSender<WorkerCmd>> = OnceLock::new();

    fn worker_tx() -> &'static SyncSender<WorkerCmd> {
        WORKER_TX.get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel::<WorkerCmd>(8);
            let _ = std::thread::Builder::new()
                .name("awaken-media".into())
                .stack_size(512 * 1024)
                .spawn(move || {
                    unsafe {
                        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    }
                    let mut state = WorkerState::new();
                    while let Ok(cmd) = rx.recv() {
                        match cmd {
                            WorkerCmd::Poll {
                                cached_thumb_sig,
                                reply,
                            } => {
                                let snap = state.query(cached_thumb_sig);
                                reply(snap);
                            }
                            WorkerCmd::Control(ctrl) => state.send_control(ctrl),
                        }
                    }
                    state.detach_manager();
                });
            tx
        })
    }

    fn hash_sig(title: &str, artist: &str, size: u64) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        title.hash(&mut h);
        artist.hash(&mut h);
        size.hash(&mut h);
        h.finish()
    }

    pub fn request_media_poll<F>(cached_thumb_sig: Option<u64>, on_done: F) -> bool
    where
        F: FnOnce(MediaSnapshot) + Send + 'static,
    {
        worker_tx()
            .try_send(WorkerCmd::Poll {
                cached_thumb_sig,
                reply: Box::new(on_done),
            })
            .is_ok()
    }

    pub fn media_play_pause() {
        let _ = worker_tx().try_send(WorkerCmd::Control(MediaControlCmd::PlayPause));
    }

    pub fn media_next() {
        let _ = worker_tx().try_send(WorkerCmd::Control(MediaControlCmd::Next));
    }

    pub fn media_prev() {
        let _ = worker_tx().try_send(WorkerCmd::Control(MediaControlCmd::Prev));
    }

    fn win_utc_ticks() -> i64 {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
        let mut ft = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        unsafe { GetSystemTimeAsFileTime(&mut ft) };
        ((ft.dwHighDateTime as i64) << 32) | (ft.dwLowDateTime as i64)
    }
}

#[cfg(windows)]
pub use imp::{
    media_next, media_play_pause, media_prev, request_media_poll, set_media_wakeup,
};

#[cfg(target_os = "linux")]
pub use crate::linux_sys::{media_next, media_play_pause, media_prev};
#[cfg(target_os = "linux")]
pub fn set_media_wakeup(_hwnd_raw: usize, _msg: u32) {}
#[cfg(target_os = "linux")]
pub fn request_media_poll<F>(_cached_thumb_sig: Option<u64>, on_done: F) -> bool
where
    F: FnOnce(MediaSnapshot) + Send + 'static,
{
    let _ = std::thread::Builder::new()
        .name("awaken-mpris".into())
        .spawn(move || {
            on_done(crate::linux_sys::poll_media_snapshot());
        });
    true
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn set_media_wakeup(_hwnd_raw: usize, _msg: u32) {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn request_media_poll<F>(_cached_thumb_sig: Option<u64>, on_done: F) -> bool
where
    F: FnOnce(MediaSnapshot) + Send + 'static,
{
    on_done(MediaSnapshot::default());
    true
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn media_play_pause() {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn media_next() {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn media_prev() {}
