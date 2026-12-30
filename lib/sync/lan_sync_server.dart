import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math';
import 'dart:typed_data';

import 'package:shelf/shelf.dart';
import 'package:shelf/shelf_io.dart' as shelf_io;
import 'package:shelf_router/shelf_router.dart';
import 'package:shelf_web_socket/shelf_web_socket.dart';
import 'package:web_socket_channel/web_socket_channel.dart';

import '../core/constants/app_constants.dart';
import '../core/crypto/crypto_provider.dart';
import '../core/crypto/secret_store.dart';
import '../core/database/app_database.dart';
import '../core/utils/date_time_utils.dart';
import '../data/models/paired_device_model.dart';
import '../data/repositories/alarm_repository.dart';
import '../data/repositories/sync_repository.dart';
import 'lww_merger.dart';
import 'sync_transport.dart';

/// Informasi sesi pairing 60 detik yang aktif pada host LAN.
class PairingSessionInfo {
  final String pin;
  final DateTime expiresAt;
  final int attemptsUsed;
  final int maxAttempts;
  final bool isLocked;
  final String hostDeviceId;
  final String hostDeviceName;
  final String hostPlatform;
  final int port;
  final List<String> hostIps;

  const PairingSessionInfo({
    required this.pin,
    required this.expiresAt,
    required this.attemptsUsed,
    required this.maxAttempts,
    required this.isLocked,
    required this.hostDeviceId,
    required this.hostDeviceName,
    required this.hostPlatform,
    required this.port,
    this.hostIps = const <String>[],
  });

  bool get isExpired => DateTime.now().toUtc().isAfter(expiresAt);

  bool get isActive => !isLocked && !isExpired;

  int get remainingSeconds {
    if (isExpired) return 0;
    final diff = expiresAt.difference(DateTime.now().toUtc()).inSeconds;
    return diff < 0 ? 0 : diff;
  }

  /// Membangun string JSON ringkas untuk ditampilkan sebagai QR Code pairing.
  String buildQrPayload({String? preferredIp}) {
    final ip = preferredIp ?? (hostIps.isNotEmpty ? hostIps.first : '');
    return jsonEncode(<String, dynamic>{
      'v': AppConstants.protocolVersion,
      'ip': ip,
      'port': port,
      'pin': pin,
      'device_id': hostDeviceId,
      'device_name': hostDeviceName,
    });
  }
}

class _ActivePairingSession {
  final String pin;
  final EphemeralKeyPair keyPair;
  final DateTime expiresAt;
  final List<String> hostIps;
  int attemptsUsed = 0;
  bool isLocked = false;

  _ActivePairingSession({
    required this.pin,
    required this.keyPair,
    required this.expiresAt,
    required this.hostIps,
  });
}

/// Server sinkronisasi LAN terenkripsi (HTTP REST + WebSocket) berbasis `shelf`.
class LanSyncServer {
  final AppDatabase database;
  final SyncRepository syncRepository;
  final CryptoProvider crypto;
  final SecretStore secretStore;
  final DateTime Function() _clock;
  final void Function()? onDataMerged;
  final void Function(RemoteSyncEvent event)? onRemoteEvent;

  final Random _secureRandom = Random.secure();
  final Map<String, DateTime> _usedNonces = <String, DateTime>{};
  final Map<String, WebSocketChannel> _wsClients = <String, WebSocketChannel>{};
  final StreamController<RemoteSyncEvent> _remoteEventsController =
      StreamController<RemoteSyncEvent>.broadcast();
  Future<void> _pairLock = Future<void>.value();

  static const int _maxPairBodyBytes = 16 * 1024;
  static const int _maxSyncBodyBytes = 10 * 1024 * 1024;
  static const int _maxWsMessageChars = 64 * 1024;

  HttpServer? _server;
  _ActivePairingSession? _pairingSession;

  LanSyncServer({
    required this.database,
    required this.syncRepository,
    required this.crypto,
    required this.secretStore,
    DateTime Function()? clock,
    this.onDataMerged,
    this.onRemoteEvent,
  }) : _clock = clock ?? (() => DateTime.now().toUtc());

  bool get isRunning => _server != null;
  int? get boundPort => _server?.port;
  int get connectedWsCount => _wsClients.length;
  Stream<RemoteSyncEvent> get remoteEvents => _remoteEventsController.stream;

  PairingSessionInfo? get currentPairingSession {
    final session = _pairingSession;
    if (session == null) return null;
    return PairingSessionInfo(
      pin: session.pin,
      expiresAt: session.expiresAt,
      attemptsUsed: session.attemptsUsed,
      maxAttempts: AppConstants.maxPairingAttempts,
      isLocked: session.isLocked,
      hostDeviceId: database.localDeviceId,
      hostDeviceName: database.localDeviceName,
      hostPlatform: database.localPlatform,
      port: boundPort ?? AppConstants.defaultSyncPort,
      hostIps: session.hostIps,
    );
  }

  /// Menjalankan server LAN pada [port] (gunakan `0` untuk port acak saat uji integrasi).
  Future<int> start({
    int port = AppConstants.defaultSyncPort,
    InternetAddress? bindAddress,
  }) async {
    if (_server != null) return _server!.port;

    final router = Router()
      ..get('/api/v1/health', _handleHealth)
      ..get('/api/v1/pair/challenge', _handlePairChallenge)
      ..post('/api/v1/pair', _handlePair)
      ..post('/api/v1/sync', _handleSync)
      ..get('/api/v1/ws', _handleWebSocket);

    final handler = const Pipeline().addHandler(router.call);
    _server = await shelf_io.serve(
      handler,
      bindAddress ?? InternetAddress.anyIPv4,
      port,
    );
    _server!.idleTimeout = const Duration(seconds: 20);
    return _server!.port;
  }

  /// Memutus koneksi WebSocket server aktif untuk peer tertentu (mis. saat unpair).
  Future<void> disconnectPeer(String deviceId) async {
    final ch = _wsClients.remove(deviceId);
    if (ch != null) {
      try {
        await ch.sink.close();
      } catch (_) {}
    }
  }

  Future<String> _readBoundedBody(
    Request request, {
    required int maxBytes,
    required Duration timeout,
  }) async {
    final contentLen = request.contentLength;
    if (contentLen != null && contentLen > maxBytes) {
      throw const _BodyLimitException();
    }
    final bytes = BytesBuilder(copy: false);
    var total = 0;
    await for (final chunk in request.read().timeout(timeout)) {
      total += chunk.length;
      if (total > maxBytes) {
        throw const _BodyLimitException();
      }
      bytes.add(chunk);
    }
    return utf8.decode(bytes.takeBytes());
  }

  /// Menghentikan server dan menutup seluruh koneksi WebSocket aktif.
  Future<void> stop() async {
    _pairingSession = null;
    _usedNonces.clear();

    final clients = _wsClients.values.toList();
    _wsClients.clear();
    for (final channel in clients) {
      try {
        await channel.sink.close();
      } catch (_) {}
    }

    final srv = _server;
    _server = null;
    if (srv != null) {
      await srv.close(force: true);
    }
  }

  /// Melepaskan resource server termasuk stream event.
  Future<void> dispose() async {
    await stop();
    if (!_remoteEventsController.isClosed) {
      await _remoteEventsController.close();
    }
  }

  /// Membuka jendela pairing 60 detik dengan pasangan kunci X25519 baru dan PIN 6 digit.
  Future<PairingSessionInfo> openPairingWindow({
    Duration? duration,
    List<String> hostIps = const <String>[],
  }) async {
    final keyPair = await crypto.generateEphemeralKeyPair();
    final pin = List<int>.generate(6, (_) => _secureRandom.nextInt(10)).join();
    final ttl =
        duration ?? const Duration(seconds: AppConstants.pairingWindowSeconds);
    _pairingSession = _ActivePairingSession(
      pin: pin,
      keyPair: keyPair,
      expiresAt: _nowUtc().add(ttl),
      hostIps: List<String>.unmodifiable(hostIps),
    );
    return currentPairingSession!;
  }

  /// Menutup jendela pairing aktif secara manual.
  void closePairingWindow() {
    _pairingSession = null;
  }

  /// Menyiarkan event terenkripsi `alarm_dismissed` ke seluruh klien WS terpasang.
  Future<void> broadcastAlarmDismissed({
    required String alarmId,
    required String dismissedAtUtc,
    String? excludeDeviceId,
  }) async {
    final payload = <String, dynamic>{
      'type': 'alarm_dismissed',
      'from_device_id': database.localDeviceId,
      'alarm_id': alarmId,
      'dismissed_at_utc': dismissedAtUtc,
    };
    await _broadcastEncryptedEvent(payload, excludeDeviceId: excludeDeviceId);
  }

  /// Menyiarkan event terenkripsi `data_updated` ke seluruh klien WS terpasang.
  Future<void> broadcastDataUpdated({String? excludeDeviceId}) async {
    final payload = <String, dynamic>{
      'type': 'data_updated',
      'from_device_id': database.localDeviceId,
      'updated_at_utc': DateTimeUtils.formatUtcIso(_nowUtc()),
    };
    await _broadcastEncryptedEvent(payload, excludeDeviceId: excludeDeviceId);
  }

  Future<void> _broadcastEncryptedEvent(
    Map<String, dynamic> payload, {
    String? excludeDeviceId,
  }) async {
    final plaintext = jsonEncode(payload);
    final nowSec = _nowUtc().millisecondsSinceEpoch ~/ 1000;

    final targets = Map<String, WebSocketChannel>.from(_wsClients);
    for (final entry in targets.entries) {
      if (excludeDeviceId != null && entry.key == excludeDeviceId) continue;
      final secret = await secretStore.readSecret(entry.key);
      if (secret == null) continue;
      try {
        final envelope = await crypto.encryptAndSign(
          sharedSecret: secret,
          method: 'WS',
          path: '/api/v1/ws',
          plaintextUtf8: plaintext,
          timestampSec: nowSec,
        );
        entry.value.sink.add(jsonEncode(envelope.toJson()));
      } catch (_) {
        // Klien mungkin telah terputus; akan dibersihkan pada callback onDone.
      }
    }
  }

  Response _handleHealth(Request request) {
    final session = _pairingSession;
    final pairingOpen = session != null &&
        !session.isLocked &&
        !_nowUtc().isAfter(session.expiresAt);

    final info = PeerHealthInfo(
      deviceId: database.localDeviceId,
      deviceName: database.localDeviceName,
      platform: database.localPlatform,
      protocolVersion: AppConstants.protocolVersion,
      serverTimeUtc: DateTimeUtils.formatUtcIso(_nowUtc()),
      pairingOpen: pairingOpen,
    );
    return _jsonResponse(200, info.toJson());
  }

  Response _handlePairChallenge(Request request) {
    final session = _pairingSession;
    if (session == null) {
      return _jsonResponse(403, <String, dynamic>{
        'error': 'Jendela pairing tidak aktif.',
      });
    }
    if (session.isLocked) {
      return _jsonResponse(423, <String, dynamic>{
        'error':
            'Pairing terkunci karena ${AppConstants.maxPairingAttempts}x percobaan PIN gagal.',
        'locked': true,
      });
    }
    if (_nowUtc().isAfter(session.expiresAt)) {
      _pairingSession = null;
      return _jsonResponse(403, <String, dynamic>{
        'error': 'Jendela pairing telah kedaluwarsa.',
      });
    }

    return _jsonResponse(200, <String, dynamic>{
      'device_id': database.localDeviceId,
      'device_name': database.localDeviceName,
      'platform': database.localPlatform,
      'protocol_version': AppConstants.protocolVersion,
      'host_public_key_b64': base64Encode(session.keyPair.publicKeyBytes),
      'expires_at_utc': DateTimeUtils.formatUtcIso(session.expiresAt),
    });
  }

  Future<Response> _handlePair(Request request) async {
    // Serialisasi seluruh permintaan pairing agar race condition tidak membypass lockout 3x PIN.
    final prev = _pairLock;
    final completer = Completer<void>();
    _pairLock = completer.future;
    await prev;
    try {
      return await _handlePairLocked(request);
    } finally {
      completer.complete();
    }
  }

  Future<Response> _handlePairLocked(Request request) async {
    final session = _pairingSession;
    if (session == null) {
      return _jsonResponse(403, <String, dynamic>{
        'error': 'Jendela pairing tidak aktif.',
      });
    }
    if (session.isLocked) {
      return _jsonResponse(423, <String, dynamic>{
        'error':
            'Pairing terkunci karena ${AppConstants.maxPairingAttempts}x percobaan PIN gagal.',
        'locked': true,
      });
    }
    if (_nowUtc().isAfter(session.expiresAt)) {
      _pairingSession = null;
      return _jsonResponse(403, <String, dynamic>{
        'error': 'Jendela pairing telah kedaluwarsa.',
      });
    }

    final Map<String, dynamic> body;
    try {
      final raw = await _readBoundedBody(
        request,
        maxBytes: _maxPairBodyBytes,
        timeout: const Duration(seconds: 5),
      );
      final decoded = jsonDecode(raw);
      if (decoded is! Map<String, dynamic>) {
        return _jsonResponse(400, <String, dynamic>{
          'error': 'Payload pairing harus berupa objek JSON.',
        });
      }
      body = decoded;
    } on _BodyLimitException {
      return _jsonResponse(413, <String, dynamic>{
        'error': 'Payload pairing melebihi batas ukuran.',
      });
    } on TimeoutException {
      return _jsonResponse(408, <String, dynamic>{
        'error': 'Waktu baca payload pairing habis.',
      });
    } catch (_) {
      return _jsonResponse(400, <String, dynamic>{
        'error': 'Format JSON pairing tidak valid.',
      });
    }

    final clientDeviceId = body['device_id'];
    final clientDeviceName = body['device_name'];
    final clientPlatform = body['platform'];
    final clientPubB64 = body['client_public_key_b64'];
    final proofB64 = body['proof_b64'];

    if (clientDeviceId is! String ||
        clientDeviceId.isEmpty ||
        clientDeviceName is! String ||
        clientDeviceName.isEmpty ||
        clientPlatform is! String ||
        !const <String>{'android', 'windows', 'linux'}
            .contains(clientPlatform) ||
        clientPubB64 is! String ||
        proofB64 is! String) {
      return _jsonResponse(400, <String, dynamic>{
        'error': 'Parameter pairing tidak lengkap atau tidak valid.',
      });
    }

    Uint8List clientPublicBytes;
    try {
      clientPublicBytes = Uint8List.fromList(base64Decode(clientPubB64));
    } catch (_) {
      return _jsonResponse(400, <String, dynamic>{
        'error': 'Kunci publik klien bukan base64 yang valid.',
      });
    }

    final Uint8List sharedSecret;
    try {
      sharedSecret = await crypto.derivePairingSharedSecret(
        ownKeyPair: session.keyPair,
        peerPublicKeyBytes: clientPublicBytes,
        pin: session.pin,
      );
    } catch (_) {
      return _jsonResponse(400, <String, dynamic>{
        'error': 'Kunci publik X25519 tidak valid.',
      });
    }

    final isProofValid = await crypto.verifyPairProof(
      sharedSecret: sharedSecret,
      deviceId: clientDeviceId,
      pin: session.pin,
      proofB64: proofB64,
    );

    if (!isProofValid) {
      session.attemptsUsed += 1;
      if (session.attemptsUsed >= AppConstants.maxPairingAttempts) {
        session.isLocked = true;
      }
      await syncRepository.addSyncLog(
        peerDeviceId: clientDeviceId,
        pushedCount: 0,
        pulledCount: 0,
        status: 'rejected',
        detail:
            'Pairing PIN/proof gagal (${session.attemptsUsed}/${AppConstants.maxPairingAttempts})',
      );
      final status = session.isLocked ? 423 : 401;
      return _jsonResponse(status, <String, dynamic>{
        'error': session.isLocked
            ? 'Pairing terkunci setelah ${AppConstants.maxPairingAttempts}x percobaan PIN salah.'
            : 'PIN pairing tidak cocok.',
        'attempts_used': session.attemptsUsed,
        'locked': session.isLocked,
      });
    }

    final hostProofB64 = await crypto.computePairProof(
      sharedSecret: sharedSecret,
      deviceId: database.localDeviceId,
      pin: session.pin,
    );
    final pairedAt = DateTimeUtils.formatUtcIso(_nowUtc());

    await secretStore.saveSecret(clientDeviceId, sharedSecret);
    await syncRepository.upsertPairedDevice(
      PairedDeviceModel(
        deviceId: clientDeviceId,
        deviceName: clientDeviceName,
        platform: clientPlatform,
        lastIp: _extractRemoteIp(request),
        lastPort: AppConstants.defaultSyncPort,
        pairedAt: pairedAt,
      ),
    );

    // Tutup jendela pairing setelah pairing berhasil (single-use).
    _pairingSession = null;

    return _jsonResponse(200, <String, dynamic>{
      'device_id': database.localDeviceId,
      'device_name': database.localDeviceName,
      'platform': database.localPlatform,
      'host_proof_b64': hostProofB64,
      'paired_at_utc': pairedAt,
    });
  }

  Future<Response> _handleSync(Request request) async {
    final peerDeviceId = request.headers['x-awaken-device-id']?.trim() ?? '';
    if (peerDeviceId.isEmpty) {
      return _jsonResponse(401, <String, dynamic>{
        'error': 'Header X-Awaken-Device-Id wajib diisi.',
      });
    }

    final sharedSecret = await secretStore.readSecret(peerDeviceId);
    if (sharedSecret == null) {
      await syncRepository.addSyncLog(
        peerDeviceId: peerDeviceId,
        pushedCount: 0,
        pulledCount: 0,
        status: 'rejected',
        detail: 'Perangkat belum terpasang (secret tidak ditemukan).',
      );
      return _jsonResponse(401, <String, dynamic>{
        'error': 'Perangkat belum terpasang.',
      });
    }

    final EncryptedEnvelope envelope;
    try {
      final raw = await _readBoundedBody(
        request,
        maxBytes: _maxSyncBodyBytes,
        timeout: const Duration(seconds: 15),
      );
      final decoded = jsonDecode(raw);
      if (decoded is! Map<String, dynamic>) {
        throw const FormatException('Envelope bukan objek JSON');
      }
      envelope = EncryptedEnvelope.fromJson(decoded);
    } on _BodyLimitException {
      return _jsonResponse(413, <String, dynamic>{
        'error': 'Payload sync melebihi batas 10 MB.',
      });
    } on TimeoutException {
      return _jsonResponse(408, <String, dynamic>{
        'error': 'Waktu baca payload sync habis.',
      });
    } catch (_) {
      return _jsonResponse(400, <String, dynamic>{
        'error': 'Format amplop terenkripsi tidak valid.',
      });
    }

    // 1. Verifikasi HMAC-SHA256 & dekripsi AES-256-GCM terlebih dahulu.
    final String plaintext;
    try {
      plaintext = await crypto.verifyAndDecrypt(
        sharedSecret: sharedSecret,
        method: 'POST',
        path: '/api/v1/sync',
        envelope: envelope,
      );
    } on CryptoVerificationException catch (e) {
      await syncRepository.addSyncLog(
        peerDeviceId: peerDeviceId,
        pushedCount: 0,
        pulledCount: 0,
        status: 'rejected',
        detail: e.message,
      );
      return _jsonResponse(401, <String, dynamic>{
        'error': e.message,
      });
    }

    // 2. Proteksi replay berbasis nonce cache 120 detik.
    _pruneExpiredNonces();
    final nonceKey = '$peerDeviceId:${envelope.nonce}';
    if (_usedNonces.containsKey(nonceKey)) {
      await syncRepository.addSyncLog(
        peerDeviceId: peerDeviceId,
        pushedCount: 0,
        pulledCount: 0,
        status: 'rejected',
        detail: 'Replay attack terdeteksi (nonce duplikat).',
      );
      return _jsonResponse(401, <String, dynamic>{
        'error': 'replay_detected',
        'message': 'Nonce sudah pernah digunakan (replay ditolak).',
      });
    }

    // 3. Validasi jendela replay (±60s) dan batas clock skew (≤30s).
    final nowUtc = _nowUtc();
    final nowSec = nowUtc.millisecondsSinceEpoch ~/ 1000;
    final envelopeSkew = (nowSec - envelope.ts).abs();
    if (envelopeSkew > AppConstants.replayWindowSeconds) {
      await syncRepository.addSyncLog(
        peerDeviceId: peerDeviceId,
        pushedCount: 0,
        pulledCount: 0,
        status: 'rejected',
        detail: 'Timestamp amplop di luar jendela replay ±60s (${envelopeSkew}s).',
      );
      return _jsonResponse(401, <String, dynamic>{
        'error': 'replay_window_exceeded',
        'skew_seconds': envelopeSkew,
        'server_time_utc': DateTimeUtils.formatUtcIso(nowUtc),
      });
    }
    if (envelopeSkew > AppConstants.maxClockSkewSeconds) {
      await syncRepository.addSyncLog(
        peerDeviceId: peerDeviceId,
        pushedCount: 0,
        pulledCount: 0,
        status: 'rejected',
        detail: 'Selisih jam perangkat melebihi 30 detik (${envelopeSkew}s).',
      );
      return _jsonResponse(409, <String, dynamic>{
        'error': 'clock_skew',
        'skew_seconds': envelopeSkew,
        'server_time_utc': DateTimeUtils.formatUtcIso(nowUtc),
      });
    }

    final Map<String, dynamic> payload;
    try {
      final decoded = jsonDecode(plaintext);
      if (decoded is! Map<String, dynamic>) {
        throw const FormatException('Payload sync bukan objek JSON');
      }
      payload = decoded;
    } catch (_) {
      return _jsonResponse(400, <String, dynamic>{
        'error': 'Isi payload sync tidak valid.',
      });
    }

    final clientTimeRaw = payload['client_time_utc'];
    if (clientTimeRaw is String && clientTimeRaw.isNotEmpty) {
      try {
        final clientTime = DateTimeUtils.parseUtcIso(clientTimeRaw);
        final skew = nowUtc.difference(clientTime).inSeconds.abs();
        if (skew > AppConstants.maxClockSkewSeconds) {
          await syncRepository.addSyncLog(
            peerDeviceId: peerDeviceId,
            pushedCount: 0,
            pulledCount: 0,
            status: 'rejected',
            detail: 'Clock skew payload melebihi 30 detik (${skew}s).',
          );
          return _jsonResponse(409, <String, dynamic>{
            'error': 'clock_skew',
            'skew_seconds': skew,
            'server_time_utc': DateTimeUtils.formatUtcIso(nowUtc),
          });
        }
      } catch (_) {
        return _jsonResponse(400, <String, dynamic>{
          'error': 'Format client_time_utc tidak valid.',
        });
      }
    }

    // Catat nonce yang valid agar tidak dapat diputar ulang selama 120 detik.
    _usedNonces[nonceKey] =
        nowUtc.add(const Duration(seconds: AppConstants.nonceTtlSeconds));

    // 4. Stempel watermark SEBELUM getLocalDelta agar perubahan lokal selama merge tidak terlewat.
    final sinceUtc =
        SyncRepository.subtractWatermarkOverlap(payload['since_utc'] as String?);
    final incomingTables = _normalizeTablesMap(payload['tables']);
    final incomingCount = _countTableRows(incomingTables);

    final watermark = DateTimeUtils.formatUtcIso(_nowUtc());
    final serverDelta = await syncRepository.getLocalDelta(sinceUtc);
    final serverDeltaCount = _countTableRows(serverDelta);

    final merger = LwwMerger(database);
    final mergeSummary = await merger.mergeTables(incomingTables);

    await syncRepository.updateLastSyncAt(peerDeviceId, watermark);
    await syncRepository.addSyncLog(
      peerDeviceId: peerDeviceId,
      pushedCount: serverDeltaCount,
      pulledCount: incomingCount,
      status: 'success',
      detail:
          'Host merge: +${mergeSummary.inserted} / ~${mergeSummary.updated} / =${mergeSummary.skipped}',
    );

    if (mergeSummary.totalApplied > 0) {
      onDataMerged?.call();
      unawaited(broadcastDataUpdated(excludeDeviceId: peerDeviceId));
    }

    final responsePayload = <String, dynamic>{
      'server_watermark_utc': watermark,
      'merge_summary': <String, int>{
        'inserted': mergeSummary.inserted,
        'updated': mergeSummary.updated,
        'skipped': mergeSummary.skipped,
      },
      'tables': serverDelta,
    };

    final responseEnvelope = await crypto.encryptAndSign(
      sharedSecret: sharedSecret,
      method: 'POST',
      path: '/api/v1/sync',
      plaintextUtf8: jsonEncode(responsePayload),
      timestampSec: _nowUtc().millisecondsSinceEpoch ~/ 1000,
    );

    return _jsonResponse(200, responseEnvelope.toJson());
  }

  Future<Response> _handleWebSocket(Request request) async {
    final params = request.url.queryParameters;
    final deviceId = params['device_id']?.trim() ?? '';
    final tsRaw = params['ts'] ?? '';
    final nonce = params['nonce'] ?? '';
    final token = params['token'] ?? '';

    final ts = int.tryParse(tsRaw);
    if (deviceId.isEmpty || ts == null || nonce.isEmpty || token.isEmpty) {
      return _jsonResponse(401, <String, dynamic>{
        'error': 'Parameter autentikasi WebSocket tidak lengkap.',
      });
    }

    final sharedSecret = await secretStore.readSecret(deviceId);
    if (sharedSecret == null) {
      return _jsonResponse(401, <String, dynamic>{
        'error': 'Perangkat WebSocket belum terpasang.',
      });
    }

    final nowUtc = _nowUtc();
    final nowSec = nowUtc.millisecondsSinceEpoch ~/ 1000;
    if ((nowSec - ts).abs() > AppConstants.replayWindowSeconds) {
      return _jsonResponse(401, <String, dynamic>{
        'error': 'Token WebSocket kedaluwarsa.',
      });
    }

    _pruneExpiredNonces();
    final wsNonceKey = 'ws:$deviceId:$nonce';
    if (_usedNonces.containsKey(wsNonceKey)) {
      return _jsonResponse(401, <String, dynamic>{
        'error': 'Nonce WebSocket sudah digunakan.',
      });
    }

    final valid = await crypto.verifyWsToken(
      sharedSecret: sharedSecret,
      deviceId: deviceId,
      ts: ts,
      nonce: nonce,
      tokenB64: token,
    );
    if (!valid) {
      return _jsonResponse(401, <String, dynamic>{
        'error': 'Token HMAC WebSocket tidak valid.',
      });
    }

    _usedNonces[wsNonceKey] =
        nowUtc.add(const Duration(seconds: AppConstants.nonceTtlSeconds));

    final handler = webSocketHandler((WebSocketChannel channel, String? _) {
      final previous = _wsClients.remove(deviceId);
      if (previous != null) {
        unawaited(previous.sink.close());
      }
      _wsClients[deviceId] = channel;

      channel.stream.listen(
        (dynamic rawMessage) {
          if (rawMessage is String) {
            unawaited(_handleIncomingWsMessage(deviceId, sharedSecret, rawMessage));
          }
        },
        onDone: () {
          if (identical(_wsClients[deviceId], channel)) {
            _wsClients.remove(deviceId);
          }
        },
        onError: (_) {
          if (identical(_wsClients[deviceId], channel)) {
            _wsClients.remove(deviceId);
          }
        },
      );
    });

    return handler(request);
  }

  Future<void> _handleIncomingWsMessage(
    String peerDeviceId,
    Uint8List sharedSecret,
    String rawMessage,
  ) async {
    if (rawMessage.length > _maxWsMessageChars) return;
    // Pastikan peer masih terpasang (belum di-unpair) sebelum memproses pesan WS.
    if (await secretStore.readSecret(peerDeviceId) == null) {
      await disconnectPeer(peerDeviceId);
      return;
    }
    try {
      final decodedEnv = jsonDecode(rawMessage);
      if (decodedEnv is! Map<String, dynamic>) return;
      final envelope = EncryptedEnvelope.fromJson(decodedEnv);

      final plaintext = await crypto.verifyAndDecrypt(
        sharedSecret: sharedSecret,
        method: 'WS',
        path: '/api/v1/ws',
        envelope: envelope,
      );

      final nowUtc = _nowUtc();
      final nowSec = nowUtc.millisecondsSinceEpoch ~/ 1000;
      if ((nowSec - envelope.ts).abs() > AppConstants.replayWindowSeconds) {
        return;
      }
      _pruneExpiredNonces();
      final wsMsgKey = 'wsmsg:$peerDeviceId:${envelope.nonce}';
      if (_usedNonces.containsKey(wsMsgKey)) return;
      _usedNonces[wsMsgKey] =
          nowUtc.add(const Duration(seconds: AppConstants.nonceTtlSeconds));

      final decodedPayload = jsonDecode(plaintext);
      if (decodedPayload is! Map<String, dynamic>) return;

      final type = decodedPayload['type'] as String? ?? '';
      final alarmId = decodedPayload['alarm_id'] as String?;
      final dismissedAtUtc = decodedPayload['dismissed_at_utc'] as String?;

      if (type == 'alarm_dismissed' &&
          alarmId != null &&
          alarmId.isNotEmpty &&
          dismissedAtUtc != null &&
          dismissedAtUtc.isNotEmpty) {
        final alarmRepo = AlarmRepository(database);
        await alarmRepo.markDismissed(alarmId, dismissedAtUtc);
        await broadcastAlarmDismissed(
          alarmId: alarmId,
          dismissedAtUtc: dismissedAtUtc,
          excludeDeviceId: peerDeviceId,
        );
      }

      final event = RemoteSyncEvent(
        type: type,
        fromDeviceId: peerDeviceId,
        alarmId: alarmId,
        dismissedAtUtc: dismissedAtUtc,
        payload: decodedPayload,
        receivedAt: _nowUtc(),
      );
      if (!_remoteEventsController.isClosed) {
        _remoteEventsController.add(event);
      }
      onRemoteEvent?.call(event);
    } catch (_) {
      // Abaikan frame rusak atau tanda tangan tidak valid.
    }
  }

  DateTime _nowUtc() => _clock().toUtc();

  void _pruneExpiredNonces() {
    final now = _nowUtc();
    _usedNonces.removeWhere((_, expiresAt) => now.isAfter(expiresAt));
  }

  String? _extractRemoteIp(Request request) {
    final connInfo = request.context['shelf.io.connection_info'];
    if (connInfo is HttpConnectionInfo) {
      return connInfo.remoteAddress.address;
    }
    return null;
  }

  Map<String, List<Map<String, Object?>>> _normalizeTablesMap(dynamic raw) {
    final normalized = <String, List<Map<String, Object?>>>{};
    if (raw is! Map) return normalized;
    for (final table in AppDatabase.syncTables) {
      final list = raw[table];
      if (list is List) {
        normalized[table] = list
            .whereType<Map>()
            .map((e) => Map<String, Object?>.from(e))
            .toList(growable: false);
      }
    }
    return normalized;
  }

  int _countTableRows(Map<String, List<Map<String, Object?>>> tables) {
    var count = 0;
    for (final rows in tables.values) {
      count += rows.length;
    }
    return count;
  }

  Response _jsonResponse(int statusCode, Map<String, dynamic> body) {
    return Response(
      statusCode,
      body: jsonEncode(body),
      headers: const <String, String>{
        'content-type': 'application/json; charset=utf-8',
      },
    );
  }
}

class _BodyLimitException implements Exception {
  const _BodyLimitException();
}
