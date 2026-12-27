import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path/path.dart' as p;
import 'package:path_provider/path_provider.dart';
import 'package:sqflite/sqflite.dart';
import 'package:sqflite_common_ffi/sqflite_ffi.dart'
    show databaseFactoryFfi, sqfliteFfiInit;
import 'package:uuid/uuid.dart';

/// Pengelola basis data SQLite lokal AWAKEN (Android & Desktop Windows/Linux/macOS).
class AppDatabase {
  static const int _schemaVersion = 4;
  static const String _dbFileName = 'awaken.db';
  static const String _metaDeviceIdKey = 'local_device_id';
  static const String _metaDeviceNameKey = 'local_device_name';
  static const String _metaDevicePlatformKey = 'local_device_platform';

  /// Urutan tabel sinkronisasi sesuai dependensi foreign key (parent -> child).
  static const List<String> syncTables = <String>[
    'wallets',
    'transactions',
    'budgets',
    'habits',
    'habit_logs',
    'alarms',
    'schedule_items',
  ];

  static bool _ffiInitialized = false;

  final Database db;
  final String localDeviceId;
  final String localDeviceName;
  final String localPlatform;

  AppDatabase._({
    required this.db,
    required this.localDeviceId,
    required this.localDeviceName,
    required this.localPlatform,
  });

  /// Inisialisasi sqflite FFI untuk platform desktop (Windows, Linux, macOS).
  static void _ensureFfiInitialized() {
    if (_ffiInitialized) return;
    if (!kIsWeb &&
        (Platform.isWindows || Platform.isLinux || Platform.isMacOS)) {
      sqfliteFfiInit();
      databaseFactory = databaseFactoryFfi;
    }
    _ffiInitialized = true;
  }

  static String _detectPlatform() {
    if (kIsWeb) return 'linux';
    if (Platform.isAndroid) return 'android';
    if (Platform.isWindows) return 'windows';
    return 'linux';
  }

  static String _defaultDeviceName(String platform) {
    try {
      final host = Platform.localHostname.trim();
      if (host.isNotEmpty) return host;
    } catch (_) {
      // Fallback aman bila hostname tidak tersedia.
    }
    switch (platform) {
      case 'android':
        return 'AWAKEN Android';
      case 'windows':
        return 'AWAKEN Windows';
      default:
        return 'AWAKEN Desktop';
    }
  }

  /// Membuka basis data permanen `awaken.db` di direktori support aplikasi.
  static Future<AppDatabase> openDefault() async {
    _ensureFfiInitialized();
    final dir = await getApplicationSupportDirectory();
    if (!await dir.exists()) {
      await dir.create(recursive: true);
    }
    final dbPath = p.join(dir.path, _dbFileName);
    final db = await openDatabase(
      dbPath,
      version: _schemaVersion,
      onConfigure: _onConfigure,
      onCreate: _onCreate,
      onUpgrade: _onUpgrade,
      onOpen: _onOpen,
    );
    return _bootstrapIdentity(db);
  }

  /// Membuka basis data in-memory terisolasi (untuk pengujian unit & integrasi).
  static Future<AppDatabase> openInMemory({
    String? deviceId,
    String? deviceName,
    String? platform,
  }) async {
    _ensureFfiInitialized();
    final db = await openDatabase(
      inMemoryDatabasePath,
      version: _schemaVersion,
      singleInstance: false,
      onConfigure: _onConfigure,
      onCreate: _onCreate,
      onUpgrade: _onUpgrade,
      onOpen: _onOpen,
    );
    return _bootstrapIdentity(
      db,
      overrideDeviceId: deviceId,
      overrideDeviceName: deviceName,
      overridePlatform: platform,
    );
  }

  static Future<void> _onConfigure(Database db) async {
    await db.execute('PRAGMA foreign_keys = ON');
  }

  static Future<void> _onOpen(Database db) async {
    // Gunakan rawQuery agar tidak melempar error di Android sqflite saat PRAGMA mengembalikan baris.
    await db.rawQuery('PRAGMA journal_mode = WAL');
    await db.rawQuery('PRAGMA synchronous = NORMAL');
  }

  static Future<void> _onCreate(Database db, int version) async {
    final batch = db.batch();

    // 1. app_meta
    batch.execute('''
      CREATE TABLE app_meta (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
      )
    ''');

    // 2. paired_devices
    batch.execute('''
      CREATE TABLE paired_devices (
        device_id TEXT PRIMARY KEY,
        device_name TEXT NOT NULL,
        platform TEXT NOT NULL CHECK (platform IN ('android', 'windows', 'linux')),
        last_ip TEXT,
        last_port INTEGER NOT NULL DEFAULT 54321,
        last_sync_at TEXT,
        paired_at TEXT NOT NULL
      )
    ''');

    // 3. wallets
    batch.execute('''
      CREATE TABLE wallets (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        type TEXT NOT NULL CHECK (type IN ('cash', 'ewallet', 'bank', 'savings')),
        initial_balance INTEGER NOT NULL DEFAULT 0,
        is_archived INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        deleted_at TEXT,
        updated_by_device TEXT NOT NULL
      )
    ''');

    // 4. transactions
    batch.execute('''
      CREATE TABLE transactions (
        id TEXT PRIMARY KEY,
        wallet_id TEXT NOT NULL REFERENCES wallets(id) ON DELETE RESTRICT,
        transfer_to_wallet_id TEXT REFERENCES wallets(id) ON DELETE RESTRICT,
        tx_type TEXT NOT NULL CHECK (tx_type IN ('income', 'expense', 'transfer')),
        category TEXT NOT NULL,
        amount INTEGER NOT NULL CHECK (amount > 0),
        tx_date TEXT NOT NULL,
        note TEXT NOT NULL DEFAULT '',
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        deleted_at TEXT,
        updated_by_device TEXT NOT NULL
      )
    ''');

    // 5. budgets
    batch.execute('''
      CREATE TABLE budgets (
        id TEXT PRIMARY KEY,
        category TEXT NOT NULL,
        period_type TEXT NOT NULL CHECK (period_type IN ('weekly', 'monthly')),
        limit_amount INTEGER NOT NULL CHECK (limit_amount > 0),
        start_day INTEGER NOT NULL DEFAULT 1,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        deleted_at TEXT,
        updated_by_device TEXT NOT NULL
      )
    ''');

    // 6. habits
    batch.execute('''
      CREATE TABLE habits (
        id TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        category TEXT NOT NULL DEFAULT 'general',
        schedule_type TEXT NOT NULL CHECK (schedule_type IN ('daily', 'alternate_day', 'specific_days')),
        schedule_config TEXT NOT NULL DEFAULT '{}',
        start_date TEXT NOT NULL,
        freeze_quota INTEGER NOT NULL DEFAULT 1,
        is_archived INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        deleted_at TEXT,
        updated_by_device TEXT NOT NULL
      )
    ''');

    // 7. habit_logs
    batch.execute('''
      CREATE TABLE habit_logs (
        id TEXT PRIMARY KEY,
        habit_id TEXT NOT NULL REFERENCES habits(id) ON DELETE CASCADE,
        log_date TEXT NOT NULL,
        status TEXT NOT NULL CHECK (status IN ('done', 'rest', 'missed', 'frozen')),
        note TEXT NOT NULL DEFAULT '',
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        deleted_at TEXT,
        updated_by_device TEXT NOT NULL
      )
    ''');

    // 8. alarms
    batch.execute('''
      CREATE TABLE alarms (
        id TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        time_hhmm TEXT NOT NULL,
        repeat_rule TEXT NOT NULL CHECK (repeat_rule IN ('once', 'daily', 'alternate_day', 'specific_days')),
        repeat_config TEXT NOT NULL DEFAULT '{}',
        enabled INTEGER NOT NULL DEFAULT 1,
        snooze_min INTEGER NOT NULL DEFAULT 5 CHECK (snooze_min >= 1),
        sync_dismiss INTEGER NOT NULL DEFAULT 1,
        linked_habit_id TEXT REFERENCES habits(id) ON DELETE SET NULL,
        last_dismissed_at TEXT,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        deleted_at TEXT,
        updated_by_device TEXT NOT NULL
      )
    ''');

    // 9. sync_logs
    batch.execute('''
      CREATE TABLE sync_logs (
        id TEXT PRIMARY KEY,
        peer_device_id TEXT NOT NULL,
        synced_at TEXT NOT NULL,
        pushed_count INTEGER NOT NULL DEFAULT 0,
        pulled_count INTEGER NOT NULL DEFAULT 0,
        status TEXT NOT NULL CHECK (status IN ('success', 'rejected', 'error')),
        detail TEXT NOT NULL DEFAULT ''
      )
    ''');

    // 10. schedule_items
    batch.execute('''
      CREATE TABLE schedule_items (
        id TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        day_of_week INTEGER NOT NULL CHECK (day_of_week >= 1 AND day_of_week <= 7),
        start_time TEXT NOT NULL,
        end_time TEXT NOT NULL DEFAULT '',
        category TEXT NOT NULL DEFAULT 'Umum',
        location TEXT NOT NULL DEFAULT '',
        note TEXT NOT NULL DEFAULT '',
        source TEXT NOT NULL DEFAULT 'manual',
        linked_alarm_id TEXT REFERENCES alarms(id) ON DELETE SET NULL,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        deleted_at TEXT,
        updated_by_device TEXT NOT NULL
      )
    ''');

    // 11. ai_provider_accounts (lokal, tidak disinkronkan via LAN)
    batch.execute('''
      CREATE TABLE ai_provider_accounts (
        id TEXT PRIMARY KEY,
        provider TEXT NOT NULL,
        label TEXT NOT NULL,
        base_url TEXT,
        org_or_project_id TEXT,
        monthly_budget_usd REAL,
        token_quota_limit INTEGER,
        alert_threshold_pct REAL NOT NULL DEFAULT 20.0,
        refresh_interval_sec INTEGER NOT NULL DEFAULT 300,
        enabled INTEGER NOT NULL DEFAULT 1,
        api_key_masked TEXT NOT NULL DEFAULT '',
        last_alerted_date TEXT,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
      )
    ''');

    // 12. ai_usage_snapshots (lokal, retensi per akun)
    batch.execute('''
      CREATE TABLE ai_usage_snapshots (
        id TEXT PRIMARY KEY,
        account_id TEXT NOT NULL REFERENCES ai_provider_accounts(id) ON DELETE CASCADE,
        fetched_at TEXT NOT NULL,
        status TEXT NOT NULL,
        metric_kind TEXT NOT NULL,
        balance_usd REAL,
        spent_usd REAL,
        limit_usd REAL,
        tokens_used INTEGER,
        tokens_remaining INTEGER,
        tokens_limit INTEGER,
        requests_remaining INTEGER,
        requests_limit INTEGER,
        remaining_pct REAL,
        reset_at TEXT,
        error_message TEXT
      )
    ''');

    // 13. screen_time_daily (lokal, tidak disinkronkan via LAN)
    batch.execute('''
      CREATE TABLE IF NOT EXISTS screen_time_daily (
        date_ymd TEXT PRIMARY KEY,
        active_seconds INTEGER NOT NULL DEFAULT 0,
        app_breakdown_json TEXT NOT NULL DEFAULT '{}',
        updated_at TEXT NOT NULL
      )
    ''');

    // Indexes
    batch.execute(
      'CREATE INDEX IF NOT EXISTS idx_wallets_updated_at ON wallets(updated_at)',
    );
    batch.execute(
      'CREATE INDEX IF NOT EXISTS idx_transactions_wallet_date ON transactions(wallet_id, tx_date)',
    );
    batch.execute(
      'CREATE INDEX IF NOT EXISTS idx_transactions_updated_at ON transactions(updated_at)',
    );
    batch.execute(
      'CREATE INDEX IF NOT EXISTS idx_budgets_updated_at ON budgets(updated_at)',
    );
    batch.execute(
      'CREATE INDEX IF NOT EXISTS idx_habits_updated_at ON habits(updated_at)',
    );
    batch.execute(
      'CREATE UNIQUE INDEX IF NOT EXISTS uq_habit_log_active ON habit_logs(habit_id, log_date) WHERE deleted_at IS NULL',
    );
    batch.execute(
      'CREATE INDEX IF NOT EXISTS idx_habit_logs_updated_at ON habit_logs(updated_at)',
    );
    batch.execute(
      'CREATE INDEX IF NOT EXISTS idx_alarms_updated_at ON alarms(updated_at)',
    );
    batch.execute(
      'CREATE INDEX IF NOT EXISTS idx_sync_logs_synced_at ON sync_logs(synced_at DESC)',
    );
    batch.execute(
      'CREATE INDEX IF NOT EXISTS idx_schedule_items_updated_at ON schedule_items(updated_at)',
    );
    batch.execute(
      'CREATE INDEX IF NOT EXISTS idx_ai_snapshots_acc_time ON ai_usage_snapshots(account_id, fetched_at DESC)',
    );

    await batch.commit(noResult: true);
  }

  static Future<void> _onUpgrade(
    Database db,
    int oldVersion,
    int newVersion,
  ) async {
    if (oldVersion < 2) {
      await db.execute('''
        CREATE TABLE IF NOT EXISTS schedule_items (
          id TEXT PRIMARY KEY,
          title TEXT NOT NULL,
          day_of_week INTEGER NOT NULL CHECK (day_of_week >= 1 AND day_of_week <= 7),
          start_time TEXT NOT NULL,
          end_time TEXT NOT NULL DEFAULT '',
          category TEXT NOT NULL DEFAULT 'Umum',
          location TEXT NOT NULL DEFAULT '',
          note TEXT NOT NULL DEFAULT '',
          source TEXT NOT NULL DEFAULT 'manual',
          linked_alarm_id TEXT REFERENCES alarms(id) ON DELETE SET NULL,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL,
          deleted_at TEXT,
          updated_by_device TEXT NOT NULL
        )
      ''');
      await db.execute(
        'CREATE INDEX IF NOT EXISTS idx_schedule_items_updated_at ON schedule_items(updated_at)',
      );
    }
    if (oldVersion < 3) {
      await db.execute('''
        CREATE TABLE IF NOT EXISTS ai_provider_accounts (
          id TEXT PRIMARY KEY,
          provider TEXT NOT NULL,
          label TEXT NOT NULL,
          base_url TEXT,
          org_or_project_id TEXT,
          monthly_budget_usd REAL,
          token_quota_limit INTEGER,
          alert_threshold_pct REAL NOT NULL DEFAULT 20.0,
          refresh_interval_sec INTEGER NOT NULL DEFAULT 300,
          enabled INTEGER NOT NULL DEFAULT 1,
          api_key_masked TEXT NOT NULL DEFAULT '',
          last_alerted_date TEXT,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        )
      ''');
      await db.execute('''
        CREATE TABLE IF NOT EXISTS ai_usage_snapshots (
          id TEXT PRIMARY KEY,
          account_id TEXT NOT NULL REFERENCES ai_provider_accounts(id) ON DELETE CASCADE,
          fetched_at TEXT NOT NULL,
          status TEXT NOT NULL,
          metric_kind TEXT NOT NULL,
          balance_usd REAL,
          spent_usd REAL,
          limit_usd REAL,
          tokens_used INTEGER,
          tokens_remaining INTEGER,
          tokens_limit INTEGER,
          requests_remaining INTEGER,
          requests_limit INTEGER,
          remaining_pct REAL,
          reset_at TEXT,
          error_message TEXT
        )
      ''');
      await db.execute(
        'CREATE INDEX IF NOT EXISTS idx_ai_snapshots_acc_time ON ai_usage_snapshots(account_id, fetched_at DESC)',
      );
    }
    if (oldVersion < 4) {
      await db.execute('''
        CREATE TABLE IF NOT EXISTS screen_time_daily (
          date_ymd TEXT PRIMARY KEY,
          active_seconds INTEGER NOT NULL DEFAULT 0,
          app_breakdown_json TEXT NOT NULL DEFAULT '{}',
          updated_at TEXT NOT NULL
        )
      ''');
    }
  }

  static Future<AppDatabase> _bootstrapIdentity(
    Database db, {
    String? overrideDeviceId,
    String? overrideDeviceName,
    String? overridePlatform,
  }) async {
    const uuid = Uuid();
    final detectedPlatform = overridePlatform ?? _detectPlatform();

    String? existingId = await _readMeta(db, _metaDeviceIdKey);
    if (overrideDeviceId != null && overrideDeviceId.isNotEmpty) {
      existingId = overrideDeviceId;
      await _writeMeta(db, _metaDeviceIdKey, existingId);
    } else if (existingId == null || existingId.isEmpty) {
      existingId = uuid.v4();
      await _writeMeta(db, _metaDeviceIdKey, existingId);
    }

    String? existingName = await _readMeta(db, _metaDeviceNameKey);
    if (overrideDeviceName != null && overrideDeviceName.isNotEmpty) {
      existingName = overrideDeviceName;
      await _writeMeta(db, _metaDeviceNameKey, existingName);
    } else if (existingName == null || existingName.isEmpty) {
      existingName = _defaultDeviceName(detectedPlatform);
      await _writeMeta(db, _metaDeviceNameKey, existingName);
    }

    String? existingPlatform = await _readMeta(db, _metaDevicePlatformKey);
    if (overridePlatform != null && overridePlatform.isNotEmpty) {
      existingPlatform = overridePlatform;
      await _writeMeta(db, _metaDevicePlatformKey, existingPlatform);
    } else if (existingPlatform == null || existingPlatform.isEmpty) {
      existingPlatform = detectedPlatform;
      await _writeMeta(db, _metaDevicePlatformKey, existingPlatform);
    }

    return AppDatabase._(
      db: db,
      localDeviceId: existingId,
      localDeviceName: existingName,
      localPlatform: existingPlatform,
    );
  }

  static Future<String?> _readMeta(Database db, String key) async {
    final rows = await db.query(
      'app_meta',
      columns: const <String>['value'],
      where: 'key = ?',
      whereArgs: <Object?>[key],
      limit: 1,
    );
    if (rows.isEmpty) return null;
    return rows.first['value'] as String?;
  }

  static Future<void> _writeMeta(Database db, String key, String value) async {
    await db.insert(
      'app_meta',
      <String, Object?>{'key': key, 'value': value},
      conflictAlgorithm: ConflictAlgorithm.replace,
    );
  }

  /// Membaca nilai metadata berdasarkan [key].
  Future<String?> getMeta(String key) => _readMeta(db, key);

  /// Menyimpan atau memperbarui pasangan metadata [key] -> [value].
  Future<void> setMeta(String key, String value) => _writeMeta(db, key, value);

  /// Menutup koneksi basis data.
  Future<void> close() => db.close();
}
