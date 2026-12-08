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
  kind: 'alarm_ringing' | 'sync_activity' | 'reminder' | 'notification' | string;
  title: string;
  subtitle: string;
  timestamp: string;
  is_read: boolean;
  alarm: Alarm | null;
  linked_habit_id: string | null;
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
}

export type ConsolePage = 'dashboard' | 'finance' | 'habits' | 'alarms' | 'sync';
export type IslandTab = 'overview' | 'notifications' | 'upcoming';
