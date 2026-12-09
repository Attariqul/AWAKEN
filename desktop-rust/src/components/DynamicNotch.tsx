import React, { useEffect, useMemo, useState } from 'react';
import { AnimatePresence, motion, useReducedMotion } from 'framer-motion';
import {
  AlarmClock,
  Bell,
  BellRing,
  CalendarClock,
  Check,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  Clock,
  Cpu,
  Flame,
  Maximize2,
  Mic,
  MicOff,
  Moon,
  SlidersHorizontal,
  Sparkles,
  Sun,
  Trash2,
  Video,
  VideoOff,
  VolumeX,
  Wallet,
  X,
} from 'lucide-react';
import { api, formatCompactRupiah, formatRelativeTime, weekdayShortId } from '../api';
import {
  AiProviderAccount,
  Alarm,
  AppSnapshot,
  ConsolePage,
  IslandNotificationItem,
  IslandTab,
  MediaPrivacyStatus,
  NotchToastPayload,
  ScheduleItem,
  ThemeMode,
} from '../types';
import { AI_PROVIDER_VISUAL, AiProviderIcon } from './AiProviderIcon';
import { ErrorBoundary } from './ErrorBoundary';

export const NOTCH_CANVAS_WIDTH = 620;

interface DynamicNotchProps {
  snapshot: AppSnapshot | null;
  notifications: IslandNotificationItem[];
  mediaPrivacy: MediaPrivacyStatus;
  activeAlarm: Alarm | null;
  activeToast: NotchToastPayload | null;
  toastCount: number;
  toastPosition: number;
  toastPaused: boolean;
  resolvedTheme: 'light' | 'dark';
  themeMode: ThemeMode;
  expanded: boolean;
  activeTab: IslandTab;
  hoveredByWin32: boolean;
  syncing: boolean;
  exiting?: boolean;
  onSetExpanded: (val: boolean) => void;
  onSetTab: (tab: IslandTab) => void;
  onOpenFullConsole: (page?: ConsolePage) => void;
  onCycleTheme: () => void;
  onDismissAlarm: (markHabitDone: boolean) => void;
  onSnoozeAlarm: () => void;
  onDismissToast: () => void;
  onPrevToast: () => void;
  onNextToast: () => void;
  onDismissNotification: (id: string) => void;
  onClearNotifications: () => void;
  onMarkNotificationsRead: () => void;
  onToggleHabitDone: (habitId: string) => void;
  onToggleMicMute: () => void;
}

type NotchState = 'compact' | 'peek' | 'toast' | 'alert' | 'expanded';

const STATE_DIMENSIONS: Record<
  NotchState,
  { width: number; height: number; radiusBottom: number }
> = {
  compact: { width: 272, height: 34, radiusBottom: 16 },
  peek: { width: 382, height: 68, radiusBottom: 22 },
  toast: { width: 424, height: 92, radiusBottom: 24 },
  alert: { width: 434, height: 158, radiusBottom: 26 },
  expanded: { width: 472, height: 368, radiusBottom: 28 },
};

function RollingDigit({ value }: { value: string }) {
  const reduced = useReducedMotion();
  if (reduced) {
    return <span className="inline-block tabular-nums">{value}</span>;
  }
  return (
    <span className="relative inline-flex h-[1.15em] w-[0.62em] items-center justify-center overflow-hidden tabular-nums">
      <AnimatePresence initial={false}>
        <motion.span
          key={value}
          initial={{ y: '80%', opacity: 0 }}
          animate={{ y: '0%', opacity: 1 }}
          exit={{ y: '-80%', opacity: 0 }}
          transition={{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
          className="absolute inset-0 flex items-center justify-center"
        >
          {value}
        </motion.span>
      </AnimatePresence>
    </span>
  );
}

const LiveRollingClock = React.memo(function LiveRollingClock({
  showSeconds,
  className = '',
}: {
  showSeconds?: boolean;
  className?: string;
}) {
  const [tick, setTick] = useState(() => new Date());

  useEffect(() => {
    const id = window.setInterval(() => setTick(new Date()), 1000);
    return () => window.clearInterval(id);
  }, []);

  const hh = String(tick.getHours()).padStart(2, '0');
  const mm = String(tick.getMinutes()).padStart(2, '0');
  const ss = String(tick.getSeconds()).padStart(2, '0');

  return (
    <span className={`inline-flex items-center font-semibold tracking-tight tabular-nums ${className}`}>
      <RollingDigit value={hh[0]} />
      <RollingDigit value={hh[1]} />
      <span className="mx-[1px] opacity-75">:</span>
      <RollingDigit value={mm[0]} />
      <RollingDigit value={mm[1]} />
      {showSeconds && (
        <>
          <span className="mx-[1px] opacity-60">:</span>
          <RollingDigit value={ss[0]} />
          <RollingDigit value={ss[1]} />
        </>
      )}
    </span>
  );
});

function AudioWaveform({ active }: { active: boolean }) {
  const bars = [0.45, 0.9, 0.6, 1.0, 0.72];
  return (
    <div className="flex h-4 items-center gap-[3px]" aria-hidden="true">
      {bars.map((scale, idx) => (
        <motion.span
          key={idx}
          className="w-[3px] rounded-full bg-rose-400"
          animate={
            active
              ? {
                  height: [4, Math.round(14 * scale), 5, Math.round(16 * scale), 4],
                }
              : { height: 4 }
          }
          transition={
            active
              ? {
                  duration: 0.75,
                  repeat: Infinity,
                  delay: idx * 0.1,
                  ease: 'easeInOut',
                }
              : { duration: 0.2 }
          }
        />
      ))}
    </div>
  );
}

function getNextScheduleOrAlarm(snapshot: AppSnapshot | null): {
  label: string;
  time: string;
  kind: 'schedule' | 'alarm' | 'none';
} {
  if (!snapshot) return { label: 'Siap', time: '--:--', kind: 'none' };
  const now = new Date();
  const isoDay = now.getDay() === 0 ? 7 : now.getDay();
  const nowMins = now.getHours() * 60 + now.getMinutes();

  const toMins = (hhmm: string) => {
    const [h, m] = hhmm.split(':').map(Number);
    return (Number.isFinite(h) ? h : 0) * 60 + (Number.isFinite(m) ? m : 0);
  };

  const todaySchedules: ScheduleItem[] = snapshot.schedule_items
    .filter((s) => !s.deleted_at && s.day_of_week === isoDay)
    .filter((s) => toMins(s.start_time) >= nowMins)
    .sort((a, b) => toMins(a.start_time) - toMins(b.start_time));

  const nextSchedule = todaySchedules[0];

  const enabledAlarms = snapshot.alarms
    .filter((a) => !a.deleted_at && a.enabled)
    .map((a) => {
      const m = toMins(a.time_hhmm);
      const diff = m >= nowMins ? m - nowMins : 24 * 60 - nowMins + m;
      return { alarm: a, diff };
    })
    .sort((a, b) => a.diff - b.diff);

  const nextAlarm = enabledAlarms[0]?.alarm;

  if (nextSchedule) {
    const diff = toMins(nextSchedule.start_time) - nowMins;
    if (!nextAlarm || diff <= enabledAlarms[0].diff) {
      return {
        label: nextSchedule.title,
        time: nextSchedule.start_time,
        kind: 'schedule',
      };
    }
  }

  if (nextAlarm) {
    return {
      label: nextAlarm.title,
      time: nextAlarm.time_hhmm,
      kind: 'alarm',
    };
  }

  return { label: 'Tidak ada jadwal', time: 'Santai', kind: 'none' };
}

interface UpcomingTimelineItem {
  id: string;
  kind: 'alarm' | 'schedule';
  title: string;
  timeRange: string;
  meta: string;
  countdownLabel: string;
  isNow: boolean;
  minutesUntil: number;
}

function formatCountdownMinutes(mins: number): string {
  if (mins <= 0) return 'Sekarang';
  if (mins < 60) return `${mins} mnt lagi`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  return m === 0 ? `${h} jam lagi` : `${h}j ${m}m lagi`;
}

function formatAlarmRepeatLabel(alarm: Alarm): string {
  switch (alarm.repeat_rule) {
    case 'daily':
      return 'Setiap Hari';
    case 'weekdays':
      return 'Sen–Jum';
    case 'weekends':
      return 'Sab–Min';
    case 'once':
      return 'Sekali';
    case 'custom': {
      const days = alarm.repeat_config?.weekdays ?? [];
      return days.length > 0 ? days.map(weekdayShortId).join(', ') : 'Kustom';
    }
    default:
      return alarm.repeat_rule;
  }
}

function isAlarmScheduledForIsoDay(alarm: Alarm, isoDay: number): boolean {
  switch (alarm.repeat_rule) {
    case 'weekdays':
      return isoDay >= 1 && isoDay <= 5;
    case 'weekends':
      return isoDay === 6 || isoDay === 7;
    case 'custom': {
      const days = alarm.repeat_config?.weekdays ?? [];
      return days.length === 0 || days.includes(isoDay);
    }
    case 'daily':
    case 'once':
    default:
      return true;
  }
}

function buildUpcomingTimeline(
  snapshot: AppSnapshot | null,
  now: Date,
): UpcomingTimelineItem[] {
  if (!snapshot) return [];
  const isoDay = now.getDay() === 0 ? 7 : now.getDay();
  const tomorrowIsoDay = isoDay === 7 ? 1 : isoDay + 1;
  const nowMins = now.getHours() * 60 + now.getMinutes();

  const toMins = (hhmm: string) => {
    const [h, m] = hhmm.split(':').map(Number);
    return (Number.isFinite(h) ? h : 0) * 60 + (Number.isFinite(m) ? m : 0);
  };

  const habitTitleById = new Map(
    snapshot.habits
      .filter((h) => !h.deleted_at)
      .map((h) => [h.id, h.title]),
  );

  const items: UpcomingTimelineItem[] = [];

  for (const s of snapshot.schedule_items) {
    if (s.deleted_at) continue;
    const startMins = toMins(s.start_time);
    const endMins = toMins(s.end_time);

    if (s.day_of_week === isoDay) {
      const ongoing = startMins <= nowMins && nowMins < endMins;
      if (ongoing || startMins >= nowMins) {
        const minutesUntil = ongoing ? -1 : startMins - nowMins;
        items.push({
          id: `sch-${s.id}`,
          kind: 'schedule',
          title: s.title,
          timeRange: `${s.start_time}–${s.end_time}`,
          meta: [s.location || s.category, s.linked_alarm_id ? 'Ada alarm' : null]
            .filter(Boolean)
            .join(' • '),
          countdownLabel: ongoing ? 'Berlangsung' : formatCountdownMinutes(minutesUntil),
          isNow: ongoing,
          minutesUntil,
        });
      }
    } else if (s.day_of_week === tomorrowIsoDay) {
      const minutesUntil = 24 * 60 - nowMins + startMins;
      items.push({
        id: `sch-${s.id}`,
        kind: 'schedule',
        title: s.title,
        timeRange: `${weekdayShortId(s.day_of_week)} ${s.start_time}–${s.end_time}`,
        meta: s.location || s.category,
        countdownLabel: 'Besok',
        isNow: false,
        minutesUntil,
      });
    }
  }

  for (const a of snapshot.alarms) {
    if (a.deleted_at || !a.enabled) continue;
    const alarmMins = toMins(a.time_hhmm);
    let minutesUntil: number | null = null;
    for (let offset = 0; offset < 7; offset++) {
      const day = ((isoDay - 1 + offset) % 7) + 1;
      if (!isAlarmScheduledForIsoDay(a, day)) continue;
      const diff = offset * 24 * 60 + alarmMins - nowMins;
      if (diff >= 0) {
        minutesUntil = diff;
        break;
      }
    }
    if (minutesUntil === null) continue;

    const linkedHabit = a.linked_habit_id ? habitTitleById.get(a.linked_habit_id) : null;
    items.push({
      id: `alm-${a.id}`,
      kind: 'alarm',
      title: a.title,
      timeRange: a.time_hhmm,
      meta: [formatAlarmRepeatLabel(a), linkedHabit ? `Habit: ${linkedHabit}` : null]
        .filter(Boolean)
        .join(' • '),
      countdownLabel:
        minutesUntil >= 24 * 60
          ? `${Math.floor(minutesUntil / (24 * 60))}h lagi`
          : formatCountdownMinutes(minutesUntil),
      isNow: false,
      minutesUntil,
    });
  }

  items.sort((a, b) => a.minutesUntil - b.minutesUntil);
  return items.slice(0, 12);
}

export const DynamicNotch: React.FC<DynamicNotchProps> = ({
  snapshot,
  notifications,
  mediaPrivacy,
  activeAlarm,
  activeToast,
  toastCount,
  toastPosition,
  toastPaused,
  resolvedTheme,
  themeMode,
  expanded,
  activeTab,
  hoveredByWin32,
  syncing,
  exiting = false,
  onSetExpanded,
  onSetTab,
  onOpenFullConsole,
  onCycleTheme,
  onDismissAlarm,
  onSnoozeAlarm,
  onDismissToast,
  onPrevToast,
  onNextToast,
  onDismissNotification,
  onClearNotifications,
  onMarkNotificationsRead,
  onToggleHabitDone,
  onToggleMicMute,
}) => {
  const [now, setNow] = useState(() => new Date());

  // Perbarui kalkulasi menit jadwal/timeline setiap 20 detik agar komponen utama tidak re-render tiap 1 detik di tengah animasi hover
  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 20000);
    return () => window.clearInterval(id);
  }, []);

  const isHovered = hoveredByWin32;

  const notchState: NotchState = activeAlarm
    ? 'alert'
    : expanded
      ? 'expanded'
      : activeToast
        ? 'toast'
        : isHovered
          ? 'peek'
          : 'compact';

  const dims = STATE_DIMENSIONS[notchState];
  const showDetachedMic =
    (notchState === 'compact' || notchState === 'peek' || notchState === 'toast') &&
    mediaPrivacy.mic_active;
  const showDetachedCamera =
    (notchState === 'compact' || notchState === 'peek' || notchState === 'toast') &&
    mediaPrivacy.camera_active;

  // Sinkronkan bounding box hit-test ke Win32 tracker setelah frame pertama animasi terlukis di GPU
  useEffect(() => {
    const left = Math.max(0, (NOTCH_CANVAS_WIDTH - dims.width) / 2 - 14);
    const detachedCount = (showDetachedMic ? 1 : 0) + (showDetachedCamera ? 1 : 0);
    const extraRight = detachedCount > 0 ? 12 + detachedCount * 42 : 0;
    const width = Math.min(NOTCH_CANVAS_WIDTH - left, dims.width + 28 + extraRight);
    const raf = window.requestAnimationFrame(() => {
      api
        .updateNotchHitRect({
          left,
          top: 0,
          width,
          height: dims.height,
        })
        .catch(() => {});
    });
    return () => window.cancelAnimationFrame(raf);
  }, [dims.width, dims.height, showDetachedMic, showDetachedCamera]);

  useEffect(() => {
    if (expanded && activeTab === 'notifications') {
      onMarkNotificationsRead();
    }
  }, [expanded, activeTab, onMarkNotificationsRead]);

  const hh = String(now.getHours()).padStart(2, '0');
  const mm = String(now.getMinutes()).padStart(2, '0');
  const dateLabel = useMemo(
    () =>
      now.toLocaleDateString('id-ID', {
        weekday: 'short',
        day: 'numeric',
        month: 'short',
      }),
    [now.toDateString()],
  );

  const unreadCount = notifications.filter((n) => !n.is_read).length;
  const nextUp = useMemo(() => getNextScheduleOrAlarm(snapshot), [snapshot, hh, mm]);
  const isDark = resolvedTheme === 'dark';

  const notchSurfaceColor = activeAlarm
    ? isDark
      ? 'rgba(30, 11, 26, 0.84)'
      : 'rgba(255, 240, 244, 0.88)'
    : isDark
      ? 'rgba(11, 18, 34, 0.78)'
      : 'rgba(248, 250, 255, 0.84)';

  const notchBorderColor = activeAlarm
    ? isDark
      ? 'rgba(244, 63, 94, 0.55)'
      : 'rgba(225, 29, 72, 0.45)'
    : isDark
      ? 'rgba(255, 255, 255, 0.16)'
      : 'rgba(255, 255, 255, 0.85)';

  const textPrimary = isDark ? 'text-slate-50' : 'text-slate-900';
  const textMuted = isDark ? 'text-slate-300/80' : 'text-slate-600';
  const cardSurface = isDark
    ? 'bg-white/[0.06] border-white/[0.12] backdrop-blur-md'
    : 'bg-white/65 border-white/80 backdrop-blur-md';
  const accentChipClass = isDark
    ? 'bg-blue-500/20 text-blue-300'
    : 'bg-blue-500/12 text-blue-700';
  const accentTextClass = isDark ? 'text-blue-400' : 'text-blue-600';

  const activeAiIndicator = useMemo(() => {
    const enabledList = (snapshot?.ai_accounts ?? []).filter((item) => item.account.enabled);
    if (enabledList.length === 0) {
      return {
        hasAccount: false,
        isActive: false,
        isError: false,
        isLow: false,
        provider: null as AiProviderAccount['provider'] | null,
        label: 'Belum ada AI aktif',
        pctText: '--%',
      };
    }

    const sorted = [...enabledList].sort((a, b) => {
      const aOk = a.latest?.status === 'ok' ? 1 : 0;
      const bOk = b.latest?.status === 'ok' ? 1 : 0;
      if (aOk !== bOk) return bOk - aOk;

      const aHasPct = typeof a.latest?.remaining_pct === 'number' ? 1 : 0;
      const bHasPct = typeof b.latest?.remaining_pct === 'number' ? 1 : 0;
      if (aHasPct !== bHasPct) return bHasPct - aHasPct;

      const aTime = a.latest?.fetched_at ?? '';
      const bTime = b.latest?.fetched_at ?? '';
      return bTime.localeCompare(aTime);
    });

    const chosen = sorted[0];
    const latest = chosen.latest;
    const isError = latest?.status === 'error';
    const isActive = latest?.status === 'ok';
    const pct = typeof latest?.remaining_pct === 'number' ? latest.remaining_pct : null;
    const isLow = pct !== null && pct <= chosen.account.alert_threshold_pct;
    const pctText = isError ? 'ERR' : pct !== null ? `${Math.round(pct)}%` : '--%';

    return {
      hasAccount: true,
      isActive,
      isError,
      isLow,
      provider: chosen.account.provider,
      label: chosen.account.label,
      pctText,
    };
  }, [snapshot?.ai_accounts]);

  // Habit stats for Overview tab
  const habitsToday = useMemo(() => {
    if (!snapshot) return { done: 0, total: 0, topStreak: 0, firstPending: null as string | null };
    const active = snapshot.habits.filter((h) => !h.deleted_at && !h.is_archived);
    let done = 0;
    let topStreak = 0;
    let firstPending: string | null = null;
    for (const h of active) {
      const report = snapshot.habit_streaks[h.id];
      if (report?.today_status === 'done' || report?.today_status === 'frozen') {
        done += 1;
      } else if (!firstPending) {
        firstPending = h.id;
      }
      if ((report?.current_streak ?? 0) > topStreak) {
        topStreak = report.current_streak;
      }
    }
    return { done, total: active.length, topStreak, firstPending };
  }, [snapshot]);

  const upcomingSchedules = useMemo(() => {
    if (!snapshot) return [];
    const isoDay = now.getDay() === 0 ? 7 : now.getDay();
    return snapshot.schedule_items
      .filter((s) => !s.deleted_at && s.day_of_week === isoDay)
      .sort((a, b) => a.start_time.localeCompare(b.start_time))
      .slice(0, 3);
  }, [snapshot, now.toDateString()]);

  const upcomingTimeline = useMemo(
    () => buildUpcomingTimeline(snapshot, now),
    [snapshot, hh, mm],
  );

  const pendingHabitsToday = useMemo(() => {
    if (!snapshot) return [];
    return snapshot.habits.filter((h) => {
      if (h.deleted_at || h.is_archived) return false;
      const st = snapshot.habit_streaks[h.id]?.today_status;
      return st !== 'done' && st !== 'frozen';
    });
  }, [snapshot]);

  return (
    <div
      className="pointer-events-none fixed inset-x-0 top-0 flex justify-center select-none"
      style={{ zIndex: 50 }}
    >
      <motion.div
        initial={{ opacity: 0, y: -12, scale: 0.94 }}
        animate={
          exiting
            ? { opacity: 0, y: -10, scale: 0.93 }
            : { opacity: 1, y: 0, scale: 1 }
        }
        transition={{ type: 'spring', stiffness: 450, damping: 32, mass: 0.72 }}
        className="gpu-smooth pointer-events-auto relative flex items-start justify-center"
      >
        {/* Left MacBook Concave Shoulder Ear — menyatu persis ke tepi atas y=0 */}
        <svg
          width="14"
          height="14"
          viewBox="0 0 14 14"
          className="shrink-0"
          style={{ marginRight: '-1px' }}
          aria-hidden="true"
        >
          <path d="M 0 0 L 14 0 L 14 14 A 14 14 0 0 0 0 0 Z" fill={notchSurfaceColor} />
        </svg>

        {/* Main Liquid MacBook Concave Notch Body — CSS deterministik di compositor agar bebas jitter saat unfocused */}
        <div
          style={{
            width: dims.width,
            height: dims.height,
            borderBottomLeftRadius: dims.radiusBottom,
            borderBottomRightRadius: dims.radiusBottom,
            backgroundColor: notchSurfaceColor,
            backdropFilter: 'blur(16px) saturate(160%)',
            WebkitBackdropFilter: 'blur(16px) saturate(160%)',
            borderLeft: `1px solid ${notchBorderColor}`,
            borderRight: `1px solid ${notchBorderColor}`,
            borderBottom: `1px solid ${notchBorderColor}`,
            borderTop: 'none',
            boxShadow: activeAlarm
              ? 'inset 0 1px 0 rgba(255,255,255,0.16), 0 14px 36px rgba(244, 63, 94, 0.34)'
              : isDark
                ? 'inset 0 -1px 0 rgba(255, 255, 255, 0.08), 0 12px 32px var(--notch-shadow)'
                : 'inset 0 -1px 0 rgba(255, 255, 255, 0.9), 0 12px 32px var(--notch-shadow)',
          }}
          className={`notch-shell-morph ${
            notchState === 'compact' ? 'notch-shell-collapse' : 'notch-shell-expand'
          } relative flex flex-col overflow-hidden ${textPrimary}`}
          onClick={() => {
            if (notchState === 'toast') {
              onDismissToast();
              onSetTab('notifications');
              onSetExpanded(true);
            } else if (!expanded && !activeAlarm) {
              onSetExpanded(true);
            }
          }}
        >
          {/* Luminous animated edge aura saat alert atau sync (progress bar toast dirender di dalam state toast) */}
          {(activeAlarm || syncing) && (
            <div
              className="pointer-events-none absolute inset-x-0 bottom-0 h-[2px]"
              style={{
                background: activeAlarm
                  ? 'linear-gradient(90deg, transparent, #f43f5e, #fb923c, transparent)'
                  : 'linear-gradient(90deg, transparent, #3b82f6, #06b6d4, transparent)',
              }}
            />
          )}

          <AnimatePresence initial={false}>
            {/* STATE 1: COMPACT */}
            {notchState === 'compact' && (
              <motion.div
                key="state-compact"
                initial={{ opacity: 0, scale: 0.96 }}
                animate={{ opacity: 1, scale: 1 }}
                exit={{ opacity: 0, scale: 0.96, transition: { duration: 0.11, ease: 'easeOut' } }}
                transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
                style={{
                  width: STATE_DIMENSIONS.compact.width,
                  height: STATE_DIMENSIONS.compact.height,
                  left: '50%',
                  marginLeft: -STATE_DIMENSIONS.compact.width / 2,
                }}
                className="absolute top-0 grid cursor-pointer grid-cols-[1fr_auto_1fr] items-center gap-1.5 px-3 text-xs will-change-[transform,opacity]"
              >
                <div className="flex items-center gap-2 justify-self-start">
                  <span
                    className={`h-2 w-2 rounded-full ${
                      snapshot?.connected_ws_peer_id
                        ? 'bg-emerald-400 shadow-[0_0_8px_#10b981]'
                        : 'bg-blue-400 shadow-[0_0_8px_#3b82f6]'
                    }`}
                  />
                  <LiveRollingClock className="text-[13px]" />
                </div>

                {/* Tengah Notch: Ikon AI aktif (+ glow halus) + persentase sisa token */}
                {(() => {
                  const visual = activeAiIndicator.provider
                    ? AI_PROVIDER_VISUAL[activeAiIndicator.provider]
                    : null;
                  const glowColor = activeAiIndicator.isLow
                    ? 'rgba(251, 191, 36, 0.85)'
                    : visual?.glowRgba ?? 'rgba(96, 165, 250, 0.8)';
                  const iconColor = activeAiIndicator.isError
                    ? 'text-rose-400'
                    : activeAiIndicator.isActive
                      ? activeAiIndicator.isLow
                        ? 'text-amber-300'
                        : visual?.colorClass ?? 'text-blue-400'
                      : isDark
                        ? 'text-slate-400/75'
                        : 'text-slate-500/80';

                  return (
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onOpenFullConsole('ai_tokens');
                      }}
                      title={`${activeAiIndicator.label} • Sisa kuota: ${activeAiIndicator.pctText} (klik untuk buka AI Token)`}
                      className={`justify-self-center inline-flex items-center gap-1 rounded-full px-1.5 py-0.5 transition ${
                        isDark ? 'hover:bg-white/10' : 'hover:bg-slate-900/[0.06]'
                      }`}
                    >
                      <span className="relative flex h-4 w-4 items-center justify-center">
                        {activeAiIndicator.isActive && (
                          <span
                            aria-hidden="true"
                            className="ai-glow-aura pointer-events-none absolute -inset-1 rounded-full blur-[5px]"
                            style={{ backgroundColor: glowColor }}
                          />
                        )}
                        <span
                          className={`relative z-10 flex items-center justify-center ${iconColor}`}
                          style={
                            activeAiIndicator.isActive
                              ? {
                                  filter: `drop-shadow(0 0 5px ${glowColor}) drop-shadow(0 0 2px ${glowColor})`,
                                }
                              : undefined
                          }
                        >
                          <AiProviderIcon
                            provider={activeAiIndicator.provider}
                            className="h-3.5 w-3.5"
                          />
                        </span>
                      </span>
                      <span
                        className={`text-[11px] font-semibold leading-none tabular-nums ${
                          activeAiIndicator.isError
                            ? 'text-rose-400'
                            : activeAiIndicator.isLow
                              ? 'text-amber-400'
                              : activeAiIndicator.isActive
                                ? isDark
                                  ? 'text-slate-100'
                                  : 'text-slate-800'
                                : textMuted
                        }`}
                      >
                        {activeAiIndicator.pctText}
                      </span>
                    </button>
                  );
                })()}

                <div className="flex items-center gap-1.5 justify-self-end">
                  {unreadCount > 0 && (
                    <span className="inline-flex items-center gap-1 rounded-full bg-rose-500/20 px-1.5 py-[1px] text-[10px] font-semibold text-rose-400 tabular-nums">
                      <Bell className="h-2.5 w-2.5" />
                      {unreadCount}
                    </span>
                  )}
                  <span className={`flex items-center gap-1 text-[11px] font-medium tabular-nums ${textMuted}`}>
                    <Clock className="h-3 w-3 opacity-80" />
                    {nextUp.time}
                  </span>
                </div>
              </motion.div>
            )}

            {/* STATE 2: PEEK (Hover) */}
            {notchState === 'peek' && (
              <motion.div
                key="state-peek"
                initial={{ opacity: 0, scale: 0.96, y: -2 }}
                animate={{ opacity: 1, scale: 1, y: 0 }}
                exit={{ opacity: 0, scale: 0.96, y: -2, transition: { duration: 0.11, ease: 'easeOut' } }}
                transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
                style={{
                  width: STATE_DIMENSIONS.peek.width,
                  height: STATE_DIMENSIONS.peek.height,
                  left: '50%',
                  marginLeft: -STATE_DIMENSIONS.peek.width / 2,
                }}
                className="absolute top-0 flex cursor-pointer items-center justify-between gap-2 px-4 py-2 will-change-[transform,opacity]"
              >
                <div className="flex min-w-0 items-center gap-3">
                  <div className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-xl ${accentChipClass}`}>
                    <Sparkles className="h-4 w-4" />
                  </div>
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <LiveRollingClock showSeconds className="text-sm" />
                      <span className={`text-[11px] ${textMuted}`}>{dateLabel}</span>
                    </div>
                    <p className={`truncate text-[11px] ${textMuted}`}>
                      Berikutnya: <span className={`font-medium ${textPrimary}`}>{nextUp.label}</span> ({nextUp.time})
                    </p>
                  </div>
                </div>

                <div className="flex shrink-0 items-center gap-1.5">
                  {unreadCount > 0 && (
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onSetTab('notifications');
                        onSetExpanded(true);
                      }}
                      className="inline-flex h-7 items-center gap-1 rounded-lg bg-rose-500/15 px-2 text-[11px] font-semibold text-rose-400 transition hover:bg-rose-500/25"
                      title="Lihat Notifikasi"
                    >
                      <Bell className="h-3 w-3" />
                      {unreadCount}
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      onOpenFullConsole();
                    }}
                    className={`inline-flex h-7 w-7 items-center justify-center rounded-lg transition ${
                      isDark
                        ? 'bg-blue-500/20 text-blue-300 hover:bg-blue-500/30'
                        : 'bg-blue-500/12 text-blue-700 hover:bg-blue-500/20'
                    }`}
                    title="Buka Jendela Penuh (Ctrl+Alt+W)"
                  >
                    <Maximize2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              </motion.div>
            )}

            {/* STATE 2B: AUTO-PEEK TOAST (Notifikasi Aplikasi Terpilih + Navigasi Cepat & Antrean) */}
            {notchState === 'toast' && activeToast && (
              <motion.div
                key={`state-toast-${activeToast.id}`}
                initial={{ opacity: 0, scale: 0.96, y: -3 }}
                animate={{ opacity: 1, scale: 1, y: 0 }}
                exit={{ opacity: 0, scale: 0.96, y: -3, transition: { duration: 0.12, ease: 'easeOut' } }}
                transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
                style={{
                  width: STATE_DIMENSIONS.toast.width,
                  height: STATE_DIMENSIONS.toast.height,
                  left: '50%',
                  marginLeft: -STATE_DIMENSIONS.toast.width / 2,
                }}
                className="absolute top-0 flex cursor-pointer flex-col justify-between px-3.5 pt-2 pb-2 will-change-[transform,opacity]"
              >
                <div className="flex items-center justify-between gap-2.5">
                  <div className="flex min-w-0 flex-1 items-center gap-2.5">
                    <div className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-xl shadow-[inset_0_1px_0_rgba(255,255,255,0.18)] ${accentChipClass}`}>
                      <BellRing className="h-4 w-4" />
                    </div>
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5">
                        <span className={`max-w-[110px] truncate rounded-md px-1.5 py-[1px] text-[10px] font-bold ${accentChipClass}`}>
                          {activeToast.app_name}
                        </span>
                        <span className="truncate text-xs font-bold">{activeToast.title}</span>
                      </div>
                      <p className={`mt-0.5 truncate text-[11px] ${textMuted}`}>
                        {activeToast.body}
                      </p>
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-1">
                    {toastCount > 1 && (
                      <div
                        className={`flex items-center rounded-lg border px-1 py-0.5 ${
                          isDark
                            ? 'border-white/10 bg-white/[0.06]'
                            : 'border-slate-300/70 bg-white/70'
                        }`}
                        onClick={(e) => e.stopPropagation()}
                      >
                        <button
                          type="button"
                          aria-label="Notifikasi sebelumnya"
                          onClick={(e) => {
                            e.stopPropagation();
                            onPrevToast();
                          }}
                          className={`inline-flex h-5 w-5 items-center justify-center rounded text-[var(--text-secondary)] ${
                            isDark ? 'hover:bg-white/10 hover:text-white' : 'hover:bg-slate-900/10 hover:text-slate-900'
                          }`}
                          title="Notifikasi sebelumnya"
                        >
                          <ChevronLeft className="h-3 w-3" />
                        </button>
                        <span className={`px-1 text-[10px] font-semibold tabular-nums ${textMuted}`}>
                          {toastPosition}/{toastCount}
                        </span>
                        <button
                          type="button"
                          aria-label="Notifikasi berikutnya"
                          onClick={(e) => {
                            e.stopPropagation();
                            onNextToast();
                          }}
                          className={`inline-flex h-5 w-5 items-center justify-center rounded text-[var(--text-secondary)] ${
                            isDark ? 'hover:bg-white/10 hover:text-white' : 'hover:bg-slate-900/10 hover:text-slate-900'
                          }`}
                          title="Notifikasi berikutnya"
                        >
                          <ChevronRight className="h-3 w-3" />
                        </button>
                      </div>
                    )}

                    <button
                      type="button"
                      aria-label="Tutup popup notifikasi"
                      onClick={(e) => {
                        e.stopPropagation();
                        onDismissToast();
                      }}
                      className={`inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-lg transition ${
                        isDark
                          ? 'text-slate-400 hover:bg-white/10 hover:text-slate-200'
                          : 'text-slate-500 hover:bg-slate-900/10 hover:text-slate-800'
                      }`}
                      title="Tutup Auto-Peek"
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>

                {/* Bilah Navigasi Cepat Pop-Out */}
                <div className="flex items-center justify-between gap-1.5">
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onDismissToast();
                        onSetTab('notifications');
                        onSetExpanded(true);
                      }}
                      className={`inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[10px] font-semibold transition ${
                        isDark
                          ? 'bg-blue-500/25 text-blue-200 hover:bg-blue-500/35'
                          : 'bg-blue-500/15 text-blue-700 hover:bg-blue-500/25'
                      }`}
                      title="Buka tab Notifikasi di Notch"
                    >
                      <Bell className="h-2.5 w-2.5" />
                      Notifikasi
                    </button>
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onDismissToast();
                        onSetTab('overview');
                        onSetExpanded(true);
                      }}
                      className={`inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[10px] font-medium transition ${
                        isDark
                          ? 'bg-white/[0.08] text-slate-200 hover:bg-white/[0.14]'
                          : 'bg-slate-900/[0.06] text-slate-700 hover:bg-slate-900/[0.12]'
                      }`}
                      title="Buka tab Ikhtisar di Notch"
                    >
                      <Sparkles className="h-2.5 w-2.5" />
                      Ikhtisar
                    </button>
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onDismissToast();
                        onSetTab('upcoming');
                        onSetExpanded(true);
                      }}
                      className={`inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[10px] font-medium transition ${
                        isDark
                          ? 'bg-white/[0.08] text-slate-200 hover:bg-white/[0.14]'
                          : 'bg-slate-900/[0.06] text-slate-700 hover:bg-slate-900/[0.12]'
                      }`}
                      title="Buka tab Mendatang di Notch"
                    >
                      <CalendarClock className="h-2.5 w-2.5" />
                      Mendatang
                    </button>
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onDismissToast();
                        onOpenFullConsole('notifications');
                      }}
                      className={`inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[10px] font-medium transition ${
                        isDark
                          ? 'bg-white/[0.08] text-slate-200 hover:bg-white/[0.14]'
                          : 'bg-slate-900/[0.06] text-slate-700 hover:bg-slate-900/[0.12]'
                      }`}
                      title="Buka Filter Notifikasi di Console Penuh"
                    >
                      <SlidersHorizontal className="h-2.5 w-2.5" />
                      Filter
                    </button>
                  </div>

                  {toastPaused && (
                    <span className="rounded bg-amber-500/15 px-1.5 py-[1px] text-[9px] font-semibold text-amber-400">
                      Dijeda
                    </span>
                  )}
                </div>

                {/* Bilah progres GPU 5 detik (otomatis pause saat hover) */}
                <div
                  key={activeToast.id}
                  className="notch-toast-progress pointer-events-none absolute inset-x-0 bottom-0 h-[2px]"
                  style={{
                    background: 'linear-gradient(90deg, #3b82f6, #06b6d4)',
                    animationPlayState: toastPaused ? 'paused' : 'running',
                  }}
                />
              </motion.div>
            )}

            {/* STATE 3: ALERT AUTO-EXPAND (Alarm Berbunyi) */}
            {notchState === 'alert' && activeAlarm && (
              <motion.div
                key="state-alert"
                initial={{ opacity: 0, scale: 0.97 }}
                animate={{ opacity: 1, scale: 1 }}
                exit={{ opacity: 0, scale: 0.97, transition: { duration: 0.12 } }}
                transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
                style={{
                  width: STATE_DIMENSIONS.alert.width,
                  height: STATE_DIMENSIONS.alert.height,
                  left: '50%',
                  marginLeft: -STATE_DIMENSIONS.alert.width / 2,
                }}
                className="absolute top-0 flex flex-col justify-between p-4 will-change-[transform,opacity]"
              >
              <div className="flex items-start justify-between gap-3">
                <div className="flex min-w-0 items-center gap-3">
                  <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-rose-500/20 text-rose-400">
                    <AlarmClock className="h-5 w-5 animate-pulse" />
                  </div>
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="rounded-md bg-rose-500/20 px-1.5 py-0.5 text-[10px] font-bold uppercase tracking-wider text-rose-400">
                        Alarm Berbunyi
                      </span>
                      <span className={`text-xs font-semibold tabular-nums ${textMuted}`}>
                        {activeAlarm.time_hhmm}
                      </span>
                    </div>
                    <h3 className="truncate text-sm font-bold">{activeAlarm.title}</h3>
                  </div>
                </div>
                <AudioWaveform active />
              </div>

              <p className={`text-[11px] ${textMuted}`}>
                Tekan <kbd className="rounded border border-current/25 px-1 py-0.5 text-[10px] font-semibold">Ctrl + +</kbd> di mana saja untuk mematikan cepat, atau <kbd className="rounded border border-current/25 px-1 py-0.5 text-[10px] font-semibold">Ctrl+Alt+Z</kbd> untuk tunda.
              </p>

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => onDismissAlarm(false)}
                  className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-xl bg-rose-600 px-3 py-2 text-xs font-semibold text-white transition hover:bg-rose-500"
                >
                  <VolumeX className="h-3.5 w-3.5" />
                  Matikan
                </button>
                {activeAlarm.linked_habit_id && (
                  <button
                    type="button"
                    onClick={() => onDismissAlarm(true)}
                    className="inline-flex items-center justify-center gap-1.5 rounded-xl bg-emerald-600 px-3 py-2 text-xs font-semibold text-white transition hover:bg-emerald-500"
                    title="Matikan alarm dan tandai habit terkait selesai"
                  >
                    <Check className="h-3.5 w-3.5" />
                    + Habit
                  </button>
                )}
                <button
                  type="button"
                  onClick={onSnoozeAlarm}
                  className={`inline-flex items-center justify-center gap-1.5 rounded-xl border px-3 py-2 text-xs font-semibold transition ${
                    isDark
                      ? 'border-slate-700 bg-slate-800 text-slate-200 hover:bg-slate-700'
                      : 'border-slate-300 bg-white text-slate-700 hover:bg-slate-100'
                  }`}
                >
                  <Clock className="h-3.5 w-3.5" />
                  Tunda {activeAlarm.snooze_min}m
                </button>
              </div>
              </motion.div>
            )}

            {/* STATE 4: EXPANDED 3-TAB HUB */}
            {notchState === 'expanded' && (
              <motion.div
                key="state-expanded"
                initial={{ opacity: 0, scale: 0.97, y: -4 }}
                animate={{ opacity: 1, scale: 1, y: 0 }}
                exit={{ opacity: 0, scale: 0.97, y: -4, transition: { duration: 0.11, ease: 'easeOut' } }}
                transition={{ duration: 0.19, ease: [0.22, 1, 0.36, 1] }}
                style={{
                  width: STATE_DIMENSIONS.expanded.width,
                  height: STATE_DIMENSIONS.expanded.height,
                  left: '50%',
                  marginLeft: -STATE_DIMENSIONS.expanded.width / 2,
                }}
                className="absolute top-0 flex flex-col overflow-hidden px-4 pt-2.5 pb-3 will-change-[transform,opacity]"
              >
                {/* Top Bar (shrink-0) */}
                <div className="flex shrink-0 items-center justify-between gap-2 pb-2">
                  <div className="flex items-center gap-2.5">
                    <LiveRollingClock showSeconds className="text-base" />
                    <span className={`text-[11px] font-medium ${textMuted}`}>{dateLabel}</span>
                  </div>

                <div className="flex items-center gap-1">
                  <button
                    type="button"
                    onClick={onCycleTheme}
                    className={`inline-flex h-7 w-7 items-center justify-center rounded-lg transition ${
                      isDark ? 'hover:bg-slate-800 text-slate-300' : 'hover:bg-slate-200/70 text-slate-600'
                    }`}
                    title={`Tema: ${themeMode} (klik untuk ganti)`}
                  >
                    {resolvedTheme === 'dark' ? <Moon className="h-3.5 w-3.5" /> : <Sun className="h-3.5 w-3.5" />}
                  </button>
                  <button
                    type="button"
                    onClick={() => onOpenFullConsole()}
                    className={`inline-flex h-7 items-center gap-1 rounded-lg px-2 text-[11px] font-medium transition ${
                      isDark
                        ? 'bg-blue-500/20 text-blue-300 hover:bg-blue-500/30'
                        : 'bg-blue-500/12 text-blue-700 hover:bg-blue-500/20'
                    }`}
                    title="Buka AWAKEN Console Penuh"
                  >
                    <Maximize2 className="h-3 w-3" />
                    Buka App
                  </button>
                  <button
                    type="button"
                    onClick={() => onSetExpanded(false)}
                    className={`inline-flex h-7 w-7 items-center justify-center rounded-lg transition ${
                      isDark ? 'hover:bg-slate-800 text-slate-400' : 'hover:bg-slate-200/70 text-slate-500'
                    }`}
                    title="Tutup Notch"
                  >
                    <ChevronUp className="h-4 w-4" />
                  </button>
                </div>
              </div>

              {/* Tab Switcher (shrink-0) — pindah otomatis saat kursor di atas tab */}
              <div
                className={`mb-2.5 grid shrink-0 grid-cols-3 gap-1 rounded-xl border p-1 backdrop-blur-md ${
                  isDark
                    ? 'border-white/[0.1] bg-white/[0.04]'
                    : 'border-white/80 bg-white/50'
                }`}
              >
                {(
                  [
                    { id: 'overview', label: 'Ikhtisar', icon: Sparkles },
                    { id: 'notifications', label: `Notifikasi${unreadCount > 0 ? ` (${unreadCount})` : ''}`, icon: Bell },
                    { id: 'upcoming', label: 'Mendatang', icon: CalendarClock },
                  ] as const
                ).map((tab) => {
                  const Icon = tab.icon;
                  const active = activeTab === tab.id;
                  return (
                    <button
                      key={tab.id}
                      type="button"
                      onMouseEnter={() => onSetTab(tab.id)}
                      onFocus={() => onSetTab(tab.id)}
                      onClick={() => onSetTab(tab.id)}
                      className={`relative inline-flex items-center justify-center gap-1.5 rounded-lg py-1.5 text-[11px] font-semibold transition-colors ${
                        active
                          ? isDark
                            ? 'text-white'
                            : 'text-blue-700'
                          : `${textMuted} hover:opacity-95`
                      }`}
                    >
                      {active && (
                        <motion.span
                          layoutId="notch-tab-glass-pill"
                          transition={{ type: 'spring', stiffness: 460, damping: 32 }}
                          className={`absolute inset-0 rounded-lg border ${
                            isDark
                              ? 'border-white/20 bg-white/[0.14] shadow-[inset_0_1px_0_rgba(255,255,255,0.22)]'
                              : 'border-white/90 bg-white/85 shadow-sm'
                          }`}
                        />
                      )}
                      <Icon className="relative z-10 h-3.5 w-3.5" />
                      <span className="relative z-10 truncate">{tab.label}</span>
                    </button>
                  );
                })}
              </div>

              {/* Inline Pop-Out Banner saat Notch terbuka di tab lain */}
              {activeToast && activeTab !== 'notifications' && (
                <div
                  className={`mb-2 flex shrink-0 items-center justify-between gap-2 rounded-xl border px-2.5 py-1.5 ${
                    isDark
                      ? 'border-blue-400/30 bg-blue-500/15'
                      : 'border-blue-500/25 bg-blue-500/10'
                  }`}
                >
                  <div className="flex min-w-0 flex-1 items-center gap-2">
                    <BellRing className={`h-3.5 w-3.5 shrink-0 ${accentTextClass}`} />
                    <span className={`max-w-[96px] shrink-0 truncate rounded px-1.5 py-[1px] text-[9px] font-bold ${accentChipClass}`}>
                      {activeToast.app_name}
                    </span>
                    <span className="truncate text-[11px] font-medium">
                      {activeToast.title}
                    </span>
                  </div>
                  <div className="flex shrink-0 items-center gap-1">
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onSetTab('notifications');
                        onDismissToast();
                      }}
                      className="rounded-md bg-[var(--primary)] px-2 py-0.5 text-[10px] font-semibold text-white transition hover:opacity-90"
                    >
                      Lihat
                    </button>
                    <button
                      type="button"
                      aria-label="Tutup banner notifikasi"
                      onClick={(e) => {
                        e.stopPropagation();
                        onDismissToast();
                      }}
                      className={`rounded-md p-0.5 transition ${
                        isDark
                          ? 'text-slate-400 hover:bg-white/10 hover:text-slate-200'
                          : 'text-slate-500 hover:bg-slate-900/10'
                      }`}
                    >
                      <X className="h-3 w-3" />
                    </button>
                  </div>
                </div>
              )}

              {/* Tab Content Body — MUST use flex-1 min-h-0 overflow-hidden agar scroll di dalamnya bounded & bebas grey-box bug */}
              <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
                <ErrorBoundary fallbackTitle="Konten tab Notch gagal dimuat">
                  {activeTab === 'overview' && (
                    <div className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto pr-0.5">
                      {/* Sensor Privasi: Mikrofon & Kamera */}
                      <div className="grid grid-cols-2 gap-2">
                        <div className={`flex items-center justify-between gap-2 rounded-xl border px-2.5 py-2 ${cardSurface}`}>
                          <div className="flex min-w-0 items-center gap-2">
                            <span
                              className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-lg ${
                                mediaPrivacy.mic_muted
                                  ? 'bg-rose-500/20 text-rose-400'
                                  : mediaPrivacy.mic_active
                                    ? 'bg-amber-500/20 text-amber-400'
                                    : 'bg-slate-500/15 text-slate-400'
                              }`}
                            >
                              {mediaPrivacy.mic_muted ? (
                                <MicOff className="h-3.5 w-3.5" />
                              ) : (
                                <Mic className={`h-3.5 w-3.5 ${mediaPrivacy.mic_active ? 'animate-pulse' : ''}`} />
                              )}
                            </span>
                            <div className="min-w-0">
                              <p className="text-[11px] font-semibold leading-tight">
                                {mediaPrivacy.mic_muted
                                  ? 'Mic Mute'
                                  : mediaPrivacy.mic_active
                                    ? 'Mic Aktif'
                                    : 'Mic Siaga'}
                              </p>
                              <p className={`truncate text-[10px] ${textMuted}`}>
                                {mediaPrivacy.mic_active
                                  ? mediaPrivacy.mic_apps.join(', ')
                                  : mediaPrivacy.has_mic_device
                                    ? 'Sistem normal'
                                    : 'Mic tidak terdeteksi'}
                              </p>
                            </div>
                          </div>
                          <button
                            type="button"
                            disabled={!mediaPrivacy.has_mic_device}
                            onClick={onToggleMicMute}
                            className={`shrink-0 rounded-lg px-2 py-1 text-[10px] font-semibold transition disabled:opacity-40 ${
                              mediaPrivacy.mic_muted
                                ? 'bg-emerald-500/20 text-emerald-400 hover:bg-emerald-500/30'
                                : 'bg-rose-500/20 text-rose-400 hover:bg-rose-500/30'
                            }`}
                          >
                            {mediaPrivacy.mic_muted ? 'Unmute' : 'Mute'}
                          </button>
                        </div>

                        <div className={`flex items-center justify-between gap-2 rounded-xl border px-2.5 py-2 ${cardSurface}`}>
                          <div className="flex min-w-0 items-center gap-2">
                            <span
                              className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-lg ${
                                mediaPrivacy.camera_active
                                  ? 'bg-emerald-500/20 text-emerald-400'
                                  : 'bg-slate-500/15 text-slate-400'
                              }`}
                            >
                              {mediaPrivacy.camera_active ? (
                                <Video className="h-3.5 w-3.5 animate-pulse" />
                              ) : (
                                <VideoOff className="h-3.5 w-3.5" />
                              )}
                            </span>
                            <div className="min-w-0">
                              <p className="text-[11px] font-semibold leading-tight">
                                {mediaPrivacy.camera_active ? 'Kamera ON' : 'Kamera OFF'}
                              </p>
                              <p className={`truncate text-[10px] ${textMuted}`}>
                                {mediaPrivacy.camera_active
                                  ? mediaPrivacy.camera_apps.join(', ')
                                  : 'Tidak sedang dipakai'}
                              </p>
                            </div>
                          </div>
                          <span
                            className={`h-2 w-2 shrink-0 rounded-full ${
                              mediaPrivacy.camera_active
                                ? 'bg-emerald-400 shadow-[0_0_8px_#10b981]'
                                : 'bg-slate-500/40'
                            }`}
                          />
                        </div>
                      </div>

                      {/* Bento Quick Metrics */}
                      <div className="grid grid-cols-2 gap-2">
                        <button
                          type="button"
                          onClick={() => onOpenFullConsole('finance')}
                          className={`flex flex-col items-start rounded-xl border p-2.5 text-left transition hover:border-blue-500/40 ${cardSurface}`}
                        >
                          <div className="flex w-full items-center justify-between">
                            <span className={`text-[10px] font-medium ${textMuted}`}>Total Saldo</span>
                            <Wallet className="h-3.5 w-3.5 text-emerald-500" />
                          </div>
                          <span className="mt-1 text-sm font-bold tabular-nums">
                            {formatCompactRupiah(snapshot?.cash_flow.total_balance ?? 0)}
                          </span>
                          <span className={`text-[10px] tabular-nums ${textMuted}`}>
                            Keluar bln ini: {formatCompactRupiah(snapshot?.cash_flow.monthly_expense ?? 0)}
                          </span>
                        </button>

                        <div className={`flex flex-col justify-between rounded-xl border p-2.5 ${cardSurface}`}>
                          <div className="flex items-center justify-between">
                            <span className={`text-[10px] font-medium ${textMuted}`}>Habit Hari Ini</span>
                            <Flame className="h-3.5 w-3.5 text-amber-500" />
                          </div>
                          <div className="mt-1 flex items-baseline justify-between">
                            <span className="text-sm font-bold tabular-nums">
                              {habitsToday.done}/{habitsToday.total}
                            </span>
                            <span className="text-[10px] font-semibold text-amber-500 tabular-nums">
                              Streak {habitsToday.topStreak}h
                            </span>
                          </div>
                          {habitsToday.firstPending ? (
                            <button
                              type="button"
                              onClick={() => onToggleHabitDone(habitsToday.firstPending!)}
                              className="mt-1 inline-flex w-full items-center justify-center gap-1 rounded-md bg-emerald-500/15 py-0.5 text-[10px] font-semibold text-emerald-500 transition hover:bg-emerald-500/25"
                            >
                              <Check className="h-3 w-3" />
                              Centang Berikutnya
                            </button>
                          ) : (
                            <span className="mt-1 text-[10px] text-emerald-500">Semua beres hari ini</span>
                          )}
                        </div>
                      </div>

                      {/* AI Token Compact Card */}
                      {(snapshot?.ai_accounts?.filter((a) => a.account.enabled).length ?? 0) > 0 && (
                        <button
                          type="button"
                          onClick={() => onOpenFullConsole('ai_tokens')}
                          className={`w-full rounded-xl border p-2.5 text-left transition hover:border-blue-500/40 ${cardSurface}`}
                        >
                          <div className="mb-1.5 flex items-center justify-between">
                            <span className="flex items-center gap-1.5 text-[11px] font-semibold">
                              <Cpu className={`h-3.5 w-3.5 ${accentTextClass}`} />
                              AI Token & Kuota
                            </span>
                            <span className={`text-[10px] font-medium ${accentTextClass}`}>
                              Kelola
                            </span>
                          </div>
                          <div className="space-y-1.5">
                            {snapshot!.ai_accounts
                              .filter((a) => a.account.enabled)
                              .slice(0, 2)
                              .map((item) => {
                                const latest = item.latest;
                                const pct = latest?.remaining_pct ?? null;
                                const isErr = latest?.status === 'error';
                                const isLow =
                                  pct !== null && pct <= item.account.alert_threshold_pct;
                                const metricText = isErr
                                  ? 'Error'
                                  : typeof latest?.balance_usd === 'number'
                                    ? `$${latest.balance_usd.toFixed(2)}`
                                    : typeof latest?.tokens_remaining === 'number'
                                      ? `${latest.tokens_remaining >= 1000 ? `${(latest.tokens_remaining / 1000).toFixed(1)}K` : latest.tokens_remaining} tok`
                                      : pct !== null
                                        ? `${pct.toFixed(0)}%`
                                        : 'Aktif';
                                return (
                                  <div key={item.account.id} className="space-y-0.5">
                                    <div className="flex items-center justify-between text-[10px]">
                                      <span className="truncate font-medium">
                                        {item.account.label}
                                      </span>
                                      <span
                                        className={`ml-2 shrink-0 font-semibold tabular-nums ${
                                          isErr
                                            ? 'text-rose-400'
                                            : isLow
                                              ? 'text-amber-400'
                                              : textMuted
                                        }`}
                                      >
                                        {metricText}
                                      </span>
                                    </div>
                                    <div
                                      className={`h-1 w-full overflow-hidden rounded-full ${
                                        isDark ? 'bg-white/10' : 'bg-slate-200'
                                      }`}
                                    >
                                      <div
                                        className={`h-full rounded-full ${
                                          isErr
                                            ? 'bg-rose-500'
                                            : isLow
                                              ? 'bg-amber-500'
                                              : 'bg-blue-500'
                                        }`}
                                        style={{
                                          width: `${pct !== null ? Math.max(pct, 6) : 100}%`,
                                        }}
                                      />
                                    </div>
                                  </div>
                                );
                              })}
                          </div>
                        </button>
                      )}

                      {/* Jadwal Hari Ini & Pengingat 15 Menit */}
                      <div className={`rounded-xl border p-2.5 ${cardSurface}`}>
                        <div className="mb-1.5 flex items-center justify-between">
                          <span className="flex items-center gap-1.5 text-[11px] font-semibold">
                            <CalendarClock className={`h-3.5 w-3.5 ${accentTextClass}`} />
                            Jadwal Hari Ini
                          </span>
                          <button
                            type="button"
                            onClick={() => onOpenFullConsole('alarms')}
                            className={`text-[10px] font-medium hover:underline ${accentTextClass}`}
                          >
                            Kelola
                          </button>
                        </div>
                        {upcomingSchedules.length === 0 ? (
                          <p className={`text-[11px] ${textMuted}`}>
                            Belum ada jadwal untuk hari ini. Impor Excel/CSV di tab Alarm & Jadwal.
                          </p>
                        ) : (
                          <div className="space-y-1">
                            {upcomingSchedules.map((s) => (
                              <div
                                key={s.id}
                                className={`flex items-center justify-between rounded-lg px-2 py-1 text-[11px] ${
                                  isDark ? 'bg-white/[0.04]' : 'bg-slate-900/[0.04]'
                                }`}
                              >
                                <span className="truncate font-medium">{s.title}</span>
                                <span className={`shrink-0 pl-2 font-mono text-[10px] tabular-nums ${textMuted}`}>
                                  {s.start_time}–{s.end_time}
                                </span>
                              </div>
                            ))}
                          </div>
                        )}
                      </div>

                      {/* Shortcut Info Footer */}
                      <div className={`flex items-center justify-between px-1 text-[10px] ${textMuted}`}>
                        <span>Pintasan: Ctrl+Alt+I (Notch) • Ctrl+Alt+W (App)</span>
                        <span>{snapshot?.quiet_hours.enabled ? 'Jam Hening Aktif' : 'Jam Hening Nonaktif'}</span>
                      </div>
                    </div>
                  )}

                  {activeTab === 'notifications' && (
                    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
                      <div className="mb-1.5 flex shrink-0 items-center justify-between px-0.5">
                        <span className={`text-[11px] font-medium ${textMuted}`}>
                          {notifications.length} aktivitas & pengingat
                        </span>
                        <div className="flex items-center gap-1">
                          <button
                            type="button"
                            onClick={() => onOpenFullConsole('notifications')}
                            className={`inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[10px] font-medium transition ${
                              isDark
                                ? 'text-blue-300 hover:bg-blue-500/15'
                                : 'text-blue-600 hover:bg-blue-500/10'
                            }`}
                            title="Atur aplikasi mana yang tampil di Dynamic Notch"
                          >
                            <SlidersHorizontal className="h-3 w-3" />
                            Filter App
                          </button>
                          {notifications.length > 0 && (
                            <button
                              type="button"
                              onClick={onClearNotifications}
                              className="inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[10px] font-medium text-rose-400 transition hover:bg-rose-500/15"
                            >
                              <Trash2 className="h-3 w-3" />
                              Bersihkan
                            </button>
                          )}
                        </div>
                      </div>

                      {notifications.length === 0 ? (
                        <div className={`flex min-h-0 flex-1 flex-col items-center justify-center rounded-xl border border-dashed p-4 text-center ${cardSurface}`}>
                          <Bell className={`mb-1.5 h-5 w-5 opacity-40 ${textMuted}`} />
                          <p className="text-xs font-medium">Tidak ada notifikasi baru</p>
                          <p className={`text-[10px] ${textMuted}`}>
                            Pengingat jadwal (15 menit sebelum mulai), alarm, dan log sync muncul di sini.
                          </p>
                        </div>
                      ) : (
                        <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto pr-1">
                          {notifications.map((item) => (
                            <div
                              key={item.id}
                              className={`flex items-start justify-between gap-2 rounded-xl border p-2.5 ${cardSurface}`}
                            >
                              <div className="min-w-0 flex-1">
                                <div className="flex items-center gap-1.5">
                                  <span
                                    className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                                      item.kind === 'alarm_ringing'
                                        ? 'bg-rose-500'
                                        : item.kind === 'reminder'
                                          ? 'bg-amber-500'
                                          : item.kind === 'sync_activity'
                                            ? 'bg-emerald-500'
                                            : item.kind === 'app_notification'
                                              ? 'bg-sky-400'
                                              : 'bg-blue-500'
                                    }`}
                                  />
                                  {item.source_app && (
                                    <span className={`shrink-0 rounded px-1.5 py-[1px] text-[9px] font-bold ${accentChipClass}`}>
                                      {item.source_app}
                                    </span>
                                  )}
                                  <p className="truncate text-xs font-semibold">{item.title}</p>
                                </div>
                                <p className={`mt-0.5 line-clamp-2 text-[11px] ${textMuted}`}>
                                  {item.subtitle}
                                </p>
                                <span className={`mt-1 block text-[10px] ${textMuted}`}>
                                  {formatRelativeTime(item.timestamp)}
                                </span>
                              </div>
                              <button
                                type="button"
                                onClick={() => onDismissNotification(item.id)}
                                className={`shrink-0 rounded-md p-1 transition ${
                                  isDark ? 'hover:bg-slate-800 text-slate-400' : 'hover:bg-slate-200 text-slate-500'
                                }`}
                                title="Hapus notifikasi"
                              >
                                <X className="h-3.5 w-3.5" />
                              </button>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  )}

                  {activeTab === 'upcoming' && (
                    <div className="flex min-h-0 flex-1 flex-col gap-2 overflow-hidden">
                      {/* Ringkasan Tugas / Alarm Terdekat */}
                      {upcomingTimeline.length > 0 && (
                        <div
                          className={`flex shrink-0 items-center justify-between gap-2 rounded-xl border px-3 py-2 ${cardSurface}`}
                        >
                          <div className="flex min-w-0 items-center gap-2.5">
                            <span
                              className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-lg ${
                                upcomingTimeline[0].kind === 'alarm'
                                  ? 'bg-amber-500/20 text-amber-400'
                                  : accentChipClass
                              }`}
                            >
                              {upcomingTimeline[0].kind === 'alarm' ? (
                                <AlarmClock className="h-4 w-4" />
                              ) : (
                                <CalendarClock className="h-4 w-4" />
                              )}
                            </span>
                            <div className="min-w-0">
                              <div className="flex items-center gap-1.5">
                                <span
                                  className={`rounded px-1 py-[1px] text-[9px] font-bold uppercase tracking-wider ${
                                    upcomingTimeline[0].isNow
                                      ? 'bg-emerald-500/20 text-emerald-400'
                                      : upcomingTimeline[0].kind === 'alarm'
                                        ? 'bg-amber-500/20 text-amber-400'
                                        : accentChipClass
                                  }`}
                                >
                                  {upcomingTimeline[0].isNow ? 'Berlangsung' : 'Berikutnya'}
                                </span>
                                <span className="font-mono text-[11px] font-bold tabular-nums">
                                  {upcomingTimeline[0].timeRange}
                                </span>
                              </div>
                              <p className="truncate text-xs font-semibold">
                                {upcomingTimeline[0].title}
                              </p>
                              <p className={`truncate text-[10px] ${textMuted}`}>
                                {upcomingTimeline[0].meta}
                              </p>
                            </div>
                          </div>
                          <span
                            className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-semibold tabular-nums ${
                              upcomingTimeline[0].isNow
                                ? 'bg-emerald-500/15 text-emerald-400'
                                : accentChipClass
                            }`}
                          >
                            {upcomingTimeline[0].countdownLabel}
                          </span>
                        </div>
                      )}

                      {/* Daftar Kronologis Jadwal, Alarm, & Tugas Habit */}
                      {upcomingTimeline.length === 0 && pendingHabitsToday.length === 0 ? (
                        <div
                          className={`flex min-h-0 flex-1 flex-col items-center justify-center rounded-xl border border-dashed p-4 text-center ${cardSurface}`}
                        >
                          <CalendarClock className={`mb-1.5 h-5 w-5 opacity-45 ${textMuted}`} />
                          <p className="text-xs font-medium">Tidak ada jadwal atau alarm mendatang</p>
                          <p className={`text-[10px] ${textMuted}`}>
                            Tambahkan alarm atau impor jadwal kuliah/kerja lewat Console Penuh.
                          </p>
                        </div>
                      ) : (
                        <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto pr-1">
                          {upcomingTimeline.slice(1).map((item) => (
                            <div
                              key={item.id}
                              className={`flex items-center justify-between gap-2 rounded-xl border px-3 py-2 ${cardSurface}`}
                            >
                              <div className="flex min-w-0 items-center gap-2">
                                {item.kind === 'alarm' ? (
                                  <AlarmClock className="h-3.5 w-3.5 shrink-0 text-amber-400" />
                                ) : (
                                  <CalendarClock className={`h-3.5 w-3.5 shrink-0 ${accentTextClass}`} />
                                )}
                                <div className="min-w-0">
                                  <p className="truncate text-xs font-semibold">{item.title}</p>
                                  <p className={`truncate text-[10px] ${textMuted}`}>
                                    {item.meta}
                                  </p>
                                </div>
                              </div>
                              <div className="shrink-0 text-right">
                                <p className="font-mono text-[11px] font-semibold tabular-nums">
                                  {item.timeRange}
                                </p>
                                <p className={`text-[10px] tabular-nums ${textMuted}`}>
                                  {item.countdownLabel}
                                </p>
                              </div>
                            </div>
                          ))}

                          {pendingHabitsToday.length > 0 && (
                            <div className={`rounded-xl border p-2.5 ${cardSurface}`}>
                              <div className="mb-1.5 flex items-center justify-between">
                                <span className="flex items-center gap-1.5 text-[11px] font-semibold">
                                  <Flame className="h-3.5 w-3.5 text-amber-400" />
                                  Tugas Habit Belum Selesai ({pendingHabitsToday.length})
                                </span>
                                <button
                                  type="button"
                                  onClick={() => onOpenFullConsole('habits')}
                                  className={`text-[10px] font-medium hover:underline ${accentTextClass}`}
                                >
                                  Detail
                                </button>
                              </div>
                              <div className="space-y-1">
                                {pendingHabitsToday.slice(0, 3).map((h) => (
                                  <div
                                    key={h.id}
                                    className={`flex items-center justify-between gap-2 rounded-lg px-2 py-1 text-[11px] ${
                                      isDark ? 'bg-white/[0.04]' : 'bg-slate-900/[0.04]'
                                    }`}
                                  >
                                    <span className="truncate font-medium">{h.title}</span>
                                    <button
                                      type="button"
                                      onClick={() => onToggleHabitDone(h.id)}
                                      className="inline-flex shrink-0 items-center gap-1 rounded-md bg-emerald-500/20 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-400 transition hover:bg-emerald-500/30"
                                    >
                                      <Check className="h-3 w-3" />
                                      Selesai
                                    </button>
                                  </div>
                                ))}
                              </div>
                            </div>
                          )}
                        </div>
                      )}

                      <div className="flex shrink-0 items-center justify-between gap-2">
                        <button
                          type="button"
                          onClick={() => onOpenFullConsole('alarms')}
                          className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-xl bg-[var(--primary)] px-3 py-2 text-xs font-semibold text-white transition hover:opacity-90"
                        >
                          <CalendarClock className="h-3.5 w-3.5" />
                          Kelola Jadwal & Alarm
                        </button>
                      </div>
                    </div>
                  )}
                </ErrorBoundary>
              </div>
              </motion.div>
            )}
          </AnimatePresence>
        </div>

        {/* Right MacBook Concave Shoulder Ear */}
        <svg
          width="14"
          height="14"
          viewBox="0 0 14 14"
          className="shrink-0"
          style={{ marginLeft: '-1px' }}
          aria-hidden="true"
        >
          <path d="M 14 0 L 0 0 L 0 14 A 14 14 0 0 1 14 0 Z" fill={notchSurfaceColor} />
        </svg>

        {/* Detached Right Companion Satellite Bubbles (muncul terpisah di sebelah kanan saat Mic / Kamera aktif, hilang otomatis saat idle) */}
        <div className="pointer-events-auto absolute top-[2px] left-full ml-2.5 flex items-center gap-1.5">
          <AnimatePresence>
            {showDetachedMic && (
              <motion.button
                key="detached-mic"
                type="button"
                initial={{ opacity: 0, scale: 0.45, x: -16 }}
                animate={{ opacity: 1, scale: 1, x: 0 }}
                exit={{ opacity: 0, scale: 0.45, x: -16 }}
                transition={{ type: 'spring', stiffness: 460, damping: 30, mass: 0.7 }}
                onClick={(e) => {
                  e.stopPropagation();
                  onToggleMicMute();
                }}
                style={{
                  backgroundColor: notchSurfaceColor,
                  backdropFilter: 'blur(20px) saturate(175%)',
                  WebkitBackdropFilter: 'blur(20px) saturate(175%)',
                  borderColor: mediaPrivacy.mic_muted
                    ? 'rgba(244, 63, 94, 0.45)'
                    : 'rgba(245, 158, 11, 0.45)',
                  boxShadow: 'inset 0 1px 0 rgba(255,255,255,0.16), 0 8px 20px var(--notch-shadow)',
                }}
                className={`gpu-smooth inline-flex h-[30px] items-center gap-1.5 rounded-full border px-2.5 text-[11px] font-semibold transition hover:brightness-110 ${
                  mediaPrivacy.mic_muted ? 'text-rose-400' : 'text-amber-400'
                }`}
                title={`Mikrofon Aktif (${mediaPrivacy.mic_apps.join(', ')}) · Klik untuk ${
                  mediaPrivacy.mic_muted ? 'Unmute' : 'Mute'
                }`}
              >
                <span
                  className={`h-1.5 w-1.5 rounded-full ${
                    mediaPrivacy.mic_muted
                      ? 'bg-rose-400 shadow-[0_0_6px_#f43f5e]'
                      : 'animate-pulse bg-amber-400 shadow-[0_0_8px_#f59e0b]'
                  }`}
                />
                {mediaPrivacy.mic_muted ? (
                  <MicOff className="h-3.5 w-3.5" />
                ) : (
                  <Mic className="h-3.5 w-3.5" />
                )}
              </motion.button>
            )}

            {showDetachedCamera && (
              <motion.div
                key="detached-camera"
                initial={{ opacity: 0, scale: 0.45, x: -16 }}
                animate={{ opacity: 1, scale: 1, x: 0 }}
                exit={{ opacity: 0, scale: 0.45, x: -16 }}
                transition={{ type: 'spring', stiffness: 460, damping: 30, mass: 0.7 }}
                style={{
                  backgroundColor: notchSurfaceColor,
                  backdropFilter: 'blur(20px) saturate(175%)',
                  WebkitBackdropFilter: 'blur(20px) saturate(175%)',
                  borderColor: 'rgba(16, 185, 129, 0.45)',
                  boxShadow: 'inset 0 1px 0 rgba(255,255,255,0.16), 0 8px 20px var(--notch-shadow)',
                }}
                className="gpu-smooth inline-flex h-[30px] items-center gap-1.5 rounded-full border px-2.5 text-[11px] font-semibold text-emerald-400"
                title={`Kamera ON · ${mediaPrivacy.camera_apps.join(', ')}`}
              >
                <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-emerald-400 shadow-[0_0_8px_#10b981]" />
                <Video className="h-3.5 w-3.5" />
              </motion.div>
            )}
          </AnimatePresence>
        </div>
      </motion.div>
    </div>
  );
};
