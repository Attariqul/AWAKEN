use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const USER_AGENT: &str = concat!("AWAKEN-Desktop/", env!("CARGO_PKG_VERSION"));

#[derive(Clone, Debug, PartialEq)]
pub struct LyricLine {
    pub seconds: f64,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct LyricCandidate {
    pub source: String,
    pub track_name: String,
    pub artist_name: String,
    pub album_name: String,
    pub duration: f64,
    pub lrc: String,
    pub score: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LyricSyncPref {
    pub offset: f64,
    #[serde(default)]
    pub candidate_idx: usize,
    #[serde(default)]
    pub updated_at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LyricSyncStore {
    #[serde(default)]
    pub entries: HashMap<String, LyricSyncPref>,
}

fn now_unix_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl LyricSyncStore {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("lyric-sync.json");
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join("lyric-sync.next");
        let data = serde_json::to_vec_pretty(self).unwrap_or_default();
        std::fs::write(&tmp, data)?;
        std::fs::rename(tmp, dir.join("lyric-sync.json"))?;
        Ok(())
    }

    pub fn normalize_key(title: &str, artist: &str) -> String {
        format!(
            "{}::{}",
            title.trim().to_ascii_lowercase(),
            artist.trim().to_ascii_lowercase()
        )
    }

    pub fn get(&self, title: &str, artist: &str) -> Option<LyricSyncPref> {
        let key = Self::normalize_key(title, artist);
        self.entries.get(&key).cloned()
    }

    pub fn set(&mut self, title: &str, artist: &str, offset: f64, candidate_idx: usize) {
        let key = Self::normalize_key(title, artist);
        let rounded = (offset * 10.0).round() / 10.0;
        if rounded.abs() < 0.01 && candidate_idx == 0 {
            self.entries.remove(&key);
            return;
        }
        self.entries.insert(
            key,
            LyricSyncPref {
                offset: rounded.clamp(-10.0, 10.0),
                candidate_idx,
                updated_at: now_unix_epoch(),
            },
        );
        if self.entries.len() > 200 {
            let mut by_age: Vec<(String, u64)> = self
                .entries
                .iter()
                .map(|(k, v)| (k.clone(), v.updated_at))
                .collect();
            by_age.sort_by_key(|(_, ts)| *ts);
            let drop_n = self.entries.len().saturating_sub(200);
            for (k, _) in by_age.into_iter().take(drop_n) {
                self.entries.remove(&k);
            }
        }
    }
}

fn strip_enhanced_lrc_tags(raw: &str) -> String {
    if !raw.contains('<') {
        return raw.trim().to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(a) = rest.find('<') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        if let Some(b) = after.find('>') {
            let inner = after[..b].trim();
            let is_time_tag = inner.contains(':')
                && inner
                    .chars()
                    .all(|c| c.is_ascii_digit() || matches!(c, ':' | '.' | ' '));
            if is_time_tag {
                rest = &after[b + 1..];
                continue;
            }
        }
        out.push('<');
        rest = after;
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn parse_lrc(raw: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();
    let mut offset_ms = 0.0f64;

    for line in raw.lines() {
        let mut rest = line.trim();
        let mut stamps = Vec::new();
        while let Some(after_open) = rest.strip_prefix('[') {
            let Some(close) = after_open.find(']') else {
                break;
            };
            let tag = after_open[..close].trim();
            if let Some(off_str) = tag
                .strip_prefix("offset:")
                .or_else(|| tag.strip_prefix("OFFSET:"))
            {
                if let Ok(ms) = off_str.trim().parse::<f64>() {
                    offset_ms = ms;
                }
            } else if let Some((min_s, sec_raw)) = tag.split_once(':') {
                let sec_norm = sec_raw.replace(':', ".");
                if let (Ok(m), Ok(s)) = (min_s.trim().parse::<f64>(), sec_norm.trim().parse::<f64>())
                {
                    stamps.push(m * 60.0 + s);
                }
            }
            rest = &after_open[close + 1..];
        }
        let text = strip_enhanced_lrc_tags(rest);
        if !stamps.is_empty() {
            for seconds in stamps {
                out.push(LyricLine {
                    seconds,
                    text: text.clone(),
                });
            }
        }
    }

    if offset_ms.abs() > 0.5 {
        let shift = offset_ms / 1000.0;
        for item in &mut out {
            item.seconds = (item.seconds - shift).max(0.0);
        }
    }

    out.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    while out.first().is_some_and(|l| l.text.is_empty()) {
        out.remove(0);
    }
    let mut cleaned: Vec<LyricLine> = Vec::with_capacity(out.len());
    for item in out {
        if item.text.is_empty() && cleaned.last().is_some_and(|p| p.text.is_empty()) {
            continue;
        }
        cleaned.push(item);
    }
    while cleaned.last().is_some_and(|l| l.text.is_empty()) {
        cleaned.pop();
    }
    cleaned
}

pub fn active_lyric_index(lines: &[LyricLine], pos_sec: f64) -> Option<usize> {
    if lines.is_empty() {
        return None;
    }
    let target = pos_sec + 0.08;
    let mut chosen: Option<usize> = None;
    for (i, line) in lines.iter().enumerate() {
        if line.seconds <= target {
            chosen = Some(i);
        } else {
            break;
        }
    }
    chosen.filter(|&i| !lines[i].text.trim().is_empty())
}

pub fn clean_track_query(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for suffix in [" - Topic", " - VEVO", " VEVO", " Official", " Music"] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            if !stripped.trim().is_empty() {
                s = stripped.trim().to_string();
            }
        }
    }
    for sep in [" | ", " // ", " ｜ "] {
        if let Some((head, tail)) = s.split_once(sep) {
            let tl = tail.to_ascii_lowercase();
            if !head.trim().is_empty()
                && (tl.contains("official")
                    || tl.contains("video")
                    || tl.contains("lyric")
                    || tl.contains("lirik")
                    || tl.contains("audio")
                    || tl.contains("mv")
                    || tl.contains("sub")
                    || tl.contains("terjemahan")
                    || tl.contains("live")
                    || tl.contains("hd")
                    || tl.contains("4k")
                    || tl.contains("color coded"))
            {
                s = head.trim().to_string();
            }
        }
    }

    const NOISE_KEYWORDS: &[&str] = &[
        "official",
        "video",
        "lyric",
        "lirik",
        "audio",
        "mv",
        "m/v",
        "hd",
        "4k",
        "remaster",
        "visualizer",
        "color coded",
        "sub indo",
        "indo sub",
        "terjemahan",
        "with lyrics",
        "full version",
        "music video",
        "feat.",
        "feat ",
        "ft.",
        "ft ",
        "prod.",
    ];
    for (open, close) in [('(', ')'), ('[', ']'), ('【', '】')] {
        let mut cursor = 0usize;
        while cursor < s.len() {
            let Some(rel_a) = s[cursor..].find(open) else {
                break;
            };
            let a = cursor + rel_a;
            let after_open = a + open.len_utf8();
            let Some(rel_b) = s[after_open..].find(close) else {
                break;
            };
            let b = after_open + rel_b;
            let inner = s[after_open..b].to_ascii_lowercase();
            if NOISE_KEYWORDS.iter().any(|kw| inner.contains(kw)) {
                s.replace_range(a..b + close.len_utf8(), " ");
                cursor = a;
            } else {
                cursor = b + close.len_utf8();
            }
        }
    }

    let lower = s.to_ascii_lowercase();
    for marker in [" feat. ", " ft. ", " feat ", " ft "] {
        if let Some(pos) = lower.find(marker) {
            if pos >= 2 {
                s.truncate(pos);
                break;
            }
        }
    }

    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn norm_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                cur.push(lc);
            }
        } else if !cur.is_empty() {
            if cur.len() >= 2 || !cur.is_ascii() {
                out.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    if !cur.is_empty() && (cur.len() >= 2 || !cur.is_ascii()) {
        out.push(cur);
    }
    out
}

fn token_overlap_ratio(needle: &str, haystack: &str) -> f64 {
    let a = norm_tokens(needle);
    let b = norm_tokens(haystack);
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let hits = a.iter().filter(|tok| b.contains(tok)).count();
    hits as f64 / a.len() as f64
}

fn variant_penalty(query_full: &str, cand_full: &str) -> f64 {
    const VARIANTS: &[&str] = &[
        "sped up",
        "speed up",
        "slowed",
        "reverb",
        "nightcore",
        "remix",
        "karaoke",
        "instrumental",
        "acoustic",
        "live",
        "cover",
        "8d",
        "pitched",
    ];
    let q = query_full.to_ascii_lowercase();
    let c = cand_full.to_ascii_lowercase();
    let mut pen = 0.0;
    for v in VARIANTS {
        let q_has = q.contains(v);
        let c_has = c.contains(v);
        if c_has && !q_has {
            pen += 18.0;
        } else if q_has && !c_has {
            pen += 8.0;
        }
    }
    pen
}

#[allow(clippy::too_many_arguments)]
pub fn score_lrclib_candidate(
    raw_query_full: &str,
    want_title: &str,
    want_artist: &str,
    want_album: &str,
    duration_sec: f64,
    item_track: &str,
    item_artist: &str,
    item_album: &str,
    item_dur: f64,
    lrc: &str,
    idx: usize,
) -> Option<f64> {
    let parsed_lines = parse_lrc(lrc);
    if parsed_lines.len() < 3 {
        return None;
    }
    let has_dur = (15.0..=1800.0).contains(&duration_sec);
    let mut partial_pen = 0.0;
    if has_dur {
        if let Some(last_line) = parsed_lines.iter().rev().find(|l| !l.text.trim().is_empty()) {
            if last_line.seconds > duration_sec + 6.0 {
                return None;
            }
            if duration_sec >= 60.0 && last_line.seconds < duration_sec * 0.35 {
                partial_pen = 15.0;
            }
        }
    }
    let dur_diff = if has_dur && item_dur >= 15.0 {
        (item_dur - duration_sec).abs()
    } else {
        8.0
    };
    if has_dur && item_dur >= 15.0 && dur_diff > 25.0 {
        return None;
    }

    let title_sim = token_overlap_ratio(want_title, item_track)
        .max(token_overlap_ratio(item_track, want_title));
    let artist_sim = if want_artist.is_empty() {
        0.5
    } else {
        token_overlap_ratio(want_artist, item_artist)
            .max(token_overlap_ratio(item_artist, want_artist))
    };

    if title_sim < 0.25 && artist_sim < 0.5 {
        return None;
    }

    let cand_full = format!("{item_track} {item_artist} {item_album}");
    let var_pen = variant_penalty(raw_query_full, &cand_full);

    let mut score = dur_diff * 1.5 + var_pen + partial_pen + (idx as f64) * 0.2;
    score += (1.0 - title_sim) * 14.0;
    if !want_artist.is_empty() {
        score += (1.0 - artist_sim) * 9.0;
    }
    if !want_album.trim().is_empty() && !item_album.trim().is_empty() {
        let alb_sim = token_overlap_ratio(want_album, item_album)
            .max(token_overlap_ratio(item_album, want_album));
        if alb_sim >= 0.7 {
            score -= 3.5;
        }
    }
    if has_dur && item_dur >= 15.0 && dur_diff <= 2.5 {
        score -= 4.0;
    }
    Some(score)
}

fn http_client() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(7))
        .build()
        .ok()
}

async fn fetch_lrclib_exact(
    client: &reqwest::Client,
    raw_query_full: &str,
    track: &str,
    artist: &str,
    album: &str,
    duration_sec: f64,
) -> Option<LyricCandidate> {
    if track.is_empty() || artist.is_empty() {
        return None;
    }
    let mut params: Vec<(&str, String)> = vec![
        ("track_name", track.to_string()),
        ("artist_name", artist.to_string()),
    ];
    if !album.trim().is_empty() {
        params.push(("album_name", album.trim().to_string()));
    }
    if (15.0..=1800.0).contains(&duration_sec) {
        params.push(("duration", format!("{}", duration_sec.round() as u64)));
    }
    let resp = client
        .get("https://lrclib.net/api/get")
        .query(&params)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: serde_json::Value = resp.json().await.ok()?;
    let synced = val.get("syncedLyrics")?.as_str()?;
    if synced.trim().is_empty() {
        return None;
    }
    let item_track = val
        .get("trackName")
        .and_then(|v| v.as_str())
        .unwrap_or(track)
        .to_string();
    let item_artist = val
        .get("artistName")
        .and_then(|v| v.as_str())
        .unwrap_or(artist)
        .to_string();
    let item_album = val
        .get("albumName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let item_dur = val
        .get("duration")
        .and_then(|v| v.as_f64())
        .unwrap_or(duration_sec);
    let score = score_lrclib_candidate(
        raw_query_full,
        track,
        artist,
        album,
        duration_sec,
        &item_track,
        &item_artist,
        &item_album,
        item_dur,
        synced,
        0,
    )? - 3.0;
    Some(LyricCandidate {
        source: "LRCLIB".into(),
        track_name: item_track,
        artist_name: item_artist,
        album_name: item_album,
        duration: item_dur,
        lrc: synced.to_string(),
        score,
    })
}

async fn fetch_netease_candidates(
    client: &reqwest::Client,
    raw_query_full: &str,
    want_title: &str,
    want_artist: &str,
    want_album: &str,
    duration_sec: f64,
) -> Vec<LyricCandidate> {
    let q = if want_artist.is_empty() {
        want_title.to_string()
    } else {
        format!("{want_title} {want_artist}")
    };
    let Ok(resp) = client
        .post("https://music.163.com/api/cloudsearch/pc")
        .query(&[("s", q.as_str()), ("type", "1"), ("limit", "8")])
        .header("Referer", "https://music.163.com/")
        .header("Cookie", "os=pc")
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(val) = resp.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    let Some(songs) = val
        .get("result")
        .and_then(|r| r.get("songs"))
        .and_then(|s| s.as_array())
    else {
        return Vec::new();
    };

    let mut ranked_ids: Vec<(f64, i64, String, String, String, f64)> = Vec::new();
    for (idx, song) in songs.iter().take(8).enumerate() {
        let Some(id) = song.get("id").and_then(|v| v.as_i64()) else {
            continue;
        };
        let s_name = song
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let s_artist = song
            .get("ar")
            .and_then(|a| a.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.get("name").and_then(|n| n.as_str()))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let s_album = song
            .get("al")
            .and_then(|a| a.get("name"))
            .and_then(|n| n.as_str())
            .unwrap_or("")
            .to_string();
        let s_dur = song.get("dt").and_then(|v| v.as_f64()).unwrap_or(0.0) / 1000.0;
        let has_dur = (15.0..=1800.0).contains(&duration_sec);
        if has_dur && s_dur >= 15.0 && (s_dur - duration_sec).abs() > 25.0 {
            continue;
        }
        let t_sim = token_overlap_ratio(want_title, &s_name)
            .max(token_overlap_ratio(&s_name, want_title));
        let a_sim = if want_artist.is_empty() {
            0.5
        } else {
            token_overlap_ratio(want_artist, &s_artist)
                .max(token_overlap_ratio(&s_artist, want_artist))
        };
        if t_sim < 0.25 && a_sim < 0.5 {
            continue;
        }
        let dur_diff = if has_dur && s_dur >= 15.0 {
            (s_dur - duration_sec).abs()
        } else {
            8.0
        };
        let pre_score = dur_diff * 1.5
            + variant_penalty(raw_query_full, &format!("{s_name} {s_artist} {s_album}"))
            + (1.0 - t_sim) * 14.0
            + (1.0 - a_sim) * 9.0
            + (idx as f64) * 0.2;
        ranked_ids.push((pre_score, id, s_name, s_artist, s_album, s_dur));
    }
    ranked_ids.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut out = Vec::new();
    for (idx, (_, id, s_name, s_artist, s_album, s_dur)) in ranked_ids.into_iter().take(2).enumerate()
    {
        let Ok(lresp) = client
            .get("https://interface3.music.163.com/api/song/lyric/v1")
            .query(&[
                ("id", id.to_string()),
                ("lv", "1".to_string()),
                ("tv", "1".to_string()),
                ("yv", "1".to_string()),
                ("rv", "1".to_string()),
            ])
            .header("Referer", "https://music.163.com/")
            .header("Cookie", "os=pc")
            .send()
            .await
        else {
            continue;
        };
        if !lresp.status().is_success() {
            continue;
        }
        let Ok(lval) = lresp.json::<serde_json::Value>().await else {
            continue;
        };
        let Some(lrc) = lval
            .get("lrc")
            .and_then(|l| l.get("lyric"))
            .and_then(|s| s.as_str())
        else {
            continue;
        };
        if let Some(score) = score_lrclib_candidate(
            raw_query_full,
            want_title,
            want_artist,
            want_album,
            duration_sec,
            &s_name,
            &s_artist,
            &s_album,
            s_dur,
            lrc,
            idx,
        ) {
            out.push(LyricCandidate {
                source: "NetEase".into(),
                track_name: s_name,
                artist_name: s_artist,
                album_name: s_album,
                duration: s_dur,
                lrc: lrc.to_string(),
                score: score + 0.5,
            });
        }
    }
    out
}

pub async fn fetch_auto_lyrics_candidates(
    title: &str,
    artist: &str,
    album: &str,
    duration_sec: f64,
) -> Vec<LyricCandidate> {
    let raw_title = title.trim();
    let raw_artist = artist.trim();
    let clean_title = clean_track_query(title);
    let clean_artist = clean_track_query(artist);
    let clean_album = album.trim();
    if clean_title.is_empty() && raw_title.is_empty() {
        return Vec::new();
    }
    let Some(client) = http_client() else {
        return Vec::new();
    };
    let raw_full = format!("{title} {artist} {album}");
    let mut candidates: Vec<LyricCandidate> = Vec::new();

    let (eff_title, eff_artist) = if let Some((lhs, rhs)) = clean_title.split_once(" - ") {
        let lhs = lhs.trim();
        let rhs = rhs.trim();
        if clean_artist.is_empty()
            || clean_artist.to_ascii_lowercase().contains("youtube")
            || clean_artist.to_ascii_lowercase().contains("vevo")
            || lhs.eq_ignore_ascii_case(&clean_artist)
        {
            (rhs.to_string(), lhs.to_string())
        } else {
            (clean_title.clone(), clean_artist.clone())
        }
    } else {
        (clean_title.clone(), clean_artist.clone())
    };

    if !raw_artist.is_empty() && !raw_title.is_empty() {
        if let Some(c) =
            fetch_lrclib_exact(&client, &raw_full, raw_title, raw_artist, clean_album, duration_sec)
                .await
        {
            candidates.push(c);
        }
    }
    if !eff_artist.is_empty() && (eff_title != raw_title || eff_artist != raw_artist) {
        if let Some(c) = fetch_lrclib_exact(
            &client,
            &raw_full,
            &eff_title,
            &eff_artist,
            clean_album,
            duration_sec,
        )
        .await
        {
            candidates.push(c);
        }
    }
    if candidates.is_empty() && !clean_album.is_empty() && !eff_artist.is_empty() {
        if let Some(c) =
            fetch_lrclib_exact(&client, &raw_full, &eff_title, &eff_artist, "", duration_sec).await
        {
            candidates.push(c);
        }
    }
    if candidates.is_empty() {
        if let Some((lhs, rhs)) = clean_title.split_once(" - ") {
            let lhs = lhs.trim();
            let rhs = rhs.trim();
            if let Some(c) =
                fetch_lrclib_exact(&client, &raw_full, rhs, lhs, clean_album, duration_sec).await
            {
                candidates.push(c);
            } else if let Some(c) =
                fetch_lrclib_exact(&client, &raw_full, lhs, rhs, clean_album, duration_sec).await
            {
                candidates.push(c);
            }
        }
    }

    let query = if eff_artist.is_empty()
        || eff_title
            .to_ascii_lowercase()
            .contains(&eff_artist.to_ascii_lowercase())
    {
        eff_title.clone()
    } else {
        format!("{eff_title} {eff_artist}")
    };
    if let Ok(resp) = client
        .get("https://lrclib.net/api/search")
        .query(&[("q", query.as_str())])
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(serde_json::Value::Array(list)) = resp.json::<serde_json::Value>().await {
                for (idx, item) in list.iter().take(20).enumerate() {
                    let Some(synced) = item.get("syncedLyrics").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    if synced.trim().is_empty() {
                        continue;
                    }
                    let item_track = item
                        .get("trackName")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let item_artist = item
                        .get("artistName")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let item_album = item
                        .get("albumName")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let item_dur = item.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    if let Some(score) = score_lrclib_candidate(
                        &raw_full,
                        &eff_title,
                        &eff_artist,
                        clean_album,
                        duration_sec,
                        &item_track,
                        &item_artist,
                        &item_album,
                        item_dur,
                        synced,
                        idx,
                    ) {
                        candidates.push(LyricCandidate {
                            source: "LRCLIB".into(),
                            track_name: item_track,
                            artist_name: item_artist,
                            album_name: item_album,
                            duration: item_dur,
                            lrc: synced.to_string(),
                            score,
                        });
                    }
                }
            }
        }
    }

    candidates.sort_by(|a, b| a.score.total_cmp(&b.score));
    let mut unique_lrclib = 0usize;
    let mut seen_lrc: Vec<String> = Vec::new();
    for c in &candidates {
        let t = c.lrc.trim();
        if !seen_lrc.iter().any(|s| s == t) {
            seen_lrc.push(t.to_string());
            unique_lrclib += 1;
        }
    }
    let need_netease = unique_lrclib < 2
        || candidates.first().is_some_and(|c| c.score > 4.0)
        || !raw_full.is_ascii();
    if need_netease {
        let ne = fetch_netease_candidates(
            &client,
            &raw_full,
            &eff_title,
            &eff_artist,
            clean_album,
            duration_sec,
        )
        .await;
        candidates.extend(ne);
        candidates.sort_by(|a, b| a.score.total_cmp(&b.score));
    }

    let mut deduped: Vec<LyricCandidate> = Vec::new();
    for cand in candidates {
        if !deduped
            .iter()
            .any(|existing| existing.lrc.trim() == cand.lrc.trim())
        {
            deduped.push(cand);
            if deduped.len() >= 5 {
                break;
            }
        }
    }
    deduped
}

fn is_skippable_lyric_line(s: &str) -> bool {
    let t = s.trim();
    t.is_empty() || !t.chars().any(|c| c.is_alphanumeric())
}

fn stable_hash_hex(input: &str) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    input.hash(&mut h);
    format!("{:016x}", h.finish())
}

async fn translate_chunk_google(
    client: &reqwest::Client,
    text: &str,
    target_lang: &str,
) -> Option<(String, String)> {
    let tl = if target_lang.eq_ignore_ascii_case("en") {
        "en"
    } else {
        "id"
    };
    let resp = client
        .get("https://translate.googleapis.com/translate_a/single")
        .query(&[
            ("client", "gtx"),
            ("sl", "auto"),
            ("tl", tl),
            ("dt", "t"),
            ("q", text),
        ])
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: serde_json::Value = resp.json().await.ok()?;
    let arr = val.as_array()?;
    let segs = arr.first()?.as_array()?;
    let mut translated = String::new();
    for seg in segs {
        if let Some(part) = seg.as_array().and_then(|s| s.first()).and_then(|v| v.as_str()) {
            translated.push_str(part);
        }
    }
    let detected = arr
        .get(2)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    Some((translated, detected))
}

/// Translate lyric lines 1:1 into `target_lang` (`"id"` or `"en"`) with bounded disk cache
/// under `<cache_dir>/lyrics-tr-cache/` (max 100 files, LRU).
pub async fn translate_lrc_lines(
    lines: &[String],
    target_lang: &str,
    cache_dir: Option<&Path>,
    cache_key: &str,
) -> Vec<String> {
    if lines.is_empty() {
        return Vec::new();
    }
    let tl = if target_lang.eq_ignore_ascii_case("en") {
        "en"
    } else {
        "id"
    };
    let cache_file = cache_dir.map(|d| {
        let tr_dir = d.join("lyrics-tr-cache");
        let fname = format!("{}_{}.json", stable_hash_hex(cache_key), tl);
        (tr_dir.clone(), tr_dir.join(fname))
    });

    if let Some((_, ref fp)) = cache_file {
        if let Ok(raw) = std::fs::read_to_string(fp) {
            if let Ok(cached) = serde_json::from_str::<Vec<String>>(&raw) {
                if cached.len() == lines.len() {
                    return cached;
                }
            }
        }
    }

    let Some(client) = http_client() else {
        return vec![String::new(); lines.len()];
    };

    let mut unique_lines: Vec<String> = Vec::new();
    let mut idx_map: HashMap<String, usize> = HashMap::new();
    for line in lines {
        let trimmed = line.trim();
        if is_skippable_lyric_line(trimmed) {
            continue;
        }
        if !idx_map.contains_key(trimmed) {
            idx_map.insert(trimmed.to_string(), unique_lines.len());
            unique_lines.push(trimmed.to_string());
        }
    }
    if unique_lines.is_empty() {
        return vec![String::new(); lines.len()];
    }

    let mut translated_unique = vec![String::new(); unique_lines.len()];
    let mut same_lang_votes = 0usize;
    let mut total_chunks = 0usize;

    let mut chunk_start = 0usize;
    while chunk_start < unique_lines.len() {
        let mut chunk_end = chunk_start;
        let mut chunk_len = 0usize;
        while chunk_end < unique_lines.len() {
            let add_len = unique_lines[chunk_end].len() + 1;
            if chunk_end > chunk_start && chunk_len + add_len > 1200 {
                break;
            }
            chunk_len += add_len;
            chunk_end += 1;
            if chunk_end - chunk_start >= 25 {
                break;
            }
        }
        let joined = unique_lines[chunk_start..chunk_end].join("\n");
        if let Some((tr_text, detected)) = translate_chunk_google(&client, &joined, tl).await {
            total_chunks += 1;
            if detected == tl || (tl == "id" && (detected == "id" || detected == "ms")) {
                same_lang_votes += 1;
            }
            let parts: Vec<&str> = tr_text.split('\n').collect();
            if parts.len() == (chunk_end - chunk_start) {
                for (offset, part) in parts.into_iter().enumerate() {
                    let orig = unique_lines[chunk_start + offset].trim();
                    let cand = part.trim();
                    if !cand.is_empty() && !cand.eq_ignore_ascii_case(orig) {
                        translated_unique[chunk_start + offset] = cand.to_string();
                    }
                }
            }
        }
        chunk_start = chunk_end;
    }

    let result: Vec<String> = if total_chunks > 0 && same_lang_votes == total_chunks {
        vec![String::new(); lines.len()]
    } else {
        lines
            .iter()
            .map(|l| {
                let t = l.trim();
                idx_map
                    .get(t)
                    .and_then(|&ui| translated_unique.get(ui))
                    .cloned()
                    .unwrap_or_default()
            })
            .collect()
    };

    if total_chunks > 0 {
        if let Some((ref tr_dir, ref fp)) = cache_file {
            if std::fs::create_dir_all(tr_dir).is_ok() {
                if let Ok(json_bytes) = serde_json::to_vec(&result) {
                    let _ = std::fs::write(fp, json_bytes);
                }
                if let Ok(rd) = std::fs::read_dir(tr_dir) {
                    let mut files: Vec<(PathBuf, SystemTime)> = rd
                        .flatten()
                        .filter_map(|e| {
                            let m = e.metadata().ok()?;
                            m.is_file()
                                .then(|| (e.path(), m.modified().unwrap_or(UNIX_EPOCH)))
                        })
                        .collect();
                    if files.len() > 100 {
                        files.sort_by_key(|(_, ts)| *ts);
                        let excess = files.len() - 100;
                        for (old_p, _) in files.into_iter().take(excess) {
                            let _ = std::fs::remove_file(old_p);
                        }
                    }
                }
            }
        }
    }

    result
}
