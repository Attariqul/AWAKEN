use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Wallet {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub wallet_type: String,
    pub initial_balance: i64,
    pub is_archived: bool,
    pub created_at: String,
    pub updated_at: String,
    pub deleted_at: Option<String>,
    pub updated_by_device: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    pub id: String,
    pub wallet_id: String,
    pub transfer_to_wallet_id: Option<String>,
    pub tx_type: String,
    pub category: String,
    pub amount: i64,
    pub tx_date: String,
    pub note: String,
    pub created_at: String,
    pub updated_at: String,
    pub deleted_at: Option<String>,
    pub updated_by_device: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Budget {
    pub id: String,
    pub category: String,
    pub period_type: String,
    pub limit_amount: i64,
    pub start_day: i64,
    pub created_at: String,
    pub updated_at: String,
    pub deleted_at: Option<String>,
    pub updated_by_device: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Habit {
    pub id: String,
    pub title: String,
    pub category: String,
    pub schedule_type: String,
    pub schedule_config: serde_json::Value,
    pub start_date: String,
    pub freeze_quota: i64,
    pub is_archived: bool,
    pub created_at: String,
    pub updated_at: String,
    pub deleted_at: Option<String>,
    pub updated_by_device: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HabitLog {
    pub id: String,
    pub habit_id: String,
    pub log_date: String,
    pub status: String,
    pub note: String,
    pub created_at: String,
    pub updated_at: String,
    pub deleted_at: Option<String>,
    pub updated_by_device: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Alarm {
    pub id: String,
    pub title: String,
    pub time_hhmm: String,
    pub repeat_rule: String,
    pub repeat_config: serde_json::Value,
    pub enabled: bool,
    pub snooze_min: i64,
    pub sync_dismiss: bool,
    pub linked_habit_id: Option<String>,
    pub last_dismissed_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub deleted_at: Option<String>,
    pub updated_by_device: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleItem {
    pub id: String,
    pub title: String,
    pub day_of_week: i64,
    pub start_time: String,
    pub end_time: String,
    pub category: String,
    pub location: String,
    pub note: String,
    pub source: String,
    pub linked_alarm_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub deleted_at: Option<String>,
    pub updated_by_device: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleItemInput {
    pub title: String,
    pub day_of_week: i64,
    pub start_time: String,
    pub end_time: String,
    pub category: String,
    pub location: String,
    pub note: String,
    pub source: String,
    pub linked_alarm_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairedDevice {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub last_ip: Option<String>,
    pub last_port: i64,
    pub last_sync_at: Option<String>,
    pub paired_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncLog {
    pub id: String,
    pub peer_device_id: String,
    pub synced_at: String,
    pub pushed_count: i64,
    pub pulled_count: i64,
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuietHoursConfig {
    pub enabled: bool,
    pub weekdays: Vec<i32>,
    pub start_hhmm: String,
    pub end_hhmm: String,
}

impl Default for QuietHoursConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            weekdays: vec![1, 2, 3, 4],
            start_hhmm: "07:30".to_string(),
            end_hhmm: "16:00".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetProgress {
    pub budget_id: String,
    pub category: String,
    pub period_type: String,
    pub spent: i64,
    pub limit: i64,
    pub ratio: f64,
    pub health: String,
    pub period_start: String,
    pub period_end: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CashFlowSummary {
    pub total_balance: i64,
    pub monthly_income: i64,
    pub monthly_expense: i64,
    pub net_cash_flow: i64,
    pub expense_by_category: HashMap<String, i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinanceChartBucket {
    pub key: String,
    pub label: String,
    pub sub_label: Option<String>,
    pub full_label: String,
    pub start_date_ymd: String,
    pub end_date_ymd: String,
    pub income: i64,
    pub expense: i64,
    pub net: i64,
    pub transaction_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinanceTimelineSeries {
    pub timeline: String,
    pub period_title: String,
    pub range_start_ymd: String,
    pub range_end_ymd: String,
    pub buckets: Vec<FinanceChartBucket>,
    pub total_income: i64,
    pub total_expense: i64,
    pub total_net: i64,
    pub expense_by_category: HashMap<String, i64>,
    pub active_bucket_index: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HabitStreakReport {
    pub habit_id: String,
    pub current_streak: i64,
    pub best_streak: i64,
    pub freezes_used_this_month: i64,
    pub freezes_remaining: i64,
    pub today_status: String,
    pub completion_rate_30d: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairingSessionInfo {
    pub pin: String,
    pub expires_at: String,
    pub remaining_seconds: i64,
    pub attempts_used: i64,
    pub max_attempts: i64,
    pub is_locked: bool,
    pub host_device_id: String,
    pub host_device_name: String,
    pub host_platform: String,
    pub port: u16,
    pub host_ips: Vec<String>,
    pub qr_payload: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredPeer {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub ip: String,
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncResultDto {
    pub pushed_count: i64,
    pub pulled_count: i64,
    pub merged_inserted: i64,
    pub merged_updated: i64,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IslandNotificationItem {
    pub id: String,
    pub kind: String, // "alarm_ringing" | "sync_activity" | "reminder" | "notification"
    pub title: String,
    pub subtitle: String,
    pub timestamp: String,
    pub is_read: bool,
    pub alarm: Option<Alarm>,
    pub linked_habit_id: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct NotchHitRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaPrivacyStatus {
    pub mic_active: bool,
    pub mic_muted: bool,
    pub has_mic_device: bool,
    pub mic_apps: Vec<String>,
    pub camera_active: bool,
    pub camera_apps: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSnapshot {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub app_version: String,
    pub local_ips: Vec<String>,
    pub wallets: Vec<Wallet>,
    pub wallet_balances: HashMap<String, i64>,
    pub transactions: Vec<Transaction>,
    pub budgets: Vec<Budget>,
    pub budget_progresses: Vec<BudgetProgress>,
    pub cash_flow: CashFlowSummary,
    pub habits: Vec<Habit>,
    pub habit_logs: Vec<HabitLog>,
    pub habit_streaks: HashMap<String, HabitStreakReport>,
    pub alarms: Vec<Alarm>,
    pub quiet_hours: QuietHoursConfig,
    pub schedule_items: Vec<ScheduleItem>,
    pub paired_devices: Vec<PairedDevice>,
    pub sync_logs: Vec<SyncLog>,
    pub host_active: bool,
    pub connected_ws_peer_id: Option<String>,
    pub theme_mode: String,
    pub media_privacy: MediaPrivacyStatus,
}
