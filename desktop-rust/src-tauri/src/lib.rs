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
mod finance;
mod gfx;
mod island_ui;
mod island_win;
mod lyrics;
mod media_privacy;
mod models;
mod schedule_import;
mod screen_time;
mod streak;
mod sync;
mod tests;
mod win32_notch;
mod win_audio;
mod win_media;
mod win_notifications;
mod win_sys;

use std::path::PathBuf;

pub fn run_app(
    background: bool,
    relaunch: bool,
    render_preview: Option<PathBuf>,
    generate_icons: Option<PathBuf>,
) -> Result<(), String> {
    if relaunch {
        win_sys::wait_for_previous_instance_exit(5_000);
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
