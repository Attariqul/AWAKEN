use crate::ai_tokens::AiTokenMonitor;
use crate::alarm::AlarmEngine;
use crate::crypto;
use crate::db::AppDatabase;
use crate::discord_jockie::DiscordJockieMonitor;
use crate::events::{AppEvent, EventBus};
use crate::finance;
use crate::media_privacy::MediaPrivacyMonitor;
use crate::models::*;
use crate::schedule_import;
use crate::screen_time::{ScreenTimeSummary, ScreenTimeTracker};
use crate::streak;
use crate::sync::{self, SyncManager};
use crate::win32_notch;
use crate::win_notifications::{self, WinNotificationRouter};
use crate::win_sys;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

fn default_true() -> bool {
    true
}

fn default_taskbar_height() -> u32 {
    46
}

fn default_taskbar_pinned() -> Vec<String> {
    vec!["awaken:console".to_string(), "awaken:explorer".to_string()]
}

fn default_lyrics_lang() -> String {
    "id".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IslandSettings {
    pub theme_mode: String,
    pub notch_mode: bool,
    pub monitor_mode: String,
    pub fullscreen_auto_hide: bool,
    pub auto_start: bool,
    #[serde(default = "default_true")]
    pub auto_lyrics: bool,
    #[serde(default)]
    pub lyrics_translate: bool,
    #[serde(default = "default_lyrics_lang")]
    pub lyrics_lang: String,
    #[serde(default = "default_true")]
    pub hud_osd: bool,
    #[serde(default = "default_true")]
    pub show_downloads_pill: bool,
    #[serde(default)]
    pub discord_jockie_lyrics: bool,
    #[serde(default = "default_true")]
    pub custom_taskbar_enabled: bool,
    #[serde(default = "default_true")]
    pub taskbar_hide_windows_bar: bool,
    #[serde(default = "default_taskbar_height")]
    pub taskbar_height: u32,
    #[serde(default = "default_true")]
    pub taskbar_show_sys_stats: bool,
    #[serde(default = "default_taskbar_pinned")]
    pub taskbar_pinned_apps: Vec<String>,
    #[serde(default)]
    pub explorer_favorites: Vec<String>,
    #[serde(default)]
    pub explorer_show_hidden: bool,
    #[serde(default = "default_true")]
    pub launcher_hotkey_enabled: bool,
    #[serde(default)]
    pub file_index_roots: Vec<String>,
}

impl Default for IslandSettings {
    fn default() -> Self {
        Self {
            theme_mode: "dark".to_string(),
            notch_mode: true,
            monitor_mode: "primary".to_string(),
            fullscreen_auto_hide: true,
            auto_start: win_sys::is_autostart_enabled(),
            auto_lyrics: true,
            lyrics_translate: false,
            lyrics_lang: default_lyrics_lang(),
            hud_osd: true,
            show_downloads_pill: true,
            discord_jockie_lyrics: false,
            custom_taskbar_enabled: true,
            taskbar_hide_windows_bar: true,
            taskbar_height: default_taskbar_height(),
            taskbar_show_sys_stats: true,
            taskbar_pinned_apps: default_taskbar_pinned(),
            explorer_favorites: Vec::new(),
            explorer_show_hidden: false,
            launcher_hotkey_enabled: true,
            file_index_roots: Vec::new(),
        }
    }
}

impl IslandSettings {
    pub fn load(db: &AppDatabase) -> Self {
        let theme_mode = db
            .get_meta("theme_mode")
            .ok()
            .flatten()
            .filter(|m| m == "light" || m == "dark")
            .unwrap_or_else(|| "dark".to_string());
        let notch_mode = db
            .get_meta("island_notch_mode")
            .ok()
            .flatten()
            .map(|v| v != "0" && v != "false")
            .unwrap_or(true);
        let monitor_mode = db
            .get_meta("island_monitor_mode")
            .ok()
            .flatten()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "primary".to_string());
        let fullscreen_auto_hide = db
            .get_meta("island_fullscreen_hide")
            .ok()
            .flatten()
            .map(|v| v != "0" && v != "false")
            .unwrap_or(true);
        let auto_lyrics = db
            .get_meta("island_auto_lyrics")
            .ok()
            .flatten()
            .map(|v| v != "0" && v != "false")
            .unwrap_or(true);
        let lyrics_translate = db
            .get_meta("island_lyrics_translate")
            .ok()
            .flatten()
            .map(|v| v == "1" || v == "true")
            .unwrap_or(false);
        let lyrics_lang = db
            .get_meta("island_lyrics_lang")
            .ok()
            .flatten()
            .filter(|v| v == "id" || v == "en")
            .unwrap_or_else(default_lyrics_lang);
        let hud_osd = db
            .get_meta("island_hud_osd")
            .ok()
            .flatten()
            .map(|v| v != "0" && v != "false")
            .unwrap_or(true);
        let show_downloads_pill = db
            .get_meta("island_show_downloads_pill")
            .ok()
            .flatten()
            .map(|v| v != "0" && v != "false")
            .unwrap_or(true);
        let discord_jockie_lyrics = db
            .get_meta("island_discord_jockie_lyrics")
            .ok()
            .flatten()
            .map(|v| v == "1" || v == "true")
            .unwrap_or(false);
        let custom_taskbar_enabled = db
            .get_meta("taskbar_enabled")
            .ok()
            .flatten()
            .map(|v| v != "0" && v != "false")
            .unwrap_or(true);
        let taskbar_hide_windows_bar = db
            .get_meta("taskbar_hide_win_bar")
            .ok()
            .flatten()
            .map(|v| v != "0" && v != "false")
            .unwrap_or(true);
        let taskbar_height = db
            .get_meta("taskbar_height")
            .ok()
            .flatten()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or_else(default_taskbar_height)
            .clamp(38, 64);
        let taskbar_show_sys_stats = db
            .get_meta("taskbar_show_sys_stats")
            .ok()
            .flatten()
            .map(|v| v != "0" && v != "false")
            .unwrap_or(true);
        let taskbar_pinned_apps = db
            .get_meta("taskbar_pinned_apps")
            .ok()
            .flatten()
            .and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok())
            .unwrap_or_else(default_taskbar_pinned);
        let explorer_favorites = db
            .get_meta("explorer_favorites")
            .ok()
            .flatten()
            .and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok())
            .unwrap_or_default();
        let explorer_show_hidden = db
            .get_meta("explorer_show_hidden")
            .ok()
            .flatten()
            .map(|v| v == "1" || v == "true")
            .unwrap_or(false);
        let launcher_hotkey_enabled = db
            .get_meta("launcher_hotkey_enabled")
            .ok()
            .flatten()
            .map(|v| v != "0" && v != "false")
            .unwrap_or(true);
        let file_index_roots = db
            .get_meta("file_index_roots")
            .ok()
            .flatten()
            .and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok())
            .unwrap_or_default();
        let auto_start = win_sys::is_autostart_enabled();
        Self {
            theme_mode,
            notch_mode,
            monitor_mode,
            fullscreen_auto_hide,
            auto_start,
            auto_lyrics,
            lyrics_translate,
            lyrics_lang,
            hud_osd,
            show_downloads_pill,
            discord_jockie_lyrics,
            custom_taskbar_enabled,
            taskbar_hide_windows_bar,
            taskbar_height,
            taskbar_show_sys_stats,
            taskbar_pinned_apps,
            explorer_favorites,
            explorer_show_hidden,
            launcher_hotkey_enabled,
            file_index_roots,
        }
    }

    pub fn save(&self, db: &AppDatabase) -> Result<(), String> {
        db.set_meta("theme_mode", &self.theme_mode)?;
        db.set_meta("island_notch_mode", if self.notch_mode { "1" } else { "0" })?;
        db.set_meta("island_monitor_mode", &self.monitor_mode)?;
        db.set_meta(
            "island_fullscreen_hide",
            if self.fullscreen_auto_hide { "1" } else { "0" },
        )?;
        db.set_meta("island_auto_lyrics", if self.auto_lyrics { "1" } else { "0" })?;
        db.set_meta(
            "island_lyrics_translate",
            if self.lyrics_translate { "1" } else { "0" },
        )?;
        db.set_meta(
            "island_lyrics_lang",
            if self.lyrics_lang == "en" { "en" } else { "id" },
        )?;
        db.set_meta("island_hud_osd", if self.hud_osd { "1" } else { "0" })?;
        db.set_meta(
            "island_show_downloads_pill",
            if self.show_downloads_pill { "1" } else { "0" },
        )?;
        db.set_meta(
            "island_discord_jockie_lyrics",
            if self.discord_jockie_lyrics { "1" } else { "0" },
        )?;
        db.set_meta(
            "taskbar_enabled",
            if self.custom_taskbar_enabled { "1" } else { "0" },
        )?;
        db.set_meta(
            "taskbar_hide_win_bar",
            if self.taskbar_hide_windows_bar { "1" } else { "0" },
        )?;
        db.set_meta("taskbar_height", &self.taskbar_height.clamp(38, 64).to_string())?;
        db.set_meta(
            "taskbar_show_sys_stats",
            if self.taskbar_show_sys_stats { "1" } else { "0" },
        )?;
        if let Ok(json) = serde_json::to_string(&self.taskbar_pinned_apps) {
            db.set_meta("taskbar_pinned_apps", &json)?;
        }
        if let Ok(json) = serde_json::to_string(&self.explorer_favorites) {
            db.set_meta("explorer_favorites", &json)?;
        }
        db.set_meta(
            "explorer_show_hidden",
            if self.explorer_show_hidden { "1" } else { "0" },
        )?;
        db.set_meta(
            "launcher_hotkey_enabled",
            if self.launcher_hotkey_enabled { "1" } else { "0" },
        )?;
        if let Ok(json) = serde_json::to_string(&self.file_index_roots) {
            db.set_meta("file_index_roots", &json)?;
        }
        let _ = win_sys::set_autostart_enabled(self.auto_start);
        Ok(())
    }
}

pub struct AppCore {
    pub db: AppDatabase,
    pub sync: SyncManager,
    pub alarm: AlarmEngine,
    pub privacy: MediaPrivacyMonitor,
    pub notif_router: WinNotificationRouter,
    pub ai_tokens: AiTokenMonitor,
    pub screen_time: ScreenTimeTracker,
    pub discord_jockie: DiscordJockieMonitor,
    pub discord_jockie_enabled: Arc<AtomicBool>,
    pub file_index: crate::file_index::FileIndex,
    pub events: EventBus,
    pub rt: tokio::runtime::Runtime,
    pub force_exit: Arc<AtomicBool>,
    settings: Mutex<IslandSettings>,
}

impl AppCore {
    pub fn initialize() -> Result<Arc<Self>, String> {
        let db = AppDatabase::open_default()?;
        let events = EventBus::new();
        let sync = SyncManager::new(db.clone(), events.clone());
        let alarm = AlarmEngine::new(db.clone(), sync.clone(), events.clone());
        let privacy = MediaPrivacyMonitor::new();
        let settings = IslandSettings::load(&db);
        let discord_jockie_enabled =
            Arc::new(AtomicBool::new(settings.discord_jockie_lyrics && settings.auto_lyrics));
        let notif_router = WinNotificationRouter::new(db.clone(), alarm.clone())
            .with_discord_jockie_flag(discord_jockie_enabled.clone());
        let discord_jockie = DiscordJockieMonitor::new(discord_jockie_enabled.clone());
        let ai_tokens = AiTokenMonitor::new(db.clone(), alarm.clone());
        let screen_time = ScreenTimeTracker::new(db.clone());
        let file_index = crate::file_index::FileIndex::new();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("awaken-rt")
            .build()
            .map_err(|e| format!("Gagal membuat Tokio runtime: {e}"))?;

        Ok(Arc::new(Self {
            db,
            sync,
            alarm,
            privacy,
            notif_router,
            ai_tokens,
            screen_time,
            discord_jockie,
            discord_jockie_enabled,
            file_index,
            events,
            rt,
            force_exit: Arc::new(AtomicBool::new(false)),
            settings: Mutex::new(settings),
        }))
    }

    pub fn start_background_services(&self) {
        let handle = self.rt.handle();
        self.alarm.start_background_loops(handle);
        self.ai_tokens.start(handle, self.events.clone());
        self.privacy
            .start(self.events.clone(), self.force_exit.clone());
        self.notif_router
            .start(self.events.clone(), self.force_exit.clone());
        self.screen_time
            .start(self.events.clone(), self.force_exit.clone());
        self.discord_jockie
            .start(handle.clone(), self.events.clone(), self.force_exit.clone());
        self.file_index
            .start(self.settings().file_index_roots, self.force_exit.clone());
        win32_notch::set_hud_osd_enabled(self.settings().hud_osd);
        win32_notch::start_shortcut_thread(self.events.clone(), self.force_exit.clone());
    }

    pub fn set_smtc_playing(&self, playing: bool) {
        self.discord_jockie.set_smtc_playing(playing);
    }

    pub fn request_discord_song_reprobe(&self) {
        self.discord_jockie.request_reprobe();
    }

    pub fn set_fullscreen_game_mode(&self, active: bool) {
        self.discord_jockie.set_fullscreen_paused(active);
    }

    pub fn screen_time_summary(&self) -> Result<ScreenTimeSummary, String> {
        let today = finance::today_local_ymd();
        self.db.get_screen_time_summary(&today, 14)
    }

    pub fn request_exit(&self) {
        self.force_exit.store(true, Ordering::SeqCst);
        crate::taskbar_sys::restore_windows_taskbar_emergency();
        self.sync.stop_host();
        self.sync.disconnect_ws();
        win32_notch::stop_shortcut_thread();
        self.events.emit(AppEvent::RequestExit);
    }

    pub fn settings(&self) -> IslandSettings {
        self.settings.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn update_settings<F: FnOnce(&mut IslandSettings)>(&self, f: F) -> Result<IslandSettings, String> {
        let (prev, next) = {
            let mut g = self.settings.lock().map_err(|e| e.to_string())?;
            let prev = g.clone();
            f(&mut g);
            g.taskbar_height = g.taskbar_height.clamp(38, 64);
            (prev, g.clone())
        };
        next.save(&self.db)?;
        self.discord_jockie_enabled.store(
            next.discord_jockie_lyrics && next.auto_lyrics,
            Ordering::Relaxed,
        );
        win32_notch::set_hud_osd_enabled(next.hud_osd);
        let taskbar_changed = prev.custom_taskbar_enabled != next.custom_taskbar_enabled
            || prev.taskbar_hide_windows_bar != next.taskbar_hide_windows_bar
            || prev.taskbar_height != next.taskbar_height
            || prev.taskbar_show_sys_stats != next.taskbar_show_sys_stats
            || prev.taskbar_pinned_apps != next.taskbar_pinned_apps
            || prev.theme_mode != next.theme_mode
            || prev.monitor_mode != next.monitor_mode
            || prev.fullscreen_auto_hide != next.fullscreen_auto_hide;
        self.events.emit(AppEvent::SettingsChanged);
        if taskbar_changed {
            self.events.emit(AppEvent::TaskbarSettingsChanged);
        }
        Ok(next)
    }

    pub fn cycle_monitor_mode(&self) -> Result<IslandSettings, String> {
        let mons = win_sys::enumerate_monitors();
        let mut modes: Vec<String> = vec!["primary".to_string(), "cursor".to_string()];
        for m in &mons {
            modes.push(format!("monitor_{}", m.index));
        }
        self.update_settings(|s| {
            let pos = modes
                .iter()
                .position(|m| m == &s.monitor_mode)
                .unwrap_or(0);
            s.monitor_mode = modes[(pos + 1) % modes.len()].clone();
        })
    }

    pub fn snapshot(&self) -> Result<AppSnapshot, String> {
        let today = finance::today_local_ymd();
        let wallets = self.db.get_wallets(false)?;
        let all_wallets = self.db.get_wallets(true)?;
        let txs = self.db.get_transactions()?;
        let budgets = self.db.get_budgets()?;
        let habits = self.db.get_habits(false)?;
        let habit_logs = self.db.get_habit_logs()?;
        let alarms = self.db.get_alarms()?;
        let quiet_hours = self.db.get_quiet_hours()?;
        let schedule_items = self.db.get_schedule_items()?;
        let paired_devices = self.db.get_paired_devices()?;
        let sync_logs = self.db.get_sync_logs(50)?;

        let wallet_balances = finance::calculate_all_wallet_balances(&all_wallets, &txs);
        let cash_flow = finance::calculate_cash_flow_summary(&wallets, &txs, &today);
        let budget_progresses = budgets
            .iter()
            .map(|b| finance::calculate_budget_progress(b, &txs, &today))
            .collect();
        let mut habit_streaks = HashMap::new();
        for h in &habits {
            habit_streaks.insert(h.id.clone(), streak::evaluate_habit(h, &habit_logs, &today));
        }
        let theme_mode = self.settings().theme_mode;
        let notification_rules = self.db.get_notification_app_rules()?;
        let notification_access = self.notif_router.access_info();
        let ai_accounts = self.db.get_ai_accounts()?;

        Ok(AppSnapshot {
            device_id: self.db.local_device_id.clone(),
            device_name: self.db.local_device_name.clone(),
            platform: self.db.local_platform.clone(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            local_ips: self.sync.get_local_lan_ips(),
            wallets,
            wallet_balances,
            transactions: txs,
            budgets,
            budget_progresses,
            cash_flow,
            habits,
            habit_logs,
            habit_streaks,
            alarms,
            quiet_hours,
            schedule_items,
            paired_devices,
            sync_logs,
            host_active: self.sync.is_host_active(),
            connected_ws_peer_id: self.sync.connected_ws_peer_id(),
            theme_mode,
            media_privacy: self.privacy.current(),
            notification_rules,
            notification_access,
            ai_accounts,
        })
    }

    pub fn finance_timeline(
        &self,
        timeline: &str,
        reference_ymd: Option<&str>,
        period_offset: i32,
    ) -> Result<FinanceTimelineSeries, String> {
        let today = finance::today_local_ymd();
        let ref_date = reference_ymd.unwrap_or(&today);
        let txs = self.db.get_transactions()?;
        Ok(finance::calculate_timeline_series(
            &txs,
            timeline,
            ref_date,
            period_offset,
        ))
    }

    pub fn toggle_mic_mute(&self) -> Result<MediaPrivacyStatus, String> {
        self.privacy.toggle_mic_mute(&self.events)
    }

    // ---- Finance ----
    pub fn create_wallet(&self, name: &str, wallet_type: &str, initial_balance: i64) -> Result<Wallet, String> {
        let w = self.db.create_wallet(name, wallet_type, initial_balance)?;
        self.events.emit(AppEvent::DataChanged);
        Ok(w)
    }

    pub fn delete_wallet(&self, id: &str) -> Result<(), String> {
        self.db.soft_delete_wallet(id)?;
        self.events.emit(AppEvent::DataChanged);
        Ok(())
    }

    pub fn create_transaction(
        &self,
        wallet_id: &str,
        transfer_to_wallet_id: Option<&str>,
        tx_type: &str,
        category: &str,
        amount: i64,
        tx_date: &str,
        note: &str,
    ) -> Result<Transaction, String> {
        let tx = self.db.create_transaction(
            wallet_id,
            transfer_to_wallet_id,
            tx_type,
            category,
            amount,
            tx_date,
            note,
        )?;
        self.alarm.check_reminders_and_budgets();
        self.events.emit(AppEvent::DataChanged);
        Ok(tx)
    }

    pub fn delete_transaction(&self, id: &str) -> Result<(), String> {
        self.db.soft_delete_transaction(id)?;
        self.events.emit(AppEvent::DataChanged);
        Ok(())
    }

    pub fn export_transactions_csv(&self) -> Result<String, String> {
        let wallets = self.db.get_wallets(true)?;
        let txs = self.db.get_transactions()?;
        let csv = finance::export_transactions_csv(&wallets, &txs);
        let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
        let out_path = self.db.data_dir.join(format!("awaken_transaksi_{stamp}.csv"));
        std::fs::write(&out_path, csv).map_err(|e| e.to_string())?;
        Ok(out_path.to_string_lossy().to_string())
    }

    pub fn create_budget(&self, category: &str, period_type: &str, limit_amount: i64) -> Result<Budget, String> {
        let b = self.db.create_budget(category, period_type, limit_amount, 1)?;
        self.events.emit(AppEvent::DataChanged);
        Ok(b)
    }

    pub fn delete_budget(&self, id: &str) -> Result<(), String> {
        self.db.soft_delete_budget(id)?;
        self.events.emit(AppEvent::DataChanged);
        Ok(())
    }

    // ---- Habits ----
    pub fn create_habit(
        &self,
        title: &str,
        category: &str,
        schedule_type: &str,
        weekdays: Vec<u32>,
        freeze_quota: i64,
    ) -> Result<Habit, String> {
        let cfg = if schedule_type == "specific_days" {
            serde_json::json!({ "weekdays": weekdays })
        } else {
            serde_json::json!({})
        };
        let today = finance::today_local_ymd();
        let h = self
            .db
            .create_habit(title, category, schedule_type, cfg, &today, freeze_quota)?;
        self.events.emit(AppEvent::DataChanged);
        Ok(h)
    }

    pub fn log_habit(&self, habit_id: &str, log_date: &str, status: &str, note: &str) -> Result<(), String> {
        self.db.upsert_habit_log(habit_id, log_date, status, note)?;
        self.events.emit(AppEvent::DataChanged);
        Ok(())
    }

    pub fn delete_habit(&self, id: &str) -> Result<(), String> {
        self.db.soft_delete_habit(id)?;
        self.events.emit(AppEvent::DataChanged);
        Ok(())
    }

    // ---- Alarms & Schedules ----
    pub fn create_alarm(
        &self,
        title: &str,
        time_hhmm: &str,
        repeat_rule: &str,
        weekdays: Vec<u32>,
        snooze_min: i64,
        sync_dismiss: bool,
        linked_habit_id: Option<&str>,
    ) -> Result<Alarm, String> {
        let cfg = if repeat_rule == "specific_days" {
            serde_json::json!({ "weekdays": weekdays })
        } else if repeat_rule == "alternate_day" {
            serde_json::json!({ "anchor_date": finance::today_local_ymd() })
        } else {
            serde_json::json!({})
        };
        let a = self.db.create_alarm(
            title,
            time_hhmm,
            repeat_rule,
            cfg,
            snooze_min,
            sync_dismiss,
            linked_habit_id,
        )?;
        self.events.emit(AppEvent::DataChanged);
        Ok(a)
    }

    pub fn toggle_alarm_enabled(&self, id: &str, enabled: bool) -> Result<(), String> {
        self.db.set_alarm_enabled(id, enabled)?;
        self.events.emit(AppEvent::DataChanged);
        Ok(())
    }

    pub fn delete_alarm(&self, id: &str) -> Result<(), String> {
        self.db.soft_delete_alarm(id)?;
        self.events.emit(AppEvent::DataChanged);
        Ok(())
    }

    pub fn save_quiet_hours(&self, config: &QuietHoursConfig) -> Result<(), String> {
        self.db.save_quiet_hours(config)?;
        self.events.emit(AppEvent::DataChanged);
        Ok(())
    }

    pub fn trigger_test_alarm(&self, alarm_id: &str) -> Result<(), String> {
        let alarms = self.db.get_alarms()?;
        let alarm = alarms
            .into_iter()
            .find(|a| a.id == alarm_id)
            .ok_or_else(|| "Alarm tidak ditemukan.".to_string())?;
        self.alarm.trigger_alarm_now(alarm);
        Ok(())
    }

    pub fn dismiss_active_alarm(&self, mark_habit_done: bool, from_remote: bool) -> Result<(), String> {
        self.alarm.dismiss_active_alarm(mark_habit_done, from_remote)
    }

    pub fn snooze_active_alarm(&self) -> Result<(), String> {
        self.alarm.snooze_active_alarm()
    }

    pub fn create_schedule_item(&self, input: ScheduleItemInput) -> Result<(usize, usize), String> {
        let res = self.db.import_schedule_batch(&[input], true)?;
        self.events.emit(AppEvent::DataChanged);
        Ok(res)
    }

    pub fn import_schedule_file(&self, file_path: &PathBuf) -> Result<(usize, usize), String> {
        let items = schedule_import::import_schedule_from_file(file_path)?;
        let res = self.db.import_schedule_batch(&items, true)?;
        self.events.emit(AppEvent::DataChanged);
        Ok(res)
    }

    pub fn delete_schedule_item(&self, id: &str) -> Result<(), String> {
        self.db.soft_delete_schedule_item(id)?;
        self.events.emit(AppEvent::DataChanged);
        Ok(())
    }

    // ---- Notifications ----
    pub fn scan_windows_notification_apps(&self) -> Result<Vec<NotificationAppRule>, String> {
        let rules = self.notif_router.scan_and_sync_registry_apps()?;
        self.events.emit(AppEvent::NotificationRulesUpdated);
        Ok(rules)
    }

    pub fn update_notification_app_rule(&self, rule: &NotificationAppRule) -> Result<NotificationAppRule, String> {
        self.notif_router.save_rule_and_apply_registry(&self.events, rule)
    }

    pub fn request_notification_access(&self) -> Result<NotificationAccessInfo, String> {
        self.notif_router.request_access(&self.events)
    }

    pub fn register_sparse_package_identity(&self, relaunch: bool) -> Result<String, String> {
        let msg = win_notifications::run_sparse_identity_registration(relaunch)?;
        if relaunch && win_notifications::has_current_package_identity().is_none() {
            self.request_exit();
        } else {
            self.notif_router.notify_wake();
            let _info = self.notif_router.access_info();
            self.events.emit(AppEvent::NotificationAccessChanged);
        }
        Ok(msg)
    }

    pub fn open_windows_notification_settings(&self) -> Result<(), String> {
        win_notifications::open_windows_notification_settings_uri()
    }

    pub fn simulate_app_notification(&self, app_id: &str) -> Result<String, String> {
        let existing = self.db.get_notification_app_rule(app_id)?;
        let disp = existing
            .as_ref()
            .map(|r| r.display_name.clone())
            .unwrap_or_else(|| win_notifications::friendly_name_from_aumid(app_id));
        let (rule, outcome) = self.notif_router.route_incoming_notification(
            &self.events,
            app_id,
            Some(&disp),
            "Pesan Uji Routing",
            &format!("Simulasi notifikasi masuk dari {} untuk verifikasi Dynamic Island.", disp),
        )?;
        if !outcome.add_to_notch_inbox {
            Ok(format!("{} berstatus Notch = OFF (diabaikan).", rule.display_name))
        } else if outcome.trigger_auto_peek {
            Ok(format!("{} -> Auto-Peek tampil & tersimpan di Notifikasi.", rule.display_name))
        } else {
            Ok(format!("{} -> tersimpan senyap di tab Notifikasi.", rule.display_name))
        }
    }

    // ---- AI Tokens ----
    pub fn get_ai_usage_history(&self, account_id: &str, limit: usize) -> Result<Vec<AiUsageSnapshot>, String> {
        self.db.get_ai_usage_history(account_id, limit)
    }

    pub fn test_ai_account_async(&self, input: AiProviderAccountInput, on_done: impl FnOnce(Result<AiUsageSnapshot, String>) + Send + 'static) {
        let monitor = self.ai_tokens.clone();
        self.rt.spawn(async move {
            let res = monitor.test_connection(&input).await;
            on_done(res);
        });
    }

    pub fn save_ai_account_async(&self, input: AiProviderAccountInput, on_done: impl FnOnce(Result<AiProviderAccount, String>) + Send + 'static) {
        let monitor = self.ai_tokens.clone();
        let events = self.events.clone();
        self.rt.spawn(async move {
            let res = monitor.save_account(&events, input).await;
            on_done(res);
        });
    }

    pub fn delete_ai_account(&self, id: &str) -> Result<(), String> {
        self.ai_tokens.delete_account(&self.events, id)
    }

    pub fn refresh_ai_account_async(&self, id: String, on_done: impl FnOnce(Result<AiUsageSnapshot, String>) + Send + 'static) {
        let monitor = self.ai_tokens.clone();
        let events = self.events.clone();
        self.rt.spawn(async move {
            let res = monitor.refresh_account(&events, &id).await;
            on_done(res);
        });
    }

    pub fn refresh_all_ai_accounts_async(&self, on_done: impl FnOnce(Result<usize, String>) + Send + 'static) {
        let monitor = self.ai_tokens.clone();
        let events = self.events.clone();
        self.rt.spawn(async move {
            let res = monitor.refresh_all(&events).await;
            on_done(res);
        });
    }

    // ---- LAN Sync & Encrypted Backup ----
    pub fn toggle_host_mode_async(&self, enable: bool, on_done: impl FnOnce(Result<bool, String>) + Send + 'static) {
        let sync = self.sync.clone();
        let alarm = self.alarm.clone();
        let events = self.events.clone();
        self.rt.spawn(async move {
            let res = if enable {
                match sync.start_host(sync::DEFAULT_SYNC_PORT).await {
                    Ok(_) => {
                        alarm.push_notification(
                            "sync_activity",
                            "Mode Sync Host Aktif",
                            "Server LAN aktif di port 54321.",
                            None,
                        );
                        events.emit(AppEvent::DataChanged);
                        Ok(true)
                    }
                    Err(e) => Err(e),
                }
            } else {
                sync.stop_host();
                alarm.push_notification(
                    "notification",
                    "Mode Sync Host Dimatikan",
                    "Server LAN berhenti menerima koneksi.",
                    None,
                );
                events.emit(AppEvent::DataChanged);
                Ok(false)
            };
            on_done(res);
        });
    }

    pub fn open_pairing_window_async(&self, on_done: impl FnOnce(Result<PairingSessionInfo, String>) + Send + 'static) {
        let sync = self.sync.clone();
        let events = self.events.clone();
        self.rt.spawn(async move {
            let res = sync.open_pairing_window().await;
            events.emit(AppEvent::DataChanged);
            on_done(res);
        });
    }

    pub fn get_pairing_session(&self) -> Option<PairingSessionInfo> {
        self.sync.get_pairing_session()
    }

    pub fn discover_lan_peers_async(&self, on_done: impl FnOnce(Vec<DiscoveredPeer>) + Send + 'static) {
        let sync = self.sync.clone();
        self.rt.spawn(async move {
            let peers = sync.discover_peers().await;
            on_done(peers);
        });
    }

    pub fn pair_with_host_async(&self, host: String, port: u16, pin: String, on_done: impl FnOnce(Result<PairedDevice, String>) + Send + 'static) {
        let sync = self.sync.clone();
        let events = self.events.clone();
        self.rt.spawn(async move {
            let res = sync.pair_with_host(&host, port, &pin).await;
            if res.is_ok() {
                events.emit(AppEvent::DataChanged);
            }
            on_done(res);
        });
    }

    pub fn sync_with_peer_async(&self, peer_id: String, on_done: impl FnOnce(Result<SyncResultDto, String>) + Send + 'static) {
        let sync = self.sync.clone();
        let alarm = self.alarm.clone();
        self.rt.spawn(async move {
            let res = sync.sync_with_peer(&peer_id).await;
            if let Ok(ref r) = res {
                alarm.push_notification("sync_activity", "Sinkronisasi LAN Selesai", &r.detail, None);
            }
            on_done(res);
        });
    }

    pub fn sync_all_peers_async(&self, on_done: impl FnOnce(String) + Send + 'static) {
        let db = self.db.clone();
        let sync = self.sync.clone();
        let alarm = self.alarm.clone();
        self.rt.spawn(async move {
            let peers = match db.get_paired_devices() {
                Ok(p) => p,
                Err(e) => {
                    on_done(format!("Gagal membaca perangkat: {e}"));
                    return;
                }
            };
            if peers.is_empty() {
                alarm.push_notification(
                    "sync_activity",
                    "Belum Ada Perangkat Terpasang",
                    "Buka menu Sync LAN di Console untuk pairing QR.",
                    None,
                );
                on_done("Tidak ada perangkat terpasang.".into());
                return;
            }
            let mut pushed = 0i64;
            let mut pulled = 0i64;
            let mut ok_count = 0usize;
            let mut last_err = None;
            for peer in peers {
                match sync.sync_with_peer(&peer.device_id).await {
                    Ok(r) => {
                        pushed += r.pushed_count;
                        pulled += r.pulled_count;
                        ok_count += 1;
                    }
                    Err(e) => last_err = Some(format!("{}: {e}", peer.device_name)),
                }
            }
            let msg = if ok_count > 0 {
                format!("{ok_count} perangkat tersinkron · ↑{pushed} ↓{pulled}")
            } else {
                format!("Sync gagal: {}", last_err.unwrap_or_default())
            };
            alarm.push_notification(
                "sync_activity",
                if ok_count > 0 {
                    "Sinkronisasi LAN Selesai"
                } else {
                    "Sinkronisasi Gagal"
                },
                &msg,
                None,
            );
            on_done(msg);
        });
    }

    pub fn toggle_peer_ws_async(&self, peer_id: String, connect: bool, on_done: impl FnOnce(Result<(), String>) + Send + 'static) {
        let sync = self.sync.clone();
        let events = self.events.clone();
        self.rt.spawn(async move {
            let res = if connect {
                sync.connect_ws(&peer_id).await
            } else {
                sync.disconnect_ws();
                Ok(())
            };
            events.emit(AppEvent::DataChanged);
            on_done(res);
        });
    }

    pub fn remove_paired_device(&self, peer_id: &str) -> Result<(), String> {
        self.sync.disconnect_peer_ws(peer_id);
        crypto::delete_peer_secret(&self.db.secrets_fallback_path(), peer_id);
        self.db.remove_paired_device(peer_id)?;
        self.events.emit(AppEvent::DataChanged);
        Ok(())
    }

    pub fn dismiss_alarm_by_id(&self, alarm_id: &str, from_remote: bool) {
        self.alarm.dismiss_alarm_by_id(alarm_id, from_remote);
    }

    pub fn export_encrypted_backup(&self, passphrase: &str) -> Result<String, String> {
        let payload = self.db.export_all_for_backup()?.to_string();
        let enc = crypto::encrypt_backup_json(passphrase, &payload)?;
        let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
        let path = self.db.data_dir.join(format!("awaken_backup_{stamp}.json"));
        std::fs::write(&path, enc).map_err(|e| e.to_string())?;
        Ok(path.to_string_lossy().to_string())
    }

    pub fn import_encrypted_backup(&self, passphrase: &str, json_or_path: &str) -> Result<String, String> {
        let raw = {
            let trimmed = json_or_path.trim();
            if !trimmed.starts_with('{') && PathBuf::from(trimmed).exists() {
                std::fs::read_to_string(trimmed).map_err(|e| e.to_string())?
            } else {
                trimmed.to_string()
            }
        };
        let clear = crypto::decrypt_backup_json(passphrase, &raw)?;
        let val: Value = serde_json::from_str(&clear).map_err(|e| e.to_string())?;
        let tables_obj = val["tables"].as_object().cloned().unwrap_or_default();
        let mut incoming = HashMap::new();
        for (k, v) in tables_obj {
            if let Some(arr) = v.as_array() {
                incoming.insert(k, arr.iter().filter_map(|x| x.as_object().cloned()).collect());
            }
        }
        let (ins, upd, skip) = self.db.merge_tables(&incoming)?;
        self.events.emit(AppEvent::DataChanged);
        Ok(format!("Backup dipulihkan: +{ins} / ~{upd} / ={skip}"))
    }
}
