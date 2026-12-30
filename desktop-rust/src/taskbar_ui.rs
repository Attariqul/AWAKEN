use crate::anim::exp_smooth;
use crate::gfx::{copy_premul_rgba_to_bgra, point_in, Canvas, FontBook, FontFace, IconKind, Rgba, ThemePalette};
use crate::taskbar_sys::{IconCache, TaskbarItem};
use crate::win_sys::SystemStats;
use chrono::{Datelike, Local, Timelike};
use std::collections::HashMap;
use std::path::Path;
use tiny_skia::Pixmap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskbarAction {
    StartConsole,
    OpenExplorer,
    Search,
    AppClick(String),
    ToggleMute,
    Notifications,
    ShowDesktop,
}

#[derive(Clone, Debug)]
pub struct TaskbarHit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: TaskbarAction,
}

pub fn hit_test(hits: &[TaskbarHit], x: f32, y: f32) -> Option<TaskbarAction> {
    for h in hits.iter().rev() {
        if x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h {
            return Some(h.action.clone());
        }
    }
    None
}

#[derive(Clone, Debug)]
pub struct TaskbarViewModel {
    pub is_dark: bool,
    pub show_sys_stats: bool,
    pub items: Vec<TaskbarItem>,
    pub sys_stats: SystemStats,
    pub volume_pct: Option<u8>,
    pub muted: bool,
    pub battery_pct: Option<u8>,
    pub ac_plugged: bool,
    pub unread_notifications: usize,
    pub clock_hhmm: String,
    pub date_short: String,
    pub hover_pos: Option<(f32, f32)>,
    pub hover_anim: HashMap<String, f32>,
    pub volume_zone_x: (f32, f32),
}

impl Default for TaskbarViewModel {
    fn default() -> Self {
        let mut vm = Self {
            is_dark: true,
            show_sys_stats: true,
            items: Vec::new(),
            sys_stats: SystemStats::default(),
            volume_pct: Some(68),
            muted: false,
            battery_pct: None,
            ac_plugged: false,
            unread_notifications: 0,
            clock_hhmm: String::new(),
            date_short: String::new(),
            hover_pos: None,
            hover_anim: HashMap::new(),
            volume_zone_x: (0.0, 0.0),
        };
        vm.refresh_clock();
        vm
    }
}

impl TaskbarViewModel {
    pub fn refresh_clock(&mut self) {
        let now = Local::now();
        self.clock_hhmm = format!("{:02}:{:02}", now.hour(), now.minute());
        self.date_short = format!("{:02}/{:02}/{:04}", now.day(), now.month(), now.year());
    }

    pub fn hovered_app_key(&self, hits: &[TaskbarHit]) -> Option<String> {
        let (px, py) = self.hover_pos?;
        match hit_test(hits, px, py) {
            Some(TaskbarAction::StartConsole) => Some("__start".into()),
            Some(TaskbarAction::OpenExplorer) => Some("__exp".into()),
            Some(TaskbarAction::Search) => Some("__search".into()),
            Some(TaskbarAction::Notifications) => Some("__notif".into()),
            Some(TaskbarAction::ToggleMute) => Some("__vol".into()),
            Some(TaskbarAction::AppClick(k)) => Some(k),
            _ => None,
        }
    }

    pub fn step_animations(&mut self, dt: f32, hovered_key: Option<&str>) -> bool {
        let mut animating = false;
        let mut keys: Vec<String> = self.items.iter().map(|i| i.app_key.clone()).collect();
        for k in ["__start", "__exp", "__search", "__notif", "__vol"] {
            keys.push(k.to_string());
        }
        for key in keys {
            let target = if hovered_key == Some(key.as_str()) { 1.0 } else { 0.0 };
            let cur = self.hover_anim.get(&key).copied().unwrap_or(0.0);
            let next = exp_smooth(cur, target, 18.0, dt);
            if (next - target).abs() > 0.01 {
                self.hover_anim.insert(key, next);
                animating = true;
            } else if target <= 0.0 {
                self.hover_anim.remove(&key);
            } else {
                self.hover_anim.insert(key, target);
            }
        }
        animating
    }
}

pub struct TaskbarRenderer {
    fonts: FontBook,
    pub icons: IconCache,
    pixmap: Option<Pixmap>,
}

impl Default for TaskbarRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskbarRenderer {
    pub fn new() -> Self {
        Self {
            fonts: FontBook::new(),
            icons: IconCache::new(),
            pixmap: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_to_bgra(
        &mut self,
        vm: &mut TaskbarViewModel,
        logical_w: f32,
        logical_h: f32,
        dpi: f32,
        dst_bgra: &mut [u8],
        fb_w: u32,
        fb_h: u32,
        hits: &mut Vec<TaskbarHit>,
    ) {
        hits.clear();
        let need_new = self
            .pixmap
            .as_ref()
            .map(|p| p.width() != fb_w || p.height() != fb_h)
            .unwrap_or(true);
        if need_new {
            self.pixmap = Pixmap::new(fb_w.max(1), fb_h.max(1));
        }
        let Some(mut pm) = self.pixmap.take() else {
            return;
        };

        let pal = if vm.is_dark {
            ThemePalette::dark()
        } else {
            ThemePalette::light()
        };
        let bg = if vm.is_dark {
            Rgba::hex(0x09090B, 255)
        } else {
            Rgba::hex(0xF4F4F5, 255)
        };
        let hover_bg = if vm.is_dark {
            Rgba::hex(0x1E1E23, 255)
        } else {
            Rgba::hex(0xE4E4E7, 255)
        };
        let active_bg = if vm.is_dark {
            Rgba::hex(0x1A1A1F, 255)
        } else {
            Rgba::hex(0xE4E4E7, 255)
        };

        let mut c = Canvas::new(&mut pm, dpi);
        c.fill_all(bg);
        c.draw_line(0.0, 0.5, logical_w, 0.5, 1.0, pal.border);

        let cy = logical_h * 0.5;
        let btn_h = (logical_h - 14.0).clamp(26.0, 34.0);
        let btn_y = (logical_h - btn_h) * 0.5 - 1.0;

        // ---- Left Zone: Start AwakenMark, File Explorer, Search pill ----
        let mut lx = 10.0;

        // Start (AwakenMark)
        let start_hov = point_in(vm.hover_pos, lx, btn_y, 34.0, btn_h);
        let start_fill = if start_hov {
            hover_bg
        } else {
            pal.surface
        };
        c.fill_rrect(lx, btn_y, 34.0, btn_h, 9.0, start_fill);
        c.stroke_rrect(lx, btn_y, 34.0, btn_h, 9.0, 0.9, pal.border);
        c.draw_icon(IconKind::AwakenMark, lx + 17.0, cy + 0.5, 16.5, pal.text_primary);
        hits.push(TaskbarHit {
            x: lx,
            y: 0.0,
            w: 34.0,
            h: logical_h,
            action: TaskbarAction::StartConsole,
        });
        lx += 40.0;

        // File Explorer quick button
        let exp_hov = point_in(vm.hover_pos, lx, btn_y, 34.0, btn_h);
        if exp_hov {
            c.fill_rrect(lx, btn_y, 34.0, btn_h, 9.0, hover_bg);
        }
        c.draw_icon(
            IconKind::Folder,
            lx + 17.0,
            cy,
            16.5,
            if exp_hov { pal.text_primary } else { pal.text_secondary },
        );
        hits.push(TaskbarHit {
            x: lx,
            y: 0.0,
            w: 34.0,
            h: logical_h,
            action: TaskbarAction::OpenExplorer,
        });
        lx += 40.0;

        // Search capsule
        let search_w = if logical_w >= 1100.0 { 164.0 } else { 112.0 };
        let search_hov = point_in(vm.hover_pos, lx, btn_y + 1.0, search_w, btn_h - 2.0);
        c.fill_rrect(
            lx,
            btn_y + 1.0,
            search_w,
            btn_h - 2.0,
            9.0,
            if search_hov { hover_bg } else { pal.surface },
        );
        c.stroke_rrect(lx, btn_y + 1.0, search_w, btn_h - 2.0, 9.0, 0.9, pal.border);
        c.draw_icon(IconKind::Search, lx + 16.0, cy, 13.0, pal.text_muted);
        c.draw_text(&mut self.fonts, "Cari...", lx + 30.0, cy + 4.0, FontFace::InterReg, 11.5, pal.text_muted);
        if search_w >= 150.0 {
            c.fill_rrect(lx + search_w - 64.0, cy - 8.5, 56.0, 17.0, 5.0, pal.surface_elevated);
            c.draw_text_centered(&mut self.fonts, "Alt+Space", lx + search_w - 36.0, cy + 3.0, FontFace::GeistReg, 8.6, pal.text_secondary);
        }
        hits.push(TaskbarHit {
            x: lx,
            y: 0.0,
            w: search_w,
            h: logical_h,
            action: TaskbarAction::Search,
        });
        let left_end = lx + search_w + 16.0;

        // ---- Right Zone: Show Desktop, Clock/Date, Notifications, Battery, Volume, CPU/RAM ----
        let mut rx = logical_w;

        // Show Desktop 6px strip
        rx -= 8.0;
        let sd_hov = point_in(vm.hover_pos, rx, 0.0, 8.0, logical_h);
        c.draw_line(rx, 8.0, rx, logical_h - 8.0, 1.0, pal.border_strong);
        if sd_hov {
            c.fill_rrect(rx + 1.0, 2.0, 6.0, logical_h - 4.0, 2.0, hover_bg);
        }
        hits.push(TaskbarHit {
            x: rx,
            y: 0.0,
            w: 8.0,
            h: logical_h,
            action: TaskbarAction::ShowDesktop,
        });

        // Clock & Date (tabular Geist)
        rx -= 8.0;
        let clock_w = 74.0;
        rx -= clock_w;
        c.draw_text_centered(
            &mut self.fonts,
            &vm.clock_hhmm,
            rx + clock_w * 0.5,
            cy - 1.5,
            FontFace::GeistSemi,
            12.0,
            pal.text_primary,
        );
        c.draw_text_centered(
            &mut self.fonts,
            &vm.date_short,
            rx + clock_w * 0.5,
            cy + 12.0,
            FontFace::GeistReg,
            9.5,
            pal.text_muted,
        );
        rx -= 6.0;

        // Notifications bell + unread badge
        let notif_w = 34.0;
        rx -= notif_w;
        let n_hov = point_in(vm.hover_pos, rx, btn_y, notif_w, btn_h);
        if n_hov {
            c.fill_rrect(rx, btn_y, notif_w, btn_h, 8.0, hover_bg);
        }
        c.draw_icon(
            IconKind::Bell,
            rx + notif_w * 0.5,
            cy,
            14.5,
            if vm.unread_notifications > 0 || n_hov {
                pal.text_primary
            } else {
                pal.text_secondary
            },
        );
        if vm.unread_notifications > 0 {
            c.fill_circle(rx + notif_w - 9.0, cy - 6.0, 4.0, pal.accent);
        }
        hits.push(TaskbarHit {
            x: rx,
            y: 0.0,
            w: notif_w,
            h: logical_h,
            action: TaskbarAction::Notifications,
        });
        rx -= 4.0;

        // Battery pill (only when present)
        if let Some(pct) = vm.battery_pct {
            let bat_w = 52.0;
            rx -= bat_w;
            c.fill_rrect(rx, btn_y + 3.0, bat_w, btn_h - 6.0, 8.0, pal.surface);
            c.stroke_rrect(rx, btn_y + 3.0, bat_w, btn_h - 6.0, 8.0, 0.8, pal.border);
            let bat_col = if vm.ac_plugged {
                pal.accent
            } else if pct <= 20 {
                pal.danger
            } else {
                pal.text_secondary
            };
            c.draw_icon(
                if vm.ac_plugged { IconKind::Bolt } else { IconKind::Battery },
                rx + 12.0,
                cy,
                12.5,
                bat_col,
            );
            c.draw_text(
                &mut self.fonts,
                &format!("{pct}%"),
                rx + 22.0,
                cy + 3.8,
                FontFace::GeistSemi,
                10.0,
                pal.text_primary,
            );
            rx -= 6.0;
        }

        // Volume pill (scroll wheel adjusts system volume, click toggles mute)
        let vol_w = 56.0;
        rx -= vol_w;
        vm.volume_zone_x = (rx, rx + vol_w);
        let v_hov = point_in(vm.hover_pos, rx, btn_y, vol_w, btn_h);
        if v_hov {
            c.fill_rrect(rx, btn_y + 2.0, vol_w, btn_h - 4.0, 8.0, hover_bg);
        }
        let vol_icon = if vm.muted || vm.volume_pct == Some(0) {
            IconKind::VolumeMute
        } else {
            IconKind::Volume
        };
        c.draw_icon(
            vol_icon,
            rx + 14.0,
            cy,
            14.0,
            if vm.muted { pal.text_muted } else { pal.text_secondary },
        );
        let vol_lbl = vm
            .volume_pct
            .map(|v| format!("{v}%"))
            .unwrap_or_else(|| "--".into());
        c.draw_text(&mut self.fonts, &vol_lbl, rx + 25.0, cy + 3.8, FontFace::GeistSemi, 10.2, pal.text_primary);
        hits.push(TaskbarHit {
            x: rx,
            y: 0.0,
            w: vol_w,
            h: logical_h,
            action: TaskbarAction::ToggleMute,
        });
        rx -= 6.0;

        // Optional CPU/RAM pill
        if vm.show_sys_stats && logical_w >= 860.0 {
            let st_w = 116.0;
            rx -= st_w;
            c.fill_rrect(rx, btn_y + 3.0, st_w, btn_h - 6.0, 8.0, pal.surface);
            c.stroke_rrect(rx, btn_y + 3.0, st_w, btn_h - 6.0, 8.0, 0.8, pal.border);
            c.draw_text_centered(
                &mut self.fonts,
                &format!("CPU {}%  ·  RAM {}%", vm.sys_stats.cpu_pct, vm.sys_stats.ram_pct),
                rx + st_w * 0.5,
                cy + 3.4,
                FontFace::GeistReg,
                9.5,
                pal.text_secondary,
            );
            rx -= 10.0;
        }
        let right_start = rx;

        // ---- Center Zone: Pinned + Running Apps ----
        let slot_w = 40.0;
        let slot_gap = 4.0;
        let avail = (right_start - left_end).max(0.0);
        let max_slots = ((avail + slot_gap) / (slot_w + slot_gap)).floor().max(0.0) as usize;
        let show_count = vm.items.len().min(max_slots);
        let total_w = if show_count > 0 {
            show_count as f32 * slot_w + (show_count - 1) as f32 * slot_gap
        } else {
            0.0
        };
        let center_x = ((logical_w - total_w) * 0.5).clamp(left_end, (right_start - total_w).max(left_end));

        let mut hovered_label: Option<(f32, String)> = None;
        for (i, item) in vm.items.iter().take(show_count).enumerate() {
            let sx = center_x + i as f32 * (slot_w + slot_gap);
            let h_anim = vm.hover_anim.get(&item.app_key).copied().unwrap_or(0.0);
            let is_hov = point_in(vm.hover_pos, sx, 0.0, slot_w, logical_h);
            if item.active {
                c.fill_rrect(sx, btn_y, slot_w, btn_h, 9.0, active_bg);
                c.stroke_rrect(sx, btn_y, slot_w, btn_h, 9.0, 0.8, pal.border_strong);
            } else if is_hov || h_anim > 0.02 {
                let alpha = ((if is_hov { 1.0 } else { h_anim }) * 255.0).round() as u8;
                c.fill_rrect(sx, btn_y, slot_w, btn_h, 9.0, hover_bg.with_alpha(alpha));
            }
            if is_hov {
                hovered_label = Some((sx + slot_w * 0.5, item.display_name.clone()));
            }

            let icx = sx + slot_w * 0.5;
            if item.app_key == "awaken:console" {
                c.draw_icon(IconKind::AwakenMark, icx, cy - 0.5, 16.5, pal.text_primary);
            } else if item.app_key == "awaken:explorer" {
                c.draw_icon(IconKind::Folder, icx, cy - 0.5, 17.5, pal.text_primary);
            } else {
                let first_hwnd = item.windows.first().map(|w| w.hwnd).unwrap_or(0);
                if let Some(icon_pm) = self.icons.get_or_load(&item.app_key, first_hwnd, &item.exe_path) {
                    c.draw_pixmap_scaled(icon_pm, icx - 10.5, cy - 11.0, 21.0, 21.0);
                } else {
                    c.fill_rrect(icx - 10.0, cy - 10.5, 20.0, 20.0, 5.0, pal.surface_elevated);
                    c.stroke_rrect(icx - 10.0, cy - 10.5, 20.0, 20.0, 5.0, 0.7, pal.border_strong);
                    let initial = item
                        .display_name
                        .chars()
                        .next()
                        .unwrap_or('A')
                        .to_uppercase()
                        .to_string();
                    c.draw_text_centered(&mut self.fonts, &initial, icx, cy + 3.2, FontFace::GeistSemi, 10.5, pal.text_primary);
                }
            }

            // Bottom indicator: active pill vs zinc dot for running background window
            if item.active {
                c.fill_rrect(icx - 8.0, logical_h - 4.5, 16.0, 2.5, 1.25, pal.primary);
            } else if !item.windows.is_empty() {
                c.fill_rrect(icx - 3.0, logical_h - 4.5, 6.0, 2.5, 1.25, pal.text_muted);
            }

            // Multi-window count badge
            if item.windows.len() > 1 {
                let bx = sx + slot_w - 8.0;
                let by = btn_y + 5.0;
                c.fill_circle(bx, by, 6.5, pal.primary);
                c.draw_text_centered(
                    &mut self.fonts,
                    &item.windows.len().min(9).to_string(),
                    bx,
                    by + 3.0,
                    FontFace::GeistSemi,
                    8.0,
                    if vm.is_dark { Rgba::hex(0x09090B, 255) } else { Rgba::hex(0xFFFFFF, 255) },
                );
            }

            hits.push(TaskbarHit {
                x: sx,
                y: 0.0,
                w: slot_w,
                h: logical_h,
                action: TaskbarAction::AppClick(item.app_key.clone()),
            });
        }

        // Subtle inline label to the right of app group when hovered & plenty of room
        if let Some((_cx, title)) = hovered_label {
            let lx_lbl = center_x + total_w + 14.0;
            if right_start - lx_lbl > 96.0 {
                c.fill_rrect(lx_lbl, btn_y + 5.0, (right_start - lx_lbl - 8.0).min(150.0), btn_h - 10.0, 7.0, pal.surface);
                c.draw_text_ellipsized(
                    &mut self.fonts,
                    &title,
                    lx_lbl + 8.0,
                    cy + 3.5,
                    FontFace::InterMed,
                    10.2,
                    (right_start - lx_lbl - 24.0).min(134.0),
                    pal.text_secondary,
                );
            }
        }

        copy_premul_rgba_to_bgra(pm.data(), dst_bgra);
        self.pixmap = Some(pm);
    }
}

pub fn render_taskbar_previews(out_dir: &Path) -> Result<(), String> {
    use crate::taskbar_sys::{RunningWindow, TaskbarItem};
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let mut renderer = TaskbarRenderer::new();
    let lw = 1920.0f32;
    let lh = 46.0f32;
    let dpi = 1.0f32;
    let fb_w = lw as u32;
    let fb_h = lh as u32;
    let mut bgra = vec![0u8; (fb_w * fb_h * 4) as usize];
    let mut rgba = vec![0u8; bgra.len()];
    let mut hits = Vec::new();

    let items = vec![
        TaskbarItem {
            app_key: "awaken:console".into(),
            display_name: "AWAKEN".into(),
            exe_path: String::new(),
            pinned: true,
            windows: vec![],
            active: false,
        },
        TaskbarItem {
            app_key: "awaken:explorer".into(),
            display_name: "File Explorer".into(),
            exe_path: String::new(),
            pinned: true,
            windows: vec![RunningWindow {
                hwnd: 1,
                pid: 1,
                title: "D:\\laporan antigravity".into(),
                exe_path: String::new(),
                app_key: "awaken:explorer".into(),
                is_minimized: false,
                is_active: true,
            }],
            active: true,
        },
        TaskbarItem {
            app_key: "c:\\app\\code.exe".into(),
            display_name: "Code".into(),
            exe_path: String::new(),
            pinned: false,
            windows: vec![
                RunningWindow {
                    hwnd: 2,
                    pid: 2,
                    title: "AWAKEN - VS Code".into(),
                    exe_path: String::new(),
                    app_key: "c:\\app\\code.exe".into(),
                    is_minimized: false,
                    is_active: false,
                },
                RunningWindow {
                    hwnd: 3,
                    pid: 2,
                    title: "notes.md - VS Code".into(),
                    exe_path: String::new(),
                    app_key: "c:\\app\\code.exe".into(),
                    is_minimized: true,
                    is_active: false,
                },
            ],
            active: false,
        },
        TaskbarItem {
            app_key: "c:\\app\\chrome.exe".into(),
            display_name: "Chrome".into(),
            exe_path: String::new(),
            pinned: false,
            windows: vec![RunningWindow {
                hwnd: 4,
                pid: 4,
                title: "Google Chrome".into(),
                exe_path: String::new(),
                app_key: "c:\\app\\chrome.exe".into(),
                is_minimized: false,
                is_active: false,
            }],
            active: false,
        },
    ];

    for (is_dark, fname) in [(true, "taskbar_dark.png"), (false, "taskbar_light.png")] {
        let mut vm = TaskbarViewModel {
            is_dark,
            show_sys_stats: true,
            items: items.clone(),
            sys_stats: SystemStats {
                cpu_pct: 14,
                ram_pct: 52,
                ram_used_gb: 8.3,
                ram_total_gb: 16.0,
            },
            volume_pct: Some(72),
            muted: false,
            battery_pct: Some(88),
            ac_plugged: true,
            unread_notifications: 2,
            clock_hhmm: "22:45".into(),
            date_short: "29/12/2026".into(),
            hover_pos: Some((960.0, 23.0)),
            ..Default::default()
        };
        renderer.render_to_bgra(&mut vm, lw, lh, dpi, &mut bgra, fb_w, fb_h, &mut hits);
        crate::gfx::copy_premul_bgra_to_straight_rgba(&bgra, &mut rgba);
        image::save_buffer(out_dir.join(fname), &rgba, fb_w, fb_h, image::ColorType::Rgba8)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
