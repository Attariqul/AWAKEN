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

    test('pickBestSheet skips Dashboard and parses KRS Jadwal Kuliah cleanly without Kelas override or TOTAL warnings', () {
      final workbook = DecodedWorkbook(
        sheets: <String, List<List<String>>>{
          'Dashboard': <List<String>>[
            <String>['DASHBOARD ROADMAP'],
            <String>['Indikator', 'Capaian', 'Target'],
            <String>['Total SKS', '21', '21'],
          ],
          'Jadwal Kuliah': <List<String>>[
            <String>['JADWAL KULIAH RESMI (KRS) - SEMESTER AKTIF (21 SKS)'],
            <String>['Seluruh kuliah berlangsung Senin-Kamis.'],
            <String>['No', 'Kelas', 'Kode', 'Nama Mata Kuliah', 'SKS', 'Hari', 'Jam', 'Ruangan', 'Sinergi dengan Roadmap'],
            <String>['1', 'A1', 'INF1133', 'ALGORITMA DAN STRUKTUR DATA II', '3', 'Selasa', '10:40 - 13:10', 'IF - Lab. Komp 4', 'Fondasi Python'],
            <String>['2', 'A3', 'INF1233', 'KEAMANAN SISTEM KOMPUTER', '3', 'Kamis', '10:40 - 13:10', 'IF - Ruang Kuliah 1.8', 'Hardening'],
            <String>['TOTAL', '', '', 'Total Kredit Semester', '', '4 Hari Kuliah', 'Senin - Kamis', '', ''],
            <String>['Hari', 'Jumlah MK', 'Rentang Kuliah'],
            <String>['Senin', '1', '14:00 - 16:30'],
          ],
        },
      );

      final bestSheet = importer.pickBestSheet(workbook);
      expect(bestSheet, 'Jadwal Kuliah');

      final preview = importer.parseSheetRows(workbook.sheets[bestSheet]!);
      expect(preview.warnings, isEmpty);
      expect(preview.entries.length, 2);
      expect(preview.entries.first.title, 'ALGORITMA DAN STRUKTUR DATA II');
      expect(preview.entries.first.dayOfWeek, 2);
      expect(preview.entries.first.startTime, '10:40');
      expect(preview.entries.first.endTime, '13:10');
      expect(preview.entries.first.location, 'IF - Lab. Komp 4');
      expect(preview.entries.first.category, 'Kuliah');
      expect(preview.entries.first.note, 'Fondasi Python');
    });

    test('parses matrix Jadwal Mingguan with time-block headers, annotated days, and multiline timed cells', () {
      final rows = <List<String>>[
        <String>['MATRIKS JADWAL MINGGUAN TERPADU'],
        <String>['Catatan ringkas'],
        <String>[
          'Hari',
          'Pagi (05:15 - 09:30)',
          'Siang - Sore (09:30 - 17:30)',
          'Malam (19:30 - 21:30) - Lab / VM',
          'Akhir Hari (21:30 - 22:00)',
          'Fokus & Catatan Hari',
        ],
        <String>[
          'Senin',
          '05:30-06:10 Olahraga Pagi.\n07:30-09:30 Teori Network Engineering.',
          '14:00-16:30 KULIAH: Metode Numerik (RK 1.7).',
          'Lab Network: Packet Tracer.',
          'Screen-off 21:30.\nJournaling & tidur 22:00.',
          'Fondasi jaringan',
        ],
        <String>[
          'Kamis\n(Terpadat)',
          '05:30-06:00 Olahraga Ringkas.',
          '08:00-10:30 KULIAH: RPL (RK 1.11).\n10:40-13:10 KULIAH: Keamanan Sistem (RK 1.8).',
          '',
          '',
          'Prioritas kuliah',
        ],
        <String>['TARGET HARIAN & CHECKLIST'],
        <String>['Kategori Hari', 'Hari', 'Durasi Belajar'],
      ];

      final preview = importer.parseSheetRows(rows);
      expect(preview.warnings, isEmpty);
      expect(preview.detectedHeaders['mode'], 'Matriks Mingguan');
      // Senin: 2 (Pagi) + 1 (Siang) + 1 (Malam) + 1 (Akhir Hari) = 5; Kamis: 1 + 2 = 3 => 8
      expect(preview.entries.length, 8);

      final seninKuliah = preview.entries.firstWhere(
        (e) => e.dayOfWeek == 1 && e.title.contains('Metode Numerik'),
      );
      expect(seninKuliah.startTime, '14:00');
      expect(seninKuliah.endTime, '16:30');
      expect(seninKuliah.category, 'Kuliah');
      expect(seninKuliah.location, 'RK 1.7');

      final kamisEntries = preview.entries.where((e) => e.dayOfWeek == 4).toList();
      expect(kamisEntries.length, 3);
      expect(kamisEntries[1].location, 'RK 1.11');
      expect(kamisEntries[2].location, 'RK 1.8');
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

    test('v3.2.2 rejects OLE2 .xls, parses 00:01-00:14 serial floats, and multiline quoted CSV', () {
      const importer = ExcelScheduleImporter();

      // OLE2 magic must throw FormatException (not fall through to CSV parser)
      final ole2Bytes = Uint8List.fromList(<int>[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
      expect(
        () => importer.decodeWorkbook(ole2Bytes, fileName: 'jadwal.xls'),
        throwsFormatException,
      );

      // 00:05 serial = 5 / 1440 = 0.0034722 (contains '.00', previously rejected!)
      expect(ExcelScheduleImporter.parseSingleTime('0.003472222'), '00:05');

      // Multiline quoted CSV cell
      final csvBytes = Uint8List.fromList(
        utf8.encode('Mata Kuliah,Hari,Mulai,Selesai\n"Kalkulus\nLanjut",Senin,08:00,09:40\n'),
      );
      final decoded = importer.decodeWorkbook(csvBytes, fileName: 'jadwal.csv');
      expect(decoded.sheets['CSV']!.length, 2);
      expect(decoded.sheets['CSV']![1][0], 'Kalkulus\nLanjut');
    });
  });
}
