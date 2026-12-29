import 'dart:convert';

import 'package:sqflite/sqflite.dart';

import '../../core/database/app_database.dart';
import '../models/screen_time_models.dart';

/// Repository lokal untuk tabel `screen_time_daily` (non-sync, tidak masuk `AppDatabase.syncTables`).
class ScreenTimeRepository {
  final AppDatabase _appDb;

  const ScreenTimeRepository(this._appDb);

  static const List<String> _monthsShort = <String>[
    '',
    'Jan',
    'Feb',
    'Mar',
    'Apr',
    'Mei',
    'Jun',
    'Jul',
    'Agu',
    'Sep',
    'Okt',
    'Nov',
    'Des',
  ];

  static const List<String> _daysShort = <String>[
    '',
    'Sen',
    'Sel',
    'Rab',
    'Kam',
    'Jum',
    'Sab',
    'Min',
  ];

  static String formatYmd(DateTime dt) {
    final l = dt.toLocal();
    final y = l.year.toString().padLeft(4, '0');
    final m = l.month.toString().padLeft(2, '0');
    final d = l.day.toString().padLeft(2, '0');
    return '$y-$m-$d';
  }

  /// Menambahkan durasi sesi aktif lokal ke baris tanggal tertentu.
  Future<void> addScreenTime(
    String dateYmd,
    int deltaSeconds,
    Map<String, int> appDeltas,
  ) async {
    if (deltaSeconds <= 0) return;
    final rows = await _appDb.db.query(
      'screen_time_daily',
      where: 'date_ymd = ?',
      whereArgs: <Object?>[dateYmd],
      limit: 1,
    );

    var total = deltaSeconds;
    final mergedApps = <String, int>{};

    if (rows.isNotEmpty) {
      total += (rows.first['active_seconds'] as num?)?.toInt() ?? 0;
      mergedApps.addAll(_decodeApps(rows.first['app_breakdown_json'] as String?));
    }

    for (final entry in appDeltas.entries) {
      if (entry.value <= 0) continue;
      mergedApps[entry.key] = (mergedApps[entry.key] ?? 0) + entry.value;
    }

    await _appDb.db.insert(
      'screen_time_daily',
      <String, Object?>{
        'date_ymd': dateYmd,
        'active_seconds': total,
        'app_breakdown_json': jsonEncode(mergedApps),
        'updated_at': DateTime.now().toUtc().toIso8601String(),
      },
      conflictAlgorithm: ConflictAlgorithm.replace,
    );
    await pruneOlderThan();
  }

  /// Memperbarui snapshot harian dari Android `UsageStatsManager` secara langsung (overwrite)
  /// agar koreksi partisi tengah malam lokal / WIB tidak terkunci oleh nilai ganda sebelumnya.
  Future<void> upsertDailySnapshot(
    String dateYmd,
    int activeSeconds,
    Map<String, int> apps,
  ) async {
    if (activeSeconds <= 0 && apps.isEmpty) return;
    final cleanApps = <String, int>{
      for (final entry in apps.entries)
        if (entry.value > 0) entry.key: entry.value,
    };

    await _appDb.db.insert(
      'screen_time_daily',
      <String, Object?>{
        'date_ymd': dateYmd,
        'active_seconds': activeSeconds,
        'app_breakdown_json': jsonEncode(cleanApps),
        'updated_at': DateTime.now().toUtc().toIso8601String(),
      },
      conflictAlgorithm: ConflictAlgorithm.replace,
    );
    await pruneOlderThan();
  }

  /// Menghapus data screen time lokal yang lebih lama dari [retentionDays] hari.
  Future<void> pruneOlderThan({int retentionDays = 90, DateTime? now}) async {
    final today = (now ?? DateTime.now()).toLocal();
    final cutoff =
        DateTime(today.year, today.month, today.day - retentionDays);
    final cutoffYmd = formatYmd(cutoff);
    await _appDb.db.delete(
      'screen_time_daily',
      where: 'date_ymd < ?',
      whereArgs: <Object?>[cutoffYmd],
    );
  }

  /// Menyusun ringkasan 14 hari terakhir (berurut dari hari terlama hingga hari ini).
  Future<ScreenTimeSummary> getSummary14d({
    DateTime? now,
    bool usageAccessGranted = false,
    bool isAndroidNative = false,
  }) async {
    final today = (now ?? DateTime.now()).toLocal();
    final startDate = DateTime(today.year, today.month, today.day)
        .subtract(const Duration(days: 13));
    final startYmd = formatYmd(startDate);
    final endYmd = formatYmd(today);

    final rows = await _appDb.db.query(
      'screen_time_daily',
      where: 'date_ymd >= ? AND date_ymd <= ?',
      whereArgs: <Object?>[startYmd, endYmd],
    );

    final byDate = <String, (int, Map<String, int>)>{};
    for (final row in rows) {
      final ymd = row['date_ymd'] as String?;
      if (ymd == null) continue;
      final secs = (row['active_seconds'] as num?)?.toInt() ?? 0;
      final apps = _decodeApps(row['app_breakdown_json'] as String?);
      byDate[ymd] = (secs, apps);
    }

    final points = <ScreenTimePoint>[];
    final agg14d = <String, int>{};
    final aggToday = <String, int>{};
    var total14d = 0;
    var last7d = 0;
    var prev7d = 0;
    var todaySeconds = 0;

    for (var i = 0; i < 14; i++) {
      final d = startDate.add(Duration(days: i));
      final ymd = formatYmd(d);
      final entry = byDate[ymd];
      final secs = entry?.$1 ?? 0;
      final apps = entry?.$2 ?? const <String, int>{};

      var topApp = '';
      var topSec = 0;
      for (final ae in apps.entries) {
        if (ae.value > topSec) {
          topSec = ae.value;
          topApp = ae.key;
        }
        agg14d[ae.key] = (agg14d[ae.key] ?? 0) + ae.value;
        if (i == 13) {
          aggToday[ae.key] = (aggToday[ae.key] ?? 0) + ae.value;
        }
      }

      total14d += secs;
      if (i < 7) {
        prev7d += secs;
      } else {
        last7d += secs;
      }
      if (i == 13) {
        todaySeconds = secs;
      }

      final mon = _monthsShort[d.month];
      final wd = _daysShort[d.weekday];
      points.add(
        ScreenTimePoint(
          dateYmd: ymd,
          shortLabel: '${d.day} $mon',
          fullLabel: '$wd, ${d.day} $mon',
          activeSeconds: secs,
          topApp: topApp,
        ),
      );
    }

    final activeDays = points.where((p) => p.activeSeconds > 0).length;
    final avgDaily = activeDays > 0 ? total14d ~/ activeDays : 0;

    final deltaPct = prev7d > 0
        ? ((last7d - prev7d) / prev7d) * 100.0
        : (last7d > 0 ? 100.0 : 0.0);
    final todayVsAvgPct = avgDaily > 0
        ? ((todaySeconds - avgDaily) / avgDaily) * 100.0
        : 0.0;

    return ScreenTimeSummary(
      total14dSeconds: total14d,
      todaySeconds: todaySeconds,
      avgDailySeconds: avgDaily,
      deltaPct: deltaPct,
      todayVsAvgPct: todayVsAvgPct,
      points: points,
      topAppsToday: _toSortedTopApps(aggToday),
      topApps14d: _toSortedTopApps(agg14d),
      usageAccessGranted: usageAccessGranted,
      isAndroidNative: isAndroidNative,
    );
  }

  static Map<String, int> _decodeApps(String? raw) {
    if (raw == null || raw.isEmpty) return <String, int>{};
    try {
      final decoded = jsonDecode(raw);
      if (decoded is! Map) return <String, int>{};
      final out = <String, int>{};
      for (final entry in decoded.entries) {
        final k = entry.key.toString();
        final v = entry.value;
        if (v is num && v > 0) {
          out[k] = v.toInt();
        }
      }
      return out;
    } catch (_) {
      return <String, int>{};
    }
  }

  static List<AppUsageItem> _toSortedTopApps(Map<String, int> map) {
    final list = map.entries
        .where((e) => e.value > 0)
        .map((e) => AppUsageItem(appName: e.key, activeSeconds: e.value))
        .toList()
      ..sort((a, b) => b.activeSeconds.compareTo(a.activeSeconds));
    return list.take(5).toList();
  }
}
