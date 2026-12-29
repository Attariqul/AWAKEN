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
mod explorer_ui;
mod explorer_win;
mod file_index;
mod finance;
mod gfx;
mod island_ui;
mod island_win;
mod launcher;
mod lyrics;
mod media_privacy;
mod models;
mod schedule_import;
mod screen_time;
mod shazam;
mod start_menu;
mod streak;
mod sync;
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

pub fn restore_windows_taskbar_emergency() {
    taskbar_sys::restore_windows_taskbar_emergency();
}

pub fn run_app(
    background: bool,
    relaunch: bool,
    render_preview: Option<PathBuf>,
    generate_icons: Option<PathBuf>,
    probe_discord_song: Option<PathBuf>,
    restore_taskbar: bool,
    explorer: Option<PathBuf>,
) -> Result<(), String> {
    if restore_taskbar {
        taskbar_sys::restore_windows_taskbar_emergency();
        return Ok(());
    }

    if relaunch {
        win_sys::wait_for_previous_instance_exit(5_000);
    }

    if let Some(exp_path) = explorer {
        let initial = if exp_path.as_os_str().is_empty() {
            None
        } else {
            Some(exp_path)
        };
        return explorer_win::run_standalone(initial);
    }

    if let Some(out_path) = probe_discord_song {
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

    if let Some(icons_dir) = generate_icons {
        return gfx::generate_brand_icon_assets(&icons_dir);
    }

    if let Some(out_dir) = render_preview {
        return island_win::render_preview_suite(&out_dir);
    }

    if !win_sys::try_acquire_single_instance() {
        let _ = win_sys::focus_existing_instance(!background);
        return Ok(());
    }

    let core = app_core::AppCore::initialize()?;
    core.start_background_services();
    island_win::run(core, !background)
}
