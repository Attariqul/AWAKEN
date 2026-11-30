import 'dart:typed_data';

/// Kesalahan verifikasi kriptografi (HMAC tidak cocok, tag GCM gagal, atau format rusak).
class CryptoVerificationException implements Exception {
  final String message;

  const CryptoVerificationException(this.message);

  @override
  String toString() => 'CryptoVerificationException: $message';
}

/// Pasangan kunci sementara X25519 untuk proses pairing LAN.
class EphemeralKeyPair {
  final Uint8List privateKeyBytes;
  final Uint8List publicKeyBytes;

  const EphemeralKeyPair({
    required this.privateKeyBytes,
    required this.publicKeyBytes,
  });
}

/// Amplop pesan terenkripsi + bertanda tangan HMAC-SHA256 untuk protokol LAN AWAKEN.
class EncryptedEnvelope {
  final String nonce;
  final int ts;
  final String iv;
  final String ciphertext;
  final String tag;
  final String hmac;

  const EncryptedEnvelope({
    required this.nonce,
    required this.ts,
    required this.iv,
    required this.ciphertext,
    required this.tag,
    required this.hmac,
  });

  Map<String, dynamic> toJson() => <String, dynamic>{
        'nonce': nonce,
        'ts': ts,
        'iv': iv,
        'ciphertext': ciphertext,
        'tag': tag,
        'hmac': hmac,
      };

  factory EncryptedEnvelope.fromJson(Map<String, dynamic> json) {
    final nonce = json['nonce'];
    final ts = json['ts'];
    final iv = json['iv'];
    final ciphertext = json['ciphertext'];
    final tag = json['tag'];
    final hmac = json['hmac'];
    if (nonce is! String ||
        ts is! int ||
        iv is! String ||
        ciphertext is! String ||
        tag is! String ||
        hmac is! String) {
      throw const CryptoVerificationException(
        'Struktur amplop terenkripsi tidak valid.',
      );
    }
    return EncryptedEnvelope(
      nonce: nonce,
      ts: ts,
      iv: iv,
      ciphertext: ciphertext,
      tag: tag,
      hmac: hmac,
    );
  }
}

/// Abstraksi penyedia kriptografi AWAKEN.
///
/// Dirancang modular agar pada v2.0 implementasi Dart dapat ditukar
/// dengan modul Rust melalui `flutter_rust_bridge` tanpa mengubah UI atau DB.
abstract class CryptoProvider {
  /// Menghasilkan nonce acak aman kriptografis (base64url tanpa padding).
  String generateNonce({int byteLength = 16});

  /// Menghasilkan pasangan kunci sementara X25519 untuk pairing ECDH.
  Future<EphemeralKeyPair> generateEphemeralKeyPair();

  /// Menurunkan shared secret 256-bit dari ECDH X25519 + PIN 6 digit melalui HKDF-SHA256.
  Future<Uint8List> derivePairingSharedSecret({
    required EphemeralKeyPair ownKeyPair,
    required Uint8List peerPublicKeyBytes,
    required String pin,
  });

  /// Menghitung bukti pairing berbasis HMAC agar PIN tidak pernah dikirim dalam plaintext.
  Future<String> computePairProof({
    required Uint8List sharedSecret,
    required String deviceId,
    required String pin,
  });

  /// Memverifikasi bukti pairing secara constant-time.
  Future<bool> verifyPairProof({
    required Uint8List sharedSecret,
    required String deviceId,
    required String pin,
    required String proofB64,
  });

  /// Mengenkripsi payload UTF-8 dengan AES-256-GCM dan menandatanganinya dengan HMAC-SHA256.
  Future<EncryptedEnvelope> encryptAndSign({
    required Uint8List sharedSecret,
    required String method,
    required String path,
    required String plaintextUtf8,
    int? timestampSec,
    String? nonce,
  });

  /// Memverifikasi HMAC-SHA256 terlebih dahulu lalu mendekripsi AES-256-GCM.
  Future<String> verifyAndDecrypt({
    required Uint8List sharedSecret,
    required String method,
    required String path,
    required EncryptedEnvelope envelope,
  });

  /// Menghitung token autentikasi sesi WebSocket.
  Future<String> computeWsToken({
    required Uint8List sharedSecret,
    required String deviceId,
    required int ts,
    required String nonce,
  });

  /// Memverifikasi token autentikasi sesi WebSocket secara constant-time.
  Future<bool> verifyWsToken({
    required Uint8List sharedSecret,
    required String deviceId,
    required int ts,
    required String nonce,
    required String tokenB64,
  });
}
