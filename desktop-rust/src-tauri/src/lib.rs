mod ai_tokens;
mod alarm;
mod crypto;
mod db;
mod finance;
mod media_privacy;
mod models;
mod schedule_import;
mod streak;
mod sync;
mod tests;
mod win32_notch;
mod win_notifications;

use crate::ai_tokens::AiTokenMonitor;
use crate::alarm::AlarmEngine;
use crate::db::AppDatabase;
use crate::media_privacy::MediaPrivacyMonitor;
use crate::models::*;
use crate::sync::SyncManager;
use crate::win32_notch::NotchController;
use crate::win_notifications::WinNotificationRouter;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, State, WindowEvent,
};

struct AppState {
    db: AppDatabase,
    sync: SyncManager,
    alarm: AlarmEngine,
    notch: NotchController,
    privacy: MediaPrivacyMonitor,
    notif_router: WinNotificationRouter,
    ai_tokens: AiTokenMonitor,
}

#[tauri::command]
fn get_app_snapshot(state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let today = finance::today_local_ymd();
    let wallets = state.db.get_wallets(false)?;
    let all_wallets = state.db.get_wallets(true)?;
    let txs = state.db.get_transactions()?;
    let budgets = state.db.get_budgets()?;
    let habits = state.db.get_habits(false)?;
    let habit_logs = state.db.get_habit_logs()?;
    let alarms = state.db.get_alarms()?;
    let quiet_hours = state.db.get_quiet_hours()?;
    let schedule_items = state.db.get_schedule_items()?;
    let paired_devices = state.db.get_paired_devices()?;
    let sync_logs = state.db.get_sync_logs(50)?;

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
    let theme_mode = state
        .db
        .get_meta("theme_mode")?
        .unwrap_or_else(|| "dark".to_string());
    let notification_rules = state.db.get_notification_app_rules()?;
    let notification_access = state.notif_router.access_info();
    let ai_accounts = state.db.get_ai_accounts()?;

    Ok(AppSnapshot {
        device_id: state.db.local_device_id.clone(),
        device_name: state.db.local_device_name.clone(),
        platform: state.db.local_platform.clone(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        local_ips: state.sync.get_local_lan_ips(),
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
        host_active: state.sync.is_host_active(),
        connected_ws_peer_id: state.sync.connected_ws_peer_id(),
        theme_mode,
        media_privacy: state.privacy.current(),
        notification_rules,
        notification_access,
        ai_accounts,
    })
}

#[tauri::command]
fn get_media_privacy_status(state: State<'_, AppState>) -> MediaPrivacyStatus {
    state.privacy.current()
}

#[tauri::command]
fn toggle_mic_mute(app: AppHandle, state: State<'_, AppState>) -> Result<MediaPrivacyStatus, String> {
    state.privacy.toggle_mic_mute(&app)
}

#[tauri::command]
fn set_theme_mode(state: State<'_, AppState>, mode: String) -> Result<(), String> {
    state.db.set_meta("theme_mode", &mode)?;
    Ok(())
}

#[tauri::command]
fn get_finance_timeline_series(
    state: State<'_, AppState>,
    timeline: String,
    reference_ymd: Option<String>,
    period_offset: i32,
) -> Result<FinanceTimelineSeries, String> {
    let ref_date = reference_ymd.unwrap_or_else(finance::today_local_ymd);
    let txs = state.db.get_transactions()?;
    Ok(finance::calculate_timeline_series(&txs, &timeline, &ref_date, period_offset))
}

#[tauri::command]
fn create_wallet(
    state: State<'_, AppState>,
    name: String,
    wallet_type: String,
    initial_balance: i64,
) -> Result<Wallet, String> {
    let w = state.db.create_wallet(&name, &wallet_type, initial_balance)?;
    Ok(w)
}

#[tauri::command]
fn update_wallet(
    state: State<'_, AppState>,
    id: String,
    name: String,
    wallet_type: String,
    initial_balance: i64,
    is_archived: bool,
) -> Result<(), String> {
    state.db.update_wallet(&id, &name, &wallet_type, initial_balance, is_archived)
}

#[tauri::command]
fn delete_wallet(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.soft_delete_wallet(&id)
}

#[tauri::command]
fn create_transaction(
    state: State<'_, AppState>,
    wallet_id: String,
    transfer_to_wallet_id: Option<String>,
    tx_type: String,
    category: String,
    amount: i64,
    tx_date: String,
    note: String,
) -> Result<Transaction, String> {
    let tx = state.db.create_transaction(
        &wallet_id,
        transfer_to_wallet_id.as_deref(),
        &tx_type,
        &category,
        amount,
        &tx_date,
        &note,
    )?;
    state.alarm.check_reminders_and_budgets();
    Ok(tx)
}

#[tauri::command]
fn delete_transaction(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.soft_delete_transaction(&id)
}

#[tauri::command]
fn export_transactions_csv(state: State<'_, AppState>) -> Result<String, String> {
    let wallets = state.db.get_wallets(true)?;
    let txs = state.db.get_transactions()?;
    let csv = finance::export_transactions_csv(&wallets, &txs);
    let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
    let out_path = state.db.data_dir.join(format!("awaken_transaksi_{stamp}.csv"));
    std::fs::write(&out_path, csv).map_err(|e| e.to_string())?;
    Ok(out_path.to_string_lossy().to_string())
}

#[tauri::command]
fn create_budget(
    state: State<'_, AppState>,
    category: String,
    period_type: String,
    limit_amount: i64,
) -> Result<Budget, String> {
    state.db.create_budget(&category, &period_type, limit_amount, 1)
}

#[tauri::command]
fn delete_budget(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.soft_delete_budget(&id)
}

#[tauri::command]
fn create_habit(
    state: State<'_, AppState>,
    title: String,
    category: String,
    schedule_type: String,
    weekdays: Vec<u32>,
    freeze_quota: i64,
) -> Result<Habit, String> {
    let cfg = if schedule_type == "specific_days" {
        serde_json::json!({ "weekdays": weekdays })
    } else {
        serde_json::json!({})
    };
    let today = finance::today_local_ymd();
    state.db.create_habit(&title, &category, &schedule_type, cfg, &today, freeze_quota)
}

#[tauri::command]
fn log_habit(
    state: State<'_, AppState>,
    habit_id: String,
    log_date: String,
    status: String,
    note: String,
) -> Result<(), String> {
    state.db.upsert_habit_log(&habit_id, &log_date, &status, &note)
}

#[tauri::command]
fn delete_habit(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.soft_delete_habit(&id)
}

#[tauri::command]
fn create_alarm(
    state: State<'_, AppState>,
    title: String,
    time_hhmm: String,
    repeat_rule: String,
    weekdays: Vec<u32>,
    snooze_min: i64,
    sync_dismiss: bool,
    linked_habit_id: Option<String>,
) -> Result<Alarm, String> {
    let cfg = if repeat_rule == "specific_days" {
        serde_json::json!({ "weekdays": weekdays })
    } else if repeat_rule == "alternate_day" {
        serde_json::json!({ "anchor_date": finance::today_local_ymd() })
    } else {
        serde_json::json!({})
    };
    state.db.create_alarm(
        &title,
        &time_hhmm,
        &repeat_rule,
        cfg,
        snooze_min,
        sync_dismiss,
        linked_habit_id.as_deref(),
    )
}

#[tauri::command]
fn toggle_alarm_enabled(state: State<'_, AppState>, id: String, enabled: bool) -> Result<(), String> {
    state.db.set_alarm_enabled(&id, enabled)
}

#[tauri::command]
fn delete_alarm(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.soft_delete_alarm(&id)
}

#[tauri::command]
fn save_quiet_hours(state: State<'_, AppState>, config: QuietHoursConfig) -> Result<(), String> {
    state.db.save_quiet_hours(&config)
}

#[tauri::command]
fn trigger_test_alarm(state: State<'_, AppState>, alarm_id: String) -> Result<(), String> {
    let alarms = state.db.get_alarms()?;
    let alarm = alarms
        .into_iter()
        .find(|a| a.id == alarm_id)
        .ok_or_else(|| "Alarm tidak ditemukan.".to_string())?;
    state.alarm.trigger_alarm_now(alarm);
    Ok(())
}

#[tauri::command]
fn dismiss_active_alarm(state: State<'_, AppState>, mark_habit_done: bool) -> Result<(), String> {
    state.alarm.dismiss_active_alarm(mark_habit_done, false)
}

#[tauri::command]
fn snooze_active_alarm(state: State<'_, AppState>) -> Result<(), String> {
    state.alarm.snooze_active_alarm()
}

#[tauri::command]
fn get_notifications(state: State<'_, AppState>) -> Vec<IslandNotificationItem> {
    state.alarm.get_notifications()
}

#[tauri::command]
fn mark_notifications_read(state: State<'_, AppState>) {
    state.alarm.mark_all_notifications_read();
}

#[tauri::command]
fn dismiss_notification(state: State<'_, AppState>, id: String) {
    state.alarm.dismiss_notification(&id);
}

#[tauri::command]
fn clear_notifications(state: State<'_, AppState>) {
    state.alarm.clear_all_notifications();
}

#[tauri::command]
fn get_notification_rules(state: State<'_, AppState>) -> Result<Vec<NotificationAppRule>, String> {
    state.db.get_notification_app_rules()
}

#[tauri::command]
fn scan_windows_notification_apps(
    state: State<'_, AppState>,
) -> Result<Vec<NotificationAppRule>, String> {
    state.notif_router.scan_and_sync_registry_apps()
}

#[tauri::command]
fn update_notification_app_rule(
    app: AppHandle,
    state: State<'_, AppState>,
    rule: NotificationAppRule,
) -> Result<NotificationAppRule, String> {
    state.notif_router.save_rule_and_apply_registry(&app, &rule)
}

#[tauri::command]
fn get_notification_access_info(state: State<'_, AppState>) -> NotificationAccessInfo {
    state.notif_router.access_info()
}

#[tauri::command]
fn request_notification_access(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<NotificationAccessInfo, String> {
    state.notif_router.request_access(&app)
}

#[tauri::command]
fn register_sparse_package_identity(
    app: AppHandle,
    state: State<'_, AppState>,
    relaunch: bool,
) -> Result<String, String> {
    let msg = win_notifications::run_sparse_identity_registration(relaunch)?;
    if relaunch && win_notifications::has_current_package_identity().is_none() {
        state.notch.force_exit.store(true, std::sync::atomic::Ordering::SeqCst);
        state.sync.stop_host();
        state.sync.disconnect_ws();
        app.exit(0);
    } else {
        state.notif_router.notify_wake();
        let info = state.notif_router.access_info();
        let _ = app.emit("awaken://notification-access-changed", &info);
    }
    Ok(msg)
}

#[tauri::command]
fn open_windows_notification_settings() -> Result<(), String> {
    win_notifications::open_windows_notification_settings_uri()
}

#[tauri::command]
fn simulate_app_notification(
    app: AppHandle,
    state: State<'_, AppState>,
    app_id: String,
) -> Result<String, String> {
    let existing = state.db.get_notification_app_rule(&app_id)?;
    let disp = existing
        .as_ref()
        .map(|r| r.display_name.clone())
        .unwrap_or_else(|| win_notifications::friendly_name_from_aumid(&app_id));
    let (rule, outcome) = state.notif_router.route_incoming_notification(
        &app,
        &app_id,
        Some(&disp),
        "Pesan Uji Routing",
        &format!("Simulasi notifikasi masuk dari {} untuk verifikasi Dynamic Notch.", disp),
    )?;
    if !outcome.add_to_notch_inbox {
        Ok(format!(
            "{} berstatus Notch = OFF -> diabaikan dari Dynamic Notch sesuai aturan.",
            rule.display_name
        ))
    } else if outcome.trigger_auto_peek {
        Ok(format!(
            "{} berstatus Notch = ON -> Auto-Peek ditampilkan & disimpan di tab Notifikasi.",
            rule.display_name
        ))
    } else {
        Ok(format!(
            "{} berstatus Notch = ON -> disimpan senyap di tab Notifikasi (Auto-Peek nonaktif / Fullscreen / Jam Hening).",
            rule.display_name
        ))
    }
}

#[tauri::command]
fn create_schedule_item(state: State<'_, AppState>, input: ScheduleItemInput) -> Result<(usize, usize), String> {
    state.db.import_schedule_batch(&[input], true)
}

#[tauri::command]
fn import_schedule_file(state: State<'_, AppState>, file_path: String) -> Result<(usize, usize), String> {
    let items = schedule_import::import_schedule_from_file(&PathBuf::from(file_path))?;
    state.db.import_schedule_batch(&items, true)
}

#[tauri::command]
fn import_schedule_bytes(
    state: State<'_, AppState>,
    file_name: String,
    bytes: Vec<u8>,
) -> Result<(usize, usize), String> {
    let items = schedule_import::import_schedule_from_bytes(&file_name, &bytes)?;
    state.db.import_schedule_batch(&items, true)
}

#[tauri::command]
fn delete_schedule_item(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.soft_delete_schedule_item(&id)
}

#[tauri::command]
async fn toggle_host_mode(state: State<'_, AppState>, enable: bool) -> Result<bool, String> {
    if enable {
        state.sync.start_host(sync::DEFAULT_SYNC_PORT).await?;
        state.alarm.push_notification(
            "sync_activity",
            "Mode Sync Host Aktif",
            "Server LAN aktif di port 54321.",
            None,
        );
    } else {
        state.sync.stop_host();
        state.alarm.push_notification(
            "notification",
            "Mode Sync Host Dimatikan",
            "Server LAN berhenti menerima koneksi.",
            None,
        );
    }
    Ok(state.sync.is_host_active())
}

#[tauri::command]
async fn open_pairing_window(state: State<'_, AppState>) -> Result<PairingSessionInfo, String> {
    state.sync.open_pairing_window().await
}

#[tauri::command]
fn get_pairing_session(state: State<'_, AppState>) -> Option<PairingSessionInfo> {
    state.sync.get_pairing_session()
}

#[tauri::command]
async fn discover_lan_peers(state: State<'_, AppState>) -> Result<Vec<DiscoveredPeer>, String> {
    Ok(state.sync.discover_peers().await)
}

#[tauri::command]
async fn pair_with_host(
    state: State<'_, AppState>,
    host: String,
    port: u16,
    pin: String,
) -> Result<PairedDevice, String> {
    state.sync.pair_with_host(&host, port, &pin).await
}

#[tauri::command]
async fn sync_with_peer(state: State<'_, AppState>, peer_id: String) -> Result<SyncResultDto, String> {
    let res = state.sync.sync_with_peer(&peer_id).await?;
    state.alarm.push_notification(
        "sync_activity",
        "Sinkronisasi LAN Selesai",
        &res.detail,
        None,
    );
    Ok(res)
}

#[tauri::command]
async fn sync_all_peers(state: State<'_, AppState>) -> Result<String, String> {
    let peers = state.db.get_paired_devices()?;
    if peers.is_empty() {
        state.alarm.push_notification(
            "sync_activity",
            "Belum Ada Perangkat Terpasang",
            "Buka menu Sync LAN di jendela penuh untuk pairing QR.",
            None,
        );
        return Ok("Tidak ada perangkat terpasang.".into());
    }
    let mut pushed = 0i64;
    let mut pulled = 0i64;
    let mut ok_count = 0usize;
    let mut last_err = None;
    for peer in peers {
        match state.sync.sync_with_peer(&peer.device_id).await {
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
    state.alarm.push_notification(
        "sync_activity",
        if ok_count > 0 { "Sinkronisasi LAN Selesai" } else { "Sinkronisasi Gagal" },
        &msg,
        None,
    );
    Ok(msg)
}

#[tauri::command]
async fn toggle_peer_ws(
    state: State<'_, AppState>,
    peer_id: String,
    connect: bool,
) -> Result<(), String> {
    if connect {
        state.sync.connect_ws(&peer_id).await?;
    } else {
        state.sync.disconnect_ws();
    }
    Ok(())
}

#[tauri::command]
fn remove_paired_device(state: State<'_, AppState>, peer_id: String) -> Result<(), String> {
    crypto::delete_peer_secret(&state.db.secrets_fallback_path(), &peer_id);
    state.db.remove_paired_device(&peer_id)
}

#[tauri::command]
fn export_encrypted_backup(state: State<'_, AppState>, passphrase: String) -> Result<String, String> {
    let payload = state.db.export_all_for_backup()?.to_string();
    let enc = crypto::encrypt_backup_json(&passphrase, &payload)?;
    let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
    let path = state.db.data_dir.join(format!("awaken_backup_{stamp}.json"));
    std::fs::write(&path, enc).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
fn import_encrypted_backup(
    state: State<'_, AppState>,
    passphrase: String,
    json_or_path: String,
) -> Result<String, String> {
    let raw = {
        let trimmed = json_or_path.trim();
        if !trimmed.starts_with('{') && PathBuf::from(trimmed).exists() {
            std::fs::read_to_string(trimmed).map_err(|e| e.to_string())?
        } else {
            trimmed.to_string()
        }
    };
    let clear = crypto::decrypt_backup_json(&passphrase, &raw)?;
    let val: Value = serde_json::from_str(&clear).map_err(|e| e.to_string())?;
    let tables_obj = val["tables"].as_object().cloned().unwrap_or_default();
    let mut incoming = HashMap::new();
    for (k, v) in tables_obj {
        if let Some(arr) = v.as_array() {
            incoming.insert(k, arr.iter().filter_map(|x| x.as_object().cloned()).collect());
        }
    }
    let (ins, upd, skip) = state.db.merge_tables(&incoming)?;
    Ok(format!("Backup dipulihkan: +{ins} / ~{upd} / ={skip}"))
}

#[tauri::command]
fn enter_notch_mode(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window tidak ditemukan".to_string())?;
    state.notch.enter_notch_mode(&win)
}

#[tauri::command]
fn enter_full_window_mode(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window tidak ditemukan".to_string())?;
    state.notch.enter_full_window_mode(&win)
}

#[tauri::command]
fn toggle_window_mode(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window tidak ditemukan".to_string())?;
    state.notch.toggle_window_mode(&win)
}

#[tauri::command]
fn window_start_dragging(app: AppHandle) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window tidak ditemukan".to_string())?;
    win.start_dragging().map_err(|e| e.to_string())
}

#[tauri::command]
fn window_minimize(app: AppHandle) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window tidak ditemukan".to_string())?;
    win.minimize().map_err(|e| e.to_string())
}

#[tauri::command]
fn window_toggle_maximize(app: AppHandle) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window tidak ditemukan".to_string())?;
    if win.is_maximized().unwrap_or(false) {
        win.unmaximize().map_err(|e| e.to_string())
    } else {
        win.maximize().map_err(|e| e.to_string())
    }
}

#[tauri::command]
fn update_notch_hit_rect(state: State<'_, AppState>, rect: NotchHitRect) {
    state.notch.update_hit_rect(rect);
}

#[tauri::command]
fn exit_application(app: AppHandle, state: State<'_, AppState>) {
    state.notch.force_exit.store(true, std::sync::atomic::Ordering::SeqCst);
    state.sync.stop_host();
    state.sync.disconnect_ws();
    app.exit(0);
}

#[tauri::command]
fn get_ai_accounts(state: State<'_, AppState>) -> Result<Vec<AiAccountWithLatest>, String> {
    state.db.get_ai_accounts()
}

#[tauri::command]
fn get_ai_usage_history(
    state: State<'_, AppState>,
    account_id: String,
    limit: Option<usize>,
) -> Result<Vec<AiUsageSnapshot>, String> {
    state.db.get_ai_usage_history(&account_id, limit.unwrap_or(30))
}

#[tauri::command]
async fn test_ai_account_connection(
    state: State<'_, AppState>,
    input: AiProviderAccountInput,
) -> Result<AiUsageSnapshot, String> {
    let monitor = state.ai_tokens.clone();
    monitor.test_connection(&input).await
}

#[tauri::command]
async fn save_ai_account(
    app: AppHandle,
    state: State<'_, AppState>,
    input: AiProviderAccountInput,
) -> Result<AiProviderAccount, String> {
    let monitor = state.ai_tokens.clone();
    monitor.save_account(&app, input).await
}

#[tauri::command]
fn delete_ai_account(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.ai_tokens.delete_account(&app, &id)
}

#[tauri::command]
async fn refresh_ai_account(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<AiUsageSnapshot, String> {
    let monitor = state.ai_tokens.clone();
    monitor.refresh_account(&app, &id).await
}

#[tauri::command]
async fn refresh_all_ai_accounts(app: AppHandle, state: State<'_, AppState>) -> Result<usize, String> {
    let monitor = state.ai_tokens.clone();
    monitor.refresh_all(&app).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let db = AppDatabase::open_default()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
            let handle = app.handle().clone();
            let sync = SyncManager::new(db.clone(), handle.clone());
            let alarm = AlarmEngine::new(db.clone(), sync.clone(), handle.clone());
            let notch = NotchController::new();
            let privacy = MediaPrivacyMonitor::new();
            let notif_router = WinNotificationRouter::new(db.clone(), alarm.clone());
            let ai_tokens = AiTokenMonitor::new(db.clone(), alarm.clone());

            if let Some(win) = app.get_webview_window("main") {
                win32_notch::register_main_hwnd(&win);
                let _ = notch.enter_notch_mode(&win);
            }

            notch.start_cursor_tracker(handle.clone());
            notch.start_shortcut_thread(handle.clone());
            alarm.start_background_loops();
            privacy.start(handle.clone(), notch.force_exit.clone());
            notif_router.start(handle.clone(), notch.force_exit.clone());
            ai_tokens.start(handle.clone());

            setup_tray(&handle)?;

            app.manage(AppState {
                db,
                sync,
                alarm,
                notch,
                privacy,
                notif_router,
                ai_tokens,
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                if !state.notch.force_exit.load(std::sync::atomic::Ordering::SeqCst) {
                    api.prevent_close();
                    if let Some(wv) = window.app_handle().get_webview_window("main") {
                        let _ = state.notch.enter_notch_mode(&wv);
                        let _ = window.app_handle().emit("awaken://window-mode-changed", "notch");
                    }
                }
            } else if let WindowEvent::Focused(false) = event {
                let state = window.state::<AppState>();
                if state.notch.in_notch_mode.load(std::sync::atomic::Ordering::SeqCst) {
                    let _ = window.app_handle().emit("awaken://notch-focus-lost", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_app_snapshot,
            get_media_privacy_status,
            toggle_mic_mute,
            set_theme_mode,
            get_finance_timeline_series,
            create_wallet,
            update_wallet,
            delete_wallet,
            create_transaction,
            delete_transaction,
            export_transactions_csv,
            create_budget,
            delete_budget,
            create_habit,
            log_habit,
            delete_habit,
            create_alarm,
            toggle_alarm_enabled,
            delete_alarm,
            save_quiet_hours,
            trigger_test_alarm,
            dismiss_active_alarm,
            snooze_active_alarm,
            get_notifications,
            mark_notifications_read,
            dismiss_notification,
            clear_notifications,
            get_notification_rules,
            scan_windows_notification_apps,
            update_notification_app_rule,
            get_notification_access_info,
            request_notification_access,
            register_sparse_package_identity,
            open_windows_notification_settings,
            simulate_app_notification,
            create_schedule_item,
            import_schedule_file,
            import_schedule_bytes,
            delete_schedule_item,
            toggle_host_mode,
            open_pairing_window,
            get_pairing_session,
            discover_lan_peers,
            pair_with_host,
            sync_with_peer,
            sync_all_peers,
            toggle_peer_ws,
            remove_paired_device,
            export_encrypted_backup,
            import_encrypted_backup,
            enter_notch_mode,
            enter_full_window_mode,
            toggle_window_mode,
            window_start_dragging,
            window_minimize,
            window_toggle_maximize,
            update_notch_hit_rect,
            exit_application,
            get_ai_accounts,
            get_ai_usage_history,
            test_ai_account_connection,
            save_ai_account,
            delete_ai_account,
            refresh_ai_account,
            refresh_all_ai_accounts,
        ])
        .run(tauri::generate_context!())
        .expect("error while running AWAKEN Desktop");
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let open_full = MenuItem::with_id(app, "open_full", "Buka AWAKEN (Jendela Penuh)", true, None::<&str>)?;
    let to_notch = MenuItem::with_id(app, "to_notch", "Mode Dynamic Notch", true, None::<&str>)?;
    let sync_now = MenuItem::with_id(app, "sync_now", "Sinkronisasi LAN Sekarang", true, None::<&str>)?;
    let exit_item = MenuItem::with_id(app, "exit", "Keluar AWAKEN", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open_full, &to_notch, &sync_now, &exit_item])?;

    let mut builder = TrayIconBuilder::with_id("awaken-tray")
        .tooltip("AWAKEN · Dynamic Notch")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let state = app.state::<AppState>();
            match event.id.as_ref() {
                "open_full" => {
                    if let Some(win) = app.get_webview_window("main") {
                        let _ = state.notch.enter_full_window_mode(&win);
                        let _ = app.emit("awaken://window-mode-changed", "full");
                    }
                }
                "to_notch" => {
                    if let Some(win) = app.get_webview_window("main") {
                        let _ = state.notch.enter_notch_mode(&win);
                        let _ = app.emit("awaken://window-mode-changed", "notch");
                    }
                }
                "sync_now" => {
                    let _ = app.emit("awaken://tray-sync-now", ());
                }
                "exit" => {
                    state.notch.force_exit.store(true, std::sync::atomic::Ordering::SeqCst);
                    state.sync.stop_host();
                    state.sync.disconnect_ws();
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                let state = app.state::<AppState>();
                if let Some(win) = app.get_webview_window("main") {
                    let _ = state.notch.enter_full_window_mode(&win);
                    let _ = app.emit("awaken://window-mode-changed", "full");
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}
