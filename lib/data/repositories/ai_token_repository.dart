import 'package:sqflite/sqflite.dart';
import 'package:uuid/uuid.dart';

import '../../core/crypto/secret_store.dart';
import '../../core/database/app_database.dart';
import '../models/ai_token_models.dart';

class AiTokenRepository {
  static const Uuid _uuid = Uuid();

  final AppDatabase _appDb;
  final SecretStore _secretStore;

  AiTokenRepository(this._appDb, this._secretStore);

  String _nowUtcIso() {
    final s = DateTime.now().toUtc().toIso8601String();
    final dot = s.indexOf('.');
    return dot > 0 ? '${s.substring(0, dot)}Z' : s;
  }

  static String secretKeyForAccount(String accountId) => 'ai_key:$accountId';

  Future<AiProviderAccount?> getAccount(String id) async {
    final rows = await _appDb.db.query(
      'ai_provider_accounts',
      where: 'id = ?',
      whereArgs: <Object?>[id],
      limit: 1,
    );
    if (rows.isEmpty) return null;
    return AiProviderAccount.fromMap(rows.first);
  }

  Future<List<AiAccountWithLatest>> getAccounts() async {
    final accountRows = await _appDb.db.query(
      'ai_provider_accounts',
      orderBy: 'enabled DESC, label COLLATE NOCASE ASC',
    );
    final out = <AiAccountWithLatest>[];
    for (final row in accountRows) {
      final account = AiProviderAccount.fromMap(row);
      final latestRows = await _appDb.db.query(
        'ai_usage_snapshots',
        where: 'account_id = ?',
        whereArgs: <Object?>[account.id],
        orderBy: 'fetched_at DESC',
        limit: 1,
      );
      final latest =
          latestRows.isEmpty ? null : AiUsageSnapshot.fromMap(latestRows.first);
      out.add(AiAccountWithLatest(account: account, latest: latest));
    }
    return out;
  }

  Future<String?> readApiKey(String accountId) {
    return _secretStore.readNamedSecret(secretKeyForAccount(accountId));
  }

  Future<AiProviderAccount> upsertAccount(AiProviderAccountInput input) async {
    final cleanLabel = input.label.trim();
    if (cleanLabel.isEmpty) {
      throw ArgumentError('Nama/label akun AI tidak boleh kosong.');
    }

    final rawId = input.id?.trim();
    final id = (rawId != null && rawId.isNotEmpty) ? rawId : _uuid.v4();
    final existing = await getAccount(id);

    final rawKey = input.apiKey?.trim() ?? '';
    final String apiKeyMasked;
    if (rawKey.isNotEmpty) {
      await _secretStore.saveNamedSecret(secretKeyForAccount(id), rawKey);
      apiKeyMasked = maskApiKey(rawKey);
    } else if (existing != null) {
      apiKeyMasked = existing.apiKeyMasked;
    } else {
      throw ArgumentError('API Key wajib diisi untuk akun AI baru.');
    }

    final now = _nowUtcIso();
    final createdAt = existing?.createdAt ?? now;
    final cleanBaseUrl = input.baseUrl?.trim();
    final cleanOrg = input.orgOrProjectId?.trim();
    final threshold =
        (input.alertThresholdPct ?? existing?.alertThresholdPct ?? 20.0)
            .clamp(1.0, 99.0);
    final intervalSec =
        (input.refreshIntervalSec ?? existing?.refreshIntervalSec ?? 300)
            .clamp(60, 86400);
    final budgetUsd =
        (input.monthlyBudgetUsd != null && input.monthlyBudgetUsd! > 0)
            ? input.monthlyBudgetUsd
            : null;
    final tokenLimit =
        (input.tokenQuotaLimit != null && input.tokenQuotaLimit! > 0)
            ? input.tokenQuotaLimit
            : null;

    final saved = AiProviderAccount(
      id: id,
      provider: input.provider,
      label: cleanLabel,
      baseUrl: (cleanBaseUrl == null || cleanBaseUrl.isEmpty)
          ? null
          : cleanBaseUrl,
      orgOrProjectId:
          (cleanOrg == null || cleanOrg.isEmpty) ? null : cleanOrg,
      monthlyBudgetUsd: budgetUsd,
      tokenQuotaLimit: tokenLimit,
      alertThresholdPct: threshold,
      refreshIntervalSec: intervalSec,
      enabled: input.enabled ?? existing?.enabled ?? true,
      apiKeyMasked: apiKeyMasked,
      lastAlertedDate: existing?.lastAlertedDate,
      createdAt: createdAt,
      updatedAt: now,
    );

    await _appDb.db.insert(
      'ai_provider_accounts',
      saved.toMap(),
      conflictAlgorithm: ConflictAlgorithm.replace,
    );
    return saved;
  }

  Future<void> deleteAccount(String id) async {
    await _appDb.db.delete(
      'ai_provider_accounts',
      where: 'id = ?',
      whereArgs: <Object?>[id],
    );
    await _secretStore.deleteNamedSecret(secretKeyForAccount(id));
  }

  Future<void> insertSnapshot(AiUsageSnapshot snap) async {
    await _appDb.db.insert(
      'ai_usage_snapshots',
      snap.toMap(),
      conflictAlgorithm: ConflictAlgorithm.replace,
    );
    await _appDb.db.execute(
      '''
      DELETE FROM ai_usage_snapshots
      WHERE account_id = ?
        AND id NOT IN (
          SELECT id FROM ai_usage_snapshots
          WHERE account_id = ?
          ORDER BY fetched_at DESC
          LIMIT 90
        )
      ''',
      <Object?>[snap.accountId, snap.accountId],
    );
  }

  Future<List<AiUsageSnapshot>> getUsageHistory(
    String accountId, {
    int limit = 30,
  }) async {
    final cap = limit.clamp(1, 90);
    final rows = await _appDb.db.query(
      'ai_usage_snapshots',
      where: 'account_id = ?',
      whereArgs: <Object?>[accountId],
      orderBy: 'fetched_at DESC',
      limit: cap,
    );
    return rows.map(AiUsageSnapshot.fromMap).toList().reversed.toList();
  }

  Future<void> markAccountAlerted(String id, String ymd) async {
    await _appDb.db.update(
      'ai_provider_accounts',
      <String, Object?>{
        'last_alerted_date': ymd,
        'updated_at': _nowUtcIso(),
      },
      where: 'id = ?',
      whereArgs: <Object?>[id],
    );
  }
}
