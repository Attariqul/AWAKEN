import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:awaken/core/crypto/aes_hmac_crypto.dart';
import 'package:awaken/core/crypto/crypto_provider.dart';
import 'package:awaken/core/crypto/secret_store.dart';
import 'package:awaken/core/database/app_database.dart';
import 'package:awaken/data/models/alarm_model.dart';
import 'package:awaken/data/models/habit_log_model.dart';
import 'package:awaken/data/models/habit_model.dart';
import 'package:awaken/data/models/transaction_model.dart';
import 'package:awaken/data/models/wallet_model.dart';
import 'package:awaken/data/repositories/alarm_repository.dart';
import 'package:awaken/data/repositories/finance_repository.dart';
import 'package:awaken/data/repositories/habit_repository.dart';
import 'package:awaken/data/repositories/sync_repository.dart';
import 'package:awaken/domain/services/finance_calculator.dart';
import 'package:awaken/sync/lan_sync_client.dart';
import 'package:awaken/sync/lan_sync_server.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;

void main() {
  group('LAN Sync end-to-end integration (2 isolated SQLite DBs)', () {
    late AppDatabase hostDb;
    late AppDatabase clientDb;
    late SyncRepository hostSyncRepo;
    late SyncRepository clientSyncRepo;
    late InMemorySecretStore hostSecrets;
    late InMemorySecretStore clientSecrets;
    late AesHmacCrypto crypto;
    late LanSyncServer server;
    late LanSyncClient client;
    late int port;
    late DateTime serverNow;
    late DateTime clientNow;

    setUp(() async {
      serverNow = DateTime.utc(2026, 4, 8, 10, 0, 0);
      clientNow = DateTime.utc(2026, 4, 8, 10, 0, 0);

      hostDb = await AppDatabase.openInMemory(
        deviceId: 'host-tuf-f15',
        deviceName: 'ASUS TUF F15',
        platform: 'windows',
      );
      clientDb = await AppDatabase.openInMemory(
        deviceId: 'client-poco-f6',
        deviceName: 'POCO F6',
        platform: 'android',
      );

      hostSyncRepo = SyncRepository(hostDb);
      clientSyncRepo = SyncRepository(clientDb);
      hostSecrets = InMemorySecretStore();
      clientSecrets = InMemorySecretStore();
      crypto = AesHmacCrypto();

      server = LanSyncServer(
        database: hostDb,
        syncRepository: hostSyncRepo,
        crypto: crypto,
        secretStore: hostSecrets,
        clock: () => serverNow,
      );
      port = await server.start(
        port: 0,
        bindAddress: InternetAddress.loopbackIPv4,
      );

      client = LanSyncClient(
        database: clientDb,
        syncRepository: clientSyncRepo,
        crypto: crypto,
        secretStore: clientSecrets,
        clock: () => clientNow,
      );
    });

    tearDown(() async {
      await client.dispose();
      await server.dispose();
      await clientDb.close();
      await hostDb.close();
    });

    test('enforces 3x PIN lockout, then succeeds on fresh pairing window', () async {
      final session = await server.openPairingWindow(
        hostIps: const <String>['127.0.0.1'],
      );
      final wrongPin = session.pin == '000000' ? '111111' : '000000';

      final health = await client.checkHealth('127.0.0.1', port);
      expect(health.deviceId, 'host-tuf-f15');
      expect(health.pairingOpen, isTrue);

      // 1st wrong PIN -> 401
      await expectLater(
        () => client.pairWithHost(host: '127.0.0.1', port: port, pin: wrongPin),
        throwsA(
          isA<SyncAuthException>().having((e) => e.statusCode, 'status', 401),
        ),
      );
      // 2nd wrong PIN -> 401
      await expectLater(
        () => client.pairWithHost(host: '127.0.0.1', port: port, pin: wrongPin),
        throwsA(
          isA<SyncAuthException>().having((e) => e.statusCode, 'status', 401),
        ),
      );
      // 3rd wrong PIN -> 423 Locked!
      await expectLater(
        () => client.pairWithHost(host: '127.0.0.1', port: port, pin: wrongPin),
        throwsA(
          isA<SyncAuthException>().having((e) => e.statusCode, 'status', 423),
        ),
      );
      expect(server.currentPairingSession?.isLocked, isTrue);

      // 4th attempt even with RIGHT PIN is still locked (423)
      await expectLater(
        () => client.pairWithHost(host: '127.0.0.1', port: port, pin: session.pin),
        throwsA(
          isA<SyncAuthException>().having((e) => e.statusCode, 'status', 423),
        ),
      );

      // Re-open pairing window and pair cleanly
      final freshSession = await server.openPairingWindow(
        hostIps: const <String>['127.0.0.1'],
      );
      final paired = await client.pairWithHost(
        host: '127.0.0.1',
        port: port,
        pin: freshSession.pin,
      );
      expect(paired.deviceId, 'host-tuf-f15');
      expect(await hostSecrets.readSecret('client-poco-f6'), isNotNull);
      expect(await clientSecrets.readSecret('host-tuf-f15'), isNotNull);
    });

    test('performs offline split-brain 2-way sync, resolves uq_habit_log_active, and propagates tombstones', () async {
      final session = await server.openPairingWindow();
      final pairedHost = await client.pairWithHost(
        host: '127.0.0.1',
        port: port,
        pin: session.pin,
      );

      final hostFin = FinanceRepository(hostDb);
      final clientFin = FinanceRepository(clientDb);
      final hostHabitRepo = HabitRepository(hostDb);
      final clientHabitRepo = HabitRepository(clientDb);

      // Step 1: Create shared wallet & habit on host, then initial sync to client
      final wallet = await hostFin.createWallet(
        name: 'Dompet Kost',
        type: WalletType.cash,
        initialBalance: 500000,
      );
      final habit = await hostHabitRepo.createHabit(
        title: 'Gym Selang Sehari',
        scheduleType: HabitScheduleType.alternateDay,
        startDate: '2026-04-01',
      );

      final firstSync = await client.syncWithPeer(pairedHost);
      expect(firstSync.mergedInserted, 2);

      // Step 2: Both devices go OFFLINE and create conflicting edits + split-brain habit_logs for same (habit, date)
      final txHost = await hostFin.createTransaction(
        walletId: wallet.id,
        txType: TransactionType.expense,
        category: 'Makan',
        amount: 45000,
        txDate: '2026-04-08',
      );
      await clientFin.createTransaction(
        walletId: wallet.id,
        txType: TransactionType.income,
        category: 'Freelance',
        amount: 200000,
        txDate: '2026-04-08',
      );

      // Insert split-brain habit_logs with DIFFERENT UUIDs for same (habit.id, 2026-04-08)
      // Timestamps must be after firstSync watermark so incremental delta includes both.
      final baseAfterSync = DateTime.parse(firstSync.serverWatermarkUtc).toUtc();
      final tHostOlder = baseAfterSync
          .add(const Duration(seconds: 1))
          .toIso8601String();
      final tClientNewer = baseAfterSync
          .add(const Duration(seconds: 2))
          .toIso8601String();

      await hostDb.db.insert('habit_logs', <String, Object?>{
        'id': 'log-host-older',
        'habit_id': habit.id,
        'log_date': '2026-04-08',
        'status': 'frozen',
        'note': 'Host offline',
        'created_at': tHostOlder,
        'updated_at': tHostOlder,
        'deleted_at': null,
        'updated_by_device': hostDb.localDeviceId,
      });
      await clientDb.db.insert('habit_logs', <String, Object?>{
        'id': 'log-client-newer',
        'habit_id': habit.id,
        'log_date': '2026-04-08',
        'status': 'done',
        'note': 'Client menang',
        'created_at': tClientNewer,
        'updated_at': tClientNewer,
        'deleted_at': null,
        'updated_by_device': clientDb.localDeviceId,
      });

      // Step 3: Reconnect and sync (2 passes to ensure full bidirectional convergence)
      final updatedPeer = (await clientSyncRepo.getPairedDevice('host-tuf-f15'))!;
      await client.syncWithPeer(updatedPeer);
      final updatedPeer2 = (await clientSyncRepo.getPairedDevice('host-tuf-f15'))!;
      await client.syncWithPeer(updatedPeer2);

      // Verify exact financial balance convergence: 500k - 45k + 200k = 655k
      const calc = FinanceCalculator();
      final hostWallets = await hostFin.getWallets();
      final hostTxs = await hostFin.getTransactions();
      final clientWallets = await clientFin.getWallets();
      final clientTxs = await clientFin.getTransactions();

      expect(calc.calculateWalletBalance(hostWallets.single, hostTxs), 655000);
      expect(calc.calculateWalletBalance(clientWallets.single, clientTxs), 655000);

      // Verify split-brain habit_logs converged to single active winning row on BOTH DBs
      final hostActiveLogs = await hostHabitRepo.getHabitLogs(habitId: habit.id);
      final clientActiveLogs =
          await clientHabitRepo.getHabitLogs(habitId: habit.id);
      expect(hostActiveLogs.length, 1);
      expect(clientActiveLogs.length, 1);
      expect(hostActiveLogs.single.id, 'log-client-newer');
      expect(clientActiveLogs.single.id, 'log-client-newer');
      expect(hostActiveLogs.single.status, HabitLogStatus.done);

      // Step 4: Tombstone soft-delete propagation
      await hostFin.softDeleteTransaction(txHost.id);
      final peerBeforeDeleteSync =
          (await clientSyncRepo.getPairedDevice('host-tuf-f15'))!;
      await client.syncWithPeer(peerBeforeDeleteSync);

      final clientTxsAfterDelete = await clientFin.getTransactions();
      expect(clientTxsAfterDelete.any((t) => t.id == txHost.id), isFalse);
      expect(
        calc.calculateWalletBalance(clientWallets.single, clientTxsAfterDelete),
        700000,
      );
    });

    test('rejects replay attack (reused nonce) and >30s clock skew with audit log', () async {
      final session = await server.openPairingWindow();
      final pairedHost = await client.pairWithHost(
        host: '127.0.0.1',
        port: port,
        pin: session.pin,
      );

      // 1. Replay test: build one valid envelope, send twice
      final secret = (await clientSecrets.readSecret('host-tuf-f15'))!;
      final env = await crypto.encryptAndSign(
        sharedSecret: secret,
        method: 'POST',
        path: '/api/v1/sync',
        plaintextUtf8: jsonEncode(<String, dynamic>{
          'since_utc': null,
          'client_time_utc': '2026-04-08T10:00:00.000Z',
          'tables': <String, Object?>{},
        }),
        timestampSec: serverNow.millisecondsSinceEpoch ~/ 1000,
        nonce: 'fixed-replay-nonce-123',
      );

      final syncUri = Uri.http('127.0.0.1:$port', '/api/v1/sync');
      final firstResp = await http.post(
        syncUri,
        headers: <String, String>{
          'content-type': 'application/json',
          'x-awaken-device-id': clientDb.localDeviceId,
        },
        body: jsonEncode(env.toJson()),
      );
      expect(firstResp.statusCode, 200);

      final replayResp = await http.post(
        syncUri,
        headers: <String, String>{
          'content-type': 'application/json',
          'x-awaken-device-id': clientDb.localDeviceId,
        },
        body: jsonEncode(env.toJson()),
      );
      expect(replayResp.statusCode, 401);
      expect(jsonDecode(replayResp.body)['error'], 'replay_detected');

      // 2. Clock skew > 30s (45 seconds ahead) -> 409 ClockSkewException
      clientNow = serverNow.add(const Duration(seconds: 45));
      await expectLater(
        () => client.syncWithPeer(pairedHost),
        throwsA(
          isA<ClockSkewException>().having((e) => e.skewSeconds, 'skew', 45),
        ),
      );

      final hostLogs = await hostSyncRepo.getSyncLogs();
      expect(hostLogs.any((l) => l.status == 'rejected'), isTrue);
    });

    test('exchanges encrypted WebSocket alarm_dismissed events and updates both SQLite DBs', () async {
      final session = await server.openPairingWindow();
      final pairedHost = await client.pairWithHost(
        host: '127.0.0.1',
        port: port,
        pin: session.pin,
      );

      // Create an alarm on Host and sync to Client
      final hostAlarmRepo = AlarmRepository(hostDb);
      final clientAlarmRepo = AlarmRepository(clientDb);
      final alarm = await hostAlarmRepo.createAlarm(
        title: 'Bangun Pagi',
        timeHhmm: '05:30',
        repeatRule: AlarmRepeatRule.daily,
        syncDismiss: true,
      );
      await client.syncWithPeer(pairedHost);

      // Connect authenticated WebSocket
      await client.connectWebSocket(pairedHost);
      expect(client.isWsConnected, isTrue);

      // Client dismisses alarm -> Host receives RemoteSyncEvent and updates DB
      final hostEventCompleter = Completer<RemoteSyncEvent>();
      final hostSub = server.remoteEvents.listen((event) {
        if (event.type == 'alarm_dismissed' && !hostEventCompleter.isCompleted) {
          hostEventCompleter.complete(event);
        }
      });
      addTearDown(hostSub.cancel);

      const dismiss1 = '2026-04-08T05:30:12.000Z';
      await client.sendAlarmDismissed(
        alarmId: alarm.id,
        dismissedAtUtc: dismiss1,
      );

      final hostEvent = await hostEventCompleter.future.timeout(
        const Duration(seconds: 5),
      );
      expect(hostEvent.alarmId, alarm.id);
      expect(hostEvent.dismissedAtUtc, dismiss1);

      final hostAlarms = await hostAlarmRepo.getAlarms();
      expect(hostAlarms.single.lastDismissedAt, dismiss1);

      // Host broadcasts alarm_dismissed -> Client receives RemoteSyncEvent and updates DB
      final clientEventCompleter = Completer<RemoteSyncEvent>();
      final clientSub = client.remoteEvents.listen((event) {
        if (event.type == 'alarm_dismissed' &&
            !clientEventCompleter.isCompleted) {
          clientEventCompleter.complete(event);
        }
      });
      addTearDown(clientSub.cancel);

      const dismiss2 = '2026-04-09T05:30:05.000Z';
      await server.broadcastAlarmDismissed(
        alarmId: alarm.id,
        dismissedAtUtc: dismiss2,
      );

      final clientEvent = await clientEventCompleter.future.timeout(
        const Duration(seconds: 5),
      );
      expect(clientEvent.alarmId, alarm.id);
      expect(clientEvent.dismissedAtUtc, dismiss2);

      final clientAlarms = await clientAlarmRepo.getAlarms();
      expect(clientAlarms.single.lastDismissedAt, dismiss2);
    });

    test('rejects backup with excessive PBKDF2 iterations or malformed salt base64', () async {
      final validJson = await hostSyncRepo.exportEncryptedBackupJson(
        crypto: crypto,
        passphrase: 'rahasia-awaken',
      );

      final tooManyIter = jsonDecode(validJson) as Map<String, dynamic>;
      tooManyIter['iterations'] = 999999999;
      await expectLater(
        clientSyncRepo.importEncryptedBackupJson(
          crypto: crypto,
          passphrase: 'rahasia-awaken',
          backupJson: jsonEncode(tooManyIter),
        ),
        throwsA(isA<CryptoVerificationException>()),
      );

      final badSalt = jsonDecode(validJson) as Map<String, dynamic>;
      badSalt['salt'] = '!!!not-valid-base64!!!';
      await expectLater(
        clientSyncRepo.importEncryptedBackupJson(
          crypto: crypto,
          passphrase: 'rahasia-awaken',
          backupJson: jsonEncode(badSalt),
        ),
        throwsA(isA<CryptoVerificationException>()),
      );
    });

    test('WebSocket ignores stale (>60s) and replayed encrypted frames', () async {
      final session = await server.openPairingWindow(
        hostIps: const <String>['127.0.0.1'],
      );
      final pairedHost = await client.pairWithHost(
        host: '127.0.0.1',
        port: port,
        pin: session.pin,
      );

      final hostAlarmRepo = AlarmRepository(hostDb);
      final alarm = await hostAlarmRepo.createAlarm(
        title: 'Alarm Replay Guard',
        timeHhmm: '05:45',
        repeatRule: AlarmRepeatRule.daily,
        syncDismiss: true,
      );
      await client.syncWithPeer(pairedHost);

      final receivedEvents = <RemoteSyncEvent>[];
      final sub = server.remoteEvents.listen(receivedEvents.add);
      addTearDown(sub.cancel);

      // 1. Stale frame (> 60s old) sent via client must be dropped.
      await client.connectWebSocket(pairedHost);
      clientNow = serverNow.subtract(const Duration(seconds: 90));
      await client.sendAlarmDismissed(
        alarmId: alarm.id,
        dismissedAtUtc: '2026-04-08T05:45:00.000Z',
      );
      clientNow = serverNow;
      await Future<void>.delayed(const Duration(milliseconds: 120));
      expect(receivedEvents, isEmpty);
      await client.disconnectWebSocket();

      // 2. Exact replay of a valid encrypted frame must be processed once and ignored on replay.
      final secret = await clientSecrets.readSecret(pairedHost.deviceId);
      expect(secret, isNotNull);
      final ts = serverNow.millisecondsSinceEpoch ~/ 1000;
      const wsNonce = 'ws-auth-nonce-1';
      final wsToken = await crypto.computeWsToken(
        sharedSecret: secret!,
        deviceId: clientDb.localDeviceId,
        ts: ts,
        nonce: wsNonce,
      );
      final wsUrl =
          'ws://127.0.0.1:$port/api/v1/ws?device_id=${Uri.encodeQueryComponent(clientDb.localDeviceId)}&ts=$ts&nonce=$wsNonce&token=${Uri.encodeQueryComponent(wsToken)}';
      final rawWs = await WebSocket.connect(wsUrl);
      addTearDown(rawWs.close);

      final envelope = await crypto.encryptAndSign(
        sharedSecret: secret,
        method: 'WS',
        path: '/api/v1/ws',
        plaintextUtf8: jsonEncode(<String, dynamic>{
          'type': 'alarm_dismissed',
          'from_device_id': clientDb.localDeviceId,
          'alarm_id': alarm.id,
          'dismissed_at_utc': '2026-04-08T05:46:00.000Z',
        }),
        timestampSec: ts,
        nonce: 'frame-replay-nonce',
      );
      final frameText = jsonEncode(envelope.toJson());
      rawWs.add(frameText);
      rawWs.add(frameText);

      await Future<void>.delayed(const Duration(milliseconds: 150));
      expect(receivedEvents.length, 1);
    });

    test('v3.2.2 clock skew -15s still syncs, >16KB pair rejected 413, concurrent PIN race locks at 3, disconnectPeer closes WS, sync_logs pruned', () async {
      // 1. Open pairing window, then >16 KB body to /api/v1/pair returns HTTP 413
      await server.openPairingWindow(
        hostIps: const <String>['127.0.0.1'],
      );
      final oversizedResp = await http.post(
        Uri.parse('http://127.0.0.1:$port/api/v1/pair'),
        headers: const <String, String>{'Content-Type': 'application/json'},
        body: 'x' * (17 * 1024),
      );
      expect(oversizedResp.statusCode, 413);

      // 2. Concurrent parallel wrong-PIN attempts lock out at 3 (423) without race bypass
      final raceStatuses = await Future.wait(
        List<Future<int>>.generate(5, (i) async {
          final resp = await http.post(
            Uri.parse('http://127.0.0.1:$port/api/v1/pair'),
            headers: const <String, String>{'Content-Type': 'application/json'},
            body: jsonEncode(<String, dynamic>{
              'device_id': 'race-$i',
              'device_name': 'Race Phone $i',
              'platform': 'android',
              'client_public_key_b64': base64Encode(List<int>.filled(32, i + 1)),
              'proof_b64': base64Encode(List<int>.filled(32, 0xFF)),
            }),
          );
          return resp.statusCode;
        }),
      );
      final lockedCount = raceStatuses.where((s) => s == 423).length;
      final unauthCount = raceStatuses.where((s) => s == 401).length;
      expect(lockedCount, 3);
      expect(unauthCount, 2);

      // 3. Pair on fresh window & verify -15s client clock skew still pushes/merges via 35s overlap
      final session = await server.openPairingWindow(
        hostIps: const <String>['127.0.0.1'],
      );
      final pairedHost = await client.pairWithHost(
        host: '127.0.0.1',
        port: port,
        pin: session.pin,
      );
      await client.syncWithPeer(pairedHost);

      // Skew client clock -15s behind serverNow and add a host wallet written within the window
      final hostWalletRepo = FinanceRepository(hostDb);
      final wSkew = await hostWalletRepo.createWallet(
        name: 'Dompet Skew',
        type: WalletType.cash,
        initialBalance: 25000,
      );
      // Force client's last_sync_at slightly ahead (+15s) to simulate -15s skew on next pull
      await clientSyncRepo.updateLastSyncAt(
        pairedHost.deviceId,
        serverNow.add(const Duration(seconds: 15)).toIso8601String(),
      );
      clientNow = serverNow.subtract(const Duration(seconds: 15));
      await client.syncWithPeer(pairedHost);
      final pulledWallets = await FinanceRepository(clientDb).getWallets();
      expect(pulledWallets.any((w) => w.id == wSkew.id), isTrue);
      clientNow = serverNow;

      // 4. server.disconnectPeer(deviceId) drops active WS connection
      final secret = await clientSecrets.readSecret(pairedHost.deviceId);
      expect(secret, isNotNull);
      final wsTs = serverNow.millisecondsSinceEpoch ~/ 1000;
      const wsNonce = 'ws-disconnect-nonce';
      final wsToken = await crypto.computeWsToken(
        sharedSecret: secret!,
        deviceId: clientDb.localDeviceId,
        ts: wsTs,
        nonce: wsNonce,
      );
      final wsUrl =
          'ws://127.0.0.1:$port/api/v1/ws?device_id=${Uri.encodeQueryComponent(clientDb.localDeviceId)}&ts=$wsTs&nonce=$wsNonce&token=${Uri.encodeQueryComponent(wsToken)}';
      final ws = await WebSocket.connect(wsUrl);
      final closed = Completer<void>();
      ws.listen((_) {}, onDone: () {
        if (!closed.isCompleted) closed.complete();
      });
      await Future<void>.delayed(const Duration(milliseconds: 50));
      await server.disconnectPeer(clientDb.localDeviceId);
      await closed.future.timeout(const Duration(seconds: 2));

      // 5. sync_logs pruning keeps <= 300 rows
      for (var i = 0; i < 305; i++) {
        await hostSyncRepo.addSyncLog(
          peerDeviceId: pairedHost.deviceId,
          pushedCount: 1,
          pulledCount: 0,
          status: 'success',
          detail: 'prune-$i',
        );
      }
      final logs = await hostSyncRepo.getSyncLogs(limit: 500);
      expect(logs.length, lessThanOrEqualTo(300));
    });
  });
}
