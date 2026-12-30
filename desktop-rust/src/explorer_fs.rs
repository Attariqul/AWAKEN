use chrono::{DateTime, Datelike, Local, Timelike};
use std::cmp::Ordering;
use std::path::{Component, Path, PathBuf};
use std::sync::{
    atomic::{AtomicU64, Ordering as AtomicOrdering},
    Arc,
};
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriveInfo {
    pub root: String,
    pub label: String,
    pub kind_label: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

impl DriveInfo {
    pub fn used_ratio(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            let used = self.total_bytes.saturating_sub(self.free_bytes);
            (used as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickAccessItem {
    pub label: String,
    pub path: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Folder,
    Code,
    Image,
    Audio,
    Archive,
    Document,
    Other,
}

impl FileKind {
    pub fn label(self) -> &'static str {
        match self {
            FileKind::Folder => "Folder",
            FileKind::Code => "Kode",
            FileKind::Image => "Gambar",
            FileKind::Audio => "Audio",
            FileKind::Archive => "Arsip",
            FileKind::Document => "Dokumen",
            FileKind::Other => "Berkas",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FsEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_hidden: bool,
    pub size: u64,
    pub modified_epoch: i64,
    pub modified_label: String,
    pub kind: FileKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Modified,
    Kind,
    Size,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortOrder {
    Asc,
    Desc,
}

impl SortOrder {
    pub fn toggle(self) -> Self {
        match self {
            SortOrder::Asc => SortOrder::Desc,
            SortOrder::Desc => SortOrder::Asc,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BreadcrumbSegment {
    pub label: String,
    pub path: PathBuf,
}

pub fn classify_file_kind(path: &Path, is_dir: bool) -> FileKind {
    if is_dir {
        return FileKind::Folder;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "rs" | "dart" | "ts" | "tsx" | "js" | "jsx" | "py" | "kt" | "java" | "c" | "cpp"
        | "h" | "hpp" | "cs" | "go" | "json" | "toml" | "yaml" | "yml" | "xml" | "html"
        | "css" | "scss" | "sql" | "sh" | "ps1" | "bat" | "cmd" => FileKind::Code,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "svg" => FileKind::Image,
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus" => FileKind::Audio,
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "apk" => FileKind::Archive,
        "md" | "txt" | "pdf" | "doc" | "docx" | "xls" | "xlsx" | "csv" | "ppt" | "pptx"
        | "rtf" => FileKind::Document,
        _ => FileKind::Other,
    }
}

/// Case-insensitive natural sort: `"file2.txt"` < `"file10.txt"`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ia = a.chars().peekable();
    let mut ib = b.chars().peekable();
    loop {
        match (ia.peek().copied(), ib.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ca), Some(cb)) if ca.is_ascii_digit() && cb.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = ia.peek().copied() {
                    if c.is_ascii_digit() {
                        na.push(c);
                        ia.next();
                    } else {
                        break;
                    }
                }
                let mut nb = String::new();
                while let Some(c) = ib.peek().copied() {
                    if c.is_ascii_digit() {
                        nb.push(c);
                        ib.next();
                    } else {
                        break;
                    }
                }
                let ta = na.trim_start_matches('0');
                let tb = nb.trim_start_matches('0');
                let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb)).then_with(|| na.len().cmp(&nb.len()));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(ca), Some(cb)) => {
                ia.next();
                ib.next();
                let la = ca.to_ascii_lowercase();
                let lb = cb.to_ascii_lowercase();
                if la != lb {
                    return la.cmp(&lb);
                }
            }
        }
    }
}

pub fn sort_entries(entries: &mut [FsEntry], col: SortColumn, order: SortOrder) {
    entries.sort_by(|a, b| {
        // Folders always stay above files.
        match (a.is_dir, b.is_dir) {
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }
        let ord = match col {
            SortColumn::Name => natural_cmp(&a.name, &b.name),
            SortColumn::Modified => a
                .modified_epoch
                .cmp(&b.modified_epoch)
                .then_with(|| natural_cmp(&a.name, &b.name)),
            SortColumn::Kind => natural_cmp(a.kind.label(), b.kind.label())
                .then_with(|| natural_cmp(&a.name, &b.name)),
            SortColumn::Size => a
                .size
                .cmp(&b.size)
                .then_with(|| natural_cmp(&a.name, &b.name)),
        };
        match order {
            SortOrder::Asc => ord,
            SortOrder::Desc => ord.reverse(),
        }
    });
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualZipPath {
    pub archive: PathBuf,
    pub inner_dir: String,
}

pub fn make_virtual_zip_path(archive: &Path, inner_dir: &str) -> PathBuf {
    let clean = inner_dir.trim_matches('/').trim_matches('\\').replace('\\', "/");
    PathBuf::from(format!("{}::{}", archive.to_string_lossy(), clean))
}

pub fn parse_virtual_zip_path(path: &Path) -> Option<VirtualZipPath> {
    let raw = path.to_string_lossy();
    let (left, right) = raw.split_once("::")?;
    let archive = PathBuf::from(left);
    let is_zip = archive
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if !is_zip {
        return None;
    }
    let inner_dir = right.trim_matches('/').trim_matches('\\').replace('\\', "/");
    Some(VirtualZipPath { archive, inner_dir })
}

pub fn is_zip_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

pub fn read_zip_directory(archive: &Path, inner_dir: &str) -> Result<Vec<FsEntry>, String> {
    use std::collections::HashSet;
    let file = std::fs::File::open(archive).map_err(|e| format!("Gagal membuka ZIP: {e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("ZIP tidak valid: {e}"))?;
    let prefix = {
        let p = inner_dir.trim_matches('/').trim_matches('\\').replace('\\', "/");
        if p.is_empty() { String::new() } else { format!("{p}/") }
    };
    let mut seen_dirs: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let Ok(entry) = zip.by_index(i) else { continue; };
        let Some(safe_rel) = entry.enclosed_name() else { continue; };
        let norm = safe_rel.to_string_lossy().replace('\\', "/");
        let Some(rest) = norm.strip_prefix(&prefix) else { continue; };
        if rest.is_empty() {
            continue;
        }
        if let Some((dir_name, _)) = rest.split_once('/') {
            if !dir_name.is_empty() && seen_dirs.insert(dir_name.to_ascii_lowercase()) {
                let child_inner = if prefix.is_empty() {
                    dir_name.to_string()
                } else {
                    format!("{prefix}{dir_name}")
                };
                out.push(FsEntry {
                    name: dir_name.to_string(),
                    path: make_virtual_zip_path(archive, &child_inner),
                    is_dir: true,
                    is_hidden: false,
                    size: 0,
                    modified_epoch: 0,
                    modified_label: "ZIP".into(),
                    kind: FileKind::Folder,
                });
            }
        } else if !entry.is_dir() {
            let child_inner = if prefix.is_empty() {
                rest.to_string()
            } else {
                format!("{prefix}{rest}")
            };
            let kind = classify_file_kind(Path::new(rest), false);
            out.push(FsEntry {
                name: rest.to_string(),
                path: make_virtual_zip_path(archive, &child_inner),
                is_dir: false,
                is_hidden: false,
                size: entry.size(),
                modified_epoch: 0,
                modified_label: "ZIP".into(),
                kind,
            });
        }
    }
    Ok(out)
}

pub fn extract_zip_entries(
    archive: &Path,
    dest_dir: &Path,
    max_total_bytes: u64,
) -> Result<usize, String> {
    let file = std::fs::File::open(archive).map_err(|e| format!("Gagal membuka ZIP: {e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("ZIP tidak valid: {e}"))?;
    std::fs::create_dir_all(dest_dir).map_err(|e| format!("Gagal membuat folder tujuan: {e}"))?;
    let mut extracted = 0usize;
    let mut total_bytes = 0u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| format!("ZIP error: {e}"))?;
        // Strict Zip-Slip protection: reject any entry with `..` or absolute paths.
        let Some(safe_rel) = entry.enclosed_name() else {
            return Err("Arsip mengandung path berbahaya (Zip-Slip ditolak).".into());
        };
        let out_path = dest_dir.join(safe_rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
            continue;
        }
        let remaining = max_total_bytes.saturating_sub(total_bytes);
        if total_bytes.saturating_add(entry.size()) > max_total_bytes {
            return Err("Ukuran ekstraksi melebihi batas keamanan.".into());
        }
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out_file = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
        let mut limited = std::io::Read::take(&mut entry, remaining.saturating_add(1));
        let copied = std::io::copy(&mut limited, &mut out_file).map_err(|e| e.to_string())?;
        if copied > remaining {
            drop(out_file);
            let _ = std::fs::remove_file(&out_path);
            return Err(format!(
                "Ukuran hasil ekstrak melebihi batas {} byte",
                max_total_bytes
            ));
        }
        total_bytes = total_bytes.saturating_add(copied);
        extracted += 1;
    }
    Ok(extracted)
}

pub fn split_breadcrumbs(path: &Path) -> Vec<BreadcrumbSegment> {
    if let Some(vz) = parse_virtual_zip_path(path) {
        let mut out = split_breadcrumbs(&vz.archive);
        if !vz.inner_dir.is_empty() {
            let mut acc = String::new();
            for part in vz.inner_dir.split('/').filter(|s| !s.is_empty()) {
                if !acc.is_empty() {
                    acc.push('/');
                }
                acc.push_str(part);
                out.push(BreadcrumbSegment {
                    label: part.to_string(),
                    path: make_virtual_zip_path(&vz.archive, &acc),
                });
            }
        }
        return out;
    }
    let mut out = Vec::new();
    let mut acc = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(pref) => {
                acc.push(pref.as_os_str());
            }
            Component::RootDir => {
                acc.push(comp.as_os_str());
                let label = acc
                    .to_string_lossy()
                    .trim_end_matches(['\\', '/'])
                    .to_string();
                let label = if label.is_empty() { "\\".to_string() } else { label };
                out.push(BreadcrumbSegment {
                    label,
                    path: acc.clone(),
                });
            }
            Component::Normal(part) => {
                acc.push(part);
                out.push(BreadcrumbSegment {
                    label: part.to_string_lossy().to_string(),
                    path: acc.clone(),
                });
            }
            _ => {}
        }
    }
    if out.is_empty() {
        let label = path.to_string_lossy().to_string();
        if !label.is_empty() {
            out.push(BreadcrumbSegment {
                label,
                path: path.to_path_buf(),
            });
        }
    }
    out
}

pub fn validate_windows_filename(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Nama tidak boleh kosong.".into());
    }
    if trimmed == "." || trimmed == ".." {
        return Err("Nama tidak valid.".into());
    }
    if trimmed.ends_with('.') || trimmed.ends_with(' ') {
        return Err("Nama tidak boleh diakhiri titik atau spasi.".into());
    }
    if trimmed
        .chars()
        .any(|c| matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (c as u32) < 32)
    {
        return Err("Nama mengandung karakter terlarang Windows.".into());
    }
    let stem = trimmed
        .split('.')
        .next()
        .unwrap_or(trimmed)
        .to_ascii_uppercase();
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
        "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&stem.as_str()) {
        return Err(format!("'{trimmed}' adalah nama cadangan sistem Windows."));
    }
    Ok(trimmed.to_string())
}

pub fn filter_entries_instant(entries: &[FsEntry], query: &str) -> Vec<FsEntry> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return entries.to_vec();
    }
    entries
        .iter()
        .filter(|e| e.name.to_ascii_lowercase().contains(&q))
        .cloned()
        .collect()
}

fn format_modified(time: Option<SystemTime>) -> (i64, String) {
    let Some(st) = time else {
        return (0, "—".to_string());
    };
    let dt: DateTime<Local> = st.into();
    let label = format!(
        "{:02}/{:02}/{:04} {:02}:{:02}",
        dt.day(),
        dt.month(),
        dt.year(),
        dt.hour(),
        dt.minute()
    );
    (dt.timestamp(), label)
}

#[cfg(windows)]
fn is_hidden_entry(name: &str, meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    (meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN) != 0 || name.starts_with('.')
}

#[cfg(not(windows))]
fn is_hidden_entry(name: &str, _meta: &std::fs::Metadata) -> bool {
    name.starts_with('.')
}

pub fn list_quick_access() -> Vec<QuickAccessItem> {
    let mut out = Vec::new();
    let profile = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok()
        .map(PathBuf::from);
    if let Some(home) = profile {
        for (label, sub) in [
            ("Desktop", Some("Desktop")),
            ("Unduhan", Some("Downloads")),
            ("Dokumen", Some("Documents")),
            ("Gambar", Some("Pictures")),
            ("Musik", Some("Music")),
            ("Video", Some("Videos")),
            ("Beranda", None),
        ] {
            let p = match sub {
                Some(s) => home.join(s),
                None => home.clone(),
            };
            if p.is_dir() {
                out.push(QuickAccessItem {
                    label: label.to_string(),
                    path: p,
                });
            }
        }
    }
    out
}

pub fn read_directory(dir: &Path, show_hidden: bool) -> Result<Vec<FsEntry>, String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("Gagal membuka folder: {e}"))?;
    let mut out = Vec::new();
    for item in rd.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        let path = item.path();
        let Ok(meta) = item.metadata() else {
            continue;
        };
        let is_hidden = is_hidden_entry(&name, &meta);
        if is_hidden && !show_hidden {
            continue;
        }
        let is_dir = meta.is_dir();
        let size = if is_dir { 0 } else { meta.len() };
        let (modified_epoch, modified_label) = format_modified(meta.modified().ok());
        let kind = classify_file_kind(&path, is_dir);
        out.push(FsEntry {
            name,
            path,
            is_dir,
            is_hidden,
            size,
            modified_epoch,
            modified_label,
            kind,
        });
    }
    Ok(out)
}

pub fn search_recursive_cancellable(
    root: &Path,
    query: &str,
    show_hidden: bool,
    gen_token: &Arc<AtomicU64>,
    expected_gen: u64,
    max_depth: usize,
    max_results: usize,
) -> Vec<FsEntry> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let include_heavy = q == ".git" || q == "node_modules" || q == "target";
    let mut results = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        if gen_token.load(AtomicOrdering::Relaxed) != expected_gen || results.len() >= max_results {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for item in rd.flatten() {
            if gen_token.load(AtomicOrdering::Relaxed) != expected_gen || results.len() >= max_results {
                break;
            }
            let name = item.file_name().to_string_lossy().to_string();
            let lower = name.to_ascii_lowercase();
            let Ok(meta) = item.metadata() else {
                continue;
            };
            let is_hidden = is_hidden_entry(&name, &meta);
            if is_hidden && !show_hidden && lower != q {
                continue;
            }
            let is_dir = meta.is_dir();
            let path = item.path();
            if lower.contains(&q) {
                let (modified_epoch, modified_label) = format_modified(meta.modified().ok());
                let kind = classify_file_kind(&path, is_dir);
                results.push(FsEntry {
                    name: name.clone(),
                    path: path.clone(),
                    is_dir,
                    is_hidden,
                    size: if is_dir { 0 } else { meta.len() },
                    modified_epoch,
                    modified_label,
                    kind,
                });
            }
            if is_dir && depth < max_depth {
                if !include_heavy && matches!(lower.as_str(), ".git" | "node_modules" | "target") {
                    continue;
                }
                stack.push((path, depth + 1));
            }
        }
    }
    results
}

pub fn create_new_file(parent: &Path, name: &str) -> Result<PathBuf, String> {
    let valid = validate_filename(name)?;
    let target = parent.join(valid);
    if target.exists() {
        return Err("Folder atau berkas dengan nama tersebut sudah ada.".into());
    }
    std::fs::File::create(&target).map_err(|e| format!("Gagal membuat berkas: {e}"))?;
    Ok(target)
}

pub fn validate_filename(name: &str) -> Result<String, String> {
    #[cfg(windows)]
    {
        validate_windows_filename(name)
    }
    #[cfg(not(windows))]
    {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Nama tidak boleh kosong.".into());
        }
        if trimmed == "." || trimmed == ".." {
            return Err("Nama tidak valid.".into());
        }
        if trimmed.contains('/') || trimmed.contains('\0') {
            return Err("Nama tidak boleh mengandung '/' atau karakter kontrol.".into());
        }
        Ok(trimmed.to_string())
    }
}

pub fn create_new_folder(parent: &Path, name: &str) -> Result<PathBuf, String> {
    let valid = validate_filename(name)?;
    let target = parent.join(valid);
    if target.exists() {
        return Err("Folder atau berkas dengan nama tersebut sudah ada.".into());
    }
    std::fs::create_dir(&target).map_err(|e| format!("Gagal membuat folder: {e}"))?;
    Ok(target)
}

pub fn rename_entry(path: &Path, new_name: &str) -> Result<PathBuf, String> {
    let valid = validate_filename(new_name)?;
    let Some(parent) = path.parent() else {
        return Err("Tidak dapat mengubah nama root.".into());
    };
    let target = parent.join(valid);
    if target == path {
        return Ok(target);
    }
    if target.exists() {
        return Err("Nama tujuan sudah dipakai.".into());
    }
    std::fs::rename(path, &target).map_err(|e| format!("Gagal mengubah nama: {e}"))?;
    Ok(target)
}

pub fn default_start_dir() -> PathBuf {
    let candidates = [
        std::env::var("USERPROFILE").ok().map(PathBuf::from),
        std::env::var("HOME").ok().map(PathBuf::from),
        std::env::current_dir().ok(),
    ];
    for c in candidates.into_iter().flatten() {
        if c.is_dir() {
            return c;
        }
    }
    #[cfg(windows)]
    {
        PathBuf::from("C:\\")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("/")
    }
}

#[cfg(windows)]
mod imp {
    use super::DriveInfo;
    use crate::win_sys::wide;
    use std::ffi::c_void;
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::ptr;
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDriveStringsW, GetVolumeInformationW,
    };
    use windows_sys::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
        SHFILEOPSTRUCTW, SHFileOperationW, ShellExecuteW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    pub fn list_drives() -> Vec<DriveInfo> {
        let mut buf = [0u16; 512];
        let len = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) };
        if len == 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        let slice = &buf[..(len as usize).min(buf.len())];
        for chunk in slice.split(|&c| c == 0) {
            if chunk.is_empty() {
                continue;
            }
            let root = String::from_utf16_lossy(chunk);
            let wroot = wide(&root);
            let dtype = unsafe { GetDriveTypeW(wroot.as_ptr()) };
            let kind_label = match dtype {
                2 => "USB",
                3 => "Lokal",
                4 => "Jaringan",
                5 => "CD/DVD",
                _ => "Drive",
            };
            let mut vol_name = [0u16; 260];
            let ok_vol = unsafe {
                GetVolumeInformationW(
                    wroot.as_ptr(),
                    vol_name.as_mut_ptr(),
                    vol_name.len() as u32,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    0,
                )
            } != 0;
            let raw_label = if ok_vol {
                let end = vol_name.iter().position(|&c| c == 0).unwrap_or(0);
                String::from_utf16_lossy(&vol_name[..end]).trim().to_string()
            } else {
                String::new()
            };
            let label = if raw_label.is_empty() {
                format!("{kind_label} ({})", root.trim_end_matches('\\'))
            } else {
                format!("{raw_label} ({})", root.trim_end_matches('\\'))
            };
            let mut free_avail = 0u64;
            let mut total = 0u64;
            let mut total_free = 0u64;
            let _ = unsafe {
                GetDiskFreeSpaceExW(
                    wroot.as_ptr(),
                    &mut free_avail,
                    &mut total,
                    &mut total_free,
                )
            };
            out.push(DriveInfo {
                root,
                label,
                kind_label: kind_label.to_string(),
                total_bytes: total,
                free_bytes: total_free,
            });
        }
        out
    }

    pub fn open_with_default_app(path: &Path) -> bool {
        let wp = wide(&path.to_string_lossy());
        let op = wide("open");
        let res = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                op.as_ptr(),
                wp.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        (res as isize) > 32
    }

    pub fn open_in_terminal(dir: &Path) {
        let d = dir.to_string_lossy().to_string();
        if std::process::Command::new("wt.exe")
            .args(["-d", &d])
            .creation_flags(0x0800_0000)
            .spawn()
            .is_ok()
        {
            return;
        }
        let _ = std::process::Command::new("powershell.exe")
            .args(["-NoExit", "-Command", &format!("Set-Location -LiteralPath '{}'", d.replace('\'', "''"))])
            .spawn();
    }

    pub fn move_to_recycle_bin(paths: &[std::path::PathBuf]) -> Result<(), String> {
        if paths.is_empty() {
            return Ok(());
        }
        // SHFileOperationW pFrom MUST be double-NUL terminated UTF-16.
        let mut from_w: Vec<u16> = Vec::new();
        for p in paths {
            from_w.extend(p.to_string_lossy().encode_utf16());
            from_w.push(0);
        }
        from_w.push(0);
        let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
        op.hwnd = ptr::null_mut::<c_void>() as _;
        op.wFunc = FO_DELETE;
        op.pFrom = from_w.as_ptr();
        op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16;
        let code = unsafe { SHFileOperationW(&mut op) };
        if code != 0 {
            Err(format!("Gagal memindahkan ke Recycle Bin (kode {code})."))
        } else {
            Ok(())
        }
    }
}

#[cfg(windows)]
pub use imp::{list_drives, move_to_recycle_bin, open_in_terminal, open_with_default_app};

#[cfg(target_os = "linux")]
pub fn list_drives() -> Vec<DriveInfo> {
    crate::linux_sys::list_drives()
}
#[cfg(target_os = "linux")]
pub fn open_with_default_app(path: &Path) -> bool {
    crate::linux_sys::shell_open(&path.to_string_lossy())
}
#[cfg(target_os = "linux")]
pub fn open_in_terminal(dir: &Path) {
    crate::linux_sys::open_in_terminal(dir);
}
#[cfg(target_os = "linux")]
pub fn move_to_recycle_bin(paths: &[PathBuf]) -> Result<(), String> {
    crate::linux_sys::move_to_trash(paths)
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn list_drives() -> Vec<DriveInfo> {
    Vec::new()
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn open_with_default_app(_path: &Path) -> bool {
    false
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn open_in_terminal(_dir: &Path) {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn move_to_recycle_bin(paths: &[PathBuf]) -> Result<(), String> {
    for p in paths {
        if p.is_dir() {
            std::fs::remove_dir_all(p).map_err(|e| e.to_string())?;
        } else {
            std::fs::remove_file(p).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
