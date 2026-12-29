import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:http/http.dart' as http;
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

export 'sync_transport.dart';

/// Klien sinkronisasi LAN terenkripsi (HTTP REST + WebSocket) yang mengimplementasikan [SyncTransport].
class LanSyncClient implements SyncTransport {
  static const Duration _httpTimeout = Duration(seconds: 10);

  final AppDatabase database;
  final SyncRepository syncRepository;
  final CryptoProvider crypto;
  final SecretStore secretStore;
  final http.Client _httpClient;
  final bool _ownsHttpClient;
  final DateTime Function() _clock;

  final StreamController<RemoteSyncEvent> _remoteEventsController =
      StreamController<RemoteSyncEvent>.broadcast();
  final Map<String, DateTime> _usedWsNonces = <String, DateTime>{};

  WebSocketChannel? _wsChannel;
  StreamSubscription<dynamic>? _wsSubscription;
  String? _wsPeerDeviceId;
  Uint8List? _wsPeerSecret;
  bool _wsConnected = false;

  LanSyncClient({
    required this.database,
    required this.syncRepository,
    required this.crypto,
    required this.secretStore,
    http.Client? httpClient,
    DateTime Function()? clock,
  })  : _httpClient = httpClient ?? http.Client(),
        _ownsHttpClient = httpClient == null,
        _clock = clock ?? (() => DateTime.now().toUtc());

  @override
  Stream<RemoteSyncEvent> get remoteEvents => _remoteEventsController.stream;

  @override
  bool get isWsConnected => _wsConnected;

  String? get connectedPeerDeviceId => _wsConnected ? _wsPeerDeviceId : null;

  @override
  Future<PeerHealthInfo> checkHealth(String host, int port) async {
    final uri = Uri.http('$host:$port', '/api/v1/health');
    final response = await _httpClient.get(uri).timeout(_httpTimeout);
    if (response.statusCode != 200) {
      throw SyncAuthException(
        'Host tidak merespons health check (${response.statusCode}).',
        statusCode: response.statusCode,
      );
    }
    final decoded = jsonDecode(response.body) as Map<String, dynamic>;
    return PeerHealthInfo.fromJson(decoded);
  }

  @override
  Future<PairedDeviceModel> pairWithHost({
    required String host,
    required int port,
    required String pin,
  }) async {
    final trimmedPin = pin.trim();
    if (!RegExp(r'^\d{6}$').hasMatch(trimmedPin)) {
      throw ArgumentError('PIN pairing harus tepat 6 digit angka.');
    }

    // 1. Ambil challenge kunci publik sementara X25519 dari host.
    final challengeUri = Uri.http('$host:$port', '/api/v1/pair/challenge');
    final challengeResp =
        await _httpClient.get(challengeUri).timeout(_httpTimeout);
    final challengeBody = _decodeJsonMap(challengeResp.body);
    if (challengeResp.statusCode != 200) {
      throw SyncAuthException(
        (challengeBody['error'] as String?) ??
            'Gagal memulai pairing (${challengeResp.statusCode}).',
        statusCode: challengeResp.statusCode,
      );
    }

    final hostDeviceId = challengeBody['device_id'] as String;
    final hostDeviceName = challengeBody['device_name'] as String;
    final hostPlatform = challengeBody['platform'] as String;
    final hostPubB64 = challengeBody['host_public_key_b64'] as String;

    // 2. Turunkan shared secret via ECDH X25519 + PIN HKDF-SHA256.
    final ownKeyPair = await crypto.generateEphemeralKeyPair();
    final sharedSecret = await crypto.derivePairingSharedSecret(
      ownKeyPair: ownKeyPair,
      peerPublicKeyBytes: Uint8List.fromList(base64Decode(hostPubB64)),
      pin: trimmedPin,
    );

    final clientProof = await crypto.computePairProof(
      sharedSecret: sharedSecret,
      deviceId: database.localDeviceId,
      pin: trimmedPin,
    );

    // 3. Kirim kunci publik klien + bukti HMAC (PIN tidak pernah dikirim plaintext).
    final pairUri = Uri.http('$host:$port', '/api/v1/pair');
    final pairResp = await _httpClient
        .post(
          pairUri,
          headers: const <String, String>{
            'content-type': 'application/json; charset=utf-8',
          },
          body: jsonEncode(<String, dynamic>{
            'device_id': database.localDeviceId,
            'device_name': database.localDeviceName,
            'platform': database.localPlatform,
            'client_public_key_b64': base64Encode(ownKeyPair.publicKeyBytes),
            'proof_b64': clientProof,
          }),
        )
        .timeout(_httpTimeout);

    final pairBody = _decodeJsonMap(pairResp.body);
    if (pairResp.statusCode != 200) {
      throw SyncAuthException(
        (pairBody['error'] as String?) ??
            'Pairing ditolak oleh host (${pairResp.statusCode}).',
        statusCode: pairResp.statusCode,
      );
    }

    // 4. Verifikasi balik bukti HMAC dari host (mutual authentication).
    final hostProofB64 = pairBody['host_proof_b64'] as String? ?? '';
    final hostProofOk = await crypto.verifyPairProof(
      sharedSecret: sharedSecret,
      deviceId: hostDeviceId,
      pin: trimmedPin,
      proofB64: hostProofB64,
    );
    if (!hostProofOk) {
      throw const SyncAuthException(
        'Verifikasi autentikasi timbal-balik host gagal.',
      );
    }

    final pairedAt = (pairBody['paired_at_utc'] as String?) ??
        DateTimeUtils.formatUtcIso(_nowUtc());
    final pairedDevice = PairedDeviceModel(
      deviceId: hostDeviceId,
      deviceName: hostDeviceName,
      platform: hostPlatform,
      lastIp: host,
      lastPort: port,
      pairedAt: pairedAt,
    );

    await secretStore.saveSecret(hostDeviceId, sharedSecret);
    await syncRepository.upsertPairedDevice(pairedDevice);
    return pairedDevice;
  }

  @override
  Future<SyncExecutionResult> syncWithPeer(
    PairedDeviceModel peer, {
    String? overrideHost,
    int? overridePort,
  }) async {
    final host = (overrideHost ?? peer.lastIp ?? '').trim();
    final port = overridePort ?? peer.lastPort;
    if (host.isEmpty) {
      throw ArgumentError('Alamat IP perangkat tujuan belum diatur.');
    }

    final sharedSecret = await secretStore.readSecret(peer.deviceId);
    if (sharedSecret == null) {
      throw const SyncAuthException(
        'Kunci enkripsi perangkat tidak ditemukan. Silakan lakukan pairing ulang.',
      );
    }

    final overlapSince = SyncRepository.subtractWatermarkOverlap(peer.lastSyncAt);
    final localDelta = await syncRepository.getLocalDelta(overlapSince);
    final pushedCount = _countTableRows(localDelta);

    final nowUtc = _nowUtc();
    final requestPayload = <String, dynamic>{
      'since_utc': peer.lastSyncAt,
      'client_time_utc': DateTimeUtils.formatUtcIso(nowUtc),
      'tables': localDelta,
    };

    final requestEnvelope = await crypto.encryptAndSign(
      sharedSecret: sharedSecret,
      method: 'POST',
      path: '/api/v1/sync',
      plaintextUtf8: jsonEncode(requestPayload),
      timestampSec: nowUtc.millisecondsSinceEpoch ~/ 1000,
    );

    final uri = Uri.http('$host:$port', '/api/v1/sync');
    final http.Response response;
    try {
      response = await _httpClient
          .post(
            uri,
            headers: <String, String>{
              'content-type': 'application/json; charset=utf-8',
              'x-awaken-device-id': database.localDeviceId,
            },
            body: jsonEncode(requestEnvelope.toJson()),
          )
          .timeout(_httpTimeout);
    } catch (e) {
      await syncRepository.addSyncLog(
        peerDeviceId: peer.deviceId,
        pushedCount: pushedCount,
        pulledCount: 0,
        status: 'error',
        detail: 'Gagal terhubung ke $host:$port ($e)',
      );
      rethrow;
    }

    if (response.statusCode == 409) {
      final errBody = _decodeJsonMap(response.body);
      final skew = (errBody['skew_seconds'] as num?)?.toInt() ?? 0;
      await syncRepository.addSyncLog(
        peerDeviceId: peer.deviceId,
        pushedCount: pushedCount,
        pulledCount: 0,
        status: 'rejected',
        detail: 'Clock skew ditolak host (${skew}s).',
      );
      throw ClockSkewException(
        'Selisih jam perangkat terlalu jauh (${skew}s). Sinkronkan jam sistem terlebih dahulu.',
        skewSeconds: skew,
      );
    }

    if (response.statusCode != 200) {
      final errBody = _decodeJsonMap(response.body);
      final message = (errBody['error'] as String?) ??
          'Sinkronisasi ditolak (${response.statusCode}).';
      await syncRepository.addSyncLog(
        peerDeviceId: peer.deviceId,
        pushedCount: pushedCount,
        pulledCount: 0,
        status: response.statusCode == 401 || response.statusCode == 403
            ? 'rejected'
            : 'error',
        detail: message,
      );
      throw SyncAuthException(message, statusCode: response.statusCode);
    }

    final respEnvelope = EncryptedEnvelope.fromJson(_decodeJsonMap(response.body));
    final decrypted = await crypto.verifyAndDecrypt(
      sharedSecret: sharedSecret,
      method: 'POST',
      path: '/api/v1/sync',
      envelope: respEnvelope,
    );

    final decodedResp = jsonDecode(decrypted) as Map<String, dynamic>;
    final remoteTables = _normalizeTablesMap(decodedResp['tables']);
    final pulledCount = _countTableRows(remoteTables);
    final serverWatermark = (decodedResp['server_watermark_utc'] as String?) ??
        DateTimeUtils.formatUtcIso(_nowUtc());

    final merger = LwwMerger(database);
    final mergeSummary = await merger.mergeTables(remoteTables);

    await syncRepository.upsertPairedDevice(
      peer.copyWith(
        lastIp: host,
        lastPort: port,
        lastSyncAt: serverWatermark,
      ),
    );
    await syncRepository.addSyncLog(
      peerDeviceId: peer.deviceId,
      pushedCount: pushedCount,
      pulledCount: pulledCount,
      status: 'success',
      detail:
          'Client merge: +${mergeSummary.inserted} / ~${mergeSummary.updated} / =${mergeSummary.skipped}',
    );

    return SyncExecutionResult(
      peerDeviceId: peer.deviceId,
      pushedCount: pushedCount,
      pulledCount: pulledCount,
      mergedInserted: mergeSummary.inserted,
      mergedUpdated: mergeSummary.updated,
      mergedSkipped: mergeSummary.skipped,
      serverWatermarkUtc: serverWatermark,
      completedAt: _nowUtc(),
    );
  }

  @override
  Future<void> connectWebSocket(
    PairedDeviceModel peer, {
    String? overrideHost,
    int? overridePort,
  }) async {
    await disconnectWebSocket();

    final host = (overrideHost ?? peer.lastIp ?? '').trim();
    final port = overridePort ?? peer.lastPort;
    if (host.isEmpty) {
      throw ArgumentError('Alamat IP host WebSocket belum diatur.');
    }

    final sharedSecret = await secretStore.readSecret(peer.deviceId);
    if (sharedSecret == null) {
      throw const SyncAuthException(
        'Kunci enkripsi peer tidak ditemukan untuk WebSocket.',
      );
    }

    final ts = _nowUtc().millisecondsSinceEpoch ~/ 1000;
    final nonce = crypto.generateNonce();
    final token = await crypto.computeWsToken(
      sharedSecret: sharedSecret,
      deviceId: database.localDeviceId,
      ts: ts,
      nonce: nonce,
    );

    final wsUri = Uri(
      scheme: 'ws',
      host: host,
      port: port,
      path: '/api/v1/ws',
      queryParameters: <String, String>{
        'device_id': database.localDeviceId,
        'ts': ts.toString(),
        'nonce': nonce,
        'token': token,
      },
    );

    final channel = WebSocketChannel.connect(wsUri);
    await channel.ready.timeout(_httpTimeout);

    _wsChannel = channel;
    _wsPeerDeviceId = peer.deviceId;
    _wsPeerSecret = sharedSecret;
    _wsConnected = true;

    _wsSubscription = channel.stream.listen(
      (dynamic rawMessage) {
        if (rawMessage is String) {
          unawaited(_handleIncomingWsFrame(peer.deviceId, sharedSecret, rawMessage));
        }
      },
      onDone: () {
        _wsConnected = false;
      },
      onError: (_) {
        _wsConnected = false;
      },
    );
  }

  Future<void> _handleIncomingWsFrame(
    String peerDeviceId,
    Uint8List sharedSecret,
    String rawMessage,
  ) async {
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
      _usedWsNonces.removeWhere((_, expiresAt) => nowUtc.isAfter(expiresAt));
      final nonceKey = '$peerDeviceId:${envelope.nonce}';
      if (_usedWsNonces.containsKey(nonceKey)) return;
      _usedWsNonces[nonceKey] =
          nowUtc.add(const Duration(seconds: AppConstants.nonceTtlSeconds));

      final payload = jsonDecode(plaintext);
      if (payload is! Map<String, dynamic>) return;

      final type = payload['type'] as String? ?? '';
      final alarmId = payload['alarm_id'] as String?;
      final dismissedAtUtc = payload['dismissed_at_utc'] as String?;

      if (type == 'alarm_dismissed' &&
          alarmId != null &&
          alarmId.isNotEmpty &&
          dismissedAtUtc != null &&
          dismissedAtUtc.isNotEmpty) {
        await AlarmRepository(database).markDismissed(alarmId, dismissedAtUtc);
      }

      if (!_remoteEventsController.isClosed) {
        _remoteEventsController.add(
          RemoteSyncEvent(
            type: type,
            fromDeviceId: (payload['from_device_id'] as String?) ?? peerDeviceId,
            alarmId: alarmId,
            dismissedAtUtc: dismissedAtUtc,
            payload: payload,
            receivedAt: _nowUtc(),
          ),
        );
      }
    } catch (_) {
      // Abaikan frame yang gagal verifikasi.
    }
  }

  @override
  Future<void> sendAlarmDismissed({
    required String alarmId,
    required String dismissedAtUtc,
  }) async {
    final channel = _wsChannel;
    final secret = _wsPeerSecret;
    if (!_wsConnected || channel == null || secret == null) return;

    final payload = <String, dynamic>{
      'type': 'alarm_dismissed',
      'from_device_id': database.localDeviceId,
      'alarm_id': alarmId,
      'dismissed_at_utc': dismissedAtUtc,
    };

    final envelope = await crypto.encryptAndSign(
      sharedSecret: secret,
      method: 'WS',
      path: '/api/v1/ws',
      plaintextUtf8: jsonEncode(payload),
      timestampSec: _nowUtc().millisecondsSinceEpoch ~/ 1000,
    );
    channel.sink.add(jsonEncode(envelope.toJson()));
  }

  @override
  Future<void> disconnectWebSocket() async {
    _wsConnected = false;
    _wsPeerDeviceId = null;
    _wsPeerSecret = null;
    _usedWsNonces.clear();

    await _wsSubscription?.cancel();
    _wsSubscription = null;

    final channel = _wsChannel;
    _wsChannel = null;
    if (channel != null) {
      try {
        await channel.sink.close();
      } catch (_) {}
    }
  }

  /// Menutup WebSocket, stream event, dan HTTP client.
  Future<void> dispose() async {
    await disconnectWebSocket();
    if (!_remoteEventsController.isClosed) {
      await _remoteEventsController.close();
    }
    if (_ownsHttpClient) {
      _httpClient.close();
    }
  }

  DateTime _nowUtc() => _clock().toUtc();

  Map<String, dynamic> _decodeJsonMap(String body) {
    try {
      final decoded = jsonDecode(body);
      if (decoded is Map<String, dynamic>) return decoded;
    } catch (_) {}
    return <String, dynamic>{};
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
}
