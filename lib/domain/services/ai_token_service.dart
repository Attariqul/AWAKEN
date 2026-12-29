import 'dart:convert';

import 'package:http/http.dart' as http;
import 'package:uuid/uuid.dart';

import '../../core/constants/app_constants.dart';
import '../../data/models/ai_token_models.dart';
import '../../data/repositories/ai_token_repository.dart';

double? computeRemainingPct({
  double? balanceUsd,
  double? spentUsd,
  double? limitUsd,
  int? tokensRemaining,
  int? tokensLimit,
}) {
  if (limitUsd != null && limitUsd > 0) {
    if (balanceUsd != null) {
      return (balanceUsd / limitUsd * 100.0).clamp(0.0, 100.0).toDouble();
    }
    if (spentUsd != null) {
      final rem = (limitUsd - spentUsd) < 0 ? 0.0 : (limitUsd - spentUsd);
      return (rem / limitUsd * 100.0).clamp(0.0, 100.0).toDouble();
    }
  }
  if (balanceUsd != null && spentUsd != null) {
    final total = balanceUsd + spentUsd;
    if (total > 0) {
      return (balanceUsd / total * 100.0).clamp(0.0, 100.0).toDouble();
    }
  }
  if (tokensRemaining != null && tokensLimit != null && tokensLimit > 0) {
    return (tokensRemaining / tokensLimit * 100.0).clamp(0.0, 100.0).toDouble();
  }
  return null;
}

bool shouldTriggerLowQuotaAlert(
  AiProviderAccount account,
  AiUsageSnapshot snap,
  String todayYmd,
) {
  if (!account.enabled || snap.status != 'ok') return false;
  final pct = snap.remainingPct;
  if (pct == null || pct > account.alertThresholdPct) return false;
  return account.lastAlertedDate != todayYmd;
}

double? _valDouble(Object? v) {
  if (v is num) return v.toDouble();
  if (v is String) return double.tryParse(v.trim());
  return null;
}

int? _valInt(Object? v) {
  if (v is int) return v;
  if (v is num) return v.round();
  if (v is String) {
    final trimmed = v.trim();
    return int.tryParse(trimmed) ?? double.tryParse(trimmed)?.round();
  }
  return null;
}

String _nowUtcIso() {
  final s = DateTime.now().toUtc().toIso8601String();
  final dot = s.indexOf('.');
  return dot > 0 ? '${s.substring(0, dot)}Z' : s;
}

const Uuid _uuid = Uuid();

AiUsageSnapshot _errorSnapshot(
  String accountId,
  String metricKind,
  String message,
) {
  return AiUsageSnapshot(
    id: _uuid.v4(),
    accountId: accountId,
    fetchedAt: _nowUtcIso(),
    status: 'error',
    metricKind: metricKind,
    errorMessage: message,
  );
}

AiUsageSnapshot parseOpenRouterUsage(
  String accountId, {
  Map<String, dynamic>? creditsJson,
  Map<String, dynamic>? keyJson,
  double? monthlyBudgetUsd,
}) {
  final creditsData = creditsJson?['data'] as Map<String, dynamic>?;
  final keyData = keyJson?['data'] as Map<String, dynamic>?;

  if (creditsData == null && keyData == null) {
    throw FormatException(
      'Respons OpenRouter tidak memuat data kredit atau limit.',
    );
  }

  final keyLimit = _valDouble(keyData?['limit']);
  final keyRemaining = _valDouble(keyData?['limit_remaining']);
  final keyUsage = _valDouble(
    keyData?['usage_monthly'] ?? keyData?['usage'] ?? keyData?['usage_daily'],
  );

  double? balanceUsd;
  double? spentUsd;
  double? limitUsd;

  if (creditsData != null) {
    final total = _valDouble(creditsData['total_credits']);
    final used = _valDouble(creditsData['total_usage']);
    if (total != null && used != null) {
      balanceUsd = (total - used) < 0 ? 0.0 : (total - used);
      spentUsd = used < 0 ? 0.0 : used;
      if (monthlyBudgetUsd != null && monthlyBudgetUsd > 0) {
        limitUsd = monthlyBudgetUsd;
      } else if (keyLimit != null && keyLimit > 0) {
        limitUsd = keyLimit;
      } else if (total > 0) {
        limitUsd = total;
      }
    }
  }

  if (balanceUsd == null) {
    if (keyRemaining != null) {
      balanceUsd = keyRemaining < 0 ? 0.0 : keyRemaining;
    }
    if (keyUsage != null) {
      spentUsd = keyUsage < 0 ? 0.0 : keyUsage;
    }
    limitUsd = (monthlyBudgetUsd != null && monthlyBudgetUsd > 0)
        ? monthlyBudgetUsd
        : (keyLimit != null && keyLimit > 0 ? keyLimit : null);
  }

  if (balanceUsd == null && spentUsd == null) {
    throw FormatException(
      'Field kredit OpenRouter tidak ditemukan dalam respons API.',
    );
  }

  final pct = computeRemainingPct(
    balanceUsd: balanceUsd,
    spentUsd: spentUsd,
    limitUsd: limitUsd,
  );

  return AiUsageSnapshot(
    id: _uuid.v4(),
    accountId: accountId,
    fetchedAt: _nowUtcIso(),
    status: 'ok',
    metricKind: 'balance_usd',
    balanceUsd: balanceUsd,
    spentUsd: spentUsd,
    limitUsd: limitUsd,
    remainingPct: pct,
  );
}

AiUsageSnapshot parseDeepSeekUsage(
  String accountId,
  Map<String, dynamic> balanceJson, {
  double? monthlyBudgetUsd,
}) {
  final infos = balanceJson['balance_infos'];
  if (infos is! List || infos.isEmpty) {
    throw FormatException('Respons DeepSeek tidak memuat balance_infos.');
  }

  Map<String, dynamic>? selected;
  for (final item in infos) {
    if (item is Map<String, dynamic>) {
      final cur = (item['currency'] as String?)?.toUpperCase();
      if (cur == 'USD') {
        selected = item;
        break;
      }
      selected ??= item;
    }
  }
  if (selected == null) {
    throw FormatException('Daftar balance DeepSeek kosong.');
  }

  final totalBalance = _valDouble(selected['total_balance']);
  if (totalBalance == null) {
    throw FormatException('Field total_balance DeepSeek tidak valid.');
  }
  final granted = _valDouble(selected['granted_balance']) ?? 0.0;
  final toppedUp = _valDouble(selected['topped_up_balance']) ?? 0.0;

  final bal = totalBalance < 0 ? 0.0 : totalBalance;
  final combined = (granted + toppedUp) > bal ? (granted + toppedUp) : bal;
  final limitUsd = (monthlyBudgetUsd != null && monthlyBudgetUsd > 0)
      ? monthlyBudgetUsd
      : (combined > 0 ? combined : null);

  return AiUsageSnapshot(
    id: _uuid.v4(),
    accountId: accountId,
    fetchedAt: _nowUtcIso(),
    status: 'ok',
    metricKind: 'balance_usd',
    balanceUsd: bal,
    limitUsd: limitUsd,
    remainingPct: computeRemainingPct(
      balanceUsd: bal,
      limitUsd: limitUsd,
    ),
  );
}

AiUsageSnapshot parseOpenAiAdminUsage(
  String accountId,
  Map<String, dynamic> costsJson, {
  Map<String, dynamic>? usageJson,
  double? monthlyBudgetUsd,
  int? tokenQuotaLimit,
}) {
  final buckets = costsJson['data'];
  if (buckets is! List) {
    throw FormatException('Respons OpenAI Costs tidak memuat array data.');
  }

  var spentUsd = 0.0;
  for (final bucket in buckets) {
    if (bucket is Map<String, dynamic>) {
      final results = bucket['results'];
      if (results is List) {
        for (final r in results) {
          if (r is Map<String, dynamic>) {
            final amtObj = r['amount'];
            if (amtObj is Map<String, dynamic>) {
              final v = _valDouble(amtObj['value']);
              if (v != null && v > 0) spentUsd += v;
            }
          }
        }
      }
    }
  }

  int? tokensUsed;
  final usageBuckets = usageJson?['data'];
  if (usageBuckets is List) {
    var totalTok = 0;
    for (final bucket in usageBuckets) {
      if (bucket is Map<String, dynamic>) {
        final results = bucket['results'];
        if (results is List) {
          for (final r in results) {
            if (r is Map<String, dynamic>) {
              final input = _valInt(r['input_tokens']) ?? 0;
              final output = _valInt(r['output_tokens']) ?? 0;
              totalTok += (input > 0 ? input : 0) + (output > 0 ? output : 0);
            }
          }
        }
      }
    }
    tokensUsed = totalTok;
  }

  final limUsd =
      (monthlyBudgetUsd != null && monthlyBudgetUsd > 0) ? monthlyBudgetUsd : null;
  final balUsd =
      limUsd != null ? ((limUsd - spentUsd) < 0 ? 0.0 : (limUsd - spentUsd)) : null;
  final tokLim =
      (tokenQuotaLimit != null && tokenQuotaLimit > 0) ? tokenQuotaLimit : null;
  final tokRem = (tokLim != null && tokensUsed != null)
      ? ((tokLim - tokensUsed) < 0 ? 0 : (tokLim - tokensUsed))
      : null;

  return AiUsageSnapshot(
    id: _uuid.v4(),
    accountId: accountId,
    fetchedAt: _nowUtcIso(),
    status: 'ok',
    metricKind: 'spend_usd',
    balanceUsd: balUsd,
    spentUsd: spentUsd,
    limitUsd: limUsd,
    tokensUsed: tokensUsed,
    tokensRemaining: tokRem,
    tokensLimit: tokLim,
    remainingPct: computeRemainingPct(
      balanceUsd: balUsd,
      spentUsd: spentUsd,
      limitUsd: limUsd,
      tokensRemaining: tokRem,
      tokensLimit: tokLim,
    ),
  );
}

AiUsageSnapshot parseAnthropicAdminUsage(
  String accountId,
  Map<String, dynamic> costJson, {
  Map<String, dynamic>? usageJson,
  double? monthlyBudgetUsd,
  int? tokenQuotaLimit,
}) {
  final buckets = costJson['data'];
  if (buckets is! List) {
    throw FormatException(
      'Respons Anthropic Cost Report tidak memuat array data.',
    );
  }

  var spentUsd = 0.0;
  for (final bucket in buckets) {
    if (bucket is Map<String, dynamic>) {
      final results = bucket['results'];
      if (results is List) {
        for (final r in results) {
          if (r is Map<String, dynamic>) {
            final amt = _valDouble(r['amount']);
            // Anthropic cost_report mengembalikan nominal dalam sen USD.
            if (amt != null && amt > 0) spentUsd += amt / 100.0;
          }
        }
      } else {
        final amt = _valDouble(bucket['amount']);
        if (amt != null && amt > 0) spentUsd += amt / 100.0;
      }
    }
  }

  int? tokensUsed;
  final usageBuckets = usageJson?['data'];
  if (usageBuckets is List) {
    var totalTok = 0;
    for (final bucket in usageBuckets) {
      if (bucket is Map<String, dynamic>) {
        final results = bucket['results'];
        if (results is List) {
          for (final r in results) {
            if (r is Map<String, dynamic>) {
              final uncached = _valInt(r['uncached_input_tokens']) ?? 0;
              final cacheRead = _valInt(r['cache_read_input_tokens']) ?? 0;
              final cc = r['cache_creation'] as Map<String, dynamic>?;
              final cacheCreate = cc != null
                  ? (_valInt(cc['ephemeral_1h_input_tokens']) ?? 0) +
                      (_valInt(cc['ephemeral_5m_input_tokens']) ?? 0)
                  : 0;
              final legacyIn = _valInt(r['input_tokens']) ?? 0;
              final output = _valInt(r['output_tokens']) ?? 0;
              final inputSum = (uncached + cacheRead + cacheCreate) > 0
                  ? (uncached + cacheRead + cacheCreate)
                  : legacyIn;
              totalTok += (inputSum > 0 ? inputSum : 0) + (output > 0 ? output : 0);
            }
          }
        }
      }
    }
    tokensUsed = totalTok;
  }

  final limUsd =
      (monthlyBudgetUsd != null && monthlyBudgetUsd > 0) ? monthlyBudgetUsd : null;
  final balUsd =
      limUsd != null ? ((limUsd - spentUsd) < 0 ? 0.0 : (limUsd - spentUsd)) : null;
  final tokLim =
      (tokenQuotaLimit != null && tokenQuotaLimit > 0) ? tokenQuotaLimit : null;
  final tokRem = (tokLim != null && tokensUsed != null)
      ? ((tokLim - tokensUsed) < 0 ? 0 : (tokLim - tokensUsed))
      : null;

  return AiUsageSnapshot(
    id: _uuid.v4(),
    accountId: accountId,
    fetchedAt: _nowUtcIso(),
    status: 'ok',
    metricKind: 'spend_usd',
    balanceUsd: balUsd,
    spentUsd: spentUsd,
    limitUsd: limUsd,
    tokensUsed: tokensUsed,
    tokensRemaining: tokRem,
    tokensLimit: tokLim,
    remainingPct: computeRemainingPct(
      balanceUsd: balUsd,
      spentUsd: spentUsd,
      limitUsd: limUsd,
      tokensRemaining: tokRem,
      tokensLimit: tokLim,
    ),
  );
}

AiUsageSnapshot parseRateLimitProviderUsage(
  String accountId,
  Map<String, String> headers, {
  int? tokenQuotaLimit,
  bool requestsVerified = true,
}) {
  String? hStr(String name) {
    final lower = name.toLowerCase();
    for (final entry in headers.entries) {
      if (entry.key.toLowerCase() == lower) {
        final v = entry.value.trim();
        return v.isEmpty ? null : v;
      }
    }
    return null;
  }

  int? hInt(String name) {
    final s = hStr(name);
    return s == null ? null : int.tryParse(s);
  }

  final tokRem = hInt('x-ratelimit-remaining-tokens');
  final tokLim = hInt('x-ratelimit-limit-tokens') ??
      ((tokenQuotaLimit != null && tokenQuotaLimit > 0) ? tokenQuotaLimit : null);
  final tokUsed = (tokLim != null && tokRem != null)
      ? ((tokLim - tokRem) < 0 ? 0 : (tokLim - tokRem))
      : null;
  final reqRem = hInt('x-ratelimit-remaining-requests');
  final reqLim = hInt('x-ratelimit-limit-requests');
  final resetAt =
      hStr('x-ratelimit-reset-tokens') ?? hStr('x-ratelimit-reset-requests');

  var pct = computeRemainingPct(
    tokensRemaining: tokRem,
    tokensLimit: tokLim,
  );
  if (pct == null && reqRem != null && reqLim != null && reqLim > 0) {
    pct = (reqRem / reqLim * 100.0).clamp(0.0, 100.0).toDouble();
  }

  return AiUsageSnapshot(
    id: _uuid.v4(),
    accountId: accountId,
    fetchedAt: _nowUtcIso(),
    status: requestsVerified ? 'ok' : 'error',
    metricKind: 'rate_limit_tokens',
    tokensUsed: tokUsed,
    tokensRemaining: tokRem,
    tokensLimit: tokLim,
    requestsRemaining: reqRem,
    requestsLimit: reqLim,
    remainingPct: pct,
    resetAt: resetAt,
    errorMessage: requestsVerified
        ? null
        : 'Terkena rate limit provider (HTTP 429).',
  );
}

class AiTokenService {
  final AiTokenRepository _repo;
  final http.Client _client;
  final bool _ownsClient;

  AiTokenService(this._repo, {http.Client? client})
      : _client = client ?? http.Client(),
        _ownsClient = client == null;

  void dispose() {
    if (_ownsClient) {
      _client.close();
    }
  }

  String _resolveBaseUrl(AiProviderAccount account) {
    final custom = account.baseUrl?.trim();
    if (custom != null && custom.isNotEmpty) {
      return custom.replaceAll(RegExp(r'/+$'), '');
    }
    return account.provider.defaultBaseUrl;
  }

  bool _isHttpsUrl(String url) =>
      url.trim().toLowerCase().startsWith('https://');

  Future<Map<String, dynamic>> _fetchAnthropicPaginated({
    required String url,
    required Map<String, String> headers,
    required String startIso,
    required String endIso,
    required Duration timeout,
  }) async {
    final allData = <dynamic>[];
    String? cursor;
    final seenCursors = <String>{};

    for (var page = 0; page < 12; page++) {
      final params = <String, String>{
        'starting_at': startIso,
        'ending_at': endIso,
        'bucket_width': '1d',
        'limit': '31',
        'page': ?cursor,
      };
      final uri = Uri.parse(url).replace(queryParameters: params);
      final resp = await _client.get(uri, headers: headers).timeout(timeout);
      if (resp.statusCode < 200 || resp.statusCode >= 300) {
        throw FormatException(
          _mapAuthError(AiProviderId.anthropicAdmin, resp.statusCode),
        );
      }
      final json = jsonDecode(resp.body) as Map<String, dynamic>;
      final data = json['data'];
      if (data is List) {
        allData.addAll(data);
      }
      final hasMore = json['has_more'] == true;
      final nextPage = (json['next_page'] as String?)?.trim();
      if (hasMore &&
          nextPage != null &&
          nextPage.isNotEmpty &&
          seenCursors.add(nextPage)) {
        cursor = nextPage;
        continue;
      }
      break;
    }

    return <String, dynamic>{'data': allData};
  }

  String _mapAuthError(AiProviderId provider, int status) {
    if (status == 401 || status == 403) {
      switch (provider) {
        case AiProviderId.openaiAdmin:
          return 'Akses ditolak (401/403). OpenAI Usage/Costs membutuhkan Admin API Key (sk-admin-...).';
        case AiProviderId.anthropicAdmin:
          return 'Akses ditolak (401/403). Anthropic Usage/Cost membutuhkan Admin API Key (sk-ant-admin...).';
        default:
          return 'API Key ditolak atau tidak memiliki izin (HTTP $status).';
      }
    }
    return 'Provider mengembalikan status HTTP $status.';
  }

  (String, String, int, int) _utcMonthBounds() {
    final now = DateTime.now().toUtc();
    final start = DateTime.utc(now.year, now.month, 1);
    String fmt(DateTime d) {
      final s = d.toIso8601String();
      final dot = s.indexOf('.');
      return dot > 0 ? '${s.substring(0, dot)}Z' : s;
    }

    final startTs = start.millisecondsSinceEpoch ~/ 1000;
    final rawEndTs = now.millisecondsSinceEpoch ~/ 1000;
    final endTs = rawEndTs > startTs ? rawEndTs : startTs + 1;
    return (fmt(start), fmt(now), startTs, endTs);
  }

  Map<String, String> _baseHeaders({String? bearer, String? extraAgent}) =>
      <String, String>{
        'User-Agent': extraAgent ?? 'AWAKEN-Android/${AppConstants.appVersion}',
        if (bearer != null) 'Authorization': 'Bearer $bearer',
      };

  Future<AiUsageSnapshot> fetchLiveSnapshot(
    AiProviderAccount account,
    String apiKey,
  ) async {
    final metricKind = switch (account.provider) {
      AiProviderId.openrouter || AiProviderId.deepseek => 'balance_usd',
      AiProviderId.openaiAdmin || AiProviderId.anthropicAdmin => 'spend_usd',
      AiProviderId.groq || AiProviderId.gemini => 'rate_limit_tokens',
    };
    final base = _resolveBaseUrl(account);
    if (base.isEmpty) {
      return _errorSnapshot(account.id, metricKind, 'Base URL provider kosong.');
    }
    if (!_isHttpsUrl(base)) {
      return _errorSnapshot(
        account.id,
        metricKind,
        'Base URL provider wajib menggunakan https://.',
      );
    }

    const timeout = Duration(seconds: 12);

    try {
      switch (account.provider) {
        case AiProviderId.openrouter:
          Map<String, dynamic>? creditsJson;
          String? lastErr;
          final creditsResp = await _client
              .get(
                Uri.parse('$base/credits'),
                headers: _baseHeaders(bearer: apiKey),
              )
              .timeout(timeout);
          if (creditsResp.statusCode >= 200 && creditsResp.statusCode < 300) {
            creditsJson =
                jsonDecode(creditsResp.body) as Map<String, dynamic>?;
          } else if (creditsResp.statusCode == 401 ||
              creditsResp.statusCode == 403) {
            return _errorSnapshot(
              account.id,
              metricKind,
              _mapAuthError(AiProviderId.openrouter, creditsResp.statusCode),
            );
          } else {
            lastErr =
                _mapAuthError(AiProviderId.openrouter, creditsResp.statusCode);
          }

          Map<String, dynamic>? keyJson;
          final keyResp = await _client
              .get(
                Uri.parse('$base/auth/key'),
                headers: _baseHeaders(bearer: apiKey),
              )
              .timeout(timeout);
          if (keyResp.statusCode >= 200 && keyResp.statusCode < 300) {
            keyJson = jsonDecode(keyResp.body) as Map<String, dynamic>?;
          } else if (keyResp.statusCode == 401 || keyResp.statusCode == 403) {
            return _errorSnapshot(
              account.id,
              metricKind,
              _mapAuthError(AiProviderId.openrouter, keyResp.statusCode),
            );
          }

          try {
            return parseOpenRouterUsage(
              account.id,
              creditsJson: creditsJson,
              keyJson: keyJson,
              monthlyBudgetUsd: account.monthlyBudgetUsd,
            );
          } catch (e) {
            return _errorSnapshot(account.id, metricKind, lastErr ?? '$e');
          }

        case AiProviderId.deepseek:
          final resp = await _client
              .get(
                Uri.parse('$base/user/balance'),
                headers: _baseHeaders(bearer: apiKey),
              )
              .timeout(timeout);
          if (resp.statusCode < 200 || resp.statusCode >= 300) {
            return _errorSnapshot(
              account.id,
              metricKind,
              _mapAuthError(AiProviderId.deepseek, resp.statusCode),
            );
          }
          final json = jsonDecode(resp.body) as Map<String, dynamic>;
          return parseDeepSeekUsage(
            account.id,
            json,
            monthlyBudgetUsd: account.monthlyBudgetUsd,
          );

        case AiProviderId.openaiAdmin:
          final (_, _, startTs, endTs) = _utcMonthBounds();
          final headers = _baseHeaders(bearer: apiKey);
          if (account.orgOrProjectId != null) {
            headers['OpenAI-Organization'] = account.orgOrProjectId!;
          }
          final costsUri = Uri.parse('$base/organization/costs').replace(
            queryParameters: <String, String>{
              'start_time': '$startTs',
              'end_time': '$endTs',
              'bucket_width': '1d',
              'limit': '31',
            },
          );
          final costsResp =
              await _client.get(costsUri, headers: headers).timeout(timeout);
          if (costsResp.statusCode < 200 || costsResp.statusCode >= 300) {
            return _errorSnapshot(
              account.id,
              metricKind,
              _mapAuthError(AiProviderId.openaiAdmin, costsResp.statusCode),
            );
          }
          final costsJson = jsonDecode(costsResp.body) as Map<String, dynamic>;

          Map<String, dynamic>? usageJson;
          final usageUri =
              Uri.parse('$base/organization/usage/completions').replace(
            queryParameters: <String, String>{
              'start_time': '$startTs',
              'end_time': '$endTs',
              'bucket_width': '1d',
              'limit': '31',
            },
          );
          try {
            final usageResp =
                await _client.get(usageUri, headers: headers).timeout(timeout);
            if (usageResp.statusCode >= 200 && usageResp.statusCode < 300) {
              usageJson = jsonDecode(usageResp.body) as Map<String, dynamic>;
            }
          } catch (_) {}

          return parseOpenAiAdminUsage(
            account.id,
            costsJson,
            usageJson: usageJson,
            monthlyBudgetUsd: account.monthlyBudgetUsd,
            tokenQuotaLimit: account.tokenQuotaLimit,
          );

        case AiProviderId.anthropicAdmin:
          final (startIso, endIso, _, _) = _utcMonthBounds();
          final headers = <String, String>{
            ..._baseHeaders(),
            'x-api-key': apiKey,
            'anthropic-version': '2023-06-01',
          };
          final costJson = await _fetchAnthropicPaginated(
            url: '$base/organizations/cost_report',
            headers: headers,
            startIso: startIso,
            endIso: endIso,
            timeout: timeout,
          );

          Map<String, dynamic>? usageJson;
          try {
            usageJson = await _fetchAnthropicPaginated(
              url: '$base/organizations/usage_report/messages',
              headers: headers,
              startIso: startIso,
              endIso: endIso,
              timeout: timeout,
            );
          } catch (_) {}

          return parseAnthropicAdminUsage(
            account.id,
            costJson,
            usageJson: usageJson,
            monthlyBudgetUsd: account.monthlyBudgetUsd,
            tokenQuotaLimit: account.tokenQuotaLimit,
          );

        case AiProviderId.groq:
          final resp = await _client
              .get(
                Uri.parse('$base/models'),
                headers: _baseHeaders(bearer: apiKey),
              )
              .timeout(timeout);
          if (resp.statusCode >= 200 && resp.statusCode < 300) {
            return parseRateLimitProviderUsage(
              account.id,
              resp.headers,
              tokenQuotaLimit: account.tokenQuotaLimit,
              requestsVerified: true,
            );
          }
          if (resp.statusCode == 429) {
            return parseRateLimitProviderUsage(
              account.id,
              resp.headers,
              tokenQuotaLimit: account.tokenQuotaLimit,
              requestsVerified: false,
            );
          }
          return _errorSnapshot(
            account.id,
            metricKind,
            _mapAuthError(AiProviderId.groq, resp.statusCode),
          );

        case AiProviderId.gemini:
          final resp = await _client
              .get(
                Uri.parse('$base/models'),
                headers: <String, String>{
                  ..._baseHeaders(),
                  'x-goog-api-key': apiKey,
                },
              )
              .timeout(timeout);
          if (resp.statusCode >= 200 && resp.statusCode < 300) {
            return parseRateLimitProviderUsage(
              account.id,
              resp.headers,
              tokenQuotaLimit: account.tokenQuotaLimit,
              requestsVerified: true,
            );
          }
          if (resp.statusCode == 429) {
            return parseRateLimitProviderUsage(
              account.id,
              resp.headers,
              tokenQuotaLimit: account.tokenQuotaLimit,
              requestsVerified: false,
            );
          }
          return _errorSnapshot(
            account.id,
            metricKind,
            _mapAuthError(AiProviderId.gemini, resp.statusCode),
          );
      }
    } on FormatException catch (e) {
      return _errorSnapshot(account.id, metricKind, e.message);
    } catch (_) {
      return _errorSnapshot(
        account.id,
        metricKind,
        'Gagal terhubung ke ${account.provider.displayName}. Periksa koneksi internet Anda.',
      );
    }
  }

  Future<AiUsageSnapshot> testConnection(AiProviderAccountInput input) async {
    var rawKey = input.apiKey?.trim() ?? '';
    if (rawKey.isEmpty && input.id != null && input.id!.trim().isNotEmpty) {
      rawKey = (await _repo.readApiKey(input.id!.trim()))?.trim() ?? '';
    }
    if (rawKey.isEmpty) {
      throw StateError('API Key belum diisi atau tidak ditemukan di vault.');
    }

    final probe = AiProviderAccount(
      id: input.id ?? 'probe',
      provider: input.provider,
      label: input.label.trim().isEmpty
          ? input.provider.displayName
          : input.label.trim(),
      baseUrl: input.baseUrl,
      orgOrProjectId: input.orgOrProjectId,
      monthlyBudgetUsd: input.monthlyBudgetUsd,
      tokenQuotaLimit: input.tokenQuotaLimit,
      alertThresholdPct: input.alertThresholdPct ?? 20.0,
      refreshIntervalSec: input.refreshIntervalSec ?? 300,
      enabled: input.enabled ?? true,
      apiKeyMasked: '',
      createdAt: '',
      updatedAt: '',
    );
    return fetchLiveSnapshot(probe, rawKey);
  }

  Future<AiProviderAccount> saveAndRefreshAccount(
    AiProviderAccountInput input,
  ) async {
    final saved = await _repo.upsertAccount(input);
    if (saved.enabled) {
      await refreshAccount(saved.id);
    }
    return saved;
  }

  Future<AiUsageSnapshot> refreshAccount(String accountId) async {
    final account = await _repo.getAccount(accountId);
    if (account == null) {
      throw StateError('Akun AI tidak ditemukan.');
    }
    final apiKey = await _repo.readApiKey(account.id);
    final metricKind = switch (account.provider) {
      AiProviderId.openrouter || AiProviderId.deepseek => 'balance_usd',
      AiProviderId.openaiAdmin || AiProviderId.anthropicAdmin => 'spend_usd',
      AiProviderId.groq || AiProviderId.gemini => 'rate_limit_tokens',
    };

    final snap = (apiKey != null && apiKey.trim().isNotEmpty)
        ? await fetchLiveSnapshot(account, apiKey.trim())
        : _errorSnapshot(
            account.id,
            metricKind,
            'API Key tidak ditemukan di Android Keystore / Vault lokal.',
          );

    await _repo.insertSnapshot(snap);
    return snap;
  }

  Future<int> refreshAllEnabled() async {
    final list = await _repo.getAccounts();
    var count = 0;
    for (final item in list) {
      if (item.account.enabled) {
        await refreshAccount(item.account.id);
        count += 1;
      }
    }
    return count;
  }
}
