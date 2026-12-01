import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:path/path.dart' as p;
import 'package:path_provider/path_provider.dart';

import '../../core/providers/app_providers.dart';
import '../../core/theme/awaken_theme.dart';
import '../../core/utils/currency_formatter.dart';
import '../../core/utils/date_time_utils.dart';
import '../../core/widgets/awaken_ui.dart';
import '../../data/models/budget_model.dart';
import '../../data/models/transaction_model.dart';
import '../../data/models/wallet_model.dart';
import '../../domain/services/finance_calculator.dart';

/// Modul Manajemen Keuangan Pribadi (Dompet, Transaksi, Anggaran, Rincian Kategori & Ekspor CSV).
class FinanceScreen extends ConsumerStatefulWidget {
  const FinanceScreen({super.key});

  @override
  ConsumerState<FinanceScreen> createState() => _FinanceScreenState();
}

class _FinanceScreenState extends ConsumerState<FinanceScreen> {
  int _selectedSection = 0; // 0: Dompet & Ringkasan, 1: Transaksi, 2: Anggaran

  static const List<String> _defaultCategories = <String>[
    'Makan & Minum',
    'Transportasi',
    'Kost & Utilitas',
    'Kuliah & Buku',
    'Hiburan',
    'Uang Saku',
    'Gaji / Proyek',
    'Tabungan',
    'Lainnya',
  ];

  @override
  Widget build(BuildContext context) {
    final walletsAsync = ref.watch(walletsProvider);
    final allWalletsAsync = ref.watch(allWalletsProvider);
    final transactionsAsync = ref.watch(transactionsProvider);
    final budgetsAsync = ref.watch(budgetsProvider);
    final calculator = ref.watch(financeCalculatorProvider);

    final wallets = walletsAsync.valueOrNull ?? const <WalletModel>[];
    final allWallets = allWalletsAsync.valueOrNull ?? wallets;
    final transactions =
        transactionsAsync.valueOrNull ?? const <TransactionModel>[];
    final budgets = budgetsAsync.valueOrNull ?? const <BudgetModel>[];

    final todayYmd = DateTimeUtils.todayLocalYmd();
    final balances = calculator.calculateAllWalletBalances(
      allWallets,
      transactions,
    );
    final cashFlow = calculator.calculateCashFlowSummary(
      wallets,
      transactions,
      referenceDateYmd: todayYmd,
    );

    return Scaffold(
      appBar: AppBar(
        title: const Text('Keuangan'),
        actions: <Widget>[
          IconButton(
            tooltip: 'Ekspor CSV Transaksi',
            icon: const Icon(Icons.download_rounded),
            onPressed: () => _exportCsv(allWallets, transactions),
          ),
          const SizedBox(width: 8),
        ],
      ),
      floatingActionButton: FloatingActionButton.extended(
        onPressed: () {
          if (_selectedSection == 0) {
            _showWalletDialog(context);
          } else if (_selectedSection == 1) {
            _showTransactionDialog(context, wallets);
          } else {
            _showBudgetDialog(context);
          }
        },
        icon: const Icon(Icons.add_rounded),
        label: Text(
          _selectedSection == 0
              ? 'Tambah Dompet'
              : _selectedSection == 1
                  ? 'Tambah Transaksi'
                  : 'Tambah Anggaran',
        ),
      ),
      body: Column(
        children: <Widget>[
          AwakenPageBody(
            child: Padding(
              padding: const EdgeInsets.only(top: 4, bottom: 12),
              child: SizedBox(
                width: double.infinity,
                child: SegmentedButton<int>(
                  segments: const <ButtonSegment<int>>[
                    ButtonSegment<int>(
                      value: 0,
                      label: Text('Dompet & Ringkasan'),
                      icon: Icon(Icons.account_balance_wallet_outlined),
                    ),
                    ButtonSegment<int>(
                      value: 1,
                      label: Text('Transaksi'),
                      icon: Icon(Icons.swap_vert_rounded),
                    ),
                    ButtonSegment<int>(
                      value: 2,
                      label: Text('Anggaran'),
                      icon: Icon(Icons.pie_chart_outline_rounded),
                    ),
                  ],
                  selected: <int>{_selectedSection},
                  onSelectionChanged: (selection) {
                    setState(() => _selectedSection = selection.first);
                  },
                ),
              ),
            ),
          ),
          Expanded(
            child: RefreshIndicator(
              onRefresh: () async => invalidateAllData(ref),
              child: _selectedSection == 0
                  ? _buildWalletsAndSummaryTab(
                      context: context,
                      wallets: wallets,
                      balances: balances,
                      cashFlow: cashFlow,
                      allWallets: allWallets,
                      transactions: transactions,
                    )
                  : _selectedSection == 1
                      ? _buildTransactionsTab(
                          context: context,
                          wallets: allWallets,
                          transactions: transactions,
                        )
                      : _buildBudgetsTab(
                          context: context,
                          budgets: budgets,
                          transactions: transactions,
                          calculator: calculator,
                        ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildWalletsAndSummaryTab({
    required BuildContext context,
    required List<WalletModel> wallets,
    required Map<String, int> balances,
    required CashFlowSummary cashFlow,
    required List<WalletModel> allWallets,
    required List<TransactionModel> transactions,
  }) {
    final t = context.tokens;
    final sortedCategories = cashFlow.expenseByCategory.entries.toList()
      ..sort((a, b) => b.value.compareTo(a.value));
    final maxCategoryAmount =
        sortedCategories.isEmpty ? 1 : sortedCategories.first.value;

    return ListView(
      padding: const EdgeInsets.only(top: 4, bottom: 96),
      children: <Widget>[
        AwakenPageBody(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              AwakenHeroCard(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    SizedBox(
                      width: double.infinity,
                      child: Wrap(
                        spacing: 8,
                        runSpacing: 8,
                        alignment: WrapAlignment.spaceBetween,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: <Widget>[
                          Text(
                            'Total Saldo Aktif',
                            style: TextStyle(
                              color: Colors.white.withValues(alpha: 0.85),
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                          OutlinedButton.icon(
                            style: OutlinedButton.styleFrom(
                              foregroundColor: Colors.white,
                              side: BorderSide(
                                color: Colors.white.withValues(alpha: 0.35),
                              ),
                            ),
                            onPressed: () => _exportCsv(allWallets, transactions),
                            icon: const Icon(
                              Icons.file_download_outlined,
                              size: 18,
                            ),
                            label: const Text('Ekspor CSV'),
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 6),
                    Text(
                      CurrencyFormatter.formatRupiah(cashFlow.totalBalance),
                      style: AwakenTheme.tabular(
                        Theme.of(context).textTheme.headlineMedium?.copyWith(
                              fontWeight: FontWeight.w900,
                              color: Colors.white,
                              fontSize: 30,
                            ),
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(height: AwakenSpace.md),
              LayoutBuilder(
                builder: (context, constraints) {
                  final metrics = <Widget>[
                    AwakenMetricTile(
                      label: 'Pemasukan',
                      icon: Icons.arrow_downward_rounded,
                      value: CurrencyFormatter.formatRupiah(
                        cashFlow.monthlyIncome,
                      ),
                      valueColor: t.accent,
                    ),
                    AwakenMetricTile(
                      label: 'Pengeluaran',
                      icon: Icons.arrow_upward_rounded,
                      value: CurrencyFormatter.formatRupiah(
                        cashFlow.monthlyExpense,
                      ),
                      valueColor: t.danger,
                    ),
                    AwakenMetricTile(
                      label: 'Arus Bersih',
                      icon: Icons.trending_up_rounded,
                      value: CurrencyFormatter.formatRupiah(
                        cashFlow.netCashFlow,
                        showSign: true,
                      ),
                      valueColor: t.primary,
                    ),
                  ];
                  if (constraints.maxWidth >= 560) {
                    return Row(
                      children: <Widget>[
                        Expanded(child: metrics[0]),
                        const SizedBox(width: AwakenSpace.md),
                        Expanded(child: metrics[1]),
                        const SizedBox(width: AwakenSpace.md),
                        Expanded(child: metrics[2]),
                      ],
                    );
                  }
                  return Column(
                    children: <Widget>[
                      metrics[0],
                      const SizedBox(height: AwakenSpace.sm),
                      metrics[1],
                      const SizedBox(height: AwakenSpace.sm),
                      metrics[2],
                    ],
                  );
                },
              ),
              const SizedBox(height: AwakenSpace.xl),

              AwakenSectionHeader(
                icon: Icons.account_balance_wallet_rounded,
                iconColor: t.primary,
                title: 'Daftar Dompet',
                subtitle: '${wallets.length} dompet aktif',
              ),
              const SizedBox(height: AwakenSpace.md),

              if (wallets.isEmpty)
                AwakenEmptyState(
                  icon: Icons.account_balance_wallet_outlined,
                  title: 'Belum Ada Dompet',
                  description:
                      'Tambahkan dompet tunai, rekening bank, e-wallet, atau tabungan pertama Anda.',
                  action: FilledButton.icon(
                    onPressed: () => _showWalletDialog(context),
                    icon: const Icon(Icons.add_rounded),
                    label: const Text('Tambah Dompet'),
                  ),
                )
              else
                ...wallets.map((wallet) {
                  final balance = balances[wallet.id] ?? wallet.initialBalance;
                  return Padding(
                    padding: const EdgeInsets.only(bottom: AwakenSpace.sm),
                    child: AwakenSurfaceCard(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 16,
                        vertical: 12,
                      ),
                      child: Row(
                        children: <Widget>[
                          Container(
                            width: 42,
                            height: 42,
                            decoration: BoxDecoration(
                              color: t.primarySoft,
                              borderRadius: BorderRadius.circular(12),
                            ),
                            child: Icon(
                              _walletIcon(wallet.type),
                              color: t.isDark ? t.textPrimary : t.primary,
                            ),
                          ),
                          const SizedBox(width: 14),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: <Widget>[
                                Text(
                                  wallet.name,
                                  style: const TextStyle(
                                    fontWeight: FontWeight.w700,
                                    fontSize: 15,
                                  ),
                                ),
                                const SizedBox(height: 2),
                                Text(
                                  '${wallet.type.label} · Awal ${CurrencyFormatter.formatRupiah(wallet.initialBalance)}',
                                  style: Theme.of(context).textTheme.bodySmall,
                                ),
                              ],
                            ),
                          ),
                          Text(
                            CurrencyFormatter.formatRupiah(balance),
                            style: AwakenTheme.tabular(
                              Theme.of(context).textTheme.titleSmall?.copyWith(
                                    fontWeight: FontWeight.w800,
                                    color: balance < 0 ? t.danger : t.textPrimary,
                                  ),
                            ),
                          ),
                          PopupMenuButton<String>(
                            onSelected: (action) async {
                              if (action == 'edit') {
                                await _showWalletDialog(
                                  context,
                                  existing: wallet,
                                );
                              } else if (action == 'archive') {
                                await ref
                                    .read(financeRepositoryProvider)
                                    .updateWallet(
                                      wallet.copyWith(isArchived: true),
                                    );
                                invalidateAllData(ref);
                              } else if (action == 'delete') {
                                await ref
                                    .read(financeRepositoryProvider)
                                    .softDeleteWallet(wallet.id);
                                invalidateAllData(ref);
                              }
                            },
                            itemBuilder: (context) =>
                                const <PopupMenuEntry<String>>[
                              PopupMenuItem<String>(
                                value: 'edit',
                                child: Text('Edit Dompet'),
                              ),
                              PopupMenuItem<String>(
                                value: 'archive',
                                child: Text('Arsipkan'),
                              ),
                              PopupMenuItem<String>(
                                value: 'delete',
                                child: Text('Hapus'),
                              ),
                            ],
                          ),
                        ],
                      ),
                    ),
                  );
                }),

              const SizedBox(height: AwakenSpace.xl),

              AwakenSurfaceCard(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    AwakenSectionHeader(
                      icon: Icons.bar_chart_rounded,
                      iconColor: t.accent,
                      title: 'Pengeluaran per Kategori (Bulan Ini)',
                      subtitle: sortedCategories.isEmpty
                          ? 'Belum ada catatan pengeluaran bulan ini'
                          : '${sortedCategories.length} kategori tercatat',
                    ),
                    const SizedBox(height: AwakenSpace.md),
                    if (sortedCategories.isEmpty)
                      Text(
                        'Belum ada pengeluaran bulan ini.',
                        style: Theme.of(context).textTheme.bodySmall,
                      )
                    else
                      ...sortedCategories.map((entry) {
                        final ratio = maxCategoryAmount == 0
                            ? 0.0
                            : (entry.value / maxCategoryAmount).clamp(0.0, 1.0);
                        return Padding(
                          padding: const EdgeInsets.only(bottom: 12),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: <Widget>[
                              Row(
                                children: <Widget>[
                                  Expanded(
                                    child: Text(
                                      entry.key,
                                      style: const TextStyle(
                                        fontWeight: FontWeight.w600,
                                      ),
                                    ),
                                  ),
                                  Text(
                                    CurrencyFormatter.formatRupiah(entry.value),
                                    style: AwakenTheme.tabular(
                                      const TextStyle(
                                        fontWeight: FontWeight.w700,
                                      ),
                                    ),
                                  ),
                                ],
                              ),
                              const SizedBox(height: 6),
                              ClipRRect(
                                borderRadius: BorderRadius.circular(999),
                                child: LinearProgressIndicator(
                                  value: ratio,
                                  minHeight: 8,
                                  backgroundColor: t.surfaceSubtle,
                                  color: t.primary,
                                ),
                              ),
                            ],
                          ),
                        );
                      }),
                  ],
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }

  Widget _buildTransactionsTab({
    required BuildContext context,
    required List<WalletModel> wallets,
    required List<TransactionModel> transactions,
  }) {
    final t = context.tokens;
    final walletNameById = <String, String>{
      for (final w in wallets) w.id: w.name,
    };

    if (transactions.isEmpty) {
      return ListView(
        padding: const EdgeInsets.only(top: 12, bottom: 96),
        children: <Widget>[
          AwakenPageBody(
            child: AwakenEmptyState(
              icon: Icons.receipt_long_rounded,
              title: 'Belum Ada Transaksi',
              description:
                  'Tekan tombol "+ Tambah Transaksi" untuk mencatat pemasukan, pengeluaran, atau transfer antardompet.',
            ),
          ),
        ],
      );
    }

    return ListView.builder(
      padding: const EdgeInsets.only(top: 4, bottom: 96),
      itemCount: transactions.length,
      itemBuilder: (context, index) {
        final tx = transactions[index];
        final color = _txColor(t, tx.txType);
        final icon = _txIcon(tx.txType);
        final fromName = walletNameById[tx.walletId] ?? 'Dompet';
        final toName = tx.transferToWalletId != null
            ? (walletNameById[tx.transferToWalletId] ?? 'Dompet Tujuan')
            : null;

        final amountPrefix = switch (tx.txType) {
          TransactionType.income => '+',
          TransactionType.expense => '-',
          TransactionType.transfer => '',
        };

        return AwakenPageBody(
          child: Padding(
            padding: const EdgeInsets.only(bottom: AwakenSpace.sm),
            child: AwakenSurfaceCard(
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
              child: Row(
                children: <Widget>[
                  Container(
                    width: 40,
                    height: 40,
                    decoration: BoxDecoration(
                      color: color.withValues(alpha: 0.14),
                      borderRadius: BorderRadius.circular(10),
                    ),
                    child: Icon(icon, color: color, size: 20),
                  ),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: <Widget>[
                        Text(
                          tx.category,
                          style: const TextStyle(fontWeight: FontWeight.w700),
                        ),
                        const SizedBox(height: 2),
                        Text(
                          toName != null
                              ? '$fromName → $toName · ${tx.txDate}${tx.note.isNotEmpty ? ' · ${tx.note}' : ''}'
                              : '$fromName · ${tx.txDate}${tx.note.isNotEmpty ? ' · ${tx.note}' : ''}',
                          style: Theme.of(context).textTheme.bodySmall,
                        ),
                      ],
                    ),
                  ),
                  const SizedBox(width: 8),
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.end,
                    children: <Widget>[
                      Text(
                        '$amountPrefix${CurrencyFormatter.formatRupiah(tx.amount)}',
                        style: AwakenTheme.tabular(
                          TextStyle(
                            fontWeight: FontWeight.w800,
                            color: color,
                          ),
                        ),
                      ),
                      Text(
                        tx.txType.label,
                        style: Theme.of(context).textTheme.bodySmall,
                      ),
                    ],
                  ),
                  IconButton(
                    tooltip: 'Hapus Transaksi',
                    icon: const Icon(Icons.delete_outline_rounded, size: 20),
                    onPressed: () async {
                      await ref
                          .read(financeRepositoryProvider)
                          .softDeleteTransaction(tx.id);
                      invalidateAllData(ref);
                    },
                  ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }

  Widget _buildBudgetsTab({
    required BuildContext context,
    required List<BudgetModel> budgets,
    required List<TransactionModel> transactions,
    required FinanceCalculator calculator,
  }) {
    final t = context.tokens;
    if (budgets.isEmpty) {
      return ListView(
        padding: const EdgeInsets.only(top: 12, bottom: 96),
        children: <Widget>[
          AwakenPageBody(
            child: AwakenEmptyState(
              icon: Icons.pie_chart_outline_rounded,
              title: 'Belum Ada Anggaran',
              description:
                  'Tambahkan batas anggaran mingguan atau bulanan per kategori untuk memantau pengeluaran.',
            ),
          ),
        ],
      );
    }

    final todayYmd = DateTimeUtils.todayLocalYmd();
    return ListView.builder(
      padding: const EdgeInsets.only(top: 4, bottom: 96),
      itemCount: budgets.length,
      itemBuilder: (context, index) {
        final budget = budgets[index];
        final progress = calculator.calculateBudgetProgress(
          budget,
          transactions,
          referenceDateYmd: todayYmd,
        );
        final (label, color, icon) = switch (progress.health) {
          BudgetHealth.safe => ('Aman', t.accent, Icons.check_circle_rounded),
          BudgetHealth.warning =>
            ('Waspada', t.warning, Icons.warning_amber_rounded),
          BudgetHealth.exceeded =>
            ('Melebihi', t.danger, Icons.error_outline_rounded),
        };
        final pct = (progress.ratio * 100).round();

        return AwakenPageBody(
          child: Padding(
            padding: const EdgeInsets.only(bottom: AwakenSpace.md),
            child: AwakenSurfaceCard(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  Row(
                    children: <Widget>[
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: <Widget>[
                            Text(
                              budget.category,
                              style: Theme.of(context)
                                  .textTheme
                                  .titleMedium
                                  ?.copyWith(fontWeight: FontWeight.w700),
                            ),
                            Text(
                              '${budget.periodType.label} · ${progress.periodStart} s/d ${progress.periodEnd}',
                              style: Theme.of(context).textTheme.bodySmall,
                            ),
                          ],
                        ),
                      ),
                      AwakenStatusBadge(
                        compact: true,
                        label: '$label ($pct%)',
                        icon: icon,
                        color: color,
                      ),
                      IconButton(
                        tooltip: 'Hapus Anggaran',
                        icon: const Icon(Icons.delete_outline_rounded, size: 20),
                        onPressed: () async {
                          await ref
                              .read(financeRepositoryProvider)
                              .softDeleteBudget(budget.id);
                          invalidateAllData(ref);
                        },
                      ),
                    ],
                  ),
                  const SizedBox(height: 12),
                  ClipRRect(
                    borderRadius: BorderRadius.circular(999),
                    child: LinearProgressIndicator(
                      value: progress.ratio.clamp(0.0, 1.0),
                      minHeight: 10,
                      backgroundColor: t.surfaceSubtle,
                      color: color,
                    ),
                  ),
                  const SizedBox(height: 10),
                  Row(
                    mainAxisAlignment: MainAxisAlignment.spaceBetween,
                    children: <Widget>[
                      Text(
                        'Terpakai: ${CurrencyFormatter.formatRupiah(progress.spent)}',
                        style: AwakenTheme.tabular(
                          Theme.of(context).textTheme.bodySmall,
                        ),
                      ),
                      Text(
                        'Batas: ${CurrencyFormatter.formatRupiah(progress.limit)}',
                        style: AwakenTheme.tabular(
                          const TextStyle(fontWeight: FontWeight.w700),
                        ),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }

  Future<void> _showWalletDialog(
    BuildContext context, {
    WalletModel? existing,
  }) async {
    final nameCtrl = TextEditingController(text: existing?.name ?? '');
    final balanceCtrl = TextEditingController(
      text: (existing?.initialBalance ?? 0).toString(),
    );
    var selectedType = existing?.type ?? WalletType.cash;
    String? errorText;

    await showDialog<void>(
      context: context,
      builder: (dialogContext) {
        return StatefulBuilder(
          builder: (context, setLocalState) {
            return AlertDialog(
              title: Text(existing == null ? 'Tambah Dompet' : 'Edit Dompet'),
              content: SingleChildScrollView(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    TextField(
                      controller: nameCtrl,
                      decoration: const InputDecoration(
                        labelText: 'Nama Dompet',
                        hintText: 'Contoh: Tunai, GoPay, BCA',
                      ),
                    ),
                    const SizedBox(height: 12),
                    DropdownButtonFormField<WalletType>(
                      initialValue: selectedType,
                      decoration: const InputDecoration(labelText: 'Jenis Dompet'),
                      items: WalletType.values
                          .map(
                            (t) => DropdownMenuItem<WalletType>(
                              value: t,
                              child: Text(t.label),
                            ),
                          )
                          .toList(),
                      onChanged: (v) {
                        if (v != null) setLocalState(() => selectedType = v);
                      },
                    ),
                    const SizedBox(height: 12),
                    TextField(
                      controller: balanceCtrl,
                      keyboardType: TextInputType.number,
                      decoration: const InputDecoration(
                        labelText: 'Saldo Awal (Rp)',
                      ),
                    ),
                    if (errorText != null) ...<Widget>[
                      const SizedBox(height: 8),
                      Text(
                        errorText!,
                        style: TextStyle(color: context.tokens.danger),
                      ),
                    ],
                  ],
                ),
              ),
              actions: <Widget>[
                TextButton(
                  onPressed: () => Navigator.of(dialogContext).pop(),
                  child: const Text('Batal'),
                ),
                FilledButton(
                  onPressed: () async {
                    final name = nameCtrl.text.trim();
                    final initial = int.tryParse(balanceCtrl.text.trim());
                    if (name.isEmpty) {
                      setLocalState(() => errorText = 'Nama dompet wajib diisi.');
                      return;
                    }
                    if (initial == null) {
                      setLocalState(
                        () => errorText = 'Saldo awal harus berupa angka bulat.',
                      );
                      return;
                    }
                    final repo = ref.read(financeRepositoryProvider);
                    if (existing == null) {
                      await repo.createWallet(
                        name: name,
                        type: selectedType,
                        initialBalance: initial,
                      );
                    } else {
                      await repo.updateWallet(
                        existing.copyWith(
                          name: name,
                          type: selectedType,
                          initialBalance: initial,
                        ),
                      );
                    }
                    invalidateAllData(ref);
                    if (dialogContext.mounted) {
                      Navigator.of(dialogContext).pop();
                    }
                  },
                  child: const Text('Simpan'),
                ),
              ],
            );
          },
        );
      },
    );
  }

  Future<void> _showTransactionDialog(
    BuildContext context,
    List<WalletModel> wallets,
  ) async {
    if (wallets.isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          content: Text(
            'Buat minimal 1 dompet terlebih dahulu sebelum mencatat transaksi.',
          ),
        ),
      );
      return;
    }

    var txType = TransactionType.expense;
    var walletId = wallets.first.id;
    String? transferToId = wallets.length > 1 ? wallets[1].id : null;
    final categoryCtrl = TextEditingController(text: _defaultCategories.first);
    final amountCtrl = TextEditingController();
    final dateCtrl = TextEditingController(text: DateTimeUtils.todayLocalYmd());
    final noteCtrl = TextEditingController();
    String? errorText;

    await showDialog<void>(
      context: context,
      builder: (dialogContext) {
        return StatefulBuilder(
          builder: (context, setLocalState) {
            return AlertDialog(
              title: const Text('Tambah Transaksi'),
              content: SingleChildScrollView(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    SegmentedButton<TransactionType>(
                      segments: const <ButtonSegment<TransactionType>>[
                        ButtonSegment<TransactionType>(
                          value: TransactionType.expense,
                          label: Text('Keluar'),
                        ),
                        ButtonSegment<TransactionType>(
                          value: TransactionType.income,
                          label: Text('Masuk'),
                        ),
                        ButtonSegment<TransactionType>(
                          value: TransactionType.transfer,
                          label: Text('Transfer'),
                        ),
                      ],
                      selected: <TransactionType>{txType},
                      onSelectionChanged: (sel) {
                        setLocalState(() {
                          txType = sel.first;
                          if (txType == TransactionType.transfer &&
                              categoryCtrl.text == _defaultCategories.first) {
                            categoryCtrl.text = 'Transfer';
                          }
                        });
                      },
                    ),
                    const SizedBox(height: 12),
                    DropdownButtonFormField<String>(
                      initialValue: walletId,
                      decoration: InputDecoration(
                        labelText: txType == TransactionType.transfer
                            ? 'Dompet Sumber'
                            : 'Dompet',
                      ),
                      items: wallets
                          .map(
                            (w) => DropdownMenuItem<String>(
                              value: w.id,
                              child: Text(w.name),
                            ),
                          )
                          .toList(),
                      onChanged: (v) {
                        if (v != null) setLocalState(() => walletId = v);
                      },
                    ),
                    if (txType == TransactionType.transfer) ...<Widget>[
                      const SizedBox(height: 12),
                      DropdownButtonFormField<String>(
                        initialValue: transferToId,
                        decoration: const InputDecoration(
                          labelText: 'Dompet Tujuan',
                        ),
                        items: wallets
                            .map(
                              (w) => DropdownMenuItem<String>(
                                value: w.id,
                                child: Text(w.name),
                              ),
                            )
                            .toList(),
                        onChanged: (v) {
                          setLocalState(() => transferToId = v);
                        },
                      ),
                    ],
                    const SizedBox(height: 12),
                    TextField(
                      controller: categoryCtrl,
                      decoration: const InputDecoration(labelText: 'Kategori'),
                    ),
                    const SizedBox(height: 12),
                    TextField(
                      controller: amountCtrl,
                      keyboardType: TextInputType.number,
                      decoration: const InputDecoration(
                        labelText: 'Nominal (Rp)',
                        hintText: 'Harus > 0',
                      ),
                    ),
                    const SizedBox(height: 12),
                    TextField(
                      controller: dateCtrl,
                      decoration: const InputDecoration(
                        labelText: 'Tanggal (YYYY-MM-DD)',
                      ),
                    ),
                    const SizedBox(height: 12),
                    TextField(
                      controller: noteCtrl,
                      decoration: const InputDecoration(
                        labelText: 'Catatan (opsional)',
                      ),
                    ),
                    if (errorText != null) ...<Widget>[
                      const SizedBox(height: 8),
                      Text(
                        errorText!,
                        style: TextStyle(color: context.tokens.danger),
                      ),
                    ],
                  ],
                ),
              ),
              actions: <Widget>[
                TextButton(
                  onPressed: () => Navigator.of(dialogContext).pop(),
                  child: const Text('Batal'),
                ),
                FilledButton(
                  onPressed: () async {
                    final amount = int.tryParse(amountCtrl.text.trim()) ?? 0;
                    final category = categoryCtrl.text.trim();
                    final txDate = dateCtrl.text.trim();

                    if (amount <= 0) {
                      setLocalState(
                        () => errorText = 'Nominal harus lebih dari 0.',
                      );
                      return;
                    }
                    if (category.isEmpty) {
                      setLocalState(() => errorText = 'Kategori wajib diisi.');
                      return;
                    }
                    if (!DateTimeUtils.isValidDateYmd(txDate)) {
                      setLocalState(
                        () => errorText = 'Format tanggal harus YYYY-MM-DD.',
                      );
                      return;
                    }
                    if (txType == TransactionType.transfer) {
                      if (transferToId == null || transferToId == walletId) {
                        setLocalState(
                          () => errorText =
                              'Transfer memerlukan dompet tujuan yang berbeda dari dompet sumber.',
                        );
                        return;
                      }
                    }

                    try {
                      await ref
                          .read(financeRepositoryProvider)
                          .createTransaction(
                            walletId: walletId,
                            transferToWalletId:
                                txType == TransactionType.transfer
                                    ? transferToId
                                    : null,
                            txType: txType,
                            category: category,
                            amount: amount,
                            txDate: txDate,
                            note: noteCtrl.text.trim(),
                          );
                      invalidateAllData(ref);
                      if (dialogContext.mounted) {
                        Navigator.of(dialogContext).pop();
                      }
                    } catch (e) {
                      setLocalState(() => errorText = '$e');
                    }
                  },
                  child: const Text('Simpan'),
                ),
              ],
            );
          },
        );
      },
    );
  }

  Future<void> _showBudgetDialog(BuildContext context) async {
    final categoryCtrl = TextEditingController(text: _defaultCategories.first);
    final limitCtrl = TextEditingController(text: '500000');
    var period = BudgetPeriod.monthly;
    String? errorText;

    await showDialog<void>(
      context: context,
      builder: (dialogContext) {
        return StatefulBuilder(
          builder: (context, setLocalState) {
            return AlertDialog(
              title: const Text('Tambah Anggaran'),
              content: SingleChildScrollView(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    TextField(
                      controller: categoryCtrl,
                      decoration: const InputDecoration(labelText: 'Kategori'),
                    ),
                    const SizedBox(height: 12),
                    DropdownButtonFormField<BudgetPeriod>(
                      initialValue: period,
                      decoration: const InputDecoration(labelText: 'Periode'),
                      items: BudgetPeriod.values
                          .map(
                            (p) => DropdownMenuItem<BudgetPeriod>(
                              value: p,
                              child: Text(p.label),
                            ),
                          )
                          .toList(),
                      onChanged: (v) {
                        if (v != null) setLocalState(() => period = v);
                      },
                    ),
                    const SizedBox(height: 12),
                    TextField(
                      controller: limitCtrl,
                      keyboardType: TextInputType.number,
                      decoration: const InputDecoration(
                        labelText: 'Batas Anggaran (Rp)',
                      ),
                    ),
                    if (errorText != null) ...<Widget>[
                      const SizedBox(height: 8),
                      Text(
                        errorText!,
                        style: TextStyle(color: context.tokens.danger),
                      ),
                    ],
                  ],
                ),
              ),
              actions: <Widget>[
                TextButton(
                  onPressed: () => Navigator.of(dialogContext).pop(),
                  child: const Text('Batal'),
                ),
                FilledButton(
                  onPressed: () async {
                    final category = categoryCtrl.text.trim();
                    final limit = int.tryParse(limitCtrl.text.trim()) ?? 0;
                    if (category.isEmpty) {
                      setLocalState(() => errorText = 'Kategori wajib diisi.');
                      return;
                    }
                    if (limit <= 0) {
                      setLocalState(
                        () => errorText = 'Batas anggaran harus > 0.',
                      );
                      return;
                    }
                    await ref.read(financeRepositoryProvider).createBudget(
                          category: category,
                          periodType: period,
                          limitAmount: limit,
                        );
                    invalidateAllData(ref);
                    if (dialogContext.mounted) {
                      Navigator.of(dialogContext).pop();
                    }
                  },
                  child: const Text('Simpan'),
                ),
              ],
            );
          },
        );
      },
    );
  }

  Future<void> _exportCsv(
    List<WalletModel> wallets,
    List<TransactionModel> transactions,
  ) async {
    try {
      final csv = ref.read(financeRepositoryProvider).exportTransactionsCsv(
            wallets: wallets,
            transactions: transactions,
          );
      final dir = await getApplicationDocumentsDirectory();
      final stamp = DateTime.now()
          .toIso8601String()
          .replaceAll(':', '-')
          .split('.')
          .first;
      final filePath = p.join(dir.path, 'awaken_transaksi_$stamp.csv');
      await File(filePath).writeAsString(csv);
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text('CSV berhasil diekspor ke:\n$filePath'),
          duration: const Duration(seconds: 5),
        ),
      );
    } catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text('Gagal mengekspor CSV: $e')),
      );
    }
  }

  static IconData _walletIcon(WalletType type) {
    return switch (type) {
      WalletType.cash => Icons.payments_outlined,
      WalletType.ewallet => Icons.phone_android_rounded,
      WalletType.bank => Icons.account_balance_rounded,
      WalletType.savings => Icons.savings_outlined,
    };
  }

  static Color _txColor(AwakenTokens t, TransactionType type) {
    return switch (type) {
      TransactionType.income => t.accent,
      TransactionType.expense => t.danger,
      TransactionType.transfer => t.primary,
    };
  }

  static IconData _txIcon(TransactionType type) {
    return switch (type) {
      TransactionType.income => Icons.arrow_downward_rounded,
      TransactionType.expense => Icons.arrow_upward_rounded,
      TransactionType.transfer => Icons.swap_horiz_rounded,
    };
  }
}
