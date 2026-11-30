import 'dart:async';
import 'dart:io';

import 'package:android_alarm_manager_plus/android_alarm_manager_plus.dart';
import 'package:audioplayers/audioplayers.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_local_notifications/flutter_local_notifications.dart';
import 'package:permission_handler/permission_handler.dart' as perm;
import 'package:timezone/data/latest.dart' as tz_data;
import 'package:timezone/timezone.dart' as tz;

import '../../core/utils/date_time_utils.dart';
import '../../data/models/alarm_model.dart';

/// Konfigurasi Profil Senyap Kuliah (Quiet Hours) untuk membisukan alarm pada jam kelas.
class QuietHoursConfig {
  final bool enabled;
  final List<int> weekdays;
  final String startHhmm;
  final String endHhmm;

  const QuietHoursConfig({
    this.enabled = false,
    this.weekdays = const <int>[1, 2, 3, 4],
    this.startHhmm = '07:30',
    this.endHhmm = '16:00',
  });

  bool isQuietTime(DateTime dt) {
    if (!enabled) return false;
    if (!weekdays.contains(dt.weekday)) return false;
    if (!DateTimeUtils.isValidTimeHhmm(startHhmm) ||
        !DateTimeUtils.isValidTimeHhmm(endHhmm)) {
      return false;
    }

    final startMin = _hhmmToMinutes(startHhmm);
    final endMin = _hhmmToMinutes(endHhmm);
    final curMin = dt.hour * 60 + dt.minute;

    if (startMin <= endMin) {
      return curMin >= startMin && curMin < endMin;
    }
    // Rentang melewati tengah malam (mis. 22:00 - 06:00)
    return curMin >= startMin || curMin < endMin;
  }

  Map<String, dynamic> toJson() => <String, dynamic>{
        'enabled': enabled,
        'weekdays': weekdays,
        'start_hhmm': startHhmm,
        'end_hhmm': endHhmm,
      };

  factory QuietHoursConfig.fromJson(Map<String, dynamic> json) {
    final rawWeekdays = json['weekdays'];
    final parsedWeekdays = rawWeekdays is List
        ? rawWeekdays.whereType<num>().map((e) => e.toInt()).toList()
        : const <int>[1, 2, 3, 4];

    return QuietHoursConfig(
      enabled: json['enabled'] == true,
      weekdays: parsedWeekdays,
      startHhmm: (json['start_hhmm'] as String?) ?? '07:30',
      endHhmm: (json['end_hhmm'] as String?) ?? '16:00',
    );
  }

  QuietHoursConfig copyWith({
    bool? enabled,
    List<int>? weekdays,
    String? startHhmm,
    String? endHhmm,
  }) {
    return QuietHoursConfig(
      enabled: enabled ?? this.enabled,
      weekdays: weekdays ?? this.weekdays,
      startHhmm: startHhmm ?? this.startHhmm,
      endHhmm: endHhmm ?? this.endHhmm,
    );
  }

  static int _hhmmToMinutes(String hhmm) {
    final parts = hhmm.split(':');
    return int.parse(parts[0]) * 60 + int.parse(parts[1]);
  }
}

/// Event ketika sebuah alarm aktif sedang berdering.
class AlarmRingEvent {
  final AlarmModel alarm;
  final DateTime triggeredAt;

  const AlarmRingEvent({
    required this.alarm,
    required this.triggeredAt,
  });
}

/// Laporan pemeriksaan kesehatan izin alarm (Android HyperOS / Windows Desktop).
class HyperOsHealthReport {
  final bool isAndroid;
  final bool exactAlarmGranted;
  final bool notificationGranted;
  final bool batteryOptimizationIgnored;
  final String platformLabel;
  final List<String> recommendations;

  const HyperOsHealthReport({
    required this.isAndroid,
    required this.exactAlarmGranted,
    required this.notificationGranted,
    required this.batteryOptimizationIgnored,
    required this.platformLabel,
    required this.recommendations,
  });

  bool get allHealthy =>
      !isAndroid ||
      (exactAlarmGranted && notificationGranted && batteryOptimizationIgnored);
}

/// Layanan diagnostik izin alarm Android HyperOS (POCO F6) & info Desktop.
class HyperOsDiagnosticsService {
  const HyperOsDiagnosticsService();

  Future<HyperOsHealthReport> checkHealth() async {
    final isAndroid = !kIsWeb && Platform.isAndroid;
    if (!isAndroid) {
      return const HyperOsHealthReport(
        isAndroid: false,
        exactAlarmGranted: true,
        notificationGranted: true,
        batteryOptimizationIgnored: true,
        platformLabel: 'Desktop (Windows / Linux)',
        recommendations: <String>[
          'Di Desktop, alarm berjalan selama aplikasi AWAKEN aktif dan dapat disinkronkan via LAN dengan ponsel Android.',
        ],
      );
    }

    var exactAlarm = false;
    var notification = false;
    var batteryIgnored = false;

    try {
      exactAlarm = await perm.Permission.scheduleExactAlarm.isGranted;
    } catch (_) {
      exactAlarm = false;
    }

    try {
      notification = await perm.Permission.notification.isGranted;
    } catch (_) {
      notification = false;
    }

    try {
      batteryIgnored =
          await perm.Permission.ignoreBatteryOptimizations.isGranted;
    } catch (_) {
      batteryIgnored = false;
    }

    final recs = <String>[];
    if (!exactAlarm) {
      recs.add('Aktifkan izin "Alarms & reminders" (Exact Alarm) agar alarm tepat waktu.');
    }
    if (!notification) {
      recs.add('Izinkan notifikasi AWAKEN agar dering dan aksi dismiss tampil di layar kunci.');
    }
    if (!batteryIgnored) {
      recs.add('Atur Battery Saver ke "No Restrictions" (Tanpa Pembatasan) di HyperOS.');
    }
    recs.addAll(const <String>[
      'Aktifkan Autostart (Mulai Otomatis) untuk AWAKEN di Pengaturan HyperOS.',
      'Kunci (Lock) aplikasi AWAKEN pada menu Recents agar tidak ditutup agresif oleh memori HyperOS.',
    ]);

    return HyperOsHealthReport(
      isAndroid: true,
      exactAlarmGranted: exactAlarm,
      notificationGranted: notification,
      batteryOptimizationIgnored: batteryIgnored,
      platformLabel: 'Android (HyperOS / POCO)',
      recommendations: recs,
    );
  }

  Future<bool> openAppSettings() async {
    if (kIsWeb || !Platform.isAndroid) return false;
    try {
      return await perm.openAppSettings();
    } catch (_) {
      return false;
    }
  }
}

/// Penjadwal alarm lintas-platform (in-app Timer untuk Desktop/foreground +
/// Local Notifications & Exact Alarm pada Android).
class AlarmScheduler {
  static const String _androidChannelId = 'awaken_alarm_channel';
  static const String _androidChannelName = 'Alarm AWAKEN';

  final StreamController<AlarmRingEvent> _ringController =
      StreamController<AlarmRingEvent>.broadcast();
  final Map<String, Timer> _scheduledTimers = <String, Timer>{};
  final Map<String, Timer> _snoozeTimers = <String, Timer>{};

  FlutterLocalNotificationsPlugin? _notifications;
  AudioPlayer? _audioPlayer;
  bool _initialized = false;
  bool _disposed = false;

  /// Callback ketika pengguna mematikan alarm secara lokal (untuk broadcast LAN `alarm_dismissed`).
  void Function(String alarmId, String dismissedAtUtc)? onLocalDismiss;

  Stream<AlarmRingEvent> get ringEvents => _ringController.stream;

  /// Menghitung waktu pemicu alarm berikutnya secara deterministik relatif terhadap [now].
  static DateTime? computeNextTrigger(
    AlarmModel alarm,
    DateTime now, {
    QuietHoursConfig? quietHours,
  }) {
    if (!alarm.enabled || alarm.isDeleted) return null;
    if (!DateTimeUtils.isValidTimeHhmm(alarm.timeHhmm)) return null;

    final parts = alarm.timeHhmm.split(':');
    final hour = int.parse(parts[0]);
    final minute = int.parse(parts[1]);

    for (var dayOffset = 0; dayOffset <= 400; dayOffset++) {
      final candidate = DateTime(
        now.year,
        now.month,
        now.day + dayOffset,
        hour,
        minute,
      );
      if (!candidate.isAfter(now)) continue;

      if (!_matchesRepeatRule(alarm, candidate)) continue;

      if (quietHours != null && quietHours.isQuietTime(candidate)) {
        // Jika alarm sekali pakai tepat jatuh di jam senyap, lewati hari ini atau hentikan
        // jika tanggalnya dikunci secara eksplisit.
        if (alarm.repeatRule == AlarmRepeatRule.once &&
            alarm.repeatConfig['date'] is String) {
          return null;
        }
        continue;
      }

      return candidate;
    }

    return null;
  }

  static bool _matchesRepeatRule(AlarmModel alarm, DateTime candidate) {
    switch (alarm.repeatRule) {
      case AlarmRepeatRule.once:
        final specificDate = alarm.repeatConfig['date'];
        if (specificDate is String && DateTimeUtils.isValidDateYmd(specificDate)) {
          return DateTimeUtils.toLocalDateString(candidate) == specificDate;
        }
        return true;

      case AlarmRepeatRule.daily:
        return true;

      case AlarmRepeatRule.alternateDay:
        final rawAnchor = alarm.repeatConfig['anchor_date'];
        final anchor = (rawAnchor is String &&
                DateTimeUtils.isValidDateYmd(rawAnchor))
            ? rawAnchor
            : DateTimeUtils.toLocalDateString(
                DateTimeUtils.parseUtcIso(alarm.createdAt),
              );
        final candidateYmd = DateTimeUtils.toLocalDateString(candidate);
        return DateTimeUtils.daysBetweenYmd(anchor, candidateYmd) % 2 == 0;

      case AlarmRepeatRule.specificDays:
        final rawWeekdays = alarm.repeatConfig['weekdays'];
        if (rawWeekdays is! List || rawWeekdays.isEmpty) return false;
        final allowed = rawWeekdays
            .whereType<num>()
            .map((e) => e.toInt())
            .toSet();
        return allowed.contains(candidate.weekday);
    }
  }

  /// Inisialisasi zona waktu serta plugin notifikasi/alarm khusus Android.
  Future<void> initialize() async {
    if (_initialized) return;
    _initialized = true;

    try {
      tz_data.initializeTimeZones();
    } catch (_) {
      // Aman bila sudah diinisialisasi sebelumnya.
    }

    if (!kIsWeb && Platform.isAndroid) {
      try {
        _notifications = FlutterLocalNotificationsPlugin();
        const androidInit =
            AndroidInitializationSettings('@mipmap/ic_launcher');
        const initSettings = InitializationSettings(android: androidInit);
        await _notifications!.initialize(initSettings);
      } catch (_) {
        _notifications = null;
      }

      try {
        await AndroidAlarmManager.initialize();
      } catch (_) {
        // Guard untuk lingkungan uji headless.
      }
    }
  }

  /// Menyelaraskan seluruh jadwal alarm aktif terhadap daftar [alarms] dan [quietHours].
  Future<void> syncScheduledAlarms(
    List<AlarmModel> alarms, {
    QuietHoursConfig? quietHours,
  }) async {
    if (_disposed) return;

    for (final timer in _scheduledTimers.values) {
      timer.cancel();
    }
    _scheduledTimers.clear();

    final now = DateTime.now();

    if (!kIsWeb && Platform.isAndroid && _notifications != null) {
      try {
        await _notifications!.cancelAll();
      } catch (_) {
        // Abaikan pada lingkungan tanpa channel plugin.
      }
    }

    for (final alarm in alarms) {
      if (!alarm.enabled || alarm.isDeleted) continue;
      final next = computeNextTrigger(alarm, now, quietHours: quietHours);
      if (next == null) continue;

      final delay = next.difference(now);
      // Jadwalkan in-app timer jika masih dalam 24 jam agar tidak melebihi batas timer Dart.
      if (delay <= const Duration(hours: 24)) {
        _scheduledTimers[alarm.id] = Timer(delay, () {
          _fireAlarm(alarm);
        });
      }

      if (!kIsWeb && Platform.isAndroid && _notifications != null) {
        try {
          final tzTime = tz.TZDateTime.from(next.toUtc(), tz.UTC);
          const androidDetails = AndroidNotificationDetails(
            _androidChannelId,
            _androidChannelName,
            channelDescription: 'Notifikasi alarm prioritas tinggi AWAKEN',
            importance: Importance.max,
            priority: Priority.max,
            fullScreenIntent: true,
            category: AndroidNotificationCategory.alarm,
          );
          await _notifications!.zonedSchedule(
            _notificationIdFor(alarm.id),
            alarm.title,
            'Alarm AWAKEN • ${alarm.timeHhmm}',
            tzTime,
            const NotificationDetails(android: androidDetails),
            androidScheduleMode: AndroidScheduleMode.exactAllowWhileIdle,
            uiLocalNotificationDateInterpretation:
                UILocalNotificationDateInterpretation.absoluteTime,
          );
        } catch (_) {
          // Guard aman jika izin exact alarm belum diberikan atau headless test.
        }
      }
    }
  }

  /// Memicu dering alarm secara eksplisit (berguna untuk pengujian & pratinjau UI).
  void triggerAlarmNow(AlarmModel alarm) {
    _fireAlarm(alarm);
  }

  void _fireAlarm(AlarmModel alarm) {
    if (_disposed || _ringController.isClosed) return;
    _ringController.add(
      AlarmRingEvent(alarm: alarm, triggeredAt: DateTime.now()),
    );
  }

  /// Mematikan alarm yang sedang berdering atau tertunda snooze.
  Future<void> dismissAlarm(
    String alarmId, {
    bool fromRemote = false,
  }) async {
    _snoozeTimers.remove(alarmId)?.cancel();

    if (_audioPlayer != null) {
      try {
        await _audioPlayer!.stop();
      } catch (_) {
        // Abaikan bila audio belum aktif.
      }
    }

    if (!kIsWeb && Platform.isAndroid && _notifications != null) {
      try {
        await _notifications!.cancel(_notificationIdFor(alarmId));
      } catch (_) {
        // Guard aman untuk lingkungan uji.
      }
    }

    if (!fromRemote) {
      onLocalDismiss?.call(alarmId, DateTimeUtils.nowUtcIso());
    }
  }

  /// Menunda alarm sesuai durasi `snoozeMin` milik [alarm].
  Future<void> snoozeAlarm(AlarmModel alarm) async {
    if (_disposed) return;

    if (_audioPlayer != null) {
      try {
        await _audioPlayer!.stop();
      } catch (_) {
        // Abaikan bila audio belum aktif.
      }
    }

    _snoozeTimers.remove(alarm.id)?.cancel();
    _snoozeTimers[alarm.id] = Timer(
      Duration(minutes: alarm.snoozeMin),
      () => _fireAlarm(alarm),
    );
  }

  /// Melepaskan seluruh timer, stream, dan resource audio.
  Future<void> dispose() async {
    _disposed = true;
    for (final timer in _scheduledTimers.values) {
      timer.cancel();
    }
    _scheduledTimers.clear();
    for (final timer in _snoozeTimers.values) {
      timer.cancel();
    }
    _snoozeTimers.clear();

    if (_audioPlayer != null) {
      try {
        await _audioPlayer!.dispose();
      } catch (_) {}
      _audioPlayer = null;
    }
    await _ringController.close();
  }

  int _notificationIdFor(String alarmId) => alarmId.hashCode & 0x7fffffff;
}
