import 'package:awaken/app.dart';
import 'package:awaken/core/crypto/secret_store.dart';
import 'package:awaken/core/database/app_database.dart';
import 'package:awaken/core/providers/app_providers.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

/// Membiarkan I/O asli (`sqflite_common_ffi` isolate & `NetworkInterface`) selesai di dalam `testWidgets`.
Future<void> _pumpRealIo(WidgetTester tester, {int rounds = 5}) async {
  for (var i = 0; i < rounds; i++) {
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 60)),
    );
    await tester.pump(const Duration(milliseconds: 120));
  }
}

void main() {
  late AppDatabase db;

  setUp(() async {
    db = await AppDatabase.openInMemory(
      deviceId: 'test-ui-device',
      deviceName: 'Test Desktop',
      platform: 'windows',
    );
  });

  tearDown(() async {
    await db.close();
  });

  testWidgets(
    'AWAKEN smoke test: navigasi 5 tab & tambah dompet, habit, serta alarm',
    (WidgetTester tester) async {
      tester.view.physicalSize = const Size(1280, 800);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      final secretStore = InMemorySecretStore();

      await tester.pumpWidget(
        ProviderScope(
          overrides: <Override>[
            appDatabaseProvider.overrideWithValue(db),
            secretStoreProvider.overrideWithValue(secretStore),
          ],
          child: const AwakenApp(),
        ),
      );
      await _pumpRealIo(tester);

      // 1. Dashboard tampil bersih
      expect(find.text('AWAKEN'), findsWidgets);
      expect(find.text('Ringkasan Habit Hari Ini'), findsOneWidget);
      expect(find.text('Alarm Terdekat'), findsOneWidget);

      // 2. Navigasi ke tab Keuangan & tambah dompet
      await tester.tap(find.text('Keuangan').first);
      await _pumpRealIo(tester);
      expect(find.text('Daftar Dompet'), findsOneWidget);

      await tester.tap(find.text('Tambah Dompet').first);
      await tester.pumpAndSettle();
      await tester.enterText(
        find.widgetWithText(TextField, 'Nama Dompet'),
        'Dompet Tunai',
      );
      await tester.enterText(
        find.widgetWithText(TextField, 'Saldo Awal (Rp)'),
        '250000',
      );
      await tester.tap(find.text('Simpan'));
      await _pumpRealIo(tester);
      expect(find.text('Dompet Tunai'), findsOneWidget);
      expect(find.text('Rp 250.000'), findsWidgets);

      // 3. Navigasi ke tab Habit & tambah habit
      await tester.tap(find.text('Habit').first);
      await _pumpRealIo(tester);
      expect(find.text('Habit & Streak'), findsOneWidget);

      await tester.tap(find.text('Tambah Habit').first);
      await tester.pumpAndSettle();
      await tester.enterText(
        find.widgetWithText(TextField, 'Nama Habit'),
        'Olahraga Pagi',
      );
      await tester.tap(find.text('Simpan'));
      await _pumpRealIo(tester);
      expect(find.text('Olahraga Pagi'), findsOneWidget);

      // 4. Navigasi ke tab Alarm & tambah alarm
      await tester.tap(find.text('Alarm').first);
      await _pumpRealIo(tester);
      expect(find.text('Profil Senyap Kuliah'), findsOneWidget);

      await tester.tap(find.text('Tambah Alarm').first);
      await tester.pumpAndSettle();
      await tester.enterText(
        find.widgetWithText(TextField, 'Judul Alarm'),
        'Bangun Kuliah',
      );
      await tester.enterText(
        find.widgetWithText(TextField, 'Jam (HH:MM 24-jam)'),
        '05:30',
      );
      await tester.tap(find.text('Simpan'));
      await _pumpRealIo(tester);
      expect(find.text('Bangun Kuliah'), findsOneWidget);
      expect(find.text('05:30'), findsOneWidget);

      // 5. Navigasi ke sub-halaman Diagnostik HyperOS lalu kembali ke Sync LAN
      await tester.tap(find.text('Cek'));
      await _pumpRealIo(tester);
      expect(find.text('Cek Kesehatan Alarm HyperOS'), findsOneWidget);
      expect(find.text('Mode Desktop Windows / Non-Android'), findsOneWidget);

      await tester.tap(find.text('Sync LAN').first);
      await _pumpRealIo(tester);
      expect(find.text('Sinkronisasi LAN'), findsOneWidget);
      expect(find.text('Mode Sync Host'), findsOneWidget);
      expect(find.text('Buka Pairing (60 dtk)'), findsOneWidget);

      // Lepas widget tree agar seluruh timer AlarmScheduler & provider dibersihkan.
      await tester.pumpWidget(const SizedBox.shrink());
      await _pumpRealIo(tester, rounds: 2);
    },
  );

  testWidgets(
    'Jadwal Mingguan & dialog Import Excel tampil responsif di desktop dan mobile tanpa overflow',
    (WidgetTester tester) async {
      for (final size in const <Size>[Size(1280, 800), Size(390, 844)]) {
        tester.view.physicalSize = size;
        tester.view.devicePixelRatio = 1.0;

        final secretStore = InMemorySecretStore();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[
              appDatabaseProvider.overrideWithValue(db),
              secretStoreProvider.overrideWithValue(secretStore),
            ],
            child: const AwakenApp(),
          ),
        );
        await _pumpRealIo(tester);

        await tester.tap(find.text('Alarm').first);
        await _pumpRealIo(tester);
        await tester.tap(find.text('Jadwal Mingguan'));
        await _pumpRealIo(tester);
        expect(
          find.text('Import Jadwal dari Excel (.xlsx / .csv)'),
          findsOneWidget,
        );

        await tester.tap(find.text('Import File Excel'));
        await tester.pumpAndSettle();
        expect(
          find.text('Import Jadwal Excel (.xlsx / .csv)'),
          findsOneWidget,
        );
        expect(find.text('Simpan Template .xlsx'), findsOneWidget);

        await tester.tap(find.text('Batal'));
        await tester.pumpAndSettle();

        await tester.pumpWidget(const SizedBox.shrink());
        await _pumpRealIo(tester, rounds: 2);
      }
      tester.view.resetPhysicalSize();
      tester.view.resetDevicePixelRatio();
    },
  );
}
