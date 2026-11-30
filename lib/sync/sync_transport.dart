import '../data/models/paired_device_model.dart';

/// Kesalahan akibat selisih jam perangkat melebihi batas toleransi (`> 30 detik`).
class ClockSkewException implements Exception {
  final String message;
  final int skewSeconds;

  const ClockSkewException(
    this.message, {
    required this.skewSeconds,
  });

  @override
  String toString() =>
      'ClockSkewException(skew=${skewSeconds}s): $message';
}

/// Kesalahan autentikasi atau penolakan protokol sinkronisasi LAN.
class SyncAuthException implements Exception {
  final String message;
  final int? statusCode;

  const SyncAuthException(
    this.message, {
    this.statusCode,
  });

  @override
  String toString() =>
      'SyncAuthException(status=$statusCode): $message';
}

/// Informasi status kesehatan dan identitas peer dari `GET /api/v1/health`.
class PeerHealthInfo {
  final String deviceId;
  final String deviceName;
  final String platform;
  final int protocolVersion;
  final String serverTimeUtc;
  final bool pairingOpen;

  const PeerHealthInfo({
    required this.deviceId,
    required this.deviceName,
    required this.platform,
    required this.protocolVersion,
    required this.serverTimeUtc,
    required this.pairingOpen,
  });

  Map<String, dynamic> toJson() => <String, dynamic>{
        'device_id': deviceId,
        'device_name': deviceName,
        'platform': platform,
        'protocol_version': protocolVersion,
        'server_time_utc': serverTimeUtc,
        'pairing_open': pairingOpen,
      };

  factory PeerHealthInfo.fromJson(Map<String, dynamic> json) {
    return PeerHealthInfo(
      deviceId: json['device_id'] as String,
      deviceName: json['device_name'] as String,
      platform: json['platform'] as String,
      protocolVersion: (json['protocol_version'] as num?)?.toInt() ?? 1,
      serverTimeUtc: json['server_time_utc'] as String,
      pairingOpen: json['pairing_open'] == true,
    );
  }
}

/// Ringkasan hasil satu sesi sinkronisasi dua arah (`POST /api/v1/sync`).
class SyncExecutionResult {
  final String peerDeviceId;
  final int pushedCount;
  final int pulledCount;
  final int mergedInserted;
  final int mergedUpdated;
  final int mergedSkipped;
  final String serverWatermarkUtc;
  final DateTime completedAt;

  const SyncExecutionResult({
    required this.peerDeviceId,
    required this.pushedCount,
    required this.pulledCount,
    required this.mergedInserted,
    required this.mergedUpdated,
    required this.mergedSkipped,
    required this.serverWatermarkUtc,
    required this.completedAt,
  });
}

/// Event real-time terenkripsi yang diterima melalui WebSocket LAN (`/api/v1/ws`).
class RemoteSyncEvent {
  final String type;
  final String fromDeviceId;
  final String? alarmId;
  final String? dismissedAtUtc;
  final Map<String, dynamic> payload;
  final DateTime receivedAt;

  const RemoteSyncEvent({
    required this.type,
    required this.fromDeviceId,
    this.alarmId,
    this.dismissedAtUtc,
    this.payload = const <String, dynamic>{},
    required this.receivedAt,
  });
}

/// Kontrak transport sinkronisasi LAN AWAKEN.
abstract class SyncTransport {
  Future<PeerHealthInfo> checkHealth(String host, int port);

  Future<PairedDeviceModel> pairWithHost({
    required String host,
    required int port,
    required String pin,
  });

  Future<SyncExecutionResult> syncWithPeer(
    PairedDeviceModel peer, {
    String? overrideHost,
    int? overridePort,
  });

  Future<void> connectWebSocket(
    PairedDeviceModel peer, {
    String? overrideHost,
    int? overridePort,
  });

  Future<void> disconnectWebSocket();

  Future<void> sendAlarmDismissed({
    required String alarmId,
    required String dismissedAtUtc,
  });

  Stream<RemoteSyncEvent> get remoteEvents;

  bool get isWsConnected;
}
