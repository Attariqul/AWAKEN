import 'dart:math';

import '../../core/constants/app_constants.dart';
import '../../core/utils/date_time_utils.dart';
import '../../data/models/habit_log_model.dart';
import '../../data/models/habit_model.dart';

/// Status sel kalender pada heatmap konsistensi habit.
enum HeatmapCellStatus {
  done('Selesai'),
  rest('Istirahat'),
  frozen('Beku'),
  missed('Terlewat'),
  pending('Belum');

  final String label;

  const HeatmapCellStatus(this.label);
}

/// Satu titik hari pada heatmap konsistensi 28/90 hari.
class HeatmapCell {
  final String dateYmd;
  final HeatmapCellStatus status;

  const HeatmapCell({
    required this.dateYmd,
    required this.status,
  });
}

/// Laporan lengkap streak, kuota freeze, lencana capaian, dan heatmap habit.
class HabitStreakReport {
  final int currentStreak;
  final int bestStreak;
  final int totalDone;
  final List<int> earnedBadges;
  final int freezeUsedLast7Days;
  final int remainingFreezeQuota;
  final HeatmapCellStatus todayEffectiveStatus;
  final List<HeatmapCell> heatmap28;
  final List<HeatmapCell> heatmap90;

  const HabitStreakReport({
    required this.currentStreak,
    required this.bestStreak,
    required this.totalDone,
    required this.earnedBadges,
    required this.freezeUsedLast7Days,
    required this.remainingFreezeQuota,
    required this.todayEffectiveStatus,
    required this.heatmap28,
    required this.heatmap90,
  });
}

/// Mesin penghitung streak deterministik untuk jadwal `daily`, `alternate_day`,
/// dan `specific_days` dengan dukungan auto-rest dan Streak Freeze.
class StreakEngine {
  const StreakEngine();

  /// Menentukan apakah [dateYmd] merupakan hari wajib aktif untuk [habit].
  bool isScheduledActiveDay(HabitModel habit, String dateYmd) {
    if (!DateTimeUtils.isValidDateYmd(dateYmd)) return false;
    if (DateTimeUtils.daysBetweenYmd(habit.startDate, dateYmd) < 0) {
      return false;
    }

    switch (habit.scheduleType) {
      case HabitScheduleType.daily:
        return true;

      case HabitScheduleType.alternateDay:
        final rawAnchor = habit.scheduleConfig['anchor_date'];
        final anchor = (rawAnchor is String &&
                DateTimeUtils.isValidDateYmd(rawAnchor))
            ? rawAnchor
            : habit.startDate;
        final diff = DateTimeUtils.daysBetweenYmd(anchor, dateYmd);
        // Hari genap (0, 2, 4, ...) aktif; hari ganjil (1, 3, 5, ...) otomatis rest.
        return diff % 2 == 0;

      case HabitScheduleType.specificDays:
        final rawWeekdays = habit.scheduleConfig['weekdays'];
        if (rawWeekdays is! List || rawWeekdays.isEmpty) {
          return false;
        }
        final allowed = rawWeekdays
            .whereType<num>()
            .map((n) => n.toInt())
            .toSet();
        final weekday = DateTimeUtils.parseLocalDate(dateYmd).weekday;
        return allowed.contains(weekday);
    }
  }

  /// Mengevaluasi streak, lencana, kuota freeze 7 hari, dan heatmap 28/90 hari.
  HabitStreakReport evaluate(
    HabitModel habit,
    List<HabitLogModel> logs, {
    String? todayYmd,
  }) {
    final today = (todayYmd != null && DateTimeUtils.isValidDateYmd(todayYmd))
        ? todayYmd
        : DateTimeUtils.todayLocalYmd();
    final logByDate = <String, HabitLogModel>{};

    for (final log in logs) {
      if (log.isDeleted) continue;
      if (log.habitId != habit.id) continue;
      if (!DateTimeUtils.isValidDateYmd(log.logDate)) continue;
      final existing = logByDate[log.logDate];
      if (existing == null) {
        logByDate[log.logDate] = log;
      } else {
        final tsCmp = log.updatedAt.compareTo(existing.updatedAt);
        final devCmp = log.updatedByDevice.compareTo(existing.updatedByDevice);
        if (tsCmp > 0 || (tsCmp == 0 && devCmp >= 0)) {
          logByDate[log.logDate] = log;
        }
      }
    }

    // Tentukan tanggal awal iterasi evaluasi streak (minimum startDate dan log paling awal, maks 3650 hari).
    var evalStart = DateTimeUtils.isValidDateYmd(habit.startDate)
        ? habit.startDate
        : today;
    for (final date in logByDate.keys) {
      if (date.compareTo(evalStart) < 0) {
        evalStart = date;
      }
    }
    final minAllowedStart = DateTimeUtils.addDaysYmd(today, -3650);
    if (evalStart.compareTo(minAllowedStart) < 0) {
      evalStart = minAllowedStart;
    }

    var runningStreak = 0;
    var bestStreak = 0;

    if (evalStart.compareTo(today) <= 0) {
      final totalSpan = DateTimeUtils.daysBetweenYmd(evalStart, today);
      for (var i = 0; i <= totalSpan; i++) {
        final d = DateTimeUtils.addDaysYmd(evalStart, i);
        final status = _effectiveStatusForDate(habit, logByDate, d, today);
        switch (status) {
          case HeatmapCellStatus.done:
            runningStreak += 1;
            if (runningStreak > bestStreak) {
              bestStreak = runningStreak;
            }
          case HeatmapCellStatus.rest:
          case HeatmapCellStatus.frozen:
          case HeatmapCellStatus.pending:
            // Hari istirahat otomatis, freeze, atau hari ini yang belum selesai
            // menjembatani streak tanpa mereset.
            break;
          case HeatmapCellStatus.missed:
            runningStreak = 0;
        }
      }
    }

    var totalDone = 0;
    var freezeUsedLast7Days = 0;
    final freezeWindowStart = DateTimeUtils.addDaysYmd(today, -6);

    for (final entry in logByDate.entries) {
      final date = entry.key;
      final log = entry.value;
      if (date.compareTo(today) > 0) continue;

      if (log.status == HabitLogStatus.done) {
        totalDone += 1;
      } else if (log.status == HabitLogStatus.frozen &&
          date.compareTo(freezeWindowStart) >= 0 &&
          date.compareTo(today) <= 0) {
        freezeUsedLast7Days += 1;
      }
    }

    final remainingFreeze = max(0, habit.freezeQuota - freezeUsedLast7Days);
    final earnedBadges = AppConstants.streakMilestones
        .where((milestone) => bestStreak >= milestone)
        .toList(growable: false);

    final todayStatus = _effectiveStatusForDate(habit, logByDate, today, today);
    final heatmap90 = _buildHeatmap(habit, logByDate, today, 90);
    final heatmap28 = heatmap90.sublist(heatmap90.length - 28);

    return HabitStreakReport(
      currentStreak: runningStreak,
      bestStreak: bestStreak,
      totalDone: totalDone,
      earnedBadges: earnedBadges,
      freezeUsedLast7Days: freezeUsedLast7Days,
      remainingFreezeQuota: remainingFreeze,
      todayEffectiveStatus: todayStatus,
      heatmap28: heatmap28,
      heatmap90: heatmap90,
    );
  }

  List<HeatmapCell> _buildHeatmap(
    HabitModel habit,
    Map<String, HabitLogModel> logByDate,
    String todayYmd,
    int days,
  ) {
    final cells = <HeatmapCell>[];
    final start = DateTimeUtils.addDaysYmd(todayYmd, -(days - 1));
    for (var i = 0; i < days; i++) {
      final d = DateTimeUtils.addDaysYmd(start, i);
      cells.add(
        HeatmapCell(
          dateYmd: d,
          status: _effectiveStatusForDate(habit, logByDate, d, todayYmd),
        ),
      );
    }
    return cells;
  }

  HeatmapCellStatus _effectiveStatusForDate(
    HabitModel habit,
    Map<String, HabitLogModel> logByDate,
    String dateYmd,
    String todayYmd,
  ) {
    final log = logByDate[dateYmd];
    if (log != null) {
      switch (log.status) {
        case HabitLogStatus.done:
          return HeatmapCellStatus.done;
        case HabitLogStatus.rest:
          return HeatmapCellStatus.rest;
        case HabitLogStatus.frozen:
          return HeatmapCellStatus.frozen;
        case HabitLogStatus.missed:
          return HeatmapCellStatus.missed;
      }
    }

    if (DateTimeUtils.daysBetweenYmd(habit.startDate, dateYmd) < 0) {
      return HeatmapCellStatus.rest;
    }

    final isActive = isScheduledActiveDay(habit, dateYmd);
    if (!isActive) {
      return HeatmapCellStatus.rest;
    }

    if (dateYmd == todayYmd) {
      return HeatmapCellStatus.pending;
    }

    if (dateYmd.compareTo(todayYmd) > 0) {
      return HeatmapCellStatus.pending;
    }

    return HeatmapCellStatus.missed;
  }
}
