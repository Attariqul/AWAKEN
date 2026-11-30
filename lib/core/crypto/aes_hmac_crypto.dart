import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import 'package:cryptography/cryptography.dart';

import 'crypto_provider.dart';

/// Implementasi `CryptoProvider` berbasis AES-256-GCM, HKDF-SHA256, X25519, dan HMAC-SHA256.
class AesHmacCrypto implements CryptoProvider {
  final X25519 _x25519 = X25519();
  final AesGcm _aesGcm = AesGcm.with256bits();
  final Hmac _hmacSha256 = Hmac.sha256();
  final Hkdf _hkdfSha256 = Hkdf(hmac: Hmac.sha256(), outputLength: 32);
  final Random _secureRandom = Random.secure();

  @override
  String generateNonce({int byteLength = 16}) {
    final bytes = Uint8List.fromList(
      List<int>.generate(byteLength, (_) => _secureRandom.nextInt(256)),
    );
    return base64UrlEncode(bytes).replaceAll('=', '');
  }

  @override
  Future<EphemeralKeyPair> generateEphemeralKeyPair() async {
    final keyPair = await _x25519.newKeyPair();
    final privateBytes = await keyPair.extractPrivateKeyBytes();
    final publicKey = await keyPair.extractPublicKey();
    return EphemeralKeyPair(
      privateKeyBytes: Uint8List.fromList(privateBytes),
      publicKeyBytes: Uint8List.fromList(publicKey.bytes),
    );
  }

  @override
  Future<Uint8List> derivePairingSharedSecret({
    required EphemeralKeyPair ownKeyPair,
    required Uint8List peerPublicKeyBytes,
    required String pin,
  }) async {
    final ownSimplePair = SimpleKeyPairData(
      ownKeyPair.privateKeyBytes,
      publicKey: SimplePublicKey(
        ownKeyPair.publicKeyBytes,
        type: KeyPairType.x25519,
      ),
      type: KeyPairType.x25519,
    );
    final peerPublic = SimplePublicKey(
      peerPublicKeyBytes,
      type: KeyPairType.x25519,
    );
    final rawShared = await _x25519.sharedSecretKey(
      keyPair: ownSimplePair,
      remotePublicKey: peerPublic,
    );
    final derived = await _hkdfSha256.deriveKey(
      secretKey: rawShared,
      nonce: utf8.encode('awaken-pair-v1:$pin'),
      info: utf8.encode('awaken-shared-secret'),
    );
    final bytes = await derived.extractBytes();
    return Uint8List.fromList(bytes);
  }

  @override
  Future<String> computePairProof({
    required Uint8List sharedSecret,
    required String deviceId,
    required String pin,
  }) async {
    final mac = await _hmacSha256.calculateMac(
      utf8.encode('PAIR_PROOF|$deviceId|$pin'),
      secretKey: SecretKey(sharedSecret),
    );
    return base64Encode(mac.bytes);
  }

  @override
  Future<bool> verifyPairProof({
    required Uint8List sharedSecret,
    required String deviceId,
    required String pin,
    required String proofB64,
  }) async {
    final expected = await computePairProof(
      sharedSecret: sharedSecret,
      deviceId: deviceId,
      pin: pin,
    );
    return _constantTimeEquals(utf8.encode(expected), utf8.encode(proofB64));
  }

  @override
  Future<EncryptedEnvelope> encryptAndSign({
    required Uint8List sharedSecret,
    required String method,
    required String path,
    required String plaintextUtf8,
    int? timestampSec,
    String? nonce,
  }) async {
    final ts = timestampSec ?? DateTime.now().toUtc().millisecondsSinceEpoch ~/ 1000;
    final usedNonce = nonce ?? generateNonce();
    final iv = Uint8List.fromList(
      List<int>.generate(12, (_) => _secureRandom.nextInt(256)),
    );

    final encKey = await _deriveSubKey(sharedSecret, 'awaken-aes-256-gcm-v1');
    final macKey = await _deriveSubKey(sharedSecret, 'awaken-hmac-sha256-v1');

    final secretBox = await _aesGcm.encrypt(
      utf8.encode(plaintextUtf8),
      secretKey: encKey,
      nonce: iv,
    );

    final ivB64 = base64Encode(iv);
    final cipherB64 = base64Encode(secretBox.cipherText);
    final tagB64 = base64Encode(secretBox.mac.bytes);

    final signingInput = _canonicalSignInput(
      method: method.toUpperCase(),
      path: path,
      ts: ts,
      nonce: usedNonce,
      ivB64: ivB64,
      ciphertextB64: cipherB64,
      tagB64: tagB64,
    );

    final mac = await _hmacSha256.calculateMac(
      utf8.encode(signingInput),
      secretKey: macKey,
    );

    return EncryptedEnvelope(
      nonce: usedNonce,
      ts: ts,
      iv: ivB64,
      ciphertext: cipherB64,
      tag: tagB64,
      hmac: base64Encode(mac.bytes),
    );
  }

  @override
  Future<String> verifyAndDecrypt({
    required Uint8List sharedSecret,
    required String method,
    required String path,
    required EncryptedEnvelope envelope,
  }) async {
    final macKey = await _deriveSubKey(sharedSecret, 'awaken-hmac-sha256-v1');
    final signingInput = _canonicalSignInput(
      method: method.toUpperCase(),
      path: path,
      ts: envelope.ts,
      nonce: envelope.nonce,
      ivB64: envelope.iv,
      ciphertextB64: envelope.ciphertext,
      tagB64: envelope.tag,
    );

    final expectedMac = await _hmacSha256.calculateMac(
      utf8.encode(signingInput),
      secretKey: macKey,
    );

    late final List<int> providedMacBytes;
    late final List<int> ivBytes;
    late final List<int> cipherBytes;
    late final List<int> tagBytes;
    try {
      providedMacBytes = base64Decode(envelope.hmac);
      ivBytes = base64Decode(envelope.iv);
      cipherBytes = base64Decode(envelope.ciphertext);
      tagBytes = base64Decode(envelope.tag);
    } catch (_) {
      throw const CryptoVerificationException('Payload base64 tidak valid.');
    }

    if (!_constantTimeEquals(expectedMac.bytes, providedMacBytes)) {
      throw const CryptoVerificationException(
        'Verifikasi tanda tangan HMAC-SHA256 gagal.',
      );
    }

    final encKey = await _deriveSubKey(sharedSecret, 'awaken-aes-256-gcm-v1');
    try {
      final clearBytes = await _aesGcm.decrypt(
        SecretBox(cipherBytes, nonce: ivBytes, mac: Mac(tagBytes)),
        secretKey: encKey,
      );
      return utf8.decode(clearBytes);
    } catch (_) {
      throw const CryptoVerificationException(
        'Dekripsi AES-256-GCM gagal (data rusak atau kunci tidak cocok).',
      );
    }
  }

  @override
  Future<String> computeWsToken({
    required Uint8List sharedSecret,
    required String deviceId,
    required int ts,
    required String nonce,
  }) async {
    final macKey = await _deriveSubKey(sharedSecret, 'awaken-hmac-sha256-v1');
    final mac = await _hmacSha256.calculateMac(
      utf8.encode('WS|$deviceId|$ts|$nonce'),
      secretKey: macKey,
    );
    return base64UrlEncode(mac.bytes);
  }

  @override
  Future<bool> verifyWsToken({
    required Uint8List sharedSecret,
    required String deviceId,
    required int ts,
    required String nonce,
    required String tokenB64,
  }) async {
    final expected = await computeWsToken(
      sharedSecret: sharedSecret,
      deviceId: deviceId,
      ts: ts,
      nonce: nonce,
    );
    return _constantTimeEquals(utf8.encode(expected), utf8.encode(tokenB64));
  }

  Future<SecretKey> _deriveSubKey(Uint8List masterSecret, String info) {
    return _hkdfSha256.deriveKey(
      secretKey: SecretKey(masterSecret),
      nonce: const <int>[],
      info: utf8.encode(info),
    );
  }

  String _canonicalSignInput({
    required String method,
    required String path,
    required int ts,
    required String nonce,
    required String ivB64,
    required String ciphertextB64,
    required String tagB64,
  }) {
    return '$method|$path|$ts|$nonce|$ivB64|$ciphertextB64|$tagB64';
  }

  bool _constantTimeEquals(List<int> a, List<int> b) {
    if (a.length != b.length) return false;
    var diff = 0;
    for (var i = 0; i < a.length; i++) {
      diff |= a[i] ^ b[i];
    }
    return diff == 0;
  }
}
