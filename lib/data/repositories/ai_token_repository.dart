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
    // Correlated subquery compatible with all Android system SQLite 3.x versions (no ROW_NUMBER()).
    final rows = await _appDb.db.rawQuery('''
      SELECT
        a.id AS a_id,
        a.provider AS a_provider,
        a.label AS a_label,
        a.base_url AS a_base_url,
        a.org_or_project_id AS a_org_or_project_id,
        a.monthly_budget_usd AS a_monthly_budget_usd,
        a.token_quota_limit AS a_token_quota_limit,
        a.alert_threshold_pct AS a_alert_threshold_pct,
        a.refresh_interval_sec AS a_refresh_interval_sec,
        a.enabled AS a_enabled,
        a.api_key_masked AS a_api_key_masked,
        a.last_alerted_date AS a_last_alerted_date,
        a.created_at AS a_created_at,
        a.updated_at AS a_updated_at,
        s.id AS s_id,
        s.account_id AS s_account_id,
        s.fetched_at AS s_fetched_at,
        s.status AS s_status,
        s.metric_kind AS s_metric_kind,
        s.balance_usd AS s_balance_usd,
        s.spent_usd AS s_spent_usd,
        s.limit_usd AS s_limit_usd,
        s.tokens_used AS s_tokens_used,
        s.tokens_remaining AS s_tokens_remaining,
        s.tokens_limit AS s_tokens_limit,
        s.requests_remaining AS s_requests_remaining,
        s.requests_limit AS s_requests_limit,
        s.remaining_pct AS s_remaining_pct,
        s.reset_at AS s_reset_at,
        s.error_message AS s_error_message
      FROM ai_provider_accounts a
      LEFT JOIN ai_usage_snapshots s
        ON s.id = (
          SELECT s2.id
          FROM ai_usage_snapshots s2
          WHERE s2.account_id = a.id
          ORDER BY s2.fetched_at DESC, s2.rowid DESC
          LIMIT 1
        )
      ORDER BY a.enabled DESC, a.label COLLATE NOCASE ASC
    ''');

    final out = <AiAccountWithLatest>[];
    for (final r in rows) {
      final account = AiProviderAccount.fromMap(<String, Object?>{
        'id': r['a_id'],
        'provider': r['a_provider'],
        'label': r['a_label'],
        'base_url': r['a_base_url'],
        'org_or_project_id': r['a_org_or_project_id'],
        'monthly_budget_usd': r['a_monthly_budget_usd'],
        'token_quota_limit': r['a_token_quota_limit'],
        'alert_threshold_pct': r['a_alert_threshold_pct'],
        'refresh_interval_sec': r['a_refresh_interval_sec'],
        'enabled': r['a_enabled'],
        'api_key_masked': r['a_api_key_masked'],
        'last_alerted_date': r['a_last_alerted_date'],
        'created_at': r['a_created_at'],
        'updated_at': r['a_updated_at'],
      });
      final latest = r['s_id'] == null
          ? null
          : AiUsageSnapshot.fromMap(<String, Object?>{
              'id': r['s_id'],
              'account_id': r['s_account_id'],
              'fetched_at': r['s_fetched_at'],
              'status': r['s_status'],
              'metric_kind': r['s_metric_kind'],
              'balance_usd': r['s_balance_usd'],
              'spent_usd': r['s_spent_usd'],
              'limit_usd': r['s_limit_usd'],
              'tokens_used': r['s_tokens_used'],
              'tokens_remaining': r['s_tokens_remaining'],
              'tokens_limit': r['s_tokens_limit'],
              'requests_remaining': r['s_requests_remaining'],
              'requests_limit': r['s_requests_limit'],
              'remaining_pct': r['s_remaining_pct'],
              'reset_at': r['s_reset_at'],
              'error_message': r['s_error_message'],
            });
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

    if (cleanBaseUrl != null &&
        cleanBaseUrl.isNotEmpty &&
        !cleanBaseUrl.toLowerCase().startsWith('https://')) {
      throw ArgumentError('Base URL kustom wajib menggunakan https://.');
    }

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

    // Avoid ConflictAlgorithm.replace: DELETE+INSERT triggers ON DELETE CASCADE on ai_usage_snapshots!
    if (existing != null) {
      await _appDb.db.update(
        'ai_provider_accounts',
        saved.toMap(),
        where: 'id = ?',
        whereArgs: <Object?>[id],
      );
    } else {
      await _appDb.db.insert('ai_provider_accounts', saved.toMap());
    }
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
