import 'dart:async';
import 'dart:io';
import 'dart:math' as math;

import 'package:audioplayers/audioplayers.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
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
    if (!DateTimeUtils.isValidTimeHhmm(startHhmm) ||
        !DateTimeUtils.isValidTimeHhmm(endHhmm)) {
      return false;
    }

    final startMin = _hhmmToMinutes(startHhmm);
    final endMin = _hhmmToMinutes(endHhmm);
    final curMin = dt.hour * 60 + dt.minute;

    if (startMin <= endMin) {
      return weekdays.contains(dt.weekday) &&
          curMin >= startMin &&
          curMin < endMin;
    }
    // Rentang melewati tengah malam (mis. 22:00 - 06:00):
    // dini hari (< endMin) merupakan lanjutan malam sebelumnya.
    final prevWeekday =
        dt.weekday == DateTime.monday ? DateTime.sunday : dt.weekday - 1;
    return (weekdays.contains(dt.weekday) && curMin >= startMin) ||
        (weekdays.contains(prevWeekday) && curMin < endMin);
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
  static const String _androidChannelId = 'awaken_alarm_channel_v2';
  static const String _androidChannelName = 'Alarm AWAKEN';

  final StreamController<AlarmRingEvent> _ringController =
      StreamController<AlarmRingEvent>.broadcast();
  final Map<String, Timer> _scheduledTimers = <String, Timer>{};
  final Map<String, Timer> _snoozeTimers = <String, Timer>{};

  FlutterLocalNotificationsPlugin? _notifications;
  AudioPlayer? _audioPlayer;
  Uint8List? _cachedAlarmWav;
  List<AlarmModel> _lastAlarms = const <AlarmModel>[];
  QuietHoursConfig? _lastQuietHours;
  String? _pendingNotificationAlarmId;
  String? lastScheduleWarning;
  bool _initialized = false;
  bool _disposed = false;

  /// Callback ketika pengguna mematikan alarm secara lokal (untuk broadcast LAN `alarm_dismissed`).
  void Function(String alarmId, String dismissedAtUtc)? onLocalDismiss;

  /// Callback untuk menonaktifkan alarm sekali pakai (`once`) setelah berbunyi atau dimatikan.
  Future<void> Function(String alarmId)? onDisableOnceAlarm;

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
        // Legacy 'once' alarm tanpa tanggal eksplisit: jangan berbunyi lagi bila sudah dimatikan setelah dibuat.
        if (alarm.lastDismissedAt != null &&
            alarm.lastDismissedAt!.compareTo(alarm.createdAt) >= 0) {
          return false;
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
        await _notifications!.initialize(
          initSettings,
          onDidReceiveNotificationResponse: _onNotificationResponse,
        );
        final launchDetails =
            await _notifications!.getNotificationAppLaunchDetails();
        final launchPayload = launchDetails?.notificationResponse?.payload;
        if (launchDetails?.didNotificationLaunchApp == true &&
            launchPayload != null &&
            launchPayload.isNotEmpty) {
          _pendingNotificationAlarmId = launchPayload;
        }
      } catch (_) {
        _notifications = null;
      }
    }
  }

  /// Meminta izin notifikasi, exact alarm, dan full-screen intent pada Android 13+/14+.
  Future<void> requestAndroidAlarmPermissions() async {
    if (kIsWeb || !Platform.isAndroid || _notifications == null) return;
    final androidPlugin =
        _notifications!.resolvePlatformSpecificImplementation<
            AndroidFlutterLocalNotificationsPlugin>();
    if (androidPlugin == null) return;

    try {
      await androidPlugin.requestNotificationsPermission();
    } catch (_) {}
    try {
      await androidPlugin.requestExactAlarmsPermission();
    } catch (_) {}
    try {
      await androidPlugin.requestFullScreenIntentPermission();
    } catch (_) {}
  }

  void _onNotificationResponse(NotificationResponse response) {
    final alarmId = response.payload;
    if (alarmId == null || alarmId.isEmpty) return;
    final match =
        _lastAlarms.where((a) => a.id == alarmId && !a.isDeleted).firstOrNull;
    if (match != null) {
      _fireAlarm(match);
    } else {
      _pendingNotificationAlarmId = alarmId;
    }
  }

  AndroidNotificationDetails _androidAlarmDetails() {
    return AndroidNotificationDetails(
      _androidChannelId,
      _androidChannelName,
      channelDescription: 'Notifikasi alarm prioritas tinggi AWAKEN',
      importance: Importance.max,
      priority: Priority.max,
      fullScreenIntent: true,
      ongoing: true,
      autoCancel: true,
      visibility: NotificationVisibility.public,
      category: AndroidNotificationCategory.alarm,
      audioAttributesUsage: AudioAttributesUsage.alarm,
      sound: const UriAndroidNotificationSound(
        'content://settings/system/alarm_alert',
      ),
      // FLAG_INSISTENT (4) membuat nada alarm Android berdering terus hingga dimatikan.
      additionalFlags: Int32List.fromList(<int>[4]),
    );
  }

  Future<void> _scheduleAndroidNotification({
    required int id,
    required AlarmModel alarm,
    required DateTime triggerAt,
    String? bodyOverride,
  }) async {
    if (kIsWeb || !Platform.isAndroid || _notifications == null) return;

    final tzTime = tz.TZDateTime.from(triggerAt.toUtc(), tz.UTC);
    final details = NotificationDetails(android: _androidAlarmDetails());
    final body = bodyOverride ?? 'Alarm AWAKEN • ${alarm.timeHhmm}';

    try {
      await _notifications!.zonedSchedule(
        id,
        alarm.title,
        body,
        tzTime,
        details,
        androidScheduleMode: AndroidScheduleMode.alarmClock,
        uiLocalNotificationDateInterpretation:
            UILocalNotificationDateInterpretation.absoluteTime,
        payload: alarm.id,
      );
    } catch (_) {
      lastScheduleWarning =
          'Izin "Alarms & reminders" belum aktif; Android memakai jadwal perkiraan.';
      try {
        await _notifications!.zonedSchedule(
          id,
          alarm.title,
          body,
          tzTime,
          details,
          androidScheduleMode: AndroidScheduleMode.inexactAllowWhileIdle,
          uiLocalNotificationDateInterpretation:
              UILocalNotificationDateInterpretation.absoluteTime,
          payload: alarm.id,
        );
      } catch (fallbackErr) {
        lastScheduleWarning =
            'Gagal menjadwalkan notifikasi alarm Android: $fallbackErr';
      }
    }
  }

  Future<void> _scheduleSingleAlarm(
    AlarmModel alarm,
    DateTime referenceNow, {
    QuietHoursConfig? quietHours,
  }) async {
    _scheduledTimers.remove(alarm.id)?.cancel();
    if (_disposed || !alarm.enabled || alarm.isDeleted) return;

    final next = computeNextTrigger(alarm, referenceNow, quietHours: quietHours);
    if (next == null) return;

    final delay = next.difference(DateTime.now());
    if (delay <= const Duration(hours: 24)) {
      _scheduledTimers[alarm.id] = Timer(
        delay.isNegative ? Duration.zero : delay,
        () => _fireAlarm(alarm),
      );
    }

    await _scheduleAndroidNotification(
      id: _notificationIdFor(alarm.id),
      alarm: alarm,
      triggerAt: next,
    );
  }

  /// Menyelaraskan seluruh jadwal alarm aktif terhadap daftar [alarms] dan [quietHours].
  Future<void> syncScheduledAlarms(
    List<AlarmModel> alarms, {
    QuietHoursConfig? quietHours,
  }) async {
    if (_disposed) return;

    final prevAlarms = _lastAlarms;
    _lastAlarms = List<AlarmModel>.unmodifiable(alarms);
    _lastQuietHours = quietHours;
    lastScheduleWarning = null;

    for (final timer in _scheduledTimers.values) {
      timer.cancel();
    }
    _scheduledTimers.clear();

    final now = DateTime.now();

    if (!kIsWeb && Platform.isAndroid && _notifications != null) {
      // Batalkan per ID agar notifikasi snooze yang sedang aktif tidak ikut terhapus!
      final activeEnabledIds = alarms
          .where((a) => a.enabled && !a.isDeleted)
          .map((a) => a.id)
          .toSet();
      final knownIds = <String>{
        ...prevAlarms.map((a) => a.id),
        ...alarms.map((a) => a.id),
      };
      for (final id in knownIds) {
        try {
          await _notifications!.cancel(_notificationIdFor(id));
          if (!activeEnabledIds.contains(id)) {
            await _notifications!.cancel(_snoozeNotificationIdFor(id));
          }
        } catch (_) {}
      }
    }

    for (final alarm in alarms) {
      await _scheduleSingleAlarm(alarm, now, quietHours: quietHours);
    }

    final pendingId = _pendingNotificationAlarmId;
    if (pendingId != null) {
      _pendingNotificationAlarmId = null;
      final match = _lastAlarms
          .where((a) => a.id == pendingId && !a.isDeleted)
          .firstOrNull;
      if (match != null) {
        _fireAlarm(match);
      }
    }
  }

  /// Menghasilkan nada dering WAV 16kHz 16-bit mono berdenyut untuk pemutar alarm in-app.
  @visibleForTesting
  static Uint8List buildAlarmToneWav() {
    const sampleRate = 16000;
    const durationSec = 2;
    const numSamples = sampleRate * durationSec;
    const dataSize = numSamples * 2;
    final bytes = Uint8List(44 + dataSize);
    final header = ByteData.sublistView(bytes);

    void writeAscii(int offset, String text) {
      for (var i = 0; i < text.length; i++) {
        bytes[offset + i] = text.codeUnitAt(i);
      }
    }

    writeAscii(0, 'RIFF');
    header.setUint32(4, 36 + dataSize, Endian.little);
    writeAscii(8, 'WAVEfmt ');
    header.setUint32(16, 16, Endian.little);
    header.setUint16(20, 1, Endian.little);
    header.setUint16(22, 1, Endian.little);
    header.setUint32(24, sampleRate, Endian.little);
    header.setUint32(28, sampleRate * 2, Endian.little);
    header.setUint16(32, 2, Endian.little);
    header.setUint16(34, 16, Endian.little);
    writeAscii(36, 'data');
    header.setUint32(40, dataSize, Endian.little);

    for (var i = 0; i < numSamples; i++) {
      final t = i / sampleRate;
      final cyclePos = t % 0.5;
      var env = 0.0;
      if (cyclePos < 0.35) {
        env = 1.0;
        if (cyclePos < 0.015) env = cyclePos / 0.015;
        if (cyclePos > 0.32) env = (0.35 - cyclePos) / 0.03;
      }
      final tone = math.sin(2 * math.pi * 880 * t) +
          0.6 * math.sin(2 * math.pi * 1318.5 * t);
      final sample = (tone * env * 0.42 * 32767).round().clamp(-32767, 32767);
      header.setInt16(44 + i * 2, sample, Endian.little);
    }

    return bytes;
  }

  Future<void> _startRingtone() async {
    if (_disposed) return;
    try {
      ServicesBinding.instance;
    } catch (_) {
      return;
    }
    try {
      final player = _audioPlayer ??= AudioPlayer();
      final wav = _cachedAlarmWav ??= buildAlarmToneWav();
      await player.setReleaseMode(ReleaseMode.loop);
      await player.setAudioContext(
        AudioContext(
          android: const AudioContextAndroid(
            stayAwake: true,
            contentType: AndroidContentType.sonification,
            usageType: AndroidUsageType.alarm,
            audioFocus: AndroidAudioFocus.gainTransientMayDuck,
          ),
        ),
      );
      await player.play(BytesSource(wav, mimeType: 'audio/wav'));
    } catch (_) {
      // Aman di lingkungan uji headless atau bila plugin audio tidak tersedia.
    }
  }

  /// Memicu dering alarm secara eksplisit (berguna untuk pengujian & pratinjau UI).
  void triggerAlarmNow(AlarmModel alarm) {
    _fireAlarm(alarm);
  }

  void _fireAlarm(AlarmModel alarm) {
    if (_disposed || _ringController.isClosed) return;
    unawaited(_startRingtone());
    _ringController.add(
      AlarmRingEvent(alarm: alarm, triggeredAt: DateTime.now()),
    );
    if (alarm.repeatRule == AlarmRepeatRule.once) {
      if (onDisableOnceAlarm != null) {
        unawaited(onDisableOnceAlarm!(alarm.id));
      }
    } else {
      unawaited(
        _scheduleSingleAlarm(
          alarm,
          DateTime.now().add(const Duration(minutes: 1)),
          quietHours: _lastQuietHours,
        ),
      );
    }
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
        await _notifications!.cancel(_snoozeNotificationIdFor(alarmId));
      } catch (_) {
        // Guard aman untuk lingkungan uji.
      }
    }

    final matched = _lastAlarms.where((a) => a.id == alarmId).firstOrNull;
    if (matched != null && matched.repeatRule == AlarmRepeatRule.once) {
      if (onDisableOnceAlarm != null) {
        await onDisableOnceAlarm!(alarmId);
      }
    } else if (matched != null && matched.enabled && !matched.isDeleted) {
      await _scheduleSingleAlarm(
        matched,
        DateTime.now(),
        quietHours: _lastQuietHours,
      );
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

    if (!kIsWeb && Platform.isAndroid && _notifications != null) {
      try {
        await _notifications!.cancel(_notificationIdFor(alarm.id));
      } catch (_) {}
    }

    final delay = Duration(minutes: alarm.snoozeMin);
    final triggerAt = DateTime.now().add(delay);

    _snoozeTimers.remove(alarm.id)?.cancel();
    _snoozeTimers[alarm.id] = Timer(delay, () => _fireAlarm(alarm));

    await _scheduleAndroidNotification(
      id: _snoozeNotificationIdFor(alarm.id),
      alarm: alarm,
      triggerAt: triggerAt,
      bodyOverride: 'Snooze • ${alarm.title}',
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

  int _snoozeNotificationIdFor(String alarmId) =>
      (alarmId.hashCode ^ 0x5a5a5a5a) & 0x7fffffff;
}
