import 'dart:convert';

import '../../core/database/sync_record_mixin.dart';

/// Pola jadwal pelaksanaan habit.
enum HabitScheduleType {
  daily('daily', 'Harian'),
  alternateDay('alternate_day', 'Selang 1 Hari'),
  specificDays('specific_days', 'Hari Tertentu');

  final String dbValue;
  final String label;

  const HabitScheduleType(this.dbValue, this.label);

  static HabitScheduleType fromDb(String value) {
    for (final item in HabitScheduleType.values) {
      if (item.dbValue == value) return item;
    }
    throw ArgumentError.value(
      value,
      'schedule_type',
      'Tipe jadwal habit tidak dikenal',
    );
  }
}

/// Model kebiasaan (habit) dengan konfigurasi jadwal fleksibel & kuota streak freeze.
class HabitModel with SyncRecordMixin {
  @override
  final String id;
  final String title;
  final String category;
  final HabitScheduleType scheduleType;
  final Map<String, dynamic> scheduleConfig;
  final String startDate;
  final int freezeQuota;
  final bool isArchived;
  @override
  final String createdAt;
  @override
  final String updatedAt;
  @override
  final String? deletedAt;
  @override
  final String updatedByDevice;

  const HabitModel({
    required this.id,
    required this.title,
    this.category = 'general',
    required this.scheduleType,
    this.scheduleConfig = const <String, dynamic>{},
    required this.startDate,
    this.freezeQuota = 1,
    this.isArchived = false,
    required this.createdAt,
    required this.updatedAt,
    this.deletedAt,
    required this.updatedByDevice,
  });

  Map<String, Object?> toMap() => <String, Object?>{
        'id': id,
        'title': title,
        'category': category,
        'schedule_type': scheduleType.dbValue,
        'schedule_config': jsonEncode(scheduleConfig),
        'start_date': startDate,
        'freeze_quota': freezeQuota,
        'is_archived': isArchived ? 1 : 0,
        'created_at': createdAt,
        'updated_at': updatedAt,
        'deleted_at': deletedAt,
        'updated_by_device': updatedByDevice,
      };

  factory HabitModel.fromMap(Map<String, Object?> map) {
    final rawConfig = map['schedule_config'];
    Map<String, dynamic> parsedConfig = const <String, dynamic>{};
    if (rawConfig is String && rawConfig.trim().isNotEmpty) {
      try {
        final decoded = jsonDecode(rawConfig);
        if (decoded is Map<String, dynamic>) {
          parsedConfig = decoded;
        } else if (decoded is Map) {
          parsedConfig = Map<String, dynamic>.from(decoded);
        }
      } catch (_) {
        parsedConfig = const <String, dynamic>{};
      }
    } else if (rawConfig is Map) {
      parsedConfig = Map<String, dynamic>.from(rawConfig);
    }

    return HabitModel(
      id: map['id'] as String,
      title: map['title'] as String,
      category: (map['category'] as String?) ?? 'general',
      scheduleType: HabitScheduleType.fromDb(map['schedule_type'] as String),
      scheduleConfig: parsedConfig,
      startDate: map['start_date'] as String,
      freezeQuota: (map['freeze_quota'] as num?)?.toInt() ?? 1,
      isArchived: ((map['is_archived'] as num?)?.toInt() ?? 0) != 0,
      createdAt: map['created_at'] as String,
      updatedAt: map['updated_at'] as String,
      deletedAt: map['deleted_at'] as String?,
      updatedByDevice: map['updated_by_device'] as String,
    );
  }

  HabitModel copyWith({
    String? id,
    String? title,
    String? category,
    HabitScheduleType? scheduleType,
    Map<String, dynamic>? scheduleConfig,
    String? startDate,
    int? freezeQuota,
    bool? isArchived,
    String? createdAt,
    String? updatedAt,
    String? deletedAt,
    bool clearDeletedAt = false,
    String? updatedByDevice,
  }) {
    return HabitModel(
      id: id ?? this.id,
      title: title ?? this.title,
      category: category ?? this.category,
      scheduleType: scheduleType ?? this.scheduleType,
      scheduleConfig: scheduleConfig ?? this.scheduleConfig,
      startDate: startDate ?? this.startDate,
      freezeQuota: freezeQuota ?? this.freezeQuota,
      isArchived: isArchived ?? this.isArchived,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
      deletedAt: clearDeletedAt ? null : (deletedAt ?? this.deletedAt),
      updatedByDevice: updatedByDevice ?? this.updatedByDevice,
    );
  }
}
