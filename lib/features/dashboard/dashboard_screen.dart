import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../core/constants/app_constants.dart';
import '../../core/providers/app_providers.dart';
import '../../core/utils/currency_formatter.dart';
import '../../core/utils/date_time_utils.dart';
import '../../data/models/alarm_model.dart';
import '../../data/models/habit_log_model.dart';
import '../../data/models/habit_model.dart';
import '../../domain/services/alarm_scheduler.dart';
import '../../domain/services/streak_engine.dart';

/// Halaman utama Dashboard AWAKEN: saldo, ringkasan habit hari ini, alarm terdekat, dan aksi cepat.
class DashboardScreen extends ConsumerWidget {
  const DashboardScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final walletsAsync = ref.watch(walletsProvider);
    final transactionsAsync = ref.watch(transactionsProvider);
    final habitsAsync = ref.watch(habitsProvider);
    final habitLogsAsync = ref.watch(habitLogsProvider);
    final alarmsAsync = ref.watch(alarmsProvider);
    final quietHoursAsync = ref.watch(quietHoursProvider);

    final calculator = ref.watch(financeCalculatorProvider);
    final streakEngine = ref.watch(streakEngineProvider);

    final hostActive = ref.watch(syncHostActiveProvider);
    final wsPeerId = ref.watch(connectedWsPeerIdProvider);
    final themeMode = ref.watch(themeModeProvider);

    final isDark = themeMode == ThemeMode.dark ||
        (themeMode == ThemeMode.system &&
            MediaQuery.platformBrightnessOf(context) == Brightness.dark);

    final scheme = Theme.of(context).colorScheme;
    final todayYmd = DateTimeUtils.todayLocalYmd();
    final now = DateTime.now();

    final lanStatus = _resolveLanStatus(hostActive: hostActive, wsPeerId: wsPeerId);

    return Scaffold(
      appBar: AppBar(
        title: Row(
          children: <Widget>[
            Container(
              width: 32,
              height: 32,
              decoration: BoxDecoration(
                color: scheme.primary,
                borderRadius: BorderRadius.circular(8),
              ),
              child: Icon(Icons.bolt_rounded, color: scheme.onPrimary, size: 20),
            ),
            const SizedBox(width: 10),
            const Text(AppConstants.appName),
          ],
        ),
        actions: <Widget>[
          Padding(
            padding: const EdgeInsets.only(right: 6),
            child: ActionChip(
              avatar: Icon(lanStatus.icon, size: 16, color: lanStatus.color),
              label: Text(
                lanStatus.label,
                style: TextStyle(
                  fontSize: 12,
                  fontWeight: FontWeight.w600,
                  color: lanStatus.color,
                ),
              ),
              backgroundColor: lanStatus.color.withValues(alpha: 0.12),
              side: BorderSide(color: lanStatus.color.withValues(alpha: 0.35)),
              onPressed: () => context.go('/sync'),
            ),
          ),
          IconButton(
            tooltip: isDark ? 'Ganti ke Mode Terang' : 'Ganti ke Mode Gelap',
            icon: Icon(
              isDark ? Icons.light_mode_rounded : Icons.dark_mode_rounded,
            ),
            onPressed: () {
              ref.read(themeModeProvider.notifier).state =
                  isDark ? ThemeMode.light : ThemeMode.dark;
            },
          ),
          const SizedBox(width: 8),
        ],
      ),
      body: RefreshIndicator(
        onRefresh: () async {
          invalidateAllData(ref);
        },
        child: LayoutBuilder(
          builder: (context, constraints) {
            final isWide = constraints.maxWidth >= 820;
            return ListView(
              padding: const EdgeInsets.fromLTRB(16, 8, 16, 28),
              children: <Widget>[
                // 1. Total Saldo & Arus Kas Bulan Ini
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
                    loading: () => const _LoadingCard(height: 150),
                    error: (e, _) => _ErrorCard(message: 'Gagal memuat transaksi: $e'),
                  ),
                  loading: () => const _LoadingCard(height: 150),
                  error: (e, _) => _ErrorCard(message: 'Gagal memuat dompet: $e'),
                ),

                const SizedBox(height: 16),

                // 2. Aksi Cepat
                _QuickActionsRow(
                  onAddTransaction: () => context.go('/finance'),
                  onAddHabit: () => context.go('/habits'),
                  onAddAlarm: () => context.go('/alarms'),
                  onSyncLan: () => context.go('/sync'),
                ),

                const SizedBox(height: 16),

                // 3. Habit Hari Ini & Alarm Terdekat (Side-by-side pada layar lebar)
                if (isWide)
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      Expanded(
                        flex: 3,
                        child: _buildHabitsTodayCard(
                          context: context,
                          ref: ref,
                          habitsAsync: habitsAsync,
                          habitLogsAsync: habitLogsAsync,
                          streakEngine: streakEngine,
                          todayYmd: todayYmd,
                        ),
                      ),
                      const SizedBox(width: 16),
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
                  _buildHabitsTodayCard(
                    context: context,
                    ref: ref,
                    habitsAsync: habitsAsync,
                    habitLogsAsync: habitLogsAsync,
                    streakEngine: streakEngine,
                    todayYmd: todayYmd,
                  ),
                  const SizedBox(height: 16),
                  _buildNearestAlarmCard(
                    context: context,
                    ref: ref,
                    alarmsAsync: alarmsAsync,
                    quietHoursAsync: quietHoursAsync,
                    now: now,
                  ),
                ],
              ],
            );
          },
        ),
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
    final scheme = Theme.of(context).colorScheme;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: habitsAsync.when(
          data: (habits) => habitLogsAsync.when(
            data: (logs) {
              if (habits.isEmpty) {
                return Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Row(
                      children: <Widget>[
                        Icon(
                          Icons.local_fire_department_rounded,
                          color: scheme.primary,
                        ),
                        const SizedBox(width: 8),
                        Text(
                          'Ringkasan Habit Hari Ini',
                          style: Theme.of(context)
                              .textTheme
                              .titleMedium
                              ?.copyWith(fontWeight: FontWeight.w700),
                        ),
                      ],
                    ),
                    const SizedBox(height: 12),
                    const Text(
                      'Belum ada habit aktif. Tambahkan habit untuk mulai melacak streak harian.',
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
                } else if (report.todayEffectiveStatus != HeatmapCellStatus.rest) {
                  activeTodayCount++;
                }

                if (report.currentStreak > topStreak) {
                  topStreak = report.currentStreak;
                  topHabit = habit;
                }
              }

              return Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  Row(
                    children: <Widget>[
                      Icon(
                        Icons.local_fire_department_rounded,
                        color: scheme.primary,
                      ),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          'Ringkasan Habit Hari Ini',
                          style: Theme.of(context)
                              .textTheme
                              .titleMedium
                              ?.copyWith(fontWeight: FontWeight.w700),
                        ),
                      ),
                      Chip(
                        label: Text('$doneCount/$activeTodayCount selesai'),
                        visualDensity: VisualDensity.compact,
                      ),
                    ],
                  ),
                  if (topHabit != null) ...<Widget>[
                    const SizedBox(height: 8),
                    Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 12,
                        vertical: 8,
                      ),
                      decoration: BoxDecoration(
                        color: scheme.secondaryContainer.withValues(alpha: 0.45),
                        borderRadius: BorderRadius.circular(10),
                      ),
                      child: Row(
                        children: <Widget>[
                          const Text('🔥', style: TextStyle(fontSize: 18)),
                          const SizedBox(width: 8),
                          Expanded(
                            child: Text(
                              'Streak Tertinggi: ${topHabit.title}',
                              style: const TextStyle(fontWeight: FontWeight.w600),
                            ),
                          ),
                          Text(
                            '$topStreak hari',
                            style: TextStyle(
                              fontWeight: FontWeight.w800,
                              color: scheme.primary,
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

                    return ListTile(
                      contentPadding: EdgeInsets.zero,
                      dense: true,
                      title: Text(
                        habit.title,
                        style: TextStyle(
                          fontWeight: FontWeight.w600,
                          decoration:
                              isDone ? TextDecoration.lineThrough : null,
                        ),
                      ),
                      subtitle: Text(
                        '🔥 ${report.currentStreak} hari · ${habit.scheduleType.label}',
                      ),
                      trailing: isDone
                          ? const Chip(
                              avatar: Icon(
                                Icons.check_circle_rounded,
                                color: Color(0xFF10B981),
                                size: 18,
                              ),
                              label: Text('Selesai'),
                              visualDensity: VisualDensity.compact,
                            )
                          : isRest
                              ? const Chip(
                                  label: Text('Istirahat'),
                                  visualDensity: VisualDensity.compact,
                                )
                              : isFrozen
                                  ? const Chip(
                                      label: Text('Beku'),
                                      visualDensity: VisualDensity.compact,
                                    )
                                  : FilledButton.tonal(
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
                                            ScaffoldMessenger.of(context)
                                                .showSnackBar(
                                              SnackBar(content: Text('$e')),
                                            );
                                          }
                                        }
                                      },
                                      child: const Text('Selesai'),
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
    final scheme = Theme.of(context).colorScheme;
    final quietHours = quietHoursAsync.valueOrNull;

    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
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
                Row(
                  children: <Widget>[
                    Icon(Icons.alarm_rounded, color: scheme.primary),
                    const SizedBox(width: 8),
                    Text(
                      'Alarm Terdekat',
                      style: Theme.of(context)
                          .textTheme
                          .titleMedium
                          ?.copyWith(fontWeight: FontWeight.w700),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                if (displayAlarm == null) ...<Widget>[
                  const Text('Belum ada alarm terjadwal.'),
                  const SizedBox(height: 12),
                  FilledButton.tonalIcon(
                    onPressed: () => context.go('/alarms'),
                    icon: const Icon(Icons.add_alarm_rounded),
                    label: const Text('Tambah Alarm'),
                  ),
                ] else ...<Widget>[
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.center,
                    children: <Widget>[
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: <Widget>[
                            Text(
                              displayAlarm.timeHhmm,
                              style: Theme.of(context)
                                  .textTheme
                                  .displaySmall
                                  ?.copyWith(
                                    fontWeight: FontWeight.w800,
                                    color: displayAlarm.enabled
                                        ? scheme.primary
                                        : scheme.outline,
                                  ),
                            ),
                            const SizedBox(height: 4),
                            Text(
                              displayAlarm.title,
                              style: Theme.of(context)
                                  .textTheme
                                  .titleSmall
                                  ?.copyWith(fontWeight: FontWeight.w600),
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
                          final updated =
                              await ref.read(alarmRepositoryProvider).getAlarms();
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
                  const SizedBox(height: 10),
                  Wrap(
                    spacing: 8,
                    runSpacing: 6,
                    children: <Widget>[
                      Chip(
                        label: Text(displayAlarm.repeatRule.label),
                        visualDensity: VisualDensity.compact,
                      ),
                      if (displayAlarm.syncDismiss)
                        const Chip(
                          avatar: Icon(Icons.sync_rounded, size: 16),
                          label: Text('Sync Dismiss'),
                          visualDensity: VisualDensity.compact,
                        ),
                    ],
                  ),
                  const SizedBox(height: 8),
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
      ),
    );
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
    required bool hostActive,
    required String? wsPeerId,
  }) {
    if (hostActive) {
      return (
        label: 'Host Aktif',
        icon: Icons.wifi_tethering_rounded,
        color: const Color(0xFF10B981),
      );
    }
    if (wsPeerId != null) {
      return (
        label: 'Terhubung',
        icon: Icons.lan_rounded,
        color: const Color(0xFF4F46E5),
      );
    }
    return (
      label: 'Mode Offline',
      icon: Icons.cloud_off_rounded,
      color: const Color(0xFF64748B),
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
    final scheme = Theme.of(context).colorScheme;
    return Container(
      decoration: BoxDecoration(
        gradient: LinearGradient(
          colors: <Color>[
            scheme.primary,
            Color.lerp(scheme.primary, const Color(0xFF10B981), 0.35)!,
          ],
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
        ),
        borderRadius: BorderRadius.circular(20),
      ),
      padding: const EdgeInsets.all(20),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Row(
            children: <Widget>[
              Text(
                'Total Saldo ($walletCount dompet aktif)',
                style: TextStyle(
                  color: scheme.onPrimary.withValues(alpha: 0.9),
                  fontWeight: FontWeight.w500,
                ),
              ),
              const Spacer(),
              TextButton(
                style: TextButton.styleFrom(
                  foregroundColor: scheme.onPrimary,
                ),
                onPressed: onOpenFinance,
                child: const Text('Detail →'),
              ),
            ],
          ),
          const SizedBox(height: 6),
          Text(
            CurrencyFormatter.formatRupiah(totalBalance),
            style: Theme.of(context).textTheme.headlineMedium?.copyWith(
                  color: scheme.onPrimary,
                  fontWeight: FontWeight.w800,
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
                  foreground: scheme.onPrimary,
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: _FlowStatPill(
                  icon: Icons.arrow_upward_rounded,
                  label: 'Pengeluaran Bulan Ini',
                  value: CurrencyFormatter.formatRupiah(monthlyExpense),
                  foreground: scheme.onPrimary,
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
  final Color foreground;

  const _FlowStatPill({
    required this.icon,
    required this.label,
    required this.value,
    required this.foreground,
  });

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
      decoration: BoxDecoration(
        color: foreground.withValues(alpha: 0.14),
        borderRadius: BorderRadius.circular(12),
      ),
      child: Row(
        children: <Widget>[
          Icon(icon, color: foreground, size: 18),
          const SizedBox(width: 8),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 11,
                    color: foreground.withValues(alpha: 0.85),
                  ),
                ),
                const SizedBox(height: 2),
                Text(
                  value,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontWeight: FontWeight.w700,
                    color: foreground,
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
  final VoidCallback onSyncLan;

  const _QuickActionsRow({
    required this.onAddTransaction,
    required this.onAddHabit,
    required this.onAddAlarm,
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
          icon: const Icon(Icons.add_card_rounded),
          label: const Text('+ Transaksi'),
        ),
        FilledButton.tonalIcon(
          onPressed: onAddHabit,
          icon: const Icon(Icons.local_fire_department_rounded),
          label: const Text('+ Habit'),
        ),
        FilledButton.tonalIcon(
          onPressed: onAddAlarm,
          icon: const Icon(Icons.add_alarm_rounded),
          label: const Text('+ Alarm'),
        ),
        OutlinedButton.icon(
          onPressed: onSyncLan,
          icon: const Icon(Icons.sync_rounded),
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
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Text(message),
      ),
    );
  }
}
