import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/app_constants.dart';
import '../../core/providers/app_providers.dart';
import '../../core/theme/awaken_theme.dart';
import '../../core/utils/date_time_utils.dart';
import '../../core/widgets/awaken_ui.dart';
import '../../data/models/habit_log_model.dart';
import '../../data/models/habit_model.dart';
import '../../domain/services/streak_engine.dart';

/// Modul Pelacak Kebiasaan, Streak, Freeze Kuota, Heatmap 28/90 Hari, dan Lencana Capaian.
class HabitsScreen extends ConsumerWidget {
  const HabitsScreen({super.key});

  static const List<({int day, String short})> _weekdays =
      <({int day, String short})>[
    (day: 1, short: 'Sen'),
    (day: 2, short: 'Sel'),
    (day: 3, short: 'Rab'),
    (day: 4, short: 'Kam'),
    (day: 5, short: 'Jum'),
    (day: 6, short: 'Sab'),
    (day: 7, short: 'Min'),
  ];

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final habitsAsync = ref.watch(habitsProvider);
    final logsAsync = ref.watch(habitLogsProvider);
    final streakEngine = ref.watch(streakEngineProvider);
    final todayYmd = DateTimeUtils.todayLocalYmd();
    final t = context.tokens;

    return Scaffold(
      appBar: AppBar(
        title: const Text('Habit & Streak'),
      ),
      floatingActionButton: FloatingActionButton.extended(
        onPressed: () => _showHabitDialog(context, ref),
        icon: const Icon(Icons.add_rounded),
        label: const Text('Tambah Habit'),
      ),
      body: RefreshIndicator(
        onRefresh: () async => invalidateAllData(ref),
        child: habitsAsync.when(
          data: (habits) => logsAsync.when(
            data: (logs) {
              if (habits.isEmpty) {
                return ListView(
                  padding: const EdgeInsets.symmetric(vertical: 16),
                  children: <Widget>[
                    AwakenPageBody(
                      child: AwakenEmptyState(
                        icon: Icons.local_fire_department_rounded,
                        iconColor: t.warning,
                        title: 'Belum Ada Habit',
                        description:
                            'Buat kebiasaan Harian, Selang 1 Hari (dengan hari istirahat otomatis), atau Hari Tertentu.',
                        action: FilledButton.icon(
                          onPressed: () => _showHabitDialog(context, ref),
                          icon: const Icon(Icons.add_rounded),
                          label: const Text('Tambah Habit'),
                        ),
                      ),
                    ),
                  ],
                );
              }

              return ListView.builder(
                padding: const EdgeInsets.only(top: 8, bottom: 96),
                itemCount: habits.length,
                itemBuilder: (context, index) {
                  final habit = habits[index];
                  final habitLogs =
                      logs.where((l) => l.habitId == habit.id).toList();
                  final report = streakEngine.evaluate(
                    habit,
                    habitLogs,
                    todayYmd: todayYmd,
                  );

                  return AwakenPageBody(
                    child: _HabitCard(
                      habit: habit,
                      report: report,
                      onTapDetail: () => _showHabitDetailSheet(
                        context: context,
                        habit: habit,
                        report: report,
                      ),
                      onCheckIn: () async {
                        try {
                          await ref.read(habitRepositoryProvider).upsertHabitLog(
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
                      onFreeze: () async {
                        try {
                          await ref
                              .read(habitRepositoryProvider)
                              .applyStreakFreeze(
                                habit: habit,
                                logDate: todayYmd,
                              );
                          invalidateAllData(ref);
                          if (context.mounted) {
                            ScaffoldMessenger.of(context).showSnackBar(
                              SnackBar(
                                content: Text(
                                  'Streak Freeze diterapkan untuk ${habit.title}.',
                                ),
                              ),
                            );
                          }
                        } catch (e) {
                          if (context.mounted) {
                            ScaffoldMessenger.of(context).showSnackBar(
                              SnackBar(content: Text('$e')),
                            );
                          }
                        }
                      },
                      onEdit: () =>
                          _showHabitDialog(context, ref, existing: habit),
                      onDelete: () async {
                        await ref
                            .read(habitRepositoryProvider)
                            .softDeleteHabit(habit.id);
                        invalidateAllData(ref);
                      },
                    ),
                  );
                },
              );
            },
            loading: () => const Center(child: CircularProgressIndicator()),
            error: (e, _) => Center(child: Text('Gagal memuat log habit: $e')),
          ),
          loading: () => const Center(child: CircularProgressIndicator()),
          error: (e, _) => Center(child: Text('Gagal memuat habit: $e')),
        ),
      ),
    );
  }

  void _showHabitDetailSheet({
    required BuildContext context,
    required HabitModel habit,
    required HabitStreakReport report,
  }) {
    showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      showDragHandle: true,
      builder: (sheetContext) {
        var show90Days = false;
        return StatefulBuilder(
          builder: (context, setModalState) {
            final t = context.tokens;
            final cells = show90Days ? report.heatmap90 : report.heatmap28;
            return SafeArea(
              child: DraggableScrollableSheet(
                expand: false,
                initialChildSize: 0.72,
                minChildSize: 0.5,
                maxChildSize: 0.92,
                builder: (context, scrollController) {
                  return ListView(
                    controller: scrollController,
                    padding: const EdgeInsets.fromLTRB(20, 4, 20, 24),
                    children: <Widget>[
                      Text(
                        habit.title,
                        style: Theme.of(context)
                            .textTheme
                            .headlineSmall
                            ?.copyWith(fontWeight: FontWeight.w800),
                      ),
                      const SizedBox(height: 10),
                      Wrap(
                        spacing: 8,
                        runSpacing: 6,
                        children: <Widget>[
                          AwakenStatusBadge(
                            label: habit.scheduleType.label,
                            icon: Icons.repeat_rounded,
                            color: t.primary,
                          ),
                          AwakenStatusBadge(
                            label: 'Streak: ${report.currentStreak} hari',
                            icon: Icons.local_fire_department_rounded,
                            color: t.warning,
                          ),
                          AwakenStatusBadge(
                            label: 'Terbaik: ${report.bestStreak} hari',
                            icon: Icons.emoji_events_rounded,
                            color: t.accent,
                          ),
                          AwakenStatusBadge(
                            label: 'Total Selesai: ${report.totalDone}',
                            icon: Icons.check_circle_outline_rounded,
                            color: t.textMuted,
                          ),
                        ],
                      ),
                      const SizedBox(height: 18),
                      Row(
                        children: <Widget>[
                          Expanded(
                            child: Text(
                              'Heatmap Konsistensi',
                              style: Theme.of(context)
                                  .textTheme
                                  .titleMedium
                                  ?.copyWith(fontWeight: FontWeight.w700),
                            ),
                          ),
                          SegmentedButton<bool>(
                            segments: const <ButtonSegment<bool>>[
                              ButtonSegment<bool>(
                                value: false,
                                label: Text('28 Hari'),
                              ),
                              ButtonSegment<bool>(
                                value: true,
                                label: Text('90 Hari'),
                              ),
                            ],
                            selected: <bool>{show90Days},
                            onSelectionChanged: (sel) {
                              setModalState(() => show90Days = sel.first);
                            },
                          ),
                        ],
                      ),
                      const SizedBox(height: 12),
                      GridView.builder(
                        shrinkWrap: true,
                        physics: const NeverScrollableScrollPhysics(),
                        gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
                          crossAxisCount: show90Days ? 10 : 7,
                          mainAxisSpacing: 6,
                          crossAxisSpacing: 6,
                        ),
                        itemCount: cells.length,
                        itemBuilder: (context, idx) {
                          final cell = cells[idx];
                          final color = _heatmapColor(context, cell.status);
                          return Tooltip(
                            message:
                                '${cell.dateYmd}: ${_statusLabel(cell.status)}',
                            child: Container(
                              decoration: BoxDecoration(
                                color: color,
                                borderRadius: BorderRadius.circular(6),
                              ),
                            ),
                          );
                        },
                      ),
                      const SizedBox(height: 12),
                      Wrap(
                        spacing: 12,
                        runSpacing: 6,
                        children: <Widget>[
                          _LegendDot(
                            color: _heatmapColor(context, HeatmapCellStatus.done),
                            label: 'Selesai',
                          ),
                          _LegendDot(
                            color: _heatmapColor(context, HeatmapCellStatus.rest),
                            label: 'Istirahat',
                          ),
                          _LegendDot(
                            color:
                                _heatmapColor(context, HeatmapCellStatus.frozen),
                            label: 'Beku (Freeze)',
                          ),
                          _LegendDot(
                            color:
                                _heatmapColor(context, HeatmapCellStatus.missed),
                            label: 'Terlewat',
                          ),
                          _LegendDot(
                            color:
                                _heatmapColor(context, HeatmapCellStatus.pending),
                            label: 'Belum',
                          ),
                        ],
                      ),
                      const SizedBox(height: 20),
                      Text(
                        'Lencana Capaian',
                        style: Theme.of(context)
                            .textTheme
                            .titleMedium
                            ?.copyWith(fontWeight: FontWeight.w700),
                      ),
                      const SizedBox(height: 10),
                      Wrap(
                        spacing: 8,
                        runSpacing: 8,
                        children: AppConstants.streakMilestones.map((milestone) {
                          final earned = report.earnedBadges.contains(milestone);
                          return AwakenStatusBadge(
                            label: '$milestone Hari',
                            icon: earned
                                ? Icons.workspace_premium_rounded
                                : Icons.lock_outline_rounded,
                            color: earned ? t.warning : t.textMuted,
                          );
                        }).toList(),
                      ),
                    ],
                  );
                },
              ),
            );
          },
        );
      },
    );
  }

  Future<void> _showHabitDialog(
    BuildContext context,
    WidgetRef ref, {
    HabitModel? existing,
  }) async {
    final titleCtrl = TextEditingController(text: existing?.title ?? '');
    final categoryCtrl =
        TextEditingController(text: existing?.category ?? 'Kesehatan');
    final startDateCtrl = TextEditingController(
      text: existing?.startDate ?? DateTimeUtils.todayLocalYmd(),
    );
    final freezeCtrl = TextEditingController(
      text: (existing?.freezeQuota ?? 1).toString(),
    );
    var scheduleType = existing?.scheduleType ?? HabitScheduleType.daily;
    final selectedWeekdays = <int>{
      ...((existing?.scheduleConfig['weekdays'] as List<dynamic>?)
              ?.map((e) => (e as num).toInt()) ??
          const <int>[1, 3, 5]),
    };
    String? errorText;

    await showDialog<void>(
      context: context,
      builder: (dialogContext) {
        return StatefulBuilder(
          builder: (context, setLocalState) {
            return AlertDialog(
              title: Text(existing == null ? 'Tambah Habit' : 'Edit Habit'),
              content: SingleChildScrollView(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    TextField(
                      controller: titleCtrl,
                      decoration: const InputDecoration(
                        labelText: 'Nama Habit',
                        hintText: 'Contoh: Workout, Baca Buku, Bangun Pagi',
                      ),
                    ),
                    const SizedBox(height: 12),
                    TextField(
                      controller: categoryCtrl,
                      decoration: const InputDecoration(labelText: 'Kategori'),
                    ),
                    const SizedBox(height: 12),
                    DropdownButtonFormField<HabitScheduleType>(
                      initialValue: scheduleType,
                      decoration: const InputDecoration(labelText: 'Pola Jadwal'),
                      items: HabitScheduleType.values
                          .map(
                            (t) => DropdownMenuItem<HabitScheduleType>(
                              value: t,
                              child: Text(t.label),
                            ),
                          )
                          .toList(),
                      onChanged: (v) {
                        if (v != null) setLocalState(() => scheduleType = v);
                      },
                    ),
                    const SizedBox(height: 12),
                    TextField(
                      controller: startDateCtrl,
                      decoration: InputDecoration(
                        labelText: scheduleType == HabitScheduleType.alternateDay
                            ? 'Tanggal Jangkar / Mulai (YYYY-MM-DD)'
                            : 'Tanggal Mulai (YYYY-MM-DD)',
                      ),
                    ),
                    if (scheduleType == HabitScheduleType.specificDays) ...<Widget>[
                      const SizedBox(height: 12),
                      const Text(
                        'Pilih Hari Aktif:',
                        style: TextStyle(fontWeight: FontWeight.w600),
                      ),
                      const SizedBox(height: 6),
                      Wrap(
                        spacing: 6,
                        runSpacing: 6,
                        children: _weekdays.map((w) {
                          final selected = selectedWeekdays.contains(w.day);
                          return FilterChip(
                            label: Text(w.short),
                            selected: selected,
                            onSelected: (val) {
                              setLocalState(() {
                                if (val) {
                                  selectedWeekdays.add(w.day);
                                } else {
                                  selectedWeekdays.remove(w.day);
                                }
                              });
                            },
                          );
                        }).toList(),
                      ),
                    ],
                    const SizedBox(height: 12),
                    TextField(
                      controller: freezeCtrl,
                      keyboardType: TextInputType.number,
                      decoration: const InputDecoration(
                        labelText: 'Kuota Streak Freeze (per 7 hari)',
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
                    final title = titleCtrl.text.trim();
                    final startDate = startDateCtrl.text.trim();
                    final freezeQuota = int.tryParse(freezeCtrl.text.trim()) ?? -1;

                    if (title.isEmpty) {
                      setLocalState(() => errorText = 'Nama habit wajib diisi.');
                      return;
                    }
                    if (!DateTimeUtils.isValidDateYmd(startDate)) {
                      setLocalState(
                        () => errorText = 'Format tanggal harus YYYY-MM-DD.',
                      );
                      return;
                    }
                    if (freezeQuota < 0 || freezeQuota > 7) {
                      setLocalState(
                        () => errorText = 'Kuota freeze harus antara 0 sampai 7.',
                      );
                      return;
                    }
                    if (scheduleType == HabitScheduleType.specificDays &&
                        selectedWeekdays.isEmpty) {
                      setLocalState(
                        () => errorText = 'Pilih minimal 1 hari aktif.',
                      );
                      return;
                    }

                    final scheduleConfig = switch (scheduleType) {
                      HabitScheduleType.daily => const <String, dynamic>{},
                      HabitScheduleType.alternateDay => <String, dynamic>{
                          'anchor_date': startDate,
                        },
                      HabitScheduleType.specificDays => <String, dynamic>{
                          'weekdays': selectedWeekdays.toList()..sort(),
                        },
                    };

                    final repo = ref.read(habitRepositoryProvider);
                    if (existing == null) {
                      await repo.createHabit(
                        title: title,
                        category: categoryCtrl.text.trim().isEmpty
                            ? 'general'
                            : categoryCtrl.text.trim(),
                        scheduleType: scheduleType,
                        scheduleConfig: scheduleConfig,
                        startDate: startDate,
                        freezeQuota: freezeQuota,
                      );
                    } else {
                      await repo.updateHabit(
                        existing.copyWith(
                          title: title,
                          category: categoryCtrl.text.trim().isEmpty
                              ? 'general'
                              : categoryCtrl.text.trim(),
                          scheduleType: scheduleType,
                          scheduleConfig: scheduleConfig,
                          startDate: startDate,
                          freezeQuota: freezeQuota,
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

  static Color _heatmapColor(BuildContext context, HeatmapCellStatus status) {
    final t = context.tokens;
    return switch (status) {
      HeatmapCellStatus.done => t.accent,
      HeatmapCellStatus.rest => t.primary.withValues(alpha: 0.45),
      HeatmapCellStatus.frozen => const Color(0xFF06B6D4),
      HeatmapCellStatus.missed => t.danger.withValues(alpha: 0.75),
      HeatmapCellStatus.pending => t.surfaceSubtle,
    };
  }

  static String _statusLabel(HeatmapCellStatus status) {
    return switch (status) {
      HeatmapCellStatus.done => 'Selesai',
      HeatmapCellStatus.rest => 'Istirahat',
      HeatmapCellStatus.frozen => 'Beku',
      HeatmapCellStatus.missed => 'Terlewat',
      HeatmapCellStatus.pending => 'Belum',
    };
  }
}

class _HabitCard extends StatelessWidget {
  final HabitModel habit;
  final HabitStreakReport report;
  final VoidCallback onTapDetail;
  final VoidCallback onCheckIn;
  final VoidCallback onFreeze;
  final VoidCallback onEdit;
  final VoidCallback onDelete;

  const _HabitCard({
    required this.habit,
    required this.report,
    required this.onTapDetail,
    required this.onCheckIn,
    required this.onFreeze,
    required this.onEdit,
    required this.onDelete,
  });

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final status = report.todayEffectiveStatus;
    final (statusColor, statusIcon) = switch (status) {
      HeatmapCellStatus.done => (t.accent, Icons.check_circle_rounded),
      HeatmapCellStatus.rest => (t.primary, Icons.bedtime_rounded),
      HeatmapCellStatus.frozen => (const Color(0xFF06B6D4), Icons.ac_unit_rounded),
      HeatmapCellStatus.missed => (t.danger, Icons.error_outline_rounded),
      HeatmapCellStatus.pending => (t.warning, Icons.schedule_rounded),
    };
    final statusText = HabitsScreen._statusLabel(status);
    final canActToday = status == HeatmapCellStatus.pending ||
        status == HeatmapCellStatus.missed;
    final last7 = report.heatmap28.length >= 7
        ? report.heatmap28.sublist(report.heatmap28.length - 7)
        : report.heatmap28;

    return Padding(
      padding: const EdgeInsets.only(bottom: AwakenSpace.md),
      child: AwakenSurfaceCard(
        onTap: onTapDetail,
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
                        habit.title,
                        style: Theme.of(context)
                            .textTheme
                            .titleMedium
                            ?.copyWith(fontWeight: FontWeight.w700),
                      ),
                      const SizedBox(height: 6),
                      Wrap(
                        spacing: 6,
                        runSpacing: 4,
                        children: <Widget>[
                          AwakenStatusBadge(
                            compact: true,
                            label: habit.scheduleType.label,
                            icon: Icons.repeat_rounded,
                            color: t.primary,
                          ),
                          AwakenStatusBadge(
                            compact: true,
                            label: statusText,
                            icon: statusIcon,
                            color: statusColor,
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
                PopupMenuButton<String>(
                  onSelected: (v) {
                    if (v == 'detail') onTapDetail();
                    if (v == 'edit') onEdit();
                    if (v == 'delete') onDelete();
                  },
                  itemBuilder: (context) => const <PopupMenuEntry<String>>[
                    PopupMenuItem<String>(
                      value: 'detail',
                      child: Text('Heatmap & Lencana'),
                    ),
                    PopupMenuItem<String>(
                      value: 'edit',
                      child: Text('Edit Habit'),
                    ),
                    PopupMenuItem<String>(
                      value: 'delete',
                      child: Text('Hapus'),
                    ),
                  ],
                ),
              ],
            ),
            const SizedBox(height: 12),
            Row(
              children: <Widget>[
                Icon(
                  Icons.local_fire_department_rounded,
                  size: 18,
                  color: t.warning,
                ),
                const SizedBox(width: 4),
                Text(
                  '${report.currentStreak} hari',
                  style: AwakenTheme.tabular(
                    const TextStyle(fontWeight: FontWeight.w800),
                  ),
                ),
                const SizedBox(width: 14),
                Icon(
                  Icons.emoji_events_rounded,
                  size: 18,
                  color: t.accent,
                ),
                const SizedBox(width: 4),
                Text(
                  'Terbaik ${report.bestStreak} hari',
                  style: AwakenTheme.tabular(
                    Theme.of(context).textTheme.bodyMedium,
                  ),
                ),
                const Spacer(),
                Row(
                  children: last7
                      .map(
                        (c) => Container(
                          width: 10,
                          height: 10,
                          margin: const EdgeInsets.only(left: 3),
                          decoration: BoxDecoration(
                            color: HabitsScreen._heatmapColor(context, c.status),
                            borderRadius: BorderRadius.circular(3),
                          ),
                        ),
                      )
                      .toList(),
                ),
              ],
            ),
            const SizedBox(height: 12),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: <Widget>[
                FilledButton.icon(
                  onPressed: canActToday ? onCheckIn : null,
                  icon: const Icon(Icons.check_rounded, size: 18),
                  label: Text(
                    status == HeatmapCellStatus.done
                        ? 'Sudah Selesai'
                        : 'Tandai Selesai',
                  ),
                ),
                OutlinedButton.icon(
                  onPressed: canActToday && report.remainingFreezeQuota > 0
                      ? onFreeze
                      : null,
                  icon: const Icon(Icons.ac_unit_rounded, size: 18),
                  label: Text(
                    'Streak Freeze (sisa ${report.remainingFreezeQuota})',
                  ),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

class _LegendDot extends StatelessWidget {
  final Color color;
  final String label;

  const _LegendDot({required this.color, required this.label});

  @override
  Widget build(BuildContext context) {
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        Container(
          width: 12,
          height: 12,
          decoration: BoxDecoration(
            color: color,
            borderRadius: BorderRadius.circular(3),
          ),
        ),
        const SizedBox(width: 5),
        Text(label, style: Theme.of(context).textTheme.bodySmall),
      ],
    );
  }
}
