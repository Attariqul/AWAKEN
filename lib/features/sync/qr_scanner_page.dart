import 'dart:async';

import 'package:flutter/material.dart';
import 'package:mobile_scanner/mobile_scanner.dart';
import 'package:permission_handler/permission_handler.dart';

import '../../core/theme/awaken_theme.dart';
import '../../core/widgets/awaken_ui.dart';

/// Halaman pemindaian QR Pairing AWAKEN dengan manajemen izin kamera dan siklus hidup CameraX yang aman.
class QrScannerPage extends StatefulWidget {
  const QrScannerPage({super.key});

  @override
  State<QrScannerPage> createState() => _QrScannerPageState();
}

class _QrScannerPageState extends State<QrScannerPage>
    with WidgetsBindingObserver {
  late final MobileScannerController _controller;

  bool _handled = false;
  bool _isCheckingPermission = true;
  bool _isRequestingPermission = false;
  bool _permissionGranted = false;
  bool _permissionPermanentlyDenied = false;
  bool _cameraStarted = false;
  String? _startupError;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _controller = MobileScannerController(
      autoStart: false,
      facing: CameraFacing.back,
      detectionSpeed: DetectionSpeed.noDuplicates,
      formats: const <BarcodeFormat>[BarcodeFormat.qrCode],
    );
    unawaited(_initPermissionAndCamera(requestIfNeeded: true));
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    unawaited(_controller.dispose());
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (_isRequestingPermission || _handled) {
      return;
    }

    switch (state) {
      case AppLifecycleState.inactive:
      case AppLifecycleState.paused:
        if (_cameraStarted) {
          _cameraStarted = false;
          unawaited(_controller.stop());
        }
      case AppLifecycleState.resumed:
        unawaited(_initPermissionAndCamera(requestIfNeeded: false));
      case AppLifecycleState.detached:
      case AppLifecycleState.hidden:
        break;
    }
  }

  Future<void> _initPermissionAndCamera({
    required bool requestIfNeeded,
  }) async {
    if (_isRequestingPermission || _handled) {
      return;
    }

    var status = await Permission.camera.status;
    if (!status.isGranted && requestIfNeeded) {
      _isRequestingPermission = true;
      try {
        status = await Permission.camera.request();
      } finally {
        _isRequestingPermission = false;
      }
    }

    if (!mounted || _handled) {
      return;
    }

    if (status.isGranted) {
      setState(() {
        _permissionGranted = true;
        _permissionPermanentlyDenied = false;
        _isCheckingPermission = false;
        _startupError = null;
      });
      await WidgetsBinding.instance.endOfFrame;
      if (mounted && !_handled) {
        await _startCamera();
      }
    } else {
      setState(() {
        _permissionGranted = false;
        _permissionPermanentlyDenied =
            status.isPermanentlyDenied || status.isRestricted;
        _isCheckingPermission = false;
        _cameraStarted = false;
      });
    }
  }

  Future<void> _startCamera() async {
    if (_handled || !_permissionGranted || !mounted) {
      return;
    }
    try {
      await _controller.start();
      if (!mounted) return;
      setState(() {
        _cameraStarted = true;
        _startupError = null;
      });
    } on MobileScannerException catch (e) {
      if (e.errorCode == MobileScannerErrorCode.controllerAlreadyInitialized ||
          e.errorCode == MobileScannerErrorCode.controllerInitializing) {
        if (mounted) {
          setState(() {
            _cameraStarted = true;
            _startupError = null;
          });
        }
        return;
      }
      if (!mounted) return;
      setState(() {
        _cameraStarted = false;
        _startupError = _describeScannerException(e);
      });
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _cameraStarted = false;
        _startupError = 'Gagal mengaktifkan kamera: $e';
      });
    }
  }

  Future<void> _restartCamera() async {
    if (_handled || !mounted) return;
    setState(() {
      _startupError = null;
      _cameraStarted = false;
    });
    try {
      await _controller.stop();
    } catch (_) {}
    await Future<void>.delayed(const Duration(milliseconds: 250));
    if (mounted && !_handled) {
      await _startCamera();
    }
  }

  Future<void> _onDetect(BarcodeCapture capture) async {
    if (_handled) return;
    for (final barcode in capture.barcodes) {
      final value = barcode.rawValue;
      if (value != null && value.isNotEmpty) {
        _handled = true;
        _cameraStarted = false;
        try {
          await _controller.stop();
        } catch (_) {}
        if (mounted) {
          Navigator.of(context).pop(value);
        }
        return;
      }
    }
  }

  String _describeScannerException(MobileScannerException error) {
    final detail = error.errorDetails?.message;
    final base = switch (error.errorCode) {
      MobileScannerErrorCode.permissionDenied =>
        'Izin kamera ditolak oleh sistem Android.',
      MobileScannerErrorCode.unsupported =>
        'Kamera belakang tidak tersedia atau tidak didukung pada perangkat ini.',
      MobileScannerErrorCode.controllerNotAttached =>
        'Tampilan kamera belum siap terpasang di layar.',
      MobileScannerErrorCode.controllerDisposed =>
        'Sesi kamera sudah ditutup.',
      _ => error.errorCode.message,
    };
    if (detail != null && detail.isNotEmpty && detail != base) {
      return '$base (${error.errorCode.name}: $detail)';
    }
    return '$base (${error.errorCode.name})';
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;

    return Scaffold(
      appBar: AppBar(
        title: const Text('Scan QR Pairing AWAKEN'),
        actions: <Widget>[
          if (_permissionGranted) ...<Widget>[
            ValueListenableBuilder<MobileScannerState>(
              valueListenable: _controller,
              builder: (context, state, _) {
                final torchUnavailable =
                    state.torchState == TorchState.unavailable;
                final torchOn = state.torchState == TorchState.on;
                return IconButton(
                  tooltip: torchOn ? 'Matikan Senter' : 'Nyalakan Senter',
                  onPressed:
                      torchUnavailable ? null : () => _controller.toggleTorch(),
                  icon: Icon(
                    torchOn ? Icons.flash_on_rounded : Icons.flash_off_rounded,
                  ),
                );
              },
            ),
            IconButton(
              tooltip: 'Ganti Kamera',
              onPressed: () => _controller.switchCamera(),
              icon: const Icon(Icons.cameraswitch_rounded),
            ),
            IconButton(
              tooltip: 'Aktifkan Ulang Kamera',
              onPressed: _restartCamera,
              icon: const Icon(Icons.refresh_rounded),
            ),
          ],
          const SizedBox(width: 4),
        ],
      ),
      body: _buildBody(context, t),
    );
  }

  Widget _buildBody(BuildContext context, AwakenTokens t) {
    if (_isCheckingPermission) {
      return const Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            CircularProgressIndicator(),
            SizedBox(height: 12),
            Text('Memeriksa izin kamera...'),
          ],
        ),
      );
    }

    if (!_permissionGranted) {
      return Center(
        child: Padding(
          padding: const EdgeInsets.all(AwakenSpace.xl),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 440),
            child: AwakenSurfaceCard(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  AwakenSectionHeader(
                    icon: Icons.no_photography_rounded,
                    iconColor: t.warning,
                    title: 'Izin Kamera Diperlukan',
                    subtitle: _permissionPermanentlyDenied
                        ? 'Izin kamera diblokir permanen di pengaturan perangkat.'
                        : 'Berikan izin kamera untuk memindai QR Pairing LAN.',
                  ),
                  const SizedBox(height: AwakenSpace.md),
                  Text(
                    'AWAKEN hanya memakai kamera secara lokal saat memindai QR Pairing perangkat di jaringan Wi-Fi yang sama.',
                    style: Theme.of(context).textTheme.bodySmall,
                  ),
                  const SizedBox(height: AwakenSpace.lg),
                  Wrap(
                    spacing: 10,
                    runSpacing: 10,
                    alignment: WrapAlignment.center,
                    children: <Widget>[
                      if (!_permissionPermanentlyDenied)
                        FilledButton.icon(
                          onPressed: () =>
                              _initPermissionAndCamera(requestIfNeeded: true),
                          icon: const Icon(Icons.camera_alt_rounded),
                          label: const Text('Minta Izin Kamera'),
                        ),
                      OutlinedButton.icon(
                        onPressed: () async {
                          await openAppSettings();
                        },
                        icon: const Icon(Icons.settings_rounded),
                        label: const Text('Buka Pengaturan Aplikasi'),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ),
        ),
      );
    }

    if (_startupError != null) {
      return _buildErrorView(context, t, _startupError!);
    }

    return Stack(
      children: <Widget>[
        Positioned.fill(
          child: MobileScanner(
            controller: _controller,
            useAppLifecycleState: false,
            onDetect: _onDetect,
            placeholderBuilder: (context) => const ColoredBox(
              color: Colors.black,
              child: Center(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    CircularProgressIndicator(color: Colors.white),
                    SizedBox(height: 12),
                    Text(
                      'Mengaktifkan kamera...',
                      style: TextStyle(color: Colors.white),
                    ),
                  ],
                ),
              ),
            ),
            errorBuilder: (context, error) => _buildErrorView(
              context,
              t,
              _describeScannerException(error),
            ),
          ),
        ),
        IgnorePointer(
          child: Center(
            child: Container(
              width: 248,
              height: 248,
              decoration: BoxDecoration(
                borderRadius: BorderRadius.circular(20),
                border: Border.all(
                  color: Colors.white.withValues(alpha: 0.85),
                  width: 2.5,
                ),
              ),
            ),
          ),
        ),
        Positioned(
          left: 20,
          right: 20,
          bottom: 28,
          child: IgnorePointer(
            child: Center(
              child: Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 10,
                ),
                decoration: BoxDecoration(
                  color: Colors.black.withValues(alpha: 0.68),
                  borderRadius: BorderRadius.circular(999),
                  border: Border.all(
                    color: Colors.white.withValues(alpha: 0.2),
                  ),
                ),
                child: const Text(
                  'Arahkan kamera ke QR Pairing AWAKEN',
                  textAlign: TextAlign.center,
                  style: TextStyle(
                    color: Colors.white,
                    fontWeight: FontWeight.w600,
                    fontSize: 13,
                  ),
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildErrorView(
    BuildContext context,
    AwakenTokens t,
    String message,
  ) {
    return ColoredBox(
      color: t.canvas,
      child: Center(
        child: Padding(
          padding: const EdgeInsets.all(AwakenSpace.xl),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 440),
            child: AwakenSurfaceCard(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  AwakenSectionHeader(
                    icon: Icons.videocam_off_rounded,
                    iconColor: t.danger,
                    title: 'Kamera Tidak Dapat Diaktifkan',
                    subtitle: 'Terjadi kendala saat membuka kamera QR.',
                  ),
                  const SizedBox(height: AwakenSpace.md),
                  Container(
                    width: double.infinity,
                    padding: const EdgeInsets.all(12),
                    decoration: BoxDecoration(
                      color: t.surfaceSubtle,
                      borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
                      border: Border.all(color: t.border),
                    ),
                    child: Text(
                      message,
                      style: Theme.of(context).textTheme.bodySmall,
                    ),
                  ),
                  const SizedBox(height: AwakenSpace.lg),
                  Wrap(
                    spacing: 10,
                    runSpacing: 10,
                    alignment: WrapAlignment.center,
                    children: <Widget>[
                      FilledButton.icon(
                        onPressed: _restartCamera,
                        icon: const Icon(Icons.refresh_rounded),
                        label: const Text('Coba Aktifkan Lagi'),
                      ),
                      OutlinedButton.icon(
                        onPressed: () async {
                          await openAppSettings();
                        },
                        icon: const Icon(Icons.settings_rounded),
                        label: const Text('Buka Pengaturan'),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
