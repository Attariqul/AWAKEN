import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/physics.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/providers/app_providers.dart';
import '../../core/theme/awaken_theme.dart';
import '../../core/utils/date_time_utils.dart';
import '../../core/widgets/awaken_ui.dart';
import '../../data/models/alarm_model.dart';
import '../../data/models/habit_model.dart';
import '../../data/models/paired_device_model.dart';
import '../../data/models/schedule_item_model.dart';
import '../../domain/services/alarm_scheduler.dart';
import '../../domain/services/streak_engine.dart';
import 'desktop_island_controller.dart';
import 'desktop_island_models.dart';

class _IslandGeometry {
  final double width;
  final double height;
  final double radius;

  const _IslandGeometry({
    required this.width,
    required this.height,
    required this.radius,
  });
}

/// Permukaan Dynamic Island bergaya MacBook dengan animasi spring physics,
/// mengikuti mode Terang/Gelap AWAKEN, dan sinkronisasi region click-through Win32.
class DynamicIslandSurface extends ConsumerStatefulWidget {
  const DynamicIslandSurface({super.key});

  @override
  ConsumerState<DynamicIslandSurface> createState() =>
      _DynamicIslandSurfaceState();
}

class _DynamicIslandSurfaceState extends ConsumerState<DynamicIslandSurface>
    with TickerProviderStateMixin {
  static const double _topMargin = 6;
  static const double _canvasWidth = DesktopIslandController.canvasWidth;

  static const _IslandGeometry _compactGeo =
      _IslandGeometry(width: 256, height: 40, radius: 20);
  static const _IslandGeometry _peekGeo =
      _IslandGeometry(width: 376, height: 68, radius: 26);
  static const _IslandGeometry _alertGeo =
      _IslandGeometry(width: 416, height: 152, radius: 28);
  static const _IslandGeometry _expandedGeo =
      _IslandGeometry(width: 440, height: 320, radius: 30);

  late final AnimationController _morphController;
  late final AnimationController _ambientController;
  late final Timer _clockTimer;

  _IslandGeometry _fromGeo = _compactGeo;
  _IslandGeometry _targetGeo = _compactGeo;
  IslandPresentationState? _lastPresentation;

  double _lastSentWidth = -1;
  double _lastSentHeight = -1;
  DateTime _now = DateTime.now();

  @override
  void initState() {
    super.initState();
    _morphController = AnimationController.unbounded(vsync: this, value: 1.0)
      ..addListener(_syncInteractiveRegionOnTick);
    _ambientController = AnimationController(
      vsync: this,
      duration: const Duration(milliseconds: 2200),
    );
    _clockTimer = Timer.periodic(const Duration(seconds: 1), (_) {
      if (mounted) {
        setState(() => _now = DateTime.now());
      }
    });
  }

  @override
  void dispose() {
    _clockTimer.cancel();
    _morphController.removeListener(_syncInteractiveRegionOnTick);
    _morphController.dispose();
    _ambientController.dispose();
    super.dispose();
  }

  _IslandGeometry _geometryFor(IslandPresentationState presentation) {
    return switch (presentation) {
      IslandPresentationState.compact => _compactGeo,
      IslandPresentationState.peek => _peekGeo,
      IslandPresentationState.alert => _alertGeo,
      IslandPresentationState.expanded => _expandedGeo,
    };
  }

  _IslandGeometry _currentGeometry() {
    final t = _morphController.value;
    return _IslandGeometry(
      width: _lerpDouble(_fromGeo.width, _targetGeo.width, t).clamp(180, 456),
      height: _lerpDouble(_fromGeo.height, _targetGeo.height, t).clamp(34, 336),
      radius: _lerpDouble(_fromGeo.radius, _targetGeo.radius, t).clamp(14, 34),
    );
  }

  void _transitionGeometry(
    IslandPresentationState nextState, {
    required bool reducedMotion,
  }) {
    final nextTarget = _geometryFor(nextState);
    if (_lastPresentation == nextState) return;

    final isExpanding = nextTarget.height >= _targetGeo.height;
    _fromGeo = _lastPresentation == null ? nextTarget : _currentGeometry();
    _targetGeo = nextTarget;
    _lastPresentation = nextState;

    if (reducedMotion) {
      _morphController.value = 1.0;
      _syncInteractiveRegionOnTick();
      return;
    }

    final spring = isExpanding
        ? const SpringDescription(mass: 1.0, stiffness: 320, damping: 24)
        : const SpringDescription(mass: 1.0, stiffness: 390, damping: 29);

    _morphController.animateWith(SpringSimulation(spring, 0.0, 1.0, 0.0));
  }

  void _syncInteractiveRegionOnTick() {
    if (!mounted) return;
    final geo = _currentGeometry();
    if ((geo.width - _lastSentWidth).abs() < 1.0 &&
        (geo.height - _lastSentHeight).abs() < 1.0) {
      return;
    }
    _lastSentWidth = geo.width;
    _lastSentHeight = geo.height;

    final left = ((_canvasWidth - geo.width) / 2).clamp(0.0, _canvasWidth);
    unawaited(
      ref.read(desktopIslandBridgeProvider).setInteractiveRegion(
            left: left,
            top: _topMargin,
            width: geo.width,
            height: geo.height,
            radius: geo.radius,
          ),
    );
  }

  void _updateAmbientAnimation(
    DesktopIslandState state, {
    required bool reducedMotion,
  }) {
    final shouldAnimate = !reducedMotion &&
        (state.isAlarmRinging ||
            state.isSyncing ||
            state.presentation == IslandPresentationState.alert ||
            ref.read(syncHostActiveProvider));

    if (shouldAnimate && !_ambientController.isAnimating) {
      _ambientController.repeat();
    } else if (!shouldAnimate && _ambientController.isAnimating) {
      _ambientController.stop();
      _ambientController.value = 0.0;
    }
  }

  Color _semanticAccent(AwakenTokens t, DesktopIslandState state) {
    if (state.isAlarmRinging) return t.danger;
    if (state.isSyncing) return t.accent;
    if (state.activeAlert != null) {
      return switch (state.activeAlert!.kind) {
        IslandAlertKind.alarmRinging => t.danger,
        IslandAlertKind.syncActivity => t.accent,
        IslandAlertKind.reminder => t.warning,
        IslandAlertKind.notification => t.primary,
      };
    }
    if (ref.watch(syncHostActiveProvider)) return t.accent;
    return t.primary;
  }

  @override
  Widget build(BuildContext context) {
    final islandState = ref.watch(desktopIslandControllerProvider);
    final controller = ref.read(desktopIslandControllerProvider.notifier);
    final t = context.tokens;
    final reducedMotion = MediaQuery.disableAnimationsOf(context);

    _transitionGeometry(islandState.presentation, reducedMotion: reducedMotion);
    _updateAmbientAnimation(islandState, reducedMotion: reducedMotion);

    final accentColor = _semanticAccent(t, islandState);
    final luminousActive = islandState.isAlarmRinging ||
        islandState.isSyncing ||
        islandState.presentation == IslandPresentationState.alert;

    return Scaffold(
      backgroundColor: Colors.transparent,
      body: Align(
        alignment: Alignment.topCenter,
        child: Padding(
          padding: const EdgeInsets.only(top: _topMargin),
          child: SizedBox(
            width: _canvasWidth,
            child: Align(
              alignment: Alignment.topCenter,
              child: MouseRegion(
                onEnter: (_) => controller.onPointerEnter(),
                onExit: (_) => controller.onPointerExit(),
                child: AnimatedBuilder(
                  animation: Listenable.merge(
                    <Listenable>[_morphController, _ambientController],
                  ),
                  builder: (context, child) {
                    final geo = _currentGeometry();
                    return RepaintBoundary(
                      child: CustomPaint(
                        foregroundPainter: _LuminousBorderPainter(
                          radius: geo.radius,
                          baseBorderColor: islandState.isHovered ||
                                  islandState.presentation !=
                                      IslandPresentationState.compact
                              ? accentColor.withValues(alpha: 0.65)
                              : t.borderStrong,
                          sweepColor: accentColor,
                          progress: _ambientController.value,
                          luminousActive: luminousActive,
                        ),
                        child: Container(
                          width: geo.width,
                          height: geo.height,
                          decoration: BoxDecoration(
                            gradient: LinearGradient(
                              begin: Alignment.topLeft,
                              end: Alignment.bottomRight,
                              colors: <Color>[
                                t.surface,
                                t.surfaceElevated,
                              ],
                            ),
                            borderRadius: BorderRadius.circular(geo.radius),
                            boxShadow: <BoxShadow>[
                              BoxShadow(
                                color: Colors.black.withValues(
                                  alpha: t.isDark ? 0.45 : 0.16,
                                ),
                                blurRadius: islandState.presentation ==
                                        IslandPresentationState.compact
                                    ? 14
                                    : 26,
                                offset: const Offset(0, 8),
                              ),
                              if (luminousActive)
                                BoxShadow(
                                  color: accentColor.withValues(
                                    alpha: t.isDark ? 0.24 : 0.18,
                                  ),
                                  blurRadius: 18,
                                  spreadRadius: 1,
                                ),
                            ],
                          ),
                          child: ClipRRect(
                            borderRadius: BorderRadius.circular(geo.radius),
                            child: OverflowBox(
                              minWidth: 0,
                              maxWidth: _expandedGeo.width,
                              minHeight: 0,
                              maxHeight: _expandedGeo.height,
                              alignment: Alignment.topCenter,
                              child: child,
                            ),
                          ),
                        ),
                      ),
                    );
                  },
                  child: AnimatedSwitcher(
                    duration: reducedMotion
                        ? Duration.zero
                        : const Duration(milliseconds: 180),
                    switchInCurve: Curves.easeOutCubic,
                    switchOutCurve: Curves.easeInCubic,
                    transitionBuilder: (child, animation) {
                      return FadeTransition(
                        opacity: animation,
                        child: ScaleTransition(
                          scale: Tween<double>(begin: 0.96, end: 1.0)
                              .animate(animation),
                          child: child,
                        ),
                      );
                    },
                    child: switch (islandState.presentation) {
                      IslandPresentationState.compact => SizedBox(
                          key: const ValueKey<String>('compact'),
                          width: _compactGeo.width,
                          height: _compactGeo.height,
                          child: _CompactIslandView(
                            now: _now,
                            state: islandState,
                            accentColor: accentColor,
                            ambient: _ambientController,
                            onTap: () => controller.toggleExpanded(),
                          ),
                        ),
                      IslandPresentationState.peek => SizedBox(
                          key: const ValueKey<String>('peek'),
                          width: _peekGeo.width,
                          height: _peekGeo.height,
                          child: _PeekIslandView(
                            now: _now,
                            state: islandState,
                            accentColor: accentColor,
                            onExpand: () => controller.toggleExpanded(),
                            onSyncNow: () => controller.syncAllPairedDevices(),
                            onOpenFull: () => controller.enterFullWindowMode(),
                          ),
                        ),
                      IslandPresentationState.alert => SizedBox(
                          key: ValueKey<String>(
                            'alert_${islandState.activeAlert?.id ?? 'none'}',
                          ),
                          width: _alertGeo.width,
                          height: _alertGeo.height,
                          child: _AlertIslandView(
                            state: islandState,
                            accentColor: accentColor,
                            ambient: _ambientController,
                          ),
                        ),
                      IslandPresentationState.expanded => SizedBox(
                          key: const ValueKey<String>('expanded'),
                          width: _expandedGeo.width,
                          height: _expandedGeo.height,
                          child: _ExpandedIslandHub(
                            now: _now,
                            state: islandState,
                            accentColor: accentColor,
                          ),
                        ),
                    },
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  static double _lerpDouble(double a, double b, double t) => a + (b - a) * t;
}

class _CompactIslandView extends ConsumerWidget {
  final DateTime now;
  final DesktopIslandState state;
  final Color accentColor;
  final Animation<double> ambient;
  final VoidCallback onTap;

  const _CompactIslandView({
    required this.now,
    required this.state,
    required this.accentColor,
    required this.ambient,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final t = context.tokens;
    final alarms = ref.watch(alarmsProvider).valueOrNull ?? const <AlarmModel>[];
    final nextAlarm = _findNearestAlarm(ref, alarms, now);
    final unread = state.unreadCount;

    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(20),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 14),
          child: Row(
            children: <Widget>[
              _StatusOrb(
                color: accentColor,
                animation: ambient,
                pulse: state.isSyncing || state.isAlarmRinging,
              ),
              const SizedBox(width: 8),
              _RollingClockText(
                now: now,
                showSeconds: false,
                style: AwakenTheme.tabular(
                  TextStyle(
                    fontSize: 13.5,
                    fontWeight: FontWeight.w800,
                    color: t.textPrimary,
                    letterSpacing: 0.4,
                  ),
                ),
              ),
              const Spacer(),
              if (state.isSyncing)
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    SizedBox(
                      width: 12,
                      height: 12,
                      child: CircularProgressIndicator(
                        strokeWidth: 2,
                        color: t.accent,
                      ),
                    ),
                    const SizedBox(width: 6),
                    Text(
                      'Sync',
                      style: TextStyle(
                        fontSize: 11.5,
                        fontWeight: FontWeight.w700,
                        color: t.isDark ? t.textPrimary : t.accent,
                      ),
                    ),
                  ],
                )
              else if (unread > 0)
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 7,
                    vertical: 2,
                  ),
                  decoration: BoxDecoration(
                    color: t.primary.withValues(alpha: 0.16),
                    borderRadius: BorderRadius.circular(999),
                    border: Border.all(
                      color: t.primary.withValues(alpha: 0.4),
                    ),
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      Icon(
                        Icons.notifications_rounded,
                        size: 12,
                        color: t.primary,
                      ),
                      const SizedBox(width: 3),
                      Text(
                        '$unread',
                        style: AwakenTheme.tabular(
                          TextStyle(
                            fontSize: 11,
                            fontWeight: FontWeight.w800,
                            color: t.isDark ? t.textPrimary : t.primary,
                          ),
                        ),
                      ),
                    ],
                  ),
                )
              else if (nextAlarm != null)
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    Icon(
                      Icons.alarm_rounded,
                      size: 13,
                      color: t.textMuted,
                    ),
                    const SizedBox(width: 4),
                    Text(
                      nextAlarm.alarm.timeHhmm,
                      style: AwakenTheme.tabular(
                        TextStyle(
                          fontSize: 11.5,
                          fontWeight: FontWeight.w700,
                          color: t.textSecondary,
                        ),
                      ),
                    ),
                  ],
                )
              else
                Text(
                  'AWAKEN',
                  style: TextStyle(
                    fontSize: 10.5,
                    fontWeight: FontWeight.w700,
                    letterSpacing: 0.9,
                    color: t.textMuted,
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

class _PeekIslandView extends ConsumerWidget {
  final DateTime now;
  final DesktopIslandState state;
  final Color accentColor;
  final VoidCallback onExpand;
  final VoidCallback onSyncNow;
  final VoidCallback onOpenFull;

  const _PeekIslandView({
    required this.now,
    required this.state,
    required this.accentColor,
    required this.onExpand,
    required this.onSyncNow,
    required this.onOpenFull,
  });

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final t = context.tokens;
    final alarms = ref.watch(alarmsProvider).valueOrNull ?? const <AlarmModel>[];
    final schedules = ref.watch(scheduleItemsProvider).valueOrNull ??
        const <ScheduleItemModel>[];

    final nextAlarm = _findNearestAlarm(ref, alarms, now);
    final nextSchedule = _findNextScheduleToday(schedules, now);

    final summaryTitle = nextSchedule != null
        ? '${nextSchedule.startTime} · ${nextSchedule.title}'
        : nextAlarm != null
            ? 'Alarm ${nextAlarm.alarm.timeHhmm} · ${nextAlarm.alarm.title}'
            : 'Semua jadwal hari ini selesai';

    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: onExpand,
        borderRadius: BorderRadius.circular(26),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
          child: Row(
            children: <Widget>[
              Container(
                width: 38,
                height: 38,
                decoration: BoxDecoration(
                  color: accentColor.withValues(alpha: t.isDark ? 0.2 : 0.12),
                  borderRadius: BorderRadius.circular(12),
                  border: Border.all(color: accentColor.withValues(alpha: 0.35)),
                ),
                child: Icon(
                  nextSchedule != null
                      ? Icons.event_note_rounded
                      : Icons.alarm_rounded,
                  size: 19,
                  color: accentColor,
                ),
              ),
              const SizedBox(width: 10),
              Expanded(
                child: Column(
                  mainAxisAlignment: MainAxisAlignment.center,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Row(
                      children: <Widget>[
                        _RollingClockText(
                          now: now,
                          showSeconds: false,
                          style: AwakenTheme.tabular(
                            TextStyle(
                              fontSize: 13.5,
                              fontWeight: FontWeight.w800,
                              color: t.textPrimary,
                            ),
                          ),
                        ),
                        const SizedBox(width: 6),
                        Text(
                          _shortDateLabel(now),
                          style: TextStyle(
                            fontSize: 11,
                            fontWeight: FontWeight.w600,
                            color: t.textMuted,
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 2),
                    Text(
                      summaryTitle,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 12,
                        fontWeight: FontWeight.w600,
                        color: t.textSecondary,
                      ),
                    ),
                  ],
                ),
              ),
              IconButton(
                tooltip: 'Sinkronisasi LAN',
                visualDensity: VisualDensity.compact,
                onPressed: state.isSyncing ? null : onSyncNow,
                icon: Icon(
                  Icons.sync_rounded,
                  size: 18,
                  color: t.accent,
                ),
              ),
              IconButton(
                tooltip: 'Buka Aplikasi Penuh',
                visualDensity: VisualDensity.compact,
                onPressed: onOpenFull,
                icon: Icon(
                  Icons.open_in_full_rounded,
                  size: 17,
                  color: t.primary,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _AlertIslandView extends ConsumerWidget {
  final DesktopIslandState state;
  final Color accentColor;
  final Animation<double> ambient;

  const _AlertIslandView({
    required this.state,
    required this.accentColor,
    required this.ambient,
  });

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final t = context.tokens;
    final controller = ref.read(desktopIslandControllerProvider.notifier);
    final alert = state.activeAlert;
    if (alert == null) {
      return const SizedBox.shrink();
    }

    if (alert.kind == IslandAlertKind.alarmRinging && alert.alarm != null) {
      final alarm = alert.alarm!;
      final hasHabit =
          alarm.linkedHabitId != null && alarm.linkedHabitId!.isNotEmpty;
      return Padding(
        padding: const EdgeInsets.fromLTRB(16, 14, 16, 12),
        child: Column(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: <Widget>[
            Row(
              children: <Widget>[
                RepaintBoundary(
                  child: _AudioPulseVisualizer(
                    color: t.danger,
                    animation: ambient,
                  ),
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      Text(
                        alarm.title,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: Theme.of(context).textTheme.titleSmall?.copyWith(
                              fontWeight: FontWeight.w800,
                              color: t.textPrimary,
                            ),
                      ),
                      const SizedBox(height: 2),
                      Text(
                        alarm.syncDismiss
                            ? 'Alarm berdering · Sync Dismiss aktif'
                            : 'Alarm berdering sekarang',
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 11.5,
                          color: t.textSecondary,
                        ),
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: 8),
                Column(
                  crossAxisAlignment: CrossAxisAlignment.end,
                  children: <Widget>[
                    Text(
                      alarm.timeHhmm,
                      style: AwakenTheme.tabular(
                        TextStyle(
                          fontSize: 18,
                          fontWeight: FontWeight.w900,
                          color: t.danger,
                        ),
                      ),
                    ),
                    Text(
                      'Enter 2× Matikan',
                      style: TextStyle(
                        fontSize: 10,
                        fontWeight: FontWeight.w700,
                        color: t.textMuted,
                      ),
                    ),
                  ],
                ),
              ],
            ),
            Row(
              children: <Widget>[
                Expanded(
                  child: OutlinedButton.icon(
                    onPressed: () => controller.snoozeActiveAlarm(),
                    style: OutlinedButton.styleFrom(
                      minimumSize: const Size(0, 38),
                      padding: const EdgeInsets.symmetric(horizontal: 10),
                    ),
                    icon: const Icon(Icons.snooze_rounded, size: 16),
                    label: Text('Snooze ${alarm.snoozeMin}m'),
                  ),
                ),
                if (hasHabit) ...<Widget>[
                  const SizedBox(width: 8),
                  Expanded(
                    child: FilledButton.tonalIcon(
                      onPressed: () => controller.dismissActiveAlarm(
                        markLinkedHabitDone: true,
                      ),
                      style: FilledButton.styleFrom(
                        minimumSize: const Size(0, 38),
                        padding: const EdgeInsets.symmetric(horizontal: 10),
                      ),
                      icon: const Icon(Icons.check_circle_rounded, size: 16),
                      label: const Text('Habit'),
                    ),
                  ),
                ],
                const SizedBox(width: 8),
                Expanded(
                  child: FilledButton.icon(
                    onPressed: () => controller.dismissActiveAlarm(),
                    style: FilledButton.styleFrom(
                      minimumSize: const Size(0, 38),
                      backgroundColor: t.danger,
                      foregroundColor: Colors.white,
                      padding: const EdgeInsets.symmetric(horizontal: 10),
                    ),
                    icon: const Icon(Icons.alarm_off_rounded, size: 16),
                    label: const Text('Matikan'),
                  ),
                ),
              ],
            ),
          ],
        ),
      );
    }

    final icon = switch (alert.kind) {
      IslandAlertKind.syncActivity => Icons.sync_rounded,
      IslandAlertKind.reminder => Icons.schedule_rounded,
      IslandAlertKind.notification => Icons.notifications_active_rounded,
      IslandAlertKind.alarmRinging => Icons.alarm_on_rounded,
    };

    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 14, 16, 14),
      child: Column(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        children: <Widget>[
          Row(
            children: <Widget>[
              Container(
                width: 40,
                height: 40,
                decoration: BoxDecoration(
                  color: accentColor.withValues(alpha: t.isDark ? 0.2 : 0.12),
                  borderRadius: BorderRadius.circular(12),
                  border: Border.all(color: accentColor.withValues(alpha: 0.35)),
                ),
                child: state.isSyncing
                    ? Padding(
                        padding: const EdgeInsets.all(10),
                        child: CircularProgressIndicator(
                          strokeWidth: 2.2,
                          color: accentColor,
                        ),
                      )
                    : Icon(icon, size: 20, color: accentColor),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Text(
                      alert.title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: Theme.of(context).textTheme.titleSmall?.copyWith(
                            fontWeight: FontWeight.w800,
                          ),
                    ),
                    const SizedBox(height: 3),
                    Text(
                      alert.subtitle,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: Theme.of(context).textTheme.bodySmall,
                    ),
                  ],
                ),
              ),
              IconButton(
                tooltip: 'Tutup Alert',
                visualDensity: VisualDensity.compact,
                onPressed: controller.dismissActiveAlert,
                icon: const Icon(Icons.close_rounded, size: 18),
              ),
            ],
          ),
          Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: <Widget>[
              Flexible(
                child: AwakenStatusBadge(
                  compact: true,
                  label: alert.kind == IslandAlertKind.syncActivity
                      ? 'Sinkronisasi LAN'
                      : alert.kind == IslandAlertKind.reminder
                          ? 'Pengingat Jadwal'
                          : 'Notifikasi AWAKEN',
                  icon: icon,
                  color: accentColor,
                ),
              ),
              const SizedBox(width: 8),
              TextButton(
                onPressed: () => controller.toggleExpanded(
                  tab: alert.kind == IslandAlertKind.syncActivity
                      ? IslandHubTab.sync
                      : IslandHubTab.notifications,
                ),
                style: TextButton.styleFrom(
                  minimumSize: const Size(0, 32),
                  visualDensity: VisualDensity.compact,
                ),
                child: const Text('Lihat Detail'),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _ExpandedIslandHub extends ConsumerWidget {
  final DateTime now;
  final DesktopIslandState state;
  final Color accentColor;

  const _ExpandedIslandHub({
    required this.now,
    required this.state,
    required this.accentColor,
  });

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final t = context.tokens;
    final controller = ref.read(desktopIslandControllerProvider.notifier);
    final themeMode = ref.watch(themeModeProvider);
    final isDark = themeMode == ThemeMode.dark ||
        (themeMode == ThemeMode.system &&
            MediaQuery.platformBrightnessOf(context) == Brightness.dark);

    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 12, 16, 12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          // Header Hub: Jam + Tanggal + Tema + Buka Penuh + Ciutkan
          Row(
            children: <Widget>[
              _RollingClockText(
                now: now,
                showSeconds: true,
                style: AwakenTheme.tabular(
                  TextStyle(
                    fontSize: 18,
                    fontWeight: FontWeight.w900,
                    color: t.textPrimary,
                  ),
                ),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  _shortDateLabel(now),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 12,
                    fontWeight: FontWeight.w600,
                    color: t.textMuted,
                  ),
                ),
              ),
              IconButton(
                tooltip: isDark ? 'Mode Terang' : 'Mode Gelap',
                visualDensity: VisualDensity.compact,
                onPressed: () {
                  ref.read(themeModeProvider.notifier).state =
                      isDark ? ThemeMode.light : ThemeMode.dark;
                },
                icon: Icon(
                  isDark ? Icons.light_mode_rounded : Icons.dark_mode_rounded,
                  size: 18,
                ),
              ),
              IconButton(
                tooltip: 'Buka Jendela Penuh',
                visualDensity: VisualDensity.compact,
                onPressed: () => controller.enterFullWindowMode(),
                icon: Icon(
                  Icons.open_in_full_rounded,
                  size: 17,
                  color: t.primary,
                ),
              ),
              IconButton(
                tooltip: 'Ciutkan',
                visualDensity: VisualDensity.compact,
                onPressed: controller.collapseToCompact,
                icon: const Icon(Icons.keyboard_arrow_up_rounded, size: 20),
              ),
            ],
          ),
          const SizedBox(height: 8),

          // Tab Switcher: Ikhtisar | Notifikasi | Sync LAN
          Container(
            padding: const EdgeInsets.all(3),
            decoration: BoxDecoration(
              color: t.surfaceSubtle,
              borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
              border: Border.all(color: t.border),
            ),
            child: Row(
              children: IslandHubTab.values.map((tab) {
                final selected = state.activeTab == tab;
                final showDot =
                    tab == IslandHubTab.notifications && state.unreadCount > 0;
                return Expanded(
                  child: GestureDetector(
                    behavior: HitTestBehavior.opaque,
                    onTap: () => controller.selectTab(tab),
                    child: AnimatedContainer(
                      duration: AwakenSpace.fast,
                      curve: Curves.easeOutCubic,
                      padding: const EdgeInsets.symmetric(
                        horizontal: 4,
                        vertical: 6,
                      ),
                      decoration: BoxDecoration(
                        color: selected ? t.primarySoft : Colors.transparent,
                        borderRadius: BorderRadius.circular(10),
                      ),
                      child: Row(
                        mainAxisAlignment: MainAxisAlignment.center,
                        children: <Widget>[
                          Flexible(
                            child: Text(
                              tab.label,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                fontSize: 12,
                                fontWeight:
                                    selected ? FontWeight.w800 : FontWeight.w600,
                                color: selected
                                    ? (t.isDark ? t.textPrimary : t.primary)
                                    : t.textSecondary,
                              ),
                            ),
                          ),
                          if (showDot) ...<Widget>[
                            const SizedBox(width: 5),
                            Container(
                              width: 6,
                              height: 6,
                              decoration: BoxDecoration(
                                color: t.danger,
                                shape: BoxShape.circle,
                              ),
                            ),
                          ],
                        ],
                      ),
                    ),
                  ),
                );
              }).toList(),
            ),
          ),
          const SizedBox(height: 10),

          // Konten Tab Aktif
          Expanded(
            child: switch (state.activeTab) {
              IslandHubTab.overview => _IslandOverviewTab(now: now),
              IslandHubTab.notifications => const _IslandNotificationsTab(),
              IslandHubTab.sync => const _IslandSyncTab(),
            },
          ),
        ],
      ),
    );
  }
}

class _IslandOverviewTab extends ConsumerWidget {
  final DateTime now;

  const _IslandOverviewTab({required this.now});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final t = context.tokens;
    final alarms = ref.watch(alarmsProvider).valueOrNull ?? const <AlarmModel>[];
    final schedules = ref.watch(scheduleItemsProvider).valueOrNull ??
        const <ScheduleItemModel>[];
    final habits = ref.watch(habitsProvider).valueOrNull ?? const <HabitModel>[];
    final logs = ref.watch(habitLogsProvider).valueOrNull ?? const [];
    final streakEngine = ref.watch(streakEngineProvider);

    final nextAlarm = _findNearestAlarm(ref, alarms, now);
    final nextSchedule = _findNextScheduleToday(schedules, now);

    var habitDone = 0;
    final todayYmd = DateTimeUtils.toLocalDateString(now);
    for (final habit in habits) {
      final hLogs = logs.where((l) => l.habitId == habit.id).toList();
      final report = streakEngine.evaluate(habit, hLogs, todayYmd: todayYmd);
      if (report.todayEffectiveStatus == HeatmapCellStatus.done) {
        habitDone++;
      }
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        // Alarm Terdekat
        Container(
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
          decoration: BoxDecoration(
            color: t.surfaceSubtle,
            borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
            border: Border.all(color: t.border),
          ),
          child: Row(
            children: <Widget>[
              Icon(Icons.alarm_rounded, size: 18, color: t.primary),
              const SizedBox(width: 10),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Text(
                      nextAlarm != null
                          ? '${nextAlarm.alarm.timeHhmm} · ${nextAlarm.alarm.title}'
                          : 'Tidak ada alarm aktif',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: AwakenTheme.tabular(
                        const TextStyle(
                          fontWeight: FontWeight.w700,
                          fontSize: 12.5,
                        ),
                      ),
                    ),
                    Text(
                      nextAlarm != null
                          ? _formatCountdown(nextAlarm.triggerAt.difference(now))
                          : 'Atur alarm di menu Alarm',
                      style: TextStyle(fontSize: 11, color: t.textMuted),
                    ),
                  ],
                ),
              ),
              if (nextAlarm != null)
                Switch(
                  value: nextAlarm.alarm.enabled,
                  onChanged: (enabled) async {
                    await ref
                        .read(alarmRepositoryProvider)
                        .updateAlarm(nextAlarm.alarm.copyWith(enabled: enabled));
                    invalidateAllData(ref);
                  },
                ),
            ],
          ),
        ),
        const SizedBox(height: 8),

        // Pengingat Jadwal Berikutnya + Habit Hari Ini
        Row(
          children: <Widget>[
            Expanded(
              child: Container(
                padding: const EdgeInsets.all(10),
                decoration: BoxDecoration(
                  color: t.surfaceSubtle,
                  borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
                  border: Border.all(color: t.border),
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Row(
                      children: <Widget>[
                        Icon(Icons.event_rounded, size: 14, color: t.accent),
                        const SizedBox(width: 5),
                        Text(
                          'JADWAL',
                          style: TextStyle(
                            fontSize: 10,
                            fontWeight: FontWeight.w700,
                            color: t.textMuted,
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 4),
                    Text(
                      nextSchedule != null
                          ? '${nextSchedule.startTime} ${nextSchedule.title}'
                          : 'Kosong hari ini',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(
                        fontSize: 12,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(width: 8),
            Expanded(
              child: Container(
                padding: const EdgeInsets.all(10),
                decoration: BoxDecoration(
                  color: t.surfaceSubtle,
                  borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
                  border: Border.all(color: t.border),
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Row(
                      children: <Widget>[
                        Icon(
                          Icons.local_fire_department_rounded,
                          size: 14,
                          color: t.warning,
                        ),
                        const SizedBox(width: 5),
                        Text(
                          'HABIT',
                          style: TextStyle(
                            fontSize: 10,
                            fontWeight: FontWeight.w700,
                            color: t.textMuted,
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 4),
                    Text(
                      habits.isEmpty
                          ? 'Belum ada habit'
                          : '$habitDone / ${habits.length} selesai',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: AwakenTheme.tabular(
                        const TextStyle(
                          fontSize: 12,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ],
        ),
        const Spacer(),
        Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
          decoration: BoxDecoration(
            color: t.surfaceSubtle,
            borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
            border: Border.all(color: t.border),
          ),
          child: Row(
            children: <Widget>[
              Icon(Icons.keyboard_rounded, size: 14, color: t.textMuted),
              const SizedBox(width: 6),
              Expanded(
                child: Text(
                  'Enter 2× Matikan Alarm · Ctrl+Alt+I/W/S/N (nonaktif saat Fullscreen/Office)',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(fontSize: 10.5, color: t.textMuted),
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }
}

class _IslandNotificationsTab extends ConsumerWidget {
  const _IslandNotificationsTab();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final t = context.tokens;
    final state = ref.watch(desktopIslandControllerProvider);
    final controller = ref.read(desktopIslandControllerProvider.notifier);

    if (state.notifications.isEmpty) {
      return Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            Icon(
              Icons.notifications_none_rounded,
              size: 28,
              color: t.textMuted,
            ),
            const SizedBox(height: 6),
            Text(
              'Belum ada notifikasi atau pengingat',
              style: Theme.of(context).textTheme.bodySmall,
            ),
          ],
        ),
      );
    }

    return Column(
      children: <Widget>[
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: <Widget>[
            Text(
              '${state.notifications.length} riwayat terbaru',
              style: TextStyle(
                fontSize: 11,
                fontWeight: FontWeight.w600,
                color: t.textMuted,
              ),
            ),
            TextButton(
              onPressed: controller.clearAllNotifications,
              style: TextButton.styleFrom(
                minimumSize: const Size(0, 28),
                visualDensity: VisualDensity.compact,
              ),
              child: const Text('Bersihkan'),
            ),
          ],
        ),
        Expanded(
          child: ListView.separated(
            itemCount: state.notifications.length,
            separatorBuilder: (_, _) => const SizedBox(height: 6),
            itemBuilder: (context, index) {
              final item = state.notifications[index];
              final color = switch (item.kind) {
                IslandAlertKind.alarmRinging => t.danger,
                IslandAlertKind.syncActivity => t.accent,
                IslandAlertKind.reminder => t.warning,
                IslandAlertKind.notification => t.primary,
              };
              final icon = switch (item.kind) {
                IslandAlertKind.alarmRinging => Icons.alarm_on_rounded,
                IslandAlertKind.syncActivity => Icons.sync_rounded,
                IslandAlertKind.reminder => Icons.schedule_rounded,
                IslandAlertKind.notification => Icons.notifications_rounded,
              };

              return Container(
                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
                decoration: BoxDecoration(
                  color: t.surfaceSubtle,
                  borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
                  border: Border.all(color: t.border),
                ),
                child: Row(
                  children: <Widget>[
                    Icon(icon, size: 16, color: color),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          Text(
                            item.title,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(
                              fontSize: 12,
                              fontWeight: FontWeight.w700,
                            ),
                          ),
                          Text(
                            item.subtitle,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 11,
                              color: t.textSecondary,
                            ),
                          ),
                        ],
                      ),
                    ),
                    IconButton(
                      tooltip: 'Hapus',
                      visualDensity: VisualDensity.compact,
                      onPressed: () => controller.dismissNotification(item.id),
                      icon: const Icon(Icons.close_rounded, size: 15),
                    ),
                  ],
                ),
              );
            },
          ),
        ),
      ],
    );
  }
}

class _IslandSyncTab extends ConsumerWidget {
  const _IslandSyncTab();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final t = context.tokens;
    final state = ref.watch(desktopIslandControllerProvider);
    final controller = ref.read(desktopIslandControllerProvider.notifier);
    final hostActive = ref.watch(syncHostActiveProvider);
    final wsPeerId = ref.watch(connectedWsPeerIdProvider);
    final devices = ref.watch(pairedDevicesProvider).valueOrNull ??
        const <PairedDeviceModel>[];

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
          decoration: BoxDecoration(
            color: t.surfaceSubtle,
            borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
            border: Border.all(color: t.border),
          ),
          child: Row(
            children: <Widget>[
              Icon(
                hostActive
                    ? Icons.wifi_tethering_rounded
                    : Icons.wifi_tethering_off_rounded,
                size: 16,
                color: hostActive ? t.accent : t.textMuted,
              ),
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  hostActive ? 'Mode Sync Host Aktif' : 'Mode Sync Host Nonaktif',
                  style: const TextStyle(
                    fontSize: 12,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ),
              Switch(
                value: hostActive,
                onChanged: (_) => controller.toggleLanHost(),
              ),
            ],
          ),
        ),
        const SizedBox(height: 8),
        Expanded(
          child: devices.isEmpty
              ? Center(
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      Text(
                        'Belum ada perangkat terpasang',
                        style: Theme.of(context).textTheme.bodySmall,
                      ),
                      const SizedBox(height: 6),
                      FilledButton.tonalIcon(
                        onPressed: () =>
                            controller.enterFullWindowMode(route: '/sync'),
                        icon: const Icon(Icons.qr_code_2_rounded, size: 16),
                        label: const Text('Buka Pairing QR'),
                      ),
                    ],
                  ),
                )
              : ListView.separated(
                  itemCount: devices.length,
                  separatorBuilder: (_, _) => const SizedBox(height: 6),
                  itemBuilder: (context, index) {
                    final peer = devices[index];
                    final wsConnected = wsPeerId == peer.deviceId;
                    return Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 10,
                        vertical: 6,
                      ),
                      decoration: BoxDecoration(
                        color: t.surfaceSubtle,
                        borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
                        border: Border.all(color: t.border),
                      ),
                      child: Row(
                        children: <Widget>[
                          Icon(
                            peer.platform == 'android'
                                ? Icons.smartphone_rounded
                                : Icons.computer_rounded,
                            size: 16,
                            color: t.primary,
                          ),
                          const SizedBox(width: 8),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: <Widget>[
                                Text(
                                  peer.deviceName,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: const TextStyle(
                                    fontSize: 12,
                                    fontWeight: FontWeight.w700,
                                  ),
                                ),
                                Text(
                                  wsConnected
                                      ? 'Live WS terhubung'
                                      : '${peer.lastIp ?? '-'}:${peer.lastPort}',
                                  style: TextStyle(
                                    fontSize: 10.5,
                                    color: wsConnected ? t.accent : t.textMuted,
                                  ),
                                ),
                              ],
                            ),
                          ),
                          IconButton(
                            tooltip:
                                wsConnected ? 'Putus Live WS' : 'Hubungkan WS',
                            visualDensity: VisualDensity.compact,
                            onPressed: () => controller.togglePeerWebSocket(
                              peer,
                              !wsConnected,
                            ),
                            icon: Icon(
                              wsConnected
                                  ? Icons.bolt_rounded
                                  : Icons.bolt_outlined,
                              size: 17,
                              color: wsConnected ? t.accent : t.textMuted,
                            ),
                          ),
                          FilledButton.tonal(
                            onPressed: state.isSyncing
                                ? null
                                : () => controller.syncAllPairedDevices(
                                      specificPeer: peer,
                                    ),
                            style: FilledButton.styleFrom(
                              minimumSize: const Size(0, 30),
                              padding: const EdgeInsets.symmetric(
                                horizontal: 10,
                              ),
                              visualDensity: VisualDensity.compact,
                            ),
                            child: Text(
                              state.isSyncing ? '...' : 'Sync',
                              style: const TextStyle(fontSize: 11.5),
                            ),
                          ),
                        ],
                      ),
                    );
                  },
                ),
        ),
        const SizedBox(height: 6),
        Row(
          children: <Widget>[
            Expanded(
              child: OutlinedButton.icon(
                onPressed: () => controller.enterFullWindowMode(route: '/sync'),
                style: OutlinedButton.styleFrom(
                  minimumSize: const Size(0, 34),
                  visualDensity: VisualDensity.compact,
                ),
                icon: const Icon(Icons.qr_code_scanner_rounded, size: 15),
                label: const Text('Pairing / Detail'),
              ),
            ),
            if (devices.isNotEmpty) ...<Widget>[
              const SizedBox(width: 8),
              Expanded(
                child: FilledButton.icon(
                  onPressed: state.isSyncing
                      ? null
                      : () => controller.syncAllPairedDevices(),
                  style: FilledButton.styleFrom(
                    minimumSize: const Size(0, 34),
                    visualDensity: VisualDensity.compact,
                  ),
                  icon: const Icon(Icons.sync_rounded, size: 15),
                  label: const Text('Sync Semua'),
                ),
              ),
            ],
          ],
        ),
      ],
    );
  }
}

class _RollingClockText extends StatelessWidget {
  final DateTime now;
  final bool showSeconds;
  final TextStyle style;

  const _RollingClockText({
    required this.now,
    required this.showSeconds,
    required this.style,
  });

  @override
  Widget build(BuildContext context) {
    final hh = now.hour.toString().padLeft(2, '0');
    final mm = now.minute.toString().padLeft(2, '0');
    final ss = now.second.toString().padLeft(2, '0');
    final colonVisible = now.second.isEven;

    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        _AnimatedDigitGroup(value: hh, style: style),
        AnimatedOpacity(
          duration: const Duration(milliseconds: 220),
          opacity: colonVisible ? 1.0 : 0.38,
          child: Text(':', style: style),
        ),
        _AnimatedDigitGroup(value: mm, style: style),
        if (showSeconds) ...<Widget>[
          AnimatedOpacity(
            duration: const Duration(milliseconds: 220),
            opacity: colonVisible ? 1.0 : 0.38,
            child: Text(':', style: style),
          ),
          _AnimatedDigitGroup(value: ss, style: style),
        ],
      ],
    );
  }
}

class _AnimatedDigitGroup extends StatelessWidget {
  final String value;
  final TextStyle style;

  const _AnimatedDigitGroup({
    required this.value,
    required this.style,
  });

  @override
  Widget build(BuildContext context) {
    final reducedMotion = MediaQuery.disableAnimationsOf(context);
    if (reducedMotion) {
      return Text(value, style: style);
    }

    return AnimatedSwitcher(
      duration: const Duration(milliseconds: 200),
      switchInCurve: Curves.easeOutCubic,
      switchOutCurve: Curves.easeInCubic,
      transitionBuilder: (child, anim) {
        return FadeTransition(
          opacity: anim,
          child: SlideTransition(
            position: Tween<Offset>(
              begin: const Offset(0, 0.28),
              end: Offset.zero,
            ).animate(anim),
            child: child,
          ),
        );
      },
      child: Text(
        value,
        key: ValueKey<String>(value),
        style: style,
      ),
    );
  }
}

class _StatusOrb extends StatelessWidget {
  final Color color;
  final Animation<double> animation;
  final bool pulse;

  const _StatusOrb({
    required this.color,
    required this.animation,
    required this.pulse,
  });

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: AnimatedBuilder(
        animation: animation,
        builder: (context, _) {
          final wave =
              pulse ? 0.5 + 0.5 * math.sin(animation.value * 2 * math.pi) : 0.0;
          return Container(
            width: 10,
            height: 10,
            decoration: BoxDecoration(
              color: color,
              shape: BoxShape.circle,
              boxShadow: <BoxShadow>[
                BoxShadow(
                  color: color.withValues(alpha: 0.35 + wave * 0.35),
                  blurRadius: 6 + wave * 6,
                  spreadRadius: wave * 2,
                ),
              ],
            ),
          );
        },
      ),
    );
  }
}

class _AudioPulseVisualizer extends StatelessWidget {
  final Color color;
  final Animation<double> animation;

  const _AudioPulseVisualizer({
    required this.color,
    required this.animation,
  });

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: animation,
      builder: (context, _) {
        return SizedBox(
          width: 34,
          height: 32,
          child: Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            crossAxisAlignment: CrossAxisAlignment.center,
            children: List<Widget>.generate(5, (index) {
              final phase = (animation.value * 2 * math.pi) + (index * 0.85);
              final factor = 0.32 + 0.68 * (0.5 + 0.5 * math.sin(phase));
              return Container(
                width: 4.5,
                height: 28 * factor,
                decoration: BoxDecoration(
                  color: color,
                  borderRadius: BorderRadius.circular(999),
                ),
              );
            }),
          ),
        );
      },
    );
  }
}

class _LuminousBorderPainter extends CustomPainter {
  final double radius;
  final Color baseBorderColor;
  final Color sweepColor;
  final double progress;
  final bool luminousActive;

  const _LuminousBorderPainter({
    required this.radius,
    required this.baseBorderColor,
    required this.sweepColor,
    required this.progress,
    required this.luminousActive,
  });

  @override
  void paint(Canvas canvas, Size size) {
    final rect = Offset.zero & size;
    final rrect = RRect.fromRectAndRadius(
      rect.deflate(0.75),
      Radius.circular(math.max(0, radius - 0.75)),
    );

    final basePaint = Paint()
      ..color = baseBorderColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.25;
    canvas.drawRRect(rrect, basePaint);

    if (!luminousActive) return;

    final shader = SweepGradient(
      center: Alignment.center,
      startAngle: 0,
      endAngle: 2 * math.pi,
      transform: GradientRotation(progress * 2 * math.pi),
      colors: <Color>[
        Colors.transparent,
        sweepColor.withValues(alpha: 0.9),
        Colors.transparent,
        sweepColor.withValues(alpha: 0.45),
        Colors.transparent,
      ],
      stops: const <double>[0.0, 0.16, 0.34, 0.68, 1.0],
    ).createShader(rect);

    final sweepPaint = Paint()
      ..shader = shader
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.8;
    canvas.drawRRect(rrect, sweepPaint);
  }

  @override
  bool shouldRepaint(covariant _LuminousBorderPainter oldDelegate) {
    return oldDelegate.radius != radius ||
        oldDelegate.baseBorderColor != baseBorderColor ||
        oldDelegate.sweepColor != sweepColor ||
        oldDelegate.progress != progress ||
        oldDelegate.luminousActive != luminousActive;
  }
}

class _NearestAlarmMatch {
  final AlarmModel alarm;
  final DateTime triggerAt;

  const _NearestAlarmMatch(this.alarm, this.triggerAt);
}

_NearestAlarmMatch? _findNearestAlarm(
  WidgetRef ref,
  List<AlarmModel> alarms,
  DateTime now,
) {
  final quiet = ref.watch(quietHoursProvider).valueOrNull;
  _NearestAlarmMatch? best;
  for (final alarm in alarms) {
    if (!alarm.enabled) continue;
    final next = AlarmScheduler.computeNextTrigger(
      alarm,
      now,
      quietHours: quiet,
    );
    if (next != null && (best == null || next.isBefore(best.triggerAt))) {
      best = _NearestAlarmMatch(alarm, next);
    }
  }
  return best;
}

ScheduleItemModel? _findNextScheduleToday(
  List<ScheduleItemModel> items,
  DateTime now,
) {
  final todayItems = items.where((item) => item.dayOfWeek == now.weekday).toList()
    ..sort((a, b) => a.startTime.compareTo(b.startTime));
  final nowMinutes = now.hour * 60 + now.minute;
  for (final item in todayItems) {
    if (!DateTimeUtils.isValidTimeHhmm(item.startTime)) continue;
    final parts = item.startTime.split(':');
    final startMin = int.parse(parts[0]) * 60 + int.parse(parts[1]);
    if (startMin >= nowMinutes) {
      return item;
    }
  }
  return null;
}

String _shortDateLabel(DateTime dt) {
  const days = <String>['Sen', 'Sel', 'Rab', 'Kam', 'Jum', 'Sab', 'Min'];
  const months = <String>[
    'Jan',
    'Feb',
    'Mar',
    'Apr',
    'Mei',
    'Jun',
    'Jul',
    'Agu',
    'Sep',
    'Okt',
    'Nov',
    'Des',
  ];
  return '${days[dt.weekday - 1]}, ${dt.day} ${months[dt.month - 1]}';
}

String _formatCountdown(Duration diff) {
  if (diff.isNegative) return 'Sebentar lagi';
  final hours = diff.inHours;
  final mins = diff.inMinutes % 60;
  if (hours == 0) return 'Dalam $mins menit';
  return 'Dalam ${hours}j ${mins}m';
}
