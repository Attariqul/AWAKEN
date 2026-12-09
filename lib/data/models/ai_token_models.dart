enum AiProviderId {
  openrouter(
    wireValue: 'openrouter',
    displayName: 'OpenRouter',
    badge: 'Saldo Kredit USD',
    defaultBaseUrl: 'https://openrouter.ai/api/v1',
    keyHint: 'sk-or-v1-...',
    note: 'Membaca sisa kredit & pemakaian langsung dari endpoint /credits dan /auth/key.',
    supportsOrg: false,
  ),
  deepseek(
    wireValue: 'deepseek',
    displayName: 'DeepSeek',
    badge: 'Saldo Kredit USD',
    defaultBaseUrl: 'https://api.deepseek.com',
    keyHint: 'sk-...',
    note: 'Membaca total_balance, granted_balance, dan topped_up_balance dari /user/balance.',
    supportsOrg: false,
  ),
  openaiAdmin(
    wireValue: 'openai_admin',
    displayName: 'OpenAI Admin',
    badge: 'Spend & Token Bulanan',
    defaultBaseUrl: 'https://api.openai.com/v1',
    keyHint: 'sk-admin-...',
    note: 'Wajib memakai Admin API Key (sk-admin-...) untuk endpoint /organization/costs & usage.',
    supportsOrg: true,
  ),
  anthropicAdmin(
    wireValue: 'anthropic_admin',
    displayName: 'Anthropic Admin',
    badge: 'Spend & Token Bulanan',
    defaultBaseUrl: 'https://api.anthropic.com/v1',
    keyHint: 'sk-ant-admin...',
    note: 'Wajib memakai Admin API Key (sk-ant-admin...) untuk cost_report & usage_report.',
    supportsOrg: false,
  ),
  groq(
    wireValue: 'groq',
    displayName: 'Groq',
    badge: 'Rate Limit Token',
    defaultBaseUrl: 'https://api.groq.com/openai/v1',
    keyHint: 'gsk_...',
    note: 'Memeriksa sisa token/request real-time dari header x-ratelimit-* tanpa membakar token.',
    supportsOrg: false,
  ),
  gemini(
    wireValue: 'gemini',
    displayName: 'Gemini API',
    badge: 'Koneksi & Kuota',
    defaultBaseUrl: 'https://generativelanguage.googleapis.com/v1beta',
    keyHint: 'AIza...',
    note: 'Memvalidasi key & membaca header rate limit bila tersedia; isi Kuota Token/Budget untuk tracking.',
    supportsOrg: false,
  );

  final String wireValue;
  final String displayName;
  final String badge;
  final String defaultBaseUrl;
  final String keyHint;
  final String note;
  final bool supportsOrg;

  const AiProviderId({
    required this.wireValue,
    required this.displayName,
    required this.badge,
    required this.defaultBaseUrl,
    required this.keyHint,
    required this.note,
    required this.supportsOrg,
  });

  static AiProviderId fromWire(String raw) {
    final normalized = raw.trim().toLowerCase();
    for (final p in AiProviderId.values) {
      if (p.wireValue == normalized) return p;
    }
    throw ArgumentError('Provider AI tidak didukung: $raw');
  }
}

class AiProviderAccount {
  final String id;
  final AiProviderId provider;
  final String label;
  final String? baseUrl;
  final String? orgOrProjectId;
  final double? monthlyBudgetUsd;
  final int? tokenQuotaLimit;
  final double alertThresholdPct;
  final int refreshIntervalSec;
  final bool enabled;
  final String apiKeyMasked;
  final String? lastAlertedDate;
  final String createdAt;
  final String updatedAt;

  const AiProviderAccount({
    required this.id,
    required this.provider,
    required this.label,
    this.baseUrl,
    this.orgOrProjectId,
    this.monthlyBudgetUsd,
    this.tokenQuotaLimit,
    required this.alertThresholdPct,
    required this.refreshIntervalSec,
    required this.enabled,
    required this.apiKeyMasked,
    this.lastAlertedDate,
    required this.createdAt,
    required this.updatedAt,
  });

  factory AiProviderAccount.fromMap(Map<String, Object?> map) {
    return AiProviderAccount(
      id: map['id']! as String,
      provider: AiProviderId.fromWire(map['provider']! as String),
      label: map['label']! as String,
      baseUrl: map['base_url'] as String?,
      orgOrProjectId: map['org_or_project_id'] as String?,
      monthlyBudgetUsd: (map['monthly_budget_usd'] as num?)?.toDouble(),
      tokenQuotaLimit: (map['token_quota_limit'] as num?)?.toInt(),
      alertThresholdPct:
          ((map['alert_threshold_pct'] as num?) ?? 20.0).toDouble(),
      refreshIntervalSec:
          ((map['refresh_interval_sec'] as num?) ?? 300).toInt(),
      enabled: ((map['enabled'] as num?) ?? 1) != 0,
      apiKeyMasked: (map['api_key_masked'] as String?) ?? '',
      lastAlertedDate: map['last_alerted_date'] as String?,
      createdAt: map['created_at']! as String,
      updatedAt: map['updated_at']! as String,
    );
  }

  Map<String, Object?> toMap() => <String, Object?>{
        'id': id,
        'provider': provider.wireValue,
        'label': label,
        'base_url': baseUrl,
        'org_or_project_id': orgOrProjectId,
        'monthly_budget_usd': monthlyBudgetUsd,
        'token_quota_limit': tokenQuotaLimit,
        'alert_threshold_pct': alertThresholdPct,
        'refresh_interval_sec': refreshIntervalSec,
        'enabled': enabled ? 1 : 0,
        'api_key_masked': apiKeyMasked,
        'last_alerted_date': lastAlertedDate,
        'created_at': createdAt,
        'updated_at': updatedAt,
      };
}

class AiProviderAccountInput {
  final String? id;
  final AiProviderId provider;
  final String label;
  final String? apiKey;
  final String? baseUrl;
  final String? orgOrProjectId;
  final double? monthlyBudgetUsd;
  final int? tokenQuotaLimit;
  final double? alertThresholdPct;
  final int? refreshIntervalSec;
  final bool? enabled;

  const AiProviderAccountInput({
    this.id,
    required this.provider,
    required this.label,
    this.apiKey,
    this.baseUrl,
    this.orgOrProjectId,
    this.monthlyBudgetUsd,
    this.tokenQuotaLimit,
    this.alertThresholdPct,
    this.refreshIntervalSec,
    this.enabled,
  });
}

class AiUsageSnapshot {
  final String id;
  final String accountId;
  final String fetchedAt;
  final String status; // 'ok' | 'error' | 'unconfigured'
  final String metricKind; // 'balance_usd' | 'spend_usd' | 'rate_limit_tokens'
  final double? balanceUsd;
  final double? spentUsd;
  final double? limitUsd;
  final int? tokensUsed;
  final int? tokensRemaining;
  final int? tokensLimit;
  final int? requestsRemaining;
  final int? requestsLimit;
  final double? remainingPct;
  final String? resetAt;
  final String? errorMessage;

  const AiUsageSnapshot({
    required this.id,
    required this.accountId,
    required this.fetchedAt,
    required this.status,
    required this.metricKind,
    this.balanceUsd,
    this.spentUsd,
    this.limitUsd,
    this.tokensUsed,
    this.tokensRemaining,
    this.tokensLimit,
    this.requestsRemaining,
    this.requestsLimit,
    this.remainingPct,
    this.resetAt,
    this.errorMessage,
  });

  factory AiUsageSnapshot.fromMap(Map<String, Object?> map) {
    return AiUsageSnapshot(
      id: map['id']! as String,
      accountId: map['account_id']! as String,
      fetchedAt: map['fetched_at']! as String,
      status: map['status']! as String,
      metricKind: map['metric_kind']! as String,
      balanceUsd: (map['balance_usd'] as num?)?.toDouble(),
      spentUsd: (map['spent_usd'] as num?)?.toDouble(),
      limitUsd: (map['limit_usd'] as num?)?.toDouble(),
      tokensUsed: (map['tokens_used'] as num?)?.toInt(),
      tokensRemaining: (map['tokens_remaining'] as num?)?.toInt(),
      tokensLimit: (map['tokens_limit'] as num?)?.toInt(),
      requestsRemaining: (map['requests_remaining'] as num?)?.toInt(),
      requestsLimit: (map['requests_limit'] as num?)?.toInt(),
      remainingPct: (map['remaining_pct'] as num?)?.toDouble(),
      resetAt: map['reset_at'] as String?,
      errorMessage: map['error_message'] as String?,
    );
  }

  Map<String, Object?> toMap() => <String, Object?>{
        'id': id,
        'account_id': accountId,
        'fetched_at': fetchedAt,
        'status': status,
        'metric_kind': metricKind,
        'balance_usd': balanceUsd,
        'spent_usd': spentUsd,
        'limit_usd': limitUsd,
        'tokens_used': tokensUsed,
        'tokens_remaining': tokensRemaining,
        'tokens_limit': tokensLimit,
        'requests_remaining': requestsRemaining,
        'requests_limit': requestsLimit,
        'remaining_pct': remainingPct,
        'reset_at': resetAt,
        'error_message': errorMessage,
      };
}

class AiAccountWithLatest {
  final AiProviderAccount account;
  final AiUsageSnapshot? latest;

  const AiAccountWithLatest({
    required this.account,
    this.latest,
  });
}
