use crate::app_core::AppCore;
use crate::file_index::StartAppEntry;
use crate::gfx::{
    copy_premul_rgba_to_bgra, point_in, Canvas, FontBook, FontFace, IconKind, Rgba, ThemePalette,
};
use crate::taskbar_sys::AppBarRect;
use std::path::Path;
use std::sync::Arc;
use tiny_skia::Pixmap;

pub const START_W: f32 = 420.0;
pub const START_H: f32 = 520.0;
const ROW_H: f32 = 30.0;
const FOOTER_H: f32 = 48.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartMenuAction {
    OpenConsole,
    OpenExplorer,
    OpenLauncher,
    OpenSettings,
    LaunchApp(usize),
    JumpLetter(char),
    PowerLock,
    PowerSleep,
    PowerRestart,
    PowerShutdown,
}

#[derive(Clone, Debug)]
pub struct StartMenuHit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: StartMenuAction,
}

pub fn hit_test(hits: &[StartMenuHit], x: f32, y: f32) -> Option<StartMenuAction> {
    for h in hits.iter().rev() {
        if x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h {
            return Some(h.action.clone());
        }
    }
    None
}

pub struct StartMenuRenderer {
    fonts: FontBook,
    pixmap: Option<Pixmap>,
}

impl Default for StartMenuRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl StartMenuRenderer {
    pub fn new() -> Self {
        Self { fonts: FontBook::new(), pixmap: None }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_to_bgra(
        &mut self,
        query: &str,
        apps: &[StartAppEntry],
        scroll_y: f32,
        confirm_power: Option<&str>,
        hover_pos: Option<(f32, f32)>,
        is_dark: bool,
        dpi: f32,
        dst_bgra: &mut [u8],
        fb_w: u32,
        fb_h: u32,
        hits: &mut Vec<StartMenuHit>,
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

        // Virtualized scrollable app list rendered FIRST so scrolled rows clip cleanly behind top chrome & power footer.
        let list_y = 142.0;
        let list_h = START_H - list_y - FOOTER_H - 4.0;
        let tokens: Vec<String> = query.split_whitespace().map(|s| s.to_ascii_lowercase()).collect();
        let filtered: Vec<(usize, &StartAppEntry)> = apps
            .iter()
            .enumerate()
            .filter(|(_, a)| tokens.iter().all(|t| a.name_lower.contains(t)))
            .collect();

        if filtered.is_empty() {
            c.draw_text_centered(&mut self.fonts, "Aplikasi tidak ditemukan.", START_W * 0.5, list_y + 90.0, FontFace::InterMed, 11.5, pal.text_muted);
        } else {
            let start = (scroll_y / ROW_H).floor().max(0.0) as usize;
            let count = ((list_h / ROW_H).ceil() as usize) + 1;
            let end = (start + count).min(filtered.len());
            for row_i in start..end {
                let (orig_idx, app) = filtered[row_i];
                let ry = list_y + row_i as f32 * ROW_H - scroll_y;
                if ry + ROW_H < list_y || ry > list_y + list_h {
                    continue;
                }
                let hy0 = ry.max(list_y);
                let hy1 = (ry + ROW_H).min(list_y + list_h);
                let clamped_h = hy1 - hy0;
                let hov = clamped_h > 0.0 && point_in(hover_pos, 10.0, hy0, START_W - 20.0, clamped_h);
                if hov {
                    c.fill_rrect(10.0, ry + 1.0, START_W - 20.0, ROW_H - 2.0, 7.0, pal.surface_elevated);
                }
                let badge = app.name.chars().next().unwrap_or('A').to_uppercase().to_string();
                c.fill_rrect(18.0, ry + 5.0, 20.0, 20.0, 5.0, pal.surface);
                c.stroke_rrect(18.0, ry + 5.0, 20.0, 20.0, 5.0, 0.7, pal.border);
                c.draw_text_centered(&mut self.fonts, &badge, 28.0, ry + 18.5, FontFace::GeistSemi, 9.5, pal.text_primary);
                c.draw_text_ellipsized(&mut self.fonts, &app.name, 46.0, ry + 19.0, FontFace::InterMed, 11.5, START_W - 70.0, pal.text_primary);
                if clamped_h > 0.0 {
                    hits.push(StartMenuHit {
                        x: 10.0,
                        y: hy0,
                        w: START_W - 20.0,
                        h: clamped_h,
                        action: StartMenuAction::LaunchApp(orig_idx),
                    });
                }
            }
            let total_rows_h = filtered.len() as f32 * ROW_H;
            if total_rows_h > list_h {
                let track_x = START_W - 6.0;
                let track_y = list_y + 2.0;
                let track_h = (list_h - 4.0).max(16.0);
                let thumb_h = (track_h * (list_h / total_rows_h)).clamp(24.0, track_h);
                let max_s = (total_rows_h - list_h).max(1.0);
                let frac = (scroll_y / max_s).clamp(0.0, 1.0);
                let thumb_y = track_y + (track_h - thumb_h) * frac;
                c.fill_rrect(track_x, thumb_y, 3.0, thumb_h, 1.5, pal.border_strong.with_alpha(200));
            }
        }

        // Opaque top chrome covering any scrolled rows above `list_y`
        c.fill_rrect(0.0, 0.0, START_W, list_y, 0.0, bg);

        // Search box
        c.fill_rrect(14.0, 14.0, START_W - 28.0, 36.0, 9.0, pal.surface);
        c.stroke_rrect(14.0, 14.0, START_W - 28.0, 36.0, 9.0, 0.9, pal.border);
        c.draw_icon(IconKind::Search, 30.0, 32.0, 13.5, pal.text_muted);
        let q_disp = if query.is_empty() {
            "Cari aplikasi terpasang...".to_string()
        } else {
            format!("{query}|")
        };
        c.draw_text_ellipsized(
            &mut self.fonts,
            &q_disp,
            46.0,
            36.0,
            FontFace::InterReg,
            12.0,
            START_W - 72.0,
            if query.is_empty() { pal.text_muted } else { pal.text_primary },
        );

        // 4 Quick AWAKEN pills
        let qy = 62.0;
        let qw = (START_W - 28.0 - 18.0) / 4.0;
        for (i, (lbl, icon, act)) in [
            ("Console", IconKind::AwakenMark, StartMenuAction::OpenConsole),
            ("Explorer", IconKind::Folder, StartMenuAction::OpenExplorer),
            ("Launcher", IconKind::Search, StartMenuAction::OpenLauncher),
            ("Setelan", IconKind::Settings, StartMenuAction::OpenSettings),
        ]
        .into_iter()
        .enumerate()
        {
            let px = 14.0 + i as f32 * (qw + 6.0);
            let hov = point_in(hover_pos, px, qy, qw, 52.0);
            c.fill_rrect(px, qy, qw, 52.0, 9.0, if hov { pal.surface_elevated } else { pal.surface });
            c.stroke_rrect(px, qy, qw, 52.0, 9.0, 0.8, pal.border);
            c.draw_icon(icon, px + qw * 0.5, qy + 19.0, 15.0, pal.text_primary);
            c.draw_text_centered(&mut self.fonts, lbl, px + qw * 0.5, qy + 41.0, FontFace::InterMed, 9.8, pal.text_secondary);
            hits.push(StartMenuHit { x: px, y: qy, w: qw, h: 52.0, action: act });
        }

        // Section label + dynamic A-Z jump strip matching installed apps
        let sec_y = 132.0;
        c.draw_text(&mut self.fonts, "SEMUA APLIKASI", 16.0, sec_y, FontFace::InterSemi, 9.5, pal.text_muted);
        let mut letters: Vec<char> = Vec::new();
        for a in apps {
            if let Some(ch) = a.name.chars().next().map(|c| c.to_ascii_uppercase()) {
                if ch.is_ascii_alphanumeric() && !letters.contains(&ch) {
                    letters.push(ch);
                    if letters.len() >= 12 {
                        break;
                    }
                }
            }
        }
        let mut lx = START_W - 14.0 - letters.len() as f32 * 15.0;
        for ch in letters {
            let lhov = point_in(hover_pos, lx, sec_y - 10.0, 14.0, 14.0);
            c.draw_text_centered(
                &mut self.fonts,
                &ch.to_string(),
                lx + 7.0,
                sec_y,
                FontFace::GeistSemi,
                8.8,
                if lhov { pal.text_primary } else { pal.text_muted },
            );
            hits.push(StartMenuHit { x: lx, y: sec_y - 11.0, w: 14.0, h: 16.0, action: StartMenuAction::JumpLetter(ch) });
            lx += 15.0;
        }

        // Power Footer
        let fy = START_H - FOOTER_H;
        c.fill_rrect(1.0, fy, START_W - 2.0, FOOTER_H - 1.0, 0.0, pal.sidebar);
        c.draw_line(1.0, fy, START_W - 1.0, fy, 1.0, pal.border);
        c.draw_icon(IconKind::AwakenMark, 24.0, fy + FOOTER_H * 0.5, 13.0, pal.text_secondary);
        let footer_lbl = if let Some(c_kind) = confirm_power {
            format!("Klik lagi untuk {c_kind}")
        } else {
            format!("AWAKEN v{}", env!("CARGO_PKG_VERSION"))
        };
        c.draw_text(
            &mut self.fonts,
            &footer_lbl,
            38.0,
            fy + FOOTER_H * 0.5 + 4.0,
            FontFace::InterMed,
            10.8,
            if confirm_power.is_some() { pal.warning } else { pal.text_secondary },
        );

        let btns: [(IconKind, &str, StartMenuAction); 4] = [
            (IconKind::Lock, "lock", StartMenuAction::PowerLock),
            (IconKind::Sleep, "sleep", StartMenuAction::PowerSleep),
            (IconKind::Restart, "restart", StartMenuAction::PowerRestart),
            (IconKind::Power, "shutdown", StartMenuAction::PowerShutdown),
        ];
        let mut bx = START_W - 14.0 - 4.0 * 34.0;
        for (icon, tag, act) in btns {
            let active_confirm = confirm_power == Some(tag);
            let hov = point_in(hover_pos, bx, fy + 9.0, 30.0, 30.0);
            if active_confirm || hov {
                c.fill_rrect(bx, fy + 9.0, 30.0, 30.0, 7.0, if active_confirm { pal.danger.with_alpha(55) } else { pal.surface_elevated });
            }
            c.draw_icon(icon, bx + 15.0, fy + FOOTER_H * 0.5, 13.5, if active_confirm { pal.danger } else { pal.text_secondary });
            hits.push(StartMenuHit { x: bx, y: fy + 8.0, w: 30.0, h: 32.0, action: act });
            bx += 34.0;
        }

        // Stroke outer border last so top chrome & footer never paint over it.
        c.stroke_rrect(0.75, 0.75, START_W - 1.5, START_H - 1.5, 12.0, 1.2, pal.border_strong);

        copy_premul_rgba_to_bgra(pm.data(), dst_bgra);
        self.pixmap = Some(pm);
    }
}

pub fn render_start_menu_previews(out_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let mut renderer = StartMenuRenderer::new();
    let (fb_w, fb_h) = (START_W as u32, START_H as u32);
    let mut bgra = vec![0u8; (fb_w * fb_h * 4) as usize];
    let mut rgba = vec![0u8; bgra.len()];
    let mut hits = Vec::new();
    let apps: Vec<StartAppEntry> = [
        "Android Studio", "Calculator", "Discord", "Git Bash", "Google Chrome",
        "Notepad", "Obsidian", "PowerShell", "Spotify", "Visual Studio Code",
    ]
    .iter()
    .map(|n| StartAppEntry {
        name: (*n).into(),
        name_lower: n.to_ascii_lowercase(),
        target_path: Path::new(n).to_path_buf(),
    })
    .collect();
    for (is_dark, fname) in [(true, "start_menu_dark.png"), (false, "start_menu_light.png")] {
        renderer.render_to_bgra("", &apps, 0.0, None, None, is_dark, 1.0, &mut bgra, fb_w, fb_h, &mut hits);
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
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA,
        GetMessageW, GetWindowLongPtrW, IDC_ARROW, LoadCursorW, MSG, PostMessageW, PostQuitMessage,
        RegisterClassExW, SW_SHOW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow,
        TranslateMessage, WM_ACTIVATE, WM_CHAR, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN,
        WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WNDCLASSEXW, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST, WS_POPUP,
    };

    const WM_MOUSELEAVE: u32 = 0x02A3;
    static START_HWND: AtomicIsize = AtomicIsize::new(0);

    struct State {
        core: Arc<AppCore>,
        apps: Vec<StartAppEntry>,
        query: String,
        scroll_y: f32,
        confirm_power: Option<&'static str>,
        hover_pos: Option<(f32, f32)>,
        tracking_mouse: bool,
        renderer: StartMenuRenderer,
        dib: Option<win_sys::DibSurface>,
        hits: Vec<StartMenuHit>,
        dpi: f32,
        is_dark: bool,
        hwnd: HWND,
    }

    impl State {
        fn max_scroll(&self) -> f32 {
            let tokens: Vec<String> = self.query.split_whitespace().map(|s| s.to_ascii_lowercase()).collect();
            let count = self.apps.iter().filter(|a| tokens.iter().all(|t| a.name_lower.contains(t))).count();
            let list_h = START_H - 142.0 - FOOTER_H - 4.0;
            (count as f32 * ROW_H - list_h).max(0.0)
        }

        fn render(&mut self) {
            let fb_w = (START_W * self.dpi).round().max(64.0) as u32;
            let fb_h = (START_H * self.dpi).round().max(64.0) as u32;
            let need = self.dib.as_ref().map(|d| d.w != fb_w || d.h != fb_h).unwrap_or(true);
            if need {
                self.dib = unsafe { win_sys::DibSurface::new(fb_w, fb_h) };
            }
            let Some(dib) = self.dib.as_mut() else { return; };
            self.renderer.render_to_bgra(
                &self.query,
                &self.apps,
                self.scroll_y,
                self.confirm_power,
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
                    if !st.tracking_mouse {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        TrackMouseEvent(&mut tme);
                        st.tracking_mouse = true;
                    }
                    let lx = (lparam & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    st.hover_pos = Some((lx, ly));
                    st.render();
                }
                0
            }
            WM_MOUSELEAVE => {
                if let Ok(mut st) = c.try_borrow_mut() {
                    st.tracking_mouse = false;
                    st.hover_pos = None;
                    st.render();
                }
                0
            }
            WM_MOUSEWHEEL => {
                if let Ok(mut st) = c.try_borrow_mut() {
                    let delta = ((wparam >> 16) as i16) as f32;
                    let max_s = st.max_scroll();
                    st.scroll_y = (st.scroll_y - delta * 0.5).clamp(0.0, max_s);
                    st.render();
                }
                0
            }
            WM_LBUTTONDOWN => {
                if let Ok(mut st) = c.try_borrow_mut() {
                    let lx = (lparam & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    if let Some(act) = hit_test(&st.hits, lx, ly) {
                        match act {
                            StartMenuAction::OpenConsole => { crate::console_win::open_or_focus(st.core.clone(), None); close_now = true; }
                            StartMenuAction::OpenExplorer => { crate::explorer_win::open_or_focus(st.core.clone(), None); close_now = true; }
                            StartMenuAction::OpenLauncher => { crate::launcher::toggle_popup(st.core.clone()); close_now = true; }
                            StartMenuAction::OpenSettings => { crate::console_win::open_or_focus(st.core.clone(), Some(crate::events::ConsoleTab::Settings)); close_now = true; }
                            StartMenuAction::LaunchApp(i) => {
                                if let Some(app) = st.apps.get(i) {
                                    let _ = win_sys::shell_open(&app.target_path.to_string_lossy());
                                }
                                close_now = true;
                            }
                            StartMenuAction::JumpLetter(ch) => {
                                let target = ch.to_ascii_lowercase();
                                if let Some(pos) = st.apps.iter().position(|a| a.name_lower.starts_with(target)) {
                                    let max_s = st.max_scroll();
                                    st.scroll_y = (pos as f32 * ROW_H).clamp(0.0, max_s);
                                    st.query.clear();
                                }
                            }
                            StartMenuAction::PowerLock => { win_sys::lock_workstation(); close_now = true; }
                            StartMenuAction::PowerSleep => { win_sys::sleep_system(); close_now = true; }
                            StartMenuAction::PowerRestart => {
                                if st.confirm_power == Some("restart") {
                                    win_sys::restart_system();
                                    close_now = true;
                                } else {
                                    st.confirm_power = Some("restart");
                                }
                            }
                            StartMenuAction::PowerShutdown => {
                                if st.confirm_power == Some("shutdown") {
                                    win_sys::shutdown_system();
                                    close_now = true;
                                } else {
                                    st.confirm_power = Some("shutdown");
                                }
                            }
                        }
                        if !close_now {
                            st.render();
                        }
                    }
                }
                0
            }
            WM_KEYDOWN => {
                if let Ok(mut st) = c.try_borrow_mut() {
                    match wparam as u32 {
                        0x1B => close_now = true,
                        0x08 => { st.query.pop(); st.scroll_y = 0.0; st.render(); }
                        0x0D => {
                            if !st.query.trim().is_empty() {
                                let tokens: Vec<String> = st.query.split_whitespace().map(|s| s.to_ascii_lowercase()).collect();
                                if let Some(app) = st.apps.iter().find(|a| tokens.iter().all(|t| a.name_lower.contains(t))) {
                                    let _ = win_sys::shell_open(&app.target_path.to_string_lossy());
                                    close_now = true;
                                }
                            }
                        }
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
                            st.scroll_y = 0.0;
                            st.confirm_power = None;
                            st.render();
                        }
                    }
                }
                0
            }
            WM_DESTROY => {
                win32_notch::register_start_menu_hwnd(0);
                START_HWND.store(0, Ordering::SeqCst);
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

    pub fn toggle_popup(core: Arc<AppCore>, taskbar_rect: AppBarRect) {
        let existing = START_HWND.load(Ordering::SeqCst);
        if existing != 0 {
            unsafe { let _ = PostMessageW(existing as *mut c_void as HWND, 0x0010, 0, 0); }
            return;
        }
        let _ = std::thread::Builder::new().name("awaken-start-menu".into()).spawn(move || unsafe {
            let hinst = GetModuleHandleW(ptr::null());
            let cls = win_sys::wide("AWAKEN_StartMenu_Wnd");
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
            let mon = win_sys::resolve_target_monitor(&core.settings().monitor_mode, None);
            let dpi = win_sys::monitor_dpi_scale(&mon, ptr::null_mut());
            let w_px = (START_W * dpi).round() as i32;
            let h_px = (START_H * dpi).round() as i32;
            let x = taskbar_rect.left + 8;
            let y = (taskbar_rect.top - h_px - 8).max(mon.top + 8);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                cls.as_ptr(),
                cls.as_ptr(),
                WS_POPUP,
                x, y, w_px, h_px,
                ptr::null_mut(), ptr::null_mut(), hinst, ptr::null(),
            );
            if hwnd.is_null() { return; }
            START_HWND.store(hwnd as isize, Ordering::SeqCst);
            win32_notch::register_start_menu_hwnd(hwnd as isize);
            let is_dark = core.settings().theme_mode != "light";
            let apps = crate::file_index::scan_start_menu_apps();
            let st = State {
                core, apps, query: String::new(), scroll_y: 0.0, confirm_power: None,
                hover_pos: None, tracking_mouse: false, renderer: StartMenuRenderer::new(), dib: None,
                hits: Vec::with_capacity(48), dpi, is_dark, hwnd,
            };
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
            START_HWND.store(0, Ordering::SeqCst);
        });
    }
}

#[cfg(windows)]
pub use host::toggle_popup;

#[cfg(target_os = "linux")]
pub fn toggle_popup(core: Arc<AppCore>, _taskbar_rect: AppBarRect) {
    crate::linux_wayland::toggle_start_menu(core);
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn toggle_popup(_core: Arc<AppCore>, _taskbar_rect: AppBarRect) {}
