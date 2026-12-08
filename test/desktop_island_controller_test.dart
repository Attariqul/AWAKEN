import 'package:awaken/core/crypto/secret_store.dart';
import 'package:awaken/core/database/app_database.dart';
import 'package:awaken/core/desktop/desktop_island_channel.dart';
import 'package:awaken/core/providers/app_providers.dart';
import 'package:awaken/data/models/alarm_model.dart';
import 'package:awaken/data/repositories/schedule_repository.dart';
import 'package:awaken/domain/services/alarm_scheduler.dart';
import 'package:awaken/features/island/desktop_island_controller.dart';
import 'package:awaken/features/island/desktop_island_models.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

class FakeDesktopIslandBridge implements DesktopIslandBridge {
  @override
  bool get isSupported => true;

  VoidCallback? onCloseRequested;
  VoidCallback? onWindowFocusLost;
  void Function(String action)? onTrayAction;
  void Function(String shortcut)? onGlobalShortcut;

  int enterIslandCalls = 0;
  int enterFullCalls = 0;
  int exitAppCalls = 0;
  final List<bool> alarmRingingStates = <bool>[];
  final List<String> trayTooltips = <String>[];
  final List<bool> trayHostStates = <bool>[];

  @override
  void setEventCallbacks({
    VoidCallback? onCloseRequested,
    VoidCallback? onWindowFocusLost,
    void Function(String action)? onTrayAction,
    void Function(String shortcut)? onGlobalShortcut,
  }) {
    this.onCloseRequested = onCloseRequested;
    this.onWindowFocusLost = onWindowFocusLost;
    this.onTrayAction = onTrayAction;
    this.onGlobalShortcut = onGlobalShortcut;
  }

  @override
  Future<void> enterIslandMode({
    double canvasWidth = 460,
    double canvasHeight = 340,
    double topMargin = 8,
  }) async {
    enterIslandCalls++;
  }

  @override
  Future<void> enterFullWindowMode() async {
    enterFullCalls++;
  }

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
  Future<void> setAlarmRingingState(bool ringing) async {
    alarmRingingStates.add(ringing);
  }

  @override
  Future<void> updateTrayTooltip(String tooltip) async {
    trayTooltips.add(tooltip);
  }

  @override
  Future<void> updateTrayHostState(bool hostActive) async {
    trayHostStates.add(hostActive);
  }

  @override
  Future<void> exitApp() async {
    exitAppCalls++;
  }
}

void main() {
  late AppDatabase db;
  late FakeDesktopIslandBridge bridge;
  late ProviderContainer container;

  setUp(() async {
    db = await AppDatabase.openInMemory(
      deviceId: 'test-island-dev',
      deviceName: 'Test Island PC',
      platform: 'windows',
    );
    bridge = FakeDesktopIslandBridge();
    container = ProviderContainer(
      overrides: <Override>[
        appDatabaseProvider.overrideWithValue(db),
        secretStoreProvider.overrideWithValue(InMemorySecretStore()),
        desktopIslandBridgeProvider.overrideWithValue(bridge),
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
  });

  tearDown(() async {
    container.dispose();
    await db.close();
  });

  test('starts in Dynamic Island mode and toggles with close/tray/shortcuts', () async {
    final ctrl = container.read(desktopIslandControllerProvider.notifier);
    expect(
      container.read(desktopIslandControllerProvider).windowMode,
      DesktopWindowMode.dynamicIsland,
    );

    // Tray open_full restores Full Window
    bridge.onTrayAction?.call('open_full');
    await Future<void>.delayed(Duration.zero);
    expect(
      container.read(desktopIslandControllerProvider).windowMode,
      DesktopWindowMode.fullWindow,
    );
    expect(bridge.enterFullCalls, 1);

    // WM_CLOSE minimizes back to Dynamic Island instead of exiting
    bridge.onCloseRequested?.call();
    await Future<void>.delayed(Duration.zero);
    expect(
      container.read(desktopIslandControllerProvider).windowMode,
      DesktopWindowMode.dynamicIsland,
    );
    expect(bridge.enterIslandCalls, 1);

    // Global shortcut Ctrl+Alt+W flips window mode
    await ctrl.handleGlobalShortcut('toggle_window_mode');
    expect(
      container.read(desktopIslandControllerProvider).windowMode,
      DesktopWindowMode.fullWindow,
    );

    // Global shortcut Ctrl+Alt+N jumps to Island Notifications tab
    await ctrl.handleGlobalShortcut('open_notifications');
    final s = container.read(desktopIslandControllerProvider);
    expect(s.windowMode, DesktopWindowMode.dynamicIsland);
    expect(s.presentation, IslandPresentationState.expanded);
    expect(s.activeTab, IslandHubTab.notifications);

    // Focus lost auto-collapses expanded hub to compact
    bridge.onWindowFocusLost?.call();
    expect(
      container.read(desktopIslandControllerProvider).presentation,
      IslandPresentationState.compact,
    );

    // Tray exit closes cleanly
    bridge.onTrayAction?.call('exit');
    await Future<void>.delayed(Duration.zero);
    expect(bridge.exitAppCalls, 1);
  });

  test('hover debounce transitions compact -> peek -> compact', () async {
    final ctrl = container.read(desktopIslandControllerProvider.notifier);
    expect(
      container.read(desktopIslandControllerProvider).presentation,
      IslandPresentationState.compact,
    );

    ctrl.onPointerEnter();
    await Future<void>.delayed(const Duration(milliseconds: 140));
    expect(
      container.read(desktopIslandControllerProvider).presentation,
      IslandPresentationState.peek,
    );

    ctrl.onPointerExit();
    await Future<void>.delayed(const Duration(milliseconds: 320));
    expect(
      container.read(desktopIslandControllerProvider).presentation,
      IslandPresentationState.compact,
    );
  });

  test('alarm priority prevents overwrite and supports Enter 2x dismiss & Ctrl+Alt+Z snooze', () async {
    final ctrl = container.read(desktopIslandControllerProvider.notifier);
    const alarm = AlarmModel(
      id: 'alarm-1',
      title: 'Bangun Pagi',
      timeHhmm: '05:30',
      repeatRule: AlarmRepeatRule.daily,
      snoozeMin: 5,
      syncDismiss: true,
      createdAt: '2026-12-08T00:00:00.000Z',
      updatedAt: '2026-12-08T00:00:00.000Z',
      updatedByDevice: 'test-island-dev',
    );

    ctrl.triggerAlarmRinging(
      AlarmRingEvent(alarm: alarm, triggeredAt: DateTime(2026, 12, 8, 5, 30)),
    );
    expect(
      container.read(desktopIslandControllerProvider).isAlarmRinging,
      isTrue,
    );
    expect(bridge.alarmRingingStates, <bool>[true]);

    // Lower-priority notification must NOT replace active alarm alert
    ctrl.pushNotification(
      kind: IslandAlertKind.notification,
      title: 'Info biasa',
      subtitle: 'Tidak menimpa alarm',
    );
    expect(
      container.read(desktopIslandControllerProvider).activeAlert?.alarm?.id,
      'alarm-1',
    );
    expect(
      container.read(desktopIslandControllerProvider).notifications.length,
      2,
    );

    // Enter 2x shortcut dismisses alarm and clears ringing hook
    await ctrl.handleGlobalShortcut('dismiss_alarm');
    expect(
      container.read(desktopIslandControllerProvider).isAlarmRinging,
      isFalse,
    );
    expect(
      container.read(desktopIslandControllerProvider).presentation,
      IslandPresentationState.compact,
    );
    expect(bridge.alarmRingingStates, <bool>[true, false]);

    // Trigger again and test Ctrl+Alt+Z snooze
    ctrl.triggerAlarmRinging(
      AlarmRingEvent(alarm: alarm, triggeredAt: DateTime(2026, 12, 8, 5, 35)),
    );
    await ctrl.handleGlobalShortcut('snooze_alarm');
    expect(
      container.read(desktopIslandControllerProvider).isAlarmRinging,
      isFalse,
    );
    expect(
      container.read(desktopIslandControllerProvider).activeAlert?.title,
      'Alarm Ditunda',
    );
  });

  test('triggers 15-minute schedule reminder once and ignores >15 minutes', () async {
    final schedRepo = container.read(scheduleRepositoryProvider);
    // 2026-12-08 is Tuesday (weekday == 2)
    await schedRepo.createScheduleItem(
      const ScheduleItemInput(
        title: 'Basis Data Lanjut',
        dayOfWeek: 2,
        startTime: '10:00',
        endTime: '11:40',
        location: 'Lab 2',
      ),
    );

    final ctrl = container.read(desktopIslandControllerProvider.notifier);

    // 20 minutes before -> no reminder yet
    await ctrl.checkScheduledReminders(now: DateTime(2026, 12, 8, 9, 40));
    expect(
      container.read(desktopIslandControllerProvider).activeAlert,
      isNull,
    );

    // 15 minutes before -> fires reminder
    await ctrl.checkScheduledReminders(now: DateTime(2026, 12, 8, 9, 45));
    final alert = container.read(desktopIslandControllerProvider).activeAlert;
    expect(alert, isNotNull);
    expect(alert!.kind, IslandAlertKind.reminder);
    expect(alert.title, 'Jadwal dalam 15 menit');
    expect(alert.subtitle, contains('Basis Data Lanjut'));

    // Polling again 1 minute later must not duplicate
    ctrl.dismissActiveAlert();
    await ctrl.checkScheduledReminders(now: DateTime(2026, 12, 8, 9, 46));
    expect(
      container.read(desktopIslandControllerProvider).notifications.length,
      1,
    );
  });
}
