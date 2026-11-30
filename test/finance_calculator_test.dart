import 'package:awaken/core/database/app_database.dart';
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
    });
  });
}
