import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../../data/models/screen_time_models.dart';
import '../../data/repositories/screen_time_repository.dart';

/// Jembatan native Android `UsageStatsManager` untuk Durasi Penggunaan Layar (opt-in, privat & lokal).
class ScreenTimeService {
  static const MethodChannel _channel =
      MethodChannel('com.nerium.awaken/screen_time');

  final ScreenTimeRepository _repository;

  const ScreenTimeService(this._repository);

  bool get isAndroidNative => !kIsWeb && Platform.isAndroid;

  Future<bool> hasUsageAccess() async {
    if (!isAndroidNative) return false;
    try {
      final granted = await _channel.invokeMethod<bool>('hasUsageAccess');
      return granted == true;
    } on MissingPluginException {
      return false;
    } on PlatformException {
      return false;
    }
  }

  Future<void> openUsageAccessSettings() async {
    if (!isAndroidNative) return;
    try {
      await _channel.invokeMethod<bool>('openUsageAccessSettings');
    } on MissingPluginException {
      // Abaikan pada environment uji tanpa embedding Android.
    } on PlatformException {
      // Abaikan pada ROM OEM yang membatasi intent.
    }
  }

  Future<ScreenTimeSummary> syncFromAndroidAndLoadSummary() async {
    var granted = false;
    if (isAndroidNative) {
      granted = await hasUsageAccess();
      if (granted) {
        try {
          final raw = await _channel
              .invokeMapMethod<String, dynamic>('queryScreenTime14d');
          if (raw != null) {
            for (final entry in raw.entries) {
              final value = entry.value;
              if (value is! Map) continue;
              final activeSec =
                  (value['active_seconds'] as num?)?.toInt() ?? 0;
              final appsRaw = value['apps'];
              final apps = <String, int>{};
              if (appsRaw is Map) {
                for (final ae in appsRaw.entries) {
                  final sec = (ae.value as num?)?.toInt() ?? 0;
                  if (sec > 0) {
                    apps[ae.key.toString()] = sec;
                  }
                }
              }
              if (activeSec > 0 || apps.isNotEmpty) {
                await _repository.upsertDailySnapshot(
                  entry.key,
                  activeSec,
                  apps,
                );
              }
            }
          }
        } on MissingPluginException {
          // Tidak crash di test environment.
        } on PlatformException {
          // Tetap tampilkan data SQLite lokal bila UsageStats gagal.
        }
      }
    }

    return _repository.getSummary14d(
      usageAccessGranted: granted,
      isAndroidNative: isAndroidNative,
    );
  }

  Future<void> recordLocalSessionSeconds(int secs) async {
    if (secs <= 0) return;
    // UsageStatsManager sudah mencakup AWAKEN; hindari penghitungan ganda saat Usage Access aktif.
    if (isAndroidNative && await hasUsageAccess()) return;
    final ymd = ScreenTimeRepository.formatYmd(DateTime.now());
    await _repository.addScreenTime(
      ymd,
      secs,
      <String, int>{'AWAKEN': secs},
    );
  }

  /// Membagi interval penggunaan [start]..[end] berdasarkan batas tengah malam waktu lokal.
  static Map<String, int> splitIntervalByLocalMidnight(
    DateTime start,
    DateTime end,
  ) {
    final result = <String, int>{};
    var cur = start.toLocal();
    final finish = end.toLocal();
    if (!finish.isAfter(cur)) return result;

    while (cur.isBefore(finish)) {
      final nextMidnight = DateTime(cur.year, cur.month, cur.day + 1);
      final segEnd = finish.isBefore(nextMidnight) ? finish : nextMidnight;
      final secs = segEnd.difference(cur).inSeconds;
      if (secs > 0) {
        final key = ScreenTimeRepository.formatYmd(cur);
        result[key] = (result[key] ?? 0) + secs;
      }
      cur = segEnd;
    }
    return result;
  }
}
