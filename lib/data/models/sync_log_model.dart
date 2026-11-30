/// Model log audit sinkronisasi LAN (`sync_logs`).
class SyncLogModel {
  final String id;
  final String peerDeviceId;
  final String syncedAt;
  final int pushedCount;
  final int pulledCount;
  final String status;
  final String detail;

  const SyncLogModel({
    required this.id,
    required this.peerDeviceId,
    required this.syncedAt,
    required this.pushedCount,
    required this.pulledCount,
    required this.status,
    this.detail = '',
  });

  Map<String, Object?> toMap() => <String, Object?>{
        'id': id,
        'peer_device_id': peerDeviceId,
        'synced_at': syncedAt,
        'pushed_count': pushedCount,
        'pulled_count': pulledCount,
        'status': status,
        'detail': detail,
      };

  factory SyncLogModel.fromMap(Map<String, Object?> map) {
    return SyncLogModel(
      id: map['id'] as String,
      peerDeviceId: map['peer_device_id'] as String,
      syncedAt: map['synced_at'] as String,
      pushedCount: (map['pushed_count'] as num?)?.toInt() ?? 0,
      pulledCount: (map['pulled_count'] as num?)?.toInt() ?? 0,
      status: map['status'] as String,
      detail: (map['detail'] as String?) ?? '',
    );
  }
}
