use crate::events::EventBus;
use crate::win_media::MediaSnapshot;
use std::hash::{Hash, Hasher};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Instant;

#[derive(Clone, Debug, PartialEq)]
pub enum DiscordJockieEvent {
    Started {
        title: String,
        artist: String,
        position: Option<f64>,
        duration: Option<f64>,
        dedup_key: String,
        cover_bytes: Option<Vec<u8>>,
    },
    Paused,
    Resumed,
    Stopped,
}

fn cover_hash(title: &str, artist: &str, len: usize) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    "jockie".hash(&mut h);
    title.hash(&mut h);
    artist.hash(&mut h);
    len.hash(&mut h);
    h.finish()
}

/// Virtual playhead session for Jockie Music tracks played via Discord voice channel.
#[derive(Clone, Debug)]
pub struct DiscordJockieSession {
    pub active: bool,
    pub title: String,
    pub artist: String,
    pub duration: f64,
    pub playing: bool,
    pub base_pos: f64,
    pub base_at: Instant,
    pub last_dedup_key: String,
    pub cover_bytes: Option<Vec<u8>>,
    pub cover_sig: u64,
    pub version: u64,
}

impl Default for DiscordJockieSession {
    fn default() -> Self {
        Self {
            active: false,
            title: String::new(),
            artist: String::new(),
            duration: 0.0,
            playing: false,
            base_pos: 0.0,
            base_at: Instant::now(),
            last_dedup_key: String::new(),
            cover_bytes: None,
            cover_sig: 0,
            version: 0,
        }
    }
}

impl DiscordJockieSession {
    pub fn current_position(&self, now: Instant) -> f64 {
        let pos = if self.playing {
            self.base_pos + now.saturating_duration_since(self.base_at).as_secs_f64()
        } else {
            self.base_pos
        };
        let clamped = pos.max(0.0);
        if self.duration.is_finite() && self.duration > 0.5 {
            clamped.min(self.duration)
        } else {
            clamped
        }
    }

    /// Returns `true` if session state meaningfully changed and callers should re-resolve media.
    pub fn apply_event(&mut self, event: DiscordJockieEvent, now: Instant) -> bool {
        match event {
            DiscordJockieEvent::Started {
                title,
                artist,
                position,
                duration,
                dedup_key,
                cover_bytes,
            } => {
                if self.active && dedup_key == self.last_dedup_key {
                    let mut changed = false;
                    if let Some(cb) = cover_bytes {
                        if self.cover_bytes.is_none() && !cb.is_empty() {
                            self.cover_sig = cover_hash(&title, &artist, cb.len());
                            self.cover_bytes = Some(cb);
                            changed = true;
                        }
                    }
                    if let Some(dur) = duration {
                        if dur >= 15.0 && (dur - self.duration).abs() > 1.0 {
                            self.duration = dur;
                            changed = true;
                        }
                    }
                    if let Some(pos) = position {
                        let cur = self.current_position(now);
                        if (pos - cur).abs() > 1.2 {
                            self.base_pos = pos.max(0.0);
                            self.base_at = now;
                            self.playing = true;
                            changed = true;
                        }
                    } else if !self.playing {
                        self.base_at = now;
                        self.playing = true;
                        changed = true;
                    }
                    return changed;
                }
                self.cover_sig = cover_bytes
                    .as_ref()
                    .filter(|b| !b.is_empty())
                    .map(|b| cover_hash(&title, &artist, b.len()))
                    .unwrap_or(0);
                self.cover_bytes = cover_bytes.filter(|b| !b.is_empty());
                self.active = true;
                self.title = title;
                self.artist = artist;
                self.duration = duration.filter(|&d| d.is_finite() && d >= 15.0).unwrap_or(0.0);
                // Compensate ~1.0s Discord voice stream buffer on fresh text-only "Started playing" events.
                self.base_pos = position.unwrap_or(1.0).max(0.0);
                self.base_at = now;
                self.playing = true;
                self.last_dedup_key = dedup_key;
                self.version = self.version.wrapping_add(1);
                true
            }
            DiscordJockieEvent::Paused => {
                if !self.active || !self.playing {
                    return false;
                }
                self.base_pos = self.current_position(now);
                self.base_at = now;
                self.playing = false;
                true
            }
            DiscordJockieEvent::Resumed => {
                if !self.active || self.playing {
                    return false;
                }
                self.base_at = now;
                self.playing = true;
                true
            }
            DiscordJockieEvent::Stopped => {
                if !self.active {
                    return false;
                }
                self.stop();
                true
            }
        }
    }

    pub fn hydrate_duration(&mut self, dur: f64) -> bool {
        if self.active && self.duration <= 0.5 && dur.is_finite() && dur >= 15.0 {
            self.duration = dur;
            true
        } else {
            false
        }
    }

    pub fn toggle_pause(&mut self, now: Instant) {
        if !self.active {
            return;
        }
        self.base_pos = self.current_position(now);
        self.base_at = now;
        self.playing = !self.playing;
    }

    pub fn nudge(&mut self, delta_sec: f64, now: Instant) {
        if !self.active {
            return;
        }
        let next = (self.current_position(now) + delta_sec).max(0.0);
        self.base_pos = if self.duration > 0.5 {
            next.min(self.duration)
        } else {
            next
        };
        self.base_at = now;
    }

    pub fn seek_ratio(&mut self, ratio: f32, now: Instant) {
        if !self.active || self.duration <= 0.5 {
            return;
        }
        self.base_pos = (self.duration * ratio.clamp(0.0, 1.0) as f64).clamp(0.0, self.duration);
        self.base_at = now;
    }

    pub fn stop(&mut self) {
        self.active = false;
        self.playing = false;
        self.title.clear();
        self.artist.clear();
        self.duration = 0.0;
        self.base_pos = 0.0;
        self.base_at = Instant::now();
        self.last_dedup_key.clear();
        self.cover_bytes = None;
        self.cover_sig = 0;
        self.version = self.version.wrapping_add(1);
    }

    pub fn to_media_snapshot(&self, now: Instant) -> MediaSnapshot {
        let pos = self.current_position(now);
        MediaSnapshot {
            available: self.active,
            title: self.title.clone(),
            artist: self.artist.clone(),
            album: String::new(),
            app: "Discord · Jockie".into(),
            position: pos,
            duration: self.duration,
            playing: self.playing,
            playback_rate: 1.0,
            thumbnail_raw: self.cover_bytes.clone(),
            thumb_sig: self.cover_sig,
            sampled_at: now,
            raw_position: pos,
            last_updated_ticks: 0,
            sampled_utc_ticks: 0,
            has_timeline: true,
        }
    }
}

pub fn is_discord_app_id(aumid: &str) -> bool {
    aumid.to_ascii_lowercase().contains("discord")
}

pub fn is_jockie_author(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("jockie") || lower.contains("jocky")
}

/// Convert `[Label](https://...)` markdown links into plain `Label`.
fn strip_markdown_links(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(open_br) = rest.find('[') {
        out.push_str(&rest[..open_br]);
        let after_br = &rest[open_br + 1..];
        if let Some(mid) = after_br.find("](") {
            let label = &after_br[..mid];
            let after_mid = &after_br[mid + 2..];
            if let Some(close_p) = after_mid.find(')') {
                let url = &after_mid[..close_p];
                if url.starts_with("http://") || url.starts_with("https://") {
                    out.push_str(label);
                    rest = &after_mid[close_p + 1..];
                    continue;
                }
            }
        }
        out.push('[');
        rest = after_br;
    }
    out.push_str(rest);
    out
}

/// Strip Discord `:shortcode:` emoji tokens like `:spotify:`, `:youtube:`, `:notes:`.
fn strip_shortcodes(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(a) = rest.find(':') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        if let Some(b) = after.find(':') {
            let inner = &after[..b];
            if !inner.is_empty()
                && inner.len() <= 32
                && inner
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                && inner.chars().any(|c| c.is_ascii_alphabetic())
            {
                out.push(' ');
                rest = &after[b + 1..];
                continue;
            }
        }
        out.push(':');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn strip_markdown_emphasis(raw: &str) -> String {
    let mut s = raw.replace("**", "");
    s = s.replace("__", "");
    s = s.replace('`', "");
    s = s.replace('*', "");
    s
}

fn is_leading_music_emoji(ch: char) -> bool {
    matches!(
        ch,
        '🎵' | '🎶' | '🎧' | '▶' | '▸' | '►' | '🔊' | '🔉' | '🎼' | '🎤' | '💿' | '📀' | '•' | '·'
            | '\u{FE0F}'
    )
}

fn has_leading_music_symbol(raw: &str) -> bool {
    let trimmed = raw.trim_start();
    trimmed.chars().next().is_some_and(is_leading_music_emoji)
}

fn strip_leading_decor(raw: &str) -> &str {
    let mut s = raw.trim();
    loop {
        let before = s;
        s = s.trim_start_matches(|c: char| is_leading_music_emoji(c) || c == '-' || c == ':' || c.is_whitespace());
        if s == before {
            break;
        }
    }
    s
}

fn parse_hms_or_ms(token: &str) -> Option<f64> {
    let cleaned = token.trim().trim_matches(|c: char| !c.is_ascii_digit() && c != ':');
    let parts: Vec<&str> = cleaned.split(':').collect();
    match parts.as_slice() {
        [m, s] => {
            if s.len() != 2 {
                return None;
            }
            let mm = m.parse::<u64>().ok()?;
            let ss = s.parse::<u64>().ok()?;
            if ss >= 60 {
                return None;
            }
            Some((mm * 60 + ss) as f64)
        }
        [h, m, s] => {
            if m.len() != 2 || s.len() != 2 {
                return None;
            }
            let hh = h.parse::<u64>().ok()?;
            let mm = m.parse::<u64>().ok()?;
            let ss = s.parse::<u64>().ok()?;
            if mm >= 60 || ss >= 60 {
                return None;
            }
            Some((hh * 3600 + mm * 60 + ss) as f64)
        }
        _ => None,
    }
}

/// Extract `(position_sec, duration_sec)` from `mm:ss / mm:ss` or trailing `(mm:ss)` / `[mm:ss]`.
fn extract_timestamps(raw: &str) -> (String, Option<f64>, Option<f64>) {
    let mut position = None;
    let mut duration = None;
    let mut text = raw.to_string();

    let tokens: Vec<&str> = raw.split_whitespace().collect();
    for i in 0..tokens.len() {
        if tokens[i] == "/" && i > 0 && i + 1 < tokens.len() {
            if let (Some(p), Some(d)) = (parse_hms_or_ms(tokens[i - 1]), parse_hms_or_ms(tokens[i + 1]))
            {
                if d >= 15.0 && p <= d + 5.0 {
                    position = Some(p);
                    duration = Some(d);
                    let pattern = format!("{} / {}", tokens[i - 1], tokens[i + 1]);
                    text = text.replace(&pattern, " ");
                    break;
                }
            }
        } else if let Some((lhs, rhs)) = tokens[i].split_once('/') {
            if let (Some(p), Some(d)) = (parse_hms_or_ms(lhs), parse_hms_or_ms(rhs)) {
                if d >= 15.0 && p <= d + 5.0 {
                    position = Some(p);
                    duration = Some(d);
                    text = text.replace(tokens[i], " ");
                    break;
                }
            }
        }
    }

    if duration.is_none() {
        for (open, close) in [('(', ')'), ('[', ']')] {
            if let Some(a) = text.rfind(open) {
                let after = &text[a + open.len_utf8()..];
                if let Some(b) = after.find(close) {
                    let inner = after[..b].trim();
                    if let Some(d) = parse_hms_or_ms(inner) {
                        if (15.0..=14400.0).contains(&d) {
                            duration = Some(d);
                            text.replace_range(a..a + open.len_utf8() + b + close.len_utf8(), " ");
                            break;
                        }
                    }
                }
            }
        }
    }

    text = text
        .replace(['▬', '🔘', '━', '─', '●', '○', '◉', '▓', '░', '█'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    (text, position, duration)
}

fn strip_requester_suffix(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    let markers = [
        " · requested by",
        " — requested by",
        " - requested by",
        " | requested by",
        " (requested by",
        " [requested by",
        " requested by ",
    ];
    let mut end = raw.len();
    for m in markers {
        if let Some(idx) = lower.find(m) {
            if idx < end {
                end = idx;
            }
        }
    }
    raw[..end]
        .trim_end_matches(|c: char| matches!(c, '·' | '|' | '-' | '—' | '–' | '•' | ',') || c.is_whitespace())
        .to_string()
}

fn clean_quotes(s: &str) -> String {
    s.trim()
        .trim_matches(|c| matches!(c, '"' | '\'' | '“' | '”' | '‘' | '’'))
        .trim()
        .to_string()
}

fn find_last_case_insensitive(haystack: &str, needle: &str) -> Option<usize> {
    let h_lower = haystack.to_ascii_lowercase();
    if h_lower.len() == haystack.len() {
        return h_lower.rfind(needle);
    }
    let chars: Vec<(usize, char)> = haystack.char_indices().collect();
    let needle_chars: Vec<char> = needle.chars().collect();
    if needle_chars.is_empty() || chars.len() < needle_chars.len() {
        return None;
    }
    for i in (0..=chars.len() - needle_chars.len()).rev() {
        let mut ok = true;
        for j in 0..needle_chars.len() {
            if chars[i + j].1.to_ascii_lowercase() != needle_chars[j].to_ascii_lowercase() {
                ok = false;
                break;
            }
        }
        if ok {
            return Some(chars[i].0);
        }
    }
    None
}

fn find_first_case_insensitive(haystack: &str, needle: &str) -> Option<(usize, usize)> {
    let h_lower = haystack.to_ascii_lowercase();
    if h_lower.len() == haystack.len() {
        let pos = h_lower.find(needle)?;
        return Some((pos, pos + needle.len()));
    }
    let chars: Vec<(usize, char)> = haystack.char_indices().collect();
    let needle_chars: Vec<char> = needle.chars().collect();
    if needle_chars.is_empty() || chars.len() < needle_chars.len() {
        return None;
    }
    for i in 0..=chars.len() - needle_chars.len() {
        let mut ok = true;
        for j in 0..needle_chars.len() {
            if chars[i + j].1.to_ascii_lowercase() != needle_chars[j].to_ascii_lowercase() {
                ok = false;
                break;
            }
        }
        if ok {
            let start = chars[i].0;
            let last_idx = i + needle_chars.len() - 1;
            let end = chars[last_idx].0 + chars[last_idx].1.len_utf8();
            return Some((start, end));
        }
    }
    None
}

fn is_generic_artist(artist: &str) -> bool {
    let l = artist.trim().to_ascii_lowercase();
    matches!(l.as_str(), "youtube" | "vevo" | "music" | "official" | "topic" | "spotify" | "soundcloud")
        || l.ends_with("- topic")
}

pub fn parse_track_title_artist(raw: &str) -> Option<(String, String)> {
    let cleaned = clean_quotes(&strip_requester_suffix(raw));
    if cleaned.chars().count() < 2 {
        return None;
    }
    let lower = cleaned.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "paused" | "resumed" | "stopped" | "nothing" | "none" | "idle" | "unknown" | "loading"
    ) {
        return None;
    }

    let (mut title, mut artist) = if let Some(idx) = find_last_case_insensitive(&cleaned, " by ") {
        let lhs = clean_quotes(&cleaned[..idx]);
        let rhs = clean_quotes(&cleaned[idx + 4..]);
        if !lhs.is_empty() && !rhs.is_empty() {
            (lhs, rhs)
        } else {
            (cleaned.clone(), String::new())
        }
    } else if let Some((lhs, rhs)) = cleaned
        .split_once(" - ")
        .or_else(|| cleaned.split_once(" – "))
        .or_else(|| cleaned.split_once(" — "))
    {
        let a = clean_quotes(lhs);
        let t = clean_quotes(rhs);
        if !a.is_empty() && !t.is_empty() {
            (t, a)
        } else {
            (cleaned.clone(), String::new())
        }
    } else {
        (cleaned.clone(), String::new())
    };

    if is_generic_artist(&artist) {
        if let Some((a, t)) = title
            .split_once(" - ")
            .or_else(|| title.split_once(" – "))
            .or_else(|| title.split_once(" — "))
        {
            let a = clean_quotes(a);
            let t = clean_quotes(t);
            if !a.is_empty() && !t.is_empty() {
                title = t;
                artist = a;
            }
        }
    }

    if let Some((head, _)) = title.split_once(" | ") {
        if head.trim().chars().count() >= 2 {
            title = head.trim().to_string();
        }
    }

    if title.chars().count() < 2 {
        return None;
    }
    Some((title, artist))
}

fn sanitize_raw_body(body: &str) -> String {
    let s = strip_markdown_links(body);
    let s = strip_shortcodes(&s);
    let s = strip_markdown_emphasis(&s);
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn make_started_event(
    raw_track: &str,
    position: Option<f64>,
    duration: Option<f64>,
) -> Option<DiscordJockieEvent> {
    let (track_no_ts, ts_pos, ts_dur) = extract_timestamps(raw_track);
    let (title, artist) = parse_track_title_artist(&track_no_ts)?;
    let dedup_key = format!(
        "{}::{}",
        title.to_ascii_lowercase(),
        artist.to_ascii_lowercase()
    );
    Some(DiscordJockieEvent::Started {
        title,
        artist,
        position: position.or(ts_pos),
        duration: duration.or(ts_dur),
        dedup_key,
        cover_bytes: None,
    })
}

/// Parses a single Discord message / notification / voice-channel-status text into a Jockie event.
pub fn parse_jockie_text(author_hint: &str, body: &str) -> Option<DiscordJockieEvent> {
    let raw_trimmed = body.trim();
    if raw_trimmed.is_empty() {
        return None;
    }
    let has_music_emoji = has_leading_music_symbol(raw_trimmed);
    let is_jockie = is_jockie_author(author_hint) || is_jockie_author(raw_trimmed);

    let collapsed = sanitize_raw_body(raw_trimmed);
    let (collapsed_no_ts, whole_pos, whole_dur) = extract_timestamps(&collapsed);
    let trimmed = strip_leading_decor(&collapsed_no_ts);
    let lower = trimmed.to_ascii_lowercase();

    let has_player_ctx = is_jockie
        || lower.contains("the player")
        || lower.contains("queue")
        || lower.contains("voice channel");
    if has_player_ctx {
        if lower.contains("queue has ended")
            || lower.contains("there are no more tracks")
            || lower.contains("no more tracks left")
            || lower.contains("finished playing")
            || lower.contains("left the voice channel")
            || lower.contains("stopped the player")
            || lower.contains("nothing is currently playing")
            || (is_jockie && lower.contains("disconnected"))
        {
            return Some(DiscordJockieEvent::Stopped);
        }
        if lower.contains("paused the player")
            || lower.contains("player has been paused")
            || lower.contains("track paused")
            || (is_jockie && lower == "paused")
        {
            return Some(DiscordJockieEvent::Paused);
        }
        if lower.contains("resumed the player")
            || lower.contains("player has been resumed")
            || lower.contains("track resumed")
            || (is_jockie && lower == "resumed")
        {
            return Some(DiscordJockieEvent::Resumed);
        }
    }

    if let Some((start, end)) = find_first_case_insensitive(trimmed, "started playing ") {
        if start <= 48 {
            let tail = trimmed[end..].trim();
            if let Some(ev) = make_started_event(tail, whole_pos, whole_dur) {
                return Some(ev);
            }
        }
    }

    for marker in ["now playing:", "now playing -", "now playing "] {
        if let Some((start, end)) = find_first_case_insensitive(trimmed, marker) {
            if start <= 48 {
                let tail = trimmed[end..].trim();
                if let Some(ev) = make_started_event(tail, whole_pos, whole_dur) {
                    return Some(ev);
                }
            }
        }
    }

    if is_jockie || has_music_emoji {
        if let Some(tail) = lower.strip_prefix("playing ").map(|_| trimmed[8..].trim()) {
            if let Some(ev) = make_started_event(tail, whole_pos, whole_dur) {
                return Some(ev);
            }
        }
        if has_music_emoji && (trimmed.contains(" by ") || trimmed.contains(" - ")) {
            if let Some(ev) = make_started_event(trimmed, whole_pos, whole_dur) {
                return Some(ev);
            }
        }
    }

    None
}

#[allow(dead_code)]
pub fn parse_discord_ui_lines(lines: &[String]) -> Option<DiscordJockieEvent> {
    let limit = lines.len().min(80);
    for i in 0..limit {
        let line = lines[i].trim();
        if line.is_empty() {
            continue;
        }
        let win_start = i.saturating_sub(4);
        let win_end = (i + 5).min(limit);
        let ctx_author = (win_start..win_end)
            .find(|&j| is_jockie_author(&lines[j]))
            .map(|j| lines[j].as_str())
            .unwrap_or("");

        if let Some(ev) = parse_jockie_text(ctx_author, line) {
            return Some(ev);
        }

        let lower = line.to_ascii_lowercase();
        if lower.contains("now playing") {
            let mut parts: Vec<&str> = Vec::with_capacity(4);
            let span_lo = i.saturating_sub(3);
            for j in (span_lo..=i).rev() {
                let s = lines[j].trim();
                if !s.is_empty() {
                    parts.push(s);
                }
            }
            if parts.len() >= 2 {
                let joined = parts.join(" ");
                if let Some(ev) = parse_jockie_text(ctx_author, &joined) {
                    return Some(ev);
                }
            }
        }

        if lower == "started playing" || lower == "started playing:" || lower == "now playing" {
            let span_lo = i.saturating_sub(4);
            let mut stitched: Vec<&str> = Vec::with_capacity(5);
            for j in (span_lo..=i).rev() {
                let s = lines[j].trim();
                if !s.is_empty() && !is_jockie_author(s) {
                    stitched.push(s);
                }
            }
            if stitched.len() >= 2 {
                let joined = stitched.join(" ");
                if let Some(ev) = parse_jockie_text(ctx_author, &joined) {
                    return Some(ev);
                }
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Isolated WASAPI Process Loopback + Shazam Acoustic Fingerprinting Monitor
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct DiscordJockieMonitor {
    enabled: Arc<AtomicBool>,
    smtc_playing: Arc<AtomicBool>,
    reprobe_now: Arc<AtomicBool>,
}

impl DiscordJockieMonitor {
    pub fn new(enabled: Arc<AtomicBool>) -> Self {
        Self {
            enabled,
            smtc_playing: Arc::new(AtomicBool::new(false)),
            reprobe_now: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn set_smtc_playing(&self, playing: bool) {
        self.smtc_playing.store(playing, Ordering::Relaxed);
    }

    pub fn request_reprobe(&self) {
        self.reprobe_now.store(true, Ordering::Release);
    }

    pub fn start(
        &self,
        rt: tokio::runtime::Handle,
        events: EventBus,
        stop_flag: Arc<AtomicBool>,
    ) {
        #[cfg(windows)]
        {
            let enabled = self.enabled.clone();
            let smtc_playing = self.smtc_playing.clone();
            let reprobe_now = self.reprobe_now.clone();
            let _ = std::thread::Builder::new()
                .name("awaken-jockie".into())
                .stack_size(1024 * 1024)
                .spawn(move || {
                    imp::run_monitor_loop(enabled, smtc_playing, reprobe_now, rt, events, stop_flag);
                });
        }
        #[cfg(not(windows))]
        {
            let _ = (rt, events, stop_flag);
        }
    }
}

pub fn probe_discord_song_once(rt: &tokio::runtime::Runtime) -> Result<String, String> {
    #[cfg(windows)]
    {
        imp::probe_once(rt)
    }
    #[cfg(not(windows))]
    {
        let _ = rt;
        Err("Probe Discord hanya didukung di Windows.".into())
    }
}

#[cfg(windows)]
mod imp {
    use super::DiscordJockieEvent;
    use crate::events::{AppEvent, EventBus};
    use crate::lyrics;
    use crate::shazam;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc, Arc,
    };
    use std::time::{Duration, Instant};
    use windows::core::{GUID, HRESULT, Interface, PROPVARIANT};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        eRender, ActivateAudioInterfaceAsync, AudioSessionStateActive,
        IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
        IAudioCaptureClient, IAudioClient, IAudioSessionControl2, IAudioSessionManager2,
        IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
        AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
        AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, DEVICE_STATE_ACTIVE,
        PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        WAVEFORMATEX, WAVE_FORMAT_PCM,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    const POLL_INTERVAL: Duration = Duration::from_millis(400);
    const CAPTURE_MS: u64 = 4200;
    const PEAK_THRESHOLD: f32 = 0.002;
    const SILENT_STOP_TICKS: u32 = 25; // ~10s silence
    const AUDCLNT_BUFFERFLAGS_SILENT: u32 = 0x2;

    const IID_IUNKNOWN: GUID = GUID::from_u128(0x0000_0000_0000_0000_c000_0000_0000_0046);
    const IID_IAGILE_OBJECT: GUID = GUID::from_u128(0x94ea_2b94_e9cc_49e0_c0ff_ee64_ca8f_5b90);
    const IID_ACTIVATE_COMPLETION: GUID = GUID::from_u128(0x41d9_49ab_9862_444a_80f6_c261_334d_a5eb);

    struct ComGuard(bool);
    impl ComGuard {
        unsafe fn init_mta() -> Self {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            Self(hr.is_ok())
        }
    }
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    #[derive(Clone, Copy, Debug)]
    pub struct ActiveDiscordAudio {
        pub pid: u32,
        pub device_index: u32,
        pub peak: f32,
    }

    fn process_basename(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 260];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                windows::core::PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
            .is_ok();
            let _ = CloseHandle(handle);
            if !ok || len == 0 {
                return None;
            }
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            full.rsplit(['\\', '/']).next().map(|s| s.to_ascii_lowercase())
        }
    }

    fn is_discord_exe(name: &str) -> bool {
        matches!(name, "discord.exe" | "discordptb.exe" | "discordcanary.exe")
    }

    /// Scans ALL active render audio endpoints so Discord on secondary/headset devices is always detected!
    pub fn detect_active_discord_audio() -> Option<ActiveDiscordAudio> {
        let mut best: Option<ActiveDiscordAudio> = None;
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let collection = enumerator
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
                .ok()?;
            let dev_count = collection.GetCount().unwrap_or(0);
            for d in 0..dev_count {
                let Ok(dev) = collection.Item(d) else {
                    continue;
                };
                let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                    continue;
                };
                let Ok(sessions) = mgr.GetSessionEnumerator() else {
                    continue;
                };
                let sc = sessions.GetCount().unwrap_or(0);
                for i in 0..sc {
                    let Ok(ctrl) = sessions.GetSession(i) else {
                        continue;
                    };
                    if ctrl.GetState().ok() != Some(AudioSessionStateActive) {
                        continue;
                    }
                    let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                        continue;
                    };
                    let pid = ctrl2.GetProcessId().unwrap_or(0);
                    let Some(exe) = process_basename(pid) else {
                        continue;
                    };
                    if !is_discord_exe(&exe) {
                        continue;
                    }
                    let peak = ctrl
                        .cast::<IAudioMeterInformation>()
                        .ok()
                        .and_then(|m| m.GetPeakValue().ok())
                        .unwrap_or(0.0);
                    if peak > PEAK_THRESHOLD
                        && best.is_none_or(|b| peak > b.peak)
                    {
                        best = Some(ActiveDiscordAudio {
                            pid,
                            device_index: d,
                            peak,
                        });
                    }
                }
            }
        }
        best
    }

    // Minimal agile COM completion handler for ActivateAudioInterfaceAsync.
    #[repr(C)]
    struct CompletionVtbl {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        activate_completed: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    }

    #[repr(C)]
    struct CompletionObj {
        vtbl: *const CompletionVtbl,
        ref_count: AtomicU32,
        tx: mpsc::SyncSender<()>,
    }

    unsafe extern "system" fn ch_qi(
        this: *mut c_void,
        iid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> HRESULT {
        if ppv.is_null() || iid.is_null() {
            return HRESULT(-2147467261); // E_POINTER
        }
        let g = &*iid;
        if *g == IID_IUNKNOWN || *g == IID_IAGILE_OBJECT || *g == IID_ACTIVATE_COMPLETION {
            *ppv = this;
            ch_add_ref(this);
            return HRESULT(0);
        }
        *ppv = std::ptr::null_mut();
        HRESULT(-2147467262) // E_NOINTERFACE
    }

    unsafe extern "system" fn ch_add_ref(this: *mut c_void) -> u32 {
        let obj = &*(this as *const CompletionObj);
        obj.ref_count.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn ch_release(this: *mut c_void) -> u32 {
        let obj = &*(this as *const CompletionObj);
        let prev = obj.ref_count.fetch_sub(1, Ordering::Release);
        if prev == 1 {
            std::sync::atomic::fence(Ordering::Acquire);
            drop(Box::from_raw(this as *mut CompletionObj));
            0
        } else {
            prev - 1
        }
    }

    unsafe extern "system" fn ch_activate_completed(
        this: *mut c_void,
        _op: *mut c_void,
    ) -> HRESULT {
        let obj = &*(this as *const CompletionObj);
        let _ = obj.tx.try_send(());
        HRESULT(0)
    }

    static COMPLETION_VTBL: CompletionVtbl = CompletionVtbl {
        query_interface: ch_qi,
        add_ref: ch_add_ref,
        release: ch_release,
        activate_completed: ch_activate_completed,
    };

    /// Raw VT_BLOB PROPVARIANT header matching Windows x64 ABI (never calls PropVariantClear!).
    #[repr(C)]
    struct RawBlobPropVariant {
        vt: u16,
        reserved1: u16,
        reserved2: u16,
        reserved3: u16,
        cb_size: u32,
        _pad: u32,
        p_blob_data: *mut u8,
    }

    unsafe fn activate_process_loopback_client(target_pid: u32) -> Result<IAudioClient, String> {
        let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: target_pid,
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };
        let raw_pv = RawBlobPropVariant {
            vt: 65, // VT_BLOB
            reserved1: 0,
            reserved2: 0,
            reserved3: 0,
            cb_size: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
            _pad: 0,
            p_blob_data: (&mut params as *mut AUDIOCLIENT_ACTIVATION_PARAMS).cast::<u8>(),
        };

        let (tx, rx) = mpsc::sync_channel::<()>(1);
        let handler_raw = Box::into_raw(Box::new(CompletionObj {
            vtbl: &COMPLETION_VTBL,
            ref_count: AtomicU32::new(1),
            tx,
        }));
        let handler: IActivateAudioInterfaceCompletionHandler =
            IActivateAudioInterfaceCompletionHandler::from_raw(handler_raw.cast::<c_void>());

        let op: IActivateAudioInterfaceAsyncOperation = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some((&raw_pv as *const RawBlobPropVariant).cast::<PROPVARIANT>()),
            &handler,
        )
        .map_err(|e| format!("ActivateAudioInterfaceAsync failed: {e}"))?;

        rx.recv_timeout(Duration::from_millis(2500))
            .map_err(|_| "ActivateAudioInterfaceAsync timeout".to_string())?;

        let mut act_hr = HRESULT(0);
        let mut unk: Option<windows::core::IUnknown> = None;
        op.GetActivateResult(&mut act_hr, &mut unk)
            .map_err(|e| format!("GetActivateResult failed: {e}"))?;
        if act_hr.is_err() {
            return Err(format!("Process loopback activation HR={:#x}", act_hr.0));
        }
        let unk = unk.ok_or_else(|| "Process loopback returned null interface".to_string())?;
        unk.cast::<IAudioClient>()
            .map_err(|e| format!("Cast IAudioClient failed: {e}"))
    }

    unsafe fn activate_device_loopback_client(device_index: u32) -> Result<IAudioClient, String> {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("IMMDeviceEnumerator: {e}"))?;
        let col = enumerator
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .map_err(|e| format!("EnumAudioEndpoints: {e}"))?;
        let dev = col
            .Item(device_index)
            .map_err(|e| format!("Device[{device_index}]: {e}"))?;
        dev.Activate::<IAudioClient>(CLSCTX_ALL, None)
            .map_err(|e| format!("Device Activate IAudioClient: {e}"))
    }

    fn pcm_format(sample_rate: u32, channels: u16) -> WAVEFORMATEX {
        let block_align = channels * 2;
        WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: channels,
            nSamplesPerSec: sample_rate,
            nAvgBytesPerSec: sample_rate * block_align as u32,
            nBlockAlign: block_align,
            wBitsPerSample: 16,
            cbSize: 0,
        }
    }

    /// Captures isolated Discord audio into 16 kHz mono signed 16-bit PCM.
    /// Returns `(samples, first_audible_instant, capture_mode_label)`.
    pub fn capture_discord_pcm_16k_mono(
        target_pid: u32,
        device_index: u32,
        duration_ms: u64,
    ) -> Result<(Vec<i16>, Instant, &'static str), String> {
        unsafe {
            let (client, mode_label) = match activate_process_loopback_client(target_pid) {
                Ok(c) => (c, "process-loopback"),
                Err(_) => (
                    activate_device_loopback_client(device_index)?,
                    "device-loopback-fallback",
                ),
            };

            let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            let buf_dur_100ns = 10_000_000i64; // 1.0s ring buffer

            // Prefer direct 16 kHz mono PCM; fall back to 48 kHz stereo PCM with 3:1 downsampling.
            let fmt_16k = pcm_format(16_000, 1);
            let (src_rate, src_ch) = if client
                .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, buf_dur_100ns, 0, &fmt_16k, None)
                .is_ok()
            {
                (16_000u32, 1usize)
            } else {
                let fmt_48k = pcm_format(48_000, 2);
                client
                    .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, buf_dur_100ns, 0, &fmt_48k, None)
                    .map_err(|e| format!("IAudioClient::Initialize ({mode_label}) failed: {e}"))?;
                (48_000u32, 2usize)
            };

            let capture: IAudioCaptureClient = client
                .GetService()
                .map_err(|e| format!("GetService IAudioCaptureClient: {e}"))?;
            client
                .Start()
                .map_err(|e| format!("IAudioClient::Start: {e}"))?;

            let target_samples_16k = ((duration_ms as u64) * 16).max(16_000) as usize;
            let mut raw_mono_src: Vec<i16> = Vec::with_capacity(
                target_samples_16k * (src_rate / 16_000).max(1) as usize,
            );
            let mut first_audible: Option<Instant> = None;
            let hard_deadline = Instant::now() + Duration::from_millis(duration_ms + 1800);
            let want_src_samples =
                target_samples_16k * (src_rate as usize / 16_000).max(1);

            while raw_mono_src.len() < want_src_samples && Instant::now() < hard_deadline {
                std::thread::sleep(Duration::from_millis(20));
                loop {
                    let pkt = capture.GetNextPacketSize().unwrap_or(0);
                    if pkt == 0 {
                        break;
                    }
                    let mut pdata: *mut u8 = std::ptr::null_mut();
                    let mut frames = 0u32;
                    let mut dw_flags = 0u32;
                    if capture
                        .GetBuffer(&mut pdata, &mut frames, &mut dw_flags, None, None)
                        .is_err()
                    {
                        break;
                    }
                    if frames > 0 {
                        if (dw_flags & AUDCLNT_BUFFERFLAGS_SILENT) != 0 || pdata.is_null() {
                            if first_audible.is_some() {
                                raw_mono_src.extend(std::iter::repeat_n(0i16, frames as usize));
                            }
                        } else {
                            let total_i16 = frames as usize * src_ch;
                            let slice =
                                std::slice::from_raw_parts(pdata.cast::<i16>(), total_i16);
                            let mut any_loud = false;
                            for frame in slice.chunks_exact(src_ch) {
                                let mono = if src_ch == 1 {
                                    frame[0]
                                } else {
                                    let sum: i32 = frame.iter().map(|&s| s as i32).sum();
                                    (sum / src_ch as i32) as i16
                                };
                                if mono.unsigned_abs() > 64 {
                                    any_loud = true;
                                }
                                raw_mono_src.push(mono);
                            }
                            if any_loud && first_audible.is_none() {
                                first_audible = Some(Instant::now());
                            }
                        }
                    }
                    let _ = capture.ReleaseBuffer(frames);
                    if raw_mono_src.len() >= want_src_samples {
                        break;
                    }
                }
            }

            let _ = client.Stop();

            let samples_16k = if src_rate == 48_000 {
                let mut out = Vec::with_capacity(raw_mono_src.len() / 3);
                for tri in raw_mono_src.chunks_exact(3) {
                    let avg = (tri[0] as i32 + tri[1] as i32 + tri[2] as i32) / 3;
                    out.push(avg as i16);
                }
                out
            } else {
                raw_mono_src
            };
            let started = first_audible.unwrap_or_else(Instant::now);
            Ok((samples_16k, started, mode_label))
        }
    }

    pub fn probe_once(rt: &tokio::runtime::Runtime) -> Result<String, String> {
        let _com = unsafe { ComGuard::init_mta() };
        let mut out = String::new();
        let Some(audio) = detect_active_discord_audio() else {
            return Ok("STATUS: NO_ACTIVE_DISCORD_AUDIO\n".into());
        };
        out.push_str(&format!(
            "AUDIO: pid={} device_index={} peak={:.4}\n",
            audio.pid, audio.device_index, audio.peak
        ));
        let (samples, captured_at, mode) =
            capture_discord_pcm_16k_mono(audio.pid, audio.device_index, CAPTURE_MS)?;
        let max_abs = samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
        out.push_str(&format!(
            "CAPTURE: mode={mode} samples_16k={} max_pcm={max_abs}\n",
            samples.len()
        ));
        let match_res = rt.block_on(shazam::recognize_pcm_16k_mono(&samples))?;
        let Some(m) = match_res else {
            out.push_str("SHAZAM: NO_MATCH\n");
            return Ok(out);
        };
        let exact_pos =
            (m.offset_sec + Instant::now().saturating_duration_since(captured_at).as_secs_f64())
                .max(0.0);
        out.push_str(&format!(
            "SHAZAM: title=\"{}\" artist=\"{}\" offset_sec={:.2} exact_pos={:.2} cover_bytes={}\n",
            m.title,
            m.artist,
            m.offset_sec,
            exact_pos,
            m.cover_bytes.as_ref().map(Vec::len).unwrap_or(0)
        ));
        let cands =
            rt.block_on(lyrics::fetch_auto_lyrics_candidates(&m.title, &m.artist, "", 0.0));
        if let Some(best) = cands.first() {
            let lines = lyrics::parse_lrc(&best.lrc);
            let active = lyrics::active_lyric_index(&lines, exact_pos)
                .and_then(|i| lines.get(i))
                .map(|l| l.text.as_str())
                .unwrap_or("");
            out.push_str(&format!(
                "LYRICS: candidates={} source={} lines={} active_line=\"{}\"\n",
                cands.len(),
                best.source,
                lines.len(),
                active
            ));
        } else {
            out.push_str("LYRICS: candidates=0\n");
        }
        Ok(out)
    }

    pub fn run_monitor_loop(
        enabled: Arc<AtomicBool>,
        smtc_playing: Arc<AtomicBool>,
        reprobe_now: Arc<AtomicBool>,
        rt: tokio::runtime::Handle,
        events: EventBus,
        stop_flag: Arc<AtomicBool>,
    ) {
        let _com = unsafe { ComGuard::init_mta() };
        let mut audible_streak = 0u32;
        let mut silence_streak = 0u32;
        let mut saw_gap_since_track = false;
        let mut active_dedup_key = String::new();
        let mut last_probe_at = Instant::now() - Duration::from_secs(60);
        let mut probe_failures = 0u32;

        while !stop_flag.load(Ordering::Relaxed) {
            std::thread::sleep(POLL_INTERVAL);
            if stop_flag.load(Ordering::Relaxed) {
                break;
            }
            if !enabled.load(Ordering::Relaxed) || smtc_playing.load(Ordering::Relaxed) {
                audible_streak = 0;
                silence_streak = 0;
                saw_gap_since_track = false;
                if !enabled.load(Ordering::Relaxed) && !active_dedup_key.is_empty() {
                    active_dedup_key.clear();
                    events.emit(AppEvent::DiscordJockie(DiscordJockieEvent::Stopped));
                }
                continue;
            }

            let manual = reprobe_now.swap(false, Ordering::AcqRel);
            let Some(audio) = detect_active_discord_audio() else {
                audible_streak = 0;
                silence_streak = silence_streak.saturating_add(1);
                if silence_streak >= 2 && !active_dedup_key.is_empty() {
                    saw_gap_since_track = true;
                }
                if silence_streak >= SILENT_STOP_TICKS && !active_dedup_key.is_empty() {
                    active_dedup_key.clear();
                    saw_gap_since_track = false;
                    probe_failures = 0;
                    events.emit(AppEvent::DiscordJockie(DiscordJockieEvent::Stopped));
                }
                continue;
            };

            silence_streak = 0;
            audible_streak = audible_streak.saturating_add(1);
            let elapsed = last_probe_at.elapsed();
            let retry_backoff = if probe_failures >= 2 {
                Duration::from_secs(12)
            } else {
                Duration::from_secs(6)
            };

            let should_probe = manual
                || (active_dedup_key.is_empty() && audible_streak >= 3 && elapsed >= retry_backoff)
                || (!active_dedup_key.is_empty()
                    && saw_gap_since_track
                    && audible_streak >= 3
                    && elapsed >= Duration::from_secs(5))
                || (!active_dedup_key.is_empty() && elapsed >= Duration::from_secs(22));

            if !should_probe {
                continue;
            }

            last_probe_at = Instant::now();
            saw_gap_since_track = false;

            let Ok((samples, captured_at, _mode)) =
                capture_discord_pcm_16k_mono(audio.pid, audio.device_index, CAPTURE_MS)
            else {
                probe_failures = probe_failures.saturating_add(1);
                continue;
            };

            if stop_flag.load(Ordering::Relaxed)
                || !enabled.load(Ordering::Relaxed)
                || smtc_playing.load(Ordering::Relaxed)
            {
                continue;
            }

            match rt.block_on(shazam::recognize_pcm_16k_mono(&samples)) {
                Ok(Some(m)) => {
                    probe_failures = 0;
                    let exact_pos = (m.offset_sec
                        + Instant::now()
                            .saturating_duration_since(captured_at)
                            .as_secs_f64())
                    .max(0.0);
                    let dedup_key = format!(
                        "{}::{}",
                        m.title.to_ascii_lowercase(),
                        m.artist.to_ascii_lowercase()
                    );
                    active_dedup_key = dedup_key.clone();
                    events.emit(AppEvent::DiscordJockie(DiscordJockieEvent::Started {
                        title: m.title,
                        artist: m.artist,
                        position: Some(exact_pos),
                        duration: None,
                        dedup_key,
                        cover_bytes: m.cover_bytes,
                    }));
                }
                Ok(None) | Err(_) => {
                    probe_failures = probe_failures.saturating_add(1);
                }
            }
        }
    }
}
