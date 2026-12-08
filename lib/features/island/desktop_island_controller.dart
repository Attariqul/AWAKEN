import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/constants/app_constants.dart';
import '../../core/desktop/desktop_island_channel.dart';
import '../../core/providers/app_providers.dart';
import '../../core/utils/currency_formatter.dart';
import '../../core/utils/date_time_utils.dart';
import '../../data/models/alarm_model.dart';
import '../../data/models/habit_log_model.dart';
import '../../data/models/paired_device_model.dart';
import '../../domain/services/alarm_scheduler.dart';
import '../../domain/services/finance_calculator.dart';
import 'desktop_island_models.dart';

/// Pengontrol state machine Dynamic Island Desktop (hover, auto-expand, prioritas alarm, pengingat, & sync).
class DesktopIslandController extends StateNotifier<DesktopIslandState> {
  final Ref _ref;
  final DesktopIslandBridge _bridge;

  static const double canvasWidth = 460;
  static const double canvasHeight = 340;
  static const double canvasTopMargin = 8;

  Timer? _hoverEnterTimer;
  Timer? _hoverExitTimer;
  Timer? _alertCollapseTimer;
  Timer? _reminderPollTimer;

  int _seq = 0;
  final Set<String> _firedReminderKeys = <String>{};
  void Function(String route)? onNavigateFullWindowRoute;

  DesktopIslandController(
    this._ref,
    this._bridge, {
    DesktopWindowMode initialMode = DesktopWindowMode.fullWindow,
    bool enableBackgroundPoller = true,
  }) : super(DesktopIslandState(windowMode: initialMode)) {
    _bridge.setEventCallbacks(
      onCloseRequested: enterIslandMode,
      onWindowFocusLost: collapseIfFocusLost,
      onTrayAction: _handleTrayAction,
      onGlobalShortcut: handleGlobalShortcut,
    );
    unawaited(_bridge.setMinimizeToIslandOnClose(true));

    if (enableBackgroundPoller && _bridge.isSupported) {
      _reminderPollTimer = Timer.periodic(
        const Duration(seconds: 30),
        (_) => unawaited(checkScheduledReminders()),
      );
      unawaited(checkScheduledReminders());
    }
  }

  @override
  void dispose() {
    _hoverEnterTimer?.cancel();
    _hoverExitTimer?.cancel();
    _alertCollapseTimer?.cancel();
    _reminderPollTimer?.cancel();
    super.dispose();
  }

  Future<void> enterIslandMode() async {
    _hoverEnterTimer?.cancel();
    _hoverExitTimer?.cancel();
    state = state.copyWith(
      windowMode: DesktopWindowMode.dynamicIsland,
      presentation: state.activeAlert != null
          ? IslandPresentationState.alert
          : IslandPresentationState.compact,
      isHovered: false,
    );
    await _bridge.enterIslandMode(
      canvasWidth: canvasWidth,
      canvasHeight: canvasHeight,
      topMargin: canvasTopMargin,
    );
  }

  Future<void> enterFullWindowMode({String? route}) async {
    _hoverEnterTimer?.cancel();
    _hoverExitTimer?.cancel();
    _alertCollapseTimer?.cancel();
    state = state.copyWith(
      windowMode: DesktopWindowMode.fullWindow,
      presentation: IslandPresentationState.compact,
      isHovered: false,
    );
    await _bridge.enterFullWindowMode();
    if (route != null && route.isNotEmpty) {
      onNavigateFullWindowRoute?.call(route);
    }
  }

  Future<void> toggleWindowMode() async {
    if (state.windowMode == DesktopWindowMode.dynamicIsland) {
      await enterFullWindowMode();
    } else {
      await enterIslandMode();
    }
  }

  Future<void> exitApplication() async {
    try {
      await _ref.read(lanDiscoveryServiceProvider).stopAdvertising();
      await _ref.read(lanSyncServerProvider).stop();
      await _ref.read(lanSyncClientProvider).disconnectWebSocket();
    } catch (_) {}
    await _bridge.exitApp();
  }

  void onPointerEnter() {
    _hoverExitTimer?.cancel();
    state = state.copyWith(isHovered: true);
    if (state.presentation != IslandPresentationState.compact ||
        state.activeAlert != null) {
      return;
    }
    _hoverEnterTimer?.cancel();
    _hoverEnterTimer = Timer(const Duration(milliseconds: 110), () {
      if (!mounted) return;
      if (state.isHovered &&
          state.presentation == IslandPresentationState.compact &&
          state.activeAlert == null) {
        state = state.copyWith(presentation: IslandPresentationState.peek);
      }
    });
  }

  void onPointerExit() {
    _hoverEnterTimer?.cancel();
    state = state.copyWith(isHovered: false);
    if (state.presentation != IslandPresentationState.peek) {
      return;
    }
    _hoverExitTimer?.cancel();
    _hoverExitTimer = Timer(const Duration(milliseconds: 280), () {
      if (!mounted) return;
      if (!state.isHovered &&
          state.presentation == IslandPresentationState.peek) {
        state = state.copyWith(presentation: IslandPresentationState.compact);
      }
    });
  }

  void toggleExpanded({IslandHubTab? tab}) {
    if (state.isAlarmRinging) {
      // Alarm aktif tetap diutamakan agar tombol Snooze/Matikan selalu terlihat.
      state = state.copyWith(presentation: IslandPresentationState.alert);
      return;
    }
    _hoverEnterTimer?.cancel();
    _hoverExitTimer?.cancel();
    _alertCollapseTimer?.cancel();

    if (state.presentation == IslandPresentationState.expanded && tab == null) {
      state = state.copyWith(presentation: IslandPresentationState.compact);
      return;
    }

    final targetTab = tab ?? state.activeTab;
    final updatedNotifications = targetTab == IslandHubTab.notifications
        ? state.notifications.map((n) => n.copyWith(isRead: true)).toList()
        : state.notifications;

    state = state.copyWith(
      presentation: IslandPresentationState.expanded,
      activeTab: targetTab,
      clearActiveAlert: true,
      notifications: updatedNotifications,
    );
  }

  void collapseToCompact() {
    if (state.isAlarmRinging) return;
    _hoverEnterTimer?.cancel();
    _hoverExitTimer?.cancel();
    _alertCollapseTimer?.cancel();
    state = state.copyWith(
      presentation: IslandPresentationState.compact,
      clearActiveAlert: true,
    );
  }

  void collapseIfFocusLost() {
    if (state.presentation == IslandPresentationState.expanded &&
        !state.isAlarmRinging) {
      state = state.copyWith(presentation: IslandPresentationState.compact);
    }
  }

  void selectTab(IslandHubTab tab) {
    final updatedNotifications = tab == IslandHubTab.notifications
        ? state.notifications.map((n) => n.copyWith(isRead: true)).toList()
        : state.notifications;
    state = state.copyWith(
      activeTab: tab,
      notifications: updatedNotifications,
    );
  }

  void triggerAlarmRinging(AlarmRingEvent event) {
    _alertCollapseTimer?.cancel();
    final item = IslandNotificationItem(
      id: 'alarm_${event.alarm.id}_${++_seq}',
      kind: IslandAlertKind.alarmRinging,
      title: event.alarm.title,
      subtitle: event.alarm.syncDismiss
          ? 'Alarm berdering · Sync Dismiss aktif'
          : 'Alarm berdering (${event.alarm.timeHhmm})',
      timestamp: event.triggeredAt,
      isRead: false,
      alarm: event.alarm,
      linkedHabitId: event.alarm.linkedHabitId,
    );

    final nextList = <IslandNotificationItem>[item, ...state.notifications];
    state = state.copyWith(
      activeAlert: item,
      presentation: IslandPresentationState.alert,
      notifications: nextList.take(30).toList(),
    );
    unawaited(_bridge.setAlarmRingingState(true));
  }

  void clearAlarmRinging(String alarmId) {
    if (state.activeAlert?.alarm?.id != alarmId) return;
    _alertCollapseTimer?.cancel();
    state = state.copyWith(
      clearActiveAlert: true,
      presentation: IslandPresentationState.compact,
    );
    unawaited(_bridge.setAlarmRingingState(false));
  }

  Future<void> dismissActiveAlarm({bool markLinkedHabitDone = false}) async {
    final alarm = state.activeAlert?.alarm;
    if (alarm == null) return;

    await _ref.read(alarmSchedulerProvider).dismissAlarm(
          alarm.id,
          fromRemote: false,
        );

    if (markLinkedHabitDone &&
        alarm.linkedHabitId != null &&
        alarm.linkedHabitId!.isNotEmpty) {
      try {
        await _ref.read(habitRepositoryProvider).upsertHabitLog(
              habitId: alarm.linkedHabitId!,
              logDate: DateTimeUtils.todayLocalYmd(),
              status: HabitLogStatus.done,
              note: 'Diselesaikan dari Dynamic Island (${alarm.title})',
            );
        invalidateAllDataContainer(_ref);
      } catch (_) {}
    }

    clearAlarmRinging(alarm.id);
  }

  Future<void> snoozeActiveAlarm() async {
    final alarm = state.activeAlert?.alarm;
    if (alarm == null) return;

    await _ref.read(alarmSchedulerProvider).snoozeAlarm(alarm);
    clearAlarmRinging(alarm.id);
    pushNotification(
      kind: IslandAlertKind.reminder,
      title: 'Alarm Ditunda',
      subtitle: '${alarm.title} akan berbunyi lagi dalam ${alarm.snoozeMin} mnt.',
      autoCollapseAfter: const Duration(seconds: 4),
    );
  }

  void pushNotification({
    required IslandAlertKind kind,
    required String title,
    required String subtitle,
    Duration autoCollapseAfter = const Duration(seconds: 5),
    bool autoExpand = true,
  }) {
    final item = IslandNotificationItem(
      id: 'notif_${++_seq}',
      kind: kind,
      title: title,
      subtitle: subtitle,
      timestamp: DateTime.now(),
      isRead: false,
    );
    final nextList = <IslandNotificationItem>[item, ...state.notifications]
        .take(30)
        .toList();

    // Jangan timpa alert alarm yang sedang berdering (prioritas tertinggi).
    if (state.isAlarmRinging) {
      state = state.copyWith(notifications: nextList);
      return;
    }

    if (!autoExpand || state.windowMode != DesktopWindowMode.dynamicIsland) {
      state = state.copyWith(notifications: nextList);
      return;
    }

    state = state.copyWith(
      notifications: nextList,
      activeAlert: item,
      presentation: IslandPresentationState.alert,
    );

    _scheduleAutoCollapse(autoCollapseAfter);
  }

  void dismissActiveAlert() {
    if (state.isAlarmRinging) return;
    _alertCollapseTimer?.cancel();
    state = state.copyWith(
      clearActiveAlert: true,
      presentation: IslandPresentationState.compact,
    );
  }

  void dismissNotification(String id) {
    final remaining =
        state.notifications.where((item) => item.id != id).toList();
    final clearAlert = state.activeAlert?.id == id && !state.isAlarmRinging;
    state = state.copyWith(
      notifications: remaining,
      clearActiveAlert: clearAlert,
      presentation:
          clearAlert ? IslandPresentationState.compact : state.presentation,
    );
  }

  void clearAllNotifications() {
    state = state.copyWith(
      notifications: state.isAlarmRinging && state.activeAlert != null
          ? <IslandNotificationItem>[state.activeAlert!]
          : const <IslandNotificationItem>[],
    );
  }

  /// Memeriksa jadwal terdekat (<= 15 menit sebelum mulai), anggaran, & memperbarui tooltip tray.
  Future<void> checkScheduledReminders({DateTime? now}) async {
    final current = now ?? DateTime.now();
    final todayYmd = DateTimeUtils.toLocalDateString(current);
    final nowMinutes = current.hour * 60 + current.minute;

    try {
      final schedules =
          await _ref.read(scheduleRepositoryProvider).getScheduleItems();
      for (final item in schedules) {
        if (item.dayOfWeek != current.weekday) continue;
        if (!DateTimeUtils.isValidTimeHhmm(item.startTime)) continue;
        final parts = item.startTime.split(':');
        final startMin = int.parse(parts[0]) * 60 + int.parse(parts[1]);
        final minutesUntil = startMin - nowMinutes;
        if (minutesUntil > 0 && minutesUntil <= 15) {
          final key = 'sched_${todayYmd}_${item.id}';
          if (_firedReminderKeys.add(key)) {
            final roomSuffix =
                item.location.isNotEmpty ? ' · ${item.location}' : '';
            pushNotification(
              kind: IslandAlertKind.reminder,
              title: 'Jadwal dalam $minutesUntil menit',
              subtitle: '${item.title} (${item.startTime}$roomSuffix)',
              autoCollapseAfter: const Duration(seconds: 8),
            );
          }
        }
      }
    } catch (_) {}

    try {
      final financeRepo = _ref.read(financeRepositoryProvider);
      final budgets = await financeRepo.getBudgets();
      if (budgets.isNotEmpty) {
        final txs = await financeRepo.getTransactions();
        final calc = _ref.read(financeCalculatorProvider);
        for (final budget in budgets) {
          final progress = calc.calculateBudgetProgress(
            budget,
            txs,
            referenceDateYmd: todayYmd,
          );
          if (progress.health == BudgetHealth.warning ||
              progress.health == BudgetHealth.exceeded) {
            final key = 'budget_${todayYmd}_${budget.id}_${progress.health.name}';
            if (_firedReminderKeys.add(key)) {
              final pct = (progress.ratio * 100).round();
              pushNotification(
                kind: IslandAlertKind.notification,
                title: progress.health == BudgetHealth.exceeded
                    ? 'Anggaran ${budget.category} Melebihi Batas'
                    : 'Anggaran ${budget.category} Waspada ($pct%)',
                subtitle:
                    'Terpakai ${CurrencyFormatter.formatRupiah(progress.spent)} dari ${CurrencyFormatter.formatRupiah(progress.limit)}',
                autoCollapseAfter: const Duration(seconds: 6),
              );
            }
          }
        }
      }
    } catch (_) {}

    await _refreshTrayTooltip(current);
  }

  Future<void> _refreshTrayTooltip(DateTime now) async {
    try {
      final alarms = await _ref.read(alarmRepositoryProvider).getAlarms();
      final quiet = await _ref.read(quietHoursProvider.future);
      final hostActive = _ref.read(syncHostActiveProvider);

      DateTime? nearest;
      AlarmModel? nearestAlarm;
      for (final alarm in alarms) {
        if (!alarm.enabled) continue;
        final next = AlarmScheduler.computeNextTrigger(
          alarm,
          now,
          quietHours: quiet,
        );
        if (next != null && (nearest == null || next.isBefore(nearest))) {
          nearest = next;
          nearestAlarm = alarm;
        }
      }

      final hostLabel = hostActive ? 'Host LAN Aktif' : 'Offline';
      final alarmLabel = nearestAlarm != null
          ? 'Alarm: ${nearestAlarm.timeHhmm}'
          : 'Tidak ada alarm';
      await _bridge.updateTrayTooltip('AWAKEN · $alarmLabel · $hostLabel');
    } catch (_) {}
  }

  Future<void> toggleLanHost() async {
    final server = _ref.read(lanSyncServerProvider);
    final discovery = _ref.read(lanDiscoveryServiceProvider);
    final db = _ref.read(appDatabaseProvider);
    final currentlyActive = _ref.read(syncHostActiveProvider);

    try {
      if (!currentlyActive) {
        await server.start(port: AppConstants.defaultSyncPort);
        await discovery.startAdvertising(
          deviceId: db.localDeviceId,
          deviceName: db.localDeviceName,
          platform: db.localPlatform,
          syncPort: server.boundPort ?? AppConstants.defaultSyncPort,
        );
        _ref.read(syncHostActiveProvider.notifier).state = true;
        await _bridge.updateTrayHostState(true);
        pushNotification(
          kind: IslandAlertKind.syncActivity,
          title: 'Mode Sync Host Aktif',
          subtitle:
              'Server LAN aktif di port ${server.boundPort ?? AppConstants.defaultSyncPort}.',
          autoCollapseAfter: const Duration(seconds: 4),
        );
      } else {
        await discovery.stopAdvertising();
        await server.stop();
        _ref.read(syncHostActiveProvider.notifier).state = false;
        await _bridge.updateTrayHostState(false);
        pushNotification(
          kind: IslandAlertKind.notification,
          title: 'Mode Sync Host Dimatikan',
          subtitle: 'Server LAN lokal berhenti menerima koneksi.',
          autoCollapseAfter: const Duration(seconds: 3),
        );
      }
      await _refreshTrayTooltip(DateTime.now());
    } catch (e) {
      pushNotification(
        kind: IslandAlertKind.notification,
        title: 'Gagal Mengubah Host LAN',
        subtitle: '$e',
        autoCollapseAfter: const Duration(seconds: 5),
      );
    }
  }

  Future<void> syncAllPairedDevices({PairedDeviceModel? specificPeer}) async {
    if (state.isSyncing) return;

    final peers = specificPeer != null
        ? <PairedDeviceModel>[specificPeer]
        : await _ref.read(syncRepositoryProvider).getPairedDevices();

    if (peers.isEmpty) {
      pushNotification(
        kind: IslandAlertKind.syncActivity,
        title: 'Belum Ada Perangkat Terpasang',
        subtitle: 'Buka menu Sync LAN di jendela penuh untuk pairing perangkat.',
        autoCollapseAfter: const Duration(seconds: 4),
      );
      return;
    }

    state = state.copyWith(
      isSyncing: true,
      syncStatusMessage: 'Menyinkronkan ${peers.length} perangkat…',
    );
    pushNotification(
      kind: IslandAlertKind.syncActivity,
      title: 'Sinkronisasi LAN Berjalan',
      subtitle: specificPeer != null
          ? 'Menghubungi ${specificPeer.deviceName}…'
          : 'Menghubungi ${peers.length} perangkat terpasang…',
      autoCollapseAfter: const Duration(seconds: 10),
    );

    final client = _ref.read(lanSyncClientProvider);
    var totalPushed = 0;
    var totalPulled = 0;
    var syncedCount = 0;
    String? lastError;

    for (final peer in peers) {
      try {
        final result = await client.syncWithPeer(peer);
        totalPushed += result.pushedCount;
        totalPulled += result.pulledCount;
        syncedCount++;
      } catch (e) {
        lastError = '${peer.deviceName}: $e';
      }
    }

    if (syncedCount > 0) {
      invalidateAllDataContainer(_ref);
      try {
        final alarms = await _ref.read(alarmRepositoryProvider).getAlarms();
        final quiet = await _ref.read(quietHoursProvider.future);
        await _ref.read(alarmSchedulerProvider).syncScheduledAlarms(
              alarms,
              quietHours: quiet,
            );
      } catch (_) {}
    }

    final summary = syncedCount > 0
        ? '$syncedCount perangkat selesai · ↑$totalPushed ↓$totalPulled'
        : 'Gagal sync: ${lastError ?? 'tidak dapat terhubung'}';

    state = state.copyWith(
      isSyncing: false,
      syncStatusMessage: summary,
    );

    pushNotification(
      kind: IslandAlertKind.syncActivity,
      title: syncedCount > 0 ? 'Sinkronisasi LAN Selesai' : 'Sinkronisasi Gagal',
      subtitle: summary,
      autoCollapseAfter: const Duration(seconds: 4),
    );
  }

  Future<void> togglePeerWebSocket(PairedDeviceModel peer, bool connect) async {
    final client = _ref.read(lanSyncClientProvider);
    try {
      if (connect) {
        await client.connectWebSocket(peer);
        _ref.read(connectedWsPeerIdProvider.notifier).state = peer.deviceId;
        pushNotification(
          kind: IslandAlertKind.syncActivity,
          title: 'Live WebSocket Aktif',
          subtitle: 'Terhubung real-time dengan ${peer.deviceName}.',
          autoCollapseAfter: const Duration(seconds: 3),
        );
      } else {
        await client.disconnectWebSocket();
        _ref.read(connectedWsPeerIdProvider.notifier).state = null;
      }
    } catch (e) {
      pushNotification(
        kind: IslandAlertKind.notification,
        title: 'Gagal Mengatur Live WS',
        subtitle: '$e',
        autoCollapseAfter: const Duration(seconds: 4),
      );
    }
  }

  Future<void> handleGlobalShortcut(String shortcut) async {
    switch (shortcut) {
      case 'dismiss_alarm':
        if (state.isAlarmRinging) {
          await dismissActiveAlarm();
        }
      case 'snooze_alarm':
        if (state.isAlarmRinging) {
          await snoozeActiveAlarm();
        }
      case 'toggle_island_expand':
        if (state.windowMode == DesktopWindowMode.fullWindow) {
          await enterIslandMode();
          if (!state.isAlarmRinging) {
            toggleExpanded();
          }
        } else {
          toggleExpanded();
        }
      case 'toggle_window_mode':
        await toggleWindowMode();
      case 'sync_now':
        await syncAllPairedDevices();
      case 'open_notifications':
        if (state.windowMode == DesktopWindowMode.fullWindow) {
          await enterIslandMode();
        }
        toggleExpanded(tab: IslandHubTab.notifications);
    }
  }

  void _handleTrayAction(String action) {
    switch (action) {
      case 'open_full':
        unawaited(enterFullWindowMode());
      case 'toggle_island':
        unawaited(toggleWindowMode());
      case 'sync_now':
        unawaited(syncAllPairedDevices());
      case 'toggle_host':
        unawaited(toggleLanHost());
      case 'exit':
        unawaited(exitApplication());
    }
  }

  void _scheduleAutoCollapse(Duration duration) {
    _alertCollapseTimer?.cancel();
    _alertCollapseTimer = Timer(duration, () {
      if (!mounted) return;
      if (state.isAlarmRinging) return;
      if (state.presentation == IslandPresentationState.alert) {
        if (state.isHovered) {
          _scheduleAutoCollapse(const Duration(seconds: 2));
        } else {
          state = state.copyWith(
            clearActiveAlert: true,
            presentation: IslandPresentationState.compact,
          );
        }
      }
    });
  }
}
