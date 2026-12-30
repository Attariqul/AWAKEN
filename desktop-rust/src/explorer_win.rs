use crate::app_core::AppCore;
use std::path::PathBuf;
use std::sync::Arc;

#[cfg(windows)]
mod host {
    use super::*;
    use crate::events::{AppEvent, WM_APP_EVENT};
    use crate::explorer_fs::{self, FsEntry};
    use crate::explorer_ui::{
        hit_test, ExplorerAction, ExplorerHit, ExplorerModal, ExplorerRenderer, ExplorerTab,
        ExplorerViewModel, FocusTarget, DEFAULT_EXPLORER_H, DEFAULT_EXPLORER_W, HEADER_H, ROW_H,
        STATUS_H, TAB_BAR_H, TOOLBAR_H,
    };
    use crate::win32_notch;
    use crate::win_sys;
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, EndPaint, GetDC, PAINTSTRUCT, ReleaseDC, SRCCOPY, ValidateRect,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        DispatchMessageW, GWLP_USERDATA, GetClientRect, GetCursorPos, GetMessageW,
        GetWindowLongPtrW, IDC_ARROW, IsIconic, LoadCursorW, LoadIconW, MF_SEPARATOR, MF_STRING,
        MSG, PostMessageW, PostQuitMessage, RegisterClassExW, SW_RESTORE, SW_SHOW,
        SetForegroundWindow, SetWindowLongPtrW, ShowWindow, TPM_LEFTALIGN, TPM_RETURNCMD,
        TPM_RIGHTBUTTON, TPM_TOPALIGN, TrackPopupMenu, TranslateMessage, WM_CHAR, WM_CLOSE,
        WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
        WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONUP, WM_SIZE, WNDCLASSEXW,
        WS_OVERLAPPEDWINDOW,
    };

    const WM_APP_SEARCH_DONE: u32 = 0x8000 + 70;
    const WM_APP_OPEN_PATH: u32 = 0x8000 + 71;

    const MENU_OPEN: usize = 1;
    const MENU_OPEN_TAB: usize = 2;
    const MENU_TERMINAL: usize = 3;
    const MENU_COPY_PATH: usize = 4;
    const MENU_FAV_TOGGLE: usize = 5;
    const MENU_RENAME: usize = 6;
    const MENU_DELETE: usize = 7;
    const MENU_NEW_FOLDER: usize = 8;

    static EXPLORER_HWND: AtomicIsize = AtomicIsize::new(0);
    static PENDING_OPEN_PATH: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

    struct SearchResultMsg {
        gen: u64,
        tab_idx: usize,
        entries: Vec<FsEntry>,
    }

    enum DeferredOp {
        None,
        DestroyWindow,
        ContextMenu { target: Option<PathBuf> },
    }

    struct ExplorerState {
        core: Option<Arc<AppCore>>,
        rx: Option<Receiver<AppEvent>>,
        search_tx: Sender<SearchResultMsg>,
        search_rx: Receiver<SearchResultMsg>,
        search_gen: Arc<AtomicU64>,
        hwnd: HWND,
        vm: ExplorerViewModel,
        renderer: ExplorerRenderer,
        dib: Option<win_sys::DibSurface>,
        hits: Vec<ExplorerHit>,
        dpi: f32,
        logical_w: f32,
        logical_h: f32,
        needs_redraw: bool,
    }

    impl ExplorerState {
        fn refresh_sidebar(&mut self) {
            self.vm.quick_access = explorer_fs::list_quick_access();
            self.vm.drives = explorer_fs::list_drives();
            if let Some(ref core) = self.core {
                let s = core.settings();
                self.vm.favorites = s
                    .explorer_favorites
                    .iter()
                    .map(PathBuf::from)
                    .filter(|p| p.is_dir())
                    .collect();
                self.vm.show_hidden = s.explorer_show_hidden;
                self.vm.is_dark = s.theme_mode != "light";
            }
        }

        fn reload_current_tab(&mut self) {
            let show_hidden = self.vm.show_hidden;
            let tab = self.vm.current_mut();
            let path = tab.path.clone();
            let res = if let Some(vz) = explorer_fs::parse_virtual_zip_path(&path) {
                explorer_fs::read_zip_directory(&vz.archive, &vz.inner_dir)
            } else {
                explorer_fs::read_directory(&path, show_hidden)
            };
            match res {
                Ok(entries) => {
                    tab.error_msg = None;
                    tab.all_entries = entries;
                    tab.is_recursive_results = false;
                    tab.searching_async = false;
                    tab.apply_filter_and_sort();
                }
                Err(e) => {
                    tab.error_msg = Some(e);
                    tab.all_entries.clear();
                    tab.visible_entries.clear();
                }
            }
            self.vm.address_input = path.to_string_lossy().to_string();
            self.needs_redraw = true;
        }

        fn navigate_to(&mut self, path: PathBuf, push_history: bool) {
            let valid_target = explorer_fs::parse_virtual_zip_path(&path).is_some() || path.is_dir();
            if !valid_target {
                self.vm.toast = Some("Folder tidak ditemukan".into());
                self.needs_redraw = true;
                return;
            }
            self.search_gen.fetch_add(1, Ordering::Relaxed);
            {
                let tab = self.vm.current_mut();
                tab.path = path.clone();
                tab.search_query.clear();
                tab.is_recursive_results = false;
                tab.searching_async = false;
                tab.selected.clear();
                tab.primary_idx = None;
                tab.scroll_y = 0.0;
                if push_history {
                    tab.history.truncate(tab.hist_idx + 1);
                    if tab.history.last() != Some(&path) {
                        tab.history.push(path);
                        tab.hist_idx = tab.history.len() - 1;
                    }
                }
            }
            self.vm.focus = FocusTarget::List;
            self.reload_current_tab();
        }

        fn spawn_recursive_search(&mut self) {
            let query = self.vm.current().search_query.trim().to_string();
            if query.len() < 2 {
                return;
            }
            let root = self.vm.current().path.clone();
            if let Some(ref core) = self.core {
                if core.file_index.covers_path(&root) {
                    let hits = core.file_index.search_files(&query, Some(&root), 250);
                    let entries: Vec<FsEntry> = hits
                        .into_iter()
                        .map(|h| FsEntry {
                            name: h.name,
                            kind: explorer_fs::classify_file_kind(&h.path, h.is_dir),
                            path: h.path,
                            is_dir: h.is_dir,
                            is_hidden: false,
                            size: h.size,
                            modified_epoch: 0,
                            modified_label: "Indeks".into(),
                        })
                        .collect();
                    let tab = self.vm.current_mut();
                    tab.searching_async = false;
                    tab.is_recursive_results = true;
                    tab.visible_entries = entries;
                    tab.apply_filter_and_sort();
                    self.needs_redraw = true;
                    return;
                }
            }
            let show_hidden = self.vm.show_hidden;
            let tab_idx = self.vm.active_tab;
            let gen = self.search_gen.fetch_add(1, Ordering::Relaxed) + 1;
            let gen_arc = self.search_gen.clone();
            let tx = self.search_tx.clone();
            let hwnd_raw = self.hwnd as isize;
            self.vm.current_mut().searching_async = true;
            self.needs_redraw = true;

            let _ = std::thread::Builder::new()
                .name("awaken-exp-search".into())
                .spawn(move || {
                    let entries = explorer_fs::search_recursive_cancellable(
                        &root,
                        &query,
                        show_hidden,
                        &gen_arc,
                        gen,
                        6,
                        250,
                    );
                    if gen_arc.load(Ordering::Relaxed) == gen {
                        let _ = tx.send(SearchResultMsg { gen, tab_idx, entries });
                        unsafe {
                            let _ = PostMessageW(
                                hwnd_raw as *mut c_void as HWND,
                                WM_APP_SEARCH_DONE,
                                0,
                                0,
                            );
                        }
                    }
                });
        }

        fn max_scroll(&self) -> f32 {
            let list_h = (self.logical_h - TAB_BAR_H - TOOLBAR_H - HEADER_H - STATUS_H).max(32.0);
            let content_h = self.vm.current().visible_entries.len() as f32 * ROW_H;
            (content_h - list_h).max(0.0)
        }

        fn render_and_present(&mut self) {
            let mut rc: RECT = unsafe { std::mem::zeroed() };
            unsafe {
                GetClientRect(self.hwnd, &mut rc);
            }
            let fb_w = (rc.right - rc.left).max(0) as u32;
            let fb_h = (rc.bottom - rc.top).max(0) as u32;
            if fb_w < 64 || fb_h < 64 {
                return;
            }
            self.logical_w = fb_w as f32 / self.dpi.max(1.0);
            self.logical_h = fb_h as f32 / self.dpi.max(1.0);
            let need_dib = self
                .dib
                .as_ref()
                .map(|d| d.w != fb_w || d.h != fb_h)
                .unwrap_or(true);
            if need_dib {
                self.dib = unsafe { win_sys::DibSurface::new(fb_w, fb_h) };
            }
            let Some(dib) = self.dib.as_mut() else {
                return;
            };
            self.renderer.render_to_bgra(
                &self.vm,
                self.logical_w,
                self.logical_h,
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
            self.needs_redraw = false;
        }

        fn handle_action(&mut self, action: ExplorerAction, ctrl_down: bool, is_dbl: bool) {
            match action {
                ExplorerAction::SelectTab(i) => {
                    if i < self.vm.tabs.len() {
                        self.vm.active_tab = i;
                        self.vm.address_input = self.vm.current().path.to_string_lossy().to_string();
                        self.needs_redraw = true;
                    }
                }
                ExplorerAction::CloseTab(i) => {
                    if self.vm.tabs.len() > 1 && i < self.vm.tabs.len() {
                        self.vm.tabs.remove(i);
                        if self.vm.active_tab >= self.vm.tabs.len() {
                            self.vm.active_tab = self.vm.tabs.len() - 1;
                        }
                        self.vm.address_input = self.vm.current().path.to_string_lossy().to_string();
                        self.needs_redraw = true;
                    }
                }
                ExplorerAction::NewTab => {
                    let p = self.vm.current().path.clone();
                    self.vm.tabs.push(ExplorerTab::new(p));
                    self.vm.active_tab = self.vm.tabs.len() - 1;
                    self.reload_current_tab();
                }
                ExplorerAction::Back => {
                    let prev = {
                        let tab = self.vm.current_mut();
                        if tab.can_back() {
                            tab.hist_idx -= 1;
                            Some(tab.history[tab.hist_idx].clone())
                        } else {
                            None
                        }
                    };
                    if let Some(p) = prev {
                        self.navigate_to(p, false);
                    }
                }
                ExplorerAction::Forward => {
                    let next = {
                        let tab = self.vm.current_mut();
                        if tab.can_forward() {
                            tab.hist_idx += 1;
                            Some(tab.history[tab.hist_idx].clone())
                        } else {
                            None
                        }
                    };
                    if let Some(p) = next {
                        self.navigate_to(p, false);
                    }
                }
                ExplorerAction::Up => {
                    let cur_path = self.vm.current().path.clone();
                    if let Some(vz) = explorer_fs::parse_virtual_zip_path(&cur_path) {
                        if let Some((parent_inner, _)) = vz.inner_dir.rsplit_once('/') {
                            self.navigate_to(explorer_fs::make_virtual_zip_path(&vz.archive, parent_inner), true);
                        } else if !vz.inner_dir.is_empty() {
                            self.navigate_to(explorer_fs::make_virtual_zip_path(&vz.archive, ""), true);
                        } else if let Some(parent) = vz.archive.parent().map(PathBuf::from) {
                            self.navigate_to(parent, true);
                        }
                    } else if let Some(parent) = cur_path.parent().map(PathBuf::from) {
                        self.navigate_to(parent, true);
                    }
                }
                ExplorerAction::Refresh => {
                    self.refresh_sidebar();
                    self.reload_current_tab();
                }
                ExplorerAction::NavigatePath(p) => {
                    self.navigate_to(p, true);
                }
                ExplorerAction::StartEditPath => {
                    self.vm.focus = FocusTarget::AddressBar;
                    self.vm.address_input = self.vm.current().path.to_string_lossy().to_string();
                    self.needs_redraw = true;
                }
                ExplorerAction::FocusSearch => {
                    self.vm.focus = FocusTarget::SearchBar;
                    self.needs_redraw = true;
                }
                ExplorerAction::ToggleHidden => {
                    self.vm.show_hidden = !self.vm.show_hidden;
                    if let Some(ref core) = self.core {
                        let val = self.vm.show_hidden;
                        let _ = core.update_settings(|s| s.explorer_show_hidden = val);
                    }
                    self.reload_current_tab();
                }
                ExplorerAction::SortBy(col) => {
                    let tab = self.vm.current_mut();
                    if tab.sort_col == col {
                        tab.sort_order = tab.sort_order.toggle();
                    } else {
                        tab.sort_col = col;
                        tab.sort_order = explorer_fs::SortOrder::Asc;
                    }
                    tab.apply_filter_and_sort();
                    self.needs_redraw = true;
                }
                ExplorerAction::SelectRow(idx) => {
                    self.vm.focus = FocusTarget::List;
                    let entry_opt = self.vm.current().visible_entries.get(idx).cloned();
                    let Some(entry) = entry_opt else { return; };
                    if is_dbl {
                        if entry.is_dir {
                            self.navigate_to(entry.path, true);
                        } else if explorer_fs::is_zip_file(&entry.path) {
                            self.navigate_to(explorer_fs::make_virtual_zip_path(&entry.path, ""), true);
                        } else if explorer_fs::parse_virtual_zip_path(&entry.path).is_some() {
                            self.vm.toast = Some("Klik 'Ekstrak' untuk membuka isi ZIP".into());
                            self.needs_redraw = true;
                        } else {
                            let _ = explorer_fs::open_with_default_app(&entry.path);
                        }
                    } else {
                        let tab = self.vm.current_mut();
                        if ctrl_down {
                            if !tab.selected.remove(&entry.path) {
                                tab.selected.insert(entry.path);
                            }
                        } else {
                            tab.selected.clear();
                            tab.selected.insert(entry.path);
                        }
                        tab.primary_idx = Some(idx);
                        self.needs_redraw = true;
                    }
                }
                ExplorerAction::OpenRow(idx) => {
                    if let Some(entry) = self.vm.current().visible_entries.get(idx).cloned() {
                        if entry.is_dir {
                            self.navigate_to(entry.path, true);
                        } else if explorer_fs::is_zip_file(&entry.path) {
                            self.navigate_to(explorer_fs::make_virtual_zip_path(&entry.path, ""), true);
                        } else if explorer_fs::parse_virtual_zip_path(&entry.path).is_some() {
                            self.vm.toast = Some("Klik 'Ekstrak' untuk membuka isi ZIP".into());
                            self.needs_redraw = true;
                        } else {
                            let _ = explorer_fs::open_with_default_app(&entry.path);
                        }
                    }
                }
                ExplorerAction::OpenNewFolderModal => {
                    if explorer_fs::parse_virtual_zip_path(&self.vm.current().path).is_some() {
                        self.vm.toast = Some("Arsip ZIP bersifat baca-saja".into());
                        self.needs_redraw = true;
                        return;
                    }
                    self.vm.modal = ExplorerModal::NewFolder;
                    self.vm.modal_input.clear();
                    self.vm.modal_error = None;
                    self.vm.focus = FocusTarget::ModalInput;
                    self.needs_redraw = true;
                }
                ExplorerAction::ExtractZipAll => {
                    let cur_path = self.vm.current().path.clone();
                    if let Some(vz) = explorer_fs::parse_virtual_zip_path(&cur_path) {
                        let stem = vz.archive.file_stem().and_then(|s| s.to_str()).unwrap_or("arsip");
                        let parent = vz.archive.parent().map(PathBuf::from).unwrap_or_else(explorer_fs::default_start_dir);
                        let dest = parent.join(format!("{stem}_extracted"));
                        match explorer_fs::extract_zip_entries(&vz.archive, &dest, 256 * 1024 * 1024) {
                            Ok(n) => {
                                self.vm.toast = Some(format!("{n} berkas diekstrak ke {stem}_extracted"));
                                self.navigate_to(dest, true);
                            }
                            Err(e) => {
                                self.vm.toast = Some(e);
                                self.needs_redraw = true;
                            }
                        }
                    }
                }
                ExplorerAction::CancelModal => {
                    self.vm.modal = ExplorerModal::None;
                    self.vm.modal_error = None;
                    self.vm.focus = FocusTarget::List;
                    self.needs_redraw = true;
                }
                ExplorerAction::FocusModalInput => {
                    self.vm.focus = FocusTarget::ModalInput;
                    self.needs_redraw = true;
                }
                ExplorerAction::SubmitModal => {
                    let res = match self.vm.modal.clone() {
                        ExplorerModal::NewFolder => {
                            let parent = self.vm.current().path.clone();
                            explorer_fs::create_new_folder(&parent, &self.vm.modal_input)
                                .map(|_| "Folder dibuat".to_string())
                        }
                        ExplorerModal::Rename(p) => {
                            explorer_fs::rename_entry(&p, &self.vm.modal_input)
                                .map(|_| "Nama diperbarui".to_string())
                        }
                        ExplorerModal::None => return,
                        _ => return,
                    };
                    match res {
                        Ok(msg) => {
                            self.vm.modal = ExplorerModal::None;
                            self.vm.modal_error = None;
                            self.vm.focus = FocusTarget::List;
                            self.vm.toast = Some(msg);
                            self.reload_current_tab();
                        }
                        Err(e) => {
                            self.vm.modal_error = Some(e);
                            self.needs_redraw = true;
                        }
                    }
                }
                _ => {}
            }
        }

        fn open_rename_selected(&mut self) {
            if explorer_fs::parse_virtual_zip_path(&self.vm.current().path).is_some() {
                self.vm.toast = Some("Arsip ZIP bersifat baca-saja".into());
                self.needs_redraw = true;
                return;
            }
            let target = self
                .vm
                .current()
                .selected
                .iter()
                .next()
                .cloned();
            if let Some(p) = target {
                let name = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string();
                self.vm.modal = ExplorerModal::Rename(p);
                self.vm.modal_input = name;
                self.vm.modal_error = None;
                self.vm.focus = FocusTarget::ModalInput;
                self.needs_redraw = true;
            }
        }

        fn delete_selected(&mut self) {
            if explorer_fs::parse_virtual_zip_path(&self.vm.current().path).is_some() {
                self.vm.toast = Some("Arsip ZIP bersifat baca-saja".into());
                self.needs_redraw = true;
                return;
            }
            let paths: Vec<PathBuf> = self.vm.current().selected.iter().cloned().collect();
            if paths.is_empty() {
                return;
            }
            match explorer_fs::move_to_recycle_bin(&paths) {
                Ok(()) => {
                    self.vm.current_mut().selected.clear();
                    self.vm.toast = Some("Dipindahkan ke Recycle Bin".into());
                    self.reload_current_tab();
                }
                Err(e) => {
                    self.vm.toast = Some(e);
                    self.needs_redraw = true;
                }
            }
        }
    }

    unsafe fn state_cell(hwnd: HWND) -> Option<&'static RefCell<ExplorerState>> {
        let ptr_val = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        if ptr_val == 0 {
            None
        } else {
            Some(&*(ptr_val as *const RefCell<ExplorerState>))
        }
    }

    unsafe fn show_context_menu(hwnd: HWND, cell: &RefCell<ExplorerState>, target: Option<PathBuf>) {
        let (is_fav, is_dir, cur_dir) = {
            let Ok(st) = cell.try_borrow() else { return; };
            let cur = st.vm.current().path.clone();
            let fav = target
                .as_ref()
                .map(|p| st.vm.favorites.contains(p))
                .unwrap_or(false);
            let dir = target.as_ref().map(|p| p.is_dir()).unwrap_or(true);
            (fav, dir, cur)
        };
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let add = |id: usize, text: &str| {
            let w = win_sys::wide(text);
            AppendMenuW(menu, MF_STRING, id, w.as_ptr());
        };
        if target.is_some() {
            add(MENU_OPEN, "Buka");
            if is_dir {
                add(MENU_OPEN_TAB, "Buka di Tab Baru");
                add(MENU_FAV_TOGGLE, if is_fav { "Hapus dari Favorit" } else { "Sematkan ke Favorit" });
            }
            add(MENU_COPY_PATH, "Salin Path");
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
            add(MENU_RENAME, "Ubah Nama (F2)");
            add(MENU_DELETE, "Hapus ke Recycle Bin (Del)");
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        }
        add(MENU_NEW_FOLDER, "Folder Baru (Ctrl+Shift+N)");
        add(MENU_TERMINAL, "Buka di Terminal");

        let mut pt = POINT { x: 0, y: 0 };
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_TOPALIGN | TPM_LEFTALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            ptr::null(),
        ) as usize;
        DestroyMenu(menu);

        let Ok(mut st) = cell.try_borrow_mut() else { return; };
        match cmd {
            MENU_OPEN => {
                if let Some(p) = target {
                    if p.is_dir() {
                        st.navigate_to(p, true);
                    } else {
                        let _ = explorer_fs::open_with_default_app(&p);
                    }
                }
            }
            MENU_OPEN_TAB => {
                if let Some(p) = target.filter(|p| p.is_dir()) {
                    st.vm.tabs.push(ExplorerTab::new(p));
                    st.vm.active_tab = st.vm.tabs.len() - 1;
                    st.reload_current_tab();
                }
            }
            MENU_TERMINAL => {
                let d = target
                    .filter(|p| p.is_dir())
                    .unwrap_or(cur_dir);
                explorer_fs::open_in_terminal(&d);
            }
            MENU_COPY_PATH => {
                let p = target.unwrap_or(cur_dir);
                if win_sys::clipboard_set_text(&p.to_string_lossy()) {
                    st.vm.toast = Some("Path disalin".into());
                    st.needs_redraw = true;
                }
            }
            MENU_FAV_TOGGLE => {
                if let Some(p) = target.filter(|p| p.is_dir()) {
                    if is_fav {
                        st.vm.favorites.retain(|f| f != &p);
                    } else {
                        st.vm.favorites.push(p);
                    }
                    if let Some(ref core) = st.core {
                        let favs: Vec<String> = st
                            .vm
                            .favorites
                            .iter()
                            .map(|f| f.to_string_lossy().to_string())
                            .collect();
                        let _ = core.update_settings(|s| s.explorer_favorites = favs);
                    }
                    st.needs_redraw = true;
                }
            }
            MENU_RENAME => st.open_rename_selected(),
            MENU_DELETE => st.delete_selected(),
            MENU_NEW_FOLDER => st.handle_action(ExplorerAction::OpenNewFolderModal, false, false),
            _ => {}
        }
        st.render_and_present();
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let Some(cell) = state_cell(hwnd) else {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        };
        let mut deferred = DeferredOp::None;
        let ret = match msg {
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let hdc = BeginPaint(hwnd, &mut ps);
                if let Ok(mut st) = cell.try_borrow_mut() {
                    if st.dib.is_none() || st.needs_redraw {
                        st.render_and_present();
                    } else if let Some(ref dib) = st.dib {
                        BitBlt(hdc, 0, 0, dib.w as i32, dib.h as i32, dib.hdc, 0, 0, SRCCOPY);
                    }
                }
                EndPaint(hwnd, &mut ps);
                0
            }
            WM_SIZE => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    st.render_and_present();
                }
                0
            }
            WM_DPICHANGED => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    let dpi = GetDpiForWindow(hwnd);
                    if dpi > 0 {
                        st.dpi = dpi as f32 / 96.0;
                    }
                    st.render_and_present();
                }
                0
            }
            WM_APP_EVENT => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    let mut should_close = false;
                    let mut theme_changed = false;
                    if let Some(ref rx) = st.rx {
                        while let Ok(ev) = rx.try_recv() {
                            match ev {
                                AppEvent::RequestExit => {
                                    should_close = true;
                                    break;
                                }
                                AppEvent::SettingsChanged => {
                                    theme_changed = true;
                                }
                                _ => {}
                            }
                        }
                    }
                    if should_close {
                        deferred = DeferredOp::DestroyWindow;
                    } else if theme_changed {
                        if let Some(ref core) = st.core {
                            st.vm.is_dark = core.settings().theme_mode != "light";
                        }
                        st.render_and_present();
                    }
                }
                0
            }
            WM_APP_OPEN_PATH => {
                if let Some(p) = PENDING_OPEN_PATH.lock().ok().and_then(|mut g| g.take()) {
                    if let Ok(mut st) = cell.try_borrow_mut() {
                        st.vm.tabs.push(ExplorerTab::new(p));
                        st.vm.active_tab = st.vm.tabs.len() - 1;
                        st.reload_current_tab();
                        st.render_and_present();
                    }
                }
                0
            }
            WM_APP_SEARCH_DONE => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    let cur_gen = st.search_gen.load(Ordering::Relaxed);
                    while let Ok(m) = st.search_rx.try_recv() {
                        if m.gen == cur_gen && m.tab_idx < st.vm.tabs.len() {
                            let tab = &mut st.vm.tabs[m.tab_idx];
                            tab.searching_async = false;
                            tab.is_recursive_results = true;
                            tab.visible_entries = m.entries;
                            tab.apply_filter_and_sort();
                            st.render_and_present();
                        }
                    }
                }
                0
            }
            WM_MOUSEMOVE => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    let lx = (lparam & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    st.vm.hover_pos = Some((lx, ly));
                    st.render_and_present();
                }
                0
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    let lx = (lparam & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    let ctrl = (GetKeyState(0x11) as u16 & 0x8000) != 0;
                    let is_dbl = msg == WM_LBUTTONDBLCLK;
                    if let Some(act) = hit_test(&st.hits, lx, ly) {
                        st.handle_action(act, ctrl, is_dbl);
                    } else if st.vm.modal == ExplorerModal::None {
                        st.vm.focus = FocusTarget::List;
                    }
                    st.render_and_present();
                }
                0
            }
            WM_RBUTTONUP => {
                let target = {
                    let Ok(mut st) = cell.try_borrow_mut() else { return 0; };
                    let lx = (lparam & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32 / st.dpi.max(1.0);
                    if let Some(ExplorerAction::SelectRow(idx)) = hit_test(&st.hits, lx, ly) {
                        if let Some(e) = st.vm.current().visible_entries.get(idx).cloned() {
                            if !st.vm.current().selected.contains(&e.path) {
                                st.vm.current_mut().selected.clear();
                                st.vm.current_mut().selected.insert(e.path.clone());
                                st.vm.current_mut().primary_idx = Some(idx);
                            }
                            Some(e.path)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };
                deferred = DeferredOp::ContextMenu { target };
                0
            }
            WM_MOUSEWHEEL => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    let delta = ((wparam >> 16) as i16) as f32;
                    let max_s = st.max_scroll();
                    let cur_s = st.vm.current().scroll_y;
                    st.vm.current_mut().scroll_y = (cur_s - delta * 0.65).clamp(0.0, max_s);
                    st.render_and_present();
                }
                0
            }
            WM_KEYDOWN => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    let vk = wparam as u32;
                    let ctrl = (GetKeyState(0x11) as u16 & 0x8000) != 0;
                    let shift = (GetKeyState(0x10) as u16 & 0x8000) != 0;
                    let alt = (GetKeyState(0x12) as u16 & 0x8000) != 0;

                    if st.vm.modal != ExplorerModal::None {
                        if vk == 0x1B {
                            st.handle_action(ExplorerAction::CancelModal, false, false);
                        } else if vk == 0x0D {
                            st.handle_action(ExplorerAction::SubmitModal, false, false);
                        } else if vk == 0x08 {
                            st.vm.modal_input.pop();
                        }
                    } else if ctrl && vk == b'T' as u32 {
                        st.handle_action(ExplorerAction::NewTab, false, false);
                    } else if ctrl && vk == b'W' as u32 {
                        let i = st.vm.active_tab;
                        st.handle_action(ExplorerAction::CloseTab(i), false, false);
                    } else if ctrl && vk == 0x09 {
                        let n = st.vm.tabs.len();
                        let next = (st.vm.active_tab + 1) % n.max(1);
                        st.handle_action(ExplorerAction::SelectTab(next), false, false);
                    } else if (ctrl && vk == b'L' as u32) || (alt && vk == b'D' as u32) {
                        st.handle_action(ExplorerAction::StartEditPath, false, false);
                    } else if ctrl && vk == b'F' as u32 {
                        st.handle_action(ExplorerAction::FocusSearch, false, false);
                    } else if ctrl && shift && vk == b'N' as u32 {
                        st.handle_action(ExplorerAction::OpenNewFolderModal, false, false);
                    } else if ctrl && vk == b'H' as u32 {
                        st.handle_action(ExplorerAction::ToggleHidden, false, false);
                    } else if ctrl && vk == b'C' as u32 && st.vm.focus == FocusTarget::List {
                        if let Some(p) = st.vm.current().selected.iter().next() {
                            if win_sys::clipboard_set_text(&p.to_string_lossy()) {
                                st.vm.toast = Some("Path disalin".into());
                            }
                        }
                    } else if ctrl && vk == b'V' as u32 {
                        if let Some(raw) = win_sys::clipboard_get_text() {
                            let clip: String = raw.chars().take(512).collect();
                            match st.vm.focus {
                                FocusTarget::AddressBar => st.vm.address_input.push_str(clip.trim()),
                                FocusTarget::SearchBar => {
                                    st.vm.current_mut().search_query.push_str(clip.trim());
                                    st.vm.current_mut().apply_filter_and_sort();
                                }
                                FocusTarget::ModalInput => st.vm.modal_input.push_str(clip.trim()),
                                FocusTarget::List => {}
                            }
                        }
                    } else if vk == 0x71 {
                        st.open_rename_selected();
                    } else if vk == 0x74 {
                        st.handle_action(ExplorerAction::Refresh, false, false);
                    } else if vk == 0x2E && st.vm.focus == FocusTarget::List {
                        st.delete_selected();
                    } else if alt && vk == 0x25 {
                        st.handle_action(ExplorerAction::Back, false, false);
                    } else if alt && vk == 0x27 {
                        st.handle_action(ExplorerAction::Forward, false, false);
                    } else if alt && vk == 0x26 {
                        st.handle_action(ExplorerAction::Up, false, false);
                    } else if vk == 0x08 && st.vm.focus == FocusTarget::List {
                        st.handle_action(ExplorerAction::Up, false, false);
                    } else if vk == 0x08 && st.vm.focus == FocusTarget::AddressBar {
                        st.vm.address_input.pop();
                    } else if vk == 0x08 && st.vm.focus == FocusTarget::SearchBar {
                        let tab = st.vm.current_mut();
                        tab.search_query.pop();
                        tab.is_recursive_results = false;
                        tab.apply_filter_and_sort();
                    } else if vk == 0x0D && st.vm.focus == FocusTarget::AddressBar {
                        let target = PathBuf::from(st.vm.address_input.trim());
                        st.navigate_to(target, true);
                    } else if vk == 0x0D && st.vm.focus == FocusTarget::SearchBar {
                        st.spawn_recursive_search();
                    } else if vk == 0x1B {
                        st.vm.focus = FocusTarget::List;
                    } else if vk == 0x26 && st.vm.focus == FocusTarget::List {
                        let len = st.vm.current().visible_entries.len();
                        if len > 0 {
                            let next = st.vm.current().primary_idx.map(|i| i.saturating_sub(1)).unwrap_or(0);
                            if let Some(p) = st.vm.current().visible_entries.get(next).map(|e| e.path.clone()) {
                                let tab = st.vm.current_mut();
                                tab.selected.clear();
                                tab.selected.insert(p);
                                tab.primary_idx = Some(next);
                            }
                        }
                    } else if vk == 0x28 && st.vm.focus == FocusTarget::List {
                        let len = st.vm.current().visible_entries.len();
                        if len > 0 {
                            let next = st.vm.current().primary_idx.map(|i| (i + 1).min(len - 1)).unwrap_or(0);
                            if let Some(p) = st.vm.current().visible_entries.get(next).map(|e| e.path.clone()) {
                                let tab = st.vm.current_mut();
                                tab.selected.clear();
                                tab.selected.insert(p);
                                tab.primary_idx = Some(next);
                            }
                        }
                    } else if vk == 0x0D && st.vm.focus == FocusTarget::List {
                        if let Some(idx) = st.vm.current().primary_idx {
                            st.handle_action(ExplorerAction::OpenRow(idx), false, true);
                        }
                    }
                    st.render_and_present();
                }
                0
            }
            WM_CHAR => {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    if let Some(ch) = char::from_u32(wparam as u32) {
                        if !ch.is_control() {
                            match st.vm.focus {
                                FocusTarget::AddressBar => st.vm.address_input.push(ch),
                                FocusTarget::SearchBar => {
                                    let tab = st.vm.current_mut();
                                    tab.search_query.push(ch);
                                    tab.is_recursive_results = false;
                                    tab.apply_filter_and_sort();
                                }
                                FocusTarget::ModalInput => st.vm.modal_input.push(ch),
                                FocusTarget::List => {}
                            }
                            st.render_and_present();
                        }
                    }
                }
                0
            }
            WM_CLOSE => {
                deferred = DeferredOp::DestroyWindow;
                0
            }
            WM_DESTROY => {
                win32_notch::register_explorer_hwnd(0);
                if let Ok(st) = cell.try_borrow() {
                    if let Some(ref core) = st.core {
                        core.events.unsubscribe_explorer();
                    }
                }
                EXPLORER_HWND.store(0, Ordering::SeqCst);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        };

        match deferred {
            DeferredOp::None => {}
            DeferredOp::DestroyWindow => {
                DestroyWindow(hwnd);
            }
            DeferredOp::ContextMenu { target } => {
                show_context_menu(hwnd, cell, target);
            }
        }
        ret
    }

    pub fn open_or_focus(core: Arc<AppCore>, initial_path: Option<PathBuf>) {
        let existing = EXPLORER_HWND.load(Ordering::SeqCst);
        if existing != 0 {
            let hwnd = existing as *mut c_void as HWND;
            if let Some(p) = initial_path {
                if let Ok(mut g) = PENDING_OPEN_PATH.lock() {
                    *g = Some(p);
                }
                unsafe {
                    let _ = PostMessageW(hwnd, WM_APP_OPEN_PATH, 0, 0);
                }
            }
            unsafe {
                if IsIconic(hwnd) != 0 {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                } else {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                }
                let _ = SetForegroundWindow(hwnd);
            }
            return;
        }
        let _ = std::thread::Builder::new()
            .name("awaken-explorer".into())
            .spawn(move || {
                let _ = run_explorer_loop(Some(core), initial_path);
            });
    }

    pub fn run_standalone(initial_path: Option<PathBuf>) -> Result<(), String> {
        run_explorer_loop(None, initial_path)
    }

    fn run_explorer_loop(core: Option<Arc<AppCore>>, initial_path: Option<PathBuf>) -> Result<(), String> {
        unsafe {
            let hinst = GetModuleHandleW(ptr::null());
            let cls_name = win_sys::wide("AWAKEN_Explorer_Wnd");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: LoadIconW(hinst, 1 as *const u16),
                hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                hbrBackground: ptr::null_mut(),
                lpszMenuName: ptr::null(),
                lpszClassName: cls_name.as_ptr(),
                hIconSm: LoadIconW(hinst, 1 as *const u16),
            };
            RegisterClassExW(&wc);

            let title = win_sys::wide("AWAKEN File Explorer");
            let hwnd = CreateWindowExW(
                0,
                cls_name.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                160,
                90,
                DEFAULT_EXPLORER_W as i32,
                DEFAULT_EXPLORER_H as i32,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null(),
            );
            if hwnd.is_null() {
                return Err("Gagal membuat jendela File Explorer.".into());
            }

            let dpi_val = GetDpiForWindow(hwnd);
            let dpi = if dpi_val > 0 { dpi_val as f32 / 96.0 } else { 1.0 };
            let rx = core.as_ref().map(|c| {
                let r = c.events.subscribe_explorer();
                c.events.set_explorer_hwnd(hwnd as isize);
                r
            });
            let is_dark = core
                .as_ref()
                .map(|c| c.settings().theme_mode != "light")
                .unwrap_or(true);
            win32_notch::register_explorer_hwnd(hwnd as isize);
            EXPLORER_HWND.store(hwnd as isize, Ordering::SeqCst);

            let (search_tx, search_rx) = mpsc::channel();
            let start = initial_path.unwrap_or_else(explorer_fs::default_start_dir);
            let mut st = ExplorerState {
                core,
                rx,
                search_tx,
                search_rx,
                search_gen: Arc::new(AtomicU64::new(0)),
                hwnd,
                vm: ExplorerViewModel::new(start, is_dark),
                renderer: ExplorerRenderer::new(),
                dib: None,
                hits: Vec::with_capacity(64),
                dpi,
                logical_w: DEFAULT_EXPLORER_W,
                logical_h: DEFAULT_EXPLORER_H,
                needs_redraw: true,
            };
            st.refresh_sidebar();
            st.reload_current_tab();
            let raw_cell = Box::into_raw(Box::new(RefCell::new(st)));
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_cell as isize);
            ShowWindow(hwnd, SW_SHOW);
            {
                let mut s = (*raw_cell).borrow_mut();
                s.render_and_present();
            }

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(raw_cell));
            EXPLORER_HWND.store(0, Ordering::SeqCst);
            Ok(())
        }
    }
}

#[cfg(windows)]
pub use host::{open_or_focus, run_standalone};

#[cfg(target_os = "linux")]
pub use crate::linux_wayland::{
    open_explorer as open_or_focus, run_explorer_standalone as run_standalone,
};

#[cfg(not(any(windows, target_os = "linux")))]
pub fn open_or_focus(_core: Arc<AppCore>, _initial_path: Option<PathBuf>) {}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn run_standalone(_initial_path: Option<PathBuf>) -> Result<(), String> {
    Err("File Explorer hanya didukung di Windows dan Linux Wayland.".into())
}
