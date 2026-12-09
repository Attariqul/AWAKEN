import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter_secure_storage/flutter_secure_storage.dart';

/// Memasking API key agar aman ditampilkan di UI tanpa membocorkan kunci asli.
String maskApiKey(String key) {
  final trimmed = key.trim();
  if (trimmed.isEmpty) return '';
  final runes = trimmed.runes.toList();
  if (runes.length <= 8) return '••••••••';
  final prefix = String.fromCharCodes(runes.take(4));
  final suffix = String.fromCharCodes(runes.skip(runes.length - 4));
  return '$prefix••••$suffix';
}

/// Abstraksi penyimpanan rahasia (shared secret 256-bit & API key lokal terenkripsi).
abstract class SecretStore {
  Future<void> saveSecret(String peerDeviceId, Uint8List secret);
  Future<Uint8List?> readSecret(String peerDeviceId);
  Future<void> deleteSecret(String peerDeviceId);

  Future<void> saveNamedSecret(String key, String value);
  Future<String?> readNamedSecret(String key);
  Future<void> deleteNamedSecret(String key);
}

/// Implementasi `SecretStore` menggunakan Android Keystore / Windows Credential Manager.
class FlutterSecureSecretStore implements SecretStore {
  static const String _keyPrefix = 'awaken_peer_secret_';
  static const String _namedPrefix = 'awaken_named_secret_';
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

  @override
  Future<void> saveNamedSecret(String key, String value) {
    return _storage.write(
      key: '$_namedPrefix$key',
      value: base64Encode(utf8.encode(value)),
    );
  }

  @override
  Future<String?> readNamedSecret(String key) async {
    final encoded = await _storage.read(key: '$_namedPrefix$key');
    if (encoded == null || encoded.isEmpty) return null;
    try {
      return utf8.decode(base64Decode(encoded));
    } catch (_) {
      return encoded;
    }
  }

  @override
  Future<void> deleteNamedSecret(String key) {
    return _storage.delete(key: '$_namedPrefix$key');
  }
}

/// Penyimpanan rahasia in-memory khusus untuk pengujian unit & integrasi.
class InMemorySecretStore implements SecretStore {
  final Map<String, Uint8List> _store = <String, Uint8List>{};
  final Map<String, String> _namedStore = <String, String>{};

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

  @override
  Future<void> saveNamedSecret(String key, String value) async {
    _namedStore[key] = value;
  }

  @override
  Future<String?> readNamedSecret(String key) async {
    return _namedStore[key];
  }

  @override
  Future<void> deleteNamedSecret(String key) async {
    _namedStore.remove(key);
  }
}
