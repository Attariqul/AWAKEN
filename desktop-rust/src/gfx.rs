use crate::win_sys;
use chrono::{Datelike, Local, Timelike};
use fontdue::{Font, FontSettings};
use qrcode::{Color as QrColor, QrCode};
use std::collections::HashMap;
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

static INTER_REG: &[u8] = include_bytes!("../assets/Inter-Regular.ttf");
static INTER_MED: &[u8] = include_bytes!("../assets/Inter-Medium.ttf");
static INTER_SEMI: &[u8] = include_bytes!("../assets/Inter-SemiBold.ttf");
static INTER_BOLD: &[u8] = include_bytes!("../assets/Inter-Bold.ttf");
static GEIST_REG: &[u8] = include_bytes!("../assets/Geist-Regular.ttf");
static GEIST_SEMI: &[u8] = include_bytes!("../assets/Geist-SemiBold.ttf");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn hex(v: u32, a: u8) -> Self {
        Self {
            r: ((v >> 16) & 0xFF) as u8,
            g: ((v >> 8) & 0xFF) as u8,
            b: (v & 0xFF) as u8,
            a,
        }
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    pub fn mul_alpha(self, factor: f32) -> Self {
        Self {
            a: ((self.a as f32) * factor.clamp(0.0, 1.0)).round() as u8,
            ..self
        }
    }

    pub fn to_skia(self) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba8(self.r, self.g, self.b, self.a)
    }

    pub fn to_paint(self) -> Paint<'static> {
        let mut p = Paint::default();
        p.set_color(self.to_skia());
        p.anti_alias = true;
        p
    }
}

/// Relative luminance per WCAG 2.x (sRGB linearization).
#[cfg(test)]
pub fn relative_luminance(c: Rgba) -> f32 {
    fn channel(v: u8) -> f32 {
        let s = v as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
}

/// Contrast ratio between two opaque colors per WCAG 2.x (`1.0..=21.0`).
#[cfg(test)]
pub fn contrast_ratio(a: Rgba, b: Rgba) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[derive(Clone, Copy, Debug)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub canvas: Rgba,
    pub surface: Rgba,
    pub surface_elevated: Rgba,
    pub surface_subtle: Rgba,
    pub border: Rgba,
    pub border_strong: Rgba,
    pub primary: Rgba,
    pub primary_soft: Rgba,
    pub accent: Rgba,
    pub accent_soft: Rgba,
    pub warning: Rgba,
    pub danger: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub sidebar: Rgba,
    pub notch_bg: Rgba,
    pub notch_border: Rgba,
}

impl ThemePalette {
    pub const fn dark() -> Self {
        Self {
            is_dark: true,
            canvas: Rgba::hex(0x0E0E11, 255),
            surface: Rgba::hex(0x141417, 255),
            surface_elevated: Rgba::hex(0x1E1E23, 255),
            surface_subtle: Rgba::hex(0x1A1A1E, 255),
            border: Rgba::hex(0x232328, 255),
            border_strong: Rgba::hex(0x32323A, 255),
            primary: Rgba::hex(0xFAFAFA, 255),
            primary_soft: Rgba::hex(0x232328, 255),
            accent: Rgba::hex(0x22C55E, 255),
            accent_soft: Rgba::hex(0x0E2419, 255),
            warning: Rgba::hex(0xF59E0B, 255),
            danger: Rgba::hex(0xF87171, 255),
            text_primary: Rgba::hex(0xFAFAFA, 255),
            text_secondary: Rgba::hex(0xB4B4BC, 255),
            text_muted: Rgba::hex(0x91919B, 255),
            sidebar: Rgba::hex(0x09090B, 255),
            notch_bg: Rgba::hex(0x09090B, 250),
            notch_border: Rgba::hex(0x26262C, 220),
        }
    }

    pub const fn light() -> Self {
        Self {
            is_dark: false,
            canvas: Rgba::hex(0xFAFAFA, 255),
            surface: Rgba::hex(0xFFFFFF, 255),
            surface_elevated: Rgba::hex(0xF4F4F5, 255),
            surface_subtle: Rgba::hex(0xEFEFF1, 255),
            border: Rgba::hex(0xE4E4E7, 255),
            border_strong: Rgba::hex(0xD4D4D8, 255),
            primary: Rgba::hex(0x09090B, 255),
            primary_soft: Rgba::hex(0xE4E4E7, 255),
            accent: Rgba::hex(0x146C34, 255),
            accent_soft: Rgba::hex(0xDCFCE7, 255),
            warning: Rgba::hex(0x9A4507, 255),
            danger: Rgba::hex(0xB91C1C, 255),
            text_primary: Rgba::hex(0x09090B, 255),
            text_secondary: Rgba::hex(0x3F3F46, 255),
            text_muted: Rgba::hex(0x5A5A64, 255),
            sidebar: Rgba::hex(0xF4F4F5, 255),
            notch_bg: Rgba::hex(0x09090B, 248),
            notch_border: Rgba::hex(0x27272A, 210),
        }
    }

    pub fn from_mode(mode: &str) -> Self {
        if mode.eq_ignore_ascii_case("light") {
            Self::light()
        } else {
            Self::dark()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontFace {
    InterReg,
    InterMed,
    InterSemi,
    InterBold,
    GeistReg,
    GeistSemi,
}

impl FontFace {
    fn weight(self) -> u16 {
        match self {
            FontFace::InterReg | FontFace::GeistReg => 400,
            FontFace::InterMed => 500,
            FontFace::InterSemi | FontFace::GeistSemi => 600,
            FontFace::InterBold => 700,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct GlyphKey {
    face: FontFace,
    px_x2: u16,
    ch: char,
}

struct CachedGlyph {
    xmin: i32,
    ymin: i32,
    width: usize,
    height: usize,
    advance: f32,
    bitmap: Vec<u8>,
}

pub struct FontBook {
    inter_reg: Font,
    inter_med: Font,
    inter_semi: Font,
    inter_bold: Font,
    geist_reg: Font,
    geist_semi: Font,
    cache: HashMap<GlyphKey, CachedGlyph>,
}

impl Default for FontBook {
    fn default() -> Self {
        Self::new()
    }
}

impl FontBook {
    pub fn new() -> Self {
        let s = FontSettings::default();
        Self {
            inter_reg: Font::from_bytes(INTER_REG, s).expect("Inter-Regular.ttf"),
            inter_med: Font::from_bytes(INTER_MED, s).expect("Inter-Medium.ttf"),
            inter_semi: Font::from_bytes(INTER_SEMI, s).expect("Inter-SemiBold.ttf"),
            inter_bold: Font::from_bytes(INTER_BOLD, s).expect("Inter-Bold.ttf"),
            geist_reg: Font::from_bytes(GEIST_REG, s).expect("Geist-Regular.ttf"),
            geist_semi: Font::from_bytes(GEIST_SEMI, s).expect("Geist-SemiBold.ttf"),
            cache: HashMap::with_capacity(512),
        }
    }

    fn font(&self, face: FontFace) -> &Font {
        match face {
            FontFace::InterReg => &self.inter_reg,
            FontFace::InterMed => &self.inter_med,
            FontFace::InterSemi => &self.inter_semi,
            FontFace::InterBold => &self.inter_bold,
            FontFace::GeistReg => &self.geist_reg,
            FontFace::GeistSemi => &self.geist_semi,
        }
    }

    pub fn clear_cache(&mut self) {
        self.cache.clear();
        self.cache.shrink_to(256);
    }

    fn glyph(&mut self, face: FontFace, px: f32, ch: char) -> &CachedGlyph {
        let px_x2 = (px * 2.0).round().clamp(12.0, 160.0) as u16;
        let key = GlyphKey { face, px_x2, ch };
        if self.cache.len() > 2048 {
            self.cache.clear();
        }
        if !self.cache.contains_key(&key) {
            let real_px = px_x2 as f32 / 2.0;
            let font = self.font(face);
            let idx = font.lookup_glyph_index(ch);
            let cached = if idx != 0 || ch == ' ' {
                let (m, bmp) = font.rasterize(ch, real_px);
                CachedGlyph {
                    xmin: m.xmin,
                    ymin: m.ymin,
                    width: m.width,
                    height: m.height,
                    advance: m.advance_width,
                    bitmap: bmp,
                }
            } else if let Some(sg) = win_sys::rasterize_system_glyph(ch, real_px, face.weight()) {
                CachedGlyph {
                    xmin: sg.xmin,
                    ymin: sg.ymin,
                    width: sg.width,
                    height: sg.height,
                    advance: sg.advance_width,
                    bitmap: sg.bitmap,
                }
            } else {
                let (m, bmp) = font.rasterize('?', real_px);
                CachedGlyph {
                    xmin: m.xmin,
                    ymin: m.ymin,
                    width: m.width,
                    height: m.height,
                    advance: m.advance_width,
                    bitmap: bmp,
                }
            };
            self.cache.insert(key, cached);
        }
        self.cache.get(&key).unwrap()
    }

    pub fn measure(&mut self, text: &str, face: FontFace, px: f32) -> f32 {
        let mut w = 0.0f32;
        for ch in text.chars() {
            w += self.glyph(face, px, ch).advance;
        }
        w
    }

    pub fn ellipsis(&mut self, text: &str, face: FontFace, px: f32, max_w: f32) -> String {
        if max_w <= 6.0 || text.is_empty() {
            return String::new();
        }
        if self.measure(text, face, px) <= max_w {
            return text.to_string();
        }
        let ell = "...";
        let ell_w = self.measure(ell, face, px);
        if ell_w >= max_w {
            return String::new();
        }
        let mut out = String::new();
        let mut used = 0.0f32;
        for ch in text.chars() {
            let adv = self.glyph(face, px, ch).advance;
            if used + adv + ell_w > max_w {
                break;
            }
            out.push(ch);
            used += adv;
        }
        out.trim_end().to_string() + ell
    }
}

#[derive(Clone, Copy, Debug)]
pub enum IconKind {
    Mic,
    MicOff,
    Camera,
    Bell,
    Wallet,
    Flame,
    Alarm,
    Calendar,
    Cpu,
    Wifi,
    Settings,
    Expand,
    Close,
    Check,
    Refresh,
    Plus,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    Download,
    Lock,
    Music,
    Play,
    Pause,
    SkipPrev,
    SkipNext,
    Volume,
    VolumeMute,
    Brightness,
    Battery,
    Bolt,
    Bluetooth,
    Speaker,
    Sleep,
    Restart,
    Power,
    Translate,
    AwakenMark,
    LyricsBubble,
    Minus,
    MoreDots,
    SwitchArrows,
    Search,
    InfoCircle,
    GridDashboard,
    SidebarToggle,
    Folder,
    Drive,
    FileGeneric,
    FileCode,
    FileImage,
    FileAudio,
    FileArchive,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    Pin,
    TaskbarLayout,
    Trash,
    Terminal,
    Copy,
    Eject,
    SplitView,
    FilePlus,
    WifiOff,
    Maximize,
}

pub fn point_in(pt: Option<(f32, f32)>, x: f32, y: f32, w: f32, h: f32) -> bool {
    match pt {
        Some((px, py)) => px >= x && px <= x + w && py >= y && py <= y + h,
        None => false,
    }
}

pub fn rrect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let rr = r.max(0.0).min(w * 0.5).min(h * 0.5);
    let mut pb = PathBuilder::new();
    if rr < 0.25 {
        pb.push_rect(Rect::from_xywh(x, y, w, h)?);
        return pb.finish();
    }
    let k = rr * 0.552_284_8;
    let x1 = x + w;
    let y1 = y + h;
    pb.move_to(x + rr, y);
    pb.line_to(x1 - rr, y);
    pb.cubic_to(x1 - rr + k, y, x1, y + rr - k, x1, y + rr);
    pb.line_to(x1, y1 - rr);
    pb.cubic_to(x1, y1 - rr + k, x1 - rr + k, y1, x1 - rr, y1);
    pb.line_to(x + rr, y1);
    pb.cubic_to(x + rr - k, y1, x, y1 - rr + k, x, y1 - rr);
    pb.line_to(x, y + rr);
    pb.cubic_to(x, y + rr - k, x + rr - k, y, x + rr, y);
    pb.close();
    pb.finish()
}

pub fn notch_ear_path(x: f32, w: f32, h: f32, bottom_r: f32, ear: f32) -> Option<Path> {
    if w <= 2.0 || h <= 2.0 {
        return None;
    }
    let e = ear.max(0.0).min(h * 0.65);
    let br = bottom_r.max(0.0).min(w * 0.5).min(h);
    let k = br * 0.552_284_8;
    let ek = e * 0.58;
    let x1 = x + w;
    let mut pb = PathBuilder::new();
    // Flush top edge spanning left ear -> right ear
    pb.move_to(x - e, 0.0);
    pb.cubic_to(x - e + ek, 0.0, x, e * 0.35, x, e);
    pb.line_to(x, h - br);
    pb.cubic_to(x, h - br + k, x + br - k, h, x + br, h);
    pb.line_to(x1 - br, h);
    pb.cubic_to(x1 - br + k, h, x1, h - br + k, x1, h - br);
    pb.line_to(x1, e);
    pb.cubic_to(x1, e * 0.35, x1 + e - ek, 0.0, x1 + e, 0.0);
    pb.close();
    pb.finish()
}

pub fn provider_color(provider: &str) -> Rgba {
    match provider {
        "openrouter" => Rgba::hex(0x818CF8, 255),
        "deepseek" => Rgba::hex(0x38BDF8, 255),
        "openai_admin" => Rgba::hex(0x34D399, 255),
        "anthropic_admin" => Rgba::hex(0xFBBF24, 255),
        "groq" => Rgba::hex(0xFB923C, 255),
        "gemini" => Rgba::hex(0x60A5FA, 255),
        _ => Rgba::hex(0x94A3B8, 255),
    }
}

pub fn provider_short_label(provider: &str) -> &'static str {
    match provider {
        "openrouter" => "OpenRouter",
        "deepseek" => "DeepSeek",
        "openai_admin" => "OpenAI",
        "anthropic_admin" => "Anthropic",
        "groq" => "Groq",
        "gemini" => "Gemini",
        _ => "AI",
    }
}

pub struct Canvas<'a> {
    pub pm: &'a mut Pixmap,
    pub scale: f32,
    pub alpha_mul: f32,
}

impl<'a> Canvas<'a> {
    pub fn new(pm: &'a mut Pixmap, scale: f32) -> Self {
        Self {
            pm,
            scale: scale.clamp(1.0, 3.0),
            alpha_mul: 1.0,
        }
    }

    pub fn set_alpha_mul(&mut self, alpha: f32) {
        self.alpha_mul = alpha.clamp(0.0, 1.0);
    }

    #[inline]
    fn apply_alpha(&self, color: Rgba) -> Rgba {
        if self.alpha_mul >= 0.999 {
            color
        } else {
            color.mul_alpha(self.alpha_mul)
        }
    }

    pub fn fill_all(&mut self, color: Rgba) {
        self.pm.fill(color.to_skia());
    }

    pub fn fill_rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgba) {
        let color = self.apply_alpha(color);
        if color.a == 0 {
            return;
        }
        let s = self.scale;
        if let Some(path) = rrect_path(x * s, y * s, w * s, h * s, r * s) {
            self.pm.fill_path(&path, &color.to_paint(), FillRule::Winding, Transform::identity(), None);
        }
    }

    pub fn stroke_rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, stroke_w: f32, color: Rgba) {
        let color = self.apply_alpha(color);
        if color.a == 0 {
            return;
        }
        let s = self.scale;
        if let Some(path) = rrect_path(x * s, y * s, w * s, h * s, r * s) {
            let stroke = Stroke {
                width: (stroke_w * s).max(0.75),
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            self.pm.stroke_path(&path, &color.to_paint(), &stroke, Transform::identity(), None);
        }
    }

    pub fn fill_notch(&mut self, x: f32, w: f32, h: f32, r: f32, ear: f32, color: Rgba) {
        let color = self.apply_alpha(color);
        if color.a == 0 {
            return;
        }
        let s = self.scale;
        if let Some(path) = notch_ear_path(x * s, w * s, h * s, r * s, ear * s) {
            self.pm.fill_path(&path, &color.to_paint(), FillRule::Winding, Transform::identity(), None);
        }
    }

    pub fn stroke_notch(&mut self, x: f32, w: f32, h: f32, r: f32, ear: f32, stroke_w: f32, color: Rgba) {
        let color = self.apply_alpha(color);
        if color.a == 0 {
            return;
        }
        let s = self.scale;
        if let Some(path) = notch_ear_path(x * s, w * s, h * s, r * s, ear * s) {
            let stroke = Stroke {
                width: (stroke_w * s).max(0.75),
                ..Default::default()
            };
            self.pm.stroke_path(&path, &color.to_paint(), &stroke, Transform::identity(), None);
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, color: Rgba) {
        let color = self.apply_alpha(color);
        if r <= 0.1 || color.a == 0 {
            return;
        }
        let s = self.scale;
        if let Some(path) = PathBuilder::from_circle(cx * s, cy * s, r * s) {
            self.pm.fill_path(&path, &color.to_paint(), FillRule::Winding, Transform::identity(), None);
        }
    }

    pub fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32, stroke_w: f32, color: Rgba) {
        let color = self.apply_alpha(color);
        if r <= 0.1 || color.a == 0 {
            return;
        }
        let s = self.scale;
        if let Some(path) = PathBuilder::from_circle(cx * s, cy * s, r * s) {
            let stroke = Stroke {
                width: (stroke_w * s).max(0.75),
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            self.pm.stroke_path(&path, &color.to_paint(), &stroke, Transform::identity(), None);
        }
    }

    pub fn stroke_path_round(&mut self, path: &Path, stroke_w: f32, color: Rgba) {
        let color = self.apply_alpha(color);
        if color.a == 0 {
            return;
        }
        let stroke = Stroke {
            width: (stroke_w * self.scale).max(0.9),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        self.pm
            .stroke_path(path, &color.to_paint(), &stroke, Transform::identity(), None);
    }

    pub fn fill_and_round_path(&mut self, path: &Path, round_w: f32, color: Rgba) {
        let fill_col = self.apply_alpha(color);
        if fill_col.a == 0 {
            return;
        }
        let paint = fill_col.to_paint();
        self.pm
            .fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
        self.stroke_path_round(path, round_w, color);
    }

    pub fn draw_toggle_switch_animated(&mut self, x: f32, y: f32, pos: f32, pal: &ThemePalette) {
        let p = pos.clamp(0.0, 1.0);
        let is_dark = pal.canvas.r < 128;
        let off_track = if is_dark {
            Rgba::hex(0x2A2A31, 255)
        } else {
            Rgba::hex(0xD4D4D8, 255)
        };
        let on_track = if is_dark {
            Rgba::hex(0x22C55E, 255)
        } else {
            Rgba::hex(0x09090B, 255)
        };
        let track = crate::anim::lerp_rgba(off_track, on_track, p);
        let knob = Rgba::hex(0xFFFFFF, 255);
        self.fill_rrect(x, y, 38.0, 22.0, 11.0, track);
        let kx = x + 2.0 + 16.0 * p;
        let stretch = (p * (1.0 - p) * 4.0) * 3.0;
        let knob_x = (kx + 0.8 - stretch * 0.5).clamp(x + 2.0, x + 38.0 - 2.0 - (16.4 + stretch));
        self.fill_rrect(knob_x, y + 2.8, 16.4 + stretch, 16.4, 8.2, knob);
    }

    pub fn fill_vertical_gradient_path(
        &mut self,
        path: &Path,
        top_y: f32,
        bottom_y: f32,
        top_col: Rgba,
        bottom_col: Rgba,
    ) {
        let top_col = self.apply_alpha(top_col);
        let bottom_col = self.apply_alpha(bottom_col);
        let s = self.scale;
        let Some(shader) = tiny_skia::LinearGradient::new(
            tiny_skia::Point::from_xy(0.0, top_y * s),
            tiny_skia::Point::from_xy(0.0, bottom_y * s),
            vec![
                tiny_skia::GradientStop::new(0.0, top_col.to_skia()),
                tiny_skia::GradientStop::new(1.0, bottom_col.to_skia()),
            ],
            tiny_skia::SpreadMode::Pad,
            Transform::identity(),
        ) else {
            return;
        };
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Default::default()
        };
        self.pm
            .fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    /// Right-aligned circular emerald/red arrow badge + colored label (mirrors reference dashboard KPI chips).
    pub fn draw_delta_badge(
        &mut self,
        fonts: &mut FontBook,
        right_x: f32,
        cy: f32,
        label: &str,
        positive: bool,
    ) {
        let col = if positive {
            Rgba::hex(0x22C55E, 255)
        } else {
            Rgba::hex(0xEF4444, 255)
        };
        let tw = fonts.measure(label, FontFace::InterSemi, 10.5);
        let lx = right_x - tw;
        let cx = lx - 10.5;
        self.fill_circle(cx, cy, 6.0, col);
        let arrow_col = Rgba::hex(0x09090B, 255);
        self.draw_line(cx, cy - 2.6, cx, cy + 2.6, 1.35, arrow_col);
        if positive {
            self.draw_line(cx - 2.2, cy - 0.6, cx, cy - 2.8, 1.35, arrow_col);
            self.draw_line(cx + 2.2, cy - 0.6, cx, cy - 2.8, 1.35, arrow_col);
        } else {
            self.draw_line(cx - 2.2, cy + 0.6, cx, cy + 2.8, 1.35, arrow_col);
            self.draw_line(cx + 2.2, cy + 0.6, cx, cy + 2.8, 1.35, arrow_col);
        }
        self.draw_text(fonts, label, lx, cy + 3.6, FontFace::InterSemi, 10.5, col);
    }

    /// 6-bar rounded mint/teal waveform equalizer driven by normalized per-bar levels (0..=1).
    pub fn draw_waveform_6_bars(&mut self, x: f32, cy: f32, levels: &[f32; 6], sc: f32) {
        let pitch = 3.8 * sc;
        let bw = (2.1 * sc).max(1.6);
        let accent = (94.0f32, 234.0f32, 212.0f32); // #5EEAD4 mint/teal
        for (i, &lvl) in levels.iter().enumerate() {
            let bh = (2.8 + 13.0 * lvl.clamp(0.0, 1.0)) * sc;
            let t = i as f32 / 5.0;
            let r = (accent.0 * (1.0 - 0.14 * t) + 255.0 * 0.14 * t).min(255.0) as u8;
            let g = (accent.1 * (0.88 + 0.12 * t)).min(255.0) as u8;
            let b = (accent.2 * (1.0 - 0.16 * (1.0 - t)) + 230.0 * 0.16 * (1.0 - t)).min(255.0) as u8;
            self.fill_rrect(x + (i as f32) * pitch, cy - bh * 0.5, bw, bh, bw * 0.5, Rgba::new(r, g, b, 248));
        }
    }

    pub fn draw_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, color: Rgba) {
        let color = self.apply_alpha(color);
        if color.a == 0 {
            return;
        }
        let s = self.scale;
        let mut pb = PathBuilder::new();
        pb.move_to(x0 * s, y0 * s);
        pb.line_to(x1 * s, y1 * s);
        if let Some(path) = pb.finish() {
            let stroke = Stroke {
                width: (w * s).max(0.75),
                line_cap: LineCap::Round,
                ..Default::default()
            };
            self.pm.stroke_path(&path, &color.to_paint(), &stroke, Transform::identity(), None);
        }
    }

    pub fn fill_arc_ring(
        &mut self,
        cx: f32,
        cy: f32,
        r_mid: f32,
        thickness: f32,
        start_rad: f32,
        end_rad: f32,
        color: Rgba,
    ) {
        let color = self.apply_alpha(color);
        let span = end_rad - start_rad;
        if span <= 0.005 || r_mid <= 1.0 || color.a == 0 {
            return;
        }
        let s = self.scale;
        let steps = ((span * 24.0).ceil() as usize).max(6);
        let mut pb = PathBuilder::new();
        for i in 0..=steps {
            let a = start_rad + span * (i as f32 / steps as f32);
            let px = (cx + a.cos() * r_mid) * s;
            let py = (cy + a.sin() * r_mid) * s;
            if i == 0 {
                pb.move_to(px, py);
            } else {
                pb.line_to(px, py);
            }
        }
        if let Some(path) = pb.finish() {
            let stroke = Stroke {
                width: (thickness * s).max(1.0),
                line_cap: LineCap::Butt,
                ..Default::default()
            };
            self.pm.stroke_path(&path, &color.to_paint(), &stroke, Transform::identity(), None);
        }
    }

    pub fn draw_polyline_area(
        &mut self,
        pts: &[(f32, f32)],
        base_y: f32,
        line_color: Rgba,
        fill_color: Rgba,
        stroke_w: f32,
    ) {
        if pts.len() < 2 {
            return;
        }
        let line_color = self.apply_alpha(line_color);
        let fill_color = self.apply_alpha(fill_color);
        let s = self.scale;
        let mut area = PathBuilder::new();
        area.move_to(pts[0].0 * s, base_y * s);
        for &(x, y) in pts {
            area.line_to(x * s, y * s);
        }
        area.line_to(pts.last().unwrap().0 * s, base_y * s);
        area.close();
        if let Some(p) = area.finish() {
            self.pm.fill_path(&p, &fill_color.to_paint(), FillRule::Winding, Transform::identity(), None);
        }

        let mut line = PathBuilder::new();
        for (i, &(x, y)) in pts.iter().enumerate() {
            if i == 0 {
                line.move_to(x * s, y * s);
            } else {
                line.line_to(x * s, y * s);
            }
        }
        if let Some(p) = line.finish() {
            let stroke = Stroke {
                width: (stroke_w * s).max(1.0),
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            self.pm.stroke_path(&p, &line_color.to_paint(), &stroke, Transform::identity(), None);
        }
    }

    fn glyph_coverage_lut(fg_luma: u32, real_px: f32) -> &'static [u8; 256] {
        use std::sync::OnceLock;
        static LIGHT_ON_DARK_SMALL: OnceLock<[u8; 256]> = OnceLock::new();
        static LIGHT_ON_DARK_LARGE: OnceLock<[u8; 256]> = OnceLock::new();
        static DARK_ON_LIGHT: OnceLock<[u8; 256]> = OnceLock::new();

        fn build_lut(gamma_inv: f32, smooth_mix: f32) -> [u8; 256] {
            let mut lut = [0u8; 256];
            for (i, out) in lut.iter_mut().enumerate() {
                let t = i as f32 / 255.0;
                let g = t.powf(gamma_inv);
                let s = g * g * (3.0 - 2.0 * g);
                *out = ((g * (1.0 - smooth_mix) + s * smooth_mix) * 255.0)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
            lut
        }

        if fg_luma >= 128 {
            if real_px <= 16.5 {
                LIGHT_ON_DARK_SMALL.get_or_init(|| build_lut(1.0 / 1.65, 0.28))
            } else {
                LIGHT_ON_DARK_LARGE.get_or_init(|| build_lut(1.0 / 1.35, 0.20))
            }
        } else {
            DARK_ON_LIGHT.get_or_init(|| build_lut(1.0 / 1.08, 0.22))
        }
    }

    pub fn draw_text(&mut self, fonts: &mut FontBook, text: &str, x: f32, y_baseline: f32, face: FontFace, px: f32, color: Rgba) {
        let color = self.apply_alpha(color);
        if text.is_empty() || color.a == 0 {
            return;
        }
        let s = self.scale;
        let real_px = px * s;
        let mut cursor_x = (x * s).round();
        let base_y = (y_baseline * s).round();
        let fb_w = self.pm.width() as i32;
        let fb_h = self.pm.height() as i32;
        let pixels = self.pm.data_mut();

        let src_a_norm = color.a as u32;
        let cr = color.r as u32;
        let cg = color.g as u32;
        let cb = color.b as u32;
        let fg_luma = (cr * 77 + cg * 150 + cb * 29) >> 8;
        let cov_lut = Self::glyph_coverage_lut(fg_luma, real_px);

        for ch in text.chars() {
            let g = fonts.glyph(face, real_px, ch);
            let gx = cursor_x.round() as i32 + g.xmin;
            let gy = base_y.round() as i32 - g.height as i32 - g.ymin;
            if g.width > 0 && g.height > 0 && g.bitmap.len() >= g.width.saturating_mul(g.height) {
                for row in 0..g.height {
                    let dy = gy + row as i32;
                    if dy < 0 || dy >= fb_h {
                        continue;
                    }
                    let row_off = row * g.width;
                    let dst_row = (dy * fb_w) as usize;
                    for col in 0..g.width {
                        let dx = gx + col as i32;
                        if dx < 0 || dx >= fb_w {
                            continue;
                        }
                        let cov = cov_lut[g.bitmap[row_off + col] as usize] as u32;
                        if cov == 0 {
                            continue;
                        }
                        let sa = (cov * src_a_norm + 127) / 255;
                        if sa == 0 {
                            continue;
                        }
                        let inv_a = 255 - sa;
                        let di = (dst_row + dx as usize) * 4;
                        let sr = (cr * sa + 127) / 255;
                        let sg = (cg * sa + 127) / 255;
                        let sb = (cb * sa + 127) / 255;
                        // tiny-skia Pixmap stores premultiplied RGBA
                        pixels[di] = (sr + (pixels[di] as u32 * inv_a + 127) / 255).min(255) as u8;
                        pixels[di + 1] = (sg + (pixels[di + 1] as u32 * inv_a + 127) / 255).min(255) as u8;
                        pixels[di + 2] = (sb + (pixels[di + 2] as u32 * inv_a + 127) / 255).min(255) as u8;
                        pixels[di + 3] = (sa + (pixels[di + 3] as u32 * inv_a + 127) / 255).min(255) as u8;
                    }
                }
            }
            cursor_x += g.advance;
        }
    }

    pub fn draw_text_ellipsized(
        &mut self,
        fonts: &mut FontBook,
        text: &str,
        x: f32,
        y_baseline: f32,
        face: FontFace,
        px: f32,
        max_w: f32,
        color: Rgba,
    ) {
        let fitted = fonts.ellipsis(text, face, px, max_w);
        self.draw_text(fonts, &fitted, x, y_baseline, face, px, color);
    }

    /// Single-pass glyph-by-glyph karaoke text render: bright sung prefix, soft bridge glyph,
    /// muted upcoming suffix — zero ghosting or double overdraw.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_karaoke_text_ellipsized(
        &mut self,
        fonts: &mut FontBook,
        text: &str,
        x: f32,
        y_baseline: f32,
        face: FontFace,
        px: f32,
        max_w: f32,
        progress: f32,
        bright: Rgba,
        mid: Rgba,
        dim: Rgba,
    ) {
        let bright = self.apply_alpha(bright);
        let mid = self.apply_alpha(mid);
        let dim = self.apply_alpha(dim);
        let fitted = fonts.ellipsis(text, face, px, max_w);
        if fitted.is_empty() || (bright.a == 0 && mid.a == 0 && dim.a == 0) {
            return;
        }
        let s = self.scale;
        let real_px = px * s;
        let total_w = fonts.measure(&fitted, face, px) * s;
        let cut_x = x * s + total_w * progress.clamp(0.0, 1.0);
        let feather = (real_px * 0.65).max(4.0);
        let mut cursor_x = (x * s).round();
        let base_y = (y_baseline * s).round();
        let fb_w = self.pm.width() as i32;
        let fb_h = self.pm.height() as i32;
        let pixels = self.pm.data_mut();

        for ch in fitted.chars() {
            let g = fonts.glyph(face, real_px, ch);
            let center_x = cursor_x + g.advance * 0.5;
            let color = if center_x <= cut_x - feather * 0.5 {
                bright
            } else if center_x <= cut_x + feather * 0.5 {
                mid
            } else {
                dim
            };
            let src_a_norm = color.a as u32;
            let cr = color.r as u32;
            let cg = color.g as u32;
            let cb = color.b as u32;
            let fg_luma = (cr * 77 + cg * 150 + cb * 29) >> 8;
            let cov_lut = Self::glyph_coverage_lut(fg_luma, real_px);
            let gx = cursor_x.round() as i32 + g.xmin;
            let gy = base_y.round() as i32 - g.height as i32 - g.ymin;
            if g.width > 0 && g.height > 0 && g.bitmap.len() >= g.width.saturating_mul(g.height) {
                for row in 0..g.height {
                    let dy = gy + row as i32;
                    if dy < 0 || dy >= fb_h {
                        continue;
                    }
                    let row_off = row * g.width;
                    let dst_row = (dy * fb_w) as usize;
                    for col in 0..g.width {
                        let dx = gx + col as i32;
                        if dx < 0 || dx >= fb_w {
                            continue;
                        }
                        let cov = cov_lut[g.bitmap[row_off + col] as usize] as u32;
                        if cov == 0 {
                            continue;
                        }
                        let sa = (cov * src_a_norm + 127) / 255;
                        if sa == 0 {
                            continue;
                        }
                        let inv_a = 255 - sa;
                        let di = (dst_row + dx as usize) * 4;
                        let sr = (cr * sa + 127) / 255;
                        let sg = (cg * sa + 127) / 255;
                        let sb = (cb * sa + 127) / 255;
                        pixels[di] = (sr + (pixels[di] as u32 * inv_a + 127) / 255).min(255) as u8;
                        pixels[di + 1] =
                            (sg + (pixels[di + 1] as u32 * inv_a + 127) / 255).min(255) as u8;
                        pixels[di + 2] =
                            (sb + (pixels[di + 2] as u32 * inv_a + 127) / 255).min(255) as u8;
                        pixels[di + 3] =
                            (sa + (pixels[di + 3] as u32 * inv_a + 127) / 255).min(255) as u8;
                    }
                }
            }
            cursor_x += g.advance;
        }
    }

    pub fn draw_text_centered(
        &mut self,
        fonts: &mut FontBook,
        text: &str,
        cx: f32,
        y_baseline: f32,
        face: FontFace,
        px: f32,
        color: Rgba,
    ) {
        let w = fonts.measure(text, face, px * self.scale) / self.scale;
        self.draw_text(fonts, text, cx - w * 0.5, y_baseline, face, px, color);
    }

    pub fn draw_ai_provider_icon(&mut self, provider: &str, cx: f32, cy: f32, size: f32, with_glow: bool) {
        let col = provider_color(provider);
        if with_glow {
            self.fill_circle(cx, cy, size * 0.78, col.with_alpha(20));
            self.fill_circle(cx, cy, size * 0.56, col.with_alpha(38));
            self.fill_circle(cx, cy, size * 0.38, col.with_alpha(58));
        }
        let s = self.scale;
        let r = size * 0.42;
        let paint = self.apply_alpha(col).to_paint();
        let stroke = Stroke {
            width: (size * 0.12).max(1.1) * s,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };

        match provider {
            "gemini" => {
                // 4-point sparkle star
                let mut pb = PathBuilder::new();
                pb.move_to(cx * s, (cy - r * 1.1) * s);
                pb.quad_to((cx + r * 0.2) * s, (cy - r * 0.2) * s, (cx + r * 1.1) * s, cy * s);
                pb.quad_to((cx + r * 0.2) * s, (cy + r * 0.2) * s, cx * s, (cy + r * 1.1) * s);
                pb.quad_to((cx - r * 0.2) * s, (cy + r * 0.2) * s, (cx - r * 1.1) * s, cy * s);
                pb.quad_to((cx - r * 0.2) * s, (cy - r * 0.2) * s, cx * s, (cy - r * 1.1) * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
                }
            }
            "openai_admin" => {
                self.stroke_circle(cx, cy, r * 0.85, (size * 0.11).max(1.0), col);
                self.stroke_circle(cx, cy, r * 0.35, (size * 0.10).max(0.9), col);
                for i in 0..6 {
                    let a = (i as f32) * std::f32::consts::FRAC_PI_3;
                    self.draw_line(
                        cx + a.cos() * r * 0.35,
                        cy + a.sin() * r * 0.35,
                        cx + a.cos() * r * 0.9,
                        cy + a.sin() * r * 0.9,
                        (size * 0.09).max(0.9),
                        col,
                    );
                }
            }
            "anthropic_admin" => {
                for i in 0..3 {
                    let a = (i as f32) * std::f32::consts::FRAC_PI_3;
                    self.draw_line(
                        cx - a.cos() * r,
                        cy - a.sin() * r,
                        cx + a.cos() * r,
                        cy + a.sin() * r,
                        (size * 0.14).max(1.1),
                        col,
                    );
                }
            }
            "deepseek" => {
                self.stroke_circle(cx, cy, r * 0.85, (size * 0.12).max(1.0), col);
                self.fill_circle(cx + r * 0.28, cy - r * 0.22, r * 0.2, col);
                let mut pb = PathBuilder::new();
                pb.move_to((cx - r * 0.55) * s, (cy + r * 0.15) * s);
                pb.quad_to(cx * s, (cy - r * 0.18) * s, (cx + r * 0.55) * s, (cy + r * 0.35) * s);
                if let Some(p) = pb.finish() {
                    self.pm.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
                }
            }
            "openrouter" => {
                self.fill_circle(cx - r * 0.65, cy, r * 0.28, col);
                self.fill_circle(cx + r * 0.65, cy - r * 0.55, r * 0.26, col);
                self.fill_circle(cx + r * 0.65, cy + r * 0.55, r * 0.26, col);
                self.draw_line(cx - r * 0.45, cy, cx + r * 0.45, cy - r * 0.48, (size * 0.11).max(1.0), col);
                self.draw_line(cx - r * 0.45, cy, cx + r * 0.45, cy + r * 0.48, (size * 0.11).max(1.0), col);
            }
            "groq" => {
                let mut pb = PathBuilder::new();
                pb.move_to((cx + r * 0.15) * s, (cy - r * 1.05) * s);
                pb.line_to((cx - r * 0.72) * s, (cy + r * 0.1) * s);
                pb.line_to((cx + r * 0.05) * s, (cy + r * 0.1) * s);
                pb.line_to((cx - r * 0.2) * s, (cy + r * 1.05) * s);
                pb.line_to((cx + r * 0.72) * s, (cy - r * 0.12) * s);
                pb.line_to((cx - r * 0.05) * s, (cy - r * 0.12) * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
                }
            }
            _ => {
                self.stroke_rrect(cx - r * 0.8, cy - r * 0.8, r * 1.6, r * 1.6, r * 0.35, 1.2, col);
                self.fill_circle(cx, cy, r * 0.3, col);
            }
        }
    }

    pub fn draw_icon(&mut self, kind: IconKind, cx: f32, cy: f32, size: f32, color: Rgba) {
        let r = size * 0.42;
        let sw = (size * 0.125).max(1.25);
        match kind {
            IconKind::Mic => {
                self.stroke_rrect(cx - r * 0.36, cy - r * 0.9, r * 0.72, r * 1.12, r * 0.36, sw, color);
                self.fill_arc_ring(cx, cy + r * 0.1, r * 0.66, sw, 0.0, std::f32::consts::PI, color);
                self.draw_line(cx, cy + r * 0.76, cx, cy + r * 1.0, sw, color);
                self.draw_line(cx - r * 0.38, cy + r * 1.0, cx + r * 0.38, cy + r * 1.0, sw, color);
            }
            IconKind::MicOff => {
                self.draw_icon(IconKind::Mic, cx, cy, size, color.mul_alpha(0.65));
                self.draw_line(cx - r * 0.85, cy - r * 0.85, cx + r * 0.85, cy + r * 0.85, sw * 1.15, color);
            }
            IconKind::Camera => {
                self.stroke_rrect(cx - r * 0.95, cy - r * 0.6, r * 1.35, r * 1.2, r * 0.24, sw, color);
                let s = self.scale;
                let mut pb = PathBuilder::new();
                pb.move_to((cx + r * 0.4) * s, (cy - r * 0.18) * s);
                pb.line_to((cx + r * 0.98) * s, (cy - r * 0.48) * s);
                pb.line_to((cx + r * 0.98) * s, (cy + r * 0.48) * s);
                pb.line_to((cx + r * 0.4) * s, (cy + r * 0.18) * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.pm.fill_path(&p, &self.apply_alpha(color).to_paint(), FillRule::Winding, Transform::identity(), None);
                }
            }
            IconKind::Bell => {
                let s = self.scale;
                let mut pb = PathBuilder::new();
                pb.move_to((cx - r * 0.80) * s, (cy + r * 0.42) * s);
                pb.quad_to((cx - r * 0.62) * s, (cy + r * 0.14) * s, (cx - r * 0.56) * s, (cy - r * 0.18) * s);
                pb.cubic_to(
                    (cx - r * 0.50) * s, (cy - r * 0.72) * s,
                    (cx - r * 0.22) * s, (cy - r * 0.86) * s,
                    cx * s, (cy - r * 0.86) * s,
                );
                pb.cubic_to(
                    (cx + r * 0.22) * s, (cy - r * 0.86) * s,
                    (cx + r * 0.50) * s, (cy - r * 0.72) * s,
                    (cx + r * 0.56) * s, (cy - r * 0.18) * s,
                );
                pb.quad_to((cx + r * 0.62) * s, (cy + r * 0.14) * s, (cx + r * 0.80) * s, (cy + r * 0.42) * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.stroke_path_round(&p, sw, color);
                }
                // Centered clapper arc below bell rim
                self.fill_arc_ring(cx, cy + r * 0.46, r * 0.26, sw, 0.2, std::f32::consts::PI - 0.2, color);
            }
            IconKind::Wallet => {
                self.stroke_rrect(cx - r * 0.88, cy - r * 0.62, r * 1.76, r * 1.24, r * 0.22, sw, color);
                self.draw_line(cx + r * 0.22, cy, cx + r * 0.88, cy, sw, color);
                self.fill_circle(cx + r * 0.42, cy, sw * 0.55, color);
            }
            IconKind::Flame => {
                let s = self.scale;
                let mut pb = PathBuilder::new();
                pb.move_to(cx * s, (cy - r * 0.90) * s);
                pb.quad_to((cx + r * 0.88) * s, (cy - r * 0.08) * s, (cx + r * 0.52) * s, (cy + r * 0.64) * s);
                pb.quad_to(cx * s, (cy + r * 1.00) * s, (cx - r * 0.52) * s, (cy + r * 0.64) * s);
                pb.quad_to((cx - r * 0.88) * s, (cy - r * 0.08) * s, cx * s, (cy - r * 0.90) * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.stroke_path_round(&p, sw, color);
                }
                // Subtle inner tongue arc for unmistakable flame silhouette
                let mut inner = PathBuilder::new();
                inner.move_to(cx * s, (cy - r * 0.06) * s);
                inner.quad_to((cx + r * 0.32) * s, (cy + r * 0.36) * s, cx * s, (cy + r * 0.66) * s);
                inner.quad_to((cx - r * 0.32) * s, (cy + r * 0.36) * s, cx * s, (cy - r * 0.06) * s);
                if let Some(p) = inner.finish() {
                    self.stroke_path_round(&p, sw * 0.85, color);
                }
            }
            IconKind::Alarm => {
                self.stroke_circle(cx, cy + r * 0.08, r * 0.72, sw, color);
                self.draw_line(cx, cy - r * 0.32, cx, cy + r * 0.1, sw, color);
                self.draw_line(cx, cy + r * 0.1, cx + r * 0.35, cy + r * 0.25, sw, color);
                self.draw_line(cx - r * 0.8, cy - r * 0.72, cx - r * 0.48, cy - r * 0.88, sw, color);
                self.draw_line(cx + r * 0.8, cy - r * 0.72, cx + r * 0.48, cy - r * 0.88, sw, color);
            }
            IconKind::Calendar => {
                self.stroke_rrect(cx - r * 0.82, cy - r * 0.65, r * 1.64, r * 1.48, r * 0.22, sw, color);
                self.draw_line(cx - r * 0.82, cy - r * 0.2, cx + r * 0.82, cy - r * 0.2, sw, color);
                self.draw_line(cx - r * 0.4, cy - r * 0.88, cx - r * 0.4, cy - r * 0.5, sw, color);
                self.draw_line(cx + r * 0.4, cy - r * 0.88, cx + r * 0.4, cy - r * 0.5, sw, color);
            }
            IconKind::Cpu => {
                self.stroke_rrect(cx - r * 0.58, cy - r * 0.58, r * 1.16, r * 1.16, r * 0.2, sw, color);
                self.fill_rrect(cx - r * 0.22, cy - r * 0.22, r * 0.44, r * 0.44, r * 0.08, color);
                for d in [-0.28f32, 0.28f32] {
                    self.draw_line(cx + r * d, cy - r * 0.9, cx + r * d, cy - r * 0.58, sw * 0.85, color);
                    self.draw_line(cx + r * d, cy + r * 0.58, cx + r * d, cy + r * 0.9, sw * 0.85, color);
                    self.draw_line(cx - r * 0.9, cy + r * d, cx - r * 0.58, cy + r * d, sw * 0.85, color);
                    self.draw_line(cx + r * 0.58, cy + r * d, cx + r * 0.9, cy + r * d, sw * 0.85, color);
                }
            }
            IconKind::Wifi => {
                self.fill_arc_ring(cx, cy + r * 0.55, r * 1.1, sw, -2.35, -0.79, color);
                self.fill_arc_ring(cx, cy + r * 0.55, r * 0.68, sw, -2.35, -0.79, color);
                self.fill_circle(cx, cy + r * 0.55, sw * 0.8, color);
            }
            IconKind::Settings => {
                self.stroke_circle(cx, cy, r * 0.62, sw, color);
                self.stroke_circle(cx, cy, r * 0.24, sw * 0.9, color);
                for i in 0..8 {
                    let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                    self.draw_line(
                        cx + a.cos() * r * 0.66,
                        cy + a.sin() * r * 0.66,
                        cx + a.cos() * r * 0.92,
                        cy + a.sin() * r * 0.92,
                        sw,
                        color,
                    );
                }
            }
            IconKind::Expand => {
                self.draw_line(cx + r * 0.15, cy - r * 0.72, cx + r * 0.72, cy - r * 0.72, sw, color);
                self.draw_line(cx + r * 0.72, cy - r * 0.72, cx + r * 0.72, cy - r * 0.15, sw, color);
                self.draw_line(cx - r * 0.15, cy + r * 0.72, cx - r * 0.72, cy + r * 0.72, sw, color);
                self.draw_line(cx - r * 0.72, cy + r * 0.72, cx - r * 0.72, cy + r * 0.15, sw, color);
                self.draw_line(cx - r * 0.68, cy + r * 0.68, cx + r * 0.68, cy - r * 0.68, sw, color);
            }
            IconKind::Close => {
                self.draw_line(cx - r * 0.65, cy - r * 0.65, cx + r * 0.65, cy + r * 0.65, sw, color);
                self.draw_line(cx + r * 0.65, cy - r * 0.65, cx - r * 0.65, cy + r * 0.65, sw, color);
            }
            IconKind::Check => {
                self.draw_line(cx - r * 0.7, cy + r * 0.05, cx - r * 0.15, cy + r * 0.58, sw * 1.15, color);
                self.draw_line(cx - r * 0.15, cy + r * 0.58, cx + r * 0.76, cy - r * 0.52, sw * 1.15, color);
            }
            IconKind::Refresh => {
                self.fill_arc_ring(cx, cy, r * 0.68, sw, -2.5, 1.9, color);
                self.draw_line(cx + r * 0.22, cy - r * 0.78, cx + r * 0.68, cy - r * 0.58, sw, color);
                self.draw_line(cx + r * 0.68, cy - r * 0.58, cx + r * 0.45, cy - r * 0.12, sw, color);
            }
            IconKind::Plus => {
                self.draw_line(cx - r * 0.7, cy, cx + r * 0.7, cy, sw * 1.15, color);
                self.draw_line(cx, cy - r * 0.7, cx, cy + r * 0.7, sw * 1.15, color);
            }
            IconKind::ChevronLeft => {
                self.draw_line(cx + r * 0.35, cy - r * 0.62, cx - r * 0.35, cy, sw, color);
                self.draw_line(cx - r * 0.35, cy, cx + r * 0.35, cy + r * 0.62, sw, color);
            }
            IconKind::ChevronRight => {
                self.draw_line(cx - r * 0.35, cy - r * 0.62, cx + r * 0.35, cy, sw, color);
                self.draw_line(cx + r * 0.35, cy, cx - r * 0.35, cy + r * 0.62, sw, color);
            }
            IconKind::ChevronUp => {
                self.draw_line(cx - r * 0.62, cy + r * 0.28, cx, cy - r * 0.35, sw, color);
                self.draw_line(cx, cy - r * 0.35, cx + r * 0.62, cy + r * 0.28, sw, color);
            }
            IconKind::Download => {
                self.draw_line(cx, cy - r * 0.78, cx, cy + r * 0.32, sw, color);
                self.draw_line(cx - r * 0.42, cy - r * 0.08, cx, cy + r * 0.36, sw, color);
                self.draw_line(cx + r * 0.42, cy - r * 0.08, cx, cy + r * 0.36, sw, color);
                self.draw_line(cx - r * 0.75, cy + r * 0.72, cx + r * 0.75, cy + r * 0.72, sw, color);
            }
            IconKind::Lock => {
                self.stroke_rrect(cx - r * 0.62, cy - r * 0.08, r * 1.24, r * 0.96, r * 0.22, sw, color);
                self.fill_arc_ring(cx, cy - r * 0.12, r * 0.40, sw, std::f32::consts::PI, std::f32::consts::TAU, color);
            }
            IconKind::Music => {
                self.fill_circle(cx - r * 0.42, cy + r * 0.48, r * 0.28, color);
                self.fill_circle(cx + r * 0.48, cy + r * 0.34, r * 0.28, color);
                self.draw_line(cx - r * 0.16, cy + r * 0.42, cx - r * 0.16, cy - r * 0.68, sw, color);
                self.draw_line(cx + r * 0.74, cy + r * 0.28, cx + r * 0.74, cy - r * 0.82, sw, color);
                self.draw_line(cx - r * 0.16, cy - r * 0.68, cx + r * 0.74, cy - r * 0.82, sw * 1.4, color);
            }
            IconKind::Play => {
                let s = self.scale;
                let mut pb = PathBuilder::new();
                pb.move_to((cx - r * 0.36) * s, (cy - r * 0.60) * s);
                pb.line_to((cx + r * 0.66) * s, cy * s);
                pb.line_to((cx - r * 0.36) * s, (cy + r * 0.60) * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.fill_and_round_path(&p, (r * 0.24).max(1.6), color);
                }
            }
            IconKind::Pause => {
                let bw = r * 0.40;
                let bh = r * 1.24;
                self.fill_rrect(cx - r * 0.56, cy - bh * 0.5, bw, bh, bw * 0.42, color);
                self.fill_rrect(cx + r * 0.16, cy - bh * 0.5, bw, bh, bw * 0.42, color);
            }
            IconKind::SkipPrev => {
                let s = self.scale;
                let rw = (r * 0.22).max(1.4);
                let mut pb1 = PathBuilder::new();
                pb1.move_to((cx - r * 0.08) * s, (cy - r * 0.48) * s);
                pb1.line_to((cx - r * 0.82) * s, cy * s);
                pb1.line_to((cx - r * 0.08) * s, (cy + r * 0.48) * s);
                pb1.close();
                if let Some(p) = pb1.finish() {
                    self.fill_and_round_path(&p, rw, color);
                }
                let mut pb2 = PathBuilder::new();
                pb2.move_to((cx + r * 0.80) * s, (cy - r * 0.48) * s);
                pb2.line_to((cx + r * 0.06) * s, cy * s);
                pb2.line_to((cx + r * 0.80) * s, (cy + r * 0.48) * s);
                pb2.close();
                if let Some(p) = pb2.finish() {
                    self.fill_and_round_path(&p, rw, color);
                }
            }
            IconKind::SkipNext => {
                let s = self.scale;
                let rw = (r * 0.22).max(1.4);
                let mut pb1 = PathBuilder::new();
                pb1.move_to((cx - r * 0.80) * s, (cy - r * 0.48) * s);
                pb1.line_to((cx - r * 0.06) * s, cy * s);
                pb1.line_to((cx - r * 0.80) * s, (cy + r * 0.48) * s);
                pb1.close();
                if let Some(p) = pb1.finish() {
                    self.fill_and_round_path(&p, rw, color);
                }
                let mut pb2 = PathBuilder::new();
                pb2.move_to((cx + r * 0.08) * s, (cy - r * 0.48) * s);
                pb2.line_to((cx + r * 0.82) * s, cy * s);
                pb2.line_to((cx + r * 0.08) * s, (cy + r * 0.48) * s);
                pb2.close();
                if let Some(p) = pb2.finish() {
                    self.fill_and_round_path(&p, rw, color);
                }
            }
            IconKind::Volume => {
                let s = self.scale;
                let mut pb = PathBuilder::new();
                pb.move_to((cx - r * 0.85) * s, (cy - r * 0.3) * s);
                pb.line_to((cx - r * 0.44) * s, (cy - r * 0.3) * s);
                pb.line_to((cx - r * 0.02) * s, (cy - r * 0.72) * s);
                pb.line_to((cx - r * 0.02) * s, (cy + r * 0.72) * s);
                pb.line_to((cx - r * 0.44) * s, (cy + r * 0.3) * s);
                pb.line_to((cx - r * 0.85) * s, (cy + r * 0.3) * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.pm.fill_path(&p, &self.apply_alpha(color).to_paint(), FillRule::Winding, Transform::identity(), None);
                }
                self.fill_arc_ring(cx + r * 0.02, cy, r * 0.48, sw, -0.75, 0.75, color);
                self.fill_arc_ring(cx + r * 0.02, cy, r * 0.82, sw, -0.85, 0.85, color);
            }
            IconKind::VolumeMute => {
                let s = self.scale;
                let mut pb = PathBuilder::new();
                pb.move_to((cx - r * 0.85) * s, (cy - r * 0.3) * s);
                pb.line_to((cx - r * 0.44) * s, (cy - r * 0.3) * s);
                pb.line_to((cx - r * 0.02) * s, (cy - r * 0.72) * s);
                pb.line_to((cx - r * 0.02) * s, (cy + r * 0.72) * s);
                pb.line_to((cx - r * 0.44) * s, (cy + r * 0.3) * s);
                pb.line_to((cx - r * 0.85) * s, (cy + r * 0.3) * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.pm.fill_path(&p, &self.apply_alpha(color).to_paint(), FillRule::Winding, Transform::identity(), None);
                }
                self.draw_line(cx + r * 0.28, cy - r * 0.32, cx + r * 0.84, cy + r * 0.32, sw, color);
                self.draw_line(cx + r * 0.84, cy - r * 0.32, cx + r * 0.28, cy + r * 0.32, sw, color);
            }
            IconKind::Brightness => {
                self.stroke_circle(cx, cy, r * 0.4, sw, color);
                for i in 0..8 {
                    let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                    self.draw_line(
                        cx + a.cos() * r * 0.64,
                        cy + a.sin() * r * 0.64,
                        cx + a.cos() * r * 0.92,
                        cy + a.sin() * r * 0.92,
                        sw,
                        color,
                    );
                }
            }
            IconKind::Battery => {
                self.stroke_rrect(cx - r * 0.88, cy - r * 0.48, r * 1.56, r * 0.96, r * 0.18, sw, color);
                self.fill_rrect(cx + r * 0.72, cy - r * 0.22, r * 0.2, r * 0.44, r * 0.08, color);
                self.fill_rrect(cx - r * 0.66, cy - r * 0.26, r * 0.96, r * 0.52, r * 0.08, color);
            }
            IconKind::Bolt => {
                let s = self.scale;
                let mut pb = PathBuilder::new();
                pb.move_to((cx + r * 0.18) * s, (cy - r * 0.92) * s);
                pb.line_to((cx - r * 0.58) * s, (cy + r * 0.08) * s);
                pb.line_to((cx - r * 0.02) * s, (cy + r * 0.08) * s);
                pb.line_to((cx - r * 0.2) * s, (cy + r * 0.92) * s);
                pb.line_to((cx + r * 0.58) * s, (cy - r * 0.1) * s);
                pb.line_to((cx + r * 0.02) * s, (cy - r * 0.1) * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.pm.fill_path(&p, &self.apply_alpha(color).to_paint(), FillRule::Winding, Transform::identity(), None);
                }
            }
            IconKind::Bluetooth => {
                self.draw_line(cx, cy - r * 0.85, cx, cy + r * 0.85, sw, color);
                self.draw_line(cx, cy - r * 0.85, cx + r * 0.56, cy - r * 0.36, sw, color);
                self.draw_line(cx + r * 0.56, cy - r * 0.36, cx - r * 0.48, cy + r * 0.38, sw, color);
                self.draw_line(cx, cy + r * 0.85, cx + r * 0.56, cy + r * 0.36, sw, color);
                self.draw_line(cx + r * 0.56, cy + r * 0.36, cx - r * 0.48, cy - r * 0.38, sw, color);
            }
            IconKind::Speaker => {
                self.stroke_rrect(cx - r * 0.6, cy - r * 0.84, r * 1.2, r * 1.68, r * 0.2, sw, color);
                self.fill_circle(cx, cy - r * 0.4, r * 0.14, color);
                self.stroke_circle(cx, cy + r * 0.26, r * 0.32, sw, color);
            }
            IconKind::Sleep => {
                self.fill_arc_ring(cx + r * 0.18, cy, r * 0.72, sw * 1.35, 0.85, 5.15, color);
            }
            IconKind::Restart => {
                self.fill_arc_ring(cx, cy, r * 0.7, sw, -2.3, 1.9, color);
                self.draw_line(cx - r * 0.52, cy - r * 0.58, cx - r * 0.12, cy - r * 0.58, sw, color);
                self.draw_line(cx - r * 0.52, cy - r * 0.58, cx - r * 0.52, cy - r * 0.18, sw, color);
            }
            IconKind::Power => {
                self.fill_arc_ring(cx, cy + r * 0.08, r * 0.68, sw, -0.95, 4.09, color);
                self.draw_line(cx, cy - r * 0.82, cx, cy - r * 0.02, sw, color);
            }
            IconKind::Translate => {
                self.draw_line(cx - r * 0.82, cy - r * 0.48, cx + r * 0.08, cy - r * 0.48, sw, color);
                self.draw_line(cx - r * 0.37, cy - r * 0.78, cx - r * 0.37, cy - r * 0.48, sw, color);
                self.draw_line(cx - r * 0.08, cy - r * 0.48, cx - r * 0.72, cy + r * 0.32, sw, color);
                self.draw_line(cx - r * 0.62, cy - r * 0.12, cx - r * 0.12, cy + r * 0.32, sw, color);
                self.draw_line(cx + r * 0.1, cy + r * 0.78, cx + r * 0.48, cy - r * 0.12, sw, color);
                self.draw_line(cx + r * 0.48, cy - r * 0.12, cx + r * 0.86, cy + r * 0.78, sw, color);
                self.draw_line(cx + r * 0.24, cy + r * 0.46, cx + r * 0.72, cy + r * 0.46, sw, color);
            }
            IconKind::AwakenMark => {
                // Chunky monochrome rounded geometric "A" arch cradling a solid circular dot
                // with clean negative space between dot and inner leg walls at 16px..512px.
                let s = self.scale;
                let stroke_w = size * 0.21;
                let mut pb = PathBuilder::new();
                pb.move_to((cx - size * 0.33) * s, (cy + size * 0.31) * s);
                pb.line_to((cx - size * 0.045) * s, (cy - size * 0.24) * s);
                pb.quad_to(cx * s, (cy - size * 0.35) * s, (cx + size * 0.045) * s, (cy - size * 0.24) * s);
                pb.line_to((cx + size * 0.33) * s, (cy + size * 0.31) * s);
                if let Some(p) = pb.finish() {
                    self.stroke_path_round(&p, stroke_w, color);
                }
                self.fill_circle(cx, cy + size * 0.23, size * 0.092, color);
            }
            IconKind::LyricsBubble => {
                self.stroke_rrect(cx - r * 0.82, cy - r * 0.72, r * 1.64, r * 1.22, r * 0.38, sw, color);
                self.draw_line(cx - r * 0.38, cy - r * 0.24, cx + r * 0.38, cy - r * 0.24, sw * 0.9, color);
                self.draw_line(cx - r * 0.38, cy + r * 0.1, cx + r * 0.16, cy + r * 0.1, sw * 0.9, color);
                self.draw_line(cx - r * 0.22, cy + r * 0.5, cx - r * 0.44, cy + r * 0.82, sw, color);
            }
            IconKind::Minus => {
                self.draw_line(cx - r * 0.58, cy, cx + r * 0.58, cy, sw, color);
            }
            IconKind::MoreDots => {
                let dr = (r * 0.22).max(1.3);
                self.fill_circle(cx - r * 0.62, cy, dr, color);
                self.fill_circle(cx, cy, dr, color);
                self.fill_circle(cx + r * 0.62, cy, dr, color);
            }
            IconKind::SwitchArrows => {
                self.draw_line(cx - r * 0.66, cy - r * 0.28, cx + r * 0.66, cy - r * 0.28, sw, color);
                self.draw_line(cx + r * 0.24, cy - r * 0.66, cx + r * 0.68, cy - r * 0.28, sw, color);
                self.draw_line(cx + r * 0.24, cy + r * 0.10, cx + r * 0.68, cy - r * 0.28, sw, color);
                self.draw_line(cx + r * 0.66, cy + r * 0.34, cx - r * 0.66, cy + r * 0.34, sw, color);
                self.draw_line(cx - r * 0.24, cy - r * 0.04, cx - r * 0.68, cy + r * 0.34, sw, color);
                self.draw_line(cx - r * 0.24, cy + r * 0.72, cx - r * 0.68, cy + r * 0.34, sw, color);
            }
            IconKind::Search => {
                self.stroke_circle(cx - r * 0.14, cy - r * 0.14, r * 0.56, sw, color);
                self.draw_line(cx + r * 0.28, cy + r * 0.28, cx + r * 0.80, cy + r * 0.80, sw, color);
            }
            IconKind::InfoCircle => {
                self.stroke_circle(cx, cy, r * 0.80, sw * 0.92, color);
                self.fill_circle(cx, cy - r * 0.34, (sw * 0.52).max(0.8), color);
                self.draw_line(cx, cy - r * 0.04, cx, cy + r * 0.42, sw * 0.92, color);
            }
            IconKind::GridDashboard => {
                let b = r * 0.72;
                let g = r * 0.14;
                self.stroke_rrect(cx - g - b, cy - g - b, b, b, r * 0.18, sw * 0.92, color);
                self.stroke_rrect(cx + g, cy - g - b, b, b, r * 0.18, sw * 0.92, color);
                self.stroke_rrect(cx - g - b, cy + g, b, b, r * 0.18, sw * 0.92, color);
                self.stroke_rrect(cx + g, cy + g, b, b, r * 0.18, sw * 0.92, color);
            }
            IconKind::SidebarToggle => {
                self.stroke_rrect(cx - r * 0.86, cy - r * 0.68, r * 1.72, r * 1.36, r * 0.26, sw * 0.95, color);
                self.draw_line(cx - r * 0.28, cy - r * 0.66, cx - r * 0.28, cy + r * 0.66, sw * 0.95, color);
            }
            IconKind::Folder => {
                let s = self.scale;
                let mut pb = PathBuilder::new();
                pb.move_to((cx - r * 0.88) * s, (cy - r * 0.48) * s);
                pb.line_to((cx - r * 0.88) * s, (cy - r * 0.64) * s);
                pb.line_to((cx - r * 0.20) * s, (cy - r * 0.64) * s);
                pb.line_to((cx - r * 0.02) * s, (cy - r * 0.40) * s);
                pb.line_to((cx + r * 0.88) * s, (cy - r * 0.40) * s);
                pb.line_to((cx + r * 0.88) * s, (cy + r * 0.64) * s);
                pb.line_to((cx - r * 0.88) * s, (cy + r * 0.64) * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.stroke_path_round(&p, sw * 0.95, color);
                }
            }
            IconKind::Drive => {
                self.stroke_rrect(cx - r * 0.86, cy - r * 0.50, r * 1.72, r * 1.00, r * 0.22, sw * 0.95, color);
                self.draw_line(cx - r * 0.82, cy + r * 0.08, cx + r * 0.82, cy + r * 0.08, sw * 0.8, color);
                self.fill_circle(cx + r * 0.52, cy + r * 0.30, (sw * 0.55).max(0.9), color);
            }
            IconKind::FileGeneric => {
                let s = self.scale;
                let mut pb = PathBuilder::new();
                pb.move_to((cx - r * 0.62) * s, (cy - r * 0.84) * s);
                pb.line_to((cx + r * 0.22) * s, (cy - r * 0.84) * s);
                pb.line_to((cx + r * 0.64) * s, (cy - r * 0.42) * s);
                pb.line_to((cx + r * 0.64) * s, (cy + r * 0.84) * s);
                pb.line_to((cx - r * 0.62) * s, (cy + r * 0.84) * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.stroke_path_round(&p, sw * 0.92, color);
                }
                self.draw_line(cx + r * 0.20, cy - r * 0.82, cx + r * 0.20, cy - r * 0.42, sw * 0.8, color);
                self.draw_line(cx + r * 0.20, cy - r * 0.42, cx + r * 0.62, cy - r * 0.42, sw * 0.8, color);
            }
            IconKind::FileCode => {
                self.draw_icon(IconKind::FileGeneric, cx, cy, size, color.mul_alpha(0.7));
                self.draw_line(cx - r * 0.20, cy + r * 0.02, cx - r * 0.40, cy + r * 0.22, sw * 0.82, color);
                self.draw_line(cx - r * 0.40, cy + r * 0.22, cx - r * 0.20, cy + r * 0.42, sw * 0.82, color);
                self.draw_line(cx + r * 0.20, cy + r * 0.02, cx + r * 0.40, cy + r * 0.22, sw * 0.82, color);
                self.draw_line(cx + r * 0.40, cy + r * 0.22, cx + r * 0.20, cy + r * 0.42, sw * 0.82, color);
            }
            IconKind::FileImage => {
                self.stroke_rrect(cx - r * 0.82, cy - r * 0.68, r * 1.64, r * 1.36, r * 0.22, sw * 0.92, color);
                self.fill_circle(cx - r * 0.34, cy - r * 0.22, (r * 0.16).max(1.0), color);
                self.draw_line(cx - r * 0.72, cy + r * 0.48, cx - r * 0.18, cy + r * 0.02, sw * 0.85, color);
                self.draw_line(cx - r * 0.18, cy + r * 0.02, cx + r * 0.16, cy + r * 0.32, sw * 0.85, color);
                self.draw_line(cx + r * 0.16, cy + r * 0.32, cx + r * 0.42, cy + r * 0.10, sw * 0.85, color);
                self.draw_line(cx + r * 0.42, cy + r * 0.10, cx + r * 0.74, cy + r * 0.48, sw * 0.85, color);
            }
            IconKind::FileAudio => {
                self.draw_icon(IconKind::Music, cx, cy, size * 0.94, color);
            }
            IconKind::FileArchive => {
                self.stroke_rrect(cx - r * 0.72, cy - r * 0.76, r * 1.44, r * 1.52, r * 0.20, sw * 0.92, color);
                self.draw_line(cx - r * 0.72, cy - r * 0.24, cx + r * 0.72, cy - r * 0.24, sw * 0.85, color);
                self.fill_rrect(cx - r * 0.16, cy - r * 0.06, r * 0.32, r * 0.56, r * 0.10, color);
            }
            IconKind::ArrowLeft => {
                self.draw_line(cx + r * 0.70, cy, cx - r * 0.64, cy, sw * 1.02, color);
                self.draw_line(cx - r * 0.10, cy - r * 0.56, cx - r * 0.68, cy, sw * 1.02, color);
                self.draw_line(cx - r * 0.10, cy + r * 0.56, cx - r * 0.68, cy, sw * 1.02, color);
            }
            IconKind::ArrowRight => {
                self.draw_line(cx - r * 0.70, cy, cx + r * 0.64, cy, sw * 1.02, color);
                self.draw_line(cx + r * 0.10, cy - r * 0.56, cx + r * 0.68, cy, sw * 1.02, color);
                self.draw_line(cx + r * 0.10, cy + r * 0.56, cx + r * 0.68, cy, sw * 1.02, color);
            }
            IconKind::ArrowUp => {
                self.draw_line(cx, cy + r * 0.70, cx, cy - r * 0.64, sw * 1.02, color);
                self.draw_line(cx - r * 0.54, cy - r * 0.12, cx, cy - r * 0.68, sw * 1.02, color);
                self.draw_line(cx + r * 0.54, cy - r * 0.12, cx, cy - r * 0.68, sw * 1.02, color);
            }
            IconKind::Pin => {
                self.draw_line(cx - r * 0.42, cy - r * 0.74, cx + r * 0.42, cy - r * 0.74, sw, color);
                self.draw_line(cx - r * 0.28, cy - r * 0.72, cx - r * 0.44, cy + r * 0.08, sw * 0.9, color);
                self.draw_line(cx + r * 0.28, cy - r * 0.72, cx + r * 0.44, cy + r * 0.08, sw * 0.9, color);
                self.draw_line(cx - r * 0.62, cy + r * 0.08, cx + r * 0.62, cy + r * 0.08, sw, color);
                self.draw_line(cx, cy + r * 0.08, cx, cy + r * 0.86, sw, color);
            }
            IconKind::TaskbarLayout => {
                self.stroke_rrect(cx - r * 0.88, cy - r * 0.68, r * 1.76, r * 1.36, r * 0.22, sw * 0.92, color);
                self.draw_line(cx - r * 0.84, cy + r * 0.28, cx + r * 0.84, cy + r * 0.28, sw * 0.9, color);
                self.fill_rrect(cx - r * 0.38, cy + r * 0.40, r * 0.76, r * 0.16, r * 0.08, color);
            }
            IconKind::Trash => {
                self.draw_line(cx - r * 0.68, cy - r * 0.50, cx + r * 0.68, cy - r * 0.50, sw * 0.95, color);
                self.draw_line(cx - r * 0.26, cy - r * 0.78, cx + r * 0.26, cy - r * 0.78, sw * 0.92, color);
                self.draw_line(cx - r * 0.28, cy - r * 0.78, cx - r * 0.32, cy - r * 0.50, sw * 0.85, color);
                self.draw_line(cx + r * 0.28, cy - r * 0.78, cx + r * 0.32, cy - r * 0.50, sw * 0.85, color);
                self.stroke_rrect(cx - r * 0.52, cy - r * 0.48, r * 1.04, r * 1.24, r * 0.18, sw * 0.9, color);
                self.draw_line(cx - r * 0.18, cy - r * 0.16, cx - r * 0.18, cy + r * 0.46, sw * 0.78, color);
                self.draw_line(cx + r * 0.18, cy - r * 0.16, cx + r * 0.18, cy + r * 0.46, sw * 0.78, color);
            }
            IconKind::Terminal => {
                self.stroke_rrect(cx - r * 0.84, cy - r * 0.66, r * 1.68, r * 1.32, r * 0.22, sw * 0.92, color);
                self.draw_line(cx - r * 0.46, cy - r * 0.24, cx - r * 0.12, cy + r * 0.04, sw * 0.95, color);
                self.draw_line(cx - r * 0.46, cy + r * 0.32, cx - r * 0.12, cy + r * 0.04, sw * 0.95, color);
                self.draw_line(cx + r * 0.08, cy + r * 0.32, cx + r * 0.48, cy + r * 0.32, sw * 0.95, color);
            }
            IconKind::Copy => {
                self.stroke_rrect(cx - r * 0.62, cy - r * 0.72, r * 0.92, r * 1.08, r * 0.16, sw * 0.85, color);
                self.stroke_rrect(cx - r * 0.28, cy - r * 0.34, r * 0.92, r * 1.08, r * 0.16, sw * 0.95, color);
            }
            IconKind::Eject => {
                self.draw_line(cx - r * 0.56, cy + r * 0.14, cx, cy - r * 0.58, sw * 1.0, color);
                self.draw_line(cx, cy - r * 0.58, cx + r * 0.56, cy + r * 0.14, sw * 1.0, color);
                self.draw_line(cx - r * 0.56, cy + r * 0.14, cx + r * 0.56, cy + r * 0.14, sw * 1.0, color);
                self.fill_rrect(cx - r * 0.58, cy + r * 0.40, r * 1.16, r * 0.22, r * 0.08, color);
            }
            IconKind::SplitView => {
                self.stroke_rrect(cx - r * 0.84, cy - r * 0.64, r * 1.68, r * 1.28, r * 0.20, sw * 0.92, color);
                self.draw_line(cx, cy - r * 0.62, cx, cy + r * 0.62, sw * 0.92, color);
            }
            IconKind::FilePlus => {
                self.stroke_rrect(cx - r * 0.66, cy - r * 0.76, r * 1.32, r * 1.52, r * 0.20, sw * 0.9, color);
                self.draw_line(cx - r * 0.30, cy + r * 0.08, cx + r * 0.30, cy + r * 0.08, sw * 0.92, color);
                self.draw_line(cx, cy - r * 0.22, cx, cy + r * 0.38, sw * 0.92, color);
            }
            IconKind::WifiOff => {
                self.draw_icon(IconKind::Wifi, cx, cy, size, color.mul_alpha(0.55));
                self.draw_line(cx - r * 0.72, cy - r * 0.72, cx + r * 0.72, cy + r * 0.72, sw * 1.05, color);
            }
            IconKind::Maximize => {
                self.stroke_rrect(cx - r * 0.62, cy - r * 0.62, r * 1.24, r * 1.24, r * 0.16, sw * 0.95, color);
            }
        }
    }

    pub fn draw_pixmap_scaled(&mut self, src: &Pixmap, x: f32, y: f32, w: f32, h: f32) {
        self.draw_rounded_premul_rgba(src.data(), src.width(), src.height(), x, y, w, h, 4.0);
    }

    pub fn draw_rounded_premul_rgba(
        &mut self,
        premul_rgba: &[u8],
        img_w: u32,
        img_h: u32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
    ) {
        if img_w == 0 || img_h == 0 || premul_rgba.len() != (img_w * img_h * 4) as usize {
            return;
        }
        let Some(src_pm) = tiny_skia::PixmapRef::from_bytes(premul_rgba, img_w, img_h) else {
            return;
        };
        let s = self.scale;
        let Some(path) = rrect_path(x * s, y * s, w * s, h * s, r * s) else {
            return;
        };
        let sx = (w * s) / img_w as f32;
        let sy = (h * s) / img_h as f32;
        let tx = x * s;
        let ty = y * s;
        let pattern = tiny_skia::Pattern::new(
            src_pm,
            tiny_skia::SpreadMode::Pad,
            tiny_skia::FilterQuality::Bilinear,
            self.alpha_mul,
            Transform::from_row(sx, 0.0, 0.0, sy, tx, ty),
        );
        let paint = Paint {
            shader: pattern,
            anti_alias: true,
            ..Default::default()
        };
        self.pm
            .fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    pub fn draw_qr_code(&mut self, payload: &str, x: f32, y: f32, size: f32) {
        if let Some(pm) = rasterize_qr_pixmap(payload, (size * self.scale).round().max(16.0) as u32) {
            self.draw_rounded_premul_rgba(pm.data(), pm.width(), pm.height(), x, y, size, size, 10.0);
        } else {
            self.fill_rrect(x, y, size, size, 10.0, Rgba::hex(0xFFFFFF, 255));
        }
    }
}

pub fn rasterize_qr_pixmap(payload: &str, px_size: u32) -> Option<Pixmap> {
    let sz = px_size.max(32);
    let mut pm = Pixmap::new(sz, sz)?;
    let mut c = Canvas::new(&mut pm, 1.0);
    c.fill_rrect(0.0, 0.0, sz as f32, sz as f32, 10.0, Rgba::hex(0xFFFFFF, 255));
    let Ok(code) = QrCode::new(payload.as_bytes()) else {
        return Some(pm);
    };
    let modules = code.width();
    if modules == 0 {
        return Some(pm);
    }
    let pad = (sz as f32 * (10.0 / 174.0)).max(4.0);
    let inner = (sz as f32 - pad * 2.0).max(16.0);
    let cell = inner / modules as f32;
    let dark = Rgba::hex(0x0F172A, 255);
    for row in 0..modules {
        for col in 0..modules {
            if code[(col, row)] == QrColor::Dark {
                c.fill_rrect(
                    pad + col as f32 * cell,
                    pad + row as f32 * cell,
                    cell + 0.15,
                    cell + 0.15,
                    0.0,
                    dark,
                );
            }
        }
    }
    Some(pm)
}

/// Copies premultiplied RGBA (`tiny-skia::Pixmap::data()`) into Win32 premultiplied BGRA DIB memory.
/// Never premultiplies a second time — only swaps R and B channels.
pub fn copy_premul_rgba_to_bgra(src_rgba: &[u8], dst_bgra: &mut [u8]) {
    let n = src_rgba.len().min(dst_bgra.len()) & !3;
    let mut i = 0;
    while i < n {
        dst_bgra[i] = src_rgba[i + 2];
        dst_bgra[i + 1] = src_rgba[i + 1];
        dst_bgra[i + 2] = src_rgba[i];
        dst_bgra[i + 3] = src_rgba[i + 3];
        i += 4;
    }
}

/// Converts premultiplied BGRA framebuffer pixels into straight RGBA for PNG export
/// so anti-aliased shadow and rounded-corner edges do not show dark fringing.
pub fn copy_premul_bgra_to_straight_rgba(src_bgra: &[u8], dst_rgba: &mut [u8]) {
    let n = src_bgra.len().min(dst_rgba.len()) & !3;
    let mut i = 0;
    while i < n {
        let b = src_bgra[i] as u32;
        let g = src_bgra[i + 1] as u32;
        let r = src_bgra[i + 2] as u32;
        let a = src_bgra[i + 3] as u32;
        if a == 0 {
            dst_rgba[i] = 0;
            dst_rgba[i + 1] = 0;
            dst_rgba[i + 2] = 0;
            dst_rgba[i + 3] = 0;
        } else if a == 255 {
            dst_rgba[i] = r as u8;
            dst_rgba[i + 1] = g as u8;
            dst_rgba[i + 2] = b as u8;
            dst_rgba[i + 3] = 255;
        } else {
            let half = a / 2;
            dst_rgba[i] = ((r * 255 + half) / a).min(255) as u8;
            dst_rgba[i + 1] = ((g * 255 + half) / a).min(255) as u8;
            dst_rgba[i + 2] = ((b * 255 + half) / a).min(255) as u8;
            dst_rgba[i + 3] = a as u8;
        }
        i += 4;
    }
}

// ---------------------------------------------------------------------------
// Formatting Helpers (Indonesian Locale Parity with React Desktop)
// ---------------------------------------------------------------------------

pub fn format_rupiah(amount: i64) -> String {
    let neg = amount < 0;
    let abs = amount.unsigned_abs();
    let s = abs.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3 + 5);
    if neg {
        out.push('-');
    }
    out.push_str("Rp ");
    let bytes = s.as_bytes();
    let len = bytes.len();
    for (i, &b) in bytes.iter().enumerate() {
        out.push(b as char);
        let rem = len - i - 1;
        if rem > 0 && rem % 3 == 0 {
            out.push('.');
        }
    }
    out
}

pub fn format_compact_rupiah(amount: i64) -> String {
    let neg = if amount < 0 { "-" } else { "" };
    let abs = amount.unsigned_abs() as f64;
    if abs >= 1_000_000_000.0 {
        format!("{neg}Rp {:.1}M", abs / 1_000_000_000.0)
    } else if abs >= 1_000_000.0 {
        format!("{neg}Rp {:.1}jt", abs / 1_000_000.0)
    } else if abs >= 1_000.0 {
        format!("{neg}Rp {:.0}rb", abs / 1_000.0)
    } else {
        format!("{neg}Rp {}", amount.unsigned_abs())
    }
}

pub fn format_usd(value: Option<f64>) -> String {
    match value {
        Some(v) if v.is_finite() => format!("${v:.2}"),
        _ => "—".to_string(),
    }
}

pub fn format_compact_tokens(value: Option<i64>) -> String {
    match value {
        Some(v) if v >= 1_000_000 => format!("{:.1}M", v as f64 / 1_000_000.0),
        Some(v) if v >= 1_000 => format!("{:.1}k", v as f64 / 1_000.0),
        Some(v) => v.to_string(),
        None => "—".to_string(),
    }
}

pub fn weekday_short_id(wd: i64) -> &'static str {
    match wd {
        1 => "Sen",
        2 => "Sel",
        3 => "Rab",
        4 => "Kam",
        5 => "Jum",
        6 => "Sab",
        7 => "Min",
        _ => "?",
    }
}

pub fn weekday_label_id(wd: i64) -> &'static str {
    match wd {
        1 => "Senin",
        2 => "Selasa",
        3 => "Rabu",
        4 => "Kamis",
        5 => "Jumat",
        6 => "Sabtu",
        7 => "Minggu",
        _ => "Hari",
    }
}

pub fn hhmm_now() -> String {
    let now = Local::now();
    format!("{:02}:{:02}", now.hour(), now.minute())
}

pub fn hhmmss_now() -> String {
    let now = Local::now();
    format!("{:02}:{:02}:{:02}", now.hour(), now.minute(), now.second())
}

pub fn date_label_id() -> String {
    let now = Local::now();
    let wd = weekday_label_id(now.weekday().number_from_monday() as i64);
    let mon = match now.month() {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "Mei",
        6 => "Jun",
        7 => "Jul",
        8 => "Agu",
        9 => "Sep",
        10 => "Okt",
        11 => "Nov",
        12 => "Des",
        _ => "",
    };
    format!("{wd}, {} {mon} {}", now.day(), now.year())
}

pub fn today_weekday_1_7() -> i64 {
    Local::now().weekday().number_from_monday() as i64
}

fn render_brand_icon_rgba(size: u32) -> Result<Vec<u8>, String> {
    let mut pm = Pixmap::new(size, size).ok_or_else(|| "Gagal alokasi pixmap ikon".to_string())?;
    pm.fill(tiny_skia::Color::TRANSPARENT);
    let mut c = Canvas::new(&mut pm, 1.0);
    let f = size as f32;
    let pad = (f * 0.04).round().max(1.0);
    let inner = f - pad * 2.0;
    let r = inner * 0.235;
    // Deep obsidian squircle tile with subtle 1px sheen border (matches Luna Land aesthetic)
    c.fill_rrect(pad, pad, inner, inner, r, Rgba::hex(0x0A0B0E, 255));
    if size >= 24 {
        c.stroke_rrect(
            pad + 0.5,
            pad + 0.5,
            inner - 1.0,
            inner - 1.0,
            (r - 0.5).max(1.0),
            (f * 0.008).max(1.0),
            Rgba::hex(0xFFFFFF, 28),
        );
    }
    // Crisp pure-white monochrome AWAKEN geometric mark centered inside squircle
    c.draw_icon(IconKind::AwakenMark, f * 0.5, f * 0.51, inner * 0.68, Rgba::hex(0xFFFFFF, 255));

    // Un-premultiply RGBA for PNG encoding
    let src = pm.data();
    let mut out = vec![0u8; src.len()];
    for i in (0..src.len()).step_by(4) {
        let a = src[i + 3] as u32;
        if a == 0 {
            continue;
        }
        out[i] = ((src[i] as u32 * 255 + a / 2) / a).min(255) as u8;
        out[i + 1] = ((src[i + 1] as u32 * 255 + a / 2) / a).min(255) as u8;
        out[i + 2] = ((src[i + 2] as u32 * 255 + a / 2) / a).min(255) as u8;
        out[i + 3] = a as u8;
    }
    Ok(out)
}

fn encode_png_bytes(rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    let mut buf = std::io::Cursor::new(Vec::new());
    image::write_buffer_with_format(&mut buf, rgba, w, h, image::ColorType::Rgba8, image::ImageFormat::Png)
        .map_err(|e| format!("PNG encode error: {e}"))?;
    Ok(buf.into_inner())
}

/// Generate monochrome AWAKEN rounded-squircle brand icon assets:
/// - `icon.png` (512x512 straight RGBA PNG)
/// - `icon.ico` (multi-resolution PNG-framed ICO: 16, 24, 32, 48, 64, 128, 256)
pub fn generate_brand_icon_assets(icons_dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(icons_dir).map_err(|e| format!("mkdir icons dir: {e}"))?;
    let png_512 = render_brand_icon_rgba(512)?;
    let png_512_bytes = encode_png_bytes(&png_512, 512, 512)?;
    std::fs::write(icons_dir.join("icon.png"), &png_512_bytes)
        .map_err(|e| format!("write icon.png: {e}"))?;

    let sizes: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
    let mut frames: Vec<(u32, Vec<u8>)> = Vec::with_capacity(sizes.len());
    for sz in sizes {
        let rgba = render_brand_icon_rgba(sz)?;
        let png = encode_png_bytes(&rgba, sz, sz)?;
        frames.push((sz, png));
    }

    let mut ico = Vec::new();
    // ICONDIR header (6 bytes)
    ico.extend_from_slice(&0u16.to_le_bytes()); // reserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // type: 1 = ICO
    ico.extend_from_slice(&(frames.len() as u16).to_le_bytes()); // image count

    let mut offset = (6 + frames.len() * 16) as u32;
    for (sz, png) in &frames {
        let dim = if *sz >= 256 { 0u8 } else { *sz as u8 };
        ico.push(dim); // width
        ico.push(dim); // height
        ico.push(0); // color count
        ico.push(0); // reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // bpp
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in &frames {
        ico.extend_from_slice(png);
    }

    std::fs::write(icons_dir.join("icon.ico"), &ico)
        .map_err(|e| format!("write icon.ico: {e}"))?;
    Ok(())
}
