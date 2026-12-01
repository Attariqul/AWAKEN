import 'package:uuid/uuid.dart';

import '../../core/database/app_database.dart';
import '../../core/utils/date_time_utils.dart';
import '../models/schedule_item_model.dart';

/// Input terstruktur untuk membuat atau mengimpor satu entri jadwal.
class ScheduleItemInput {
  final String title;
  final int dayOfWeek;
  final String startTime;
  final String endTime;
  final String category;
  final String location;
  final String note;
  final String source;
  final String? linkedAlarmId;

  const ScheduleItemInput({
    required this.title,
    required this.dayOfWeek,
    required this.startTime,
    this.endTime = '',
    this.category = 'Umum',
    this.location = '',
    this.note = '',
    this.source = 'manual',
    this.linkedAlarmId,
  });

  String get dedupeKey =>
      '${dayOfWeek}_${startTime.trim()}_${title.trim().toLowerCase()}';
}

/// Repositori manajemen jadwal mingguan berbasis SQLite.
class ScheduleRepository {
  final AppDatabase _database;
  final Uuid _uuid;

  ScheduleRepository(this._database, {Uuid? uuid})
      : _uuid = uuid ?? const Uuid();

  /// Mengambil seluruh item jadwal aktif yang diurutkan per hari dan jam mulai.
  Future<List<ScheduleItemModel>> getScheduleItems() async {
    final rows = await _database.db.query(
      'schedule_items',
      where: 'deleted_at IS NULL',
      orderBy: 'day_of_week ASC, start_time ASC, title ASC',
    );
    return rows.map(ScheduleItemModel.fromMap).toList();
  }

  /// Membuat satu entri jadwal baru dengan validasi hari & format `HH:MM`.
  Future<ScheduleItemModel> createScheduleItem(ScheduleItemInput input) async {
    _validateInput(input);
    final now = DateTimeUtils.nowUtcIso();
    final item = _buildModel(input, now);
    await _database.db.insert('schedule_items', item.toMap());
    return item;
  }

  /// Mengimpor batch jadwal dalam satu transaksi SQLite atomik.
  Future<({int inserted, int skippedDuplicates, List<ScheduleItemModel> items})>
      importScheduleBatch(
    List<ScheduleItemInput> inputs, {
    bool skipDuplicates = true,
  }) async {
    if (inputs.isEmpty) {
      return (
        inserted: 0,
        skippedDuplicates: 0,
        items: const <ScheduleItemModel>[],
      );
    }

    for (final input in inputs) {
      _validateInput(input);
    }

    final existing = await getScheduleItems();
    final existingKeys = existing
        .map(
          (e) =>
              '${e.dayOfWeek}_${e.startTime.trim()}_${e.title.trim().toLowerCase()}',
        )
        .toSet();

    final created = <ScheduleItemModel>[];
    var skipped = 0;
    final now = DateTimeUtils.nowUtcIso();

    await _database.db.transaction((txn) async {
      for (final input in inputs) {
        final key = input.dedupeKey;
        if (skipDuplicates && existingKeys.contains(key)) {
          skipped++;
          continue;
        }
        existingKeys.add(key);
        final item = _buildModel(input, now);
        await txn.insert('schedule_items', item.toMap());
        created.add(item);
      }
    });

    return (
      inserted: created.length,
      skippedDuplicates: skipped,
      items: created,
    );
  }

  /// Menautkan [alarmId] ke item jadwal tertentu.
  Future<void> linkAlarm(String scheduleId, String? alarmId) async {
    final now = DateTimeUtils.nowUtcIso();
    await _database.db.update(
      'schedule_items',
      <String, Object?>{
        'linked_alarm_id':
            (alarmId != null && alarmId.isNotEmpty) ? alarmId : null,
        'updated_at': now,
        'updated_by_device': _database.localDeviceId,
      },
      where: 'id = ? AND deleted_at IS NULL',
      whereArgs: <Object?>[scheduleId],
    );
  }

  /// Soft-delete item jadwal (tombstone untuk sinkronisasi LAN).
  Future<void> softDeleteScheduleItem(String id) async {
    final now = DateTimeUtils.nowUtcIso();
    await _database.db.update(
      'schedule_items',
      <String, Object?>{
        'deleted_at': now,
        'updated_at': now,
        'updated_by_device': _database.localDeviceId,
      },
      where: 'id = ? AND deleted_at IS NULL',
      whereArgs: <Object?>[id],
    );
  }

  ScheduleItemModel _buildModel(ScheduleItemInput input, String nowUtc) {
    return ScheduleItemModel(
      id: _uuid.v4(),
      title: input.title.trim(),
      dayOfWeek: input.dayOfWeek,
      startTime: input.startTime.trim(),
      endTime: input.endTime.trim(),
      category:
          input.category.trim().isEmpty ? 'Umum' : input.category.trim(),
      location: input.location.trim(),
      note: input.note.trim(),
      source: input.source.trim().isEmpty ? 'manual' : input.source.trim(),
      linkedAlarmId:
          (input.linkedAlarmId != null && input.linkedAlarmId!.isNotEmpty)
              ? input.linkedAlarmId
              : null,
      createdAt: nowUtc,
      updatedAt: nowUtc,
      updatedByDevice: _database.localDeviceId,
    );
  }

  void _validateInput(ScheduleItemInput input) {
    if (input.title.trim().isEmpty) {
      throw ArgumentError('Judul jadwal tidak boleh kosong.');
    }
    if (input.dayOfWeek < 1 || input.dayOfWeek > 7) {
      throw ArgumentError.value(
        input.dayOfWeek,
        'dayOfWeek',
        'Hari harus bernilai 1 (Senin) sampai 7 (Minggu).',
      );
    }
    if (!DateTimeUtils.isValidTimeHhmm(input.startTime.trim())) {
      throw ArgumentError.value(
        input.startTime,
        'startTime',
        'Format jam mulai harus HH:MM (contoh 07:30).',
      );
    }
    final end = input.endTime.trim();
    if (end.isNotEmpty && !DateTimeUtils.isValidTimeHhmm(end)) {
      throw ArgumentError.value(
        input.endTime,
        'endTime',
        'Format jam selesai harus HH:MM.',
      );
    }
  }
}
