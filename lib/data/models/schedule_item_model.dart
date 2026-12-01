import '../../core/database/sync_record_mixin.dart';

/// Model item jadwal mingguan yang dapat diimpor dari Excel/CSV dan disinkronkan via LAN.
class ScheduleItemModel with SyncRecordMixin {
  @override
  final String id;
  final String title;
  final int dayOfWeek; // 1 = Senin .. 7 = Minggu
  final String startTime; // HH:MM
  final String endTime; // HH:MM atau ''
  final String category;
  final String location;
  final String note;
  final String source; // 'manual' | 'excel'
  final String? linkedAlarmId;
  @override
  final String createdAt;
  @override
  final String updatedAt;
  @override
  final String? deletedAt;
  @override
  final String updatedByDevice;

  const ScheduleItemModel({
    required this.id,
    required this.title,
    required this.dayOfWeek,
    required this.startTime,
    this.endTime = '',
    this.category = 'Umum',
    this.location = '',
    this.note = '',
    this.source = 'manual',
    this.linkedAlarmId,
    required this.createdAt,
    required this.updatedAt,
    this.deletedAt,
    required this.updatedByDevice,
  });

  static String dayLabelFor(int dayOfWeek) {
    switch (dayOfWeek) {
      case 1:
        return 'Senin';
      case 2:
        return 'Selasa';
      case 3:
        return 'Rabu';
      case 4:
        return 'Kamis';
      case 5:
        return 'Jumat';
      case 6:
        return 'Sabtu';
      case 7:
        return 'Minggu';
      default:
        return 'Hari $dayOfWeek';
    }
  }

  static String dayShortLabelFor(int dayOfWeek) {
    switch (dayOfWeek) {
      case 1:
        return 'Sen';
      case 2:
        return 'Sel';
      case 3:
        return 'Rab';
      case 4:
        return 'Kam';
      case 5:
        return 'Jum';
      case 6:
        return 'Sab';
      case 7:
        return 'Min';
      default:
        return '$dayOfWeek';
    }
  }

  String get dayLabel => dayLabelFor(dayOfWeek);
  String get dayShortLabel => dayShortLabelFor(dayOfWeek);

  String get timeRangeLabel =>
      endTime.isNotEmpty ? '$startTime – $endTime' : startTime;

  Map<String, Object?> toMap() => <String, Object?>{
        'id': id,
        'title': title,
        'day_of_week': dayOfWeek,
        'start_time': startTime,
        'end_time': endTime,
        'category': category,
        'location': location,
        'note': note,
        'source': source,
        'linked_alarm_id': linkedAlarmId,
        'created_at': createdAt,
        'updated_at': updatedAt,
        'deleted_at': deletedAt,
        'updated_by_device': updatedByDevice,
      };

  factory ScheduleItemModel.fromMap(Map<String, Object?> map) {
    return ScheduleItemModel(
      id: map['id'] as String,
      title: map['title'] as String,
      dayOfWeek: (map['day_of_week'] as num).toInt(),
      startTime: map['start_time'] as String,
      endTime: (map['end_time'] as String?) ?? '',
      category: (map['category'] as String?) ?? 'Umum',
      location: (map['location'] as String?) ?? '',
      note: (map['note'] as String?) ?? '',
      source: (map['source'] as String?) ?? 'manual',
      linkedAlarmId: map['linked_alarm_id'] as String?,
      createdAt: map['created_at'] as String,
      updatedAt: map['updated_at'] as String,
      deletedAt: map['deleted_at'] as String?,
      updatedByDevice: map['updated_by_device'] as String,
    );
  }

  ScheduleItemModel copyWith({
    String? id,
    String? title,
    int? dayOfWeek,
    String? startTime,
    String? endTime,
    String? category,
    String? location,
    String? note,
    String? source,
    String? linkedAlarmId,
    bool clearLinkedAlarmId = false,
    String? createdAt,
    String? updatedAt,
    String? deletedAt,
    bool clearDeletedAt = false,
    String? updatedByDevice,
  }) {
    return ScheduleItemModel(
      id: id ?? this.id,
      title: title ?? this.title,
      dayOfWeek: dayOfWeek ?? this.dayOfWeek,
      startTime: startTime ?? this.startTime,
      endTime: endTime ?? this.endTime,
      category: category ?? this.category,
      location: location ?? this.location,
      note: note ?? this.note,
      source: source ?? this.source,
      linkedAlarmId:
          clearLinkedAlarmId ? null : (linkedAlarmId ?? this.linkedAlarmId),
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
      deletedAt: clearDeletedAt ? null : (deletedAt ?? this.deletedAt),
      updatedByDevice: updatedByDevice ?? this.updatedByDevice,
    );
  }
}
