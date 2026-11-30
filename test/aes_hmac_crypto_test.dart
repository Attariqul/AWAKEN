import 'dart:convert';
import 'dart:typed_data';

import 'package:awaken/core/crypto/aes_hmac_crypto.dart';
import 'package:awaken/core/crypto/crypto_provider.dart';
import 'package:awaken/core/database/app_database.dart';
import 'package:awaken/data/models/wallet_model.dart';
import 'package:awaken/data/repositories/finance_repository.dart';
import 'package:awaken/data/repositories/sync_repository.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  final crypto = AesHmacCrypto();

  group('AesHmacCrypto', () {
    test('derives identical 256-bit shared secret with X25519 + matching PIN and diverges on wrong PIN', () async {
      final hostPair = await crypto.generateEphemeralKeyPair();
      final clientPair = await crypto.generateEphemeralKeyPair();

      final hostSecret = await crypto.derivePairingSharedSecret(
        ownKeyPair: hostPair,
        peerPublicKeyBytes: clientPair.publicKeyBytes,
        pin: '482910',
      );
      final clientSecret = await crypto.derivePairingSharedSecret(
        ownKeyPair: clientPair,
        peerPublicKeyBytes: hostPair.publicKeyBytes,
        pin: '482910',
      );
      final wrongPinSecret = await crypto.derivePairingSharedSecret(
        ownKeyPair: clientPair,
        peerPublicKeyBytes: hostPair.publicKeyBytes,
        pin: '000000',
      );

      expect(hostSecret.length, 32);
      expect(hostSecret, equals(clientSecret));
      expect(hostSecret, isNot(equals(wrongPinSecret)));

      final proof = await crypto.computePairProof(
        sharedSecret: clientSecret,
        deviceId: 'client-1',
        pin: '482910',
      );
      expect(
        await crypto.verifyPairProof(
          sharedSecret: hostSecret,
          deviceId: 'client-1',
          pin: '482910',
          proofB64: proof,
        ),
        isTrue,
      );
      expect(
        await crypto.verifyPairProof(
          sharedSecret: hostSecret,
          deviceId: 'client-1',
          pin: '999999',
          proofB64: proof,
        ),
        isFalse,
      );
    });

    test('encrypts/decrypts AES-256-GCM + HMAC-SHA256 and detects tampering', () async {
      final secret = Uint8List.fromList(List<int>.generate(32, (i) => i + 7));
      const payload = '{"hello":"AWAKEN","amount":150000}';

      final env = await crypto.encryptAndSign(
        sharedSecret: secret,
        method: 'POST',
        path: '/api/v1/sync',
        plaintextUtf8: payload,
        timestampSec: 1775600000,
      );

      final decrypted = await crypto.verifyAndDecrypt(
        sharedSecret: secret,
        method: 'POST',
        path: '/api/v1/sync',
        envelope: env,
      );
      expect(decrypted, payload);

      // Tampered path -> HMAC failure
      expect(
        () => crypto.verifyAndDecrypt(
          sharedSecret: secret,
          method: 'POST',
          path: '/api/v1/other',
          envelope: env,
        ),
        throwsA(isA<CryptoVerificationException>()),
      );

      // Tampered ciphertext -> HMAC failure
      final cipherBytes = base64Decode(env.ciphertext);
      cipherBytes[0] ^= 0xff;
      final tamperedEnv = EncryptedEnvelope(
        nonce: env.nonce,
        ts: env.ts,
        iv: env.iv,
        ciphertext: base64Encode(cipherBytes),
        tag: env.tag,
        hmac: env.hmac,
      );
      expect(
        () => crypto.verifyAndDecrypt(
          sharedSecret: secret,
          method: 'POST',
          path: '/api/v1/sync',
          envelope: tamperedEnv,
        ),
        throwsA(isA<CryptoVerificationException>()),
      );
    });

    test('computes and verifies WebSocket HMAC tokens', () async {
      final secret = Uint8List.fromList(List<int>.generate(32, (i) => 255 - i));
      final nonce = crypto.generateNonce();
      const ts = 1775600123;

      final token = await crypto.computeWsToken(
        sharedSecret: secret,
        deviceId: 'poco-f6',
        ts: ts,
        nonce: nonce,
      );

      expect(
        await crypto.verifyWsToken(
          sharedSecret: secret,
          deviceId: 'poco-f6',
          ts: ts,
          nonce: nonce,
          tokenB64: token,
        ),
        isTrue,
      );
      expect(
        await crypto.verifyWsToken(
          sharedSecret: secret,
          deviceId: 'poco-f6',
          ts: ts + 1,
          nonce: nonce,
          tokenB64: token,
        ),
        isFalse,
      );
    });

    test('exports and restores encrypted backup JSON with passphrase verification', () async {
      final sourceDb = await AppDatabase.openInMemory(
        deviceId: 'src-dev',
        deviceName: 'Source',
        platform: 'windows',
      );
      final targetDb = await AppDatabase.openInMemory(
        deviceId: 'dst-dev',
        deviceName: 'Target',
        platform: 'android',
      );
      addTearDown(() async {
        await sourceDb.close();
        await targetDb.close();
      });

      final srcFinance = FinanceRepository(sourceDb);
      await srcFinance.createWallet(
        name: 'Tabungan Kos',
        type: WalletType.savings,
        initialBalance: 750000,
      );

      final srcSync = SyncRepository(sourceDb);
      final backupJson = await srcSync.exportEncryptedBackupJson(
        crypto: crypto,
        passphrase: 'rahasia-awaken',
      );

      final dstSync = SyncRepository(targetDb);
      // Wrong passphrase rejected
      await expectLater(
        () => dstSync.importEncryptedBackupJson(
          crypto: crypto,
          passphrase: 'salah-passphrase',
          backupJson: backupJson,
        ),
        throwsA(isA<CryptoVerificationException>()),
      );

      // Right passphrase restores atomically
      final summary = await dstSync.importEncryptedBackupJson(
        crypto: crypto,
        passphrase: 'rahasia-awaken',
        backupJson: backupJson,
      );
      expect(summary.inserted, 1);

      final restoredWallets = await FinanceRepository(targetDb).getWallets();
      expect(restoredWallets.length, 1);
      expect(restoredWallets.single.name, 'Tabungan Kos');
      expect(restoredWallets.single.initialBalance, 750000);
    });
  });
}
