import 'package:uuid/uuid.dart';

import '../../core/database/app_database.dart';
import '../../core/utils/date_time_utils.dart';
import '../models/habit_log_model.dart';
import '../models/habit_model.dart';

/// Repositori manajemen habit dan catatan harian (`habit_logs`).
class HabitRepository {
  final AppDatabase _database;
  final Uuid _uuid;

  HabitRepository(this._database, {Uuid? uuid}) : _uuid = uuid ?? const Uuid();

  /// Mengambil daftar habit aktif (tidak dihapus).
  Future<List<HabitModel>> getHabits({bool includeArchived = false}) async {
    final where = includeArchived
        ? 'deleted_at IS NULL'
        : 'deleted_at IS NULL AND is_archived = 0';
    final rows = await _database.db.query(
      'habits',
      where: where,
      orderBy: 'created_at ASC',
    );
    return rows.map(HabitModel.fromMap).toList();
  }

  /// Membuat habit baru.
  Future<HabitModel> createHabit({
    required String title,
    String category = 'general',
    required HabitScheduleType scheduleType,
    Map<String, dynamic> scheduleConfig = const <String, dynamic>{},
    String? startDate,
    int freezeQuota = 1,
  }) async {
    final trimmedTitle = title.trim();
    if (trimmedTitle.isEmpty) {
      throw ArgumentError('Judul habit tidak boleh kosong.');
    }
    if (freezeQuota < 0) {
      throw ArgumentError.value(
        freezeQuota,
        'freezeQuota',
        'Kuota Streak Freeze tidak boleh negatif.',
      );
    }

    final effectiveStart = startDate ?? DateTimeUtils.todayLocalYmd();
    if (!DateTimeUtils.isValidDateYmd(effectiveStart)) {
      throw ArgumentError.value(
        effectiveStart,
        'startDate',
        'Format tanggal mulai habit tidak valid (harus YYYY-MM-DD).',
      );
    }

    final normalizedConfig = Map<String, dynamic>.from(scheduleConfig);
    if (scheduleType == HabitScheduleType.alternateDay &&
        (normalizedConfig['anchor_date'] == null ||
            (normalizedConfig['anchor_date'] as String).isEmpty)) {
      normalizedConfig['anchor_date'] = effectiveStart;
    }

    final now = DateTimeUtils.nowUtcIso();
    final habit = HabitModel(
      id: _uuid.v4(),
      title: trimmedTitle,
      category: category.trim().isEmpty ? 'general' : category.trim(),
      scheduleType: scheduleType,
      scheduleConfig: normalizedConfig,
      startDate: effectiveStart,
      freezeQuota: freezeQuota,
      isArchived: false,
      createdAt: now,
      updatedAt: now,
      updatedByDevice: _database.localDeviceId,
    );

    await _database.db.insert('habits', habit.toMap());
    return habit;
  }

  /// Memperbarui habit yang sudah ada.
  Future<HabitModel> updateHabit(HabitModel habit) async {
    final trimmedTitle = habit.title.trim();
    if (trimmedTitle.isEmpty) {
      throw ArgumentError('Judul habit tidak boleh kosong.');
    }
    if (habit.freezeQuota < 0) {
      throw ArgumentError.value(
        habit.freezeQuota,
        'freezeQuota',
        'Kuota Streak Freeze tidak boleh negatif.',
      );
    }
    if (!DateTimeUtils.isValidDateYmd(habit.startDate)) {
      throw ArgumentError.value(
        habit.startDate,
        'startDate',
        'Format tanggal mulai habit tidak valid (harus YYYY-MM-DD).',
      );
    }

    final updated = habit.copyWith(
      title: trimmedTitle,
      updatedAt: DateTimeUtils.nowUtcIso(),
      updatedByDevice: _database.localDeviceId,
    );
    await _database.db.update(
      'habits',
      updated.toMap(),
      where: 'id = ?',
      whereArgs: <Object?>[updated.id],
    );
    return updated;
  }

  /// Soft-delete habit beserta log-nya (tombstone untuk sinkronisasi LAN).
  Future<void> softDeleteHabit(String id) async {
    final now = DateTimeUtils.nowUtcIso();
    await _database.db.transaction((txn) async {
      await txn.update(
        'habits',
        <String, Object?>{
          'deleted_at': now,
          'updated_at': now,
          'updated_by_device': _database.localDeviceId,
        },
        where: 'id = ? AND deleted_at IS NULL',
        whereArgs: <Object?>[id],
      );
      await txn.update(
        'habit_logs',
        <String, Object?>{
          'deleted_at': now,
          'updated_at': now,
          'updated_by_device': _database.localDeviceId,
        },
        where: 'habit_id = ? AND deleted_at IS NULL',
        whereArgs: <Object?>[id],
      );
    });
  }

  /// Mengambil catatan harian habit aktif (tidak dihapus).
  Future<List<HabitLogModel>> getHabitLogs({String? habitId}) async {
    final String where;
    final List<Object?> whereArgs;
    if (habitId != null && habitId.isNotEmpty) {
      where = 'deleted_at IS NULL AND habit_id = ?';
      whereArgs = <Object?>[habitId];
    } else {
      where = 'deleted_at IS NULL';
      whereArgs = const <Object?>[];
    }

    final rows = await _database.db.query(
      'habit_logs',
      where: where,
      whereArgs: whereArgs,
      orderBy: 'log_date DESC, updated_at DESC',
    );
    return rows.map(HabitLogModel.fromMap).toList();
  }

  /// Menambah atau memperbarui log habit pada tanggal tertentu dengan menjaga
  /// keunikan parsial `uq_habit_log_active (habit_id, log_date) WHERE deleted_at IS NULL`.
  Future<HabitLogModel> upsertHabitLog({
    required String habitId,
    required String logDate,
    required HabitLogStatus status,
    String note = '',
    String? todayYmd,
  }) async {
    if (!DateTimeUtils.isValidDateYmd(logDate)) {
      throw ArgumentError.value(
        logDate,
        'logDate',
        'Format tanggal log tidak valid (harus YYYY-MM-DD).',
      );
    }

    final effectiveToday = todayYmd ?? DateTimeUtils.todayLocalYmd();
    if (!DateTimeUtils.isValidDateYmd(effectiveToday)) {
      throw ArgumentError.value(
        effectiveToday,
        'todayYmd',
        'Format tanggal referensi hari ini tidak valid.',
      );
    }

    if (status == HabitLogStatus.done &&
        DateTimeUtils.daysBetweenYmd(effectiveToday, logDate) > 0) {
      throw ArgumentError(
        'Tidak dapat menandai habit selesai untuk tanggal di masa depan ($logDate).',
      );
    }

    final now = DateTimeUtils.nowUtcIso();
    final existing = await _database.db.query(
      'habit_logs',
      where: 'habit_id = ? AND log_date = ? AND deleted_at IS NULL',
      whereArgs: <Object?>[habitId, logDate],
      limit: 1,
    );

    if (existing.isNotEmpty) {
      final current = HabitLogModel.fromMap(existing.first);
      final updated = current.copyWith(
        status: status,
        note: note.trim(),
        updatedAt: now,
        updatedByDevice: _database.localDeviceId,
      );
      await _database.db.update(
        'habit_logs',
        updated.toMap(),
        where: 'id = ?',
        whereArgs: <Object?>[updated.id],
      );
      return updated;
    }

    final created = HabitLogModel(
      id: _uuid.v4(),
      habitId: habitId,
      logDate: logDate,
      status: status,
      note: note.trim(),
      createdAt: now,
      updatedAt: now,
      updatedByDevice: _database.localDeviceId,
    );
    await _database.db.insert('habit_logs', created.toMap());
    return created;
  }

  /// Menerapkan Streak Freeze pada tanggal tertentu dengan penegakan kuota 7 hari bergulir.
  Future<HabitLogModel> applyStreakFreeze({
    required HabitModel habit,
    required String logDate,
    String note = 'Streak Freeze',
  }) async {
    if (!DateTimeUtils.isValidDateYmd(logDate)) {
      throw ArgumentError.value(
        logDate,
        'logDate',
        'Format tanggal Streak Freeze tidak valid (harus YYYY-MM-DD).',
      );
    }
    final todayYmd = DateTimeUtils.todayLocalYmd();
    if (logDate.compareTo(todayYmd) > 0) {
      throw ArgumentError.value(
        logDate,
        'logDate',
        'Streak Freeze tidak dapat diterapkan pada tanggal masa depan.',
      );
    }
    if (habit.freezeQuota <= 0) {
      throw StateError('Habit "${habit.title}" tidak memiliki kuota Streak Freeze.');
    }

    final windowStart = DateTimeUtils.addDaysYmd(logDate, -6);
    final windowEnd = DateTimeUtils.addDaysYmd(logDate, 6);
    final rows = await _database.db.query(
      'habit_logs',
      where:
          'habit_id = ? AND deleted_at IS NULL AND status = ? AND log_date >= ? AND log_date <= ?',
      whereArgs: <Object?>[
        habit.id,
        HabitLogStatus.frozen.dbValue,
        windowStart,
        windowEnd,
      ],
    );

    final alreadyFrozenSameDay = rows.any((r) => r['log_date'] == logDate);
    if (!alreadyFrozenSameDay) {
      // Pastikan tidak ada jendela 7 hari berurutan yang melampaui kuota.
      final existingDates = rows.map((r) => r['log_date'] as String).toList();
      for (var off = -6; off <= 0; off++) {
        final wStart = DateTimeUtils.addDaysYmd(logDate, off);
        final wEnd = DateTimeUtils.addDaysYmd(wStart, 6);
        final count = existingDates
            .where((d) => d.compareTo(wStart) >= 0 && d.compareTo(wEnd) <= 0)
            .length;
        if (count >= habit.freezeQuota) {
          throw StateError(
            'Kuota Streak Freeze 7 hari (${habit.freezeQuota}x) telah habis digunakan.',
          );
        }
      }
    }

    return upsertHabitLog(
      habitId: habit.id,
      logDate: logDate,
      status: HabitLogStatus.frozen,
      note: note,
    );
  }
}
