//! Interactive popovers for the Pure Rust AWAKEN Taskbar:
//! - App window switcher / context menu / empty taskbar menu
//! - Quick Settings (Wi-Fi, Bluetooth, Volume, Audio Output, Brightness, Theme)
//! - Calendar & Agenda popup

use crate::gfx::{
    copy_premul_rgba_to_bgra, point_in, Canvas, FontBook, FontFace, IconKind, Rgba, ThemePalette,
};
#[cfg(any(target_os = "linux", test))]
use crate::linux_kwin::{BluetoothStatus, NetworkKind, NetworkStatus, WifiNetwork};
use crate::taskbar_sys::RunningWindow;
use crate::win_audio::AudioOutputDevice;
use chrono::{Datelike, NaiveDate};
use std::collections::HashSet;
use tiny_skia::Pixmap;

// =========================================================================
// 1. Taskbar Context / Window Switcher Menu
// =========================================================================

#[derive(Clone, Debug)]
pub enum TaskbarMenuKind {
    AppWindows {
        app_key: String,
        display_name: String,
        exe_path: String,
        pinned: bool,
        windows: Vec<RunningWindow>,
    },
    AppContext {
        app_key: String,
        display_name: String,
        exe_path: String,
        pinned: bool,
        windows: Vec<RunningWindow>,
    },
    EmptyBar {
        show_sys_stats: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskbarPopupAction {
    FocusWindow(isize),
    MinimizeWindow(isize),
    MaximizeWindow(isize),
    CloseWindow(isize),
    CloseAll(String),
    LaunchNew(String),
    TogglePin(String, String),
    OpenTaskbarSettings,
    ToggleSysStats,
    TogglePlasmaPanel,
    Dismiss,
}

#[derive(Clone, Debug)]
pub struct PopupHit<A> {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: A,
}

pub fn hit_test_popup<A: Clone>(hits: &[PopupHit<A>], x: f32, y: f32) -> Option<A> {
    for h in hits.iter().rev() {
        if x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h {
            return Some(h.action.clone());
        }
    }
    None
}

pub struct TaskbarPopupRenderer {
    fonts: FontBook,
    pixmap: Option<Pixmap>,
}

impl Default for TaskbarPopupRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskbarPopupRenderer {
    pub fn new() -> Self {
        Self {
            fonts: FontBook::new(),
            pixmap: None,
        }
    }

    pub fn compute_size(kind: &TaskbarMenuKind) -> (f32, f32) {
        match kind {
            TaskbarMenuKind::AppWindows { windows, .. } => {
                let rows = windows.len().clamp(1, 8) as f32;
                (292.0, 40.0 + rows * 36.0 + 40.0)
            }
            TaskbarMenuKind::AppContext { windows, .. } => {
                let win_rows = windows.len().min(5) as f32;
                let extra = if win_rows > 0.0 {
                    win_rows * 30.0 + 10.0 + 30.0 // list + divider + Close/CloseAll
                } else {
                    0.0
                };
                let max_min = if !windows.is_empty() { 60.0 } else { 0.0 };
                (272.0, 38.0 + extra + 68.0 + max_min)
            }
            TaskbarMenuKind::EmptyBar { .. } => (240.0, 124.0),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_to_bgra(
        &mut self,
        kind: &TaskbarMenuKind,
        is_dark: bool,
        hover_pos: Option<(f32, f32)>,
        logical_w: f32,
        logical_h: f32,
        dpi: f32,
        dst_bgra: &mut [u8],
        fb_w: u32,
        fb_h: u32,
        hits: &mut Vec<PopupHit<TaskbarPopupAction>>,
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
        let pal = if is_dark {
            ThemePalette::dark()
        } else {
            ThemePalette::light()
        };
        let mut c = Canvas::new(&mut pm, dpi);
        c.fill_all(Rgba::new(0, 0, 0, 0));
        c.fill_rrect(1.0, 1.0, logical_w - 2.0, logical_h - 2.0, 12.0, pal.surface);
        c.stroke_rrect(1.0, 1.0, logical_w - 2.0, logical_h - 2.0, 12.0, 1.0, pal.border_strong);

        let mut y = 10.0;
        let pad = 8.0;
        let inner_w = logical_w - pad * 2.0;

        match kind {
            TaskbarMenuKind::AppWindows {
                display_name,
                exe_path,
                windows,
                ..
            } => {
                c.draw_text_ellipsized(
                    &mut self.fonts,
                    display_name,
                    14.0,
                    y + 15.0,
                    FontFace::InterSemi,
                    11.5,
                    inner_w - 16.0,
                    pal.text_secondary,
                );
                y += 26.0;
                c.draw_line(10.0, y, logical_w - 10.0, y, 1.0, pal.border);
                y += 6.0;
                for win in windows.iter().take(8) {
                    let row_h = 34.0;
                    let hov = point_in(hover_pos, pad, y, inner_w - 28.0, row_h);
                    if win.is_active {
                        c.fill_rrect(pad, y, inner_w, row_h, 8.0, pal.surface_elevated);
                    } else if hov {
                        c.fill_rrect(pad, y, inner_w, row_h, 8.0, pal.surface_subtle);
                    }
                    let dot_col = if win.is_active {
                        pal.accent
                    } else if win.is_minimized {
                        pal.text_muted.mul_alpha(0.5)
                    } else {
                        pal.text_secondary
                    };
                    c.fill_circle(pad + 12.0, y + row_h * 0.5, 3.0, dot_col);
                    c.draw_text_ellipsized(
                        &mut self.fonts,
                        &win.title,
                        pad + 24.0,
                        y + 21.0,
                        if win.is_active { FontFace::InterSemi } else { FontFace::InterReg },
                        11.2,
                        inner_w - 60.0,
                        if win.is_minimized { pal.text_muted } else { pal.text_primary },
                    );
                    hits.push(PopupHit {
                        x: pad,
                        y,
                        w: inner_w - 28.0,
                        h: row_h,
                        action: TaskbarPopupAction::FocusWindow(win.hwnd),
                    });
                    // Close button
                    let cx = logical_w - pad - 24.0;
                    let c_hov = point_in(hover_pos, cx, y + 5.0, 22.0, 24.0);
                    if c_hov {
                        c.fill_rrect(cx, y + 5.0, 22.0, 24.0, 6.0, pal.danger.mul_alpha(0.25));
                    }
                    c.draw_icon(
                        IconKind::Close,
                        cx + 11.0,
                        y + row_h * 0.5,
                        9.5,
                        if c_hov { pal.danger } else { pal.text_muted },
                    );
                    hits.push(PopupHit {
                        x: cx,
                        y: y + 4.0,
                        w: 24.0,
                        h: 26.0,
                        action: TaskbarPopupAction::CloseWindow(win.hwnd),
                    });
                    y += row_h + 2.0;
                }
                c.draw_line(10.0, y + 2.0, logical_w - 10.0, y + 2.0, 1.0, pal.border);
                y += 6.0;
                draw_menu_row(
                    &mut c,
                    &mut self.fonts,
                    &pal,
                    hover_pos,
                    pad,
                    y,
                    inner_w,
                    28.0,
                    IconKind::Plus,
                    "Buka jendela baru",
                    pal.text_primary,
                );
                hits.push(PopupHit {
                    x: pad,
                    y,
                    w: inner_w,
                    h: 28.0,
                    action: TaskbarPopupAction::LaunchNew(exe_path.clone()),
                });
            }
            TaskbarMenuKind::AppContext {
                app_key,
                display_name,
                exe_path,
                pinned,
                windows,
            } => {
                c.draw_text_ellipsized(
                    &mut self.fonts,
                    display_name,
                    14.0,
                    y + 14.0,
                    FontFace::InterSemi,
                    11.5,
                    inner_w - 16.0,
                    pal.text_secondary,
                );
                y += 24.0;
                c.draw_line(10.0, y, logical_w - 10.0, y, 1.0, pal.border);
                y += 6.0;

                if !windows.is_empty() {
                    for win in windows.iter().take(5) {
                        draw_menu_row(
                            &mut c,
                            &mut self.fonts,
                            &pal,
                            hover_pos,
                            pad,
                            y,
                            inner_w,
                            28.0,
                            IconKind::Expand,
                            &win.title,
                            pal.text_primary,
                        );
                        hits.push(PopupHit {
                            x: pad,
                            y,
                            w: inner_w,
                            h: 28.0,
                            action: TaskbarPopupAction::FocusWindow(win.hwnd),
                        });
                        y += 30.0;
                    }
                    c.draw_line(10.0, y + 2.0, logical_w - 10.0, y + 2.0, 1.0, pal.border);
                    y += 8.0;
                }

                // Launch new
                draw_menu_row(
                    &mut c,
                    &mut self.fonts,
                    &pal,
                    hover_pos,
                    pad,
                    y,
                    inner_w,
                    28.0,
                    IconKind::Plus,
                    "Buka jendela baru",
                    pal.text_primary,
                );
                hits.push(PopupHit {
                    x: pad,
                    y,
                    w: inner_w,
                    h: 28.0,
                    action: TaskbarPopupAction::LaunchNew(exe_path.clone()),
                });
                y += 30.0;

                // Pin / Unpin
                let pin_lbl = if *pinned {
                    "Lepas sematan dari Taskbar"
                } else {
                    "Sematkan ke Taskbar"
                };
                draw_menu_row(
                    &mut c,
                    &mut self.fonts,
                    &pal,
                    hover_pos,
                    pad,
                    y,
                    inner_w,
                    28.0,
                    IconKind::Pin,
                    pin_lbl,
                    pal.text_primary,
                );
                let pin_target = if exe_path.is_empty() {
                    app_key.clone()
                } else {
                    exe_path.clone()
                };
                hits.push(PopupHit {
                    x: pad,
                    y,
                    w: inner_w,
                    h: 28.0,
                    action: TaskbarPopupAction::TogglePin(app_key.clone(), pin_target),
                });
                y += 30.0;

                if let Some(first) = windows.iter().find(|w| w.is_active).or_else(|| windows.first()) {
                    draw_menu_row(
                        &mut c,
                        &mut self.fonts,
                        &pal,
                        hover_pos,
                        pad,
                        y,
                        inner_w,
                        28.0,
                        IconKind::Minus,
                        "Minimalkan",
                        pal.text_secondary,
                    );
                    hits.push(PopupHit {
                        x: pad,
                        y,
                        w: inner_w,
                        h: 28.0,
                        action: TaskbarPopupAction::MinimizeWindow(first.hwnd),
                    });
                    y += 30.0;

                    draw_menu_row(
                        &mut c,
                        &mut self.fonts,
                        &pal,
                        hover_pos,
                        pad,
                        y,
                        inner_w,
                        28.0,
                        IconKind::Maximize,
                        "Maksimalkan / Pulihkan",
                        pal.text_secondary,
                    );
                    hits.push(PopupHit {
                        x: pad,
                        y,
                        w: inner_w,
                        h: 28.0,
                        action: TaskbarPopupAction::MaximizeWindow(first.hwnd),
                    });
                    y += 30.0;

                    let close_lbl = if windows.len() > 1 {
                        format!("Tutup semua ({})", windows.len())
                    } else {
                        "Tutup jendela".to_string()
                    };
                    draw_menu_row(
                        &mut c,
                        &mut self.fonts,
                        &pal,
                        hover_pos,
                        pad,
                        y,
                        inner_w,
                        28.0,
                        IconKind::Close,
                        &close_lbl,
                        pal.danger,
                    );
                    hits.push(PopupHit {
                        x: pad,
                        y,
                        w: inner_w,
                        h: 28.0,
                        action: if windows.len() > 1 {
                            TaskbarPopupAction::CloseAll(app_key.clone())
                        } else {
                            TaskbarPopupAction::CloseWindow(first.hwnd)
                        },
                    });
                }
            }
            TaskbarMenuKind::EmptyBar { show_sys_stats } => {
                draw_menu_row(
                    &mut c,
                    &mut self.fonts,
                    &pal,
                    hover_pos,
                    pad,
                    y,
                    inner_w,
                    32.0,
                    IconKind::Settings,
                    "Pengaturan Taskbar",
                    pal.text_primary,
                );
                hits.push(PopupHit {
                    x: pad,
                    y,
                    w: inner_w,
                    h: 32.0,
                    action: TaskbarPopupAction::OpenTaskbarSettings,
                });
                y += 34.0;

                let stats_lbl = if *show_sys_stats {
                    "Sembunyikan CPU / RAM"
                } else {
                    "Tampilkan CPU / RAM"
                };
                draw_menu_row(
                    &mut c,
                    &mut self.fonts,
                    &pal,
                    hover_pos,
                    pad,
                    y,
                    inner_w,
                    32.0,
                    IconKind::Cpu,
                    stats_lbl,
                    pal.text_primary,
                );
                hits.push(PopupHit {
                    x: pad,
                    y,
                    w: inner_w,
                    h: 32.0,
                    action: TaskbarPopupAction::ToggleSysStats,
                });
                y += 34.0;

                draw_menu_row(
                    &mut c,
                    &mut self.fonts,
                    &pal,
                    hover_pos,
                    pad,
                    y,
                    inner_w,
                    32.0,
                    IconKind::TaskbarLayout,
                    "Tampilkan / Sembunyikan Plasma",
                    pal.text_secondary,
                );
                hits.push(PopupHit {
                    x: pad,
                    y,
                    w: inner_w,
                    h: 32.0,
                    action: TaskbarPopupAction::TogglePlasmaPanel,
                });
            }
        }

        copy_premul_rgba_to_bgra(pm.data(), dst_bgra);
        self.pixmap = Some(pm);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_menu_row(
    c: &mut Canvas<'_>,
    fonts: &mut FontBook,
    pal: &ThemePalette,
    hover_pos: Option<(f32, f32)>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    icon: IconKind,
    label: &str,
    fg: Rgba,
) {
    if point_in(hover_pos, x, y, w, h) {
        c.fill_rrect(x, y, w, h, 7.0, pal.surface_elevated);
    }
    c.draw_icon(icon, x + 15.0, y + h * 0.5, 12.0, fg);
    c.draw_text_ellipsized(
        fonts,
        label,
        x + 30.0,
        y + h * 0.5 + 3.8,
        FontFace::InterMed,
        11.2,
        w - 38.0,
        fg,
    );
}

// =========================================================================
// 2. Quick Settings Popup (Wi-Fi, Bluetooth, Volume, Audio, Brightness)
// =========================================================================

#[cfg(any(target_os = "linux", test))]
#[derive(Clone, Debug, Default)]
pub struct QuickSettingsVm {
    pub is_dark: bool,
    pub network: NetworkStatus,
    pub wifi_list: Vec<WifiNetwork>,
    pub wifi_expanded: bool,
    pub bt: BluetoothStatus,
    pub bt_expanded: bool,
    pub volume_pct: Option<u8>,
    pub muted: bool,
    pub audio_outputs: Vec<AudioOutputDevice>,
    pub audio_expanded: bool,
    pub brightness_pct: Option<u8>,
    pub battery_pct: Option<u8>,
    pub ac_plugged: bool,
    pub status_msg: Option<String>,
    pub hover_pos: Option<(f32, f32)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuickSettingsAction {
    ToggleWifi,
    ToggleWifiList,
    ConnectWifi(String),
    ToggleBluetooth,
    ToggleBtList,
    ToggleBtDevice(String, bool),
    ToggleMute,
    SetVolume(u8),
    ToggleAudioList,
    SelectAudioOutput(String),
    SetBrightness(u8),
    ToggleTheme,
    OpenAwakenSettings,
    OpenKdeSettings,
}

pub struct QuickSettingsRenderer {
    fonts: FontBook,
    pixmap: Option<Pixmap>,
}

impl Default for QuickSettingsRenderer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(any(target_os = "linux", test))]
impl QuickSettingsRenderer {
    pub fn new() -> Self {
        Self {
            fonts: FontBook::new(),
            pixmap: None,
        }
    }

    pub fn compute_size(vm: &QuickSettingsVm) -> (f32, f32) {
        let mut h = 236.0;
        if vm.brightness_pct.is_some() {
            h += 48.0;
        }
        if vm.wifi_expanded {
            h += (vm.wifi_list.len().clamp(1, 5) as f32) * 28.0 + 12.0;
        }
        if vm.bt_expanded {
            h += (vm.bt.devices.len().clamp(1, 5) as f32) * 28.0 + 12.0;
        }
        if vm.audio_expanded {
            h += (vm.audio_outputs.len().clamp(1, 5) as f32) * 28.0 + 12.0;
        }
        if vm.status_msg.is_some() {
            h += 22.0;
        }
        (340.0, h)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_to_bgra(
        &mut self,
        vm: &QuickSettingsVm,
        logical_w: f32,
        logical_h: f32,
        dpi: f32,
        dst_bgra: &mut [u8],
        fb_w: u32,
        fb_h: u32,
        hits: &mut Vec<PopupHit<QuickSettingsAction>>,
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
        let mut c = Canvas::new(&mut pm, dpi);
        c.fill_all(Rgba::new(0, 0, 0, 0));
        c.fill_rrect(1.0, 1.0, logical_w - 2.0, logical_h - 2.0, 14.0, pal.surface);
        c.stroke_rrect(1.0, 1.0, logical_w - 2.0, logical_h - 2.0, 14.0, 1.0, pal.border_strong);

        let pad = 14.0;
        let inner_w = logical_w - pad * 2.0;
        let mut y = 16.0;

        // Header
        c.draw_text(&mut self.fonts, "Pengaturan Cepat", pad, y + 12.0, FontFace::InterBold, 13.0, pal.text_primary);
        if let Some(pct) = vm.battery_pct {
            let btxt = if vm.ac_plugged { format!("⚡ {pct}%") } else { format!("{pct}%") };
            c.draw_text(&mut self.fonts, &btxt, logical_w - pad - 44.0, y + 12.0, FontFace::GeistSemi, 11.0, pal.text_secondary);
        }
        y += 28.0;

        // Tile grid (2 columns: Wi-Fi | Bluetooth)
        let tile_gap = 10.0;
        let tile_w = (inner_w - tile_gap) * 0.5;
        let tile_h = 54.0;

        // Wi-Fi tile
        let wifi_on = vm.network.wifi_enabled || vm.network.kind != NetworkKind::Offline;
        let wifi_sub = match vm.network.kind {
            NetworkKind::Ethernet => vm.network.ssid.clone(),
            NetworkKind::Wifi => if vm.network.ssid.is_empty() { "Terhubung".into() } else { vm.network.ssid.clone() },
            NetworkKind::Offline => if vm.network.wifi_enabled { "Terputus".into() } else { "Mati".into() },
        };
        let wifi_bg = if wifi_on { pal.primary } else { pal.surface_elevated };
        let wifi_fg = if wifi_on {
            if vm.is_dark { Rgba::hex(0x09090B, 255) } else { Rgba::hex(0xFFFFFF, 255) }
        } else {
            pal.text_primary
        };
        c.fill_rrect(pad, y, tile_w, tile_h, 11.0, wifi_bg);
        c.draw_icon(if wifi_on { IconKind::Wifi } else { IconKind::WifiOff }, pad + 18.0, y + tile_h * 0.5, 14.5, wifi_fg);
        c.draw_text(&mut self.fonts, "Wi-Fi", pad + 34.0, y + 23.0, FontFace::InterSemi, 11.5, wifi_fg);
        c.draw_text_ellipsized(&mut self.fonts, &wifi_sub, pad + 34.0, y + 39.0, FontFace::InterReg, 9.8, tile_w - 60.0, wifi_fg.mul_alpha(0.78));
        hits.push(PopupHit { x: pad, y, w: tile_w - 28.0, h: tile_h, action: QuickSettingsAction::ToggleWifi });
        // Expand chevron
        c.draw_line(pad + tile_w - 27.0, y + 12.0, pad + tile_w - 27.0, y + tile_h - 12.0, 0.8, wifi_fg.mul_alpha(0.3));
        c.draw_icon(IconKind::ChevronRight, pad + tile_w - 13.0, y + tile_h * 0.5, 10.0, wifi_fg);
        hits.push(PopupHit { x: pad + tile_w - 28.0, y, w: 28.0, h: tile_h, action: QuickSettingsAction::ToggleWifiList });

        // Bluetooth tile
        let bx = pad + tile_w + tile_gap;
        let bt_on = vm.bt.powered;
        let bt_bg = if bt_on { pal.surface_elevated } else { pal.surface_subtle };
        c.fill_rrect(bx, y, tile_w, tile_h, 11.0, bt_bg);
        c.stroke_rrect(bx, y, tile_w, tile_h, 11.0, 0.9, if bt_on { pal.accent } else { pal.border });
        c.draw_icon(IconKind::Bluetooth, bx + 18.0, y + tile_h * 0.5, 14.0, if bt_on { pal.accent } else { pal.text_muted });
        c.draw_text(&mut self.fonts, "Bluetooth", bx + 34.0, y + 23.0, FontFace::InterSemi, 11.5, pal.text_primary);
        let bt_sub = if !bt_on {
            "Mati".to_string()
        } else {
            vm.bt.connected_name.clone().unwrap_or_else(|| "Aktif".into())
        };
        c.draw_text_ellipsized(&mut self.fonts, &bt_sub, bx + 34.0, y + 39.0, FontFace::InterReg, 9.8, tile_w - 60.0, pal.text_secondary);
        hits.push(PopupHit { x: bx, y, w: tile_w - 28.0, h: tile_h, action: QuickSettingsAction::ToggleBluetooth });
        c.draw_line(bx + tile_w - 27.0, y + 12.0, bx + tile_w - 27.0, y + tile_h - 12.0, 0.8, pal.border_strong);
        c.draw_icon(IconKind::ChevronRight, bx + tile_w - 13.0, y + tile_h * 0.5, 10.0, pal.text_secondary);
        hits.push(PopupHit { x: bx + tile_w - 28.0, y, w: 28.0, h: tile_h, action: QuickSettingsAction::ToggleBtList });
        y += tile_h + 10.0;

        // Expandable Wi-Fi list
        if vm.wifi_expanded {
            c.fill_rrect(pad, y, inner_w, (vm.wifi_list.len().clamp(1, 5) as f32) * 28.0 + 6.0, 9.0, pal.canvas);
            y += 3.0;
            if vm.wifi_list.is_empty() {
                c.draw_text(&mut self.fonts, "Tidak ada jaringan Wi-Fi", pad + 12.0, y + 18.0, FontFace::InterReg, 10.5, pal.text_muted);
                y += 28.0;
            } else {
                for net in vm.wifi_list.iter().take(5) {
                    if point_in(vm.hover_pos, pad + 4.0, y, inner_w - 8.0, 26.0) {
                        c.fill_rrect(pad + 4.0, y, inner_w - 8.0, 26.0, 6.0, pal.surface_elevated);
                    }
                    c.draw_icon(IconKind::Wifi, pad + 18.0, y + 13.0, 11.0, if net.active { pal.accent } else { pal.text_muted });
                    c.draw_text_ellipsized(&mut self.fonts, &net.ssid, pad + 32.0, y + 17.0, if net.active { FontFace::InterSemi } else { FontFace::InterReg }, 10.8, inner_w - 90.0, pal.text_primary);
                    c.draw_text(&mut self.fonts, &format!("{}%", net.signal), logical_w - pad - 42.0, y + 17.0, FontFace::GeistReg, 9.8, pal.text_muted);
                    hits.push(PopupHit { x: pad + 4.0, y, w: inner_w - 8.0, h: 26.0, action: QuickSettingsAction::ConnectWifi(net.ssid.clone()) });
                    y += 28.0;
                }
            }
            y += 9.0;
        }

        // Expandable Bluetooth list
        if vm.bt_expanded {
            c.fill_rrect(pad, y, inner_w, (vm.bt.devices.len().clamp(1, 5) as f32) * 28.0 + 6.0, 9.0, pal.canvas);
            y += 3.0;
            if vm.bt.devices.is_empty() {
                c.draw_text(&mut self.fonts, "Tidak ada perangkat BT", pad + 12.0, y + 18.0, FontFace::InterReg, 10.5, pal.text_muted);
                y += 28.0;
            } else {
                for dev in vm.bt.devices.iter().take(5) {
                    if point_in(vm.hover_pos, pad + 4.0, y, inner_w - 8.0, 26.0) {
                        c.fill_rrect(pad + 4.0, y, inner_w - 8.0, 26.0, 6.0, pal.surface_elevated);
                    }
                    c.draw_icon(IconKind::Bluetooth, pad + 18.0, y + 13.0, 11.0, if dev.connected { pal.accent } else { pal.text_muted });
                    c.draw_text_ellipsized(&mut self.fonts, &dev.name, pad + 32.0, y + 17.0, FontFace::InterReg, 10.8, inner_w - 110.0, pal.text_primary);
                    let lbl = if dev.connected { "Putus" } else { "Sambung" };
                    c.draw_text(&mut self.fonts, lbl, logical_w - pad - 56.0, y + 17.0, FontFace::InterMed, 9.5, if dev.connected { pal.accent } else { pal.text_secondary });
                    hits.push(PopupHit { x: pad + 4.0, y, w: inner_w - 8.0, h: 26.0, action: QuickSettingsAction::ToggleBtDevice(dev.mac.clone(), !dev.connected) });
                    y += 28.0;
                }
            }
            y += 9.0;
        }

        // Volume slider
        let vol_pct = vm.volume_pct.unwrap_or(0);
        let vol_icon = if vm.muted || vol_pct == 0 { IconKind::VolumeMute } else { IconKind::Volume };
        c.draw_icon(vol_icon, pad + 12.0, y + 18.0, 14.0, if vm.muted { pal.text_muted } else { pal.text_primary });
        hits.push(PopupHit { x: pad, y: y + 4.0, w: 28.0, h: 28.0, action: QuickSettingsAction::ToggleMute });
        let sl_x = pad + 34.0;
        let sl_w = inner_w - 102.0;
        let sl_y = y + 14.0;
        c.fill_rrect(sl_x, sl_y, sl_w, 8.0, 4.0, pal.border_strong);
        let v_frac = (vol_pct as f32 / 100.0).clamp(0.0, 1.0);
        c.fill_rrect(sl_x, sl_y, (sl_w * v_frac).max(8.0), 8.0, 4.0, if vm.muted { pal.text_muted } else { pal.primary });
        for step in 0..=10u8 {
            let seg_w = sl_w / 10.0;
            hits.push(PopupHit {
                x: sl_x + step as f32 * seg_w,
                y: y + 4.0,
                w: seg_w,
                h: 28.0,
                action: QuickSettingsAction::SetVolume((step * 10).min(100)),
            });
        }
        c.draw_text(&mut self.fonts, &format!("{vol_pct}%"), sl_x + sl_w + 8.0, y + 22.0, FontFace::GeistSemi, 10.2, pal.text_secondary);
        c.draw_icon(IconKind::Speaker, logical_w - pad - 12.0, y + 18.0, 12.5, pal.text_secondary);
        hits.push(PopupHit { x: logical_w - pad - 24.0, y: y + 4.0, w: 26.0, h: 28.0, action: QuickSettingsAction::ToggleAudioList });
        y += 42.0;

        // Expandable Audio Outputs
        if vm.audio_expanded {
            c.fill_rrect(pad, y, inner_w, (vm.audio_outputs.len().clamp(1, 5) as f32) * 28.0 + 6.0, 9.0, pal.canvas);
            y += 3.0;
            if vm.audio_outputs.is_empty() {
                c.draw_text(&mut self.fonts, "Tidak ada output audio", pad + 12.0, y + 18.0, FontFace::InterReg, 10.5, pal.text_muted);
                y += 28.0;
            } else {
                for out in vm.audio_outputs.iter().take(5) {
                    if point_in(vm.hover_pos, pad + 4.0, y, inner_w - 8.0, 26.0) {
                        c.fill_rrect(pad + 4.0, y, inner_w - 8.0, 26.0, 6.0, pal.surface_elevated);
                    }
                    c.draw_icon(if out.is_bluetooth { IconKind::Bluetooth } else { IconKind::Speaker }, pad + 18.0, y + 13.0, 11.0, if out.is_default { pal.accent } else { pal.text_muted });
                    c.draw_text_ellipsized(&mut self.fonts, &out.name, pad + 32.0, y + 17.0, if out.is_default { FontFace::InterSemi } else { FontFace::InterReg }, 10.5, inner_w - 48.0, pal.text_primary);
                    hits.push(PopupHit { x: pad + 4.0, y, w: inner_w - 8.0, h: 26.0, action: QuickSettingsAction::SelectAudioOutput(out.id.clone()) });
                    y += 28.0;
                }
            }
            y += 9.0;
        }

        // Brightness slider (when supported)
        if let Some(bpct) = vm.brightness_pct {
            c.draw_icon(IconKind::Brightness, pad + 12.0, y + 18.0, 14.0, pal.text_primary);
            let b_w = inner_w - 76.0;
            c.fill_rrect(sl_x, y + 14.0, b_w, 8.0, 4.0, pal.border_strong);
            let b_frac = (bpct as f32 / 100.0).clamp(0.05, 1.0);
            c.fill_rrect(sl_x, y + 14.0, (b_w * b_frac).max(8.0), 8.0, 4.0, pal.primary);
            for step in 1..=10u8 {
                let seg_w = b_w / 10.0;
                hits.push(PopupHit {
                    x: sl_x + (step - 1) as f32 * seg_w,
                    y: y + 4.0,
                    w: seg_w,
                    h: 28.0,
                    action: QuickSettingsAction::SetBrightness((step * 10).min(100)),
                });
            }
            c.draw_text(&mut self.fonts, &format!("{bpct}%"), sl_x + b_w + 8.0, y + 22.0, FontFace::GeistSemi, 10.2, pal.text_secondary);
            y += 44.0;
        }

        if let Some(ref msg) = vm.status_msg {
            c.draw_text_ellipsized(&mut self.fonts, msg, pad, y + 12.0, FontFace::InterReg, 10.0, inner_w, pal.accent);
            y += 22.0;
        }

        // Footer buttons: Theme | AWAKEN | KDE
        c.draw_line(pad, y + 4.0, logical_w - pad, y + 4.0, 1.0, pal.border);
        y += 14.0;
        let btn_w = (inner_w - 16.0) / 3.0;
        for (i, (lbl, act)) in [
            (if vm.is_dark { "Mode Terang" } else { "Mode Gelap" }, QuickSettingsAction::ToggleTheme),
            ("AWAKEN", QuickSettingsAction::OpenAwakenSettings),
            ("Setelan KDE", QuickSettingsAction::OpenKdeSettings),
        ]
        .into_iter()
        .enumerate()
        {
            let bx = pad + i as f32 * (btn_w + 8.0);
            let hov = point_in(vm.hover_pos, bx, y, btn_w, 30.0);
            c.fill_rrect(bx, y, btn_w, 30.0, 8.0, if hov { pal.surface_elevated } else { pal.canvas });
            c.stroke_rrect(bx, y, btn_w, 30.0, 8.0, 0.8, pal.border);
            c.draw_text_centered(&mut self.fonts, lbl, bx + btn_w * 0.5, y + 19.0, FontFace::InterMed, 10.2, pal.text_primary);
            hits.push(PopupHit { x: bx, y, w: btn_w, h: 30.0, action: act });
        }

        copy_premul_rgba_to_bgra(pm.data(), dst_bgra);
        self.pixmap = Some(pm);
    }
}

// =========================================================================
// 3. Calendar & Agenda Popup
// =========================================================================

pub const CALENDAR_W: f32 = 316.0;
pub const CALENDAR_H: f32 = 372.0;

#[derive(Clone, Debug)]
pub struct CalendarVm {
    pub is_dark: bool,
    pub view_year: i32,
    pub view_month: u32,
    pub today_ymd: (i32, u32, u32),
    pub marked_days: HashSet<u32>,
    pub agenda_lines: Vec<(String, String)>,
    pub hover_pos: Option<(f32, f32)>,
}

impl Default for CalendarVm {
    fn default() -> Self {
        let now = chrono::Local::now();
        Self {
            is_dark: true,
            view_year: now.year(),
            view_month: now.month(),
            today_ymd: (now.year(), now.month(), now.day()),
            marked_days: HashSet::new(),
            agenda_lines: Vec::new(),
            hover_pos: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalendarAction {
    PrevMonth,
    NextMonth,
    GoToday,
    OpenConsoleSchedule,
}

pub struct CalendarRenderer {
    fonts: FontBook,
    pixmap: Option<Pixmap>,
}

impl Default for CalendarRenderer {
    fn default() -> Self {
        Self::new()
    }
}

fn month_label_id(month: u32) -> &'static str {
    match month {
        1 => "Januari",
        2 => "Februari",
        3 => "Maret",
        4 => "April",
        5 => "Mei",
        6 => "Juni",
        7 => "Juli",
        8 => "Agustus",
        9 => "September",
        10 => "Oktober",
        11 => "November",
        12 => "Desember",
        _ => "Bulan",
    }
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let next_first = NaiveDate::from_ymd_opt(ny, nm, 1);
    next_first
        .and_then(|d| d.pred_opt())
        .map(|d| d.day())
        .unwrap_or(30)
}

impl CalendarRenderer {
    pub fn new() -> Self {
        Self {
            fonts: FontBook::new(),
            pixmap: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_to_bgra(
        &mut self,
        vm: &CalendarVm,
        logical_w: f32,
        logical_h: f32,
        dpi: f32,
        dst_bgra: &mut [u8],
        fb_w: u32,
        fb_h: u32,
        hits: &mut Vec<PopupHit<CalendarAction>>,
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
        let mut c = Canvas::new(&mut pm, dpi);
        c.fill_all(Rgba::new(0, 0, 0, 0));
        c.fill_rrect(1.0, 1.0, logical_w - 2.0, logical_h - 2.0, 14.0, pal.surface);
        c.stroke_rrect(1.0, 1.0, logical_w - 2.0, logical_h - 2.0, 14.0, 1.0, pal.border_strong);

        let pad = 14.0;
        let inner_w = logical_w - pad * 2.0;

        // Month Header
        let header = format!("{} {}", month_label_id(vm.view_month), vm.view_year);
        c.draw_text(&mut self.fonts, &header, pad, 30.0, FontFace::InterBold, 13.5, pal.text_primary);
        hits.push(PopupHit { x: pad, y: 12.0, w: 170.0, h: 28.0, action: CalendarAction::GoToday });

        let px = logical_w - pad - 56.0;
        if point_in(vm.hover_pos, px, 14.0, 24.0, 24.0) {
            c.fill_rrect(px, 14.0, 24.0, 24.0, 6.0, pal.surface_elevated);
        }
        c.draw_icon(IconKind::ChevronLeft, px + 12.0, 26.0, 11.0, pal.text_secondary);
        hits.push(PopupHit { x: px, y: 14.0, w: 24.0, h: 24.0, action: CalendarAction::PrevMonth });

        let nx = logical_w - pad - 26.0;
        if point_in(vm.hover_pos, nx, 14.0, 24.0, 24.0) {
            c.fill_rrect(nx, 14.0, 24.0, 24.0, 6.0, pal.surface_elevated);
        }
        c.draw_icon(IconKind::ChevronRight, nx + 12.0, 26.0, 11.0, pal.text_secondary);
        hits.push(PopupHit { x: nx, y: 14.0, w: 24.0, h: 24.0, action: CalendarAction::NextMonth });

        // Day headers (Mon..Sun)
        let col_w = inner_w / 7.0;
        let wy = 56.0;
        for (i, d) in ["Sen", "Sel", "Rab", "Kam", "Jum", "Sab", "Min"].iter().enumerate() {
            c.draw_text_centered(
                &mut self.fonts,
                d,
                pad + col_w * (i as f32 + 0.5),
                wy,
                FontFace::InterSemi,
                9.5,
                if i >= 5 { pal.text_secondary } else { pal.text_muted },
            );
        }

        // Day grid
        let first_offset = NaiveDate::from_ymd_opt(vm.view_year, vm.view_month, 1)
            .map(|d| d.weekday().num_days_from_monday())
            .unwrap_or(0);
        let total_days = days_in_month(vm.view_year, vm.view_month);
        let gy = 68.0;
        let row_h = 28.0;
        for day in 1..=total_days {
            let slot = first_offset + (day - 1);
            let r = slot / 7;
            let col = slot % 7;
            let cx = pad + col_w * (col as f32 + 0.5);
            let cy = gy + r as f32 * row_h + row_h * 0.5;
            let is_today = (vm.view_year, vm.view_month, day) == vm.today_ymd;
            if is_today {
                c.fill_circle(cx, cy, 12.0, pal.primary);
            }
            let fg = if is_today {
                if vm.is_dark { Rgba::hex(0x09090B, 255) } else { Rgba::hex(0xFFFFFF, 255) }
            } else {
                pal.text_primary
            };
            c.draw_text_centered(&mut self.fonts, &day.to_string(), cx, cy + 3.5, FontFace::GeistSemi, 10.5, fg);
            if vm.marked_days.contains(&day) && !is_today {
                c.fill_circle(cx, cy + 9.0, 2.0, pal.accent);
            }
        }

        // Agenda section
        let ay = 248.0;
        c.draw_line(pad, ay, logical_w - pad, ay, 1.0, pal.border);
        c.draw_text(&mut self.fonts, "AGENDA & ALARM HARI INI", pad, ay + 18.0, FontFace::InterSemi, 9.2, pal.text_muted);
        let mut ly = ay + 34.0;
        if vm.agenda_lines.is_empty() {
            c.draw_text(&mut self.fonts, "Tidak ada jadwal atau alarm aktif.", pad, ly + 8.0, FontFace::InterReg, 10.5, pal.text_muted);
        } else {
            for (time, title) in vm.agenda_lines.iter().take(3) {
                c.draw_text(&mut self.fonts, time, pad, ly + 8.0, FontFace::GeistSemi, 10.0, pal.accent);
                c.draw_text_ellipsized(&mut self.fonts, title, pad + 44.0, ly + 8.0, FontFace::InterReg, 10.5, inner_w - 48.0, pal.text_primary);
                ly += 20.0;
            }
        }

        let by = logical_h - 40.0;
        if point_in(vm.hover_pos, pad, by, inner_w, 28.0) {
            c.fill_rrect(pad, by, inner_w, 28.0, 8.0, pal.surface_elevated);
        } else {
            c.fill_rrect(pad, by, inner_w, 28.0, 8.0, pal.canvas);
        }
        c.stroke_rrect(pad, by, inner_w, 28.0, 8.0, 0.8, pal.border);
        c.draw_text_centered(&mut self.fonts, "Buka Jadwal & Alarm di AWAKEN", logical_w * 0.5, by + 18.0, FontFace::InterMed, 10.5, pal.text_primary);
        hits.push(PopupHit { x: pad, y: by, w: inner_w, h: 28.0, action: CalendarAction::OpenConsoleSchedule });

        copy_premul_rgba_to_bgra(pm.data(), dst_bgra);
        self.pixmap = Some(pm);
    }
}
