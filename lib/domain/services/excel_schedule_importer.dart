import 'dart:convert';
import 'dart:typed_data';

import 'package:archive/archive.dart';
import 'package:xml/xml.dart';

import '../../data/models/schedule_item_model.dart';
import '../../data/repositories/schedule_repository.dart';

/// Satu baris jadwal hasil parsing file Excel/CSV yang siap ditinjau & diimpor.
class ParsedScheduleEntry {
  final int sourceRowNumber;
  final int dayOfWeek;
  final String startTime;
  final String endTime;
  final String title;
  final String category;
  final String location;
  final String note;

  const ParsedScheduleEntry({
    required this.sourceRowNumber,
    required this.dayOfWeek,
    required this.startTime,
    this.endTime = '',
    required this.title,
    this.category = 'Umum',
    this.location = '',
    this.note = '',
  });

  String get dayLabel => ScheduleItemModel.dayLabelFor(dayOfWeek);
  String get dayShortLabel => ScheduleItemModel.dayShortLabelFor(dayOfWeek);

  String get timeRangeLabel =>
      endTime.isNotEmpty ? '$startTime – $endTime' : startTime;

  ScheduleItemInput toInput({String source = 'excel'}) => ScheduleItemInput(
        title: title,
        dayOfWeek: dayOfWeek,
        startTime: startTime,
        endTime: endTime,
        category: category,
        location: location,
        note: note,
        source: source,
      );
}

/// Hasil pratinjau parsing satu sheet jadwal.
class ScheduleImportPreview {
  final List<ParsedScheduleEntry> entries;
  final List<String> warnings;
  final Map<String, String> detectedHeaders;

  const ScheduleImportPreview({
    required this.entries,
    required this.warnings,
    required this.detectedHeaders,
  });
}

/// Workbook terdekode berisi nama sheet -> matriks sel teks.
class DecodedWorkbook {
  final Map<String, List<List<String>>> sheets;

  const DecodedWorkbook({required this.sheets});

  List<String> get sheetNames => sheets.keys.toList();
}

/// Layanan murni-Dart untuk membaca file `.xlsx` / `.csv`, mem-parsing jadwal mingguan,
/// serta menghasilkan template `.xlsx` yang siap diisi di Microsoft Excel.
class ExcelScheduleImporter {
  const ExcelScheduleImporter();

  /// Mendekode file `.xlsx` atau `.csv` menjadi daftar sheet beserta baris selnya.
  DecodedWorkbook decodeWorkbook(Uint8List bytes, {String? fileName}) {
    if (bytes.isEmpty) {
      throw const FormatException('Berkas kosong dan tidak memiliki data.');
    }

    final lowerName = (fileName ?? '').toLowerCase();
    final isOle2Magic = bytes.length >= 4 &&
        bytes[0] == 0xD0 &&
        bytes[1] == 0xCF &&
        bytes[2] == 0x11 &&
        bytes[3] == 0xE0;
    final isZipMagic = bytes.length >= 4 &&
        bytes[0] == 0x50 &&
        bytes[1] == 0x4B &&
        (bytes[2] == 0x03 || bytes[2] == 0x05 || bytes[2] == 0x07);

    if (lowerName.endsWith('.xls') || isOle2Magic) {
      throw const FormatException(
        'Format .xls lama tidak didukung. Simpan ulang sebagai .xlsx atau .csv di Excel.',
      );
    }

    if (lowerName.endsWith('.xlsx') && !isZipMagic) {
      throw const FormatException(
        'Berkas .xlsx tidak valid atau rusak (header ZIP tidak ditemukan).',
      );
    }

    if (lowerName.endsWith('.csv') || !isZipMagic) {
      final text = utf8.decode(bytes, allowMalformed: true);
      final rows = _parseCsvText(text);
      return DecodedWorkbook(sheets: <String, List<List<String>>>{'CSV': rows});
    }

    final archive = ZipDecoder().decodeBytes(bytes);
    final fileMap = <String, ArchiveFile>{};
    for (final file in archive) {
      if (file.isFile) {
        fileMap[_normalizeZipPath(file.name)] = file;
      }
    }

    final sharedStrings = _readSharedStrings(fileMap);
    final sheetTargets = _resolveSheetTargets(fileMap);

    if (sheetTargets.isEmpty) {
      throw const FormatException(
        'Tidak ditemukan lembar kerja (worksheet) di dalam berkas .xlsx.',
      );
    }

    final sheets = <String, List<List<String>>>{};
    for (final entry in sheetTargets) {
      final archiveFile = fileMap[entry.path];
      if (archiveFile == null) continue;
      final xmlText = utf8.decode(archiveFile.content, allowMalformed: true);
      final rows = _parseWorksheetXml(xmlText, sharedStrings);
      if (rows.isNotEmpty) {
        sheets[entry.name] = rows;
      } else {
        sheets.putIfAbsent(entry.name, () => const <List<String>>[]);
      }
    }

    if (sheets.isEmpty) {
      throw const FormatException(
        'Lembar kerja .xlsx tidak dapat dibaca.',
      );
    }

    return DecodedWorkbook(sheets: sheets);
  }

  /// Memilih nama sheet terbaik yang berisi paling banyak jadwal valid.
  String pickBestSheet(DecodedWorkbook workbook) {
    if (workbook.sheetNames.isEmpty) return '';
    var bestName = workbook.sheetNames.first;
    var bestCount = -1;
    var bestBonus = -1;

    for (final name in workbook.sheetNames) {
      final rows = workbook.sheets[name] ?? const <List<String>>[];
      final count = parseSheetRows(rows).entries.length;
      final lower = name.toLowerCase();
      final bonus = (lower.contains('jadwal') ||
              lower.contains('schedule') ||
              lower.contains('kuliah') ||
              lower.contains('mingguan'))
          ? 1
          : 0;
      if (count > bestCount || (count == bestCount && bonus > bestBonus)) {
        bestCount = count;
        bestBonus = bonus;
        bestName = name;
      }
    }
    return bestName;
  }

  /// Mem-parsing matriks baris menjadi entri jadwal terstruktur dengan validasi & peringatan.
  ScheduleImportPreview parseSheetRows(List<List<String>> rawRows) {
    final rows = rawRows
        .where((r) => r.any((cell) => cell.trim().isNotEmpty))
        .toList();
    if (rows.isEmpty) {
      return const ScheduleImportPreview(
        entries: <ParsedScheduleEntry>[],
        warnings: <String>['Sheet kosong atau tidak berisi baris data.'],
        detectedHeaders: <String, String>{},
      );
    }

    final matrixPreview = _tryParseMatrixSheet(rows);
    if (matrixPreview != null) {
      return matrixPreview;
    }

    final headerDetection = _detectHeaderRow(rows);
    final startRowIdx = headerDetection.headerRowIndex >= 0
        ? headerDetection.headerRowIndex + 1
        : 0;
    final colMap = headerDetection.headerRowIndex >= 0
        ? headerDetection.columns
        : _inferPositionalColumns(rows.first);

    final bannerText = rows
        .take(startRowIdx > 0 ? startRowIdx : 1)
        .expand((r) => r)
        .join(' ')
        .toLowerCase();
    final inferredCategory = (bannerText.contains('mata kuliah') ||
            bannerText.contains('matkul') ||
            bannerText.contains('krs') ||
            bannerText.contains('sks') ||
            bannerText.contains('kuliah'))
        ? 'Kuliah'
        : 'Umum';

    final entries = <ParsedScheduleEntry>[];
    final warnings = <String>[];

    for (var i = startRowIdx; i < rows.length; i++) {
      final row = rows[i];
      final rowNum = i + 1;

      String cellAt(String key) {
        final idx = colMap[key];
        if (idx == null || idx < 0 || idx >= row.length) return '';
        return row[idx].trim();
      }

      final title = cellAt('title');
      final rawDay = cellAt('day');
      final rawStart = cellAt('start');
      final rawEnd = cellAt('end');
      final category = cellAt('category');
      final location = cellAt('location');
      final note = cellAt('note');

      if (title.isEmpty && rawDay.isEmpty && rawStart.isEmpty) {
        continue;
      }

      // Hentikan pemindaian tabel utama saat menyentuh baris TOTAL / REKAP / bagian baru
      if (entries.isNotEmpty && _isFooterOrSectionBreak(row, title, rawDay, rawStart)) {
        break;
      }

      if (title.isEmpty) {
        warnings.add('Baris $rowNum dilewati: judul kegiatan kosong.');
        continue;
      }

      final days = parseDays(rawDay);
      if (days.isEmpty) {
        warnings.add(
          'Baris $rowNum ("$title") dilewati: hari "$rawDay" tidak dikenali.',
        );
        continue;
      }

      final timeRange = parseTimeRange(rawStart, rawEndText: rawEnd);
      if (timeRange == null) {
        warnings.add(
          'Baris $rowNum ("$title") dilewati: jam "$rawStart" tidak valid (gunakan contoh 07:30).',
        );
        continue;
      }

      for (final day in days) {
        entries.add(
          ParsedScheduleEntry(
            sourceRowNumber: rowNum,
            dayOfWeek: day,
            startTime: timeRange.start,
            endTime: timeRange.end,
            title: title,
            category: category.isEmpty ? inferredCategory : category,
            location: location,
            note: note,
          ),
        );
      }
    }

    return ScheduleImportPreview(
      entries: entries,
      warnings: warnings,
      detectedHeaders: headerDetection.detectedLabels,
    );
  }

  static bool _isFooterOrSectionBreak(
    List<String> row,
    String title,
    String rawDay,
    String rawStart,
  ) {
    final firstNonEmpty = row
        .firstWhere((c) => c.trim().isNotEmpty, orElse: () => '')
        .trim()
        .toLowerCase();
    final lowerTitle = title.trim().toLowerCase();
    for (final marker in const <String>[
      'total',
      'rekap',
      'jumlah',
      'ringkasan',
      'catatan penting',
    ]) {
      if (firstNonEmpty.startsWith(marker) || lowerTitle.startsWith(marker)) {
        return true;
      }
    }
    if (rawDay.isEmpty && rawStart.isEmpty) {
      final nonEmptyCount = row.where((c) => c.trim().isNotEmpty).length;
      if (nonEmptyCount <= 1) {
        return true;
      }
    }
    return false;
  }

  /// Menghasilkan berkas template `.xlsx` yang valid dengan contoh jadwal siap edit.
  Uint8List buildTemplateXlsx() {
    const headers = <String>[
      'Hari',
      'Jam Mulai',
      'Jam Selesai',
      'Judul',
      'Kategori',
      'Ruang/Lokasi',
      'Catatan',
    ];

    const sampleRows = <List<String>>[
      <String>[
        'Senin',
        '07:30',
        '09:10',
        'Algoritma & Struktur Data',
        'Kuliah',
        'Lab Komputer 2',
        'Bawa laptop & modul praktikum',
      ],
      <String>[
        'Senin, Rabu',
        '13:00',
        '14:40',
        'Sistem Basis Data',
        'Kuliah',
        'Ruang R.304',
        'Dosen: Pak Arif',
      ],
      <String>[
        'Selasa',
        '09:30',
        '11:10',
        'Rekayasa Perangkat Lunak',
        'Kuliah',
        'Ruang R.201',
        'Presentasi progres sprint',
      ],
      <String>[
        'Kamis',
        '16:00',
        '17:00',
        'Evaluasi Tugas & Catatan Mingguan',
        'Produktivitas',
        'Meja Belajar',
        'Sinkronkan progress via LAN',
      ],
      <String>[
        'Sabtu',
        '06:30',
        '07:30',
        'Jogging Pagi',
        'Kesehatan',
        'Taman Kota',
        'Tautkan dengan habit olahraga',
      ],
    ];

    final allRows = <List<String>>[headers, ...sampleRows];
    final sheetBuffer = StringBuffer()
      ..write('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>')
      ..write(
        '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">',
      )
      ..write('<sheetData>');

    for (var r = 0; r < allRows.length; r++) {
      final rowNumber = r + 1;
      sheetBuffer.write('<row r="$rowNumber">');
      final row = allRows[r];
      for (var c = 0; c < row.length; c++) {
        final colLetter = _columnIndexToLetters(c);
        final ref = '$colLetter$rowNumber';
        final escaped = _escapeXml(row[c]);
        final styleAttr = r == 0 ? ' s="1"' : '';
        sheetBuffer.write(
          '<c r="$ref"$styleAttr t="inlineStr"><is><t>$escaped</t></is></c>',
        );
      }
      sheetBuffer.write('</row>');
    }
    sheetBuffer.write('</sheetData></worksheet>');

    const contentTypesXml =
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
        '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
        '<Default Extension="xml" ContentType="application/xml"/>'
        '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>'
        '<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>'
        '<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>'
        '</Types>';

    const rootRelsXml =
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>'
        '</Relationships>';

    const workbookXml =
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" '
        'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">'
        '<sheets><sheet name="Jadwal" sheetId="1" r:id="rId1"/></sheets>'
        '</workbook>';

    const workbookRelsXml =
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>'
        '<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>'
        '</Relationships>';

    const stylesXml =
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">'
        '<fonts count="2">'
        '<font><sz val="11"/><name val="Calibri"/></font>'
        '<font><b/><sz val="11"/><name val="Calibri"/></font>'
        '</fonts>'
        '<fills count="2">'
        '<fill><patternFill patternType="none"/></fill>'
        '<fill><patternFill patternType="gray125"/></fill>'
        '</fills>'
        '<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>'
        '<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>'
        '<cellXfs count="2">'
        '<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>'
        '<xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/>'
        '</cellXfs>'
        '</styleSheet>';

    final archive = Archive()
      ..addFile(ArchiveFile.string('[Content_Types].xml', contentTypesXml))
      ..addFile(ArchiveFile.string('_rels/.rels', rootRelsXml))
      ..addFile(ArchiveFile.string('xl/workbook.xml', workbookXml))
      ..addFile(
        ArchiveFile.string('xl/_rels/workbook.xml.rels', workbookRelsXml),
      )
      ..addFile(ArchiveFile.string('xl/styles.xml', stylesXml))
      ..addFile(
        ArchiveFile.string(
          'xl/worksheets/sheet1.xml',
          sheetBuffer.toString(),
        ),
      );

    final encoded = ZipEncoder().encode(archive);
    return Uint8List.fromList(encoded);
  }

  /// Mengurangi [offsetMinutes] dari jam `HH:MM` (contoh `07:30` - 15 mnt -> `07:15`).
  static String subtractMinutesFromHhmm(String hhmm, int offsetMinutes) {
    if (offsetMinutes <= 0) return hhmm;
    final parts = hhmm.split(':');
    if (parts.length != 2) return hhmm;
    final hour = int.tryParse(parts[0]) ?? 0;
    final minute = int.tryParse(parts[1]) ?? 0;
    final totalMinutes = (hour * 60 + minute - offsetMinutes) % (24 * 60);
    final normalized = totalMinutes < 0 ? totalMinutes + 24 * 60 : totalMinutes;
    final h = (normalized ~/ 60).toString().padLeft(2, '0');
    final m = (normalized % 60).toString().padLeft(2, '0');
    return '$h:$m';
  }

  /// Mem-parsing string hari (`Senin`, `Sen-Kam`, `Kamis\n(Terpadat)`, `Mon, Wed`, `Setiap Hari`, `1..7`).
  static List<int> parseDays(String raw) {
    final withoutParens = raw.replaceAll(RegExp(r'\([^)]*\)'), ' ');
    final cleaned = withoutParens
        .replaceAll(RegExp(r'[\r\n]+'), ' ')
        .replaceAll(RegExp(r'\s+'), ' ')
        .trim()
        .toLowerCase();
    if (cleaned.isEmpty) return const <int>[];

    if (cleaned == 'setiap hari' ||
        cleaned == 'tiap hari' ||
        cleaned == 'harian' ||
        cleaned == 'daily' ||
        cleaned == 'everyday' ||
        cleaned == 'all') {
      return const <int>[1, 2, 3, 4, 5, 6, 7];
    }
    if (cleaned == 'hari kerja' ||
        cleaned == 'weekday' ||
        cleaned == 'weekdays') {
      return const <int>[1, 2, 3, 4, 5];
    }
    if (cleaned == 'akhir pekan' ||
        cleaned == 'weekend' ||
        cleaned == 'weekends') {
      return const <int>[6, 7];
    }

    final result = <int>{};
    final tokens = cleaned.split(RegExp(r'[,;/&+]+'));
    for (final rawToken in tokens) {
      final token = rawToken.trim();
      if (token.isEmpty) continue;

      final rangeMatch = RegExp(
        r'^([a-z0-9]+)\s*[-–—]+\s*([a-z0-9]+)$',
      ).firstMatch(token);
      if (rangeMatch != null) {
        final start = _singleDayFromToken(rangeMatch.group(1)!);
        final end = _singleDayFromToken(rangeMatch.group(2)!);
        if (start != null && end != null) {
          if (start <= end) {
            for (var d = start; d <= end; d++) {
              result.add(d);
            }
          } else {
            for (var d = start; d <= 7; d++) {
              result.add(d);
            }
            for (var d = 1; d <= end; d++) {
              result.add(d);
            }
          }
          continue;
        }
      }

      // Cek apakah ada kata `sd` atau `sampai`
      final sdParts = token.split(RegExp(r'\s+(?:s\.?d\.?|sampai|to)\s+'));
      if (sdParts.length == 2) {
        final start = _singleDayFromToken(sdParts[0].trim());
        final end = _singleDayFromToken(sdParts[1].trim());
        if (start != null && end != null && start <= end) {
          for (var d = start; d <= end; d++) {
            result.add(d);
          }
          continue;
        }
      }

      final single = _singleDayFromToken(token);
      if (single != null) {
        result.add(single);
      }
    }

    final list = result.toList()..sort();
    return list;
  }

  static int? _singleDayFromToken(String token) {
    switch (token.trim().toLowerCase()) {
      case '1':
      case 'sen':
      case 'senin':
      case 'mon':
      case 'monday':
        return 1;
      case '2':
      case 'sel':
      case 'selasa':
      case 'tue':
      case 'tues':
      case 'tuesday':
        return 2;
      case '3':
      case 'rab':
      case 'rabu':
      case 'wed':
      case 'wednesday':
        return 3;
      case '4':
      case 'kam':
      case 'kamis':
      case 'thu':
      case 'thur':
      case 'thurs':
      case 'thursday':
        return 4;
      case '5':
      case 'jum':
      case 'jumat':
      case "jum'at":
      case 'fri':
      case 'friday':
        return 5;
      case '6':
      case 'sab':
      case 'sabtu':
      case 'sat':
      case 'saturday':
        return 6;
      case '7':
      case 'min':
      case 'minggu':
      case 'ahad':
      case 'sun':
      case 'sunday':
        return 7;
      default:
        return null;
    }
  }

  /// Mem-parsing rentang waktu (`07:30 - 09:10`, `07.30`, `0.3125`) menjadi `HH:MM`.
  static ({String start, String end})? parseTimeRange(
    String rawStartText, {
    String rawEndText = '',
  }) {
    final cleanedStart = rawStartText.trim();
    if (cleanedStart.isEmpty) return null;

    // Cek pola rentang di satu sel: `07:30 - 09:10` atau `07.30–09.10`
    final rangeMatch = RegExp(
      r'^([0-9]{1,2}[:.][0-9]{2}(?:\s*[ap]m)?)\s*(?:-|–|—|s\.?d\.?|to)\s*([0-9]{1,2}[:.][0-9]{2}(?:\s*[ap]m)?)(?:\s*(?:wib|wita|wit))?$',
      caseSensitive: false,
    ).firstMatch(cleanedStart);
    if (rangeMatch != null) {
      final s = parseSingleTime(rangeMatch.group(1)!);
      final e = parseSingleTime(rangeMatch.group(2)!);
      if (s != null) {
        return (start: s, end: e ?? '');
      }
    }

    final start = parseSingleTime(cleanedStart);
    if (start == null) return null;

    final end = rawEndText.trim().isNotEmpty ? parseSingleTime(rawEndText) : null;
    return (start: start, end: end ?? '');
  }

  /// Mem-parsing satu nilai waktu (`7:30`, `07.30`, `1:15 PM`, atau angka serial Excel `0.3125`).
  static String? parseSingleTime(String raw) {
    final cleaned = raw
        .trim()
        .toLowerCase()
        .replaceAll(RegExp(r'\b(wib|wita|wit)\b'), '')
        .trim();
    if (cleaned.isEmpty) return null;

    // Cek format teks HH:MM atau HH.MM (opsional am/pm)
    final textMatch = RegExp(
      r'^(\d{1,2})[:.](\d{2})(?::\d{2})?\s*(am|pm)?$',
    ).firstMatch(cleaned);
    if (textMatch != null) {
      var hour = int.tryParse(textMatch.group(1)!) ?? -1;
      final minute = int.tryParse(textMatch.group(2)!) ?? -1;
      final meridiem = textMatch.group(3);
      if (meridiem == 'pm' && hour >= 1 && hour <= 11) {
        hour += 12;
      } else if (meridiem == 'am' && hour == 12) {
        hour = 0;
      }
      if (hour >= 0 && hour <= 23 && minute >= 0 && minute <= 59) {
        return '${hour.toString().padLeft(2, '0')}:${minute.toString().padLeft(2, '0')}';
      }
    }

    // Cek angka serial waktu Excel (0 <= v < 1, atau serial tanggal+waktu > 1)
    if (cleaned.contains('.') || cleaned.contains(',')) {
      final numeric = double.tryParse(cleaned.replaceAll(',', '.'));
      if (numeric != null && numeric >= 0) {
        final fraction =
            numeric >= 1 ? numeric - numeric.floorToDouble() : numeric;
        if (numeric < 1 || fraction > 0.0001) {
          final totalMinutes = (fraction * 24 * 60).round() % (24 * 60);
          final hour = totalMinutes ~/ 60;
          final minute = totalMinutes % 60;
          return '${hour.toString().padLeft(2, '0')}:${minute.toString().padLeft(2, '0')}';
        }
      }
    }

    return null;
  }

  // ---------------------------------------------------------------------------
  // Internal OpenXML & CSV Parsing
  // ---------------------------------------------------------------------------

  static String _normalizeZipPath(String path) =>
      path.replaceAll('\\', '/').replaceFirst(RegExp(r'^/+'), '');

  static List<String> _readSharedStrings(Map<String, ArchiveFile> fileMap) {
    final sstFile = fileMap['xl/sharedStrings.xml'];
    if (sstFile == null) return const <String>[];

    final xmlText = utf8.decode(sstFile.content, allowMalformed: true);
    final doc = XmlDocument.parse(xmlText);
    final result = <String>[];
    for (final si in doc.findAllElements('si')) {
      final buffer = StringBuffer();
      for (final t in si.findAllElements('t')) {
        buffer.write(t.innerText);
      }
      result.add(buffer.toString());
    }
    return result;
  }

  static List<({String name, String path})> _resolveSheetTargets(
    Map<String, ArchiveFile> fileMap,
  ) {
    final workbookFile = fileMap['xl/workbook.xml'];
    if (workbookFile == null) {
      final fallback = fileMap.keys
          .where((k) => k.startsWith('xl/worksheets/') && k.endsWith('.xml'))
          .toList()
        ..sort();
      return fallback
          .asMap()
          .entries
          .map((e) => (name: 'Sheet${e.key + 1}', path: e.value))
          .toList();
    }

    final relMap = <String, String>{};
    final relsFile = fileMap['xl/_rels/workbook.xml.rels'];
    if (relsFile != null) {
      final relsDoc = XmlDocument.parse(
        utf8.decode(relsFile.content, allowMalformed: true),
      );
      for (final rel in relsDoc.findAllElements('Relationship')) {
        final id = rel.getAttribute('Id');
        final target = rel.getAttribute('Target');
        if (id != null && target != null) {
          var normalized = _normalizeZipPath(target);
          if (!normalized.startsWith('xl/')) {
            normalized = 'xl/$normalized';
          }
          relMap[id] = normalized;
        }
      }
    }

    final wbDoc = XmlDocument.parse(
      utf8.decode(workbookFile.content, allowMalformed: true),
    );
    final targets = <({String name, String path})>[];
    var index = 1;
    for (final sheet in wbDoc.findAllElements('sheet')) {
      final name = sheet.getAttribute('name') ?? 'Sheet$index';
      final rId = sheet.getAttribute('r:id') ??
          sheet.attributes
              .where((a) => a.name.local == 'id')
              .map((a) => a.value)
              .firstOrNull;
      final resolvedPath =
          (rId != null ? relMap[rId] : null) ?? 'xl/worksheets/sheet$index.xml';
      if (fileMap.containsKey(resolvedPath)) {
        targets.add((name: name, path: resolvedPath));
      }
      index++;
    }
    return targets;
  }

  static List<List<String>> _parseWorksheetXml(
    String xmlText,
    List<String> sharedStrings,
  ) {
    final doc = XmlDocument.parse(xmlText);
    const maxColLimit = 256;
    final rows = <List<String>>[];

    for (final rowEl in doc.findAllElements('row')) {
      final cellMap = <int, String>{};
      var maxCol = -1;
      var fallbackCol = 0;

      for (final cell in rowEl.findAllElements('c')) {
        final ref = cell.getAttribute('r');
        final colIdx = ref != null ? _columnIndexFromRef(ref) : fallbackCol;
        fallbackCol = colIdx + 1;
        if (colIdx < 0 || colIdx >= maxColLimit) continue;
        if (colIdx > maxCol) maxCol = colIdx;

        final type = cell.getAttribute('t') ?? '';
        var value = '';

        if (type == 'inlineStr') {
          final isEl = cell.findElements('is').firstOrNull;
          if (isEl != null) {
            final buffer = StringBuffer();
            for (final t in isEl.findAllElements('t')) {
              buffer.write(t.innerText);
            }
            value = buffer.toString();
          }
        } else {
          final vEl = cell.findElements('v').firstOrNull;
          final rawV = vEl?.innerText ?? '';
          if (type == 's') {
            final sstIdx = int.tryParse(rawV);
            if (sstIdx != null &&
                sstIdx >= 0 &&
                sstIdx < sharedStrings.length) {
              value = sharedStrings[sstIdx];
            }
          } else if (type == 'b') {
            value = rawV == '1' ? 'TRUE' : 'FALSE';
          } else {
            value = rawV;
          }
        }

        cellMap[colIdx] = value.trim();
      }

      if (maxCol < 0) continue;
      final rowValues = List<String>.generate(
        maxCol + 1,
        (i) => cellMap[i] ?? '',
      );
      if (rowValues.any((v) => v.isNotEmpty)) {
        rows.add(rowValues);
      }
    }

    return rows;
  }

  static int _columnIndexFromRef(String ref) {
    var col = 0;
    for (final code in ref.codeUnits) {
      if (code >= 65 && code <= 90) {
        col = col * 26 + (code - 64);
      } else if (code >= 97 && code <= 122) {
        col = col * 26 + (code - 96);
      } else {
        break;
      }
      if (col > 100000) return 100000;
    }
    return col > 0 ? col - 1 : 0;
  }

  static String _columnIndexToLetters(int index) {
    var n = index + 1;
    final buffer = StringBuffer();
    while (n > 0) {
      final rem = (n - 1) % 26;
      buffer.writeCharCode(65 + rem);
      n = (n - 1) ~/ 26;
    }
    return buffer.toString().split('').reversed.join();
  }

  static String _escapeXml(String input) {
    return input
        .replaceAll('&', '&amp;')
        .replaceAll('<', '&lt;')
        .replaceAll('>', '&gt;')
        .replaceAll('"', '&quot;')
        .replaceAll("'", '&apos;');
  }

  static List<List<String>> _parseCsvText(String rawText) {
    var text = rawText;
    if (text.startsWith('\uFEFF')) {
      text = text.substring(1);
    }
    if (text.trim().isEmpty) return const <List<String>>[];

    // Deteksi delimiter di luar tanda kutip pada baris pertama
    var commaCount = 0;
    var semiCount = 0;
    var q = false;
    for (var i = 0; i < text.length; i++) {
      final ch = text[i];
      if (ch == '"') {
        if (q && i + 1 < text.length && text[i + 1] == '"') {
          i++;
        } else {
          q = !q;
        }
      } else if (!q && (ch == '\n' || ch == '\r')) {
        break;
      } else if (!q) {
        if (ch == ',') commaCount++;
        if (ch == ';') semiCount++;
      }
    }
    final delimiter = semiCount > commaCount ? ';' : ',';

    // RFC 4180 single-pass parser mendukung sel quoted multiline
    final rows = <List<String>>[];
    var row = <String>[];
    final current = StringBuffer();
    var inQuotes = false;

    void flushRow() {
      row.add(current.toString().trim());
      current.clear();
      if (row.any((c) => c.isNotEmpty)) {
        rows.add(row);
      }
      row = <String>[];
    }

    for (var i = 0; i < text.length; i++) {
      final ch = text[i];
      if (ch == '"') {
        if (inQuotes && i + 1 < text.length && text[i + 1] == '"') {
          current.write('"');
          i++;
        } else {
          inQuotes = !inQuotes;
        }
      } else if (!inQuotes && ch == delimiter) {
        row.add(current.toString().trim());
        current.clear();
      } else if (!inQuotes && ch == '\r') {
        if (i + 1 < text.length && text[i + 1] == '\n') {
          i++;
        }
        flushRow();
      } else if (!inQuotes && ch == '\n') {
        flushRow();
      } else {
        current.write(ch);
      }
    }
    if (current.isNotEmpty || row.isNotEmpty) {
      flushRow();
    }
    return rows;
  }

  // ---------------------------------------------------------------------------
  // Matrix Timetable Detection & Parsing (e.g. Jadwal Mingguan per Blok Waktu)
  // ---------------------------------------------------------------------------

  static ScheduleImportPreview? _tryParseMatrixSheet(List<List<String>> rows) {
    final scanLimit = rows.length < 10 ? rows.length : 10;
    final headerRangeRegex = RegExp(
      r'([0-9]{1,2}[:.][0-9]{2})\s*(?:-|–|—|s\.?d\.?|to)\s*([0-9]{1,2}[:.][0-9]{2})',
      caseSensitive: false,
    );

    for (var r = 0; r < scanLimit; r++) {
      final row = rows[r];
      int? dayCol;
      int? noteCol;
      final timeBlocks =
          <({int col, String label, String startTime, String endTime})>[];

      for (var c = 0; c < row.length; c++) {
        final rawHeader = row[c].trim();
        if (rawHeader.isEmpty) continue;
        final lower = rawHeader.toLowerCase();

        if (dayCol == null &&
            (lower == 'hari' ||
                lower == 'day' ||
                lower == 'days' ||
                lower == 'weekday')) {
          dayCol = c;
          continue;
        }

        final rangeMatch = headerRangeRegex.firstMatch(rawHeader);
        if (rangeMatch != null) {
          final s = parseSingleTime(rangeMatch.group(1)!);
          final e = parseSingleTime(rangeMatch.group(2)!);
          if (s != null) {
            final cleanBlockLabel = rawHeader
                .replaceAll(RegExp(r'\([^)]*\)'), '')
                .replaceAll(RegExp(r'[-–—]+\s*.*$'), '')
                .trim();
            timeBlocks.add((
              col: c,
              label: cleanBlockLabel.isEmpty ? 'Jadwal' : cleanBlockLabel,
              startTime: s,
              endTime: e ?? '',
            ));
            continue;
          }
        }

        if (noteCol == null &&
            (lower.contains('fokus') ||
                lower.contains('catatan') ||
                lower.contains('note'))) {
          noteCol = c;
        }
      }

      if (dayCol == null || timeBlocks.length < 2) continue;

      final entries = <ParsedScheduleEntry>[];
      for (var i = r + 1; i < rows.length; i++) {
        final dataRow = rows[i];
        final rowNum = i + 1;
        final rawDay = dayCol < dataRow.length ? dataRow[dayCol].trim() : '';
        if (rawDay.isEmpty) {
          if (entries.isNotEmpty) break;
          continue;
        }

        final days = parseDays(rawDay);
        if (days.isEmpty) {
          if (entries.isNotEmpty) break;
          continue;
        }

        final rowNote =
            (noteCol != null && noteCol < dataRow.length)
                ? dataRow[noteCol].trim()
                : '';

        for (final block in timeBlocks) {
          if (block.col >= dataRow.length) continue;
          final cellText = dataRow[block.col].trim();
          if (cellText.isEmpty) continue;

          final parsedLines = _parseMatrixCellLines(
            cellText: cellText,
            blockLabel: block.label,
            defaultStart: block.startTime,
            defaultEnd: block.endTime,
          );

          for (final day in days) {
            for (final item in parsedLines) {
              entries.add(
                ParsedScheduleEntry(
                  sourceRowNumber: rowNum,
                  dayOfWeek: day,
                  startTime: item.startTime,
                  endTime: item.endTime,
                  title: item.title,
                  category: item.category,
                  location: item.location,
                  note: rowNote,
                ),
              );
            }
          }
        }
      }

      return ScheduleImportPreview(
        entries: entries,
        warnings: const <String>[],
        detectedHeaders: <String, String>{
          'mode': 'Matriks Mingguan',
          'day': row[dayCol].trim(),
          'blocks': '${timeBlocks.length} blok waktu',
        },
      );
    }

    return null;
  }

  static List<
      ({
        String startTime,
        String endTime,
        String title,
        String category,
        String location,
      })> _parseMatrixCellLines({
    required String cellText,
    required String blockLabel,
    required String defaultStart,
    required String defaultEnd,
  }) {
    final rawLines = cellText
        .split(RegExp(r'\r?\n'))
        .map((l) => l.trim())
        .where((l) => l.isNotEmpty)
        .toList();
    if (rawLines.isEmpty) return const [];

    final lineTimePrefix = RegExp(
      r'^([0-9]{1,2}[:.][0-9]{2})\s*(?:[-–—]\s*([0-9]{1,2}[:.][0-9]{2}))?\s*(?:[:.\-–—]\s*)?(.*)$',
    );
    final hasAnyTimedLine = rawLines.any((l) {
      final m = lineTimePrefix.firstMatch(l);
      return m != null && parseSingleTime(m.group(1)!) != null;
    });

    if (!hasAnyTimedLine) {
      final combined = rawLines.join(' ');
      return <({
        String startTime,
        String endTime,
        String title,
        String category,
        String location,
      })>[
        (
          startTime: defaultStart,
          endTime: defaultEnd,
          title: combined,
          category: _inferMatrixCategory(combined, blockLabel),
          location: _extractRoomTag(combined),
        ),
      ];
    }

    final items = <({
      String startTime,
      String endTime,
      String title,
      String category,
      String location,
    })>[];

    for (final line in rawLines) {
      final m = lineTimePrefix.firstMatch(line);
      if (m != null) {
        final s = parseSingleTime(m.group(1)!);
        if (s != null) {
          final e =
              m.group(2) != null ? (parseSingleTime(m.group(2)!) ?? '') : '';
          var title = (m.group(3) ?? '').trim();
          if (title.isEmpty) title = line;
          title = title.replaceFirst(RegExp(r'\.$'), '').trim();
          items.add((
            startTime: s,
            endTime: e.isNotEmpty ? e : (items.isEmpty ? '' : defaultEnd),
            title: title,
            category: _inferMatrixCategory(title, blockLabel),
            location: _extractRoomTag(title),
          ));
          continue;
        }
      }

      if (items.isNotEmpty) {
        final prev = items.removeLast();
        final mergedTitle = '${prev.title} · $line';
        items.add((
          startTime: prev.startTime,
          endTime: prev.endTime,
          title: mergedTitle,
          category: _inferMatrixCategory(mergedTitle, blockLabel),
          location:
              prev.location.isNotEmpty ? prev.location : _extractRoomTag(line),
        ));
      } else {
        items.add((
          startTime: defaultStart,
          endTime: defaultEnd,
          title: line,
          category: _inferMatrixCategory(line, blockLabel),
          location: _extractRoomTag(line),
        ));
      }
    }

    return items;
  }

  static String _inferMatrixCategory(String text, String blockLabel) {
    final lower = text.toLowerCase();
    if (lower.contains('kuliah')) return 'Kuliah';
    if (lower.contains('olahraga') || lower.contains('calisthenics')) {
      return 'Olahraga';
    }
    if (lower.contains('sertifikat')) return 'Sertifikat';
    if (lower.contains('lab') ||
        lower.contains('ctf') ||
        lower.contains('study') ||
        lower.contains('teori') ||
        lower.contains('tugas')) {
      return 'Belajar & Lab';
    }
    if (lower.contains('screen-off') ||
        lower.contains('journaling') ||
        lower.contains('tidur')) {
      return 'Rutinitas Malam';
    }
    if (lower.contains('istirahat') || lower.contains('ibadah')) {
      return 'Istirahat';
    }
    return blockLabel;
  }

  static String _extractRoomTag(String text) {
    final match = RegExp(
      r'\(((?:IF\s*-\s*)?(?:RK|Lab|Ruang)[^)]+)\)',
      caseSensitive: false,
    ).firstMatch(text);
    return match?.group(1)?.trim() ?? '';
  }

  // ---------------------------------------------------------------------------
  // Header Detection & Column Mapping
  // ---------------------------------------------------------------------------

  static ({
    int headerRowIndex,
    Map<String, int> columns,
    Map<String, String> detectedLabels,
  }) _detectHeaderRow(List<List<String>> rows) {
    final scanLimit = rows.length < 10 ? rows.length : 10;
    for (var r = 0; r < scanLimit; r++) {
      final row = rows[r];
      final columns = <String, int>{};
      final labels = <String, String>{};

      for (var c = 0; c < row.length; c++) {
        final normalized = row[c]
            .trim()
            .toLowerCase()
            .replaceAll(RegExp(r'[_/]+'), ' ');
        if (normalized.isEmpty) continue;

        final matchedKey = _matchHeaderKey(normalized);
        if (matchedKey != null && !columns.containsKey(matchedKey)) {
          columns[matchedKey] = c;
          labels[matchedKey] = row[c].trim();
        }
      }

      final hasEssential = columns.containsKey('title') &&
          (columns.containsKey('day') || columns.containsKey('start'));
      if (hasEssential || columns.length >= 3) {
        return (
          headerRowIndex: r,
          columns: columns,
          detectedLabels: labels,
        );
      }
    }

    return (
      headerRowIndex: -1,
      columns: const <String, int>{},
      detectedLabels: const <String, String>{},
    );
  }

  static String? _matchHeaderKey(String cell) {
    const endAliases = <String>[
      'jam selesai',
      'waktu selesai',
      'selesai',
      'berakhir',
      'end time',
      'end',
    ];
    for (final alias in endAliases) {
      if (cell == alias || cell.contains(alias)) return 'end';
    }

    const startAliases = <String>[
      'jam mulai',
      'waktu mulai',
      'mulai',
      'jam',
      'waktu',
      'start time',
      'start',
      'time',
    ];
    for (final alias in startAliases) {
      if (cell == alias || cell.contains(alias)) return 'start';
    }

    const dayAliases = <String>['hari', 'weekday', 'days', 'day'];
    for (final alias in dayAliases) {
      if (cell == alias || cell.startsWith('$alias ')) return 'day';
    }

    const titleAliases = <String>[
      'mata kuliah',
      'matkul',
      'kegiatan',
      'aktivitas',
      'agenda',
      'judul',
      'nama',
      'jadwal',
      'subject',
      'course',
      'activity',
      'event',
      'title',
      'schedule',
    ];
    for (final alias in titleAliases) {
      if (cell == alias || cell.contains(alias)) return 'title';
    }

    const categoryAliases = <String>[
      'kategori',
      'category',
      'jenis',
      'tipe',
      'type',
    ];
    for (final alias in categoryAliases) {
      if (cell == alias || cell.contains(alias)) return 'category';
    }

    const locationAliases = <String>[
      'ruangan',
      'ruang',
      'lokasi',
      'tempat',
      'location',
      'room',
    ];
    for (final alias in locationAliases) {
      if (cell == alias || cell.contains(alias)) return 'location';
    }

    const noteAliases = <String>[
      'catatan',
      'keterangan',
      'sinergi',
      'dosen',
      'pengajar',
      'notes',
      'note',
      'desc',
    ];
    for (final alias in noteAliases) {
      if (cell == alias || cell.contains(alias)) return 'note';
    }

    return null;
  }

  static Map<String, int> _inferPositionalColumns(List<String> firstRow) {
    final col0Day = firstRow.isNotEmpty && parseDays(firstRow[0]).isNotEmpty;
    if (col0Day) {
      return const <String, int>{
        'day': 0,
        'start': 1,
        'title': 2,
        'category': 3,
        'location': 4,
        'note': 5,
      };
    }
    return const <String, int>{
      'title': 0,
      'day': 1,
      'start': 2,
      'category': 3,
      'location': 4,
      'note': 5,
    };
  }
}
