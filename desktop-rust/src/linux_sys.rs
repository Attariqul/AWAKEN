//! Linux / Fedora KDE Plasma 6 system layer & cross-platform pure parsers.
//!
//! Pure parsing helpers are always compiled so unit tests verify them on both
//! Windows and Linux hosts. Runtime adapters are gated behind `target_os = "linux"`.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopAppParsed {
    pub name: String,
    pub exec: String,
}

/// Parses a FreeDesktop `.desktop` file's `[Desktop Entry]` section.
/// Returns `None` for non-Application entries, `NoDisplay=true`, `Hidden=true`,
/// or entries missing `Name` / `Exec`.
pub fn parse_desktop_entry(contents: &str) -> Option<DesktopAppParsed> {
    let mut in_entry = false;
    let mut entry_type = "";
    let mut name: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut no_display = false;
    let mut hidden = false;

    for raw in contents.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "Type" => entry_type = val,
            "Name" if name.is_none() => name = Some(val.to_string()),
            "Exec" => exec = Some(strip_desktop_field_codes(val)),
            "NoDisplay" => no_display = val.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }

    if entry_type != "Application" || no_display || hidden {
        return None;
    }
    let name = name?.trim().to_string();
    let exec = exec?.trim().to_string();
    if name.is_empty() || exec.is_empty() {
        return None;
    }
    Some(DesktopAppParsed { name, exec })
}

fn strip_desktop_field_codes(exec: &str) -> String {
    exec.split_whitespace()
        .filter(|tok| {
            !matches!(
                *tok,
                "%f" | "%F" | "%u" | "%U" | "%d" | "%D" | "%n" | "%N" | "%i" | "%c" | "%k" | "%v" | "%m"
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parses `/proc/meminfo` and returns `(ram_pct, used_gb, total_gb)`.
pub fn parse_proc_meminfo(contents: &str) -> (u8, f32, f32) {
    let mut total_kb: u64 = 0;
    let mut avail_kb: Option<u64> = None;
    let mut free_kb: u64 = 0;

    for line in contents.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        let Some(val_str) = parts.next() else { continue };
        let Ok(val) = val_str.parse::<u64>() else { continue };
        match key {
            "MemTotal:" => total_kb = val,
            "MemAvailable:" => avail_kb = Some(val),
            "MemFree:" => free_kb = val,
            _ => {}
        }
    }

    if total_kb == 0 {
        return (0, 0.0, 0.0);
    }
    let available = avail_kb.unwrap_or(free_kb).min(total_kb);
    let used_kb = total_kb.saturating_sub(available);
    let pct = ((used_kb as f64 / total_kb as f64) * 100.0).round().clamp(0.0, 100.0) as u8;
    let total_gb = (total_kb as f64 / (1024.0 * 1024.0)) as f32;
    let used_gb = (used_kb as f64 / (1024.0 * 1024.0)) as f32;
    (pct, used_gb, total_gb)
}

/// Parses `/proc/mounts` into `(device, mount_point)` pairs for real local filesystems.
pub fn parse_proc_mounts(contents: &str) -> Vec<(String, String)> {
    const ALLOWED_FS: &[&str] = &[
        "ext4", "ext3", "btrfs", "xfs", "f2fs", "ntfs", "ntfs3", "vfat", "exfat", "fuseblk", "zfs",
    ];
    let mut out = Vec::new();
    let mut seen_mounts = std::collections::HashSet::new();

    for line in contents.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let dev = parts[0];
        let mount = unescape_mount_path(parts[1]);
        let fstype = parts[2];
        if !ALLOWED_FS.contains(&fstype) {
            continue;
        }
        if mount.starts_with("/boot")
            || mount.starts_with("/var/lib/containers")
            || mount.starts_with("/var/lib/docker")
            || mount.starts_with("/snap")
        {
            continue;
        }
        if dev == "none" || dev.starts_with("portal") {
            continue;
        }
        if seen_mounts.insert(mount.clone()) {
            out.push((dev.to_string(), mount));
        }
    }
    out
}

fn unescape_mount_path(s: &str) -> String {
    s.replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
        .replace("\\134", "\\")
}

/// Parses `wpctl get-volume @DEFAULT_AUDIO_SINK@` output (e.g. `Volume: 0.65 [MUTED]`).
pub fn parse_wpctl_volume(output: &str) -> Option<(f32, bool)> {
    let line = output.lines().find(|l| l.contains("Volume:"))?;
    let after = line.split("Volume:").nth(1)?.trim();
    let num_tok = after.split_whitespace().next()?;
    let vol = num_tok.parse::<f32>().ok()?.clamp(0.0, 1.5);
    let muted = line.to_ascii_uppercase().contains("[MUTED]");
    Some((vol.clamp(0.0, 1.0), muted))
}

/// Parses tab-separated output from:
/// `playerctl metadata --format '{{status}}\t{{title}}\t{{artist}}\t{{xesam:album}}\t{{position}}\t{{mpris:length}}'`
/// Returns `(title, artist, album, is_playing, position_secs, duration_secs)`.
pub fn parse_mpris_metadata(output: &str) -> Option<(String, String, String, bool, f64, f64)> {
    let line = output.lines().next()?.trim_end_matches('\r');
    if line.is_empty() {
        return None;
    }
    let parts: Vec<&str> = line.split('\t').collect();
    if parts.len() < 3 {
        return None;
    }
    let status = parts[0].trim();
    let title = parts[1].trim().to_string();
    let artist = parts[2].trim().to_string();
    let album = parts.get(3).map(|s| s.trim().to_string()).unwrap_or_default();
    let pos_us = parts
        .get(4)
        .and_then(|s| s.trim().parse::<f64>().ok())
        .unwrap_or(0.0);
    let len_us = parts
        .get(5)
        .and_then(|s| s.trim().parse::<f64>().ok())
        .unwrap_or(0.0);
    if title.is_empty() && artist.is_empty() {
        return None;
    }
    let is_playing = status.eq_ignore_ascii_case("Playing");
    Some((title, artist, album, is_playing, pos_us / 1_000_000.0, len_us / 1_000_000.0))
}

/// Formats a FreeDesktop Trash `.trashinfo` metadata file.
pub fn format_trashinfo(original_path: &str, deletion_iso: &str) -> String {
    let encoded = percent_encode_trash_path(original_path);
    format!("[Trash Info]\nPath={encoded}\nDeletionDate={deletion_iso}\n")
}

fn percent_encode_trash_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[derive(Default, Debug)]
pub struct KdotoolIdMap {
    map: std::collections::HashMap<isize, String>,
}

impl KdotoolIdMap {
    pub fn clear(&mut self) {
        self.map.clear();
    }

    pub fn register(&mut self, wid: &str, fallback_idx: usize) -> isize {
        use std::hash::{Hash, Hasher};

        if let Some(candidate) = wid
            .parse::<isize>()
            .ok()
            .and_then(isize::checked_abs)
            .filter(|&v| v > 0)
        {
            match self.map.get(&candidate) {
                None => {
                    self.map.insert(candidate, wid.to_string());
                    return candidate;
                }
                Some(existing) if existing == wid => {
                    return candidate;
                }
                _ => {}
            }
        }

        let mut h = std::collections::hash_map::DefaultHasher::new();
        wid.hash(&mut h);
        let mut candidate = (h.finish() & (isize::MAX as u64)) as isize;
        if candidate <= 0 {
            candidate = (fallback_idx as isize).saturating_add(1).max(1);
        }
        while let Some(existing) = self.map.get(&candidate) {
            if existing == wid {
                return candidate;
            }
            candidate = if candidate == isize::MAX { 1 } else { candidate + 1 };
        }
        self.map.insert(candidate, wid.to_string());
        candidate
    }

    pub fn resolve(&self, hwnd: isize) -> Option<String> {
        self.map.get(&hwnd).cloned()
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use crate::explorer_fs::DriveInfo;
    use crate::file_index::StartAppEntry;
    use crate::taskbar_sys::{normalize_app_key, RunningWindow};
    use crate::win_audio::AudioOutputDevice;
    use crate::win_media::MediaSnapshot;
    use crate::win_sys::{CpuSampler, MemoryMetrics, MonitorRect, SystemStats};
    use std::collections::HashSet;
    use std::ffi::CString;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::mpsc::Sender;
    use std::sync::Mutex;

    static IPC_LOCK_STREAM: Mutex<Option<std::fs::File>> = Mutex::new(None);

    pub fn home_dir() -> PathBuf {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"))
    }

    pub fn runtime_socket_path() -> PathBuf {
        if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
            PathBuf::from(dir).join("awaken.sock")
        } else {
            PathBuf::from("/tmp").join(format!("awaken-{}.sock", unsafe { libc::getuid() }))
        }
    }

    fn lock_file_path() -> PathBuf {
        runtime_socket_path().with_extension("lock")
    }

    pub fn try_acquire_single_instance() -> bool {
        use std::os::unix::io::AsRawFd;
        let path = lock_file_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let Ok(file) = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(&path)
        else {
            return true;
        };
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc == 0 {
            if let Ok(mut g) = IPC_LOCK_STREAM.lock() {
                *g = Some(file);
            }
            true
        } else {
            false
        }
    }

    pub fn send_ipc_command(cmd: &str) -> Result<(), String> {
        let sock = runtime_socket_path();
        let mut stream = UnixStream::connect(&sock)
            .map_err(|e| format!("AWAKEN belum berjalan ({}): {e}", sock.display()))?;
        stream
            .write_all(format!("{cmd}\n").as_bytes())
            .map_err(|e| format!("Gagal mengirim IPC '{cmd}': {e}"))?;
        let _ = stream.flush();
        Ok(())
    }

    pub fn focus_existing_instance(open_console: bool) -> bool {
        let cmd = if open_console { "focus_console" } else { "focus" };
        send_ipc_command(cmd).is_ok()
    }

    pub fn start_ipc_server(tx: Sender<String>) {
        let sock = runtime_socket_path();
        let _ = std::fs::remove_file(&sock);
        let Ok(listener) = UnixListener::bind(&sock) else {
            return;
        };
        let _ = std::thread::Builder::new()
            .name("awaken-ipc".into())
            .spawn(move || {
                for conn in listener.incoming().flatten() {
                    let mut reader = BufReader::new(conn);
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_ok() {
                        let cmd = line.trim().to_string();
                        if !cmd.is_empty() {
                            let _ = tx.send(cmd);
                        }
                    }
                }
            });
    }

    pub fn wait_for_previous_instance_exit(max_wait_ms: u64) {
        let step = std::time::Duration::from_millis(100);
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(max_wait_ms);
        while std::time::Instant::now() < deadline {
            if try_acquire_single_instance() {
                return;
            }
            std::thread::sleep(step);
        }
    }

    pub fn memory_metrics() -> MemoryMetrics {
        let Ok(statm) = std::fs::read_to_string("/proc/self/statm") else {
            return MemoryMetrics::default();
        };
        let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) as u64;
        let parts: Vec<u64> = statm
            .split_whitespace()
            .filter_map(|s| s.parse().ok())
            .collect();
        let rss_bytes = parts.get(1).copied().unwrap_or(0).saturating_mul(page_size);
        let data_bytes = parts.get(5).copied().unwrap_or(0).saturating_mul(page_size);
        MemoryMetrics {
            private_bytes: data_bytes,
            working_set_bytes: rss_bytes,
            private_mb: data_bytes as f64 / (1024.0 * 1024.0),
            working_set_mb: rss_bytes as f64 / (1024.0 * 1024.0),
        }
    }

    pub fn trim_working_set() {}

    pub fn enumerate_monitors() -> Vec<MonitorRect> {
        vec![MonitorRect {
            index: 1,
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
            is_primary: true,
        }]
    }

    pub fn battery_status() -> (Option<u8>, bool) {
        let Ok(rd) = std::fs::read_dir("/sys/class/power_supply") else {
            return (None, false);
        };
        for entry in rd.flatten() {
            let p = entry.path();
            let ty = std::fs::read_to_string(p.join("type")).unwrap_or_default();
            if !ty.trim().eq_ignore_ascii_case("Battery") {
                continue;
            }
            let cap = std::fs::read_to_string(p.join("capacity"))
                .ok()
                .and_then(|s| s.trim().parse::<u8>().ok());
            let status = std::fs::read_to_string(p.join("status")).unwrap_or_default();
            let charging = matches!(status.trim(), "Charging" | "Full");
            return (cap, charging);
        }
        (None, false)
    }

    pub fn sample_system_stats(_sampler: &mut CpuSampler) -> SystemStats {
        let meminfo = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let (ram_pct, ram_used_gb, ram_total_gb) = parse_proc_meminfo(&meminfo);
        let cpu_pct = sample_cpu_quick();
        SystemStats {
            cpu_pct,
            ram_pct,
            ram_used_gb,
            ram_total_gb,
        }
    }

    fn read_proc_stat_totals() -> Option<(u64, u64)> {
        let s = std::fs::read_to_string("/proc/stat").ok()?;
        let line = s.lines().next()?;
        let vals: Vec<u64> = line
            .split_whitespace()
            .skip(1)
            .filter_map(|v| v.parse::<u64>().ok())
            .collect();
        if vals.len() < 4 {
            return None;
        }
        let idle = vals[3].saturating_add(vals.get(4).copied().unwrap_or(0));
        let total: u64 = vals.iter().sum();
        Some((idle, total))
    }

    fn sample_cpu_quick() -> u8 {
        static PREV: Mutex<Option<(u64, u64)>> = Mutex::new(None);
        let Some((idle, total)) = read_proc_stat_totals() else {
            return 0;
        };
        let Ok(mut g) = PREV.lock() else {
            return 0;
        };
        let pct = if let Some((pi, pt)) = *g {
            let dt = total.saturating_sub(pt);
            let di = idle.saturating_sub(pi);
            if dt == 0 {
                0
            } else {
                (((dt.saturating_sub(di)) as f64 / dt as f64) * 100.0)
                    .round()
                    .clamp(0.0, 100.0) as u8
            }
        } else {
            0
        };
        *g = Some((idle, total));
        pct
    }

    fn run_output(bin: &str, args: &[&str]) -> Option<String> {
        let out = Command::new(bin)
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        Some(String::from_utf8_lossy(&out.stdout).to_string())
    }

    fn spawn_detached(bin: &str, args: &[&str]) -> bool {
        Command::new(bin)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
    }

    pub fn shell_open(target: &str) -> bool {
        spawn_detached("xdg-open", &[target])
    }

    pub fn open_in_terminal(dir: &Path) {
        let d = dir.to_string_lossy().to_string();
        if spawn_detached("konsole", &["--workdir", &d]) {
            return;
        }
        if spawn_detached("kitty", &["--directory", &d]) {
            return;
        }
        if spawn_detached("alacritty", &["--working-directory", &d]) {
            return;
        }
        let _ = spawn_detached("xterm", &["-e", &format!("cd '{d}' && exec $SHELL")]);
    }

    pub fn clipboard_set_text(text: &str) -> bool {
        let Ok(mut child) = Command::new("wl-copy")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return false;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        child.wait().map(|s| s.success()).unwrap_or(false)
    }

    pub fn clipboard_get_text() -> Option<String> {
        run_output("wl-paste", &["--no-newline"])
    }

    pub fn pick_open_file(title: &str) -> Option<PathBuf> {
        let out = run_output("kdialog", &["--title", title, "--getopenfilename"])
            .or_else(|| run_output("zenity", &["--file-selection", "--title", title]))?;
        let trimmed = out.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(PathBuf::from(trimmed))
        }
    }

    fn autostart_desktop_path() -> PathBuf {
        let cfg = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join(".config"));
        cfg.join("autostart").join("awaken.desktop")
    }

    pub fn is_autostart_enabled() -> bool {
        autostart_desktop_path().is_file()
    }

    pub fn set_autostart_enabled(enabled: bool) -> Result<(), String> {
        let path = autostart_desktop_path();
        if !enabled {
            if path.exists() {
                std::fs::remove_file(&path).map_err(|e| e.to_string())?;
            }
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = format!(
            "[Desktop Entry]\nType=Application\nName=AWAKEN Desktop\nExec={} --background\nX-KDE-AutostartPhase=2\n",
            exe.display()
        );
        std::fs::write(&path, body).map_err(|e| e.to_string())
    }

    pub fn ping_host(host: &str) -> Result<u32, String> {
        let out = run_output("ping", &["-c", "1", "-W", "1", host])
            .ok_or_else(|| format!("ping {host} gagal"))?;
        for line in out.lines() {
            if let Some(idx) = line.find("time=") {
                let tail = &line[idx + 5..];
                let num = tail.split_whitespace().next().unwrap_or("");
                if let Ok(ms) = num.parse::<f32>() {
                    return Ok(ms.round().max(1.0) as u32);
                }
            }
        }
        Err("Timeout".into())
    }

    pub fn lock_workstation() {
        let _ = spawn_detached("loginctl", &["lock-session"]);
    }

    pub fn sleep_system() {
        let _ = spawn_detached("systemctl", &["suspend"]);
    }

    pub fn restart_system() {
        let _ = spawn_detached("systemctl", &["reboot"]);
    }

    pub fn shutdown_system() {
        let _ = spawn_detached("systemctl", &["poweroff"]);
    }

    // ---- Audio (PipeWire / wpctl) ----

    pub fn get_master_volume() -> Option<(f32, bool)> {
        let out = run_output("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])?;
        parse_wpctl_volume(&out)
    }

    pub fn step_master_volume(delta: f32) -> Option<(f32, bool)> {
        let pct = (delta.abs() * 100.0).round().max(1.0) as i32;
        let arg = if delta >= 0.0 {
            format!("{pct}%+")
        } else {
            format!("{pct}%-")
        };
        let _ = run_output("wpctl", &["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", &arg]);
        get_master_volume()
    }

    pub fn toggle_master_mute() -> Option<(f32, bool)> {
        let _ = run_output("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]);
        get_master_volume()
    }

    pub fn list_audio_outputs() -> Vec<AudioOutputDevice> {
        let Some(out) = run_output("wpctl", &["status"]) else {
            return Vec::new();
        };
        let mut in_sinks = false;
        let mut devices = Vec::new();
        for line in out.lines() {
            let trimmed = line.trim();
            if trimmed.contains("Sinks:") {
                in_sinks = true;
                continue;
            }
            if in_sinks && (trimmed.is_empty() || trimmed.ends_with(':')) {
                break;
            }
            if !in_sinks {
                continue;
            }
            let cleaned = trimmed.trim_start_matches(['│', '├', '└', '─', ' ']);
            let is_default = cleaned.starts_with('*');
            let body = cleaned.trim_start_matches('*').trim();
            let Some((id, rest)) = body.split_once('.') else {
                continue;
            };
            let id = id.trim();
            if !id.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let name = rest.split("[vol:").next().unwrap_or(rest).trim().to_string();
            let lower = name.to_ascii_lowercase();
            let is_bluetooth = lower.contains("bluetooth")
                || lower.contains("bluez")
                || lower.contains("airpods")
                || lower.contains("buds")
                || lower.contains("headset");
            devices.push(AudioOutputDevice {
                id: id.to_string(),
                name,
                is_default,
                is_bluetooth,
                battery_pct: None,
            });
        }
        devices
    }

    pub fn current_default_audio_output() -> Option<AudioOutputDevice> {
        list_audio_outputs().into_iter().find(|d| d.is_default)
    }

    pub fn set_default_audio_output(device_id: &str) -> bool {
        run_output("wpctl", &["set-default", device_id]).is_some()
    }

    // ---- Media (MPRIS2 / playerctl) ----

    pub fn poll_media_snapshot() -> MediaSnapshot {
        let Some(out) = run_output(
            "playerctl",
            &[
                "metadata",
                "--format",
                "{{status}}\t{{title}}\t{{artist}}\t{{xesam:album}}\t{{position}}\t{{mpris:length}}",
            ],
        ) else {
            return MediaSnapshot::default();
        };
        let Some((title, artist, album, is_playing, position_secs, duration_secs)) =
            parse_mpris_metadata(&out)
        else {
            return MediaSnapshot::default();
        };
        let app = run_output("playerctl", &["metadata", "--format", "{{playerName}}"])
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        MediaSnapshot {
            available: true,
            title,
            artist,
            album,
            app,
            duration: duration_secs,
            playing: is_playing,
            playback_rate: if is_playing { 1.0 } else { 0.0 },
            raw_position: position_secs,
            has_timeline: duration_secs > 0.0,
            ..MediaSnapshot::default()
        }
    }

    pub fn media_play_pause() {
        let _ = spawn_detached("playerctl", &["play-pause"]);
    }

    pub fn media_next() {
        let _ = spawn_detached("playerctl", &["next"]);
    }

    pub fn media_prev() {
        let _ = spawn_detached("playerctl", &["previous"]);
    }

    // ---- Drives & FreeDesktop Trash ----

    pub fn list_drives() -> Vec<DriveInfo> {
        let Ok(mounts) = std::fs::read_to_string("/proc/mounts") else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (dev, mp) in parse_proc_mounts(&mounts) {
            let (total, free) = statvfs_bytes(&mp);
            if total == 0 {
                continue;
            }
            let label = if mp == "/" {
                "Sistem (/)".to_string()
            } else {
                Path::new(&mp)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| dev.clone())
            };
            out.push(DriveInfo {
                root: mp,
                label,
                kind_label: dev,
                total_bytes: total,
                free_bytes: free,
            });
        }
        out
    }

    fn statvfs_bytes(path: &str) -> (u64, u64) {
        let Ok(cpath) = CString::new(path) else {
            return (0, 0);
        };
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(cpath.as_ptr(), &mut st) } != 0 {
            return (0, 0);
        }
        let frsize = st.f_frsize as u64;
        let total = (st.f_blocks as u64).saturating_mul(frsize);
        let free = (st.f_bavail as u64).saturating_mul(frsize);
        (total, free)
    }

    pub fn move_to_trash(paths: &[PathBuf]) -> Result<(), String> {
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join(".local/share"));
        let files_dir = data_home.join("Trash/files");
        let info_dir = data_home.join("Trash/info");
        std::fs::create_dir_all(&files_dir).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&info_dir).map_err(|e| e.to_string())?;
        let now_iso = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();

        for src in paths {
            let abs = if src.is_absolute() {
                src.clone()
            } else {
                std::fs::canonicalize(src).unwrap_or_else(|_| src.clone())
            };
            let base = abs
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "item".into());
            let mut dest_name = base.clone();
            let mut n = 1usize;
            while files_dir.join(&dest_name).exists() || info_dir.join(format!("{dest_name}.trashinfo")).exists() {
                dest_name = format!("{base}.{n}");
                n += 1;
            }
            let dest_file = files_dir.join(&dest_name);
            let dest_info = info_dir.join(format!("{dest_name}.trashinfo"));
            let meta = format_trashinfo(&abs.to_string_lossy(), &now_iso);
            std::fs::write(&dest_info, meta).map_err(|e| e.to_string())?;
            if let Err(_rename_err) = std::fs::rename(&abs, &dest_file) {
                let status = Command::new("mv")
                    .arg("--")
                    .arg(&abs)
                    .arg(&dest_file)
                    .status()
                    .map_err(|e| e.to_string())?;
                if !status.success() {
                    let _ = std::fs::remove_file(&dest_info);
                    return Err(format!("Gagal memindahkan '{}' ke Trash", abs.display()));
                }
            }
        }
        Ok(())
    }

    // ---- KDE Plasma 6 Panel & KWin / kdotool ----

    fn plasma_panel_state_path() -> PathBuf {
        let cfg = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join(".config"));
        cfg.join("awaken-plasma-panel.state")
    }

    fn run_plasmashell_script_output(js: &str) -> Option<String> {
        for qdbus in ["qdbus6", "qdbus-qt6", "qdbus"] {
            if let Some(out) = run_output(
                qdbus,
                &["org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell.evaluateScript", js],
            ) {
                return Some(out);
            }
        }
        None
    }

    fn run_plasmashell_script(js: &str) {
        let _ = run_plasmashell_script_output(js);
    }

    pub fn hide_kde_panels() {
        let state_path = plasma_panel_state_path();
        if !state_path.exists() {
            if let Some(out) = run_plasmashell_script_output(
                "panels().forEach(function(p) { if (p.location == 'bottom') print(p.floating + ':' + p.height); });",
            ) {
                if let Some(line) = out.lines().map(str::trim).find(|l| l.contains(':')) {
                    if let Some(parent) = state_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let _ = std::fs::write(&state_path, line);
                }
            }
        }
        run_plasmashell_script(
            "panels().forEach(function(p) { if (p.location == 'bottom') { p.floating = false; p.hiding = 'windowsgobelow'; if (p.height > 36) p.height = 36; } });",
        );
    }

    pub fn restore_kde_panels() {
        let state_path = plasma_panel_state_path();
        let mut floating = true;
        let mut height: u32 = 46;
        if let Ok(raw) = std::fs::read_to_string(&state_path) {
            if let Some((f_str, h_str)) = raw.trim().split_once(':') {
                let f_trim = f_str.trim();
                floating = f_trim.eq_ignore_ascii_case("true") || f_trim == "1";
                if let Ok(parsed_h) = h_str.trim().parse::<u32>() {
                    height = parsed_h.clamp(28, 120);
                }
            }
            let _ = std::fs::remove_file(&state_path);
        }
        let js = format!(
            "panels().forEach(function(p) {{ if (p.location == 'bottom') {{ p.hiding = 'normal'; p.floating = {floating}; p.height = {height}; }} else {{ p.hiding = 'normal'; }} }});"
        );
        run_plasmashell_script(&js);
    }

    pub fn toggle_show_desktop() {
        for qdbus in ["qdbus6", "qdbus-qt6", "qdbus"] {
            if spawn_detached(
                qdbus,
                &["org.kde.kglobalaccel", "/component/kwin", "invokeShortcut", "Show Desktop"],
            ) {
                return;
            }
        }
    }

    static KDOTOOL_IDS: std::sync::OnceLock<std::sync::Mutex<super::KdotoolIdMap>> =
        std::sync::OnceLock::new();

    fn kdotool_map() -> &'static std::sync::Mutex<super::KdotoolIdMap> {
        KDOTOOL_IDS.get_or_init(|| std::sync::Mutex::new(super::KdotoolIdMap::default()))
    }

    pub fn enumerate_kdotool_windows() -> Vec<RunningWindow> {
        let Some(ids) = run_output("kdotool", &["search", "--onlyvisible", "."]) else {
            return Vec::new();
        };
        let active_id = run_output("kdotool", &["getactivewindow"])
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let mut out = Vec::new();
        let mut new_map = super::KdotoolIdMap::default();
        for (idx, line) in ids.lines().enumerate() {
            let wid = line.trim();
            if wid.is_empty() {
                continue;
            }
            let title = run_output("kdotool", &["getwindowname", wid])
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            if title.is_empty() {
                continue;
            }
            let pid = run_output("kdotool", &["getwindowpid", wid])
                .and_then(|s| s.trim().parse::<u32>().ok())
                .unwrap_or(0);
            let exe_path = if pid > 0 {
                std::fs::read_link(format!("/proc/{pid}/exe"))
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let app_key = if exe_path.is_empty() {
                normalize_app_key(&title)
            } else {
                normalize_app_key(&exe_path)
            };
            let hwnd = new_map.register(wid, idx);
            out.push(RunningWindow {
                hwnd,
                pid,
                title,
                exe_path,
                app_key,
                is_minimized: false,
                is_active: wid == active_id,
            });
        }
        if let Ok(mut g) = kdotool_map().lock() {
            *g = new_map;
        }
        out
    }

    pub fn active_window_app_name() -> Option<String> {
        if let Some(name) = crate::linux_kwin::active_window_friendly_name() {
            return Some(name);
        }
        let wid = run_output("kdotool", &["getactivewindow"])?;
        let wid = wid.trim();
        if wid.is_empty() {
            return None;
        }
        let pid = run_output("kdotool", &["getwindowpid", wid])
            .and_then(|s| s.trim().parse::<u32>().ok())?;
        let exe = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
        let base = exe.file_name()?.to_string_lossy().to_string();
        Some(crate::screen_time::friendly_process_name(&base))
    }

    pub fn focus_window_by_hwnd(hwnd: isize) {
        let wid = kdotool_map()
            .lock()
            .ok()
            .and_then(|m| m.resolve(hwnd))
            .unwrap_or_else(|| hwnd.to_string());
        let _ = spawn_detached("kdotool", &["windowactivate", &wid]);
    }

    pub fn minimize_window_by_hwnd(hwnd: isize) {
        let wid = kdotool_map()
            .lock()
            .ok()
            .and_then(|m| m.resolve(hwnd))
            .unwrap_or_else(|| hwnd.to_string());
        let _ = spawn_detached("kdotool", &["windowminimize", &wid]);
    }

    pub fn close_window_by_hwnd(hwnd: isize) {
        let wid = kdotool_map()
            .lock()
            .ok()
            .and_then(|m| m.resolve(hwnd))
            .unwrap_or_else(|| hwnd.to_string());
        let _ = spawn_detached("kdotool", &["windowclose", &wid]);
    }

    pub fn launch_app(target: &str) {
        let trimmed = target.trim();
        if trimmed.is_empty() {
            return;
        }
        let p = Path::new(trimmed);
        if p.extension().and_then(|e| e.to_str()) == Some("desktop") {
            if let Ok(body) = std::fs::read_to_string(p) {
                if let Some(parsed) = parse_desktop_entry(&body) {
                    let _ = spawn_detached("sh", &["-c", &parsed.exec]);
                    return;
                }
            }
        }
        if let Some(desk) = crate::linux_icons::resolve_desktop_file_path(trimmed) {
            if let Ok(body) = std::fs::read_to_string(&desk) {
                if let Some(parsed) = parse_desktop_entry(&body) {
                    let _ = spawn_detached("sh", &["-c", &parsed.exec]);
                    return;
                }
            }
        }
        let _ = spawn_detached("sh", &["-c", trimmed]);
    }

    // ---- FreeDesktop `.desktop` App Scanner ----

    pub fn scan_desktop_apps() -> Vec<StartAppEntry> {
        let home = home_dir();
        let search_dirs = [
            PathBuf::from("/usr/share/applications"),
            PathBuf::from("/usr/local/share/applications"),
            home.join(".local/share/applications"),
            PathBuf::from("/var/lib/flatpak/exports/share/applications"),
            home.join(".local/share/flatpak/exports/share/applications"),
        ];
        let mut seen: HashSet<String> = HashSet::new();
        let mut out = Vec::new();
        for dir in search_dirs {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for item in rd.flatten() {
                let path = item.path();
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                let Ok(contents) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let Some(parsed) = parse_desktop_entry(&contents) else {
                    continue;
                };
                let lower = parsed.name.to_ascii_lowercase();
                if seen.insert(lower.clone()) {
                    out.push(StartAppEntry {
                        name: parsed.name,
                        name_lower: lower,
                        target_path: path,
                    });
                }
            }
        }
        out.sort_by(|a, b| a.name_lower.cmp(&b.name_lower));
        out
    }

    pub fn default_index_roots() -> Vec<PathBuf> {
        let home = home_dir();
        let mut roots = Vec::new();
        for sub in ["Desktop", "Downloads", "Documents", "Pictures", "Music", "Videos", "Projects"] {
            let p = home.join(sub);
            if p.is_dir() {
                roots.push(p);
            }
        }
        if roots.is_empty() && home.is_dir() {
            roots.push(home);
        }
        roots
    }

    pub fn watch_roots_notify(
        roots: Vec<PathBuf>,
        entries: std::sync::Arc<std::sync::RwLock<Vec<crate::file_index::IndexedFile>>>,
        stop_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) {
        use crate::file_index::{is_excluded_dir_name, IndexedFile, MAX_INDEXED_ENTRIES};
        use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
        use std::sync::atomic::Ordering;
        use std::sync::mpsc::channel;
        use std::time::Duration;

        let (tx, rx) = channel();
        let Ok(mut watcher): Result<RecommendedWatcher, _> =
            RecommendedWatcher::new(tx, notify::Config::default())
        else {
            return;
        };
        for r in &roots {
            let _ = watcher.watch(r, RecursiveMode::Recursive);
        }
        while !stop_flag.load(Ordering::Relaxed) {
            let Ok(res) = rx.recv_timeout(Duration::from_millis(500)) else {
                continue;
            };
            let Ok(ev) = res else {
                continue;
            };
            let Ok(mut g) = entries.write() else {
                continue;
            };
            for path in ev.paths {
                let excluded = path
                    .components()
                    .any(|c| is_excluded_dir_name(&c.as_os_str().to_string_lossy()));
                if excluded {
                    continue;
                }
                match ev.kind {
                    EventKind::Remove(_) => {
                        g.retain(|e| !e.path.starts_with(&path));
                    }
                    EventKind::Create(_) | EventKind::Modify(_) => {
                        if g.len() < MAX_INDEXED_ENTRIES && !g.iter().any(|e| e.path == path) {
                            if let Ok(meta) = std::fs::metadata(&path) {
                                let name = path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_default();
                                let is_dir = meta.is_dir();
                                if !name.is_empty() {
                                    g.push(IndexedFile {
                                        name_lower: name.to_ascii_lowercase(),
                                        name,
                                        is_dir,
                                        size: if is_dir { 0 } else { meta.len() },
                                        path,
                                    });
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
#[allow(unused_imports)]
pub use imp::*;
