import React, { useMemo, useState } from 'react';
import {
  Bell,
  BellOff,
  BellRing,
  CheckCircle2,
  ExternalLink,
  Eye,
  Layers,
  Monitor,
  Play,
  Plus,
  RefreshCw,
  Search,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
} from 'lucide-react';
import { api } from '../api';
import type {
  AppSnapshot,
  NotificationAccessInfo,
  NotificationAppRule,
} from '../types';

interface NotificationSettingsPageProps {
  snapshot: AppSnapshot;
  onRefresh: () => void;
  onNotify: (msg: string) => void;
}

type RuleFilter = 'all' | 'notch_on' | 'notch_off' | 'notch_exclusive';

interface SwitchToggleProps {
  checked: boolean;
  disabled?: boolean;
  label: string;
  accent?: 'primary' | 'emerald' | 'amber';
  onChange: (next: boolean) => void;
}

const SwitchToggle: React.FC<SwitchToggleProps> = ({
  checked,
  disabled = false,
  label,
  accent = 'primary',
  onChange,
}) => {
  const activeBg =
    accent === 'emerald'
      ? 'bg-emerald-500'
      : accent === 'amber'
        ? 'bg-amber-500'
        : 'bg-[var(--primary)]';

  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full border transition-colors duration-200 focus:outline-none focus-visible:ring-2 focus-visible:ring-blue-500 disabled:cursor-not-allowed disabled:opacity-45 ${
        checked
          ? `${activeBg} border-white/25`
          : 'border-[var(--border-strong)] bg-[var(--surface-subtle)]'
      }`}
    >
      <span
        className={`inline-block h-4 w-4 transform rounded-full bg-white shadow-sm transition-transform duration-200 ${
          checked ? 'translate-x-5' : 'translate-x-1'
        }`}
      />
    </button>
  );
};

function describeRoutingEffect(rule: NotificationAppRule): {
  label: string;
  toneClass: string;
} {
  if (rule.show_in_notch && !rule.allow_windows_banner) {
    return {
      label: 'Eksklusif di Dynamic Notch',
      toneClass: 'bg-emerald-500/15 text-emerald-400 border-emerald-500/30',
    };
  }
  if (rule.show_in_notch && rule.allow_windows_banner) {
    return {
      label: 'Notch + Banner Windows',
      toneClass: 'bg-blue-500/15 text-blue-400 border-blue-500/35',
    };
  }
  if (!rule.show_in_notch && rule.allow_windows_banner) {
    return {
      label: 'Hanya Banner Windows',
      toneClass: 'bg-slate-500/15 text-[var(--text-muted)] border-[var(--border)]',
    };
  }
  return {
    label: 'Dibisukan Penuh (Notch & Banner OFF)',
    toneClass: 'bg-rose-500/15 text-rose-400 border-rose-500/30',
  };
}

export const NotificationSettingsPage: React.FC<NotificationSettingsPageProps> = ({
  snapshot,
  onRefresh,
  onNotify,
}) => {
  const [query, setQuery] = useState('');
  const [filter, setFilter] = useState<RuleFilter>('all');
  const [scanning, setScanning] = useState(false);
  const [registeringSparse, setRegisteringSparse] = useState(false);
  const [requestingAccess, setRequestingAccess] = useState(false);
  const [busyAppId, setBusyAppId] = useState<string | null>(null);
  const [showAddCustom, setShowAddCustom] = useState(false);
  const [customAumid, setCustomAumid] = useState('');
  const [customName, setCustomName] = useState('');

  const rules = snapshot.notification_rules ?? [];
  const access: NotificationAccessInfo = snapshot.notification_access ?? {
    has_package_identity: false,
    package_family_name: null,
    access_status: 'no_identity',
    listener_running: false,
    detail: 'Identitas Sparse MSIX belum diaktifkan.',
  };

  const stats = useMemo(() => {
    const total = rules.length;
    const notchOn = rules.filter((r) => r.show_in_notch).length;
    const notchExclusive = rules.filter(
      (r) => r.show_in_notch && !r.allow_windows_banner,
    ).length;
    return { total, notchOn, notchExclusive };
  }, [rules]);

  const filteredRules = useMemo(() => {
    const q = query.trim().toLowerCase();
    return rules.filter((r) => {
      if (filter === 'notch_on' && !r.show_in_notch) return false;
      if (filter === 'notch_off' && r.show_in_notch) return false;
      if (
        filter === 'notch_exclusive' &&
        !(r.show_in_notch && !r.allow_windows_banner)
      ) {
        return false;
      }
      if (!q) return true;
      return (
        r.display_name.toLowerCase().includes(q) ||
        r.app_id.toLowerCase().includes(q)
      );
    });
  }, [rules, query, filter]);

  const handleScanApps = async () => {
    setScanning(true);
    try {
      const updated = await api.scanWindowsNotificationApps();
      onRefresh();
      onNotify(`Pemindaian selesai: ${updated.length} aplikasi Windows terdaftar.`);
    } catch (err) {
      onNotify(`Gagal memindai aplikasi Windows: ${String(err)}`);
    } finally {
      setScanning(false);
    }
  };

  const handleRegisterSparse = async (relaunch: boolean) => {
    setRegisteringSparse(true);
    try {
      await api.registerSparsePackageIdentity(relaunch);
      onRefresh();
      onNotify(
        relaunch
          ? 'Memuat ulang AWAKEN dengan identitas Sparse MSIX...'
          : 'Identitas Sparse MSIX terdaftar di Drive D:. Gunakan tombol Muat Ulang Beridentitas untuk mengaktifkan listener.',
      );
    } catch (err) {
      onNotify(`Gagal registrasi Sparse MSIX: ${String(err)}`);
    } finally {
      setRegisteringSparse(false);
    }
  };

  const handleRequestAccess = async () => {
    setRequestingAccess(true);
    try {
      const res = await api.requestNotificationAccess();
      onRefresh();
      if (res.access_status === 'allowed') {
        onNotify('Izin Akses Notifikasi Windows diaktifkan.');
      } else {
        onNotify(`Status izin notifikasi: ${res.access_status}.`);
      }
    } catch (err) {
      onNotify(String(err));
    } finally {
      setRequestingAccess(false);
    }
  };

  const handleUpdateRule = async (
    rule: NotificationAppRule,
    patch: Partial<NotificationAppRule>,
  ) => {
    setBusyAppId(rule.app_id);
    try {
      const next: NotificationAppRule = { ...rule, ...patch };
      await api.updateNotificationAppRule(next);
      onRefresh();
    } catch (err) {
      onNotify(`Gagal menyimpan aturan ${rule.display_name}: ${String(err)}`);
    } finally {
      setBusyAppId(null);
    }
  };

  const handleTestRule = async (rule: NotificationAppRule) => {
    setBusyAppId(rule.app_id);
    try {
      const msg = await api.simulateAppNotification(rule.app_id);
      onNotify(msg);
    } catch (err) {
      onNotify(`Simulasi gagal: ${String(err)}`);
    } finally {
      setBusyAppId(null);
    }
  };

  const handleAddCustomApp = async (e: React.FormEvent) => {
    e.preventDefault();
    const id = customAumid.trim();
    const name = customName.trim();
    if (!id) return;
    try {
      await api.updateNotificationAppRule({
        app_id: id,
        display_name: name || id,
        show_in_notch: false, // Default tetap OFF sesuai aturan produk
        auto_peek: true,
        allow_windows_banner: true,
        clear_from_action_center: false,
        updated_at: new Date().toISOString(),
      });
      setCustomAumid('');
      setCustomName('');
      setShowAddCustom(false);
      onRefresh();
      onNotify(`Aplikasi "${name || id}" ditambahkan dengan status default Notch = OFF.`);
    } catch (err) {
      onNotify(`Gagal menambah AUMID manual: ${String(err)}`);
    }
  };

  const accessAllowed = access.access_status === 'allowed';

  return (
    <div className="space-y-5">
      {/* Bar Status Izin Notification Access & Sparse MSIX Identity */}
      <section className="glass-panel rounded-2xl p-5">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="flex min-w-0 flex-1 items-start gap-3.5">
            <div
              className={`flex h-11 w-11 shrink-0 items-center justify-center rounded-xl border ${
                accessAllowed
                  ? 'border-emerald-500/35 bg-emerald-500/15 text-emerald-400'
                  : access.has_package_identity
                    ? 'border-amber-500/35 bg-amber-500/15 text-amber-400'
                    : 'border-blue-500/35 bg-blue-500/15 text-blue-400'
              }`}
            >
              {accessAllowed ? (
                <ShieldCheck className="h-5 w-5" />
              ) : (
                <ShieldAlert className="h-5 w-5" />
              )}
            </div>

            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-center gap-2">
                <h2 className="text-base font-bold">
                  Routing Notifikasi Aplikasi Desktop
                </h2>
                <span
                  className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[10px] font-bold uppercase tracking-wide ${
                    accessAllowed
                      ? 'border-emerald-500/35 bg-emerald-500/15 text-emerald-400'
                      : access.has_package_identity
                        ? 'border-amber-500/35 bg-amber-500/15 text-amber-400'
                        : 'border-blue-500/35 bg-blue-500/15 text-blue-400'
                  }`}
                >
                  {accessAllowed
                    ? 'Listener WinRT Aktif'
                    : access.has_package_identity
                      ? 'Menunggu Izin Notifikasi'
                      : 'Mode Konfigurasi Registry'}
                </span>
              </div>
              <p className="mt-1 text-xs leading-relaxed text-[var(--text-secondary)]">
                {access.detail}
              </p>
              {access.package_family_name && (
                <p className="mt-1 font-mono text-[11px] text-[var(--text-muted)]">
                  Identitas Paket: {access.package_family_name} · Binary & DB tetap di Drive D:
                </p>
              )}
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {!access.has_package_identity && (
              <>
                <button
                  type="button"
                  disabled={registeringSparse}
                  onClick={() => handleRegisterSparse(false)}
                  className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs font-semibold transition hover:bg-[var(--primary-soft)] disabled:opacity-50"
                >
                  <Layers className="h-3.5 w-3.5 text-blue-500" />
                  {registeringSparse ? 'Mendaftarkan...' : 'Registrasi Identitas Sparse'}
                </button>
                <button
                  type="button"
                  disabled={registeringSparse}
                  onClick={() => handleRegisterSparse(true)}
                  className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--primary)] px-3.5 py-2 text-xs font-semibold text-white transition hover:opacity-90 disabled:opacity-50"
                >
                  <Sparkles className="h-3.5 w-3.5" />
                  Aktifkan & Muat Ulang
                </button>
              </>
            )}

            {access.has_package_identity && !accessAllowed && (
              <button
                type="button"
                disabled={requestingAccess}
                onClick={handleRequestAccess}
                className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--primary)] px-3.5 py-2 text-xs font-semibold text-white transition hover:opacity-90 disabled:opacity-50"
              >
                <BellRing className="h-3.5 w-3.5" />
                {requestingAccess ? 'Meminta Izin...' : 'Minta Izin Notifikasi'}
              </button>
            )}

            <button
              type="button"
              disabled={scanning}
              onClick={handleScanApps}
              className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs font-semibold transition hover:bg-[var(--surface-subtle)] disabled:opacity-50"
              title="Pindai ulang daftar aplikasi dari Registry Windows"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${scanning ? 'animate-spin' : ''}`} />
              Pindai Aplikasi
            </button>

            <button
              type="button"
              onClick={() =>
                api
                  .openWindowsNotificationSettings()
                  .catch((err) => onNotify(String(err)))
              }
              className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs font-semibold transition hover:bg-[var(--surface-subtle)]"
              title="Buka ms-settings:notifications"
            >
              <ExternalLink className="h-3.5 w-3.5 text-[var(--text-muted)]" />
              Pengaturan Windows
            </button>
          </div>
        </div>
      </section>

      {/* Bento Ringkasan Routing & Kebijakan Anti-Spam */}
      <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-3">
        <div className="glass-card rounded-2xl p-4">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-[var(--text-muted)]">
              Aplikasi Terdeteksi
            </span>
            <Monitor className="h-4 w-4 text-blue-500" />
          </div>
          <p className="mt-1.5 text-2xl font-extrabold tabular-nums">{stats.total}</p>
          <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
            Aplikasi baru otomatis <strong>Notch = OFF</strong> (bebas spam)
          </p>
        </div>

        <div className="glass-card rounded-2xl p-4">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-[var(--text-muted)]">
              Aktif di Dynamic Notch
            </span>
            <Bell className="h-4 w-4 text-emerald-400" />
          </div>
          <p className="mt-1.5 text-2xl font-extrabold tabular-nums text-emerald-400">
            {stats.notchOn}
          </p>
          <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
            {stats.notchExclusive} aplikasi eksklusif di Notch (Banner Windows OFF)
          </p>
        </div>

        <div className="glass-card rounded-2xl p-4">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-[var(--text-muted)]">
              Fullscreen & Quiet Guard
            </span>
            <CheckCircle2 className="h-4 w-4 text-amber-400" />
          </div>
          <p className="mt-1.5 text-sm font-bold">Proteksi Game & Fokus Aktif</p>
          <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
            Saat game fullscreen atau Jam Hening aktif, notifikasi masuk senyap tanpa popup
          </p>
        </div>
      </div>

      {/* Daftar Per-Aplikasi dengan Toggle Independen Notch vs Banner Windows */}
      <section className="glass-panel rounded-2xl p-5">
        <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
          <div className="relative min-w-[240px] flex-1">
            <Search className="pointer-events-none absolute top-1/2 left-3.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Cari aplikasi (mis. WhatsApp, Chrome, Discord, Telegram)..."
              className="glass-input w-full rounded-xl py-2 pr-3 pl-9 text-xs outline-none"
            />
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            {(
              [
                { id: 'all', label: `Semua (${rules.length})` },
                { id: 'notch_on', label: `Notch ON (${stats.notchOn})` },
                { id: 'notch_exclusive', label: `Eksklusif Notch (${stats.notchExclusive})` },
                { id: 'notch_off', label: `Notch OFF (${rules.length - stats.notchOn})` },
              ] as const
            ).map((tab) => (
              <button
                key={tab.id}
                type="button"
                onClick={() => setFilter(tab.id)}
                className={`rounded-xl px-3 py-1.5 text-xs font-semibold transition ${
                  filter === tab.id
                    ? 'bg-[var(--primary)] text-white'
                    : 'border border-[var(--border)] bg-[var(--surface-elevated)] text-[var(--text-secondary)] hover:bg-[var(--surface-subtle)]'
                }`}
              >
                {tab.label}
              </button>
            ))}

            <button
              type="button"
              onClick={() => setShowAddCustom((v) => !v)}
              className="inline-flex items-center gap-1 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-2.5 py-1.5 text-xs font-semibold text-[var(--text-secondary)] hover:bg-[var(--primary-soft)] hover:text-[var(--primary)]"
              title="Tambahkan AUMID aplikasi secara manual"
            >
              <Plus className="h-3.5 w-3.5" />
              AUMID
            </button>
          </div>
        </div>

        {showAddCustom && (
          <form
            onSubmit={handleAddCustomApp}
            className="mb-4 grid grid-cols-1 gap-2 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] p-3 sm:grid-cols-7"
          >
            <input
              type="text"
              value={customName}
              onChange={(e) => setCustomName(e.target.value)}
              placeholder="Nama Tampilan (mis. WhatsApp)"
              className="glass-input rounded-xl px-3 py-2 text-xs outline-none sm:col-span-2"
            />
            <input
              type="text"
              value={customAumid}
              onChange={(e) => setCustomAumid(e.target.value)}
              placeholder="AppUserModelId (mis. 5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App)"
              className="glass-input rounded-xl px-3 py-2 font-mono text-xs outline-none sm:col-span-4"
            />
            <button
              type="submit"
              className="rounded-xl bg-[var(--primary)] px-3 py-2 text-xs font-semibold text-white hover:opacity-90"
            >
              Tambahkan
            </button>
          </form>
        )}

        {/* Header Kolom pada Layar Lebar */}
        <div className="mb-2 hidden grid-cols-12 items-center gap-3 px-3.5 text-[11px] font-bold uppercase tracking-wider text-[var(--text-muted)] lg:grid">
          <div className="col-span-5">Aplikasi & Efek Routing</div>
          <div className="col-span-2 text-center">Tampil di Notch</div>
          <div className="col-span-2 text-center">Banner Windows</div>
          <div className="col-span-2 text-center">Auto-Peek 4.5d</div>
          <div className="col-span-1 text-right">Uji</div>
        </div>

        {filteredRules.length === 0 ? (
          <div className="flex flex-col items-center justify-center rounded-2xl border border-dashed border-[var(--border)] py-10 text-center">
            <BellOff className="mb-2 h-6 w-6 text-[var(--text-muted)] opacity-60" />
            <p className="text-sm font-semibold">Tidak ada aplikasi yang cocok</p>
            <p className="mt-1 text-xs text-[var(--text-muted)]">
              Klik &ldquo;Pindai Aplikasi&rdquo; di atas atau ubah kata kunci pencarian.
            </p>
          </div>
        ) : (
          <div className="max-h-[460px] space-y-2 overflow-y-auto pr-1">
            {filteredRules.map((rule) => {
              const effect = describeRoutingEffect(rule);
              const isBusy = busyAppId === rule.app_id;
              const initial = (rule.display_name.trim()[0] ?? 'A').toUpperCase();

              return (
                <div
                  key={rule.app_id}
                  className={`grid grid-cols-1 items-center gap-3 rounded-xl border px-3.5 py-3 transition lg:grid-cols-12 ${
                    rule.show_in_notch
                      ? 'border-blue-500/40 bg-[var(--surface-elevated)]'
                      : 'border-[var(--border)] bg-[var(--surface-elevated)]/75'
                  }`}
                >
                  {/* Nama Aplikasi + AUMID + Lencana Efek */}
                  <div className="flex min-w-0 items-center gap-3 lg:col-span-5">
                    <div
                      className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-xl text-xs font-extrabold ${
                        rule.show_in_notch
                          ? 'bg-blue-500/20 text-blue-400'
                          : 'bg-[var(--surface-subtle)] text-[var(--text-muted)]'
                      }`}
                    >
                      {initial}
                    </div>
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <p className="truncate text-xs font-bold">{rule.display_name}</p>
                        <span
                          className={`rounded-full border px-2 py-0.5 text-[10px] font-semibold ${effect.toneClass}`}
                        >
                          {effect.label}
                        </span>
                      </div>
                      <div className="mt-0.5 flex flex-wrap items-center gap-2">
                        <p
                          className="max-w-[260px] truncate font-mono text-[10px] text-[var(--text-muted)]"
                          title={rule.app_id}
                        >
                          {rule.app_id}
                        </p>
                        {rule.show_in_notch && (
                          <label className="inline-flex cursor-pointer items-center gap-1 text-[10px] text-[var(--text-secondary)]">
                            <input
                              type="checkbox"
                              checked={rule.clear_from_action_center}
                              disabled={isBusy}
                              onChange={(e) =>
                                handleUpdateRule(rule, {
                                  clear_from_action_center: e.target.checked,
                                })
                              }
                            />
                            Bersihkan dari Action Center
                          </label>
                        )}
                      </div>
                    </div>
                  </div>

                  {/* Toggle 1: Tampil di Dynamic Notch */}
                  <div className="flex items-center justify-between gap-2 lg:col-span-2 lg:justify-center">
                    <span className="text-xs text-[var(--text-secondary)] lg:hidden">
                      Tampil di Dynamic Notch
                    </span>
                    <SwitchToggle
                      checked={rule.show_in_notch}
                      disabled={isBusy}
                      accent="emerald"
                      label={`Tampilkan ${rule.display_name} di Dynamic Notch`}
                      onChange={(val) =>
                        handleUpdateRule(rule, { show_in_notch: val })
                      }
                    />
                  </div>

                  {/* Toggle 2: Banner Windows (Registry ShowBanner) */}
                  <div className="flex items-center justify-between gap-2 lg:col-span-2 lg:justify-center">
                    <span className="text-xs text-[var(--text-secondary)] lg:hidden">
                      Banner Popup Windows
                    </span>
                    <SwitchToggle
                      checked={rule.allow_windows_banner}
                      disabled={isBusy}
                      accent="primary"
                      label={`Izinkan Banner Popup Windows untuk ${rule.display_name}`}
                      onChange={(val) =>
                        handleUpdateRule(rule, { allow_windows_banner: val })
                      }
                    />
                  </div>

                  {/* Toggle 3: Auto-Peek 4.5 detik */}
                  <div className="flex items-center justify-between gap-2 lg:col-span-2 lg:justify-center">
                    <span className="flex items-center gap-1 text-xs text-[var(--text-secondary)] lg:hidden">
                      <Eye className="h-3.5 w-3.5" />
                      Auto-Peek 4.5 dtk
                    </span>
                    <SwitchToggle
                      checked={rule.auto_peek}
                      disabled={isBusy || !rule.show_in_notch}
                      accent="amber"
                      label={`Auto-Peek Dynamic Notch untuk ${rule.display_name}`}
                      onChange={(val) =>
                        handleUpdateRule(rule, { auto_peek: val })
                      }
                    />
                  </div>

                  {/* Tombol Uji Simulasi Routing */}
                  <div className="flex justify-end lg:col-span-1">
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={() => handleTestRule(rule)}
                      className="inline-flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 py-1 text-[11px] font-semibold text-[var(--text-secondary)] transition hover:border-blue-500/50 hover:bg-[var(--primary-soft)] hover:text-[var(--primary)] disabled:opacity-45"
                      title={`Simulasikan notifikasi masuk dari ${rule.display_name}`}
                    >
                      <Play className="h-3 w-3" />
                      Uji
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
};
