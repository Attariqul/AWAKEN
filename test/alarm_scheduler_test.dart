import 'dart:convert';

import 'package:awaken/core/database/app_database.dart';
import 'package:awaken/data/models/alarm_model.dart';
import 'package:awaken/data/repositories/alarm_repository.dart';
import 'package:awaken/domain/services/alarm_scheduler.dart';
import 'package:flutter_test/flutter_test.dart';

AlarmModel _buildAlarm({
  String id = 'alarm-1',
  String title = 'Alarm Uji',
  String timeHhmm = '06:00',
  AlarmRepeatRule repeatRule = AlarmRepeatRule.daily,
  Map<String, dynamic> repeatConfig = const <String, dynamic>{},
  bool enabled = true,
  int snoozeMin = 5,
}) {
  return AlarmModel(
    id: id,
    title: title,
    timeHhmm: timeHhmm,
    repeatRule: repeatRule,
    repeatConfig: repeatConfig,
    enabled: enabled,
    snoozeMin: snoozeMin,
    createdAt: '2026-04-01T00:00:00.000Z',
    updatedAt: '2026-04-01T00:00:00.000Z',
    updatedByDevice: 'test-device',
  );
}

void main() {
  group('AlarmScheduler & QuietHoursConfig', () {
    test('computeNextTrigger supports once, daily, alternateDay, and specificDays', () {
      final now = DateTime(2026, 4, 6, 8, 0); // Senin

      final onceSpecific = _buildAlarm(
        timeHhmm: '07:00',
        repeatRule: AlarmRepeatRule.once,
        repeatConfig: const <String, dynamic>{'date': '2026-04-08'},
      );
      expect(
        AlarmScheduler.computeNextTrigger(onceSpecific, now),
        DateTime(2026, 4, 8, 7, 0),
      );

      final daily = _buildAlarm(
        timeHhmm: '06:30',
        repeatRule: AlarmRepeatRule.daily,
      );
      expect(
        AlarmScheduler.computeNextTrigger(daily, now),
        DateTime(2026, 4, 7, 6, 30),
      );

      final alternate = _buildAlarm(
        timeHhmm: '09:00',
        repeatRule: AlarmRepeatRule.alternateDay,
        repeatConfig: const <String, dynamic>{'anchor_date': '2026-04-05'},
      );
      // Anchor 2026-04-05 (selisih 0), 2026-04-06 selisih 1 (lewat), 2026-04-07 selisih 2 (aktif).
      expect(
        AlarmScheduler.computeNextTrigger(alternate, now),
        DateTime(2026, 4, 7, 9, 0),
      );

      final specificDays = _buildAlarm(
        timeHhmm: '07:30',
        repeatRule: AlarmRepeatRule.specificDays,
        repeatConfig: const <String, dynamic>{
          'weekdays': <int>[DateTime.wednesday, DateTime.friday],
        },
      );
      expect(
        AlarmScheduler.computeNextTrigger(specificDays, now),
        DateTime(2026, 4, 8, 7, 30),
      );
    });

    test('computeNextTrigger skips overnight quiet hours window', () {
      const overnightQuiet = QuietHoursConfig(
        enabled: true,
        weekdays: <int>[DateTime.monday],
        startHhmm: '22:00',
        endHhmm: '06:00',
      );

      expect(overnightQuiet.isQuietTime(DateTime(2026, 4, 6, 23, 0)), isTrue);
      // Senin 05:30 adalah lanjutan Minggu malam (bukan Senin malam)
      expect(overnightQuiet.isQuietTime(DateTime(2026, 4, 6, 5, 30)), isFalse);
      // Selasa 05:30 adalah lanjutan Senin malam
      expect(overnightQuiet.isQuietTime(DateTime(2026, 4, 7, 5, 30)), isTrue);
      expect(overnightQuiet.isQuietTime(DateTime(2026, 4, 7, 6, 0)), isFalse);

      final daily = _buildAlarm(timeHhmm: '23:00');
      // Senin 23:00 ada di jam senyap; Selasa tidak masuk weekdays quietHours.
      expect(
        AlarmScheduler.computeNextTrigger(
          daily,
          DateTime(2026, 4, 6, 21, 0),
          quietHours: overnightQuiet,
        ),
        DateTime(2026, 4, 7, 23, 0),
      );
    });

    test('snoozeAlarm and dismissAlarm cancel snooze and fire onLocalDismiss once', () async {
      final scheduler = AlarmScheduler();
      addTearDown(scheduler.dispose);

      String? dismissedId;
      String? dismissedAt;
      var ringCount = 0;
      final sub = scheduler.ringEvents.listen((_) => ringCount++);
      addTearDown(sub.cancel);

      scheduler.onLocalDismiss = (id, atUtc) {
        dismissedId = id;
        dismissedAt = atUtc;
      };

      final alarm = _buildAlarm(id: 'alarm-snooze', snoozeMin: 5);
      await scheduler.syncScheduledAlarms(<AlarmModel>[alarm]);
      scheduler.triggerAlarmNow(alarm);
      await Future<void>.delayed(Duration.zero);
      expect(ringCount, 1);

      await scheduler.snoozeAlarm(alarm);
      await scheduler.dismissAlarm(alarm.id, fromRemote: false);
      expect(dismissedId, 'alarm-snooze');
      expect(dismissedAt, isNotEmpty);

      dismissedId = null;
      await scheduler.dismissAlarm(alarm.id, fromRemote: true);
      expect(dismissedId, isNull);
    });

    test('buildAlarmToneWav produces a valid RIFF/WAVE PCM buffer', () {
      final wav = AlarmScheduler.buildAlarmToneWav();
      expect(wav.length, 44 + 16000 * 2 * 2);
      expect(ascii.decode(wav.sublist(0, 4)), 'RIFF');
      expect(ascii.decode(wav.sublist(8, 12)), 'WAVE');
      expect(ascii.decode(wav.sublist(12, 16)), 'fmt ');
      expect(ascii.decode(wav.sublist(36, 40)), 'data');
    });

    test('v3.2.2 once alarm auto-populates date and legacy once without date stops after dismiss', () async {
      final db = await AppDatabase.openInMemory(
        deviceId: 'alarm-dev',
        deviceName: 'Test Phone',
        platform: 'android',
      );
      addTearDown(db.close);
      final repo = AlarmRepository(db);

      final created = await repo.createAlarm(
        title: 'Sekali Jalan',
        timeHhmm: '07:15',
        repeatRule: AlarmRepeatRule.once,
      );
      expect(created.repeatConfig['date'], isA<String>());
      expect(
        RegExp(r'^\d{4}-\d{2}-\d{2}$').hasMatch(created.repeatConfig['date'] as String),
        isTrue,
      );

      final legacyDismissedOnce = AlarmModel(
        id: 'legacy-once-1',
        title: 'Legacy Once',
        timeHhmm: '06:00',
        repeatRule: AlarmRepeatRule.once,
        repeatConfig: const <String, dynamic>{},
        enabled: true,
        snoozeMin: 5,
        createdAt: '2026-04-01T00:00:00.000Z',
        updatedAt: '2026-04-02T00:00:00.000Z',
        lastDismissedAt: '2026-04-02T06:00:00.000Z',
        updatedByDevice: 'alarm-dev',
      );
      expect(
        AlarmScheduler.computeNextTrigger(
          legacyDismissedOnce,
          DateTime(2026, 4, 6, 8, 0),
        ),
        isNull,
      );
    });
  });
}
