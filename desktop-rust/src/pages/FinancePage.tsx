import React, { useEffect, useMemo, useState } from 'react';
import {
  Bar,
  BarChart,
  CartesianGrid,
  Cell,
  Pie,
  PieChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import {
  ArrowDownLeft,
  ArrowUpRight,
  ChevronLeft,
  ChevronRight,
  Download,
  PieChart as PieChartIcon,
  Plus,
  Trash2,
  Wallet as WalletIcon,
} from 'lucide-react';
import { api, formatCompactRupiah, formatRupiah, todayYmd } from '../api';
import type {
  AppSnapshot,
  FinanceTimeline,
  FinanceTimelineSeries,
} from '../types';

interface FinancePageProps {
  snapshot: AppSnapshot;
  onRefresh: () => void;
  onNotify: (msg: string) => void;
}

const DONUT_COLORS = ['#2563eb', '#10b981', '#f59e0b', '#ec4899', '#8b5cf6', '#06b6d4', '#ef4444'];

const TIMELINE_OPTIONS: { id: FinanceTimeline; label: string }[] = [
  { id: 'daily', label: 'Harian' },
  { id: 'weekly', label: 'Mingguan' },
  { id: 'monthly', label: 'Bulanan' },
  { id: 'yearly', label: 'Tahunan' },
];

export const FinancePage: React.FC<FinancePageProps> = ({
  snapshot,
  onRefresh,
  onNotify,
}) => {
  const [timeline, setTimeline] = useState<FinanceTimeline>('monthly');
  const [periodOffset, setPeriodOffset] = useState(0);
  const [series, setSeries] = useState<FinanceTimelineSeries | null>(null);
  const [loadingChart, setLoadingChart] = useState(false);

  // Forms
  const [walletName, setWalletName] = useState('');
  const [walletType, setWalletType] = useState<'cash' | 'bank' | 'ewallet'>('bank');
  const [walletBalance, setWalletBalance] = useState('0');

  const activeWallets = useMemo(
    () => snapshot.wallets.filter((w) => !w.deleted_at && !w.is_archived),
    [snapshot.wallets],
  );

  const [txType, setTxType] = useState<'expense' | 'income' | 'transfer'>('expense');
  const [txWalletId, setTxWalletId] = useState('');
  const [txToWalletId, setTxToWalletId] = useState('');
  const [txCategory, setTxCategory] = useState('Makan');
  const [txAmount, setTxAmount] = useState('');
  const [txDate, setTxDate] = useState(todayYmd);
  const [txNote, setTxNote] = useState('');

  const [budgetCat, setBudgetCat] = useState('Makan');
  const [budgetPeriod, setBudgetPeriod] = useState<'monthly' | 'weekly'>('monthly');
  const [budgetLimit, setBudgetLimit] = useState('');

  useEffect(() => {
    if (!txWalletId && activeWallets.length > 0) {
      setTxWalletId(activeWallets[0].id);
    }
    if (!txToWalletId && activeWallets.length > 1) {
      setTxToWalletId(activeWallets[1].id);
    }
  }, [activeWallets, txWalletId, txToWalletId]);

  useEffect(() => {
    let cancelled = false;
    setLoadingChart(true);
    api
      .getFinanceTimelineSeries(timeline, null, periodOffset)
      .then((res) => {
        if (!cancelled) setSeries(res);
      })
      .catch((err) => onNotify(`Gagal memuat diagram: ${String(err)}`))
      .finally(() => {
        if (!cancelled) setLoadingChart(false);
      });
    return () => {
      cancelled = true;
    };
  }, [timeline, periodOffset, snapshot.transactions]);

  const donutData = useMemo(() => {
    if (!series) return [];
    const entries = Object.entries(series.expense_by_category)
      .filter(([, val]) => val > 0)
      .sort((a, b) => b[1] - a[1]);
    return entries.map(([name, value]) => ({ name, value }));
  }, [series]);

  const handleAddWallet = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!walletName.trim()) return;
    try {
      await api.createWallet(walletName.trim(), walletType, Number(walletBalance) || 0);
      setWalletName('');
      setWalletBalance('0');
      onRefresh();
      onNotify('Dompet berhasil ditambahkan.');
    } catch (err) {
      onNotify(`Gagal tambah dompet: ${String(err)}`);
    }
  };

  const handleAddTransaction = async (e: React.FormEvent) => {
    e.preventDefault();
    const amount = Math.round(Number(txAmount));
    if (!txWalletId || amount <= 0) {
      onNotify('Pilih dompet dan isi nominal lebih dari 0.');
      return;
    }
    if (txType === 'transfer' && (!txToWalletId || txToWalletId === txWalletId)) {
      onNotify('Pilih dompet tujuan transfer yang berbeda.');
      return;
    }
    try {
      await api.createTransaction({
        walletId: txWalletId,
        transferToWalletId: txType === 'transfer' ? txToWalletId : null,
        txType,
        category: txType === 'transfer' ? 'Transfer' : txCategory.trim() || 'Lainnya',
        amount,
        txDate,
        note: txNote.trim(),
      });
      setTxAmount('');
      setTxNote('');
      onRefresh();
      onNotify('Transaksi tersimpan.');
    } catch (err) {
      onNotify(`Gagal simpan transaksi: ${String(err)}`);
    }
  };

  const handleAddBudget = async (e: React.FormEvent) => {
    e.preventDefault();
    const limit = Math.round(Number(budgetLimit));
    if (!budgetCat.trim() || limit <= 0) return;
    try {
      await api.createBudget(budgetCat.trim(), budgetPeriod, limit);
      setBudgetLimit('');
      onRefresh();
      onNotify('Anggaran tersimpan.');
    } catch (err) {
      onNotify(`Gagal simpan anggaran: ${String(err)}`);
    }
  };

  const handleExportCsv = async () => {
    try {
      const csv = await api.exportTransactionsCsv();
      const blob = new Blob([csv], { type: 'text/csv;charset=utf-8;' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `awaken-transaksi-${todayYmd()}.csv`;
      a.click();
      URL.revokeObjectURL(url);
      onNotify('Ekspor CSV transaksi selesai.');
    } catch (err) {
      onNotify(`Gagal ekspor CSV: ${String(err)}`);
    }
  };

  return (
    <div className="space-y-6">
      {/* Visual Diagram Keuangan Section (4 Timeline: Harian / Mingguan / Bulanan / Tahunan) */}
      <section className="glass-panel rounded-2xl p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-base font-bold">Diagram Arus Kas & Kategori</h2>
            <p className="text-xs text-[var(--text-muted)]">
              {series?.period_title ?? 'Memuat periode...'} • Nominal dalam Rupiah (IDR)
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {/* Timeline segmented buttons */}
            <div className="inline-flex rounded-xl border border-[var(--border)] bg-[var(--surface-subtle)] p-1">
              {TIMELINE_OPTIONS.map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  onMouseEnter={() => {
                    if (timeline !== opt.id) {
                      setTimeline(opt.id);
                      setPeriodOffset(0);
                    }
                  }}
                  onClick={() => {
                    setTimeline(opt.id);
                    setPeriodOffset(0);
                  }}
                  className={`rounded-lg px-3 py-1.5 text-xs font-semibold transition ${
                    timeline === opt.id
                      ? 'bg-[var(--primary)] text-white shadow-sm'
                      : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                  }`}
                >
                  {opt.label}
                </button>
              ))}
            </div>

            {/* Period Offset navigation */}
            <div className="inline-flex items-center gap-1 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] p-1">
              <button
                type="button"
                onClick={() => setPeriodOffset((p) => p - 1)}
                className="rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-[var(--surface-subtle)]"
                title="Periode Sebelumnya"
              >
                <ChevronLeft className="h-4 w-4" />
              </button>
              <button
                type="button"
                onClick={() => setPeriodOffset(0)}
                className="rounded-lg px-2 py-1 text-xs font-semibold hover:bg-[var(--surface-subtle)]"
              >
                Kini
              </button>
              <button
                type="button"
                onClick={() => setPeriodOffset((p) => p + 1)}
                className="rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-[var(--surface-subtle)]"
                title="Periode Berikutnya"
              >
                <ChevronRight className="h-4 w-4" />
              </button>
            </div>

            <button
              type="button"
              onClick={handleExportCsv}
              className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs font-semibold hover:bg-[var(--surface-subtle)]"
            >
              <Download className="h-3.5 w-3.5" />
              CSV
            </button>
          </div>
        </div>

        {/* Summary KPI Strip */}
        <div className="mt-4 grid grid-cols-1 gap-3 sm:grid-cols-3">
          <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] p-3.5">
            <div className="flex items-center gap-1.5 text-xs text-[var(--text-muted)]">
              <ArrowDownLeft className="h-4 w-4 text-emerald-500" />
              <span>Total Pemasukan</span>
            </div>
            <p className="mt-1 text-lg font-bold text-emerald-500 tabular-nums">
              {formatRupiah(series?.total_income ?? 0)}
            </p>
          </div>
          <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] p-3.5">
            <div className="flex items-center gap-1.5 text-xs text-[var(--text-muted)]">
              <ArrowUpRight className="h-4 w-4 text-rose-500" />
              <span>Total Pengeluaran</span>
            </div>
            <p className="mt-1 text-lg font-bold text-rose-500 tabular-nums">
              {formatRupiah(series?.total_expense ?? 0)}
            </p>
          </div>
          <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] p-3.5">
            <span className="text-xs text-[var(--text-muted)]">Selisih Bersih Periode</span>
            <p
              className={`mt-1 text-lg font-bold tabular-nums ${
                (series?.total_net ?? 0) >= 0 ? 'text-blue-500' : 'text-rose-500'
              }`}
            >
              {formatRupiah(series?.total_net ?? 0)}
            </p>
          </div>
        </div>

        {/* Charts Row: BarChart + Category Donut */}
        <div className="mt-5 grid grid-cols-1 gap-5 lg:grid-cols-3">
          <div className="lg:col-span-2 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] p-4">
            <div className="mb-2 flex items-center justify-between">
              <span className="text-xs font-semibold">
                Pemasukan vs Pengeluaran ({TIMELINE_OPTIONS.find((t) => t.id === timeline)?.label})
              </span>
              {loadingChart && (
                <span className="text-[11px] text-[var(--text-muted)]">Memperbarui...</span>
              )}
            </div>
            <div className="h-[250px] w-full">
              <ResponsiveContainer width="100%" height="100%">
                <BarChart data={series?.buckets ?? []} margin={{ top: 8, right: 8, left: 0, bottom: 0 }}>
                  <CartesianGrid strokeDasharray="3 3" stroke="var(--border)" vertical={false} />
                  <XAxis dataKey="label" tick={{ fill: 'var(--text-muted)', fontSize: 11 }} />
                  <YAxis
                    tickFormatter={(v) => formatCompactRupiah(Number(v))}
                    tick={{ fill: 'var(--text-muted)', fontSize: 11 }}
                    width={66}
                  />
                  <Tooltip
                    formatter={(val: unknown, name: unknown) => [
                      formatRupiah(Number(val) || 0),
                      name === 'income' ? 'Pemasukan' : 'Pengeluaran',
                    ]}
                    contentStyle={{
                      backgroundColor: 'var(--surface)',
                      borderColor: 'var(--border)',
                      borderRadius: '12px',
                      fontSize: '12px',
                    }}
                  />
                  <Bar dataKey="income" name="income" fill="#10b981" radius={[6, 6, 0, 0]} />
                  <Bar dataKey="expense" name="expense" fill="#ef4444" radius={[6, 6, 0, 0]} />
                </BarChart>
              </ResponsiveContainer>
            </div>
          </div>

          <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] p-4">
            <div className="mb-2 flex items-center gap-1.5">
              <PieChartIcon className="h-4 w-4 text-blue-500" />
              <span className="text-xs font-semibold">Distribusi Pengeluaran</span>
            </div>
            {donutData.length === 0 ? (
              <div className="flex h-[250px] items-center justify-center text-center text-xs text-[var(--text-muted)]">
                Belum ada pengeluaran pada periode ini.
              </div>
            ) : (
              <div className="flex h-[250px] flex-col">
                <div className="h-[160px] w-full">
                  <ResponsiveContainer width="100%" height="100%">
                    <PieChart>
                      <Pie
                        data={donutData}
                        dataKey="value"
                        nameKey="name"
                        innerRadius={42}
                        outerRadius={66}
                        paddingAngle={3}
                      >
                        {donutData.map((_, i) => (
                          <Cell key={i} fill={DONUT_COLORS[i % DONUT_COLORS.length]} />
                        ))}
                      </Pie>
                      <Tooltip
                        formatter={(val: unknown) => formatRupiah(Number(val) || 0)}
                        contentStyle={{
                          backgroundColor: 'var(--surface)',
                          borderColor: 'var(--border)',
                          borderRadius: '10px',
                          fontSize: '12px',
                        }}
                      />
                    </PieChart>
                  </ResponsiveContainer>
                </div>
                <div className="min-h-0 flex-1 space-y-1 overflow-y-auto pt-1">
                  {donutData.map((d, i) => (
                    <div key={d.name} className="flex items-center justify-between text-[11px]">
                      <div className="flex items-center gap-1.5 truncate">
                        <span
                          className="h-2.5 w-2.5 shrink-0 rounded-full"
                          style={{ backgroundColor: DONUT_COLORS[i % DONUT_COLORS.length] }}
                        />
                        <span className="truncate">{d.name}</span>
                      </div>
                      <span className="font-semibold tabular-nums">
                        {formatCompactRupiah(d.value)}
                      </span>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
        </div>
      </section>

      {/* Wallets + Transaction Entry + Budget Forms */}
      <div className="grid grid-cols-1 gap-5 lg:grid-cols-3">
        {/* Dompet */}
        <section className="glass-panel rounded-2xl p-5">
          <div className="mb-3 flex items-center gap-2">
            <WalletIcon className="h-4 w-4 text-blue-500" />
            <h3 className="text-sm font-bold">Dompet & Akun</h3>
          </div>
          <form onSubmit={handleAddWallet} className="mb-4 space-y-2">
            <input
              type="text"
              placeholder="Nama dompet (mis. BCA / GoPay)"
              value={walletName}
              onChange={(e) => setWalletName(e.target.value)}
              className="w-full rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none focus:border-blue-500"
            />
            <div className="flex gap-2">
              <select
                value={walletType}
                onChange={(e) => setWalletType(e.target.value as 'cash' | 'bank' | 'ewallet')}
                className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-2.5 py-2 text-xs outline-none"
              >
                <option value="bank">Bank</option>
                <option value="ewallet">E-Wallet</option>
                <option value="cash">Tunai</option>
              </select>
              <input
                type="number"
                placeholder="Saldo awal"
                value={walletBalance}
                onChange={(e) => setWalletBalance(e.target.value)}
                className="min-w-0 flex-1 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
              />
              <button
                type="submit"
                className="inline-flex items-center gap-1 rounded-xl bg-[var(--primary)] px-3 py-2 text-xs font-semibold text-white hover:opacity-90"
              >
                <Plus className="h-3.5 w-3.5" />
                Tambah
              </button>
            </div>
          </form>

          <div className="space-y-2">
            {activeWallets.map((w) => (
              <div
                key={w.id}
                className="flex items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2.5"
              >
                <div className="min-w-0">
                  <p className="truncate text-xs font-semibold">{w.name}</p>
                  <p className="text-[10px] uppercase text-[var(--text-muted)]">{w.type}</p>
                </div>
                <div className="flex items-center gap-2">
                  <span className="text-xs font-bold tabular-nums">
                    {formatRupiah(snapshot.wallet_balances[w.id] ?? w.initial_balance)}
                  </span>
                  <button
                    type="button"
                    onClick={async () => {
                      await api.deleteWallet(w.id);
                      onRefresh();
                    }}
                    className="rounded-md p-1 text-rose-400 hover:bg-rose-500/15"
                    title="Hapus dompet"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>
            ))}
          </div>
        </section>

        {/* Catat Transaksi */}
        <section className="glass-panel rounded-2xl p-5">
          <h3 className="mb-3 text-sm font-bold">Catat Transaksi Baru</h3>
          <form onSubmit={handleAddTransaction} className="space-y-2.5">
            <div className="grid grid-cols-3 gap-1 rounded-xl bg-[var(--surface-subtle)] p-1">
              {(
                [
                  { id: 'expense', label: 'Keluar' },
                  { id: 'income', label: 'Masuk' },
                  { id: 'transfer', label: 'Transfer' },
                ] as const
              ).map((t) => (
                <button
                  key={t.id}
                  type="button"
                  onClick={() => setTxType(t.id)}
                  className={`rounded-lg py-1.5 text-xs font-semibold transition ${
                    txType === t.id
                      ? 'bg-[var(--primary)] text-white'
                      : 'text-[var(--text-muted)]'
                  }`}
                >
                  {t.label}
                </button>
              ))}
            </div>

            <div className="grid grid-cols-2 gap-2">
              <select
                value={txWalletId}
                onChange={(e) => setTxWalletId(e.target.value)}
                className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-2.5 py-2 text-xs outline-none"
              >
                {activeWallets.map((w) => (
                  <option key={w.id} value={w.id}>
                    {w.name}
                  </option>
                ))}
              </select>

              {txType === 'transfer' ? (
                <select
                  value={txToWalletId}
                  onChange={(e) => setTxToWalletId(e.target.value)}
                  className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-2.5 py-2 text-xs outline-none"
                >
                  {activeWallets.map((w) => (
                    <option key={w.id} value={w.id}>
                      Ke: {w.name}
                    </option>
                  ))}
                </select>
              ) : (
                <input
                  type="text"
                  placeholder="Kategori (Makan, Gaji...)"
                  value={txCategory}
                  onChange={(e) => setTxCategory(e.target.value)}
                  className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
                />
              )}
            </div>

            <div className="grid grid-cols-2 gap-2">
              <input
                type="number"
                placeholder="Nominal (Rp)"
                value={txAmount}
                onChange={(e) => setTxAmount(e.target.value)}
                className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
              />
              <input
                type="date"
                value={txDate}
                onChange={(e) => setTxDate(e.target.value)}
                className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
              />
            </div>

            <input
              type="text"
              placeholder="Catatan singkat (opsional)"
              value={txNote}
              onChange={(e) => setTxNote(e.target.value)}
              className="w-full rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
            />

            <button
              type="submit"
              className="w-full rounded-xl bg-[var(--primary)] py-2.5 text-xs font-semibold text-white transition hover:opacity-90"
            >
              Simpan Transaksi
            </button>
          </form>
        </section>

        {/* Anggaran / Budget */}
        <section className="glass-panel rounded-2xl p-5">
          <h3 className="mb-3 text-sm font-bold">Batas Anggaran</h3>
          <form onSubmit={handleAddBudget} className="mb-4 space-y-2">
            <div className="flex gap-2">
              <input
                type="text"
                placeholder="Kategori"
                value={budgetCat}
                onChange={(e) => setBudgetCat(e.target.value)}
                className="min-w-0 flex-1 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
              />
              <select
                value={budgetPeriod}
                onChange={(e) => setBudgetPeriod(e.target.value as 'monthly' | 'weekly')}
                className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-2.5 py-2 text-xs outline-none"
              >
                <option value="monthly">Bulanan</option>
                <option value="weekly">Mingguan</option>
              </select>
            </div>
            <div className="flex gap-2">
              <input
                type="number"
                placeholder="Limit (Rp)"
                value={budgetLimit}
                onChange={(e) => setBudgetLimit(e.target.value)}
                className="min-w-0 flex-1 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
              />
              <button
                type="submit"
                className="inline-flex items-center gap-1 rounded-xl bg-emerald-600 px-3 py-2 text-xs font-semibold text-white hover:bg-emerald-500"
              >
                <Plus className="h-3.5 w-3.5" />
                Set
              </button>
            </div>
          </form>

          <div className="space-y-2.5">
            {snapshot.budget_progresses.map((bp) => {
              const pct = Math.min(100, Math.round(bp.ratio * 100));
              return (
                <div
                  key={bp.budget_id}
                  className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] p-2.5"
                >
                  <div className="mb-1 flex items-center justify-between text-xs">
                    <span className="font-semibold">
                      {bp.category} ({bp.period_type === 'weekly' ? 'Mgg' : 'Bln'})
                    </span>
                    <div className="flex items-center gap-2">
                      <span className="tabular-nums text-[var(--text-muted)]">
                        {formatCompactRupiah(bp.spent)} / {formatCompactRupiah(bp.limit)}
                      </span>
                      <button
                        type="button"
                        onClick={async () => {
                          await api.deleteBudget(bp.budget_id);
                          onRefresh();
                        }}
                        className="rounded p-0.5 text-rose-400 hover:bg-rose-500/15"
                      >
                        <Trash2 className="h-3 w-3" />
                      </button>
                    </div>
                  </div>
                  <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--surface-subtle)]">
                    <div
                      className={`h-full rounded-full ${
                        bp.health === 'exceeded'
                          ? 'bg-rose-500'
                          : bp.health === 'warning'
                            ? 'bg-amber-500'
                            : 'bg-emerald-500'
                      }`}
                      style={{ width: `${pct}%` }}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        </section>
      </div>

      {/* Daftar Riwayat Transaksi */}
      <section className="glass-panel rounded-2xl p-5">
        <h3 className="mb-3 text-sm font-bold">Riwayat Transaksi Terbaru</h3>
        <div className="space-y-2">
          {snapshot.transactions
            .filter((t) => !t.deleted_at)
            .slice(0, 20)
            .map((tx) => (
              <div
                key={tx.id}
                className="flex items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-4 py-2.5"
              >
                <div className="min-w-0">
                  <p className="truncate text-xs font-semibold">
                    {tx.category} {tx.note ? `— ${tx.note}` : ''}
                  </p>
                  <p className="text-[11px] text-[var(--text-muted)]">{tx.tx_date}</p>
                </div>
                <div className="flex items-center gap-3">
                  <span
                    className={`text-xs font-bold tabular-nums ${
                      tx.tx_type === 'income'
                        ? 'text-emerald-500'
                        : tx.tx_type === 'transfer'
                          ? 'text-blue-500'
                          : 'text-rose-500'
                    }`}
                  >
                    {tx.tx_type === 'income' ? '+' : tx.tx_type === 'transfer' ? '⇄ ' : '-'}
                    {formatRupiah(tx.amount)}
                  </span>
                  <button
                    type="button"
                    onClick={async () => {
                      await api.deleteTransaction(tx.id);
                      onRefresh();
                    }}
                    className="rounded-md p-1 text-rose-400 hover:bg-rose-500/15"
                    title="Hapus transaksi"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>
            ))}
        </div>
      </section>
    </div>
  );
};
