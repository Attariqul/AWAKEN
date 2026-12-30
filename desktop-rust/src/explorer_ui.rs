use crate::explorer_fs::{
    default_start_dir, filter_entries_instant, sort_entries, split_breadcrumbs, DriveInfo,
    FileKind, FsEntry, QuickAccessItem, SortColumn, SortOrder,
};
use crate::gfx::{
    copy_premul_rgba_to_bgra, point_in, Canvas, FontBook, FontFace, IconKind, Rgba, ThemePalette,
};
use crate::win_sys::format_bytes;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use tiny_skia::Pixmap;

pub const DEFAULT_EXPLORER_W: f32 = 1120.0;
pub const DEFAULT_EXPLORER_H: f32 = 700.0;
pub const TAB_BAR_H: f32 = 36.0;
pub const TOOLBAR_H: f32 = 44.0;
pub const SIDEBAR_W: f32 = 224.0;
pub const HEADER_H: f32 = 30.0;
pub const ROW_H: f32 = 32.0;
pub const STATUS_H: f32 = 28.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExplorerModal {
    None,
    NewFolder,
    Rename(PathBuf),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusTarget {
    List,
    AddressBar,
    SearchBar,
    ModalInput,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExplorerAction {
    SelectTab(usize),
    CloseTab(usize),
    NewTab,
    Back,
    Forward,
    Up,
    Refresh,
    NavigatePath(PathBuf),
    StartEditPath,
    FocusSearch,
    ToggleHidden,
    SortBy(SortColumn),
    SelectRow(usize),
    OpenRow(usize),
    OpenNewFolderModal,
    ExtractZipAll,
    SubmitModal,
    CancelModal,
    FocusModalInput,
}

#[derive(Clone, Debug)]
pub struct ExplorerHit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: ExplorerAction,
}

pub fn hit_test(hits: &[ExplorerHit], x: f32, y: f32) -> Option<ExplorerAction> {
    for h in hits.iter().rev() {
        if x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h {
            return Some(h.action.clone());
        }
    }
    None
}

#[derive(Clone, Debug)]
pub struct ExplorerTab {
    pub path: PathBuf,
    pub history: Vec<PathBuf>,
    pub hist_idx: usize,
    pub all_entries: Vec<FsEntry>,
    pub visible_entries: Vec<FsEntry>,
    pub selected: HashSet<PathBuf>,
    pub primary_idx: Option<usize>,
    pub sort_col: SortColumn,
    pub sort_order: SortOrder,
    pub search_query: String,
    pub is_recursive_results: bool,
    pub searching_async: bool,
    pub scroll_y: f32,
    pub error_msg: Option<String>,
}

impl ExplorerTab {
    pub fn new(path: PathBuf) -> Self {
        Self {
            history: vec![path.clone()],
            path,
            hist_idx: 0,
            all_entries: Vec::new(),
            visible_entries: Vec::new(),
            selected: HashSet::new(),
            primary_idx: None,
            sort_col: SortColumn::Name,
            sort_order: SortOrder::Asc,
            search_query: String::new(),
            is_recursive_results: false,
            searching_async: false,
            scroll_y: 0.0,
            error_msg: None,
        }
    }

    pub fn title(&self) -> String {
        let name = self
            .path
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty());
        if let Some(n) = name {
            n.to_string()
        } else {
            let s = self.path.to_string_lossy().trim_end_matches(['\\', '/']).to_string();
            if s.is_empty() { "\\".to_string() } else { s }
        }
    }

    pub fn apply_filter_and_sort(&mut self) {
        let mut list = if self.is_recursive_results {
            self.visible_entries.clone()
        } else {
            filter_entries_instant(&self.all_entries, &self.search_query)
        };
        sort_entries(&mut list, self.sort_col, self.sort_order);
        self.visible_entries = list;
        if let Some(idx) = self.primary_idx {
            if idx >= self.visible_entries.len() {
                self.primary_idx = None;
            }
        }
    }

    pub fn can_back(&self) -> bool {
        self.hist_idx > 0
    }

    pub fn can_forward(&self) -> bool {
        self.hist_idx + 1 < self.history.len()
    }

    pub fn selected_bytes(&self) -> u64 {
        self.visible_entries
            .iter()
            .filter(|e| self.selected.contains(&e.path) && !e.is_dir)
            .map(|e| e.size)
            .sum()
    }
}

#[derive(Clone, Debug)]
pub struct ExplorerViewModel {
    pub is_dark: bool,
    pub tabs: Vec<ExplorerTab>,
    pub active_tab: usize,
    pub quick_access: Vec<QuickAccessItem>,
    pub favorites: Vec<PathBuf>,
    pub drives: Vec<DriveInfo>,
    pub show_hidden: bool,
    pub focus: FocusTarget,
    pub address_input: String,
    pub modal: ExplorerModal,
    pub modal_input: String,
    pub modal_error: Option<String>,
    pub toast: Option<String>,
    pub hover_pos: Option<(f32, f32)>,
}

impl ExplorerViewModel {
    pub fn new(initial_path: PathBuf, is_dark: bool) -> Self {
        let start = if initial_path.is_dir() {
            initial_path
        } else {
            default_start_dir()
        };
        let address_input = start.to_string_lossy().to_string();
        Self {
            is_dark,
            tabs: vec![ExplorerTab::new(start)],
            active_tab: 0,
            quick_access: Vec::new(),
            favorites: Vec::new(),
            drives: Vec::new(),
            show_hidden: false,
            focus: FocusTarget::List,
            address_input,
            modal: ExplorerModal::None,
            modal_input: String::new(),
            modal_error: None,
            toast: None,
            hover_pos: None,
        }
    }

    pub fn current(&self) -> &ExplorerTab {
        &self.tabs[self.active_tab.min(self.tabs.len().saturating_sub(1))]
    }

    pub fn current_mut(&mut self) -> &mut ExplorerTab {
        let idx = self.active_tab.min(self.tabs.len().saturating_sub(1));
        &mut self.tabs[idx]
    }
}

fn kind_icon(kind: FileKind, pal: &ThemePalette) -> (IconKind, Rgba) {
    if pal.is_dark {
        match kind {
            FileKind::Folder => (IconKind::Folder, pal.text_primary),
            FileKind::Code => (IconKind::FileCode, Rgba::hex(0x60A5FA, 255)),
            FileKind::Image => (IconKind::FileImage, Rgba::hex(0x34D399, 255)),
            FileKind::Audio => (IconKind::FileAudio, Rgba::hex(0xF59E0B, 255)),
            FileKind::Archive => (IconKind::FileArchive, Rgba::hex(0xA78BFA, 255)),
            FileKind::Document => (IconKind::FileGeneric, pal.text_secondary),
            FileKind::Other => (IconKind::FileGeneric, pal.text_muted),
        }
    } else {
        match kind {
            FileKind::Folder => (IconKind::Folder, pal.text_primary),
            FileKind::Code => (IconKind::FileCode, Rgba::hex(0x1D4ED8, 255)),
            FileKind::Image => (IconKind::FileImage, Rgba::hex(0x047857, 255)),
            FileKind::Audio => (IconKind::FileAudio, Rgba::hex(0xB45309, 255)),
            FileKind::Archive => (IconKind::FileArchive, Rgba::hex(0x6D28D9, 255)),
            FileKind::Document => (IconKind::FileGeneric, pal.text_secondary),
            FileKind::Other => (IconKind::FileGeneric, pal.text_muted),
        }
    }
}

pub struct ExplorerRenderer {
    fonts: FontBook,
    pixmap: Option<Pixmap>,
}

impl Default for ExplorerRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl ExplorerRenderer {
    pub fn new() -> Self {
        Self {
            fonts: FontBook::new(),
            pixmap: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_to_bgra(
        &mut self,
        vm: &ExplorerViewModel,
        logical_w: f32,
        logical_h: f32,
        dpi: f32,
        dst_bgra: &mut [u8],
        fb_w: u32,
        fb_h: u32,
        hits: &mut Vec<ExplorerHit>,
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
        let tabbar_bg = pal.sidebar;
        let toolbar_bg = pal.canvas;
        let list_bg = pal.canvas;

        let mut c = Canvas::new(&mut pm, dpi);
        c.fill_all(list_bg);

        // ---- 1. Tab Bar (36px) ----
        c.fill_rrect(0.0, 0.0, logical_w, TAB_BAR_H, 0.0, tabbar_bg);
        c.draw_line(0.0, TAB_BAR_H - 0.5, logical_w, TAB_BAR_H - 0.5, 1.0, pal.border);
        let mut tx = 10.0;
        let max_tabs_w = (logical_w - 60.0).max(120.0);
        let tab_w = (max_tabs_w / vm.tabs.len().max(1) as f32).clamp(112.0, 210.0);
        for (i, tab) in vm.tabs.iter().enumerate() {
            let active = i == vm.active_tab;
            let hov = point_in(vm.hover_pos, tx, 5.0, tab_w - 4.0, TAB_BAR_H - 6.0);
            if active {
                c.fill_rrect(tx, 5.0, tab_w - 4.0, TAB_BAR_H - 5.0, 8.0, toolbar_bg);
                c.stroke_rrect(tx, 5.0, tab_w - 4.0, TAB_BAR_H - 5.0, 8.0, 0.9, pal.border);
                c.fill_rrect(tx + 1.0, TAB_BAR_H - 4.0, tab_w - 6.0, 4.0, 0.0, toolbar_bg);
            } else if hov {
                c.fill_rrect(tx, 6.0, tab_w - 4.0, TAB_BAR_H - 10.0, 7.0, pal.surface_subtle);
            }
            c.draw_icon(IconKind::Folder, tx + 15.0, TAB_BAR_H * 0.5 + 1.0, 12.5, if active { pal.text_primary } else { pal.text_muted });
            c.draw_text_ellipsized(
                &mut self.fonts,
                &tab.title(),
                tx + 28.0,
                TAB_BAR_H * 0.5 + 4.5,
                if active { FontFace::InterSemi } else { FontFace::InterReg },
                11.2,
                tab_w - 58.0,
                if active { pal.text_primary } else { pal.text_secondary },
            );
            hits.push(ExplorerHit {
                x: tx,
                y: 4.0,
                w: tab_w - 28.0,
                h: TAB_BAR_H - 4.0,
                action: ExplorerAction::SelectTab(i),
            });
            if vm.tabs.len() > 1 {
                let cx = tx + tab_w - 22.0;
                let close_hov = point_in(vm.hover_pos, cx, 9.0, 16.0, 18.0);
                c.draw_icon(
                    IconKind::Close,
                    cx + 7.0,
                    TAB_BAR_H * 0.5 + 1.0,
                    9.5,
                    if close_hov { pal.text_primary } else { pal.text_muted },
                );
                hits.push(ExplorerHit {
                    x: cx,
                    y: 7.0,
                    w: 18.0,
                    h: 22.0,
                    action: ExplorerAction::CloseTab(i),
                });
            }
            tx += tab_w;
        }
        // New Tab "+" button
        let plus_hov = point_in(vm.hover_pos, tx + 2.0, 6.0, 26.0, 24.0);
        if plus_hov {
            c.fill_rrect(tx + 2.0, 6.0, 26.0, 24.0, 6.0, pal.surface_elevated);
        }
        c.draw_icon(IconKind::Plus, tx + 15.0, TAB_BAR_H * 0.5, 13.0, pal.text_secondary);
        hits.push(ExplorerHit {
            x: tx + 2.0,
            y: 6.0,
            w: 26.0,
            h: 24.0,
            action: ExplorerAction::NewTab,
        });

        // ---- 2. Toolbar (44px) ----
        let tb_y = TAB_BAR_H;
        c.fill_rrect(0.0, tb_y, logical_w, TOOLBAR_H, 0.0, toolbar_bg);
        c.draw_line(0.0, tb_y + TOOLBAR_H - 0.5, logical_w, tb_y + TOOLBAR_H - 0.5, 1.0, pal.border);
        let cur = vm.current();
        let mut bx = 10.0;
        let by = tb_y + 8.0;
        for (icon, enabled, act) in [
            (IconKind::ArrowLeft, cur.can_back(), ExplorerAction::Back),
            (IconKind::ArrowRight, cur.can_forward(), ExplorerAction::Forward),
            (IconKind::ArrowUp, cur.path.parent().is_some(), ExplorerAction::Up),
            (IconKind::Refresh, true, ExplorerAction::Refresh),
        ] {
            let hov = enabled && point_in(vm.hover_pos, bx, by, 28.0, 28.0);
            if hov {
                c.fill_rrect(bx, by, 28.0, 28.0, 7.0, pal.surface_elevated);
            }
            let fg = if !enabled {
                pal.text_muted.mul_alpha(0.45)
            } else if hov {
                pal.text_primary
            } else {
                pal.text_secondary
            };
            c.draw_icon(icon, bx + 14.0, by + 14.0, 13.5, fg);
            if enabled {
                hits.push(ExplorerHit { x: bx, y: by, w: 28.0, h: 28.0, action: act });
            }
            bx += 32.0;
        }

        // Right controls: Search box + "+ Folder" (or "Ekstrak" inside virtual .zip)
        let in_zip = crate::explorer_fs::parse_virtual_zip_path(&cur.path).is_some();
        let search_w = 220.0f32.min((logical_w * 0.24).max(150.0));
        let new_folder_w = if in_zip { 104.0 } else { 88.0 };
        let search_x = logical_w - search_w - 12.0;
        let nf_x = search_x - new_folder_w - 8.0;

        // Breadcrumb / Editable Address Bar
        let addr_x = bx + 6.0;
        let addr_w = (nf_x - addr_x - 8.0).max(160.0);
        c.fill_rrect(addr_x, by, addr_w, 28.0, 8.0, pal.surface);
        c.stroke_rrect(
            addr_x,
            by,
            addr_w,
            28.0,
            8.0,
            if vm.focus == FocusTarget::AddressBar { 1.3 } else { 0.9 },
            if vm.focus == FocusTarget::AddressBar { pal.primary } else { pal.border },
        );
        hits.push(ExplorerHit {
            x: addr_x,
            y: by,
            w: addr_w,
            h: 28.0,
            action: ExplorerAction::StartEditPath,
        });
        if vm.focus == FocusTarget::AddressBar {
            let txt = format!("{}|", vm.address_input);
            c.draw_text_ellipsized(&mut self.fonts, &txt, addr_x + 10.0, by + 18.0, FontFace::InterReg, 11.2, addr_w - 20.0, pal.text_primary);
        } else {
            let segs = split_breadcrumbs(&cur.path);
            let avail_w = (addr_w - 16.0).max(40.0);
            let seg_widths: Vec<f32> = segs
                .iter()
                .map(|s| (self.fonts.measure(&s.label, FontFace::InterMed, 11.0) + 12.0).min(150.0))
                .collect();
            let chev_w = 12.0;
            let total_w: f32 = seg_widths.iter().sum::<f32>()
                + segs.len().saturating_sub(1) as f32 * chev_w;

            // Render entries: Some(seg_idx) or None for "…" ellipsis
            let display_items: Vec<Option<usize>> = if total_w <= avail_w || segs.len() <= 1 {
                (0..segs.len()).map(Some).collect()
            } else {
                let ell_w = 22.0;
                let last_idx = segs.len() - 1;
                let mut trailing = vec![last_idx];
                let mut used = seg_widths[last_idx];
                let first_w = seg_widths[0];
                let keep_first = first_w + chev_w + ell_w + chev_w + used <= avail_w;
                let base_overhead = if keep_first {
                    first_w + chev_w + ell_w + chev_w
                } else {
                    ell_w + chev_w
                };
                for idx in (1..last_idx).rev() {
                    let add = seg_widths[idx] + chev_w;
                    if base_overhead + used + add <= avail_w {
                        used += add;
                        trailing.push(idx);
                    } else {
                        break;
                    }
                }
                trailing.reverse();
                let mut items = Vec::with_capacity(trailing.len() + 2);
                if keep_first {
                    items.push(Some(0));
                }
                items.push(None);
                for idx in trailing {
                    items.push(Some(idx));
                }
                items
            };

            let mut sx = addr_x + 8.0;
            let max_x = addr_x + addr_w - 8.0;
            for (pos, item) in display_items.iter().enumerate() {
                if pos > 0 {
                    c.draw_icon(IconKind::ChevronRight, sx + 4.0, by + 14.0, 9.0, pal.text_muted);
                    sx += 11.0;
                }
                match *item {
                    None => {
                        c.draw_text(&mut self.fonts, "…", sx + 4.0, by + 17.5, FontFace::InterMed, 11.0, pal.text_muted);
                        sx += 22.0;
                    }
                    Some(idx) => {
                        let seg = &segs[idx];
                        let is_last = idx + 1 == segs.len();
                        let raw_w = seg_widths[idx];
                        let tw = if is_last {
                            raw_w.min((max_x - sx).max(36.0))
                        } else {
                            raw_w
                        };
                        if sx + tw > max_x + 0.5 && !is_last {
                            continue;
                        }
                        let shov = point_in(vm.hover_pos, sx, by + 3.0, tw, 22.0);
                        if shov {
                            c.fill_rrect(sx, by + 3.0, tw, 22.0, 5.0, pal.surface_elevated);
                        }
                        c.draw_text_ellipsized(
                            &mut self.fonts,
                            &seg.label,
                            sx + 6.0,
                            by + 17.5,
                            if is_last { FontFace::InterSemi } else { FontFace::InterMed },
                            11.0,
                            (tw - 10.0).max(16.0),
                            if is_last { pal.text_primary } else { pal.text_secondary },
                        );
                        hits.push(ExplorerHit {
                            x: sx,
                            y: by + 2.0,
                            w: tw,
                            h: 24.0,
                            action: ExplorerAction::NavigatePath(seg.path.clone()),
                        });
                        sx += tw + 1.0;
                    }
                }
            }
        }

        // "+ Folder" or "Ekstrak ZIP" button
        let nf_hov = point_in(vm.hover_pos, nf_x, by, new_folder_w, 28.0);
        c.fill_rrect(nf_x, by, new_folder_w, 28.0, 8.0, if nf_hov { pal.surface_elevated } else { pal.surface });
        c.stroke_rrect(nf_x, by, new_folder_w, 28.0, 8.0, 0.9, pal.border);
        if in_zip {
            c.draw_icon(IconKind::Download, nf_x + 15.0, by + 14.0, 12.0, pal.text_primary);
            c.draw_text(&mut self.fonts, "Ekstrak", nf_x + 26.0, by + 18.0, FontFace::InterMed, 11.2, pal.text_primary);
            hits.push(ExplorerHit {
                x: nf_x,
                y: by,
                w: new_folder_w,
                h: 28.0,
                action: ExplorerAction::ExtractZipAll,
            });
        } else {
            c.draw_icon(IconKind::Plus, nf_x + 15.0, by + 14.0, 11.5, pal.text_primary);
            c.draw_text(&mut self.fonts, "Folder", nf_x + 26.0, by + 18.0, FontFace::InterMed, 11.2, pal.text_primary);
            hits.push(ExplorerHit {
                x: nf_x,
                y: by,
                w: new_folder_w,
                h: 28.0,
                action: ExplorerAction::OpenNewFolderModal,
            });
        }

        // Search box
        c.fill_rrect(search_x, by, search_w, 28.0, 8.0, pal.surface);
        c.stroke_rrect(
            search_x,
            by,
            search_w,
            28.0,
            8.0,
            if vm.focus == FocusTarget::SearchBar { 1.3 } else { 0.9 },
            if vm.focus == FocusTarget::SearchBar { pal.primary } else { pal.border },
        );
        c.draw_icon(IconKind::Search, search_x + 14.0, by + 14.0, 11.5, pal.text_muted);
        let q_text = if cur.search_query.is_empty() && vm.focus != FocusTarget::SearchBar {
            "Cari cepat... (Ctrl+F)".to_string()
        } else if vm.focus == FocusTarget::SearchBar {
            format!("{}|", cur.search_query)
        } else {
            cur.search_query.clone()
        };
        c.draw_text_ellipsized(
            &mut self.fonts,
            &q_text,
            search_x + 26.0,
            by + 18.0,
            FontFace::InterReg,
            11.0,
            search_w - 34.0,
            if cur.search_query.is_empty() && vm.focus != FocusTarget::SearchBar {
                pal.text_muted
            } else {
                pal.text_primary
            },
        );
        hits.push(ExplorerHit {
            x: search_x,
            y: by,
            w: search_w,
            h: 28.0,
            action: ExplorerAction::FocusSearch,
        });

        // ---- 3. Sidebar (224px) ----
        let body_y = TAB_BAR_H + TOOLBAR_H;
        let body_h = (logical_h - body_y - STATUS_H).max(100.0);
        c.fill_rrect(0.0, body_y, SIDEBAR_W, body_h, 0.0, pal.sidebar);
        c.draw_line(SIDEBAR_W, body_y, SIDEBAR_W, body_y + body_h, 1.0, pal.border);

        let mut sy = body_y + 18.0;
        c.draw_text(&mut self.fonts, "AKSES CEPAT", 16.0, sy, FontFace::InterSemi, 9.5, pal.text_muted);
        sy += 8.0;
        for qa in &vm.quick_access {
            if sy + 28.0 > body_y + body_h - 40.0 {
                break;
            }
            let active = cur.path == qa.path;
            let hov = point_in(vm.hover_pos, 10.0, sy, SIDEBAR_W - 20.0, 28.0);
            if active {
                c.fill_rrect(10.0, sy, SIDEBAR_W - 20.0, 28.0, 7.0, pal.surface_elevated);
            } else if hov {
                c.fill_rrect(10.0, sy, SIDEBAR_W - 20.0, 28.0, 7.0, pal.surface_subtle);
            }
            c.draw_icon(IconKind::Folder, 24.0, sy + 14.0, 12.5, if active { pal.text_primary } else { pal.text_muted });
            c.draw_text_ellipsized(&mut self.fonts, &qa.label, 38.0, sy + 18.0, if active { FontFace::InterSemi } else { FontFace::InterMed }, 11.2, SIDEBAR_W - 52.0, if active { pal.text_primary } else { pal.text_secondary });
            hits.push(ExplorerHit {
                x: 10.0,
                y: sy,
                w: SIDEBAR_W - 20.0,
                h: 28.0,
                action: ExplorerAction::NavigatePath(qa.path.clone()),
            });
            sy += 29.0;
        }

        if !vm.favorites.is_empty() && sy + 40.0 < body_y + body_h {
            sy += 12.0;
            c.draw_text(&mut self.fonts, "FAVORIT", 16.0, sy, FontFace::InterSemi, 9.5, pal.text_muted);
            sy += 8.0;
            for fav in &vm.favorites {
                if sy + 28.0 > body_y + body_h - 40.0 {
                    break;
                }
                let lbl = fav
                    .file_name()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| fav.to_str().unwrap_or("Folder"));
                let active = cur.path == *fav;
                if active {
                    c.fill_rrect(10.0, sy, SIDEBAR_W - 20.0, 28.0, 7.0, pal.surface_elevated);
                }
                c.draw_icon(IconKind::Pin, 24.0, sy + 14.0, 11.5, pal.text_secondary);
                c.draw_text_ellipsized(&mut self.fonts, lbl, 38.0, sy + 18.0, FontFace::InterMed, 11.2, SIDEBAR_W - 52.0, pal.text_secondary);
                hits.push(ExplorerHit {
                    x: 10.0,
                    y: sy,
                    w: SIDEBAR_W - 20.0,
                    h: 28.0,
                    action: ExplorerAction::NavigatePath(fav.clone()),
                });
                sy += 29.0;
            }
        }

        if !vm.drives.is_empty() && sy + 40.0 < body_y + body_h {
            sy += 14.0;
            c.draw_text(&mut self.fonts, "DRIVE PENYIMPANAN", 16.0, sy, FontFace::InterSemi, 9.5, pal.text_muted);
            sy += 10.0;
            for dr in &vm.drives {
                if sy + 46.0 > body_y + body_h - 8.0 {
                    break;
                }
                let p = PathBuf::from(&dr.root);
                let active = cur.path == p;
                let hov = point_in(vm.hover_pos, 10.0, sy, SIDEBAR_W - 20.0, 42.0);
                if active || hov {
                    c.fill_rrect(10.0, sy, SIDEBAR_W - 20.0, 42.0, 8.0, if active { pal.surface_elevated } else { pal.surface_subtle });
                }
                c.draw_icon(IconKind::Drive, 24.0, sy + 15.0, 13.0, pal.text_secondary);
                c.draw_text_ellipsized(&mut self.fonts, &dr.label, 38.0, sy + 16.5, FontFace::InterMed, 11.0, SIDEBAR_W - 54.0, pal.text_primary);
                let ratio = dr.used_ratio();
                let bar_w = SIDEBAR_W - 54.0;
                c.fill_rrect(38.0, sy + 23.0, bar_w, 4.0, 2.0, pal.border_strong);
                let bar_col = if ratio >= 0.88 { pal.warning } else { pal.primary };
                c.fill_rrect(38.0, sy + 23.0, (bar_w * ratio).max(3.0), 4.0, 2.0, bar_col);
                let free_lbl = format!("{} bebas", format_bytes(dr.free_bytes));
                c.draw_text(&mut self.fonts, &free_lbl, 38.0, sy + 37.0, FontFace::GeistReg, 9.0, pal.text_muted);
                hits.push(ExplorerHit {
                    x: 10.0,
                    y: sy,
                    w: SIDEBAR_W - 20.0,
                    h: 42.0,
                    action: ExplorerAction::NavigatePath(p),
                });
                sy += 46.0;
            }
        }

        // ---- 4. Virtualized File List ----
        let list_x = SIDEBAR_W + 1.0;
        let list_w = (logical_w - list_x).max(200.0);
        let col_date_w = 136.0;
        let col_kind_w = 88.0;
        let col_size_w = 96.0;
        let col_name_w = (list_w - col_date_w - col_kind_w - col_size_w - 28.0).max(120.0);

        // Virtualized rows rendered BEFORE opaque column header & status bar so scrolled rows never bleed.
        let rows_y = body_y + HEADER_H;
        let rows_h = (body_h - HEADER_H).max(1.0);
        if let Some(ref err) = cur.error_msg {
            c.draw_text_centered(&mut self.fonts, err, list_x + list_w * 0.5, rows_y + 60.0, FontFace::InterMed, 12.0, pal.danger);
        } else if cur.visible_entries.is_empty() {
            let msg = if cur.searching_async {
                "Mencari secara rekursif..."
            } else if !cur.search_query.is_empty() {
                "Tidak ada berkas yang cocok."
            } else {
                "Folder kosong."
            };
            c.draw_text_centered(&mut self.fonts, msg, list_x + list_w * 0.5, rows_y + 60.0, FontFace::InterMed, 12.0, pal.text_muted);
        } else {
            let start_idx = (cur.scroll_y / ROW_H).floor().max(0.0) as usize;
            let visible_count = ((rows_h / ROW_H).ceil() as usize) + 1;
            let end_idx = (start_idx + visible_count).min(cur.visible_entries.len());
            for idx in start_idx..end_idx {
                let entry = &cur.visible_entries[idx];
                let ry = rows_y + idx as f32 * ROW_H - cur.scroll_y;
                if ry + ROW_H < rows_y || ry > rows_y + rows_h {
                    continue;
                }
                let hy0 = ry.max(rows_y);
                let hy1 = (ry + ROW_H).min(rows_y + rows_h);
                let clamped_h = hy1 - hy0;
                let selected = cur.selected.contains(&entry.path);
                let hov = clamped_h > 0.0 && point_in(vm.hover_pos, list_x, hy0, list_w, clamped_h);
                if selected {
                    c.fill_rrect(list_x + 6.0, ry + 1.0, list_w - 12.0, ROW_H - 2.0, 6.0, pal.surface_elevated);
                    c.stroke_rrect(list_x + 6.0, ry + 1.0, list_w - 12.0, ROW_H - 2.0, 6.0, 0.7, pal.border_strong);
                } else if hov {
                    c.fill_rrect(list_x + 6.0, ry + 1.0, list_w - 12.0, ROW_H - 2.0, 6.0, pal.surface_subtle);
                }
                let (ik, ic) = kind_icon(entry.kind, &pal);
                c.draw_icon(ik, list_x + 26.0, ry + ROW_H * 0.5, 13.5, ic);
                let name_col = if entry.is_hidden { pal.text_muted } else { pal.text_primary };
                c.draw_text_ellipsized(
                    &mut self.fonts,
                    &entry.name,
                    list_x + 42.0,
                    ry + 20.0,
                    if entry.is_dir { FontFace::InterMed } else { FontFace::InterReg },
                    11.5,
                    col_name_w - 32.0,
                    name_col,
                );
                c.draw_text(
                    &mut self.fonts,
                    &entry.modified_label,
                    list_x + 18.0 + col_name_w,
                    ry + 20.0,
                    FontFace::GeistReg,
                    10.2,
                    pal.text_muted,
                );
                c.draw_text(
                    &mut self.fonts,
                    entry.kind.label(),
                    list_x + 18.0 + col_name_w + col_date_w,
                    ry + 20.0,
                    FontFace::InterReg,
                    10.5,
                    pal.text_secondary,
                );
                let size_txt = if entry.is_dir {
                    "—".to_string()
                } else {
                    format_bytes(entry.size)
                };
                c.draw_text(
                    &mut self.fonts,
                    &size_txt,
                    list_x + 18.0 + col_name_w + col_date_w + col_kind_w,
                    ry + 20.0,
                    FontFace::GeistReg,
                    10.2,
                    pal.text_muted,
                );
                if clamped_h > 0.0 {
                    hits.push(ExplorerHit {
                        x: list_x,
                        y: hy0,
                        w: list_w,
                        h: clamped_h,
                        action: ExplorerAction::SelectRow(idx),
                    });
                }
            }
            let total_rows_h = cur.visible_entries.len() as f32 * ROW_H;
            if total_rows_h > rows_h {
                let track_x = list_x + list_w - 5.0;
                let track_y = rows_y + 4.0;
                let track_h = (rows_h - 8.0).max(16.0);
                let thumb_h = (track_h * (rows_h / total_rows_h)).clamp(24.0, track_h);
                let max_s = (total_rows_h - rows_h).max(1.0);
                let frac = (cur.scroll_y / max_s).clamp(0.0, 1.0);
                let thumb_y = track_y + (track_h - thumb_h) * frac;
                c.fill_rrect(track_x, thumb_y, 3.0, thumb_h, 1.5, pal.border_strong.with_alpha(200));
            }
        }

        // Opaque column header bar painted after rows so scrolled items clip cleanly beneath it.
        c.fill_rrect(list_x, body_y, list_w, HEADER_H, 0.0, pal.surface);
        c.draw_line(list_x, body_y + HEADER_H - 0.5, logical_w, body_y + HEADER_H - 0.5, 1.0, pal.border);
        let headers = [
            ("Nama", SortColumn::Name, list_x + 14.0, col_name_w),
            ("Diubah", SortColumn::Modified, list_x + 14.0 + col_name_w, col_date_w),
            ("Tipe", SortColumn::Kind, list_x + 14.0 + col_name_w + col_date_w, col_kind_w),
            ("Ukuran", SortColumn::Size, list_x + 14.0 + col_name_w + col_date_w + col_kind_w, col_size_w),
        ];
        for (lbl, col, hx, hw) in headers {
            let arrow = if cur.sort_col == col {
                if cur.sort_order == SortOrder::Asc { " ↑" } else { " ↓" }
            } else {
                ""
            };
            c.draw_text(
                &mut self.fonts,
                &format!("{lbl}{arrow}"),
                hx + 4.0,
                body_y + 19.0,
                FontFace::InterSemi,
                10.2,
                if cur.sort_col == col { pal.text_primary } else { pal.text_muted },
            );
            hits.push(ExplorerHit {
                x: hx,
                y: body_y,
                w: hw,
                h: HEADER_H,
                action: ExplorerAction::SortBy(col),
            });
        }

        // ---- 5. Status Bar (28px) ----
        let sb_y = logical_h - STATUS_H;
        c.fill_rrect(0.0, sb_y, logical_w, STATUS_H, 0.0, pal.sidebar);
        c.draw_line(0.0, sb_y + 0.5, logical_w, sb_y + 0.5, 1.0, pal.border);
        let mut status = format!("{} item", cur.visible_entries.len());
        if !cur.selected.is_empty() {
            let sel_bytes = cur.selected_bytes();
            if sel_bytes > 0 {
                status.push_str(&format!(
                    "  ·  {} dipilih ({})",
                    cur.selected.len(),
                    format_bytes(sel_bytes)
                ));
            } else {
                status.push_str(&format!("  ·  {} dipilih", cur.selected.len()));
            }
        }
        if in_zip {
            status.push_str("  ·  Mode Arsip (Read-Only)");
        }
        if cur.searching_async {
            status.push_str("  ·  Mencari rekursif...");
        } else if cur.is_recursive_results {
            status.push_str("  ·  Hasil pencarian rekursif");
        }
        if let Some(ref t) = vm.toast {
            status.push_str(&format!("  ·  {t}"));
        }
        c.draw_text_ellipsized(&mut self.fonts, &status, 14.0, sb_y + 18.0, FontFace::InterReg, 10.2, logical_w - 170.0, pal.text_secondary);
        let hid_lbl = if vm.show_hidden { "Tersembunyi: ON" } else { "Tersembunyi: OFF" };
        let hx = logical_w - 122.0;
        let h_hov = point_in(vm.hover_pos, hx, sb_y + 3.0, 110.0, 22.0);
        if h_hov {
            c.fill_rrect(hx, sb_y + 3.0, 110.0, 22.0, 5.0, pal.surface_elevated);
        }
        c.draw_text_centered(&mut self.fonts, hid_lbl, hx + 55.0, sb_y + 17.5, FontFace::InterMed, 9.8, if vm.show_hidden { pal.text_primary } else { pal.text_muted });
        hits.push(ExplorerHit {
            x: hx,
            y: sb_y,
            w: 112.0,
            h: STATUS_H,
            action: ExplorerAction::ToggleHidden,
        });

        // ---- 6. Modal Overlay (New Folder / Rename) ----
        if vm.modal != ExplorerModal::None {
            hits.clear();
            c.fill_rrect(0.0, 0.0, logical_w, logical_h, 0.0, Rgba::new(0, 0, 0, 145));
            let mw = 400.0;
            let mh = 156.0;
            let mx = (logical_w - mw) * 0.5;
            let my = (logical_h - mh) * 0.5;
            c.fill_rrect(mx, my, mw, mh, 12.0, pal.surface);
            c.stroke_rrect(mx, my, mw, mh, 12.0, 1.3, pal.border_strong);
            let title = match vm.modal {
                ExplorerModal::NewFolder => "Folder Baru",
                ExplorerModal::Rename(_) => "Ubah Nama",
                ExplorerModal::None => "",
            };
            c.draw_text(&mut self.fonts, title, mx + 20.0, my + 28.0, FontFace::InterBold, 14.0, pal.text_primary);
            c.fill_rrect(mx + 20.0, my + 44.0, mw - 40.0, 34.0, 8.0, pal.surface_subtle);
            c.stroke_rrect(mx + 20.0, my + 44.0, mw - 40.0, 34.0, 8.0, 1.2, pal.primary);
            let disp = format!("{}|", vm.modal_input);
            c.draw_text_ellipsized(&mut self.fonts, &disp, mx + 30.0, my + 65.0, FontFace::InterReg, 12.0, mw - 60.0, pal.text_primary);
            hits.push(ExplorerHit {
                x: mx + 20.0,
                y: my + 44.0,
                w: mw - 40.0,
                h: 34.0,
                action: ExplorerAction::FocusModalInput,
            });
            if let Some(ref err) = vm.modal_error {
                c.draw_text_ellipsized(&mut self.fonts, err, mx + 20.0, my + 96.0, FontFace::InterMed, 10.2, mw - 40.0, pal.danger);
            }
            // Cancel & Submit buttons
            c.fill_rrect(mx + mw - 196.0, my + 108.0, 82.0, 30.0, 7.0, pal.surface_elevated);
            c.draw_text_centered(&mut self.fonts, "Batal", mx + mw - 155.0, my + 127.0, FontFace::InterMed, 11.2, pal.text_secondary);
            hits.push(ExplorerHit {
                x: mx + mw - 196.0,
                y: my + 108.0,
                w: 82.0,
                h: 30.0,
                action: ExplorerAction::CancelModal,
            });
            c.fill_rrect(mx + mw - 104.0, my + 108.0, 84.0, 30.0, 7.0, pal.primary);
            c.draw_text_centered(
                &mut self.fonts,
                "Simpan",
                mx + mw - 62.0,
                my + 127.0,
                FontFace::InterSemi,
                11.2,
                if vm.is_dark { Rgba::hex(0x09090B, 255) } else { Rgba::hex(0xFFFFFF, 255) },
            );
            hits.push(ExplorerHit {
                x: mx + mw - 104.0,
                y: my + 108.0,
                w: 84.0,
                h: 30.0,
                action: ExplorerAction::SubmitModal,
            });
        }

        copy_premul_rgba_to_bgra(pm.data(), dst_bgra);
        self.pixmap = Some(pm);
    }
}

pub fn render_explorer_previews(out_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let mut renderer = ExplorerRenderer::new();
    let lw = DEFAULT_EXPLORER_W;
    let lh = DEFAULT_EXPLORER_H;
    let fb_w = lw as u32;
    let fb_h = lh as u32;
    let mut bgra = vec![0u8; (fb_w * fb_h * 4) as usize];
    let mut rgba = vec![0u8; bgra.len()];
    let mut hits = Vec::new();

    let entries = vec![
        FsEntry { name: "desktop-rust".into(), path: PathBuf::from("D:\\AWAKEN\\desktop-rust"), is_dir: true, is_hidden: false, size: 0, modified_epoch: 1767000000, modified_label: "29/12/2026 22:15".into(), kind: FileKind::Folder },
        FsEntry { name: "docs".into(), path: PathBuf::from("D:\\AWAKEN\\docs"), is_dir: true, is_hidden: false, size: 0, modified_epoch: 1766990000, modified_label: "29/12/2026 20:40".into(), kind: FileKind::Folder },
        FsEntry { name: "lib".into(), path: PathBuf::from("D:\\AWAKEN\\lib"), is_dir: true, is_hidden: false, size: 0, modified_epoch: 1766980000, modified_label: "29/12/2026 19:02".into(), kind: FileKind::Folder },
        FsEntry { name: "Cargo.toml".into(), path: PathBuf::from("D:\\AWAKEN\\desktop-rust\\Cargo.toml"), is_dir: false, is_hidden: false, size: 2340, modified_epoch: 1766970000, modified_label: "29/12/2026 18:11".into(), kind: FileKind::Code },
        FsEntry { name: "awaken-icon.png".into(), path: PathBuf::from("D:\\AWAKEN\\awaken-icon.png"), is_dir: false, is_hidden: false, size: 184_320, modified_epoch: 1766960000, modified_label: "28/12/2026 14:22".into(), kind: FileKind::Image },
        FsEntry { name: "alarm-tone.wav".into(), path: PathBuf::from("D:\\AWAKEN\\alarm-tone.wav"), is_dir: false, is_hidden: false, size: 64_044, modified_epoch: 1766950000, modified_label: "28/12/2026 11:05".into(), kind: FileKind::Audio },
        FsEntry { name: "awaken-v3.3.0.apk".into(), path: PathBuf::from("D:\\AWAKEN\\awaken-v3.3.0.apk"), is_dir: false, is_hidden: false, size: 80_144_949, modified_epoch: 1766940000, modified_label: "29/12/2026 12:08".into(), kind: FileKind::Archive },
        FsEntry { name: "CHANGELOG.md".into(), path: PathBuf::from("D:\\AWAKEN\\CHANGELOG.md"), is_dir: false, is_hidden: false, size: 14_820, modified_epoch: 1766930000, modified_label: "29/12/2026 12:05".into(), kind: FileKind::Document },
    ];

    for (is_dark, fname) in [(true, "explorer_dark.png"), (false, "explorer_light.png")] {
        let mut vm = ExplorerViewModel::new(PathBuf::from("D:\\laporan antigravity\\projects\\AWAKEN"), is_dark);
        vm.quick_access = vec![
            QuickAccessItem { label: "Desktop".into(), path: PathBuf::from("C:\\Users\\Mbud\\Desktop") },
            QuickAccessItem { label: "Unduhan".into(), path: PathBuf::from("C:\\Users\\Mbud\\Downloads") },
            QuickAccessItem { label: "Dokumen".into(), path: PathBuf::from("C:\\Users\\Mbud\\Documents") },
        ];
        vm.favorites = vec![PathBuf::from("D:\\laporan antigravity\\projects\\AWAKEN")];
        vm.drives = vec![
            DriveInfo { root: "C:\\".into(), label: "Windows (C:)".into(), kind_label: "Lokal".into(), total_bytes: 256_000_000_000, free_bytes: 42_000_000_000 },
            DriveInfo { root: "D:\\".into(), label: "Data (D:)".into(), kind_label: "Lokal".into(), total_bytes: 512_000_000_000, free_bytes: 268_000_000_000 },
        ];
        vm.tabs.push(ExplorerTab::new(PathBuf::from("D:\\laporan antigravity\\tools")));
        vm.current_mut().all_entries = entries.clone();
        vm.current_mut().visible_entries = entries.clone();
        vm.current_mut().selected.insert(PathBuf::from("D:\\AWAKEN\\desktop-rust"));
        renderer.render_to_bgra(&vm, lw, lh, 1.0, &mut bgra, fb_w, fb_h, &mut hits);
        crate::gfx::copy_premul_bgra_to_straight_rgba(&bgra, &mut rgba);
        image::save_buffer(out_dir.join(fname), &rgba, fb_w, fb_h, image::ColorType::Rgba8)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
