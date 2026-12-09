import React from 'react';
import { motion } from 'framer-motion';
import {
  AlarmClock,
  BellRing,
  Cpu,
  Flame,
  LayoutDashboard,
  Minimize2,
  Minus,
  Monitor,
  Moon,
  RefreshCw,
  Sparkles,
  Square,
  Sun,
  Wallet,
  Wifi,
  X,
} from 'lucide-react';
import { api } from '../api';
import type { AppSnapshot, ConsolePage, ThemeMode } from '../types';
import { AlarmsPage } from '../pages/AlarmsPage';
import { AiTokensPage } from '../pages/AiTokensPage';
import { DashboardPage } from '../pages/DashboardPage';
import { FinancePage } from '../pages/FinancePage';
import { HabitsPage } from '../pages/HabitsPage';
import { NotificationSettingsPage } from '../pages/NotificationSettingsPage';
import { SyncPage } from '../pages/SyncPage';
import { ErrorBoundary } from './ErrorBoundary';

interface FullConsoleProps {
  snapshot: AppSnapshot | null;
  activePage: ConsolePage;
  themeMode: ThemeMode;
  resolvedTheme: 'light' | 'dark';
  syncing: boolean;
  toast: string | null;
  exiting?: boolean;
  onSelectPage: (page: ConsolePage) => void;
  onMinimizeToNotch: () => void;
  onCycleTheme: () => void;
  onSyncNow: () => void;
  onRefresh: () => void;
  onNotify: (msg: string) => void;
  onLogHabitDone: (habitId: string) => void;
}

const NAV_ITEMS: { id: ConsolePage; label: string; icon: React.ComponentType<{ className?: string }> }[] = [
  { id: 'dashboard', label: 'Dasbor', icon: LayoutDashboard },
  { id: 'finance', label: 'Keuangan', icon: Wallet },
  { id: 'habits', label: 'Habit', icon: Flame },
  { id: 'alarms', label: 'Alarm & Jadwal', icon: AlarmClock },
  { id: 'notifications', label: 'Filter Notifikasi', icon: BellRing },
  { id: 'ai_tokens', label: 'AI Token', icon: Cpu },
  { id: 'sync', label: 'Sync LAN', icon: Wifi },
];

export const FullConsole: React.FC<FullConsoleProps> = ({
  snapshot,
  activePage,
  themeMode,
  resolvedTheme,
  syncing,
  toast,
  exiting = false,
  onSelectPage,
  onMinimizeToNotch,
  onCycleTheme,
  onSyncNow,
  onRefresh,
  onNotify,
  onLogHabitDone,
}) => {
  const ThemeIcon = themeMode === 'system' ? Monitor : resolvedTheme === 'dark' ? Moon : Sun;
  const isDark = resolvedTheme === 'dark';

  const handleTitlebarMouseDown = (e: React.MouseEvent<HTMLDivElement>) => {
    if (e.button === 0 && !(e.target as HTMLElement).closest('button')) {
      api.startWindowDragging().catch(() => {});
    }
  };

  return (
    <motion.div
      initial={{ opacity: 0, scale: 0.96, y: -14 }}
      animate={
        exiting
          ? { opacity: 0, scale: 0.94, y: -22 }
          : { opacity: 1, scale: 1, y: 0 }
      }
      transition={
        exiting
          ? { duration: 0.125, ease: [0.4, 0, 1, 1] }
          : { type: 'spring', stiffness: 420, damping: 32, mass: 0.7 }
      }
      className="gpu-smooth glass-shell relative flex h-screen w-screen flex-col overflow-hidden rounded-2xl border border-[var(--border-strong)] text-[var(--text-primary)]"
    >
      {/* Ambient Glassmorphism Aurora Glow Layer (zero blur-3xl overhead) */}
      <div
        className="pointer-events-none absolute inset-0"
        style={{
          backgroundImage:
            'radial-gradient(circle at 12% 8%, var(--orb-1) 0%, transparent 45%), radial-gradient(circle at 88% 88%, var(--orb-2) 0%, transparent 48%), radial-gradient(circle at 52% 38%, var(--orb-3) 0%, transparent 50%)',
        }}
        aria-hidden="true"
      />

      {/* Custom Frameless Glass Titlebar */}
      <header
        onMouseDown={handleTitlebarMouseDown}
        onDoubleClick={() => api.toggleMaximizeWindow().catch(() => {})}
        className="relative z-10 flex h-11 shrink-0 cursor-default select-none items-center justify-between border-b border-[var(--border)] bg-[var(--surface)] px-4 backdrop-blur-2xl"
      >
        <div className="flex items-center gap-2.5">
          <div className="flex h-6 w-6 items-center justify-center rounded-lg bg-blue-500/20 text-[var(--primary)] shadow-[inset_0_1px_0_var(--glass-specular)]">
            <Sparkles className="h-3.5 w-3.5" />
          </div>
          <span className="text-xs font-extrabold tracking-wide text-[var(--text-primary)]">
            AWAKEN
          </span>
          <span className="rounded-full border border-[var(--border)] bg-[var(--surface-subtle)] px-2 py-0.5 text-[10px] font-medium text-[var(--text-muted)]">
            Glass Desktop • {NAV_ITEMS.find((n) => n.id === activePage)?.label}
          </span>
        </div>

        <div className="flex items-center gap-2">
          {toast && (
            <div className="max-w-xs truncate rounded-lg border border-blue-400/35 bg-blue-500/15 px-2.5 py-1 text-[11px] font-medium text-blue-400 backdrop-blur-md">
              {toast}
            </div>
          )}

          <button
            type="button"
            onClick={onCycleTheme}
            className="inline-flex h-7 w-7 items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--surface-elevated)] text-[var(--text-secondary)] transition hover:bg-[var(--primary-soft)] hover:text-[var(--primary)]"
            title={`Mode tema: ${themeMode}`}
          >
            <ThemeIcon className="h-3.5 w-3.5" />
          </button>

          <button
            type="button"
            onClick={onMinimizeToNotch}
            className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--primary-soft)] px-2.5 text-[11px] font-semibold text-[var(--primary)] transition hover:opacity-90"
            title="Kembali ke Dynamic Notch (Ctrl+Alt+W)"
          >
            <Minimize2 className="h-3 w-3" />
            Notch
          </button>

          <div className="ml-1 flex items-center gap-1 border-l border-[var(--border)] pl-2">
            <button
              type="button"
              onClick={() => api.minimizeWindow().catch(() => {})}
              className={`inline-flex h-7 w-7 items-center justify-center rounded-lg transition ${
                isDark ? 'hover:bg-white/10 text-slate-300' : 'hover:bg-slate-900/10 text-slate-600'
              }`}
              title="Minimize ke Taskbar"
            >
              <Minus className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => api.toggleMaximizeWindow().catch(() => {})}
              className={`inline-flex h-7 w-7 items-center justify-center rounded-lg transition ${
                isDark ? 'hover:bg-white/10 text-slate-300' : 'hover:bg-slate-900/10 text-slate-600'
              }`}
              title="Maximize / Restore"
            >
              <Square className="h-3 w-3" />
            </button>
            <button
              type="button"
              onClick={onMinimizeToNotch}
              className="inline-flex h-7 w-7 items-center justify-center rounded-lg text-[var(--text-secondary)] transition hover:bg-rose-500/20 hover:text-rose-400"
              title="Tutup ke Dynamic Notch"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>
      </header>

      {/* Main Split Shell */}
      <div className="relative z-10 flex min-h-0 flex-1 overflow-hidden">
        {/* Glass Sidebar with Hover-to-Switch Navigation */}
        <aside className="flex w-60 shrink-0 flex-col justify-between border-r border-[var(--border)] bg-[var(--surface)] p-4 backdrop-blur-2xl">
          <div>
            <div className="mb-3 px-2">
              <p className="text-[10px] font-bold uppercase tracking-widest text-[var(--text-muted)]">
                Navigasi Cepat (Hover)
              </p>
            </div>

            <nav className="space-y-1">
              {NAV_ITEMS.map((item) => {
                const Icon = item.icon;
                const active = activePage === item.id;
                return (
                  <button
                    key={item.id}
                    type="button"
                    onMouseEnter={() => onSelectPage(item.id)}
                    onFocus={() => onSelectPage(item.id)}
                    onClick={() => onSelectPage(item.id)}
                    className={`relative flex w-full items-center gap-3 rounded-xl px-3.5 py-2.5 text-xs font-semibold transition-colors ${
                      active
                        ? 'text-white'
                        : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                    }`}
                  >
                    {active && (
                      <motion.span
                        layoutId="sidebar-glass-active"
                        transition={{ type: 'spring', stiffness: 460, damping: 34 }}
                        className="absolute inset-0 rounded-xl border border-white/25 bg-[var(--primary)]/90 shadow-[inset_0_1px_0_rgba(255,255,255,0.3),0_8px_20px_rgba(37,99,235,0.28)]"
                      />
                    )}
                    <Icon className="relative z-10 h-4 w-4" />
                    <span className="relative z-10">{item.label}</span>
                  </button>
                );
              })}
            </nav>
          </div>

          <div className="space-y-2 border-t border-[var(--border)] pt-3">
            <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 backdrop-blur-md">
              <div className="flex items-center justify-between gap-2">
                <p className="truncate text-[11px] font-semibold">
                  {snapshot?.device_name ?? 'Desktop AWAKEN'}
                </p>
                <span className="shrink-0 rounded-full border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10px] font-semibold tabular-nums text-[var(--text-secondary)]">
                  v{snapshot?.app_version ?? '2.2.0'}
                </span>
              </div>
              <p className="text-[10px] text-[var(--text-muted)]">
                Ctrl + + mematikan alarm
              </p>
            </div>

            <button
              type="button"
              onClick={onSyncNow}
              disabled={syncing}
              className="flex w-full items-center justify-center gap-2 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs font-semibold backdrop-blur-md transition hover:bg-[var(--primary-soft)] disabled:opacity-60"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${syncing ? 'animate-spin' : ''}`} />
              {syncing ? 'Menyinkronkan...' : 'Sync Sekarang'}
            </button>
          </div>
        </aside>

        {/* Main Content Viewport */}
        <main className="min-h-0 flex-1 overflow-y-auto p-6">
          <ErrorBoundary fallbackTitle="Halaman tidak dapat dimuat">
            {!snapshot ? (
              <div className="flex h-full items-center justify-center text-sm text-[var(--text-muted)]">
                Memuat data AWAKEN...
              </div>
            ) : activePage === 'dashboard' ? (
              <DashboardPage
                snapshot={snapshot}
                onNavigate={onSelectPage}
                onLogHabitDone={onLogHabitDone}
                onSyncNow={onSyncNow}
                syncing={syncing}
              />
            ) : activePage === 'finance' ? (
              <FinancePage
                snapshot={snapshot}
                onRefresh={onRefresh}
                onNotify={onNotify}
              />
            ) : activePage === 'habits' ? (
              <HabitsPage
                snapshot={snapshot}
                onRefresh={onRefresh}
                onNotify={onNotify}
              />
            ) : activePage === 'alarms' ? (
              <AlarmsPage
                snapshot={snapshot}
                onRefresh={onRefresh}
                onNotify={onNotify}
              />
            ) : activePage === 'notifications' ? (
              <NotificationSettingsPage
                snapshot={snapshot}
                onRefresh={onRefresh}
                onNotify={onNotify}
              />
            ) : activePage === 'ai_tokens' ? (
              <AiTokensPage
                snapshot={snapshot}
                onRefresh={onRefresh}
                onNotify={onNotify}
              />
            ) : (
              <SyncPage
                snapshot={snapshot}
                onRefresh={onRefresh}
                onNotify={onNotify}
              />
            )}
          </ErrorBoundary>
        </main>
      </div>
    </motion.div>
  );
};
