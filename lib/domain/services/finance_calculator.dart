import '../../core/utils/date_time_utils.dart';
import '../../data/models/budget_model.dart';
import '../../data/models/transaction_model.dart';
import '../../data/models/wallet_model.dart';

/// Tingkat kesehatan realisasi anggaran.
enum BudgetHealth {
  safe('Aman'),
  warning('Waspada'),
  exceeded('Melebihi');

  final String label;

  const BudgetHealth(this.label);
}

/// Hasil evaluasi progres anggaran untuk satu periode aktif.
class BudgetProgress {
  final int spent;
  final int limit;
  final double ratio;
  final BudgetHealth health;
  final String periodStart;
  final String periodEnd;

  const BudgetProgress({
    required this.spent,
    required this.limit,
    required this.ratio,
    required this.health,
    required this.periodStart,
    required this.periodEnd,
  });

  int get remaining => limit - spent;
}

/// Ringkasan arus kas bulanan dan total saldo aktif.
class CashFlowSummary {
  final int totalBalance;
  final int monthlyIncome;
  final int monthlyExpense;
  final int netCashFlow;
  final Map<String, int> expenseByCategory;

  const CashFlowSummary({
    required this.totalBalance,
    required this.monthlyIncome,
    required this.monthlyExpense,
    required this.netCashFlow,
    required this.expenseByCategory,
  });
}

/// Kalkulator keuangan deterministik berbasis integer murni (Rupiah).
class FinanceCalculator {
  const FinanceCalculator();

  /// Menghitung saldo satu dompet secara deterministik: `initial_balance + mutasi`.
  int calculateWalletBalance(
    WalletModel wallet,
    List<TransactionModel> transactions,
  ) {
    var balance = wallet.initialBalance;

    for (final tx in transactions) {
      if (tx.isDeleted) continue;

      switch (tx.txType) {
        case TransactionType.income:
          if (tx.walletId == wallet.id) {
            balance += tx.amount;
          }
        case TransactionType.expense:
          if (tx.walletId == wallet.id) {
            balance -= tx.amount;
          }
        case TransactionType.transfer:
          if (tx.walletId == wallet.id) {
            balance -= tx.amount;
          }
          if (tx.transferToWalletId == wallet.id) {
            balance += tx.amount;
          }
      }
    }

    return balance;
  }

  /// Menghitung saldo seluruh dompet aktif dan mengembalikan peta `walletId -> saldo`.
  Map<String, int> calculateAllWalletBalances(
    List<WalletModel> wallets,
    List<TransactionModel> transactions,
  ) {
    final result = <String, int>{};
    for (final wallet in wallets) {
      if (wallet.isDeleted) continue;
      result[wallet.id] = calculateWalletBalance(wallet, transactions);
    }
    return result;
  }

  /// Menghitung progres realisasi anggaran pada periode mingguan/bulanan aktif.
  BudgetProgress calculateBudgetProgress(
    BudgetModel budget,
    List<TransactionModel> transactions, {
    String? referenceDateYmd,
  }) {
    final refYmd = referenceDateYmd ?? DateTimeUtils.todayLocalYmd();
    final refDate = DateTimeUtils.parseLocalDate(refYmd);

    final String periodStart;
    final String periodEnd;

    switch (budget.periodType) {
      case BudgetPeriod.weekly:
        final targetWeekday = ((budget.startDay - 1) % 7) + 1;
        final offset = (refDate.weekday - targetWeekday + 7) % 7;
        periodStart = DateTimeUtils.addDaysYmd(refYmd, -offset);
        periodEnd = DateTimeUtils.addDaysYmd(periodStart, 6);
      case BudgetPeriod.monthly:
        final thisMonthStart = _clampedMonthDate(
          refDate.year,
          refDate.month,
          budget.startDay,
        );
        final DateTime startDt;
        final DateTime endDt;
        if (!refDate.isBefore(thisMonthStart)) {
          startDt = thisMonthStart;
          final nextMonthStart = _clampedMonthDate(
            refDate.year,
            refDate.month + 1,
            budget.startDay,
          );
          endDt = nextMonthStart.subtract(const Duration(days: 1));
        } else {
          startDt = _clampedMonthDate(
            refDate.year,
            refDate.month - 1,
            budget.startDay,
          );
          endDt = thisMonthStart.subtract(const Duration(days: 1));
        }
        periodStart = DateTimeUtils.toLocalDateString(startDt);
        periodEnd = DateTimeUtils.toLocalDateString(endDt);
    }

    final normalizedCategory = budget.category.trim().toLowerCase();
    var spent = 0;

    for (final tx in transactions) {
      if (tx.isDeleted) continue;
      if (tx.txType != TransactionType.expense) continue;
      if (tx.category.trim().toLowerCase() != normalizedCategory) continue;
      if (tx.txDate.compareTo(periodStart) >= 0 &&
          tx.txDate.compareTo(periodEnd) <= 0) {
        spent += tx.amount;
      }
    }

    final ratio = budget.limitAmount > 0 ? spent / budget.limitAmount : 0.0;
    final BudgetHealth health;
    if (ratio >= 1.0) {
      health = BudgetHealth.exceeded;
    } else if (ratio >= 0.75) {
      health = BudgetHealth.warning;
    } else {
      health = BudgetHealth.safe;
    }

    return BudgetProgress(
      spent: spent,
      limit: budget.limitAmount,
      ratio: ratio,
      health: health,
      periodStart: periodStart,
      periodEnd: periodEnd,
    );
  }

  /// Menghitung ringkasan total saldo non-arsip serta arus kas bulan referensi.
  CashFlowSummary calculateCashFlowSummary(
    List<WalletModel> wallets,
    List<TransactionModel> transactions, {
    String? referenceDateYmd,
  }) {
    final refYmd = referenceDateYmd ?? DateTimeUtils.todayLocalYmd();
    final monthPrefix = refYmd.substring(0, 7); // YYYY-MM

    final balances = calculateAllWalletBalances(wallets, transactions);
    var totalBalance = 0;
    for (final wallet in wallets) {
      if (wallet.isDeleted || wallet.isArchived) continue;
      totalBalance += balances[wallet.id] ?? 0;
    }

    var monthlyIncome = 0;
    var monthlyExpense = 0;
    final expenseByCategory = <String, int>{};

    for (final tx in transactions) {
      if (tx.isDeleted) continue;
      if (!tx.txDate.startsWith(monthPrefix)) continue;

      switch (tx.txType) {
        case TransactionType.income:
          monthlyIncome += tx.amount;
        case TransactionType.expense:
          monthlyExpense += tx.amount;
          expenseByCategory[tx.category] =
              (expenseByCategory[tx.category] ?? 0) + tx.amount;
        case TransactionType.transfer:
          // Transfer antar dompet tidak mengubah pemasukan/pengeluaran bulanan.
          break;
      }
    }

    return CashFlowSummary(
      totalBalance: totalBalance,
      monthlyIncome: monthlyIncome,
      monthlyExpense: monthlyExpense,
      netCashFlow: monthlyIncome - monthlyExpense,
      expenseByCategory: expenseByCategory,
    );
  }

  DateTime _clampedMonthDate(int year, int month, int desiredDay) {
    final normalized = DateTime(year, month, 1);
    final lastDayOfMonth =
        DateTime(normalized.year, normalized.month + 1, 0).day;
    final day = desiredDay.clamp(1, lastDayOfMonth);
    return DateTime(normalized.year, normalized.month, day);
  }
}
