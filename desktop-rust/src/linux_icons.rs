//! Linux desktop & KWin window icon resolver and premultiplied Pixmap cache.
//!
//! Pure conversion helpers are always compiled so unit tests run on every OS.

use tiny_skia::Pixmap;

/// Extracts `Icon=` from a FreeDesktop `.desktop` file's `[Desktop Entry]` section.
pub fn parse_desktop_icon_name(contents: &str) -> Option<String> {
    let mut in_entry = false;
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
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == "Icon" {
                let icon = v.trim();
                if !icon.is_empty() {
                    return Some(icon.to_string());
                }
            }
        }
    }
    None
}

/// Converts raw straight-alpha RGBA bytes (e.g. KWin `icon-data`) to a scaled premultiplied `Pixmap`.
pub fn rgba_bytes_to_premul_pixmap(
    w: u32,
    h: u32,
    rowstride: usize,
    rgba: &[u8],
    target_sz: u32,
) -> Option<Pixmap> {
    if w == 0 || h == 0 || target_sz == 0 || w > 512 || h > 512 {
        return None;
    }
    let min_stride = (w as usize).checked_mul(4)?;
    let stride = if rowstride >= min_stride {
        rowstride
    } else {
        min_stride
    };
    let needed = stride.checked_mul((h - 1) as usize)?.checked_add(min_stride)?;
    if rgba.len() < needed {
        return None;
    }
    let mut pm = Pixmap::new(target_sz, target_sz)?;
    let dst = pm.data_mut();
    for dy in 0..target_sz {
        let sy = ((dy as u64 * h as u64) / target_sz as u64).min((h - 1) as u64) as usize;
        let row_off = sy * stride;
        for dx in 0..target_sz {
            let sx = ((dx as u64 * w as u64) / target_sz as u64).min((w - 1) as u64) as usize;
            let off = row_off + sx * 4;
            let r = rgba[off] as u32;
            let g = rgba[off + 1] as u32;
            let b = rgba[off + 2] as u32;
            let a = rgba[off + 3] as u32;
            let d_off = ((dy * target_sz + dx) * 4) as usize;
            dst[d_off] = ((r * a + 127) / 255) as u8;
            dst[d_off + 1] = ((g * a + 127) / 255) as u8;
            dst[d_off + 2] = ((b * a + 127) / 255) as u8;
            dst[d_off + 3] = a as u8;
        }
    }
    Some(pm)
}

/// Converts StatusNotifierItem `IconPixmap` (big-endian ARGB32 network order) to a scaled premultiplied `Pixmap`.
pub fn argb32_be_to_premul_pixmap(w: u32, h: u32, argb: &[u8], target_sz: u32) -> Option<Pixmap> {
    if w == 0 || h == 0 || target_sz == 0 || w > 512 || h > 512 {
        return None;
    }
    let needed = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    if argb.len() < needed {
        return None;
    }
    let mut pm = Pixmap::new(target_sz, target_sz)?;
    let dst = pm.data_mut();
    for dy in 0..target_sz {
        let sy = ((dy as u64 * h as u64) / target_sz as u64).min((h - 1) as u64) as usize;
        for dx in 0..target_sz {
            let sx = ((dx as u64 * w as u64) / target_sz as u64).min((w - 1) as u64) as usize;
            let off = (sy * w as usize + sx) * 4;
            let a = argb[off] as u32;
            let r = argb[off + 1] as u32;
            let g = argb[off + 2] as u32;
            let b = argb[off + 3] as u32;
            let d_off = ((dy * target_sz + dx) * 4) as usize;
            dst[d_off] = ((r * a + 127) / 255) as u8;
            dst[d_off + 1] = ((g * a + 127) / 255) as u8;
            dst[d_off + 2] = ((b * a + 127) / 255) as u8;
            dst[d_off + 3] = a as u8;
        }
    }
    Some(pm)
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, OnceLock};

    static KWIN_ICON_CACHE: OnceLock<Mutex<HashMap<String, Pixmap>>> = OnceLock::new();
    static KWIN_ICON_NAMES: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

    fn icon_cache() -> &'static Mutex<HashMap<String, Pixmap>> {
        KWIN_ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn icon_names() -> &'static Mutex<HashMap<String, String>> {
        KWIN_ICON_NAMES.get_or_init(|| Mutex::new(HashMap::new()))
    }

    pub fn store_kwin_window_icon(app_key: &str, pm: Pixmap) {
        if let Ok(mut g) = icon_cache().lock() {
            if g.len() >= 128 && !g.contains_key(app_key) {
                if let Some(oldest) = g.keys().next().cloned() {
                    g.remove(&oldest);
                }
            }
            g.insert(app_key.to_string(), pm);
        }
    }

    pub fn store_kwin_icon_name(app_key: &str, icon_name: &str) {
        if icon_name.trim().is_empty() {
            return;
        }
        if let Ok(mut g) = icon_names().lock() {
            if g.len() >= 128 && !g.contains_key(app_key) {
                if let Some(oldest) = g.keys().next().cloned() {
                    g.remove(&oldest);
                }
            }
            g.insert(app_key.to_string(), icon_name.trim().to_string());
        }
    }

    pub fn get_kwin_window_icon(app_key: &str) -> Option<Pixmap> {
        icon_cache().lock().ok()?.get(app_key).cloned()
    }

    pub fn get_kwin_icon_name(app_key: &str) -> Option<String> {
        icon_names().lock().ok()?.get(app_key).cloned()
    }

    pub fn resolve_icon_name_to_pixmap(icon_name: &str, target_sz: u32) -> Option<Pixmap> {
        let name = icon_name.trim();
        if name.is_empty() {
            return None;
        }
        let p = Path::new(name);
        if p.is_absolute() && p.is_file() {
            return load_png_pixmap(p, target_sz);
        }
        let home = crate::linux_sys::home_dir();
        let themes = [
            "hicolor",
            "breeze-dark",
            "breeze",
            "Adwaita",
            "Papirus-Dark",
            "Papirus",
        ];
        let sizes = ["64x64", "48x48", "32x32", "128x128", "256x256", "24x24", "22x22"];
        let base_dirs = [
            home.join(".local/share/icons"),
            PathBuf::from("/usr/share/icons"),
            PathBuf::from("/usr/local/share/icons"),
            PathBuf::from("/var/lib/flatpak/exports/share/icons"),
            home.join(".local/share/flatpak/exports/share/icons"),
        ];
        let categories = ["apps", "status", "devices", "actions", "places"];

        for base in &base_dirs {
            if !base.is_dir() {
                continue;
            }
            for theme in themes {
                let tdir = base.join(theme);
                if !tdir.is_dir() {
                    continue;
                }
                for sz in sizes {
                    for cat in categories {
                        let cand = tdir.join(sz).join(cat).join(format!("{name}.png"));
                        if cand.is_file() {
                            if let Some(pm) = load_png_pixmap(&cand, target_sz) {
                                return Some(pm);
                            }
                        }
                    }
                }
            }
        }
        for pix in [PathBuf::from("/usr/share/pixmaps"), home.join(".local/share/pixmaps")] {
            for ext in ["png", "jpg", "jpeg"] {
                let cand = pix.join(format!("{name}.{ext}"));
                if cand.is_file() {
                    if let Some(pm) = load_png_pixmap(&cand, target_sz) {
                        return Some(pm);
                    }
                }
            }
        }
        None
    }

    fn load_png_pixmap(path: &Path, target_sz: u32) -> Option<Pixmap> {
        let bytes = std::fs::read(path).ok()?;
        let img = image::load_from_memory(&bytes).ok()?;
        let resized = img.resize_exact(target_sz, target_sz, image::imageops::FilterType::Triangle);
        let rgba = resized.to_rgba8();
        rgba_bytes_to_premul_pixmap(
            rgba.width(),
            rgba.height(),
            rgba.width() as usize * 4,
            rgba.as_raw(),
            target_sz,
        )
    }

    pub fn resolve_desktop_file_path(id_or_path: &str) -> Option<PathBuf> {
        let trimmed = id_or_path.trim();
        if trimmed.is_empty() {
            return None;
        }
        let direct = PathBuf::from(trimmed);
        if direct.extension().and_then(|e| e.to_str()) == Some("desktop") && direct.is_file() {
            return Some(direct);
        }
        let stem = trimmed.strip_suffix(".desktop").unwrap_or(trimmed);
        let home = crate::linux_sys::home_dir();
        let dirs = [
            home.join(".local/share/applications"),
            PathBuf::from("/usr/share/applications"),
            PathBuf::from("/usr/local/share/applications"),
            PathBuf::from("/var/lib/flatpak/exports/share/applications"),
            home.join(".local/share/flatpak/exports/share/applications"),
        ];
        for d in dirs {
            let cand = d.join(format!("{stem}.desktop"));
            if cand.is_file() {
                return Some(cand);
            }
        }
        None
    }

    pub fn resolve_app_icon(app_key: &str, exe_or_desktop: &str) -> Option<Pixmap> {
        if let Some(pm) = get_kwin_window_icon(app_key) {
            return Some(pm);
        }
        if let Some(icon_name) = get_kwin_icon_name(app_key) {
            if let Some(pm) = resolve_icon_name_to_pixmap(&icon_name, 32) {
                store_kwin_window_icon(app_key, pm.clone());
                return Some(pm);
            }
        }
        // Try resolving `.desktop` file from exe_or_desktop or app_key
        let desktop_cand = resolve_desktop_file_path(exe_or_desktop).or_else(|| {
            let base = app_key.rsplit(['/', '\\']).next().unwrap_or(app_key);
            resolve_desktop_file_path(base)
        });
        if let Some(desk_path) = desktop_cand {
            if let Ok(body) = std::fs::read_to_string(&desk_path) {
                if let Some(icon_name) = parse_desktop_icon_name(&body) {
                    if let Some(pm) = resolve_icon_name_to_pixmap(&icon_name, 32) {
                        store_kwin_window_icon(app_key, pm.clone());
                        return Some(pm);
                    }
                }
            }
        }
        // Last resort: try app_key basename directly as icon theme name
        let base = app_key
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(app_key)
            .trim_end_matches(".desktop");
        if let Some(pm) = resolve_icon_name_to_pixmap(base, 32) {
            store_kwin_window_icon(app_key, pm.clone());
            return Some(pm);
        }
        None
    }
}

#[cfg(target_os = "linux")]
#[allow(unused_imports)]
pub use imp::*;
