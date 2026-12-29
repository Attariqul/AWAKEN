import 'package:uuid/uuid.dart';

import '../../core/constants/app_constants.dart';
import '../../core/database/app_database.dart';
import '../../core/utils/date_time_utils.dart';
import '../models/alarm_model.dart';

/// Repositori manajemen alarm pintar berbasis SQLite.
class AlarmRepository {
  final AppDatabase _database;
  final Uuid _uuid;

  AlarmRepository(this._database, {Uuid? uuid}) : _uuid = uuid ?? const Uuid();

  /// Mengambil seluruh alarm aktif (tidak dihapus).
  Future<List<AlarmModel>> getAlarms() async {
    final rows = await _database.db.query(
      'alarms',
      where: 'deleted_at IS NULL',
      orderBy: 'time_hhmm ASC, created_at ASC',
    );
    return rows.map(AlarmModel.fromMap).toList();
  }

  /// Membuat alarm baru dengan validasi format `HH:MM` dan durasi snooze `1..60` menit.
  Future<AlarmModel> createAlarm({
    required String title,
    required String timeHhmm,
    required AlarmRepeatRule repeatRule,
    Map<String, dynamic> repeatConfig = const <String, dynamic>{},
    bool enabled = true,
    int snoozeMin = 5,
    bool syncDismiss = true,
    String? linkedHabitId,
  }) async {
    final trimmedTitle = title.trim();
    if (trimmedTitle.isEmpty) {
      throw ArgumentError('Judul alarm tidak boleh kosong.');
    }
    _validateTimeAndSnooze(timeHhmm, snoozeMin);

    final normalizedConfig = Map<String, dynamic>.from(repeatConfig);
    if (repeatRule == AlarmRepeatRule.alternateDay &&
        (normalizedConfig['anchor_date'] == null ||
            (normalizedConfig['anchor_date'] as String).isEmpty)) {
      normalizedConfig['anchor_date'] = DateTimeUtils.todayLocalYmd();
    } else if (repeatRule == AlarmRepeatRule.once) {
      final rawDate = normalizedConfig['date'];
      if (rawDate is! String || !DateTimeUtils.isValidDateYmd(rawDate)) {
        final now = DateTime.now();
        final parts = timeHhmm.split(':');
        final candidateToday = DateTime(
          now.year,
          now.month,
          now.day,
          int.parse(parts[0]),
          int.parse(parts[1]),
        );
        final target = candidateToday.isAfter(now)
            ? candidateToday
            : DateTime(now.year, now.month, now.day + 1);
        normalizedConfig['date'] = DateTimeUtils.toLocalDateString(target);
      }
    }

    final now = DateTimeUtils.nowUtcIso();
    final alarm = AlarmModel(
      id: _uuid.v4(),
      title: trimmedTitle,
      timeHhmm: timeHhmm,
      repeatRule: repeatRule,
      repeatConfig: normalizedConfig,
      enabled: enabled,
      snoozeMin: snoozeMin,
      syncDismiss: syncDismiss,
      linkedHabitId: (linkedHabitId != null && linkedHabitId.isNotEmpty)
          ? linkedHabitId
          : null,
      createdAt: now,
      updatedAt: now,
      updatedByDevice: _database.localDeviceId,
    );

    await _database.db.insert('alarms', alarm.toMap());
    return alarm;
  }

  /// Memperbarui konfigurasi alarm yang sudah ada.
  Future<AlarmModel> updateAlarm(AlarmModel alarm) async {
    final trimmedTitle = alarm.title.trim();
    if (trimmedTitle.isEmpty) {
      throw ArgumentError('Judul alarm tidak boleh kosong.');
    }
    _validateTimeAndSnooze(alarm.timeHhmm, alarm.snoozeMin);

    final updated = alarm.copyWith(
      title: trimmedTitle,
      updatedAt: DateTimeUtils.nowUtcIso(),
      updatedByDevice: _database.localDeviceId,
    );
    await _database.db.update(
      'alarms',
      updated.toMap(),
      where: 'id = ?',
      whereArgs: <Object?>[updated.id],
    );
    return updated;
  }

  /// Mengaktifkan atau menonaktifkan alarm.
  Future<void> toggleAlarm(String id, bool enabled) async {
    final now = DateTimeUtils.nowUtcIso();
    await _database.db.update(
      'alarms',
      <String, Object?>{
        'enabled': enabled ? 1 : 0,
        'updated_at': now,
        'updated_by_device': _database.localDeviceId,
      },
      where: 'id = ? AND deleted_at IS NULL',
      whereArgs: <Object?>[id],
    );
  }

  /// Mencatat waktu alarm dimatikan (`last_dismissed_at` UTC ISO) untuk sinkronisasi LAN.
  Future<void> markDismissed(String id, String dismissedAtUtc) async {
    final now = DateTimeUtils.nowUtcIso();
    await _database.db.update(
      'alarms',
      <String, Object?>{
        'last_dismissed_at': dismissedAtUtc,
        'updated_at': now,
        'updated_by_device': _database.localDeviceId,
      },
      where: 'id = ? AND deleted_at IS NULL',
      whereArgs: <Object?>[id],
    );
  }

  /// Soft-delete alarm (tombstone untuk sinkronisasi LAN).
  Future<void> softDeleteAlarm(String id) async {
    final now = DateTimeUtils.nowUtcIso();
    await _database.db.update(
      'alarms',
      <String, Object?>{
        'deleted_at': now,
        'updated_at': now,
        'updated_by_device': _database.localDeviceId,
      },
      where: 'id = ? AND deleted_at IS NULL',
      whereArgs: <Object?>[id],
    );
  }

  void _validateTimeAndSnooze(String timeHhmm, int snoozeMin) {
    if (!DateTimeUtils.isValidTimeHhmm(timeHhmm)) {
      throw ArgumentError.value(
        timeHhmm,
        'timeHhmm',
        'Format jam alarm tidak valid (harus HH:MM, contoh 05:30).',
      );
    }
    if (snoozeMin < AppConstants.minSnoozeMinutes ||
        snoozeMin > AppConstants.maxSnoozeMinutes) {
      throw ArgumentError.value(
        snoozeMin,
        'snoozeMin',
        'Durasi snooze harus antara ${AppConstants.minSnoozeMinutes} sampai ${AppConstants.maxSnoozeMinutes} menit.',
      );
    }
  }
}
