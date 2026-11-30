import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter_secure_storage/flutter_secure_storage.dart';

/// Abstraksi penyimpanan rahasia (shared secret 256-bit per perangkat terpasang).
abstract class SecretStore {
  Future<void> saveSecret(String peerDeviceId, Uint8List secret);
  Future<Uint8List?> readSecret(String peerDeviceId);
  Future<void> deleteSecret(String peerDeviceId);
}

/// Implementasi `SecretStore` menggunakan Android Keystore / Windows Credential Manager.
class FlutterSecureSecretStore implements SecretStore {
  static const String _keyPrefix = 'awaken_peer_secret_';
  final FlutterSecureStorage _storage;

  FlutterSecureSecretStore({FlutterSecureStorage? storage})
      : _storage = storage ?? const FlutterSecureStorage();

  @override
  Future<void> saveSecret(String peerDeviceId, Uint8List secret) {
    return _storage.write(
      key: '$_keyPrefix$peerDeviceId',
      value: base64Encode(secret),
    );
  }

  @override
  Future<Uint8List?> readSecret(String peerDeviceId) async {
    final encoded = await _storage.read(key: '$_keyPrefix$peerDeviceId');
    if (encoded == null || encoded.isEmpty) return null;
    return Uint8List.fromList(base64Decode(encoded));
  }

  @override
  Future<void> deleteSecret(String peerDeviceId) {
    return _storage.delete(key: '$_keyPrefix$peerDeviceId');
  }
}

/// Penyimpanan rahasia in-memory khusus untuk pengujian unit & integrasi.
class InMemorySecretStore implements SecretStore {
  final Map<String, Uint8List> _store = <String, Uint8List>{};

  @override
  Future<void> saveSecret(String peerDeviceId, Uint8List secret) async {
    _store[peerDeviceId] = Uint8List.fromList(secret);
  }

  @override
  Future<Uint8List?> readSecret(String peerDeviceId) async {
    final bytes = _store[peerDeviceId];
    return bytes == null ? null : Uint8List.fromList(bytes);
  }

  @override
  Future<void> deleteSecret(String peerDeviceId) async {
    _store.remove(peerDeviceId);
  }
}
