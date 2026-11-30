import '../../core/database/sync_record_mixin.dart';

/// Status catatan harian sebuah habit.
enum HabitLogStatus {
  done('done', 'Selesai'),
  rest('rest', 'Istirahat'),
  missed('missed', 'Terlewat'),
  frozen('frozen', 'Beku');

  final String dbValue;
  final String label;

  const HabitLogStatus(this.dbValue, this.label);

  static HabitLogStatus fromDb(String value) {
    for (final item in HabitLogStatus.values) {
      if (item.dbValue == value) return item;
    }
    throw ArgumentError.value(value, 'status', 'Status log habit tidak dikenal');
  }
}

/// Model catatan harian habit (`habit_logs`).
class HabitLogModel with SyncRecordMixin {
  @override
  final String id;
  final String habitId;
  final String logDate;
  final HabitLogStatus status;
  final String note;
  @override
  final String createdAt;
  @override
  final String updatedAt;
  @override
  final String? deletedAt;
  @override
  final String updatedByDevice;

  const HabitLogModel({
    required this.id,
    required this.habitId,
    required this.logDate,
    required this.status,
    this.note = '',
    required this.createdAt,
    required this.updatedAt,
    this.deletedAt,
    required this.updatedByDevice,
  });

  Map<String, Object?> toMap() => <String, Object?>{
        'id': id,
        'habit_id': habitId,
        'log_date': logDate,
        'status': status.dbValue,
        'note': note,
        'created_at': createdAt,
        'updated_at': updatedAt,
        'deleted_at': deletedAt,
        'updated_by_device': updatedByDevice,
      };

  factory HabitLogModel.fromMap(Map<String, Object?> map) {
    return HabitLogModel(
      id: map['id'] as String,
      habitId: map['habit_id'] as String,
      logDate: map['log_date'] as String,
      status: HabitLogStatus.fromDb(map['status'] as String),
      note: (map['note'] as String?) ?? '',
      createdAt: map['created_at'] as String,
      updatedAt: map['updated_at'] as String,
      deletedAt: map['deleted_at'] as String?,
      updatedByDevice: map['updated_by_device'] as String,
    );
  }

  HabitLogModel copyWith({
    String? id,
    String? habitId,
    String? logDate,
    HabitLogStatus? status,
    String? note,
    String? createdAt,
    String? updatedAt,
    String? deletedAt,
    bool clearDeletedAt = false,
    String? updatedByDevice,
  }) {
    return HabitLogModel(
      id: id ?? this.id,
      habitId: habitId ?? this.habitId,
      logDate: logDate ?? this.logDate,
      status: status ?? this.status,
      note: note ?? this.note,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
      deletedAt: clearDeletedAt ? null : (deletedAt ?? this.deletedAt),
      updatedByDevice: updatedByDevice ?? this.updatedByDevice,
    );
  }
}
