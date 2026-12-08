import 'package:awaken/core/crypto/secret_store.dart';
import 'package:awaken/core/database/app_database.dart';
import 'package:awaken/core/desktop/desktop_island_channel.dart';
import 'package:awaken/core/providers/app_providers.dart';
import 'package:awaken/core/theme/awaken_theme.dart';
import 'package:awaken/data/models/alarm_model.dart';
import 'package:awaken/domain/services/alarm_scheduler.dart';
import 'package:awaken/features/island/desktop_island_controller.dart';
import 'package:awaken/features/island/desktop_island_models.dart';
import 'package:awaken/features/island/dynamic_island_surface.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

class _NoopIslandBridge implements DesktopIslandBridge {
  @override
  bool get isSupported => true;

  @override
  Future<void> enterFullWindowMode() async {}

  @override
  Future<void> enterIslandMode({
    double canvasWidth = 460,
    double canvasHeight = 340,
    double topMargin = 8,
  }) async {}

  @override
  Future<void> exitApp() async {}

  @override
  Future<void> setAlarmRingingState(bool ringing) async {}

  @override
  void setEventCallbacks({
    VoidCallback? onCloseRequested,
    VoidCallback? onWindowFocusLost,
    void Function(String action)? onTrayAction,
    void Function(String shortcut)? onGlobalShortcut,
  }) {}

  @override
  Future<void> setInteractiveRegion({
    required double left,
    required double top,
    required double width,
    required double height,
    required double radius,
  }) async {}

  @override
  Future<void> setMinimizeToIslandOnClose(bool enabled) async {}

  @override
  Future<void> updateTrayHostState(bool hostActive) async {}

  @override
  Future<void> updateTrayTooltip(String tooltip) async {}
}

/// Membiarkan I/O asli (`sqflite_common_ffi` isolate) selesai di dalam `testWidgets`.
Future<void> _pumpRealIo(WidgetTester tester, {int rounds = 4}) async {
  for (var i = 0; i < rounds; i++) {
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 50)),
    );
    await tester.pump(const Duration(milliseconds: 60));
  }
}

void main() {
  late AppDatabase db;

  setUp(() async {
    db = await AppDatabase.openInMemory(
      deviceId: 'test-island-ui',
      deviceName: 'Test Island UI',
      platform: 'windows',
    );
  });

  tearDown(() async {
    await db.close();
  });

  Widget buildIslandHarness({
    required ProviderContainer container,
    required Brightness brightness,
    bool disableAnimations = false,
  }) {
    return UncontrolledProviderScope(
      container: container,
      child: MediaQuery(
        data: MediaQueryData(
          size: const Size(460, 340),
          disableAnimations: disableAnimations,
        ),
        child: MaterialApp(
          theme: AwakenTheme.build(brightness),
          home: const DynamicIslandSurface(),
        ),
      ),
    );
  }

  testWidgets(
    'DynamicIslandSurface renders compact, expanded (3 tabs), alarm alert, and light/dark themes without overflow',
    (WidgetTester tester) async {
      tester.view.physicalSize = const Size(460, 340);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      for (final brightness in const <Brightness>[
        Brightness.dark,
        Brightness.light,
      ]) {
        final container = ProviderContainer(
          overrides: <Override>[
            appDatabaseProvider.overrideWithValue(db),
            secretStoreProvider.overrideWithValue(InMemorySecretStore()),
            desktopIslandBridgeProvider.overrideWithValue(_NoopIslandBridge()),
            desktopIslandInitialModeProvider.overrideWithValue(
              DesktopWindowMode.dynamicIsland,
            ),
            desktopIslandControllerProvider.overrideWith((ref) {
              return DesktopIslandController(
                ref,
                ref.watch(desktopIslandBridgeProvider),
                initialMode: ref.watch(desktopIslandInitialModeProvider),
                enableBackgroundPoller: false,
              );
            }),
          ],
        );

        await tester.pumpWidget(
          buildIslandHarness(container: container, brightness: brightness),
        );
        await _pumpRealIo(tester);
        expect(tester.takeException(), isNull);
        expect(find.text('AWAKEN'), findsOneWidget);

        // Tap compact pill -> expand hub
        await tester.tap(find.text('AWAKEN'));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 500));
        await tester.pump(const Duration(milliseconds: 250));
        expect(tester.takeException(), isNull);
        expect(find.text('Ikhtisar'), findsOneWidget);
        expect(find.text('Notifikasi'), findsOneWidget);
        expect(find.text('Sync LAN'), findsOneWidget);

        // Switch tabs inside expanded hub
        await tester.tap(find.text('Notifikasi'));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 200));
        expect(find.text('Belum ada notifikasi atau pengingat'), findsOneWidget);

        await tester.tap(find.text('Sync LAN'));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 200));
        expect(find.text('Mode Sync Host Nonaktif'), findsOneWidget);
        expect(find.text('Buka Pairing QR'), findsOneWidget);

        // Trigger ringing alarm -> auto-expands into alarm alert with Enter 2x badge & Matikan button
        final ctrl = container.read(desktopIslandControllerProvider.notifier);
        ctrl.triggerAlarmRinging(
          AlarmRingEvent(
            alarm: const AlarmModel(
              id: 'a-ui-1',
              title: 'Kuliah Pagi',
              timeHhmm: '06:30',
              repeatRule: AlarmRepeatRule.daily,
              snoozeMin: 5,
              syncDismiss: true,
              createdAt: '2026-12-08T00:00:00.000Z',
              updatedAt: '2026-12-08T00:00:00.000Z',
              updatedByDevice: 'test-island-ui',
            ),
            triggeredAt: DateTime(2026, 12, 8, 6, 30),
          ),
        );
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 500));
        await tester.pump(const Duration(milliseconds: 250));
        expect(tester.takeException(), isNull);
        expect(find.text('Kuliah Pagi'), findsOneWidget);
        expect(find.text('Enter 2× Matikan'), findsOneWidget);
        expect(find.text('Matikan'), findsOneWidget);

        await tester.tap(find.text('Matikan'));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 500));
        await _pumpRealIo(tester, rounds: 2);
        expect(
          container.read(desktopIslandControllerProvider).isAlarmRinging,
          isFalse,
        );

        await tester.pumpWidget(const SizedBox.shrink());
        container.dispose();
        await _pumpRealIo(tester, rounds: 2);
      }
    },
  );

  testWidgets(
    'DynamicIslandSurface supports reduced-motion mode and sync/reminder alerts cleanly',
    (WidgetTester tester) async {
      tester.view.physicalSize = const Size(460, 340);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      final container = ProviderContainer(
        overrides: <Override>[
          appDatabaseProvider.overrideWithValue(db),
          secretStoreProvider.overrideWithValue(InMemorySecretStore()),
          desktopIslandBridgeProvider.overrideWithValue(_NoopIslandBridge()),
          desktopIslandInitialModeProvider.overrideWithValue(
            DesktopWindowMode.dynamicIsland,
          ),
          desktopIslandControllerProvider.overrideWith((ref) {
            return DesktopIslandController(
              ref,
              ref.watch(desktopIslandBridgeProvider),
              initialMode: ref.watch(desktopIslandInitialModeProvider),
              enableBackgroundPoller: false,
            );
          }),
        ],
      );

      await tester.pumpWidget(
        buildIslandHarness(
          container: container,
          brightness: Brightness.dark,
          disableAnimations: true,
        ),
      );
      await _pumpRealIo(tester);

      final ctrl = container.read(desktopIslandControllerProvider.notifier);
      ctrl.pushNotification(
        kind: IslandAlertKind.reminder,
        title: 'Jadwal dalam 15 menit',
        subtitle: 'Algoritma (08:00 · R.301)',
      );
      await tester.pump();
      expect(tester.takeException(), isNull);
      expect(find.text('Jadwal dalam 15 menit'), findsOneWidget);
      expect(find.text('Algoritma (08:00 · R.301)'), findsOneWidget);

      ctrl.dismissActiveAlert();
      await tester.pump();
      expect(find.byIcon(Icons.notifications_rounded), findsOneWidget);
      expect(find.text('1'), findsOneWidget);

      await tester.pumpWidget(const SizedBox.shrink());
      container.dispose();
      await _pumpRealIo(tester, rounds: 2);
    },
  );
}
