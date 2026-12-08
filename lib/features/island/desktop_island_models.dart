import '../../data/models/alarm_model.dart';

/// Mode tampilan jendela desktop AWAKEN (1 jendela yang bermorfosis).
enum DesktopWindowMode {
  fullWindow,
  dynamicIsland,
}

/// Keadaan ukuran & presentasi visual Dynamic Island.
enum IslandPresentationState {
  compact,
  peek,
  alert,
  expanded,
}

/// Kategori event yang memicu alert atau masuk ke feed notifikasi Dynamic Island.
enum IslandAlertKind {
  alarmRinging,
  syncActivity,
  reminder,
  notification,
}

/// Tab pada panel hub Expanded Dynamic Island.
enum IslandHubTab {
  overview('Ikhtisar'),
  notifications('Notifikasi'),
  sync('Sync LAN');

  final String label;

  const IslandHubTab(this.label);
}

/// Satu item notifikasi atau peringatan internal AWAKEN pada Dynamic Island.
class IslandNotificationItem {
  final String id;
  final IslandAlertKind kind;
  final String title;
  final String subtitle;
  final DateTime timestamp;
  final bool isRead;
  final AlarmModel? alarm;
  final String? linkedHabitId;

  const IslandNotificationItem({
    required this.id,
    required this.kind,
    required this.title,
    required this.subtitle,
    required this.timestamp,
    this.isRead = false,
    this.alarm,
    this.linkedHabitId,
  });

  IslandNotificationItem copyWith({
    String? id,
    IslandAlertKind? kind,
    String? title,
    String? subtitle,
    DateTime? timestamp,
    bool? isRead,
    AlarmModel? alarm,
    String? linkedHabitId,
  }) {
    return IslandNotificationItem(
      id: id ?? this.id,
      kind: kind ?? this.kind,
      title: title ?? this.title,
      subtitle: subtitle ?? this.subtitle,
      timestamp: timestamp ?? this.timestamp,
      isRead: isRead ?? this.isRead,
      alarm: alarm ?? this.alarm,
      linkedHabitId: linkedHabitId ?? this.linkedHabitId,
    );
  }
}

/// State lengkap untuk pengontrol Dynamic Island Desktop.
class DesktopIslandState {
  final DesktopWindowMode windowMode;
  final IslandPresentationState presentation;
  final IslandNotificationItem? activeAlert;
  final List<IslandNotificationItem> notifications;
  final IslandHubTab activeTab;
  final bool isHovered;
  final bool isSyncing;
  final String? syncStatusMessage;

  const DesktopIslandState({
    this.windowMode = DesktopWindowMode.fullWindow,
    this.presentation = IslandPresentationState.compact,
    this.activeAlert,
    this.notifications = const <IslandNotificationItem>[],
    this.activeTab = IslandHubTab.overview,
    this.isHovered = false,
    this.isSyncing = false,
    this.syncStatusMessage,
  });

  int get unreadCount => notifications.where((n) => !n.isRead).length;

  bool get isAlarmRinging =>
      activeAlert?.kind == IslandAlertKind.alarmRinging;

  DesktopIslandState copyWith({
    DesktopWindowMode? windowMode,
    IslandPresentationState? presentation,
    IslandNotificationItem? activeAlert,
    bool clearActiveAlert = false,
    List<IslandNotificationItem>? notifications,
    IslandHubTab? activeTab,
    bool? isHovered,
    bool? isSyncing,
    String? syncStatusMessage,
    bool clearSyncStatusMessage = false,
  }) {
    return DesktopIslandState(
      windowMode: windowMode ?? this.windowMode,
      presentation: presentation ?? this.presentation,
      activeAlert: clearActiveAlert ? null : (activeAlert ?? this.activeAlert),
      notifications: notifications ?? this.notifications,
      activeTab: activeTab ?? this.activeTab,
      isHovered: isHovered ?? this.isHovered,
      isSyncing: isSyncing ?? this.isSyncing,
      syncStatusMessage: clearSyncStatusMessage
          ? null
          : (syncStatusMessage ?? this.syncStatusMessage),
    );
  }
}
