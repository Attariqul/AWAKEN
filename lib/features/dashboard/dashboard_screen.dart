import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../core/constants/app_constants.dart';
import '../../core/providers/app_providers.dart';
import '../../core/theme/awaken_theme.dart';
import '../../core/utils/currency_formatter.dart';
import '../../core/utils/date_time_utils.dart';
import '../../core/widgets/awaken_ui.dart';
import '../../data/models/ai_token_models.dart';
import '../../data/models/alarm_model.dart';
import '../../data/models/habit_log_model.dart';
import '../../data/models/habit_model.dart';
import '../../data/models/schedule_item_model.dart';
import '../../data/models/screen_time_models.dart';
import '../../data/models/transaction_model.dart';
import '../../data/models/wallet_model.dart';
import '../../domain/services/alarm_scheduler.dart';
import '../../domain/services/finance_calculator.dart';
import '../../domain/services/streak_engine.dart';
import '../ai_tokens/ai_tokens_screen.dart';
import '../alarms/excel_import_dialog.dart';
import 'screen_time_chart_card.dart';

/// Halaman utama Dashboard AWAKEN: Bento grid saldo, jadwal hari ini, alarm terdekat, dan habit.
class DashboardScreen extends ConsumerWidget {
  const DashboardScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final walletsAsync = ref.watch(walletsProvider);
    final transactionsAsync = ref.watch(transactionsProvider);
    final habitsAsync = ref.watch(habitsProvider);
    final habitLogsAsync = ref.watch(habitLogsProvider);
    final alarmsAsync = ref.watch(alarmsProvider);
    final scheduleAsync = ref.watch(scheduleItemsProvider);
    final quietHoursAsync = ref.watch(quietHoursProvider);
    final aiAccountsAsync = ref.watch(aiAccountsProvider);
    final screenTimeAsync = ref.watch(screenTimeSummaryProvider);

    final calculator = ref.watch(financeCalculatorProvider);
    final streakEngine = ref.watch(streakEngineProvider);

    final hostActive = ref.watch(syncHostActiveProvider);
    final wsPeerId = ref.watch(connectedWsPeerIdProvider);
    final themeMode = ref.watch(themeModeProvider);

    final isDark = themeMode == ThemeMode.dark ||
        (themeMode == ThemeMode.system &&
            MediaQuery.platformBrightnessOf(context) == Brightness.dark);

    final t = context.tokens;
    final todayYmd = DateTimeUtils.todayLocalYmd();
    final now = DateTime.now();
    final lanStatus = _resolveLanStatus(
      tokens: t,
      hostActive: hostActive,
      wsPeerId: wsPeerId,
    );

    return Scaffold(
      appBar: AppBar(
        title: Row(
          children: <Widget>[
            const AwakenMark(size: 34),
            const SizedBox(width: 10),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  const Text(AppConstants.appName),
                  Text(
                    _formatIndonesianDate(now),
                    style: TextStyle(
                      fontSize: 11.5,
                      fontWeight: FontWeight.w500,
                      color: t.textMuted,
                    ),
                  ),
                ],
              ),
            ),
          ],
        ),
        actions: <Widget>[
          Padding(
            padding: const EdgeInsets.only(right: 6),
            child: Semantics(
              button: true,
              label: 'Status sinkronisasi LAN: ${lanStatus.label}',
              child: Tooltip(
                message: 'Buka pengaturan Sync LAN',
                child: InkWell(
                  borderRadius: BorderRadius.circular(999),
                  onTap: () => context.go('/sync'),
                  child: AwakenStatusBadge(
                    label: lanStatus.label,
                    icon: lanStatus.icon,
                    color: lanStatus.color,
                  ),
                ),
              ),
            ),
          ),
          IconButton(
            tooltip: 'AI Token & Kuota',
            icon: const Icon(Icons.memory_rounded),
            onPressed: () => context.push('/ai-tokens'),
          ),
          IconButton(
            tooltip: isDark ? 'Ganti ke Mode Terang' : 'Ganti ke Mode Gelap',
            icon: Icon(
              isDark ? Icons.light_mode_rounded : Icons.dark_mode_rounded,
            ),
            onPressed: () {
              ref.read(themeModeProvider.notifier).toggle();
            },
          ),
          const SizedBox(width: 8),
        ],
      ),
      body: RefreshIndicator(
        onRefresh: () async => invalidateAllData(ref),
        child: LayoutBuilder(
          builder: (context, constraints) {
            final isWide = constraints.maxWidth >= 820;
            return ListView(
              padding: const EdgeInsets.only(top: 8, bottom: 32),
              children: <Widget>[
                AwakenPageBody(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: <Widget>[
                      // 0. Tiga Kategori KPI Atas (Saldo · Konsistensi Habit · Sisa Kuota AI / Agenda)
                      _buildTopKpiRow(
                        context: context,
                        wallets: walletsAsync.valueOrNull ?? const [],
                        transactions: transactionsAsync.valueOrNull ?? const [],
                        habits: habitsAsync.valueOrNull ?? const [],
                        habitLogs: habitLogsAsync.valueOrNull ?? const [],
                        alarms: alarmsAsync.valueOrNull ?? const [],
                        scheduleItems: scheduleAsync.valueOrNull ?? const [],
                        aiAccounts: aiAccountsAsync.valueOrNull ?? const [],
                        calculator: calculator,
                        streakEngine: streakEngine,
                        todayYmd: todayYmd,
                        now: now,
                        isWide: isWide,
                      ),

                      const SizedBox(height: AwakenSpace.md),

                      // 0b. Centerpiece: Grafik Durasi Penggunaan Layar 14 Hari (Monokrom Obsidian)
                      screenTimeAsync.when(
                        data: (summary) => ScreenTimeChartCard(
                          summary: summary,
                          onOpenUsageSettings: () => ref
                              .read(screenTimeServiceProvider)
                              .openUsageAccessSettings(),
                        ),
                        loading: () => const ScreenTimeChartCard(
                          summary: ScreenTimeSummary.empty,
                        ),
                        error: (_, _) => AwakenSurfaceCard(
                          padding: const EdgeInsets.all(16),
                          child: Row(
                            children: <Widget>[
                              Icon(
                                Icons.error_outline_rounded,
                                size: 20,
                                color: context.tokens.danger,
                              ),
                              const SizedBox(width: 10),
                              Expanded(
                                child: Text(
                                  'Gagal memuat statistik durasi layar.',
                                  style: TextStyle(
                                    fontSize: 12.5,
                                    color: context.tokens.textSecondary,
                                  ),
                                ),
                              ),
                              const SizedBox(width: 8),
                              TextButton(
                                onPressed: () =>
                                    ref.invalidate(screenTimeSummaryProvider),
                                child: const Text('Coba Lagi'),
                              ),
                            ],
                          ),
                        ),
                      ),

                      const SizedBox(height: AwakenSpace.lg),

                      // 1. Hero Saldo & Arus Kas
                      walletsAsync.when(
                        data: (wallets) => transactionsAsync.when(
                          data: (transactions) {
                            final summary = calculator.calculateCashFlowSummary(
                              wallets,
                              transactions,
                              referenceDateYmd: todayYmd,
                            );
                            return _BalanceSummaryCard(
                              totalBalance: summary.totalBalance,
                              monthlyIncome: summary.monthlyIncome,
                              monthlyExpense: summary.monthlyExpense,
                              walletCount: wallets.length,
                              onOpenFinance: () => context.go('/finance'),
                            );
                          },
                          loading: () => const _LoadingCard(height: 160),
                          error: (e, _) =>
                              _ErrorCard(message: 'Gagal memuat transaksi: $e'),
                        ),
                        loading: () => const _LoadingCard(height: 160),
                        error: (e, _) =>
                            _ErrorCard(message: 'Gagal memuat dompet: $e'),
                      ),

                      const SizedBox(height: AwakenSpace.lg),

                      // 2. Strip Aksi Cepat (termasuk Import Jadwal Excel)
                      _QuickActionsRow(
                        onAddTransaction: () => context.go('/finance'),
                        onAddHabit: () => context.go('/habits'),
                        onAddAlarm: () => context.go('/alarms'),
                        onImportExcel: () =>
                            showExcelScheduleImportDialog(context, ref),
                        onSyncLan: () => context.go('/sync'),
                      ),

                      const SizedBox(height: AwakenSpace.lg),

                      // 3. Bento Row: Jadwal Hari Ini + Alarm Terdekat
                      if (isWide)
                        Row(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: <Widget>[
                            Expanded(
                              flex: 3,
                              child: _buildTodayScheduleCard(
                                context: context,
                                ref: ref,
                                scheduleAsync: scheduleAsync,
                                now: now,
                              ),
                            ),
                            const SizedBox(width: AwakenSpace.lg),
                            Expanded(
                              flex: 2,
                              child: _buildNearestAlarmCard(
                                context: context,
                                ref: ref,
                                alarmsAsync: alarmsAsync,
                                quietHoursAsync: quietHoursAsync,
                                now: now,
                              ),
                            ),
                          ],
                        )
                      else ...<Widget>[
                        _buildTodayScheduleCard(
                          context: context,
                          ref: ref,
                          scheduleAsync: scheduleAsync,
                          now: now,
                        ),
                        const SizedBox(height: AwakenSpace.lg),
                        _buildNearestAlarmCard(
                          context: context,
                          ref: ref,
                          alarmsAsync: alarmsAsync,
                          quietHoursAsync: quietHoursAsync,
                          now: now,
                        ),
                      ],

                      const SizedBox(height: AwakenSpace.lg),

                      // 4. Ringkasan Habit Hari Ini
                      _buildHabitsTodayCard(
                        context: context,
                        ref: ref,
                        habitsAsync: habitsAsync,
                        habitLogsAsync: habitLogsAsync,
                        streakEngine: streakEngine,
                        todayYmd: todayYmd,
                      ),

                      const SizedBox(height: AwakenSpace.lg),

                      // 5. Ringkasan AI Token & Kuota Online
                      _buildAiTokensCard(
                        context: context,
                        aiAccountsAsync: aiAccountsAsync,
                      ),
                    ],
                  ),
                ),
              ],
            );
          },
        ),
      ),
    );
  }

  Widget _buildTopKpiRow({
    required BuildContext context,
    required List<WalletModel> wallets,
    required List<TransactionModel> transactions,
    required List<HabitModel> habits,
    required List<HabitLogModel> habitLogs,
    required List<AlarmModel> alarms,
    required List<ScheduleItemModel> scheduleItems,
    required List<AiAccountWithLatest> aiAccounts,
    required FinanceCalculator calculator,
    required StreakEngine streakEngine,
    required String todayYmd,
    required DateTime now,
    required bool isWide,
  }) {
    final t = context.tokens;
    final cashFlow = calculator.calculateCashFlowSummary(
      wallets,
      transactions,
      referenceDateYmd: todayYmd,
    );
    final totalBalance = cashFlow.totalBalance;
    final monthlyIncome = cashFlow.monthlyIncome;
    final monthlyExpense = cashFlow.monthlyExpense;
    final int netFlow = monthlyIncome - monthlyExpense;
    final double savingsPct = monthlyIncome > 0
        ? ((netFlow / monthlyIncome) * 100.0).clamp(-99.0, 99.0)
        : 0.0;

    var habitDone = 0;
    var bestStreak = 0;
    var rateSum = 0.0;
    for (final habit in habits) {
      final hLogs = habitLogs.where((l) => l.habitId == habit.id).toList();
      final report = streakEngine.evaluate(habit, hLogs, todayYmd: todayYmd);
      if (report.todayEffectiveStatus == HeatmapCellStatus.done) {
        habitDone++;
      }
      if (report.currentStreak > bestStreak) {
        bestStreak = report.currentStreak;
      }
      final activeCells = report.heatmap28
          .where((c) =>
              c.status == HeatmapCellStatus.done ||
              c.status == HeatmapCellStatus.missed)
          .length;
      final doneCells = report.heatmap28
          .where((c) => c.status == HeatmapCellStatus.done)
          .length;
      rateSum += activeCells == 0 ? 0.0 : (doneCells / activeCells) * 100.0;
    }
    final avgRate = habits.isEmpty ? 0.0 : rateSum / habits.length;

    final todaySchedCount =
        scheduleItems.where((s) => s.dayOfWeek == now.weekday).length;
    final activeAlarmCount = alarms.where((a) => a.enabled).length;

    AiAccountWithLatest? primaryAi;
    final enabledAi = aiAccounts.where((a) => a.account.enabled).toList();
    if (enabledAi.isNotEmpty) {
      enabledAi.sort((a, b) {
        final pa = a.latest?.remainingPct ?? 999.0;
        final pb = b.latest?.remainingPct ?? 999.0;
        return pa.compareTo(pb);
      });
      primaryAi = enabledAi.first;
    } else if (aiAccounts.isNotEmpty) {
      primaryAi = aiAccounts.first;
    }

    final gap = isWide ? AwakenSpace.md : 8.0;
    return Row(
      children: <Widget>[
        Expanded(
          child: _TopKpiCard(
            title: isWide ? 'Saldo Total' : 'Saldo',
            value: _formatCompactRupiah(totalBalance),
            badge: '${savingsPct.abs().toStringAsFixed(0)}%',
            positive: netFlow >= 0,
            subtitle: netFlow >= 0
                ? '+${_formatCompactRupiah(netFlow)}'
                : _formatCompactRupiah(netFlow),
            compact: !isWide,
            onTap: () => context.go('/finance'),
          ),
        ),
        SizedBox(width: gap),
        Expanded(
          child: _TopKpiCard(
            title: isWide ? 'Konsistensi Habit' : 'Habit',
            value: '${avgRate.toStringAsFixed(0)}%',
            badge: '${bestStreak}h',
            positive: habitDone > 0 || avgRate >= 50.0,
            subtitle: '$habitDone/${habits.length} hari ini',
            compact: !isWide,
            onTap: () => context.go('/habits'),
          ),
        ),
        SizedBox(width: gap),
        Expanded(
          child: primaryAi != null
              ? _TopKpiCard(
                  title: isWide ? 'Sisa Kuota AI' : 'Kuota AI',
                  value:
                      '${(primaryAi.latest?.remainingPct ?? 0.0).clamp(0.0, 100.0).toStringAsFixed(0)}%',
                  badge: primaryAi.latest?.balanceUsd != null
                      ? formatUsd(primaryAi.latest!.balanceUsd)
                      : '${aiAccounts.length} akun',
                  positive: (primaryAi.latest?.remainingPct ?? 100.0) > 25.0,
                  subtitle: primaryAi.account.label,
                  compact: !isWide,
                  accentColor: t.accent,
                  onTap: () => context.push('/ai-tokens'),
                )
              : _TopKpiCard(
                  title: isWide ? 'Agenda & Alarm' : 'Agenda',
                  value: '${todaySchedCount}j',
                  badge: '$activeAlarmCount aktif',
                  positive: true,
                  subtitle: '$activeAlarmCount alarm',
                  compact: !isWide,
                  onTap: () => context.go('/alarms'),
                ),
        ),
      ],
    );
  }

  static String _formatCompactRupiah(int amount) {
    final neg = amount < 0 ? '-' : '';
    final abs = amount.abs().toDouble();
    if (abs >= 1000000000) {
      return '${neg}Rp ${(abs / 1000000000).toStringAsFixed(1)}M';
    }
    if (abs >= 1000000) {
      return '${neg}Rp ${(abs / 1000000).toStringAsFixed(1)}jt';
    }
    if (abs >= 1000) {
      return '${neg}Rp ${(abs / 1000).toStringAsFixed(0)}rb';
    }
    return '${neg}Rp ${amount.abs()}';
  }

  Widget _buildTodayScheduleCard({
    required BuildContext context,
    required WidgetRef ref,
    required AsyncValue<List<ScheduleItemModel>> scheduleAsync,
    required DateTime now,
  }) {
    final t = context.tokens;
    final todayDay = now.weekday; // 1 = Senin .. 7 = Minggu
    final todayLabel = ScheduleItemModel.dayLabelFor(todayDay);

    return AwakenSurfaceCard(
      child: scheduleAsync.when(
        data: (items) {
          final todayItems = items
              .where((item) => item.dayOfWeek == todayDay)
              .toList()
            ..sort((a, b) => a.startTime.compareTo(b.startTime));

          return Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              AwakenSectionHeader(
                icon: Icons.calendar_today_rounded,
                iconColor: t.accent,
                title: 'Jadwal Hari Ini ($todayLabel)',
                subtitle: items.isEmpty
                    ? 'Impor jadwal dari file Excel (.xlsx)'
                    : '${todayItems.length} agenda hari ini · ${items.length} total/minggu',
                trailing: TextButton.icon(
                  onPressed: () => showExcelScheduleImportDialog(context, ref),
                  icon: const Icon(Icons.table_view_rounded, size: 17),
                  label: const Text('Import Excel'),
                ),
              ),
              const SizedBox(height: AwakenSpace.md),
              if (todayItems.isEmpty)
                Container(
                  width: double.infinity,
                  padding: const EdgeInsets.all(14),
                  decoration: BoxDecoration(
                    color: t.surfaceSubtle,
                    borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
                    border: Border.all(color: t.border),
                  ),
                  child: Row(
                    children: <Widget>[
                      Icon(
                        Icons.event_available_rounded,
                        color: t.textMuted,
                        size: 22,
                      ),
                      const SizedBox(width: 12),
                      Expanded(
                        child: Text(
                          items.isEmpty
                              ? 'Belum ada jadwal tersimpan. Impor langsung dari Excel (.xlsx) atau tambahkan di menu Alarm → Jadwal.'
                              : 'Tidak ada jadwal pada hari $todayLabel.',
                          style: Theme.of(context).textTheme.bodySmall,
                        ),
                      ),
                    ],
                  ),
                )
              else
                ...todayItems.take(5).map((item) {
                  return Container(
                    margin: const EdgeInsets.only(bottom: 8),
                    padding: const EdgeInsets.symmetric(
                      horizontal: 12,
                      vertical: 10,
                    ),
                    decoration: BoxDecoration(
                      color: t.surfaceSubtle,
                      borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
                      border: Border.all(color: t.border),
                    ),
                    child: Row(
                      children: <Widget>[
                        Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 10,
                            vertical: 6,
                          ),
                          decoration: BoxDecoration(
                            color: t.primarySoft,
                            borderRadius: BorderRadius.circular(8),
                          ),
                          child: Text(
                            item.timeRangeLabel,
                            style: AwakenTheme.tabular(
                              TextStyle(
                                fontSize: 12,
                                fontWeight: FontWeight.w800,
                                color: t.isDark ? t.textPrimary : t.primary,
                              ),
                            ),
                          ),
                        ),
                        const SizedBox(width: 12),
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: <Widget>[
                              Text(
                                item.title,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: const TextStyle(
                                  fontWeight: FontWeight.w700,
                                ),
                              ),
                              if (item.location.isNotEmpty ||
                                  item.category.isNotEmpty)
                                Text(
                                  [
                                    item.category,
                                    if (item.location.isNotEmpty) item.location,
                                  ].join(' · '),
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: Theme.of(context).textTheme.bodySmall,
                                ),
                            ],
                          ),
                        ),
                        if (item.linkedAlarmId != null)
                          Padding(
                            padding: const EdgeInsets.only(left: 6),
                            child: Icon(
                              Icons.alarm_on_rounded,
                              size: 18,
                              color: t.accent,
                            ),
                          ),
                      ],
                    ),
                  );
                }),
              if (items.isNotEmpty) ...<Widget>[
                const SizedBox(height: 4),
                Align(
                  alignment: Alignment.centerRight,
                  child: TextButton(
                    onPressed: () => context.go('/alarms'),
                    child: const Text('Kelola Jadwal & Alarm →'),
                  ),
                ),
              ],
            ],
          );
        },
        loading: () => const _LoadingCard(height: 120),
        error: (e, _) => Text('Gagal memuat jadwal: $e'),
      ),
    );
  }

  Widget _buildHabitsTodayCard({
    required BuildContext context,
    required WidgetRef ref,
    required AsyncValue<List<HabitModel>> habitsAsync,
    required AsyncValue<List<HabitLogModel>> habitLogsAsync,
    required StreakEngine streakEngine,
    required String todayYmd,
  }) {
    final t = context.tokens;
    return AwakenSurfaceCard(
      child: habitsAsync.when(
        data: (habits) => habitLogsAsync.when(
          data: (logs) {
            if (habits.isEmpty) {
              return Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  AwakenSectionHeader(
                    icon: Icons.local_fire_department_rounded,
                    iconColor: t.warning,
                    title: 'Ringkasan Habit Hari Ini',
                    subtitle: 'Mulai lacak konsistensi kebiasaan harian Anda.',
                  ),
                  const SizedBox(height: 12),
                  Text(
                    'Belum ada habit aktif. Tambahkan habit untuk mulai melacak streak harian.',
                    style: Theme.of(context).textTheme.bodySmall,
                  ),
                  const SizedBox(height: 12),
                  FilledButton.tonalIcon(
                    onPressed: () => context.go('/habits'),
                    icon: const Icon(Icons.add_rounded),
                    label: const Text('Buat Habit Pertama'),
                  ),
                ],
              );
            }

            final reports = <String, HabitStreakReport>{};
            var doneCount = 0;
            var activeTodayCount = 0;
            HabitModel? topHabit;
            var topStreak = -1;

            for (final habit in habits) {
              final hLogs = logs.where((l) => l.habitId == habit.id).toList();
              final report = streakEngine.evaluate(
                habit,
                hLogs,
                todayYmd: todayYmd,
              );
              reports[habit.id] = report;

              if (report.todayEffectiveStatus == HeatmapCellStatus.done) {
                doneCount++;
                activeTodayCount++;
              } else if (report.todayEffectiveStatus !=
                  HeatmapCellStatus.rest) {
                activeTodayCount++;
              }

              if (report.currentStreak > topStreak) {
                topStreak = report.currentStreak;
                topHabit = habit;
              }
            }

            final progress =
                activeTodayCount == 0 ? 0.0 : doneCount / activeTodayCount;

            return Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                AwakenSectionHeader(
                  icon: Icons.local_fire_department_rounded,
                  iconColor: t.warning,
                  title: 'Ringkasan Habit Hari Ini',
                  trailing: AwakenStatusBadge(
                    label: '$doneCount/$activeTodayCount selesai',
                    icon: Icons.check_circle_outline_rounded,
                    color: doneCount == activeTodayCount && activeTodayCount > 0
                        ? t.accent
                        : t.primary,
                  ),
                ),
                const SizedBox(height: 12),
                ClipRRect(
                  borderRadius: BorderRadius.circular(999),
                  child: LinearProgressIndicator(
                    value: progress.clamp(0.0, 1.0),
                    minHeight: 7,
                    backgroundColor: t.surfaceSubtle,
                    color: t.accent,
                  ),
                ),
                if (topHabit != null) ...<Widget>[
                  const SizedBox(height: 12),
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 12,
                      vertical: 10,
                    ),
                    decoration: BoxDecoration(
                      color: t.warning.withValues(alpha: t.isDark ? 0.16 : 0.10),
                      borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
                      border: Border.all(
                        color: t.warning.withValues(alpha: 0.32),
                      ),
                    ),
                    child: Row(
                      children: <Widget>[
                        Icon(
                          Icons.local_fire_department_rounded,
                          color: t.warning,
                          size: 20,
                        ),
                        const SizedBox(width: 8),
                        Expanded(
                          child: Text(
                            'Streak Tertinggi: ${topHabit.title}',
                            style: const TextStyle(fontWeight: FontWeight.w600),
                          ),
                        ),
                        Text(
                          '$topStreak hari',
                          style: AwakenTheme.tabular(
                            TextStyle(
                              fontWeight: FontWeight.w800,
                              color: t.isDark ? t.textPrimary : t.warning,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
                const SizedBox(height: 10),
                ...habits.take(5).map((habit) {
                  final report = reports[habit.id]!;
                  final status = report.todayEffectiveStatus;
                  final isDone = status == HeatmapCellStatus.done;
                  final isRest = status == HeatmapCellStatus.rest;
                  final isFrozen = status == HeatmapCellStatus.frozen;

                  return Padding(
                    padding: const EdgeInsets.only(bottom: 8),
                    child: Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 12,
                        vertical: 10,
                      ),
                      decoration: BoxDecoration(
                        color: t.surfaceSubtle,
                        borderRadius:
                            BorderRadius.circular(AwakenSpace.radiusMd),
                        border: Border.all(color: t.border),
                      ),
                      child: Row(
                        children: <Widget>[
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: <Widget>[
                                Text(
                                  habit.title,
                                  style: TextStyle(
                                    fontWeight: FontWeight.w700,
                                    decoration: isDone
                                        ? TextDecoration.lineThrough
                                        : null,
                                  ),
                                ),
                                const SizedBox(height: 2),
                                Row(
                                  children: <Widget>[
                                    Icon(
                                      Icons.local_fire_department_rounded,
                                      size: 14,
                                      color: t.warning,
                                    ),
                                    const SizedBox(width: 4),
                                    Expanded(
                                      child: Text(
                                        '${report.currentStreak} hari · ${habit.scheduleType.label}',
                                        overflow: TextOverflow.ellipsis,
                                        style: Theme.of(context)
                                            .textTheme
                                            .bodySmall,
                                      ),
                                    ),
                                  ],
                                ),
                              ],
                            ),
                          ),
                          const SizedBox(width: 8),
                          if (isDone)
                            AwakenStatusBadge(
                              label: 'Selesai',
                              icon: Icons.check_circle_rounded,
                              color: t.accent,
                            )
                          else if (isRest)
                            AwakenStatusBadge(
                              label: 'Istirahat',
                              icon: Icons.bedtime_rounded,
                              color: t.primary,
                            )
                          else if (isFrozen)
                            AwakenStatusBadge(
                              label: 'Beku',
                              icon: Icons.ac_unit_rounded,
                              color: t.primary,
                            )
                          else
                            FilledButton.tonal(
                              onPressed: () async {
                                try {
                                  await ref
                                      .read(habitRepositoryProvider)
                                      .upsertHabitLog(
                                        habitId: habit.id,
                                        logDate: todayYmd,
                                        status: HabitLogStatus.done,
                                      );
                                  invalidateAllData(ref);
                                } catch (e) {
                                  if (context.mounted) {
                                    ScaffoldMessenger.of(context).showSnackBar(
                                      SnackBar(content: Text('$e')),
                                    );
                                  }
                                }
                              },
                              child: const Text('Selesai'),
                            ),
                        ],
                      ),
                    ),
                  );
                }),
                Align(
                  alignment: Alignment.centerRight,
                  child: TextButton(
                    onPressed: () => context.go('/habits'),
                    child: const Text('Lihat Semua Habit →'),
                  ),
                ),
              ],
            );
          },
          loading: () => const _LoadingCard(height: 140),
          error: (e, _) => Text('Gagal memuat log habit: $e'),
        ),
        loading: () => const _LoadingCard(height: 140),
        error: (e, _) => Text('Gagal memuat habit: $e'),
      ),
    );
  }

  Widget _buildNearestAlarmCard({
    required BuildContext context,
    required WidgetRef ref,
    required AsyncValue<List<AlarmModel>> alarmsAsync,
    required AsyncValue<QuietHoursConfig> quietHoursAsync,
    required DateTime now,
  }) {
    final t = context.tokens;
    final quietHours = quietHoursAsync.valueOrNull;

    return AwakenSurfaceCard(
      child: alarmsAsync.when(
        data: (alarms) {
          AlarmModel? nearestAlarm;
          DateTime? nearestTrigger;

          for (final alarm in alarms) {
            if (!alarm.enabled) continue;
            final trigger = AlarmScheduler.computeNextTrigger(
              alarm,
              now,
              quietHours: quietHours,
            );
            if (trigger != null &&
                (nearestTrigger == null || trigger.isBefore(nearestTrigger))) {
              nearestTrigger = trigger;
              nearestAlarm = alarm;
            }
          }

          final displayAlarm =
              nearestAlarm ?? (alarms.isNotEmpty ? alarms.first : null);

          return Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              AwakenSectionHeader(
                icon: Icons.alarm_rounded,
                iconColor: t.primary,
                title: 'Alarm Terdekat',
                subtitle: '${alarms.where((a) => a.enabled).length} aktif',
              ),
              const SizedBox(height: AwakenSpace.md),
              if (displayAlarm == null) ...<Widget>[
                Text(
                  'Belum ada alarm terjadwal.',
                  style: Theme.of(context).textTheme.bodySmall,
                ),
                const SizedBox(height: 12),
                FilledButton.tonalIcon(
                  onPressed: () => context.go('/alarms'),
                  icon: const Icon(Icons.add_alarm_rounded),
                  label: const Text('Tambah Alarm'),
                ),
              ] else ...<Widget>[
                Container(
                  padding: const EdgeInsets.all(14),
                  decoration: BoxDecoration(
                    color: t.surfaceSubtle,
                    borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
                    border: Border.all(color: t.border),
                  ),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.center,
                    children: <Widget>[
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: <Widget>[
                            Text(
                              displayAlarm.timeHhmm,
                              style: AwakenTheme.tabular(
                                Theme.of(context)
                                    .textTheme
                                    .displaySmall
                                    ?.copyWith(
                                      fontWeight: FontWeight.w900,
                                      color: displayAlarm.enabled
                                          ? t.primary
                                          : t.textMuted,
                                    ),
                              ),
                            ),
                            const SizedBox(height: 4),
                            Text(
                              displayAlarm.title,
                              style: Theme.of(context)
                                  .textTheme
                                  .titleSmall
                                  ?.copyWith(fontWeight: FontWeight.w700),
                            ),
                            const SizedBox(height: 2),
                            Text(
                              nearestTrigger != null
                                  ? 'Berikutnya: ${_formatNextTrigger(nearestTrigger)}'
                                  : '${displayAlarm.repeatRule.label} · Nonaktif',
                              style: Theme.of(context).textTheme.bodySmall,
                            ),
                          ],
                        ),
                      ),
                      Switch(
                        value: displayAlarm.enabled,
                        onChanged: (value) async {
                          await ref
                              .read(alarmRepositoryProvider)
                              .toggleAlarm(displayAlarm.id, value);
                          invalidateAllData(ref);
                          final updated = await ref
                              .read(alarmRepositoryProvider)
                              .getAlarms();
                          await ref
                              .read(alarmSchedulerProvider)
                              .syncScheduledAlarms(
                                updated,
                                quietHours: quietHours,
                              );
                        },
                      ),
                    ],
                  ),
                ),
                const SizedBox(height: 10),
                Wrap(
                  spacing: 8,
                  runSpacing: 6,
                  children: <Widget>[
                    AwakenStatusBadge(
                      compact: true,
                      label: displayAlarm.repeatRule.label,
                      icon: Icons.repeat_rounded,
                      color: t.primary,
                    ),
                    if (displayAlarm.syncDismiss)
                      AwakenStatusBadge(
                        compact: true,
                        label: 'Sync Dismiss',
                        icon: Icons.sync_rounded,
                        color: t.accent,
                      ),
                  ],
                ),
                const SizedBox(height: 6),
                Align(
                  alignment: Alignment.centerRight,
                  child: TextButton(
                    onPressed: () => context.go('/alarms'),
                    child: const Text('Kelola Alarm →'),
                  ),
                ),
              ],
            ],
          );
        },
        loading: () => const _LoadingCard(height: 120),
        error: (e, _) => Text('Gagal memuat alarm: $e'),
      ),
    );
  }

  static String _formatIndonesianDate(DateTime dt) {
    const days = <int, String>{
      1: 'Senin',
      2: 'Selasa',
      3: 'Rabu',
      4: 'Kamis',
      5: 'Jumat',
      6: 'Sabtu',
      7: 'Minggu',
    };
    const months = <int, String>{
      1: 'Jan',
      2: 'Feb',
      3: 'Mar',
      4: 'Apr',
      5: 'Mei',
      6: 'Jun',
      7: 'Jul',
      8: 'Agu',
      9: 'Sep',
      10: 'Okt',
      11: 'Nov',
      12: 'Des',
    };
    final l = dt.toLocal();
    return '${days[l.weekday]}, ${l.day} ${months[l.month]} ${l.year}';
  }

  static String _formatNextTrigger(DateTime dt) {
    final local = dt.toLocal();
    final d = local.day.toString().padLeft(2, '0');
    final m = local.month.toString().padLeft(2, '0');
    final hh = local.hour.toString().padLeft(2, '0');
    final mm = local.minute.toString().padLeft(2, '0');
    return '$d/$m pukul $hh:$mm';
  }

  static ({String label, IconData icon, Color color}) _resolveLanStatus({
    required AwakenTokens tokens,
    required bool hostActive,
    required String? wsPeerId,
  }) {
    if (hostActive) {
      return (
        label: 'Host Aktif',
        icon: Icons.wifi_tethering_rounded,
        color: tokens.accent,
      );
    }
    if (wsPeerId != null) {
      return (
        label: 'Terhubung',
        icon: Icons.lan_rounded,
        color: tokens.primary,
      );
    }
    return (
      label: 'Mode Offline',
      icon: Icons.cloud_off_rounded,
      color: tokens.textMuted,
    );
  }
}

class _TopKpiCard extends StatelessWidget {
  final String title;
  final String value;
  final String badge;
  final bool positive;
  final String subtitle;
  final bool compact;
  final Color? accentColor;
  final VoidCallback onTap;

  const _TopKpiCard({
    required this.title,
    required this.value,
    required this.badge,
    required this.positive,
    required this.subtitle,
    required this.compact,
    required this.onTap,
    this.accentColor,
  });

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final badgeColor = positive ? (accentColor ?? t.accent) : t.danger;
    return AwakenSurfaceCard(
      onTap: onTap,
      padding: EdgeInsets.symmetric(
        horizontal: compact ? 11 : 16,
        vertical: compact ? 11 : 14,
      ),
      radius: AwakenSpace.radiusMd,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Row(
            children: <Widget>[
              Expanded(
                child: Text(
                  title,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: compact ? 10.5 : 11.5,
                    fontWeight: FontWeight.w600,
                    color: t.textSecondary,
                  ),
                ),
              ),
              if (!compact) ...<Widget>[
                const SizedBox(width: 6),
                Container(
                  padding:
                      const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
                  decoration: BoxDecoration(
                    color: badgeColor.withValues(alpha: t.isDark ? 0.16 : 0.10),
                    borderRadius: BorderRadius.circular(999),
                  ),
                  child: Text(
                    badge,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: AwakenTheme.tabular(
                      TextStyle(
                        fontSize: 10.5,
                        fontWeight: FontWeight.w700,
                        color: badgeColor,
                      ),
                    ),
                  ),
                ),
              ],
            ],
          ),
          SizedBox(height: compact ? 6 : 10),
          FittedBox(
            fit: BoxFit.scaleDown,
            alignment: Alignment.centerLeft,
            child: Text(
              value,
              maxLines: 1,
              style: AwakenTheme.tabular(
                TextStyle(
                  fontSize: compact ? 16.5 : 22,
                  fontWeight: FontWeight.w800,
                  letterSpacing: -0.4,
                  color: t.textPrimary,
                ),
              ),
            ),
          ),
          SizedBox(height: compact ? 3 : 4),
          Text(
            compact ? '$badge · $subtitle' : subtitle,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: AwakenTheme.tabular(
              TextStyle(
                fontSize: compact ? 9.8 : 11,
                color: compact ? badgeColor : t.textMuted,
                fontWeight: compact ? FontWeight.w600 : FontWeight.w500,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _BalanceSummaryCard extends StatelessWidget {
  final int totalBalance;
  final int monthlyIncome;
  final int monthlyExpense;
  final int walletCount;
  final VoidCallback onOpenFinance;

  const _BalanceSummaryCard({
    required this.totalBalance,
    required this.monthlyIncome,
    required this.monthlyExpense,
    required this.walletCount,
    required this.onOpenFinance,
  });

  @override
  Widget build(BuildContext context) {
    return AwakenHeroCard(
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
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 4,
                  ),
                  decoration: BoxDecoration(
                    color: Colors.white.withValues(alpha: 0.14),
                    borderRadius: BorderRadius.circular(999),
                    border: Border.all(
                      color: Colors.white.withValues(alpha: 0.22),
                    ),
                  ),
                  child: Text(
                    '$walletCount dompet aktif',
                    style: const TextStyle(
                      color: Colors.white,
                      fontSize: 12,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
                TextButton(
                  style: TextButton.styleFrom(
                    foregroundColor: Colors.white,
                    backgroundColor: Colors.white.withValues(alpha: 0.12),
                  ),
                  onPressed: onOpenFinance,
                  child: const Text('Kelola Keuangan →'),
                ),
              ],
            ),
          ),
          const SizedBox(height: 12),
          Text(
            'Total Saldo',
            style: TextStyle(
              color: Colors.white.withValues(alpha: 0.8),
              fontSize: 13,
              fontWeight: FontWeight.w500,
            ),
          ),
          const SizedBox(height: 4),
          Text(
            CurrencyFormatter.formatRupiah(totalBalance),
            style: AwakenTheme.tabular(
              Theme.of(context).textTheme.headlineMedium?.copyWith(
                    color: Colors.white,
                    fontWeight: FontWeight.w900,
                    fontSize: 30,
                  ),
            ),
          ),
          const SizedBox(height: 16),
          Row(
            children: <Widget>[
              Expanded(
                child: _FlowStatPill(
                  icon: Icons.arrow_downward_rounded,
                  label: 'Pemasukan Bulan Ini',
                  value: CurrencyFormatter.formatRupiah(monthlyIncome),
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: _FlowStatPill(
                  icon: Icons.arrow_upward_rounded,
                  label: 'Pengeluaran Bulan Ini',
                  value: CurrencyFormatter.formatRupiah(monthlyExpense),
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _FlowStatPill extends StatelessWidget {
  final IconData icon;
  final String label;
  final String value;

  const _FlowStatPill({
    required this.icon,
    required this.label,
    required this.value,
  });

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 11),
      decoration: BoxDecoration(
        color: Colors.white.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
        border: Border.all(color: Colors.white.withValues(alpha: 0.18)),
      ),
      child: Row(
        children: <Widget>[
          Icon(icon, color: Colors.white, size: 18),
          const SizedBox(width: 10),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 11.5,
                    color: Colors.white.withValues(alpha: 0.82),
                  ),
                ),
                const SizedBox(height: 2),
                Text(
                  value,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: AwakenTheme.tabular(
                    const TextStyle(
                      fontWeight: FontWeight.w800,
                      color: Colors.white,
                    ),
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _QuickActionsRow extends StatelessWidget {
  final VoidCallback onAddTransaction;
  final VoidCallback onAddHabit;
  final VoidCallback onAddAlarm;
  final VoidCallback onImportExcel;
  final VoidCallback onSyncLan;

  const _QuickActionsRow({
    required this.onAddTransaction,
    required this.onAddHabit,
    required this.onAddAlarm,
    required this.onImportExcel,
    required this.onSyncLan,
  });

  @override
  Widget build(BuildContext context) {
    return Wrap(
      spacing: 10,
      runSpacing: 10,
      children: <Widget>[
        FilledButton.tonalIcon(
          onPressed: onAddTransaction,
          icon: const Icon(Icons.add_card_rounded, size: 18),
          label: const Text('+ Transaksi'),
        ),
        FilledButton.tonalIcon(
          onPressed: onAddHabit,
          icon: const Icon(Icons.local_fire_department_rounded, size: 18),
          label: const Text('+ Habit'),
        ),
        FilledButton.tonalIcon(
          onPressed: onAddAlarm,
          icon: const Icon(Icons.add_alarm_rounded, size: 18),
          label: const Text('+ Alarm'),
        ),
        FilledButton.icon(
          onPressed: onImportExcel,
          icon: const Icon(Icons.table_view_rounded, size: 18),
          label: const Text('Import Jadwal Excel'),
        ),
        OutlinedButton.icon(
          onPressed: onSyncLan,
          icon: const Icon(Icons.sync_rounded, size: 18),
          label: const Text('Sync LAN'),
        ),
      ],
    );
  }
}

class _LoadingCard extends StatelessWidget {
  final double height;

  const _LoadingCard({required this.height});

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: height,
      child: const Center(child: CircularProgressIndicator()),
    );
  }
}

class _ErrorCard extends StatelessWidget {
  final String message;

  const _ErrorCard({required this.message});

  @override
  Widget build(BuildContext context) {
    return AwakenSurfaceCard(
      child: Text(message),
    );
  }
}

Widget _buildAiTokensCard({
  required BuildContext context,
  required AsyncValue<List<AiAccountWithLatest>> aiAccountsAsync,
}) {
  final t = context.tokens;
  return AwakenSurfaceCard(
    onTap: () => context.push('/ai-tokens'),
    child: aiAccountsAsync.when(
      loading: () => const Row(
        children: <Widget>[
          SizedBox(
            width: 18,
            height: 18,
            child: CircularProgressIndicator(strokeWidth: 2),
          ),
          SizedBox(width: 12),
          Expanded(
            child: Text(
              'Memuat status AI Token...',
              overflow: TextOverflow.ellipsis,
            ),
          ),
        ],
      ),
      error: (e, _) => Text('Gagal memuat AI Token: $e'),
      data: (items) {
        final enabledItems = items.where((i) => i.account.enabled).toList();
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Row(
              children: <Widget>[
                Container(
                  width: 34,
                  height: 34,
                  decoration: BoxDecoration(
                    color: t.primary.withValues(alpha: 0.14),
                    borderRadius: BorderRadius.circular(10),
                  ),
                  child: Icon(Icons.memory_rounded, size: 19, color: t.primary),
                ),
                const SizedBox(width: 10),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      const Text(
                        'AI Token & Kuota Online',
                        style: TextStyle(
                          fontSize: 14.5,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                      Text(
                        enabledItems.isEmpty
                            ? 'Pantau OpenRouter, DeepSeek, OpenAI, Anthropic, Groq, Gemini'
                            : '${enabledItems.length} akun AI aktif dipantau',
                        style: TextStyle(fontSize: 11.5, color: t.textMuted),
                      ),
                    ],
                  ),
                ),
                TextButton(
                  onPressed: () => context.push('/ai-tokens'),
                  child: const Text('Kelola'),
                ),
              ],
            ),
            if (enabledItems.isEmpty) ...<Widget>[
              const SizedBox(height: 10),
              Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 12,
                  vertical: 10,
                ),
                decoration: BoxDecoration(
                  color: t.surfaceSubtle,
                  borderRadius: BorderRadius.circular(10),
                  border: Border.all(color: t.border),
                ),
                child: Row(
                  children: <Widget>[
                    Icon(Icons.key_rounded, size: 16, color: t.primary),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        'Hubungkan API Key AI untuk memantau sisa kredit & kuota token.',
                        style: TextStyle(fontSize: 12, color: t.textSecondary),
                      ),
                    ),
                  ],
                ),
              ),
            ] else ...<Widget>[
              const SizedBox(height: 12),
              for (final item in enabledItems.take(2)) ...<Widget>[
                Builder(
                  builder: (_) {
                    final a = item.account;
                    final latest = item.latest;
                    final pct = latest?.remainingPct;
                    final isErr = latest?.status == 'error';
                    final isLow = pct != null && pct <= a.alertThresholdPct;
                    final barColor = isErr
                        ? t.danger
                        : isLow
                            ? t.warning
                            : t.primary;
                    final metricText = isErr
                        ? 'Error'
                        : latest?.balanceUsd != null
                            ? formatUsd(latest!.balanceUsd)
                            : latest?.tokensRemaining != null
                                ? '${formatCompactTokens(latest!.tokensRemaining)} tok'
                                : pct != null
                                    ? '${pct.toStringAsFixed(0)}%'
                                    : 'Aktif';
                    return Padding(
                      padding: const EdgeInsets.only(bottom: 10),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: <Widget>[
                          Row(
                            children: <Widget>[
                              Icon(
                                aiProviderIconData(a.provider),
                                size: 15,
                                color: aiProviderAccentColor(
                                  a.provider,
                                  isDark: t.isDark,
                                ),
                              ),
                              const SizedBox(width: 6),
                              Expanded(
                                child: Text(
                                  a.label,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: const TextStyle(
                                    fontSize: 12.5,
                                    fontWeight: FontWeight.w600,
                                  ),
                                ),
                              ),
                              Text(
                                pct != null
                                    ? '$metricText · ${pct.toStringAsFixed(0)}%'
                                    : metricText,
                                style: TextStyle(
                                  fontSize: 12,
                                  fontWeight: FontWeight.w700,
                                  color: isErr
                                      ? t.danger
                                      : isLow
                                          ? t.warning
                                          : t.textSecondary,
                                  fontFeatures: const <FontFeature>[
                                    FontFeature.tabularFigures(),
                                  ],
                                ),
                              ),
                            ],
                          ),
                          const SizedBox(height: 5),
                          ClipRRect(
                            borderRadius: BorderRadius.circular(999),
                            child: LinearProgressIndicator(
                              value: pct != null
                                  ? (pct.clamp(4.0, 100.0) / 100.0)
                                  : 1.0,
                              minHeight: 5,
                              backgroundColor: t.surfaceSubtle,
                              valueColor:
                                  AlwaysStoppedAnimation<Color>(barColor),
                            ),
                          ),
                        ],
                      ),
                    );
                  },
                ),
              ],
            ],
          ],
        );
      },
    ),
  );
}
