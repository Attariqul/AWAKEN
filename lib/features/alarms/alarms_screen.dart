import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:path/path.dart' as p;
import 'package:path_provider/path_provider.dart';

import '../../core/constants/app_constants.dart';
import '../../core/providers/app_providers.dart';
import '../../core/theme/awaken_theme.dart';
import '../../core/utils/date_time_utils.dart';
import '../../core/widgets/awaken_ui.dart';
import '../../data/models/alarm_model.dart';
import '../../data/models/habit_model.dart';
import '../../data/models/schedule_item_model.dart';
import '../../data/repositories/schedule_repository.dart';
import '../../domain/services/alarm_scheduler.dart';
import 'excel_import_dialog.dart';

/// Modul Manajemen Alarm, Jadwal Mingguan (Import Excel), Profil Senyap Kuliah, dan Diagnostik HyperOS.
class AlarmsScreen extends ConsumerStatefulWidget {
  const AlarmsScreen({super.key});

  @override
  ConsumerState<AlarmsScreen> createState() => _AlarmsScreenState();
}

class _AlarmsScreenState extends ConsumerState<AlarmsScreen> {
  int _selectedTab = 0; // 0: Alarm, 1: Jadwal
  int? _dayFilter; // null = Semua, 1..7 = Senin..Minggu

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
  Widget build(BuildContext context) {
    final alarmsAsync = ref.watch(alarmsProvider);
    final habitsAsync = ref.watch(habitsProvider);
    final scheduleAsync = ref.watch(scheduleItemsProvider);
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
    final t = context.tokens;

    return Scaffold(
      appBar: AppBar(
        title: const Text('Alarm & Jadwal'),
        actions: <Widget>[
          IconButton(
            tooltip: 'Import Jadwal Excel (.xlsx / .csv)',
            icon: const Icon(Icons.table_view_rounded),
            onPressed: () => showExcelScheduleImportDialog(context, ref),
          ),
          IconButton(
            tooltip: 'Profil Senyap Kuliah',
            icon: Icon(
              quietHours.enabled
                  ? Icons.do_not_disturb_on_rounded
                  : Icons.do_not_disturb_off_outlined,
              color: quietHours.enabled ? t.warning : null,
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
        onPressed: () {
          if (_selectedTab == 0) {
            _showAlarmDialog(context, ref, habits: habits);
          } else {
            _showAddScheduleDialog(context, ref);
          }
        },
        icon: Icon(
          _selectedTab == 0 ? Icons.add_alarm_rounded : Icons.event_note_rounded,
        ),
        label: Text(_selectedTab == 0 ? 'Tambah Alarm' : 'Tambah Jadwal'),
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
                      label: Text('Alarm'),
                      icon: Icon(Icons.alarm_rounded),
                    ),
                    ButtonSegment<int>(
                      value: 1,
                      label: Text('Jadwal Mingguan'),
                      icon: Icon(Icons.calendar_month_rounded),
                    ),
                  ],
                  selected: <int>{_selectedTab},
                  onSelectionChanged: (selection) {
                    setState(() => _selectedTab = selection.first);
                  },
                ),
              ),
            ),
          ),
          Expanded(
            child: RefreshIndicator(
              onRefresh: () async => invalidateAllData(ref),
              child: _selectedTab == 0
                  ? _buildAlarmTab(
                      context: context,
                      alarmsAsync: alarmsAsync,
                      habits: habits,
                      habitTitleById: habitTitleById,
                      quietHours: quietHours,
                    )
                  : _buildScheduleTab(
                      context: context,
                      scheduleAsync: scheduleAsync,
                      quietHours: quietHours,
                    ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildAlarmTab({
    required BuildContext context,
    required AsyncValue<List<AlarmModel>> alarmsAsync,
    required List<HabitModel> habits,
    required Map<String, String> habitTitleById,
    required QuietHoursConfig quietHours,
  }) {
    final t = context.tokens;

    return ListView(
      padding: const EdgeInsets.only(top: 4, bottom: 96),
      children: <Widget>[
        AwakenPageBody(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              // Kartu Profil Senyap Kuliah & Diagnostik HyperOS
              AwakenSurfaceCard(
                padding: const EdgeInsets.all(16),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Row(
                      children: <Widget>[
                        Container(
                          width: 36,
                          height: 36,
                          decoration: BoxDecoration(
                            color: (quietHours.enabled ? t.warning : t.primary)
                                .withValues(alpha: 0.14),
                            borderRadius: BorderRadius.circular(10),
                          ),
                          child: Icon(
                            Icons.school_outlined,
                            size: 20,
                            color: quietHours.enabled ? t.warning : t.primary,
                          ),
                        ),
                        const SizedBox(width: 12),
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
                    const Padding(
                      padding: EdgeInsets.symmetric(vertical: 12),
                      child: Divider(),
                    ),
                    Row(
                      children: <Widget>[
                        Container(
                          width: 36,
                          height: 36,
                          decoration: BoxDecoration(
                            color: t.accent.withValues(alpha: 0.14),
                            borderRadius: BorderRadius.circular(10),
                          ),
                          child: Icon(
                            Icons.shield_outlined,
                            size: 20,
                            color: t.accent,
                          ),
                        ),
                        const SizedBox(width: 12),
                        const Expanded(
                          child: Text(
                            'Cek Kesehatan Alarm HyperOS (POCO F6 / Android)',
                            style: TextStyle(fontWeight: FontWeight.w600),
                          ),
                        ),
                        const SizedBox(width: 8),
                        FilledButton.tonal(
                          onPressed: () => context.go('/alarms/diagnostics'),
                          child: const Text('Cek'),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
              const SizedBox(height: AwakenSpace.md),

              alarmsAsync.when(
                data: (alarms) {
                  if (alarms.isEmpty) {
                    return AwakenEmptyState(
                      icon: Icons.alarm_add_rounded,
                      title: 'Belum Ada Alarm',
                      description:
                          'Tambahkan alarm bangun pagi, pengingat habit dengan Sync Dismiss LAN, atau impor jadwal kuliah dari Excel.',
                      action: Wrap(
                        spacing: 10,
                        runSpacing: 10,
                        alignment: WrapAlignment.center,
                        children: <Widget>[
                          FilledButton.icon(
                            onPressed: () =>
                                _showAlarmDialog(context, ref, habits: habits),
                            icon: const Icon(Icons.add_alarm_rounded),
                            label: const Text('Tambah Alarm'),
                          ),
                          OutlinedButton.icon(
                            onPressed: () =>
                                showExcelScheduleImportDialog(context, ref),
                            icon: const Icon(Icons.table_view_rounded),
                            label: const Text('Import dari Excel'),
                          ),
                        ],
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

                      return Padding(
                        padding: const EdgeInsets.only(bottom: AwakenSpace.md),
                        child: AwakenSurfaceCard(
                          borderColor: alarm.enabled
                              ? t.primary.withValues(alpha: 0.32)
                              : null,
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: <Widget>[
                              Row(
                                crossAxisAlignment: CrossAxisAlignment.center,
                                children: <Widget>[
                                  Expanded(
                                    child: Column(
                                      crossAxisAlignment:
                                          CrossAxisAlignment.start,
                                      children: <Widget>[
                                        Text(
                                          alarm.timeHhmm,
                                          style: AwakenTheme.tabular(
                                            Theme.of(context)
                                                .textTheme
                                                .headlineMedium
                                                ?.copyWith(
                                                  fontWeight: FontWeight.w900,
                                                  color: alarm.enabled
                                                      ? t.primary
                                                      : t.textMuted,
                                                ),
                                          ),
                                        ),
                                        const SizedBox(height: 2),
                                        Text(
                                          alarm.title,
                                          style: Theme.of(context)
                                              .textTheme
                                              .titleMedium
                                              ?.copyWith(
                                                fontWeight: FontWeight.w700,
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
                                      if (enabled) {
                                        await ref
                                            .read(alarmSchedulerProvider)
                                            .requestAndroidAlarmPermissions();
                                      }
                                      await ref
                                          .read(alarmRepositoryProvider)
                                          .toggleAlarm(alarm.id, enabled);
                                      invalidateAllData(ref);
                                      if (context.mounted) {
                                        await _reschedule(
                                          context,
                                          ref,
                                          quietHours,
                                        );
                                      }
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
                                        if (context.mounted) {
                                          await _reschedule(
                                            context,
                                            ref,
                                            quietHours,
                                          );
                                        }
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
                                  AwakenStatusBadge(
                                    compact: true,
                                    label: alarm.repeatRule.label,
                                    icon: Icons.repeat_rounded,
                                    color: t.primary,
                                  ),
                                  AwakenStatusBadge(
                                    compact: true,
                                    label: 'Snooze ${alarm.snoozeMin} mnt',
                                    icon: Icons.snooze_rounded,
                                    color: t.textMuted,
                                  ),
                                  if (alarm.syncDismiss)
                                    AwakenStatusBadge(
                                      compact: true,
                                      label: 'Sync Dismiss',
                                      icon: Icons.sync_rounded,
                                      color: t.accent,
                                    ),
                                  if (linkedHabitTitle != null)
                                    AwakenStatusBadge(
                                      compact: true,
                                      label: 'Habit: $linkedHabitTitle',
                                      icon: Icons.local_fire_department_rounded,
                                      color: t.warning,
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
      ],
    );
  }

  Widget _buildScheduleTab({
    required BuildContext context,
    required AsyncValue<List<ScheduleItemModel>> scheduleAsync,
    required QuietHoursConfig quietHours,
  }) {
    final t = context.tokens;

    return ListView(
      padding: const EdgeInsets.only(top: 4, bottom: 96),
      children: <Widget>[
        AwakenPageBody(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              // Banner Import Excel & Template
              AwakenSurfaceCard(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    AwakenSectionHeader(
                      icon: Icons.table_view_rounded,
                      iconColor: t.accent,
                      title: 'Import Jadwal dari Excel (.xlsx / .csv)',
                      subtitle:
                          'Unggah jadwal kuliah/kerja Anda dan sinkronkan ke perangkat lain lewat LAN.',
                    ),
                    const SizedBox(height: AwakenSpace.md),
                    Wrap(
                      spacing: 10,
                      runSpacing: 10,
                      children: <Widget>[
                        FilledButton.icon(
                          onPressed: () =>
                              showExcelScheduleImportDialog(context, ref),
                          icon: const Icon(Icons.upload_file_rounded, size: 18),
                          label: const Text('Import File Excel'),
                        ),
                        OutlinedButton.icon(
                          onPressed: () => _downloadTemplateDirect(context),
                          icon: const Icon(Icons.download_rounded, size: 18),
                          label: const Text('Unduh Template .xlsx'),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
              const SizedBox(height: AwakenSpace.md),

              // Filter Hari
              SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                child: Row(
                  children: <Widget>[
                    Padding(
                      padding: const EdgeInsets.only(right: 6),
                      child: ChoiceChip(
                        label: const Text('Semua'),
                        selected: _dayFilter == null,
                        onSelected: (_) => setState(() => _dayFilter = null),
                      ),
                    ),
                    ..._weekdays.map(
                      (w) => Padding(
                        padding: const EdgeInsets.only(right: 6),
                        child: ChoiceChip(
                          label: Text(w.short),
                          selected: _dayFilter == w.day,
                          onSelected: (_) => setState(() => _dayFilter = w.day),
                        ),
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(height: AwakenSpace.md),

              scheduleAsync.when(
                data: (items) {
                  final filtered = _dayFilter == null
                      ? items
                      : items.where((i) => i.dayOfWeek == _dayFilter).toList();

                  if (filtered.isEmpty) {
                    return AwakenEmptyState(
                      icon: Icons.calendar_today_rounded,
                      iconColor: t.accent,
                      title: items.isEmpty
                          ? 'Belum Ada Jadwal Tersimpan'
                          : 'Tidak Ada Jadwal di Hari Ini',
                      description: items.isEmpty
                          ? 'Gunakan tombol Import File Excel (.xlsx/.csv) atau Tambah Jadwal manual untuk mengisi agenda mingguan Anda.'
                          : 'Pilih filter "Semua" atau tambahkan jadwal baru untuk hari ini.',
                      action: FilledButton.icon(
                        onPressed: () =>
                            showExcelScheduleImportDialog(context, ref),
                        icon: const Icon(Icons.table_view_rounded),
                        label: const Text('Import dari Excel (.xlsx)'),
                      ),
                    );
                  }

                  // Kelompokkan per hari
                  final byDay = <int, List<ScheduleItemModel>>{};
                  for (final item in filtered) {
                    byDay
                        .putIfAbsent(item.dayOfWeek, () => <ScheduleItemModel>[])
                        .add(item);
                  }
                  final days = byDay.keys.toList()..sort();

                  return Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: days.map((day) {
                      final dayItems = byDay[day]!;
                      return Padding(
                        padding: const EdgeInsets.only(bottom: AwakenSpace.lg),
                        child: AwakenSurfaceCard(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: <Widget>[
                              Row(
                                children: <Widget>[
                                  AwakenStatusBadge(
                                    label: ScheduleItemModel.dayLabelFor(day),
                                    icon: Icons.today_rounded,
                                    color: t.primary,
                                  ),
                                  const Spacer(),
                                  Text(
                                    '${dayItems.length} agenda',
                                    style: Theme.of(context)
                                        .textTheme
                                        .bodySmall
                                        ?.copyWith(color: t.textMuted),
                                  ),
                                ],
                              ),
                              const SizedBox(height: AwakenSpace.md),
                              ...dayItems.map((item) {
                                return Container(
                                  margin: const EdgeInsets.only(bottom: 10),
                                  padding: const EdgeInsets.all(12),
                                  decoration: BoxDecoration(
                                    color: t.surfaceSubtle,
                                    borderRadius: BorderRadius.circular(
                                      AwakenSpace.radiusMd,
                                    ),
                                    border: Border.all(color: t.border),
                                  ),
                                  child: Row(
                                    crossAxisAlignment:
                                        CrossAxisAlignment.start,
                                    children: <Widget>[
                                      Container(
                                        padding: const EdgeInsets.symmetric(
                                          horizontal: 10,
                                          vertical: 6,
                                        ),
                                        decoration: BoxDecoration(
                                          color: t.primarySoft,
                                          borderRadius:
                                              BorderRadius.circular(8),
                                        ),
                                        child: Text(
                                          item.timeRangeLabel,
                                          style: AwakenTheme.tabular(
                                            TextStyle(
                                              fontSize: 12.5,
                                              fontWeight: FontWeight.w800,
                                              color: t.isDark
                                                  ? t.textPrimary
                                                  : t.primary,
                                            ),
                                          ),
                                        ),
                                      ),
                                      const SizedBox(width: 12),
                                      Expanded(
                                        child: Column(
                                          crossAxisAlignment:
                                              CrossAxisAlignment.start,
                                          children: <Widget>[
                                            Text(
                                              item.title,
                                              style: const TextStyle(
                                                fontWeight: FontWeight.w700,
                                                fontSize: 15,
                                              ),
                                            ),
                                            const SizedBox(height: 6),
                                            Wrap(
                                              spacing: 6,
                                              runSpacing: 4,
                                              children: <Widget>[
                                                AwakenStatusBadge(
                                                  compact: true,
                                                  label: item.category,
                                                  color: t.accent,
                                                ),
                                                if (item.location.isNotEmpty)
                                                  AwakenStatusBadge(
                                                    compact: true,
                                                    label: item.location,
                                                    icon: Icons.place_outlined,
                                                    color: t.textMuted,
                                                  ),
                                                if (item.linkedAlarmId != null)
                                                  AwakenStatusBadge(
                                                    compact: true,
                                                    label: 'Alarm Aktif',
                                                    icon: Icons.alarm_on_rounded,
                                                    color: t.primary,
                                                  ),
                                              ],
                                            ),
                                            if (item.note.isNotEmpty) ...<Widget>[
                                              const SizedBox(height: 6),
                                              Text(
                                                item.note,
                                                style: Theme.of(context)
                                                    .textTheme
                                                    .bodySmall,
                                              ),
                                            ],
                                          ],
                                        ),
                                      ),
                                      Column(
                                        mainAxisSize: MainAxisSize.min,
                                        children: <Widget>[
                                          if (item.linkedAlarmId == null)
                                            IconButton(
                                              tooltip:
                                                  'Buat Alarm untuk Jadwal Ini',
                                              icon: Icon(
                                                Icons.alarm_add_rounded,
                                                color: t.primary,
                                              ),
                                              onPressed: () =>
                                                  _createAlarmFromSchedule(
                                                context,
                                                item,
                                                quietHours,
                                              ),
                                            ),
                                          IconButton(
                                            tooltip: 'Hapus Jadwal',
                                            icon: const Icon(
                                              Icons.delete_outline_rounded,
                                              size: 20,
                                            ),
                                            onPressed: () async {
                                              await ref
                                                  .read(
                                                    scheduleRepositoryProvider,
                                                  )
                                                  .softDeleteScheduleItem(
                                                    item.id,
                                                  );
                                              invalidateAllData(ref);
                                            },
                                          ),
                                        ],
                                      ),
                                    ],
                                  ),
                                );
                              }),
                            ],
                          ),
                        ),
                      );
                    }).toList(),
                  );
                },
                loading: () => const Center(child: CircularProgressIndicator()),
                error: (e, _) => Center(child: Text('Gagal memuat jadwal: $e')),
              ),
            ],
          ),
        ),
      ],
    );
  }

  Future<void> _downloadTemplateDirect(BuildContext context) async {
    try {
      final bytes = ref.read(excelScheduleImporterProvider).buildTemplateXlsx();
      String? targetPath;
      try {
        final location = await getSaveLocation(
          suggestedName: 'template_jadwal_awaken.xlsx',
          acceptedTypeGroups: const <XTypeGroup>[
            XTypeGroup(label: 'Excel Workbook', extensions: <String>['xlsx']),
          ],
        );
        targetPath = location?.path;
      } catch (_) {
        targetPath = null;
      }
      if (targetPath == null || targetPath.isEmpty) {
        final docs = await getApplicationDocumentsDirectory();
        targetPath = p.join(docs.path, 'template_jadwal_awaken.xlsx');
      } else if (!targetPath.toLowerCase().endsWith('.xlsx')) {
        targetPath = '$targetPath.xlsx';
      }
      await File(targetPath).writeAsBytes(bytes, flush: true);
      if (!context.mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text('Template Excel tersimpan di:\n$targetPath'),
          duration: const Duration(seconds: 5),
        ),
      );
    } catch (e) {
      if (!context.mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text('Gagal menyimpan template: $e')),
      );
    }
  }

  Future<void> _createAlarmFromSchedule(
    BuildContext context,
    ScheduleItemModel item,
    QuietHoursConfig quietHours,
  ) async {
    try {
      final alarm = await ref.read(alarmRepositoryProvider).createAlarm(
            title: item.title,
            timeHhmm: item.startTime,
            repeatRule: AlarmRepeatRule.specificDays,
            repeatConfig: <String, dynamic>{
              'weekdays': <int>[item.dayOfWeek],
            },
            snoozeMin: 5,
            syncDismiss: true,
          );
      await ref
          .read(scheduleRepositoryProvider)
          .linkAlarm(item.id, alarm.id);
      invalidateAllData(ref);
      await ref.read(alarmSchedulerProvider).requestAndroidAlarmPermissions();
      if (context.mounted) {
        await _reschedule(context, ref, quietHours);
      }
      if (!context.mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(
            'Alarm "${item.title}" dibuat untuk ${item.dayLabel} pukul ${item.startTime}.',
          ),
        ),
      );
    } catch (e) {
      if (!context.mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text('Gagal membuat alarm: $e')),
      );
    }
  }

  Future<void> _showAddScheduleDialog(
    BuildContext context,
    WidgetRef ref,
  ) async {
    final titleCtrl = TextEditingController();
    final startCtrl = TextEditingController(text: '07:30');
    final endCtrl = TextEditingController(text: '09:10');
    final categoryCtrl = TextEditingController(text: 'Kuliah');
    final locationCtrl = TextEditingController();
    final noteCtrl = TextEditingController();
    var dayOfWeek = 1;
    String? errorText;

    await showDialog<void>(
      context: context,
      builder: (dialogContext) {
        return StatefulBuilder(
          builder: (context, setLocalState) {
            return AlertDialog(
              title: const Text('Tambah Jadwal'),
              content: SingleChildScrollView(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    TextField(
                      controller: titleCtrl,
                      decoration: const InputDecoration(
                        labelText: 'Judul Kegiatan',
                        hintText: 'Contoh: Pemrograman Mobile',
                      ),
                    ),
                    const SizedBox(height: 12),
                    DropdownButtonFormField<int>(
                      initialValue: dayOfWeek,
                      decoration: const InputDecoration(labelText: 'Hari'),
                      items: _weekdays
                          .map(
                            (w) => DropdownMenuItem<int>(
                              value: w.day,
                              child: Text(ScheduleItemModel.dayLabelFor(w.day)),
                            ),
                          )
                          .toList(),
                      onChanged: (v) {
                        if (v != null) setLocalState(() => dayOfWeek = v);
                      },
                    ),
                    const SizedBox(height: 12),
                    Row(
                      children: <Widget>[
                        Expanded(
                          child: TextField(
                            controller: startCtrl,
                            decoration: const InputDecoration(
                              labelText: 'Mulai (HH:MM)',
                            ),
                          ),
                        ),
                        const SizedBox(width: 10),
                        Expanded(
                          child: TextField(
                            controller: endCtrl,
                            decoration: const InputDecoration(
                              labelText: 'Selesai (HH:MM)',
                            ),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 12),
                    TextField(
                      controller: categoryCtrl,
                      decoration: const InputDecoration(labelText: 'Kategori'),
                    ),
                    const SizedBox(height: 12),
                    TextField(
                      controller: locationCtrl,
                      decoration: const InputDecoration(
                        labelText: 'Ruang / Lokasi (opsional)',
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
                    final title = titleCtrl.text.trim();
                    final start = startCtrl.text.trim();
                    final end = endCtrl.text.trim();
                    if (title.isEmpty) {
                      setLocalState(
                        () => errorText = 'Judul kegiatan wajib diisi.',
                      );
                      return;
                    }
                    if (!DateTimeUtils.isValidTimeHhmm(start)) {
                      setLocalState(
                        () => errorText = 'Format jam mulai harus HH:MM.',
                      );
                      return;
                    }
                    if (end.isNotEmpty && !DateTimeUtils.isValidTimeHhmm(end)) {
                      setLocalState(
                        () => errorText = 'Format jam selesai harus HH:MM.',
                      );
                      return;
                    }
                    await ref
                        .read(scheduleRepositoryProvider)
                        .createScheduleItem(
                          ScheduleItemInput(
                            title: title,
                            dayOfWeek: dayOfWeek,
                            startTime: start,
                            endTime: end,
                            category: categoryCtrl.text.trim().isEmpty
                                ? 'Umum'
                                : categoryCtrl.text.trim(),
                            location: locationCtrl.text.trim(),
                            note: noteCtrl.text.trim(),
                            source: 'manual',
                          ),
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

  Future<void> _reschedule(
    BuildContext context,
    WidgetRef ref,
    QuietHoursConfig quietHours,
  ) async {
    try {
      final scheduler = ref.read(alarmSchedulerProvider);
      final alarms = await ref.read(alarmRepositoryProvider).getAlarms();
      await scheduler.syncScheduledAlarms(
        alarms,
        quietHours: quietHours,
      );
      final warning = scheduler.lastScheduleWarning;
      if (warning != null && context.mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(warning)),
        );
      }
    } catch (e) {
      if (context.mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Gagal menjadwalkan alarm: $e')),
        );
      }
    }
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
                      await ref
                          .read(alarmSchedulerProvider)
                          .requestAndroidAlarmPermissions();
                      final quiet = await ref.read(quietHoursProvider.future);
                      if (context.mounted) {
                        await _reschedule(context, ref, quiet);
                      }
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
