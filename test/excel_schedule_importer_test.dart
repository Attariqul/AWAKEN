import 'dart:convert';
import 'dart:typed_data';

import 'package:awaken/core/database/app_database.dart';
import 'package:awaken/data/repositories/schedule_repository.dart';
import 'package:awaken/domain/services/excel_schedule_importer.dart';
import 'package:awaken/sync/lww_merger.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  const importer = ExcelScheduleImporter();

  group('ExcelScheduleImporter', () {
    test('buildTemplateXlsx round-trips cleanly through decodeWorkbook and parseSheetRows', () {
      final bytes = importer.buildTemplateXlsx();
      expect(bytes.length, greaterThan(200));

      final wb = importer.decodeWorkbook(
        bytes,
        fileName: 'template_jadwal_awaken.xlsx',
      );
      expect(wb.sheetNames, contains('Jadwal'));

      final preview = importer.parseSheetRows(wb.sheets['Jadwal']!);
      expect(preview.warnings, isEmpty);
      expect(preview.detectedHeaders.keys, containsAll(<String>['day', 'start', 'title']));
      // 5 baris template, baris ke-2 "Senin, Rabu" menjadi 2 entri => total 6 entri
      expect(preview.entries.length, 6);
      expect(preview.entries.first.dayOfWeek, 1);
      expect(preview.entries.first.startTime, '07:30');
      expect(preview.entries.first.endTime, '09:10');
      expect(preview.entries.first.title, 'Algoritma & Struktur Data');
      expect(preview.entries.first.location, 'Lab Komputer 2');
    });

    test('parses English headers, time ranges, Excel decimal serials, and day ranges', () {
      final rows = <List<String>>[
        <String>['Title', 'Day', 'Time', 'Category', 'Room', 'Notes'],
        <String>['Standup Harian', 'Sen-Kam', '08.00 - 08.30', 'Kerja', 'Zoom', 'Tim Core'],
        <String>['Olahraga', 'Sab, Min', '0.2708333333', 'Kesehatan', 'Taman', ''],
        <String>['', 'Senin', '09:00', 'Umum', '', ''], // judul kosong -> warning
        <String>['Rapat', 'TidakJelas', '10:00', 'Umum', '', ''], // hari invalid -> warning
        <String>['Belajar', 'Jumat', 'jam_salah', 'Umum', '', ''], // jam invalid -> warning
      ];

      final preview = importer.parseSheetRows(rows);
      expect(preview.warnings.length, 3);
      expect(preview.entries.length, 6); // 4 hari (Sen..Kam) + 2 hari (Sab, Min)

      final standupDays = preview.entries
          .where((e) => e.title == 'Standup Harian')
          .map((e) => e.dayOfWeek)
          .toList();
      expect(standupDays, <int>[1, 2, 3, 4]);
      expect(preview.entries.first.startTime, '08:00');
      expect(preview.entries.first.endTime, '08:30');

      final olahraga = preview.entries.where((e) => e.title == 'Olahraga').toList();
      expect(olahraga.length, 2);
      expect(olahraga.first.startTime, '06:30');
    });

    test('decodes semicolon-delimited CSV and subtracts reminder lead minutes cleanly', () {
      const csv = 'Hari;Jam Mulai;Jam Selesai;Mata Kuliah;Ruang\n'
          'Senin;07:30;09:10;Kalkulus I;R.102\n'
          'Setiap Hari;00:10;;Evaluasi Malam;Kamar\n';
      final bytes = Uint8List.fromList(utf8.encode(csv));
      final wb = importer.decodeWorkbook(bytes, fileName: 'jadwal.csv');
      final preview = importer.parseSheetRows(wb.sheets['CSV']!);

      expect(preview.warnings, isEmpty);
      expect(preview.entries.length, 8); // 1 + 7 hari
      expect(ExcelScheduleImporter.subtractMinutesFromHhmm('07:30', 15), '07:15');
      expect(ExcelScheduleImporter.subtractMinutesFromHhmm('00:10', 15), '23:55');
    });
  });

  group('ScheduleRepository & LwwMerger', () {
    test('imports schedule batch with duplicate skipping and merges via LwwMerger', () async {
      final dbA = await AppDatabase.openInMemory(
        deviceId: 'dev-a',
        deviceName: 'Desktop',
        platform: 'windows',
      );
      final dbB = await AppDatabase.openInMemory(
        deviceId: 'dev-b',
        deviceName: 'Phone',
        platform: 'android',
      );
      addTearDown(dbA.close);
      addTearDown(dbB.close);

      final repoA = ScheduleRepository(dbA);
      final inputs = <ScheduleItemInput>[
        const ScheduleItemInput(
          title: 'Basis Data',
          dayOfWeek: 1,
          startTime: '08:00',
          endTime: '09:40',
          category: 'Kuliah',
          location: 'R.301',
          source: 'excel',
        ),
        const ScheduleItemInput(
          title: 'Basis Data',
          dayOfWeek: 1,
          startTime: '08:00',
          endTime: '09:40',
          category: 'Kuliah',
          location: 'R.301',
          source: 'excel',
        ),
      ];

      final firstRun = await repoA.importScheduleBatch(inputs, skipDuplicates: true);
      expect(firstRun.inserted, 1);
      expect(firstRun.skippedDuplicates, 1);

      final rowsA = await dbA.db.query('schedule_items');
      expect(rowsA.length, 1);

      final mergerB = LwwMerger(dbB);
      final merged = await mergerB.mergeTables(<String, List<Map<String, Object?>>>{
        'schedule_items': rowsA,
      });
      expect(merged.inserted, 1);

      final itemsB = await ScheduleRepository(dbB).getScheduleItems();
      expect(itemsB.length, 1);
      expect(itemsB.first.title, 'Basis Data');
      expect(itemsB.first.source, 'excel');
    });
  });
}
