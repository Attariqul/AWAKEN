import { useCallback, useEffect, useRef, useState } from 'react';
import { api, onTauriEvent, todayYmd } from './api';
import { DynamicNotch } from './components/DynamicNotch';
import { ErrorBoundary } from './components/ErrorBoundary';
import { FullConsole } from './components/FullConsole';
import type {
  Alarm,
  AppSnapshot,
  ConsolePage,
  IslandNotificationItem,
  IslandTab,
  MediaPrivacyStatus,
  NotchToastPayload,
  NotificationAccessInfo,
  NotificationAppRule,
  ThemeMode,
} from './types';

const DEFAULT_MEDIA_PRIVACY: MediaPrivacyStatus = {
  mic_active: false,
  mic_muted: false,
  has_mic_device: true,
  mic_apps: [],
  camera_active: false,
  camera_apps: [],
};

export function App() {
  const [snapshot, setSnapshot] = useState<AppSnapshot | null>(null);
  const [notifications, setNotifications] = useState<IslandNotificationItem[]>([]);
  const [mediaPrivacy, setMediaPrivacy] = useState<MediaPrivacyStatus>(DEFAULT_MEDIA_PRIVACY);
  const [activeAlarm, setActiveAlarm] = useState<Alarm | null>(null);
  const [toastQueue, setToastQueue] = useState<NotchToastPayload[]>([]);
  const [toastIndex, setToastIndex] = useState(0);
  const [windowMode, setWindowMode] = useState<'notch' | 'full'>('notch');
  const [exitingTo, setExitingTo] = useState<'full' | 'notch' | null>(null);
  const [notchExpanded, setNotchExpanded] = useState(false);
  const [islandTab, setIslandTab] = useState<IslandTab>('overview');
  const [hoveredByWin32, setHoveredByWin32] = useState(false);
  const [activePage, setActivePage] = useState<ConsolePage>('dashboard');
  const [syncing, setSyncing] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const [systemPrefersDark, setSystemPrefersDark] = useState(() =>
    window.matchMedia('(prefers-color-scheme: dark)').matches,
  );
  const transitionTimerRef = useRef<number | null>(null);
  const toastRemainingMsRef = useRef<number>(5000);
  const toastStartedAtRef = useRef<number>(0);
  const focusGraceUntilRef = useRef<number>(0);

  const activeToast = toastQueue[toastIndex] ?? toastQueue[0] ?? null;
  const activeToastId = activeToast?.id ?? null;
  const toastPaused = hoveredByWin32 || notchExpanded || Boolean(activeAlarm);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
  }, []);

  const handleSetNotchExpanded = useCallback((val: boolean) => {
    if (val) {
      focusGraceUntilRef.current = Date.now() + 260;
    }
    setNotchExpanded(val);
  }, []);

  const handleDismissCurrentToast = useCallback(() => {
    if (!activeToastId) return;
    setToastQueue((prev) => {
      const next = prev.filter((t) => t.id !== activeToastId);
      setToastIndex((idx) => (next.length === 0 ? 0 : Math.min(idx, next.length - 1)));
      return next;
    });
  }, [activeToastId]);

  const handlePrevToast = useCallback(() => {
    setToastIndex((idx) =>
      toastQueue.length <= 1 ? 0 : (idx - 1 + toastQueue.length) % toastQueue.length,
    );
  }, [toastQueue.length]);

  const handleNextToast = useCallback(() => {
    setToastIndex((idx) =>
      toastQueue.length <= 1 ? 0 : (idx + 1) % toastQueue.length,
    );
  }, [toastQueue.length]);

  useEffect(() => {
    if (!toast) return;
    const t = window.setTimeout(() => setToast(null), 4500);
    return () => window.clearTimeout(t);
  }, [toast]);

  useEffect(() => {
    toastRemainingMsRef.current = 5000;
  }, [activeToastId]);

  useEffect(() => {
    if (!activeToastId || toastPaused) return;
    toastStartedAtRef.current = Date.now();
    const delay = Math.max(1200, toastRemainingMsRef.current);
    const t = window.setTimeout(() => {
      handleDismissCurrentToast();
    }, delay);
    return () => {
      window.clearTimeout(t);
      const elapsed = Date.now() - toastStartedAtRef.current;
      toastRemainingMsRef.current = Math.max(1200, toastRemainingMsRef.current - elapsed);
    };
  }, [activeToastId, toastPaused, handleDismissCurrentToast]);

  useEffect(() => {
    return () => {
      if (transitionTimerRef.current !== null) {
        window.clearTimeout(transitionTimerRef.current);
      }
    };
  }, []);

  const refreshAll = useCallback(async () => {
    try {
      const [snap, notifs] = await Promise.all([
        api.getAppSnapshot(),
        api.getNotifications(),
      ]);
      setSnapshot(snap);
      setNotifications(notifs);
      if (snap.media_privacy) {
        setMediaPrivacy(snap.media_privacy);
      }
    } catch (err) {
      console.error('Failed to load snapshot:', err);
    }
  }, []);

  useEffect(() => {
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const onChange = (e: MediaQueryListEvent) => setSystemPrefersDark(e.matches);
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  }, []);

  const themeMode: ThemeMode = snapshot?.theme_mode ?? 'system';
  const resolvedTheme: 'light' | 'dark' =
    themeMode === 'system'
      ? systemPrefersDark
        ? 'dark'
        : 'light'
      : themeMode === 'dark'
        ? 'dark'
        : 'light';

  useEffect(() => {
    document.documentElement.setAttribute('data-theme', resolvedTheme);
  }, [resolvedTheme]);

  // Saat AWAKEN sendiri difokuskan & alarm berbunyi, tangkap Ctrl + + lokal agar tidak men-zoom WebView
  useEffect(() => {
    if (!activeAlarm) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (
        e.ctrlKey &&
        !e.altKey &&
        (e.key === '+' || e.key === '=' || e.code === 'NumpadAdd' || e.code === 'Equal')
      ) {
        e.preventDefault();
        api.dismissActiveAlarm(false).catch(() => {});
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [activeAlarm]);

  const handleSyncNow = useCallback(async () => {
    if (syncing) return;
    setSyncing(true);
    try {
      const msg = await api.syncAllPeers();
      await refreshAll();
      showToast(msg);
    } catch (err) {
      showToast(`Sync gagal: ${String(err)}`);
    } finally {
      setSyncing(false);
    }
  }, [syncing, refreshAll, showToast]);

  useEffect(() => {
    refreshAll();
    const unlisteners: Array<() => void> = [];

    const register = async () => {
      unlisteners.push(await onTauriEvent('awaken://data-changed', () => refreshAll()));
      unlisteners.push(await onTauriEvent('awaken://remote-data-updated', () => refreshAll()));
      unlisteners.push(await onTauriEvent('awaken://ai-tokens-updated', () => refreshAll()));
      unlisteners.push(
        await onTauriEvent<IslandNotificationItem[]>(
          'awaken://notifications-updated',
          (list) => setNotifications(list),
        ),
      );
      unlisteners.push(
        await onTauriEvent<Alarm>('awaken://alarm-ring', (alarm) => {
          setActiveAlarm(alarm);
        }),
      );
      unlisteners.push(
        await onTauriEvent<string>('awaken://alarm-cleared', () => {
          setActiveAlarm(null);
          refreshAll();
        }),
      );
      unlisteners.push(
        await onTauriEvent<string>('awaken://remote-alarm-dismissed', () => {
          setActiveAlarm(null);
          refreshAll();
        }),
      );
      unlisteners.push(
        await onTauriEvent<boolean>('awaken://notch-hover', (val) => {
          setHoveredByWin32(val);
        }),
      );
      unlisteners.push(
        await onTauriEvent<MediaPrivacyStatus>('awaken://media-privacy', (status) => {
          setMediaPrivacy(status);
        }),
      );
      unlisteners.push(
        await onTauriEvent<NotchToastPayload>('awaken://notch-toast', (payload) => {
          setToastQueue((prev) => {
            const dedup = prev.filter((t) => t.id !== payload.id);
            return [payload, ...dedup].slice(0, 8);
          });
          setToastIndex(0);
        }),
      );
      unlisteners.push(
        await onTauriEvent<NotificationAppRule[]>('awaken://notification-rules-updated', (rules) => {
          setSnapshot((prev) => (prev ? { ...prev, notification_rules: rules } : prev));
        }),
      );
      unlisteners.push(
        await onTauriEvent<NotificationAccessInfo>('awaken://notification-access-changed', (info) => {
          setSnapshot((prev) => (prev ? { ...prev, notification_access: info } : prev));
        }),
      );
      unlisteners.push(
        await onTauriEvent('awaken://notch-focus-lost', () => {
          if (Date.now() < focusGraceUntilRef.current) return;
          setNotchExpanded(false);
        }),
      );
      unlisteners.push(
        await onTauriEvent<'notch' | 'full'>('awaken://window-mode-changed', (mode) => {
          if (transitionTimerRef.current !== null) {
            window.clearTimeout(transitionTimerRef.current);
            transitionTimerRef.current = null;
          }
          setExitingTo(null);
          setWindowMode(mode);
          if (mode === 'notch') {
            setHoveredByWin32(false);
          }
        }),
      );
      unlisteners.push(
        await onTauriEvent('awaken://tray-sync-now', () => {
          handleSyncNow();
        }),
      );
      unlisteners.push(
        await onTauriEvent<string>('awaken://shortcut', (action) => {
          if (action === 'toggle_island_expand') {
            setNotchExpanded((prev) => {
              const next = !prev;
              if (next) focusGraceUntilRef.current = Date.now() + 260;
              return next;
            });
          } else if (action === 'toggle_window_mode') {
            api.toggleWindowMode().catch(() => {});
          } else if (action === 'open_notifications') {
            focusGraceUntilRef.current = Date.now() + 260;
            setIslandTab('notifications');
            setNotchExpanded(true);
            setWindowMode('notch');
            api.enterNotchMode().catch(() => {});
          } else if (action === 'sync_now') {
            handleSyncNow();
          } else if (action === 'dismiss_alarm') {
            api.dismissActiveAlarm(false).catch(() => {});
          } else if (action === 'snooze_alarm') {
            api.snoozeActiveAlarm().catch(() => {});
          }
        }),
      );
    };

    register();
    return () => {
      unlisteners.forEach((fn) => fn());
    };
  }, [refreshAll, handleSyncNow]);

  const handleCycleTheme = async () => {
    const order: ThemeMode[] = ['system', 'dark', 'light'];
    const next = order[(order.indexOf(themeMode) + 1) % order.length];
    await api.setThemeMode(next);
    refreshAll();
  };

  const handleOpenFullConsole = (page?: ConsolePage) => {
    if (exitingTo !== null) return;
    if (page) setActivePage(page);
    setNotchExpanded(false);
    setExitingTo('full');
    transitionTimerRef.current = window.setTimeout(() => {
      transitionTimerRef.current = null;
      api
        .enterFullWindowMode()
        .then(() => {
          setWindowMode('full');
          setExitingTo(null);
        })
        .catch(() => setExitingTo(null));
    }, 110);
  };

  const handleMinimizeToNotch = () => {
    if (exitingTo !== null) return;
    setExitingTo('notch');
    transitionTimerRef.current = window.setTimeout(() => {
      transitionTimerRef.current = null;
      api
        .enterNotchMode()
        .then(() => {
          setWindowMode('notch');
          setExitingTo(null);
        })
        .catch(() => setExitingTo(null));
    }, 125);
  };

  const handleLogHabitDone = async (habitId: string) => {
    await api.logHabit(habitId, todayYmd(), 'done', '');
    refreshAll();
  };

  const handleToggleMicMute = async () => {
    try {
      const next = await api.toggleMicMute();
      setMediaPrivacy(next);
    } catch (err) {
      showToast(`Gagal mengubah mute mikrofon: ${String(err)}`);
    }
  };

  return (
    <ErrorBoundary fallbackTitle="AWAKEN UI mengalami masalah">
      {windowMode === 'notch' ? (
        <DynamicNotch
          snapshot={snapshot}
          notifications={notifications}
          mediaPrivacy={mediaPrivacy}
          activeAlarm={activeAlarm}
          activeToast={activeToast}
          toastCount={toastQueue.length}
          toastPosition={toastQueue.length > 0 ? toastIndex + 1 : 0}
          toastPaused={toastPaused}
          resolvedTheme={resolvedTheme}
          themeMode={themeMode}
          expanded={notchExpanded}
          activeTab={islandTab}
          hoveredByWin32={hoveredByWin32}
          syncing={syncing}
          exiting={exitingTo === 'full'}
          onSetExpanded={handleSetNotchExpanded}
          onSetTab={setIslandTab}
          onOpenFullConsole={handleOpenFullConsole}
          onCycleTheme={handleCycleTheme}
          onDismissAlarm={(mark) => api.dismissActiveAlarm(mark).catch(() => {})}
          onSnoozeAlarm={() => api.snoozeActiveAlarm().catch(() => {})}
          onDismissToast={handleDismissCurrentToast}
          onPrevToast={handlePrevToast}
          onNextToast={handleNextToast}
          onDismissNotification={(id) => api.dismissNotification(id).catch(() => {})}
          onClearNotifications={() => api.clearNotifications().catch(() => {})}
          onMarkNotificationsRead={() => api.markNotificationsRead().catch(() => {})}
          onToggleHabitDone={handleLogHabitDone}
          onToggleMicMute={handleToggleMicMute}
        />
      ) : (
        <FullConsole
          snapshot={snapshot}
          activePage={activePage}
          themeMode={themeMode}
          resolvedTheme={resolvedTheme}
          syncing={syncing}
          toast={toast}
          exiting={exitingTo === 'notch'}
          onSelectPage={setActivePage}
          onMinimizeToNotch={handleMinimizeToNotch}
          onCycleTheme={handleCycleTheme}
          onSyncNow={handleSyncNow}
          onRefresh={refreshAll}
          onNotify={showToast}
          onLogHabitDone={handleLogHabitDone}
        />
      )}
    </ErrorBoundary>
  );
}

export default App;
