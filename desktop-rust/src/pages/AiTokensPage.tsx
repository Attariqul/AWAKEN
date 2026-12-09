import React, { useEffect, useMemo, useState } from 'react';
import {
  Activity,
  AlertTriangle,
  Bot,
  CheckCircle2,
  Cpu,
  Edit3,
  Eye,
  EyeOff,
  KeyRound,
  Layers,
  Plus,
  RefreshCw,
  ShieldCheck,
  Trash2,
  Zap,
} from 'lucide-react';
import {
  Area,
  AreaChart,
  CartesianGrid,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { api, formatRelativeTime } from '../api';
import { AI_PROVIDER_VISUAL, AiProviderIcon } from '../components/AiProviderIcon';
import type {
  AiAccountWithLatest,
  AiProviderAccountInput,
  AiProviderId,
  AiUsageSnapshot,
  AppSnapshot,
} from '../types';

interface AiTokensPageProps {
  snapshot: AppSnapshot;
  onRefresh: () => void;
  onNotify: (msg: string) => void;
}

interface ProviderMeta {
  id: AiProviderId;
  name: string;
  badge: string;
  defaultBaseUrl: string;
  keyHint: string;
  note: string;
  supportsBudget: boolean;
  supportsOrg: boolean;
}

const PROVIDERS: ProviderMeta[] = [
  {
    id: 'openrouter',
    name: 'OpenRouter',
    badge: 'Saldo Kredit USD',
    defaultBaseUrl: 'https://openrouter.ai/api/v1',
    keyHint: 'sk-or-v1-...',
    note: 'Membaca sisa kredit & pemakaian langsung dari endpoint /credits dan /auth/key.',
    supportsBudget: true,
    supportsOrg: false,
  },
  {
    id: 'deepseek',
    name: 'DeepSeek',
    badge: 'Saldo Kredit USD',
    defaultBaseUrl: 'https://api.deepseek.com',
    keyHint: 'sk-...',
    note: 'Membaca total_balance, granted_balance, dan topped_up_balance dari /user/balance.',
    supportsBudget: true,
    supportsOrg: false,
  },
  {
    id: 'openai_admin',
    name: 'OpenAI Admin',
    badge: 'Spend & Token Bulanan',
    defaultBaseUrl: 'https://api.openai.com/v1',
    keyHint: 'sk-admin-...',
    note: 'Wajib memakai Admin API Key (sk-admin-...) untuk endpoint /organization/costs & usage.',
    supportsBudget: true,
    supportsOrg: true,
  },
  {
    id: 'anthropic_admin',
    name: 'Anthropic Admin',
    badge: 'Spend & Token Bulanan',
    defaultBaseUrl: 'https://api.anthropic.com/v1',
    keyHint: 'sk-ant-admin...',
    note: 'Wajib memakai Admin API Key (sk-ant-admin...) untuk cost_report & usage_report.',
    supportsBudget: true,
    supportsOrg: false,
  },
  {
    id: 'groq',
    name: 'Groq',
    badge: 'Rate Limit Token',
    defaultBaseUrl: 'https://api.groq.com/openai/v1',
    keyHint: 'gsk_...',
    note: 'Memeriksa sisa token/request real-time dari header x-ratelimit-* tanpa membakar token.',
    supportsBudget: false,
    supportsOrg: false,
  },
  {
    id: 'gemini',
    name: 'Gemini API',
    badge: 'Koneksi & Kuota',
    defaultBaseUrl: 'https://generativelanguage.googleapis.com/v1beta',
    keyHint: 'AIza...',
    note: 'Memvalidasi key & membaca header rate limit bila tersedia; isi Kuota Token/Budget untuk tracking.',
    supportsBudget: true,
    supportsOrg: false,
  },
];

const PROVIDER_MAP = Object.fromEntries(PROVIDERS.map((p) => [p.id, p])) as Record<
  AiProviderId,
  ProviderMeta
>;

function formatUsd(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return '—';
  return `$${value.toFixed(value >= 10 ? 2 : 3)}`;
}

function formatCompactTokens(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return '—';
  if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(2)}M`;
  if (value >= 1_000) return `${(value / 1_000).toFixed(1)}K`;
  return `${Math.round(value)}`;
}

function barColorClass(pct: number | null, threshold: number, isError: boolean): string {
  if (isError) return 'bg-rose-500';
  if (pct === null) return 'bg-blue-500';
  if (pct <= Math.min(10, threshold)) return 'bg-rose-500';
  if (pct <= threshold) return 'bg-amber-500';
  return 'bg-gradient-to-r from-blue-600 to-sky-400';
}

export const AiTokensPage: React.FC<AiTokensPageProps> = ({
  snapshot,
  onRefresh,
  onNotify,
}) => {
  const accounts = snapshot.ai_accounts ?? [];

  const [showForm, setShowForm] = useState(accounts.length === 0);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [provider, setProvider] = useState<AiProviderId>('openrouter');
  const [label, setLabel] = useState('');
  const [apiKey, setApiKey] = useState('');
  const [showKey, setShowKey] = useState(false);
  const [baseUrl, setBaseUrl] = useState('');
  const [orgId, setOrgId] = useState('');
  const [monthlyBudgetUsd, setMonthlyBudgetUsd] = useState('');
  const [tokenQuotaLimit, setTokenQuotaLimit] = useState('');
  const [alertThresholdPct, setAlertThresholdPct] = useState('20');
  const [refreshIntervalSec, setRefreshIntervalSec] = useState('300');
  const [enabled, setEnabled] = useState(true);

  const [testing, setTesting] = useState(false);
  const [saving, setSaving] = useState(false);
  const [refreshingAll, setRefreshingAll] = useState(false);
  const [refreshingId, setRefreshingId] = useState<string | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [probeResult, setProbeResult] = useState<AiUsageSnapshot | null>(null);

  const [selectedHistoryId, setSelectedHistoryId] = useState<string | null>(
    accounts[0]?.account.id ?? null,
  );
  const [history, setHistory] = useState<AiUsageSnapshot[]>([]);
  const [loadingHistory, setLoadingHistory] = useState(false);

  useEffect(() => {
    if (!selectedHistoryId && accounts.length > 0) {
      setSelectedHistoryId(accounts[0].account.id);
    } else if (
      selectedHistoryId &&
      !accounts.some((item) => item.account.id === selectedHistoryId)
    ) {
      setSelectedHistoryId(accounts[0]?.account.id ?? null);
    }
  }, [accounts, selectedHistoryId]);

  useEffect(() => {
    if (!selectedHistoryId) {
      setHistory([]);
      return;
    }
    let cancelled = false;
    setLoadingHistory(true);
    api
      .getAiUsageHistory(selectedHistoryId, 30)
      .then((rows) => {
        if (!cancelled) setHistory(rows);
      })
      .catch(() => {
        if (!cancelled) setHistory([]);
      })
      .finally(() => {
        if (!cancelled) setLoadingHistory(false);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedHistoryId, accounts]);

  const totals = useMemo(() => {
    let totalBalanceUsd = 0;
    let totalSpentUsd = 0;
    let healthyCount = 0;
    let warningCount = 0;
    let errorCount = 0;

    for (const item of accounts) {
      const latest = item.latest;
      if (!latest) continue;
      if (typeof latest.balance_usd === 'number' && Number.isFinite(latest.balance_usd)) {
        totalBalanceUsd += latest.balance_usd;
      }
      if (typeof latest.spent_usd === 'number' && Number.isFinite(latest.spent_usd)) {
        totalSpentUsd += latest.spent_usd;
      }
      if (latest.status === 'error') {
        errorCount += 1;
      } else if (
        latest.remaining_pct !== null &&
        latest.remaining_pct <= item.account.alert_threshold_pct
      ) {
        warningCount += 1;
      } else if (latest.status === 'ok') {
        healthyCount += 1;
      }
    }
    return {
      totalBalanceUsd,
      totalSpentUsd,
      healthyCount,
      warningCount,
      errorCount,
    };
  }, [accounts]);

  const resetForm = () => {
    setEditingId(null);
    setProvider('openrouter');
    setLabel('');
    setApiKey('');
    setShowKey(false);
    setBaseUrl('');
    setOrgId('');
    setMonthlyBudgetUsd('');
    setTokenQuotaLimit('');
    setAlertThresholdPct('20');
    setRefreshIntervalSec('300');
    setEnabled(true);
    setProbeResult(null);
  };

  const startEdit = (item: AiAccountWithLatest) => {
    const a = item.account;
    setEditingId(a.id);
    setProvider(a.provider);
    setLabel(a.label);
    setApiKey('');
    setShowKey(false);
    setBaseUrl(a.base_url ?? '');
    setOrgId(a.org_or_project_id ?? '');
    setMonthlyBudgetUsd(a.monthly_budget_usd ? String(a.monthly_budget_usd) : '');
    setTokenQuotaLimit(a.token_quota_limit ? String(a.token_quota_limit) : '');
    setAlertThresholdPct(String(a.alert_threshold_pct));
    setRefreshIntervalSec(String(a.refresh_interval_sec));
    setEnabled(a.enabled);
    setProbeResult(null);
    setShowForm(true);
  };

  const buildInput = (): AiProviderAccountInput => ({
    id: editingId,
    provider,
    label: label.trim() || PROVIDER_MAP[provider].name,
    api_key: apiKey.trim() || null,
    base_url: baseUrl.trim() || null,
    org_or_project_id: orgId.trim() || null,
    monthly_budget_usd: monthlyBudgetUsd ? Number(monthlyBudgetUsd) || null : null,
    token_quota_limit: tokenQuotaLimit ? Math.round(Number(tokenQuotaLimit)) || null : null,
    alert_threshold_pct: alertThresholdPct ? Number(alertThresholdPct) || 20 : 20,
    refresh_interval_sec: refreshIntervalSec ? Number(refreshIntervalSec) || 300 : 300,
    enabled,
  });

  const handleTestConnection = async () => {
    if (!apiKey.trim() && !editingId) {
      onNotify('Masukkan API Key terlebih dahulu sebelum menguji koneksi.');
      return;
    }
    setTesting(true);
    setProbeResult(null);
    try {
      const res = await api.testAiAccountConnection(buildInput());
      setProbeResult(res);
      if (res.status === 'ok') {
        onNotify(`Koneksi ${PROVIDER_MAP[provider].name} berhasil!`);
      } else {
        onNotify(res.error_message || 'Uji koneksi gagal.');
      }
    } catch (err) {
      onNotify(`Uji koneksi gagal: ${String(err)}`);
    } finally {
      setTesting(false);
    }
  };

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!label.trim()) {
      onNotify('Nama/label akun wajib diisi.');
      return;
    }
    if (!editingId && !apiKey.trim()) {
      onNotify('API Key wajib diisi untuk akun AI baru.');
      return;
    }
    setSaving(true);
    try {
      const saved = await api.saveAiAccount(buildInput());
      onNotify(`Akun AI "${saved.label}" tersimpan aman di Credential Vault.`);
      setSelectedHistoryId(saved.id);
      resetForm();
      setShowForm(false);
      onRefresh();
    } catch (err) {
      onNotify(`Gagal menyimpan akun AI: ${String(err)}`);
    } finally {
      setSaving(false);
    }
  };

  const handleRefreshOne = async (id: string) => {
    setRefreshingId(id);
    try {
      const snap = await api.refreshAiAccount(id);
      onRefresh();
      if (snap.status === 'ok') {
        onNotify('Snapshot kuota AI diperbarui.');
      } else {
        onNotify(snap.error_message || 'Gagal menyegarkan kuota AI.');
      }
    } catch (err) {
      onNotify(`Gagal menyegarkan akun: ${String(err)}`);
    } finally {
      setRefreshingId(null);
    }
  };

  const handleRefreshAll = async () => {
    setRefreshingAll(true);
    try {
      const count = await api.refreshAllAiAccounts();
      onRefresh();
      onNotify(`${count} akun AI aktif berhasil disegarkan.`);
    } catch (err) {
      onNotify(`Gagal refresh semua akun: ${String(err)}`);
    } finally {
      setRefreshingAll(false);
    }
  };

  const handleToggleEnabled = async (item: AiAccountWithLatest) => {
    const a = item.account;
    try {
      await api.saveAiAccount({
        id: a.id,
        provider: a.provider,
        label: a.label,
        api_key: null,
        base_url: a.base_url,
        org_or_project_id: a.org_or_project_id,
        monthly_budget_usd: a.monthly_budget_usd,
        token_quota_limit: a.token_quota_limit,
        alert_threshold_pct: a.alert_threshold_pct,
        refresh_interval_sec: a.refresh_interval_sec,
        enabled: !a.enabled,
      });
      onRefresh();
    } catch (err) {
      onNotify(`Gagal mengubah status akun: ${String(err)}`);
    }
  };

  const handleDelete = async (id: string) => {
    if (confirmDeleteId !== id) {
      setConfirmDeleteId(id);
      return;
    }
    try {
      await api.deleteAiAccount(id);
      setConfirmDeleteId(null);
      if (editingId === id) resetForm();
      onRefresh();
      onNotify('Akun AI dan secret key di vault berhasil dihapus.');
    } catch (err) {
      onNotify(`Gagal menghapus akun: ${String(err)}`);
    }
  };

  const chartData = useMemo(() => {
    return history.map((h) => {
      const d = new Date(h.fetched_at);
      const timeLabel = Number.isNaN(d.getTime())
        ? h.fetched_at.slice(11, 16)
        : d.toLocaleTimeString('id-ID', { hour: '2-digit', minute: '2-digit' });
      const metricValue =
        typeof h.remaining_pct === 'number'
          ? Number(h.remaining_pct.toFixed(1))
          : typeof h.balance_usd === 'number'
            ? Number(h.balance_usd.toFixed(2))
            : typeof h.spent_usd === 'number'
              ? Number(h.spent_usd.toFixed(2))
              : 0;
      return {
        time: timeLabel,
        value: metricValue,
        balance: h.balance_usd,
        spent: h.spent_usd,
        remaining_pct: h.remaining_pct,
      };
    });
  }, [history]);

  const selectedMeta = PROVIDER_MAP[provider];
  const selectedHistoryAccount = accounts.find((a) => a.account.id === selectedHistoryId);

  return (
    <div className="space-y-5">
      {/* Header & KPI Bar */}
      <div className="glass-panel flex flex-wrap items-center justify-between gap-4 rounded-2xl p-5">
        <div>
          <div className="flex items-center gap-2">
            <span className="inline-flex h-8 w-8 items-center justify-center rounded-xl bg-blue-500/15 text-blue-400">
              <Cpu className="h-4 w-4" />
            </span>
            <div>
              <h2 className="text-lg font-bold tracking-tight">AI Token & Kuota Online</h2>
              <p className="text-xs text-[var(--text-muted)]">
                Pantau sisa kredit USD, spend bulanan, dan rate-limit token AI. API Key disimpan terenkripsi di Windows Credential Vault lokal.
              </p>
            </div>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={handleRefreshAll}
            disabled={refreshingAll || accounts.length === 0}
            className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3.5 py-2 text-xs font-semibold transition hover:border-[var(--primary)]/50 disabled:opacity-50"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${refreshingAll ? 'animate-spin' : ''}`} />
            Refresh Semua
          </button>
          <button
            type="button"
            onClick={() => {
              if (showForm && editingId) {
                resetForm();
              } else {
                setShowForm((prev) => !prev);
              }
            }}
            className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--primary)] px-4 py-2 text-xs font-semibold text-white transition hover:opacity-90"
          >
            <Plus className="h-3.5 w-3.5" />
            {showForm ? 'Tutup Form' : 'Tambah Akun AI'}
          </button>
        </div>
      </div>

      {/* KPI Summary Grid */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <div className="glass-card rounded-2xl p-4">
          <div className="flex items-center justify-between text-xs text-[var(--text-muted)]">
            <span>Total Saldo Kredit</span>
            <Zap className="h-4 w-4 text-blue-400" />
          </div>
          <p className="mt-1.5 text-2xl font-bold tabular-nums">
            {formatUsd(totals.totalBalanceUsd)}
          </p>
          <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
            Akumulasi saldo dari akun berbasis kredit USD
          </p>
        </div>

        <div className="glass-card rounded-2xl p-4">
          <div className="flex items-center justify-between text-xs text-[var(--text-muted)]">
            <span>Pemakaian Tercatat</span>
            <Activity className="h-4 w-4 text-amber-400" />
          </div>
          <p className="mt-1.5 text-2xl font-bold tabular-nums">
            {formatUsd(totals.totalSpentUsd)}
          </p>
          <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
            Spend bulanan / kumulatif yang dilaporkan provider
          </p>
        </div>

        <div className="glass-card rounded-2xl p-4">
          <div className="flex items-center justify-between text-xs text-[var(--text-muted)]">
            <span>Status Akun Terhubung</span>
            <ShieldCheck className="h-4 w-4 text-emerald-400" />
          </div>
          <div className="mt-1.5 flex items-baseline gap-2">
            <span className="text-2xl font-bold tabular-nums">{accounts.length}</span>
            <span className="text-xs text-[var(--text-muted)]">akun</span>
          </div>
          <div className="mt-1 flex flex-wrap gap-2 text-[11px]">
            <span className="text-emerald-400">{totals.healthyCount} sehat</span>
            {totals.warningCount > 0 && (
              <span className="text-amber-400">· {totals.warningCount} menipis</span>
            )}
            {totals.errorCount > 0 && (
              <span className="text-rose-400">· {totals.errorCount} error</span>
            )}
          </div>
        </div>
      </div>

      {/* Add / Edit Account Form */}
      {showForm && (
        <form onSubmit={handleSave} className="glass-panel rounded-2xl p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] pb-3">
            <div>
              <h3 className="text-sm font-bold">
                {editingId ? 'Edit Akun Provider AI' : 'Hubungkan Akun Provider AI Baru'}
              </h3>
              <p className="text-[11px] text-[var(--text-muted)]">{selectedMeta.note}</p>
            </div>
            <span className="rounded-lg bg-blue-500/15 px-2.5 py-1 text-[11px] font-semibold text-blue-400">
              {selectedMeta.badge}
            </span>
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
            <div>
              <label className="mb-1 block text-[11px] font-semibold text-[var(--text-secondary)]">
                Provider AI
              </label>
              <select
                value={provider}
                onChange={(e) => {
                  setProvider(e.target.value as AiProviderId);
                  setProbeResult(null);
                }}
                className="w-full rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
              >
                {PROVIDERS.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name} ({p.badge})
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label className="mb-1 block text-[11px] font-semibold text-[var(--text-secondary)]">
                Label Akun
              </label>
              <input
                type="text"
                placeholder={`Contoh: ${selectedMeta.name} Utama`}
                value={label}
                onChange={(e) => setLabel(e.target.value)}
                className="w-full rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
              />
            </div>

            <div>
              <label className="mb-1 block text-[11px] font-semibold text-[var(--text-secondary)]">
                {editingId ? 'API Key Baru (kosongkan jika tetap)' : 'API Key'}
              </label>
              <div className="relative">
                <KeyRound className="pointer-events-none absolute left-3 top-2.5 h-3.5 w-3.5 text-[var(--text-muted)]" />
                <input
                  type={showKey ? 'text' : 'password'}
                  placeholder={selectedMeta.keyHint}
                  value={apiKey}
                  onChange={(e) => setApiKey(e.target.value)}
                  className="w-full rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] py-2 pl-8 pr-8 text-xs outline-none"
                />
                <button
                  type="button"
                  onClick={() => setShowKey((s) => !s)}
                  className="absolute right-2.5 top-2 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                  title={showKey ? 'Sembunyikan' : 'Tampilkan'}
                >
                  {showKey ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
                </button>
              </div>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-4">
            <div>
              <label className="mb-1 block text-[11px] font-semibold text-[var(--text-secondary)]">
                Budget Bulanan USD (Opsional)
              </label>
              <input
                type="number"
                step="0.01"
                min="0"
                placeholder="Contoh: 25"
                value={monthlyBudgetUsd}
                onChange={(e) => setMonthlyBudgetUsd(e.target.value)}
                className="w-full rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
              />
            </div>

            <div>
              <label className="mb-1 block text-[11px] font-semibold text-[var(--text-secondary)]">
                Kuota Token Target (Opsional)
              </label>
              <input
                type="number"
                min="0"
                placeholder="Contoh: 1000000"
                value={tokenQuotaLimit}
                onChange={(e) => setTokenQuotaLimit(e.target.value)}
                className="w-full rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
              />
            </div>

            <div>
              <label className="mb-1 block text-[11px] font-semibold text-[var(--text-secondary)]">
                Ambang Notifikasi Notch (%)
              </label>
              <input
                type="number"
                min="1"
                max="99"
                value={alertThresholdPct}
                onChange={(e) => setAlertThresholdPct(e.target.value)}
                className="w-full rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
              />
            </div>

            <div>
              <label className="mb-1 block text-[11px] font-semibold text-[var(--text-secondary)]">
                Interval Polling Otomatis
              </label>
              <select
                value={refreshIntervalSec}
                onChange={(e) => setRefreshIntervalSec(e.target.value)}
                className="w-full rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
              >
                <option value="60">Setiap 1 menit</option>
                <option value="300">Setiap 5 menit</option>
                <option value="900">Setiap 15 menit</option>
                <option value="3600">Setiap 1 jam</option>
              </select>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <div>
              <label className="mb-1 block text-[11px] font-semibold text-[var(--text-secondary)]">
                Custom Base URL (Opsional)
              </label>
              <input
                type="text"
                placeholder={selectedMeta.defaultBaseUrl}
                value={baseUrl}
                onChange={(e) => setBaseUrl(e.target.value)}
                className="w-full rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
              />
            </div>
            {selectedMeta.supportsOrg ? (
              <div>
                <label className="mb-1 block text-[11px] font-semibold text-[var(--text-secondary)]">
                  OpenAI Organization ID (Opsional)
                </label>
                <input
                  type="text"
                  placeholder="org-..."
                  value={orgId}
                  onChange={(e) => setOrgId(e.target.value)}
                  className="w-full rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
                />
              </div>
            ) : (
              <div className="flex items-end pb-1">
                <label className="inline-flex cursor-pointer items-center gap-2 text-xs font-medium">
                  <input
                    type="checkbox"
                    checked={enabled}
                    onChange={(e) => setEnabled(e.target.checked)}
                    className="h-4 w-4 rounded accent-[var(--primary)]"
                  />
                  Aktifkan polling background & tampilkan di Dynamic Notch
                </label>
              </div>
            )}
          </div>

          {probeResult && (
            <div
              className={`rounded-xl border p-3 text-xs ${
                probeResult.status === 'ok'
                  ? 'border-emerald-500/30 bg-emerald-500/10 text-emerald-300'
                  : 'border-rose-500/30 bg-rose-500/10 text-rose-300'
              }`}
            >
              {probeResult.status === 'ok' ? (
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="flex items-center gap-1.5 font-semibold">
                    <CheckCircle2 className="h-4 w-4" />
                    Uji koneksi berhasil ({probeResult.metric_kind})
                  </span>
                  <span className="tabular-nums">
                    Saldo: {formatUsd(probeResult.balance_usd)} · Spend:{' '}
                    {formatUsd(probeResult.spent_usd)} · Sisa Token:{' '}
                    {formatCompactTokens(probeResult.tokens_remaining)}
                    {probeResult.remaining_pct !== null
                      ? ` (${probeResult.remaining_pct.toFixed(1)}%)`
                      : ''}
                  </span>
                </div>
              ) : (
                <div className="flex items-center gap-1.5">
                  <AlertTriangle className="h-4 w-4 shrink-0" />
                  <span>{probeResult.error_message || 'Koneksi ditolak provider.'}</span>
                </div>
              )}
            </div>
          )}

          <div className="flex flex-wrap items-center justify-end gap-2 pt-1">
            {editingId && (
              <button
                type="button"
                onClick={resetForm}
                className="rounded-xl border border-[var(--border)] px-3.5 py-2 text-xs font-semibold hover:bg-[var(--surface-subtle)]"
              >
                Batal Edit
              </button>
            )}
            <button
              type="button"
              onClick={handleTestConnection}
              disabled={testing}
              className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3.5 py-2 text-xs font-semibold transition hover:border-[var(--primary)]/50 disabled:opacity-50"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${testing ? 'animate-spin' : ''}`} />
              {testing ? 'Menguji...' : 'Uji Koneksi'}
            </button>
            <button
              type="submit"
              disabled={saving}
              className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--primary)] px-4 py-2 text-xs font-semibold text-white transition hover:opacity-90 disabled:opacity-50"
            >
              <ShieldCheck className="h-3.5 w-3.5" />
              {saving ? 'Menyimpan...' : editingId ? 'Simpan Perubahan' : 'Simpan & Sinkronkan'}
            </button>
          </div>
        </form>
      )}

      {/* Account Bento Cards */}
      {accounts.length === 0 ? (
        <div className="glass-panel flex flex-col items-center justify-center rounded-2xl p-10 text-center">
          <Bot className="mb-3 h-10 w-10 text-blue-400 opacity-80" />
          <h3 className="text-sm font-bold">Belum ada akun AI yang terhubung</h3>
          <p className="mt-1 max-w-md text-xs text-[var(--text-muted)]">
            Tambahkan API Key OpenRouter, DeepSeek, OpenAI Admin, Anthropic Admin, Groq, atau Gemini di form atas untuk memantau saldo kredit dan sisa token Anda secara langsung.
          </p>
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
          {accounts.map((item) => {
            const { account, latest } = item;
            const meta = PROVIDER_MAP[account.provider] ?? PROVIDERS[0];
            const isError = latest?.status === 'error';
            const pct = latest?.remaining_pct ?? null;
            const isLow = pct !== null && pct <= account.alert_threshold_pct;
            const isSelected = selectedHistoryId === account.id;

            return (
              <div
                key={account.id}
                className={`glass-panel flex flex-col justify-between rounded-2xl p-4 transition ${
                  isSelected ? 'ring-1 ring-[var(--primary)]/60' : ''
                } ${!account.enabled ? 'opacity-65' : ''}`}
              >
                <div>
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span
                          className={`inline-flex items-center gap-1 rounded-lg bg-blue-500/15 px-2 py-0.5 text-[10px] font-bold uppercase tracking-wider ${
                            AI_PROVIDER_VISUAL[account.provider]?.colorClass ?? 'text-blue-400'
                          }`}
                        >
                          <AiProviderIcon provider={account.provider} className="h-3 w-3" />
                          {meta.name}
                        </span>
                        <span
                          className={`rounded-lg px-2 py-0.5 text-[10px] font-semibold ${
                            !account.enabled
                              ? 'bg-slate-500/20 text-slate-400'
                              : isError
                                ? 'bg-rose-500/15 text-rose-400'
                                : isLow
                                  ? 'bg-amber-500/15 text-amber-400'
                                  : 'bg-emerald-500/15 text-emerald-400'
                          }`}
                        >
                          {!account.enabled
                            ? 'Nonaktif'
                            : isError
                              ? 'Error'
                              : isLow
                                ? 'Kuota Menipis'
                                : latest
                                  ? 'Online'
                                  : 'Menunggu Poll'}
                        </span>
                      </div>
                      <h3 className="mt-1.5 text-sm font-bold">{account.label}</h3>
                      <p className="font-mono text-[10px] text-[var(--text-muted)]">
                        Key: {account.api_key_masked || '••••••••'} · Poll{' '}
                        {Math.round(account.refresh_interval_sec / 60)}m
                      </p>
                    </div>

                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        onClick={() => handleRefreshOne(account.id)}
                        disabled={refreshingId === account.id}
                        title="Refresh sekarang"
                        className="rounded-lg border border-[var(--border)] bg-[var(--surface-elevated)] p-1.5 text-[var(--text-secondary)] hover:text-[var(--text-primary)] disabled:opacity-50"
                      >
                        <RefreshCw
                          className={`h-3.5 w-3.5 ${
                            refreshingId === account.id ? 'animate-spin' : ''
                          }`}
                        />
                      </button>
                      <button
                        type="button"
                        onClick={() => startEdit(item)}
                        title="Edit akun"
                        className="rounded-lg border border-[var(--border)] bg-[var(--surface-elevated)] p-1.5 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      >
                        <Edit3 className="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={() => handleDelete(account.id)}
                        title={
                          confirmDeleteId === account.id
                            ? 'Klik sekali lagi untuk konfirmasi hapus'
                            : 'Hapus akun'
                        }
                        className={`rounded-lg border p-1.5 transition ${
                          confirmDeleteId === account.id
                            ? 'border-rose-500 bg-rose-500/20 text-rose-400'
                            : 'border-[var(--border)] bg-[var(--surface-elevated)] text-[var(--text-muted)] hover:text-rose-400'
                        }`}
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>

                  {/* Progress Bar */}
                  <div className="mt-3">
                    <div className="mb-1 flex items-center justify-between text-[11px]">
                      <span className="text-[var(--text-muted)]">
                        Sisa Kuota (ambang {account.alert_threshold_pct.toFixed(0)}%)
                      </span>
                      <span className="font-bold tabular-nums">
                        {pct !== null ? `${pct.toFixed(1)}%` : 'Terverifikasi'}
                      </span>
                    </div>
                    <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--surface-subtle)]">
                      <div
                        className={`h-full rounded-full transition-all duration-500 ${barColorClass(
                          pct,
                          account.alert_threshold_pct,
                          isError,
                        )}`}
                        style={{ width: `${pct !== null ? Math.max(pct, 3) : isError ? 100 : 100}%` }}
                      />
                    </div>
                  </div>

                  {/* Metrics Breakdown */}
                  <div className="mt-3 grid grid-cols-3 gap-2 rounded-xl border border-[var(--border)] bg-[var(--surface-subtle)]/70 p-2.5 text-center">
                    <div>
                      <span className="block text-[10px] text-[var(--text-muted)]">Saldo / Sisa</span>
                      <span className="text-xs font-bold tabular-nums">
                        {latest?.balance_usd !== null && latest?.balance_usd !== undefined
                          ? formatUsd(latest.balance_usd)
                          : formatCompactTokens(latest?.tokens_remaining)}
                      </span>
                    </div>
                    <div>
                      <span className="block text-[10px] text-[var(--text-muted)]">Terpakai</span>
                      <span className="text-xs font-bold tabular-nums">
                        {latest?.spent_usd !== null && latest?.spent_usd !== undefined
                          ? formatUsd(latest.spent_usd)
                          : formatCompactTokens(latest?.tokens_used)}
                      </span>
                    </div>
                    <div>
                      <span className="block text-[10px] text-[var(--text-muted)]">
                        {latest?.requests_remaining !== null && latest?.requests_remaining !== undefined
                          ? 'Req Sisa'
                          : 'Batas'}
                      </span>
                      <span className="text-xs font-bold tabular-nums">
                        {latest?.requests_remaining !== null && latest?.requests_remaining !== undefined
                          ? `${latest.requests_remaining}/${latest.requests_limit ?? '—'}`
                          : latest?.limit_usd !== null && latest?.limit_usd !== undefined
                            ? formatUsd(latest.limit_usd)
                            : formatCompactTokens(latest?.tokens_limit)}
                      </span>
                    </div>
                  </div>

                  {isError && latest?.error_message && (
                    <div className="mt-2.5 flex items-start gap-1.5 rounded-xl border border-rose-500/30 bg-rose-500/10 p-2 text-[11px] text-rose-300">
                      <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                      <span>{latest.error_message}</span>
                    </div>
                  )}
                </div>

                <div className="mt-3 flex items-center justify-between border-t border-[var(--border)] pt-2.5 text-[11px]">
                  <span className="text-[var(--text-muted)]">
                    {latest ? `Sync ${formatRelativeTime(latest.fetched_at)}` : 'Belum disinkronkan'}
                    {latest?.reset_at ? ` · Reset ${latest.reset_at}` : ''}
                  </span>
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={() => handleToggleEnabled(item)}
                      className="text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                    >
                      {account.enabled ? 'Jeda' : 'Aktifkan'}
                    </button>
                    <button
                      type="button"
                      onClick={() => setSelectedHistoryId(account.id)}
                      className="font-semibold text-blue-400 hover:underline"
                    >
                      Grafik Riwayat
                    </button>
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {/* History Chart */}
      {accounts.length > 0 && (
        <section className="glass-panel rounded-2xl p-5">
          <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
            <div>
              <h3 className="flex items-center gap-1.5 text-sm font-bold">
                <Layers className="h-4 w-4 text-blue-400" />
                Riwayat Sisa Kuota & Saldo
                {selectedHistoryAccount ? ` — ${selectedHistoryAccount.account.label}` : ''}
              </h3>
              <p className="text-[11px] text-[var(--text-muted)]">
                Menampilkan hingga 30 snapshot polling terakhir secara lokal di SQLite (Drive D:).
              </p>
            </div>
            <select
              value={selectedHistoryId ?? ''}
              onChange={(e) => setSelectedHistoryId(e.target.value)}
              className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-1.5 text-xs outline-none"
            >
              {accounts.map((item) => (
                <option key={item.account.id} value={item.account.id}>
                  {item.account.label} ({PROVIDER_MAP[item.account.provider]?.name ?? item.account.provider})
                </option>
              ))}
            </select>
          </div>

          {loadingHistory ? (
            <div className="flex h-48 items-center justify-center text-xs text-[var(--text-muted)]">
              Memuat riwayat snapshot...
            </div>
          ) : chartData.length === 0 ? (
            <div className="flex h-48 items-center justify-center text-xs text-[var(--text-muted)]">
              Belum ada data riwayat. Klik tombol Refresh pada kartu akun untuk mengambil snapshot pertama.
            </div>
          ) : (
            <div className="h-56 w-full">
              <ResponsiveContainer width="100%" height="100%">
                <AreaChart data={chartData} margin={{ top: 8, right: 12, left: -12, bottom: 0 }}>
                  <defs>
                    <linearGradient id="aiQuotaGrad" x1="0" y1="0" x2="0" y2="1">
                      <stop offset="5%" stopColor="#2563eb" stopOpacity={0.45} />
                      <stop offset="95%" stopColor="#3b82f6" stopOpacity={0.02} />
                    </linearGradient>
                  </defs>
                  <CartesianGrid strokeDasharray="3 3" stroke="var(--border)" vertical={false} />
                  <XAxis dataKey="time" tick={{ fontSize: 11, fill: 'var(--text-muted)' }} />
                  <YAxis tick={{ fontSize: 11, fill: 'var(--text-muted)' }} />
                  <Tooltip
                    contentStyle={{
                      background: 'var(--surface)',
                      border: '1px solid var(--border)',
                      borderRadius: '12px',
                      fontSize: '12px',
                    }}
                  />
                  <Area
                    type="monotone"
                    dataKey="value"
                    name="Sisa (% / USD)"
                    stroke="#3b82f6"
                    strokeWidth={2}
                    fillOpacity={1}
                    fill="url(#aiQuotaGrad)"
                  />
                </AreaChart>
              </ResponsiveContainer>
            </div>
          )}
        </section>
      )}
    </div>
  );
};
