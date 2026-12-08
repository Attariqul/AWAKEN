import 'package:awaken/core/theme/awaken_theme.dart';
import 'package:awaken/data/models/transaction_model.dart';
import 'package:awaken/domain/services/finance_calculator.dart';
import 'package:awaken/features/finance/finance_charts_section.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

TransactionModel _tx(
  String id, {
  required TransactionType txType,
  required String category,
  required int amount,
  required String txDate,
}) {
  return TransactionModel(
    id: id,
    walletId: 'w1',
    txType: txType,
    category: category,
    amount: amount,
    txDate: txDate,
    createdAt: '2026-12-01T00:00:00.000Z',
    updatedAt: '2026-12-01T00:00:00.000Z',
    updatedByDevice: 'dev-chart-test',
  );
}

void main() {
  const calc = FinanceCalculator();
  final sampleTransactions = <TransactionModel>[
    _tx(
      'tx-1',
      txType: TransactionType.income,
      category: 'Gaji / Proyek',
      amount: 1500000,
      txDate: '2026-12-07',
    ),
    _tx(
      'tx-2',
      txType: TransactionType.expense,
      category: 'Makan & Minum',
      amount: 120000,
      txDate: '2026-12-08',
    ),
    _tx(
      'tx-3',
      txType: TransactionType.expense,
      category: 'Transportasi',
      amount: 80000,
      txDate: '2026-12-02',
    ),
    _tx(
      'tx-4',
      txType: TransactionType.expense,
      category: 'Kuliah & Buku',
      amount: 350000,
      txDate: '2026-05-14',
    ),
    _tx(
      'tx-5',
      txType: TransactionType.income,
      category: 'Uang Saku',
      amount: 900000,
      txDate: '2025-11-10',
    ),
  ];

  Widget buildHarness({
    Key? key,
    required List<TransactionModel> transactions,
    Brightness brightness = Brightness.dark,
  }) {
    return MaterialApp(
      theme: AwakenTheme.build(brightness),
      home: Scaffold(
        body: SingleChildScrollView(
          padding: const EdgeInsets.all(16),
          child: FinanceChartsSection(
            key: key,
            transactions: transactions,
            calculator: calc,
            referenceDateYmd: '2026-12-09',
          ),
        ),
      ),
    );
  }

  testWidgets(
    'FinanceChartsSection switches Harian, Mingguan, Bulanan, Tahunan and period navigation cleanly',
    (WidgetTester tester) async {
      for (final size in const <Size>[Size(1280, 800), Size(360, 800)]) {
        tester.view.physicalSize = size;
        tester.view.devicePixelRatio = 1.0;

        await tester.pumpWidget(
          buildHarness(
            key: ValueKey<Size>(size),
            transactions: sampleTransactions,
          ),
        );
        await tester.pumpAndSettle();

        expect(tester.takeException(), isNull);
        expect(find.text('Diagram Arus Kas'), findsOneWidget);
        expect(find.text('Komposisi Pengeluaran'), findsOneWidget);

        // Default Harian
        expect(find.text('7–13 Des 2026'), findsOneWidget);
        expect(find.text('Makan & Minum'), findsOneWidget);

        // Mingguan
        await tester.tap(find.text('Mingguan'));
        await tester.pumpAndSettle();
        expect(find.text('2 Nov – 13 Des 2026'), findsOneWidget);
        expect(find.text('Transportasi'), findsOneWidget);

        // Bulanan
        await tester.tap(find.text('Bulanan'));
        await tester.pumpAndSettle();
        expect(find.text('Tahun 2026'), findsOneWidget);
        expect(find.text('Kuliah & Buku'), findsOneWidget);

        // Tahunan
        await tester.tap(find.text('Tahunan'));
        await tester.pumpAndSettle();
        expect(find.text('2022 – 2026'), findsOneWidget);
        expect(find.text('Rp 2.400.000'), findsWidgets);

        // Geser periode mundur lalu reset ke Kini
        await tester.tap(find.byTooltip('Periode Sebelumnya'));
        await tester.pumpAndSettle();
        expect(find.text('2017 – 2021'), findsOneWidget);
        expect(find.text('Kini'), findsOneWidget);

        await tester.tap(find.text('Kini'));
        await tester.pumpAndSettle();
        expect(find.text('2022 – 2026'), findsOneWidget);
        expect(find.text('Kini'), findsNothing);

        expect(tester.takeException(), isNull);
      }

      tester.view.resetPhysicalSize();
      tester.view.resetDevicePixelRatio();
    },
  );

  testWidgets(
    'FinanceChartsSection renders empty transaction state in light theme without errors',
    (WidgetTester tester) async {
      tester.view.physicalSize = const Size(390, 844);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      await tester.pumpWidget(
        buildHarness(
          transactions: const <TransactionModel>[],
          brightness: Brightness.light,
        ),
      );
      await tester.pumpAndSettle();

      expect(tester.takeException(), isNull);
      expect(
        find.text('Belum ada transaksi pada rentang ini'),
        findsOneWidget,
      );
      expect(
        find.textContaining('Belum ada pengeluaran tercatat'),
        findsOneWidget,
      );
    },
  );
}
