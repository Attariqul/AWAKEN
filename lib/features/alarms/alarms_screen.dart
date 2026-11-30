import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../core/constants/app_constants.dart';
import '../../core/providers/app_providers.dart';
import '../../core/utils/date_time_utils.dart';
import '../../data/models/alarm_model.dart';
import '../../data/models/habit_model.dart';
import '../../domain/services/alarm_scheduler.dart';

/// Modul Manajemen Alarm, Pengaturan Profil Senyap Kuliah, dan tautan Diagnostik HyperOS.
class AlarmsScreen extends ConsumerWidget {
  const AlarmsScreen({super.key});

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
    final alarmsAsync = ref.watch(alarmsProvider);
    final habitsAsync = ref.watch(habitsProvider);
    final quietHoursAsync = ref.watch(quietHoursProvider);

    final habits = habitsAsync.valueOrNull ?? const <HabitModel>[];
    final habitTitleById = <String, String>{
      for (final h in habits) h.id: h.title,
    };
    final quietHours = quietHoursAsync.valueOrNull ??
        const QuietHoursConfig(
          enabled: false,
          weekdays: <int>[1, 2, 3, 4],
          startHhmm: '07:30',
          endHhmm: '16:00',
        );

    return Scaffold(
      appBar: AppBar(
        title: const Text('Alarm'),
        actions: <Widget>[
          IconButton(
            tooltip: 'Profil Senyap Kuliah',
            icon: Icon(
              quietHours.enabled
                  ? Icons.do_not_disturb_on_rounded
                  : Icons.do_not_disturb_off_outlined,
            ),
            onPressed: () => _showQuietHoursDialog(context, ref, quietHours),
          ),
          IconButton(
            tooltip: 'Cek Kesehatan Alarm HyperOS',
            icon: const Icon(Icons.health_and_safety_outlined),
            onPressed: () => context.go('/alarms/diagnostics'),
          ),
          const SizedBox(width: 8),
        ],
      ),
      floatingActionButton: FloatingActionButton.extended(
        onPressed: () => _showAlarmDialog(context, ref, habits: habits),
        icon: const Icon(Icons.add_alarm_rounded),
        label: const Text('Tambah Alarm'),
      ),
      body: RefreshIndicator(
        onRefresh: () async => invalidateAllData(ref),
        child: ListView(
          padding: const EdgeInsets.fromLTRB(16, 8, 16, 96),
          children: <Widget>[
            // Banner Diagnostik HyperOS & Profil Senyap Kuliah
            Card(
              child: Padding(
                padding: const EdgeInsets.all(14),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Row(
                      children: <Widget>[
                        const Icon(Icons.school_outlined),
                        const SizedBox(width: 10),
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: <Widget>[
                              const Text(
                                'Profil Senyap Kuliah',
                                style: TextStyle(fontWeight: FontWeight.w700),
                              ),
                              Text(
                                quietHours.enabled
                                    ? 'Aktif (${_formatWeekdays(quietHours.weekdays)} · ${quietHours.startHhmm}–${quietHours.endHhmm})'
                                    : 'Nonaktif — ketuk Atur untuk menjadwalkan jam kuliah (Sen–Kam)',
                                style: Theme.of(context).textTheme.bodySmall,
                              ),
                            ],
                          ),
                        ),
                        TextButton(
                          onPressed: () =>
                              _showQuietHoursDialog(context, ref, quietHours),
                          child: const Text('Atur'),
                        ),
                      ],
                    ),
                    const Divider(height: 18),
                    Row(
                      children: <Widget>[
                        const Icon(Icons.shield_outlined),
                        const SizedBox(width: 10),
                        const Expanded(
                          child: Text(
                            'Cek Kesehatan Alarm HyperOS (POCO F6 / Android)',
                            style: TextStyle(fontWeight: FontWeight.w600),
                          ),
                        ),
                        FilledButton.tonal(
                          onPressed: () => context.go('/alarms/diagnostics'),
                          child: const Text('Cek'),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(height: 12),

            alarmsAsync.when(
              data: (alarms) {
                if (alarms.isEmpty) {
                  return Card(
                    child: Padding(
                      padding: const EdgeInsets.all(24),
                      child: Column(
                        children: <Widget>[
                          const Icon(
                            Icons.alarm_add_rounded,
                            size: 46,
                            color: Color(0xFF4F46E5),
                          ),
                          const SizedBox(height: 10),
                          Text(
                            'Belum Ada Alarm',
                            style: Theme.of(context)
                                .textTheme
                                .titleMedium
                                ?.copyWith(fontWeight: FontWeight.w700),
                          ),
                          const SizedBox(height: 6),
                          const Text(
                            'Tambahkan alarm bangun pagi atau pengingat habit dengan Sync Dismiss antar perangkat LAN.',
                            textAlign: TextAlign.center,
                          ),
                          const SizedBox(height: 14),
                          FilledButton.icon(
                            onPressed: () =>
                                _showAlarmDialog(context, ref, habits: habits),
                            icon: const Icon(Icons.add_alarm_rounded),
                            label: const Text('Tambah Alarm'),
                          ),
                        ],
                      ),
                    ),
                  );
                }

                return Column(
                  children: alarms.map((alarm) {
                    final linkedHabitTitle = alarm.linkedHabitId != null
                        ? habitTitleById[alarm.linkedHabitId!]
                        : null;
                    final nextTrigger = alarm.enabled
                        ? AlarmScheduler.computeNextTrigger(
                            alarm,
                            DateTime.now(),
                            quietHours: quietHours,
                          )
                        : null;

                    return Card(
                      margin: const EdgeInsets.only(bottom: 12),
                      child: Padding(
                        padding: const EdgeInsets.all(16),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: <Widget>[
                            Row(
                              crossAxisAlignment: CrossAxisAlignment.center,
                              children: <Widget>[
                                Expanded(
                                  child: Column(
                                    crossAxisAlignment: CrossAxisAlignment.start,
                                    children: <Widget>[
                                      Text(
                                        alarm.timeHhmm,
                                        style: Theme.of(context)
                                            .textTheme
                                            .headlineMedium
                                            ?.copyWith(
                                              fontWeight: FontWeight.w800,
                                              color: alarm.enabled
                                                  ? Theme.of(context)
                                                      .colorScheme
                                                      .primary
                                                  : Theme.of(context)
                                                      .colorScheme
                                                      .outline,
                                            ),
                                      ),
                                      const SizedBox(height: 2),
                                      Text(
                                        alarm.title,
                                        style: Theme.of(context)
                                            .textTheme
                                            .titleMedium
                                            ?.copyWith(
                                              fontWeight: FontWeight.w600,
                                            ),
                                      ),
                                      if (nextTrigger != null)
                                        Text(
                                          'Jadwal berikutnya: ${_formatLocalDateTime(nextTrigger)}',
                                          style: Theme.of(context)
                                              .textTheme
                                              .bodySmall,
                                        ),
                                    ],
                                  ),
                                ),
                                Switch(
                                  value: alarm.enabled,
                                  onChanged: (enabled) async {
                                    await ref
                                        .read(alarmRepositoryProvider)
                                        .toggleAlarm(alarm.id, enabled);
                                    invalidateAllData(ref);
                                    await _reschedule(ref, quietHours);
                                  },
                                ),
                                PopupMenuButton<String>(
                                  onSelected: (action) async {
                                    if (action == 'edit') {
                                      await _showAlarmDialog(
                                        context,
                                        ref,
                                        habits: habits,
                                        existing: alarm,
                                      );
                                    } else if (action == 'delete') {
                                      await ref
                                          .read(alarmRepositoryProvider)
                                          .softDeleteAlarm(alarm.id);
                                      invalidateAllData(ref);
                                      await _reschedule(ref, quietHours);
                                    }
                                  },
                                  itemBuilder: (context) =>
                                      const <PopupMenuEntry<String>>[
                                    PopupMenuItem<String>(
                                      value: 'edit',
                                      child: Text('Edit Alarm'),
                                    ),
                                    PopupMenuItem<String>(
                                      value: 'delete',
                                      child: Text('Hapus'),
                                    ),
                                  ],
                                ),
                              ],
                            ),
                            const SizedBox(height: 10),
                            Wrap(
                              spacing: 8,
                              runSpacing: 6,
                              children: <Widget>[
                                Chip(
                                  label: Text(alarm.repeatRule.label),
                                  visualDensity: VisualDensity.compact,
                                ),
                                Chip(
                                  label: Text('Snooze ${alarm.snoozeMin} mnt'),
                                  visualDensity: VisualDensity.compact,
                                ),
                                if (alarm.syncDismiss)
                                  const Chip(
                                    avatar: Icon(Icons.sync_rounded, size: 16),
                                    label: Text('Sync Dismiss'),
                                    visualDensity: VisualDensity.compact,
                                  ),
                                if (linkedHabitTitle != null)
                                  Chip(
                                    avatar: const Icon(
                                      Icons.local_fire_department_rounded,
                                      size: 16,
                                    ),
                                    label: Text('Habit: $linkedHabitTitle'),
                                    visualDensity: VisualDensity.compact,
                                  ),
                              ],
                            ),
                          ],
                        ),
                      ),
                    );
                  }).toList(),
                );
              },
              loading: () => const Center(child: CircularProgressIndicator()),
              error: (e, _) => Center(child: Text('Gagal memuat alarm: $e')),
            ),
          ],
        ),
      ),
    );
  }

  Future<void> _reschedule(WidgetRef ref, QuietHoursConfig quietHours) async {
    try {
      final alarms = await ref.read(alarmRepositoryProvider).getAlarms();
      await ref.read(alarmSchedulerProvider).syncScheduledAlarms(
            alarms,
            quietHours: quietHours,
          );
    } catch (_) {}
  }

  Future<void> _showAlarmDialog(
    BuildContext context,
    WidgetRef ref, {
    required List<HabitModel> habits,
    AlarmModel? existing,
  }) async {
    final titleCtrl = TextEditingController(text: existing?.title ?? '');
    final timeCtrl = TextEditingController(text: existing?.timeHhmm ?? '06:00');
    final snoozeCtrl =
        TextEditingController(text: (existing?.snoozeMin ?? 5).toString());
    final anchorCtrl = TextEditingController(
      text: (existing?.repeatConfig['anchor_date'] as String?) ??
          DateTimeUtils.todayLocalYmd(),
    );
    var repeatRule = existing?.repeatRule ?? AlarmRepeatRule.daily;
    var syncDismiss = existing?.syncDismiss ?? true;
    String? linkedHabitId = existing?.linkedHabitId;
    final selectedWeekdays = <int>{
      ...((existing?.repeatConfig['weekdays'] as List<dynamic>?)
              ?.map((e) => (e as num).toInt()) ??
          const <int>[1, 2, 3, 4, 5]),
    };
    String? errorText;

    await showDialog<void>(
      context: context,
      builder: (dialogContext) {
        return StatefulBuilder(
          builder: (context, setLocalState) {
            return AlertDialog(
              title: Text(existing == null ? 'Tambah Alarm' : 'Edit Alarm'),
              content: SingleChildScrollView(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    TextField(
                      controller: titleCtrl,
                      decoration: const InputDecoration(
                        labelText: 'Judul Alarm',
                        hintText: 'Contoh: Bangun Pagi, Minum Air',
                      ),
                    ),
                    const SizedBox(height: 12),
                    TextField(
                      controller: timeCtrl,
                      decoration: const InputDecoration(
                        labelText: 'Jam (HH:MM 24-jam)',
                        hintText: '06:30',
                      ),
                    ),
                    const SizedBox(height: 12),
                    DropdownButtonFormField<AlarmRepeatRule>(
                      initialValue: repeatRule,
                      decoration: const InputDecoration(labelText: 'Pengulangan'),
                      items: AlarmRepeatRule.values
                          .map(
                            (r) => DropdownMenuItem<AlarmRepeatRule>(
                              value: r,
                              child: Text(r.label),
                            ),
                          )
                          .toList(),
                      onChanged: (v) {
                        if (v != null) setLocalState(() => repeatRule = v);
                      },
                    ),
                    if (repeatRule == AlarmRepeatRule.alternateDay) ...<Widget>[
                      const SizedBox(height: 12),
                      TextField(
                        controller: anchorCtrl,
                        decoration: const InputDecoration(
                          labelText: 'Tanggal Jangkar (YYYY-MM-DD)',
                        ),
                      ),
                    ],
                    if (repeatRule == AlarmRepeatRule.specificDays) ...<Widget>[
                      const SizedBox(height: 12),
                      Wrap(
                        spacing: 6,
                        runSpacing: 6,
                        children: _weekdays.map((w) {
                          return FilterChip(
                            label: Text(w.short),
                            selected: selectedWeekdays.contains(w.day),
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
                      controller: snoozeCtrl,
                      keyboardType: TextInputType.number,
                      decoration: const InputDecoration(
                        labelText: 'Snooze (1–60 menit)',
                      ),
                    ),
                    const SizedBox(height: 12),
                    DropdownButtonFormField<String?>(
                      initialValue: habits.any((h) => h.id == linkedHabitId)
                          ? linkedHabitId
                          : null,
                      decoration: const InputDecoration(
                        labelText: 'Tautkan ke Habit (opsional)',
                      ),
                      items: <DropdownMenuItem<String?>>[
                        const DropdownMenuItem<String?>(
                          value: null,
                          child: Text('Tidak ditautkan'),
                        ),
                        ...habits.map(
                          (h) => DropdownMenuItem<String?>(
                            value: h.id,
                            child: Text(h.title),
                          ),
                        ),
                      ],
                      onChanged: (v) {
                        setLocalState(() => linkedHabitId = v);
                      },
                    ),
                    const SizedBox(height: 8),
                    SwitchListTile(
                      contentPadding: EdgeInsets.zero,
                      title: const Text('Sync Dismiss via LAN'),
                      subtitle: const Text(
                        'Matikan di satu perangkat, otomatis berhenti di perangkat lain.',
                      ),
                      value: syncDismiss,
                      onChanged: (v) => setLocalState(() => syncDismiss = v),
                    ),
                    if (errorText != null) ...<Widget>[
                      const SizedBox(height: 8),
                      Text(
                        errorText!,
                        style: TextStyle(
                          color: Theme.of(context).colorScheme.error,
                        ),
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
                    final timeHhmm = timeCtrl.text.trim();
                    final snooze = int.tryParse(snoozeCtrl.text.trim()) ?? 0;

                    if (title.isEmpty) {
                      setLocalState(() => errorText = 'Judul alarm wajib diisi.');
                      return;
                    }
                    if (!DateTimeUtils.isValidTimeHhmm(timeHhmm)) {
                      setLocalState(
                        () => errorText = 'Format jam harus HH:MM (00:00–23:59).',
                      );
                      return;
                    }
                    if (snooze < AppConstants.minSnoozeMinutes ||
                        snooze > AppConstants.maxSnoozeMinutes) {
                      setLocalState(
                        () => errorText = 'Durasi snooze harus 1 sampai 60 menit.',
                      );
                      return;
                    }
                    if (repeatRule == AlarmRepeatRule.specificDays &&
                        selectedWeekdays.isEmpty) {
                      setLocalState(
                        () => errorText = 'Pilih minimal 1 hari pengulangan.',
                      );
                      return;
                    }

                    final repeatConfig = switch (repeatRule) {
                      AlarmRepeatRule.once => const <String, dynamic>{},
                      AlarmRepeatRule.daily => const <String, dynamic>{},
                      AlarmRepeatRule.alternateDay => <String, dynamic>{
                          'anchor_date': anchorCtrl.text.trim(),
                        },
                      AlarmRepeatRule.specificDays => <String, dynamic>{
                          'weekdays': selectedWeekdays.toList()..sort(),
                        },
                    };

                    try {
                      final repo = ref.read(alarmRepositoryProvider);
                      if (existing == null) {
                        await repo.createAlarm(
                          title: title,
                          timeHhmm: timeHhmm,
                          repeatRule: repeatRule,
                          repeatConfig: repeatConfig,
                          snoozeMin: snooze,
                          syncDismiss: syncDismiss,
                          linkedHabitId: linkedHabitId,
                        );
                      } else {
                        await repo.updateAlarm(
                          existing.copyWith(
                            title: title,
                            timeHhmm: timeHhmm,
                            repeatRule: repeatRule,
                            repeatConfig: repeatConfig,
                            snoozeMin: snooze,
                            syncDismiss: syncDismiss,
                            linkedHabitId: linkedHabitId,
                            clearLinkedHabitId: linkedHabitId == null,
                          ),
                        );
                      }
                      invalidateAllData(ref);
                      final quiet = await ref.read(quietHoursProvider.future);
                      await _reschedule(ref, quiet);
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

  Future<void> _showQuietHoursDialog(
    BuildContext context,
    WidgetRef ref,
    QuietHoursConfig current,
  ) async {
    var enabled = current.enabled;
    final selectedWeekdays = <int>{...current.weekdays};
    final startCtrl = TextEditingController(text: current.startHhmm);
    final endCtrl = TextEditingController(text: current.endHhmm);
    String? errorText;

    await showDialog<void>(
      context: context,
      builder: (dialogContext) {
        return StatefulBuilder(
          builder: (context, setLocalState) {
            return AlertDialog(
              title: const Text('Profil Senyap Kuliah'),
              content: SingleChildScrollView(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    SwitchListTile(
                      contentPadding: EdgeInsets.zero,
                      title: const Text('Aktifkan Jam Senyap'),
                      subtitle: const Text(
                        'Alarm pada rentang jam kuliah akan dilewati secara otomatis.',
                      ),
                      value: enabled,
                      onChanged: (v) => setLocalState(() => enabled = v),
                    ),
                    const SizedBox(height: 8),
                    const Text(
                      'Hari Kuliah (default Sen–Kam):',
                      style: TextStyle(fontWeight: FontWeight.w600),
                    ),
                    const SizedBox(height: 6),
                    Wrap(
                      spacing: 6,
                      runSpacing: 6,
                      children: _weekdays.map((w) {
                        return FilterChip(
                          label: Text(w.short),
                          selected: selectedWeekdays.contains(w.day),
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
                    const SizedBox(height: 12),
                    TextField(
                      controller: startCtrl,
                      decoration: const InputDecoration(
                        labelText: 'Jam Mulai (HH:MM)',
                      ),
                    ),
                    const SizedBox(height: 12),
                    TextField(
                      controller: endCtrl,
                      decoration: const InputDecoration(
                        labelText: 'Jam Selesai (HH:MM)',
                      ),
                    ),
                    if (errorText != null) ...<Widget>[
                      const SizedBox(height: 8),
                      Text(
                        errorText!,
                        style: TextStyle(
                          color: Theme.of(context).colorScheme.error,
                        ),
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
                    final start = startCtrl.text.trim();
                    final end = endCtrl.text.trim();
                    if (!DateTimeUtils.isValidTimeHhmm(start) ||
                        !DateTimeUtils.isValidTimeHhmm(end)) {
                      setLocalState(
                        () => errorText = 'Jam mulai dan selesai harus HH:MM.',
                      );
                      return;
                    }
                    await saveQuietHoursConfig(
                      ref,
                      QuietHoursConfig(
                        enabled: enabled,
                        weekdays: selectedWeekdays.toList()..sort(),
                        startHhmm: start,
                        endHhmm: end,
                      ),
                    );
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

  static String _formatWeekdays(List<int> days) {
    const names = <int, String>{
      1: 'Sen',
      2: 'Sel',
      3: 'Rab',
      4: 'Kam',
      5: 'Jum',
      6: 'Sab',
      7: 'Min',
    };
    return days.map((d) => names[d] ?? '$d').join(', ');
  }

  static String _formatLocalDateTime(DateTime dt) {
    final l = dt.toLocal();
    final d = l.day.toString().padLeft(2, '0');
    final m = l.month.toString().padLeft(2, '0');
    final hh = l.hour.toString().padLeft(2, '0');
    final mm = l.minute.toString().padLeft(2, '0');
    return '$d/$m $hh:$mm';
  }
}
