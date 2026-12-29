import 'package:awaken/core/database/app_database.dart';
import 'package:awaken/core/utils/currency_formatter.dart';
import 'package:awaken/data/models/budget_model.dart';
import 'package:awaken/data/models/transaction_model.dart';
import 'package:awaken/data/models/wallet_model.dart';
import 'package:awaken/data/repositories/finance_repository.dart';
import 'package:awaken/domain/services/finance_calculator.dart';
import 'package:flutter_test/flutter_test.dart';

WalletModel _wallet(
  String id,
  String name, {
  WalletType type = WalletType.cash,
  int initialBalance = 0,
  bool isArchived = false,
}) {
  return WalletModel(
    id: id,
    name: name,
    type: type,
    initialBalance: initialBalance,
    isArchived: isArchived,
    createdAt: '2026-04-01T00:00:00.000Z',
    updatedAt: '2026-04-01T00:00:00.000Z',
    updatedByDevice: 'dev-fin',
  );
}

TransactionModel _tx(
  String id, {
  required String walletId,
  String? transferToWalletId,
  required TransactionType txType,
  required String category,
  required int amount,
  required String txDate,
  String? deletedAt,
}) {
  return TransactionModel(
    id: id,
    walletId: walletId,
    transferToWalletId: transferToWalletId,
    txType: txType,
    category: category,
    amount: amount,
    txDate: txDate,
    createdAt: '2026-04-01T00:00:00.000Z',
    updatedAt: '2026-04-01T00:00:00.000Z',
    deletedAt: deletedAt,
    updatedByDevice: 'dev-fin',
  );
}

void main() {
  const calc = FinanceCalculator();

  group('FinanceCalculator - balances & cash flow', () {
    test('calculates deterministic Rupiah balances across income, expense, transfer & tombstones', () {
      final wCash = _wallet('w1', 'Dompet Utama', initialBalance: 500000);
      final wBank = _wallet(
        'w2',
        'BCA',
        type: WalletType.bank,
        initialBalance: 1000000,
      );
      final wArchived = _wallet(
        'w3',
        'Arsip Lama',
        initialBalance: 250000,
        isArchived: true,
      );

      final txs = <TransactionModel>[
        _tx(
          't1',
          walletId: 'w1',
          txType: TransactionType.income,
          category: 'Uang Saku',
          amount: 300000,
          txDate: '2026-04-02',
        ),
        _tx(
          't2',
          walletId: 'w1',
          txType: TransactionType.expense,
          category: 'Makan',
          amount: 125000,
          txDate: '2026-04-03',
        ),
        _tx(
          't3',
          walletId: 'w2',
          transferToWalletId: 'w1',
          txType: TransactionType.transfer,
          category: 'Transfer',
          amount: 200000,
          txDate: '2026-04-04',
        ),
        // Soft-deleted transaction must be ignored
        _tx(
          't4',
          walletId: 'w1',
          txType: TransactionType.expense,
          category: 'Makan',
          amount: 999999,
          txDate: '2026-04-05',
          deletedAt: '2026-04-05T10:00:00.000Z',
        ),
        // Previous month transaction must still count in wallet balance, not April cashflow
        _tx(
          't5',
          walletId: 'w2',
          txType: TransactionType.expense,
          category: 'Transport',
          amount: 50000,
          txDate: '2026-03-28',
        ),
      ];

      // w1: 500k + 300k - 125k + 200k = 875k
      // w2: 1000k - 200k - 50k = 750k
      expect(calc.calculateWalletBalance(wCash, txs), 875000);
      expect(calc.calculateWalletBalance(wBank, txs), 750000);

      final summary = calc.calculateCashFlowSummary(
        <WalletModel>[wCash, wBank, wArchived],
        txs,
        referenceDateYmd: '2026-04-15',
      );
      // Total balance excludes archived wallet (875k + 750k = 1,625k)
      expect(summary.totalBalance, 1625000);
      expect(summary.monthlyIncome, 300000);
      expect(summary.monthlyExpense, 125000);
      expect(summary.netCashFlow, 175000);
      expect(summary.expenseByCategory, <String, int>{'Makan': 125000});
    });
  });

  group('FinanceCalculator - budget health thresholds', () {
    test('classifies monthly budget safe (<75%), warning (75-99%), and exceeded (>=100%)', () {
      const budget = BudgetModel(
        id: 'b1',
        category: 'Makan',
        periodType: BudgetPeriod.monthly,
        limitAmount: 1000000,
        startDay: 1,
        createdAt: '2026-04-01T00:00:00.000Z',
        updatedAt: '2026-04-01T00:00:00.000Z',
        updatedByDevice: 'dev-fin',
      );

      final safeTx = <TransactionModel>[
        _tx(
          't1',
          walletId: 'w1',
          txType: TransactionType.expense,
          category: 'Makan',
          amount: 740000,
          txDate: '2026-04-10',
        ),
      ];
      final safe = calc.calculateBudgetProgress(
        budget,
        safeTx,
        referenceDateYmd: '2026-04-15',
      );
      expect(safe.health, BudgetHealth.safe);
      expect(safe.periodStart, '2026-04-01');
      expect(safe.periodEnd, '2026-04-30');

      final warningTx = <TransactionModel>[
        ...safeTx,
        _tx(
          't2',
          walletId: 'w1',
          txType: TransactionType.expense,
          category: 'makan',
          amount: 10000,
          txDate: '2026-04-12',
        ),
      ];
      final warning = calc.calculateBudgetProgress(
        budget,
        warningTx,
        referenceDateYmd: '2026-04-15',
      );
      expect(warning.spent, 750000);
      expect(warning.health, BudgetHealth.warning);

      final exceededTx = <TransactionModel>[
        ...warningTx,
        _tx(
          't3',
          walletId: 'w1',
          txType: TransactionType.expense,
          category: 'Makan',
          amount: 250000,
          txDate: '2026-04-14',
        ),
      ];
      final exceeded = calc.calculateBudgetProgress(
        budget,
        exceededTx,
        referenceDateYmd: '2026-04-15',
      );
      expect(exceeded.spent, 1000000);
      expect(exceeded.ratio, 1.0);
      expect(exceeded.health, BudgetHealth.exceeded);
    });

    test('calculates weekly budget boundaries accurately', () {
      const weeklyBudget = BudgetModel(
        id: 'b2',
        category: 'Kopi',
        periodType: BudgetPeriod.weekly,
        limitAmount: 100000,
        startDay: 1, // Monday
        createdAt: '2026-04-01T00:00:00.000Z',
        updatedAt: '2026-04-01T00:00:00.000Z',
        updatedByDevice: 'dev-fin',
      );
      // 2026-04-08 is Wednesday; week is Mon 2026-04-06 .. Sun 2026-04-12
      final txs = <TransactionModel>[
        _tx(
          't-prev',
          walletId: 'w1',
          txType: TransactionType.expense,
          category: 'Kopi',
          amount: 50000,
          txDate: '2026-04-05', // Sunday previous week
        ),
        _tx(
          't-cur',
          walletId: 'w1',
          txType: TransactionType.expense,
          category: 'Kopi',
          amount: 80000,
          txDate: '2026-04-07', // Tuesday current week
        ),
      ];

      final progress = calc.calculateBudgetProgress(
        weeklyBudget,
        txs,
        referenceDateYmd: '2026-04-08',
      );
      expect(progress.periodStart, '2026-04-06');
      expect(progress.periodEnd, '2026-04-12');
      expect(progress.spent, 80000);
      expect(progress.health, BudgetHealth.warning);
    });
  });

  group('FinanceRepository validations & CSV export', () {
    test('enforces positive amount, distinct transfer wallets, and CSV escaping', () async {
      final db = await AppDatabase.openInMemory(
        deviceId: 'dev-fin-repo',
        deviceName: 'Fin Test',
        platform: 'windows',
      );
      addTearDown(db.close);

      final repo = FinanceRepository(db);
      final w1 = await repo.createWallet(name: 'Tunai', type: WalletType.cash);
      final w2 = await repo.createWallet(name: 'GoPay', type: WalletType.ewallet);

      expect(
        () => repo.createTransaction(
          walletId: w1.id,
          txType: TransactionType.expense,
          category: 'Makan',
          amount: 0,
          txDate: '2026-04-08',
        ),
        throwsArgumentError,
      );

      expect(
        () => repo.createTransaction(
          walletId: w1.id,
          transferToWalletId: w1.id,
          txType: TransactionType.transfer,
          category: 'Transfer',
          amount: 10000,
          txDate: '2026-04-08',
        ),
        throwsArgumentError,
      );

      final tx = await repo.createTransaction(
        walletId: w1.id,
        transferToWalletId: w2.id,
        txType: TransactionType.transfer,
        category: 'Top Up',
        amount: 50000,
        txDate: '2026-04-08',
        note: 'Top up, "cepat"',
      );

      final csv = repo.exportTransactionsCsv(
        wallets: <WalletModel>[w1, w2],
        transactions: <TransactionModel>[tx],
      );
      expect(csv, contains('id,tanggal,tipe,dompet,dompet_tujuan,kategori,nominal,catatan'));
      expect(csv, contains('Tunai,GoPay,Top Up,50000,"Top up, ""cepat"""'));

      // P1 #14: CSV formula neutralization & soft-deleted wallet transaction exclusion
      final dangerTx = await repo.createTransaction(
        walletId: w1.id,
        txType: TransactionType.expense,
        category: '=CMD|calc',
        amount: 2000,
        txDate: '2026-04-09',
        note: '+inject',
      );
      final dangerCsv = repo.exportTransactionsCsv(
        wallets: <WalletModel>[w1, w2],
        transactions: <TransactionModel>[dangerTx],
      );
      expect(dangerCsv, contains("'=CMD|calc"));
      expect(dangerCsv, contains("'+inject"));

      await repo.softDeleteWallet(w1.id);
      final remaining = await repo.getTransactions();
      expect(remaining.any((t) => t.walletId == w1.id), isFalse);
    });
  });

  group('CurrencyFormatter.formatCompactRupiah', () {
    test('formats zero, hundreds, thousands, millions, billions, and negatives accurately', () {
      expect(CurrencyFormatter.formatCompactRupiah(0), '0');
      expect(
        CurrencyFormatter.formatCompactRupiah(0, includePrefix: true),
        'Rp 0',
      );
      expect(CurrencyFormatter.formatCompactRupiah(750), '750');
      expect(CurrencyFormatter.formatCompactRupiah(1500), '1,5rb');
      expect(CurrencyFormatter.formatCompactRupiah(50000), '50rb');
      expect(CurrencyFormatter.formatCompactRupiah(1250000), '1,2jt');
      expect(
        CurrencyFormatter.formatCompactRupiah(2000000000, includePrefix: true),
        'Rp 2M',
      );
      expect(
        CurrencyFormatter.formatCompactRupiah(-250000, includePrefix: true),
        '-Rp 250rb',
      );
    });
  });

  group('FinanceCalculator - timeline diagram series', () {
    final timelineTxs = <TransactionModel>[
      // Minggu berjalan (Sen 2026-12-07 .. Min 2026-12-13), ref = 2026-12-09 (Rab)
      _tx(
        'd1',
        walletId: 'w1',
        txType: TransactionType.income,
        category: 'Gaji / Proyek',
        amount: 500000,
        txDate: '2026-12-07',
      ),
      _tx(
        'd2',
        walletId: 'w1',
        txType: TransactionType.expense,
        category: 'Makan & Minum',
        amount: 60000,
        txDate: '2026-12-07',
      ),
      _tx(
        'd3',
        walletId: 'w1',
        txType: TransactionType.expense,
        category: 'Transportasi',
        amount: 40000,
        txDate: '2026-12-09',
      ),
      // Transfer & soft-delete harus diabaikan
      _tx(
        'd-tr',
        walletId: 'w1',
        transferToWalletId: 'w2',
        txType: TransactionType.transfer,
        category: 'Transfer',
        amount: 900000,
        txDate: '2026-12-09',
      ),
      _tx(
        'd-del',
        walletId: 'w1',
        txType: TransactionType.expense,
        category: 'Hiburan',
        amount: 777777,
        txDate: '2026-12-08',
        deletedAt: '2026-12-08T10:00:00.000Z',
      ),
      // Minggu sebelumnya (Sen 2026-11-30 .. Min 2026-12-06)
      _tx(
        'w-prev',
        walletId: 'w1',
        txType: TransactionType.expense,
        category: 'Kost & Utilitas',
        amount: 800000,
        txDate: '2026-12-01',
      ),
      // Bulan lain di tahun 2026
      _tx(
        'm-jan',
        walletId: 'w1',
        txType: TransactionType.income,
        category: 'Uang Saku',
        amount: 1200000,
        txDate: '2026-01-15',
      ),
      // Tahun-tahun sebelumnya
      _tx(
        'y-2025',
        walletId: 'w1',
        txType: TransactionType.expense,
        category: 'Kuliah & Buku',
        amount: 350000,
        txDate: '2025-08-20',
      ),
      _tx(
        'y-2022',
        walletId: 'w1',
        txType: TransactionType.income,
        category: 'Gaji / Proyek',
        amount: 2000000,
        txDate: '2022-05-10',
      ),
    ];

    test('aggregates daily (Mon-Sun) series and supports periodOffset', () {
      final current = calc.calculateTimelineSeries(
        timelineTxs,
        timeline: FinanceTimeline.daily,
        referenceDateYmd: '2026-12-09',
      );
      expect(current.buckets.length, 7);
      expect(current.rangeStartYmd, '2026-12-07');
      expect(current.rangeEndYmd, '2026-12-13');
      expect(current.activeBucketIndex, 2); // Rabu 2026-12-09
      expect(current.totalIncome, 500000);
      expect(current.totalExpense, 100000);
      expect(current.totalNet, 400000);
      expect(current.buckets[0].income, 500000);
      expect(current.buckets[0].expense, 60000);
      expect(current.buckets[2].expense, 40000);
      expect(current.expenseByCategory, <String, int>{
        'Makan & Minum': 60000,
        'Transportasi': 40000,
      });

      final prevWeek = calc.calculateTimelineSeries(
        timelineTxs,
        timeline: FinanceTimeline.daily,
        referenceDateYmd: '2026-12-09',
        periodOffset: -1,
      );
      expect(prevWeek.rangeStartYmd, '2026-11-30');
      expect(prevWeek.rangeEndYmd, '2026-12-06');
      expect(prevWeek.activeBucketIndex, isNull);
      expect(prevWeek.totalExpense, 800000);
      expect(prevWeek.buckets[1].expense, 800000); // Sel 2026-12-01
    });

    test('aggregates weekly (6-week window) series', () {
      final weekly = calc.calculateTimelineSeries(
        timelineTxs,
        timeline: FinanceTimeline.weekly,
        referenceDateYmd: '2026-12-09',
      );
      expect(weekly.buckets.length, 6);
      expect(weekly.rangeStartYmd, '2026-11-02');
      expect(weekly.rangeEndYmd, '2026-12-13');
      expect(weekly.activeBucketIndex, 5);
      expect(weekly.totalIncome, 500000);
      expect(weekly.totalExpense, 900000);
      expect(weekly.buckets[4].expense, 800000); // 30 Nov - 6 Des
      expect(weekly.buckets[5].income, 500000); // 7 - 13 Des
    });

    test('aggregates monthly (Jan-Dec) series and previous year offset', () {
      final monthly = calc.calculateTimelineSeries(
        timelineTxs,
        timeline: FinanceTimeline.monthly,
        referenceDateYmd: '2026-12-09',
      );
      expect(monthly.buckets.length, 12);
      expect(monthly.periodTitle, 'Tahun 2026');
      expect(monthly.activeBucketIndex, 11); // Des
      expect(monthly.buckets[0].income, 1200000); // Jan
      expect(monthly.buckets[11].income, 500000); // Des
      expect(monthly.buckets[11].expense, 900000);
      expect(monthly.totalIncome, 1700000);
      expect(monthly.totalExpense, 900000);

      final prevYear = calc.calculateTimelineSeries(
        timelineTxs,
        timeline: FinanceTimeline.monthly,
        referenceDateYmd: '2026-12-09',
        periodOffset: -1,
      );
      expect(prevYear.periodTitle, 'Tahun 2025');
      expect(prevYear.totalExpense, 350000);
      expect(prevYear.buckets[7].expense, 350000); // Agu 2025
    });

    test('aggregates yearly (5-year window) series', () {
      final yearly = calc.calculateTimelineSeries(
        timelineTxs,
        timeline: FinanceTimeline.yearly,
        referenceDateYmd: '2026-12-09',
      );
      expect(yearly.buckets.length, 5);
      expect(yearly.periodTitle, '2022 – 2026');
      expect(yearly.activeBucketIndex, 4); // 2026
      expect(yearly.buckets[0].income, 2000000); // 2022
      expect(yearly.buckets[3].expense, 350000); // 2025
      expect(yearly.buckets[4].income, 1700000); // 2026
      expect(yearly.buckets[4].expense, 900000); // 2026
    });
  });
}
