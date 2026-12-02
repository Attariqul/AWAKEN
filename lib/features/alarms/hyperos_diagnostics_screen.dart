import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/providers/app_providers.dart';
import '../../core/theme/awaken_theme.dart';
import '../../core/widgets/awaken_ui.dart';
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
    final t = context.tokens;

    return Scaffold(
      appBar: AppBar(
        title: const Text('Cek Kesehatan Alarm HyperOS'),
        actions: <Widget>[
          IconButton(
            tooltip: 'Periksa Ulang',
            icon: const Icon(Icons.refresh_rounded),
            onPressed: _refresh,
          ),
          const SizedBox(width: 8),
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
              padding: const EdgeInsets.symmetric(vertical: 16),
              children: <Widget>[
                AwakenPageBody(
                  child: AwakenSurfaceCard(
                    padding: const EdgeInsets.all(20),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: <Widget>[
                        AwakenSectionHeader(
                          icon: Icons.desktop_windows_rounded,
                          iconColor: t.primary,
                          title: 'Mode Desktop Windows / Non-Android',
                          subtitle: 'Status layanan alarm lokal desktop',
                        ),
                        const SizedBox(height: AwakenSpace.md),
                        Text(
                          'Pembatasan latar belakang Xiaomi HyperOS tidak berlaku pada perangkat Desktop. '
                          'Alarm desktop berjalan menggunakan timer aktif selama aplikasi AWAKEN terbuka, '
                          'dan tetap mendukung sinkronisasi Sync Dismiss melalui LAN dengan POCO F6.',
                          style: Theme.of(context).textTheme.bodyMedium,
                        ),
                      ],
                    ),
                  ),
                ),
              ],
            );
          }

          return ListView(
            padding: const EdgeInsets.symmetric(vertical: 16),
            children: <Widget>[
              AwakenPageBody(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: <Widget>[
                    AwakenSurfaceCard(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          AwakenSectionHeader(
                            icon: Icons.verified_user_outlined,
                            iconColor: t.primary,
                            title: 'Status Izin Android',
                            subtitle:
                                'Pastikan seluruh izin aktif untuk ketepatan alarm.',
                          ),
                          const SizedBox(height: AwakenSpace.md),
                          _PermissionRow(
                            title: 'Exact Alarm (SCHEDULE_EXACT_ALARM)',
                            granted: report.exactAlarmGranted,
                            description:
                                'Wajib agar alarm berbunyi tepat waktu meski layar mati.',
                          ),
                          const Padding(
                            padding: EdgeInsets.symmetric(vertical: 8),
                            child: Divider(),
                          ),
                          _PermissionRow(
                            title: 'Notifikasi (POST_NOTIFICATIONS)',
                            granted: report.notificationGranted,
                            description:
                                'Diperlukan untuk menampilkan notifikasi alarm & layar penuh.',
                          ),
                          const Padding(
                            padding: EdgeInsets.symmetric(vertical: 8),
                            child: Divider(),
                          ),
                          _PermissionRow(
                            title:
                                'Bebas Penghemat Baterai (Ignore Battery Optimizations)',
                            granted: report.batteryOptimizationIgnored,
                            description:
                                'Mencegah sistem mematikan layanan alarm di latar belakang.',
                          ),
                          const SizedBox(height: AwakenSpace.lg),
                          Wrap(
                            spacing: 10,
                            runSpacing: 10,
                            children: <Widget>[
                              FilledButton.tonalIcon(
                                onPressed: () async {
                                  await ref
                                      .read(alarmSchedulerProvider)
                                      .requestAndroidAlarmPermissions();
                                  _refresh();
                                },
                                icon: const Icon(
                                  Icons.notifications_active_outlined,
                                ),
                                label: const Text(
                                  'Minta Izin Alarm & Notifikasi',
                                ),
                              ),
                              FilledButton.icon(
                                onPressed: () async {
                                  await service.openAppSettings();
                                },
                                icon: const Icon(
                                  Icons.settings_applications_rounded,
                                ),
                                label: const Text(
                                  'Buka Pengaturan Aplikasi Android',
                                ),
                              ),
                            ],
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: AwakenSpace.lg),
                    AwakenSurfaceCard(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          AwakenSectionHeader(
                            icon: Icons.checklist_rounded,
                            iconColor: t.accent,
                            title: 'Checklist POCO F6 / Xiaomi HyperOS',
                            subtitle:
                                'Langkah manual agar alarm tetap menyala pasca restart.',
                          ),
                          const SizedBox(height: AwakenSpace.md),
                          const _HyperOsStep(
                            step: '1',
                            title: 'Aktifkan Mulai Otomatis (Autostart)',
                            detail:
                                'Setelan → Aplikasi → Kelola Aplikasi → AWAKEN → aktifkan Mulai Otomatis di Latar Belakang.',
                          ),
                          const SizedBox(height: 12),
                          const _HyperOsStep(
                            step: '2',
                            title:
                                'Penghemat Baterai: Tanpa Pembatasan (No Restrictions)',
                            detail:
                                'Info Aplikasi AWAKEN → Penghemat Baterai → pilih "Tidak ada pembatasan" (No restrictions).',
                          ),
                          const SizedBox(height: 12),
                          const _HyperOsStep(
                            step: '3',
                            title: 'Kunci Aplikasi di Recents (Lock in Recents)',
                            detail:
                                'Buka daftar aplikasi terbaru (Recents) → tekan lama kartu AWAKEN → ketuk ikon Gembok agar tidak dibersihkan RAM cleaner.',
                          ),
                        ],
                      ),
                    ),
                  ],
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
    final t = context.tokens;
    final color = granted ? t.accent : t.danger;
    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: <Widget>[
        Padding(
          padding: const EdgeInsets.only(top: 2),
          child: Icon(
            granted ? Icons.check_circle_rounded : Icons.warning_amber_rounded,
            color: color,
          ),
        ),
        const SizedBox(width: 12),
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              Text(title, style: const TextStyle(fontWeight: FontWeight.w700)),
              const SizedBox(height: 2),
              Text(description, style: Theme.of(context).textTheme.bodySmall),
            ],
          ),
        ),
        const SizedBox(width: 8),
        AwakenStatusBadge(
          compact: true,
          label: granted ? 'Aktif' : 'Perlu Izin',
          color: color,
        ),
      ],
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
    final t = context.tokens;
    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: <Widget>[
        Container(
          width: 28,
          height: 28,
          alignment: Alignment.center,
          decoration: BoxDecoration(
            color: t.primarySoft,
            borderRadius: BorderRadius.circular(8),
            border: Border.all(color: t.primary.withValues(alpha: 0.3)),
          ),
          child: Text(
            step,
            style: TextStyle(
              fontWeight: FontWeight.w800,
              color: t.isDark ? t.textPrimary : t.primary,
              fontSize: 12.5,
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
