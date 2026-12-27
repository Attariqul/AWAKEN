#![allow(dead_code)]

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
    pub warning_soft: Rgba,
    pub danger: Rgba,
    pub danger_soft: Rgba,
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
            canvas: Rgba::hex(0x0B1120, 255),
            surface: Rgba::hex(0x131C31, 255),
            surface_elevated: Rgba::hex(0x1B2742, 255),
            surface_subtle: Rgba::hex(0x0F172A, 255),
            border: Rgba::hex(0x26334D, 255),
            border_strong: Rgba::hex(0x334569, 255),
            primary: Rgba::hex(0x3B82F6, 255),
            primary_soft: Rgba::hex(0x1E3A8A, 255),
            accent: Rgba::hex(0x10B981, 255),
            accent_soft: Rgba::hex(0x064E3B, 255),
            warning: Rgba::hex(0xF59E0B, 255),
            warning_soft: Rgba::hex(0x78350F, 255),
            danger: Rgba::hex(0xEF4444, 255),
            danger_soft: Rgba::hex(0x7F1D1D, 255),
            text_primary: Rgba::hex(0xF8FAFC, 255),
            text_secondary: Rgba::hex(0xCBD5E1, 255),
            text_muted: Rgba::hex(0x94A3B8, 255),
            sidebar: Rgba::hex(0x0E1526, 255),
            notch_bg: Rgba::hex(0x090C12, 248),
            notch_border: Rgba::hex(0x26334D, 210),
        }
    }

    pub const fn light() -> Self {
        Self {
            is_dark: false,
            canvas: Rgba::hex(0xF3F6FB, 255),
            surface: Rgba::hex(0xFFFFFF, 255),
            surface_elevated: Rgba::hex(0xF8FAFC, 255),
            surface_subtle: Rgba::hex(0xEEF2F7, 255),
            border: Rgba::hex(0xDCE3EE, 255),
            border_strong: Rgba::hex(0xC4D0E2, 255),
            primary: Rgba::hex(0x1D4ED8, 255),
            primary_soft: Rgba::hex(0xDBEAFE, 255),
            accent: Rgba::hex(0x059669, 255),
            accent_soft: Rgba::hex(0xD1FAE5, 255),
            warning: Rgba::hex(0xD97706, 255),
            warning_soft: Rgba::hex(0xFEF3C7, 255),
            danger: Rgba::hex(0xDC2626, 255),
            danger_soft: Rgba::hex(0xFEE2E2, 255),
            text_primary: Rgba::hex(0x0F172A, 255),
            text_secondary: Rgba::hex(0x334155, 255),
            text_muted: Rgba::hex(0x475569, 255),
            sidebar: Rgba::hex(0xEAEFF7, 255),
            notch_bg: Rgba::hex(0x0B0F17, 244),
            notch_border: Rgba::hex(0x334155, 190),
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
    Trash,
    Refresh,
    Plus,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    Download,
    Upload,
    Shield,
    Lock,
    Sun,
    Moon,
    Monitor,
    Home,
    Sparkles,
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
}

impl<'a> Canvas<'a> {
    pub fn new(pm: &'a mut Pixmap, scale: f32) -> Self {
        Self {
            pm,
            scale: scale.clamp(1.0, 3.0),
        }
    }

    pub fn fill_all(&mut self, color: Rgba) {
        self.pm.fill(color.to_skia());
    }

    pub fn fill_rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgba) {
        let s = self.scale;
        if let Some(path) = rrect_path(x * s, y * s, w * s, h * s, r * s) {
            self.pm.fill_path(&path, &color.to_paint(), FillRule::Winding, Transform::identity(), None);
        }
    }

    pub fn stroke_rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, stroke_w: f32, color: Rgba) {
        let s = self.scale;
        if let Some(path) = rrect_path(x * s, y * s, w * s, h * s, r * s) {
            let stroke = Stroke {
                width: (stroke_w * s).max(0.75),
                ..Default::default()
            };
            self.pm.stroke_path(&path, &color.to_paint(), &stroke, Transform::identity(), None);
        }
    }

    pub fn fill_notch(&mut self, x: f32, w: f32, h: f32, r: f32, ear: f32, color: Rgba) {
        let s = self.scale;
        if let Some(path) = notch_ear_path(x * s, w * s, h * s, r * s, ear * s) {
            self.pm.fill_path(&path, &color.to_paint(), FillRule::Winding, Transform::identity(), None);
        }
    }

    pub fn stroke_notch(&mut self, x: f32, w: f32, h: f32, r: f32, ear: f32, stroke_w: f32, color: Rgba) {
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
        if r <= 0.1 {
            return;
        }
        let s = self.scale;
        if let Some(path) = PathBuilder::from_circle(cx * s, cy * s, r * s) {
            self.pm.fill_path(&path, &color.to_paint(), FillRule::Winding, Transform::identity(), None);
        }
    }

    pub fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32, stroke_w: f32, color: Rgba) {
        if r <= 0.1 {
            return;
        }
        let s = self.scale;
        if let Some(path) = PathBuilder::from_circle(cx * s, cy * s, r * s) {
            let stroke = Stroke {
                width: (stroke_w * s).max(0.75),
                ..Default::default()
            };
            self.pm.stroke_path(&path, &color.to_paint(), &stroke, Transform::identity(), None);
        }
    }

    pub fn draw_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, color: Rgba) {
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
        let span = end_rad - start_rad;
        if span <= 0.005 || r_mid <= 1.0 {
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

    pub fn draw_text(&mut self, fonts: &mut FontBook, text: &str, x: f32, y_baseline: f32, face: FontFace, px: f32, color: Rgba) {
        if text.is_empty() || color.a == 0 {
            return;
        }
        let s = self.scale;
        let real_px = px * s;
        let mut cursor_x = x * s;
        let base_y = y_baseline * s;
        let fb_w = self.pm.width() as i32;
        let fb_h = self.pm.height() as i32;
        let pixels = self.pm.data_mut();

        let src_a_norm = color.a as u32;
        let cr = color.r as u32;
        let cg = color.g as u32;
        let cb = color.b as u32;

        for ch in text.chars() {
            let g = fonts.glyph(face, real_px, ch);
            let gx = cursor_x.round() as i32 + g.xmin;
            let gy = base_y.round() as i32 - g.height as i32 - g.ymin;
            if g.width > 0 && g.height > 0 {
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
                        let cov = g.bitmap[row_off + col] as u32;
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
        let w = fonts.measure(text, face, px);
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
        let paint = col.to_paint();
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
        let sw = (size * 0.11).max(1.1);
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
                    self.pm.fill_path(&p, &color.to_paint(), FillRule::Winding, Transform::identity(), None);
                }
            }
            IconKind::Bell => {
                self.stroke_rrect(cx - r * 0.62, cy - r * 0.72, r * 1.24, r * 1.1, r * 0.55, sw, color);
                self.draw_line(cx - r * 0.82, cy + r * 0.42, cx + r * 0.82, cy + r * 0.42, sw, color);
                self.fill_circle(cx, cy + r * 0.78, sw * 0.7, color);
            }
            IconKind::Wallet => {
                self.stroke_rrect(cx - r * 0.88, cy - r * 0.62, r * 1.76, r * 1.24, r * 0.22, sw, color);
                self.draw_line(cx + r * 0.22, cy, cx + r * 0.88, cy, sw, color);
                self.fill_circle(cx + r * 0.42, cy, sw * 0.55, color);
            }
            IconKind::Flame => {
                let s = self.scale;
                let mut pb = PathBuilder::new();
                pb.move_to(cx * s, (cy - r * 0.95) * s);
                pb.quad_to((cx + r * 0.92) * s, (cy - r * 0.05) * s, (cx + r * 0.55) * s, (cy + r * 0.72) * s);
                pb.quad_to(cx * s, (cy + r * 1.1) * s, (cx - r * 0.55) * s, (cy + r * 0.72) * s);
                pb.quad_to((cx - r * 0.92) * s, (cy - r * 0.05) * s, cx * s, (cy - r * 0.95) * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.pm.fill_path(&p, &color.to_paint(), FillRule::Winding, Transform::identity(), None);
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
            IconKind::Trash => {
                self.draw_line(cx - r * 0.75, cy - r * 0.52, cx + r * 0.75, cy - r * 0.52, sw, color);
                self.draw_line(cx - r * 0.25, cy - r * 0.78, cx + r * 0.25, cy - r * 0.78, sw, color);
                self.stroke_rrect(cx - r * 0.55, cy - r * 0.52, r * 1.1, r * 1.32, r * 0.15, sw, color);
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
            IconKind::Upload => {
                self.draw_line(cx, cy + r * 0.36, cx, cy - r * 0.72, sw, color);
                self.draw_line(cx - r * 0.42, cy - r * 0.32, cx, cy - r * 0.75, sw, color);
                self.draw_line(cx + r * 0.42, cy - r * 0.32, cx, cy - r * 0.75, sw, color);
                self.draw_line(cx - r * 0.75, cy + r * 0.72, cx + r * 0.75, cy + r * 0.72, sw, color);
            }
            IconKind::Shield => {
                let s = self.scale;
                let mut pb = PathBuilder::new();
                pb.move_to(cx * s, (cy - r * 0.88) * s);
                pb.line_to((cx + r * 0.75) * s, (cy - r * 0.56) * s);
                pb.line_to((cx + r * 0.65) * s, (cy + r * 0.12) * s);
                pb.quad_to((cx + r * 0.45) * s, (cy + r * 0.66) * s, cx * s, (cy + r * 0.9) * s);
                pb.quad_to((cx - r * 0.45) * s, (cy + r * 0.66) * s, (cx - r * 0.65) * s, (cy + r * 0.12) * s);
                pb.line_to((cx - r * 0.75) * s, (cy - r * 0.56) * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    let st = Stroke { width: sw * s, ..Default::default() };
                    self.pm.stroke_path(&p, &color.to_paint(), &st, Transform::identity(), None);
                }
            }
            IconKind::Lock => {
                self.stroke_rrect(cx - r * 0.68, cy - r * 0.08, r * 1.36, r * 0.92, r * 0.18, sw, color);
                self.stroke_rrect(cx - r * 0.42, cy - r * 0.78, r * 0.84, r * 0.82, r * 0.42, sw, color);
            }
            IconKind::Sun => {
                self.stroke_circle(cx, cy, r * 0.42, sw, color);
                for i in 0..8 {
                    let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                    self.draw_line(
                        cx + a.cos() * r * 0.66,
                        cy + a.sin() * r * 0.66,
                        cx + a.cos() * r * 0.95,
                        cy + a.sin() * r * 0.95,
                        sw,
                        color,
                    );
                }
            }
            IconKind::Moon => {
                self.fill_arc_ring(cx + r * 0.15, cy, r * 0.68, sw * 1.3, 0.9, 5.2, color);
            }
            IconKind::Monitor => {
                self.stroke_rrect(cx - r * 0.88, cy - r * 0.68, r * 1.76, r * 1.12, r * 0.16, sw, color);
                self.draw_line(cx, cy + r * 0.44, cx, cy + r * 0.78, sw, color);
                self.draw_line(cx - r * 0.42, cy + r * 0.78, cx + r * 0.42, cy + r * 0.78, sw, color);
            }
            IconKind::Home => {
                self.draw_line(cx - r * 0.85, cy - r * 0.05, cx, cy - r * 0.82, sw, color);
                self.draw_line(cx, cy - r * 0.82, cx + r * 0.85, cy - r * 0.05, sw, color);
                self.stroke_rrect(cx - r * 0.58, cy - r * 0.18, r * 1.16, r * 0.98, r * 0.12, sw, color);
            }
            IconKind::Sparkles => {
                self.draw_ai_provider_icon("gemini", cx, cy, size, false);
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
                pb.move_to((cx - r * 0.48) * s, (cy - r * 0.72) * s);
                pb.line_to((cx + r * 0.68) * s, cy * s);
                pb.line_to((cx - r * 0.48) * s, (cy + r * 0.72) * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.pm.fill_path(&p, &color.to_paint(), FillRule::Winding, Transform::identity(), None);
                }
            }
            IconKind::Pause => {
                self.fill_rrect(cx - r * 0.56, cy - r * 0.68, r * 0.36, r * 1.36, r * 0.1, color);
                self.fill_rrect(cx + r * 0.2, cy - r * 0.68, r * 0.36, r * 1.36, r * 0.1, color);
            }
            IconKind::SkipPrev => {
                let s = self.scale;
                self.fill_rrect(cx - r * 0.72, cy - r * 0.62, r * 0.22, r * 1.24, r * 0.08, color);
                let mut pb = PathBuilder::new();
                pb.move_to((cx + r * 0.66) * s, (cy - r * 0.62) * s);
                pb.line_to((cx - r * 0.36) * s, cy * s);
                pb.line_to((cx + r * 0.66) * s, (cy + r * 0.62) * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.pm.fill_path(&p, &color.to_paint(), FillRule::Winding, Transform::identity(), None);
                }
            }
            IconKind::SkipNext => {
                let s = self.scale;
                self.fill_rrect(cx + r * 0.5, cy - r * 0.62, r * 0.22, r * 1.24, r * 0.08, color);
                let mut pb = PathBuilder::new();
                pb.move_to((cx - r * 0.66) * s, (cy - r * 0.62) * s);
                pb.line_to((cx + r * 0.36) * s, cy * s);
                pb.line_to((cx - r * 0.66) * s, (cy + r * 0.62) * s);
                pb.close();
                if let Some(p) = pb.finish() {
                    self.pm.fill_path(&p, &color.to_paint(), FillRule::Winding, Transform::identity(), None);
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
                    self.pm.fill_path(&p, &color.to_paint(), FillRule::Winding, Transform::identity(), None);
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
                    self.pm.fill_path(&p, &color.to_paint(), FillRule::Winding, Transform::identity(), None);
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
                    self.pm.fill_path(&p, &color.to_paint(), FillRule::Winding, Transform::identity(), None);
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
        }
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
            1.0,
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
        self.fill_rrect(x, y, size, size, 10.0, Rgba::hex(0xFFFFFF, 255));
        let Ok(code) = QrCode::new(payload.as_bytes()) else {
            return;
        };
        let modules = code.width();
        if modules == 0 {
            return;
        }
        let pad = 10.0f32;
        let inner = (size - pad * 2.0).max(16.0);
        let cell = inner / modules as f32;
        let dark = Rgba::hex(0x0F172A, 255);
        for row in 0..modules {
            for col in 0..modules {
                if code[(col, row)] == QrColor::Dark {
                    self.fill_rrect(
                        x + pad + col as f32 * cell,
                        y + pad + row as f32 * cell,
                        cell + 0.15,
                        cell + 0.15,
                        0.0,
                        dark,
                    );
                }
            }
        }
    }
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
