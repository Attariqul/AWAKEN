use crate::app_core::AppCore;
use crate::file_index::StartAppEntry;
use crate::gfx::{
    copy_premul_rgba_to_bgra, point_in, Canvas, FontBook, FontFace, IconKind, Rgba, ThemePalette,
};
use crate::win_sys::format_bytes;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tiny_skia::Pixmap;

pub const LAUNCHER_W: f32 = 640.0;
pub const LAUNCHER_H: f32 = 436.0;
const INPUT_H: f32 = 54.0;
const ROW_H: f32 = 42.0;
const MAX_VISIBLE: usize = 8;

// ---- Safe Recursive-Descent Math Evaluator ----

pub fn eval_math_expr(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    let stripped = trimmed.strip_prefix('=').map(str::trim).unwrap_or(trimmed);
    if stripped.is_empty() {
        return None;
    }
    if !trimmed.starts_with('=') {
        let has_op = stripped
            .chars()
            .any(|c| matches!(c, '+' | '-' | '*' | '/' | '%'));
        let has_digit = stripped.chars().any(|c| c.is_ascii_digit());
        if !has_op || !has_digit {
            return None;
        }
    }
    let bytes: Vec<u8> = stripped.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if bytes.is_empty() || bytes.len() > 160 {
        return None;
    }
    let mut p = MathParser { s: &bytes, pos: 0, depth: 0 };
    let val = p.parse_expr()?;
    if p.pos != p.s.len() || !val.is_finite() {
        return None;
    }
    Some(val)
}

struct MathParser<'a> {
    s: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> MathParser<'a> {
    fn parse_expr(&mut self) -> Option<f64> {
        let mut v = self.parse_term()?;
        while self.pos < self.s.len() {
            match self.s[self.pos] {
                b'+' => {
                    self.pos += 1;
                    v += self.parse_term()?;
                }
                b'-' => {
                    self.pos += 1;
                    v -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Some(v)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut v = self.parse_unary()?;
        while self.pos < self.s.len() {
            match self.s[self.pos] {
                b'*' => {
                    self.pos += 1;
                    v *= self.parse_unary()?;
                }
                b'/' => {
                    self.pos += 1;
                    let d = self.parse_unary()?;
                    if d == 0.0 {
                        return None;
                    }
                    v /= d;
                }
                b'%' => {
                    self.pos += 1;
                    let d = self.parse_unary()?;
                    if d == 0.0 {
                        return None;
                    }
                    v %= d;
                }
                _ => break,
            }
        }
        Some(v)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        if self.depth > 32 || self.pos >= self.s.len() {
            return None;
        }
        match self.s[self.pos] {
            b'+' => {
                self.pos += 1;
                self.depth += 1;
                let v = self.parse_unary();
                self.depth -= 1;
                v
            }
            b'-' => {
                self.pos += 1;
                self.depth += 1;
                let v = self.parse_unary().map(|x| -x);
                self.depth -= 1;
                v
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        if self.pos >= self.s.len() {
            return None;
        }
        if self.s[self.pos] == b'(' {
            self.pos += 1;
            self.depth += 1;
            let v = self.parse_expr()?;
            self.depth -= 1;
            if self.pos < self.s.len() && self.s[self.pos] == b')' {
                self.pos += 1;
                return Some(v);
            }
            return None;
        }
        let start = self.pos;
        let mut dot = false;
        while self.pos < self.s.len() {
            let b = self.s[self.pos];
            if b.is_ascii_digit() {
                self.pos += 1;
            } else if b == b'.' && !dot {
                dot = true;
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return None;
        }
        std::str::from_utf8(&self.s[start..self.pos]).ok()?.parse::<f64>().ok()
    }
}

pub fn format_calc_result(val: f64) -> String {
    if (val - val.round()).abs() < 1e-9 && val.abs() < 1e15 {
        format!("{}", val.round() as i64)
    } else {
        let s = format!("{val:.6}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

// ---- Unified Launcher Results ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LauncherKind {
    Calc,
    Command,
    App,
    AwakenData,
    File,
}

impl LauncherKind {
    fn label(self) -> &'static str {
        match self {
            LauncherKind::Calc => "Hitung",
            LauncherKind::Command => "Perintah",
            LauncherKind::App => "Aplikasi",
            LauncherKind::AwakenData => "AWAKEN",
            LauncherKind::File => "Berkas",
        }
    }

    fn icon(self) -> IconKind {
        match self {
            LauncherKind::Calc => IconKind::Plus,
            LauncherKind::Command => IconKind::Bolt,
            LauncherKind::App => IconKind::GridDashboard,
            LauncherKind::AwakenData => IconKind::AwakenMark,
            LauncherKind::File => IconKind::FileGeneric,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LauncherAction {
    CopyText(String),
    OpenExplorer(Option<PathBuf>),
    OpenConsole,
    SyncLan,
    Lock,
    Sleep,
    RestoreTaskbar,
    KillWindow(isize),
    LaunchPath(PathBuf),
}

#[derive(Clone, Debug)]
pub struct LauncherItem {
    pub kind: LauncherKind,
    pub title: String,
    pub subtitle: String,
    pub action: LauncherAction,
}

pub fn build_results(query: &str, core: &AppCore, apps: &[StartAppEntry]) -> Vec<LauncherItem> {
    let mut out = Vec::new();
    let trimmed = query.trim();
    let lower = trimmed.to_ascii_lowercase();

    // 1. Instant calculator
    if let Some(val) = eval_math_expr(trimmed) {
        let formatted = format_calc_result(val);
        out.push(LauncherItem {
            kind: LauncherKind::Calc,
            title: format!("= {formatted}"),
            subtitle: "Tekan Enter untuk salin hasil ke clipboard".into(),
            action: LauncherAction::CopyText(formatted),
        });
    }

    // 2. Quick commands (also shown on empty query)
    let cmds: [(&str, &str, &str, LauncherAction); 6] = [
        ("explorer", "Buka File Explorer", "Ctrl+Alt+E · Kelola berkas & arsip .zip", LauncherAction::OpenExplorer(None)),
        ("console", "Buka AWAKEN Console", "Dasbor Keuangan, Habit, Alarm & AI", LauncherAction::OpenConsole),
        ("sync", "Sinkronisasi LAN", "Sinkronkan perangkat terpasang sekarang", LauncherAction::SyncLan),
        ("lock", "Kunci Layar (Lock)", "Kunci sesi Windows", LauncherAction::Lock),
        ("sleep", "Mode Tidur (Sleep)", "Tidurkan komputer", LauncherAction::Sleep),
        ("restore-taskbar", "Pulihkan Taskbar Windows", "Tampilkan kembali Shell_TrayWnd", LauncherAction::RestoreTaskbar),
    ];
    for (kw, title, sub, act) in cmds {
        if lower.is_empty() || kw.contains(&lower) || title.to_ascii_lowercase().contains(&lower) {
            out.push(LauncherItem {
                kind: LauncherKind::Command,
                title: title.into(),
                subtitle: sub.into(),
                action: act,
            });
        }
    }

    // `kill <name>` matches running windows
    if let Some(target) = lower.strip_prefix("kill ").map(str::trim).filter(|s| !s.is_empty()) {
        for win in crate::taskbar_sys::enumerate_taskbar_windows(&[]) {
            if win.title.to_ascii_lowercase().contains(target)
                || win.exe_path.to_ascii_lowercase().contains(target)
            {
                out.push(LauncherItem {
                    kind: LauncherKind::Command,
                    title: format!("Tutup {}", win.title),
                    subtitle: format!("Kill jendela PID {}", win.pid),
                    action: LauncherAction::KillWindow(win.hwnd),
                });
            }
        }
    }

    if lower.is_empty() {
        out.truncate(MAX_VISIBLE);
        return out;
    }

    let tokens: Vec<&str> = lower.split_whitespace().collect();

    // 3. Start Menu applications
    for app in apps {
        if tokens.iter().all(|t| app.name_lower.contains(t)) {
            out.push(LauncherItem {
                kind: LauncherKind::App,
                title: app.name.clone(),
                subtitle: "Start Menu".into(),
                action: LauncherAction::LaunchPath(app.target_path.clone()),
            });
            if out.len() >= MAX_VISIBLE + 8 {
                break;
            }
        }
    }

    // 4. AWAKEN local data (wallets, habits, alarms)
    if let Ok(wallets) = core.db.get_wallets(false) {
        for w in wallets.iter().filter(|w| w.name.to_ascii_lowercase().contains(&lower)).take(2) {
            out.push(LauncherItem {
                kind: LauncherKind::AwakenData,
                title: w.name.clone(),
                subtitle: format!("Dompet · {}", w.wallet_type),
                action: LauncherAction::OpenConsole,
            });
        }
    }
    if let Ok(habits) = core.db.get_habits(false) {
        for h in habits.iter().filter(|h| h.title.to_ascii_lowercase().contains(&lower)).take(2) {
            out.push(LauncherItem {
                kind: LauncherKind::AwakenData,
                title: h.title.clone(),
                subtitle: format!("Habit · {}", h.category),
                action: LauncherAction::OpenConsole,
            });
        }
    }
    if let Ok(alarms) = core.db.get_alarms() {
        for a in alarms.iter().filter(|a| a.deleted_at.is_none() && a.title.to_ascii_lowercase().contains(&lower)).take(2) {
            out.push(LauncherItem {
                kind: LauncherKind::AwakenData,
                title: a.title.clone(),
                subtitle: format!("Alarm · {}", a.time_hhmm),
                action: LauncherAction::OpenConsole,
            });
        }
    }

    // 5. Indexed files (< 5 ms)
    for f in core.file_index.search_files(trimmed, None, 6) {
        let sub = if f.is_dir {
            f.path.to_string_lossy().to_string()
        } else {
            format!("{} · {}", format_bytes(f.size), f.path.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default())
        };
        let action = if f.is_dir {
            LauncherAction::OpenExplorer(Some(f.path))
        } else {
            LauncherAction::LaunchPath(f.path)
        };
        out.push(LauncherItem {
            kind: LauncherKind::File,
            title: f.name,
            subtitle: sub,
            action,
        });
    }

    out.truncate(MAX_VISIBLE);
    out
}

// ---- Renderer ----

pub struct LauncherHit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub idx: usize,
}

pub struct LauncherRenderer {
    fonts: FontBook,
    pixmap: Option<Pixmap>,
}

impl Default for LauncherRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl LauncherRenderer {
    pub fn new() -> Self {
        Self { fonts: FontBook::new(), pixmap: None }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_to_bgra(
        &mut self,
        query: &str,
        items: &[LauncherItem],
        selected: usize,
        hover_pos: Option<(f32, f32)>,
        is_dark: bool,
        dpi: f32,
        dst_bgra: &mut [u8],
        fb_w: u32,
        fb_h: u32,
        hits: &mut Vec<LauncherHit>,
    ) {
        hits.clear();
        let need = self.pixmap.as_ref().map(|p| p.width() != fb_w || p.height() != fb_h).unwrap_or(true);
        if need {
            self.pixmap = Pixmap::new(fb_w.max(1), fb_h.max(1));
        }
        let Some(mut pm) = self.pixmap.take() else { return; };
        let pal = if is_dark { ThemePalette::dark() } else { ThemePalette::light() };
        let bg = if is_dark { Rgba::hex(0x09090B, 255) } else { Rgba::hex(0xFAFAFA, 255) };
        let mut c = Canvas::new(&mut pm, dpi);
        c.fill_all(bg);
        c.stroke_rrect(0.75, 0.75, LAUNCHER_W - 1.5, LAUNCHER_H - 1.5, 12.0, 1.2, pal.border_strong);

        // Input bar
        c.draw_icon(IconKind::Search, 26.0, INPUT_H * 0.5, 16.0, pal.text_muted);
        let disp = if query.is_empty() {
            "Cari aplikasi, berkas, = 150000*12, atau perintah...".to_string()
        } else {
            format!("{query}|")
        };
        c.draw_text_ellipsized(
            &mut self.fonts,
            &disp,
            46.0,
            INPUT_H * 0.5 + 5.0,
            FontFace::InterMed,
            14.0,
            LAUNCHER_W - 134.0,
            if query.is_empty() { pal.text_muted } else { pal.text_primary },
        );
        c.fill_rrect(LAUNCHER_W - 82.0, 16.0, 66.0, 22.0, 6.0, pal.surface_elevated);
        c.draw_text_centered(&mut self.fonts, "Alt+Space", LAUNCHER_W - 49.0, 30.5, FontFace::GeistReg, 9.0, pal.text_secondary);
        c.draw_line(14.0, INPUT_H, LAUNCHER_W - 14.0, INPUT_H, 1.0, pal.border);

        // Results
        let mut ry = INPUT_H + 8.0;
        if items.is_empty() {
            c.draw_text_centered(&mut self.fonts, "Tidak ada hasil yang cocok.", LAUNCHER_W * 0.5, ry + 120.0, FontFace::InterMed, 12.5, pal.text_muted);
        } else {
            for (idx, it) in items.iter().take(MAX_VISIBLE).enumerate() {
                let is_sel = idx == selected;
                let hov = point_in(hover_pos, 10.0, ry, LAUNCHER_W - 20.0, ROW_H);
                if is_sel {
                    c.fill_rrect(10.0, ry, LAUNCHER_W - 20.0, ROW_H, 8.0, pal.surface_elevated);
                    c.stroke_rrect(10.0, ry, LAUNCHER_W - 20.0, ROW_H, 8.0, 0.8, pal.border_strong);
                } else if hov {
                    c.fill_rrect(10.0, ry, LAUNCHER_W - 20.0, ROW_H, 8.0, pal.surface_subtle);
                }
                let ic_col = match it.kind {
                    LauncherKind::Calc => pal.accent,
                    LauncherKind::Command => pal.warning,
                    _ => pal.text_primary,
                };
                c.draw_icon(it.kind.icon(), 29.0, ry + ROW_H * 0.5, 14.5, ic_col);
                c.draw_text_ellipsized(&mut self.fonts, &it.title, 48.0, ry + 18.0, FontFace::InterSemi, 12.2, LAUNCHER_W - 148.0, pal.text_primary);
                c.draw_text_ellipsized(&mut self.fonts, &it.subtitle, 48.0, ry + 33.0, FontFace::InterReg, 9.8, LAUNCHER_W - 148.0, pal.text_muted);
                c.fill_rrect(LAUNCHER_W - 88.0, ry + 12.0, 68.0, 18.0, 5.0, pal.surface);
                c.draw_text_centered(&mut self.fonts, it.kind.label(), LAUNCHER_W - 54.0, ry + 24.2, FontFace::InterMed, 9.0, pal.text_secondary);
                hits.push(LauncherHit { x: 10.0, y: ry, w: LAUNCHER_W - 20.0, h: ROW_H, idx });
                ry += ROW_H;
            }
        }

        // Footer hint
        let fy = LAUNCHER_H - 30.0;
        c.draw_line(14.0, fy, LAUNCHER_W - 14.0, fy, 1.0, pal.border);
        c.draw_text(&mut self.fonts, "↑↓ Pilih  ·  Enter Jalankan  ·  Esc Tutup  ·  kill <app>", 18.0, fy + 19.0, FontFace::InterReg, 9.8, pal.text_muted);

        copy_premul_rgba_to_bgra(pm.data(), dst_bgra);
        self.pixmap = Some(pm);
    }
}

pub fn render_launcher_previews(out_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let mut renderer = LauncherRenderer::new();
    let (fb_w, fb_h) = (LAUNCHER_W as u32, LAUNCHER_H as u32);
    let mut bgra = vec![0u8; (fb_w * fb_h * 4) as usize];
    let mut rgba = vec![0u8; bgra.len()];
    let mut hits = Vec::new();
    let sample = vec![
        LauncherItem { kind: LauncherKind::Calc, title: "= 3000000".into(), subtitle: "Tekan Enter untuk salin hasil ke clipboard".into(), action: LauncherAction::CopyText("3000000".into()) },
        LauncherItem { kind: LauncherKind::Command, title: "Buka File Explorer".into(), subtitle: "Ctrl+Alt+E · Kelola berkas & arsip .zip".into(), action: LauncherAction::OpenExplorer(None) },
        LauncherItem { kind: LauncherKind::App, title: "Visual Studio Code".into(), subtitle: "Start Menu".into(), action: LauncherAction::OpenConsole },
        LauncherItem { kind: LauncherKind::AwakenData, title: "BCA Utama".into(), subtitle: "Dompet · bank".into(), action: LauncherAction::OpenConsole },
        LauncherItem { kind: LauncherKind::File, title: "Cargo.toml".into(), subtitle: "2.3 KB · D:\\laporan antigravity\\projects\\AWAKEN\\desktop-rust".into(), action: LauncherAction::OpenConsole },
    ];
    for (is_dark, fname) in [(true, "launcher_dark.png"), (false, "launcher_light.png")] {
        renderer.render_to_bgra("= 250000 * 12", &sample, 0, None, is_dark, 1.0, &mut bgra, fb_w, fb_h, &mut hits);
        crate::gfx::copy_premul_bgra_to_straight_rgba(&bgra, &mut rgba);
        image::save_buffer(out_dir.join(fname), &rgba, fb_w, fb_h, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---- Win32 Popup ----

#[cfg(windows)]
mod host {
    use super::*;
    use crate::win32_notch;
    use crate::win_sys;
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, EndPaint, GetDC, PAINTSTRUCT, ReleaseDC, SRCCOPY, ValidateRect,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA,
        GetMessageW, GetWindowLongPtrW, IDC_ARROW, LoadCursorW, MSG, PostMessageW, PostQuitMessage,
        RegisterClassExW, SW_SHOW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow,
        TranslateMessage, WM_ACTIVATE, WM_CHAR, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN,
        WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_PAINT, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_POPUP,
    };

    static LAUNCHER_HWND: AtomicIsize = AtomicIsize::new(0);

    struct State {
        core: Arc<AppCore>,
        apps: Vec<StartAppEntry>,
        query: String,
        items: Vec<LauncherItem>,
        selected: usize,
        hover_pos: Option<(f32, f32)>,
        renderer: LauncherRenderer,
        dib: Option<win_sys::DibSurface>,
        hits: Vec<LauncherHit>,
        dpi: f32,
        is_dark: bool,
        hwnd: HWND,
    }

    impl State {
        fn refresh(&mut self) {
            self.items = build_results(&self.query, &self.core, &self.apps);
            if self.selected >= self.items.len() {
                self.selected = 0;
            }
        }

        fn execute(&self, idx: usize) {
            let Some(item) = self.items.get(idx) else { return; };
            match &item.action {
                LauncherAction::CopyText(s) => { let _ = win_sys::clipboard_set_text(s); }
                LauncherAction::OpenExplorer(p) => crate::explorer_win::open_or_focus(self.core.clone(), p.clone()),
                LauncherAction::OpenConsole => crate::console_win::open_or_focus(self.core.clone(), None),
                LauncherAction::SyncLan => self.core.sync_all_peers_async(|_| {}),
                LauncherAction::Lock => win_sys::lock_workstation(),
                LauncherAction::Sleep => win_sys::sleep_system(),
                LauncherAction::RestoreTaskbar => {
                    crate::taskbar_sys::restore_windows_taskbar_emergency();
                    let _ = self.core.update_settings(|s| s.custom_taskbar_enabled = false);
                }
                LauncherAction::KillWindow(h) => crate::taskbar_sys::close_window(*h),
                LauncherAction::LaunchPath(p) => { let _ = win_sys::shell_open(&p.to_string_lossy()); }
            }
        }

        fn render(&mut self) {
            let fb_w = (LAUNCHER_W * self.dpi).round().max(64.0) as u32;
            let fb_h = (LAUNCHER_H * self.dpi).round().max(64.0) as u32;
            let need = self.dib.as_ref().map(|d| d.w != fb_w || d.h != fb_h).unwrap_or(true);
            if need {
                self.dib = unsafe { win_sys::DibSurface::new(fb_w, fb_h) };
            }
            let Some(dib) = self.dib.as_mut() else { return; };
            self.renderer.render_to_bgra(
                &self.query,
                &self.items,
                self.selected,
                self.hover_pos,
                self.is_dark,
                self.dpi,
                dib.slice_mut(),
                fb_w,
                fb_h,
                &mut self.hits,
            );
            unsafe {
                let hdc = GetDC(self.hwnd);
                if !hdc.is_null() {
                    BitBlt(hdc, 0, 0, fb_w as i32, fb_h as i32, dib.hdc, 0, 0, SRCCOPY);
                    ReleaseDC(self.hwnd, hdc);
                }
                let _ = ValidateRect(self.hwnd, ptr::null());
            }
        }
    }

    unsafe fn cell(hwnd: HWND) -> Option<&'static RefCell<State>> {
        let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        (p != 0).then(|| &*(p as *const RefCell<State>))
    }

    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let Some(c) = cell(hwnd) else {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        };
        let mut close_now = false;
        let ret = match msg {
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let hdc = BeginPaint(hwnd, &mut ps);
                if let Ok(mut st) = c.try_borrow_mut() {
                    if st.dib.is_none() { st.render(); }
                    else if let Some(ref d) = st.dib { BitBlt(hdc, 0, 0, d.w as i32, d.h as i32, d.hdc, 0, 0, SRCCOPY); }
                }
                EndPaint(hwnd, &mut ps);
                0
            }
            WM_ACTIVATE => {
                if (wparam & 0xFFFF) == 0 {
                    close_now = true;
                }
                0
            }
            WM_MOUSEMOVE => {
                if let Ok(mut st) = c.try_borrow_mut() {
                    let lx = (lparam & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    st.hover_pos = Some((lx, ly));
                    if let Some(h) = st.hits.iter().find(|h| lx >= h.x && lx <= h.x + h.w && ly >= h.y && ly <= h.y + h.h) {
                        st.selected = h.idx;
                    }
                    st.render();
                }
                0
            }
            WM_LBUTTONDOWN => {
                if let Ok(st) = c.try_borrow() {
                    let lx = (lparam & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    if let Some(h) = st.hits.iter().find(|h| lx >= h.x && lx <= h.x + h.w && ly >= h.y && ly <= h.y + h.h) {
                        st.execute(h.idx);
                        close_now = true;
                    }
                }
                0
            }
            WM_KEYDOWN => {
                if let Ok(mut st) = c.try_borrow_mut() {
                    match wparam as u32 {
                        0x1B => close_now = true,
                        0x0D => { st.execute(st.selected); close_now = true; }
                        0x26 => { st.selected = st.selected.saturating_sub(1); st.render(); }
                        0x28 => {
                            if !st.items.is_empty() {
                                st.selected = (st.selected + 1).min(st.items.len() - 1);
                            }
                            st.render();
                        }
                        0x08 => { st.query.pop(); st.refresh(); st.render(); }
                        _ => {}
                    }
                }
                0
            }
            WM_CHAR => {
                if let Ok(mut st) = c.try_borrow_mut() {
                    if let Some(ch) = char::from_u32(wparam as u32) {
                        if !ch.is_control() {
                            st.query.push(ch);
                            st.refresh();
                            st.render();
                        }
                    }
                }
                0
            }
            WM_DESTROY => {
                win32_notch::register_launcher_hwnd(0);
                LAUNCHER_HWND.store(0, Ordering::SeqCst);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        };
        if close_now {
            DestroyWindow(hwnd);
        }
        ret
    }

    pub fn toggle_popup(core: Arc<AppCore>) {
        let existing = LAUNCHER_HWND.load(Ordering::SeqCst);
        if existing != 0 {
            unsafe { let _ = PostMessageW(existing as *mut c_void as HWND, 0x0010, 0, 0); }
            return;
        }
        let _ = std::thread::Builder::new().name("awaken-launcher".into()).spawn(move || unsafe {
            let hinst = GetModuleHandleW(ptr::null());
            let cls = win_sys::wide("AWAKEN_Launcher_Wnd");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: ptr::null_mut(),
                hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                hbrBackground: ptr::null_mut(),
                lpszMenuName: ptr::null(),
                lpszClassName: cls.as_ptr(),
                hIconSm: ptr::null_mut(),
            };
            RegisterClassExW(&wc);
            let mon = win_sys::resolve_target_monitor("cursor", None);
            let dpi = win_sys::monitor_dpi_scale(&mon, ptr::null_mut());
            let w_px = (LAUNCHER_W * dpi).round() as i32;
            let h_px = (LAUNCHER_H * dpi).round() as i32;
            let x = mon.left + (mon.width() - w_px) / 2;
            let y = mon.top + ((mon.height() - h_px) / 3).max(40);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                cls.as_ptr(),
                cls.as_ptr(),
                WS_POPUP,
                x, y, w_px, h_px,
                ptr::null_mut(), ptr::null_mut(), hinst, ptr::null(),
            );
            if hwnd.is_null() { return; }
            LAUNCHER_HWND.store(hwnd as isize, Ordering::SeqCst);
            win32_notch::register_launcher_hwnd(hwnd as isize);
            let is_dark = core.settings().theme_mode != "light";
            let apps = crate::file_index::scan_start_menu_apps();
            let mut st = State {
                core, apps, query: String::new(), items: Vec::new(), selected: 0,
                hover_pos: None, renderer: LauncherRenderer::new(), dib: None,
                hits: Vec::with_capacity(12), dpi, is_dark, hwnd,
            };
            st.refresh();
            let raw = Box::into_raw(Box::new(RefCell::new(st)));
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize);
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            (*raw).borrow_mut().render();
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(raw));
            LAUNCHER_HWND.store(0, Ordering::SeqCst);
        });
    }
}

#[cfg(windows)]
pub use host::toggle_popup;

#[cfg(target_os = "linux")]
pub use crate::linux_wayland::toggle_launcher as toggle_popup;

#[cfg(not(any(windows, target_os = "linux")))]
pub fn toggle_popup(_core: Arc<AppCore>) {}
