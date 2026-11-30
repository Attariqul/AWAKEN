import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import 'core/constants/app_constants.dart';
import 'core/providers/app_providers.dart';
import 'core/utils/date_time_utils.dart';
import 'data/models/habit_log_model.dart';
import 'domain/services/alarm_scheduler.dart';
import 'features/alarms/alarms_screen.dart';
import 'features/alarms/hyperos_diagnostics_screen.dart';
import 'features/dashboard/dashboard_screen.dart';
import 'features/finance/finance_screen.dart';
import 'features/habits/habits_screen.dart';
import 'features/sync/sync_screen.dart';
import 'sync/sync_transport.dart';

final _rootNavigatorKey = GlobalKey<NavigatorState>(debugLabel: 'root');

/// Aplikasi utama AWAKEN dengan Material 3, navigasi 5-tab responsif, dan listener alarm/sync.
class AwakenApp extends ConsumerStatefulWidget {
  const AwakenApp({super.key});

  @override
  ConsumerState<AwakenApp> createState() => _AwakenAppState();
}

class _AwakenAppState extends ConsumerState<AwakenApp> {
  late final GoRouter _router;
  StreamSubscription<AlarmRingEvent>? _ringSub;
  StreamSubscription<RemoteSyncEvent>? _clientWsSub;
  StreamSubscription<RemoteSyncEvent>? _serverWsSub;
  bool _ringDialogVisible = false;

  @override
  void initState() {
    super.initState();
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

    scheduler.onLocalDismiss = (String alarmId, String dismissedAtUtc) {
      unawaited(_handleLocalDismissSync(alarmId, dismissedAtUtc));
    };

    _ringSub?.cancel();
    _ringSub = scheduler.ringEvents.listen((event) {
      if (!mounted || _ringDialogVisible) return;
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
          final scheme = Theme.of(dialogContext).colorScheme;
          return AlertDialog(
            icon: Icon(
              Icons.alarm_on_rounded,
              size: 40,
              color: scheme.primary,
            ),
            title: Text(alarm.title),
            content: Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                Text(
                  alarm.timeHhmm,
                  style: Theme.of(dialogContext).textTheme.displaySmall?.copyWith(
                        fontWeight: FontWeight.bold,
                        color: scheme.primary,
                      ),
                ),
                const SizedBox(height: 8),
                Text(
                  alarm.syncDismiss
                      ? 'Sync Dismiss aktif — mematikan alarm akan mengirim sinyal ke perangkat LAN.'
                      : 'Alarm aktif pada perangkat ini.',
                  textAlign: TextAlign.center,
                  style: Theme.of(dialogContext).textTheme.bodyMedium,
                ),
              ],
            ),
            actionsAlignment: MainAxisAlignment.center,
            actionsOverflowButtonSpacing: 8,
            actions: <Widget>[
              OutlinedButton.icon(
                onPressed: () async {
                  await ref.read(alarmSchedulerProvider).snoozeAlarm(alarm);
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
  void dispose() {
    _ringSub?.cancel();
    _clientWsSub?.cancel();
    _serverWsSub?.cancel();
    _router.dispose();
    super.dispose();
  }

  ThemeData _buildTheme(Brightness brightness) {
    final isDark = brightness == Brightness.dark;
    final colorScheme = ColorScheme.fromSeed(
      seedColor: const Color(0xFF4F46E5), // Indigo
      secondary: const Color(0xFF10B981), // Emerald
      brightness: brightness,
    );

    return ThemeData(
      useMaterial3: true,
      colorScheme: colorScheme,
      scaffoldBackgroundColor:
          isDark ? const Color(0xFF0F111A) : const Color(0xFFF6F7FB),
      cardTheme: CardThemeData(
        elevation: 0,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(16),
          side: BorderSide(
            color: colorScheme.outlineVariant.withValues(alpha: 0.55),
          ),
        ),
      ),
      inputDecorationTheme: InputDecorationTheme(
        filled: true,
        border: OutlineInputBorder(
          borderRadius: BorderRadius.circular(12),
        ),
      ),
      appBarTheme: AppBarTheme(
        centerTitle: false,
        backgroundColor: Colors.transparent,
        surfaceTintColor: Colors.transparent,
        titleTextStyle: TextStyle(
          fontSize: 20,
          fontWeight: FontWeight.w700,
          color: colorScheme.onSurface,
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final themeMode = ref.watch(themeModeProvider);
    return MaterialApp.router(
      title: AppConstants.appName,
      debugShowCheckedModeBanner: false,
      themeMode: themeMode,
      theme: _buildTheme(Brightness.light),
      darkTheme: _buildTheme(Brightness.dark),
      routerConfig: _router,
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

class _ResponsiveNavigationShell extends StatelessWidget {
  final StatefulNavigationShell navigationShell;

  const _ResponsiveNavigationShell({required this.navigationShell});

  void _onSelectTab(int index) {
    navigationShell.goBranch(
      index,
      initialLocation: index == navigationShell.currentIndex,
    );
  }

  @override
  Widget build(BuildContext context) {
    final width = MediaQuery.sizeOf(context).width;
    final useRail = width >= 720;
    final scheme = Theme.of(context).colorScheme;

    if (!useRail) {
      return Scaffold(
        body: navigationShell,
        bottomNavigationBar: NavigationBar(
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
      );
    }

    final extended = width >= 1080;
    return Scaffold(
      body: Row(
        children: <Widget>[
          NavigationRail(
            extended: extended,
            selectedIndex: navigationShell.currentIndex,
            onDestinationSelected: _onSelectTab,
            leading: Padding(
              padding: const EdgeInsets.symmetric(vertical: 16),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  Container(
                    width: 36,
                    height: 36,
                    decoration: BoxDecoration(
                      color: scheme.primary,
                      borderRadius: BorderRadius.circular(10),
                    ),
                    child: Icon(
                      Icons.bolt_rounded,
                      color: scheme.onPrimary,
                    ),
                  ),
                  if (extended) ...<Widget>[
                    const SizedBox(width: 10),
                    Text(
                      AppConstants.appName,
                      style: Theme.of(context).textTheme.titleMedium?.copyWith(
                            fontWeight: FontWeight.w800,
                            letterSpacing: 1.2,
                          ),
                    ),
                  ],
                ],
              ),
            ),
            destinations: _destinations
                .map(
                  (d) => NavigationRailDestination(
                    icon: Icon(d.icon),
                    selectedIcon: Icon(d.selectedIcon),
                    label: Text(d.label),
                  ),
                )
                .toList(),
          ),
          VerticalDivider(
            width: 1,
            thickness: 1,
            color: scheme.outlineVariant.withValues(alpha: 0.4),
          ),
          Expanded(child: navigationShell),
        ],
      ),
    );
  }
}
