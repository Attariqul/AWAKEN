#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use clap::Parser;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "awaken-desktop", version, about = "AWAKEN Native Dynamic Island & Console")]
struct Args {
    #[arg(long)]
    background: bool,
    #[arg(long)]
    relaunch: bool,
    #[arg(long)]
    render_preview: Option<PathBuf>,
    #[arg(long)]
    generate_icons: Option<PathBuf>,
    #[arg(long)]
    probe_discord_song: Option<PathBuf>,
    #[arg(long)]
    restore_taskbar: bool,
    #[arg(long, num_args = 0..=1, default_missing_value = "")]
    explorer: Option<PathBuf>,
    #[arg(long)]
    toggle_launcher: bool,
    #[arg(long)]
    toggle_start_menu: bool,
    #[arg(long)]
    toggle_console: bool,
    #[arg(long)]
    toggle_taskbar: bool,
    #[arg(long)]
    toggle_island: bool,
}

fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        awaken_desktop_lib::restore_windows_taskbar_emergency();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let data_dir = dir.join("data");
                let _ = std::fs::create_dir_all(&data_dir);
                let log_path = data_dir.join("crash.log");
                let loc = info
                    .location()
                    .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                    .unwrap_or_else(|| "unknown".into());
                let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
                    (*s).to_string()
                } else if let Some(s) = info.payload().downcast_ref::<String>() {
                    s.clone()
                } else {
                    "non-string panic payload".into()
                };
                let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
                let entry = format!("[{ts}] v{} panic at {loc}: {msg}\n", env!("CARGO_PKG_VERSION"));
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&log_path)
                {
                    use std::io::Write;
                    let _ = f.write_all(entry.as_bytes());
                }
            }
        }
        prev(info);
    }));
}

fn main() {
    install_panic_hook();
    let args = Args::parse();
    if let Err(err) = awaken_desktop_lib::run_app(awaken_desktop_lib::RunOptions {
        background: args.background,
        relaunch: args.relaunch,
        render_preview: args.render_preview,
        generate_icons: args.generate_icons,
        probe_discord_song: args.probe_discord_song,
        restore_taskbar: args.restore_taskbar,
        explorer: args.explorer,
        toggle_launcher: args.toggle_launcher,
        toggle_start_menu: args.toggle_start_menu,
        toggle_console: args.toggle_console,
        toggle_taskbar: args.toggle_taskbar,
        toggle_island: args.toggle_island,
    }) {
        eprintln!("AWAKEN error: {err}");
        std::process::exit(1);
    }
}
