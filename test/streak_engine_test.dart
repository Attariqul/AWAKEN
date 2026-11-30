import 'package:awaken/core/database/app_database.dart';
import 'package:awaken/data/models/habit_log_model.dart';
import 'package:awaken/data/models/habit_model.dart';
import 'package:awaken/data/repositories/habit_repository.dart';
import 'package:awaken/domain/services/streak_engine.dart';
import 'package:flutter_test/flutter_test.dart';

HabitModel _makeHabit({
  String id = 'h1',
  String title = 'Workout',
  HabitScheduleType scheduleType = HabitScheduleType.daily,
  Map<String, dynamic> scheduleConfig = const <String, dynamic>{},
  String startDate = '2026-04-01',
  int freezeQuota = 1,
}) {
  return HabitModel(
    id: id,
    title: title,
    scheduleType: scheduleType,
    scheduleConfig: scheduleConfig,
    startDate: startDate,
    freezeQuota: freezeQuota,
    createdAt: '2026-04-01T00:00:00.000Z',
    updatedAt: '2026-04-01T00:00:00.000Z',
    updatedByDevice: 'dev-a',
  );
}

HabitLogModel _makeLog(
  String habitId,
  String date,
  HabitLogStatus status, {
  String? id,
}) {
  return HabitLogModel(
    id: id ?? 'log-$date',
    habitId: habitId,
    logDate: date,
    status: status,
    createdAt: '${date}T08:00:00.000Z',
    updatedAt: '${date}T08:00:00.000Z',
    updatedByDevice: 'dev-a',
  );
}

void main() {
  const engine = StreakEngine();

  group('StreakEngine - daily schedule', () {
    test('counts streak, preserves pending today, awards badges & builds heatmaps', () {
      final habit = _makeHabit(
        scheduleType: HabitScheduleType.daily,
        startDate: '2026-04-01',
      );
      final logs = <HabitLogModel>[
        _makeLog('h1', '2026-04-01', HabitLogStatus.done),
        _makeLog('h1', '2026-04-02', HabitLogStatus.done),
        _makeLog('h1', '2026-04-03', HabitLogStatus.done),
        _makeLog('h1', '2026-04-04', HabitLogStatus.done),
        _makeLog('h1', '2026-04-05', HabitLogStatus.done),
        _makeLog('h1', '2026-04-06', HabitLogStatus.done),
        _makeLog('h1', '2026-04-07', HabitLogStatus.done),
      ];

      // Evaluate on 2026-04-08 (today not checked in yet -> pending)
      final report = engine.evaluate(habit, logs, todayYmd: '2026-04-08');
      expect(report.currentStreak, 7);
      expect(report.bestStreak, 7);
      expect(report.totalDone, 7);
      expect(report.earnedBadges, <int>[3, 7]);
      expect(report.todayEffectiveStatus, HeatmapCellStatus.pending);
      expect(report.heatmap28.length, 28);
      expect(report.heatmap90.length, 90);
      expect(report.heatmap28.last.dateYmd, '2026-04-08');
      expect(report.heatmap28.last.status, HeatmapCellStatus.pending);
    });

    test('resets currentStreak on missed day while keeping bestStreak', () {
      final habit = _makeHabit(
        scheduleType: HabitScheduleType.daily,
        startDate: '2026-04-01',
      );
      final logs = <HabitLogModel>[
        _makeLog('h1', '2026-04-01', HabitLogStatus.done),
        _makeLog('h1', '2026-04-02', HabitLogStatus.done),
        _makeLog('h1', '2026-04-03', HabitLogStatus.done),
        // 2026-04-04 missed
        _makeLog('h1', '2026-04-05', HabitLogStatus.done),
      ];

      final report = engine.evaluate(habit, logs, todayYmd: '2026-04-05');
      expect(report.currentStreak, 1);
      expect(report.bestStreak, 3);
      expect(report.totalDone, 4);
      expect(report.earnedBadges, <int>[3]);
    });
  });

  group('StreakEngine - alternate_day schedule', () {
    test('odd days act as automatic rest and bridge streak without breaking', () {
      final habit = _makeHabit(
        scheduleType: HabitScheduleType.alternateDay,
        scheduleConfig: const <String, dynamic>{'anchor_date': '2026-04-01'},
        startDate: '2026-04-01',
      );

      expect(engine.isScheduledActiveDay(habit, '2026-04-01'), isTrue);
      expect(engine.isScheduledActiveDay(habit, '2026-04-02'), isFalse);
      expect(engine.isScheduledActiveDay(habit, '2026-04-03'), isTrue);
      expect(engine.isScheduledActiveDay(habit, '2026-04-04'), isFalse);
      expect(engine.isScheduledActiveDay(habit, '2026-04-05'), isTrue);

      final logs = <HabitLogModel>[
        _makeLog('h1', '2026-04-01', HabitLogStatus.done),
        // 2026-04-02 automatic rest
        _makeLog('h1', '2026-04-03', HabitLogStatus.done),
        // 2026-04-04 automatic rest
        _makeLog('h1', '2026-04-05', HabitLogStatus.done),
      ];

      // Evaluate on 2026-04-06 (automatic rest day)
      final report = engine.evaluate(habit, logs, todayYmd: '2026-04-06');
      expect(report.currentStreak, 3);
      expect(report.bestStreak, 3);
      expect(report.todayEffectiveStatus, HeatmapCellStatus.rest);
      expect(report.earnedBadges, <int>[3]);
    });

    test('missing an active even day breaks alternate_day streak', () {
      final habit = _makeHabit(
        scheduleType: HabitScheduleType.alternateDay,
        scheduleConfig: const <String, dynamic>{'anchor_date': '2026-04-01'},
        startDate: '2026-04-01',
      );
      final logs = <HabitLogModel>[
        _makeLog('h1', '2026-04-01', HabitLogStatus.done),
        // 2026-04-03 missed!
        _makeLog('h1', '2026-04-05', HabitLogStatus.done),
      ];

      final report = engine.evaluate(habit, logs, todayYmd: '2026-04-05');
      expect(report.currentStreak, 1);
      expect(report.bestStreak, 1);
    });
  });

  group('StreakEngine - specific_days & Streak Freeze', () {
    test('specific_days bridges non-scheduled days cleanly', () {
      // 2026-04-06 is Monday (1), 2026-04-08 is Wednesday (3), 2026-04-10 is Friday (5)
      final habit = _makeHabit(
        scheduleType: HabitScheduleType.specificDays,
        scheduleConfig: const <String, dynamic>{
          'weekdays': <int>[1, 3, 5],
        },
        startDate: '2026-04-06',
      );
      final logs = <HabitLogModel>[
        _makeLog('h1', '2026-04-06', HabitLogStatus.done),
        _makeLog('h1', '2026-04-08', HabitLogStatus.done),
        _makeLog('h1', '2026-04-10', HabitLogStatus.done),
      ];

      final report = engine.evaluate(habit, logs, todayYmd: '2026-04-12');
      expect(report.currentStreak, 3);
      expect(report.bestStreak, 3);
      expect(report.todayEffectiveStatus, HeatmapCellStatus.rest);
    });

    test('frozen log bridges streak and tracks rolling 7-day freeze quota', () {
      final habit = _makeHabit(
        scheduleType: HabitScheduleType.daily,
        startDate: '2026-04-01',
        freezeQuota: 2,
      );
      final logs = <HabitLogModel>[
        _makeLog('h1', '2026-04-01', HabitLogStatus.done),
        _makeLog('h1', '2026-04-02', HabitLogStatus.done),
        _makeLog('h1', '2026-04-03', HabitLogStatus.frozen),
        _makeLog('h1', '2026-04-04', HabitLogStatus.done),
      ];

      final report = engine.evaluate(habit, logs, todayYmd: '2026-04-04');
      expect(report.currentStreak, 3);
      expect(report.bestStreak, 3);
      expect(report.freezeUsedLast7Days, 1);
      expect(report.remainingFreezeQuota, 1);
    });

    test('HabitRepository enforces rolling 7-day freeze quota & rejects future done', () async {
      final db = await AppDatabase.openInMemory(
        deviceId: 'dev-habit',
        deviceName: 'Test Habit',
        platform: 'windows',
      );
      addTearDown(db.close);

      final repo = HabitRepository(db);
      final habit = await repo.createHabit(
        title: 'Baca Buku',
        scheduleType: HabitScheduleType.daily,
        startDate: '2026-04-01',
        freezeQuota: 1,
      );

      // Future done rejected
      expect(
        () => repo.upsertHabitLog(
          habitId: habit.id,
          logDate: '2026-04-10',
          status: HabitLogStatus.done,
          todayYmd: '2026-04-05',
        ),
        throwsArgumentError,
      );

      // 1st freeze succeeds
      await repo.applyStreakFreeze(habit: habit, logDate: '2026-04-03');
      // 2nd freeze within 7 days rejected
      expect(
        () => repo.applyStreakFreeze(habit: habit, logDate: '2026-04-05'),
        throwsStateError,
      );
      // Freeze after 7-day rolling window succeeds
      final nextFreeze =
          await repo.applyStreakFreeze(habit: habit, logDate: '2026-04-10');
      expect(nextFreeze.status, HabitLogStatus.frozen);
    });
  });
}
