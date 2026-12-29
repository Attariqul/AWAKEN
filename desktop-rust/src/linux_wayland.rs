//! Pure Rust Wayland Layer-Shell & XDG-Toplevel host (SCTK 0.19) for Fedora KDE Plasma 6.
//!
//! Feeds AWAKEN's existing `tiny-skia` `render_to_bgra` renderers into `SlotPool`
//! `wl_shm::Format::Argb8888` buffers across all 6 surfaces:
//! - Island (`Layer::Top`, `Anchor::TOP`)
//! - Custom Taskbar (`Layer::Bottom`, `Anchor::BOTTOM | LEFT | RIGHT`, exclusive zone)
//! - Quick Launcher (`Layer::Overlay`, `KeyboardInteractivity::Exclusive`)
//! - Start Menu (`Layer::Overlay`, `Anchor::BOTTOM | LEFT`, `KeyboardInteractivity::Exclusive`)
//! - Console (`xdg_toplevel`)
//! - Standalone File Explorer (`xdg_toplevel`)

use crate::app_core::AppCore;
use crate::console_ui::{
    hit_test as console_hit_test, ConsoleAction, ConsoleHit, ConsoleRenderer, ConsoleVm,
    DEFAULT_CONSOLE_H, DEFAULT_CONSOLE_W,
};
use crate::events::ConsoleTab;
use crate::explorer_fs::{default_start_dir, list_drives, list_quick_access, read_directory};
use crate::explorer_ui::{
    hit_test as explorer_hit_test, ExplorerAction, ExplorerHit, ExplorerRenderer, ExplorerTab,
    ExplorerViewModel, DEFAULT_EXPLORER_H, DEFAULT_EXPLORER_W,
};
use crate::file_index::{scan_start_menu_apps, StartAppEntry};
use crate::island_ui::{
    CanvasMode, HitRect, IslandAction, IslandRenderer, IslandTab, IslandViewModel,
};
use crate::launcher::{
    build_results, LauncherAction, LauncherHit, LauncherItem, LauncherRenderer, LAUNCHER_H,
    LAUNCHER_W,
};
use crate::linux_sys;
use crate::start_menu::{
    hit_test as start_hit_test, StartMenuAction, StartMenuHit, StartMenuRenderer, START_H, START_W,
};
use crate::taskbar_sys::{enumerate_taskbar_windows, group_taskbar_items};
use crate::taskbar_ui::{
    hit_test as taskbar_hit_test, TaskbarAction, TaskbarHit, TaskbarRenderer, TaskbarViewModel,
};
use crate::win_sys::{CpuSampler, SystemStats};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_keyboard, delegate_layer, delegate_output, delegate_pointer,
    delegate_registry, delegate_seat, delegate_shm, delegate_xdg_shell, delegate_xdg_window,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers},
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
        Capability, SeatHandler, SeatState,
    },
    shell::{
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
        xdg::{
            window::{Window, WindowConfigure, WindowDecorations, WindowHandler},
            XdgShell,
        },
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use wayland_client::{
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
    Connection, QueueHandle,
};

static CMD_TX: OnceLock<Mutex<Option<Sender<String>>>> = OnceLock::new();

fn set_global_cmd_tx(tx: Sender<String>) {
    let cell = CMD_TX.get_or_init(|| Mutex::new(None));
    if let Ok(mut g) = cell.lock() {
        *g = Some(tx);
    }
}

fn dispatch_local_cmd(cmd: &str) {
    if let Some(cell) = CMD_TX.get() {
        if let Ok(g) = cell.lock() {
            if let Some(tx) = g.as_ref() {
                let _ = tx.send(cmd.to_string());
            }
        }
    }
}

pub fn run_island(core: Arc<AppCore>, open_console_on_start: bool) -> Result<(), String> {
    let (tx, rx) = mpsc::channel::<String>();
    set_global_cmd_tx(tx.clone());
    linux_sys::start_ipc_server(tx);

    let res = run_event_loop(core, rx, open_console_on_start, None);
    crate::taskbar_sys::restore_windows_taskbar_emergency();
    res
}

pub fn start_or_sync_taskbar(_core: Arc<AppCore>) {
    dispatch_local_cmd("sync_taskbar");
}

pub fn shutdown_and_restore_taskbar() {
    dispatch_local_cmd("hide_taskbar");
    crate::taskbar_sys::restore_windows_taskbar_emergency();
}

pub fn open_console(_core: Arc<AppCore>, initial_tab: Option<ConsoleTab>) {
    let cmd = match initial_tab {
        Some(tab) => format!("open_console:{}", tab as u8),
        None => "open_console".to_string(),
    };
    dispatch_local_cmd(&cmd);
}

pub fn open_explorer(_core: Arc<AppCore>, initial_path: Option<PathBuf>) {
    if let Some(p) = initial_path {
        dispatch_local_cmd(&format!("open_explorer:{}", p.display()));
    } else {
        dispatch_local_cmd("open_explorer");
    }
}

pub fn run_explorer_standalone(initial_path: Option<PathBuf>) -> Result<(), String> {
    let core = AppCore::initialize()?;
    let (_tx, rx) = mpsc::channel::<String>();
    let start = initial_path.unwrap_or_else(default_start_dir);
    run_event_loop(core, rx, false, Some(start))
}

pub fn toggle_launcher(_core: Arc<AppCore>) {
    dispatch_local_cmd("toggle_launcher");
}

pub fn toggle_start_menu(_core: Arc<AppCore>) {
    dispatch_local_cmd("toggle_start_menu");
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SurfaceRole {
    Island,
    Taskbar,
    Launcher,
    StartMenu,
    Console,
    Explorer,
}

fn run_event_loop(
    core: Arc<AppCore>,
    cmd_rx: Receiver<String>,
    open_console_on_start: bool,
    standalone_explorer: Option<PathBuf>,
) -> Result<(), String> {
    let conn = Connection::connect_to_env()
        .map_err(|e| format!("Gagal terhubung ke Wayland display: {e}"))?;
    let (globals, mut event_queue) = registry_queue_init::<AwakenWayland>(&conn)
        .map_err(|e| format!("Wayland registry init gagal: {e}"))?;
    let qh = event_queue.handle();

    let compositor = CompositorState::bind(&globals, &qh)
        .map_err(|e| format!("wl_compositor tidak tersedia: {e}"))?;
    let layer_shell = LayerShell::bind(&globals, &qh)
        .map_err(|e| format!("zwlr_layer_shell_v1 tidak tersedia (diperlukan KDE Plasma 6): {e}"))?;
    let xdg_shell = XdgShell::bind(&globals, &qh)
        .map_err(|e| format!("xdg_wm_base tidak tersedia: {e}"))?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| format!("wl_shm tidak tersedia: {e}"))?;
    let pool = SlotPool::new(1920 * 1080 * 4, &shm)
        .map_err(|e| format!("Gagal alokasi Wayland SlotPool: {e}"))?;

    let settings = core.settings();
    let apps = scan_start_menu_apps();
    let is_standalone = standalone_explorer.is_some();

    let mut state = AwakenWayland {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        seat_state: SeatState::new(&globals, &qh),
        compositor,
        layer_shell,
        xdg_shell,
        shm,
        pool,
        qh: qh.clone(),
        core: core.clone(),
        exit: false,
        standalone_explorer: is_standalone,
        pointer: None,
        keyboard: None,
        modifiers: Modifiers::default(),
        focused_role: None,
        pointer_pos: (0.0, 0.0),
        dirty: true,
        cmd_rx,
        cpu_sampler: CpuSampler::default(),
        cached_sys_stats: SystemStats::default(),
        last_poll: Instant::now() - Duration::from_secs(10),
        last_frame: Instant::now(),
        apps,

        // Island
        island_surface: None,
        island_configured: false,
        island_visible: !is_standalone,
        island_w: 360,
        island_h: 56,
        island_vm: IslandViewModel::new(settings.clone()),
        island_renderer: IslandRenderer::new(),
        island_hits: Vec::new(),

        // Taskbar
        taskbar_surface: None,
        taskbar_configured: false,
        taskbar_visible: !is_standalone && settings.custom_taskbar_enabled,
        taskbar_w: 1920,
        taskbar_h: settings.taskbar_height.clamp(36, 72) as i32,
        taskbar_vm: TaskbarViewModel::default(),
        taskbar_renderer: TaskbarRenderer::new(),
        taskbar_hits: Vec::new(),

        // Launcher
        launcher_surface: None,
        launcher_configured: false,
        launcher_w: LAUNCHER_W as i32,
        launcher_h: LAUNCHER_H as i32,
        launcher_query: String::new(),
        launcher_items: Vec::new(),
        launcher_selected: 0,
        launcher_renderer: LauncherRenderer::new(),
        launcher_hits: Vec::new(),

        // Start Menu
        start_surface: None,
        start_configured: false,
        start_w: START_W as i32,
        start_h: START_H as i32,
        start_query: String::new(),
        start_scroll_y: 0.0,
        start_confirm_power: None,
        start_renderer: StartMenuRenderer::new(),
        start_hits: Vec::new(),

        // Console
        console_window: None,
        console_configured: false,
        console_w: DEFAULT_CONSOLE_W as i32,
        console_h: DEFAULT_CONSOLE_H as i32,
        console_vm: ConsoleVm::new(settings.clone()),
        console_renderer: ConsoleRenderer::new(),
        console_hits: Vec::new(),

        // Explorer
        explorer_window: None,
        explorer_configured: false,
        explorer_w: DEFAULT_EXPLORER_W as i32,
        explorer_h: DEFAULT_EXPLORER_H as i32,
        explorer_vm: ExplorerViewModel::new(
            standalone_explorer.clone().unwrap_or_else(default_start_dir),
            settings.theme_mode != "light",
        ),
        explorer_renderer: ExplorerRenderer::new(),
        explorer_hits: Vec::new(),
    };

    if let Some(start_dir) = standalone_explorer {
        state.open_explorer_surface(Some(start_dir));
    } else {
        state.ensure_island_surface();
        if state.taskbar_visible {
            if settings.taskbar_hide_windows_bar {
                linux_sys::hide_kde_panels();
            }
            state.ensure_taskbar_surface();
        }
        if open_console_on_start {
            state.open_console_surface(None);
        }
    }

    let _ = event_queue.roundtrip(&mut state);
    state.refresh_data();
    state.render_all();

    while !state.exit && !core.force_exit.load(Ordering::Relaxed) {
        let _ = conn.flush();
        let _ = event_queue.dispatch_pending(&mut state);
        if let Some(guard) = event_queue.prepare_read() {
            let mut pfd = libc::pollfd {
                fd: guard.connection_fd().as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            let ready = unsafe { libc::poll(&mut pfd, 1, 16) };
            if ready > 0 {
                let _ = guard.read();
            } else {
                drop(guard);
            }
        } else {
            std::thread::sleep(Duration::from_millis(16));
        }
        let _ = event_queue.dispatch_pending(&mut state);

        // Drain IPC commands
        let mut pending = Vec::new();
        while let Ok(cmd) = state.cmd_rx.try_recv() {
            pending.push(cmd);
        }
        for cmd in pending {
            state.handle_ipc_cmd(&cmd);
            state.dirty = true;
        }

        // Periodic telemetry & clock refresh (~1s)
        if state.last_poll.elapsed() >= Duration::from_secs(1) {
            state.refresh_data();
            state.last_poll = Instant::now();
            state.dirty = true;
        }

        // Animation step & dirty-driven repaint
        let dt = state.last_frame.elapsed().as_secs_f32().clamp(0.001, 0.05);
        state.last_frame = Instant::now();
        let mut animating = false;
        if state.island_surface.is_some() && state.island_vm.is_animating() {
            state.island_vm.step_animation(dt);
            animating = true;
        }
        if state.taskbar_surface.is_some() {
            let hovered = state.taskbar_vm.hovered_app_key(&state.taskbar_hits);
            if state.taskbar_vm.step_animations(dt, hovered.as_deref()) {
                animating = true;
            }
        }
        if state.console_window.is_some() && state.console_vm.is_animating() {
            state.console_vm.step_animation(dt);
            animating = true;
        }
        if state.dirty || animating {
            state.render_all();
        }
    }

    Ok(())
}

struct AwakenWayland {
    registry_state: RegistryState,
    output_state: OutputState,
    seat_state: SeatState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    xdg_shell: XdgShell,
    shm: Shm,
    pool: SlotPool,
    qh: QueueHandle<Self>,
    core: Arc<AppCore>,
    exit: bool,
    standalone_explorer: bool,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    modifiers: Modifiers,
    focused_role: Option<SurfaceRole>,
    pointer_pos: (f32, f32),
    dirty: bool,
    cmd_rx: Receiver<String>,
    cpu_sampler: CpuSampler,
    cached_sys_stats: SystemStats,
    last_poll: Instant,
    last_frame: Instant,
    apps: Vec<StartAppEntry>,

    island_surface: Option<LayerSurface>,
    island_configured: bool,
    island_visible: bool,
    island_w: i32,
    island_h: i32,
    island_vm: IslandViewModel,
    island_renderer: IslandRenderer,
    island_hits: Vec<HitRect>,

    taskbar_surface: Option<LayerSurface>,
    taskbar_configured: bool,
    taskbar_visible: bool,
    taskbar_w: i32,
    taskbar_h: i32,
    taskbar_vm: TaskbarViewModel,
    taskbar_renderer: TaskbarRenderer,
    taskbar_hits: Vec<TaskbarHit>,

    launcher_surface: Option<LayerSurface>,
    launcher_configured: bool,
    launcher_w: i32,
    launcher_h: i32,
    launcher_query: String,
    launcher_items: Vec<LauncherItem>,
    launcher_selected: usize,
    launcher_renderer: LauncherRenderer,
    launcher_hits: Vec<LauncherHit>,

    start_surface: Option<LayerSurface>,
    start_configured: bool,
    start_w: i32,
    start_h: i32,
    start_query: String,
    start_scroll_y: f32,
    start_confirm_power: Option<&'static str>,
    start_renderer: StartMenuRenderer,
    start_hits: Vec<StartMenuHit>,

    console_window: Option<Window>,
    console_configured: bool,
    console_w: i32,
    console_h: i32,
    console_vm: ConsoleVm,
    console_renderer: ConsoleRenderer,
    console_hits: Vec<ConsoleHit>,

    explorer_window: Option<Window>,
    explorer_configured: bool,
    explorer_w: i32,
    explorer_h: i32,
    explorer_vm: ExplorerViewModel,
    explorer_renderer: ExplorerRenderer,
    explorer_hits: Vec<ExplorerHit>,
}

impl AwakenWayland {
    fn role_for_surface(&self, surface: &wl_surface::WlSurface) -> Option<SurfaceRole> {
        if self.island_surface.as_ref().is_some_and(|s| s.wl_surface() == surface) {
            Some(SurfaceRole::Island)
        } else if self.taskbar_surface.as_ref().is_some_and(|s| s.wl_surface() == surface) {
            Some(SurfaceRole::Taskbar)
        } else if self.launcher_surface.as_ref().is_some_and(|s| s.wl_surface() == surface) {
            Some(SurfaceRole::Launcher)
        } else if self.start_surface.as_ref().is_some_and(|s| s.wl_surface() == surface) {
            Some(SurfaceRole::StartMenu)
        } else if self.console_window.as_ref().is_some_and(|w| w.wl_surface() == surface) {
            Some(SurfaceRole::Console)
        } else if self.explorer_window.as_ref().is_some_and(|w| w.wl_surface() == surface) {
            Some(SurfaceRole::Explorer)
        } else {
            None
        }
    }

    fn ensure_island_surface(&mut self) {
        if self.island_surface.is_some() || !self.island_visible {
            return;
        }
        let wl = self.compositor.create_surface(&self.qh);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            wl,
            Layer::Top,
            Some("awaken-island"),
            None,
        );
        layer.set_anchor(Anchor::TOP);
        layer.set_exclusive_zone(0);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_size(self.island_w as u32, self.island_h as u32);
        layer.commit();
        self.island_configured = false;
        self.island_surface = Some(layer);
    }

    fn ensure_taskbar_surface(&mut self) {
        if self.taskbar_surface.is_some() || !self.taskbar_visible {
            return;
        }
        let wl = self.compositor.create_surface(&self.qh);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            wl,
            Layer::Bottom,
            Some("awaken-taskbar"),
            None,
        );
        layer.set_anchor(Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_exclusive_zone(self.taskbar_h);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_size(0, self.taskbar_h as u32);
        layer.commit();
        self.taskbar_configured = false;
        self.taskbar_surface = Some(layer);
    }

    fn toggle_launcher_surface(&mut self) {
        if self.launcher_surface.take().is_some() {
            self.launcher_configured = false;
            return;
        }
        self.start_surface = None;
        self.start_configured = false;
        self.launcher_query.clear();
        self.launcher_selected = 0;
        self.launcher_items = build_results("", &self.core, &self.apps);

        let wl = self.compositor.create_surface(&self.qh);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            wl,
            Layer::Overlay,
            Some("awaken-launcher"),
            None,
        );
        layer.set_anchor(Anchor::empty());
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        layer.set_size(self.launcher_w as u32, self.launcher_h as u32);
        layer.commit();
        self.launcher_configured = false;
        self.launcher_surface = Some(layer);
        self.focused_role = Some(SurfaceRole::Launcher);
    }

    fn toggle_start_menu_surface(&mut self) {
        if self.start_surface.take().is_some() {
            self.start_configured = false;
            return;
        }
        self.launcher_surface = None;
        self.launcher_configured = false;
        self.start_query.clear();
        self.start_scroll_y = 0.0;
        self.start_confirm_power = None;

        let wl = self.compositor.create_surface(&self.qh);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            wl,
            Layer::Overlay,
            Some("awaken-start"),
            None,
        );
        layer.set_anchor(Anchor::BOTTOM | Anchor::LEFT);
        layer.set_margin(0, 0, self.taskbar_h + 8, 8);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        layer.set_size(self.start_w as u32, self.start_h as u32);
        layer.commit();
        self.start_configured = false;
        self.start_surface = Some(layer);
        self.focused_role = Some(SurfaceRole::StartMenu);
    }

    fn open_console_surface(&mut self, tab: Option<ConsoleTab>) {
        if let Some(t) = tab {
            self.console_vm.tab = t;
            self.dirty = true;
        }
        if self.console_window.is_some() {
            return;
        }
        let wl = self.compositor.create_surface(&self.qh);
        let win = self
            .xdg_shell
            .create_window(wl, WindowDecorations::RequestServer, &self.qh);
        win.set_title("AWAKEN Console");
        win.set_app_id("id.awaken.desktop");
        win.set_min_size(Some((860, 560)));
        win.commit();
        self.console_configured = false;
        self.console_window = Some(win);
        self.focused_role = Some(SurfaceRole::Console);
    }

    fn open_explorer_surface(&mut self, path: Option<PathBuf>) {
        if let Some(p) = path {
            if p.is_dir() {
                let mut tab = ExplorerTab::new(p);
                let _ = self.load_explorer_tab(&mut tab);
                self.explorer_vm.tabs.push(tab);
                self.explorer_vm.active_tab = self.explorer_vm.tabs.len() - 1;
            }
        } else if let Some(tab) = self.explorer_vm.tabs.get_mut(self.explorer_vm.active_tab) {
            let _ = self.load_explorer_tab(tab);
        }
        self.explorer_vm.quick_access = list_quick_access();
        self.explorer_vm.drives = list_drives();
        self.dirty = true;
        if self.explorer_window.is_some() {
            return;
        }
        let wl = self.compositor.create_surface(&self.qh);
        let win = self
            .xdg_shell
            .create_window(wl, WindowDecorations::RequestServer, &self.qh);
        win.set_title("AWAKEN File Explorer");
        win.set_app_id("id.awaken.explorer");
        win.set_min_size(Some((760, 480)));
        win.commit();
        self.explorer_configured = false;
        self.explorer_window = Some(win);
        self.focused_role = Some(SurfaceRole::Explorer);
    }

    fn load_explorer_tab(&self, tab: &mut ExplorerTab) -> Result<(), String> {
        let entries = read_directory(&tab.path, self.explorer_vm.show_hidden)?;
        tab.all_entries = entries;
        tab.apply_filter_and_sort();
        Ok(())
    }

    fn handle_ipc_cmd(&mut self, cmd: &str) {
        if cmd == "toggle_launcher" {
            self.toggle_launcher_surface();
        } else if cmd == "toggle_start_menu" {
            self.toggle_start_menu_surface();
        } else if cmd == "toggle_console" {
            if self.console_window.take().is_some() {
                self.console_configured = false;
            } else {
                self.open_console_surface(None);
            }
        } else if cmd == "toggle_taskbar" {
            self.taskbar_visible = !self.taskbar_visible;
            if self.taskbar_visible {
                linux_sys::hide_kde_panels();
                self.ensure_taskbar_surface();
            } else {
                self.taskbar_surface = None;
                self.taskbar_configured = false;
                linux_sys::restore_kde_panels();
            }
        } else if cmd == "toggle_island" {
            self.island_visible = !self.island_visible;
            if self.island_visible {
                self.ensure_island_surface();
            } else {
                self.island_surface = None;
                self.island_configured = false;
            }
        } else if let Some(idx_str) = cmd.strip_prefix("open_console:") {
            let tab = match idx_str.trim().parse::<u8>().ok() {
                Some(0) => Some(ConsoleTab::Dashboard),
                Some(1) => Some(ConsoleTab::Finance),
                Some(2) => Some(ConsoleTab::Habits),
                Some(3) => Some(ConsoleTab::Alarms),
                Some(4) => Some(ConsoleTab::Notifications),
                Some(5) => Some(ConsoleTab::AiTokens),
                Some(6) => Some(ConsoleTab::Sync),
                Some(7) => Some(ConsoleTab::Settings),
                _ => None,
            };
            self.open_console_surface(tab);
        } else if cmd == "focus_console" || cmd == "open_console" {
            self.open_console_surface(None);
        } else if let Some(rest) = cmd.strip_prefix("open_explorer:") {
            self.open_explorer_surface(Some(PathBuf::from(rest)));
        } else if cmd == "open_explorer" {
            self.open_explorer_surface(None);
        } else if cmd == "sync_taskbar" {
            let s = self.core.settings();
            self.taskbar_visible = s.custom_taskbar_enabled;
            self.taskbar_h = s.taskbar_height.clamp(36, 72) as i32;
            if self.taskbar_visible {
                if s.taskbar_hide_windows_bar {
                    linux_sys::hide_kde_panels();
                } else {
                    linux_sys::restore_kde_panels();
                }
                self.ensure_taskbar_surface();
            } else {
                self.taskbar_surface = None;
                self.taskbar_configured = false;
                linux_sys::restore_kde_panels();
            }
        } else if cmd == "hide_taskbar" {
            self.taskbar_surface = None;
            self.taskbar_configured = false;
            linux_sys::restore_kde_panels();
        } else if cmd == "focus" {
            self.island_vm.expanded = true;
        }
    }

    fn refresh_data(&mut self) {
        let settings = self.core.settings();
        self.cached_sys_stats = linux_sys::sample_system_stats(&mut self.cpu_sampler);
        let (bat, ac) = linux_sys::battery_status();
        let vol = linux_sys::get_master_volume();
        let snap = self.core.snapshot().ok();

        self.island_vm.settings = settings.clone();
        self.island_vm.refresh_clock();
        self.island_vm.sys_stats = self.cached_sys_stats;
        self.island_vm.battery_pct = bat;
        self.island_vm.ac_plugged = ac;
        self.island_vm.memory = linux_sys::memory_metrics();
        if let Some((v, m)) = vol {
            self.island_vm.master_vol_pct = Some((v * 100.0).round() as u8);
            self.island_vm.master_muted = m;
        }
        if let Some(s) = snap.clone() {
            self.island_vm.snapshot = Some(s);
        }

        self.taskbar_vm.is_dark = settings.theme_mode != "light";
        self.taskbar_vm.show_sys_stats = settings.taskbar_show_sys_stats;
        self.taskbar_vm.sys_stats = self.cached_sys_stats;
        self.taskbar_vm.battery_pct = bat;
        self.taskbar_vm.ac_plugged = ac;
        if let Some((v, m)) = vol {
            self.taskbar_vm.volume_pct = Some((v * 100.0).round() as u8);
            self.taskbar_vm.muted = m;
        }
        self.taskbar_vm.refresh_clock();
        let wins = enumerate_taskbar_windows(&[]);
        self.taskbar_vm.items = group_taskbar_items(&settings.taskbar_pinned_apps, &wins);

        self.console_vm.settings = settings;
        self.console_vm.memory = self.island_vm.memory;
        if let Some(s) = snap {
            self.console_vm.snapshot = Some(s);
        }
    }

    fn blit_bgra_to_surface(
        pool: &mut SlotPool,
        surface: &wl_surface::WlSurface,
        w: i32,
        h: i32,
        bgra: &[u8],
    ) {
        if w <= 0 || h <= 0 {
            return;
        }
        let stride = w * 4;
        let Ok((buffer, canvas)) = pool.create_buffer(w, h, stride, wl_shm::Format::Argb8888)
        else {
            return;
        };
        let n = canvas.len().min(bgra.len());
        canvas[..n].copy_from_slice(&bgra[..n]);
        let _ = buffer.attach_to(surface);
        surface.damage_buffer(0, 0, w, h);
        surface.commit();
    }

    fn render_all(&mut self) {
        self.dirty = false;

        // Island
        if self.island_configured {
            if let Some(layer) = self.island_surface.as_ref() {
                let mode = self.island_vm.canvas_mode();
                let (lw, lh) = IslandViewModel::canvas_logical_size(mode);
                let w = lw.round() as i32;
                let h = lh.round() as i32;
                if w != self.island_w || h != self.island_h {
                    self.island_w = w;
                    self.island_h = h;
                    layer.set_size(w as u32, h as u32);
                }
                let mut buf = vec![0u8; (w * h * 4) as usize];
                self.island_renderer.render_to_bgra(
                    &self.island_vm,
                    1.0,
                    mode,
                    &mut buf,
                    w as u32,
                    h as u32,
                    &mut self.island_hits,
                );
                Self::blit_bgra_to_surface(&mut self.pool, layer.wl_surface(), w, h, &buf);
            }
        }

        // Taskbar
        if self.taskbar_configured {
            if let Some(layer) = self.taskbar_surface.as_ref() {
                let w = self.taskbar_w.max(320);
                let h = self.taskbar_h.max(36);
                let mut buf = vec![0u8; (w * h * 4) as usize];
                self.taskbar_renderer.render_to_bgra(
                    &mut self.taskbar_vm,
                    w as f32,
                    h as f32,
                    1.0,
                    &mut buf,
                    w as u32,
                    h as u32,
                    &mut self.taskbar_hits,
                );
                Self::blit_bgra_to_surface(&mut self.pool, layer.wl_surface(), w, h, &buf);
            }
        }

        // Launcher
        if self.launcher_configured {
            if let Some(layer) = self.launcher_surface.as_ref() {
                let w = self.launcher_w;
                let h = self.launcher_h;
                let is_dark = self.core.settings().theme_mode != "light";
                let mut buf = vec![0u8; (w * h * 4) as usize];
                self.launcher_renderer.render_to_bgra(
                    &self.launcher_query,
                    &self.launcher_items,
                    self.launcher_selected,
                    Some(self.pointer_pos),
                    is_dark,
                    1.0,
                    &mut buf,
                    w as u32,
                    h as u32,
                    &mut self.launcher_hits,
                );
                Self::blit_bgra_to_surface(&mut self.pool, layer.wl_surface(), w, h, &buf);
            }
        }

        // Start Menu
        if self.start_configured {
            if let Some(layer) = self.start_surface.as_ref() {
                let w = self.start_w;
                let h = self.start_h;
                let is_dark = self.core.settings().theme_mode != "light";
                let mut buf = vec![0u8; (w * h * 4) as usize];
                self.start_renderer.render_to_bgra(
                    &self.start_query,
                    &self.apps,
                    self.start_scroll_y,
                    self.start_confirm_power,
                    Some(self.pointer_pos),
                    is_dark,
                    1.0,
                    &mut buf,
                    w as u32,
                    h as u32,
                    &mut self.start_hits,
                );
                Self::blit_bgra_to_surface(&mut self.pool, layer.wl_surface(), w, h, &buf);
            }
        }

        // Console
        if self.console_configured {
            if let Some(win) = self.console_window.as_ref() {
                let w = self.console_w.max(640);
                let h = self.console_h.max(480);
                let mut buf = vec![0u8; (w * h * 4) as usize];
                self.console_renderer.render_to_bgra(
                    &self.console_vm,
                    w as f32,
                    h as f32,
                    1.0,
                    &mut buf,
                    w as u32,
                    h as u32,
                    &mut self.console_hits,
                );
                Self::blit_bgra_to_surface(&mut self.pool, win.wl_surface(), w, h, &buf);
            }
        }

        // Explorer
        if self.explorer_configured {
            if let Some(win) = self.explorer_window.as_ref() {
                let w = self.explorer_w.max(640);
                let h = self.explorer_h.max(420);
                let mut buf = vec![0u8; (w * h * 4) as usize];
                self.explorer_renderer.render_to_bgra(
                    &self.explorer_vm,
                    w as f32,
                    h as f32,
                    1.0,
                    &mut buf,
                    w as u32,
                    h as u32,
                    &mut self.explorer_hits,
                );
                Self::blit_bgra_to_surface(&mut self.pool, win.wl_surface(), w, h, &buf);
            }
        }
    }

    fn handle_click(&mut self, role: SurfaceRole, x: f32, y: f32) {
        self.dirty = true;
        match role {
            SurfaceRole::Island => {
                if let Some(hit) = self
                    .island_hits
                    .iter()
                    .rev()
                    .find(|h| x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h)
                    .map(|h| h.action.clone())
                {
                    self.exec_island_action(hit);
                } else {
                    self.island_vm.expanded = !self.island_vm.expanded;
                }
            }
            SurfaceRole::Taskbar => {
                if let Some(act) = taskbar_hit_test(&self.taskbar_hits, x, y) {
                    match act {
                        TaskbarAction::StartConsole => self.toggle_start_menu_surface(),
                        TaskbarAction::OpenExplorer => self.open_explorer_surface(None),
                        TaskbarAction::Search => self.toggle_launcher_surface(),
                        TaskbarAction::AppClick(key) => {
                            if let Some(item) =
                                self.taskbar_vm.items.iter().find(|i| i.app_key == key)
                            {
                                if let Some(win) = item.windows.first() {
                                    linux_sys::focus_window_by_hwnd(win.hwnd);
                                } else if !item.exe_path.is_empty() {
                                    linux_sys::launch_app(&item.exe_path);
                                }
                            }
                        }
                        TaskbarAction::ToggleMute => {
                            let _ = linux_sys::toggle_master_mute();
                        }
                        TaskbarAction::Notifications => {
                            self.island_vm.expanded = true;
                            self.island_vm.active_tab = IslandTab::Notifications;
                        }
                        TaskbarAction::ShowDesktop => linux_sys::toggle_show_desktop(),
                    }
                }
            }
            SurfaceRole::Launcher => {
                if let Some(hit) = self
                    .launcher_hits
                    .iter()
                    .find(|h| x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h)
                {
                    self.launcher_selected = hit.idx;
                    self.activate_launcher_item();
                } else {
                    self.launcher_surface = None;
                    self.launcher_configured = false;
                }
            }
            SurfaceRole::StartMenu => {
                if let Some(act) = start_hit_test(&self.start_hits, x, y) {
                    match act {
                        StartMenuAction::OpenConsole => {
                            self.start_surface = None;
                            self.start_configured = false;
                            self.open_console_surface(None);
                        }
                        StartMenuAction::OpenExplorer => {
                            self.start_surface = None;
                            self.start_configured = false;
                            self.open_explorer_surface(None);
                        }
                        StartMenuAction::OpenLauncher => {
                            self.start_surface = None;
                            self.start_configured = false;
                            self.toggle_launcher_surface();
                        }
                        StartMenuAction::OpenSettings => {
                            self.start_surface = None;
                            self.start_configured = false;
                            self.open_console_surface(Some(ConsoleTab::Settings));
                        }
                        StartMenuAction::LaunchApp(idx) => {
                            if let Some(app) = self.apps.get(idx) {
                                linux_sys::launch_app(&app.target_path.to_string_lossy());
                            }
                            self.start_surface = None;
                            self.start_configured = false;
                        }
                        StartMenuAction::PowerLock => {
                            self.start_surface = None;
                            self.start_configured = false;
                            linux_sys::lock_workstation();
                        }
                        StartMenuAction::PowerSleep => {
                            self.start_surface = None;
                            self.start_configured = false;
                            linux_sys::sleep_system();
                        }
                        StartMenuAction::PowerRestart => {
                            self.start_surface = None;
                            self.start_configured = false;
                            linux_sys::restart_system();
                        }
                        StartMenuAction::PowerShutdown => {
                            self.start_surface = None;
                            self.start_configured = false;
                            linux_sys::shutdown_system();
                        }
                        StartMenuAction::JumpLetter(_) => {}
                    }
                } else {
                    self.start_surface = None;
                    self.start_configured = false;
                }
            }
            SurfaceRole::Console => {
                if let Some(act) = console_hit_test(&self.console_hits, x, y) {
                    match act {
                        ConsoleAction::Nav(tab) => self.console_vm.tab = tab,
                        ConsoleAction::OpenExplorer => self.open_explorer_surface(None),
                        ConsoleAction::ToggleTheme => {
                            let _ = self.core.update_settings(|s| {
                                s.theme_mode = if s.theme_mode == "light" {
                                    "dark".into()
                                } else {
                                    "light".into()
                                };
                            });
                        }
                        ConsoleAction::ToggleCustomTaskbar => {
                            let _ = self.core.update_settings(|s| {
                                s.custom_taskbar_enabled = !s.custom_taskbar_enabled;
                            });
                            self.handle_ipc_cmd("sync_taskbar");
                        }
                        ConsoleAction::RestoreWindowsTaskbar => {
                            linux_sys::restore_kde_panels();
                        }
                        ConsoleAction::QuitAll => {
                            self.core.request_exit();
                            self.exit = true;
                        }
                        _ => {}
                    }
                }
            }
            SurfaceRole::Explorer => {
                if let Some(act) = explorer_hit_test(&self.explorer_hits, x, y) {
                    match act {
                        ExplorerAction::SelectTab(i) => {
                            if i < self.explorer_vm.tabs.len() {
                                self.explorer_vm.active_tab = i;
                            }
                        }
                        ExplorerAction::CloseTab(i) => {
                            if self.explorer_vm.tabs.len() > 1 && i < self.explorer_vm.tabs.len() {
                                self.explorer_vm.tabs.remove(i);
                                if self.explorer_vm.active_tab >= self.explorer_vm.tabs.len() {
                                    self.explorer_vm.active_tab = self.explorer_vm.tabs.len() - 1;
                                }
                            }
                        }
                        ExplorerAction::NewTab => {
                            let mut t = ExplorerTab::new(default_start_dir());
                            let _ = self.load_explorer_tab(&mut t);
                            self.explorer_vm.tabs.push(t);
                            self.explorer_vm.active_tab = self.explorer_vm.tabs.len() - 1;
                        }
                        ExplorerAction::NavigatePath(p) => {
                            if let Some(tab) =
                                self.explorer_vm.tabs.get_mut(self.explorer_vm.active_tab)
                            {
                                tab.path = p;
                                if let Ok(entries) =
                                    read_directory(&tab.path, self.explorer_vm.show_hidden)
                                {
                                    tab.all_entries = entries;
                                    tab.apply_filter_and_sort();
                                }
                            }
                        }
                        ExplorerAction::Up => {
                            let parent = self
                                .explorer_vm
                                .tabs
                                .get(self.explorer_vm.active_tab)
                                .and_then(|t| t.path.parent().map(|p| p.to_path_buf()));
                            if let Some(p) = parent {
                                if let Some(tab) =
                                    self.explorer_vm.tabs.get_mut(self.explorer_vm.active_tab)
                                {
                                    tab.path = p;
                                    if let Ok(entries) =
                                        read_directory(&tab.path, self.explorer_vm.show_hidden)
                                    {
                                        tab.all_entries = entries;
                                        tab.apply_filter_and_sort();
                                    }
                                }
                            }
                        }
                        ExplorerAction::Refresh => {
                            if let Some(tab) =
                                self.explorer_vm.tabs.get(self.explorer_vm.active_tab)
                            {
                                let path = tab.path.clone();
                                if let Ok(entries) =
                                    read_directory(&path, self.explorer_vm.show_hidden)
                                {
                                    if let Some(tm) =
                                        self.explorer_vm.tabs.get_mut(self.explorer_vm.active_tab)
                                    {
                                        tm.all_entries = entries;
                                        tm.apply_filter_and_sort();
                                    }
                                }
                            }
                        }
                        ExplorerAction::ToggleHidden => {
                            self.explorer_vm.show_hidden = !self.explorer_vm.show_hidden;
                            if let Some(tab) =
                                self.explorer_vm.tabs.get(self.explorer_vm.active_tab)
                            {
                                let path = tab.path.clone();
                                if let Ok(entries) =
                                    read_directory(&path, self.explorer_vm.show_hidden)
                                {
                                    if let Some(tm) =
                                        self.explorer_vm.tabs.get_mut(self.explorer_vm.active_tab)
                                    {
                                        tm.all_entries = entries;
                                        tm.apply_filter_and_sort();
                                    }
                                }
                            }
                        }
                        ExplorerAction::OpenRow(idx) => {
                            let target = self
                                .explorer_vm
                                .tabs
                                .get(self.explorer_vm.active_tab)
                                .and_then(|t| t.visible_entries.get(idx))
                                .map(|e| (e.path.clone(), e.is_dir));
                            if let Some((path, is_dir)) = target {
                                if is_dir {
                                    if let Ok(entries) =
                                        read_directory(&path, self.explorer_vm.show_hidden)
                                    {
                                        if let Some(tm) = self
                                            .explorer_vm
                                            .tabs
                                            .get_mut(self.explorer_vm.active_tab)
                                        {
                                            tm.path = path;
                                            tm.all_entries = entries;
                                            tm.apply_filter_and_sort();
                                        }
                                    }
                                } else {
                                    let _ = linux_sys::shell_open(&path.to_string_lossy());
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn exec_island_action(&mut self, act: IslandAction) {
        match act {
            IslandAction::SelectTab(t) => self.island_vm.active_tab = t,
            IslandAction::Expand => self.island_vm.expanded = true,
            IslandAction::Collapse => self.island_vm.expanded = false,
            IslandAction::OpenConsole(tab) => self.open_console_surface(tab),
            IslandAction::MediaPlayPause => linux_sys::media_play_pause(),
            IslandAction::MediaNext => linux_sys::media_next(),
            IslandAction::MediaPrev => linux_sys::media_prev(),
            IslandAction::VolumeStep(d) => {
                let _ = linux_sys::step_master_volume(d);
            }
            IslandAction::ToggleMasterMute => {
                let _ = linux_sys::toggle_master_mute();
            }
            IslandAction::PowerLock => linux_sys::lock_workstation(),
            IslandAction::PowerSleep => linux_sys::sleep_system(),
            IslandAction::PowerRestart => linux_sys::restart_system(),
            IslandAction::PowerShutdown => linux_sys::shutdown_system(),
            IslandAction::ToggleTheme => {
                let _ = self.core.update_settings(|s| {
                    s.theme_mode = if s.theme_mode == "light" {
                        "dark".into()
                    } else {
                        "light".into()
                    };
                });
            }
            IslandAction::Quit => {
                self.core.request_exit();
                self.exit = true;
            }
            _ => {}
        }
    }

    fn activate_launcher_item(&mut self) {
        let Some(item) = self.launcher_items.get(self.launcher_selected).cloned() else {
            return;
        };
        self.launcher_surface = None;
        self.launcher_configured = false;
        self.dirty = true;
        match item.action {
            LauncherAction::CopyText(s) => {
                let _ = linux_sys::clipboard_set_text(&s);
            }
            LauncherAction::OpenExplorer(p) => self.open_explorer_surface(p),
            LauncherAction::OpenConsole => self.open_console_surface(None),
            LauncherAction::Lock => linux_sys::lock_workstation(),
            LauncherAction::Sleep => linux_sys::sleep_system(),
            LauncherAction::RestoreTaskbar => linux_sys::restore_kde_panels(),
            LauncherAction::KillWindow(hwnd) => linux_sys::close_window_by_hwnd(hwnd),
            LauncherAction::LaunchPath(p) => {
                linux_sys::launch_app(&p.to_string_lossy());
            }
            LauncherAction::SyncLan => {}
        }
    }
}

impl CompositorHandler for AwakenWayland {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_factor: i32,
    ) {
    }
    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_transform: wl_output::Transform,
    ) {
    }
    fn frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _time: u32,
    ) {
    }
    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for AwakenWayland {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }
    fn update_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }
    fn output_destroyed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
    }
}

impl LayerShellHandler for AwakenWayland {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, layer: &LayerSurface) {
        if self.launcher_surface.as_ref().is_some_and(|s| s == layer) {
            self.launcher_surface = None;
            self.launcher_configured = false;
        } else if self.start_surface.as_ref().is_some_and(|s| s == layer) {
            self.start_surface = None;
            self.start_configured = false;
        } else if self.taskbar_surface.as_ref().is_some_and(|s| s == layer) {
            self.taskbar_surface = None;
            self.taskbar_configured = false;
        } else if self.island_surface.as_ref().is_some_and(|s| s == layer) {
            self.island_surface = None;
            self.island_configured = false;
        }
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        if self.island_surface.as_ref().is_some_and(|s| s == layer) {
            self.island_configured = true;
        } else if self.taskbar_surface.as_ref().is_some_and(|s| s == layer) {
            self.taskbar_configured = true;
            if configure.new_size.0 > 0 {
                self.taskbar_w = configure.new_size.0 as i32;
            }
            if configure.new_size.1 > 0 {
                self.taskbar_h = configure.new_size.1 as i32;
            }
        } else if self.launcher_surface.as_ref().is_some_and(|s| s == layer) {
            self.launcher_configured = true;
        } else if self.start_surface.as_ref().is_some_and(|s| s == layer) {
            self.start_configured = true;
        }
        self.dirty = true;
    }
}

impl WindowHandler for AwakenWayland {
    fn request_close(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, window: &Window) {
        if self.console_window.as_ref().is_some_and(|w| w == window) {
            self.console_window = None;
            self.console_configured = false;
        } else if self.explorer_window.as_ref().is_some_and(|w| w == window) {
            self.explorer_window = None;
            self.explorer_configured = false;
            if self.standalone_explorer {
                self.exit = true;
            }
        }
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        window: &Window,
        configure: WindowConfigure,
        _serial: u32,
    ) {
        let (w, h) = configure.new_size;
        if self.console_window.as_ref().is_some_and(|cw| cw == window) {
            self.console_configured = true;
            self.console_w = w.map(|v| v.get() as i32).unwrap_or(DEFAULT_CONSOLE_W as i32);
            self.console_h = h.map(|v| v.get() as i32).unwrap_or(DEFAULT_CONSOLE_H as i32);
        } else if self.explorer_window.as_ref().is_some_and(|ew| ew == window) {
            self.explorer_configured = true;
            self.explorer_w = w.map(|v| v.get() as i32).unwrap_or(DEFAULT_EXPLORER_W as i32);
            self.explorer_h = h.map(|v| v.get() as i32).unwrap_or(DEFAULT_EXPLORER_H as i32);
        }
        self.dirty = true;
    }
}

impl ShmHandler for AwakenWayland {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl SeatHandler for AwakenWayland {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _seat: wl_seat::WlSeat) {}
    fn new_capability(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = self.seat_state.get_keyboard(qh, &seat, None).ok();
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
        }
    }
    fn remove_capability(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard {
            if let Some(kb) = self.keyboard.take() {
                kb.release();
            }
        }
        if capability == Capability::Pointer {
            if let Some(pt) = self.pointer.take() {
                pt.release();
            }
        }
    }
    fn remove_seat(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _seat: wl_seat::WlSeat) {}
}

impl PointerHandler for AwakenWayland {
    fn pointer_frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _pointer: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for ev in events {
            let role = self.role_for_surface(&ev.surface);
            match ev.kind {
                PointerEventKind::Enter { .. } => {
                    self.pointer_pos = (ev.position.0 as f32, ev.position.1 as f32);
                    if role == Some(SurfaceRole::Island) {
                        self.island_vm.hovered = true;
                        self.island_vm.hover_pos = Some(self.pointer_pos);
                    } else if role == Some(SurfaceRole::Taskbar) {
                        self.taskbar_vm.hover_pos = Some(self.pointer_pos);
                    }
                    self.dirty = true;
                }
                PointerEventKind::Leave { .. } => {
                    if role == Some(SurfaceRole::Island) {
                        self.island_vm.hovered = false;
                        self.island_vm.hover_pos = None;
                    } else if role == Some(SurfaceRole::Taskbar) {
                        self.taskbar_vm.hover_pos = None;
                    }
                    self.dirty = true;
                }
                PointerEventKind::Motion { .. } => {
                    self.pointer_pos = (ev.position.0 as f32, ev.position.1 as f32);
                    if role == Some(SurfaceRole::Island) {
                        self.island_vm.hover_pos = Some(self.pointer_pos);
                    } else if role == Some(SurfaceRole::Taskbar) {
                        self.taskbar_vm.hover_pos = Some(self.pointer_pos);
                    }
                    self.dirty = true;
                }
                PointerEventKind::Press { button: 272, .. } => {
                    if let Some(r) = role {
                        self.handle_click(r, ev.position.0 as f32, ev.position.1 as f32);
                    }
                }
                _ => {}
            }
        }
    }
}

impl KeyboardHandler for AwakenWayland {
    fn enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        surface: &wl_surface::WlSurface,
        _serial: u32,
        _raw: &[u32],
        _keysyms: &[Keysym],
    ) {
        self.focused_role = self.role_for_surface(surface);
    }

    fn leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _surface: &wl_surface::WlSurface,
        _serial: u32,
    ) {
        self.focused_role = None;
    }

    fn press_key(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _serial: u32,
        event: KeyEvent,
    ) {
        match self.focused_role {
            Some(SurfaceRole::Launcher) => {
                match event.keysym {
                    Keysym::Escape => {
                        self.launcher_surface = None;
                        self.launcher_configured = false;
                    }
                    Keysym::Return => self.activate_launcher_item(),
                    Keysym::Up => {
                        self.launcher_selected = self.launcher_selected.saturating_sub(1);
                    }
                    Keysym::Down => {
                        if self.launcher_selected + 1 < self.launcher_items.len() {
                            self.launcher_selected += 1;
                        }
                    }
                    Keysym::BackSpace => {
                        self.launcher_query.pop();
                        self.launcher_selected = 0;
                        self.launcher_items = build_results(&self.launcher_query, &self.core, &self.apps);
                    }
                    _ => {
                        if let Some(txt) = event.utf8 {
                            if !self.modifiers.ctrl && !self.modifiers.alt && !txt.chars().any(|c| c.is_control()) {
                                self.launcher_query.push_str(&txt);
                                self.launcher_selected = 0;
                                self.launcher_items = build_results(&self.launcher_query, &self.core, &self.apps);
                            }
                        }
                    }
                }
                self.dirty = true;
            }
            Some(SurfaceRole::StartMenu) => {
                match event.keysym {
                    Keysym::Escape => {
                        self.start_surface = None;
                        self.start_configured = false;
                    }
                    Keysym::BackSpace => {
                        self.start_query.pop();
                    }
                    _ => {
                        if let Some(txt) = event.utf8 {
                            if !self.modifiers.ctrl && !self.modifiers.alt && !txt.chars().any(|c| c.is_control()) {
                                self.start_query.push_str(&txt);
                            }
                        }
                    }
                }
                self.dirty = true;
            }
            _ => {}
        }
    }

    fn release_key(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _serial: u32,
        _event: KeyEvent,
    ) {
    }

    fn update_modifiers(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _keyboard: &wl_keyboard::WlKeyboard,
        _serial: u32,
        modifiers: Modifiers,
        _layout: u32,
    ) {
        self.modifiers = modifiers;
    }
}

impl ProvidesRegistryState for AwakenWayland {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

delegate_compositor!(AwakenWayland);
delegate_output!(AwakenWayland);
delegate_shm!(AwakenWayland);
delegate_layer!(AwakenWayland);
delegate_xdg_shell!(AwakenWayland);
delegate_xdg_window!(AwakenWayland);
delegate_seat!(AwakenWayland);
delegate_pointer!(AwakenWayland);
delegate_keyboard!(AwakenWayland);
delegate_registry!(AwakenWayland);
