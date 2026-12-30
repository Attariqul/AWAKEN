use crate::explorer_fs::{
    default_start_dir, filter_entries_instant, sort_entries, split_breadcrumbs, DriveInfo,
    FileKind, FsEntry, QuickAccessItem, SortColumn, SortOrder,
};
use crate::explorer_ops::{
    format_unix_mode, is_trash_path, ClipboardMode, ConflictPolicy, DeviceEntry, FileClipboard,
    FilePropertiesInfo, OpenWithApp, ThumbnailCache, TRASH_VIRTUAL_PATH,
};
use crate::gfx::{
    copy_premul_rgba_to_bgra, point_in, Canvas, FontBook, FontFace, IconKind, Rgba, ThemePalette,
};
use crate::win_sys::format_bytes;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use tiny_skia::Pixmap;

pub const DEFAULT_EXPLORER_W: f32 = 1180.0;
pub const DEFAULT_EXPLORER_H: f32 = 720.0;
pub const TAB_BAR_H: f32 = 36.0;
pub const TOOLBAR_H: f32 = 44.0;
pub const SIDEBAR_W: f32 = 232.0;
pub const PREVIEW_W: f32 = 260.0;
pub const HEADER_H: f32 = 30.0;
pub const ROW_H: f32 = 32.0;
pub const GRID_TILE_W: f32 = 112.0;
pub const GRID_TILE_H: f32 = 116.0;
pub const GRID_GAP: f32 = 10.0;
pub const STATUS_H: f32 = 28.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExplorerViewMode {
    Details,
    Grid,
}

#[derive(Clone, Debug)]
pub struct ExplorerJobBanner {
    pub label: String,
    pub progress: f32,
}

#[derive(Clone, Debug)]
pub struct PreviewData {
    pub path: PathBuf,
    pub image: Option<Pixmap>,
    pub text_lines: Vec<String>,
    pub mime_type: String,
    pub unix_mode: Option<u32>,
    pub modified_label: String,
    pub size_bytes: u64,
    pub is_dir: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExplorerModal {
    None,
    NewFolder,
    NewFile,
    Rename(PathBuf),
    ConfirmPermanentDelete(Vec<PathBuf>),
    ConfirmEmptyTrash(usize),
    Properties(FilePropertiesInfo),
    ConflictPrompt {
        sources: Vec<PathBuf>,
        dest_dir: PathBuf,
        mode: ClipboardMode,
        conflict_name: String,
    },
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
    ToggleViewMode,
    ToggleSplitView,
    TogglePreviewPanel,
    SelectPane(bool), // true = right pane
    OpenTerminalHere,
    SortBy(SortColumn),
    SelectRow(usize),
    OpenRow(usize),
    OpenNewFolderModal,
    OpenNewFileModal,
    ExtractZipAll,
    SubmitModal,
    CancelModal,
    FocusModalInput,
    ConfirmDeletePermanent,
    ConfirmEmptyTrash,
    ResolveConflict(ConflictPolicy),
    ToggleChmodBit(u32),
    DeviceMount(String),
    DeviceUnmount(String, bool),
    TrashRestoreSelected,
    TrashEmptyPrompt,
    ContextAction(ContextMenuCommand),
    OpenWithLaunch(PathBuf),
    DismissContextMenu,
    OpenPropertiesSelected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContextMenuCommand {
    Open,
    OpenInNewTab,
    ToggleOpenWith,
    Cut,
    Copy,
    Paste,
    Duplicate,
    Rename,
    CopyPath,
    MoveToTrash,
    DeletePermanent,
    CompressZip,
    CompressTarGz,
    ExtractArchive,
    ToggleFavorite,
    NewFolder,
    NewFile,
    OpenTerminal,
    Properties,
    TrashRestore,
    TrashDeletePermanent,
    TrashEmpty,
    CopyToOtherPane,
    MoveToOtherPane,
}

#[derive(Clone, Debug)]
pub struct ContextMenuItem {
    pub label: String,
    pub cmd: Option<ContextMenuCommand>, // None = separator
    pub shortcut: &'static str,
    pub danger: bool,
}

#[derive(Clone, Debug)]
pub struct ExplorerContextMenu {
    pub x: f32,
    pub y: f32,
    pub target_path: Option<PathBuf>,
    pub items: Vec<ContextMenuItem>,
    pub show_open_with: bool,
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
    pub split_pane: Option<Box<ExplorerTab>>,
    pub active_pane_right: bool,
    /// Maps virtual `trash:///<name>` path -> `(trash_name, deletion_date, original_path)`.
    pub trash_info: HashMap<PathBuf, (String, String, PathBuf)>,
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
            split_pane: None,
            active_pane_right: false,
            trash_info: HashMap::new(),
        }
    }

    pub fn active_pane(&self) -> &ExplorerTab {
        if self.active_pane_right {
            if let Some(ref right) = self.split_pane {
                return right;
            }
        }
        self
    }

    pub fn active_pane_mut(&mut self) -> &mut ExplorerTab {
        if self.active_pane_right && self.split_pane.is_some() {
            return self.split_pane.as_deref_mut().unwrap();
        }
        self
    }

    pub fn inactive_pane_path(&self) -> Option<PathBuf> {
        let right = self.split_pane.as_ref()?;
        if self.active_pane_right {
            Some(self.path.clone())
        } else {
            Some(right.path.clone())
        }
    }

    pub fn title(&self) -> String {
        let cur = self.active_pane();
        if is_trash_path(&cur.path) {
            return "Tempat Sampah".to_string();
        }
        let name = cur
            .path
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty());
        if let Some(n) = name {
            n.to_string()
        } else {
            let s = cur
                .path
                .to_string_lossy()
                .trim_end_matches(['\\', '/'])
                .to_string();
            if s.is_empty() {
                "/".to_string()
            } else {
                s
            }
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
    pub devices: Vec<DeviceEntry>,
    pub trash_count: usize,
    pub show_hidden: bool,
    pub view_mode: ExplorerViewMode,
    pub show_preview_panel: bool,
    pub preview_data: Option<PreviewData>,
    pub clipboard: Option<FileClipboard>,
    pub context_menu: Option<ExplorerContextMenu>,
    pub open_with_submenu: Vec<OpenWithApp>,
    pub job_banner: Option<ExplorerJobBanner>,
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
        let start = if initial_path.is_dir() || is_trash_path(&initial_path) {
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
            devices: Vec::new(),
            trash_count: 0,
            show_hidden: false,
            view_mode: ExplorerViewMode::Details,
            show_preview_panel: false,
            preview_data: None,
            clipboard: None,
            context_menu: None,
            open_with_submenu: Vec::new(),
            job_banner: None,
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

    pub fn active_pane(&self) -> &ExplorerTab {
        self.current().active_pane()
    }

    pub fn active_pane_mut(&mut self) -> &mut ExplorerTab {
        self.current_mut().active_pane_mut()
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
    pub thumbnails: ThumbnailCache,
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
            thumbnails: ThumbnailCache::new(),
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
            let tab_icon = if is_trash_path(&tab.active_pane().path) {
                IconKind::Trash
            } else {
                IconKind::Folder
            };
            c.draw_icon(
                tab_icon,
                tx + 15.0,
                TAB_BAR_H * 0.5 + 1.0,
                12.5,
                if active { pal.text_primary } else { pal.text_muted },
            );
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
        let root_tab = vm.current();
        let active_p = root_tab.active_pane();
        let in_zip = crate::explorer_fs::parse_virtual_zip_path(&active_p.path).is_some();
        let in_trash = is_trash_path(&active_p.path);

        let mut bx = 10.0;
        let by = tb_y + 8.0;
        for (icon, enabled, act) in [
            (IconKind::ArrowLeft, active_p.can_back(), ExplorerAction::Back),
            (IconKind::ArrowRight, active_p.can_forward(), ExplorerAction::Forward),
            (IconKind::ArrowUp, !in_trash && active_p.path.parent().is_some(), ExplorerAction::Up),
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
            bx += 30.0;
        }

        // Right toolbar controls: Search + quick icons (View, Split, Preview, Terminal) + Action button(s)
        let search_w = 186.0f32.min((logical_w * 0.19).max(130.0));
        let search_x = logical_w - search_w - 10.0;
        let mut rx = search_x - 6.0;

        // Compact icon toggles: Terminal | Preview | Split | Grid/List
        let is_split = root_tab.split_pane.is_some();
        for (icon, active, act) in [
            (IconKind::Terminal, false, ExplorerAction::OpenTerminalHere),
            (IconKind::InfoCircle, vm.show_preview_panel, ExplorerAction::TogglePreviewPanel),
            (IconKind::SplitView, is_split, ExplorerAction::ToggleSplitView),
            (
                if vm.view_mode == ExplorerViewMode::Grid {
                    IconKind::GridDashboard
                } else {
                    IconKind::SidebarToggle
                },
                vm.view_mode == ExplorerViewMode::Grid,
                ExplorerAction::ToggleViewMode,
            ),
        ] {
            rx -= 30.0;
            let hov = point_in(vm.hover_pos, rx, by, 28.0, 28.0);
            if active || hov {
                c.fill_rrect(rx, by, 28.0, 28.0, 7.0, if active { pal.surface_elevated } else { pal.surface_subtle });
                if active {
                    c.stroke_rrect(rx, by, 28.0, 28.0, 7.0, 0.8, pal.border_strong);
                }
            }
            c.draw_icon(icon, rx + 14.0, by + 14.0, 13.0, if active || hov { pal.text_primary } else { pal.text_secondary });
            hits.push(ExplorerHit { x: rx, y: by, w: 28.0, h: 28.0, action: act });
        }

        rx -= 6.0;
        if in_trash {
            let empty_w = 96.0;
            rx -= empty_w;
            let ehov = point_in(vm.hover_pos, rx, by, empty_w, 28.0);
            c.fill_rrect(rx, by, empty_w, 28.0, 8.0, if ehov { pal.danger.mul_alpha(0.25) } else { pal.surface });
            c.stroke_rrect(rx, by, empty_w, 28.0, 8.0, 0.9, pal.border);
            c.draw_text_centered(&mut self.fonts, "Kosongkan", rx + empty_w * 0.5, by + 18.0, FontFace::InterMed, 10.8, pal.danger);
            hits.push(ExplorerHit { x: rx, y: by, w: empty_w, h: 28.0, action: ExplorerAction::TrashEmptyPrompt });
            rx -= 6.0;

            let res_w = 82.0;
            rx -= res_w;
            let rhov = point_in(vm.hover_pos, rx, by, res_w, 28.0);
            c.fill_rrect(rx, by, res_w, 28.0, 8.0, if rhov { pal.surface_elevated } else { pal.surface });
            c.stroke_rrect(rx, by, res_w, 28.0, 8.0, 0.9, pal.border);
            c.draw_text_centered(&mut self.fonts, "Pulihkan", rx + res_w * 0.5, by + 18.0, FontFace::InterMed, 10.8, pal.text_primary);
            hits.push(ExplorerHit { x: rx, y: by, w: res_w, h: 28.0, action: ExplorerAction::TrashRestoreSelected });
            rx -= 6.0;
        } else if in_zip {
            let ex_w = 86.0;
            rx -= ex_w;
            let ehov = point_in(vm.hover_pos, rx, by, ex_w, 28.0);
            c.fill_rrect(rx, by, ex_w, 28.0, 8.0, if ehov { pal.surface_elevated } else { pal.surface });
            c.stroke_rrect(rx, by, ex_w, 28.0, 8.0, 0.9, pal.border);
            c.draw_icon(IconKind::Download, rx + 14.0, by + 14.0, 12.0, pal.text_primary);
            c.draw_text(&mut self.fonts, "Ekstrak", rx + 26.0, by + 18.0, FontFace::InterMed, 10.8, pal.text_primary);
            hits.push(ExplorerHit { x: rx, y: by, w: ex_w, h: 28.0, action: ExplorerAction::ExtractZipAll });
            rx -= 6.0;
        } else {
            // "+ Folder" & "+ Berkas"
            let nf_w = 78.0;
            rx -= nf_w;
            let nf_hov = point_in(vm.hover_pos, rx, by, nf_w, 28.0);
            c.fill_rrect(rx, by, nf_w, 28.0, 8.0, if nf_hov { pal.surface_elevated } else { pal.surface });
            c.stroke_rrect(rx, by, nf_w, 28.0, 8.0, 0.9, pal.border);
            c.draw_icon(IconKind::Plus, rx + 14.0, by + 14.0, 11.0, pal.text_primary);
            c.draw_text(&mut self.fonts, "Folder", rx + 25.0, by + 18.0, FontFace::InterMed, 10.8, pal.text_primary);
            hits.push(ExplorerHit { x: rx, y: by, w: nf_w, h: 28.0, action: ExplorerAction::OpenNewFolderModal });
            rx -= 6.0;

            let nfile_w = 30.0;
            rx -= nfile_w;
            let fh = point_in(vm.hover_pos, rx, by, nfile_w, 28.0);
            c.fill_rrect(rx, by, nfile_w, 28.0, 8.0, if fh { pal.surface_elevated } else { pal.surface });
            c.stroke_rrect(rx, by, nfile_w, 28.0, 8.0, 0.9, pal.border);
            c.draw_icon(IconKind::FilePlus, rx + 15.0, by + 14.0, 13.0, pal.text_primary);
            hits.push(ExplorerHit { x: rx, y: by, w: nfile_w, h: 28.0, action: ExplorerAction::OpenNewFileModal });
            rx -= 6.0;
        }

        // Breadcrumb / Editable Address Bar
        let addr_x = bx + 4.0;
        let addr_w = (rx - addr_x).max(120.0);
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
        hits.push(ExplorerHit { x: addr_x, y: by, w: addr_w, h: 28.0, action: ExplorerAction::StartEditPath });
        if vm.focus == FocusTarget::AddressBar {
            let txt = format!("{}|", vm.address_input);
            c.draw_text_ellipsized(&mut self.fonts, &txt, addr_x + 10.0, by + 18.0, FontFace::InterReg, 11.2, addr_w - 20.0, pal.text_primary);
        } else if in_trash {
            c.draw_icon(IconKind::Trash, addr_x + 16.0, by + 14.0, 12.0, pal.text_secondary);
            c.draw_text(&mut self.fonts, "Tempat Sampah (trash:///)", addr_x + 30.0, by + 18.0, FontFace::InterSemi, 11.0, pal.text_primary);
        } else {
            let segs = split_breadcrumbs(&active_p.path);
            let avail_w = (addr_w - 16.0).max(40.0);
            let seg_widths: Vec<f32> = segs
                .iter()
                .map(|s| (self.fonts.measure(&s.label, FontFace::InterMed, 11.0) + 12.0).min(140.0))
                .collect();
            let chev_w = 12.0;
            let total_w: f32 = seg_widths.iter().sum::<f32>() + segs.len().saturating_sub(1) as f32 * chev_w;
            let display_items: Vec<Option<usize>> = if total_w <= avail_w || segs.len() <= 1 {
                (0..segs.len()).map(Some).collect()
            } else {
                let ell_w = 22.0;
                let last_idx = segs.len() - 1;
                let mut trailing = vec![last_idx];
                let mut used = seg_widths[last_idx];
                let first_w = seg_widths[0];
                let keep_first = first_w + chev_w + ell_w + chev_w + used <= avail_w;
                let base_overhead = if keep_first { first_w + chev_w + ell_w + chev_w } else { ell_w + chev_w };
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
                        let tw = if is_last { raw_w.min((max_x - sx).max(36.0)) } else { raw_w };
                        if sx + tw > max_x + 0.5 && !is_last {
                            continue;
                        }
                        if point_in(vm.hover_pos, sx, by + 3.0, tw, 22.0) {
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
                        hits.push(ExplorerHit { x: sx, y: by + 2.0, w: tw, h: 24.0, action: ExplorerAction::NavigatePath(seg.path.clone()) });
                        sx += tw + 1.0;
                    }
                }
            }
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
        let q_text = if active_p.search_query.is_empty() && vm.focus != FocusTarget::SearchBar {
            "Cari... (Ctrl+F)".to_string()
        } else if vm.focus == FocusTarget::SearchBar {
            format!("{}|", active_p.search_query)
        } else {
            active_p.search_query.clone()
        };
        c.draw_text_ellipsized(
            &mut self.fonts,
            &q_text,
            search_x + 26.0,
            by + 18.0,
            FontFace::InterReg,
            11.0,
            search_w - 34.0,
            if active_p.search_query.is_empty() && vm.focus != FocusTarget::SearchBar {
                pal.text_muted
            } else {
                pal.text_primary
            },
        );
        hits.push(ExplorerHit { x: search_x, y: by, w: search_w, h: 28.0, action: ExplorerAction::FocusSearch });

        // ---- 3. Sidebar (232px) ----
        let body_y = TAB_BAR_H + TOOLBAR_H;
        let body_h = (logical_h - body_y - STATUS_H).max(100.0);
        c.fill_rrect(0.0, body_y, SIDEBAR_W, body_h, 0.0, pal.sidebar);
        c.draw_line(SIDEBAR_W, body_y, SIDEBAR_W, body_y + body_h, 1.0, pal.border);

        let mut sy = body_y + 18.0;
        c.draw_text(&mut self.fonts, "AKSES CEPAT", 14.0, sy, FontFace::InterSemi, 9.2, pal.text_muted);
        sy += 8.0;
        for qa in &vm.quick_access {
            if sy + 27.0 > body_y + body_h - 60.0 {
                break;
            }
            let active = active_p.path == qa.path;
            let hov = point_in(vm.hover_pos, 8.0, sy, SIDEBAR_W - 16.0, 26.0);
            if active || hov {
                c.fill_rrect(8.0, sy, SIDEBAR_W - 16.0, 26.0, 7.0, if active { pal.surface_elevated } else { pal.surface_subtle });
            }
            c.draw_icon(IconKind::Folder, 22.0, sy + 13.0, 12.0, if active { pal.text_primary } else { pal.text_muted });
            c.draw_text_ellipsized(&mut self.fonts, &qa.label, 36.0, sy + 17.0, if active { FontFace::InterSemi } else { FontFace::InterMed }, 11.0, SIDEBAR_W - 48.0, if active { pal.text_primary } else { pal.text_secondary });
            hits.push(ExplorerHit { x: 8.0, y: sy, w: SIDEBAR_W - 16.0, h: 26.0, action: ExplorerAction::NavigatePath(qa.path.clone()) });
            sy += 27.0;
        }

        // Tempat Sampah (`trash:///`) entry
        if sy + 28.0 < body_y + body_h - 40.0 {
            let t_active = is_trash_path(&active_p.path);
            let t_hov = point_in(vm.hover_pos, 8.0, sy, SIDEBAR_W - 16.0, 26.0);
            if t_active || t_hov {
                c.fill_rrect(8.0, sy, SIDEBAR_W - 16.0, 26.0, 7.0, if t_active { pal.surface_elevated } else { pal.surface_subtle });
            }
            c.draw_icon(IconKind::Trash, 22.0, sy + 13.0, 12.0, if t_active { pal.text_primary } else { pal.text_muted });
            c.draw_text(&mut self.fonts, "Tempat Sampah", 36.0, sy + 17.0, if t_active { FontFace::InterSemi } else { FontFace::InterMed }, 11.0, if t_active { pal.text_primary } else { pal.text_secondary });
            if vm.trash_count > 0 {
                let badge = vm.trash_count.min(99).to_string();
                c.fill_rrect(SIDEBAR_W - 36.0, sy + 5.0, 22.0, 16.0, 8.0, pal.surface_elevated);
                c.draw_text_centered(&mut self.fonts, &badge, SIDEBAR_W - 25.0, sy + 16.0, FontFace::GeistSemi, 8.8, pal.text_secondary);
            }
            hits.push(ExplorerHit { x: 8.0, y: sy, w: SIDEBAR_W - 16.0, h: 26.0, action: ExplorerAction::NavigatePath(PathBuf::from(TRASH_VIRTUAL_PATH)) });
            sy += 28.0;
        }

        if !vm.favorites.is_empty() && sy + 40.0 < body_y + body_h {
            sy += 10.0;
            c.draw_text(&mut self.fonts, "FAVORIT", 14.0, sy, FontFace::InterSemi, 9.2, pal.text_muted);
            sy += 8.0;
            for fav in &vm.favorites {
                if sy + 27.0 > body_y + body_h - 40.0 {
                    break;
                }
                let lbl = fav
                    .file_name()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| fav.to_str().unwrap_or("Folder"));
                let active = active_p.path == *fav;
                let hov = point_in(vm.hover_pos, 8.0, sy, SIDEBAR_W - 16.0, 26.0);
                if active || hov {
                    c.fill_rrect(8.0, sy, SIDEBAR_W - 16.0, 26.0, 7.0, if active { pal.surface_elevated } else { pal.surface_subtle });
                }
                c.draw_icon(IconKind::Pin, 22.0, sy + 13.0, 11.0, pal.text_secondary);
                c.draw_text_ellipsized(&mut self.fonts, lbl, 36.0, sy + 17.0, FontFace::InterMed, 11.0, SIDEBAR_W - 48.0, pal.text_secondary);
                hits.push(ExplorerHit { x: 8.0, y: sy, w: SIDEBAR_W - 16.0, h: 26.0, action: ExplorerAction::NavigatePath(fav.clone()) });
                sy += 27.0;
            }
        }

        // Devices (Linux block devices with Mount/Eject) OR legacy Drives
        if !vm.devices.is_empty() && sy + 42.0 < body_y + body_h {
            sy += 12.0;
            c.draw_text(&mut self.fonts, "PERANGKAT & DRIVE", 14.0, sy, FontFace::InterSemi, 9.2, pal.text_muted);
            sy += 8.0;
            for dev in &vm.devices {
                if sy + 44.0 > body_y + body_h - 6.0 {
                    break;
                }
                let mounted = dev.mountpoint.is_some();
                let active = dev.mountpoint.as_ref().is_some_and(|mp| active_p.path == Path::new(mp));
                let hov = point_in(vm.hover_pos, 8.0, sy, SIDEBAR_W - 16.0, 42.0);
                if active || hov {
                    c.fill_rrect(8.0, sy, SIDEBAR_W - 16.0, 42.0, 8.0, if active { pal.surface_elevated } else { pal.surface_subtle });
                }
                c.draw_icon(IconKind::Drive, 22.0, sy + 14.0, 12.5, if mounted { pal.text_secondary } else { pal.text_muted });
                let btn_space = if !dev.is_system { 24.0 } else { 0.0 };
                c.draw_text_ellipsized(&mut self.fonts, &dev.label, 36.0, sy + 16.0, FontFace::InterMed, 10.6, SIDEBAR_W - 50.0 - btn_space, if mounted { pal.text_primary } else { pal.text_secondary });

                if mounted {
                    let ratio = dev.used_ratio();
                    let bar_w = SIDEBAR_W - 50.0 - btn_space;
                    c.fill_rrect(36.0, sy + 22.0, bar_w, 4.0, 2.0, pal.border_strong);
                    c.fill_rrect(36.0, sy + 22.0, (bar_w * ratio).max(3.0), 4.0, 2.0, if ratio >= 0.88 { pal.warning } else { pal.primary });
                    let free_lbl = format!("{} bebas", format_bytes(dev.free_bytes));
                    c.draw_text(&mut self.fonts, &free_lbl, 36.0, sy + 36.0, FontFace::GeistReg, 8.8, pal.text_muted);
                    if let Some(ref mp) = dev.mountpoint {
                        hits.push(ExplorerHit {
                            x: 8.0,
                            y: sy,
                            w: SIDEBAR_W - 16.0 - btn_space,
                            h: 42.0,
                            action: ExplorerAction::NavigatePath(PathBuf::from(mp)),
                        });
                    }
                    if !dev.is_system {
                        let ex = SIDEBAR_W - 30.0;
                        if point_in(vm.hover_pos, ex, sy + 10.0, 20.0, 22.0) {
                            c.fill_rrect(ex, sy + 10.0, 20.0, 22.0, 5.0, pal.surface_elevated);
                        }
                        c.draw_icon(IconKind::Eject, ex + 10.0, sy + 21.0, 10.0, pal.text_secondary);
                        hits.push(ExplorerHit {
                            x: ex,
                            y: sy + 8.0,
                            w: 22.0,
                            h: 26.0,
                            action: ExplorerAction::DeviceUnmount(dev.dev_path.clone(), dev.removable),
                        });
                    }
                } else {
                    let sub = format!("{} · Klik untuk mount", format_bytes(dev.size_bytes));
                    c.draw_text_ellipsized(&mut self.fonts, &sub, 36.0, sy + 33.0, FontFace::InterReg, 8.8, SIDEBAR_W - 50.0, pal.text_muted);
                    hits.push(ExplorerHit {
                        x: 8.0,
                        y: sy,
                        w: SIDEBAR_W - 16.0,
                        h: 42.0,
                        action: ExplorerAction::DeviceMount(dev.dev_path.clone()),
                    });
                }
                sy += 44.0;
            }
        } else if !vm.drives.is_empty() && sy + 40.0 < body_y + body_h {
            sy += 12.0;
            c.draw_text(&mut self.fonts, "DRIVE PENYIMPANAN", 14.0, sy, FontFace::InterSemi, 9.2, pal.text_muted);
            sy += 8.0;
            for dr in &vm.drives {
                if sy + 44.0 > body_y + body_h - 6.0 {
                    break;
                }
                let p = PathBuf::from(&dr.root);
                let active = active_p.path == p;
                let hov = point_in(vm.hover_pos, 8.0, sy, SIDEBAR_W - 16.0, 42.0);
                if active || hov {
                    c.fill_rrect(8.0, sy, SIDEBAR_W - 16.0, 42.0, 8.0, if active { pal.surface_elevated } else { pal.surface_subtle });
                }
                c.draw_icon(IconKind::Drive, 22.0, sy + 14.0, 12.5, pal.text_secondary);
                c.draw_text_ellipsized(&mut self.fonts, &dr.label, 36.0, sy + 16.0, FontFace::InterMed, 10.6, SIDEBAR_W - 50.0, pal.text_primary);
                let ratio = dr.used_ratio();
                let bar_w = SIDEBAR_W - 50.0;
                c.fill_rrect(36.0, sy + 22.0, bar_w, 4.0, 2.0, pal.border_strong);
                c.fill_rrect(36.0, sy + 22.0, (bar_w * ratio).max(3.0), 4.0, 2.0, if ratio >= 0.88 { pal.warning } else { pal.primary });
                c.draw_text(&mut self.fonts, &format!("{} bebas", format_bytes(dr.free_bytes)), 36.0, sy + 36.0, FontFace::GeistReg, 8.8, pal.text_muted);
                hits.push(ExplorerHit { x: 8.0, y: sy, w: SIDEBAR_W - 16.0, h: 42.0, action: ExplorerAction::NavigatePath(p) });
                sy += 44.0;
            }
        }

        // ---- 4. Panes Area (Single or Split 50/50) + Optional Preview Panel ----
        let preview_reserve = if vm.show_preview_panel && logical_w >= 860.0 { PREVIEW_W } else { 0.0 };
        let content_x = SIDEBAR_W + 1.0;
        let content_w = (logical_w - content_x - preview_reserve).max(220.0);

        if let Some(ref right_pane) = root_tab.split_pane {
            let half_w = (content_w - 2.0) * 0.5;
            self.render_pane(
                &mut c,
                &pal,
                vm,
                root_tab,
                false,
                !root_tab.active_pane_right,
                content_x,
                body_y,
                half_w,
                body_h,
                hits,
            );
            c.draw_line(content_x + half_w + 1.0, body_y, content_x + half_w + 1.0, body_y + body_h, 1.0, pal.border_strong);
            self.render_pane(
                &mut c,
                &pal,
                vm,
                right_pane,
                true,
                root_tab.active_pane_right,
                content_x + half_w + 2.0,
                body_y,
                half_w,
                body_h,
                hits,
            );
        } else {
            self.render_pane(
                &mut c,
                &pal,
                vm,
                root_tab,
                false,
                true,
                content_x,
                body_y,
                content_w,
                body_h,
                hits,
            );
        }

        // ---- 5. Optional Right Preview / Info Panel (260px) ----
        if preview_reserve > 0.0 {
            let px = logical_w - PREVIEW_W;
            c.fill_rrect(px, body_y, PREVIEW_W, body_h, 0.0, pal.sidebar);
            c.draw_line(px, body_y, px, body_y + body_h, 1.0, pal.border);
            c.draw_text(&mut self.fonts, "PRATINJAU & INFO", px + 14.0, body_y + 20.0, FontFace::InterSemi, 9.5, pal.text_muted);

            let mut py = body_y + 34.0;
            if let Some(ref pd) = vm.preview_data {
                let box_w = PREVIEW_W - 28.0;
                if let Some(ref img) = pd.image {
                    let iw = img.width() as f32;
                    let ih = img.height() as f32;
                    let scale = (box_w / iw.max(1.0)).min(170.0 / ih.max(1.0)).min(1.0);
                    let dw = iw * scale;
                    let dh = ih * scale;
                    c.fill_rrect(px + 14.0, py, box_w, dh.max(80.0), 8.0, pal.canvas);
                    c.draw_pixmap_scaled(img, px + 14.0 + (box_w - dw) * 0.5, py + (dh.max(80.0) - dh) * 0.5, dw, dh);
                    py += dh.max(80.0) + 14.0;
                } else if !pd.text_lines.is_empty() {
                    let box_h = 180.0f32.min(body_h * 0.42);
                    c.fill_rrect(px + 14.0, py, box_w, box_h, 8.0, pal.canvas);
                    c.stroke_rrect(px + 14.0, py, box_w, box_h, 8.0, 0.8, pal.border);
                    let mut ty = py + 16.0;
                    for line in &pd.text_lines {
                        if ty > py + box_h - 8.0 {
                            break;
                        }
                        c.draw_text_ellipsized(&mut self.fonts, line, px + 22.0, ty, FontFace::GeistReg, 8.6, box_w - 16.0, pal.text_secondary);
                        ty += 12.5;
                    }
                    py += box_h + 14.0;
                } else {
                    c.fill_rrect(px + 14.0, py, box_w, 86.0, 10.0, pal.canvas);
                    c.draw_icon(if pd.is_dir { IconKind::Folder } else { IconKind::FileGeneric }, px + PREVIEW_W * 0.5, py + 43.0, 32.0, pal.text_secondary);
                    py += 100.0;
                }

                let name = pd.path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                c.draw_text_ellipsized(&mut self.fonts, &name, px + 14.0, py, FontFace::InterBold, 12.0, box_w, pal.text_primary);
                py += 20.0;
                for (k, v) in [
                    ("MIME", pd.mime_type.as_str()),
                    ("Ukuran", &if pd.is_dir { "Folder".into() } else { format_bytes(pd.size_bytes) }),
                    ("Diubah", pd.modified_label.as_str()),
                ] {
                    c.draw_text(&mut self.fonts, k, px + 14.0, py, FontFace::InterSemi, 9.5, pal.text_muted);
                    c.draw_text_ellipsized(&mut self.fonts, v, px + 68.0, py, FontFace::InterReg, 9.8, box_w - 54.0, pal.text_secondary);
                    py += 18.0;
                }
                if let Some(m) = pd.unix_mode {
                    c.draw_text(&mut self.fonts, "Izin", px + 14.0, py, FontFace::InterSemi, 9.5, pal.text_muted);
                    c.draw_text(&mut self.fonts, &format_unix_mode(m), px + 68.0, py, FontFace::GeistReg, 9.2, pal.text_secondary);
                    py += 22.0;
                }
                py += 8.0;
                c.fill_rrect(px + 14.0, py, box_w, 28.0, 7.0, pal.surface_elevated);
                c.draw_text_centered(&mut self.fonts, "Properti & Izin (Alt+Enter)", px + PREVIEW_W * 0.5, py + 18.0, FontFace::InterMed, 10.2, pal.text_primary);
                hits.push(ExplorerHit { x: px + 14.0, y: py, w: box_w, h: 28.0, action: ExplorerAction::OpenPropertiesSelected });
            } else {
                c.draw_text(&mut self.fonts, "Pilih berkas untuk pratinjau.", px + 14.0, py + 16.0, FontFace::InterReg, 10.5, pal.text_muted);
            }
        }

        // ---- 6. Status Bar (28px) ----
        let sb_y = logical_h - STATUS_H;
        c.fill_rrect(0.0, sb_y, logical_w, STATUS_H, 0.0, pal.sidebar);
        c.draw_line(0.0, sb_y + 0.5, logical_w, sb_y + 0.5, 1.0, pal.border);
        let mut status = format!("{} item", active_p.visible_entries.len());
        if !active_p.selected.is_empty() {
            let sel_bytes = active_p.selected_bytes();
            if sel_bytes > 0 {
                status.push_str(&format!("  ·  {} dipilih ({})", active_p.selected.len(), format_bytes(sel_bytes)));
            } else {
                status.push_str(&format!("  ·  {} dipilih", active_p.selected.len()));
            }
        }
        if let Some(ref cb) = vm.clipboard {
            let verb = if cb.mode == ClipboardMode::Copy { "disalin" } else { "dipotong" };
            status.push_str(&format!("  ·  {} {verb}", cb.paths.len()));
        }
        if in_zip {
            status.push_str("  ·  Arsip (Read-Only)");
        }
        if let Some(ref t) = vm.toast {
            status.push_str(&format!("  ·  {t}"));
        }
        let max_status_w = if vm.job_banner.is_some() { logical_w - 340.0 } else { logical_w - 160.0 };
        c.draw_text_ellipsized(&mut self.fonts, &status, 14.0, sb_y + 18.0, FontFace::InterReg, 10.2, max_status_w.max(100.0), pal.text_secondary);

        if let Some(ref job) = vm.job_banner {
            let jx = logical_w - 310.0;
            c.fill_rrect(jx, sb_y + 6.0, 170.0, 16.0, 4.0, pal.surface_elevated);
            c.fill_rrect(jx, sb_y + 6.0, 170.0 * job.progress.clamp(0.05, 1.0), 16.0, 4.0, pal.accent.mul_alpha(0.55));
            c.draw_text_ellipsized(&mut self.fonts, &job.label, jx + 6.0, sb_y + 17.5, FontFace::InterMed, 9.0, 158.0, pal.text_primary);
        }

        let hid_lbl = if vm.show_hidden { "Tersembunyi: ON" } else { "Tersembunyi: OFF" };
        let hx = logical_w - 122.0;
        if point_in(vm.hover_pos, hx, sb_y + 3.0, 110.0, 22.0) {
            c.fill_rrect(hx, sb_y + 3.0, 110.0, 22.0, 5.0, pal.surface_elevated);
        }
        c.draw_text_centered(&mut self.fonts, hid_lbl, hx + 55.0, sb_y + 17.5, FontFace::InterMed, 9.8, if vm.show_hidden { pal.text_primary } else { pal.text_muted });
        hits.push(ExplorerHit { x: hx, y: sb_y, w: 112.0, h: STATUS_H, action: ExplorerAction::ToggleHidden });

        // ---- 7. Context Menu Overlay ----
        if let Some(ref menu) = vm.context_menu {
            let menu_w = 236.0;
            let mut menu_h = 12.0;
            for it in &menu.items {
                menu_h += if it.cmd.is_some() { 26.0 } else { 9.0 };
            }
            let mx = menu.x.clamp(8.0, (logical_w - menu_w - 8.0).max(8.0));
            let my = menu.y.clamp(8.0, (logical_h - menu_h - 8.0).max(8.0));
            c.fill_rrect(mx, my, menu_w, menu_h, 10.0, pal.surface);
            c.stroke_rrect(mx, my, menu_w, menu_h, 10.0, 1.0, pal.border_strong);

            let mut cy = my + 6.0;
            let mut open_with_y = my + 6.0;
            for it in &menu.items {
                if let Some(ref cmd) = it.cmd {
                    if *cmd == ContextMenuCommand::ToggleOpenWith {
                        open_with_y = cy;
                    }
                    let hov = point_in(vm.hover_pos, mx + 5.0, cy, menu_w - 10.0, 25.0);
                    if hov {
                        c.fill_rrect(mx + 5.0, cy, menu_w - 10.0, 25.0, 6.0, pal.surface_elevated);
                    }
                    let fg = if it.danger { pal.danger } else { pal.text_primary };
                    c.draw_text(&mut self.fonts, &it.label, mx + 14.0, cy + 16.5, FontFace::InterMed, 10.8, fg);
                    if !it.shortcut.is_empty() {
                        let sw = self.fonts.measure(it.shortcut, FontFace::GeistReg, 9.2);
                        c.draw_text(&mut self.fonts, it.shortcut, mx + menu_w - sw - 12.0, cy + 16.0, FontFace::GeistReg, 9.2, pal.text_muted);
                    }
                    hits.push(ExplorerHit {
                        x: mx + 4.0,
                        y: cy,
                        w: menu_w - 8.0,
                        h: 25.0,
                        action: ExplorerAction::ContextAction(cmd.clone()),
                    });
                    cy += 26.0;
                } else {
                    c.draw_line(mx + 10.0, cy + 4.0, mx + menu_w - 10.0, cy + 4.0, 1.0, pal.border);
                    cy += 9.0;
                }
            }

            if menu.show_open_with && !vm.open_with_submenu.is_empty() {
                let sw = 210.0;
                let sh = vm.open_with_submenu.len() as f32 * 26.0 + 12.0;
                let sx = if mx + menu_w + sw + 8.0 <= logical_w { mx + menu_w + 4.0 } else { (mx - sw - 4.0).max(8.0) };
                let sy = open_with_y.clamp(8.0, (logical_h - sh - 8.0).max(8.0));
                c.fill_rrect(sx, sy, sw, sh, 10.0, pal.surface);
                c.stroke_rrect(sx, sy, sw, sh, 10.0, 1.0, pal.border_strong);
                let mut oy = sy + 6.0;
                for app in &vm.open_with_submenu {
                    if point_in(vm.hover_pos, sx + 5.0, oy, sw - 10.0, 24.0) {
                        c.fill_rrect(sx + 5.0, oy, sw - 10.0, 24.0, 6.0, pal.surface_elevated);
                    }
                    c.draw_text_ellipsized(&mut self.fonts, &app.name, sx + 14.0, oy + 16.0, FontFace::InterMed, 10.5, sw - 24.0, pal.text_primary);
                    hits.push(ExplorerHit {
                        x: sx + 4.0,
                        y: oy,
                        w: sw - 8.0,
                        h: 25.0,
                        action: ExplorerAction::OpenWithLaunch(app.desktop_path.clone()),
                    });
                    oy += 26.0;
                }
            }
        }

        // ---- 8. Modal Overlay ----
        if vm.modal != ExplorerModal::None {
            hits.clear();
            c.fill_rrect(0.0, 0.0, logical_w, logical_h, 0.0, Rgba::new(0, 0, 0, 145));
            match &vm.modal {
                ExplorerModal::NewFolder | ExplorerModal::NewFile | ExplorerModal::Rename(_) => {
                    let mw = 400.0;
                    let mh = 156.0;
                    let mx = (logical_w - mw) * 0.5;
                    let my = (logical_h - mh) * 0.5;
                    c.fill_rrect(mx, my, mw, mh, 12.0, pal.surface);
                    c.stroke_rrect(mx, my, mw, mh, 12.0, 1.3, pal.border_strong);
                    let title = match vm.modal {
                        ExplorerModal::NewFolder => "Folder Baru",
                        ExplorerModal::NewFile => "Berkas Baru",
                        ExplorerModal::Rename(_) => "Ubah Nama",
                        _ => "",
                    };
                    c.draw_text(&mut self.fonts, title, mx + 20.0, my + 28.0, FontFace::InterBold, 14.0, pal.text_primary);
                    c.fill_rrect(mx + 20.0, my + 44.0, mw - 40.0, 34.0, 8.0, pal.surface_subtle);
                    c.stroke_rrect(mx + 20.0, my + 44.0, mw - 40.0, 34.0, 8.0, 1.2, pal.primary);
                    let disp = format!("{}|", vm.modal_input);
                    c.draw_text_ellipsized(&mut self.fonts, &disp, mx + 30.0, my + 65.0, FontFace::InterReg, 12.0, mw - 60.0, pal.text_primary);
                    hits.push(ExplorerHit { x: mx + 20.0, y: my + 44.0, w: mw - 40.0, h: 34.0, action: ExplorerAction::FocusModalInput });
                    if let Some(ref err) = vm.modal_error {
                        c.draw_text_ellipsized(&mut self.fonts, err, mx + 20.0, my + 96.0, FontFace::InterMed, 10.2, mw - 40.0, pal.danger);
                    }
                    c.fill_rrect(mx + mw - 196.0, my + 108.0, 82.0, 30.0, 7.0, pal.surface_elevated);
                    c.draw_text_centered(&mut self.fonts, "Batal", mx + mw - 155.0, my + 127.0, FontFace::InterMed, 11.2, pal.text_secondary);
                    hits.push(ExplorerHit { x: mx + mw - 196.0, y: my + 108.0, w: 82.0, h: 30.0, action: ExplorerAction::CancelModal });
                    c.fill_rrect(mx + mw - 104.0, my + 108.0, 84.0, 30.0, 7.0, pal.primary);
                    c.draw_text_centered(&mut self.fonts, "Simpan", mx + mw - 62.0, my + 127.0, FontFace::InterSemi, 11.2, if vm.is_dark { Rgba::hex(0x09090B, 255) } else { Rgba::hex(0xFFFFFF, 255) });
                    hits.push(ExplorerHit { x: mx + mw - 104.0, y: my + 108.0, w: 84.0, h: 30.0, action: ExplorerAction::SubmitModal });
                }
                ExplorerModal::ConfirmPermanentDelete(paths) => {
                    let mw = 420.0;
                    let mh = 148.0;
                    let mx = (logical_w - mw) * 0.5;
                    let my = (logical_h - mh) * 0.5;
                    c.fill_rrect(mx, my, mw, mh, 12.0, pal.surface);
                    c.stroke_rrect(mx, my, mw, mh, 12.0, 1.3, pal.danger);
                    c.draw_text(&mut self.fonts, "Hapus Permanen?", mx + 20.0, my + 30.0, FontFace::InterBold, 14.0, pal.text_primary);
                    let msg = format!("{} item akan dihapus selamanya tanpa melewati Trash.", paths.len());
                    c.draw_text_ellipsized(&mut self.fonts, &msg, mx + 20.0, my + 60.0, FontFace::InterReg, 11.2, mw - 40.0, pal.text_secondary);
                    c.fill_rrect(mx + mw - 208.0, my + 98.0, 82.0, 30.0, 7.0, pal.surface_elevated);
                    c.draw_text_centered(&mut self.fonts, "Batal", mx + mw - 167.0, my + 117.0, FontFace::InterMed, 11.0, pal.text_secondary);
                    hits.push(ExplorerHit { x: mx + mw - 208.0, y: my + 98.0, w: 82.0, h: 30.0, action: ExplorerAction::CancelModal });
                    c.fill_rrect(mx + mw - 116.0, my + 98.0, 96.0, 30.0, 7.0, pal.danger);
                    c.draw_text_centered(&mut self.fonts, "Hapus", mx + mw - 68.0, my + 117.0, FontFace::InterSemi, 11.0, Rgba::hex(0xFFFFFF, 255));
                    hits.push(ExplorerHit { x: mx + mw - 116.0, y: my + 98.0, w: 96.0, h: 30.0, action: ExplorerAction::ConfirmDeletePermanent });
                }
                ExplorerModal::ConfirmEmptyTrash(count) => {
                    let mw = 400.0;
                    let mh = 148.0;
                    let mx = (logical_w - mw) * 0.5;
                    let my = (logical_h - mh) * 0.5;
                    c.fill_rrect(mx, my, mw, mh, 12.0, pal.surface);
                    c.stroke_rrect(mx, my, mw, mh, 12.0, 1.3, pal.danger);
                    c.draw_text(&mut self.fonts, "Kosongkan Tempat Sampah?", mx + 20.0, my + 30.0, FontFace::InterBold, 14.0, pal.text_primary);
                    let msg = format!("{count} item di Trash akan dihapus permanen.");
                    c.draw_text_ellipsized(&mut self.fonts, &msg, mx + 20.0, my + 60.0, FontFace::InterReg, 11.2, mw - 40.0, pal.text_secondary);
                    c.fill_rrect(mx + mw - 208.0, my + 98.0, 82.0, 30.0, 7.0, pal.surface_elevated);
                    c.draw_text_centered(&mut self.fonts, "Batal", mx + mw - 167.0, my + 117.0, FontFace::InterMed, 11.0, pal.text_secondary);
                    hits.push(ExplorerHit { x: mx + mw - 208.0, y: my + 98.0, w: 82.0, h: 30.0, action: ExplorerAction::CancelModal });
                    c.fill_rrect(mx + mw - 116.0, my + 98.0, 96.0, 30.0, 7.0, pal.danger);
                    c.draw_text_centered(&mut self.fonts, "Kosongkan", mx + mw - 68.0, my + 117.0, FontFace::InterSemi, 11.0, Rgba::hex(0xFFFFFF, 255));
                    hits.push(ExplorerHit { x: mx + mw - 116.0, y: my + 98.0, w: 96.0, h: 30.0, action: ExplorerAction::ConfirmEmptyTrash });
                }
                ExplorerModal::ConflictPrompt { conflict_name, .. } => {
                    let mw = 460.0;
                    let mh = 160.0;
                    let mx = (logical_w - mw) * 0.5;
                    let my = (logical_h - mh) * 0.5;
                    c.fill_rrect(mx, my, mw, mh, 12.0, pal.surface);
                    c.stroke_rrect(mx, my, mw, mh, 12.0, 1.3, pal.border_strong);
                    c.draw_text(&mut self.fonts, "Berkas Sudah Ada", mx + 20.0, my + 30.0, FontFace::InterBold, 14.0, pal.text_primary);
                    let msg = format!("'{conflict_name}' sudah ada di folder tujuan.");
                    c.draw_text_ellipsized(&mut self.fonts, &msg, mx + 20.0, my + 60.0, FontFace::InterReg, 11.2, mw - 40.0, pal.text_secondary);
                    let mut bx = mx + 20.0;
                    for (lbl, w, act, pri) in [
                        ("Timpa", 86.0, ExplorerAction::ResolveConflict(ConflictPolicy::Overwrite), false),
                        ("Simpan Keduanya", 132.0, ExplorerAction::ResolveConflict(ConflictPolicy::AutoRename), true),
                        ("Lewati", 82.0, ExplorerAction::ResolveConflict(ConflictPolicy::Skip), false),
                        ("Batal", 76.0, ExplorerAction::CancelModal, false),
                    ] {
                        c.fill_rrect(bx, my + 106.0, w, 32.0, 7.0, if pri { pal.primary } else { pal.surface_elevated });
                        let fg = if pri {
                            if vm.is_dark { Rgba::hex(0x09090B, 255) } else { Rgba::hex(0xFFFFFF, 255) }
                        } else {
                            pal.text_primary
                        };
                        c.draw_text_centered(&mut self.fonts, lbl, bx + w * 0.5, my + 126.0, FontFace::InterMed, 10.6, fg);
                        hits.push(ExplorerHit { x: bx, y: my + 106.0, w, h: 32.0, action: act });
                        bx += w + 10.0;
                    }
                }
                ExplorerModal::Properties(props) => {
                    let mw = 460.0;
                    let mh = 340.0;
                    let mx = (logical_w - mw) * 0.5;
                    let my = (logical_h - mh) * 0.5;
                    c.fill_rrect(mx, my, mw, mh, 12.0, pal.surface);
                    c.stroke_rrect(mx, my, mw, mh, 12.0, 1.3, pal.border_strong);
                    c.draw_text_ellipsized(&mut self.fonts, &props.name, mx + 20.0, my + 30.0, FontFace::InterBold, 14.5, mw - 60.0, pal.text_primary);
                    c.draw_icon(IconKind::Close, mx + mw - 24.0, my + 24.0, 12.0, pal.text_secondary);
                    hits.push(ExplorerHit { x: mx + mw - 38.0, y: my + 10.0, w: 28.0, h: 28.0, action: ExplorerAction::CancelModal });

                    let size_txt = if props.calculating_size {
                        "Menghitung...".to_string()
                    } else if let Some((f, d)) = props.dir_items {
                        format!("{} ({f} berkas, {d} folder)", format_bytes(props.size_bytes))
                    } else {
                        format_bytes(props.size_bytes)
                    };
                    let mut py = my + 58.0;
                    for (k, v) in [
                        ("Lokasi", props.path.to_string_lossy().as_ref()),
                        ("MIME", props.mime_type.as_str()),
                        ("Ukuran", size_txt.as_str()),
                        ("Pemilik", props.owner.as_str()),
                        ("Diubah", props.modified_label.as_str()),
                    ] {
                        c.draw_text(&mut self.fonts, k, mx + 20.0, py, FontFace::InterSemi, 10.2, pal.text_muted);
                        c.draw_text_ellipsized(&mut self.fonts, v, mx + 86.0, py, FontFace::InterReg, 10.5, mw - 106.0, pal.text_secondary);
                        py += 22.0;
                    }
                    if let Some(ref sym) = props.symlink_target {
                        c.draw_text(&mut self.fonts, "Symlink", mx + 20.0, py, FontFace::InterSemi, 10.2, pal.text_muted);
                        c.draw_text_ellipsized(&mut self.fonts, sym, mx + 86.0, py, FontFace::InterReg, 10.5, mw - 106.0, pal.accent);
                        py += 22.0;
                    }

                    if let Some(mode) = props.unix_mode {
                        py += 6.0;
                        c.draw_line(mx + 20.0, py, mx + mw - 20.0, py, 1.0, pal.border);
                        py += 18.0;
                        c.draw_text(&mut self.fonts, &format!("Izin Unix (chmod): {}", format_unix_mode(mode)), mx + 20.0, py, FontFace::InterSemi, 10.8, pal.text_primary);
                        py += 14.0;
                        for (row_i, (rname, shift)) in [("Owner", 6u32), ("Group", 3u32), ("Other", 0u32)].into_iter().enumerate() {
                            let ry = py + row_i as f32 * 28.0;
                            c.draw_text(&mut self.fonts, rname, mx + 20.0, ry + 16.0, FontFace::InterMed, 10.2, pal.text_secondary);
                            for (bit_i, (blbl, bit)) in [("R", 4u32), ("W", 2u32), ("X", 1u32)].into_iter().enumerate() {
                                let mask = bit << shift;
                                let on = (mode & mask) != 0;
                                let bx = mx + 92.0 + bit_i as f32 * 64.0;
                                c.fill_rrect(bx, ry + 2.0, 52.0, 22.0, 6.0, if on { pal.primary } else { pal.surface_elevated });
                                let fg = if on {
                                    if vm.is_dark { Rgba::hex(0x09090B, 255) } else { Rgba::hex(0xFFFFFF, 255) }
                                } else {
                                    pal.text_muted
                                };
                                c.draw_text_centered(&mut self.fonts, blbl, bx + 26.0, ry + 16.0, FontFace::GeistSemi, 10.0, fg);
                                hits.push(ExplorerHit { x: bx, y: ry + 2.0, w: 52.0, h: 22.0, action: ExplorerAction::ToggleChmodBit(mask) });
                            }
                        }
                    }

                    c.fill_rrect(mx + mw - 104.0, my + mh - 42.0, 84.0, 28.0, 7.0, pal.surface_elevated);
                    c.draw_text_centered(&mut self.fonts, "Tutup", mx + mw - 62.0, my + mh - 24.0, FontFace::InterMed, 11.0, pal.text_primary);
                    hits.push(ExplorerHit { x: mx + mw - 104.0, y: my + mh - 42.0, w: 84.0, h: 28.0, action: ExplorerAction::CancelModal });
                }
                ExplorerModal::None => {}
            }
        }

        copy_premul_rgba_to_bgra(pm.data(), dst_bgra);
        self.pixmap = Some(pm);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_pane(
        &mut self,
        c: &mut Canvas<'_>,
        pal: &ThemePalette,
        vm: &ExplorerViewModel,
        pane: &ExplorerTab,
        is_right: bool,
        is_active_pane: bool,
        list_x: f32,
        body_y: f32,
        list_w: f32,
        body_h: f32,
        hits: &mut Vec<ExplorerHit>,
    ) {
        let is_split = vm.current().split_pane.is_some();
        if is_split {
            hits.push(ExplorerHit {
                x: list_x,
                y: body_y,
                w: list_w,
                h: body_h,
                action: ExplorerAction::SelectPane(is_right),
            });
            if is_active_pane {
                c.fill_rrect(list_x, body_y, list_w, 2.5, 0.0, pal.accent);
            }
        }

        let in_trash = is_trash_path(&pane.path);
        let rows_y = body_y + if vm.view_mode == ExplorerViewMode::Details { HEADER_H } else { 8.0 };
        let rows_h = (body_h - (rows_y - body_y)).max(1.0);
        let cut_set: Option<&HashSet<PathBuf>> = None;
        let _ = cut_set;
        let is_cut = |p: &Path| {
            vm.clipboard
                .as_ref()
                .is_some_and(|cb| cb.mode == ClipboardMode::Cut && cb.paths.contains(&p.to_path_buf()))
        };

        if let Some(ref err) = pane.error_msg {
            c.draw_text_centered(&mut self.fonts, err, list_x + list_w * 0.5, rows_y + 60.0, FontFace::InterMed, 12.0, pal.danger);
        } else if pane.visible_entries.is_empty() {
            let msg = if pane.searching_async {
                "Mencari secara rekursif..."
            } else if !pane.search_query.is_empty() {
                "Tidak ada berkas yang cocok."
            } else if in_trash {
                "Tempat Sampah kosong."
            } else {
                "Folder kosong."
            };
            c.draw_text_centered(&mut self.fonts, msg, list_x + list_w * 0.5, rows_y + 60.0, FontFace::InterMed, 12.0, pal.text_muted);
        } else if vm.view_mode == ExplorerViewMode::Grid {
            let cols = (((list_w - 20.0 + GRID_GAP) / (GRID_TILE_W + GRID_GAP)).floor() as usize).max(1);
            let total_rows = (pane.visible_entries.len() + cols - 1) / cols;
            let row_stride = GRID_TILE_H + GRID_GAP;
            let start_row = (pane.scroll_y / row_stride).floor().max(0.0) as usize;
            let vis_rows = ((rows_h / row_stride).ceil() as usize) + 1;
            let end_row = (start_row + vis_rows).min(total_rows);
            for r in start_row..end_row {
                for col in 0..cols {
                    let idx = r * cols + col;
                    if idx >= pane.visible_entries.len() {
                        break;
                    }
                    let entry = &pane.visible_entries[idx];
                    let tx = list_x + 12.0 + col as f32 * (GRID_TILE_W + GRID_GAP);
                    let ty = rows_y + r as f32 * row_stride - pane.scroll_y;
                    if ty + GRID_TILE_H < rows_y || ty > rows_y + rows_h {
                        continue;
                    }
                    let selected = pane.selected.contains(&entry.path);
                    let hov = point_in(vm.hover_pos, tx, ty.max(rows_y), GRID_TILE_W, GRID_TILE_H.min(rows_y + rows_h - ty));
                    if selected {
                        c.fill_rrect(tx, ty, GRID_TILE_W, GRID_TILE_H, 10.0, pal.surface_elevated);
                        c.stroke_rrect(tx, ty, GRID_TILE_W, GRID_TILE_H, 10.0, 1.0, pal.border_strong);
                    } else if hov {
                        c.fill_rrect(tx, ty, GRID_TILE_W, GRID_TILE_H, 10.0, pal.surface_subtle);
                    }
                    let alpha_f = if is_cut(&entry.path) { 0.45 } else { 1.0 };
                    if let Some(thumb) = self.thumbnails.get(&entry.path) {
                        let tw = thumb.width() as f32;
                        let th = thumb.height() as f32;
                        let s = (76.0 / tw.max(1.0)).min(66.0 / th.max(1.0)).min(1.0);
                        c.draw_pixmap_scaled(thumb, tx + (GRID_TILE_W - tw * s) * 0.5, ty + 10.0 + (66.0 - th * s) * 0.5, tw * s, th * s);
                    } else {
                        let (ik, ic) = kind_icon(entry.kind, pal);
                        c.draw_icon(ik, tx + GRID_TILE_W * 0.5, ty + 44.0, 34.0, ic.mul_alpha(alpha_f));
                    }
                    c.draw_text_ellipsized(
                        &mut self.fonts,
                        &entry.name,
                        tx + 8.0,
                        ty + GRID_TILE_H - 18.0,
                        if entry.is_dir { FontFace::InterMed } else { FontFace::InterReg },
                        10.2,
                        GRID_TILE_W - 16.0,
                        if entry.is_hidden { pal.text_muted } else { pal.text_primary.mul_alpha(alpha_f) },
                    );
                    hits.push(ExplorerHit {
                        x: tx,
                        y: ty.max(rows_y),
                        w: GRID_TILE_W,
                        h: (ty + GRID_TILE_H).min(rows_y + rows_h) - ty.max(rows_y),
                        action: ExplorerAction::SelectRow(idx),
                    });
                }
            }
        } else {
            let show_extra = list_w >= 540.0;
            let col_date_w = if show_extra { 132.0 } else { 0.0 };
            let col_kind_w = if show_extra { 84.0 } else { 0.0 };
            let col_size_w = if list_w >= 380.0 { 88.0 } else { 0.0 };
            let col_name_w = (list_w - col_date_w - col_kind_w - col_size_w - 28.0).max(120.0);

            let start_idx = (pane.scroll_y / ROW_H).floor().max(0.0) as usize;
            let visible_count = ((rows_h / ROW_H).ceil() as usize) + 1;
            let end_idx = (start_idx + visible_count).min(pane.visible_entries.len());
            for idx in start_idx..end_idx {
                let entry = &pane.visible_entries[idx];
                let ry = rows_y + idx as f32 * ROW_H - pane.scroll_y;
                if ry + ROW_H < rows_y || ry > rows_y + rows_h {
                    continue;
                }
                let hy0 = ry.max(rows_y);
                let hy1 = (ry + ROW_H).min(rows_y + rows_h);
                let clamped_h = hy1 - hy0;
                let selected = pane.selected.contains(&entry.path);
                let hov = clamped_h > 0.0 && point_in(vm.hover_pos, list_x, hy0, list_w, clamped_h);
                if selected {
                    c.fill_rrect(list_x + 6.0, ry + 1.0, list_w - 12.0, ROW_H - 2.0, 6.0, pal.surface_elevated);
                    c.stroke_rrect(list_x + 6.0, ry + 1.0, list_w - 12.0, ROW_H - 2.0, 6.0, 0.7, pal.border_strong);
                } else if hov {
                    c.fill_rrect(list_x + 6.0, ry + 1.0, list_w - 12.0, ROW_H - 2.0, 6.0, pal.surface_subtle);
                }
                let af = if is_cut(&entry.path) { 0.45 } else { 1.0 };
                let (ik, ic) = kind_icon(entry.kind, pal);
                c.draw_icon(ik, list_x + 26.0, ry + ROW_H * 0.5, 13.5, ic.mul_alpha(af));
                let name_col = if entry.is_hidden { pal.text_muted } else { pal.text_primary.mul_alpha(af) };
                c.draw_text_ellipsized(&mut self.fonts, &entry.name, list_x + 42.0, ry + 20.0, if entry.is_dir { FontFace::InterMed } else { FontFace::InterReg }, 11.4, col_name_w - 32.0, name_col);
                if show_extra {
                    c.draw_text(&mut self.fonts, &entry.modified_label, list_x + 18.0 + col_name_w, ry + 20.0, FontFace::GeistReg, 10.0, pal.text_muted);
                    let kind_txt = if in_trash {
                        pane.trash_info
                            .get(&entry.path)
                            .and_then(|(_, _, orig)| orig.parent())
                            .map(|p| p.file_name().and_then(|s| s.to_str()).unwrap_or("Trash"))
                            .unwrap_or("Trash")
                    } else {
                        entry.kind.label()
                    };
                    c.draw_text_ellipsized(&mut self.fonts, kind_txt, list_x + 18.0 + col_name_w + col_date_w, ry + 20.0, FontFace::InterReg, 10.2, col_kind_w - 6.0, pal.text_secondary);
                }
                if col_size_w > 0.0 {
                    let size_txt = if entry.is_dir { "—".to_string() } else { format_bytes(entry.size) };
                    c.draw_text(&mut self.fonts, &size_txt, list_x + 18.0 + col_name_w + col_date_w + col_kind_w, ry + 20.0, FontFace::GeistReg, 10.0, pal.text_muted);
                }
                if clamped_h > 0.0 {
                    hits.push(ExplorerHit { x: list_x, y: hy0, w: list_w, h: clamped_h, action: ExplorerAction::SelectRow(idx) });
                }
            }

            let total_rows_h = pane.visible_entries.len() as f32 * ROW_H;
            if total_rows_h > rows_h {
                let track_x = list_x + list_w - 5.0;
                let track_y = rows_y + 4.0;
                let track_h = (rows_h - 8.0).max(16.0);
                let thumb_h = (track_h * (rows_h / total_rows_h)).clamp(24.0, track_h);
                let max_s = (total_rows_h - rows_h).max(1.0);
                let thumb_y = track_y + (track_h - thumb_h) * (pane.scroll_y / max_s).clamp(0.0, 1.0);
                c.fill_rrect(track_x, thumb_y, 3.0, thumb_h, 1.5, pal.border_strong.with_alpha(200));
            }

            // Opaque column header
            c.fill_rrect(list_x, body_y, list_w, HEADER_H, 0.0, pal.surface);
            c.draw_line(list_x, body_y + HEADER_H - 0.5, list_x + list_w, body_y + HEADER_H - 0.5, 1.0, pal.border);
            let headers = [
                ("Nama", SortColumn::Name, list_x + 14.0, col_name_w),
                ("Diubah", SortColumn::Modified, list_x + 14.0 + col_name_w, col_date_w),
                (if in_trash { "Asal" } else { "Tipe" }, SortColumn::Kind, list_x + 14.0 + col_name_w + col_date_w, col_kind_w),
                ("Ukuran", SortColumn::Size, list_x + 14.0 + col_name_w + col_date_w + col_kind_w, col_size_w),
            ];
            for (lbl, col, hx, hw) in headers {
                if hw <= 0.0 {
                    continue;
                }
                let arrow = if pane.sort_col == col {
                    if pane.sort_order == SortOrder::Asc { " ↑" } else { " ↓" }
                } else {
                    ""
                };
                c.draw_text(&mut self.fonts, &format!("{lbl}{arrow}"), hx + 4.0, body_y + 19.0, FontFace::InterSemi, 10.2, if pane.sort_col == col { pal.text_primary } else { pal.text_muted });
                hits.push(ExplorerHit { x: hx, y: body_y, w: hw, h: HEADER_H, action: ExplorerAction::SortBy(col) });
            }
        }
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
        FsEntry { name: "desktop-rust".into(), path: PathBuf::from("/home/user/AWAKEN/desktop-rust"), is_dir: true, is_hidden: false, size: 0, modified_epoch: 1767000000, modified_label: "29/12/2026 22:15".into(), kind: FileKind::Folder },
        FsEntry { name: "docs".into(), path: PathBuf::from("/home/user/AWAKEN/docs"), is_dir: true, is_hidden: false, size: 0, modified_epoch: 1766990000, modified_label: "29/12/2026 20:40".into(), kind: FileKind::Folder },
        FsEntry { name: "Cargo.toml".into(), path: PathBuf::from("/home/user/AWAKEN/Cargo.toml"), is_dir: false, is_hidden: false, size: 2340, modified_epoch: 1766970000, modified_label: "29/12/2026 18:11".into(), kind: FileKind::Code },
        FsEntry { name: "awaken-icon.png".into(), path: PathBuf::from("/home/user/AWAKEN/awaken-icon.png"), is_dir: false, is_hidden: false, size: 184_320, modified_epoch: 1766960000, modified_label: "28/12/2026 14:22".into(), kind: FileKind::Image },
        FsEntry { name: "backup.zip".into(), path: PathBuf::from("/home/user/AWAKEN/backup.zip"), is_dir: false, is_hidden: false, size: 42_000_000, modified_epoch: 1766940000, modified_label: "29/12/2026 12:08".into(), kind: FileKind::Archive },
        FsEntry { name: "CHANGELOG.md".into(), path: PathBuf::from("/home/user/AWAKEN/CHANGELOG.md"), is_dir: false, is_hidden: false, size: 14_820, modified_epoch: 1766930000, modified_label: "29/12/2026 12:05".into(), kind: FileKind::Document },
    ];

    for (is_dark, fname) in [(true, "explorer_dark.png"), (false, "explorer_light.png")] {
        let mut vm = ExplorerViewModel::new(PathBuf::from("/home/user/AWAKEN"), is_dark);
        vm.quick_access = vec![
            QuickAccessItem { label: "Desktop".into(), path: PathBuf::from("/home/user/Desktop") },
            QuickAccessItem { label: "Unduhan".into(), path: PathBuf::from("/home/user/Downloads") },
            QuickAccessItem { label: "Dokumen".into(), path: PathBuf::from("/home/user/Documents") },
        ];
        vm.trash_count = 3;
        vm.show_preview_panel = true;
        vm.current_mut().all_entries = entries.clone();
        vm.current_mut().visible_entries = entries.clone();
        vm.current_mut().selected.insert(PathBuf::from("/home/user/AWAKEN/Cargo.toml"));
        renderer.render_to_bgra(&vm, lw, lh, 1.0, &mut bgra, fb_w, fb_h, &mut hits);
        crate::gfx::copy_premul_bgra_to_straight_rgba(&bgra, &mut rgba);
        image::save_buffer(out_dir.join(fname), &rgba, fb_w, fb_h, image::ColorType::Rgba8)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
