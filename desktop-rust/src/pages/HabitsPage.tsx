import React, { useState } from 'react';
import { Check, Flame, Plus, Snowflake, Trash2 } from 'lucide-react';
import { api, todayYmd, weekdayShortId } from '../api';
import type { AppSnapshot } from '../types';

interface HabitsPageProps {
  snapshot: AppSnapshot;
  onRefresh: () => void;
  onNotify: (msg: string) => void;
}

export const HabitsPage: React.FC<HabitsPageProps> = ({
  snapshot,
  onRefresh,
  onNotify,
}) => {
  const [title, setTitle] = useState('');
  const [category, setCategory] = useState('Produktif');
  const [scheduleType, setScheduleType] = useState<'daily' | 'alternate_day' | 'specific_days'>('daily');
  const [weekdays, setWeekdays] = useState<number[]>([1, 2, 3, 4, 5]);
  const [freezeQuota, setFreezeQuota] = useState('2');

  const today = todayYmd();
  const activeHabits = snapshot.habits.filter((h) => !h.deleted_at && !h.is_archived);

  const toggleDay = (d: number) => {
    setWeekdays((prev) =>
      prev.includes(d) ? prev.filter((x) => x !== d) : [...prev, d].sort((a, b) => a - b),
    );
  };

  const handleAddHabit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!title.trim()) return;
    try {
      await api.createHabit(
        title.trim(),
        category.trim() || 'Umum',
        scheduleType,
        scheduleType === 'specific_days' ? weekdays : [],
        Math.max(0, Number(freezeQuota) || 2),
      );
      setTitle('');
      onRefresh();
      onNotify('Habit baru berhasil dibuat.');
    } catch (err) {
      onNotify(`Gagal tambah habit: ${String(err)}`);
    }
  };

  return (
    <div className="space-y-6">
      <section className="glass-panel rounded-2xl p-5">
        <div className="mb-3 flex items-center gap-2">
          <Flame className="h-4 w-4 text-amber-500" />
          <h2 className="text-base font-bold">Tambah Habit Baru</h2>
        </div>

        <form onSubmit={handleAddHabit} className="grid grid-cols-1 gap-3 md:grid-cols-4">
          <input
            type="text"
            placeholder="Nama habit (mis. Olahraga 30 mnt, Coding Rust)"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            className="md:col-span-2 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none focus:border-blue-500"
          />
          <input
            type="text"
            placeholder="Kategori"
            value={category}
            onChange={(e) => setCategory(e.target.value)}
            className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
          />
          <select
            value={scheduleType}
            onChange={(e) =>
              setScheduleType(e.target.value as 'daily' | 'alternate_day' | 'specific_days')
            }
            className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
          >
            <option value="daily">Setiap Hari</option>
            <option value="alternate_day">Selang-seling (2 Hari Sekali)</option>
            <option value="specific_days">Hari Tertentu</option>
          </select>

          {scheduleType === 'specific_days' && (
            <div className="md:col-span-3 flex flex-wrap items-center gap-1.5">
              {[1, 2, 3, 4, 5, 6, 7].map((d) => (
                <button
                  key={d}
                  type="button"
                  onClick={() => toggleDay(d)}
                  className={`rounded-lg px-2.5 py-1 text-xs font-semibold transition ${
                    weekdays.includes(d)
                      ? 'bg-[var(--primary)] text-white'
                      : 'border border-[var(--border)] bg-[var(--surface-elevated)] text-[var(--text-muted)]'
                  }`}
                >
                  {weekdayShortId(d)}
                </button>
              ))}
            </div>
          )}

          <div className="flex items-center gap-2 md:col-span-4 justify-between">
            <label className="flex items-center gap-2 text-xs text-[var(--text-muted)]">
              <span>Kuota Streak Freeze / bulan:</span>
              <input
                type="number"
                min={0}
                max={10}
                value={freezeQuota}
                onChange={(e) => setFreezeQuota(e.target.value)}
                className="w-16 rounded-lg border border-[var(--border)] bg-[var(--surface-elevated)] px-2 py-1 text-xs"
              />
            </label>
            <button
              type="submit"
              className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--primary)] px-4 py-2 text-xs font-semibold text-white hover:opacity-90"
            >
              <Plus className="h-3.5 w-3.5" />
              Buat Habit
            </button>
          </div>
        </form>
      </section>

      <section className="grid grid-cols-1 gap-4 md:grid-cols-2">
        {activeHabits.length === 0 ? (
          <div className="md:col-span-2 rounded-2xl border border-dashed border-[var(--border)] bg-[var(--surface)] p-8 text-center text-xs text-[var(--text-muted)]">
            Belum ada habit aktif. Tambahkan kebiasaan positif Anda di atas.
          </div>
        ) : (
          activeHabits.map((h) => {
            const report = snapshot.habit_streaks[h.id];
            const status = report?.today_status ?? 'pending';
            return (
              <div
                key={h.id}
                className="glass-card flex flex-col justify-between rounded-2xl p-4"
              >
                <div className="flex items-start justify-between gap-2">
                  <div>
                    <span className="inline-block rounded-md bg-[var(--primary-soft)] px-2 py-0.5 text-[10px] font-semibold text-[var(--primary)]">
                      {h.category}
                    </span>
                    <h3 className="mt-1.5 text-sm font-bold">{h.title}</h3>
                    <p className="text-[11px] text-[var(--text-muted)]">
                      Jadwal: {h.schedule_type} • Tingkat sukses 30h:{' '}
                      {Math.round((report?.completion_rate_30d ?? 0) * 100)}%
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={async () => {
                      await api.deleteHabit(h.id);
                      onRefresh();
                    }}
                    className="rounded-lg p-1.5 text-rose-400 hover:bg-rose-500/15"
                    title="Hapus habit"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>

                <div className="mt-4 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border)] pt-3">
                  <div className="flex items-center gap-3 text-xs tabular-nums">
                    <span className="inline-flex items-center gap-1 font-bold text-amber-500">
                      <Flame className="h-3.5 w-3.5" />
                      {report?.current_streak ?? 0} hari
                    </span>
                    <span className="text-[var(--text-muted)]">
                      Terbaik: {report?.best_streak ?? 0}h
                    </span>
                    <span className="text-[var(--text-muted)]">
                      Freeze sisa: {report?.freezes_remaining ?? h.freeze_quota}
                    </span>
                  </div>

                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={async () => {
                        await api.logHabit(h.id, today, 'done', '');
                        onRefresh();
                      }}
                      className={`inline-flex items-center gap-1 rounded-xl px-3 py-1.5 text-xs font-semibold transition ${
                        status === 'done'
                          ? 'bg-emerald-600 text-white'
                          : 'bg-emerald-500/15 text-emerald-500 hover:bg-emerald-500/25'
                      }`}
                    >
                      <Check className="h-3.5 w-3.5" />
                      {status === 'done' ? 'Selesai' : 'Centang'}
                    </button>
                    <button
                      type="button"
                      onClick={async () => {
                        await api.logHabit(h.id, today, 'frozen', 'Freeze manual');
                        onRefresh();
                      }}
                      disabled={(report?.freezes_remaining ?? 0) <= 0 && status !== 'frozen'}
                      className={`inline-flex items-center gap-1 rounded-xl px-2.5 py-1.5 text-xs font-semibold transition ${
                        status === 'frozen'
                          ? 'bg-sky-600 text-white'
                          : 'bg-sky-500/15 text-sky-400 hover:bg-sky-500/25 disabled:opacity-40'
                      }`}
                      title="Gunakan Streak Freeze untuk hari ini"
                    >
                      <Snowflake className="h-3.5 w-3.5" />
                      Freeze
                    </button>
                  </div>
                </div>
              </div>
            );
          })
        )}
      </section>
    </div>
  );
};
