import '../../core/database/sync_record_mixin.dart';

/// Periode evaluasi anggaran pengeluaran.
enum BudgetPeriod {
  weekly('weekly', 'Mingguan'),
  monthly('monthly', 'Bulanan');

  final String dbValue;
  final String label;

  const BudgetPeriod(this.dbValue, this.label);

  static BudgetPeriod fromDb(String value) {
    for (final item in BudgetPeriod.values) {
      if (item.dbValue == value) return item;
    }
    throw ArgumentError.value(value, 'period_type', 'Periode anggaran tidak dikenal');
  }
}

/// Model anggaran pengeluaran per kategori.
class BudgetModel with SyncRecordMixin {
  @override
  final String id;
  final String category;
  final BudgetPeriod periodType;
  final int limitAmount;
  final int startDay;
  @override
  final String createdAt;
  @override
  final String updatedAt;
  @override
  final String? deletedAt;
  @override
  final String updatedByDevice;

  const BudgetModel({
    required this.id,
    required this.category,
    required this.periodType,
    required this.limitAmount,
    this.startDay = 1,
    required this.createdAt,
    required this.updatedAt,
    this.deletedAt,
    required this.updatedByDevice,
  });

  Map<String, Object?> toMap() => <String, Object?>{
        'id': id,
        'category': category,
        'period_type': periodType.dbValue,
        'limit_amount': limitAmount,
        'start_day': startDay,
        'created_at': createdAt,
        'updated_at': updatedAt,
        'deleted_at': deletedAt,
        'updated_by_device': updatedByDevice,
      };

  factory BudgetModel.fromMap(Map<String, Object?> map) {
    return BudgetModel(
      id: map['id'] as String,
      category: map['category'] as String,
      periodType: BudgetPeriod.fromDb(map['period_type'] as String),
      limitAmount: (map['limit_amount'] as num).toInt(),
      startDay: (map['start_day'] as num?)?.toInt() ?? 1,
      createdAt: map['created_at'] as String,
      updatedAt: map['updated_at'] as String,
      deletedAt: map['deleted_at'] as String?,
      updatedByDevice: map['updated_by_device'] as String,
    );
  }

  BudgetModel copyWith({
    String? id,
    String? category,
    BudgetPeriod? periodType,
    int? limitAmount,
    int? startDay,
    String? createdAt,
    String? updatedAt,
    String? deletedAt,
    bool clearDeletedAt = false,
    String? updatedByDevice,
  }) {
    return BudgetModel(
      id: id ?? this.id,
      category: category ?? this.category,
      periodType: periodType ?? this.periodType,
      limitAmount: limitAmount ?? this.limitAmount,
      startDay: startDay ?? this.startDay,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
      deletedAt: clearDeletedAt ? null : (deletedAt ?? this.deletedAt),
      updatedByDevice: updatedByDevice ?? this.updatedByDevice,
    );
  }
}
