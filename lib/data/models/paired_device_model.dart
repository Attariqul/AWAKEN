import '../../core/constants/app_constants.dart';

/// Model perangkat rekanan (peer) yang telah terpasang untuk sinkronisasi LAN.
class PairedDeviceModel {
  final String deviceId;
  final String deviceName;
  final String platform;
  final String? lastIp;
  final int lastPort;
  final String? lastSyncAt;
  final String pairedAt;

  const PairedDeviceModel({
    required this.deviceId,
    required this.deviceName,
    required this.platform,
    this.lastIp,
    this.lastPort = AppConstants.defaultSyncPort,
    this.lastSyncAt,
    required this.pairedAt,
  });

  Map<String, Object?> toMap() => <String, Object?>{
        'device_id': deviceId,
        'device_name': deviceName,
        'platform': platform,
        'last_ip': lastIp,
        'last_port': lastPort,
        'last_sync_at': lastSyncAt,
        'paired_at': pairedAt,
      };

  factory PairedDeviceModel.fromMap(Map<String, Object?> map) {
    return PairedDeviceModel(
      deviceId: map['device_id'] as String,
      deviceName: map['device_name'] as String,
      platform: map['platform'] as String,
      lastIp: map['last_ip'] as String?,
      lastPort:
          (map['last_port'] as num?)?.toInt() ?? AppConstants.defaultSyncPort,
      lastSyncAt: map['last_sync_at'] as String?,
      pairedAt: map['paired_at'] as String,
    );
  }

  PairedDeviceModel copyWith({
    String? deviceId,
    String? deviceName,
    String? platform,
    String? lastIp,
    bool clearLastIp = false,
    int? lastPort,
    String? lastSyncAt,
    bool clearLastSyncAt = false,
    String? pairedAt,
  }) {
    return PairedDeviceModel(
      deviceId: deviceId ?? this.deviceId,
      deviceName: deviceName ?? this.deviceName,
      platform: platform ?? this.platform,
      lastIp: clearLastIp ? null : (lastIp ?? this.lastIp),
      lastPort: lastPort ?? this.lastPort,
      lastSyncAt: clearLastSyncAt ? null : (lastSyncAt ?? this.lastSyncAt),
      pairedAt: pairedAt ?? this.pairedAt,
    );
  }
}
