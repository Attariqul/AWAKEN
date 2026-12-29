import 'package:uuid/uuid.dart';

import '../../core/database/app_database.dart';
import '../../core/utils/date_time_utils.dart';
import '../models/budget_model.dart';
import '../models/transaction_model.dart';
import '../models/wallet_model.dart';

/// Repositori manajemen dompet, transaksi, dan anggaran berbasis SQLite.
class FinanceRepository {
  final AppDatabase _database;
  final Uuid _uuid;

  FinanceRepository(this._database, {Uuid? uuid}) : _uuid = uuid ?? const Uuid();

  /// Mengambil daftar dompet aktif (tidak dihapus).
  Future<List<WalletModel>> getWallets({bool includeArchived = false}) async {
    final where = includeArchived
        ? 'deleted_at IS NULL'
        : 'deleted_at IS NULL AND is_archived = 0';
    final rows = await _database.db.query(
      'wallets',
      where: where,
      orderBy: 'created_at ASC',
    );
    return rows.map(WalletModel.fromMap).toList();
  }

  /// Membuat dompet baru dengan metadata sinkronisasi lokal.
  Future<WalletModel> createWallet({
    required String name,
    required WalletType type,
    int initialBalance = 0,
  }) async {
    final trimmed = name.trim();
    if (trimmed.isEmpty) {
      throw ArgumentError('Nama dompet tidak boleh kosong.');
    }

    final now = DateTimeUtils.nowUtcIso();
    final wallet = WalletModel(
      id: _uuid.v4(),
      name: trimmed,
      type: type,
      initialBalance: initialBalance,
      isArchived: false,
      createdAt: now,
      updatedAt: now,
      updatedByDevice: _database.localDeviceId,
    );

    await _database.db.insert('wallets', wallet.toMap());
    return wallet;
  }

  /// Memperbarui data dompet dan memperbarui stempel waktu LWW.
  Future<WalletModel> updateWallet(WalletModel wallet) async {
    final trimmed = wallet.name.trim();
    if (trimmed.isEmpty) {
      throw ArgumentError('Nama dompet tidak boleh kosong.');
    }

    final updated = wallet.copyWith(
      name: trimmed,
      updatedAt: DateTimeUtils.nowUtcIso(),
      updatedByDevice: _database.localDeviceId,
    );
    await _database.db.update(
      'wallets',
      updated.toMap(),
      where: 'id = ?',
      whereArgs: <Object?>[updated.id],
    );
    return updated;
  }

  /// Soft-delete dompet (tombstone untuk sinkronisasi LAN).
  Future<void> softDeleteWallet(String id) async {
    final now = DateTimeUtils.nowUtcIso();
    await _database.db.update(
      'wallets',
      <String, Object?>{
        'deleted_at': now,
        'updated_at': now,
        'updated_by_device': _database.localDeviceId,
      },
      where: 'id = ? AND deleted_at IS NULL',
      whereArgs: <Object?>[id],
    );
  }

  /// Mengambil daftar transaksi aktif (mengecualikan dompet yang sudah di-soft-delete).
  Future<List<TransactionModel>> getTransactions({String? walletId}) async {
    final String sql;
    final List<Object?> args;
    if (walletId != null && walletId.isNotEmpty) {
      sql = '''
        SELECT t.*
        FROM transactions t
        JOIN wallets w ON w.id = t.wallet_id
        WHERE t.deleted_at IS NULL
          AND w.deleted_at IS NULL
          AND (t.wallet_id = ? OR t.transfer_to_wallet_id = ?)
        ORDER BY t.tx_date DESC, t.created_at DESC
      ''';
      args = <Object?>[walletId, walletId];
    } else {
      sql = '''
        SELECT t.*
        FROM transactions t
        JOIN wallets w ON w.id = t.wallet_id
        WHERE t.deleted_at IS NULL AND w.deleted_at IS NULL
        ORDER BY t.tx_date DESC, t.created_at DESC
      ''';
      args = const <Object?>[];
    }

    final rows = await _database.db.rawQuery(sql, args);
    return rows.map(TransactionModel.fromMap).toList();
  }

  /// Mencatat transaksi baru (income, expense, atau transfer).
  Future<TransactionModel> createTransaction({
    required String walletId,
    String? transferToWalletId,
    required TransactionType txType,
    required String category,
    required int amount,
    required String txDate,
    String note = '',
  }) async {
    if (amount <= 0) {
      throw ArgumentError.value(
        amount,
        'amount',
        'Nominal transaksi harus lebih besar dari 0.',
      );
    }
    if (!DateTimeUtils.isValidDateYmd(txDate)) {
      throw ArgumentError.value(
        txDate,
        'txDate',
        'Format tanggal transaksi tidak valid (harus YYYY-MM-DD).',
      );
    }
    final trimmedCategory = category.trim();
    if (trimmedCategory.isEmpty) {
      throw ArgumentError('Kategori transaksi tidak boleh kosong.');
    }

    String? effectiveTransferTarget;
    if (txType == TransactionType.transfer) {
      if (transferToWalletId == null || transferToWalletId.isEmpty) {
        throw ArgumentError('Transfer wajib memilih dompet tujuan.');
      }
      if (transferToWalletId == walletId) {
        throw ArgumentError(
          'Dompet asal dan dompet tujuan transfer tidak boleh sama.',
        );
      }
      effectiveTransferTarget = transferToWalletId;
    }

    final now = DateTimeUtils.nowUtcIso();
    final tx = TransactionModel(
      id: _uuid.v4(),
      walletId: walletId,
      transferToWalletId: effectiveTransferTarget,
      txType: txType,
      category: trimmedCategory,
      amount: amount,
      txDate: txDate,
      note: note.trim(),
      createdAt: now,
      updatedAt: now,
      updatedByDevice: _database.localDeviceId,
    );

    await _database.db.insert('transactions', tx.toMap());
    return tx;
  }

  /// Soft-delete transaksi (tombstone untuk sinkronisasi LAN).
  Future<void> softDeleteTransaction(String id) async {
    final now = DateTimeUtils.nowUtcIso();
    await _database.db.update(
      'transactions',
      <String, Object?>{
        'deleted_at': now,
        'updated_at': now,
        'updated_by_device': _database.localDeviceId,
      },
      where: 'id = ? AND deleted_at IS NULL',
      whereArgs: <Object?>[id],
    );
  }

  /// Mengambil daftar anggaran aktif (tidak dihapus).
  Future<List<BudgetModel>> getBudgets() async {
    final rows = await _database.db.query(
      'budgets',
      where: 'deleted_at IS NULL',
      orderBy: 'category ASC, created_at ASC',
    );
    return rows.map(BudgetModel.fromMap).toList();
  }

  /// Membuat anggaran baru per kategori (mingguan/bulanan).
  Future<BudgetModel> createBudget({
    required String category,
    required BudgetPeriod periodType,
    required int limitAmount,
    int startDay = 1,
  }) async {
    final trimmedCategory = category.trim();
    if (trimmedCategory.isEmpty) {
      throw ArgumentError('Kategori anggaran tidak boleh kosong.');
    }
    if (limitAmount <= 0) {
      throw ArgumentError.value(
        limitAmount,
        'limitAmount',
        'Batas anggaran harus lebih besar dari 0.',
      );
    }
    if (startDay < 1 || startDay > 31) {
      throw ArgumentError.value(
        startDay,
        'startDay',
        'Hari mulai anggaran harus antara 1 sampai 31.',
      );
    }

    final now = DateTimeUtils.nowUtcIso();
    final budget = BudgetModel(
      id: _uuid.v4(),
      category: trimmedCategory,
      periodType: periodType,
      limitAmount: limitAmount,
      startDay: startDay,
      createdAt: now,
      updatedAt: now,
      updatedByDevice: _database.localDeviceId,
    );

    await _database.db.insert('budgets', budget.toMap());
    return budget;
  }

  /// Soft-delete anggaran (tombstone untuk sinkronisasi LAN).
  Future<void> softDeleteBudget(String id) async {
    final now = DateTimeUtils.nowUtcIso();
    await _database.db.update(
      'budgets',
      <String, Object?>{
        'deleted_at': now,
        'updated_at': now,
        'updated_by_device': _database.localDeviceId,
      },
      where: 'id = ? AND deleted_at IS NULL',
      whereArgs: <Object?>[id],
    );
  }

  /// Mengekspor daftar transaksi ke string CSV berformat standar RFC 4180.
  String exportTransactionsCsv({
    required List<WalletModel> wallets,
    required List<TransactionModel> transactions,
  }) {
    final deletedWalletIds = <String>{
      for (final w in wallets)
        if (w.isDeleted) w.id,
    };
    final walletNameById = <String, String>{
      for (final w in wallets)
        if (!w.isDeleted) w.id: w.name,
    };

    final buffer = StringBuffer()
      ..writeln('id,tanggal,tipe,dompet,dompet_tujuan,kategori,nominal,catatan');

    for (final tx in transactions) {
      if (tx.isDeleted || deletedWalletIds.contains(tx.walletId)) continue;
      final sourceName = walletNameById[tx.walletId] ?? tx.walletId;
      final targetName = tx.transferToWalletId == null
          ? ''
          : (walletNameById[tx.transferToWalletId!] ?? tx.transferToWalletId!);

      final fields = <String>[
        tx.id,
        tx.txDate,
        tx.txType.dbValue,
        _neutralizeCsvFormula(sourceName),
        _neutralizeCsvFormula(targetName),
        _neutralizeCsvFormula(tx.category),
        tx.amount.toString(),
        _neutralizeCsvFormula(tx.note),
      ];
      buffer.writeln(fields.map(_escapeCsvField).join(','));
    }

    return buffer.toString();
  }

  String _neutralizeCsvFormula(String value) {
    if (value.isEmpty) return value;
    final first = value[0];
    if (first == '=' ||
        first == '+' ||
        first == '-' ||
        first == '@' ||
        first == '\t' ||
        first == '\r') {
      return "'$value";
    }
    final trimmed = value.trimLeft();
    if (trimmed.isNotEmpty) {
      final tf = trimmed[0];
      if (tf == '=' || tf == '+' || tf == '-' || tf == '@') {
        return "'$value";
      }
    }
    return value;
  }

  String _escapeCsvField(String value) {
    final needsQuotes = value.contains(',') ||
        value.contains('"') ||
        value.contains('\n') ||
        value.contains('\r');
    if (!needsQuotes) return value;
    return '"${value.replaceAll('"', '""')}"';
  }
}
