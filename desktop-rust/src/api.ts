import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  Alarm,
  AppSnapshot,
  Budget,
  DiscoveredPeer,
  FinanceTimeline,
  FinanceTimelineSeries,
  Habit,
  IslandNotificationItem,
  MediaPrivacyStatus,
  NotchHitRect,
  NotificationAccessInfo,
  NotificationAppRule,
  PairedDevice,
  PairingSessionInfo,
  QuietHoursConfig,
  ScheduleItemInput,
  SyncResultDto,
  ThemeMode,
  Transaction,
  Wallet,
  AiAccountWithLatest,
  AiProviderAccount,
  AiProviderAccountInput,
  AiUsageSnapshot,
} from './types';

export const api = {
  getAppSnapshot: () => invoke<AppSnapshot>('get_app_snapshot'),
  getMediaPrivacyStatus: () => invoke<MediaPrivacyStatus>('get_media_privacy_status'),
  toggleMicMute: () => invoke<MediaPrivacyStatus>('toggle_mic_mute'),
  setThemeMode: (mode: ThemeMode) => invoke<void>('set_theme_mode', { mode }),

  getFinanceTimelineSeries: (
    timeline: FinanceTimeline,
    referenceYmd: string | null,
    periodOffset: number,
  ) =>
    invoke<FinanceTimelineSeries>('get_finance_timeline_series', {
      timeline,
      referenceYmd,
      periodOffset,
    }),

  createWallet: (name: string, walletType: string, initialBalance: number) =>
    invoke<Wallet>('create_wallet', { name, walletType, initialBalance }),
  updateWallet: (
    id: string,
    name: string,
    walletType: string,
    initialBalance: number,
    isArchived: boolean,
  ) =>
    invoke<void>('update_wallet', {
      id,
      name,
      walletType,
      initialBalance,
      isArchived,
    }),
  deleteWallet: (id: string) => invoke<void>('delete_wallet', { id }),

  createTransaction: (input: {
    walletId: string;
    transferToWalletId: string | null;
    txType: string;
    category: string;
    amount: number;
    txDate: string;
    note: string;
  }) => invoke<Transaction>('create_transaction', input),
  deleteTransaction: (id: string) => invoke<void>('delete_transaction', { id }),
  exportTransactionsCsv: () => invoke<string>('export_transactions_csv'),

  createBudget: (category: string, periodType: string, limitAmount: number) =>
    invoke<Budget>('create_budget', { category, periodType, limitAmount }),
  deleteBudget: (id: string) => invoke<void>('delete_budget', { id }),

  createHabit: (
    title: string,
    category: string,
    scheduleType: string,
    weekdays: number[],
    freezeQuota: number,
  ) =>
    invoke<Habit>('create_habit', {
      title,
      category,
      scheduleType,
      weekdays,
      freezeQuota,
    }),
  logHabit: (habitId: string, logDate: string, status: string, note: string) =>
    invoke<void>('log_habit', { habitId, logDate, status, note }),
  deleteHabit: (id: string) => invoke<void>('delete_habit', { id }),

  createAlarm: (input: {
    title: string;
    timeHhmm: string;
    repeatRule: string;
    weekdays: number[];
    snoozeMin: number;
    syncDismiss: boolean;
    linkedHabitId: string | null;
  }) => invoke<Alarm>('create_alarm', input),
  toggleAlarmEnabled: (id: string, enabled: boolean) =>
    invoke<void>('toggle_alarm_enabled', { id, enabled }),
  deleteAlarm: (id: string) => invoke<void>('delete_alarm', { id }),
  saveQuietHours: (config: QuietHoursConfig) =>
    invoke<void>('save_quiet_hours', { config }),
  triggerTestAlarm: (alarmId: string) =>
    invoke<void>('trigger_test_alarm', { alarmId }),
  dismissActiveAlarm: (markHabitDone: boolean) =>
    invoke<void>('dismiss_active_alarm', { markHabitDone }),
  snoozeActiveAlarm: () => invoke<void>('snooze_active_alarm'),

  getNotifications: () =>
    invoke<IslandNotificationItem[]>('get_notifications'),
  markNotificationsRead: () => invoke<void>('mark_notifications_read'),
  dismissNotification: (id: string) =>
    invoke<void>('dismiss_notification', { id }),
  clearNotifications: () => invoke<void>('clear_notifications'),

  getNotificationRules: () =>
    invoke<NotificationAppRule[]>('get_notification_rules'),
  scanWindowsNotificationApps: () =>
    invoke<NotificationAppRule[]>('scan_windows_notification_apps'),
  updateNotificationAppRule: (rule: NotificationAppRule) =>
    invoke<NotificationAppRule>('update_notification_app_rule', { rule }),
  getNotificationAccessInfo: () =>
    invoke<NotificationAccessInfo>('get_notification_access_info'),
  requestNotificationAccess: () =>
    invoke<NotificationAccessInfo>('request_notification_access'),
  registerSparsePackageIdentity: (relaunch: boolean) =>
    invoke<string>('register_sparse_package_identity', { relaunch }),
  openWindowsNotificationSettings: () =>
    invoke<void>('open_windows_notification_settings'),
  simulateAppNotification: (appId: string) =>
    invoke<string>('simulate_app_notification', { appId }),

  createScheduleItem: (input: ScheduleItemInput) =>
    invoke<[number, number]>('create_schedule_item', { input }),
  importScheduleFile: (filePath: string) =>
    invoke<[number, number]>('import_schedule_file', { filePath }),
  importScheduleBytes: (fileName: string, bytes: number[]) =>
    invoke<[number, number]>('import_schedule_bytes', { fileName, bytes }),
  deleteScheduleItem: (id: string) =>
    invoke<void>('delete_schedule_item', { id }),

  toggleHostMode: (enable: boolean) =>
    invoke<boolean>('toggle_host_mode', { enable }),
  openPairingWindow: () =>
    invoke<PairingSessionInfo>('open_pairing_window'),
  getPairingSession: () =>
    invoke<PairingSessionInfo | null>('get_pairing_session'),
  discoverLanPeers: () => invoke<DiscoveredPeer[]>('discover_lan_peers'),
  pairWithHost: (host: string, port: number, pin: string) =>
    invoke<PairedDevice>('pair_with_host', { host, port, pin }),
  syncWithPeer: (peerId: string) =>
    invoke<SyncResultDto>('sync_with_peer', { peerId }),
  syncAllPeers: () => invoke<string>('sync_all_peers'),
  togglePeerWs: (peerId: string, connect: boolean) =>
    invoke<void>('toggle_peer_ws', { peerId, connect }),
  removePairedDevice: (peerId: string) =>
    invoke<void>('remove_paired_device', { peerId }),

  exportEncryptedBackup: (passphrase: string) =>
    invoke<string>('export_encrypted_backup', { passphrase }),
  importEncryptedBackup: (passphrase: string, jsonOrPath: string) =>
    invoke<string>('import_encrypted_backup', { passphrase, jsonOrPath }),

  enterNotchMode: () => invoke<void>('enter_notch_mode'),
  enterFullWindowMode: () => invoke<void>('enter_full_window_mode'),
  toggleWindowMode: () => invoke<void>('toggle_window_mode'),
  startWindowDragging: () => invoke<void>('window_start_dragging'),
  minimizeWindow: () => invoke<void>('window_minimize'),
  toggleMaximizeWindow: () => invoke<void>('window_toggle_maximize'),
  updateNotchHitRect: (rect: NotchHitRect) =>
    invoke<void>('update_notch_hit_rect', { rect }),
  exitApplication: () => invoke<void>('exit_application'),

  getAiAccounts: () => invoke<AiAccountWithLatest[]>('get_ai_accounts'),
  getAiUsageHistory: (accountId: string, limit = 30) =>
    invoke<AiUsageSnapshot[]>('get_ai_usage_history', { accountId, limit }),
  testAiAccountConnection: (input: AiProviderAccountInput) =>
    invoke<AiUsageSnapshot>('test_ai_account_connection', { input }),
  saveAiAccount: (input: AiProviderAccountInput) =>
    invoke<AiProviderAccount>('save_ai_account', { input }),
  deleteAiAccount: (id: string) => invoke<void>('delete_ai_account', { id }),
  refreshAiAccount: (id: string) => invoke<AiUsageSnapshot>('refresh_ai_account', { id }),
  refreshAllAiAccounts: () => invoke<number>('refresh_all_ai_accounts'),
};

export function onTauriEvent<T>(
  event: string,
  handler: (payload: T) => void,
): Promise<UnlistenFn> {
  return listen<T>(event, (e) => handler(e.payload));
}

export function formatRupiah(amount: number): string {
  const sign = amount < 0 ? '-' : '';
  const abs = Math.abs(Math.round(amount));
  return `${sign}Rp ${abs.toLocaleString('id-ID')}`;
}

export function formatCompactRupiah(amount: number): string {
  const sign = amount < 0 ? '-' : '';
  const abs = Math.abs(amount);
  if (abs >= 1_000_000_000) {
    return `${sign}Rp ${(abs / 1_000_000_000).toFixed(1).replace(/\.0$/, '')}M`;
  }
  if (abs >= 1_000_000) {
    return `${sign}Rp ${(abs / 1_000_000).toFixed(1).replace(/\.0$/, '')}jt`;
  }
  if (abs >= 1_000) {
    return `${sign}Rp ${Math.round(abs / 1_000)}rb`;
  }
  return `${sign}Rp ${Math.round(abs)}`;
}

export function todayYmd(): string {
  const d = new Date();
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, '0');
  const day = String(d.getDate()).padStart(2, '0');
  return `${y}-${m}-${day}`;
}

export function weekdayLabelId(day: number): string {
  const map: Record<number, string> = {
    1: 'Senin',
    2: 'Selasa',
    3: 'Rabu',
    4: 'Kamis',
    5: 'Jumat',
    6: 'Sabtu',
    7: 'Minggu',
  };
  return map[day] ?? `Hari ${day}`;
}

export function weekdayShortId(day: number): string {
  const map: Record<number, string> = {
    1: 'Sen',
    2: 'Sel',
    3: 'Rab',
    4: 'Kam',
    5: 'Jum',
    6: 'Sab',
    7: 'Min',
  };
  return map[day] ?? `${day}`;
}

export function formatRelativeTime(iso: string): string {
  const ms = Date.parse(iso);
  if (Number.isNaN(ms)) return iso;
  const diffSec = Math.max(0, Math.floor((Date.now() - ms) / 1000));
  if (diffSec < 60) return 'Baru saja';
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)} mnt lalu`;
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)} jam lalu`;
  return new Date(ms).toLocaleDateString('id-ID', {
    day: '2-digit',
    month: 'short',
  });
}
