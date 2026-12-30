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
    hit_test as console_hit_test, ConsoleAction, ConsoleHit, ConsoleRenderer, ConsoleVm, FieldId,
    FormKind, DEFAULT_CONSOLE_H, DEFAULT_CONSOLE_W,
};
use crate::events::ConsoleTab;
use crate::explorer_fs::{
    self, default_start_dir, list_drives, list_quick_access, FsEntry, SortOrder,
};
use crate::explorer_ops::{
    self, ClipboardMode, ConflictPolicy, ExplorerUndoOp, FileClipboard,
};
use crate::explorer_ui::{
    hit_test as explorer_hit_test, ContextMenuCommand, ContextMenuItem, ExplorerAction,
    ExplorerContextMenu, ExplorerHit, ExplorerJobBanner, ExplorerModal, ExplorerRenderer,
    ExplorerTab, ExplorerViewMode, ExplorerViewModel, FocusTarget, PreviewData, DEFAULT_EXPLORER_H,
    DEFAULT_EXPLORER_W, GRID_GAP, GRID_TILE_H, HEADER_H, ROW_H, STATUS_H, TAB_BAR_H, TOOLBAR_H,
};
use crate::file_index::{scan_start_menu_apps, StartAppEntry};
use crate::finance;
use crate::island_ui::{
    ControlSubTab, HitRect, IslandAction, IslandRenderer, IslandTab, IslandViewModel, PING_HOSTS,
};
use crate::launcher::{
    build_results, LauncherAction, LauncherHit, LauncherItem, LauncherRenderer, LAUNCHER_H,
    LAUNCHER_W,
};
use crate::linux_kwin::{
    self, BluetoothStatus, NetworkStatus, SniTrayItem, VirtualDesktopInfo, WifiNetwork,
};
use crate::linux_sys;
use crate::models::{AiProviderAccountInput, DiscoveredPeer, ScheduleItemInput};
use crate::start_menu::{
    hit_test as start_hit_test, StartMenuAction, StartMenuHit, StartMenuRenderer, START_H, START_W,
};
use crate::taskbar_popups::{
    hit_test_popup, CalendarAction, CalendarRenderer, CalendarVm, PopupHit, QuickSettingsAction,
    QuickSettingsRenderer, QuickSettingsVm, TaskbarMenuKind, TaskbarPopupAction,
    TaskbarPopupRenderer, CALENDAR_H, CALENDAR_W,
};
use crate::taskbar_sys::{enumerate_taskbar_windows, group_taskbar_items, RunningWindow};
use crate::taskbar_ui::{
    hit_test as taskbar_hit_test, TaskbarAction, TaskbarHit, TaskbarRenderer, TaskbarViewModel,
};
use crate::win_audio::AudioOutputDevice;
use crate::win_media::MediaSnapshot;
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

const START_ROW_H: f32 = 30.0;
const START_LIST_Y: f32 = 142.0;
const START_FOOTER_H: f32 = 48.0;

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
    TaskbarPopup,
    QuickSettings,
    CalendarPopup,
    Launcher,
    StartMenu,
    Console,
    Explorer,
}

struct LinuxPollSnapshot {
    windows: Vec<RunningWindow>,
    media: MediaSnapshot,
    audio_outputs: Vec<AudioOutputDevice>,
    virtual_desktops: Vec<VirtualDesktopInfo>,
    sni_items: Option<Vec<SniTrayItem>>,
    network: Option<NetworkStatus>,
    bt: Option<BluetoothStatus>,
    brightness_pct: Option<u8>,
}

enum WaylandAsyncMsg {
    Toast(String),
    Discovered(Vec<DiscoveredPeer>),
    PingResult(Result<u32, String>),
    AudioOutputs(Vec<AudioOutputDevice>),
    WifiScanned(Vec<WifiNetwork>),
    BtRefreshed(BluetoothStatus),
    NetRefreshed(NetworkStatus),
    ExplorerToast(String),
    ExplorerJobProgress { label: String, progress: f32 },
    ExplorerJobDone { message: String, undo: Option<ExplorerUndoOp>, reload: bool },
    ExplorerThumbReady { path: PathBuf, pixmap: Option<tiny_skia::Pixmap> },
    ExplorerPreviewReady(PreviewData),
    ExplorerDirSizeReady { path: PathBuf, bytes: u64, files: usize, dirs: usize },
    ExplorerDeviceMounted(Result<PathBuf, String>),
    ExplorerDeviceUnmounted(Result<String, String>),
    ExplorerFsChanged(PathBuf),
}

fn form_field_count(form: FormKind) -> usize {
    match form {
        FormKind::None => 0,
        FormKind::AddWallet => 3,
        FormKind::AddTransaction => 4,
        FormKind::AddBudget => 3,
        FormKind::AddHabit => 3,
        FormKind::AddAlarm => 4,
        FormKind::AddSchedule => 5,
        FormKind::AddAiAccount => 4,
        FormKind::PairManual => 3,
        FormKind::BackupExport => 1,
        FormKind::BackupImport => 2,
    }
}

fn append_clipboard_sanitized(target: &mut String, max_len: usize) -> bool {
    let Some(clip) = linux_sys::clipboard_get_text() else {
        return false;
    };
    let mut changed = false;
    for ch in clip.trim().chars() {
        if ch == '\r' || ch == '\n' || ch.is_control() {
            continue;
        }
        if target.len() + ch.len_utf8() > max_len {
            break;
        }
        target.push(ch);
        changed = true;
    }
    changed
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

    if standalone_explorer.is_none() {
        linux_kwin::start_kwin_active_window_tracker();
    }

    let (poll_tx, poll_rx) = mpsc::channel::<LinuxPollSnapshot>();
    let poll_exit = core.force_exit.clone();
    let is_standalone_poll = standalone_explorer.is_some();
    let _ = std::thread::Builder::new()
        .name("awaken-linux-poll".into())
        .spawn(move || {
            let mut tick: u32 = 0;
            while !poll_exit.load(Ordering::Relaxed) {
                let windows = if is_standalone_poll {
                    Vec::new()
                } else {
                    enumerate_taskbar_windows(&[])
                };
                let media = if is_standalone_poll {
                    MediaSnapshot::default()
                } else {
                    linux_sys::poll_media_snapshot()
                };
                let audio_outputs = if is_standalone_poll {
                    Vec::new()
                } else {
                    linux_sys::list_audio_outputs()
                };
                let virtual_desktops = if is_standalone_poll {
                    Vec::new()
                } else {
                    linux_kwin::list_virtual_desktops()
                };
                let slow_poll = !is_standalone_poll && (tick % 3 == 0);
                let sni_items = if slow_poll {
                    Some(linux_kwin::list_sni_items())
                } else {
                    None
                };
                let network = if slow_poll {
                    Some(linux_kwin::poll_network_status())
                } else {
                    None
                };
                let bt = if slow_poll {
                    Some(linux_kwin::poll_bluetooth_status())
                } else {
                    None
                };
                let brightness_pct = if slow_poll {
                    linux_kwin::get_brightness_pct()
                } else {
                    None
                };
                tick = tick.wrapping_add(1);
                if poll_tx
                    .send(LinuxPollSnapshot {
                        windows,
                        media,
                        audio_outputs,
                        virtual_desktops,
                        sni_items,
                        network,
                        bt,
                        brightness_pct,
                    })
                    .is_err()
                {
                    break;
                }
                for _ in 0..10 {
                    if poll_exit.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        });

    let (console_async_tx, console_async_rx) = mpsc::channel::<WaylandAsyncMsg>();

    let settings = core.settings();
    let apps = scan_start_menu_apps();
    let is_standalone = standalone_explorer.is_some();

    let (initial_exp_dir, initial_exp_select) = match standalone_explorer.as_ref() {
        Some(p) => explorer_ops::resolve_explorer_arg(&p.to_string_lossy()),
        None => (default_start_dir(), None),
    };
    let mut explorer_vm = ExplorerViewModel::new(initial_exp_dir, settings.theme_mode != "light");
    explorer_vm.show_hidden = settings.explorer_show_hidden;
    explorer_vm.favorites = settings
        .explorer_favorites
        .iter()
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .collect();
    if let Some(sel) = initial_exp_select {
        explorer_vm.current_mut().selected.insert(sel);
    }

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
        last_click: None,
        render_buf: Vec::new(),
        dirty: true,
        cmd_rx,
        poll_rx,
        console_async_tx,
        console_async_rx,
        cpu_sampler: CpuSampler::default(),
        cached_sys_stats: SystemStats::default(),
        last_poll: Instant::now() - Duration::from_secs(10),
        last_frame: Instant::now(),
        apps,

        // Island
        island_surface: None,
        island_configured: false,
        island_visible: !is_standalone,
        island_scale: 1,
        island_w: 360,
        island_h: 56,
        island_vm: IslandViewModel::new(settings.clone()),
        island_renderer: IslandRenderer::new(),
        island_hits: Vec::new(),

        // Taskbar
        taskbar_surface: None,
        taskbar_configured: false,
        taskbar_visible: !is_standalone && settings.custom_taskbar_enabled,
        taskbar_scale: 1,
        taskbar_w: 1920,
        taskbar_h: settings.taskbar_height.clamp(36, 72) as i32,
        taskbar_vm: TaskbarViewModel::default(),
        taskbar_renderer: TaskbarRenderer::new(),
        taskbar_hits: Vec::new(),

        // Taskbar Popup Menu
        tb_popup_surface: None,
        tb_popup_configured: false,
        tb_popup_kind: None,
        tb_popup_w: 280,
        tb_popup_h: 160,
        tb_popup_renderer: TaskbarPopupRenderer::new(),
        tb_popup_hits: Vec::new(),

        // Quick Settings Popup
        qs_surface: None,
        qs_configured: false,
        qs_w: 340,
        qs_h: 280,
        qs_vm: QuickSettingsVm::default(),
        qs_renderer: QuickSettingsRenderer::new(),
        qs_hits: Vec::new(),

        // Calendar Popup
        cal_surface: None,
        cal_configured: false,
        cal_w: CALENDAR_W as i32,
        cal_h: CALENDAR_H as i32,
        cal_vm: CalendarVm::default(),
        cal_renderer: CalendarRenderer::new(),
        cal_hits: Vec::new(),

        // Launcher
        launcher_surface: None,
        launcher_configured: false,
        launcher_scale: 1,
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
        start_scale: 1,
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
        console_scale: 1,
        console_w: DEFAULT_CONSOLE_W as i32,
        console_h: DEFAULT_CONSOLE_H as i32,
        console_vm: ConsoleVm::new(settings.clone()),
        console_renderer: ConsoleRenderer::new(),
        console_hits: Vec::new(),

        // Explorer
        explorer_window: None,
        explorer_configured: false,
        explorer_scale: 1,
        explorer_w: DEFAULT_EXPLORER_W as i32,
        explorer_h: DEFAULT_EXPLORER_H as i32,
        explorer_vm,
        explorer_renderer: ExplorerRenderer::new(),
        explorer_hits: Vec::new(),
        explorer_undo: Vec::new(),
        explorer_watcher: None,
        explorer_watched_dirs: Vec::new(),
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

        // Drain background poller snapshots (non-blocking)
        let mut latest_poll: Option<LinuxPollSnapshot> = None;
        while let Ok(p) = state.poll_rx.try_recv() {
            latest_poll = Some(p);
        }
        if let Some(p) = latest_poll {
            let s = state.core.settings();
            state.taskbar_vm.items = group_taskbar_items(&s.taskbar_pinned_apps, &p.windows);
            state.taskbar_vm.virtual_desktops = p.virtual_desktops;
            if let Some(sni) = p.sni_items {
                state.taskbar_vm.sni_items = sni;
            }
            if let Some(net) = p.network {
                state.taskbar_vm.network = net.clone();
                state.qs_vm.network = net;
            }
            if let Some(bt) = p.bt {
                state.taskbar_vm.bt_powered = bt.powered;
                state.taskbar_vm.bt_connected_name = bt.connected_name.clone();
                state.qs_vm.bt = bt;
            }
            if let Some(bp) = p.brightness_pct {
                state.taskbar_vm.brightness_pct = Some(bp);
                state.qs_vm.brightness_pct = Some(bp);
            }
            state.qs_vm.audio_outputs = p.audio_outputs.clone();
            state.island_vm.media = p.media;
            state.island_vm.audio_devices = p.audio_outputs;
            state.dirty = true;
        }

        // Drain async UI messages (Console + Island + Taskbar + Explorer)
        let mut async_msgs = Vec::new();
        while let Ok(m) = state.console_async_rx.try_recv() {
            async_msgs.push(m);
        }
        if !async_msgs.is_empty() {
            let mut need_console_refresh = false;
            for msg in async_msgs {
                match msg {
                    WaylandAsyncMsg::Toast(t) => {
                        state.console_vm.toast = Some(t);
                        need_console_refresh = true;
                    }
                    WaylandAsyncMsg::Discovered(peers) => {
                        state.console_vm.discovered = peers;
                        need_console_refresh = true;
                    }
                    WaylandAsyncMsg::PingResult(res) => {
                        state.island_vm.ping_busy = false;
                        state.island_vm.ping_ms = Some(res);
                    }
                    WaylandAsyncMsg::AudioOutputs(devs) => {
                        state.island_vm.audio_devices = devs.clone();
                        state.qs_vm.audio_outputs = devs;
                    }
                    WaylandAsyncMsg::WifiScanned(list) => {
                        state.qs_vm.wifi_list = list;
                        state.resize_quick_settings_if_open();
                    }
                    WaylandAsyncMsg::BtRefreshed(bt) => {
                        state.taskbar_vm.bt_powered = bt.powered;
                        state.taskbar_vm.bt_connected_name = bt.connected_name.clone();
                        state.qs_vm.bt = bt;
                        state.resize_quick_settings_if_open();
                    }
                    WaylandAsyncMsg::NetRefreshed(net) => {
                        state.taskbar_vm.network = net.clone();
                        state.qs_vm.network = net;
                    }
                    WaylandAsyncMsg::ExplorerToast(t) => {
                        state.explorer_vm.toast = Some(t);
                    }
                    WaylandAsyncMsg::ExplorerJobProgress { label, progress } => {
                        state.explorer_vm.job_banner = Some(ExplorerJobBanner { label, progress });
                    }
                    WaylandAsyncMsg::ExplorerJobDone { message, undo, reload } => {
                        state.explorer_vm.job_banner = None;
                        state.explorer_vm.toast = Some(message);
                        if let Some(u) = undo {
                            state.explorer_undo.push(u);
                            if state.explorer_undo.len() > 25 {
                                state.explorer_undo.remove(0);
                            }
                        }
                        if reload {
                            state.refresh_explorer_sidebar();
                            state.reload_current_explorer_tab();
                        }
                    }
                    WaylandAsyncMsg::ExplorerThumbReady { path, pixmap } => {
                        state.explorer_renderer.thumbnails.insert(path, pixmap);
                    }
                    WaylandAsyncMsg::ExplorerPreviewReady(pd) => {
                        state.explorer_vm.preview_data = Some(pd);
                    }
                    WaylandAsyncMsg::ExplorerDirSizeReady { path, bytes, files, dirs } => {
                        if let ExplorerModal::Properties(ref mut props) = state.explorer_vm.modal {
                            if props.path == path {
                                props.size_bytes = bytes;
                                props.dir_items = Some((files, dirs));
                                props.calculating_size = false;
                            }
                        }
                    }
                    WaylandAsyncMsg::ExplorerDeviceMounted(res) => {
                        match res {
                            Ok(mp) => {
                                state.refresh_explorer_sidebar();
                                state.explorer_vm.toast = Some(format!("Mounted: {}", mp.display()));
                                state.navigate_explorer(mp, true);
                            }
                            Err(e) => {
                                state.explorer_vm.toast = Some(e);
                            }
                        }
                    }
                    WaylandAsyncMsg::ExplorerDeviceUnmounted(res) => {
                        state.refresh_explorer_sidebar();
                        state.explorer_vm.toast = Some(match res {
                            Ok(m) => m,
                            Err(e) => e,
                        });
                    }
                    WaylandAsyncMsg::ExplorerFsChanged(dir) => {
                        if state.explorer_window.is_some()
                            && state.explorer_vm.current().active_pane().path == dir
                        {
                            state.reload_current_explorer_tab();
                        }
                    }
                }
            }
            if need_console_refresh {
                state.refresh_console();
            }
            state.dirty = true;
        }

        // Periodic telemetry & clock refresh (~1s, no blocking subprocess calls)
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

    if !is_standalone {
        linux_kwin::stop_kwin_active_window_tracker();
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
    last_click: Option<(SurfaceRole, Instant, (f32, f32))>,
    render_buf: Vec<u8>,
    dirty: bool,
    cmd_rx: Receiver<String>,
    poll_rx: Receiver<LinuxPollSnapshot>,
    console_async_tx: Sender<WaylandAsyncMsg>,
    console_async_rx: Receiver<WaylandAsyncMsg>,
    cpu_sampler: CpuSampler,
    cached_sys_stats: SystemStats,
    last_poll: Instant,
    last_frame: Instant,
    apps: Vec<StartAppEntry>,

    island_surface: Option<LayerSurface>,
    island_configured: bool,
    island_visible: bool,
    island_scale: i32,
    island_w: i32,
    island_h: i32,
    island_vm: IslandViewModel,
    island_renderer: IslandRenderer,
    island_hits: Vec<HitRect>,

    taskbar_surface: Option<LayerSurface>,
    taskbar_configured: bool,
    taskbar_visible: bool,
    taskbar_scale: i32,
    taskbar_w: i32,
    taskbar_h: i32,
    taskbar_vm: TaskbarViewModel,
    taskbar_renderer: TaskbarRenderer,
    taskbar_hits: Vec<TaskbarHit>,

    tb_popup_surface: Option<LayerSurface>,
    tb_popup_configured: bool,
    tb_popup_kind: Option<TaskbarMenuKind>,
    tb_popup_w: i32,
    tb_popup_h: i32,
    tb_popup_renderer: TaskbarPopupRenderer,
    tb_popup_hits: Vec<PopupHit<TaskbarPopupAction>>,

    qs_surface: Option<LayerSurface>,
    qs_configured: bool,
    qs_w: i32,
    qs_h: i32,
    qs_vm: QuickSettingsVm,
    qs_renderer: QuickSettingsRenderer,
    qs_hits: Vec<PopupHit<QuickSettingsAction>>,

    cal_surface: Option<LayerSurface>,
    cal_configured: bool,
    cal_w: i32,
    cal_h: i32,
    cal_vm: CalendarVm,
    cal_renderer: CalendarRenderer,
    cal_hits: Vec<PopupHit<CalendarAction>>,

    launcher_surface: Option<LayerSurface>,
    launcher_configured: bool,
    launcher_scale: i32,
    launcher_w: i32,
    launcher_h: i32,
    launcher_query: String,
    launcher_items: Vec<LauncherItem>,
    launcher_selected: usize,
    launcher_renderer: LauncherRenderer,
    launcher_hits: Vec<LauncherHit>,

    start_surface: Option<LayerSurface>,
    start_configured: bool,
    start_scale: i32,
    start_w: i32,
    start_h: i32,
    start_query: String,
    start_scroll_y: f32,
    start_confirm_power: Option<&'static str>,
    start_renderer: StartMenuRenderer,
    start_hits: Vec<StartMenuHit>,

    console_window: Option<Window>,
    console_configured: bool,
    console_scale: i32,
    console_w: i32,
    console_h: i32,
    console_vm: ConsoleVm,
    console_renderer: ConsoleRenderer,
    console_hits: Vec<ConsoleHit>,

    explorer_window: Option<Window>,
    explorer_configured: bool,
    explorer_scale: i32,
    explorer_w: i32,
    explorer_h: i32,
    explorer_vm: ExplorerViewModel,
    explorer_renderer: ExplorerRenderer,
    explorer_hits: Vec<ExplorerHit>,
    explorer_undo: Vec<ExplorerUndoOp>,
    explorer_watcher: Option<notify::RecommendedWatcher>,
    explorer_watched_dirs: Vec<PathBuf>,
}

impl AwakenWayland {
    fn role_for_surface(&self, surface: &wl_surface::WlSurface) -> Option<SurfaceRole> {
        if self
            .island_surface
            .as_ref()
            .is_some_and(|s| s.wl_surface() == surface)
        {
            Some(SurfaceRole::Island)
        } else if self
            .taskbar_surface
            .as_ref()
            .is_some_and(|s| s.wl_surface() == surface)
        {
            Some(SurfaceRole::Taskbar)
        } else if self
            .tb_popup_surface
            .as_ref()
            .is_some_and(|s| s.wl_surface() == surface)
        {
            Some(SurfaceRole::TaskbarPopup)
        } else if self
            .qs_surface
            .as_ref()
            .is_some_and(|s| s.wl_surface() == surface)
        {
            Some(SurfaceRole::QuickSettings)
        } else if self
            .cal_surface
            .as_ref()
            .is_some_and(|s| s.wl_surface() == surface)
        {
            Some(SurfaceRole::CalendarPopup)
        } else if self
            .launcher_surface
            .as_ref()
            .is_some_and(|s| s.wl_surface() == surface)
        {
            Some(SurfaceRole::Launcher)
        } else if self
            .start_surface
            .as_ref()
            .is_some_and(|s| s.wl_surface() == surface)
        {
            Some(SurfaceRole::StartMenu)
        } else if self
            .console_window
            .as_ref()
            .is_some_and(|w| w.wl_surface() == surface)
        {
            Some(SurfaceRole::Console)
        } else if self
            .explorer_window
            .as_ref()
            .is_some_and(|w| w.wl_surface() == surface)
        {
            Some(SurfaceRole::Explorer)
        } else {
            None
        }
    }

    fn is_double_click(&mut self, role: SurfaceRole, x: f32, y: f32) -> bool {
        let now = Instant::now();
        let is_dbl = if let Some((prev_role, prev_time, (px, py))) = self.last_click {
            prev_role == role
                && now.duration_since(prev_time) <= Duration::from_millis(400)
                && (x - px).hypot(y - py) <= 6.0
        } else {
            false
        };
        if is_dbl {
            self.last_click = None;
        } else {
            self.last_click = Some((role, now, (x, y)));
        }
        is_dbl
    }

    fn ensure_island_surface(&mut self) {
        if self.island_surface.is_some() || !self.island_visible {
            return;
        }
        let wl = self.compositor.create_surface(&self.qh);
        wl.set_buffer_scale(self.island_scale);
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
        wl.set_buffer_scale(self.taskbar_scale);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            wl,
            Layer::Top,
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

    fn close_taskbar_popups(&mut self) {
        self.tb_popup_surface = None;
        self.tb_popup_configured = false;
        self.tb_popup_kind = None;
        self.qs_surface = None;
        self.qs_configured = false;
        self.cal_surface = None;
        self.cal_configured = false;
    }

    fn open_taskbar_popup(&mut self, kind: TaskbarMenuKind, anchor_x: f32) {
        self.close_taskbar_popups();
        self.launcher_surface = None;
        self.start_surface = None;
        let (pw, ph) = TaskbarPopupRenderer::compute_size(&kind);
        self.tb_popup_w = pw.round() as i32;
        self.tb_popup_h = ph.round() as i32;
        self.tb_popup_kind = Some(kind);

        let left = (anchor_x - pw * 0.5)
            .clamp(8.0, (self.taskbar_w as f32 - pw - 8.0).max(8.0))
            .round() as i32;

        let wl = self.compositor.create_surface(&self.qh);
        wl.set_buffer_scale(self.taskbar_scale);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            wl,
            Layer::Overlay,
            Some("awaken-tb-popup"),
            None,
        );
        layer.set_anchor(Anchor::BOTTOM | Anchor::LEFT);
        layer.set_margin(0, 0, self.taskbar_h + 6, left);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
        layer.set_size(self.tb_popup_w as u32, self.tb_popup_h as u32);
        layer.commit();
        self.tb_popup_configured = false;
        self.tb_popup_surface = Some(layer);
        self.focused_role = Some(SurfaceRole::TaskbarPopup);
    }

    fn toggle_quick_settings(&mut self) {
        if self.qs_surface.is_some() {
            self.qs_surface = None;
            self.qs_configured = false;
            return;
        }
        self.close_taskbar_popups();
        self.launcher_surface = None;
        self.start_surface = None;
        self.qs_vm.is_dark = self.core.settings().theme_mode != "light";
        self.qs_vm.volume_pct = self.taskbar_vm.volume_pct;
        self.qs_vm.muted = self.taskbar_vm.muted;
        self.qs_vm.battery_pct = self.taskbar_vm.battery_pct;
        self.qs_vm.ac_plugged = self.taskbar_vm.ac_plugged;
        self.qs_vm.wifi_expanded = false;
        self.qs_vm.bt_expanded = false;
        self.qs_vm.audio_expanded = false;
        self.qs_vm.status_msg = None;

        let (pw, ph) = QuickSettingsRenderer::compute_size(&self.qs_vm);
        self.qs_w = pw.round() as i32;
        self.qs_h = ph.round() as i32;

        let wl = self.compositor.create_surface(&self.qh);
        wl.set_buffer_scale(self.taskbar_scale);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            wl,
            Layer::Overlay,
            Some("awaken-quick-settings"),
            None,
        );
        layer.set_anchor(Anchor::BOTTOM | Anchor::RIGHT);
        layer.set_margin(0, 8, self.taskbar_h + 6, 0);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
        layer.set_size(self.qs_w as u32, self.qs_h as u32);
        layer.commit();
        self.qs_configured = false;
        self.qs_surface = Some(layer);
        self.focused_role = Some(SurfaceRole::QuickSettings);

        let tx = self.console_async_tx.clone();
        let _ = std::thread::Builder::new()
            .name("awaken-qs-refresh".into())
            .spawn(move || {
                let _ = tx.send(WaylandAsyncMsg::NetRefreshed(linux_kwin::poll_network_status()));
                let _ = tx.send(WaylandAsyncMsg::BtRefreshed(linux_kwin::poll_bluetooth_status()));
                let _ = tx.send(WaylandAsyncMsg::AudioOutputs(linux_sys::list_audio_outputs()));
            });
    }

    fn resize_quick_settings_if_open(&mut self) {
        let (pw, ph) = QuickSettingsRenderer::compute_size(&self.qs_vm);
        self.qs_w = pw.round() as i32;
        self.qs_h = ph.round() as i32;
        if let Some(ref layer) = self.qs_surface {
            layer.set_size(self.qs_w as u32, self.qs_h as u32);
            layer.commit();
        }
    }

    fn toggle_calendar_popup(&mut self) {
        if self.cal_surface.is_some() {
            self.cal_surface = None;
            self.cal_configured = false;
            return;
        }
        self.close_taskbar_popups();
        self.launcher_surface = None;
        self.start_surface = None;
        let now = chrono::Local::now();
        use chrono::Datelike;
        self.cal_vm = CalendarVm::default();
        self.cal_vm.is_dark = self.core.settings().theme_mode != "light";
        if let Ok(snap) = self.core.snapshot() {
            let mut lines = Vec::new();
            let wd = now.weekday().number_from_monday() as i64;
            for sc in &snap.schedule_items {
                if sc.day_of_week == wd {
                    lines.push((sc.start_time.clone(), sc.title.clone()));
                }
            }
            for al in &snap.alarms {
                if al.enabled && lines.len() < 5 {
                    lines.push((al.time_hhmm.clone(), al.title.clone()));
                }
            }
            lines.sort_by(|a, b| a.0.cmp(&b.0));
            lines.truncate(3);
            self.cal_vm.agenda_lines = lines;
            self.cal_vm.marked_days.insert(now.day());
        }

        let wl = self.compositor.create_surface(&self.qh);
        wl.set_buffer_scale(self.taskbar_scale);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            wl,
            Layer::Overlay,
            Some("awaken-calendar"),
            None,
        );
        layer.set_anchor(Anchor::BOTTOM | Anchor::RIGHT);
        layer.set_margin(0, 8, self.taskbar_h + 6, 0);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
        layer.set_size(self.cal_w as u32, self.cal_h as u32);
        layer.commit();
        self.cal_configured = false;
        self.cal_surface = Some(layer);
        self.focused_role = Some(SurfaceRole::CalendarPopup);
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
        wl.set_buffer_scale(self.launcher_scale);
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
        wl.set_buffer_scale(self.start_scale);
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
            self.console_vm.scroll_target_y = 0.0;
            self.console_vm.scroll_spring.snap(0.0);
            self.console_vm.scroll_y = 0.0;
            self.console_vm.screen_time_hover_idx = None;
            self.console_vm.form = FormKind::None;
        }
        self.refresh_console();
        self.dirty = true;
        if self.console_window.is_some() {
            return;
        }
        let wl = self.compositor.create_surface(&self.qh);
        wl.set_buffer_scale(self.console_scale);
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
        self.refresh_explorer_sidebar();
        if let Some(p) = path {
            let (dir, select_file) = explorer_ops::resolve_explorer_arg(&p.to_string_lossy());
            let mut tab = ExplorerTab::new(dir);
            let _ = self.load_explorer_tab(&mut tab);
            if let Some(sel) = select_file {
                tab.selected.insert(sel);
            }
            self.explorer_vm.tabs.push(tab);
            self.explorer_vm.active_tab = self.explorer_vm.tabs.len() - 1;
            self.explorer_vm.address_input =
                self.explorer_vm.active_pane().path.to_string_lossy().to_string();
        } else {
            self.reload_current_explorer_tab();
        }
        self.sync_explorer_watcher();
        self.dirty = true;
        if self.explorer_window.is_some() {
            return;
        }
        let wl = self.compositor.create_surface(&self.qh);
        wl.set_buffer_scale(self.explorer_scale);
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

    fn refresh_explorer_sidebar(&mut self) {
        let s = self.core.settings();
        self.explorer_vm.quick_access = list_quick_access();
        self.explorer_vm.devices = explorer_ops::list_block_devices();
        self.explorer_vm.drives = list_drives();
        self.explorer_vm.trash_count = explorer_ops::trash_item_count();
        self.explorer_vm.favorites = s
            .explorer_favorites
            .iter()
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .collect();
        self.explorer_vm.show_hidden = s.explorer_show_hidden;
        self.explorer_vm.is_dark = s.theme_mode != "light";
    }

    fn sync_explorer_watcher(&mut self) {
        use notify::{RecommendedWatcher, RecursiveMode, Watcher};
        let mut desired: Vec<PathBuf> = Vec::new();
        let tab = self.explorer_vm.current();
        if tab.path.is_dir() {
            desired.push(tab.path.clone());
        }
        if let Some(ref right) = tab.split_pane {
            if right.path.is_dir() && !desired.contains(&right.path) {
                desired.push(right.path.clone());
            }
        }
        if desired == self.explorer_watched_dirs {
            return;
        }
        self.explorer_watcher = None;
        self.explorer_watched_dirs.clear();
        if desired.is_empty() {
            return;
        }
        let tx = self.console_async_tx.clone();
        let last_fire = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(5)));
        if let Ok(mut watcher) = RecommendedWatcher::new(
            move |res: Result<notify::Event, notify::Error>| {
                if let Ok(ev) = res {
                    if let Ok(mut lf) = last_fire.lock() {
                        if lf.elapsed() < Duration::from_millis(250) {
                            return;
                        }
                        *lf = Instant::now();
                    }
                    if let Some(parent) = ev.paths.first().and_then(|p| p.parent()) {
                        let _ = tx.send(WaylandAsyncMsg::ExplorerFsChanged(parent.to_path_buf()));
                    }
                }
            },
            notify::Config::default(),
        ) {
            for d in &desired {
                let _ = watcher.watch(d, RecursiveMode::NonRecursive);
            }
            self.explorer_watcher = Some(watcher);
            self.explorer_watched_dirs = desired;
        }
    }

    fn queue_visible_thumbnails(&mut self) {
        if self.explorer_vm.view_mode != ExplorerViewMode::Grid {
            return;
        }
        let entries = self.explorer_vm.active_pane().visible_entries.clone();
        let mut queued = 0usize;
        for e in entries.into_iter().take(60) {
            if e.is_dir || !explorer_ops::is_thumbnail_image(&e.path) {
                continue;
            }
            if self.explorer_renderer.thumbnails.contains(&e.path) {
                continue;
            }
            self.explorer_renderer.thumbnails.insert(e.path.clone(), None);
            let tx = self.console_async_tx.clone();
            let p = e.path;
            let _ = std::thread::Builder::new()
                .name("awaken-thumb".into())
                .spawn(move || {
                    let pm = explorer_ops::generate_image_thumbnail(&p, 96);
                    let _ = tx.send(WaylandAsyncMsg::ExplorerThumbReady { path: p, pixmap: pm });
                });
            queued += 1;
            if queued >= 16 {
                break;
            }
        }
    }

    fn load_preview_for_selected(&mut self) {
        if !self.explorer_vm.show_preview_panel {
            return;
        }
        let Some(path) = self.explorer_vm.active_pane().selected.iter().next().cloned() else {
            self.explorer_vm.preview_data = None;
            return;
        };
        if explorer_ops::is_trash_path(&path) || explorer_fs::parse_virtual_zip_path(&path).is_some() {
            self.explorer_vm.preview_data = None;
            return;
        }
        let tx = self.console_async_tx.clone();
        let _ = std::thread::Builder::new()
            .name("awaken-preview".into())
            .spawn(move || {
                let Ok(props) = explorer_ops::read_file_properties(&path) else {
                    return;
                };
                let image = if !props.is_dir && explorer_ops::is_thumbnail_image(&path) {
                    explorer_ops::generate_image_thumbnail(&path, 220)
                } else {
                    None
                };
                let text_lines = if !props.is_dir && image.is_none() {
                    explorer_ops::read_text_preview(&path, 4096, 16).unwrap_or_default()
                } else {
                    Vec::new()
                };
                let _ = tx.send(WaylandAsyncMsg::ExplorerPreviewReady(PreviewData {
                    path,
                    image,
                    text_lines,
                    mime_type: props.mime_type,
                    unix_mode: props.unix_mode,
                    modified_label: props.modified_label,
                    size_bytes: props.size_bytes,
                    is_dir: props.is_dir,
                }));
            });
    }

    fn load_explorer_tab(&self, tab: &mut ExplorerTab) -> Result<(), String> {
        tab.trash_info.clear();
        if explorer_ops::is_trash_path(&tab.path) {
            let items = explorer_ops::list_trash_entries();
            let mut entries = Vec::with_capacity(items.len());
            for ti in items {
                tab.trash_info.insert(
                    ti.entry.path.clone(),
                    (ti.trash_name, ti.deletion_date, ti.original_path),
                );
                entries.push(ti.entry);
            }
            tab.error_msg = None;
            tab.all_entries = entries;
            tab.is_recursive_results = false;
            tab.apply_filter_and_sort();
            return Ok(());
        }
        let res = if let Some(vz) = explorer_fs::parse_virtual_zip_path(&tab.path) {
            explorer_fs::read_zip_directory(&vz.archive, &vz.inner_dir)
        } else {
            explorer_fs::read_directory(&tab.path, self.explorer_vm.show_hidden)
        };
        match res {
            Ok(entries) => {
                tab.error_msg = None;
                tab.all_entries = entries;
                tab.is_recursive_results = false;
                tab.apply_filter_and_sort();
                Ok(())
            }
            Err(e) => {
                tab.error_msg = Some(e.clone());
                tab.all_entries.clear();
                tab.visible_entries.clear();
                Err(e)
            }
        }
    }

    fn reload_current_explorer_tab(&mut self) {
        let show_hidden = self.explorer_vm.show_hidden;
        let path = self.explorer_vm.active_pane().path.clone();
        let pane = self.explorer_vm.active_pane_mut();
        pane.trash_info.clear();
        if explorer_ops::is_trash_path(&path) {
            let items = explorer_ops::list_trash_entries();
            let mut entries = Vec::with_capacity(items.len());
            for ti in items {
                pane.trash_info.insert(
                    ti.entry.path.clone(),
                    (ti.trash_name, ti.deletion_date, ti.original_path),
                );
                entries.push(ti.entry);
            }
            pane.error_msg = None;
            pane.all_entries = entries;
            pane.is_recursive_results = false;
            pane.apply_filter_and_sort();
        } else {
            let res = if let Some(vz) = explorer_fs::parse_virtual_zip_path(&path) {
                explorer_fs::read_zip_directory(&vz.archive, &vz.inner_dir)
            } else {
                explorer_fs::read_directory(&path, show_hidden)
            };
            match res {
                Ok(entries) => {
                    pane.error_msg = None;
                    pane.all_entries = entries;
                    pane.is_recursive_results = false;
                    pane.apply_filter_and_sort();
                }
                Err(e) => {
                    pane.error_msg = Some(e);
                    pane.all_entries.clear();
                    pane.visible_entries.clear();
                }
            }
        }
        self.explorer_vm.trash_count = explorer_ops::trash_item_count();
        self.explorer_vm.address_input = path.to_string_lossy().to_string();
        self.queue_visible_thumbnails();
        self.sync_explorer_watcher();
        self.dirty = true;
    }

    fn navigate_explorer(&mut self, path: PathBuf, push_history: bool) {
        let valid_target = explorer_ops::is_trash_path(&path)
            || explorer_fs::parse_virtual_zip_path(&path).is_some()
            || path.is_dir();
        if !valid_target {
            self.explorer_vm.toast = Some("Folder tidak ditemukan".into());
            self.dirty = true;
            return;
        }
        {
            let tab = self.explorer_vm.active_pane_mut();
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
                    tab.history.push(path.clone());
                    tab.hist_idx = tab.history.len() - 1;
                }
            }
        }
        self.explorer_vm.context_menu = None;
        self.explorer_vm.focus = FocusTarget::List;
        self.explorer_vm.address_input = path.to_string_lossy().to_string();
        self.reload_current_explorer_tab();
    }

    fn explorer_max_scroll(&self) -> f32 {
        let pane = self.explorer_vm.active_pane();
        let list_h = (self.explorer_h as f32 - TAB_BAR_H - TOOLBAR_H - STATUS_H
            - if self.explorer_vm.view_mode == ExplorerViewMode::Details { HEADER_H } else { 8.0 })
            .max(32.0);
        if self.explorer_vm.view_mode == ExplorerViewMode::Grid {
            let preview_w = if self.explorer_vm.show_preview_panel { 260.0 } else { 0.0 };
            let avail_w = (self.explorer_w as f32 - 233.0 - preview_w)
                / if self.explorer_vm.current().split_pane.is_some() { 2.0 } else { 1.0 };
            let cols = (((avail_w - 20.0 + GRID_GAP) / (112.0 + GRID_GAP)).floor() as usize).max(1);
            let rows = (pane.visible_entries.len() + cols - 1) / cols;
            (rows as f32 * (GRID_TILE_H + GRID_GAP) - list_h).max(0.0)
        } else {
            let content_h = pane.visible_entries.len() as f32 * ROW_H;
            (content_h - list_h).max(0.0)
        }
    }

    fn start_explorer_paste_job(
        &mut self,
        sources: Vec<PathBuf>,
        dest_dir: PathBuf,
        mode: ClipboardMode,
        policy: ConflictPolicy,
    ) {
        let tx = self.console_async_tx.clone();
        let label_prefix = if mode == ClipboardMode::Copy { "Menyalin" } else { "Memindahkan" };
        let _ = std::thread::Builder::new()
            .name("awaken-fs-job".into())
            .spawn(move || {
                let res = explorer_ops::paste_paths(&sources, &dest_dir, mode, policy, |prog, name| {
                    let _ = tx.send(WaylandAsyncMsg::ExplorerJobProgress {
                        label: format!("{label_prefix}: {name}"),
                        progress: prog,
                    });
                });
                match res {
                    Ok((n, undo)) => {
                        let _ = tx.send(WaylandAsyncMsg::ExplorerJobDone {
                            message: format!("{n} item selesai ({label_prefix})"),
                            undo,
                            reload: true,
                        });
                    }
                    Err(e) => {
                        let _ = tx.send(WaylandAsyncMsg::ExplorerJobDone {
                            message: e,
                            undo: None,
                            reload: true,
                        });
                    }
                }
            });
    }

    fn trigger_explorer_paste(&mut self) {
        let dest = self.explorer_vm.active_pane().path.clone();
        if explorer_ops::is_trash_path(&dest) || explorer_fs::parse_virtual_zip_path(&dest).is_some() {
            self.explorer_vm.toast = Some("Tidak dapat menempel di lokasi ini".into());
            return;
        }
        let Some(cb) = self.explorer_vm.clipboard.clone() else {
            self.explorer_vm.toast = Some("Clipboard berkas kosong".into());
            return;
        };
        if let Some(conflict) = explorer_ops::find_first_conflict(&cb.paths, &dest) {
            self.explorer_vm.modal = ExplorerModal::ConflictPrompt {
                sources: cb.paths,
                dest_dir: dest,
                mode: cb.mode,
                conflict_name: conflict,
            };
            return;
        }
        if cb.mode == ClipboardMode::Cut {
            self.explorer_vm.clipboard = None;
        }
        self.start_explorer_paste_job(cb.paths, dest, cb.mode, ConflictPolicy::AutoRename);
    }

    fn open_explorer_properties(&mut self) {
        let target = self
            .explorer_vm
            .active_pane()
            .selected
            .iter()
            .next()
            .cloned()
            .unwrap_or_else(|| self.explorer_vm.active_pane().path.clone());
        if explorer_ops::is_trash_path(&target) || explorer_fs::parse_virtual_zip_path(&target).is_some() {
            self.explorer_vm.toast = Some("Properti tidak tersedia untuk lokasi virtual".into());
            return;
        }
        match explorer_ops::read_file_properties(&target) {
            Ok(props) => {
                let is_dir = props.is_dir;
                let p_clone = props.path.clone();
                self.explorer_vm.modal = ExplorerModal::Properties(props);
                if is_dir {
                    let tx = self.console_async_tx.clone();
                    let _ = std::thread::Builder::new()
                        .name("awaken-dir-size".into())
                        .spawn(move || {
                            let (bytes, files, dirs) = explorer_ops::compute_dir_stats(&p_clone);
                            let _ = tx.send(WaylandAsyncMsg::ExplorerDirSizeReady {
                                path: p_clone,
                                bytes,
                                files,
                                dirs,
                            });
                        });
                }
            }
            Err(e) => {
                self.explorer_vm.toast = Some(e);
            }
        }
    }

    fn build_explorer_context_menu(&mut self, x: f32, y: f32, target: Option<PathBuf>) {
        let in_trash = explorer_ops::is_trash_path(&self.explorer_vm.active_pane().path);
        let in_zip = explorer_fs::parse_virtual_zip_path(&self.explorer_vm.active_pane().path).is_some();
        let has_other_pane = self.explorer_vm.current().inactive_pane_path().is_some();
        let has_clip = self.explorer_vm.clipboard.is_some();

        self.explorer_vm.open_with_submenu.clear();
        let mut items = Vec::new();
        if in_trash {
            if target.is_some() {
                items.push(ContextMenuItem { label: "Pulihkan".into(), cmd: Some(ContextMenuCommand::TrashRestore), shortcut: "", danger: false });
                items.push(ContextMenuItem { label: "Hapus Permanen".into(), cmd: Some(ContextMenuCommand::TrashDeletePermanent), shortcut: "", danger: true });
                items.push(ContextMenuItem { label: String::new(), cmd: None, shortcut: "", danger: false });
            }
            items.push(ContextMenuItem { label: "Kosongkan Tempat Sampah".into(), cmd: Some(ContextMenuCommand::TrashEmpty), shortcut: "", danger: true });
        } else if let Some(ref p) = target {
            if !p.is_dir() && !in_zip {
                self.explorer_vm.open_with_submenu = explorer_ops::list_open_with_apps(p);
            }
            items.push(ContextMenuItem { label: "Buka".into(), cmd: Some(ContextMenuCommand::Open), shortcut: "Enter", danger: false });
            if p.is_dir() {
                items.push(ContextMenuItem { label: "Buka di Tab Baru".into(), cmd: Some(ContextMenuCommand::OpenInNewTab), shortcut: "", danger: false });
            }
            if !self.explorer_vm.open_with_submenu.is_empty() {
                items.push(ContextMenuItem { label: "Buka dengan…  ▸".into(), cmd: Some(ContextMenuCommand::ToggleOpenWith), shortcut: "", danger: false });
            }
            if !in_zip {
                items.push(ContextMenuItem { label: String::new(), cmd: None, shortcut: "", danger: false });
                items.push(ContextMenuItem { label: "Potong".into(), cmd: Some(ContextMenuCommand::Cut), shortcut: "Ctrl+X", danger: false });
                items.push(ContextMenuItem { label: "Salin".into(), cmd: Some(ContextMenuCommand::Copy), shortcut: "Ctrl+C", danger: false });
                items.push(ContextMenuItem { label: "Duplikat".into(), cmd: Some(ContextMenuCommand::Duplicate), shortcut: "Ctrl+D", danger: false });
                if has_other_pane {
                    items.push(ContextMenuItem { label: "Salin ke Panel Lain".into(), cmd: Some(ContextMenuCommand::CopyToOtherPane), shortcut: "F5", danger: false });
                    items.push(ContextMenuItem { label: "Pindah ke Panel Lain".into(), cmd: Some(ContextMenuCommand::MoveToOtherPane), shortcut: "F6", danger: false });
                }
                items.push(ContextMenuItem { label: "Ubah Nama".into(), cmd: Some(ContextMenuCommand::Rename), shortcut: "F2", danger: false });
                items.push(ContextMenuItem { label: "Salin Path".into(), cmd: Some(ContextMenuCommand::CopyPath), shortcut: "Ctrl+Shift+C", danger: false });
                items.push(ContextMenuItem { label: String::new(), cmd: None, shortcut: "", danger: false });
                if explorer_ops::is_supported_archive(p) {
                    items.push(ContextMenuItem { label: "Ekstrak di Sini".into(), cmd: Some(ContextMenuCommand::ExtractArchive), shortcut: "", danger: false });
                }
                items.push(ContextMenuItem { label: "Kompres ke ZIP".into(), cmd: Some(ContextMenuCommand::CompressZip), shortcut: "", danger: false });
                items.push(ContextMenuItem { label: "Kompres ke tar.gz".into(), cmd: Some(ContextMenuCommand::CompressTarGz), shortcut: "", danger: false });
                if p.is_dir() {
                    let is_fav = self.explorer_vm.favorites.contains(p);
                    items.push(ContextMenuItem {
                        label: if is_fav { "Hapus dari Favorit".into() } else { "Sematkan ke Favorit".into() },
                        cmd: Some(ContextMenuCommand::ToggleFavorite),
                        shortcut: "",
                        danger: false,
                    });
                }
                items.push(ContextMenuItem { label: String::new(), cmd: None, shortcut: "", danger: false });
                items.push(ContextMenuItem { label: "Pindah ke Trash".into(), cmd: Some(ContextMenuCommand::MoveToTrash), shortcut: "Del", danger: false });
                items.push(ContextMenuItem { label: "Hapus Permanen".into(), cmd: Some(ContextMenuCommand::DeletePermanent), shortcut: "Shift+Del", danger: true });
                items.push(ContextMenuItem { label: String::new(), cmd: None, shortcut: "", danger: false });
                items.push(ContextMenuItem { label: "Properti & Izin".into(), cmd: Some(ContextMenuCommand::Properties), shortcut: "Alt+Enter", danger: false });
            }
        } else {
            if has_clip && !in_zip {
                items.push(ContextMenuItem { label: "Tempel di Sini".into(), cmd: Some(ContextMenuCommand::Paste), shortcut: "Ctrl+V", danger: false });
                items.push(ContextMenuItem { label: String::new(), cmd: None, shortcut: "", danger: false });
            }
            if !in_zip {
                items.push(ContextMenuItem { label: "Folder Baru".into(), cmd: Some(ContextMenuCommand::NewFolder), shortcut: "Ctrl+Shift+N", danger: false });
                items.push(ContextMenuItem { label: "Berkas Baru".into(), cmd: Some(ContextMenuCommand::NewFile), shortcut: "Ctrl+Alt+N", danger: false });
                items.push(ContextMenuItem { label: String::new(), cmd: None, shortcut: "", danger: false });
            }
            items.push(ContextMenuItem { label: "Buka di Terminal".into(), cmd: Some(ContextMenuCommand::OpenTerminal), shortcut: "F4", danger: false });
            items.push(ContextMenuItem { label: "Properti Folder".into(), cmd: Some(ContextMenuCommand::Properties), shortcut: "Alt+Enter", danger: false });
        }

        self.explorer_vm.context_menu = Some(ExplorerContextMenu {
            x,
            y,
            target_path: target,
            items,
            show_open_with: false,
        });
    }

    fn execute_context_command(&mut self, cmd: ContextMenuCommand) {
        let target = self
            .explorer_vm
            .context_menu
            .as_ref()
            .and_then(|m| m.target_path.clone());
        if cmd == ContextMenuCommand::ToggleOpenWith {
            if let Some(ref mut m) = self.explorer_vm.context_menu {
                m.show_open_with = !m.show_open_with;
            }
            return;
        }
        self.explorer_vm.context_menu = None;
        let selected: Vec<PathBuf> = self.explorer_vm.active_pane().selected.iter().cloned().collect();
        let active_paths = if !selected.is_empty() {
            selected
        } else {
            target.clone().into_iter().collect()
        };
        match cmd {
            ContextMenuCommand::Open => {
                if let Some(p) = target {
                    if let Some(entry) = self.explorer_vm.active_pane().visible_entries.iter().find(|e| e.path == p).cloned() {
                        self.open_explorer_entry(entry);
                    }
                }
            }
            ContextMenuCommand::OpenInNewTab => {
                if let Some(p) = target {
                    self.open_explorer_surface(Some(p));
                }
            }
            ContextMenuCommand::Copy => {
                if !active_paths.is_empty() {
                    explorer_ops::sync_uris_to_wayland_clipboard(&active_paths);
                    self.explorer_vm.toast = Some(format!("{} item disalin", active_paths.len()));
                    self.explorer_vm.clipboard = Some(FileClipboard { mode: ClipboardMode::Copy, paths: active_paths });
                }
            }
            ContextMenuCommand::Cut => {
                if !active_paths.is_empty() {
                    self.explorer_vm.toast = Some(format!("{} item dipotong", active_paths.len()));
                    self.explorer_vm.clipboard = Some(FileClipboard { mode: ClipboardMode::Cut, paths: active_paths });
                }
            }
            ContextMenuCommand::Paste => self.trigger_explorer_paste(),
            ContextMenuCommand::Duplicate => {
                if let Ok(created) = explorer_ops::duplicate_paths(&active_paths) {
                    self.explorer_vm.toast = Some(format!("{} item diduplikasi", created.len()));
                    self.reload_current_explorer_tab();
                }
            }
            ContextMenuCommand::Rename => self.open_explorer_rename_selected(),
            ContextMenuCommand::CopyPath => {
                if let Some(p) = active_paths.first() {
                    if linux_sys::clipboard_set_text(&p.to_string_lossy()) {
                        self.explorer_vm.toast = Some("Path disalin".into());
                    }
                }
            }
            ContextMenuCommand::MoveToTrash => self.delete_explorer_selected(),
            ContextMenuCommand::DeletePermanent => {
                if !active_paths.is_empty() {
                    self.explorer_vm.modal = ExplorerModal::ConfirmPermanentDelete(active_paths);
                }
            }
            ContextMenuCommand::CompressZip | ContextMenuCommand::CompressTarGz => {
                let is_zip = cmd == ContextMenuCommand::CompressZip;
                let parent = self.explorer_vm.active_pane().path.clone();
                if let Some(first) = active_paths.first() {
                    let stem = first.file_stem().and_then(|s| s.to_str()).unwrap_or("arsip");
                    let ext = if is_zip { "zip" } else { "tar.gz" };
                    let out = explorer_ops::unique_dest_path(&parent, &format!("{stem}.{ext}"));
                    let tx = self.console_async_tx.clone();
                    let _ = std::thread::Builder::new()
                        .name("awaken-compress".into())
                        .spawn(move || {
                            let res = if is_zip {
                                explorer_ops::compress_to_zip(&active_paths, &out).map(|n| format!("ZIP dibuat ({n} berkas)"))
                            } else {
                                explorer_ops::compress_to_tar_gz(&active_paths, &out).map(|_| "tar.gz dibuat".to_string())
                            };
                            let msg = res.unwrap_or_else(|e| e);
                            let _ = tx.send(WaylandAsyncMsg::ExplorerJobDone { message: msg, undo: None, reload: true });
                        });
                }
            }
            ContextMenuCommand::ExtractArchive => {
                if let Some(arc) = target {
                    let stem = arc.file_stem().and_then(|s| s.to_str()).unwrap_or("ekstrak").trim_end_matches(".tar");
                    let parent = arc.parent().map(PathBuf::from).unwrap_or_else(default_start_dir);
                    let dest = explorer_ops::unique_dest_path(&parent, stem);
                    let tx = self.console_async_tx.clone();
                    let _ = std::thread::Builder::new()
                        .name("awaken-extract".into())
                        .spawn(move || {
                            let msg = explorer_ops::extract_archive_any(&arc, &dest).unwrap_or_else(|e| e);
                            let _ = tx.send(WaylandAsyncMsg::ExplorerJobDone { message: msg, undo: None, reload: true });
                        });
                }
            }
            ContextMenuCommand::ToggleFavorite => {
                if let Some(p) = target {
                    if self.explorer_vm.favorites.contains(&p) {
                        self.explorer_vm.favorites.retain(|f| f != &p);
                        self.explorer_vm.toast = Some("Dihapus dari Favorit".into());
                    } else {
                        self.explorer_vm.favorites.push(p);
                        self.explorer_vm.toast = Some("Disematkan ke Favorit".into());
                    }
                    let favs: Vec<String> = self.explorer_vm.favorites.iter().map(|f| f.to_string_lossy().to_string()).collect();
                    let _ = self.core.update_settings(|s| s.explorer_favorites = favs);
                }
            }
            ContextMenuCommand::NewFolder => self.handle_explorer_action(ExplorerAction::OpenNewFolderModal, false, false),
            ContextMenuCommand::NewFile => self.handle_explorer_action(ExplorerAction::OpenNewFileModal, false, false),
            ContextMenuCommand::OpenTerminal => self.handle_explorer_action(ExplorerAction::OpenTerminalHere, false, false),
            ContextMenuCommand::Properties => self.open_explorer_properties(),
            ContextMenuCommand::TrashRestore => self.handle_explorer_action(ExplorerAction::TrashRestoreSelected, false, false),
            ContextMenuCommand::TrashDeletePermanent => {
                let names: Vec<String> = active_paths
                    .iter()
                    .filter_map(|p| self.explorer_vm.active_pane().trash_info.get(p).map(|t| t.0.clone()))
                    .collect();
                if let Ok(n) = explorer_ops::delete_trash_items_permanently(&names) {
                    self.explorer_vm.toast = Some(format!("{n} item dihapus permanen"));
                    self.reload_current_explorer_tab();
                }
            }
            ContextMenuCommand::TrashEmpty => self.handle_explorer_action(ExplorerAction::TrashEmptyPrompt, false, false),
            ContextMenuCommand::CopyToOtherPane => {
                if let Some(dest) = self.explorer_vm.current().inactive_pane_path() {
                    self.start_explorer_paste_job(active_paths, dest, ClipboardMode::Copy, ConflictPolicy::AutoRename);
                }
            }
            ContextMenuCommand::MoveToOtherPane => {
                if let Some(dest) = self.explorer_vm.current().inactive_pane_path() {
                    self.start_explorer_paste_job(active_paths, dest, ClipboardMode::Cut, ConflictPolicy::AutoRename);
                }
            }
            ContextMenuCommand::ToggleOpenWith => {}
        }
    }

    fn start_max_scroll(&self) -> f32 {
        let tokens: Vec<String> = self
            .start_query
            .split_whitespace()
            .map(|s| s.to_ascii_lowercase())
            .collect();
        let count = self
            .apps
            .iter()
            .filter(|a| tokens.iter().all(|t| a.name_lower.contains(t)))
            .count();
        let list_h = (START_H - START_LIST_Y - START_FOOTER_H - 4.0).max(START_ROW_H);
        (count as f32 * START_ROW_H - list_h).max(0.0)
    }

    fn apply_explorer_search_live(&mut self) {
        let query = self.explorer_vm.current().search_query.trim().to_string();
        let root = self.explorer_vm.current().path.clone();
        if query.len() >= 2 && self.core.file_index.covers_path(&root) {
            let hits = self.core.file_index.search_files(&query, Some(&root), 250);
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
            let tab = self.explorer_vm.current_mut();
            tab.searching_async = false;
            tab.is_recursive_results = true;
            tab.visible_entries = entries;
            tab.apply_filter_and_sort();
        } else {
            let tab = self.explorer_vm.current_mut();
            tab.searching_async = false;
            tab.is_recursive_results = false;
            tab.apply_filter_and_sort();
        }
    }

    fn open_explorer_rename_selected(&mut self) {
        if explorer_ops::is_trash_path(&self.explorer_vm.active_pane().path)
            || explorer_fs::parse_virtual_zip_path(&self.explorer_vm.active_pane().path).is_some()
        {
            self.explorer_vm.toast = Some("Tidak dapat mengubah nama di lokasi ini".into());
            self.dirty = true;
            return;
        }
        let target = self.explorer_vm.active_pane().selected.iter().next().cloned();
        if let Some(p) = target {
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            self.explorer_vm.modal = ExplorerModal::Rename(p);
            self.explorer_vm.modal_input = name;
            self.explorer_vm.modal_error = None;
            self.explorer_vm.focus = FocusTarget::ModalInput;
            self.dirty = true;
        }
    }

    fn delete_explorer_selected(&mut self) {
        if explorer_ops::is_trash_path(&self.explorer_vm.active_pane().path) {
            let names: Vec<String> = self
                .explorer_vm
                .active_pane()
                .selected
                .iter()
                .filter_map(|p| self.explorer_vm.active_pane().trash_info.get(p).map(|t| t.0.clone()))
                .collect();
            if !names.is_empty() {
                if let Ok(n) = explorer_ops::delete_trash_items_permanently(&names) {
                    self.explorer_vm.active_pane_mut().selected.clear();
                    self.explorer_vm.toast = Some(format!("{n} item dihapus permanen"));
                    self.reload_current_explorer_tab();
                }
            }
            return;
        }
        if explorer_fs::parse_virtual_zip_path(&self.explorer_vm.active_pane().path).is_some() {
            self.explorer_vm.toast = Some("Arsip ZIP bersifat baca-saja".into());
            self.dirty = true;
            return;
        }
        let paths: Vec<PathBuf> = self.explorer_vm.active_pane().selected.iter().cloned().collect();
        if paths.is_empty() {
            return;
        }
        match explorer_fs::move_to_recycle_bin(&paths) {
            Ok(()) => {
                self.explorer_vm.active_pane_mut().selected.clear();
                self.explorer_vm.active_pane_mut().primary_idx = None;
                self.explorer_vm.toast = Some("Dipindahkan ke Trash".into());
                self.reload_current_explorer_tab();
            }
            Err(e) => {
                self.explorer_vm.toast = Some(e);
                self.dirty = true;
            }
        }
    }

    fn handle_explorer_action(&mut self, act: ExplorerAction, ctrl_down: bool, is_dbl: bool) {
        match act {
            ExplorerAction::SelectTab(i) => {
                if i < self.explorer_vm.tabs.len() {
                    self.explorer_vm.active_tab = i;
                    self.explorer_vm.context_menu = None;
                    self.explorer_vm.address_input =
                        self.explorer_vm.active_pane().path.to_string_lossy().to_string();
                    self.queue_visible_thumbnails();
                    self.sync_explorer_watcher();
                }
            }
            ExplorerAction::CloseTab(i) => {
                if self.explorer_vm.tabs.len() > 1 && i < self.explorer_vm.tabs.len() {
                    self.explorer_vm.tabs.remove(i);
                    if self.explorer_vm.active_tab >= self.explorer_vm.tabs.len() {
                        self.explorer_vm.active_tab = self.explorer_vm.tabs.len() - 1;
                    }
                    self.explorer_vm.context_menu = None;
                    self.explorer_vm.address_input =
                        self.explorer_vm.active_pane().path.to_string_lossy().to_string();
                    self.sync_explorer_watcher();
                }
            }
            ExplorerAction::NewTab => {
                let p = self.explorer_vm.active_pane().path.clone();
                let mut t = ExplorerTab::new(p);
                let _ = self.load_explorer_tab(&mut t);
                self.explorer_vm.tabs.push(t);
                self.explorer_vm.active_tab = self.explorer_vm.tabs.len() - 1;
                self.explorer_vm.address_input =
                    self.explorer_vm.active_pane().path.to_string_lossy().to_string();
                self.sync_explorer_watcher();
            }
            ExplorerAction::Back => {
                let prev = {
                    let tab = self.explorer_vm.active_pane_mut();
                    if tab.can_back() {
                        tab.hist_idx -= 1;
                        Some(tab.history[tab.hist_idx].clone())
                    } else {
                        None
                    }
                };
                if let Some(p) = prev {
                    self.navigate_explorer(p, false);
                }
            }
            ExplorerAction::Forward => {
                let next = {
                    let tab = self.explorer_vm.active_pane_mut();
                    if tab.can_forward() {
                        tab.hist_idx += 1;
                        Some(tab.history[tab.hist_idx].clone())
                    } else {
                        None
                    }
                };
                if let Some(p) = next {
                    self.navigate_explorer(p, false);
                }
            }
            ExplorerAction::Up => {
                let cur_path = self.explorer_vm.active_pane().path.clone();
                if explorer_ops::is_trash_path(&cur_path) {
                    return;
                }
                if let Some(vz) = explorer_fs::parse_virtual_zip_path(&cur_path) {
                    if let Some((parent_inner, _)) = vz.inner_dir.rsplit_once('/') {
                        self.navigate_explorer(
                            explorer_fs::make_virtual_zip_path(&vz.archive, parent_inner),
                            true,
                        );
                    } else if !vz.inner_dir.is_empty() {
                        self.navigate_explorer(
                            explorer_fs::make_virtual_zip_path(&vz.archive, ""),
                            true,
                        );
                    } else if let Some(parent) = vz.archive.parent().map(PathBuf::from) {
                        self.navigate_explorer(parent, true);
                    }
                } else if let Some(parent) = cur_path.parent().map(PathBuf::from) {
                    self.navigate_explorer(parent, true);
                }
            }
            ExplorerAction::Refresh => {
                self.refresh_explorer_sidebar();
                self.reload_current_explorer_tab();
            }
            ExplorerAction::NavigatePath(p) => {
                self.navigate_explorer(p, true);
            }
            ExplorerAction::StartEditPath => {
                self.explorer_vm.focus = FocusTarget::AddressBar;
                self.explorer_vm.address_input =
                    self.explorer_vm.active_pane().path.to_string_lossy().to_string();
            }
            ExplorerAction::FocusSearch => {
                self.explorer_vm.focus = FocusTarget::SearchBar;
            }
            ExplorerAction::ToggleHidden => {
                self.explorer_vm.show_hidden = !self.explorer_vm.show_hidden;
                let val = self.explorer_vm.show_hidden;
                let _ = self.core.update_settings(|s| s.explorer_show_hidden = val);
                self.reload_current_explorer_tab();
            }
            ExplorerAction::ToggleViewMode => {
                self.explorer_vm.view_mode = match self.explorer_vm.view_mode {
                    ExplorerViewMode::Details => ExplorerViewMode::Grid,
                    ExplorerViewMode::Grid => ExplorerViewMode::Details,
                };
                self.explorer_vm.active_pane_mut().scroll_y = 0.0;
                self.queue_visible_thumbnails();
            }
            ExplorerAction::ToggleSplitView => {
                let p = self.explorer_vm.current().path.clone();
                if self.explorer_vm.current().split_pane.is_some() {
                    self.explorer_vm.current_mut().split_pane = None;
                    self.explorer_vm.current_mut().active_pane_right = false;
                } else {
                    let mut right = ExplorerTab::new(p);
                    let _ = self.load_explorer_tab(&mut right);
                    self.explorer_vm.current_mut().split_pane = Some(Box::new(right));
                }
                self.sync_explorer_watcher();
            }
            ExplorerAction::TogglePreviewPanel => {
                self.explorer_vm.show_preview_panel = !self.explorer_vm.show_preview_panel;
                if self.explorer_vm.show_preview_panel {
                    self.load_preview_for_selected();
                } else {
                    self.explorer_vm.preview_data = None;
                }
            }
            ExplorerAction::SelectPane(is_right) => {
                let tab = self.explorer_vm.current_mut();
                if tab.split_pane.is_some() && tab.active_pane_right != is_right {
                    tab.active_pane_right = is_right;
                    self.explorer_vm.address_input =
                        self.explorer_vm.active_pane().path.to_string_lossy().to_string();
                }
            }
            ExplorerAction::OpenTerminalHere => {
                let dir = self.explorer_vm.active_pane().path.clone();
                if let Some(vz) = explorer_fs::parse_virtual_zip_path(&dir) {
                    if let Some(parent) = vz.archive.parent() {
                        explorer_fs::open_in_terminal(parent);
                    }
                } else if !explorer_ops::is_trash_path(&dir) {
                    explorer_fs::open_in_terminal(&dir);
                }
            }
            ExplorerAction::SortBy(col) => {
                let tab = self.explorer_vm.active_pane_mut();
                if tab.sort_col == col {
                    tab.sort_order = tab.sort_order.toggle();
                } else {
                    tab.sort_col = col;
                    tab.sort_order = SortOrder::Asc;
                }
                tab.apply_filter_and_sort();
            }
            ExplorerAction::SelectRow(idx) => {
                self.explorer_vm.context_menu = None;
                self.explorer_vm.focus = FocusTarget::List;
                let Some(entry) = self.explorer_vm.active_pane().visible_entries.get(idx).cloned()
                else {
                    return;
                };
                if is_dbl {
                    self.open_explorer_entry(entry);
                } else {
                    let shift_down = self.modifiers.shift;
                    let tab = self.explorer_vm.active_pane_mut();
                    if shift_down {
                        if let Some(anchor) = tab.primary_idx {
                            let (lo, hi) = if anchor <= idx { (anchor, idx) } else { (idx, anchor) };
                            tab.selected.clear();
                            for item in tab.visible_entries.iter().skip(lo).take(hi - lo + 1) {
                                tab.selected.insert(item.path.clone());
                            }
                        } else {
                            tab.selected.insert(entry.path);
                            tab.primary_idx = Some(idx);
                        }
                    } else if ctrl_down {
                        if !tab.selected.remove(&entry.path) {
                            tab.selected.insert(entry.path);
                        }
                        tab.primary_idx = Some(idx);
                    } else {
                        tab.selected.clear();
                        tab.selected.insert(entry.path);
                        tab.primary_idx = Some(idx);
                    }
                    self.load_preview_for_selected();
                }
            }
            ExplorerAction::OpenRow(idx) => {
                if let Some(entry) = self.explorer_vm.active_pane().visible_entries.get(idx).cloned() {
                    self.open_explorer_entry(entry);
                }
            }
            ExplorerAction::OpenNewFolderModal => {
                if explorer_ops::is_trash_path(&self.explorer_vm.active_pane().path)
                    || explorer_fs::parse_virtual_zip_path(&self.explorer_vm.active_pane().path).is_some()
                {
                    self.explorer_vm.toast = Some("Tidak dapat membuat folder di sini".into());
                    return;
                }
                self.explorer_vm.modal = ExplorerModal::NewFolder;
                self.explorer_vm.modal_input.clear();
                self.explorer_vm.modal_error = None;
                self.explorer_vm.focus = FocusTarget::ModalInput;
            }
            ExplorerAction::OpenNewFileModal => {
                if explorer_ops::is_trash_path(&self.explorer_vm.active_pane().path)
                    || explorer_fs::parse_virtual_zip_path(&self.explorer_vm.active_pane().path).is_some()
                {
                    self.explorer_vm.toast = Some("Tidak dapat membuat berkas di sini".into());
                    return;
                }
                self.explorer_vm.modal = ExplorerModal::NewFile;
                self.explorer_vm.modal_input.clear();
                self.explorer_vm.modal_error = None;
                self.explorer_vm.focus = FocusTarget::ModalInput;
            }
            ExplorerAction::ExtractZipAll => {
                let cur_path = self.explorer_vm.active_pane().path.clone();
                if let Some(vz) = explorer_fs::parse_virtual_zip_path(&cur_path) {
                    let stem = vz
                        .archive
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("arsip");
                    let parent = vz
                        .archive
                        .parent()
                        .map(PathBuf::from)
                        .unwrap_or_else(default_start_dir);
                    let dest = explorer_ops::unique_dest_path(&parent, &format!("{stem}_extracted"));
                    match explorer_fs::extract_zip_entries(&vz.archive, &dest, 512 * 1024 * 1024) {
                        Ok(n) => {
                            self.explorer_vm.toast =
                                Some(format!("{n} berkas diekstrak"));
                            self.navigate_explorer(dest, true);
                        }
                        Err(e) => {
                            self.explorer_vm.toast = Some(e);
                        }
                    }
                }
            }
            ExplorerAction::CancelModal => {
                self.explorer_vm.modal = ExplorerModal::None;
                self.explorer_vm.modal_error = None;
                self.explorer_vm.focus = FocusTarget::List;
            }
            ExplorerAction::FocusModalInput => {
                self.explorer_vm.focus = FocusTarget::ModalInput;
            }
            ExplorerAction::SubmitModal => {
                let parent = self.explorer_vm.active_pane().path.clone();
                let res = match self.explorer_vm.modal.clone() {
                    ExplorerModal::NewFolder => {
                        explorer_fs::create_new_folder(&parent, &self.explorer_vm.modal_input)
                            .map(|p| ("Folder dibuat".to_string(), Some(ExplorerUndoOp::Created(p))))
                    }
                    ExplorerModal::NewFile => {
                        explorer_fs::create_new_file(&parent, &self.explorer_vm.modal_input)
                            .map(|p| ("Berkas dibuat".to_string(), Some(ExplorerUndoOp::Created(p))))
                    }
                    ExplorerModal::Rename(p) => {
                        explorer_fs::rename_entry(&p, &self.explorer_vm.modal_input).map(|new_p| {
                            (
                                "Nama diperbarui".to_string(),
                                Some(ExplorerUndoOp::Renamed { from: p, to: new_p }),
                            )
                        })
                    }
                    _ => return,
                };
                match res {
                    Ok((msg, undo)) => {
                        if let Some(u) = undo {
                            self.explorer_undo.push(u);
                        }
                        self.explorer_vm.modal = ExplorerModal::None;
                        self.explorer_vm.modal_error = None;
                        self.explorer_vm.focus = FocusTarget::List;
                        self.explorer_vm.toast = Some(msg);
                        self.reload_current_explorer_tab();
                    }
                    Err(e) => {
                        self.explorer_vm.modal_error = Some(e);
                    }
                }
            }
            ExplorerAction::ConfirmDeletePermanent => {
                if let ExplorerModal::ConfirmPermanentDelete(paths) = self.explorer_vm.modal.clone() {
                    self.explorer_vm.modal = ExplorerModal::None;
                    match explorer_ops::permanent_delete_paths(&paths) {
                        Ok(n) => {
                            self.explorer_vm.active_pane_mut().selected.clear();
                            self.explorer_vm.toast = Some(format!("{n} item dihapus permanen"));
                            self.reload_current_explorer_tab();
                        }
                        Err(e) => {
                            self.explorer_vm.toast = Some(e);
                        }
                    }
                }
            }
            ExplorerAction::ConfirmEmptyTrash => {
                self.explorer_vm.modal = ExplorerModal::None;
                match explorer_ops::empty_trash() {
                    Ok(n) => {
                        self.explorer_vm.toast = Some(format!("Trash dikosongkan ({n} item)"));
                        self.reload_current_explorer_tab();
                    }
                    Err(e) => {
                        self.explorer_vm.toast = Some(e);
                    }
                }
            }
            ExplorerAction::ResolveConflict(policy) => {
                if let ExplorerModal::ConflictPrompt {
                    sources,
                    dest_dir,
                    mode,
                    ..
                } = self.explorer_vm.modal.clone()
                {
                    self.explorer_vm.modal = ExplorerModal::None;
                    if mode == ClipboardMode::Cut {
                        self.explorer_vm.clipboard = None;
                    }
                    self.start_explorer_paste_job(sources, dest_dir, mode, policy);
                }
            }
            ExplorerAction::ToggleChmodBit(mask) => {
                if let ExplorerModal::Properties(ref mut props) = self.explorer_vm.modal {
                    if let Some(cur_mode) = props.unix_mode {
                        let next_mode = cur_mode ^ mask;
                        match explorer_ops::apply_unix_mode(&props.path, next_mode) {
                            Ok(()) => {
                                props.unix_mode = Some(next_mode);
                                self.explorer_vm.toast = Some(format!("Izin diubah ke {:04o}", next_mode & 0o7777));
                            }
                            Err(e) => {
                                self.explorer_vm.toast = Some(e);
                            }
                        }
                    }
                }
            }
            ExplorerAction::DeviceMount(dev_path) => {
                let tx = self.console_async_tx.clone();
                let _ = std::thread::Builder::new()
                    .name("awaken-mount".into())
                    .spawn(move || {
                        let res = explorer_ops::mount_block_device(&dev_path);
                        let _ = tx.send(WaylandAsyncMsg::ExplorerDeviceMounted(res));
                    });
            }
            ExplorerAction::DeviceUnmount(dev_path, removable) => {
                let tx = self.console_async_tx.clone();
                let _ = std::thread::Builder::new()
                    .name("awaken-unmount".into())
                    .spawn(move || {
                        let res = explorer_ops::unmount_or_eject_device(&dev_path, removable);
                        let _ = tx.send(WaylandAsyncMsg::ExplorerDeviceUnmounted(res));
                    });
            }
            ExplorerAction::TrashRestoreSelected => {
                let names: Vec<String> = if !self.explorer_vm.active_pane().selected.is_empty() {
                    self.explorer_vm
                        .active_pane()
                        .selected
                        .iter()
                        .filter_map(|p| self.explorer_vm.active_pane().trash_info.get(p).map(|t| t.0.clone()))
                        .collect()
                } else {
                    self.explorer_vm
                        .active_pane()
                        .trash_info
                        .values()
                        .map(|t| t.0.clone())
                        .collect()
                };
                match explorer_ops::restore_trash_items(&names) {
                    Ok(n) => {
                        self.explorer_vm.active_pane_mut().selected.clear();
                        self.explorer_vm.toast = Some(format!("{n} item dipulihkan"));
                        self.reload_current_explorer_tab();
                    }
                    Err(e) => {
                        self.explorer_vm.toast = Some(e);
                    }
                }
            }
            ExplorerAction::TrashEmptyPrompt => {
                let count = explorer_ops::trash_item_count();
                if count == 0 {
                    self.explorer_vm.toast = Some("Tempat Sampah sudah kosong".into());
                } else {
                    self.explorer_vm.modal = ExplorerModal::ConfirmEmptyTrash(count);
                }
            }
            ExplorerAction::ContextAction(cmd) => self.execute_context_command(cmd),
            ExplorerAction::OpenWithLaunch(desktop_path) => {
                let file = self
                    .explorer_vm
                    .context_menu
                    .as_ref()
                    .and_then(|m| m.target_path.clone())
                    .or_else(|| self.explorer_vm.active_pane().selected.iter().next().cloned());
                self.explorer_vm.context_menu = None;
                if let Some(fp) = file {
                    explorer_ops::launch_open_with(&desktop_path, &fp);
                }
            }
            ExplorerAction::DismissContextMenu => {
                self.explorer_vm.context_menu = None;
            }
            ExplorerAction::OpenPropertiesSelected => {
                self.open_explorer_properties();
            }
        }
    }

    fn open_explorer_entry(&mut self, entry: FsEntry) {
        if explorer_ops::is_trash_path(&entry.path) {
            self.explorer_vm.toast = Some("Klik 'Pulihkan' untuk mengembalikan dari Trash".into());
        } else if entry.is_dir {
            self.navigate_explorer(entry.path, true);
        } else if explorer_fs::is_zip_file(&entry.path) {
            self.navigate_explorer(explorer_fs::make_virtual_zip_path(&entry.path, ""), true);
        } else if explorer_fs::parse_virtual_zip_path(&entry.path).is_some() {
            self.explorer_vm.toast = Some("Klik 'Ekstrak' untuk membuka isi ZIP".into());
        } else {
            let _ = explorer_fs::open_with_default_app(&entry.path);
        }
    }

    fn refresh_console(&mut self) {
        if let Ok(snap) = self.core.snapshot() {
            if self.console_vm.selected_ai_id.is_none() {
                self.console_vm.selected_ai_id =
                    snap.ai_accounts.first().map(|a| a.account.id.clone());
            }
            self.console_vm.snapshot = Some(snap);
        }
        self.console_vm.settings = self.core.settings();
        self.console_vm.memory = linux_sys::memory_metrics();
        self.console_vm.pairing = self.core.get_pairing_session();
        if let Ok(st) = self.core.screen_time_summary() {
            self.console_vm.screen_time = Some(st);
        }
        if let Ok(series) = self.core.finance_timeline(
            self.console_vm.timeline,
            None,
            self.console_vm.period_offset,
        ) {
            self.console_vm.finance_series = Some(series);
        }
        if let Some(ref aid) = self.console_vm.selected_ai_id {
            if let Ok(hist) = self.core.get_ai_usage_history(aid, 30) {
                self.console_vm.ai_history = hist;
            }
        }
    }

    fn open_console_form(&mut self, kind: FormKind) {
        self.console_vm.form = kind;
        self.console_vm.fields = [
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
        ];
        self.console_vm.form_flag = false;
        self.console_vm.focused_field = Some(FieldId::F0);
        match kind {
            FormKind::AddWallet => {
                self.console_vm.fields[1] = "bank".into();
                self.console_vm.fields[2] = "0".into();
            }
            FormKind::AddTransaction => {
                self.console_vm.fields[1] = "Makan".into();
                self.console_vm.fields[3] = finance::today_local_ymd();
            }
            FormKind::AddBudget => {
                self.console_vm.fields[0] = "Makan".into();
                self.console_vm.fields[2] = "monthly".into();
            }
            FormKind::AddHabit => {
                self.console_vm.fields[1] = "Kesehatan".into();
                self.console_vm.fields[2] = "daily".into();
            }
            FormKind::AddAlarm => {
                self.console_vm.fields[1] = "07:00".into();
                self.console_vm.fields[2] = "daily".into();
                self.console_vm.fields[3] = "5".into();
                self.console_vm.form_flag = true;
            }
            FormKind::AddSchedule => {
                self.console_vm.fields[1] = crate::gfx::today_weekday_1_7().to_string();
                self.console_vm.fields[2] = "08:00".into();
                self.console_vm.fields[3] = "09:40".into();
            }
            FormKind::AddAiAccount => {
                self.console_vm.fields[0] = "openrouter".into();
            }
            FormKind::PairManual => {
                self.console_vm.fields[1] = "54321".into();
            }
            _ => {}
        }
    }

    fn submit_console_form(&mut self) {
        let f = self.console_vm.fields.clone();
        let flag = self.console_vm.form_flag;
        let form = self.console_vm.form;
        match form {
            FormKind::AddWallet => {
                let bal = f[2].trim().parse::<i64>().unwrap_or(0);
                match self.core.create_wallet(f[0].trim(), f[1].trim(), bal) {
                    Ok(_) => {
                        self.console_vm.toast = Some("Dompet ditambahkan".into());
                        self.console_vm.form = FormKind::None;
                    }
                    Err(e) => self.console_vm.toast = Some(e),
                }
            }
            FormKind::AddTransaction => {
                let wallet_id = self
                    .console_vm
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.wallets.first())
                    .map(|w| w.id.clone());
                let Some(wid) = wallet_id else {
                    self.console_vm.toast = Some("Buat dompet terlebih dahulu".into());
                    return;
                };
                let amount = f[0].trim().parse::<i64>().unwrap_or(0);
                if amount <= 0 {
                    self.console_vm.toast = Some("Nominal harus > 0".into());
                    return;
                }
                let tx_type = if flag { "income" } else { "expense" };
                let date = if f[3].trim().is_empty() {
                    finance::today_local_ymd()
                } else {
                    f[3].trim().to_string()
                };
                match self.core.create_transaction(
                    &wid,
                    None,
                    tx_type,
                    f[1].trim(),
                    amount,
                    &date,
                    f[2].trim(),
                ) {
                    Ok(_) => {
                        self.console_vm.toast = Some("Transaksi dicatat".into());
                        self.console_vm.form = FormKind::None;
                    }
                    Err(e) => self.console_vm.toast = Some(e),
                }
            }
            FormKind::AddBudget => {
                let lim = f[1].trim().parse::<i64>().unwrap_or(0);
                match self.core.create_budget(f[0].trim(), f[2].trim(), lim) {
                    Ok(_) => {
                        self.console_vm.toast = Some("Anggaran dibuat".into());
                        self.console_vm.form = FormKind::None;
                    }
                    Err(e) => self.console_vm.toast = Some(e),
                }
            }
            FormKind::AddHabit => {
                match self
                    .core
                    .create_habit(f[0].trim(), f[1].trim(), f[2].trim(), vec![], 2)
                {
                    Ok(_) => {
                        self.console_vm.toast = Some("Habit dibuat".into());
                        self.console_vm.form = FormKind::None;
                    }
                    Err(e) => self.console_vm.toast = Some(e),
                }
            }
            FormKind::AddAlarm => {
                let snooze = f[3].trim().parse::<i64>().unwrap_or(5);
                match self.core.create_alarm(
                    f[0].trim(),
                    f[1].trim(),
                    f[2].trim(),
                    vec![],
                    snooze,
                    flag,
                    None,
                ) {
                    Ok(_) => {
                        self.console_vm.toast = Some("Alarm dibuat".into());
                        self.console_vm.form = FormKind::None;
                    }
                    Err(e) => self.console_vm.toast = Some(e),
                }
            }
            FormKind::AddSchedule => {
                let day = f[1].trim().parse::<i64>().unwrap_or(1).clamp(1, 7);
                let input = ScheduleItemInput {
                    title: f[0].trim().to_string(),
                    day_of_week: day,
                    start_time: f[2].trim().to_string(),
                    end_time: f[3].trim().to_string(),
                    category: "Jadwal".into(),
                    location: f[4].trim().to_string(),
                    note: String::new(),
                    source: "manual".into(),
                    linked_alarm_id: None,
                };
                match self.core.create_schedule_item(input) {
                    Ok(_) => {
                        self.console_vm.toast = Some("Jadwal ditambahkan".into());
                        self.console_vm.form = FormKind::None;
                    }
                    Err(e) => self.console_vm.toast = Some(e),
                }
            }
            FormKind::AddAiAccount => {
                let budget = f[3].trim().parse::<f64>().ok();
                let input = AiProviderAccountInput {
                    id: None,
                    provider: f[0].trim().to_lowercase(),
                    label: f[1].trim().to_string(),
                    api_key: Some(f[2].trim().to_string()),
                    base_url: None,
                    org_or_project_id: None,
                    monthly_budget_usd: budget,
                    token_quota_limit: None,
                    alert_threshold_pct: Some(20.0),
                    refresh_interval_sec: Some(300),
                    enabled: Some(true),
                };
                self.console_vm.form = FormKind::None;
                self.console_vm.toast = Some("Menyimpan akun AI...".into());
                let tx = self.console_async_tx.clone();
                self.core.save_ai_account_async(input, move |res| {
                    let msg = match res {
                        Ok(acc) => format!("Akun AI '{}' tersimpan", acc.label),
                        Err(e) => format!("Gagal simpan AI: {e}"),
                    };
                    let _ = tx.send(WaylandAsyncMsg::Toast(msg));
                });
            }
            FormKind::PairManual => {
                let port = f[1].trim().parse::<u16>().unwrap_or(54321);
                let tx = self.console_async_tx.clone();
                self.console_vm.form = FormKind::None;
                self.console_vm.toast = Some("Menghubungkan peer...".into());
                self.core
                    .pair_with_host_async(f[0].trim().into(), port, f[2].trim().into(), move |res| {
                        let msg = match res {
                            Ok(dev) => format!("Terpasang dengan {}", dev.device_name),
                            Err(e) => format!("Pairing gagal: {e}"),
                        };
                        let _ = tx.send(WaylandAsyncMsg::Toast(msg));
                    });
            }
            FormKind::BackupExport => match self.core.export_encrypted_backup(f[0].trim()) {
                Ok(p) => {
                    let _ = linux_sys::clipboard_set_text(&p);
                    self.console_vm.toast = Some("Backup disimpan (path disalin)".into());
                    self.console_vm.form = FormKind::None;
                }
                Err(e) => self.console_vm.toast = Some(e),
            },
            FormKind::BackupImport => {
                match self.core.import_encrypted_backup(f[0].trim(), f[1].trim()) {
                    Ok(msg) => {
                        self.console_vm.toast = Some(msg);
                        self.console_vm.form = FormKind::None;
                    }
                    Err(e) => self.console_vm.toast = Some(e),
                }
            }
            FormKind::None => {}
        }
        self.refresh_console();
    }

    fn handle_console_action(&mut self, action: ConsoleAction) {
        match action {
            ConsoleAction::Nav(tab) => {
                self.console_vm.tab = tab;
                self.console_vm.scroll_target_y = 0.0;
                self.console_vm.scroll_spring.snap(0.0);
                self.console_vm.scroll_y = 0.0;
                self.console_vm.screen_time_hover_idx = None;
                self.console_vm.form = FormKind::None;
                self.refresh_console();
            }
            ConsoleAction::FocusSearch => {
                self.console_vm.tab = ConsoleTab::Notifications;
                self.console_vm.scroll_target_y = 0.0;
                self.console_vm.scroll_spring.snap(0.0);
                self.console_vm.scroll_y = 0.0;
                self.console_vm.screen_time_hover_idx = None;
                self.console_vm.form = FormKind::None;
                self.console_vm.focused_field = Some(FieldId::Search);
                self.refresh_console();
            }
            ConsoleAction::Refresh => {
                self.refresh_console();
                self.console_vm.toast = Some("Data diperbarui".into());
            }
            ConsoleAction::SyncAll => {
                self.console_vm.toast = Some("Menyinkronkan LAN...".into());
                let tx = self.console_async_tx.clone();
                self.core.sync_all_peers_async(move |msg| {
                    let _ = tx.send(WaylandAsyncMsg::Toast(msg));
                });
            }
            ConsoleAction::ToggleTheme => {
                let _ = self.core.update_settings(|s| {
                    s.theme_mode = if s.theme_mode == "light" {
                        "dark".into()
                    } else {
                        "light".into()
                    };
                });
                let s = self.core.settings();
                self.console_vm.settings = s.clone();
                self.island_vm.settings = s.clone();
                self.taskbar_vm.is_dark = s.theme_mode != "light";
                self.explorer_vm.is_dark = s.theme_mode != "light";
            }
            ConsoleAction::SetNotchMode(is_notch) => {
                if self.console_vm.settings.notch_mode != is_notch {
                    let _ = self.core.update_settings(|s| s.notch_mode = is_notch);
                    let s = self.core.settings();
                    self.console_vm.settings = s.clone();
                    self.island_vm.settings = s;
                }
            }
            ConsoleAction::CycleMonitorMode => {
                let _ = self.core.cycle_monitor_mode();
                let s = self.core.settings();
                self.console_vm.settings = s.clone();
                self.island_vm.settings = s;
            }
            ConsoleAction::ToggleFullscreenHide => {
                let _ = self
                    .core
                    .update_settings(|s| s.fullscreen_auto_hide = !s.fullscreen_auto_hide);
                let s = self.core.settings();
                self.console_vm.settings = s.clone();
                self.island_vm.settings = s;
            }
            ConsoleAction::ToggleAutostart => {
                let _ = self.core.update_settings(|s| s.auto_start = !s.auto_start);
                let s = self.core.settings();
                self.console_vm.settings = s.clone();
                self.island_vm.settings = s;
            }
            ConsoleAction::ToggleAutoLyrics => {
                let _ = self.core.update_settings(|s| s.auto_lyrics = !s.auto_lyrics);
                let s = self.core.settings();
                self.console_vm.settings = s.clone();
                self.island_vm.settings = s;
            }
            ConsoleAction::ToggleLyricsTranslate => {
                let _ = self
                    .core
                    .update_settings(|s| s.lyrics_translate = !s.lyrics_translate);
                let s = self.core.settings();
                self.console_vm.settings = s.clone();
                self.island_vm.settings = s;
            }
            ConsoleAction::ToggleDiscordJockieLyrics => {
                let _ = self
                    .core
                    .update_settings(|s| s.discord_jockie_lyrics = !s.discord_jockie_lyrics);
                let s = self.core.settings();
                self.console_vm.settings = s.clone();
                self.island_vm.settings = s;
            }
            ConsoleAction::ToggleHudOsd => {
                let _ = self.core.update_settings(|s| s.hud_osd = !s.hud_osd);
                let s = self.core.settings();
                self.console_vm.settings = s.clone();
                self.island_vm.settings = s;
            }
            ConsoleAction::ToggleDownloadsPill => {
                let _ = self
                    .core
                    .update_settings(|s| s.show_downloads_pill = !s.show_downloads_pill);
                let s = self.core.settings();
                self.console_vm.settings = s.clone();
                self.island_vm.settings = s;
            }
            ConsoleAction::OpenExplorer => {
                self.open_explorer_surface(None);
            }
            ConsoleAction::ToggleCustomTaskbar => {
                let _ = self.core.update_settings(|s| {
                    s.custom_taskbar_enabled = !s.custom_taskbar_enabled;
                });
                self.console_vm.settings = self.core.settings();
                self.handle_ipc_cmd("sync_taskbar");
            }
            ConsoleAction::ToggleTaskbarHideWindows => {
                let _ = self.core.update_settings(|s| {
                    s.taskbar_hide_windows_bar = !s.taskbar_hide_windows_bar;
                });
                self.console_vm.settings = self.core.settings();
                self.handle_ipc_cmd("sync_taskbar");
            }
            ConsoleAction::ToggleTaskbarSysStats => {
                let _ = self.core.update_settings(|s| {
                    s.taskbar_show_sys_stats = !s.taskbar_show_sys_stats;
                });
                let s = self.core.settings();
                self.console_vm.settings = s.clone();
                self.taskbar_vm.show_sys_stats = s.taskbar_show_sys_stats;
            }
            ConsoleAction::RestoreWindowsTaskbar => {
                linux_sys::restore_kde_panels();
                let _ = self.core.update_settings(|s| {
                    s.custom_taskbar_enabled = false;
                });
                self.console_vm.settings = self.core.settings();
                self.taskbar_surface = None;
                self.taskbar_configured = false;
                self.taskbar_visible = false;
                self.console_vm.toast = Some("Panel KDE dipulihkan".into());
            }
            ConsoleAction::QuitAll => {
                self.core.request_exit();
                self.exit = true;
            }
            ConsoleAction::SetTimeline(tl) => {
                self.console_vm.timeline = tl;
                self.console_vm.period_offset = 0;
                self.refresh_console();
            }
            ConsoleAction::PeriodShift(d) => {
                self.console_vm.period_offset += d;
                self.refresh_console();
            }
            ConsoleAction::PeriodReset => {
                self.console_vm.period_offset = 0;
                self.refresh_console();
            }
            ConsoleAction::ExportCsv => match self.core.export_transactions_csv() {
                Ok(p) => {
                    let _ = linux_sys::clipboard_set_text(&p);
                    self.console_vm.toast = Some("CSV diekspor (path disalin)".into());
                }
                Err(e) => self.console_vm.toast = Some(e),
            },
            ConsoleAction::DeleteWallet(id) => {
                let _ = self.core.delete_wallet(&id);
                self.refresh_console();
            }
            ConsoleAction::DeleteTx(id) => {
                let _ = self.core.delete_transaction(&id);
                self.refresh_console();
            }
            ConsoleAction::DeleteBudget(id) => {
                let _ = self.core.delete_budget(&id);
                self.refresh_console();
            }
            ConsoleAction::LogHabit(hid, status) => {
                let today = finance::today_local_ymd();
                let _ = self.core.log_habit(&hid, &today, status, "");
                self.refresh_console();
            }
            ConsoleAction::DeleteHabit(id) => {
                let _ = self.core.delete_habit(&id);
                self.refresh_console();
            }
            ConsoleAction::ToggleAlarm(id, en) => {
                let _ = self.core.toggle_alarm_enabled(&id, en);
                self.refresh_console();
            }
            ConsoleAction::TestAlarm(id) => {
                if let Err(e) = self.core.trigger_test_alarm(&id) {
                    self.console_vm.toast = Some(e);
                }
            }
            ConsoleAction::DeleteAlarm(id) => {
                let _ = self.core.delete_alarm(&id);
                self.refresh_console();
            }
            ConsoleAction::ToggleQuietHours => {
                if let Some(ref s) = self.console_vm.snapshot {
                    let mut q = s.quiet_hours.clone();
                    q.enabled = !q.enabled;
                    let _ = self.core.save_quiet_hours(&q);
                    self.refresh_console();
                }
            }
            ConsoleAction::ToggleQuietDay(day) => {
                if let Some(ref s) = self.console_vm.snapshot {
                    let mut q = s.quiet_hours.clone();
                    if q.weekdays.contains(&day) {
                        q.weekdays.retain(|&d| d != day);
                    } else {
                        q.weekdays.push(day);
                        q.weekdays.sort();
                    }
                    let _ = self.core.save_quiet_hours(&q);
                    self.refresh_console();
                }
            }
            ConsoleAction::ImportScheduleFile => {
                if let Some(path) = linux_sys::pick_open_file("Pilih File Jadwal Excel / CSV") {
                    match self.core.import_schedule_file(&path) {
                        Ok((ins, skip)) => {
                            self.console_vm.toast = Some(format!("Impor: +{ins}, lewati {skip}"));
                        }
                        Err(e) => self.console_vm.toast = Some(e),
                    }
                    self.refresh_console();
                }
            }
            ConsoleAction::DeleteSchedule(id) => {
                let _ = self.core.delete_schedule_item(&id);
                self.refresh_console();
            }
            ConsoleAction::SetNotifFilter(f) => {
                self.console_vm.notif_filter = f;
            }
            ConsoleAction::ScanNotifApps
            | ConsoleAction::RequestNotifAccess
            | ConsoleAction::RegisterSparse
            | ConsoleAction::OpenWinNotifSettings => {
                self.console_vm.toast = Some("Fitur routing WinRT khusus Windows".into());
            }
            ConsoleAction::ToggleNotifRule(app_id, field) => {
                if let Some(mut rule) = self
                    .console_vm
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.notification_rules.iter().find(|r| r.app_id == app_id).cloned())
                {
                    match field {
                        "notch" => rule.show_in_notch = !rule.show_in_notch,
                        "banner" => rule.allow_windows_banner = !rule.allow_windows_banner,
                        "peek" => rule.auto_peek = !rule.auto_peek,
                        "clear" => rule.clear_from_action_center = !rule.clear_from_action_center,
                        _ => {}
                    }
                    match self.core.update_notification_app_rule(&rule) {
                        Ok(_) => self.refresh_console(),
                        Err(e) => self.console_vm.toast = Some(e),
                    }
                }
            }
            ConsoleAction::SimulateNotif(app_id) => {
                match self.core.simulate_app_notification(&app_id) {
                    Ok(msg) => self.console_vm.toast = Some(msg),
                    Err(e) => self.console_vm.toast = Some(e),
                }
            }
            ConsoleAction::RefreshAllAi => {
                self.console_vm.toast = Some("Memperbarui semua AI...".into());
                let tx = self.console_async_tx.clone();
                self.core.refresh_all_ai_accounts_async(move |res| {
                    let msg = match res {
                        Ok(n) => format!("{n} akun AI diperbarui"),
                        Err(e) => format!("Refresh AI gagal: {e}"),
                    };
                    let _ = tx.send(WaylandAsyncMsg::Toast(msg));
                });
            }
            ConsoleAction::RefreshAi(id) => {
                self.console_vm.toast = Some("Memperbarui akun AI...".into());
                let tx = self.console_async_tx.clone();
                self.core.refresh_ai_account_async(id, move |res| {
                    let msg = match res {
                        Ok(snap) if snap.status == "ok" => "Kuota AI diperbarui".to_string(),
                        Ok(snap) => snap
                            .error_message
                            .unwrap_or_else(|| "Status AI tidak OK".into()),
                        Err(e) => format!("Refresh gagal: {e}"),
                    };
                    let _ = tx.send(WaylandAsyncMsg::Toast(msg));
                });
            }
            ConsoleAction::SelectAiHistory(id) => {
                self.console_vm.selected_ai_id = Some(id);
                self.refresh_console();
            }
            ConsoleAction::DeleteAi(id) => {
                let _ = self.core.delete_ai_account(&id);
                self.console_vm.selected_ai_id = None;
                self.refresh_console();
            }
            ConsoleAction::ToggleHost => {
                let next = !self
                    .console_vm
                    .snapshot
                    .as_ref()
                    .map(|s| s.host_active)
                    .unwrap_or(false);
                let tx = self.console_async_tx.clone();
                self.core.toggle_host_mode_async(next, move |res| {
                    let msg = match res {
                        Ok(true) => "Host LAN aktif (54321)".to_string(),
                        Ok(false) => "Host LAN dimatikan".to_string(),
                        Err(e) => format!("Gagal ubah Host: {e}"),
                    };
                    let _ = tx.send(WaylandAsyncMsg::Toast(msg));
                });
            }
            ConsoleAction::OpenPairing => {
                let tx = self.console_async_tx.clone();
                self.core.open_pairing_window_async(move |res| {
                    let msg = match res {
                        Ok(p) => format!("Sesi QR aktif · PIN {}", p.pin),
                        Err(e) => format!("Gagal buka QR: {e}"),
                    };
                    let _ = tx.send(WaylandAsyncMsg::Toast(msg));
                });
            }
            ConsoleAction::DiscoverPeers => {
                self.console_vm.toast = Some("Memindai peer LAN...".into());
                let tx = self.console_async_tx.clone();
                self.core.discover_lan_peers_async(move |peers| {
                    let count = peers.len();
                    let _ = tx.send(WaylandAsyncMsg::Discovered(peers));
                    let _ = tx.send(WaylandAsyncMsg::Toast(format!("{count} peer LAN ditemukan")));
                });
            }
            ConsoleAction::PairDiscovered(ip, port) => {
                self.open_console_form(FormKind::PairManual);
                self.console_vm.fields[0] = ip;
                self.console_vm.fields[1] = port.to_string();
                self.console_vm.focused_field = Some(FieldId::F2);
            }
            ConsoleAction::SyncPeer(pid) => {
                self.console_vm.toast = Some("Menyinkronkan perangkat...".into());
                let tx = self.console_async_tx.clone();
                self.core.sync_with_peer_async(pid, move |res| {
                    let msg = match res {
                        Ok(r) => r.detail,
                        Err(e) => format!("Sync gagal: {e}"),
                    };
                    let _ = tx.send(WaylandAsyncMsg::Toast(msg));
                });
            }
            ConsoleAction::ToggleWs(pid, connect) => {
                let tx = self.console_async_tx.clone();
                self.core.toggle_peer_ws_async(pid, connect, move |res| {
                    let msg = match res {
                        Ok(()) if connect => "WebSocket terhubung".to_string(),
                        Ok(()) => "WebSocket diputus".to_string(),
                        Err(e) => format!("WS gagal: {e}"),
                    };
                    let _ = tx.send(WaylandAsyncMsg::Toast(msg));
                });
            }
            ConsoleAction::RemovePeer(pid) => {
                let _ = self.core.remove_paired_device(&pid);
                self.refresh_console();
            }
            ConsoleAction::OpenForm(kind) => {
                self.open_console_form(kind);
                if kind == FormKind::BackupImport {
                    if let Some(p) = linux_sys::pick_open_file("Pilih File Backup JSON") {
                        self.console_vm.fields[1] = p.to_string_lossy().into_owned();
                    }
                }
            }
            ConsoleAction::CloseForm => {
                self.console_vm.form = FormKind::None;
                self.console_vm.focused_field = None;
            }
            ConsoleAction::FocusField(fid) => {
                self.console_vm.focused_field = Some(fid);
            }
            ConsoleAction::SubmitForm => {
                self.submit_console_form();
            }
            ConsoleAction::TestAiForm => {
                let f = self.console_vm.fields.clone();
                let budget = f[3].trim().parse::<f64>().ok();
                let input = AiProviderAccountInput {
                    id: None,
                    provider: f[0].trim().to_lowercase(),
                    label: f[1].trim().to_string(),
                    api_key: Some(f[2].trim().to_string()),
                    base_url: None,
                    org_or_project_id: None,
                    monthly_budget_usd: budget,
                    token_quota_limit: None,
                    alert_threshold_pct: Some(20.0),
                    refresh_interval_sec: Some(300),
                    enabled: Some(true),
                };
                self.console_vm.toast = Some("Menguji koneksi AI...".into());
                let tx = self.console_async_tx.clone();
                self.core.test_ai_account_async(input, move |res| {
                    let msg = match res {
                        Ok(snap) if snap.status == "ok" => {
                            let pct = snap
                                .remaining_pct
                                .map(|p| format!("{p:.0}%"))
                                .unwrap_or_else(|| "OK".into());
                            format!("Koneksi OK ({pct})")
                        }
                        Ok(snap) => format!(
                            "Uji gagal: {}",
                            snap.error_message.unwrap_or_else(|| "error".into())
                        ),
                        Err(e) => format!("Uji gagal: {e}"),
                    };
                    let _ = tx.send(WaylandAsyncMsg::Toast(msg));
                });
            }
            ConsoleAction::ToggleFormOption => {
                self.console_vm.form_flag = !self.console_vm.form_flag;
            }
            ConsoleAction::SelectScreenTimeDay(idx) => {
                self.console_vm.screen_time_selected_idx = Some(idx);
            }
            ConsoleAction::SelectDashActivityTab(t) => {
                self.console_vm.dash_activity_tab = t;
            }
        }
    }

    fn spawn_ping(&mut self) {
        let host = PING_HOSTS[self.island_vm.ping_host_idx % PING_HOSTS.len()];
        self.island_vm.ping_busy = true;
        let tx = self.console_async_tx.clone();
        let _ = std::thread::Builder::new()
            .name("awaken-linux-ping".into())
            .spawn(move || {
                let res = linux_sys::ping_host(host);
                let _ = tx.send(WaylandAsyncMsg::PingResult(res));
            });
    }

    fn spawn_audio_refresh(&self) {
        let tx = self.console_async_tx.clone();
        let _ = std::thread::Builder::new()
            .name("awaken-linux-audio".into())
            .spawn(move || {
                let devs = linux_sys::list_audio_outputs();
                let _ = tx.send(WaylandAsyncMsg::AudioOutputs(devs));
            });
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

        self.console_vm.settings = settings;
        self.console_vm.memory = self.island_vm.memory;
        if let Some(s) = snap {
            self.console_vm.snapshot = Some(s);
        }
    }

    fn blit_bgra_to_surface(
        pool: &mut SlotPool,
        surface: &wl_surface::WlSurface,
        fb_w: i32,
        fb_h: i32,
        bgra: &[u8],
    ) {
        if fb_w <= 0 || fb_h <= 0 {
            return;
        }
        let stride = fb_w * 4;
        let Ok((buffer, canvas)) =
            pool.create_buffer(fb_w, fb_h, stride, wl_shm::Format::Argb8888)
        else {
            return;
        };
        let n = canvas.len().min(bgra.len());
        canvas[..n].copy_from_slice(&bgra[..n]);
        let _ = buffer.attach_to(surface);
        surface.damage_buffer(0, 0, fb_w, fb_h);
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
                let scale = self.island_scale.clamp(1, 3);
                let fb_w = w * scale;
                let fb_h = h * scale;
                let need = (fb_w * fb_h * 4) as usize;
                if self.render_buf.len() < need {
                    self.render_buf.resize(need, 0);
                }
                self.island_renderer.render_to_bgra(
                    &self.island_vm,
                    scale as f32,
                    mode,
                    &mut self.render_buf[..need],
                    fb_w as u32,
                    fb_h as u32,
                    &mut self.island_hits,
                );
                Self::blit_bgra_to_surface(
                    &mut self.pool,
                    layer.wl_surface(),
                    fb_w,
                    fb_h,
                    &self.render_buf[..need],
                );
            }
        }

        // Taskbar
        if self.taskbar_configured {
            if let Some(layer) = self.taskbar_surface.as_ref() {
                let w = self.taskbar_w.max(320);
                let h = self.taskbar_h.max(36);
                let scale = self.taskbar_scale.clamp(1, 3);
                let fb_w = w * scale;
                let fb_h = h * scale;
                let need = (fb_w * fb_h * 4) as usize;
                if self.render_buf.len() < need {
                    self.render_buf.resize(need, 0);
                }
                self.taskbar_renderer.render_to_bgra(
                    &mut self.taskbar_vm,
                    w as f32,
                    h as f32,
                    scale as f32,
                    &mut self.render_buf[..need],
                    fb_w as u32,
                    fb_h as u32,
                    &mut self.taskbar_hits,
                );
                Self::blit_bgra_to_surface(
                    &mut self.pool,
                    layer.wl_surface(),
                    fb_w,
                    fb_h,
                    &self.render_buf[..need],
                );
            }
        }

        // Taskbar Popup Menu
        if self.tb_popup_configured {
            if let (Some(layer), Some(ref kind)) =
                (self.tb_popup_surface.as_ref(), self.tb_popup_kind.as_ref())
            {
                let w = self.tb_popup_w.max(120);
                let h = self.tb_popup_h.max(60);
                let scale = self.taskbar_scale.clamp(1, 3);
                let fb_w = w * scale;
                let fb_h = h * scale;
                let need = (fb_w * fb_h * 4) as usize;
                if self.render_buf.len() < need {
                    self.render_buf.resize(need, 0);
                }
                let is_dark = self.core.settings().theme_mode != "light";
                self.tb_popup_renderer.render_to_bgra(
                    kind,
                    is_dark,
                    Some(self.pointer_pos),
                    w as f32,
                    h as f32,
                    scale as f32,
                    &mut self.render_buf[..need],
                    fb_w as u32,
                    fb_h as u32,
                    &mut self.tb_popup_hits,
                );
                Self::blit_bgra_to_surface(
                    &mut self.pool,
                    layer.wl_surface(),
                    fb_w,
                    fb_h,
                    &self.render_buf[..need],
                );
            }
        }

        // Quick Settings Popup
        if self.qs_configured {
            if let Some(layer) = self.qs_surface.as_ref() {
                let w = self.qs_w.max(240);
                let h = self.qs_h.max(160);
                let scale = self.taskbar_scale.clamp(1, 3);
                let fb_w = w * scale;
                let fb_h = h * scale;
                let need = (fb_w * fb_h * 4) as usize;
                if self.render_buf.len() < need {
                    self.render_buf.resize(need, 0);
                }
                self.qs_vm.hover_pos = Some(self.pointer_pos);
                self.qs_renderer.render_to_bgra(
                    &self.qs_vm,
                    w as f32,
                    h as f32,
                    scale as f32,
                    &mut self.render_buf[..need],
                    fb_w as u32,
                    fb_h as u32,
                    &mut self.qs_hits,
                );
                Self::blit_bgra_to_surface(
                    &mut self.pool,
                    layer.wl_surface(),
                    fb_w,
                    fb_h,
                    &self.render_buf[..need],
                );
            }
        }

        // Calendar Popup
        if self.cal_configured {
            if let Some(layer) = self.cal_surface.as_ref() {
                let w = self.cal_w.max(240);
                let h = self.cal_h.max(240);
                let scale = self.taskbar_scale.clamp(1, 3);
                let fb_w = w * scale;
                let fb_h = h * scale;
                let need = (fb_w * fb_h * 4) as usize;
                if self.render_buf.len() < need {
                    self.render_buf.resize(need, 0);
                }
                self.cal_vm.hover_pos = Some(self.pointer_pos);
                self.cal_renderer.render_to_bgra(
                    &self.cal_vm,
                    w as f32,
                    h as f32,
                    scale as f32,
                    &mut self.render_buf[..need],
                    fb_w as u32,
                    fb_h as u32,
                    &mut self.cal_hits,
                );
                Self::blit_bgra_to_surface(
                    &mut self.pool,
                    layer.wl_surface(),
                    fb_w,
                    fb_h,
                    &self.render_buf[..need],
                );
            }
        }

        // Launcher
        if self.launcher_configured {
            if let Some(layer) = self.launcher_surface.as_ref() {
                let w = self.launcher_w;
                let h = self.launcher_h;
                let scale = self.launcher_scale.clamp(1, 3);
                let fb_w = w * scale;
                let fb_h = h * scale;
                let need = (fb_w * fb_h * 4) as usize;
                if self.render_buf.len() < need {
                    self.render_buf.resize(need, 0);
                }
                let is_dark = self.core.settings().theme_mode != "light";
                self.launcher_renderer.render_to_bgra(
                    &self.launcher_query,
                    &self.launcher_items,
                    self.launcher_selected,
                    Some(self.pointer_pos),
                    is_dark,
                    scale as f32,
                    &mut self.render_buf[..need],
                    fb_w as u32,
                    fb_h as u32,
                    &mut self.launcher_hits,
                );
                Self::blit_bgra_to_surface(
                    &mut self.pool,
                    layer.wl_surface(),
                    fb_w,
                    fb_h,
                    &self.render_buf[..need],
                );
            }
        }

        // Start Menu
        if self.start_configured {
            if let Some(layer) = self.start_surface.as_ref() {
                let w = self.start_w;
                let h = self.start_h;
                let scale = self.start_scale.clamp(1, 3);
                let fb_w = w * scale;
                let fb_h = h * scale;
                let need = (fb_w * fb_h * 4) as usize;
                if self.render_buf.len() < need {
                    self.render_buf.resize(need, 0);
                }
                let is_dark = self.core.settings().theme_mode != "light";
                self.start_renderer.render_to_bgra(
                    &self.start_query,
                    &self.apps,
                    self.start_scroll_y,
                    self.start_confirm_power,
                    Some(self.pointer_pos),
                    is_dark,
                    scale as f32,
                    &mut self.render_buf[..need],
                    fb_w as u32,
                    fb_h as u32,
                    &mut self.start_hits,
                );
                Self::blit_bgra_to_surface(
                    &mut self.pool,
                    layer.wl_surface(),
                    fb_w,
                    fb_h,
                    &self.render_buf[..need],
                );
            }
        }

        // Console
        if self.console_configured {
            if let Some(win) = self.console_window.as_ref() {
                let w = self.console_w.max(640);
                let h = self.console_h.max(480);
                let scale = self.console_scale.clamp(1, 3);
                let fb_w = w * scale;
                let fb_h = h * scale;
                let need = (fb_w * fb_h * 4) as usize;
                if self.render_buf.len() < need {
                    self.render_buf.resize(need, 0);
                }
                self.console_renderer.render_to_bgra(
                    &self.console_vm,
                    w as f32,
                    h as f32,
                    scale as f32,
                    &mut self.render_buf[..need],
                    fb_w as u32,
                    fb_h as u32,
                    &mut self.console_hits,
                );
                Self::blit_bgra_to_surface(
                    &mut self.pool,
                    win.wl_surface(),
                    fb_w,
                    fb_h,
                    &self.render_buf[..need],
                );
            }
        }

        // Explorer
        if self.explorer_configured {
            if let Some(win) = self.explorer_window.as_ref() {
                let w = self.explorer_w.max(640);
                let h = self.explorer_h.max(420);
                let scale = self.explorer_scale.clamp(1, 3);
                let fb_w = w * scale;
                let fb_h = h * scale;
                let need = (fb_w * fb_h * 4) as usize;
                if self.render_buf.len() < need {
                    self.render_buf.resize(need, 0);
                }
                self.explorer_renderer.render_to_bgra(
                    &self.explorer_vm,
                    w as f32,
                    h as f32,
                    scale as f32,
                    &mut self.render_buf[..need],
                    fb_w as u32,
                    fb_h as u32,
                    &mut self.explorer_hits,
                );
                Self::blit_bgra_to_surface(
                    &mut self.pool,
                    win.wl_surface(),
                    fb_w,
                    fb_h,
                    &self.render_buf[..need],
                );
            }
        }
    }

    fn handle_click(&mut self, role: SurfaceRole, x: f32, y: f32) {
        self.dirty = true;
        let is_dbl = self.is_double_click(role, x, y);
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
                        TaskbarAction::StartConsole => {
                            self.close_taskbar_popups();
                            self.toggle_start_menu_surface();
                        }
                        TaskbarAction::OpenExplorer => {
                            self.close_taskbar_popups();
                            self.open_explorer_surface(None);
                        }
                        TaskbarAction::Search => {
                            self.close_taskbar_popups();
                            self.toggle_launcher_surface();
                        }
                        TaskbarAction::AppClick(key) => {
                            if let Some(item) =
                                self.taskbar_vm.items.iter().find(|i| i.app_key == key).cloned()
                            {
                                if item.windows.len() > 1 {
                                    self.open_taskbar_popup(
                                        TaskbarMenuKind::AppWindows {
                                            app_key: item.app_key,
                                            display_name: item.display_name,
                                            exe_path: item.exe_path,
                                            pinned: item.pinned,
                                            windows: item.windows,
                                        },
                                        x,
                                    );
                                } else if let Some(win) = item.windows.first() {
                                    self.close_taskbar_popups();
                                    linux_kwin::focus_or_toggle_window(win.hwnd);
                                } else if !item.exe_path.is_empty() {
                                    self.close_taskbar_popups();
                                    linux_sys::launch_app(&item.exe_path);
                                } else if item.app_key == "awaken:console" {
                                    self.close_taskbar_popups();
                                    self.open_console_surface(None);
                                } else if item.app_key == "awaken:explorer" {
                                    self.close_taskbar_popups();
                                    self.open_explorer_surface(None);
                                }
                            }
                        }
                        TaskbarAction::SwitchDesktop(id) => {
                            linux_kwin::switch_virtual_desktop(&id);
                        }
                        TaskbarAction::AddDesktop => {
                            linux_kwin::create_virtual_desktop();
                        }
                        TaskbarAction::SniClick(idx) => {
                            if let Some(item) = self.taskbar_vm.sni_items.get(idx) {
                                linux_kwin::sni_activate(
                                    &item.service,
                                    &item.object_path,
                                    x.round() as i32,
                                    y.round() as i32,
                                );
                            }
                        }
                        TaskbarAction::ToggleQuickSettings => {
                            self.toggle_quick_settings();
                        }
                        TaskbarAction::ToggleCalendar => {
                            self.toggle_calendar_popup();
                        }
                        TaskbarAction::ToggleMute => {
                            if let Some((v, m)) = linux_sys::toggle_master_mute() {
                                let pct = (v * 100.0).round() as u8;
                                self.taskbar_vm.volume_pct = Some(pct);
                                self.taskbar_vm.muted = m;
                                self.island_vm.master_vol_pct = Some(pct);
                                self.island_vm.master_muted = m;
                            }
                        }
                        TaskbarAction::Notifications => {
                            self.close_taskbar_popups();
                            self.island_vm.expanded = true;
                            self.island_vm.active_tab = IslandTab::Notifications;
                        }
                        TaskbarAction::ShowDesktop => {
                            self.close_taskbar_popups();
                            linux_sys::toggle_show_desktop();
                        }
                    }
                } else {
                    self.close_taskbar_popups();
                }
            }
            SurfaceRole::TaskbarPopup => {
                if let Some(act) = hit_test_popup(&self.tb_popup_hits, x, y) {
                    match act {
                        TaskbarPopupAction::FocusWindow(hwnd) => {
                            linux_kwin::activate_window(hwnd);
                            self.close_taskbar_popups();
                        }
                        TaskbarPopupAction::MinimizeWindow(hwnd) => {
                            linux_kwin::minimize_window(hwnd);
                            self.close_taskbar_popups();
                        }
                        TaskbarPopupAction::MaximizeWindow(hwnd) => {
                            linux_kwin::toggle_maximize_window(hwnd);
                            self.close_taskbar_popups();
                        }
                        TaskbarPopupAction::CloseWindow(hwnd) => {
                            linux_kwin::close_window(hwnd);
                            self.close_taskbar_popups();
                        }
                        TaskbarPopupAction::CloseAll(app_key) => {
                            if let Some(item) = self.taskbar_vm.items.iter().find(|i| i.app_key == app_key) {
                                for w in &item.windows {
                                    linux_kwin::close_window(w.hwnd);
                                }
                            }
                            self.close_taskbar_popups();
                        }
                        TaskbarPopupAction::LaunchNew(target) => {
                            if !target.is_empty() {
                                linux_sys::launch_app(&target);
                            }
                            self.close_taskbar_popups();
                        }
                        TaskbarPopupAction::TogglePin(app_key, target) => {
                            let _ = self.core.update_settings(|s| {
                                let norm_k = crate::taskbar_sys::normalize_app_key(&app_key);
                                if let Some(pos) = s.taskbar_pinned_apps.iter().position(|p| {
                                    crate::taskbar_sys::normalize_app_key(p) == norm_k
                                }) {
                                    s.taskbar_pinned_apps.remove(pos);
                                } else {
                                    s.taskbar_pinned_apps.push(target.clone());
                                }
                            });
                            self.close_taskbar_popups();
                        }
                        TaskbarPopupAction::OpenTaskbarSettings => {
                            self.close_taskbar_popups();
                            self.open_console_surface(Some(ConsoleTab::Settings));
                        }
                        TaskbarPopupAction::ToggleSysStats => {
                            let _ = self.core.update_settings(|s| {
                                s.taskbar_show_sys_stats = !s.taskbar_show_sys_stats;
                            });
                            self.close_taskbar_popups();
                        }
                        TaskbarPopupAction::TogglePlasmaPanel => {
                            let cur = self.core.settings().taskbar_hide_windows_bar;
                            let _ = self.core.update_settings(|s| s.taskbar_hide_windows_bar = !cur);
                            if !cur {
                                linux_sys::hide_kde_panels();
                            } else {
                                linux_sys::restore_kde_panels();
                            }
                            self.close_taskbar_popups();
                        }
                        TaskbarPopupAction::Dismiss => self.close_taskbar_popups(),
                    }
                } else {
                    self.close_taskbar_popups();
                }
            }
            SurfaceRole::QuickSettings => {
                if let Some(act) = hit_test_popup(&self.qs_hits, x, y) {
                    match act {
                        QuickSettingsAction::ToggleWifi => {
                            let next = !self.qs_vm.network.wifi_enabled;
                            self.qs_vm.network.wifi_enabled = next;
                            let tx = self.console_async_tx.clone();
                            let _ = std::thread::spawn(move || {
                                let _ = linux_kwin::toggle_wifi(next);
                                std::thread::sleep(Duration::from_millis(600));
                                let _ = tx.send(WaylandAsyncMsg::NetRefreshed(linux_kwin::poll_network_status()));
                            });
                        }
                        QuickSettingsAction::ToggleWifiList => {
                            self.qs_vm.wifi_expanded = !self.qs_vm.wifi_expanded;
                            self.qs_vm.bt_expanded = false;
                            self.qs_vm.audio_expanded = false;
                            if self.qs_vm.wifi_expanded {
                                let tx = self.console_async_tx.clone();
                                let _ = std::thread::spawn(move || {
                                    let _ = tx.send(WaylandAsyncMsg::WifiScanned(linux_kwin::scan_wifi_networks()));
                                });
                            }
                            self.resize_quick_settings_if_open();
                        }
                        QuickSettingsAction::ConnectWifi(ssid) => {
                            self.qs_vm.status_msg = Some(format!("Menghubungkan ke {ssid}..."));
                            let tx = self.console_async_tx.clone();
                            let _ = std::thread::spawn(move || {
                                let _ = linux_kwin::connect_wifi(&ssid);
                                let _ = tx.send(WaylandAsyncMsg::NetRefreshed(linux_kwin::poll_network_status()));
                            });
                        }
                        QuickSettingsAction::ToggleBluetooth => {
                            let next = !self.qs_vm.bt.powered;
                            self.qs_vm.bt.powered = next;
                            let tx = self.console_async_tx.clone();
                            let _ = std::thread::spawn(move || {
                                let _ = linux_kwin::toggle_bluetooth(next);
                                std::thread::sleep(Duration::from_millis(500));
                                let _ = tx.send(WaylandAsyncMsg::BtRefreshed(linux_kwin::poll_bluetooth_status()));
                            });
                        }
                        QuickSettingsAction::ToggleBtList => {
                            self.qs_vm.bt_expanded = !self.qs_vm.bt_expanded;
                            self.qs_vm.wifi_expanded = false;
                            self.qs_vm.audio_expanded = false;
                            self.resize_quick_settings_if_open();
                        }
                        QuickSettingsAction::ToggleBtDevice(mac, connect) => {
                            let tx = self.console_async_tx.clone();
                            let _ = std::thread::spawn(move || {
                                let _ = linux_kwin::set_bt_device_connected(&mac, connect);
                                let _ = tx.send(WaylandAsyncMsg::BtRefreshed(linux_kwin::poll_bluetooth_status()));
                            });
                        }
                        QuickSettingsAction::ToggleMute => {
                            if let Some((v, m)) = linux_sys::toggle_master_mute() {
                                let pct = (v * 100.0).round() as u8;
                                self.taskbar_vm.volume_pct = Some(pct);
                                self.taskbar_vm.muted = m;
                                self.qs_vm.volume_pct = Some(pct);
                                self.qs_vm.muted = m;
                            }
                        }
                        QuickSettingsAction::SetVolume(pct) => {
                            if let Some((v, m)) = linux_kwin::set_master_volume_pct(pct) {
                                let p = (v * 100.0).round() as u8;
                                self.taskbar_vm.volume_pct = Some(p);
                                self.taskbar_vm.muted = m;
                                self.qs_vm.volume_pct = Some(p);
                                self.qs_vm.muted = m;
                            }
                        }
                        QuickSettingsAction::ToggleAudioList => {
                            self.qs_vm.audio_expanded = !self.qs_vm.audio_expanded;
                            self.qs_vm.wifi_expanded = false;
                            self.qs_vm.bt_expanded = false;
                            self.resize_quick_settings_if_open();
                        }
                        QuickSettingsAction::SelectAudioOutput(id) => {
                            let _ = linux_sys::set_default_audio_output(&id);
                            self.spawn_audio_refresh();
                        }
                        QuickSettingsAction::SetBrightness(pct) => {
                            if let Some(p) = linux_kwin::set_brightness_pct(pct) {
                                self.qs_vm.brightness_pct = Some(p);
                                self.taskbar_vm.brightness_pct = Some(p);
                            }
                        }
                        QuickSettingsAction::ToggleTheme => {
                            let next_mode = if self.core.settings().theme_mode == "light" {
                                "dark"
                            } else {
                                "light"
                            };
                            let _ = self.core.update_settings(|s| s.theme_mode = next_mode.to_string());
                            self.qs_vm.is_dark = next_mode != "light";
                            self.refresh_data();
                        }
                        QuickSettingsAction::OpenAwakenSettings => {
                            self.close_taskbar_popups();
                            self.open_console_surface(Some(ConsoleTab::Settings));
                        }
                        QuickSettingsAction::OpenKdeSettings => {
                            self.close_taskbar_popups();
                            linux_sys::launch_app("systemsettings");
                        }
                    }
                } else {
                    self.close_taskbar_popups();
                }
            }
            SurfaceRole::CalendarPopup => {
                if let Some(act) = hit_test_popup(&self.cal_hits, x, y) {
                    match act {
                        CalendarAction::PrevMonth => {
                            if self.cal_vm.view_month == 1 {
                                self.cal_vm.view_month = 12;
                                self.cal_vm.view_year -= 1;
                            } else {
                                self.cal_vm.view_month -= 1;
                            }
                        }
                        CalendarAction::NextMonth => {
                            if self.cal_vm.view_month == 12 {
                                self.cal_vm.view_month = 1;
                                self.cal_vm.view_year += 1;
                            } else {
                                self.cal_vm.view_month += 1;
                            }
                        }
                        CalendarAction::GoToday => {
                            self.cal_vm.view_year = self.cal_vm.today_ymd.0;
                            self.cal_vm.view_month = self.cal_vm.today_ymd.1;
                        }
                        CalendarAction::OpenConsoleSchedule => {
                            self.close_taskbar_popups();
                            self.open_console_surface(Some(ConsoleTab::Alarms));
                        }
                    }
                } else {
                    self.close_taskbar_popups();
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
                        StartMenuAction::JumpLetter(ch) => {
                            let target = ch.to_ascii_lowercase();
                            if let Some(pos) = self
                                .apps
                                .iter()
                                .position(|a| a.name_lower.starts_with(target))
                            {
                                let max_s = self.start_max_scroll();
                                self.start_scroll_y = (pos as f32 * START_ROW_H).clamp(0.0, max_s);
                                self.start_query.clear();
                            }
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
                            if self.start_confirm_power == Some("restart") {
                                self.start_confirm_power = None;
                                self.start_surface = None;
                                self.start_configured = false;
                                linux_sys::restart_system();
                            } else {
                                self.start_confirm_power = Some("restart");
                            }
                        }
                        StartMenuAction::PowerShutdown => {
                            if self.start_confirm_power == Some("shutdown") {
                                self.start_confirm_power = None;
                                self.start_surface = None;
                                self.start_configured = false;
                                linux_sys::shutdown_system();
                            } else {
                                self.start_confirm_power = Some("shutdown");
                            }
                        }
                    }
                } else {
                    self.start_surface = None;
                    self.start_configured = false;
                }
            }
            SurfaceRole::Console => {
                if let Some(act) = console_hit_test(&self.console_hits, x, y) {
                    self.handle_console_action(act);
                } else {
                    self.console_vm.focused_field = None;
                }
            }
            SurfaceRole::Explorer => {
                if let Some(act) = explorer_hit_test(&self.explorer_hits, x, y) {
                    let is_ctx_click = matches!(
                        act,
                        ExplorerAction::ContextAction(_) | ExplorerAction::OpenWithLaunch(_)
                    );
                    if !is_ctx_click && self.explorer_vm.context_menu.is_some() {
                        self.explorer_vm.context_menu = None;
                    }
                    self.handle_explorer_action(act, self.modifiers.ctrl, is_dbl);
                } else {
                    self.explorer_vm.context_menu = None;
                }
            }
        }
    }

    fn handle_right_click(&mut self, role: SurfaceRole, x: f32, y: f32) {
        self.dirty = true;
        match role {
            SurfaceRole::Taskbar => {
                match taskbar_hit_test(&self.taskbar_hits, x, y) {
                    Some(TaskbarAction::AppClick(key)) => {
                        if let Some(item) =
                            self.taskbar_vm.items.iter().find(|i| i.app_key == key).cloned()
                        {
                            self.open_taskbar_popup(
                                TaskbarMenuKind::AppContext {
                                    app_key: item.app_key,
                                    display_name: item.display_name,
                                    exe_path: item.exe_path,
                                    pinned: item.pinned,
                                    windows: item.windows,
                                },
                                x,
                            );
                        }
                    }
                    Some(TaskbarAction::SniClick(idx)) => {
                        if let Some(item) = self.taskbar_vm.sni_items.get(idx) {
                            linux_kwin::sni_context_menu(
                                &item.service,
                                &item.object_path,
                                x.round() as i32,
                                y.round() as i32,
                            );
                        }
                    }
                    Some(TaskbarAction::ToggleQuickSettings) => {
                        let (vx0, vx1) = self.taskbar_vm.volume_zone_x;
                        if vx1 > vx0 && x >= vx0 && x <= vx1 {
                            if let Some((v, m)) = linux_sys::toggle_master_mute() {
                                let pct = (v * 100.0).round() as u8;
                                self.taskbar_vm.volume_pct = Some(pct);
                                self.taskbar_vm.muted = m;
                            }
                        }
                    }
                    None => {
                        let show_stats = self.core.settings().taskbar_show_sys_stats;
                        self.open_taskbar_popup(
                            TaskbarMenuKind::EmptyBar {
                                show_sys_stats: show_stats,
                            },
                            x,
                        );
                    }
                    _ => {}
                }
            }
            SurfaceRole::Explorer => {
                let hit = explorer_hit_test(&self.explorer_hits, x, y);
                match hit {
                    Some(ExplorerAction::SelectRow(idx)) | Some(ExplorerAction::OpenRow(idx)) => {
                        if let Some(entry) =
                            self.explorer_vm.active_pane().visible_entries.get(idx).cloned()
                        {
                            let pane = self.explorer_vm.active_pane_mut();
                            if !pane.selected.contains(&entry.path) {
                                pane.selected.clear();
                                pane.selected.insert(entry.path.clone());
                                pane.primary_idx = Some(idx);
                            }
                            self.build_explorer_context_menu(x, y, Some(entry.path));
                        }
                    }
                    _ => {
                        self.build_explorer_context_menu(x, y, None);
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_scroll(&mut self, role: SurfaceRole, x: f32, delta: f32) {
        if delta == 0.0 {
            return;
        }
        self.dirty = true;
        match role {
            SurfaceRole::Console => {
                self.console_vm.scroll_target_y =
                    (self.console_vm.scroll_target_y + delta * 1.2).clamp(0.0, 900.0);
            }
            SurfaceRole::Explorer => {
                let max_s = self.explorer_max_scroll();
                let tab = self.explorer_vm.active_pane_mut();
                tab.scroll_y = (tab.scroll_y + delta).clamp(0.0, max_s);
            }
            SurfaceRole::StartMenu => {
                let max_s = self.start_max_scroll();
                self.start_scroll_y = (self.start_scroll_y + delta).clamp(0.0, max_s);
            }
            SurfaceRole::Island => {
                self.island_vm.scroll_target_y =
                    (self.island_vm.scroll_target_y + delta).clamp(0.0, 600.0);
            }
            SurfaceRole::Taskbar => {
                let (vx0, vx1) = self.taskbar_vm.volume_zone_x;
                let (dx0, dx1) = self.taskbar_vm.desktop_zone_x;
                if vx1 > vx0 && x >= vx0 && x <= vx1 {
                    let step = if delta < 0.0 { 0.05 } else { -0.05 };
                    if let Some((v, m)) = linux_sys::step_master_volume(step) {
                        let pct = (v * 100.0).round() as u8;
                        self.taskbar_vm.volume_pct = Some(pct);
                        self.taskbar_vm.muted = m;
                        self.island_vm.master_vol_pct = Some(pct);
                        self.island_vm.master_muted = m;
                    }
                } else if dx1 > dx0 && x >= dx0 && x <= dx1 {
                    linux_kwin::step_virtual_desktop(delta > 0.0);
                }
            }
            SurfaceRole::Launcher
            | SurfaceRole::TaskbarPopup
            | SurfaceRole::QuickSettings
            | SurfaceRole::CalendarPopup => {}
        }
    }

    fn exec_island_action(&mut self, act: IslandAction) {
        match act {
            IslandAction::SelectTab(t) => {
                self.island_vm.ultra_mini = false;
                self.island_vm.expanded = true;
                self.island_vm.active_tab = t;
                self.island_vm.scroll_target_y = 0.0;
                self.island_vm.scroll_y = 0.0;
                self.island_vm.confirm_power = None;
                if t == IslandTab::Notifications {
                    self.core.alarm.mark_all_notifications_read();
                } else if t == IslandTab::Controls {
                    self.island_vm.sys_stats = linux_sys::sample_system_stats(&mut self.cpu_sampler);
                    let (bat, ac) = linux_sys::battery_status();
                    self.island_vm.battery_pct = bat;
                    self.island_vm.ac_plugged = ac;
                    if self.island_vm.control_subtab == ControlSubTab::Audio {
                        self.spawn_audio_refresh();
                    }
                }
            }
            IslandAction::Expand => {
                self.island_vm.ultra_mini = false;
                self.island_vm.expanded = true;
                self.island_vm.memory = linux_sys::memory_metrics();
                if self.island_vm.active_tab == IslandTab::Controls {
                    self.island_vm.sys_stats = linux_sys::sample_system_stats(&mut self.cpu_sampler);
                }
            }
            IslandAction::Collapse => {
                self.island_vm.expanded = false;
                self.island_vm.hovered = false;
                self.island_vm.scroll_target_y = 0.0;
                self.island_vm.scroll_y = 0.0;
                self.island_vm.confirm_power = None;
            }
            IslandAction::OpenConsole(tab) => {
                self.island_vm.expanded = false;
                self.island_vm.hovered = false;
                self.open_console_surface(tab);
            }
            IslandAction::ToggleMicMute => {
                let _ = self.core.toggle_mic_mute();
            }
            IslandAction::DismissAlarm { mark_habit } => {
                let _ = self.core.dismiss_active_alarm(mark_habit, false);
                self.island_vm.active_alarm = None;
            }
            IslandAction::SnoozeAlarm => {
                let _ = self.core.snooze_active_alarm();
                self.island_vm.active_alarm = None;
            }
            IslandAction::ToastPrev => {
                if !self.island_vm.toast_queue.is_empty() {
                    self.island_vm.toast_idx = if self.island_vm.toast_idx == 0 {
                        self.island_vm.toast_queue.len() - 1
                    } else {
                        self.island_vm.toast_idx - 1
                    };
                    self.island_vm.toast_progress = 1.0;
                }
            }
            IslandAction::ToastNext => {
                if !self.island_vm.toast_queue.is_empty() {
                    self.island_vm.toast_idx =
                        (self.island_vm.toast_idx + 1) % self.island_vm.toast_queue.len();
                    self.island_vm.toast_progress = 1.0;
                }
            }
            IslandAction::ToastDismiss => {
                self.island_vm.advance_or_dismiss_toast();
            }
            IslandAction::ToastJump(tab, console) => {
                self.island_vm.advance_or_dismiss_toast();
                if let Some(ct) = console {
                    self.island_vm.expanded = false;
                    self.open_console_surface(Some(ct));
                } else if let Some(it) = tab {
                    self.island_vm.expanded = true;
                    self.island_vm.active_tab = it;
                }
            }
            IslandAction::LogHabitDone(hid) => {
                let today = finance::today_local_ymd();
                let _ = self.core.log_habit(&hid, &today, "done", "");
                if let Ok(snap) = self.core.snapshot() {
                    self.island_vm.snapshot = Some(snap);
                }
            }
            IslandAction::MarkAllRead => {
                self.core.alarm.mark_all_notifications_read();
            }
            IslandAction::DismissNotif(id) => {
                self.core.alarm.dismiss_notification(&id);
            }
            IslandAction::ClearNotifs => {
                self.core.alarm.clear_all_notifications();
            }
            IslandAction::ToggleNotchMode => {
                let _ = self.core.update_settings(|s| s.notch_mode = !s.notch_mode);
                let s = self.core.settings();
                self.island_vm.settings = s.clone();
                self.console_vm.settings = s;
            }
            IslandAction::CycleMonitorMode => {
                let _ = self.core.cycle_monitor_mode();
                let s = self.core.settings();
                self.island_vm.settings = s.clone();
                self.console_vm.settings = s;
            }
            IslandAction::ToggleTheme => {
                let _ = self.core.update_settings(|s| {
                    s.theme_mode = if s.theme_mode == "light" {
                        "dark".into()
                    } else {
                        "light".into()
                    };
                });
                let s = self.core.settings();
                self.island_vm.settings = s.clone();
                self.console_vm.settings = s.clone();
                self.taskbar_vm.is_dark = s.theme_mode != "light";
                self.explorer_vm.is_dark = s.theme_mode != "light";
            }
            IslandAction::ToggleFullscreenHide => {
                let _ = self
                    .core
                    .update_settings(|s| s.fullscreen_auto_hide = !s.fullscreen_auto_hide);
                let s = self.core.settings();
                self.island_vm.settings = s.clone();
                self.console_vm.settings = s;
            }
            IslandAction::ToggleAutostart => {
                let _ = self.core.update_settings(|s| s.auto_start = !s.auto_start);
                let s = self.core.settings();
                self.island_vm.settings = s.clone();
                self.console_vm.settings = s;
            }
            IslandAction::ToggleAutoLyrics => {
                let _ = self.core.update_settings(|s| s.auto_lyrics = !s.auto_lyrics);
                let s = self.core.settings();
                self.island_vm.settings = s.clone();
                self.console_vm.settings = s;
            }
            IslandAction::ToggleLyricsTranslate => {
                let _ = self
                    .core
                    .update_settings(|s| s.lyrics_translate = !s.lyrics_translate);
                let s = self.core.settings();
                self.island_vm.settings = s.clone();
                self.console_vm.settings = s;
            }
            IslandAction::ToggleLyricsLang => {
                let _ = self.core.update_settings(|s| {
                    s.lyrics_lang = if s.lyrics_lang == "en" { "id" } else { "en" }.into();
                });
                let s = self.core.settings();
                self.island_vm.settings = s.clone();
                self.console_vm.settings = s;
            }
            IslandAction::ToggleDiscordJockieLyrics => {
                let _ = self
                    .core
                    .update_settings(|s| s.discord_jockie_lyrics = !s.discord_jockie_lyrics);
                let s = self.core.settings();
                self.island_vm.settings = s.clone();
                self.console_vm.settings = s;
            }
            IslandAction::ToggleHudOsd => {
                let _ = self.core.update_settings(|s| s.hud_osd = !s.hud_osd);
                let s = self.core.settings();
                self.island_vm.settings = s.clone();
                self.console_vm.settings = s;
            }
            IslandAction::ToggleDownloadsPill => {
                let _ = self
                    .core
                    .update_settings(|s| s.show_downloads_pill = !s.show_downloads_pill);
                let s = self.core.settings();
                self.island_vm.settings = s.clone();
                self.console_vm.settings = s;
            }
            IslandAction::MediaPlayPause => linux_sys::media_play_pause(),
            IslandAction::MediaNext => linux_sys::media_next(),
            IslandAction::MediaPrev => linux_sys::media_prev(),
            IslandAction::MediaSeekBar => {}
            IslandAction::RedetectDiscordSong => {
                self.core.request_discord_song_reprobe();
                self.island_vm.lyric_loading = true;
            }
            IslandAction::LyricsOffsetDelta(delta) => {
                self.island_vm.lyric_offset =
                    ((self.island_vm.lyric_offset + delta) * 10.0).round() / 10.0;
                self.island_vm.lyric_offset = self.island_vm.lyric_offset.clamp(-10.0, 10.0);
                self.island_vm.recompute_active_lyric();
            }
            IslandAction::LyricsNextCandidate => {}
            IslandAction::SelectControlSubTab(st) => {
                self.island_vm.control_subtab = st;
                self.island_vm.confirm_power = None;
                if st == ControlSubTab::Audio {
                    self.spawn_audio_refresh();
                } else if st == ControlSubTab::System {
                    self.island_vm.sys_stats = linux_sys::sample_system_stats(&mut self.cpu_sampler);
                }
            }
            IslandAction::CyclePingHost => {
                self.island_vm.ping_host_idx =
                    (self.island_vm.ping_host_idx + 1) % PING_HOSTS.len();
                self.island_vm.ping_ms = None;
                self.spawn_ping();
            }
            IslandAction::RunPingNow => {
                self.spawn_ping();
            }
            IslandAction::SelectAudioOutput(id) => {
                if linux_sys::set_default_audio_output(&id) {
                    self.spawn_audio_refresh();
                }
            }
            IslandAction::RefreshAudioOutputs => {
                self.spawn_audio_refresh();
            }
            IslandAction::VolumeStep(d) => {
                if let Some((v, m)) = linux_sys::step_master_volume(d) {
                    let pct = (v * 100.0).round() as u8;
                    self.island_vm.master_vol_pct = Some(pct);
                    self.island_vm.master_muted = m;
                    self.taskbar_vm.volume_pct = Some(pct);
                    self.taskbar_vm.muted = m;
                }
            }
            IslandAction::ToggleMasterMute => {
                if let Some((v, m)) = linux_sys::toggle_master_mute() {
                    let pct = (v * 100.0).round() as u8;
                    self.island_vm.master_vol_pct = Some(pct);
                    self.island_vm.master_muted = m;
                    self.taskbar_vm.volume_pct = Some(pct);
                    self.taskbar_vm.muted = m;
                }
            }
            IslandAction::OpenDownloadsFolder => {
                let dir = linux_sys::home_dir().join("Downloads");
                if dir.is_dir() {
                    let _ = linux_sys::shell_open(&dir.to_string_lossy());
                }
            }
            IslandAction::PowerLock => {
                self.island_vm.expanded = false;
                linux_sys::lock_workstation();
            }
            IslandAction::PowerSleep => {
                self.island_vm.expanded = false;
                linux_sys::sleep_system();
            }
            IslandAction::PowerRestart => {
                if self.island_vm.confirm_power == Some("restart") {
                    self.island_vm.confirm_power = None;
                    linux_sys::restart_system();
                } else {
                    self.island_vm.confirm_power = Some("restart");
                }
            }
            IslandAction::PowerShutdown => {
                if self.island_vm.confirm_power == Some("shutdown") {
                    self.island_vm.confirm_power = None;
                    linux_sys::shutdown_system();
                } else {
                    self.island_vm.confirm_power = Some("shutdown");
                }
            }
            IslandAction::CancelPowerConfirm => {
                self.island_vm.confirm_power = None;
            }
            IslandAction::SyncNow => {
                self.core.sync_all_peers_async(|_| {});
            }
            IslandAction::Quit => {
                self.core.request_exit();
                self.exit = true;
            }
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
            LauncherAction::SyncLan => {
                self.core.sync_all_peers_async(|_| {});
            }
        }
    }
}

impl CompositorHandler for AwakenWayland {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        new_factor: i32,
    ) {
        let scale = new_factor.clamp(1, 3);
        let Some(role) = self.role_for_surface(surface) else {
            return;
        };
        match role {
            SurfaceRole::Island => self.island_scale = scale,
            SurfaceRole::Taskbar
            | SurfaceRole::TaskbarPopup
            | SurfaceRole::QuickSettings
            | SurfaceRole::CalendarPopup => self.taskbar_scale = scale,
            SurfaceRole::Launcher => self.launcher_scale = scale,
            SurfaceRole::StartMenu => self.start_scale = scale,
            SurfaceRole::Console => self.console_scale = scale,
            SurfaceRole::Explorer => self.explorer_scale = scale,
        }
        surface.set_buffer_scale(scale);
        self.dirty = true;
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
        } else if self.tb_popup_surface.as_ref().is_some_and(|s| s == layer) {
            self.tb_popup_surface = None;
            self.tb_popup_configured = false;
            self.tb_popup_kind = None;
        } else if self.qs_surface.as_ref().is_some_and(|s| s == layer) {
            self.qs_surface = None;
            self.qs_configured = false;
        } else if self.cal_surface.as_ref().is_some_and(|s| s == layer) {
            self.cal_surface = None;
            self.cal_configured = false;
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
        } else if self.tb_popup_surface.as_ref().is_some_and(|s| s == layer) {
            self.tb_popup_configured = true;
        } else if self.qs_surface.as_ref().is_some_and(|s| s == layer) {
            self.qs_configured = true;
        } else if self.cal_surface.as_ref().is_some_and(|s| s == layer) {
            self.cal_configured = true;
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
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    let pos = (ev.position.0 as f32, ev.position.1 as f32);
                    self.pointer_pos = pos;
                    match role {
                        Some(SurfaceRole::Island) => {
                            self.island_vm.hovered = true;
                            self.island_vm.hover_pos = Some(pos);
                        }
                        Some(SurfaceRole::Taskbar) => {
                            self.taskbar_vm.hover_pos = Some(pos);
                        }
                        Some(SurfaceRole::Console) => {
                            self.console_vm.hover_pos = Some(pos);
                            let st_hover = self
                                .console_hits
                                .iter()
                                .rev()
                                .find(|h| {
                                    pos.0 >= h.x
                                        && pos.0 <= h.x + h.w
                                        && pos.1 >= h.y
                                        && pos.1 <= h.y + h.h
                                })
                                .and_then(|h| match h.action {
                                    ConsoleAction::SelectScreenTimeDay(idx) => Some(idx),
                                    _ => None,
                                });
                            self.console_vm.screen_time_hover_idx = st_hover;
                        }
                        Some(SurfaceRole::Explorer) => {
                            self.explorer_vm.hover_pos = Some(pos);
                        }
                        Some(SurfaceRole::Launcher)
                        | Some(SurfaceRole::StartMenu)
                        | Some(SurfaceRole::TaskbarPopup)
                        | Some(SurfaceRole::QuickSettings)
                        | Some(SurfaceRole::CalendarPopup)
                        | None => {}
                    }
                    self.dirty = true;
                }
                PointerEventKind::Leave { .. } => {
                    match role {
                        Some(SurfaceRole::Island) => {
                            self.island_vm.hovered = false;
                            self.island_vm.hover_pos = None;
                        }
                        Some(SurfaceRole::Taskbar) => {
                            self.taskbar_vm.hover_pos = None;
                        }
                        Some(SurfaceRole::Console) => {
                            self.console_vm.hover_pos = None;
                            self.console_vm.screen_time_hover_idx = None;
                        }
                        Some(SurfaceRole::Explorer) => {
                            self.explorer_vm.hover_pos = None;
                        }
                        Some(SurfaceRole::Launcher)
                        | Some(SurfaceRole::StartMenu)
                        | Some(SurfaceRole::TaskbarPopup)
                        | Some(SurfaceRole::QuickSettings)
                        | Some(SurfaceRole::CalendarPopup)
                        | None => {}
                    }
                    self.dirty = true;
                }
                PointerEventKind::Press { button: 272, .. } => {
                    if let Some(r) = role {
                        self.handle_click(r, ev.position.0 as f32, ev.position.1 as f32);
                    }
                }
                PointerEventKind::Press { button: 273, .. } => {
                    if let Some(r) = role {
                        self.handle_right_click(r, ev.position.0 as f32, ev.position.1 as f32);
                    }
                }
                PointerEventKind::Axis { vertical, .. } => {
                    let delta = if vertical.discrete != 0 {
                        vertical.discrete as f32 * 40.0
                    } else {
                        vertical.absolute as f32
                    };
                    if let Some(r) = role {
                        self.handle_scroll(r, ev.position.0 as f32, delta);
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
            Some(SurfaceRole::TaskbarPopup)
            | Some(SurfaceRole::QuickSettings)
            | Some(SurfaceRole::CalendarPopup) => {
                if event.keysym == Keysym::Escape {
                    self.close_taskbar_popups();
                    self.dirty = true;
                }
            }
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
                        self.launcher_items =
                            build_results(&self.launcher_query, &self.core, &self.apps);
                    }
                    Keysym::v | Keysym::V if self.modifiers.ctrl => {
                        if append_clipboard_sanitized(&mut self.launcher_query, 256) {
                            self.launcher_selected = 0;
                            self.launcher_items =
                                build_results(&self.launcher_query, &self.core, &self.apps);
                        }
                    }
                    _ => {
                        if let Some(txt) = event.utf8 {
                            if !self.modifiers.ctrl
                                && !self.modifiers.alt
                                && !txt.chars().any(|c| c.is_control())
                            {
                                self.launcher_query.push_str(&txt);
                                self.launcher_selected = 0;
                                self.launcher_items =
                                    build_results(&self.launcher_query, &self.core, &self.apps);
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
                    Keysym::Return => {
                        let tokens: Vec<String> = self
                            .start_query
                            .split_whitespace()
                            .map(|s| s.to_ascii_lowercase())
                            .collect();
                        if let Some(app) = self
                            .apps
                            .iter()
                            .find(|a| tokens.iter().all(|t| a.name_lower.contains(t)))
                        {
                            linux_sys::launch_app(&app.target_path.to_string_lossy());
                            self.start_surface = None;
                            self.start_configured = false;
                        }
                    }
                    Keysym::BackSpace => {
                        self.start_query.pop();
                        self.start_scroll_y = 0.0;
                    }
                    _ => {
                        if let Some(txt) = event.utf8 {
                            if !self.modifiers.ctrl
                                && !self.modifiers.alt
                                && !txt.chars().any(|c| c.is_control())
                            {
                                self.start_query.push_str(&txt);
                                self.start_scroll_y = 0.0;
                            }
                        }
                    }
                }
                self.dirty = true;
            }
            Some(SurfaceRole::Console) => {
                let ctrl = self.modifiers.ctrl;
                let shift = self.modifiers.shift;
                if self.console_vm.form != FormKind::None {
                    match event.keysym {
                        Keysym::Escape => {
                            self.console_vm.form = FormKind::None;
                            self.console_vm.focused_field = None;
                        }
                        Keysym::Return => {
                            self.submit_console_form();
                        }
                        Keysym::Tab | Keysym::ISO_Left_Tab => {
                            let count = form_field_count(self.console_vm.form);
                            if count > 0 {
                                const FIDS: [FieldId; 5] = [
                                    FieldId::F0,
                                    FieldId::F1,
                                    FieldId::F2,
                                    FieldId::F3,
                                    FieldId::F4,
                                ];
                                let cur_idx = match self.console_vm.focused_field {
                                    Some(FieldId::F0) => 0,
                                    Some(FieldId::F1) => 1,
                                    Some(FieldId::F2) => 2,
                                    Some(FieldId::F3) => 3,
                                    Some(FieldId::F4) => 4,
                                    _ => 0,
                                };
                                let next_idx = if event.keysym == Keysym::ISO_Left_Tab || shift {
                                    if cur_idx == 0 {
                                        count - 1
                                    } else {
                                        cur_idx - 1
                                    }
                                } else {
                                    (cur_idx + 1) % count
                                };
                                self.console_vm.focused_field = Some(FIDS[next_idx]);
                            }
                        }
                        Keysym::BackSpace => {
                            if let Some(buf) = self.console_vm.active_field_mut() {
                                buf.pop();
                            }
                        }
                        Keysym::v | Keysym::V if ctrl => {
                            if let Some(buf) = self.console_vm.active_field_mut() {
                                let _ = append_clipboard_sanitized(buf, 512);
                            }
                        }
                        Keysym::a | Keysym::A if ctrl => {
                            if let Some(buf) = self.console_vm.active_field_mut() {
                                buf.clear();
                            }
                        }
                        _ => {
                            if let Some(txt) = event.utf8 {
                                if !ctrl
                                    && !self.modifiers.alt
                                    && !txt.chars().any(|c| c.is_control())
                                {
                                    if let Some(buf) = self.console_vm.active_field_mut() {
                                        if buf.len() + txt.len() <= 512 {
                                            buf.push_str(&txt);
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else if ctrl && matches!(event.keysym, Keysym::k | Keysym::K) {
                    self.handle_console_action(ConsoleAction::FocusSearch);
                } else if self.console_vm.focused_field == Some(FieldId::Search) {
                    match event.keysym {
                        Keysym::Escape => {
                            self.console_vm.notif_search.clear();
                            self.console_vm.focused_field = None;
                        }
                        Keysym::BackSpace => {
                            self.console_vm.notif_search.pop();
                        }
                        Keysym::v | Keysym::V if ctrl => {
                            let _ =
                                append_clipboard_sanitized(&mut self.console_vm.notif_search, 256);
                        }
                        _ => {
                            if let Some(txt) = event.utf8 {
                                if !ctrl
                                    && !self.modifiers.alt
                                    && !txt.chars().any(|c| c.is_control())
                                    && self.console_vm.notif_search.len() + txt.len() <= 256
                                {
                                    self.console_vm.notif_search.push_str(&txt);
                                }
                            }
                        }
                    }
                } else if event.keysym == Keysym::Escape {
                    self.console_window = None;
                    self.console_configured = false;
                }
                self.dirty = true;
            }
            Some(SurfaceRole::Explorer) => {
                let ctrl = self.modifiers.ctrl;
                let shift = self.modifiers.shift;
                let alt = self.modifiers.alt;

                if self.explorer_vm.modal != ExplorerModal::None {
                    match event.keysym {
                        Keysym::Escape => {
                            self.handle_explorer_action(ExplorerAction::CancelModal, false, false);
                        }
                        Keysym::Return => {
                            self.handle_explorer_action(ExplorerAction::SubmitModal, false, false);
                        }
                        Keysym::BackSpace => {
                            self.explorer_vm.modal_input.pop();
                        }
                        Keysym::v | Keysym::V if ctrl => {
                            let _ =
                                append_clipboard_sanitized(&mut self.explorer_vm.modal_input, 256);
                        }
                        _ => {
                            if let Some(txt) = event.utf8 {
                                if !ctrl
                                    && !alt
                                    && !txt.chars().any(|c| c.is_control())
                                    && self.explorer_vm.modal_input.len() + txt.len() <= 256
                                {
                                    self.explorer_vm.modal_input.push_str(&txt);
                                }
                            }
                        }
                    }
                    self.dirty = true;
                    return;
                }

                match self.explorer_vm.focus {
                    FocusTarget::AddressBar => match event.keysym {
                        Keysym::Escape => {
                            self.explorer_vm.address_input =
                                self.explorer_vm.current().path.to_string_lossy().to_string();
                            self.explorer_vm.focus = FocusTarget::List;
                        }
                        Keysym::Return => {
                            let target = PathBuf::from(self.explorer_vm.address_input.trim());
                            self.navigate_explorer(target, true);
                        }
                        Keysym::BackSpace => {
                            self.explorer_vm.address_input.pop();
                        }
                        Keysym::v | Keysym::V if ctrl => {
                            let _ = append_clipboard_sanitized(
                                &mut self.explorer_vm.address_input,
                                512,
                            );
                        }
                        _ => {
                            if let Some(txt) = event.utf8 {
                                if !ctrl
                                    && !alt
                                    && !txt.chars().any(|c| c.is_control())
                                    && self.explorer_vm.address_input.len() + txt.len() <= 512
                                {
                                    self.explorer_vm.address_input.push_str(&txt);
                                }
                            }
                        }
                    },
                    FocusTarget::SearchBar => match event.keysym {
                        Keysym::Escape => {
                            {
                                let tab = self.explorer_vm.current_mut();
                                tab.search_query.clear();
                                tab.is_recursive_results = false;
                                tab.apply_filter_and_sort();
                            }
                            self.explorer_vm.focus = FocusTarget::List;
                        }
                        Keysym::BackSpace => {
                            self.explorer_vm.current_mut().search_query.pop();
                            self.apply_explorer_search_live();
                        }
                        Keysym::v | Keysym::V if ctrl => {
                            if append_clipboard_sanitized(
                                &mut self.explorer_vm.current_mut().search_query,
                                256,
                            ) {
                                self.apply_explorer_search_live();
                            }
                        }
                        Keysym::Return => {
                            self.apply_explorer_search_live();
                        }
                        _ => {
                            if let Some(txt) = event.utf8 {
                                if !ctrl && !alt && !txt.chars().any(|c| c.is_control()) {
                                    let tab = self.explorer_vm.current_mut();
                                    if tab.search_query.len() + txt.len() <= 256 {
                                        tab.search_query.push_str(&txt);
                                        self.apply_explorer_search_live();
                                    }
                                }
                            }
                        }
                    },
                    FocusTarget::ModalInput => {}
                    FocusTarget::List => match event.keysym {
                        Keysym::Escape if self.explorer_vm.context_menu.is_some() => {
                            self.explorer_vm.context_menu = None;
                        }
                        Keysym::t | Keysym::T if ctrl => {
                            self.handle_explorer_action(ExplorerAction::NewTab, false, false);
                        }
                        Keysym::w | Keysym::W if ctrl => {
                            let i = self.explorer_vm.active_tab;
                            self.handle_explorer_action(ExplorerAction::CloseTab(i), false, false);
                        }
                        Keysym::l | Keysym::L if ctrl => {
                            self.handle_explorer_action(ExplorerAction::StartEditPath, false, false);
                        }
                        Keysym::d | Keysym::D if alt => {
                            self.handle_explorer_action(ExplorerAction::StartEditPath, false, false);
                        }
                        Keysym::f | Keysym::F if ctrl => {
                            self.handle_explorer_action(ExplorerAction::FocusSearch, false, false);
                        }
                        Keysym::n | Keysym::N if ctrl && shift => {
                            self.handle_explorer_action(ExplorerAction::OpenNewFolderModal, false, false);
                        }
                        Keysym::n | Keysym::N if ctrl && alt => {
                            self.handle_explorer_action(ExplorerAction::OpenNewFileModal, false, false);
                        }
                        Keysym::h | Keysym::H if ctrl => {
                            self.handle_explorer_action(ExplorerAction::ToggleHidden, false, false);
                        }
                        Keysym::_1 if ctrl => {
                            self.explorer_vm.view_mode = ExplorerViewMode::Details;
                        }
                        Keysym::_2 if ctrl => {
                            self.explorer_vm.view_mode = ExplorerViewMode::Grid;
                            self.queue_visible_thumbnails();
                        }
                        Keysym::a | Keysym::A if ctrl => {
                            let pane = self.explorer_vm.active_pane_mut();
                            pane.selected = pane.visible_entries.iter().map(|e| e.path.clone()).collect();
                        }
                        Keysym::c | Keysym::C if ctrl && shift => {
                            if let Some(p) = self.explorer_vm.active_pane().selected.iter().next() {
                                if linux_sys::clipboard_set_text(&p.to_string_lossy()) {
                                    self.explorer_vm.toast = Some("Path disalin".into());
                                }
                            }
                        }
                        Keysym::c | Keysym::C if ctrl => {
                            let paths: Vec<PathBuf> = self.explorer_vm.active_pane().selected.iter().cloned().collect();
                            if !paths.is_empty() {
                                explorer_ops::sync_uris_to_wayland_clipboard(&paths);
                                self.explorer_vm.toast = Some(format!("{} item disalin", paths.len()));
                                self.explorer_vm.clipboard = Some(FileClipboard { mode: ClipboardMode::Copy, paths });
                            }
                        }
                        Keysym::x | Keysym::X if ctrl => {
                            let paths: Vec<PathBuf> = self.explorer_vm.active_pane().selected.iter().cloned().collect();
                            if !paths.is_empty() {
                                self.explorer_vm.toast = Some(format!("{} item dipotong", paths.len()));
                                self.explorer_vm.clipboard = Some(FileClipboard { mode: ClipboardMode::Cut, paths });
                            }
                        }
                        Keysym::v | Keysym::V if ctrl => {
                            self.trigger_explorer_paste();
                        }
                        Keysym::d | Keysym::D if ctrl => {
                            let paths: Vec<PathBuf> = self.explorer_vm.active_pane().selected.iter().cloned().collect();
                            if !paths.is_empty() {
                                if let Ok(created) = explorer_ops::duplicate_paths(&paths) {
                                    self.explorer_vm.toast = Some(format!("{} item diduplikasi", created.len()));
                                    self.reload_current_explorer_tab();
                                }
                            }
                        }
                        Keysym::z | Keysym::Z if ctrl => {
                            if let Some(op) = self.explorer_undo.pop() {
                                match explorer_ops::perform_undo(op) {
                                    Ok(msg) => {
                                        self.explorer_vm.toast = Some(msg);
                                        self.reload_current_explorer_tab();
                                    }
                                    Err(e) => {
                                        self.explorer_vm.toast = Some(e);
                                    }
                                }
                            } else {
                                self.explorer_vm.toast = Some("Tidak ada aksi untuk dibatalkan".into());
                            }
                        }
                        Keysym::Tab if self.explorer_vm.current().split_pane.is_some() => {
                            let right = !self.explorer_vm.current().active_pane_right;
                            self.handle_explorer_action(ExplorerAction::SelectPane(right), false, false);
                        }
                        Keysym::F2 => {
                            self.open_explorer_rename_selected();
                        }
                        Keysym::F3 => {
                            self.handle_explorer_action(ExplorerAction::ToggleSplitView, false, false);
                        }
                        Keysym::F4 => {
                            self.handle_explorer_action(ExplorerAction::OpenTerminalHere, false, false);
                        }
                        Keysym::F5 => {
                            if self.explorer_vm.current().inactive_pane_path().is_some()
                                && !self.explorer_vm.active_pane().selected.is_empty()
                                && !shift
                            {
                                self.execute_context_command(ContextMenuCommand::CopyToOtherPane);
                            } else {
                                self.handle_explorer_action(ExplorerAction::Refresh, false, false);
                            }
                        }
                        Keysym::F6 => {
                            if self.explorer_vm.current().inactive_pane_path().is_some()
                                && !self.explorer_vm.active_pane().selected.is_empty()
                            {
                                self.execute_context_command(ContextMenuCommand::MoveToOtherPane);
                            }
                        }
                        Keysym::F11 => {
                            self.handle_explorer_action(ExplorerAction::TogglePreviewPanel, false, false);
                        }
                        Keysym::Return if alt => {
                            self.open_explorer_properties();
                        }
                        Keysym::Delete if shift => {
                            let paths: Vec<PathBuf> = self.explorer_vm.active_pane().selected.iter().cloned().collect();
                            if !paths.is_empty() {
                                self.explorer_vm.modal = ExplorerModal::ConfirmPermanentDelete(paths);
                            }
                        }
                        Keysym::Delete => {
                            self.delete_explorer_selected();
                        }
                        Keysym::Left if alt => {
                            self.handle_explorer_action(ExplorerAction::Back, false, false);
                        }
                        Keysym::Right if alt => {
                            self.handle_explorer_action(ExplorerAction::Forward, false, false);
                        }
                        Keysym::Up if alt => {
                            self.handle_explorer_action(ExplorerAction::Up, false, false);
                        }
                        Keysym::BackSpace => {
                            self.handle_explorer_action(ExplorerAction::Up, false, false);
                        }
                        Keysym::Up => {
                            let len = self.explorer_vm.active_pane().visible_entries.len();
                            if len > 0 {
                                let next = self.explorer_vm.active_pane().primary_idx.map(|i| i.saturating_sub(1)).unwrap_or(0);
                                if let Some(p) = self.explorer_vm.active_pane().visible_entries.get(next).map(|e| e.path.clone()) {
                                    let tab = self.explorer_vm.active_pane_mut();
                                    tab.selected.clear();
                                    tab.selected.insert(p);
                                    tab.primary_idx = Some(next);
                                    let row_top = next as f32 * ROW_H;
                                    if row_top < tab.scroll_y {
                                        tab.scroll_y = row_top;
                                    }
                                    self.load_preview_for_selected();
                                }
                            }
                        }
                        Keysym::Down => {
                            let len = self.explorer_vm.active_pane().visible_entries.len();
                            if len > 0 {
                                let next = self.explorer_vm.active_pane().primary_idx.map(|i| (i + 1).min(len - 1)).unwrap_or(0);
                                if let Some(p) = self.explorer_vm.active_pane().visible_entries.get(next).map(|e| e.path.clone()) {
                                    let max_s = self.explorer_max_scroll();
                                    let tab = self.explorer_vm.active_pane_mut();
                                    tab.selected.clear();
                                    tab.selected.insert(p);
                                    tab.primary_idx = Some(next);
                                    let row_bot = (next + 1) as f32 * ROW_H;
                                    let vis_h = (self.explorer_h as f32 - TAB_BAR_H - TOOLBAR_H - HEADER_H - STATUS_H).max(ROW_H);
                                    if row_bot > tab.scroll_y + vis_h {
                                        tab.scroll_y = (row_bot - vis_h).clamp(0.0, max_s);
                                    }
                                    self.load_preview_for_selected();
                                }
                            }
                        }
                        Keysym::Home => {
                            self.explorer_vm.active_pane_mut().scroll_y = 0.0;
                        }
                        Keysym::End => {
                            let max_s = self.explorer_max_scroll();
                            self.explorer_vm.active_pane_mut().scroll_y = max_s;
                        }
                        Keysym::Return => {
                            if let Some(idx) = self.explorer_vm.active_pane().primary_idx {
                                self.handle_explorer_action(ExplorerAction::OpenRow(idx), false, true);
                            }
                        }
                        _ => {}
                    },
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
