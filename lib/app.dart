import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import 'core/constants/app_constants.dart';
import 'core/providers/app_providers.dart';
import 'core/theme/awaken_theme.dart';
import 'core/utils/date_time_utils.dart';
import 'core/widgets/awaken_ui.dart';
import 'data/models/habit_log_model.dart';
import 'domain/services/alarm_scheduler.dart';
import 'features/ai_tokens/ai_tokens_screen.dart';
import 'features/alarms/alarms_screen.dart';
import 'features/alarms/hyperos_diagnostics_screen.dart';
import 'features/dashboard/dashboard_screen.dart';
import 'features/finance/finance_screen.dart';
import 'features/habits/habits_screen.dart';
import 'features/island/desktop_island_models.dart';
import 'features/island/dynamic_island_surface.dart';
import 'features/sync/sync_screen.dart';
import 'sync/sync_transport.dart';

final _rootNavigatorKey = GlobalKey<NavigatorState>(debugLabel: 'root');

/// Aplikasi utama AWAKEN dengan desain Material 3, navigasi 5-tab responsif, dan listener alarm/sync.
class AwakenApp extends ConsumerStatefulWidget {
  const AwakenApp({super.key});

  @override
  ConsumerState<AwakenApp> createState() => _AwakenAppState();
}

class _AwakenAppState extends ConsumerState<AwakenApp>
    with WidgetsBindingObserver {
  late final GoRouter _router;
  StreamSubscription<AlarmRingEvent>? _ringSub;
  StreamSubscription<RemoteSyncEvent>? _clientWsSub;
  StreamSubscription<RemoteSyncEvent>? _serverWsSub;
  bool _ringDialogVisible = false;
  DateTime _sessionStartedAt = DateTime.now();

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _sessionStartedAt = DateTime.now();
    _router = GoRouter(
      navigatorKey: _rootNavigatorKey,
      initialLocation: '/dashboard',
      routes: <RouteBase>[
        StatefulShellRoute.indexedStack(
          builder: (context, state, navigationShell) {
            return _ResponsiveNavigationShell(navigationShell: navigationShell);
          },
          branches: <StatefulShellBranch>[
            StatefulShellBranch(
              routes: <RouteBase>[
                GoRoute(
                  path: '/dashboard',
                  name: 'dashboard',
                  builder: (context, state) => const DashboardScreen(),
                ),
              ],
            ),
            StatefulShellBranch(
              routes: <RouteBase>[
                GoRoute(
                  path: '/finance',
                  name: 'finance',
                  builder: (context, state) => const FinanceScreen(),
                ),
              ],
            ),
            StatefulShellBranch(
              routes: <RouteBase>[
                GoRoute(
                  path: '/habits',
                  name: 'habits',
                  builder: (context, state) => const HabitsScreen(),
                ),
              ],
            ),
            StatefulShellBranch(
              routes: <RouteBase>[
                GoRoute(
                  path: '/alarms',
                  name: 'alarms',
                  builder: (context, state) => const AlarmsScreen(),
                  routes: <RouteBase>[
                    GoRoute(
                      path: 'diagnostics',
                      name: 'alarmDiagnostics',
                      builder: (context, state) =>
                          const HyperOsDiagnosticsScreen(),
                    ),
                  ],
                ),
              ],
            ),
            StatefulShellBranch(
              routes: <RouteBase>[
                GoRoute(
                  path: '/sync',
                  name: 'sync',
                  builder: (context, state) => const SyncScreen(),
                ),
              ],
            ),
          ],
        ),
        GoRoute(
          path: '/ai-tokens',
          name: 'aiTokens',
          builder: (context, state) => const AiTokensScreen(),
        ),
      ],
    );

    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      _attachGlobalListeners();
    });
  }

  void _attachGlobalListeners() {
    final scheduler = ref.read(alarmSchedulerProvider);
    final client = ref.read(lanSyncClientProvider);
    final server = ref.read(lanSyncServerProvider);
    final islandCtrl = ref.read(desktopIslandControllerProvider.notifier);

    islandCtrl.onNavigateFullWindowRoute = (String route) {
      if (mounted) {
        _router.go(route);
      }
    };

    scheduler.onLocalDismiss = (String alarmId, String dismissedAtUtc) {
      islandCtrl.clearAlarmRinging(alarmId);
      unawaited(_handleLocalDismissSync(alarmId, dismissedAtUtc));
    };

    _ringSub?.cancel();
    _ringSub = scheduler.ringEvents.listen((event) {
      if (!mounted) return;
      islandCtrl.triggerAlarmRinging(event);
      final currentMode = ref.read(desktopIslandControllerProvider).windowMode;
      if (currentMode == DesktopWindowMode.dynamicIsland) {
        return;
      }
      if (_ringDialogVisible) return;
      _showAlarmRingingDialog(event);
    });

    _clientWsSub?.cancel();
    _clientWsSub = client.remoteEvents.listen((event) {
      unawaited(_handleRemoteSyncEvent(event));
    });

    _serverWsSub?.cancel();
    _serverWsSub = server.remoteEvents.listen((event) {
      unawaited(_handleRemoteSyncEvent(event));
    });

    unawaited(_rescheduleAlarms());
  }

  Future<void> _handleLocalDismissSync(
    String alarmId,
    String dismissedAtUtc,
  ) async {
    try {
      await ref.read(alarmRepositoryProvider).markDismissed(
            alarmId,
            dismissedAtUtc,
          );
      if (mounted) {
        ref.invalidate(alarmsProvider);
      }
      final alarms = await ref.read(alarmRepositoryProvider).getAlarms();
      final alarm = alarms.where((a) => a.id == alarmId).firstOrNull;
      if (alarm != null && alarm.syncDismiss) {
        final client = ref.read(lanSyncClientProvider);
        if (client.isWsConnected) {
          await client.sendAlarmDismissed(
            alarmId: alarmId,
            dismissedAtUtc: dismissedAtUtc,
          );
        }
        final server = ref.read(lanSyncServerProvider);
        if (server.isRunning) {
          await server.broadcastAlarmDismissed(
            alarmId: alarmId,
            dismissedAtUtc: dismissedAtUtc,
          );
        }
      }
    } catch (_) {
      // Kegagalan forward LAN tidak boleh mengganggu proses dismiss lokal.
    }
  }

  Future<void> _handleRemoteSyncEvent(RemoteSyncEvent event) async {
    if (!mounted) return;
    if (event.type == 'alarm_dismissed') {
      final alarmId = event.alarmId ?? event.payload['alarm_id'] as String?;
      final dismissedAt = event.dismissedAtUtc ??
          (event.payload['dismissed_at_utc'] as String?) ??
          DateTimeUtils.nowUtcIso();
      if (alarmId != null && alarmId.isNotEmpty) {
        await ref.read(alarmSchedulerProvider).dismissAlarm(
              alarmId,
              fromRemote: true,
            );
        await ref.read(alarmRepositoryProvider).markDismissed(
              alarmId,
              dismissedAt,
            );
        final islandCtrl = ref.read(desktopIslandControllerProvider.notifier);
        islandCtrl.clearAlarmRinging(alarmId);
        islandCtrl.pushNotification(
          kind: IslandAlertKind.syncActivity,
          title: 'Alarm Dimatikan via LAN',
          subtitle: 'Status dismiss diterima dari perangkat terpasang.',
          autoCollapseAfter: const Duration(seconds: 4),
        );
        if (_ringDialogVisible && _rootNavigatorKey.currentState != null) {
          _rootNavigatorKey.currentState!.maybePop();
        }
        if (mounted) {
          ref.invalidate(alarmsProvider);
        }
      }
    } else if (event.type == 'data_updated') {
      invalidateAllData(ref);
      await _rescheduleAlarms();
      ref.read(desktopIslandControllerProvider.notifier).pushNotification(
            kind: IslandAlertKind.syncActivity,
            title: 'Data Diperbarui via LAN',
            subtitle: 'Perubahan terbaru telah disinkronkan.',
            autoCollapseAfter: const Duration(seconds: 4),
          );
    }
  }

  Future<void> _rescheduleAlarms() async {
    try {
      final alarms = await ref.read(alarmRepositoryProvider).getAlarms();
      final quiet = await ref.read(quietHoursProvider.future);
      await ref.read(alarmSchedulerProvider).syncScheduledAlarms(
            alarms,
            quietHours: quiet,
          );
    } catch (_) {}
  }

  Future<void> _showAlarmRingingDialog(AlarmRingEvent event) async {
    final navContext = _rootNavigatorKey.currentContext;
    if (navContext == null) return;
    _ringDialogVisible = true;
    final alarm = event.alarm;
    final hasLinkedHabit =
        alarm.linkedHabitId != null && alarm.linkedHabitId!.isNotEmpty;

    try {
      await showDialog<void>(
        context: navContext,
        barrierDismissible: false,
        builder: (dialogContext) {
          final t = dialogContext.tokens;
          return AlertDialog(
            icon: Container(
              width: 56,
              height: 56,
              decoration: BoxDecoration(
                color: t.primary.withValues(alpha: 0.14),
                shape: BoxShape.circle,
                border: Border.all(color: t.primary.withValues(alpha: 0.35)),
              ),
              child: Icon(
                Icons.alarm_on_rounded,
                size: 30,
                color: t.primary,
              ),
            ),
            title: Text(
              alarm.title,
              textAlign: TextAlign.center,
              style: const TextStyle(fontWeight: FontWeight.w800),
            ),
            content: Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                Text(
                  alarm.timeHhmm,
                  style: AwakenTheme.tabular(
                    Theme.of(dialogContext).textTheme.displayMedium?.copyWith(
                          fontWeight: FontWeight.w900,
                          color: t.primary,
                        ),
                  ),
                ),
                const SizedBox(height: 10),
                AwakenStatusBadge(
                  label: alarm.syncDismiss
                      ? 'Sync Dismiss LAN Aktif'
                      : 'Alarm Perangkat Lokal',
                  icon: alarm.syncDismiss
                      ? Icons.sync_rounded
                      : Icons.notifications_active_rounded,
                  color: alarm.syncDismiss ? t.accent : t.primary,
                ),
              ],
            ),
            actionsAlignment: MainAxisAlignment.center,
            actionsOverflowButtonSpacing: 8,
            actions: <Widget>[
              OutlinedButton.icon(
                onPressed: () async {
                  await ref.read(alarmSchedulerProvider).snoozeAlarm(alarm);
                  ref
                      .read(desktopIslandControllerProvider.notifier)
                      .clearAlarmRinging(alarm.id);
                  if (dialogContext.mounted) {
                    Navigator.of(dialogContext).pop();
                  }
                },
                icon: const Icon(Icons.snooze_rounded),
                label: Text('Snooze ${alarm.snoozeMin} mnt'),
              ),
              if (hasLinkedHabit)
                FilledButton.tonalIcon(
                  onPressed: () async {
                    await ref.read(alarmSchedulerProvider).dismissAlarm(
                          alarm.id,
                          fromRemote: false,
                        );
                    try {
                      await ref.read(habitRepositoryProvider).upsertHabitLog(
                            habitId: alarm.linkedHabitId!,
                            logDate: DateTimeUtils.todayLocalYmd(),
                            status: HabitLogStatus.done,
                            note: 'Diselesaikan dari alarm ${alarm.title}',
                          );
                    } catch (_) {}
                    if (mounted) {
                      invalidateAllData(ref);
                    }
                    if (dialogContext.mounted) {
                      Navigator.of(dialogContext).pop();
                    }
                  },
                  icon: const Icon(Icons.check_circle_rounded),
                  label: const Text('Tandai Habit Selesai'),
                ),
              FilledButton.icon(
                onPressed: () async {
                  await ref.read(alarmSchedulerProvider).dismissAlarm(
                        alarm.id,
                        fromRemote: false,
                      );
                  if (dialogContext.mounted) {
                    Navigator.of(dialogContext).pop();
                  }
                },
                icon: const Icon(Icons.alarm_off_rounded),
                label: const Text('Matikan'),
              ),
            ],
          );
        },
      );
    } finally {
      _ringDialogVisible = false;
    }
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.paused ||
        state == AppLifecycleState.inactive) {
      final elapsed = DateTime.now().difference(_sessionStartedAt).inSeconds;
      if (elapsed >= 5) {
        _sessionStartedAt = DateTime.now();
        unawaited(
          ref
              .read(screenTimeServiceProvider)
              .recordLocalSessionSeconds(elapsed)
              .catchError((_) {}),
        );
      }
    } else if (state == AppLifecycleState.resumed) {
      _sessionStartedAt = DateTime.now();
      ref.invalidate(screenTimeSummaryProvider);
    }
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _ringSub?.cancel();
    _clientWsSub?.cancel();
    _serverWsSub?.cancel();
    _router.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final themeMode = ref.watch(themeModeProvider);
    final windowMode = ref.watch(
      desktopIslandControllerProvider.select((s) => s.windowMode),
    );
    final isIslandMode = !kIsWeb &&
        !Platform.isAndroid &&
        windowMode == DesktopWindowMode.dynamicIsland;

    return MaterialApp.router(
      title: AppConstants.appName,
      debugShowCheckedModeBanner: false,
      color: isIslandMode ? Colors.transparent : null,
      themeMode: themeMode,
      theme: AwakenTheme.build(Brightness.light),
      darkTheme: AwakenTheme.build(Brightness.dark),
      routerConfig: _router,
      builder: (context, child) {
        if (!isIslandMode) {
          return child ?? const SizedBox.shrink();
        }
        return Stack(
          children: <Widget>[
            Offstage(
              offstage: true,
              child: child ?? const SizedBox.shrink(),
            ),
            const Positioned.fill(
              child: DynamicIslandSurface(),
            ),
          ],
        );
      },
    );
  }
}

class _NavDestination {
  final String label;
  final IconData icon;
  final IconData selectedIcon;

  const _NavDestination({
    required this.label,
    required this.icon,
    required this.selectedIcon,
  });
}

const List<_NavDestination> _destinations = <_NavDestination>[
  _NavDestination(
    label: 'Dashboard',
    icon: Icons.dashboard_outlined,
    selectedIcon: Icons.dashboard_rounded,
  ),
  _NavDestination(
    label: 'Keuangan',
    icon: Icons.account_balance_wallet_outlined,
    selectedIcon: Icons.account_balance_wallet_rounded,
  ),
  _NavDestination(
    label: 'Habit',
    icon: Icons.local_fire_department_outlined,
    selectedIcon: Icons.local_fire_department_rounded,
  ),
  _NavDestination(
    label: 'Alarm',
    icon: Icons.alarm_outlined,
    selectedIcon: Icons.alarm_rounded,
  ),
  _NavDestination(
    label: 'Sync LAN',
    icon: Icons.sync_outlined,
    selectedIcon: Icons.sync_rounded,
  ),
];

class _ResponsiveNavigationShell extends ConsumerWidget {
  final StatefulNavigationShell navigationShell;

  const _ResponsiveNavigationShell({required this.navigationShell});

  void _onSelectTab(int index) {
    navigationShell.goBranch(
      index,
      initialLocation: index == navigationShell.currentIndex,
    );
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final width = MediaQuery.sizeOf(context).width;
    final useSidebar = width >= 720;
    final extended = width >= 1080;
    final t = context.tokens;

    if (!useSidebar) {
      return Scaffold(
        body: navigationShell,
        bottomNavigationBar: Container(
          decoration: BoxDecoration(
            border: Border(top: BorderSide(color: t.border)),
          ),
          child: NavigationBar(
            selectedIndex: navigationShell.currentIndex,
            onDestinationSelected: _onSelectTab,
            destinations: _destinations
                .map(
                  (d) => NavigationDestination(
                    icon: Icon(d.icon),
                    selectedIcon: Icon(d.selectedIcon),
                    label: d.label,
                  ),
                )
                .toList(),
          ),
        ),
      );
    }

    final hostActive = ref.watch(syncHostActiveProvider);
    final wsPeerId = ref.watch(connectedWsPeerIdProvider);
    final themeMode = ref.watch(themeModeProvider);
    final isDark = themeMode == ThemeMode.dark ||
        (themeMode == ThemeMode.system &&
            MediaQuery.platformBrightnessOf(context) == Brightness.dark);

    final statusColor = hostActive
        ? t.accent
        : wsPeerId != null
            ? t.primary
            : t.textMuted;
    final statusLabel = hostActive
        ? 'Host LAN Aktif'
        : wsPeerId != null
            ? 'LAN Terhubung'
            : 'Mode Offline';

    return Scaffold(
      body: Row(
        children: <Widget>[
          AnimatedContainer(
            duration: AwakenSpace.normal,
            curve: Curves.easeOutCubic,
            width: extended ? 236 : 80,
            decoration: BoxDecoration(
              color: t.isDark
                  ? const Color(0xFF09090B)
                  : const Color(0xFFF4F4F5),
              border: Border(right: BorderSide(color: t.border)),
            ),
            child: SafeArea(
              child: Column(
                children: <Widget>[
                  Padding(
                    padding: EdgeInsets.fromLTRB(
                      extended ? 18 : 12,
                      18,
                      extended ? 18 : 12,
                      16,
                    ),
                    child: Row(
                      mainAxisAlignment: extended
                          ? MainAxisAlignment.start
                          : MainAxisAlignment.center,
                      children: <Widget>[
                        const AwakenMark(size: 40),
                        if (extended) ...<Widget>[
                          const SizedBox(width: 12),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: <Widget>[
                                Text(
                                  AppConstants.appName,
                                  style: Theme.of(context)
                                      .textTheme
                                      .titleMedium
                                      ?.copyWith(
                                        fontWeight: FontWeight.w800,
                                        letterSpacing: 1.1,
                                      ),
                                ),
                                Text(
                                  'Offline Productivity · v${AppConstants.appVersion}',
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 11.5,
                                    color: t.textMuted,
                                    fontWeight: FontWeight.w500,
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ],
                      ],
                    ),
                  ),
                  const Divider(),
                  const SizedBox(height: 12),
                  Expanded(
                    child: ListView(
                      padding: const EdgeInsets.symmetric(horizontal: 10),
                      children: <Widget>[
                        for (var index = 0; index < _destinations.length; index++) ...<Widget>[
                          _SidebarNavItem(
                            label: _destinations[index].label,
                            icon: navigationShell.currentIndex == index
                                ? _destinations[index].selectedIcon
                                : _destinations[index].icon,
                            selected: navigationShell.currentIndex == index,
                            extended: extended,
                            onTap: () => _onSelectTab(index),
                          ),
                          const SizedBox(height: 4),
                        ],
                        const Padding(
                          padding: EdgeInsets.symmetric(vertical: 6),
                          child: Divider(height: 1),
                        ),
                        _SidebarNavItem(
                          label: 'AI Token',
                          icon: Icons.memory_rounded,
                          selected: false,
                          extended: extended,
                          onTap: () => context.push('/ai-tokens'),
                        ),
                      ],
                    ),
                  ),
                  const Divider(),
                  Padding(
                    padding: EdgeInsets.all(extended ? 14 : 10),
                    child: Column(
                      children: <Widget>[
                        if (extended)
                          Container(
                            width: double.infinity,
                            padding: const EdgeInsets.symmetric(
                              horizontal: 12,
                              vertical: 8,
                            ),
                            margin: const EdgeInsets.only(bottom: 10),
                            decoration: BoxDecoration(
                              color: statusColor.withValues(alpha: 0.12),
                              borderRadius: BorderRadius.circular(
                                AwakenSpace.radiusSm,
                              ),
                              border: Border.all(
                                color: statusColor.withValues(alpha: 0.35),
                              ),
                            ),
                            child: Row(
                              children: <Widget>[
                                Icon(
                                  hostActive
                                      ? Icons.wifi_tethering_rounded
                                      : wsPeerId != null
                                          ? Icons.lan_rounded
                                          : Icons.cloud_off_rounded,
                                  size: 16,
                                  color: statusColor,
                                ),
                                const SizedBox(width: 8),
                                Expanded(
                                  child: Text(
                                    statusLabel,
                                    overflow: TextOverflow.ellipsis,
                                    style: TextStyle(
                                      fontSize: 12,
                                      fontWeight: FontWeight.w700,
                                      color: t.isDark
                                          ? t.textPrimary
                                          : statusColor,
                                    ),
                                  ),
                                ),
                              ],
                            ),
                          ),
                        if (!kIsWeb && Platform.isWindows) ...<Widget>[
                          SizedBox(
                            width: double.infinity,
                            child: FilledButton.tonalIcon(
                              onPressed: () {
                                ref
                                    .read(desktopIslandControllerProvider
                                        .notifier)
                                    .enterIslandMode();
                              },
                              icon: const Icon(
                                Icons.picture_in_picture_alt_rounded,
                                size: 18,
                              ),
                              label: extended
                                  ? const Text('Dynamic Island')
                                  : const SizedBox.shrink(),
                              style: FilledButton.styleFrom(
                                padding: EdgeInsets.symmetric(
                                  horizontal: extended ? 12 : 0,
                                  vertical: 10,
                                ),
                              ),
                            ),
                          ),
                          const SizedBox(height: 8),
                        ],
                        SizedBox(
                          width: double.infinity,
                          child: OutlinedButton.icon(
                            onPressed: () {
                              ref.read(themeModeProvider.notifier).state =
                                  isDark ? ThemeMode.light : ThemeMode.dark;
                            },
                            icon: Icon(
                              isDark
                                  ? Icons.light_mode_rounded
                                  : Icons.dark_mode_rounded,
                              size: 18,
                            ),
                            label: extended
                                ? Text(isDark ? 'Mode Terang' : 'Mode Gelap')
                                : const SizedBox.shrink(),
                            style: OutlinedButton.styleFrom(
                              padding: EdgeInsets.symmetric(
                                horizontal: extended ? 12 : 0,
                                vertical: 10,
                              ),
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          ),
          Expanded(child: navigationShell),
        ],
      ),
    );
  }
}

class _SidebarNavItem extends StatefulWidget {
  final String label;
  final IconData icon;
  final bool selected;
  final bool extended;
  final VoidCallback onTap;

  const _SidebarNavItem({
    required this.label,
    required this.icon,
    required this.selected,
    required this.extended,
    required this.onTap,
  });

  @override
  State<_SidebarNavItem> createState() => _SidebarNavItemState();
}

class _SidebarNavItemState extends State<_SidebarNavItem> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final bg = widget.selected
        ? t.primarySoft
        : _hovered
            ? t.surfaceElevated
            : Colors.transparent;
    final fg = widget.selected
        ? (t.isDark ? t.textPrimary : t.primary)
        : t.textSecondary;

    return Tooltip(
      message: widget.extended ? '' : widget.label,
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: AnimatedContainer(
          duration: AwakenSpace.fast,
          decoration: BoxDecoration(
            color: bg,
            borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
            border: Border.all(
              color: widget.selected
                  ? t.primary.withValues(alpha: 0.4)
                  : Colors.transparent,
            ),
          ),
          child: Material(
            color: Colors.transparent,
            child: InkWell(
              onTap: widget.onTap,
              borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
              child: Padding(
                padding: EdgeInsets.symmetric(
                  horizontal: widget.extended ? 14 : 0,
                  vertical: 11,
                ),
                child: Row(
                  mainAxisAlignment: widget.extended
                      ? MainAxisAlignment.start
                      : MainAxisAlignment.center,
                  children: <Widget>[
                    Icon(widget.icon, size: 20, color: fg),
                    if (widget.extended) ...<Widget>[
                      const SizedBox(width: 12),
                      Expanded(
                        child: Text(
                          widget.label,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            color: fg,
                            fontWeight: widget.selected
                                ? FontWeight.w700
                                : FontWeight.w600,
                            fontSize: 13.5,
                          ),
                        ),
                      ),
                    ],
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
