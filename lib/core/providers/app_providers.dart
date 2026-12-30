import 'dart:async';
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../crypto/aes_hmac_crypto.dart';
import '../crypto/crypto_provider.dart';
import '../crypto/secret_store.dart';
import '../database/app_database.dart';
import '../../data/models/ai_token_models.dart';
import '../../data/models/alarm_model.dart';
import '../../data/models/budget_model.dart';
import '../../data/models/habit_log_model.dart';
import '../../data/models/habit_model.dart';
import '../../data/models/paired_device_model.dart';
import '../../data/models/schedule_item_model.dart';
import '../../data/models/screen_time_models.dart';
import '../../data/models/sync_log_model.dart';
import '../../data/models/transaction_model.dart';
import '../../data/models/wallet_model.dart';
import '../../data/repositories/ai_token_repository.dart';
import '../../data/repositories/alarm_repository.dart';
import '../../data/repositories/finance_repository.dart';
import '../../data/repositories/habit_repository.dart';
import '../../data/repositories/schedule_repository.dart';
import '../../data/repositories/screen_time_repository.dart';
import '../../data/repositories/sync_repository.dart';
import '../../domain/services/ai_token_service.dart';
import '../../domain/services/alarm_scheduler.dart';
import '../../domain/services/excel_schedule_importer.dart';
import '../../domain/services/finance_calculator.dart';
import '../../domain/services/screen_time_service.dart';
import '../../domain/services/streak_engine.dart';
import '../../sync/lan_discovery.dart';
import '../../sync/lan_sync_client.dart';
import '../../sync/lan_sync_server.dart';
import '../../sync/lww_merger.dart';

const String _kQuietHoursMetaKey = 'quiet_hours_config';
const String _kThemeModeMetaKey = 'theme_mode';

/// Root providers yang dapat di-override pada `main.dart` maupun pengujian widget.
final appDatabaseProvider = Provider<AppDatabase>((ref) {
  throw UnimplementedError(
    'appDatabaseProvider harus di-override di ProviderScope.',
  );
});

final cryptoProvider = Provider<CryptoProvider>((ref) => AesHmacCrypto());

final secretStoreProvider = Provider<SecretStore>(
  (ref) => FlutterSecureSecretStore(),
);

// ---------------------------------------------------------------------------
// Repositories
// ---------------------------------------------------------------------------

final financeRepositoryProvider = Provider<FinanceRepository>(
  (ref) => FinanceRepository(ref.watch(appDatabaseProvider)),
);

final habitRepositoryProvider = Provider<HabitRepository>(
  (ref) => HabitRepository(ref.watch(appDatabaseProvider)),
);

final alarmRepositoryProvider = Provider<AlarmRepository>(
  (ref) => AlarmRepository(ref.watch(appDatabaseProvider)),
);

final scheduleRepositoryProvider = Provider<ScheduleRepository>(
  (ref) => ScheduleRepository(ref.watch(appDatabaseProvider)),
);

final syncRepositoryProvider = Provider<SyncRepository>(
  (ref) => SyncRepository(ref.watch(appDatabaseProvider)),
);

final aiTokenRepositoryProvider = Provider<AiTokenRepository>(
  (ref) => AiTokenRepository(
    ref.watch(appDatabaseProvider),
    ref.watch(secretStoreProvider),
  ),
);

final screenTimeRepositoryProvider = Provider<ScreenTimeRepository>(
  (ref) => ScreenTimeRepository(ref.watch(appDatabaseProvider)),
);

// ---------------------------------------------------------------------------
// Domain Services
// ---------------------------------------------------------------------------

final financeCalculatorProvider = Provider<FinanceCalculator>(
  (ref) => const FinanceCalculator(),
);

final streakEngineProvider = Provider<StreakEngine>(
  (ref) => const StreakEngine(),
);

final alarmSchedulerProvider = Provider<AlarmScheduler>((ref) {
  final scheduler = AlarmScheduler();
  ref.onDispose(() {
    scheduler.dispose();
  });
  return scheduler;
});

final hyperOsDiagnosticsServiceProvider = Provider<HyperOsDiagnosticsService>(
  (ref) => HyperOsDiagnosticsService(),
);

final excelScheduleImporterProvider = Provider<ExcelScheduleImporter>(
  (ref) => const ExcelScheduleImporter(),
);

final aiTokenServiceProvider = Provider<AiTokenService>((ref) {
  final service = AiTokenService(ref.watch(aiTokenRepositoryProvider));
  ref.onDispose(service.dispose);
  return service;
});

final screenTimeServiceProvider = Provider<ScreenTimeService>(
  (ref) => ScreenTimeService(ref.watch(screenTimeRepositoryProvider)),
);

// ---------------------------------------------------------------------------
// LAN Sync Services
// ---------------------------------------------------------------------------

final lwwMergerProvider = Provider<LwwMerger>(
  (ref) => LwwMerger(ref.watch(appDatabaseProvider)),
);

final lanSyncServerProvider = Provider<LanSyncServer>((ref) {
  final server = LanSyncServer(
    database: ref.watch(appDatabaseProvider),
    syncRepository: ref.watch(syncRepositoryProvider),
    crypto: ref.watch(cryptoProvider),
    secretStore: ref.watch(secretStoreProvider),
    onDataMerged: () {
      invalidateAllDataContainer(ref);
      unawaited(
        (() async {
          try {
            final alarms = await ref.read(alarmRepositoryProvider).getAlarms();
            final quiet = await ref.read(quietHoursProvider.future);
            await ref
                .read(alarmSchedulerProvider)
                .syncScheduledAlarms(alarms, quietHours: quiet);
          } catch (_) {}
        })(),
      );
    },
  );
  ref.onDispose(() {
    server.dispose();
  });
  return server;
});

final lanSyncClientProvider = Provider<LanSyncClient>((ref) {
  final client = LanSyncClient(
    database: ref.watch(appDatabaseProvider),
    syncRepository: ref.watch(syncRepositoryProvider),
    crypto: ref.watch(cryptoProvider),
    secretStore: ref.watch(secretStoreProvider),
  );
  ref.onDispose(() {
    client.dispose();
  });
  return client;
});

final lanDiscoveryServiceProvider = Provider<LanDiscoveryService>((ref) {
  final discovery = LanDiscoveryService();
  ref.onDispose(() {
    discovery.dispose();
  });
  return discovery;
});

// ---------------------------------------------------------------------------
// UI & Sync Runtime State Providers
// ---------------------------------------------------------------------------

class ThemeModeNotifier extends StateNotifier<ThemeMode> {
  ThemeModeNotifier(this._db) : super(ThemeMode.dark) {
    unawaited(_load());
  }

  final AppDatabase _db;
  bool _userChanged = false;

  Future<void> _load() async {
    final raw = await _db.getMeta(_kThemeModeMetaKey);
    if (!mounted || _userChanged || raw == null) return;
    final loaded = raw == 'light' ? ThemeMode.light : ThemeMode.dark;
    if (state != loaded) {
      state = loaded;
    }
  }

  Future<void> setMode(ThemeMode mode) async {
    _userChanged = true;
    state = mode;
    await _db.setMeta(
      _kThemeModeMetaKey,
      mode == ThemeMode.light ? 'light' : 'dark',
    );
  }

  Future<void> toggle() =>
      setMode(state == ThemeMode.dark ? ThemeMode.light : ThemeMode.dark);
}

final themeModeProvider =
    StateNotifierProvider<ThemeModeNotifier, ThemeMode>((ref) {
  return ThemeModeNotifier(ref.watch(appDatabaseProvider));
});

final syncHostActiveProvider = StateProvider<bool>((ref) => false);

final connectedWsPeerIdProvider = StateProvider<String?>((ref) => null);

// ---------------------------------------------------------------------------
// Reactive Data Providers
// ---------------------------------------------------------------------------

final walletsProvider = FutureProvider<List<WalletModel>>((ref) async {
  return ref.watch(financeRepositoryProvider).getWallets(includeArchived: false);
});

final allWalletsProvider = FutureProvider<List<WalletModel>>((ref) async {
  return ref.watch(financeRepositoryProvider).getWallets(includeArchived: true);
});

final transactionsProvider = FutureProvider<List<TransactionModel>>((ref) async {
  return ref.watch(financeRepositoryProvider).getTransactions();
});

final budgetsProvider = FutureProvider<List<BudgetModel>>((ref) async {
  return ref.watch(financeRepositoryProvider).getBudgets();
});

final habitsProvider = FutureProvider<List<HabitModel>>((ref) async {
  return ref.watch(habitRepositoryProvider).getHabits(includeArchived: false);
});

final habitLogsProvider = FutureProvider<List<HabitLogModel>>((ref) async {
  return ref.watch(habitRepositoryProvider).getHabitLogs();
});

final alarmsProvider = FutureProvider<List<AlarmModel>>((ref) async {
  return ref.watch(alarmRepositoryProvider).getAlarms();
});

final scheduleItemsProvider = FutureProvider<List<ScheduleItemModel>>((ref) async {
  return ref.watch(scheduleRepositoryProvider).getScheduleItems();
});

final pairedDevicesProvider = FutureProvider<List<PairedDeviceModel>>((ref) async {
  return ref.watch(syncRepositoryProvider).getPairedDevices();
});

final syncLogsProvider = FutureProvider<List<SyncLogModel>>((ref) async {
  return ref.watch(syncRepositoryProvider).getSyncLogs(limit: 50);
});

final aiAccountsProvider = FutureProvider<List<AiAccountWithLatest>>((ref) async {
  return ref.watch(aiTokenRepositoryProvider).getAccounts();
});

final aiUsageHistoryProvider =
    FutureProvider.family<List<AiUsageSnapshot>, String>((ref, accountId) async {
  return ref.watch(aiTokenRepositoryProvider).getUsageHistory(accountId, limit: 30);
});

final screenTimeSummaryProvider = FutureProvider<ScreenTimeSummary>((ref) async {
  return ref.watch(screenTimeServiceProvider).syncFromAndroidAndLoadSummary();
});

final quietHoursProvider = FutureProvider<QuietHoursConfig>((ref) async {
  final raw = await ref.watch(appDatabaseProvider).getMeta(_kQuietHoursMetaKey);
  if (raw == null || raw.isEmpty) {
    return const QuietHoursConfig(
      enabled: false,
      weekdays: <int>[1, 2, 3, 4],
      startHhmm: '07:30',
      endHhmm: '16:00',
    );
  }
  try {
    final map = jsonDecode(raw) as Map<String, dynamic>;
    final weekdaysRaw = (map['weekdays'] as List<dynamic>?) ?? <dynamic>[1, 2, 3, 4];
    return QuietHoursConfig(
      enabled: map['enabled'] == true,
      weekdays: weekdaysRaw.map((e) => (e as num).toInt()).toList(),
      startHhmm: (map['start_hhmm'] as String?) ?? '07:30',
      endHhmm: (map['end_hhmm'] as String?) ?? '16:00',
    );
  } catch (_) {
    return const QuietHoursConfig(
      enabled: false,
      weekdays: <int>[1, 2, 3, 4],
      startHhmm: '07:30',
      endHhmm: '16:00',
    );
  }
});

/// Menyimpan konfigurasi Profil Senyap Kuliah ke `app_meta` dan menyegarkan jadwal alarm.
Future<void> saveQuietHoursConfig(WidgetRef ref, QuietHoursConfig config) async {
  final db = ref.read(appDatabaseProvider);
  await db.setMeta(
    _kQuietHoursMetaKey,
    jsonEncode(<String, dynamic>{
      'enabled': config.enabled,
      'weekdays': config.weekdays,
      'start_hhmm': config.startHhmm,
      'end_hhmm': config.endHhmm,
    }),
  );
  ref.invalidate(quietHoursProvider);
  final alarms = await ref.read(alarmRepositoryProvider).getAlarms();
  await ref.read(alarmSchedulerProvider).syncScheduledAlarms(
        alarms,
        quietHours: config,
      );
}

/// Invalidasi seluruh data reaktif dari sisi widget setelah mutasi lokal atau sinkronisasi LAN.
void invalidateAllData(WidgetRef ref) {
  ref.invalidate(walletsProvider);
  ref.invalidate(allWalletsProvider);
  ref.invalidate(transactionsProvider);
  ref.invalidate(budgetsProvider);
  ref.invalidate(habitsProvider);
  ref.invalidate(habitLogsProvider);
  ref.invalidate(alarmsProvider);
  ref.invalidate(scheduleItemsProvider);
  ref.invalidate(pairedDevicesProvider);
  ref.invalidate(syncLogsProvider);
  ref.invalidate(quietHoursProvider);
  ref.invalidate(aiAccountsProvider);
  ref.invalidate(screenTimeSummaryProvider);
}

/// Invalidasi seluruh data reaktif dari sisi `Ref` (container/provider).
void invalidateAllDataContainer(Ref ref) {
  ref.invalidate(walletsProvider);
  ref.invalidate(allWalletsProvider);
  ref.invalidate(transactionsProvider);
  ref.invalidate(budgetsProvider);
  ref.invalidate(habitsProvider);
  ref.invalidate(habitLogsProvider);
  ref.invalidate(alarmsProvider);
  ref.invalidate(scheduleItemsProvider);
  ref.invalidate(pairedDevicesProvider);
  ref.invalidate(syncLogsProvider);
  ref.invalidate(quietHoursProvider);
  ref.invalidate(aiAccountsProvider);
  ref.invalidate(screenTimeSummaryProvider);
}
