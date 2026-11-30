import 'dart:convert';

import '../../core/database/sync_record_mixin.dart';

/// Aturan pengulangan alarm AWAKEN.
enum AlarmRepeatRule {
  once('once', 'Sekali'),
  daily('daily', 'Harian'),
  alternateDay('alternate_day', 'Selang 1 Hari'),
  specificDays('specific_days', 'Hari Tertentu');

  final String dbValue;
  final String label;

  const AlarmRepeatRule(this.dbValue, this.label);

  static AlarmRepeatRule fromDb(String value) {
    for (final item in AlarmRepeatRule.values) {
      if (item.dbValue == value) return item;
    }
    throw ArgumentError.value(
      value,
      'repeat_rule',
      'Aturan pengulangan alarm tidak dikenal',
    );
  }
}

/// Model alarm pintar yang dapat ditautkan ke habit dan sinkronisasi dismiss LAN.
class AlarmModel with SyncRecordMixin {
  @override
  final String id;
  final String title;
  final String timeHhmm;
  final AlarmRepeatRule repeatRule;
  final Map<String, dynamic> repeatConfig;
  final bool enabled;
  final int snoozeMin;
  final bool syncDismiss;
  final String? linkedHabitId;
  final String? lastDismissedAt;
  @override
  final String createdAt;
  @override
  final String updatedAt;
  @override
  final String? deletedAt;
  @override
  final String updatedByDevice;

  const AlarmModel({
    required this.id,
    required this.title,
    required this.timeHhmm,
    required this.repeatRule,
    this.repeatConfig = const <String, dynamic>{},
    this.enabled = true,
    this.snoozeMin = 5,
    this.syncDismiss = true,
    this.linkedHabitId,
    this.lastDismissedAt,
    required this.createdAt,
    required this.updatedAt,
    this.deletedAt,
    required this.updatedByDevice,
  });

  Map<String, Object?> toMap() => <String, Object?>{
        'id': id,
        'title': title,
        'time_hhmm': timeHhmm,
        'repeat_rule': repeatRule.dbValue,
        'repeat_config': jsonEncode(repeatConfig),
        'enabled': enabled ? 1 : 0,
        'snooze_min': snoozeMin,
        'sync_dismiss': syncDismiss ? 1 : 0,
        'linked_habit_id': linkedHabitId,
        'last_dismissed_at': lastDismissedAt,
        'created_at': createdAt,
        'updated_at': updatedAt,
        'deleted_at': deletedAt,
        'updated_by_device': updatedByDevice,
      };

  factory AlarmModel.fromMap(Map<String, Object?> map) {
    final rawConfig = map['repeat_config'];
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

    return AlarmModel(
      id: map['id'] as String,
      title: map['title'] as String,
      timeHhmm: map['time_hhmm'] as String,
      repeatRule: AlarmRepeatRule.fromDb(map['repeat_rule'] as String),
      repeatConfig: parsedConfig,
      enabled: ((map['enabled'] as num?)?.toInt() ?? 1) != 0,
      snoozeMin: (map['snooze_min'] as num?)?.toInt() ?? 5,
      syncDismiss: ((map['sync_dismiss'] as num?)?.toInt() ?? 1) != 0,
      linkedHabitId: map['linked_habit_id'] as String?,
      lastDismissedAt: map['last_dismissed_at'] as String?,
      createdAt: map['created_at'] as String,
      updatedAt: map['updated_at'] as String,
      deletedAt: map['deleted_at'] as String?,
      updatedByDevice: map['updated_by_device'] as String,
    );
  }

  AlarmModel copyWith({
    String? id,
    String? title,
    String? timeHhmm,
    AlarmRepeatRule? repeatRule,
    Map<String, dynamic>? repeatConfig,
    bool? enabled,
    int? snoozeMin,
    bool? syncDismiss,
    String? linkedHabitId,
    bool clearLinkedHabitId = false,
    String? lastDismissedAt,
    bool clearLastDismissedAt = false,
    String? createdAt,
    String? updatedAt,
    String? deletedAt,
    bool clearDeletedAt = false,
    String? updatedByDevice,
  }) {
    return AlarmModel(
      id: id ?? this.id,
      title: title ?? this.title,
      timeHhmm: timeHhmm ?? this.timeHhmm,
      repeatRule: repeatRule ?? this.repeatRule,
      repeatConfig: repeatConfig ?? this.repeatConfig,
      enabled: enabled ?? this.enabled,
      snoozeMin: snoozeMin ?? this.snoozeMin,
      syncDismiss: syncDismiss ?? this.syncDismiss,
      linkedHabitId:
          clearLinkedHabitId ? null : (linkedHabitId ?? this.linkedHabitId),
      lastDismissedAt: clearLastDismissedAt
          ? null
          : (lastDismissedAt ?? this.lastDismissedAt),
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
      deletedAt: clearDeletedAt ? null : (deletedAt ?? this.deletedAt),
      updatedByDevice: updatedByDevice ?? this.updatedByDevice,
    );
  }
}
