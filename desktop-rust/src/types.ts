export type ThemeMode = 'system' | 'light' | 'dark';

export interface Wallet {
  id: string;
  name: string;
  type: 'cash' | 'bank' | 'ewallet' | string;
  initial_balance: number;
  is_archived: boolean;
  created_at: string;
  updated_at: string;
  deleted_at: string | null;
  updated_by_device: string;
}

export interface Transaction {
  id: string;
  wallet_id: string;
  transfer_to_wallet_id: string | null;
  tx_type: 'income' | 'expense' | 'transfer' | string;
  category: string;
  amount: number;
  tx_date: string;
  note: string;
  created_at: string;
  updated_at: string;
  deleted_at: string | null;
  updated_by_device: string;
}

export interface Budget {
  id: string;
  category: string;
  period_type: 'monthly' | 'weekly' | string;
  limit_amount: number;
  start_day: number;
  created_at: string;
  updated_at: string;
  deleted_at: string | null;
  updated_by_device: string;
}

export interface Habit {
  id: string;
  title: string;
  category: string;
  schedule_type: 'daily' | 'alternate_day' | 'specific_days' | string;
  schedule_config: { weekdays?: number[] };
  start_date: string;
  freeze_quota: number;
  is_archived: boolean;
  created_at: string;
  updated_at: string;
  deleted_at: string | null;
  updated_by_device: string;
}

export interface HabitLog {
  id: string;
  habit_id: string;
  log_date: string;
  status: 'done' | 'frozen' | 'missed' | string;
  note: string;
  created_at: string;
  updated_at: string;
  deleted_at: string | null;
  updated_by_device: string;
}

export interface Alarm {
  id: string;
  title: string;
  time_hhmm: string;
  repeat_rule: 'daily' | 'weekdays' | 'weekends' | 'custom' | 'once' | string;
  repeat_config: { weekdays?: number[] };
  enabled: boolean;
  snooze_min: number;
  sync_dismiss: boolean;
  linked_habit_id: string | null;
  last_dismissed_at: string | null;
  created_at: string;
  updated_at: string;
  deleted_at: string | null;
  updated_by_device: string;
}

export interface ScheduleItem {
  id: string;
  title: string;
  day_of_week: number;
  start_time: string;
  end_time: string;
  category: string;
  location: string;
  note: string;
  source: string;
  linked_alarm_id: string | null;
  created_at: string;
  updated_at: string;
  deleted_at: string | null;
  updated_by_device: string;
}

export interface ScheduleItemInput {
  title: string;
  day_of_week: number;
  start_time: string;
  end_time: string;
  category: string;
  location: string;
  note: string;
  source: string;
  linked_alarm_id: string | null;
}

export interface PairedDevice {
  device_id: string;
  device_name: string;
  platform: string;
  last_ip: string | null;
  last_port: number;
  last_sync_at: string | null;
  paired_at: string;
}

export interface SyncLog {
  id: string;
  peer_device_id: string;
  synced_at: string;
  pushed_count: number;
  pulled_count: number;
  status: string;
  detail: string;
}

export interface QuietHoursConfig {
  enabled: boolean;
  weekdays: number[];
  start_hhmm: string;
  end_hhmm: string;
}

export interface BudgetProgress {
  budget_id: string;
  category: string;
  period_type: string;
  spent: number;
  limit: number;
  ratio: number;
  health: 'healthy' | 'warning' | 'exceeded' | string;
  period_start: string;
  period_end: string;
}

export interface CashFlowSummary {
  total_balance: number;
  monthly_income: number;
  monthly_expense: number;
  net_cash_flow: number;
  expense_by_category: Record<string, number>;
}

export type FinanceTimeline = 'daily' | 'weekly' | 'monthly' | 'yearly';

export interface FinanceChartBucket {
  key: string;
  label: string;
  sub_label: string | null;
  full_label: string;
  start_date_ymd: string;
  end_date_ymd: string;
  income: number;
  expense: number;
  net: number;
  transaction_count: number;
}

export interface FinanceTimelineSeries {
  timeline: FinanceTimeline | string;
  period_title: string;
  range_start_ymd: string;
  range_end_ymd: string;
  buckets: FinanceChartBucket[];
  total_income: number;
  total_expense: number;
  total_net: number;
  expense_by_category: Record<string, number>;
  active_bucket_index: number | null;
}

export interface HabitStreakReport {
  habit_id: string;
  current_streak: number;
  best_streak: number;
  freezes_used_this_month: number;
  freezes_remaining: number;
  today_status: 'done' | 'frozen' | 'missed' | 'pending' | string;
  completion_rate_30d: number;
}

export interface PairingSessionInfo {
  pin: string;
  expires_at: string;
  remaining_seconds: number;
  attempts_used: number;
  max_attempts: number;
  is_locked: boolean;
  host_device_id: string;
  host_device_name: string;
  host_platform: string;
  port: number;
  host_ips: string[];
  qr_payload: string;
}

export interface DiscoveredPeer {
  device_id: string;
  device_name: string;
  platform: string;
  ip: string;
  port: number;
}

export interface SyncResultDto {
  pushed_count: number;
  pulled_count: number;
  merged_inserted: number;
  merged_updated: number;
  detail: string;
}

export interface IslandNotificationItem {
  id: string;
  kind: 'alarm_ringing' | 'sync_activity' | 'reminder' | 'notification' | 'app_notification' | string;
  title: string;
  subtitle: string;
  timestamp: string;
  is_read: boolean;
  alarm: Alarm | null;
  linked_habit_id: string | null;
  source_app?: string | null;
}

export interface NotificationAppRule {
  app_id: string;
  display_name: string;
  show_in_notch: boolean;
  auto_peek: boolean;
  allow_windows_banner: boolean;
  clear_from_action_center: boolean;
  updated_at: string;
}

export interface NotificationAccessInfo {
  has_package_identity: boolean;
  package_family_name: string | null;
  access_status: 'allowed' | 'denied' | 'unspecified' | 'no_identity' | 'unsupported' | string;
  listener_running: boolean;
  detail: string;
}

export interface NotchToastPayload {
  id: string;
  app_id: string;
  app_name: string;
  title: string;
  body: string;
  timestamp: string;
}

export interface NotchHitRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface MediaPrivacyStatus {
  mic_active: boolean;
  mic_muted: boolean;
  has_mic_device: boolean;
  mic_apps: string[];
  camera_active: boolean;
  camera_apps: string[];
}

export type AiProviderId =
  | 'openrouter'
  | 'deepseek'
  | 'openai_admin'
  | 'anthropic_admin'
  | 'groq'
  | 'gemini';

export interface AiProviderAccount {
  id: string;
  provider: AiProviderId;
  label: string;
  base_url: string | null;
  org_or_project_id: string | null;
  monthly_budget_usd: number | null;
  token_quota_limit: number | null;
  alert_threshold_pct: number;
  refresh_interval_sec: number;
  enabled: boolean;
  api_key_masked: string;
  last_alerted_date: string | null;
  created_at: string;
  updated_at: string;
}

export interface AiProviderAccountInput {
  id?: string | null;
  provider: AiProviderId;
  label: string;
  api_key?: string | null;
  base_url?: string | null;
  org_or_project_id?: string | null;
  monthly_budget_usd?: number | null;
  token_quota_limit?: number | null;
  alert_threshold_pct?: number | null;
  refresh_interval_sec?: number | null;
  enabled?: boolean | null;
}

export interface AiUsageSnapshot {
  id: string;
  account_id: string;
  fetched_at: string;
  status: 'ok' | 'error' | 'unconfigured' | string;
  metric_kind: 'balance_usd' | 'spend_usd' | 'rate_limit_tokens' | string;
  balance_usd: number | null;
  spent_usd: number | null;
  limit_usd: number | null;
  tokens_used: number | null;
  tokens_remaining: number | null;
  tokens_limit: number | null;
  requests_remaining: number | null;
  requests_limit: number | null;
  remaining_pct: number | null;
  reset_at: string | null;
  error_message: string | null;
}

export interface AiAccountWithLatest {
  account: AiProviderAccount;
  latest: AiUsageSnapshot | null;
}

export interface AppSnapshot {
  device_id: string;
  device_name: string;
  platform: string;
  app_version: string;
  local_ips: string[];
  wallets: Wallet[];
  wallet_balances: Record<string, number>;
  transactions: Transaction[];
  budgets: Budget[];
  budget_progresses: BudgetProgress[];
  cash_flow: CashFlowSummary;
  habits: Habit[];
  habit_logs: HabitLog[];
  habit_streaks: Record<string, HabitStreakReport>;
  alarms: Alarm[];
  quiet_hours: QuietHoursConfig;
  schedule_items: ScheduleItem[];
  paired_devices: PairedDevice[];
  sync_logs: SyncLog[];
  host_active: boolean;
  connected_ws_peer_id: string | null;
  theme_mode: ThemeMode;
  media_privacy: MediaPrivacyStatus;
  notification_rules: NotificationAppRule[];
  notification_access: NotificationAccessInfo;
  ai_accounts: AiAccountWithLatest[];
}

export type ConsolePage =
  | 'dashboard'
  | 'finance'
  | 'habits'
  | 'alarms'
  | 'notifications'
  | 'ai_tokens'
  | 'sync';
export type IslandTab = 'overview' | 'notifications' | 'upcoming';
