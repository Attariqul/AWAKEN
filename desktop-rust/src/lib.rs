mod ai_tokens;
mod alarm;
mod anim;
mod app_core;
mod console_ui;
mod console_win;
mod crypto;
mod db;
mod discord_jockie;
mod events;
mod explorer_fs;
mod explorer_ops;
mod explorer_ui;
mod explorer_win;
mod file_index;
mod finance;
mod gfx;
mod island_ui;
mod island_win;
mod launcher;
#[cfg(any(target_os = "linux", test))]
mod linux_icons;
#[cfg(any(target_os = "linux", test))]
mod linux_kwin;
#[cfg(any(target_os = "linux", test))]
mod linux_sys;
#[cfg(target_os = "linux")]
mod linux_wayland;
mod lyrics;
mod media_privacy;
mod models;
mod schedule_import;
mod screen_time;
mod shazam;
mod start_menu;
mod streak;
mod sync;
#[cfg(any(target_os = "linux", test))]
mod taskbar_popups;
mod taskbar_sys;
mod taskbar_ui;
mod taskbar_win;
mod tests;
mod win32_notch;
mod win_audio;
mod win_media;
mod win_notifications;
mod win_sys;

use std::path::PathBuf;

pub struct RunOptions {
    pub background: bool,
    pub relaunch: bool,
    pub render_preview: Option<PathBuf>,
    pub generate_icons: Option<PathBuf>,
    pub probe_discord_song: Option<PathBuf>,
    pub restore_taskbar: bool,
    pub explorer: Option<PathBuf>,
    pub toggle_launcher: bool,
    pub toggle_start_menu: bool,
    pub toggle_console: bool,
    pub toggle_taskbar: bool,
    pub toggle_island: bool,
}

pub fn restore_windows_taskbar_emergency() {
    taskbar_sys::restore_windows_taskbar_emergency();
}

pub fn run_app(opts: RunOptions) -> Result<(), String> {
    if opts.restore_taskbar {
        taskbar_sys::restore_windows_taskbar_emergency();
        return Ok(());
    }

    if let Some(cmd) = ipc_toggle_command(&opts) {
        #[cfg(target_os = "linux")]
        {
            return linux_sys::send_ipc_command(cmd);
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = cmd;
            let _ = win_sys::focus_existing_instance(opts.toggle_console);
            return Ok(());
        }
    }

    if opts.relaunch {
        win_sys::wait_for_previous_instance_exit(5_000);
    }

    if let Some(exp_path) = opts.explorer {
        let raw = exp_path.to_string_lossy().to_string();
        #[cfg(target_os = "linux")]
        {
            let ipc_cmd = if raw.trim().is_empty() {
                "open_explorer".to_string()
            } else {
                format!("open_explorer:{raw}")
            };
            if linux_sys::send_ipc_command(&ipc_cmd).is_ok() {
                return Ok(());
            }
            let initial = if raw.trim().is_empty() {
                None
            } else {
                Some(explorer_ops::resolve_explorer_arg(&raw).0)
            };
            return explorer_win::run_standalone(initial);
        }
        #[cfg(not(target_os = "linux"))]
        {
            let initial = if exp_path.as_os_str().is_empty() {
                None
            } else {
                Some(exp_path)
            };
            return explorer_win::run_standalone(initial);
        }
    }

    if let Some(out_path) = opts.probe_discord_song {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| format!("Tokio init error: {e}"))?;
        let report = discord_jockie::probe_discord_song_once(&rt)?;
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        std::fs::write(&out_path, report).map_err(|e| e.to_string())?;
        return Ok(());
    }

    if let Some(icons_dir) = opts.generate_icons {
        return gfx::generate_brand_icon_assets(&icons_dir);
    }

    if let Some(out_dir) = opts.render_preview {
        return island_win::render_preview_suite(&out_dir);
    }

    if !win_sys::try_acquire_single_instance() {
        let _ = win_sys::focus_existing_instance(!opts.background);
        return Ok(());
    }

    let core = app_core::AppCore::initialize()?;
    core.start_background_services();
    island_win::run(core, !opts.background)
}

fn ipc_toggle_command(opts: &RunOptions) -> Option<&'static str> {
    if opts.toggle_launcher {
        Some("toggle_launcher")
    } else if opts.toggle_start_menu {
        Some("toggle_start_menu")
    } else if opts.toggle_console {
        Some("toggle_console")
    } else if opts.toggle_taskbar {
        Some("toggle_taskbar")
    } else if opts.toggle_island {
        Some("toggle_island")
    } else {
        None
    }
}
