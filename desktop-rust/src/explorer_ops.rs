//! Dolphin-grade file operations, clipboard, undo stack, archives, FreeDesktop Trash,
//! properties/chmod, Open With, block devices (lsblk/udisksctl), and thumbnails.

use crate::explorer_fs::{self, classify_file_kind, FsEntry};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tiny_skia::Pixmap;

pub const TRASH_VIRTUAL_PATH: &str = "trash:///";

pub fn is_trash_path(path: &Path) -> bool {
    let s = path.to_string_lossy();
    s == TRASH_VIRTUAL_PATH || s.starts_with("trash:///")
}

// =========================================================================
// 1. CLI / URI Argument Resolver (`file://` URIs, `~`, `--select` file)
// =========================================================================

pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Resolves a CLI path or `file://` URI into `(folder_to_open, optional_file_to_select)`.
pub fn resolve_explorer_arg(raw: &str) -> (PathBuf, Option<PathBuf>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (explorer_fs::default_start_dir(), None);
    }
    if trimmed == TRASH_VIRTUAL_PATH || trimmed.starts_with("trash:") {
        return (PathBuf::from(TRASH_VIRTUAL_PATH), None);
    }
    let decoded = if let Some(rest) = trimmed.strip_prefix("file://localhost") {
        percent_decode(rest)
    } else if let Some(rest) = trimmed.strip_prefix("file://") {
        percent_decode(rest)
    } else if trimmed == "~" {
        std::env::var("HOME").unwrap_or_else(|_| "/".into())
    } else if let Some(sub) = trimmed.strip_prefix("~/") {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        format!("{home}/{sub}")
    } else {
        trimmed.to_string()
    };

    let p = PathBuf::from(&decoded);
    if explorer_fs::parse_virtual_zip_path(&p).is_some() || p.is_dir() {
        (p, None)
    } else if p.is_file() {
        let parent = p
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(explorer_fs::default_start_dir);
        (parent, Some(p))
    } else {
        (explorer_fs::default_start_dir(), None)
    }
}

// =========================================================================
// 2. File Clipboard, Copy / Move / Duplicate / Delete / Undo
// =========================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardMode {
    Copy,
    Cut,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileClipboard {
    pub mode: ClipboardMode,
    pub paths: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictPolicy {
    AutoRename,
    Overwrite,
    Skip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExplorerUndoOp {
    Renamed { from: PathBuf, to: PathBuf },
    Moved(Vec<(PathBuf, PathBuf)>),
    Created(PathBuf),
    Trashed(Vec<String>),
}

pub fn unique_dest_path(dest_dir: &Path, name: &str) -> PathBuf {
    let candidate = dest_dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let p = Path::new(name);
    let (stem, ext) = match (p.file_stem().and_then(|s| s.to_str()), p.extension().and_then(|e| e.to_str())) {
        (Some(st), Some(ex)) if !name.starts_with('.') => (st.to_string(), format!(".{ex}")),
        _ => (name.to_string(), String::new()),
    };
    for n in 1..=9999 {
        let cand = dest_dir.join(format!("{stem} ({n}){ext}"));
        if !cand.exists() {
            return cand;
        }
    }
    dest_dir.join(format!("{stem}_{}{ext}", uuid::Uuid::new_v4()))
}

pub fn copy_entry_recursive(src: &Path, dst: &Path) -> Result<u64, String> {
    let meta = std::fs::symlink_metadata(src)
        .map_err(|e| format!("Gagal membaca '{}': {e}", src.display()))?;
    let ftype = meta.file_type();
    if ftype.is_symlink() {
        #[cfg(unix)]
        {
            let target = std::fs::read_link(src).map_err(|e| e.to_string())?;
            if dst.exists() || dst.symlink_metadata().is_ok() {
                let _ = std::fs::remove_file(dst);
            }
            std::os::unix::fs::symlink(&target, dst).map_err(|e| e.to_string())?;
            return Ok(0);
        }
        #[cfg(not(unix))]
        {
            return Ok(0);
        }
    }
    if ftype.is_dir() {
        std::fs::create_dir_all(dst)
            .map_err(|e| format!("Gagal membuat folder '{}': {e}", dst.display()))?;
        let mut total = 0u64;
        for item in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
            let child_src = item.path();
            let child_dst = dst.join(item.file_name());
            total = total.saturating_add(copy_entry_recursive(&child_src, &child_dst)?);
        }
        Ok(total)
    } else {
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::copy(src, dst)
            .map_err(|e| format!("Gagal menyalin '{}': {e}", src.display()))
    }
}

pub fn move_entry_safe(src: &Path, dst: &Path) -> Result<(), String> {
    if src == dst {
        return Ok(());
    }
    if std::fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    // Cross-filesystem fallback: recursive copy then remove source
    let _ = copy_entry_recursive(src, dst)?;
    if src.is_dir() && !src.symlink_metadata().map(|m| m.file_type().is_symlink()).unwrap_or(false) {
        std::fs::remove_dir_all(src).map_err(|e| e.to_string())?;
    } else {
        std::fs::remove_file(src).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn find_first_conflict(sources: &[PathBuf], dest_dir: &Path) -> Option<String> {
    for src in sources {
        if let Some(name) = src.file_name().and_then(|s| s.to_str()) {
            let target = dest_dir.join(name);
            if target.exists() && target != *src {
                return Some(name.to_string());
            }
        }
    }
    None
}

pub fn paste_paths<F>(
    sources: &[PathBuf],
    dest_dir: &Path,
    mode: ClipboardMode,
    policy: ConflictPolicy,
    mut on_progress: F,
) -> Result<(usize, Option<ExplorerUndoOp>), String>
where
    F: FnMut(f32, &str),
{
    if !dest_dir.is_dir() {
        return Err("Folder tujuan tidak ditemukan.".into());
    }
    let total = sources.len().max(1) as f32;
    let mut done = 0usize;
    let mut moved_pairs = Vec::new();
    let mut created_last = None;

    for (idx, src) in sources.iter().enumerate() {
        let Some(name) = src.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if src.is_dir() && dest_dir.starts_with(src) {
            return Err(format!("Tidak dapat menempel '{}' ke dalam dirinya sendiri.", name));
        }
        on_progress(idx as f32 / total, name);
        let raw_dst = dest_dir.join(name);
        let dst = if raw_dst.exists() {
            match mode {
                ClipboardMode::Copy if raw_dst == *src => unique_dest_path(dest_dir, name),
                ClipboardMode::Cut if raw_dst == *src => continue,
                _ => match policy {
                    ConflictPolicy::AutoRename => unique_dest_path(dest_dir, name),
                    ConflictPolicy::Skip => continue,
                    ConflictPolicy::Overwrite => {
                        if raw_dst.is_dir() {
                            let _ = std::fs::remove_dir_all(&raw_dst);
                        } else {
                            let _ = std::fs::remove_file(&raw_dst);
                        }
                        raw_dst
                    }
                },
            }
        } else {
            raw_dst
        };

        match mode {
            ClipboardMode::Copy => {
                copy_entry_recursive(src, &dst)?;
                created_last = Some(dst);
            }
            ClipboardMode::Cut => {
                move_entry_safe(src, &dst)?;
                moved_pairs.push((src.clone(), dst));
            }
        }
        done += 1;
        on_progress((idx + 1) as f32 / total, name);
    }

    let undo = match mode {
        ClipboardMode::Cut if !moved_pairs.is_empty() => Some(ExplorerUndoOp::Moved(moved_pairs)),
        ClipboardMode::Copy => created_last.map(ExplorerUndoOp::Created),
        _ => None,
    };
    Ok((done, undo))
}

pub fn duplicate_paths(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut created = Vec::new();
    for src in paths {
        let Some(parent) = src.parent() else { continue };
        let Some(name) = src.file_name().and_then(|s| s.to_str()) else { continue };
        let dst = unique_dest_path(parent, name);
        copy_entry_recursive(src, &dst)?;
        created.push(dst);
    }
    Ok(created)
}

pub fn permanent_delete_paths(paths: &[PathBuf]) -> Result<usize, String> {
    let mut deleted = 0usize;
    for p in paths {
        let meta = std::fs::symlink_metadata(p).map_err(|e| e.to_string())?;
        if meta.file_type().is_dir() && !meta.file_type().is_symlink() {
            std::fs::remove_dir_all(p).map_err(|e| e.to_string())?;
        } else {
            std::fs::remove_file(p).map_err(|e| e.to_string())?;
        }
        deleted += 1;
    }
    Ok(deleted)
}

pub fn perform_undo(op: ExplorerUndoOp) -> Result<String, String> {
    match op {
        ExplorerUndoOp::Renamed { from, to } => {
            if !to.exists() {
                return Err("Target undo tidak ditemukan.".into());
            }
            std::fs::rename(&to, &from).map_err(|e| e.to_string())?;
            Ok("Pengubahan nama dibatalkan".into())
        }
        ExplorerUndoOp::Moved(pairs) => {
            let mut n = 0usize;
            for (orig_src, moved_dst) in pairs.into_iter().rev() {
                if moved_dst.exists() {
                    move_entry_safe(&moved_dst, &orig_src)?;
                    n += 1;
                }
            }
            Ok(format!("Pemindahan dibatalkan ({n} item)"))
        }
        ExplorerUndoOp::Created(path) => {
            if path.exists() {
                let _ = permanent_delete_paths(&[path])?;
            }
            Ok("Pembuatan item dibatalkan".into())
        }
        ExplorerUndoOp::Trashed(names) => {
            let n = restore_trash_items(&names)?;
            Ok(format!("{n} item dipulihkan dari Trash"))
        }
    }
}

#[cfg(target_os = "linux")]
pub fn sync_uris_to_wayland_clipboard(paths: &[PathBuf]) {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let body = paths
        .iter()
        .map(|p| format!("file://{}", p.to_string_lossy()))
        .collect::<Vec<_>>()
        .join("\r\n");
    if let Ok(mut child) = Command::new("wl-copy")
        .args(["--type", "text/uri-list"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(body.as_bytes());
        }
        let _ = child.wait();
    }
}

#[cfg(not(target_os = "linux"))]
pub fn sync_uris_to_wayland_clipboard(_paths: &[PathBuf]) {}

// =========================================================================
// 3. Archives (Compress ZIP / tar.gz & Extract ZIP / tar* / 7z)
// =========================================================================

pub fn is_supported_archive(path: &Path) -> bool {
    let lower = path.to_string_lossy().to_ascii_lowercase();
    [
        ".zip", ".tar", ".tar.gz", ".tgz", ".tar.xz", ".txz", ".tar.bz2", ".tbz2", ".tar.zst",
        ".7z",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}

pub fn compress_to_zip(paths: &[PathBuf], out_zip: &Path) -> Result<usize, String> {
    use std::io::Write;
    let file = std::fs::File::create(out_zip).map_err(|e| format!("Gagal membuat ZIP: {e}"))?;
    let mut writer = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut count = 0usize;

    fn add_recursive<W: Write + std::io::Seek>(
        writer: &mut zip::ZipWriter<W>,
        opts: zip::write::SimpleFileOptions,
        src: &Path,
        rel_prefix: &str,
        count: &mut usize,
    ) -> Result<(), String> {
        let meta = std::fs::symlink_metadata(src).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            return Ok(());
        }
        if meta.is_dir() {
            let dir_entry = format!("{}/", rel_prefix.trim_end_matches('/'));
            writer.add_directory(dir_entry, opts).map_err(|e| e.to_string())?;
            for item in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
                let child = item.path();
                let child_name = item.file_name().to_string_lossy().to_string();
                let child_rel = format!("{}/{}", rel_prefix.trim_end_matches('/'), child_name);
                add_recursive(writer, opts, &child, &child_rel, count)?;
            }
        } else {
            let entry_name = rel_prefix.replace('\\', "/");
            writer.start_file(entry_name, opts).map_err(|e| e.to_string())?;
            let mut f = std::fs::File::open(src).map_err(|e| e.to_string())?;
            std::io::copy(&mut f, writer).map_err(|e| e.to_string())?;
            *count += 1;
        }
        Ok(())
    }

    for p in paths {
        let name = p
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "item".into());
        add_recursive(&mut writer, opts, p, &name, &mut count)?;
    }
    writer.finish().map_err(|e| e.to_string())?;
    Ok(count)
}

pub fn compress_to_tar_gz(paths: &[PathBuf], out_tgz: &Path) -> Result<(), String> {
    if paths.is_empty() {
        return Err("Tidak ada item dipilih.".into());
    }
    let parent = paths[0]
        .parent()
        .ok_or_else(|| "Path tidak valid.".to_string())?;
    let mut cmd = std::process::Command::new("tar");
    cmd.arg("-czf").arg(out_tgz).arg("-C").arg(parent);
    for p in paths {
        if let Some(name) = p.file_name() {
            cmd.arg(name);
        }
    }
    let st = cmd.status().map_err(|e| format!("Gagal menjalankan tar: {e}"))?;
    if st.success() {
        Ok(())
    } else {
        Err("Kompresi tar.gz gagal.".into())
    }
}

pub fn extract_archive_any(archive: &Path, dest_dir: &Path) -> Result<String, String> {
    let lower = archive.to_string_lossy().to_ascii_lowercase();
    if lower.ends_with(".zip") {
        let n = explorer_fs::extract_zip_entries(archive, dest_dir, 512 * 1024 * 1024)?;
        return Ok(format!("{n} berkas diekstrak"));
    }
    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    if lower.ends_with(".7z") {
        let st = std::process::Command::new("7z")
            .arg("x")
            .arg("-y")
            .arg(format!("-o{}", dest_dir.display()))
            .arg(archive)
            .status()
            .map_err(|e| format!("7z tidak tersedia: {e}"))?;
        if st.success() {
            return Ok("Arsip 7z diekstrak".into());
        }
        return Err("Gagal mengekstrak arsip 7z.".into());
    }
    let st = std::process::Command::new("tar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(dest_dir)
        .status()
        .map_err(|e| format!("tar gagal: {e}"))?;
    if st.success() {
        Ok("Arsip berhasil diekstrak".into())
    } else {
        Err("Gagal mengekstrak arsip.".into())
    }
}

// =========================================================================
// 4. FreeDesktop Trash (`trash:///`)
// =========================================================================

#[derive(Clone, Debug)]
pub struct TrashEntryInfo {
    pub trash_name: String,
    pub original_path: PathBuf,
    pub deletion_date: String,
    pub entry: FsEntry,
}

/// Parses a `.trashinfo` file and returns `(original_path, deletion_date)`.
pub fn parse_trashinfo(contents: &str) -> Option<(PathBuf, String)> {
    let mut path_val: Option<String> = None;
    let mut date_val = String::new();
    for raw in contents.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("Path=") {
            path_val = Some(percent_decode(rest.trim()));
        } else if let Some(rest) = line.strip_prefix("DeletionDate=") {
            date_val = rest.trim().to_string();
        }
    }
    Some((PathBuf::from(path_val?), date_val))
}

fn trash_dirs() -> (PathBuf, PathBuf) {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/tmp"));
            home.join(".local/share")
        });
    (data_home.join("Trash/files"), data_home.join("Trash/info"))
}

pub fn trash_item_count() -> usize {
    let (files_dir, _) = trash_dirs();
    std::fs::read_dir(files_dir)
        .map(|rd| rd.flatten().count())
        .unwrap_or(0)
}

pub fn list_trash_entries() -> Vec<TrashEntryInfo> {
    let (files_dir, info_dir) = trash_dirs();
    let Ok(rd) = std::fs::read_dir(&files_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in rd.flatten() {
        let trash_name = item.file_name().to_string_lossy().to_string();
        let path = item.path();
        let Ok(meta) = item.metadata() else { continue };
        let is_dir = meta.is_dir();
        let size = if is_dir { 0 } else { meta.len() };
        let info_path = info_dir.join(format!("{trash_name}.trashinfo"));
        let (orig_path, del_date) = std::fs::read_to_string(&info_path)
            .ok()
            .and_then(|s| parse_trashinfo(&s))
            .unwrap_or_else(|| (PathBuf::from(&trash_name), "—".into()));
        let modified_label = if del_date.len() >= 16 {
            del_date[..16].replace('T', " ")
        } else {
            del_date.clone()
        };
        let entry = FsEntry {
            name: trash_name.clone(),
            path: PathBuf::from(format!("{TRASH_VIRTUAL_PATH}{trash_name}")),
            is_dir,
            is_hidden: false,
            size,
            modified_epoch: 0,
            modified_label,
            kind: classify_file_kind(&path, is_dir),
        };
        out.push(TrashEntryInfo {
            trash_name,
            original_path: orig_path,
            deletion_date: del_date,
            entry,
        });
    }
    out
}

pub fn restore_trash_items(trash_names: &[String]) -> Result<usize, String> {
    let (files_dir, info_dir) = trash_dirs();
    let mut restored = 0usize;
    for name in trash_names {
        let src = files_dir.join(name);
        let info_path = info_dir.join(format!("{name}.trashinfo"));
        if !src.exists() {
            continue;
        }
        let orig = std::fs::read_to_string(&info_path)
            .ok()
            .and_then(|s| parse_trashinfo(&s))
            .map(|(p, _)| p)
            .ok_or_else(|| format!("Metadata trash tidak ditemukan untuk '{name}'."))?;
        if let Some(parent) = orig.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let dest = if orig.exists() {
            let parent = orig.parent().unwrap_or(Path::new("/tmp"));
            let fname = orig.file_name().and_then(|s| s.to_str()).unwrap_or(name);
            unique_dest_path(parent, fname)
        } else {
            orig
        };
        move_entry_safe(&src, &dest)?;
        let _ = std::fs::remove_file(&info_path);
        restored += 1;
    }
    Ok(restored)
}

pub fn delete_trash_items_permanently(trash_names: &[String]) -> Result<usize, String> {
    let (files_dir, info_dir) = trash_dirs();
    let mut removed = 0usize;
    for name in trash_names {
        let p = files_dir.join(name);
        if p.exists() || p.symlink_metadata().is_ok() {
            let _ = permanent_delete_paths(&[p])?;
            removed += 1;
        }
        let _ = std::fs::remove_file(info_dir.join(format!("{name}.trashinfo")));
    }
    Ok(removed)
}

pub fn empty_trash() -> Result<usize, String> {
    let names: Vec<String> = list_trash_entries()
        .into_iter()
        .map(|t| t.trash_name)
        .collect();
    delete_trash_items_permanently(&names)
}

// =========================================================================
// 5. File Properties & Unix `chmod`
// =========================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilePropertiesInfo {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub symlink_target: Option<String>,
    pub mime_type: String,
    pub size_bytes: u64,
    pub dir_items: Option<(usize, usize)>, // (files, dirs)
    pub calculating_size: bool,
    pub unix_mode: Option<u32>,
    pub owner: String,
    pub modified_label: String,
}

pub fn format_unix_mode(mode: u32) -> String {
    let mut s = String::with_capacity(9);
    for shift in [6, 3, 0] {
        let tri = (mode >> shift) & 0o7;
        s.push(if tri & 4 != 0 { 'r' } else { '-' });
        s.push(if tri & 2 != 0 { 'w' } else { '-' });
        s.push(if tri & 1 != 0 { 'x' } else { '-' });
    }
    format!("{s} ({:04o})", mode & 0o7777)
}

pub fn read_file_properties(path: &Path) -> Result<FilePropertiesInfo, String> {
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| format!("Gagal membaca properti: {e}"))?;
    let is_symlink = meta.file_type().is_symlink();
    let symlink_target = if is_symlink {
        std::fs::read_link(path).ok().map(|p| p.to_string_lossy().to_string())
    } else {
        None
    };
    let is_dir = if is_symlink {
        std::fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
    } else {
        meta.is_dir()
    };
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string());
    let modified_label = meta
        .modified()
        .ok()
        .map(|st| {
            let dt: chrono::DateTime<chrono::Local> = st.into();
            dt.format("%d/%m/%Y %H:%M:%S").to_string()
        })
        .unwrap_or_else(|| "—".into());

    #[cfg(unix)]
    let (unix_mode, owner) = {
        use std::os::unix::fs::MetadataExt;
        (Some(meta.mode() & 0o7777), format!("uid:{} gid:{}", meta.uid(), meta.gid()))
    };
    #[cfg(not(unix))]
    let (unix_mode, owner) = (None, "Lokal".to_string());

    let mime_type = probe_mime_type(path, is_dir);
    Ok(FilePropertiesInfo {
        path: path.to_path_buf(),
        name,
        is_dir,
        is_symlink,
        symlink_target,
        mime_type,
        size_bytes: if is_dir { 0 } else { meta.len() },
        dir_items: None,
        calculating_size: is_dir,
        unix_mode,
        owner,
        modified_label,
    })
}

pub fn probe_mime_type(path: &Path, is_dir: bool) -> String {
    if is_dir {
        return "inode/directory".into();
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = std::process::Command::new("gio")
            .args(["info", "-a", "standard::content-type", &path.to_string_lossy()])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout);
                for line in s.lines() {
                    if let Some(rest) = line.trim().strip_prefix("standard::content-type:") {
                        let m = rest.trim();
                        if !m.is_empty() {
                            return m.to_string();
                        }
                    }
                }
            }
        }
    }
    classify_file_kind(path, is_dir).label().to_string()
}

pub fn compute_dir_stats(root: &Path) -> (u64, usize, usize) {
    let mut stack = vec![root.to_path_buf()];
    let mut total_bytes = 0u64;
    let mut files = 0usize;
    let mut dirs = 0usize;
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        if visited > 50_000 {
            break;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        for item in rd.flatten() {
            visited += 1;
            let Ok(meta) = item.metadata() else { continue };
            if meta.is_dir() {
                dirs += 1;
                stack.push(item.path());
            } else {
                files += 1;
                total_bytes = total_bytes.saturating_add(meta.len());
            }
        }
    }
    (total_bytes, files, dirs)
}

#[cfg(unix)]
pub fn apply_unix_mode(path: &Path, mode: u32) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let perms = std::fs::Permissions::from_mode(mode & 0o7777);
    std::fs::set_permissions(path, perms).map_err(|e| format!("Gagal mengubah izin: {e}"))
}

#[cfg(not(unix))]
pub fn apply_unix_mode(_path: &Path, _mode: u32) -> Result<(), String> {
    Err("chmod hanya didukung di Linux/Unix.".into())
}

// =========================================================================
// 6. Open With (`gio mime`)
// =========================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenWithApp {
    pub name: String,
    pub desktop_id: String,
    pub desktop_path: PathBuf,
}

pub fn list_open_with_apps(path: &Path) -> Vec<OpenWithApp> {
    #[cfg(target_os = "linux")]
    {
        let mime = probe_mime_type(path, path.is_dir());
        let Ok(out) = std::process::Command::new("gio")
            .args(["mime", &mime])
            .output()
        else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        let txt = String::from_utf8_lossy(&out.stdout);
        let mut seen = std::collections::HashSet::new();
        let mut apps = Vec::new();
        for line in txt.lines() {
            let trimmed = line.trim();
            if !trimmed.ends_with(".desktop") {
                continue;
            }
            let id = trimmed
                .rsplit(':')
                .next()
                .unwrap_or(trimmed)
                .trim()
                .to_string();
            if !seen.insert(id.clone()) {
                continue;
            }
            if let Some(dpath) = crate::linux_icons::resolve_desktop_file_path(&id) {
                let name = std::fs::read_to_string(&dpath)
                    .ok()
                    .and_then(|body| crate::linux_sys::parse_desktop_entry(&body))
                    .map(|p| p.name)
                    .unwrap_or_else(|| id.trim_end_matches(".desktop").to_string());
                apps.push(OpenWithApp {
                    name,
                    desktop_id: id,
                    desktop_path: dpath,
                });
            }
            if apps.len() >= 8 {
                break;
            }
        }
        apps
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        Vec::new()
    }
}

pub fn launch_open_with(desktop_path: &Path, file_path: &Path) {
    #[cfg(target_os = "linux")]
    {
        let Ok(body) = std::fs::read_to_string(desktop_path) else {
            return;
        };
        let mut exec_raw: Option<String> = None;
        let mut in_entry = false;
        for line in body.lines() {
            let t = line.trim();
            if t.starts_with('[') && t.ends_with(']') {
                in_entry = t == "[Desktop Entry]";
                continue;
            }
            if in_entry {
                if let Some((k, v)) = t.split_once('=') {
                    if k.trim() == "Exec" {
                        exec_raw = Some(v.trim().to_string());
                        break;
                    }
                }
            }
        }
        let Some(raw) = exec_raw else { return };
        let file_s = file_path.to_string_lossy().to_string();
        let mut cmd_parts = raw.split_whitespace();
        let Some(bin) = cmd_parts.next() else { return };
        let mut cmd = std::process::Command::new(bin);
        let mut added_file = false;
        for tok in cmd_parts {
            match tok {
                "%f" | "%F" | "%u" | "%U" => {
                    cmd.arg(&file_s);
                    added_file = true;
                }
                t if t.starts_with('%') => {}
                other => {
                    cmd.arg(other);
                }
            }
        }
        if !added_file {
            cmd.arg(&file_s);
        }
        let _ = cmd
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (desktop_path, file_path);
    }
}

// =========================================================================
// 7. Block Devices (`lsblk` + `udisksctl` Mount / Unmount / Eject)
// =========================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceEntry {
    pub dev_path: String,
    pub name: String,
    pub label: String,
    pub fstype: String,
    pub size_bytes: u64,
    pub free_bytes: u64,
    pub mountpoint: Option<String>,
    pub removable: bool,
    pub is_system: bool,
}

impl DeviceEntry {
    pub fn used_ratio(&self) -> f32 {
        if self.size_bytes == 0 || self.mountpoint.is_none() {
            0.0
        } else {
            let used = self.size_bytes.saturating_sub(self.free_bytes);
            (used as f64 / self.size_bytes as f64).clamp(0.0, 1.0) as f32
        }
    }
}

/// Parses `lsblk -J -b -o NAME,LABEL,FSTYPE,SIZE,MOUNTPOINT,RM,HOTPLUG,TYPE,PATH` output.
pub fn parse_lsblk_json(json: &str) -> Vec<DeviceEntry> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    fn visit(node: &serde_json::Value, parent_rm: bool, out: &mut Vec<DeviceEntry>) {
        let rm = node.get("rm").and_then(|v| v.as_bool()).unwrap_or(false)
            || node.get("hotplug").and_then(|v| v.as_bool()).unwrap_or(false)
            || parent_rm;
        if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
            for ch in children {
                visit(ch, rm, out);
            }
            return;
        }
        let fstype = node
            .get("fstype")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if fstype.is_empty() || fstype == "swap" {
            return;
        }
        let name = node.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if name.starts_with("zram") || name.starts_with("loop") {
            return;
        }
        let mountpoint = node
            .get("mountpoint")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if let Some(ref mp) = mountpoint {
            if mp == "/boot" || mp == "/boot/efi" || mp == "[SWAP]" {
                return;
            }
        }
        let size_bytes = node.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        // Hide tiny system/recovery partitions under 1.5 GB unless removable USB
        if !rm && mountpoint.is_none() && size_bytes < 1_500_000_000 {
            return;
        }
        let dev_path = node
            .get("path")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| format!("/dev/{name}"));
        let raw_label = node
            .get("label")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let is_system = matches!(mountpoint.as_deref(), Some("/") | Some("/home"));
        let label = if !raw_label.is_empty() {
            raw_label.to_string()
        } else if mountpoint.as_deref() == Some("/") || mountpoint.as_deref() == Some("/home") {
            "Sistem Fedora".to_string()
        } else {
            format!("{} ({})", name, fstype.to_uppercase())
        };
        out.push(DeviceEntry {
            dev_path,
            name,
            label,
            fstype,
            size_bytes,
            free_bytes: 0,
            mountpoint,
            removable: rm,
            is_system,
        });
    }
    if let Some(arr) = val.get("blockdevices").and_then(|v| v.as_array()) {
        for dev in arr {
            visit(dev, false, &mut out);
        }
    }
    out
}

#[cfg(target_os = "linux")]
pub fn list_block_devices() -> Vec<DeviceEntry> {
    let Ok(out) = std::process::Command::new("lsblk")
        .args([
            "-J",
            "-b",
            "-o",
            "NAME,LABEL,FSTYPE,SIZE,MOUNTPOINT,RM,HOTPLUG,TYPE,PATH",
        ])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let json = String::from_utf8_lossy(&out.stdout);
    let mut devs = parse_lsblk_json(&json);
    for d in &mut devs {
        if let Some(ref mp) = d.mountpoint {
            let (tot, free) = statvfs_pair(mp);
            if tot > 0 {
                d.size_bytes = tot;
                d.free_bytes = free;
            }
        }
    }
    devs
}

#[cfg(target_os = "linux")]
fn statvfs_pair(mp: &str) -> (u64, u64) {
    let Ok(cpath) = std::ffi::CString::new(mp) else {
        return (0, 0);
    };
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(cpath.as_ptr(), &mut st) } != 0 {
        return (0, 0);
    }
    let fr = st.f_frsize as u64;
    ((st.f_blocks as u64).saturating_mul(fr), (st.f_bavail as u64).saturating_mul(fr))
}

#[cfg(not(target_os = "linux"))]
pub fn list_block_devices() -> Vec<DeviceEntry> {
    Vec::new()
}

pub fn mount_block_device(dev_path: &str) -> Result<PathBuf, String> {
    let out = std::process::Command::new("udisksctl")
        .args(["mount", "-b", dev_path, "--no-user-interaction"])
        .output()
        .map_err(|e| format!("udisksctl gagal: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !out.status.success() {
        return Err(if stderr.is_empty() {
            "Gagal mount partisi (mungkin butuh otorisasi di Dolphin/Terminal).".into()
        } else {
            stderr
        });
    }
    if let Some((_, rest)) = stdout.split_once(" at ") {
        return Ok(PathBuf::from(rest.trim().trim_end_matches('.')));
    }
    Err(format!("Mount berhasil: {stdout}"))
}

pub fn unmount_or_eject_device(dev_path: &str, removable: bool) -> Result<String, String> {
    let out = std::process::Command::new("udisksctl")
        .args(["unmount", "-b", dev_path, "--no-user-interaction"])
        .output()
        .map_err(|e| format!("udisksctl gagal: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "Gagal melepas perangkat (mungkin masih digunakan).".into()
        } else {
            stderr
        });
    }
    if removable {
        let _ = std::process::Command::new("udisksctl")
            .args(["power-off", "-b", dev_path, "--no-user-interaction"])
            .status();
        Ok("Perangkat dilepas dengan aman".into())
    } else {
        Ok("Partisi di-unmount".into())
    }
}

// =========================================================================
// 8. Thumbnails & Text Preview
// =========================================================================

pub struct ThumbnailCache {
    map: HashMap<PathBuf, Option<Pixmap>>,
}

impl Default for ThumbnailCache {
    fn default() -> Self {
        Self::new()
    }
}

impl ThumbnailCache {
    pub fn new() -> Self {
        Self {
            map: HashMap::new(),
        }
    }

    pub fn get(&self, path: &Path) -> Option<&Pixmap> {
        self.map.get(path).and_then(|o| o.as_ref())
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.map.contains_key(path)
    }

    pub fn insert(&mut self, path: PathBuf, pm: Option<Pixmap>) {
        if self.map.len() >= 256 {
            if let Some(k) = self.map.keys().next().cloned() {
                self.map.remove(&k);
            }
        }
        self.map.insert(path, pm);
    }
}

pub fn is_thumbnail_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| matches!(s.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg"))
        .unwrap_or(false)
}

pub fn generate_image_thumbnail(path: &Path, max_dim: u32) -> Option<Pixmap> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > 25 * 1024 * 1024 || max_dim == 0 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let thumb = img.thumbnail(max_dim, max_dim);
    let rgba = thumb.to_rgba8();
    let w = rgba.width();
    let h = rgba.height();
    let mut pm = Pixmap::new(w, h)?;
    let src = rgba.as_raw();
    let dst = pm.data_mut();
    for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        let a = s[3] as u32;
        d[0] = ((s[0] as u32 * a + 127) / 255) as u8;
        d[1] = ((s[1] as u32 * a + 127) / 255) as u8;
        d[2] = ((s[2] as u32 * a + 127) / 255) as u8;
        d[3] = a as u8;
    }
    Some(pm)
}

pub fn read_text_preview(path: &Path, max_bytes: usize, max_lines: usize) -> Option<Vec<String>> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; max_bytes.min(8192)];
    let n = f.read(&mut buf).ok()?;
    if n == 0 {
        return None;
    }
    buf.truncate(n);
    if buf.contains(&0) {
        return None;
    }
    let text = String::from_utf8_lossy(&buf);
    Some(
        text.lines()
            .take(max_lines)
            .map(|l| l.chars().take(72).collect::<String>())
            .collect(),
    )
}
