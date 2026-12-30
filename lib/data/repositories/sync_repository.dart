import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import 'package:cryptography/cryptography.dart';
import 'package:sqflite/sqflite.dart';
import 'package:uuid/uuid.dart';

import '../../core/constants/app_constants.dart';
import '../../core/crypto/crypto_provider.dart';
import '../../core/database/app_database.dart';
import '../../core/utils/date_time_utils.dart';
import '../../sync/lww_merger.dart';
import '../models/paired_device_model.dart';
import '../models/sync_log_model.dart';

/// Repositori perangkat terpasang, delta sinkronisasi, audit log, serta backup terenkripsi.
class SyncRepository {
  static const String _backupFormat = 'awaken-encrypted-backup-v1';
  static const String _legacyDesktopBackupFormat = 'awaken_encrypted_backup_v1';
  static const int _backupPbkdf2Iterations = 100000;
  static const int _maxBackupPbkdf2Iterations = 500000;

  static String? subtractWatermarkOverlap(
    String? sinceUtc, {
    int seconds = 35,
  }) {
    if (sinceUtc == null || sinceUtc.trim().isEmpty) return null;
    try {
      final dt = DateTimeUtils.parseUtcIso(sinceUtc.trim());
      return DateTimeUtils.formatUtcIso(dt.subtract(Duration(seconds: seconds)));
    } catch (_) {
      return null;
    }
  }

  final AppDatabase _database;
  final Uuid _uuid;

  SyncRepository(this._database, {Uuid? uuid}) : _uuid = uuid ?? const Uuid();

  /// Mengambil daftar seluruh perangkat rekanan yang sudah dipasangkan.
  Future<List<PairedDeviceModel>> getPairedDevices() async {
    final rows = await _database.db.query(
      'paired_devices',
      orderBy: 'paired_at DESC',
    );
    return rows.map(PairedDeviceModel.fromMap).toList();
  }

  /// Mengambil satu perangkat terpasang berdasarkan [deviceId].
  Future<PairedDeviceModel?> getPairedDevice(String deviceId) async {
    final rows = await _database.db.query(
      'paired_devices',
      where: 'device_id = ?',
      whereArgs: <Object?>[deviceId],
      limit: 1,
    );
    if (rows.isEmpty) return null;
    return PairedDeviceModel.fromMap(rows.first);
  }

  /// Menyimpan atau memperbarui informasi perangkat terpasang.
  Future<void> upsertPairedDevice(PairedDeviceModel device) async {
    await _database.db.insert(
      'paired_devices',
      device.toMap(),
      conflictAlgorithm: ConflictAlgorithm.replace,
    );
  }

  /// Memperbarui watermark `last_sync_at` untuk perangkat rekanan tertentu.
  Future<void> updateLastSyncAt(String deviceId, String watermarkUtc) async {
    await _database.db.update(
      'paired_devices',
      <String, Object?>{'last_sync_at': watermarkUtc},
      where: 'device_id = ?',
      whereArgs: <Object?>[deviceId],
    );
  }

  /// Menghapus perangkat rekanan dari daftar terpasang.
  Future<void> removePairedDevice(String deviceId) async {
    await _database.db.delete(
      'paired_devices',
      where: 'device_id = ?',
      whereArgs: <Object?>[deviceId],
    );
  }

  /// Mengambil riwayat sinkronisasi terbaru (`sync_logs`).
  Future<List<SyncLogModel>> getSyncLogs({int limit = 50}) async {
    final rows = await _database.db.query(
      'sync_logs',
      orderBy: 'synced_at DESC',
      limit: limit,
    );
    return rows.map(SyncLogModel.fromMap).toList();
  }

  /// Menambahkan catatan audit sinkronisasi baru.
  Future<SyncLogModel> addSyncLog({
    required String peerDeviceId,
    required int pushedCount,
    required int pulledCount,
    required String status,
    String detail = '',
  }) async {
    final log = SyncLogModel(
      id: _uuid.v4(),
      peerDeviceId: peerDeviceId,
      syncedAt: DateTimeUtils.nowUtcIso(),
      pushedCount: pushedCount,
      pulledCount: pulledCount,
      status: status,
      detail: detail,
    );
    await _database.db.insert('sync_logs', log.toMap());
    await _database.db.rawDelete('''
      DELETE FROM sync_logs
      WHERE id NOT IN (
        SELECT id FROM sync_logs ORDER BY synced_at DESC LIMIT 300
      )
    ''');
    return log;
  }

  /// Mengekstrak seluruh delta rekaman (termasuk tombstone) dengan `updated_at > sinceUtc`.
  Future<Map<String, List<Map<String, Object?>>>> getLocalDelta(
    String? sinceUtc,
  ) async {
    final delta = <String, List<Map<String, Object?>>>{};
    final hasWatermark = sinceUtc != null && sinceUtc.isNotEmpty;

    for (final table in AppDatabase.syncTables) {
      final rows = hasWatermark
          ? await _database.db.query(
              table,
              where: 'updated_at > ?',
              whereArgs: <Object?>[sinceUtc],
              orderBy: 'updated_at ASC',
            )
          : await _database.db.query(
              table,
              orderBy: 'updated_at ASC',
            );
      delta[table] = rows
          .map((row) => Map<String, Object?>.from(row))
          .toList(growable: false);
    }

    return delta;
  }

  /// Mengekspor seluruh data lokal menjadi JSON backup terenkripsi AES-256-GCM + HMAC-SHA256.
  Future<String> exportEncryptedBackupJson({
    required CryptoProvider crypto,
    required String passphrase,
  }) async {
    if (passphrase.trim().length < 4) {
      throw ArgumentError('Passphrase backup minimal 4 karakter.');
    }

    final tables = await getLocalDelta(null);
    final payload = <String, dynamic>{
      'protocol_version': AppConstants.protocolVersion,
      'exported_at': DateTimeUtils.nowUtcIso(),
      'device_id': _database.localDeviceId,
      'device_name': _database.localDeviceName,
      'tables': tables,
    };

    final random = Random.secure();
    final salt = Uint8List.fromList(
      List<int>.generate(16, (_) => random.nextInt(256)),
    );
    final derivedKey = await _deriveBackupKey(
      passphrase: passphrase,
      salt: salt,
      iterations: _backupPbkdf2Iterations,
    );

    final envelope = await crypto.encryptAndSign(
      sharedSecret: derivedKey,
      method: 'BACKUP',
      path: '/awaken/backup/v1',
      plaintextUtf8: jsonEncode(payload),
    );

    return jsonEncode(<String, dynamic>{
      'format': _backupFormat,
      'salt': base64Encode(salt),
      'iterations': _backupPbkdf2Iterations,
      'envelope': envelope.toJson(),
    });
  }

  /// Memulihkan data dari JSON backup terenkripsi dan menggabungkannya secara atomik via LWW.
  Future<MergeSummary> importEncryptedBackupJson({
    required CryptoProvider crypto,
    required String passphrase,
    required String backupJson,
  }) async {
    if (passphrase.trim().isEmpty) {
      throw ArgumentError('Passphrase backup tidak boleh kosong.');
    }

    final dynamic decodedRoot;
    try {
      decodedRoot = jsonDecode(backupJson);
    } catch (_) {
      throw const CryptoVerificationException('Format JSON backup rusak.');
    }
    final format = decodedRoot['format'];
    final isUnified = format == _backupFormat;
    final isLegacyFlat =
        format == _legacyDesktopBackupFormat || (format == null && decodedRoot['iv'] is String);
    if (decodedRoot is! Map<String, dynamic> || (!isUnified && !isLegacyFlat)) {
      throw const CryptoVerificationException(
        'Format berkas backup AWAKEN tidak dikenali.',
      );
    }

    final saltB64 = decodedRoot['salt'];
    final iterations = decodedRoot['iterations'];
    if (saltB64 is! String ||
        iterations is! int ||
        iterations < 1000 ||
        iterations > _maxBackupPbkdf2Iterations) {
      throw const CryptoVerificationException(
        'Metadata enkripsi backup tidak lengkap atau tidak valid.',
      );
    }

    final Uint8List salt;
    try {
      salt = Uint8List.fromList(base64Decode(saltB64));
    } catch (_) {
      throw const CryptoVerificationException(
        'Metadata enkripsi backup tidak valid.',
      );
    }
    final derivedKey = await _deriveBackupKey(
      passphrase: passphrase,
      salt: salt,
      iterations: iterations,
    );

    final String plaintext;
    if (isUnified) {
      final envelopeJson = decodedRoot['envelope'];
      if (envelopeJson is! Map<String, dynamic>) {
        throw const CryptoVerificationException(
          'Metadata enkripsi backup tidak lengkap atau tidak valid.',
        );
      }
      final EncryptedEnvelope envelope;
      try {
        envelope = EncryptedEnvelope.fromJson(envelopeJson);
      } on CryptoVerificationException {
        rethrow;
      } catch (_) {
        throw const CryptoVerificationException(
          'Metadata enkripsi backup tidak valid.',
        );
      }
      plaintext = await crypto.verifyAndDecrypt(
        sharedSecret: derivedKey,
        method: 'BACKUP',
        path: '/awaken/backup/v1',
        envelope: envelope,
      );
    } else {
      // Backward-compatible legacy Desktop flat format (direct AES-256-GCM without HKDF/HMAC)
      try {
        final iv = base64Decode(decodedRoot['iv'] as String);
        final ct = base64Decode(decodedRoot['ciphertext'] as String);
        final tag = base64Decode(decodedRoot['tag'] as String);
        if (iv.length != 12 || tag.length != 16) {
          throw const CryptoVerificationException(
            'Metadata IV/tag backup legacy tidak valid.',
          );
        }
        final aes = AesGcm.with256bits();
        final clearBytes = await aes.decrypt(
          SecretBox(ct, nonce: iv, mac: Mac(tag)),
          secretKey: SecretKey(derivedKey),
        );
        plaintext = utf8.decode(clearBytes);
      } on CryptoVerificationException {
        rethrow;
      } catch (_) {
        throw const CryptoVerificationException(
          'Passphrase salah atau file backup rusak.',
        );
      }
    }

    final decodedPayload = jsonDecode(plaintext);
    if (decodedPayload is! Map<String, dynamic> ||
        decodedPayload['tables'] is! Map) {
      throw const CryptoVerificationException(
        'Isi payload backup tidak valid.',
      );
    }

    final rawTables = decodedPayload['tables'] as Map;
    final normalizedTables = <String, List<Map<String, Object?>>>{};
    for (final table in AppDatabase.syncTables) {
      final list = rawTables[table];
      if (list is List) {
        normalizedTables[table] = list
            .whereType<Map>()
            .map((row) => Map<String, Object?>.from(row))
            .toList(growable: false);
      } else {
        normalizedTables[table] = const <Map<String, Object?>>[];
      }
    }

    final merger = LwwMerger(_database);
    return merger.mergeTables(normalizedTables);
  }

  Future<Uint8List> _deriveBackupKey({
    required String passphrase,
    required Uint8List salt,
    required int iterations,
  }) async {
    final pbkdf2 = Pbkdf2(
      macAlgorithm: Hmac.sha256(),
      iterations: iterations,
      bits: 256,
    );
    final secretKey = await pbkdf2.deriveKeyFromPassword(
      password: passphrase,
      nonce: salt,
    );
    final bytes = await secretKey.extractBytes();
    return Uint8List.fromList(bytes);
  }
}
