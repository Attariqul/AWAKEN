import 'dart:convert';
import 'dart:typed_data';

import 'package:awaken/core/crypto/aes_hmac_crypto.dart';
import 'package:awaken/core/crypto/crypto_provider.dart';
import 'package:awaken/core/database/app_database.dart';
import 'package:awaken/data/models/wallet_model.dart';
import 'package:awaken/data/repositories/finance_repository.dart';
import 'package:awaken/data/repositories/sync_repository.dart';
import 'package:cryptography/cryptography.dart';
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

    test('v3.2.2 unified backup uses 100k iterations and imports legacy Desktop flat format', () async {
      final db = await AppDatabase.openInMemory(
        deviceId: 'legacy-dst',
        deviceName: 'Target',
        platform: 'android',
      );
      addTearDown(db.close);
      final syncRepo = SyncRepository(db);

      const pass = 'awaken-golden-2026';
      final exported = await syncRepo.exportEncryptedBackupJson(
        crypto: crypto,
        passphrase: pass,
      );
      final exportedMap = jsonDecode(exported) as Map<String, dynamic>;
      expect(exportedMap['format'], 'awaken-encrypted-backup-v1');
      expect(exportedMap['iterations'], 100000);
      expect(exportedMap['envelope'], isA<Map<String, dynamic>>());

      // Legacy Desktop flat format (awaken_encrypted_backup_v1)
      final salt = Uint8List.fromList(List<int>.filled(16, 0x11));
      final iv = Uint8List.fromList(List<int>.filled(12, 0x22));
      final pbkdf2 = Pbkdf2(
        macAlgorithm: Hmac.sha256(),
        iterations: 100000,
        bits: 256,
      );
      final derived = await pbkdf2.deriveKeyFromPassword(
        password: pass,
        nonce: salt,
      );
      final plain = jsonEncode(<String, dynamic>{
        'tables': <String, dynamic>{
          'wallets': <Map<String, dynamic>>[
            <String, dynamic>{
              'id': 'w-legacy-1',
              'name': 'Dompet Desktop',
              'type': 'cash',
              'initial_balance': 50000,
              'is_archived': 0,
              'created_at': '2026-12-01T00:00:00.000Z',
              'updated_at': '2026-12-01T00:00:00.000Z',
              'deleted_at': null,
              'updated_by_device': 'pc-1',
            },
          ],
        },
      });
      final box = await AesGcm.with256bits().encrypt(
        utf8.encode(plain),
        secretKey: derived,
        nonce: iv,
      );
      final legacyJson = jsonEncode(<String, dynamic>{
        'format': 'awaken_encrypted_backup_v1',
        'kdf': 'pbkdf2_sha256',
        'iterations': 100000,
        'salt': base64Encode(salt),
        'iv': base64Encode(iv),
        'ciphertext': base64Encode(box.cipherText),
        'tag': base64Encode(box.mac.bytes),
      });

      final res = await syncRepo.importEncryptedBackupJson(
        crypto: crypto,
        passphrase: pass,
        backupJson: legacyJson,
      );
      expect(res.inserted, 1);
      final wallets = await FinanceRepository(db).getWallets();
      expect(wallets.single.name, 'Dompet Desktop');

      // Shared cross-platform golden vector (byte-for-byte identical in desktop-rust/src/tests.rs)
      const goldenJson =
          '{"format":"awaken-encrypted-backup-v1","salt":"AQEBAQEBAQEBAQEBAQEBAQ==","iterations":100000,"envelope":{"nonce":"golden-nonce-v322","ts":1765000000,"iv":"AgICAgICAgICAgIC","ciphertext":"j7oZKra00uL5/DHJPNQ5L9Qoqu5KPRg1GpJl18FdCHqjo05BQGthMmkRQhV+ietYvV9xi3fLhL02q+YZcUtp11o03HLatGjJlsWjKy0lMhDvxuCqMbv81axbX/3256J9XQ+lPkW12TAO7Oyg76p44oQ/82kw9gEL4fcSnyXYUhck5s9uZRehq2NnrOdBBXCYd4Q2F2Lyxlzjmq/JysBaJQsBuymHebFpuMt1OJpsROLf3oH2GjpjBRnJcZ5J0wreAzUO5F6QPzFKJcILaxnlHMaokl+bU2/8uj7wulx3f3baxXg95wzUppaGPGzsEq+dR29cLK+I5EFm","tag":"JJ1caMdKle5PmqAOPdecXA==","hmac":"w/vaTqMeJh7WAsNNw6D7PeRFs3evlbCTp6vKE8OoiHQ="}}';
      final goldenRes = await syncRepo.importEncryptedBackupJson(
        crypto: crypto,
        passphrase: pass,
        backupJson: goldenJson,
      );
      expect(goldenRes.inserted, 1);
      final afterGolden = await FinanceRepository(db).getWallets();
      final goldWallet = afterGolden.firstWhere((w) => w.id == 'w-gold-1');
      expect(goldWallet.name, 'Dompet Emas');
      expect(goldWallet.initialBalance, 123000);
    });
  });
}
