/// Kontrak metadata sinkronisasi untuk seluruh tabel yang disinkronkan via LAN.
mixin SyncRecordMixin {
  String get id;
  String get createdAt;
  String get updatedAt;
  String? get deletedAt;
  String get updatedByDevice;

  bool get isDeleted => deletedAt != null;
}
