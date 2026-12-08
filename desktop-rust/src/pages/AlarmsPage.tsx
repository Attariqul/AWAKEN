import React, { useRef, useState } from 'react';
import {
  AlarmClock,
  CalendarClock,
  FileSpreadsheet,
  MoonStar,
  Play,
  Plus,
  Trash2,
} from 'lucide-react';
import { api, weekdayLabelId, weekdayShortId } from '../api';
import type { AppSnapshot, QuietHoursConfig } from '../types';

interface AlarmsPageProps {
  snapshot: AppSnapshot;
  onRefresh: () => void;
  onNotify: (msg: string) => void;
}

export const AlarmsPage: React.FC<AlarmsPageProps> = ({
  snapshot,
  onRefresh,
  onNotify,
}) => {
  const fileRef = useRef<HTMLInputElement | null>(null);

  // Alarm form
  const [alarmTitle, setAlarmTitle] = useState('Bangun Pagi');
  const [alarmTime, setAlarmTime] = useState('05:30');
  const [repeatRule, setRepeatRule] = useState<'daily' | 'weekdays' | 'weekends' | 'custom' | 'once'>('daily');
  const [alarmDays, setAlarmDays] = useState<number[]>([1, 2, 3, 4, 5]);
  const [snoozeMin, setSnoozeMin] = useState('5');
  const [syncDismiss, setSyncDismiss] = useState(true);
  const [linkedHabitId, setLinkedHabitId] = useState('');

  // Quiet hours
  const [qh, setQh] = useState<QuietHoursConfig>(snapshot.quiet_hours);

  // Schedule form
  const [schTitle, setSchTitle] = useState('');
  const [schDay, setSchDay] = useState(1);
  const [schStart, setSchStart] = useState('08:00');
  const [schEnd, setSchEnd] = useState('09:30');
  const [schLoc, setSchLoc] = useState('');

  const activeAlarms = snapshot.alarms.filter((a) => !a.deleted_at);
  const activeSchedules = snapshot.schedule_items.filter((s) => !s.deleted_at);
  const activeHabits = snapshot.habits.filter((h) => !h.deleted_at && !h.is_archived);

  const handleCreateAlarm = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!alarmTitle.trim()) return;
    try {
      await api.createAlarm({
        title: alarmTitle.trim(),
        timeHhmm: alarmTime,
        repeatRule,
        weekdays: repeatRule === 'custom' ? alarmDays : [],
        snoozeMin: Math.max(1, Number(snoozeMin) || 5),
        syncDismiss,
        linkedHabitId: linkedHabitId || null,
      });
      onRefresh();
      onNotify('Alarm baru tersimpan.');
    } catch (err) {
      onNotify(`Gagal simpan alarm: ${String(err)}`);
    }
  };

  const handleSaveQuietHours = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      await api.saveQuietHours(qh);
      onRefresh();
      onNotify('Pengaturan Jam Hening disimpan.');
    } catch (err) {
      onNotify(`Gagal simpan Jam Hening: ${String(err)}`);
    }
  };

  const handleCreateSchedule = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!schTitle.trim()) return;
    try {
      const [created, linked] = await api.createScheduleItem({
        title: schTitle.trim(),
        day_of_week: schDay,
        start_time: schStart,
        end_time: schEnd,
        category: 'Kuliah/Kerja',
        location: schLoc.trim(),
        note: '',
        source: 'manual',
        linked_alarm_id: null,
      });
      setSchTitle('');
      setSchLoc('');
      onRefresh();
      onNotify(`Jadwal disimpan (${created} item, ${linked} alarm terkait). Pengingat 15 menit sebelum mulai aktif otomatis.`);
    } catch (err) {
      onNotify(`Gagal simpan jadwal: ${String(err)}`);
    }
  };

  const handleImportFileChange = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      const buffer = await file.arrayBuffer();
      const bytes = Array.from(new Uint8Array(buffer));
      const [imported, alarmsCreated] = await api.importScheduleBytes(file.name, bytes);
      onRefresh();
      onNotify(`Berhasil mengimpor ${imported} jadwal & ${alarmsCreated} alarm dari ${file.name}.`);
    } catch (err) {
      onNotify(`Gagal impor jadwal: ${String(err)}`);
    } finally {
      e.target.value = '';
    }
  };

  return (
    <div className="space-y-6">
      <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
        {/* Buat & Daftar Alarm */}
        <section className="glass-panel rounded-2xl p-5">
          <div className="mb-3 flex items-center gap-2">
            <AlarmClock className="h-4 w-4 text-amber-500" />
            <h2 className="text-base font-bold">Alarm Cerdas Desktop</h2>
          </div>

          <form onSubmit={handleCreateAlarm} className="mb-4 space-y-2.5 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] p-3.5">
            <div className="grid grid-cols-3 gap-2">
              <input
                type="text"
                placeholder="Judul alarm"
                value={alarmTitle}
                onChange={(e) => setAlarmTitle(e.target.value)}
                className="col-span-2 rounded-xl border border-[var(--border)] bg-[var(--surface)] px-3 py-2 text-xs outline-none"
              />
              <input
                type="time"
                value={alarmTime}
                onChange={(e) => setAlarmTime(e.target.value)}
                className="rounded-xl border border-[var(--border)] bg-[var(--surface)] px-2.5 py-2 text-xs font-mono outline-none"
              />
            </div>

            <div className="grid grid-cols-3 gap-2">
              <select
                value={repeatRule}
                onChange={(e) => setRepeatRule(e.target.value as typeof repeatRule)}
                className="rounded-xl border border-[var(--border)] bg-[var(--surface)] px-2.5 py-2 text-xs outline-none"
              >
                <option value="daily">Setiap Hari</option>
                <option value="weekdays">Senin–Jumat</option>
                <option value="weekends">Sabtu–Minggu</option>
                <option value="custom">Hari Kustom</option>
                <option value="once">Sekali Saja</option>
              </select>

              <select
                value={linkedHabitId}
                onChange={(e) => setLinkedHabitId(e.target.value)}
                className="rounded-xl border border-[var(--border)] bg-[var(--surface)] px-2.5 py-2 text-xs outline-none"
              >
                <option value="">Tanpa Link Habit</option>
                {activeHabits.map((h) => (
                  <option key={h.id} value={h.id}>
                    Habit: {h.title}
                  </option>
                ))}
              </select>

              <input
                type="number"
                min={1}
                max={60}
                value={snoozeMin}
                onChange={(e) => setSnoozeMin(e.target.value)}
                placeholder="Snooze (mnt)"
                className="rounded-xl border border-[var(--border)] bg-[var(--surface)] px-2.5 py-2 text-xs outline-none"
              />
            </div>

            {repeatRule === 'custom' && (
              <div className="flex flex-wrap gap-1">
                {[1, 2, 3, 4, 5, 6, 7].map((d) => (
                  <button
                    key={d}
                    type="button"
                    onClick={() =>
                      setAlarmDays((prev) =>
                        prev.includes(d) ? prev.filter((x) => x !== d) : [...prev, d],
                      )
                    }
                    className={`rounded-lg px-2 py-1 text-[11px] font-semibold ${
                      alarmDays.includes(d)
                        ? 'bg-[var(--primary)] text-white'
                        : 'border border-[var(--border)] text-[var(--text-muted)]'
                    }`}
                  >
                    {weekdayShortId(d)}
                  </button>
                ))}
              </div>
            )}

            <div className="flex items-center justify-between pt-1">
              <label className="flex items-center gap-2 text-xs text-[var(--text-secondary)]">
                <input
                  type="checkbox"
                  checked={syncDismiss}
                  onChange={(e) => setSyncDismiss(e.target.checked)}
                />
                Matikan serentak via LAN Sync
              </label>
              <button
                type="submit"
                className="inline-flex items-center gap-1 rounded-xl bg-[var(--primary)] px-3.5 py-2 text-xs font-semibold text-white hover:opacity-90"
              >
                <Plus className="h-3.5 w-3.5" />
                Tambah Alarm
              </button>
            </div>
          </form>

          <div className="space-y-2">
            {activeAlarms.map((a) => (
              <div
                key={a.id}
                className="flex items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3.5 py-2.5"
              >
                <div>
                  <div className="flex items-center gap-2">
                    <span className="font-mono text-base font-bold tabular-nums">{a.time_hhmm}</span>
                    <span className="text-xs font-semibold">{a.title}</span>
                  </div>
                  <p className="text-[11px] text-[var(--text-muted)]">
                    {a.repeat_rule} • Tunda {a.snooze_min}m • {a.sync_dismiss ? 'Sync LAN aktif' : 'Lokal'}
                  </p>
                </div>

                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={async () => {
                      await api.triggerTestAlarm(a.id);
                    }}
                    className="inline-flex items-center gap-1 rounded-lg bg-amber-500/15 px-2 py-1 text-[11px] font-semibold text-amber-500 hover:bg-amber-500/25"
                    title="Uji bunyi & animasi Notch Alert sekarang"
                  >
                    <Play className="h-3 w-3" />
                    Uji
                  </button>
                  <button
                    type="button"
                    onClick={async () => {
                      await api.toggleAlarmEnabled(a.id, !a.enabled);
                      onRefresh();
                    }}
                    className={`rounded-lg px-2.5 py-1 text-[11px] font-semibold ${
                      a.enabled
                        ? 'bg-emerald-500/15 text-emerald-500'
                        : 'bg-slate-500/15 text-[var(--text-muted)]'
                    }`}
                  >
                    {a.enabled ? 'Aktif' : 'Mati'}
                  </button>
                  <button
                    type="button"
                    onClick={async () => {
                      await api.deleteAlarm(a.id);
                      onRefresh();
                    }}
                    className="rounded-md p-1 text-rose-400 hover:bg-rose-500/15"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>
            ))}
          </div>
        </section>

        {/* Jam Hening + Jadwal Mingguan */}
        <div className="space-y-5">
          <section className="glass-panel rounded-2xl p-5">
            <div className="mb-3 flex items-center gap-2">
              <MoonStar className="h-4 w-4 text-indigo-400" />
              <h3 className="text-sm font-bold">Jam Hening (Quiet Hours)</h3>
            </div>

            <form onSubmit={handleSaveQuietHours} className="space-y-3">
              <label className="flex items-center justify-between text-xs">
                <span>Aktifkan Jam Hening (tahan bunyi alarm selama jam kuliah/kerja)</span>
                <input
                  type="checkbox"
                  checked={qh.enabled}
                  onChange={(e) => setQh({ ...qh, enabled: e.target.checked })}
                />
              </label>
              <div className="flex flex-wrap gap-1.5">
                {[1, 2, 3, 4, 5, 6, 7].map((d) => (
                  <button
                    key={d}
                    type="button"
                    onClick={() =>
                      setQh({
                        ...qh,
                        weekdays: qh.weekdays.includes(d)
                          ? qh.weekdays.filter((x) => x !== d)
                          : [...qh.weekdays, d].sort((a, b) => a - b),
                      })
                    }
                    className={`rounded-lg px-2.5 py-1 text-[11px] font-semibold ${
                      qh.weekdays.includes(d)
                        ? 'bg-indigo-600 text-white'
                        : 'border border-[var(--border)] text-[var(--text-muted)]'
                    }`}
                  >
                    {weekdayShortId(d)}
                  </button>
                ))}
              </div>
              <div className="flex items-center gap-2">
                <input
                  type="time"
                  value={qh.start_hhmm}
                  onChange={(e) => setQh({ ...qh, start_hhmm: e.target.value })}
                  className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-1.5 text-xs font-mono"
                />
                <span className="text-xs text-[var(--text-muted)]">sampai</span>
                <input
                  type="time"
                  value={qh.end_hhmm}
                  onChange={(e) => setQh({ ...qh, end_hhmm: e.target.value })}
                  className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-1.5 text-xs font-mono"
                />
                <button
                  type="submit"
                  className="ml-auto rounded-xl bg-indigo-600 px-3.5 py-2 text-xs font-semibold text-white hover:bg-indigo-500"
                >
                  Simpan
                </button>
              </div>
            </form>
          </section>

          <section className="glass-panel rounded-2xl p-5">
            <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <CalendarClock className="h-4 w-4 text-blue-500" />
                <div>
                  <h3 className="text-sm font-bold">Jadwal Mingguan & Pengingat 15 Menit</h3>
                  <p className="text-[11px] text-[var(--text-muted)]">
                    Otomatis memunculkan pengingat di Notch 15 menit sebelum jadwal dimulai
                  </p>
                </div>
              </div>

              <input
                ref={fileRef}
                type="file"
                accept=".xlsx,.xls,.csv,.ods"
                className="hidden"
                onChange={handleImportFileChange}
              />
              <button
                type="button"
                onClick={() => fileRef.current?.click()}
                className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-1.5 text-xs font-semibold hover:bg-[var(--surface-subtle)]"
              >
                <FileSpreadsheet className="h-3.5 w-3.5 text-emerald-500" />
                Impor Excel / CSV
              </button>
            </div>

            <form onSubmit={handleCreateSchedule} className="mb-4 grid grid-cols-2 gap-2 sm:grid-cols-5">
              <input
                type="text"
                placeholder="Kegiatan / Mata Kuliah"
                value={schTitle}
                onChange={(e) => setSchTitle(e.target.value)}
                className="col-span-2 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
              />
              <select
                value={schDay}
                onChange={(e) => setSchDay(Number(e.target.value))}
                className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-2 py-2 text-xs outline-none"
              >
                {[1, 2, 3, 4, 5, 6, 7].map((d) => (
                  <option key={d} value={d}>
                    {weekdayLabelId(d)}
                  </option>
                ))}
              </select>
              <input
                type="time"
                value={schStart}
                onChange={(e) => setSchStart(e.target.value)}
                className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-2 py-2 text-xs font-mono"
              />
              <div className="flex gap-1.5">
                <input
                  type="time"
                  value={schEnd}
                  onChange={(e) => setSchEnd(e.target.value)}
                  className="min-w-0 flex-1 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-2 py-2 text-xs font-mono"
                />
                <button
                  type="submit"
                  className="rounded-xl bg-[var(--primary)] px-3 py-2 text-xs font-semibold text-white"
                >
                  <Plus className="h-3.5 w-3.5" />
                </button>
              </div>
            </form>

            <div className="max-h-[260px] space-y-2 overflow-y-auto pr-1">
              {activeSchedules.length === 0 ? (
                <p className="py-4 text-center text-xs text-[var(--text-muted)]">
                  Belum ada jadwal mingguan. Tambah manual atau impor dari file Excel/CSV.
                </p>
              ) : (
                activeSchedules.map((s) => (
                  <div
                    key={s.id}
                    className="flex items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2"
                  >
                    <div className="min-w-0">
                      <p className="truncate text-xs font-semibold">{s.title}</p>
                      <p className="text-[11px] text-[var(--text-muted)]">
                        {weekdayLabelId(s.day_of_week)} • {s.start_time}–{s.end_time}{' '}
                        {s.location ? `• ${s.location}` : ''}
                      </p>
                    </div>
                    <button
                      type="button"
                      onClick={async () => {
                        await api.deleteScheduleItem(s.id);
                        onRefresh();
                      }}
                      className="rounded-md p-1 text-rose-400 hover:bg-rose-500/15"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                ))
              )}
            </div>
          </section>
        </div>
      </div>
    </div>
  );
};
