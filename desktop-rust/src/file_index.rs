use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, RwLock,
};

pub const MAX_INDEXED_ENTRIES: usize = 50_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexedFile {
    pub path: PathBuf,
    pub name: String,
    pub name_lower: String,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartAppEntry {
    pub name: String,
    pub name_lower: String,
    pub target_path: PathBuf,
}

pub fn is_excluded_dir_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        ".git"
            | "node_modules"
            | "target"
            | "$recycle.bin"
            | "system volume information"
            | ".gradle"
            | ".pub-cache"
            | ".cargo"
            | ".rustup"
            | ".android-sdk"
    )
}

pub fn default_index_roots() -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        return crate::linux_sys::default_index_roots();
    }
    #[cfg(not(target_os = "linux"))]
    {
        let mut roots: Vec<PathBuf> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut push_unique = |p: PathBuf| {
            if p.is_dir() {
                let k = p.to_string_lossy().to_ascii_lowercase();
                if seen.insert(k) {
                    roots.push(p);
                }
            }
        };

        if let Ok(profile) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
            let home = PathBuf::from(profile);
            for sub in ["Desktop", "Downloads", "Documents", "Pictures", "Music", "Videos"] {
                push_unique(home.join(sub));
            }
        }

        // Prefer the Drive D: workspace root relative to the running exe if present.
        if let Ok(exe) = std::env::current_exe() {
            for anc in exe.ancestors() {
                let s = anc.to_string_lossy();
                if s.len() > 3 && anc.join("projects").is_dir() && anc.join("tools").is_dir() {
                    push_unique(anc.to_path_buf());
                    break;
                }
            }
        }
        roots
    }
}

pub fn index_roots_once(roots: &[PathBuf], cap: usize) -> Vec<IndexedFile> {
    // shortcut: in-memory capped at 50k entries without SQLite persistence, upgrade if indexing full multi-TB drives
    let mut out = Vec::with_capacity(cap.min(4096));
    let mut stack: Vec<(PathBuf, usize)> = roots
        .iter()
        .filter(|p| p.is_dir())
        .map(|p| (p.clone(), 0))
        .collect();

    while let Some((dir, depth)) = stack.pop() {
        if out.len() >= cap {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for item in rd.flatten() {
            if out.len() >= cap {
                break;
            }
            let name = item.file_name().to_string_lossy().to_string();
            let name_lower = name.to_ascii_lowercase();
            let Ok(meta) = item.metadata() else {
                continue;
            };
            let is_dir = meta.is_dir();
            if is_dir && is_excluded_dir_name(&name_lower) {
                continue;
            }
            let path = item.path();
            out.push(IndexedFile {
                path: path.clone(),
                name,
                name_lower,
                is_dir,
                size: if is_dir { 0 } else { meta.len() },
            });
            if is_dir && depth < 10 {
                stack.push((path, depth + 1));
            }
        }
    }
    out
}

#[derive(Clone, Default)]
pub struct FileIndex {
    entries: Arc<RwLock<Vec<IndexedFile>>>,
    roots: Arc<RwLock<Vec<PathBuf>>>,
    ready: Arc<AtomicBool>,
}

impl FileIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn covers_path(&self, dir: &Path) -> bool {
        if !self.ready.load(Ordering::Relaxed) {
            return false;
        }
        let Ok(roots) = self.roots.read() else {
            return false;
        };
        roots.iter().any(|r| dir.starts_with(r))
    }

    #[cfg(test)]
    pub fn load_for_test(&self, roots: Vec<PathBuf>) {
        let items = index_roots_once(&roots, MAX_INDEXED_ENTRIES);
        if let Ok(mut g) = self.roots.write() {
            *g = roots;
        }
        if let Ok(mut g) = self.entries.write() {
            *g = items;
        }
        self.ready.store(true, Ordering::Release);
    }

    pub fn search_files(
        &self,
        query: &str,
        scope_dir: Option<&Path>,
        limit: usize,
    ) -> Vec<IndexedFile> {
        let tokens: Vec<String> = query
            .split_whitespace()
            .map(|s| s.to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        if tokens.is_empty() || limit == 0 {
            return Vec::new();
        }
        let Ok(guard) = self.entries.read() else {
            return Vec::new();
        };
        let full_q = tokens.join(" ");
        let mut scored: Vec<(u8, usize, &IndexedFile)> = Vec::new();
        for item in guard.iter() {
            if let Some(scope) = scope_dir {
                if !item.path.starts_with(scope) {
                    continue;
                }
            }
            if !tokens.iter().all(|t| item.name_lower.contains(t)) {
                continue;
            }
            let rank = if item.name_lower == full_q {
                0
            } else if item.name_lower.starts_with(&tokens[0]) {
                1
            } else if item.is_dir {
                2
            } else {
                3
            };
            scored.push((rank, item.name_lower.len(), item));
        }
        scored.sort_by_key(|(r, len, _)| (*r, *len));
        scored
            .into_iter()
            .take(limit)
            .map(|(_, _, it)| it.clone())
            .collect()
    }

    pub fn start(&self, custom_roots: Vec<String>, stop_flag: Arc<AtomicBool>) {
        let roots: Vec<PathBuf> = if custom_roots.is_empty() {
            default_index_roots()
        } else {
            custom_roots
                .into_iter()
                .map(PathBuf::from)
                .filter(|p| p.is_dir())
                .collect()
        };
        if let Ok(mut g) = self.roots.write() {
            *g = roots.clone();
        }
        let entries_arc = self.entries.clone();
        let ready_arc = self.ready.clone();
        let _ = std::thread::Builder::new()
            .name("awaken-file-index".into())
            .spawn(move || {
                let initial = index_roots_once(&roots, MAX_INDEXED_ENTRIES);
                if let Ok(mut g) = entries_arc.write() {
                    *g = initial;
                }
                ready_arc.store(true, Ordering::Release);
                #[cfg(windows)]
                watch_roots_loop(roots, entries_arc, stop_flag);
                #[cfg(target_os = "linux")]
                crate::linux_sys::watch_roots_notify(roots, entries_arc, stop_flag);
                #[cfg(not(any(windows, target_os = "linux")))]
                let _ = stop_flag;
            });
    }
}

#[cfg(windows)]
fn watch_roots_loop(
    roots: Vec<PathBuf>,
    entries: Arc<RwLock<Vec<IndexedFile>>>,
    stop_flag: Arc<AtomicBool>,
) {
    use crate::win_sys::wide;
    use std::ffi::c_void;
    use std::ptr;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ACTION_ADDED, FILE_ACTION_REMOVED, FILE_ACTION_RENAMED_NEW_NAME,
        FILE_ACTION_RENAMED_OLD_NAME, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED,
        FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
        FILE_NOTIFY_INFORMATION, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING, ReadDirectoryChangesW,
    };
    use windows_sys::Win32::System::IO::{CancelIo, GetOverlappedResult, OVERLAPPED};
    use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject};

    let mut handles = Vec::new();
    for root in roots {
        let _ = std::thread::Builder::new()
            .name("awaken-rdc".into())
            .spawn({
                let entries = entries.clone();
                let stop_flag = stop_flag.clone();
                move || unsafe {
                    let wp = wide(&root.to_string_lossy());
                    let hdir = CreateFileW(
                        wp.as_ptr(),
                        FILE_LIST_DIRECTORY,
                        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                        ptr::null(),
                        OPEN_EXISTING,
                        FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                        ptr::null_mut(),
                    );
                    if hdir == INVALID_HANDLE_VALUE || hdir.is_null() {
                        return;
                    }
                    let ev = CreateEventW(ptr::null(), 1, 0, ptr::null());
                    if ev.is_null() {
                        CloseHandle(hdir);
                        return;
                    }
                    let mut buf = vec![0u8; 16 * 1024];
                    let filter = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME;
                    while !stop_flag.load(Ordering::Relaxed) {
                        ResetEvent(ev);
                        let mut ov: OVERLAPPED = std::mem::zeroed();
                        ov.hEvent = ev;
                        let mut returned = 0u32;
                        let ok = ReadDirectoryChangesW(
                            hdir,
                            buf.as_mut_ptr().cast::<c_void>(),
                            buf.len() as u32,
                            1,
                            filter,
                            &mut returned,
                            &mut ov,
                            None,
                        );
                        if ok == 0 {
                            break;
                        }
                        let mut got = false;
                        while !stop_flag.load(Ordering::Relaxed) {
                            let w = WaitForSingleObject(ev, 400);
                            if w == WAIT_OBJECT_0 {
                                got = true;
                                break;
                            }
                        }
                        if !got {
                            CancelIo(hdir);
                            break;
                        }
                        if GetOverlappedResult(hdir, &ov, &mut returned, 0) == 0 || returned == 0 {
                            continue;
                        }
                        let mut offset = 0usize;
                        let slice_len = (returned as usize).min(buf.len());
                        while offset + std::mem::size_of::<FILE_NOTIFY_INFORMATION>() <= slice_len {
                            let info = &*(buf.as_ptr().add(offset) as *const FILE_NOTIFY_INFORMATION);
                            let name_chars = (info.FileNameLength as usize) / 2;
                            let name_ptr = info.FileName.as_ptr();
                            if offset + 12 + info.FileNameLength as usize > slice_len {
                                break;
                            }
                            let rel = String::from_utf16_lossy(std::slice::from_raw_parts(
                                name_ptr, name_chars,
                            ));
                            let full = root.join(&rel);
                            let has_excluded = full.components().any(|c| {
                                is_excluded_dir_name(&c.as_os_str().to_string_lossy())
                            });
                            if !has_excluded {
                                if let Ok(mut g) = entries.write() {
                                    match info.Action {
                                        FILE_ACTION_REMOVED | FILE_ACTION_RENAMED_OLD_NAME => {
                                            g.retain(|e| e.path != full);
                                        }
                                        FILE_ACTION_ADDED | FILE_ACTION_RENAMED_NEW_NAME => {
                                            if g.len() < MAX_INDEXED_ENTRIES
                                                && !g.iter().any(|e| e.path == full)
                                            {
                                                if let Ok(meta) = std::fs::metadata(&full) {
                                                    let name = full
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
                                                            path: full,
                                                        });
                                                    }
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            if info.NextEntryOffset == 0 {
                                break;
                            }
                            offset += info.NextEntryOffset as usize;
                        }
                    }
                    CloseHandle(ev);
                    CloseHandle(hdir);
                }
            })
            .map(|h| handles.push(h));
    }
    for h in handles {
        let _ = h.join();
    }
}

pub fn scan_start_menu_apps() -> Vec<StartAppEntry> {
    #[cfg(target_os = "linux")]
    {
        return crate::linux_sys::scan_desktop_apps();
    }
    #[cfg(not(target_os = "linux"))]
    {
        let mut dirs = Vec::new();
        for var in ["ProgramData", "APPDATA"] {
            if let Ok(base) = std::env::var(var) {
                let p = PathBuf::from(base)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Start Menu")
                    .join("Programs");
                if p.is_dir() {
                    dirs.push((p, 0usize));
                }
            }
        }
        let mut seen: HashSet<String> = HashSet::new();
        let mut out = Vec::new();
        while let Some((dir, depth)) = dirs.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for item in rd.flatten() {
                let path = item.path();
                if path.is_dir() {
                    if depth < 4 {
                        dirs.push((path, depth + 1));
                    }
                    continue;
                }
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                if ext != "lnk" && ext != "url" {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let name = stem.trim().to_string();
                let lower = name.to_ascii_lowercase();
                if name.is_empty() || lower.contains("uninstall") || lower.starts_with("readme") {
                    continue;
                }
                if seen.insert(lower.clone()) {
                    out.push(StartAppEntry {
                        name,
                        name_lower: lower,
                        target_path: path,
                    });
                }
            }
        }
        out.sort_by(|a, b| a.name_lower.cmp(&b.name_lower));
        out
    }
}
