import '../../core/database/sync_record_mixin.dart';

/// Jenis transaksi keuangan.
enum TransactionType {
  income('income', 'Pemasukan'),
  expense('expense', 'Pengeluaran'),
  transfer('transfer', 'Transfer');

  final String dbValue;
  final String label;

  const TransactionType(this.dbValue, this.label);

  static TransactionType fromDb(String value) {
    for (final item in TransactionType.values) {
      if (item.dbValue == value) return item;
    }
    throw ArgumentError.value(value, 'tx_type', 'Tipe transaksi tidak dikenal');
  }
}

/// Model transaksi keuangan berbasis nominal integer Rupiah.
class TransactionModel with SyncRecordMixin {
  @override
  final String id;
  final String walletId;
  final String? transferToWalletId;
  final TransactionType txType;
  final String category;
  final int amount;
  final String txDate;
  final String note;
  @override
  final String createdAt;
  @override
  final String updatedAt;
  @override
  final String? deletedAt;
  @override
  final String updatedByDevice;

  const TransactionModel({
    required this.id,
    required this.walletId,
    this.transferToWalletId,
    required this.txType,
    required this.category,
    required this.amount,
    required this.txDate,
    this.note = '',
    required this.createdAt,
    required this.updatedAt,
    this.deletedAt,
    required this.updatedByDevice,
  });

  Map<String, Object?> toMap() => <String, Object?>{
        'id': id,
        'wallet_id': walletId,
        'transfer_to_wallet_id': transferToWalletId,
        'tx_type': txType.dbValue,
        'category': category,
        'amount': amount,
        'tx_date': txDate,
        'note': note,
        'created_at': createdAt,
        'updated_at': updatedAt,
        'deleted_at': deletedAt,
        'updated_by_device': updatedByDevice,
      };

  factory TransactionModel.fromMap(Map<String, Object?> map) {
    return TransactionModel(
      id: map['id'] as String,
      walletId: map['wallet_id'] as String,
      transferToWalletId: map['transfer_to_wallet_id'] as String?,
      txType: TransactionType.fromDb(map['tx_type'] as String),
      category: map['category'] as String,
      amount: (map['amount'] as num).toInt(),
      txDate: map['tx_date'] as String,
      note: (map['note'] as String?) ?? '',
      createdAt: map['created_at'] as String,
      updatedAt: map['updated_at'] as String,
      deletedAt: map['deleted_at'] as String?,
      updatedByDevice: map['updated_by_device'] as String,
    );
  }

  TransactionModel copyWith({
    String? id,
    String? walletId,
    String? transferToWalletId,
    bool clearTransferToWalletId = false,
    TransactionType? txType,
    String? category,
    int? amount,
    String? txDate,
    String? note,
    String? createdAt,
    String? updatedAt,
    String? deletedAt,
    bool clearDeletedAt = false,
    String? updatedByDevice,
  }) {
    return TransactionModel(
      id: id ?? this.id,
      walletId: walletId ?? this.walletId,
      transferToWalletId: clearTransferToWalletId
          ? null
          : (transferToWalletId ?? this.transferToWalletId),
      txType: txType ?? this.txType,
      category: category ?? this.category,
      amount: amount ?? this.amount,
      txDate: txDate ?? this.txDate,
      note: note ?? this.note,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
      deletedAt: clearDeletedAt ? null : (deletedAt ?? this.deletedAt),
      updatedByDevice: updatedByDevice ?? this.updatedByDevice,
    );
  }
}
