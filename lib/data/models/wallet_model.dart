import '../../core/database/sync_record_mixin.dart';

/// Jenis dompet keuangan AWAKEN.
enum WalletType {
  cash('cash', 'Tunai'),
  ewallet('ewallet', 'E-Wallet'),
  bank('bank', 'Bank'),
  savings('savings', 'Tabungan');

  final String dbValue;
  final String label;

  const WalletType(this.dbValue, this.label);

  static WalletType fromDb(String value) {
    for (final item in WalletType.values) {
      if (item.dbValue == value) return item;
    }
    throw ArgumentError.value(value, 'type', 'Tipe dompet tidak dikenal');
  }
}

/// Model dompet (sumber dana) dengan metadata sinkronisasi LWW.
class WalletModel with SyncRecordMixin {
  @override
  final String id;
  final String name;
  final WalletType type;
  final int initialBalance;
  final bool isArchived;
  @override
  final String createdAt;
  @override
  final String updatedAt;
  @override
  final String? deletedAt;
  @override
  final String updatedByDevice;

  const WalletModel({
    required this.id,
    required this.name,
    required this.type,
    required this.initialBalance,
    required this.isArchived,
    required this.createdAt,
    required this.updatedAt,
    this.deletedAt,
    required this.updatedByDevice,
  });

  Map<String, Object?> toMap() => <String, Object?>{
        'id': id,
        'name': name,
        'type': type.dbValue,
        'initial_balance': initialBalance,
        'is_archived': isArchived ? 1 : 0,
        'created_at': createdAt,
        'updated_at': updatedAt,
        'deleted_at': deletedAt,
        'updated_by_device': updatedByDevice,
      };

  factory WalletModel.fromMap(Map<String, Object?> map) {
    return WalletModel(
      id: map['id'] as String,
      name: map['name'] as String,
      type: WalletType.fromDb(map['type'] as String),
      initialBalance: (map['initial_balance'] as num?)?.toInt() ?? 0,
      isArchived: ((map['is_archived'] as num?)?.toInt() ?? 0) != 0,
      createdAt: map['created_at'] as String,
      updatedAt: map['updated_at'] as String,
      deletedAt: map['deleted_at'] as String?,
      updatedByDevice: map['updated_by_device'] as String,
    );
  }

  WalletModel copyWith({
    String? id,
    String? name,
    WalletType? type,
    int? initialBalance,
    bool? isArchived,
    String? createdAt,
    String? updatedAt,
    String? deletedAt,
    bool clearDeletedAt = false,
    String? updatedByDevice,
  }) {
    return WalletModel(
      id: id ?? this.id,
      name: name ?? this.name,
      type: type ?? this.type,
      initialBalance: initialBalance ?? this.initialBalance,
      isArchived: isArchived ?? this.isArchived,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
      deletedAt: clearDeletedAt ? null : (deletedAt ?? this.deletedAt),
      updatedByDevice: updatedByDevice ?? this.updatedByDevice,
    );
  }
}
