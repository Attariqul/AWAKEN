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

/// Pilihan rentang waktu untuk diagram visual keuangan.
enum FinanceTimeline {
  daily('Harian'),
  weekly('Mingguan'),
  monthly('Bulanan'),
  yearly('Tahunan');

  final String label;

  const FinanceTimeline(this.label);
}

/// Satu titik/kolom data arus kas pada diagram timeline keuangan.
class FinanceChartBucket {
  final String key;
  final String label;
  final String? subLabel;
  final String fullLabel;
  final String startDateYmd;
  final String endDateYmd;
  final int income;
  final int expense;
  final int transactionCount;

  const FinanceChartBucket({
    required this.key,
    required this.label,
    this.subLabel,
    required this.fullLabel,
    required this.startDateYmd,
    required this.endDateYmd,
    required this.income,
    required this.expense,
    required this.transactionCount,
  });

  int get net => income - expense;
}

/// Seri data teragregasi untuk diagram batang, tren bersih, dan komposisi kategori keuangan.
class FinanceTimelineSeries {
  final FinanceTimeline timeline;
  final String periodTitle;
  final String rangeStartYmd;
  final String rangeEndYmd;
  final List<FinanceChartBucket> buckets;
  final int totalIncome;
  final int totalExpense;
  final Map<String, int> expenseByCategory;
  final int? activeBucketIndex;

  const FinanceTimelineSeries({
    required this.timeline,
    required this.periodTitle,
    required this.rangeStartYmd,
    required this.rangeEndYmd,
    required this.buckets,
    required this.totalIncome,
    required this.totalExpense,
    required this.expenseByCategory,
    this.activeBucketIndex,
  });

  int get totalNet => totalIncome - totalExpense;

  int get maxBarValue {
    var maxVal = 0;
    for (final bucket in buckets) {
      if (bucket.income > maxVal) maxVal = bucket.income;
      if (bucket.expense > maxVal) maxVal = bucket.expense;
    }
    return maxVal;
  }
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
    final deletedWalletIds = <String>{
      for (final w in wallets)
        if (w.isDeleted) w.id,
    };
    var totalBalance = 0;
    for (final wallet in wallets) {
      if (wallet.isDeleted || wallet.isArchived) continue;
      totalBalance += balances[wallet.id] ?? 0;
    }

    var monthlyIncome = 0;
    var monthlyExpense = 0;
    final expenseByCategory = <String, int>{};

    for (final tx in transactions) {
      if (tx.isDeleted || deletedWalletIds.contains(tx.walletId)) continue;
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

  static const List<String> _shortWeekdays = <String>[
    'Sen',
    'Sel',
    'Rab',
    'Kam',
    'Jum',
    'Sab',
    'Min',
  ];

  static const List<String> _shortMonths = <String>[
    'Jan',
    'Feb',
    'Mar',
    'Apr',
    'Mei',
    'Jun',
    'Jul',
    'Agu',
    'Sep',
    'Okt',
    'Nov',
    'Des',
  ];

  static const List<String> _fullMonths = <String>[
    'Januari',
    'Februari',
    'Maret',
    'April',
    'Mei',
    'Juni',
    'Juli',
    'Agustus',
    'September',
    'Oktober',
    'November',
    'Desember',
  ];

  /// Mengagregasi transaksi (kecuali transfer & soft-deleted) menjadi seri diagram harian, mingguan, bulanan, atau tahunan.
  FinanceTimelineSeries calculateTimelineSeries(
    List<TransactionModel> transactions, {
    required FinanceTimeline timeline,
    String? referenceDateYmd,
    int periodOffset = 0,
  }) {
    final refYmd = referenceDateYmd ?? DateTimeUtils.todayLocalYmd();
    final refDate = DateTimeUtils.parseLocalDate(refYmd);

    final specs = <_BucketSpec>[];
    final String periodTitle;

    switch (timeline) {
      case FinanceTimeline.daily:
        final anchorYmd = DateTimeUtils.addDaysYmd(refYmd, periodOffset * 7);
        final anchorDate = DateTimeUtils.parseLocalDate(anchorYmd);
        final mondayYmd =
            DateTimeUtils.addDaysYmd(anchorYmd, -(anchorDate.weekday - 1));
        for (var i = 0; i < 7; i++) {
          final dayYmd = DateTimeUtils.addDaysYmd(mondayYmd, i);
          final dt = DateTimeUtils.parseLocalDate(dayYmd);
          final dayShort = _shortWeekdays[dt.weekday - 1];
          final monthShort = _shortMonths[dt.month - 1];
          specs.add(
            _BucketSpec(
              key: dayYmd,
              label: dayShort,
              subLabel: '${dt.day}/${dt.month}',
              fullLabel: '$dayShort, ${dt.day} $monthShort ${dt.year}',
              startDateYmd: dayYmd,
              endDateYmd: dayYmd,
            ),
          );
        }
        final firstDt = DateTimeUtils.parseLocalDate(specs.first.startDateYmd);
        final lastDt = DateTimeUtils.parseLocalDate(specs.last.endDateYmd);
        periodTitle = _formatCompactDateRange(firstDt, lastDt);

      case FinanceTimeline.weekly:
        final currentMondayYmd =
            DateTimeUtils.addDaysYmd(refYmd, -(refDate.weekday - 1));
        final anchorMondayYmd =
            DateTimeUtils.addDaysYmd(currentMondayYmd, periodOffset * 42);
        for (var i = -5; i <= 0; i++) {
          final startYmd = DateTimeUtils.addDaysYmd(anchorMondayYmd, i * 7);
          final endYmd = DateTimeUtils.addDaysYmd(startYmd, 6);
          final startDt = DateTimeUtils.parseLocalDate(startYmd);
          final endDt = DateTimeUtils.parseLocalDate(endYmd);
          final idx = i + 6;
          specs.add(
            _BucketSpec(
              key: startYmd,
              label: '${startDt.day} ${_shortMonths[startDt.month - 1]}',
              subLabel: 'M$idx',
              fullLabel: _formatCompactDateRange(startDt, endDt),
              startDateYmd: startYmd,
              endDateYmd: endYmd,
            ),
          );
        }
        final firstDt = DateTimeUtils.parseLocalDate(specs.first.startDateYmd);
        final lastDt = DateTimeUtils.parseLocalDate(specs.last.endDateYmd);
        periodTitle = _formatCompactDateRange(firstDt, lastDt);

      case FinanceTimeline.monthly:
        final targetYear = refDate.year + periodOffset;
        for (var m = 1; m <= 12; m++) {
          final startDt = DateTime(targetYear, m, 1);
          final endDt = DateTime(targetYear, m + 1, 0);
          final startYmd = DateTimeUtils.toLocalDateString(startDt);
          final endYmd = DateTimeUtils.toLocalDateString(endDt);
          final mm = m.toString().padLeft(2, '0');
          specs.add(
            _BucketSpec(
              key: '$targetYear-$mm',
              label: _shortMonths[m - 1],
              fullLabel: '${_fullMonths[m - 1]} $targetYear',
              startDateYmd: startYmd,
              endDateYmd: endYmd,
            ),
          );
        }
        periodTitle = 'Tahun $targetYear';

      case FinanceTimeline.yearly:
        final endYear = refDate.year + (periodOffset * 5);
        final startYear = endYear - 4;
        for (var y = startYear; y <= endYear; y++) {
          specs.add(
            _BucketSpec(
              key: '$y',
              label: '$y',
              fullLabel: 'Tahun $y',
              startDateYmd: '$y-01-01',
              endDateYmd: '$y-12-31',
            ),
          );
        }
        periodTitle = '$startYear – $endYear';
    }

    final rangeStartYmd = specs.first.startDateYmd;
    final rangeEndYmd = specs.last.endDateYmd;

    final incomes = List<int>.filled(specs.length, 0);
    final expenses = List<int>.filled(specs.length, 0);
    final counts = List<int>.filled(specs.length, 0);
    var totalIncome = 0;
    var totalExpense = 0;
    final expenseByCategory = <String, int>{};

    for (final tx in transactions) {
      if (tx.isDeleted) continue;
      if (tx.txType == TransactionType.transfer) continue;
      if (tx.txDate.compareTo(rangeStartYmd) < 0 ||
          tx.txDate.compareTo(rangeEndYmd) > 0) {
        continue;
      }

      var bucketIndex = -1;
      for (var i = 0; i < specs.length; i++) {
        final spec = specs[i];
        if (tx.txDate.compareTo(spec.startDateYmd) >= 0 &&
            tx.txDate.compareTo(spec.endDateYmd) <= 0) {
          bucketIndex = i;
          break;
        }
      }
      if (bucketIndex < 0) continue;

      counts[bucketIndex] += 1;
      switch (tx.txType) {
        case TransactionType.income:
          incomes[bucketIndex] += tx.amount;
          totalIncome += tx.amount;
        case TransactionType.expense:
          expenses[bucketIndex] += tx.amount;
          totalExpense += tx.amount;
          expenseByCategory[tx.category] =
              (expenseByCategory[tx.category] ?? 0) + tx.amount;
        case TransactionType.transfer:
          break;
      }
    }

    int? activeBucketIndex;
    final buckets = <FinanceChartBucket>[];
    for (var i = 0; i < specs.length; i++) {
      final spec = specs[i];
      if (activeBucketIndex == null &&
          refYmd.compareTo(spec.startDateYmd) >= 0 &&
          refYmd.compareTo(spec.endDateYmd) <= 0) {
        activeBucketIndex = i;
      }
      buckets.add(
        FinanceChartBucket(
          key: spec.key,
          label: spec.label,
          subLabel: spec.subLabel,
          fullLabel: spec.fullLabel,
          startDateYmd: spec.startDateYmd,
          endDateYmd: spec.endDateYmd,
          income: incomes[i],
          expense: expenses[i],
          transactionCount: counts[i],
        ),
      );
    }

    return FinanceTimelineSeries(
      timeline: timeline,
      periodTitle: periodTitle,
      rangeStartYmd: rangeStartYmd,
      rangeEndYmd: rangeEndYmd,
      buckets: buckets,
      totalIncome: totalIncome,
      totalExpense: totalExpense,
      expenseByCategory: expenseByCategory,
      activeBucketIndex: activeBucketIndex,
    );
  }

  String _formatCompactDateRange(DateTime start, DateTime end) {
    final sMonth = _shortMonths[start.month - 1];
    final eMonth = _shortMonths[end.month - 1];
    if (start.year != end.year) {
      return '${start.day} $sMonth ${start.year} – ${end.day} $eMonth ${end.year}';
    }
    if (start.month != end.month) {
      return '${start.day} $sMonth – ${end.day} $eMonth ${end.year}';
    }
    return '${start.day}–${end.day} $eMonth ${end.year}';
  }

  DateTime _clampedMonthDate(int year, int month, int desiredDay) {
    final normalized = DateTime(year, month, 1);
    final lastDayOfMonth =
        DateTime(normalized.year, normalized.month + 1, 0).day;
    final day = desiredDay.clamp(1, lastDayOfMonth);
    return DateTime(normalized.year, normalized.month, day);
  }
}

class _BucketSpec {
  final String key;
  final String label;
  final String? subLabel;
  final String fullLabel;
  final String startDateYmd;
  final String endDateYmd;

  const _BucketSpec({
    required this.key,
    required this.label,
    this.subLabel,
    required this.fullLabel,
    required this.startDateYmd,
    required this.endDateYmd,
  });
}
