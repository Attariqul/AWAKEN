import React, { useMemo } from 'react';
import {
  AlarmClock,
  ArrowDownLeft,
  ArrowUpRight,
  CalendarClock,
  CheckCircle2,
  Circle,
  Flame,
  RefreshCw,
  ShieldCheck,
  TrendingUp,
  Wallet,
  Wifi,
} from 'lucide-react';
import { formatCompactRupiah, formatRupiah, todayYmd, weekdayLabelId } from '../api';
import type { AppSnapshot, ConsolePage } from '../types';

interface DashboardPageProps {
  snapshot: AppSnapshot;
  onNavigate: (page: ConsolePage) => void;
  onLogHabitDone: (habitId: string) => void;
  onSyncNow: () => void;
  syncing: boolean;
}

export const DashboardPage: React.FC<DashboardPageProps> = ({
  snapshot,
  onNavigate,
  onLogHabitDone,
  onSyncNow,
  syncing,
}) => {
  const today = todayYmd();
  const isoDay = new Date().getDay() === 0 ? 7 : new Date().getDay();

  const activeHabits = useMemo(
    () => snapshot.habits.filter((h) => !h.deleted_at && !h.is_archived),
    [snapshot.habits],
  );

  const habitDoneCount = activeHabits.filter((h) => {
    const st = snapshot.habit_streaks[h.id]?.today_status;
    return st === 'done' || st === 'frozen';
  }).length;

  const bestStreak = activeHabits.reduce((max, h) => {
    return Math.max(max, snapshot.habit_streaks[h.id]?.current_streak ?? 0);
  }, 0);

  const todaySchedules = useMemo(
    () =>
      snapshot.schedule_items
        .filter((s) => !s.deleted_at && s.day_of_week === isoDay)
        .sort((a, b) => a.start_time.localeCompare(b.start_time)),
    [snapshot.schedule_items, isoDay],
  );

  const activeAlarms = useMemo(
    () =>
      snapshot.alarms
        .filter((a) => !a.deleted_at && a.enabled)
        .sort((a, b) => a.time_hhmm.localeCompare(b.time_hhmm)),
    [snapshot.alarms],
  );

  const recentTx = useMemo(
    () => snapshot.transactions.filter((t) => !t.deleted_at).slice(0, 5),
    [snapshot.transactions],
  );

  return (
    <div className="space-y-6">
      {/* Hero Financial & Status Card */}
      <div
        className="relative overflow-hidden rounded-2xl border border-white/25 p-6 text-white backdrop-blur-2xl shadow-[inset_0_1px_0_rgba(255,255,255,0.35),0_18px_40px_rgba(29,78,216,0.26)]"
        style={{
          background: 'linear-gradient(135deg, var(--hero-start), var(--hero-end))',
        }}
      >
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div>
            <div className="flex items-center gap-2 text-xs font-medium text-blue-100">
              <ShieldCheck className="h-4 w-4" />
              <span>Total Kekayaan Bersih • {snapshot.wallets.filter((w) => !w.deleted_at).length} Dompet</span>
            </div>
            <h2 className="mt-2 text-3xl font-bold tracking-tight tabular-nums">
              {formatRupiah(snapshot.cash_flow.total_balance)}
            </h2>
            <p className="mt-1 text-xs text-blue-100/90">
              Arus Kas Bersih Bulan Ini:{' '}
              <span className="font-semibold tabular-nums">
                {formatRupiah(snapshot.cash_flow.net_cash_flow)}
              </span>
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={onSyncNow}
              disabled={syncing}
              className="inline-flex items-center gap-1.5 rounded-xl bg-white/15 px-3.5 py-2 text-xs font-semibold text-white backdrop-blur transition hover:bg-white/25 disabled:opacity-60"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${syncing ? 'animate-spin' : ''}`} />
              {syncing ? 'Menyinkronkan...' : 'Sync LAN'}
            </button>
            <button
              type="button"
              onClick={() => onNavigate('finance')}
              className="inline-flex items-center gap-1.5 rounded-xl bg-white px-3.5 py-2 text-xs font-semibold text-blue-800 transition hover:bg-blue-50"
            >
              <TrendingUp className="h-3.5 w-3.5" />
              Buka Diagram Keuangan
            </button>
          </div>
        </div>

        <div className="mt-5 grid grid-cols-2 gap-3 sm:grid-cols-4">
          <div className="rounded-xl bg-white/10 p-3 backdrop-blur-sm">
            <div className="flex items-center gap-1.5 text-[11px] text-blue-100">
              <ArrowDownLeft className="h-3.5 w-3.5 text-emerald-300" />
              <span>Pemasukan Bulan Ini</span>
            </div>
            <p className="mt-1 text-base font-bold tabular-nums">
              {formatCompactRupiah(snapshot.cash_flow.monthly_income)}
            </p>
          </div>
          <div className="rounded-xl bg-white/10 p-3 backdrop-blur-sm">
            <div className="flex items-center gap-1.5 text-[11px] text-blue-100">
              <ArrowUpRight className="h-3.5 w-3.5 text-rose-300" />
              <span>Pengeluaran Bulan Ini</span>
            </div>
            <p className="mt-1 text-base font-bold tabular-nums">
              {formatCompactRupiah(snapshot.cash_flow.monthly_expense)}
            </p>
          </div>
          <div className="rounded-xl bg-white/10 p-3 backdrop-blur-sm">
            <div className="flex items-center gap-1.5 text-[11px] text-blue-100">
              <Flame className="h-3.5 w-3.5 text-amber-300" />
              <span>Habit Selesai ({today})</span>
            </div>
            <p className="mt-1 text-base font-bold tabular-nums">
              {habitDoneCount} / {activeHabits.length}{' '}
              <span className="text-xs font-normal text-blue-100">(Streak {bestStreak}h)</span>
            </p>
          </div>
          <div className="rounded-xl bg-white/10 p-3 backdrop-blur-sm">
            <div className="flex items-center gap-1.5 text-[11px] text-blue-100">
              <Wifi className="h-3.5 w-3.5 text-sky-300" />
              <span>Perangkat LAN</span>
            </div>
            <p className="mt-1 text-base font-bold tabular-nums">
              {snapshot.paired_devices.length} Terhubung
            </p>
          </div>
        </div>
      </div>

      {/* Bento 2-Column Content */}
      <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
        {/* Habit Hari Ini */}
        <section className="glass-panel rounded-2xl p-5">
          <div className="mb-3 flex items-center justify-between">
            <div className="flex items-center gap-2">
              <Flame className="h-4 w-4 text-amber-500" />
              <h3 className="text-sm font-bold">Habit & Disiplin Hari Ini</h3>
            </div>
            <button
              type="button"
              onClick={() => onNavigate('habits')}
              className="text-xs font-semibold text-[var(--primary)] hover:underline"
            >
              Kelola Habit
            </button>
          </div>

          {activeHabits.length === 0 ? (
            <p className="py-6 text-center text-xs text-[var(--text-muted)]">
              Belum ada habit aktif. Tambahkan di menu Habit.
            </p>
          ) : (
            <div className="space-y-2">
              {activeHabits.slice(0, 6).map((h) => {
                const report = snapshot.habit_streaks[h.id];
                const isDone = report?.today_status === 'done';
                return (
                  <div
                    key={h.id}
                    className="flex items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3.5 py-2.5"
                  >
                    <div className="min-w-0">
                      <p className="truncate text-xs font-semibold">{h.title}</p>
                      <p className="text-[11px] text-[var(--text-muted)]">
                        {h.category} • Streak {report?.current_streak ?? 0} hari
                      </p>
                    </div>
                    <button
                      type="button"
                      onClick={() => onLogHabitDone(h.id)}
                      className={`inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-xs font-semibold transition ${
                        isDone
                          ? 'bg-emerald-500/15 text-emerald-500'
                          : 'bg-[var(--primary-soft)] text-[var(--primary)] hover:opacity-90'
                      }`}
                    >
                      {isDone ? (
                        <>
                          <CheckCircle2 className="h-3.5 w-3.5" />
                          Selesai
                        </>
                      ) : (
                        <>
                          <Circle className="h-3.5 w-3.5" />
                          Tandai
                        </>
                      )}
                    </button>
                  </div>
                );
              })}
            </div>
          )}
        </section>

        {/* Jadwal & Alarm Berikutnya */}
        <section className="glass-panel rounded-2xl p-5">
          <div className="mb-3 flex items-center justify-between">
            <div className="flex items-center gap-2">
              <CalendarClock className="h-4 w-4 text-blue-500" />
              <h3 className="text-sm font-bold">
                Jadwal ({weekdayLabelId(isoDay)}) & Alarm
              </h3>
            </div>
            <button
              type="button"
              onClick={() => onNavigate('alarms')}
              className="text-xs font-semibold text-[var(--primary)] hover:underline"
            >
              Atur Alarm & Jadwal
            </button>
          </div>

          <div className="space-y-2">
            {todaySchedules.slice(0, 4).map((s) => (
              <div
                key={s.id}
                className="flex items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3.5 py-2.5"
              >
                <div className="min-w-0">
                  <p className="truncate text-xs font-semibold">{s.title}</p>
                  <p className="truncate text-[11px] text-[var(--text-muted)]">
                    {s.location || s.category} • Pengingat 15 menit sebelumnya aktif
                  </p>
                </div>
                <span className="shrink-0 pl-2 font-mono text-xs font-semibold text-[var(--primary)] tabular-nums">
                  {s.start_time}–{s.end_time}
                </span>
              </div>
            ))}

            {activeAlarms.slice(0, 3).map((a) => (
              <div
                key={a.id}
                className="flex items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--surface-subtle)] px-3.5 py-2"
              >
                <div className="flex items-center gap-2.5 min-w-0">
                  <AlarmClock className="h-4 w-4 shrink-0 text-amber-500" />
                  <div className="min-w-0">
                    <p className="truncate text-xs font-semibold">{a.title}</p>
                    <p className="text-[11px] text-[var(--text-muted)]">Rule: {a.repeat_rule}</p>
                  </div>
                </div>
                <span className="font-mono text-xs font-bold tabular-nums">{a.time_hhmm}</span>
              </div>
            ))}

            {todaySchedules.length === 0 && activeAlarms.length === 0 && (
              <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                Belum ada jadwal hari ini atau alarm aktif.
              </p>
            )}
          </div>
        </section>

        {/* Budget Progress */}
        <section className="glass-panel rounded-2xl p-5">
          <div className="mb-3 flex items-center justify-between">
            <div className="flex items-center gap-2">
              <Wallet className="h-4 w-4 text-emerald-500" />
              <h3 className="text-sm font-bold">Pemantauan Anggaran</h3>
            </div>
            <button
              type="button"
              onClick={() => onNavigate('finance')}
              className="text-xs font-semibold text-[var(--primary)] hover:underline"
            >
              Detail Keuangan
            </button>
          </div>
          {snapshot.budget_progresses.length === 0 ? (
            <p className="py-4 text-center text-xs text-[var(--text-muted)]">
              Belum ada anggaran yang ditetapkan.
            </p>
          ) : (
            <div className="space-y-3">
              {snapshot.budget_progresses.slice(0, 4).map((b) => {
                const pct = Math.min(100, Math.round(b.ratio * 100));
                const barColor =
                  b.health === 'exceeded'
                    ? 'bg-rose-500'
                    : b.health === 'warning'
                      ? 'bg-amber-500'
                      : 'bg-emerald-500';
                return (
                  <div key={b.budget_id}>
                    <div className="mb-1 flex items-center justify-between text-xs">
                      <span className="font-semibold">{b.category}</span>
                      <span className="tabular-nums text-[var(--text-muted)]">
                        {formatCompactRupiah(b.spent)} / {formatCompactRupiah(b.limit)} ({pct}%)
                      </span>
                    </div>
                    <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--surface-subtle)]">
                      <div className={`h-full rounded-full ${barColor}`} style={{ width: `${pct}%` }} />
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </section>

        {/* Transaksi Terakhir */}
        <section className="glass-panel rounded-2xl p-5">
          <div className="mb-3 flex items-center justify-between">
            <h3 className="text-sm font-bold">Transaksi Terakhir</h3>
            <button
              type="button"
              onClick={() => onNavigate('finance')}
              className="text-xs font-semibold text-[var(--primary)] hover:underline"
            >
              Semua Transaksi
            </button>
          </div>
          {recentTx.length === 0 ? (
            <p className="py-4 text-center text-xs text-[var(--text-muted)]">
              Belum ada catatan transaksi.
            </p>
          ) : (
            <div className="space-y-2">
              {recentTx.map((tx) => {
                const isIncome = tx.tx_type === 'income';
                const isTransfer = tx.tx_type === 'transfer';
                return (
                  <div
                    key={tx.id}
                    className="flex items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3.5 py-2"
                  >
                    <div className="min-w-0">
                      <p className="truncate text-xs font-semibold">{tx.category}</p>
                      <p className="truncate text-[11px] text-[var(--text-muted)]">
                        {tx.tx_date} {tx.note ? `• ${tx.note}` : ''}
                      </p>
                    </div>
                    <span
                      className={`shrink-0 pl-2 text-xs font-bold tabular-nums ${
                        isIncome
                          ? 'text-emerald-500'
                          : isTransfer
                            ? 'text-blue-500'
                            : 'text-rose-500'
                      }`}
                    >
                      {isIncome ? '+' : isTransfer ? '⇄ ' : '-'}
                      {formatRupiah(tx.amount)}
                    </span>
                  </div>
                );
              })}
            </div>
          )}
        </section>
      </div>
    </div>
  );
};
