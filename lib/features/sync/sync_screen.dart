import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:mobile_scanner/mobile_scanner.dart';
import 'package:path/path.dart' as p;
import 'package:path_provider/path_provider.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../../core/constants/app_constants.dart';
import '../../core/providers/app_providers.dart';
import '../../core/utils/date_time_utils.dart';
import '../../data/models/paired_device_model.dart';
import '../../data/models/sync_log_model.dart';
import '../../sync/lan_discovery.dart';
import '../../sync/lan_sync_server.dart';
import '../../sync/sync_transport.dart';

/// Modul Sinkronisasi LAN Terenkripsi (Host Mode, Pairing 60 dtk QR+PIN, Manual IP, Discovery, Sync & Backup).
class SyncScreen extends ConsumerStatefulWidget {
  const SyncScreen({super.key});

  @override
  ConsumerState<SyncScreen> createState() => _SyncScreenState();
}

class _SyncScreenState extends ConsumerState<SyncScreen> {
  final _ipCtrl = TextEditingController();
  final _portCtrl =
      TextEditingController(text: AppConstants.defaultSyncPort.toString());
  final _pinCtrl = TextEditingController();

  List<String> _localIps = const <String>[];
  List<DiscoveredPeer> _discoveredPeers = const <DiscoveredPeer>[];
  PairingSessionInfo? _activePairing;
  Timer? _countdownTimer;
  int _remainingSeconds = 0;

  bool _isScanning = false;
  bool _isPairing = false;
  bool _isSyncing = false;

  @override
  void initState() {
    super.initState();
    unawaited(_loadLocalIps());
  }

  @override
  void dispose() {
    _countdownTimer?.cancel();
    _ipCtrl.dispose();
    _portCtrl.dispose();
    _pinCtrl.dispose();
    super.dispose();
  }

  Future<void> _loadLocalIps() async {
    try {
      final ips =
          await ref.read(lanDiscoveryServiceProvider).getLocalLanAddresses();
      if (mounted) {
        setState(() => _localIps = ips);
      }
    } catch (_) {}
  }

  Future<void> _toggleHostMode(bool enable) async {
    final server = ref.read(lanSyncServerProvider);
    final discovery = ref.read(lanDiscoveryServiceProvider);
    final db = ref.read(appDatabaseProvider);

    try {
      if (enable) {
        await server.start(port: AppConstants.defaultSyncPort);
        await discovery.startAdvertising(
          deviceId: db.localDeviceId,
          deviceName: db.localDeviceName,
          platform: db.localPlatform,
          syncPort: server.boundPort ?? AppConstants.defaultSyncPort,
        );
        ref.read(syncHostActiveProvider.notifier).state = true;
        await _loadLocalIps();
        _showMessage(
          'Mode Sync Host aktif di port ${server.boundPort ?? AppConstants.defaultSyncPort}.',
        );
      } else {
        _countdownTimer?.cancel();
        await discovery.stopAdvertising();
        await server.stop();
        ref.read(syncHostActiveProvider.notifier).state = false;
        if (mounted) {
          setState(() {
            _activePairing = null;
            _remainingSeconds = 0;
          });
        }
        _showMessage('Mode Sync Host dimatikan.');
      }
    } catch (e) {
      _showMessage('Gagal mengubah Mode Host: $e');
    }
  }

  Future<void> _openPairingWindow() async {
    final server = ref.read(lanSyncServerProvider);
    if (!server.isRunning) {
      await _toggleHostMode(true);
    }
    if (!server.isRunning) return;

    final session = await server.openPairingWindow(hostIps: _localIps);
    _countdownTimer?.cancel();
    setState(() {
      _activePairing = session;
      _remainingSeconds = session.remainingSeconds;
    });

    _countdownTimer = Timer.periodic(const Duration(seconds: 1), (timer) {
      if (!mounted) {
        timer.cancel();
        return;
      }
      final left = session.remainingSeconds;
      if (left <= 0 || session.isLocked) {
        timer.cancel();
        setState(() {
          _remainingSeconds = 0;
          _activePairing = null;
        });
      } else {
        setState(() => _remainingSeconds = left);
      }
    });
  }

  Future<void> _discoverPeers() async {
    setState(() => _isScanning = true);
    try {
      final db = ref.read(appDatabaseProvider);
      final peers = await ref.read(lanDiscoveryServiceProvider).discoverPeers(
            excludeDeviceId: db.localDeviceId,
          );
      if (mounted) {
        setState(() => _discoveredPeers = peers);
        if (peers.isEmpty) {
          _showMessage(
            'Tidak ada host ditemukan otomatis. Gunakan input IP manual jika Wi-Fi memakai AP Isolation.',
          );
        }
      }
    } catch (e) {
      _showMessage('Gagal mencari perangkat di LAN: $e');
    } finally {
      if (mounted) {
        setState(() => _isScanning = false);
      }
    }
  }

  Future<void> _openQrScanner() async {
    if (kIsWeb || !Platform.isAndroid) {
      _showMessage('Pemindaian QR kamera hanya tersedia pada Android.');
      return;
    }

    final scanned = await Navigator.of(context).push<String>(
      MaterialPageRoute<String>(
        builder: (_) => const _QrScannerPage(),
      ),
    );
    if (scanned == null || scanned.isEmpty || !mounted) return;

    try {
      final data = jsonDecode(scanned) as Map<String, dynamic>;
      final ip = data['ip'] as String?;
      final port = data['port'];
      final pin = data['pin'] as String?;
      if (ip != null && ip.isNotEmpty) _ipCtrl.text = ip;
      if (port != null) _portCtrl.text = port.toString();
      if (pin != null && pin.isNotEmpty) _pinCtrl.text = pin;
      _showMessage('QR Pairing terbaca. Tekan "Pair Sekarang" untuk melanjutkan.');
    } catch (_) {
      _showMessage('Format QR tidak dikenali.');
    }
  }

  Future<void> _pairWithHost() async {
    final host = _ipCtrl.text.trim();
    final port = int.tryParse(_portCtrl.text.trim()) ?? AppConstants.defaultSyncPort;
    final pin = _pinCtrl.text.trim();

    if (host.isEmpty) {
      _showMessage('Alamat IP host wajib diisi.');
      return;
    }
    if (pin.length != 6) {
      _showMessage('PIN pairing harus tepat 6 digit.');
      return;
    }

    setState(() => _isPairing = true);
    try {
      final paired = await ref.read(lanSyncClientProvider).pairWithHost(
            host: host,
            port: port,
            pin: pin,
          );
      invalidateAllData(ref);
      _pinCtrl.clear();
      _showMessage('Berhasil pairing dengan ${paired.deviceName}!');
    } catch (e) {
      _showMessage('Pairing gagal: $e');
    } finally {
      if (mounted) {
        setState(() => _isPairing = false);
      }
    }
  }

  Future<void> _syncNow(PairedDeviceModel peer) async {
    setState(() => _isSyncing = true);
    try {
      final result = await ref.read(lanSyncClientProvider).syncWithPeer(peer);
      invalidateAllData(ref);
      _showMessage(
        'Sync selesai dengan ${peer.deviceName}: ↑${result.pushedCount} ↓${result.pulledCount} '
        '(+${result.mergedInserted} / ~${result.mergedUpdated}).',
      );
    } on ClockSkewException catch (e) {
      _showMessage('Selisih waktu perangkat terlalu jauh: ${e.message}');
    } catch (e) {
      _showMessage('Sinkronisasi gagal: $e');
    } finally {
      if (mounted) {
        setState(() => _isSyncing = false);
      }
    }
  }

  Future<void> _toggleWebSocket(PairedDeviceModel peer, bool connect) async {
    final client = ref.read(lanSyncClientProvider);
    try {
      if (connect) {
        await client.connectWebSocket(peer);
        ref.read(connectedWsPeerIdProvider.notifier).state = peer.deviceId;
        _showMessage('WebSocket live terhubung ke ${peer.deviceName}.');
      } else {
        await client.disconnectWebSocket();
        ref.read(connectedWsPeerIdProvider.notifier).state = null;
        _showMessage('Koneksi WebSocket diputus.');
      }
    } catch (e) {
      _showMessage('Gagal mengatur WebSocket: $e');
    }
  }

  Future<void> _showBackupRestoreDialog() async {
    final passCtrl = TextEditingController();
    final jsonCtrl = TextEditingController();
    var isRestoreMode = false;
    String? statusMsg;

    await showDialog<void>(
      context: context,
      builder: (dialogContext) {
        return StatefulBuilder(
          builder: (context, setLocalState) {
            return AlertDialog(
              title: const Text('Backup / Restore Terenkripsi'),
              content: SingleChildScrollView(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    SegmentedButton<bool>(
                      segments: const <ButtonSegment<bool>>[
                        ButtonSegment<bool>(
                          value: false,
                          label: Text('Ekspor Backup'),
                        ),
                        ButtonSegment<bool>(
                          value: true,
                          label: Text('Pulihkan Backup'),
                        ),
                      ],
                      selected: <bool>{isRestoreMode},
                      onSelectionChanged: (sel) {
                        setLocalState(() {
                          isRestoreMode = sel.first;
                          statusMsg = null;
                        });
                      },
                    ),
                    const SizedBox(height: 12),
                    TextField(
                      controller: passCtrl,
                      obscureText: true,
                      decoration: const InputDecoration(
                        labelText: 'Passphrase Enkripsi',
                        hintText: 'Minimal 6 karakter',
                      ),
                    ),
                    if (isRestoreMode) ...<Widget>[
                      const SizedBox(height: 12),
                      TextField(
                        controller: jsonCtrl,
                        maxLines: 5,
                        decoration: const InputDecoration(
                          labelText: 'Tempel JSON Backup atau Path File .json',
                        ),
                      ),
                    ],
                    if (statusMsg != null) ...<Widget>[
                      const SizedBox(height: 10),
                      SelectableText(
                        statusMsg!,
                        style: Theme.of(context).textTheme.bodySmall,
                      ),
                    ],
                  ],
                ),
              ),
              actions: <Widget>[
                TextButton(
                  onPressed: () => Navigator.of(dialogContext).pop(),
                  child: const Text('Tutup'),
                ),
                FilledButton(
                  onPressed: () async {
                    final pass = passCtrl.text.trim();
                    if (pass.length < 6) {
                      setLocalState(
                        () => statusMsg = 'Passphrase minimal 6 karakter.',
                      );
                      return;
                    }
                    final repo = ref.read(syncRepositoryProvider);
                    final crypto = ref.read(cryptoProvider);
                    try {
                      if (!isRestoreMode) {
                        final encrypted = await repo.exportEncryptedBackupJson(
                          crypto: crypto,
                          passphrase: pass,
                        );
                        final dir = await getApplicationDocumentsDirectory();
                        final stamp = DateTime.now()
                            .toIso8601String()
                            .replaceAll(':', '-')
                            .split('.')
                            .first;
                        final filePath =
                            p.join(dir.path, 'awaken_backup_$stamp.json');
                        await File(filePath).writeAsString(encrypted);
                        setLocalState(
                          () => statusMsg = 'Backup tersimpan di:\n$filePath',
                        );
                      } else {
                        var raw = jsonCtrl.text.trim();
                        if (raw.isEmpty) {
                          setLocalState(
                            () => statusMsg = 'Masukkan isi JSON atau path file backup.',
                          );
                          return;
                        }
                        if (!raw.startsWith('{') && await File(raw).exists()) {
                          raw = await File(raw).readAsString();
                        }
                        await repo.importEncryptedBackupJson(
                          crypto: crypto,
                          passphrase: pass,
                          backupJson: raw,
                        );
                        invalidateAllData(ref);
                        setLocalState(
                          () => statusMsg =
                              'Backup berhasil dipulihkan ke database lokal!',
                        );
                      }
                    } catch (e) {
                      setLocalState(() => statusMsg = 'Gagal: $e');
                    }
                  },
                  child: Text(isRestoreMode ? 'Pulihkan' : 'Ekspor'),
                ),
              ],
            );
          },
        );
      },
    );
  }

  void _showMessage(String message) {
    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(content: Text(message)),
    );
  }

  @override
  Widget build(BuildContext context) {
    final db = ref.watch(appDatabaseProvider);
    final hostActive = ref.watch(syncHostActiveProvider);
    final connectedWsPeerId = ref.watch(connectedWsPeerIdProvider);
    final pairedAsync = ref.watch(pairedDevicesProvider);
    final logsAsync = ref.watch(syncLogsProvider);
    final scheme = Theme.of(context).colorScheme;

    final primaryIp = _localIps.isNotEmpty ? _localIps.first : '127.0.0.1';
    final qrPayload = _activePairing?.buildQrPayload(preferredIp: primaryIp);

    return Scaffold(
      appBar: AppBar(
        title: const Text('Sinkronisasi LAN'),
        actions: <Widget>[
          IconButton(
            tooltip: 'Backup / Restore Terenkripsi',
            icon: const Icon(Icons.enhanced_encryption_outlined),
            onPressed: _showBackupRestoreDialog,
          ),
          IconButton(
            tooltip: 'Segarkan IP Lokal',
            icon: const Icon(Icons.refresh_rounded),
            onPressed: () {
              unawaited(_loadLocalIps());
              invalidateAllData(ref);
            },
          ),
          const SizedBox(width: 8),
        ],
      ),
      body: RefreshIndicator(
        onRefresh: () async {
          await _loadLocalIps();
          invalidateAllData(ref);
        },
        child: ListView(
          padding: const EdgeInsets.fromLTRB(16, 8, 16, 36),
          children: <Widget>[
            // 1. Kartu Perangkat Lokal
            Card(
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Row(
                      children: <Widget>[
                        Icon(
                          db.localPlatform == 'android'
                              ? Icons.smartphone_rounded
                              : Icons.laptop_windows_rounded,
                          color: scheme.primary,
                        ),
                        const SizedBox(width: 10),
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: <Widget>[
                              Text(
                                db.localDeviceName,
                                style: Theme.of(context)
                                    .textTheme
                                    .titleMedium
                                    ?.copyWith(fontWeight: FontWeight.w700),
                              ),
                              Text(
                                'ID: ${db.localDeviceId.substring(0, db.localDeviceId.length.clamp(0, 12))}… · Platform: ${db.localPlatform}',
                                style: Theme.of(context).textTheme.bodySmall,
                              ),
                            ],
                          ),
                        ),
                        OutlinedButton.icon(
                          onPressed: _showBackupRestoreDialog,
                          icon: const Icon(Icons.backup_outlined, size: 18),
                          label: const Text('Backup'),
                        ),
                      ],
                    ),
                    const SizedBox(height: 10),
                    Text(
                      'IP LAN Terdeteksi: ${_localIps.isEmpty ? 'Tidak terdeteksi (cek Wi-Fi)' : _localIps.join(', ')}',
                      style: Theme.of(context).textTheme.bodySmall,
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(height: 12),

            // 2. Mode Sync Host & Pairing 60 Detik
            Card(
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    SwitchListTile(
                      contentPadding: EdgeInsets.zero,
                      title: const Text(
                        'Mode Sync Host',
                        style: TextStyle(fontWeight: FontWeight.w700),
                      ),
                      subtitle: Text(
                        hostActive
                            ? 'Server LAN aktif di port ${AppConstants.defaultSyncPort} + siaran discovery.'
                            : 'Aktifkan agar perangkat lain di Wi-Fi sama dapat pairing & sinkronisasi.',
                      ),
                      value: hostActive,
                      onChanged: _toggleHostMode,
                    ),
                    const SizedBox(height: 8),
                    Wrap(
                      spacing: 10,
                      runSpacing: 8,
                      children: <Widget>[
                        FilledButton.icon(
                          onPressed: _openPairingWindow,
                          icon: const Icon(Icons.qr_code_2_rounded),
                          label: const Text('Buka Pairing (60 dtk)'),
                        ),
                      ],
                    ),
                    if (_activePairing != null && qrPayload != null) ...<Widget>[
                      const SizedBox(height: 16),
                      Container(
                        width: double.infinity,
                        padding: const EdgeInsets.all(16),
                        decoration: BoxDecoration(
                          color: scheme.surfaceContainerHighest
                              .withValues(alpha: 0.45),
                          borderRadius: BorderRadius.circular(14),
                        ),
                        child: Column(
                          children: <Widget>[
                            Text(
                              'Jendela Pairing Aktif: $_remainingSeconds detik',
                              style: TextStyle(
                                fontWeight: FontWeight.w800,
                                color: scheme.primary,
                              ),
                            ),
                            const SizedBox(height: 12),
                            Container(
                              padding: const EdgeInsets.all(10),
                              decoration: BoxDecoration(
                                color: Colors.white,
                                borderRadius: BorderRadius.circular(12),
                              ),
                              child: QrImageView(
                                data: qrPayload,
                                version: QrVersions.auto,
                                size: 170,
                              ),
                            ),
                            const SizedBox(height: 12),
                            Text(
                              'PIN 6 Digit',
                              style: Theme.of(context).textTheme.labelMedium,
                            ),
                            SelectableText(
                              _activePairing!.pin,
                              style: Theme.of(context)
                                  .textTheme
                                  .headlineMedium
                                  ?.copyWith(
                                    fontWeight: FontWeight.w900,
                                    letterSpacing: 6,
                                  ),
                            ),
                            const SizedBox(height: 6),
                            Text(
                              'Peringatan Keamanan: 3× salah PIN = sesi pairing otomatis terkunci.',
                              textAlign: TextAlign.center,
                              style: TextStyle(
                                fontSize: 12,
                                color: scheme.error,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ],
                  ],
                ),
              ),
            ),
            const SizedBox(height: 12),

            // 3. Pair Perangkat Baru (Scan QR, Cari LAN, Input IP Manual)
            Card(
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Text(
                      'Pair Perangkat Baru',
                      style: Theme.of(context)
                          .textTheme
                          .titleMedium
                          ?.copyWith(fontWeight: FontWeight.w700),
                    ),
                    const SizedBox(height: 10),
                    Wrap(
                      spacing: 8,
                      runSpacing: 8,
                      children: <Widget>[
                        if (!kIsWeb && Platform.isAndroid)
                          FilledButton.tonalIcon(
                            onPressed: _openQrScanner,
                            icon: const Icon(Icons.qr_code_scanner_rounded),
                            label: const Text('Scan QR'),
                          ),
                        OutlinedButton.icon(
                          onPressed: _isScanning ? null : _discoverPeers,
                          icon: _isScanning
                              ? const SizedBox(
                                  width: 16,
                                  height: 16,
                                  child: CircularProgressIndicator(
                                    strokeWidth: 2,
                                  ),
                                )
                              : const Icon(Icons.radar_rounded),
                          label: const Text('Cari Perangkat di LAN'),
                        ),
                      ],
                    ),
                    if (_discoveredPeers.isNotEmpty) ...<Widget>[
                      const SizedBox(height: 10),
                      ..._discoveredPeers.map(
                        (peer) => ListTile(
                          dense: true,
                          contentPadding: EdgeInsets.zero,
                          leading: const Icon(Icons.devices_rounded),
                          title: Text(peer.deviceName),
                          subtitle: Text(
                            '${peer.ip}:${peer.port} (${peer.platform})',
                          ),
                          trailing: TextButton(
                            onPressed: () {
                              _ipCtrl.text = peer.ip;
                              _portCtrl.text = peer.port.toString();
                            },
                            child: const Text('Pilih'),
                          ),
                        ),
                      ),
                    ],
                    const SizedBox(height: 12),
                    const Text(
                      'Input IP Manual & PIN 6 Digit (fallback AP Isolation Wi-Fi kost):',
                      style: TextStyle(fontWeight: FontWeight.w600),
                    ),
                    const SizedBox(height: 10),
                    Row(
                      children: <Widget>[
                        Expanded(
                          flex: 3,
                          child: TextField(
                            controller: _ipCtrl,
                            decoration: const InputDecoration(
                              labelText: 'Alamat IP Host',
                              hintText: '192.168.1.15',
                            ),
                          ),
                        ),
                        const SizedBox(width: 10),
                        Expanded(
                          flex: 2,
                          child: TextField(
                            controller: _portCtrl,
                            keyboardType: TextInputType.number,
                            decoration: const InputDecoration(
                              labelText: 'Port',
                            ),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 10),
                    TextField(
                      controller: _pinCtrl,
                      keyboardType: TextInputType.number,
                      maxLength: 6,
                      decoration: const InputDecoration(
                        labelText: 'PIN 6 Digit',
                        counterText: '',
                      ),
                    ),
                    const SizedBox(height: 12),
                    FilledButton.icon(
                      onPressed: _isPairing ? null : _pairWithHost,
                      icon: _isPairing
                          ? const SizedBox(
                              width: 16,
                              height: 16,
                              child: CircularProgressIndicator(strokeWidth: 2),
                            )
                          : const Icon(Icons.link_rounded),
                      label: const Text('Pair Sekarang'),
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(height: 12),

            // 4. Perangkat Terpasang
            Text(
              'Perangkat Terpasang',
              style: Theme.of(context)
                  .textTheme
                  .titleMedium
                  ?.copyWith(fontWeight: FontWeight.w700),
            ),
            const SizedBox(height: 8),
            pairedAsync.when(
              data: (devices) {
                if (devices.isEmpty) {
                  return const Card(
                    child: Padding(
                      padding: EdgeInsets.all(16),
                      child: Text(
                        'Belum ada perangkat terpasang. Lakukan pairing melalui QR atau IP manual di atas.',
                      ),
                    ),
                  );
                }
                return Column(
                  children: devices.map((device) {
                    final wsActive = connectedWsPeerId == device.deviceId;
                    return Card(
                      margin: const EdgeInsets.only(bottom: 10),
                      child: Padding(
                        padding: const EdgeInsets.all(14),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: <Widget>[
                            Row(
                              children: <Widget>[
                                Icon(
                                  device.platform == 'android'
                                      ? Icons.phone_android_rounded
                                      : Icons.computer_rounded,
                                  color: scheme.primary,
                                ),
                                const SizedBox(width: 10),
                                Expanded(
                                  child: Column(
                                    crossAxisAlignment:
                                        CrossAxisAlignment.start,
                                    children: <Widget>[
                                      Text(
                                        device.deviceName,
                                        style: const TextStyle(
                                          fontWeight: FontWeight.w700,
                                        ),
                                      ),
                                      Text(
                                        '${device.lastIp ?? '-'}:${device.lastPort} · Sync terakhir: ${DateTimeUtils.formatShortLocal(device.lastSyncAt)}',
                                        style: Theme.of(context)
                                            .textTheme
                                            .bodySmall,
                                      ),
                                    ],
                                  ),
                                ),
                                IconButton(
                                  tooltip: 'Hapus Perangkat',
                                  icon: const Icon(Icons.delete_outline_rounded),
                                  onPressed: () async {
                                    await ref
                                        .read(secretStoreProvider)
                                        .deleteSecret(device.deviceId);
                                    await ref
                                        .read(syncRepositoryProvider)
                                        .removePairedDevice(device.deviceId);
                                    if (wsActive) {
                                      await _toggleWebSocket(device, false);
                                    }
                                    invalidateAllData(ref);
                                  },
                                ),
                              ],
                            ),
                            const SizedBox(height: 10),
                            Wrap(
                              spacing: 8,
                              runSpacing: 8,
                              crossAxisAlignment: WrapCrossAlignment.center,
                              children: <Widget>[
                                FilledButton.icon(
                                  onPressed: _isSyncing
                                      ? null
                                      : () => _syncNow(device),
                                  icon: const Icon(Icons.sync_rounded, size: 18),
                                  label: const Text('Sync Sekarang'),
                                ),
                                FilterChip(
                                  avatar: Icon(
                                    wsActive
                                        ? Icons.bolt_rounded
                                        : Icons.bolt_outlined,
                                    size: 16,
                                  ),
                                  label: Text(
                                    wsActive
                                        ? 'Live WS Aktif'
                                        : 'Hubungkan Live WS',
                                  ),
                                  selected: wsActive,
                                  onSelected: (v) =>
                                      _toggleWebSocket(device, v),
                                ),
                              ],
                            ),
                          ],
                        ),
                      ),
                    );
                  }).toList(),
                );
              },
              loading: () => const Center(child: CircularProgressIndicator()),
              error: (e, _) => Text('Gagal memuat perangkat: $e'),
            ),
            const SizedBox(height: 16),

            // 5. Riwayat Sinkronisasi
            Text(
              'Riwayat Sinkronisasi',
              style: Theme.of(context)
                  .textTheme
                  .titleMedium
                  ?.copyWith(fontWeight: FontWeight.w700),
            ),
            const SizedBox(height: 8),
            logsAsync.when(
              data: (List<SyncLogModel> logs) {
                if (logs.isEmpty) {
                  return const Card(
                    child: Padding(
                      padding: EdgeInsets.all(16),
                      child: Text('Belum ada riwayat sinkronisasi.'),
                    ),
                  );
                }
                return Card(
                  child: Column(
                    children: logs.take(15).map((log) {
                      final color = switch (log.status) {
                        'success' => const Color(0xFF10B981),
                        'rejected' => const Color(0xFFF59E0B),
                        _ => const Color(0xFFEF4444),
                      };
                      return ListTile(
                        dense: true,
                        leading: Icon(
                          log.status == 'success'
                              ? Icons.check_circle_outline_rounded
                              : Icons.error_outline_rounded,
                          color: color,
                        ),
                        title: Text(
                          '↑${log.pushedCount} ↓${log.pulledCount} · ${log.status.toUpperCase()}',
                          style: const TextStyle(fontWeight: FontWeight.w600),
                        ),
                        subtitle: Text(
                          '${DateTimeUtils.formatShortLocal(log.syncedAt)}${log.detail.isNotEmpty ? ' · ${log.detail}' : ''}',
                        ),
                      );
                    }).toList(),
                  ),
                );
              },
              loading: () => const Center(child: CircularProgressIndicator()),
              error: (e, _) => Text('Gagal memuat riwayat sync: $e'),
            ),
          ],
        ),
      ),
    );
  }
}

class _QrScannerPage extends StatefulWidget {
  const _QrScannerPage();

  @override
  State<_QrScannerPage> createState() => _QrScannerPageState();
}

class _QrScannerPageState extends State<_QrScannerPage> {
  bool _handled = false;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Scan QR Pairing AWAKEN')),
      body: MobileScanner(
        onDetect: (capture) {
          if (_handled) return;
          for (final barcode in capture.barcodes) {
            final value = barcode.rawValue;
            if (value != null && value.isNotEmpty) {
              _handled = true;
              Navigator.of(context).pop(value);
              return;
            }
          }
        },
      ),
    );
  }
}
