import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:path/path.dart' as p;
import 'package:path_provider/path_provider.dart';

import '../../core/providers/app_providers.dart';
import '../../core/theme/awaken_theme.dart';
import '../../core/widgets/awaken_ui.dart';
import '../../data/models/alarm_model.dart';
import '../../domain/services/excel_schedule_importer.dart';

/// Membuka dialog interaktif untuk mengimpor jadwal mingguan dari berkas Excel (`.xlsx`) atau `.csv`.
Future<void> showExcelScheduleImportDialog(
  BuildContext context,
  WidgetRef ref,
) async {
  await showDialog<void>(
    context: context,
    builder: (dialogContext) => _ExcelImportDialog(parentRef: ref),
  );
}

class _ExcelImportDialog extends StatefulWidget {
  final WidgetRef parentRef;

  const _ExcelImportDialog({required this.parentRef});

  @override
  State<_ExcelImportDialog> createState() => _ExcelImportDialogState();
}

class _ExcelImportDialogState extends State<_ExcelImportDialog> {
  static const List<int> _leadOptions = <int>[0, 10, 15, 30];

  String? _fileName;
  DecodedWorkbook? _workbook;
  Map<String, int> _sheetCounts = const <String, int>{};
  String? _selectedSheet;
  ScheduleImportPreview? _preview;
  Set<int> _selectedIndices = <int>{};
  String? _errorText;
  bool _isBusy = false;

  bool _skipDuplicates = true;
  bool _createAutoAlarms = true;
  int _alarmLeadMinutes = 15;

  Future<void> _pickExcelFile() async {
    setState(() {
      _errorText = null;
      _isBusy = true;
    });
    try {
      const typeGroup = XTypeGroup(
        label: 'Excel & CSV',
        extensions: <String>['xlsx', 'csv'],
      );
      final file = await openFile(acceptedTypeGroups: <XTypeGroup>[typeGroup]);
      if (file == null) {
        if (mounted) setState(() => _isBusy = false);
        return;
      }

      final bytes = await file.readAsBytes();
      final importer = widget.parentRef.read(excelScheduleImporterProvider);
      final wb = importer.decodeWorkbook(bytes, fileName: file.name);
      final counts = <String, int>{
        for (final name in wb.sheetNames)
          name: importer
              .parseSheetRows(wb.sheets[name] ?? const <List<String>>[])
              .entries
              .length,
      };
      final bestSheet = importer.pickBestSheet(wb);
      final preview = importer.parseSheetRows(wb.sheets[bestSheet]!);

      if (!mounted) return;
      setState(() {
        _fileName = file.name;
        _workbook = wb;
        _sheetCounts = counts;
        _selectedSheet = bestSheet;
        _preview = preview;
        _selectedIndices = Set<int>.from(
          List<int>.generate(preview.entries.length, (i) => i),
        );
        _isBusy = false;
      });
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _errorText = 'Gagal membaca berkas: $e';
        _isBusy = false;
      });
    }
  }

  void _changeSheet(String sheetName) {
    final wb = _workbook;
    if (wb == null) return;
    final importer = widget.parentRef.read(excelScheduleImporterProvider);
    final preview = importer.parseSheetRows(wb.sheets[sheetName] ?? const []);
    setState(() {
      _selectedSheet = sheetName;
      _preview = preview;
      _selectedIndices = Set<int>.from(
        List<int>.generate(preview.entries.length, (i) => i),
      );
    });
  }

  Future<void> _downloadTemplate() async {
    try {
      final importer = widget.parentRef.read(excelScheduleImporterProvider);
      final bytes = importer.buildTemplateXlsx();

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
        final docsDir = await getApplicationDocumentsDirectory();
        targetPath = p.join(docsDir.path, 'template_jadwal_awaken.xlsx');
      } else if (!targetPath.toLowerCase().endsWith('.xlsx')) {
        targetPath = '$targetPath.xlsx';
      }

      await File(targetPath).writeAsBytes(bytes, flush: true);
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text('Template Excel tersimpan di:\n$targetPath'),
          duration: const Duration(seconds: 5),
        ),
      );
    } catch (e) {
      if (!mounted) return;
      setState(() => _errorText = 'Gagal menyimpan template: $e');
    }
  }

  Future<void> _importSelected() async {
    final preview = _preview;
    if (preview == null || _selectedIndices.isEmpty) return;

    setState(() {
      _isBusy = true;
      _errorText = null;
    });

    try {
      final chosen = <ParsedScheduleEntry>[];
      final sortedIdx = _selectedIndices.toList()..sort();
      for (final idx in sortedIdx) {
        if (idx >= 0 && idx < preview.entries.length) {
          chosen.add(preview.entries[idx]);
        }
      }

      final scheduleRepo = widget.parentRef.read(scheduleRepositoryProvider);
      final alarmRepo = widget.parentRef.read(alarmRepositoryProvider);

      final result = await scheduleRepo.importScheduleBatch(
        chosen.map((e) => e.toInput(source: 'excel')).toList(),
        skipDuplicates: _skipDuplicates,
      );

      var createdAlarmsCount = 0;
      if (_createAutoAlarms && result.items.isNotEmpty) {
        // Kelompokkan jadwal dengan judul & jam pengingat identik menjadi 1 alarm spesifik-hari
        final grouped = <String, List<dynamic>>{};
        for (final item in result.items) {
          final reminderTime = ExcelScheduleImporter.subtractMinutesFromHhmm(
            item.startTime,
            _alarmLeadMinutes,
          );
          final key = '${item.title.toLowerCase()}|$reminderTime';
          grouped.putIfAbsent(key, () => <dynamic>[]).add(item);
        }

        for (final group in grouped.values) {
          final first = group.first;
          final reminderTime = ExcelScheduleImporter.subtractMinutesFromHhmm(
            first.startTime as String,
            _alarmLeadMinutes,
          );
          final weekdays = group
              .map((e) => e.dayOfWeek as int)
              .toSet()
              .toList()
            ..sort();
          final titlePrefix = _alarmLeadMinutes > 0
              ? '${first.title} (-$_alarmLeadMinutes mnt)'
              : first.title as String;
          final alarm = await alarmRepo.createAlarm(
            title: titlePrefix,
            timeHhmm: reminderTime,
            repeatRule: AlarmRepeatRule.specificDays,
            repeatConfig: <String, dynamic>{'weekdays': weekdays},
            snoozeMin: 5,
            syncDismiss: true,
          );
          createdAlarmsCount++;
          for (final item in group) {
            await scheduleRepo.linkAlarm(item.id as String, alarm.id);
          }
        }

        try {
          final allAlarms = await alarmRepo.getAlarms();
          final quiet = await widget.parentRef.read(quietHoursProvider.future);
          await widget.parentRef
              .read(alarmSchedulerProvider)
              .syncScheduledAlarms(allAlarms, quietHours: quiet);
        } catch (_) {}
      }

      invalidateAllData(widget.parentRef);
      if (!mounted) return;
      Navigator.of(context).pop();

      final alarmText = createdAlarmsCount > 0
          ? ' + $createdAlarmsCount alarm otomatis'
          : '';
      final skipText = result.skippedDuplicates > 0
          ? ' (${result.skippedDuplicates} duplikat dilewati)'
          : '';
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(
            'Berhasil mengimpor ${result.inserted} jadwal$alarmText$skipText.',
          ),
        ),
      );
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _errorText = 'Gagal mengimpor jadwal: $e';
        _isBusy = false;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final preview = _preview;
    final allSelected = preview != null &&
        preview.entries.isNotEmpty &&
        _selectedIndices.length == preview.entries.length;

    return Dialog(
      insetPadding: const EdgeInsets.symmetric(horizontal: 20, vertical: 24),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 720, maxHeight: 720),
        child: Padding(
          padding: const EdgeInsets.all(20),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              AwakenSectionHeader(
                icon: Icons.table_view_rounded,
                title: 'Import Jadwal Excel (.xlsx / .csv)',
                subtitle:
                    'Impor jadwal kuliah, kerja, atau rutinitas dan buat alarm otomatis.',
                iconColor: t.accent,
                trailing: IconButton(
                  tooltip: 'Tutup',
                  onPressed: () => Navigator.of(context).pop(),
                  icon: const Icon(Icons.close_rounded),
                ),
              ),
              const SizedBox(height: AwakenSpace.lg),
              Wrap(
                spacing: 10,
                runSpacing: 10,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: <Widget>[
                  FilledButton.icon(
                    onPressed: _isBusy ? null : _pickExcelFile,
                    icon: const Icon(Icons.upload_file_rounded, size: 18),
                    label: Text(
                      _fileName == null
                          ? 'Pilih File Excel (.xlsx / .csv)'
                          : 'Ganti File',
                    ),
                  ),
                  OutlinedButton.icon(
                    onPressed: _isBusy ? null : _downloadTemplate,
                    icon: const Icon(Icons.download_rounded, size: 18),
                    label: const Text('Simpan Template .xlsx'),
                  ),
                  if (_fileName != null)
                    AwakenStatusBadge(
                      label: _fileName!,
                      icon: Icons.description_outlined,
                      color: t.primary,
                    ),
                ],
              ),
              if (_errorText != null) ...<Widget>[
                const SizedBox(height: 12),
                Container(
                  width: double.infinity,
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(
                    color: t.danger.withValues(alpha: 0.12),
                    borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
                    border: Border.all(color: t.danger.withValues(alpha: 0.4)),
                  ),
                  child: Text(
                    _errorText!,
                    style: TextStyle(color: t.danger, fontWeight: FontWeight.w600),
                  ),
                ),
              ],
              if (_workbook != null && _workbook!.sheetNames.length > 1) ...<Widget>[
                const SizedBox(height: 12),
                DropdownButtonFormField<String>(
                  initialValue: _selectedSheet,
                  decoration: const InputDecoration(labelText: 'Pilih Sheet'),
                  items: _workbook!.sheetNames
                      .map(
                        (s) {
                          final count = _sheetCounts[s] ?? 0;
                          return DropdownMenuItem<String>(
                            value: s,
                            child: Text('$s ($count jadwal)'),
                          );
                        },
                      )
                      .toList(),
                  onChanged: (v) {
                    if (v != null) _changeSheet(v);
                  },
                ),
              ],
              const SizedBox(height: 14),
              Expanded(
                child: preview == null
                    ? Container(
                        width: double.infinity,
                        padding: const EdgeInsets.all(20),
                        decoration: BoxDecoration(
                          color: t.surfaceSubtle,
                          borderRadius:
                              BorderRadius.circular(AwakenSpace.radiusMd),
                          border: Border.all(color: t.border),
                        ),
                        child: Center(
                          child: SingleChildScrollView(
                            child: Column(
                              mainAxisSize: MainAxisSize.min,
                              mainAxisAlignment: MainAxisAlignment.center,
                              children: <Widget>[
                                Icon(
                                  Icons.grid_on_rounded,
                                  size: 40,
                                  color: t.primary,
                                ),
                                const SizedBox(height: 12),
                                Text(
                                  'Kolom yang Didukung Otomatis',
                                  textAlign: TextAlign.center,
                                  style: Theme.of(context)
                                      .textTheme
                                      .titleSmall
                                      ?.copyWith(fontWeight: FontWeight.w700),
                                ),
                                const SizedBox(height: 6),
                                Text(
                                  'Hari (Senin..Minggu, "Sen, Rab", "Sen-Kam") · Jam Mulai & Jam Selesai (07:30 atau 07:30 - 09:10) · Judul / Mata Kuliah · Kategori · Ruang/Lokasi · Catatan.',
                                  textAlign: TextAlign.center,
                                  style: Theme.of(context).textTheme.bodySmall,
                                ),
                              ],
                            ),
                          ),
                        ),
                      )
                    : ListView(
                        children: <Widget>[
                          if (preview.detectedHeaders.isNotEmpty) ...<Widget>[
                            Wrap(
                              spacing: 6,
                              runSpacing: 6,
                              children: preview.detectedHeaders.entries
                                  .map(
                                    (e) => AwakenStatusBadge(
                                      compact: true,
                                      label: '${e.key}: ${e.value}',
                                      color: t.accent,
                                      icon: Icons.check_rounded,
                                    ),
                                  )
                                  .toList(),
                            ),
                            const SizedBox(height: 10),
                          ],
                          if (preview.warnings.isNotEmpty) ...<Widget>[
                            Container(
                              padding: const EdgeInsets.all(10),
                              decoration: BoxDecoration(
                                color: t.warning.withValues(alpha: 0.12),
                                borderRadius: BorderRadius.circular(
                                  AwakenSpace.radiusSm,
                                ),
                                border: Border.all(
                                  color: t.warning.withValues(alpha: 0.35),
                                ),
                              ),
                              child: ExpansionTile(
                                tilePadding: EdgeInsets.zero,
                                childrenPadding: const EdgeInsets.only(top: 6),
                                title: Text(
                                  '${preview.warnings.length} catatan parsing (klik untuk lihat)',
                                  style: TextStyle(
                                    fontSize: 13,
                                    fontWeight: FontWeight.w700,
                                    color: t.warning,
                                  ),
                                ),
                                children: preview.warnings
                                    .map(
                                      (w) => Align(
                                        alignment: Alignment.centerLeft,
                                        child: Padding(
                                          padding:
                                              const EdgeInsets.only(bottom: 4),
                                          child: Text(
                                            '• $w',
                                            style: Theme.of(context)
                                                .textTheme
                                                .bodySmall,
                                          ),
                                        ),
                                      ),
                                    )
                                    .toList(),
                              ),
                            ),
                            const SizedBox(height: 10),
                          ],
                          Row(
                            children: <Widget>[
                              Checkbox(
                                value: allSelected,
                                onChanged: preview.entries.isEmpty
                                    ? null
                                    : (checked) {
                                        setState(() {
                                          if (checked == true) {
                                            _selectedIndices = Set<int>.from(
                                              List<int>.generate(
                                                preview.entries.length,
                                                (i) => i,
                                              ),
                                            );
                                          } else {
                                            _selectedIndices.clear();
                                          }
                                        });
                                      },
                              ),
                              Expanded(
                                child: Text(
                                  'Pratinjau Jadwal (${_selectedIndices.length}/${preview.entries.length} dipilih)',
                                  style: const TextStyle(
                                    fontWeight: FontWeight.w700,
                                  ),
                                ),
                              ),
                            ],
                          ),
                          const Divider(),
                          if (preview.entries.isEmpty)
                            const Padding(
                              padding: EdgeInsets.all(20),
                              child: Center(
                                child: Text(
                                  'Tidak ada baris jadwal yang valid ditemukan pada sheet ini.',
                                ),
                              ),
                            )
                          else
                            ...preview.entries.asMap().entries.map((entry) {
                              final idx = entry.key;
                              final item = entry.value;
                              final selected = _selectedIndices.contains(idx);
                              return CheckboxListTile(
                                dense: true,
                                contentPadding:
                                    const EdgeInsets.symmetric(horizontal: 4),
                                value: selected,
                                onChanged: (v) {
                                  setState(() {
                                    if (v == true) {
                                      _selectedIndices.add(idx);
                                    } else {
                                      _selectedIndices.remove(idx);
                                    }
                                  });
                                },
                                title: Text(
                                  item.title,
                                  style: const TextStyle(
                                    fontWeight: FontWeight.w700,
                                  ),
                                ),
                                subtitle: Wrap(
                                  spacing: 8,
                                  runSpacing: 4,
                                  crossAxisAlignment: WrapCrossAlignment.center,
                                  children: <Widget>[
                                    Text(
                                      '${item.dayLabel} · ${item.timeRangeLabel}',
                                      style: AwakenTheme.tabular(
                                        Theme.of(context).textTheme.bodySmall,
                                      ),
                                    ),
                                    if (item.location.isNotEmpty)
                                      Text(
                                        '· ${item.location}',
                                        style: Theme.of(context)
                                            .textTheme
                                            .bodySmall,
                                      ),
                                    AwakenStatusBadge(
                                      compact: true,
                                      label: item.category,
                                      color: t.primary,
                                    ),
                                  ],
                                ),
                              );
                            }),
                        ],
                      ),
              ),
              if (preview != null && preview.entries.isNotEmpty) ...<Widget>[
                const Divider(),
                const SizedBox(height: 6),
                Wrap(
                  spacing: 12,
                  runSpacing: 6,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: <Widget>[
                    FilterChip(
                      selected: _skipDuplicates,
                      label: const Text('Lewati duplikat'),
                      onSelected: (v) => setState(() => _skipDuplicates = v),
                    ),
                    FilterChip(
                      selected: _createAutoAlarms,
                      avatar: const Icon(Icons.alarm_add_rounded, size: 16),
                      label: const Text('Buat alarm otomatis'),
                      onSelected: (v) => setState(() => _createAutoAlarms = v),
                    ),
                    if (_createAutoAlarms)
                      ..._leadOptions.map(
                        (m) => ChoiceChip(
                          label: Text(m == 0 ? 'Tepat jam' : '-$m mnt'),
                          selected: _alarmLeadMinutes == m,
                          onSelected: (_) =>
                              setState(() => _alarmLeadMinutes = m),
                        ),
                      ),
                  ],
                ),
              ],
              const SizedBox(height: 14),
              SizedBox(
                width: double.infinity,
                child: Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  alignment: WrapAlignment.end,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: <Widget>[
                    TextButton(
                      onPressed: _isBusy
                          ? null
                          : () => Navigator.of(context).pop(),
                      child: const Text('Batal'),
                    ),
                    FilledButton.icon(
                      onPressed: _isBusy ||
                              preview == null ||
                              _selectedIndices.isEmpty
                          ? null
                          : _importSelected,
                      icon: _isBusy
                          ? const SizedBox(
                              width: 16,
                              height: 16,
                              child: CircularProgressIndicator(strokeWidth: 2),
                            )
                          : const Icon(Icons.check_rounded, size: 18),
                      label: Text(
                        'Import (${_selectedIndices.length}) Jadwal',
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
