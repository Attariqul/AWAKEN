import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/providers/app_providers.dart';
import '../../domain/services/alarm_scheduler.dart';

/// Layar Diagnostik Kesehatan Alarm khusus Android / Xiaomi HyperOS (POCO F6) & info Desktop Windows.
class HyperOsDiagnosticsScreen extends ConsumerStatefulWidget {
  const HyperOsDiagnosticsScreen({super.key});

  @override
  ConsumerState<HyperOsDiagnosticsScreen> createState() =>
      _HyperOsDiagnosticsScreenState();
}

class _HyperOsDiagnosticsScreenState
    extends ConsumerState<HyperOsDiagnosticsScreen> {
  Future<HyperOsHealthReport>? _healthFuture;

  @override
  void initState() {
    super.initState();
    _refresh();
  }

  void _refresh() {
    setState(() {
      _healthFuture = ref.read(hyperOsDiagnosticsServiceProvider).checkHealth();
    });
  }

  @override
  Widget build(BuildContext context) {
    final service = ref.watch(hyperOsDiagnosticsServiceProvider);
    final scheme = Theme.of(context).colorScheme;

    return Scaffold(
      appBar: AppBar(
        title: const Text('Cek Kesehatan Alarm HyperOS'),
        actions: <Widget>[
          IconButton(
            tooltip: 'Periksa Ulang',
            icon: const Icon(Icons.refresh_rounded),
            onPressed: _refresh,
          ),
        ],
      ),
      body: FutureBuilder<HyperOsHealthReport>(
        future: _healthFuture,
        builder: (context, snapshot) {
          if (snapshot.connectionState == ConnectionState.waiting) {
            return const Center(child: CircularProgressIndicator());
          }
          if (snapshot.hasError) {
            return Center(
              child: Padding(
                padding: const EdgeInsets.all(20),
                child: Text('Gagal memeriksa izin perangkat: ${snapshot.error}'),
              ),
            );
          }

          final report = snapshot.data!;
          if (!report.isAndroid) {
            return ListView(
              padding: const EdgeInsets.all(16),
              children: <Widget>[
                Card(
                  child: Padding(
                    padding: const EdgeInsets.all(20),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: <Widget>[
                        Row(
                          children: <Widget>[
                            Icon(
                              Icons.desktop_windows_rounded,
                              size: 32,
                              color: scheme.primary,
                            ),
                            const SizedBox(width: 12),
                            Expanded(
                              child: Text(
                                'Mode Desktop Windows / Non-Android',
                                style: Theme.of(context)
                                    .textTheme
                                    .titleMedium
                                    ?.copyWith(fontWeight: FontWeight.w700),
                              ),
                            ),
                          ],
                        ),
                        const SizedBox(height: 12),
                        const Text(
                          'Pembatasan latar belakang Xiaomi HyperOS tidak berlaku pada perangkat Desktop. '
                          'Alarm desktop berjalan menggunakan timer aktif selama aplikasi AWAKEN terbuka, '
                          'dan tetap mendukung sinkronisasi Sync Dismiss melalui LAN dengan POCO F6.',
                        ),
                      ],
                    ),
                  ),
                ),
              ],
            );
          }

          return ListView(
            padding: const EdgeInsets.all(16),
            children: <Widget>[
              Card(
                child: Padding(
                  padding: const EdgeInsets.all(16),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      Text(
                        'Status Izin Android',
                        style: Theme.of(context)
                            .textTheme
                            .titleMedium
                            ?.copyWith(fontWeight: FontWeight.w700),
                      ),
                      const SizedBox(height: 10),
                      _PermissionRow(
                        title: 'Exact Alarm (SCHEDULE_EXACT_ALARM)',
                        granted: report.exactAlarmGranted,
                        description:
                            'Wajib agar alarm berbunyi tepat waktu meski layar mati.',
                      ),
                      const Divider(),
                      _PermissionRow(
                        title: 'Notifikasi (POST_NOTIFICATIONS)',
                        granted: report.notificationGranted,
                        description:
                            'Diperlukan untuk menampilkan notifikasi alarm & layar penuh.',
                      ),
                      const Divider(),
                      _PermissionRow(
                        title: 'Bebas Penghemat Baterai (Ignore Battery Optimizations)',
                        granted: report.batteryOptimizationIgnored,
                        description:
                            'Mencegah sistem mematikan layanan alarm di latar belakang.',
                      ),
                      const SizedBox(height: 14),
                      FilledButton.icon(
                        onPressed: () async {
                          await service.openAppSettings();
                        },
                        icon: const Icon(Icons.settings_applications_rounded),
                        label: const Text('Buka Pengaturan Aplikasi Android'),
                      ),
                    ],
                  ),
                ),
              ),
              const SizedBox(height: 16),
              Card(
                child: Padding(
                  padding: const EdgeInsets.all(16),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      Row(
                        children: <Widget>[
                          Icon(Icons.checklist_rounded, color: scheme.primary),
                          const SizedBox(width: 8),
                          Text(
                            'Checklist POCO F6 / Xiaomi HyperOS',
                            style: Theme.of(context)
                                .textTheme
                                .titleMedium
                                ?.copyWith(fontWeight: FontWeight.w700),
                          ),
                        ],
                      ),
                      const SizedBox(height: 12),
                      const _HyperOsStep(
                        step: '1',
                        title: 'Aktifkan Mulai Otomatis (Autostart)',
                        detail:
                            'Setelan → Aplikasi → Kelola Aplikasi → AWAKEN → aktifkan Mulai Otomatis di Latar Belakang.',
                      ),
                      const SizedBox(height: 10),
                      const _HyperOsStep(
                        step: '2',
                        title: 'Penghemat Baterai: Tanpa Pembatasan (No Restrictions)',
                        detail:
                            'Info Aplikasi AWAKEN → Penghemat Baterai → pilih "Tidak ada pembatasan" (No restrictions).',
                      ),
                      const SizedBox(height: 10),
                      const _HyperOsStep(
                        step: '3',
                        title: 'Kunci Aplikasi di Recents (Lock in Recents)',
                        detail:
                            'Buka daftar aplikasi terbaru (Recents) → tekan lama kartu AWAKEN → ketuk ikon Gembok agar tidak dibersihkan RAM cleaner.',
                      ),
                    ],
                  ),
                ),
              ),
            ],
          );
        },
      ),
    );
  }
}

class _PermissionRow extends StatelessWidget {
  final String title;
  final bool granted;
  final String description;

  const _PermissionRow({
    required this.title,
    required this.granted,
    required this.description,
  });

  @override
  Widget build(BuildContext context) {
    final color = granted ? const Color(0xFF10B981) : const Color(0xFFEF4444);
    return ListTile(
      contentPadding: EdgeInsets.zero,
      leading: Icon(
        granted ? Icons.check_circle_rounded : Icons.warning_amber_rounded,
        color: color,
      ),
      title: Text(title, style: const TextStyle(fontWeight: FontWeight.w600)),
      subtitle: Text(description),
      trailing: Chip(
        label: Text(
          granted ? 'Aktif' : 'Perlu Izin',
          style: TextStyle(color: color, fontWeight: FontWeight.w700),
        ),
        backgroundColor: color.withValues(alpha: 0.14),
        side: BorderSide(color: color.withValues(alpha: 0.35)),
        visualDensity: VisualDensity.compact,
      ),
    );
  }
}

class _HyperOsStep extends StatelessWidget {
  final String step;
  final String title;
  final String detail;

  const _HyperOsStep({
    required this.step,
    required this.title,
    required this.detail,
  });

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: <Widget>[
        CircleAvatar(
          radius: 14,
          backgroundColor: scheme.primaryContainer,
          child: Text(
            step,
            style: TextStyle(
              fontWeight: FontWeight.w800,
              color: scheme.onPrimaryContainer,
              fontSize: 12,
            ),
          ),
        ),
        const SizedBox(width: 12),
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              Text(title, style: const TextStyle(fontWeight: FontWeight.w700)),
              const SizedBox(height: 2),
              Text(detail, style: Theme.of(context).textTheme.bodySmall),
            ],
          ),
        ),
      ],
    );
  }
}
