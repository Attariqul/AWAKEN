import React, { useEffect, useState } from 'react';
import { QRCodeSVG } from 'qrcode.react';
import {
  KeyRound,
  Laptop,
  Lock,
  QrCode,
  Radio,
  RefreshCw,
  ShieldCheck,
  Smartphone,
  Trash2,
  Upload,
  Wifi,
  WifiOff,
} from 'lucide-react';
import { api, formatRelativeTime } from '../api';
import type { AppSnapshot, DiscoveredPeer, PairingSessionInfo } from '../types';

interface SyncPageProps {
  snapshot: AppSnapshot;
  onRefresh: () => void;
  onNotify: (msg: string) => void;
}

export const SyncPage: React.FC<SyncPageProps> = ({
  snapshot,
  onRefresh,
  onNotify,
}) => {
  const [pairing, setPairing] = useState<PairingSessionInfo | null>(null);
  const [discovered, setDiscovered] = useState<DiscoveredPeer[]>([]);
  const [discovering, setDiscovering] = useState(false);

  const [manualIp, setManualIp] = useState('');
  const [manualPort, setManualPort] = useState('54321');
  const [manualPin, setManualPin] = useState('');

  const [backupPass, setBackupPass] = useState('');
  const [backupJson, setBackupJson] = useState('');

  useEffect(() => {
    api.getPairingSession().then(setPairing).catch(() => {});
  }, []);

  // Hitung mundur sesi QR/PIN 60 detik
  useEffect(() => {
    if (!pairing) return;
    const id = window.setInterval(() => {
      api.getPairingSession().then(setPairing).catch(() => {});
    }, 1000);
    return () => window.clearInterval(id);
  }, [Boolean(pairing)]);

  const handleToggleHost = async () => {
    try {
      const next = await api.toggleHostMode(!snapshot.host_active);
      onRefresh();
      onNotify(next ? 'Server LAN Host aktif di port 54321.' : 'Server LAN Host dimatikan.');
    } catch (err) {
      onNotify(`Gagal mengubah Host mode: ${String(err)}`);
    }
  };

  const handleOpenPairing = async () => {
    try {
      const session = await api.openPairingWindow();
      setPairing(session);
      onRefresh();
      onNotify(`Sesi Pairing QR & PIN (${session.pin}) terbuka selama 60 detik.`);
    } catch (err) {
      onNotify(`Gagal membuka pairing QR: ${String(err)}`);
    }
  };

  const handleDiscover = async () => {
    setDiscovering(true);
    try {
      const peers = await api.discoverLanPeers();
      setDiscovered(peers);
      onNotify(`Ditemukan ${peers.length} perangkat AWAKEN di jaringan LAN.`);
    } catch (err) {
      onNotify(`Gagal scan LAN: ${String(err)}`);
    } finally {
      setDiscovering(false);
    }
  };

  const handleManualPair = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!manualIp.trim() || !manualPin.trim()) return;
    try {
      const peer = await api.pairWithHost(
        manualIp.trim(),
        Number(manualPort) || 54321,
        manualPin.trim(),
      );
      setManualPin('');
      onRefresh();
      onNotify(`Berhasil terhubung dengan ${peer.device_name}!`);
    } catch (err) {
      onNotify(`Pairing gagal: ${String(err)}`);
    }
  };

  const handleExportBackup = async () => {
    if (!backupPass.trim()) {
      onNotify('Masukkan passphrase enkripsi terlebih dahulu.');
      return;
    }
    try {
      const encrypted = await api.exportEncryptedBackup(backupPass.trim());
      setBackupJson(encrypted);
      onNotify('Backup terenkripsi PBKDF2 + AES-GCM berhasil dibuat.');
    } catch (err) {
      onNotify(`Gagal ekspor backup: ${String(err)}`);
    }
  };

  const handleImportBackup = async () => {
    if (!backupPass.trim() || !backupJson.trim()) {
      onNotify('Isi passphrase dan JSON backup terenkripsi.');
      return;
    }
    try {
      const summary = await api.importEncryptedBackup(backupPass.trim(), backupJson.trim());
      onRefresh();
      onNotify(summary);
    } catch (err) {
      onNotify(`Gagal restore backup: ${String(err)}`);
    }
  };

  return (
    <div className="space-y-6">
      {/* Host + QR Pairing */}
      <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
        <section className="glass-panel rounded-2xl p-5">
          <div className="flex items-start justify-between gap-3">
            <div>
              <div className="flex items-center gap-2">
                {snapshot.host_active ? (
                  <Wifi className="h-4 w-4 text-emerald-500" />
                ) : (
                  <WifiOff className="h-4 w-4 text-[var(--text-muted)]" />
                )}
                <h2 className="text-base font-bold">Mode Host & Pairing QR</h2>
              </div>
              <p className="mt-0.5 text-xs text-[var(--text-muted)]">
                Perangkat ini: <span className="font-semibold text-[var(--text-primary)]">{snapshot.device_name}</span> • IP:{' '}
                {snapshot.local_ips.join(', ') || '-'}
              </p>
            </div>
            <button
              type="button"
              onClick={handleToggleHost}
              className={`rounded-xl px-3.5 py-2 text-xs font-semibold transition ${
                snapshot.host_active
                  ? 'bg-emerald-500/15 text-emerald-500 hover:bg-emerald-500/25'
                  : 'bg-[var(--primary)] text-white'
              }`}
            >
              {snapshot.host_active ? 'Host Aktif (Matikan)' : 'Aktifkan Host'}
            </button>
          </div>

          <div className="mt-4 flex flex-col items-center rounded-2xl border border-[var(--border)] bg-[var(--surface-elevated)] p-5">
            {pairing && pairing.remaining_seconds > 0 ? (
              <>
                <div className="rounded-2xl bg-white p-3 shadow-sm">
                  <QRCodeSVG value={pairing.qr_payload} size={172} />
                </div>
                <div className="mt-3 flex items-center gap-2">
                  <KeyRound className="h-4 w-4 text-blue-500" />
                  <span className="font-mono text-2xl font-bold tracking-[0.22em] tabular-nums">
                    {pairing.pin}
                  </span>
                </div>
                <p className="mt-1 text-xs text-[var(--text-muted)]">
                  Scan QR dari AWAKEN Android • Berlaku {pairing.remaining_seconds} detik lagi
                </p>
              </>
            ) : (
              <div className="py-6 text-center">
                <QrCode className="mx-auto mb-2 h-10 w-10 text-[var(--text-muted)] opacity-50" />
                <p className="text-xs font-medium">Jendela Pairing QR belum dibuka</p>
                <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                  Buka sesi 60 detik untuk memindai dari aplikasi AWAKEN Android (X25519 + AES-256-GCM).
                </p>
              </div>
            )}

            <button
              type="button"
              onClick={handleOpenPairing}
              className="mt-4 inline-flex items-center gap-1.5 rounded-xl bg-[var(--primary)] px-4 py-2 text-xs font-semibold text-white hover:opacity-90"
            >
              <QrCode className="h-3.5 w-3.5" />
              {pairing ? 'Buat Ulang QR & PIN Baru' : 'Buka Jendela Pairing QR (60 dtk)'}
            </button>
          </div>
        </section>

        {/* Scan LAN & Pair Manual */}
        <section className="glass-panel rounded-2xl p-5">
          <div className="mb-3 flex items-center justify-between">
            <div className="flex items-center gap-2">
              <Radio className="h-4 w-4 text-blue-500" />
              <h3 className="text-sm font-bold">Cari Perangkat di Jaringan LAN</h3>
            </div>
            <button
              type="button"
              disabled={discovering}
              onClick={handleDiscover}
              className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-1.5 text-xs font-semibold hover:bg-[var(--surface-subtle)]"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${discovering ? 'animate-spin' : ''}`} />
              {discovering ? 'Memindai...' : 'Scan LAN'}
            </button>
          </div>

          {discovered.length > 0 && (
            <div className="mb-4 space-y-1.5">
              {discovered.map((p) => (
                <div
                  key={`${p.device_id}-${p.ip}`}
                  className="flex items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2"
                >
                  <div>
                    <p className="text-xs font-semibold">{p.device_name}</p>
                    <p className="text-[11px] text-[var(--text-muted)]">
                      {p.ip}:{p.port} ({p.platform})
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={() => {
                      setManualIp(p.ip);
                      setManualPort(String(p.port));
                    }}
                    className="rounded-lg bg-blue-500/15 px-2.5 py-1 text-[11px] font-semibold text-blue-500"
                  >
                    Pilih IP
                  </button>
                </div>
              ))}
            </div>
          )}

          <form onSubmit={handleManualPair} className="space-y-2.5 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] p-3.5">
            <p className="text-xs font-semibold">Pairing Manual via IP + PIN</p>
            <div className="grid grid-cols-3 gap-2">
              <input
                type="text"
                placeholder="IP (mis. 192.168.1.12)"
                value={manualIp}
                onChange={(e) => setManualIp(e.target.value)}
                className="col-span-2 rounded-xl border border-[var(--border)] bg-[var(--surface)] px-3 py-2 text-xs outline-none"
              />
              <input
                type="number"
                placeholder="Port"
                value={manualPort}
                onChange={(e) => setManualPort(e.target.value)}
                className="rounded-xl border border-[var(--border)] bg-[var(--surface)] px-3 py-2 text-xs outline-none"
              />
            </div>
            <div className="flex gap-2">
              <input
                type="text"
                placeholder="PIN 6 Digit"
                value={manualPin}
                onChange={(e) => setManualPin(e.target.value)}
                className="min-w-0 flex-1 rounded-xl border border-[var(--border)] bg-[var(--surface)] px-3 py-2 text-xs font-mono outline-none"
              />
              <button
                type="submit"
                className="rounded-xl bg-emerald-600 px-4 py-2 text-xs font-semibold text-white hover:bg-emerald-500"
              >
                Hubungkan
              </button>
            </div>
          </form>

          {/* Paired Devices */}
          <div className="mt-5">
            <div className="mb-2 flex items-center justify-between">
              <h4 className="text-xs font-bold uppercase tracking-wider text-[var(--text-muted)]">
                Perangkat Terpercaya ({snapshot.paired_devices.length})
              </h4>
              {snapshot.paired_devices.length > 0 && (
                <button
                  type="button"
                  onClick={async () => {
                    const summary = await api.syncAllPeers();
                    onRefresh();
                    onNotify(summary);
                  }}
                  className="text-xs font-semibold text-[var(--primary)] hover:underline"
                >
                  Sync Semua
                </button>
              )}
            </div>
            <div className="space-y-2">
              {snapshot.paired_devices.map((peer) => {
                const isWs = snapshot.connected_ws_peer_id === peer.device_id;
                return (
                  <div
                    key={peer.device_id}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3.5 py-2.5"
                  >
                    <div className="flex items-center gap-2.5">
                      {peer.platform === 'android' ? (
                        <Smartphone className="h-4 w-4 text-blue-500" />
                      ) : (
                        <Laptop className="h-4 w-4 text-blue-500" />
                      )}
                      <div>
                        <p className="text-xs font-semibold">{peer.device_name}</p>
                        <p className="text-[11px] text-[var(--text-muted)]">
                          {peer.last_ip ?? '-'}:{peer.last_port} •{' '}
                          {peer.last_sync_at ? formatRelativeTime(peer.last_sync_at) : 'Baru paired'}
                        </p>
                      </div>
                    </div>

                    <div className="flex items-center gap-1.5">
                      <button
                        type="button"
                        onClick={async () => {
                          await api.togglePeerWs(peer.device_id, !isWs);
                          onRefresh();
                        }}
                        className={`rounded-lg px-2.5 py-1 text-[11px] font-semibold ${
                          isWs
                            ? 'bg-emerald-500/15 text-emerald-500'
                            : 'border border-[var(--border)] text-[var(--text-muted)]'
                        }`}
                      >
                        {isWs ? 'Putus WS' : 'Live WS'}
                      </button>
                      <button
                        type="button"
                        onClick={async () => {
                          try {
                            const r = await api.syncWithPeer(peer.device_id);
                            onRefresh();
                            onNotify(r.detail);
                          } catch (err) {
                            onNotify(`Sync gagal: ${String(err)}`);
                          }
                        }}
                        className="rounded-lg bg-[var(--primary)] px-2.5 py-1 text-[11px] font-semibold text-white"
                      >
                        Sync
                      </button>
                      <button
                        type="button"
                        onClick={async () => {
                          await api.removePairedDevice(peer.device_id);
                          onRefresh();
                        }}
                        className="rounded-md p-1 text-rose-400 hover:bg-rose-500/15"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        </section>
      </div>

      {/* Encrypted Backup / Restore */}
      <section className="glass-panel rounded-2xl p-5">
        <div className="mb-3 flex items-center gap-2">
          <Lock className="h-4 w-4 text-emerald-500" />
          <h3 className="text-sm font-bold">Cadangan Terenkripsi (PBKDF2 + AES-256-GCM)</h3>
        </div>
        <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
          <input
            type="password"
            placeholder="Passphrase rahasia"
            value={backupPass}
            onChange={(e) => setBackupPass(e.target.value)}
            className="rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-3 py-2 text-xs outline-none"
          />
          <button
            type="button"
            onClick={handleExportBackup}
            className="inline-flex items-center justify-center gap-1.5 rounded-xl bg-[var(--primary)] px-4 py-2 text-xs font-semibold text-white hover:opacity-90"
          >
            <ShieldCheck className="h-3.5 w-3.5" />
            Buat JSON Terenkripsi
          </button>
          <button
            type="button"
            onClick={handleImportBackup}
            className="inline-flex items-center justify-center gap-1.5 rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] px-4 py-2 text-xs font-semibold hover:bg-[var(--surface-subtle)]"
          >
            <Upload className="h-3.5 w-3.5" />
            Pulihkan dari JSON di Bawah
          </button>
        </div>
        <textarea
          rows={4}
          placeholder="Payload JSON backup terenkripsi muncul di sini saat diekspor, atau tempel JSON backup untuk dipulihkan..."
          value={backupJson}
          onChange={(e) => setBackupJson(e.target.value)}
          className="mt-3 w-full rounded-xl border border-[var(--border)] bg-[var(--surface-elevated)] p-3 font-mono text-[11px] outline-none"
        />
      </section>
    </div>
  );
};
