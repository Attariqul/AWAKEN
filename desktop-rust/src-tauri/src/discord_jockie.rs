use crate::events::EventBus;
use crate::win_media::MediaSnapshot;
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
    },
    Paused,
    Resumed,
    Stopped,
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
            } => {
                if self.active && dedup_key == self.last_dedup_key {
                    let mut changed = false;
                    if let Some(dur) = duration {
                        if dur >= 15.0 && (dur - self.duration).abs() > 1.0 {
                            self.duration = dur;
                            changed = true;
                        }
                    }
                    if let Some(pos) = position {
                        let cur = self.current_position(now);
                        if (pos - cur).abs() > 1.5 {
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
                self.active = true;
                self.title = title;
                self.artist = artist;
                self.duration = duration.filter(|&d| d.is_finite() && d >= 15.0).unwrap_or(0.0);
                // Compensate ~1.0s Discord voice stream buffer on fresh "Started playing" events.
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
            thumbnail_raw: None,
            thumb_sig: 0,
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

    // First look for `mm:ss / mm:ss` (e.g. `m!np` embeds).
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

    // Look for trailing `(mm:ss)` or `[mm:ss]` duration if no duration yet.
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

    // Also strip trailing bare progress bar characters often included in m!np embeds.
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
    // Safe only when lowercasing doesn't shift byte offsets for ASCII needle match on ASCII chars.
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
            let hc = chars[i + j].1.to_ascii_lowercase();
            let nc = needle_chars[j].to_ascii_lowercase();
            if hc != nc {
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

/// Parses Jockie track strings such as:
/// - `"Stand by Me by Ben E. King"` -> `("Stand by Me", "Ben E. King")`
/// - `"Frank Ocean - Nights"` -> `("Nights", "Frank Ocean")`
/// - `"Nights"` -> `("Nights", "")`
pub fn parse_track_title_artist(raw: &str) -> Option<(String, String)> {
    let cleaned = clean_quotes(&strip_requester_suffix(raw));
    if cleaned.chars().count() < 2 {
        return None;
    }
    let lower = cleaned.to_ascii_lowercase();
    // Avoid accidentally treating short status phrases as song titles.
    if matches!(
        lower.as_str(),
        "paused" | "resumed" | "stopped" | "nothing" | "none" | "idle" | "unknown" | "loading"
    ) {
        return None;
    }

    // Prefer splitting on the LAST " by " so "Stand by Me by Ben E. King" works accurately.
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

    // Strip trailing `| ...` metadata tails like "| Official Video".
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

    // Pre-extract timestamps from the entire multi-line body so `m!np` lines below the title work!
    let collapsed = sanitize_raw_body(raw_trimmed);
    let (collapsed_no_ts, whole_pos, whole_dur) = extract_timestamps(&collapsed);
    let trimmed = strip_leading_decor(&collapsed_no_ts);
    let lower = trimmed.to_ascii_lowercase();

    // 1. Track stop / pause / resume control messages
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

    // 2. Signature Jockie "Started playing ..." phrase (works even if bot was renamed!)
    if let Some((start, end)) = find_first_case_insensitive(trimmed, "started playing ") {
        if start <= 48 {
            let tail = trimmed[end..].trim();
            if let Some(ev) = make_started_event(tail, whole_pos, whole_dur) {
                return Some(ev);
            }
        }
    }

    // 3. `m!np` "Now playing: ..." / "Now playing ..."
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

    // 4. Generic "Playing ..." only when author is Jockie or prefixed by a music emoji.
    if is_jockie || has_music_emoji {
        if let Some(tail) = lower
            .strip_prefix("playing ")
            .map(|_| trimmed[8..].trim())
        {
            if let Some(ev) = make_started_event(tail, whole_pos, whole_dur) {
                return Some(ev);
            }
        }
        // Voice channel status directly formatted as `🎵 Track by Artist`
        if has_music_emoji && (trimmed.contains(" by ") || trimmed.contains(" - ")) {
            if let Some(ev) = make_started_event(trimmed, whole_pos, whole_dur) {
                return Some(ev);
            }
        }
    }

    None
}

/// Scans UIA text lines ordered **newest-first** (from reverse tree walk of Discord chat/sidebar).
pub fn parse_discord_ui_lines(lines: &[String]) -> Option<DiscordJockieEvent> {
    let limit = lines.len().min(80);
    for i in 0..limit {
        let line = lines[i].trim();
        if line.is_empty() {
            continue;
        }
        // Gather nearby author hint (within ±4 entries) for Jockie attribution.
        let win_start = i.saturating_sub(4);
        let win_end = (i + 5).min(limit);
        let ctx_author = (win_start..win_end)
            .find(|&j| is_jockie_author(&lines[j]))
            .map(|j| lines[j].as_str())
            .unwrap_or("");

        // Direct single-entry match.
        if let Some(ev) = parse_jockie_text(ctx_author, line) {
            return Some(ev);
        }

        let lower = line.to_ascii_lowercase();
        // Multi-line `m!np` embed: join `Now playing` with up to 3 adjacent lines (reverse order -> flip!).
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

        // Split inline span stitching (when UIA emits `"Started playing"`, `"Nights"`, `"by"`, `"Frank Ocean"` separately).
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
// WASAPI-Gated Reverse-Walk UIAutomation Monitor (Windows)
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct DiscordJockieMonitor {
    enabled: Arc<AtomicBool>,
}

impl DiscordJockieMonitor {
    pub fn new(enabled: Arc<AtomicBool>) -> Self {
        Self { enabled }
    }

    pub fn start(&self, events: EventBus, stop_flag: Arc<AtomicBool>) {
        #[cfg(windows)]
        {
            let enabled = self.enabled.clone();
            let _ = std::thread::Builder::new()
                .name("awaken-jockie".into())
                .stack_size(512 * 1024)
                .spawn(move || {
                    imp::run_monitor_loop(enabled, events, stop_flag);
                });
        }
        #[cfg(not(windows))]
        {
            let _ = (events, stop_flag);
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::{parse_discord_ui_lines, DiscordJockieEvent};
    use crate::events::{AppEvent, EventBus};
    use std::collections::HashSet;
    use std::ffi::c_void;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };
    use std::time::{Duration, Instant};
    use windows::core::Interface;
    use windows::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM};
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        eCommunications, eMultimedia, eRender, AudioSessionStateActive, IAudioSessionControl2,
        IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTreeWalker,
        UIA_ButtonControlTypeId, UIA_CustomControlTypeId, UIA_DataGridControlTypeId,
        UIA_DocumentControlTypeId, UIA_GroupControlTypeId, UIA_HyperlinkControlTypeId,
        UIA_ListControlTypeId, UIA_ListItemControlTypeId, UIA_PaneControlTypeId,
        UIA_TabControlTypeId, UIA_TextControlTypeId, UIA_WindowControlTypeId,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
        IsWindowVisible,
    };

    const MAX_NODES: usize = 1400;
    const MAX_DEPTH: usize = 14;
    const SCAN_BUDGET: Duration = Duration::from_millis(75);
    const POLL_INTERVAL: Duration = Duration::from_millis(2000);
    const SILENT_STOP_AFTER: Duration = Duration::from_secs(10);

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

    fn is_browser_exe(name: &str) -> bool {
        matches!(
            name,
            "chrome.exe" | "msedge.exe" | "brave.exe" | "firefox.exe" | "opera.exe"
        )
    }

    fn window_title(hwnd: HWND) -> String {
        unsafe {
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return String::new();
            }
            let mut buf = vec![0u16; (len as usize) + 1];
            let copied = GetWindowTextW(hwnd, &mut buf);
            if copied <= 0 {
                String::new()
            } else {
                String::from_utf16_lossy(&buf[..copied as usize])
            }
        }
    }

    /// Returns `(has_active_discord_audio, candidate_pids)`.
    /// Matches Discord desktop apps directly, plus browsers only if they own a visible "Discord" window.
    fn is_discord_audio_active() -> (bool, Vec<(u32, bool)>) {
        let mut discord_pids: Vec<(u32, bool)> = Vec::new();
        let mut seen = HashSet::new();
        unsafe {
            let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return (false, discord_pids);
            };
            for role in [eMultimedia, eCommunications] {
                let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, role) else {
                    continue;
                };
                let Ok(mgr) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                    continue;
                };
                let Ok(sessions) = mgr.GetSessionEnumerator() else {
                    continue;
                };
                let count = sessions.GetCount().unwrap_or(0);
                for idx in 0..count {
                    let Ok(ctrl) = sessions.GetSession(idx) else {
                        continue;
                    };
                    if ctrl.GetState().ok() != Some(AudioSessionStateActive) {
                        continue;
                    }
                    let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                        continue;
                    };
                    let pid = ctrl2.GetProcessId().unwrap_or(0);
                    if pid == 0 || seen.contains(&pid) {
                        continue;
                    }
                    let Some(exe) = process_basename(pid) else {
                        continue;
                    };
                    let is_native_discord = is_discord_exe(&exe);
                    let is_browser = is_browser_exe(&exe);
                    if !is_native_discord && !is_browser {
                        continue;
                    }
                    // Check live peak audio level so silent active sessions don't wake UIA.
                    let audible = match ctrl.cast::<IAudioMeterInformation>() {
                        Ok(meter) => meter.GetPeakValue().unwrap_or(1.0) > 0.0004,
                        Err(_) => true,
                    };
                    if audible {
                        seen.insert(pid);
                        discord_pids.push((pid, is_native_discord));
                    }
                }
            }
        }
        let has_native = discord_pids.iter().any(|(_, native)| *native);
        let has_any = !discord_pids.is_empty();
        if has_native || !has_any {
            return (has_native, discord_pids);
        }
        // Only treat browser audio as Discord audio if a visible Discord window belongs to that PID.
        let wins = find_discord_windows(&discord_pids);
        (!wins.is_empty(), discord_pids)
    }

    struct EnumCtx {
        pids: Vec<(u32, bool)>,
        found: Vec<isize>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut EnumCtx);
        if IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if let Some(&(_, is_native)) = ctx.pids.iter().find(|&&(p, _)| p == pid) {
                if is_native {
                    ctx.found.push(hwnd.0 as isize);
                } else {
                    let title = window_title(hwnd);
                    if title.to_ascii_lowercase().contains("discord") {
                        ctx.found.push(hwnd.0 as isize);
                    }
                }
            }
        }
        BOOL(1)
    }

    fn find_discord_windows(pids: &[(u32, bool)]) -> Vec<isize> {
        let mut ctx = EnumCtx {
            pids: pids.to_vec(),
            found: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut EnumCtx as isize));
        }
        ctx.found
    }

    fn collect_item_text_forward(
        walker: &IUIAutomationTreeWalker,
        root: &IUIAutomationElement,
        out: &mut Vec<String>,
        budget: &mut usize,
        deadline: Instant,
        depth: usize,
    ) {
        if *budget == 0 || depth > 6 || out.len() >= 40 || Instant::now() >= deadline {
            return;
        }
        *budget = budget.saturating_sub(1);
        unsafe {
            if let Ok(ctype) = root.CurrentControlType() {
                if ctype == UIA_TextControlTypeId
                    || ctype == UIA_HyperlinkControlTypeId
                    || ctype == UIA_ButtonControlTypeId
                {
                    if let Ok(name) = root.CurrentName() {
                        let s = name.to_string();
                        let t = s.trim();
                        if !t.is_empty() && t.len() <= 240 {
                            out.push(t.to_string());
                        }
                    }
                }
            }
            let mut child = walker.GetFirstChildElement(root).ok();
            while let Some(c) = child {
                if *budget == 0 || out.len() >= 40 || Instant::now() >= deadline {
                    break;
                }
                collect_item_text_forward(walker, &c, out, budget, deadline, depth + 1);
                child = walker.GetNextSiblingElement(&c).ok();
            }
        }
    }

    fn looks_relevant_standalone(s: &str) -> bool {
        let l = s.to_ascii_lowercase();
        l.contains("jockie")
            || l.contains("jocky")
            || l.contains("playing")
            || l.contains(" / ")
            || s.contains('🎵')
            || s.contains('🎶')
            || s.contains('🎧')
            || s.contains('▶')
    }

    fn walk_reverse(
        walker: &IUIAutomationTreeWalker,
        el: &IUIAutomationElement,
        lines: &mut Vec<String>,
        budget: &mut usize,
        deadline: Instant,
        depth: usize,
    ) {
        if *budget == 0 || depth > MAX_DEPTH || lines.len() >= 80 || Instant::now() >= deadline {
            return;
        }
        *budget = budget.saturating_sub(1);
        unsafe {
            let Ok(ctype) = el.CurrentControlType() else {
                return;
            };
            if ctype == UIA_ListItemControlTypeId {
                // Join descendant text spans in forward reading order for each Discord message row!
                let mut parts = Vec::with_capacity(8);
                collect_item_text_forward(walker, el, &mut parts, budget, deadline, 0);
                if !parts.is_empty() {
                    let joined = parts.join(" ");
                    if joined.len() <= 600 {
                        lines.push(joined);
                    }
                }
                return;
            }
            if ctype == UIA_TextControlTypeId
                || ctype == UIA_HyperlinkControlTypeId
                || ctype == UIA_ButtonControlTypeId
            {
                if let Ok(name) = el.CurrentName() {
                    let s = name.to_string();
                    let t = s.trim();
                    if !t.is_empty() && t.len() <= 300 && looks_relevant_standalone(t) {
                        lines.push(t.to_string());
                    }
                }
                return;
            }
            let is_container = ctype == UIA_DocumentControlTypeId
                || ctype == UIA_GroupControlTypeId
                || ctype == UIA_PaneControlTypeId
                || ctype == UIA_ListControlTypeId
                || ctype == UIA_CustomControlTypeId
                || ctype == UIA_TabControlTypeId
                || ctype == UIA_DataGridControlTypeId
                || ctype == UIA_WindowControlTypeId;
            if !is_container {
                return;
            }
            let mut child = walker.GetLastChildElement(el).ok();
            while let Some(c) = child {
                if *budget == 0 || lines.len() >= 80 || Instant::now() >= deadline {
                    break;
                }
                walk_reverse(walker, &c, lines, budget, deadline, depth + 1);
                child = walker.GetPreviousSiblingElement(&c).ok();
            }
        }
    }

    fn scan_discord_window_uia(
        uia: &IUIAutomation,
        walker: &IUIAutomationTreeWalker,
        hwnd_raw: isize,
    ) -> Vec<String> {
        let mut lines = Vec::with_capacity(32);
        let deadline = Instant::now() + SCAN_BUDGET;
        let mut budget = MAX_NODES;
        unsafe {
            let Ok(root) = uia.ElementFromHandle(HWND(hwnd_raw as *mut c_void)) else {
                return lines;
            };
            walk_reverse(walker, &root, &mut lines, &mut budget, deadline, 0);
        }
        lines
    }

    fn event_sig(ev: &DiscordJockieEvent) -> String {
        match ev {
            DiscordJockieEvent::Started {
                dedup_key,
                position,
                ..
            } => {
                // Bucket m!np position into 5s slices so re-running m!np re-syncs playhead!
                let pos_bucket = position.map(|p| (p / 5.0).floor() as i64).unwrap_or(-1);
                format!("start:{dedup_key}:{pos_bucket}")
            }
            DiscordJockieEvent::Paused => "paused".into(),
            DiscordJockieEvent::Resumed => "resumed".into(),
            DiscordJockieEvent::Stopped => "stopped".into(),
        }
    }

    pub fn run_monitor_loop(
        enabled: Arc<AtomicBool>,
        events: EventBus,
        stop_flag: Arc<AtomicBool>,
    ) {
        let _com = unsafe { ComGuard::init_mta() };
        let mut uia: Option<(IUIAutomation, IUIAutomationTreeWalker)> = None;
        let mut had_active_track = false;
        let mut last_emitted_sig = String::new();
        let mut silent_since: Option<Instant> = None;

        while !stop_flag.load(Ordering::Relaxed) {
            std::thread::sleep(POLL_INTERVAL);
            if stop_flag.load(Ordering::Relaxed) {
                break;
            }
            if !enabled.load(Ordering::Relaxed) {
                had_active_track = false;
                last_emitted_sig.clear();
                silent_since = None;
                continue;
            }

            let (audio_active, pids) = is_discord_audio_active();
            if audio_active {
                silent_since = None;
                // Lazily initialize COM UIAutomation only once Discord actually plays audio!
                if uia.is_none() {
                    let created = unsafe {
                        CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_ALL)
                            .ok()
                            .and_then(|u| u.ControlViewWalker().ok().map(|w| (u, w)))
                    };
                    uia = created;
                }
                if let Some((ref u, ref w)) = uia {
                    let wins = find_discord_windows(&pids);
                    for hwnd_raw in wins {
                        let lines = scan_discord_window_uia(u, w, hwnd_raw);
                        if let Some(ev) = parse_discord_ui_lines(&lines) {
                            let sig = event_sig(&ev);
                            if sig != last_emitted_sig {
                                had_active_track = !matches!(ev, DiscordJockieEvent::Stopped);
                                last_emitted_sig = sig;
                                events.emit(AppEvent::DiscordJockie(ev));
                            }
                            break;
                        }
                    }
                }
            } else if had_active_track {
                let start = *silent_since.get_or_insert_with(Instant::now);
                if start.elapsed() >= SILENT_STOP_AFTER {
                    had_active_track = false;
                    last_emitted_sig.clear();
                    silent_since = None;
                    events.emit(AppEvent::DiscordJockie(DiscordJockieEvent::Stopped));
                }
            }
        }
    }
}
