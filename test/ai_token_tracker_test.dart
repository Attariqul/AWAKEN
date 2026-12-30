import 'dart:convert';

import 'package:awaken/core/crypto/secret_store.dart';
import 'package:awaken/core/database/app_database.dart';
import 'package:awaken/core/providers/app_providers.dart';
import 'package:awaken/core/theme/awaken_theme.dart';
import 'package:awaken/data/models/ai_token_models.dart';
import 'package:awaken/data/repositories/ai_token_repository.dart';
import 'package:awaken/domain/services/ai_token_service.dart';
import 'package:awaken/features/ai_tokens/ai_tokens_screen.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

void main() {
  test('parser 6 provider AI, maskApiKey, dan low-quota guard bekerja akurat', () {
    expect(maskApiKey(''), '');
    expect(maskApiKey('shortkey'), '••••••••');
    expect(maskApiKey('sk-or-v1-secret9876543210'), 'sk-o••••3210');

    final orSnap = parseOpenRouterUsage(
      'acc-or',
      creditsJson: <String, dynamic>{
        'data': <String, dynamic>{
          'total_credits': 20.0,
          'total_usage': 17.0,
        },
      },
    );
    expect(orSnap.balanceUsd, closeTo(3.0, 1e-6));
    expect(orSnap.remainingPct, closeTo(15.0, 1e-6));

    final dsSnap = parseDeepSeekUsage(
      'acc-ds',
      <String, dynamic>{
        'is_available': true,
        'balance_infos': <Map<String, dynamic>>[
          <String, dynamic>{
            'currency': 'USD',
            'total_balance': '12.50',
            'granted_balance': '5.00',
            'topped_up_balance': '10.00',
          },
        ],
      },
      monthlyBudgetUsd: 25.0,
    );
    expect(dsSnap.balanceUsd, closeTo(12.5, 1e-6));
    expect(dsSnap.remainingPct, closeTo(50.0, 1e-6));

    final oaiSnap = parseOpenAiAdminUsage(
      'acc-oai',
      <String, dynamic>{
        'data': <Map<String, dynamic>>[
          <String, dynamic>{
            'results': <Map<String, dynamic>>[
              <String, dynamic>{
                'amount': <String, dynamic>{'value': 4.25, 'currency': 'usd'},
              },
            ],
          },
        ],
      },
      usageJson: <String, dynamic>{
        'data': <Map<String, dynamic>>[
          <String, dynamic>{
            'results': <Map<String, dynamic>>[
              <String, dynamic>{'input_tokens': 12000, 'output_tokens': 3000},
            ],
          },
        ],
      },
      monthlyBudgetUsd: 20.0,
    );
    expect(oaiSnap.spentUsd, closeTo(4.25, 1e-6));
    expect(oaiSnap.tokensUsed, 15000);
    expect(oaiSnap.remainingPct, closeTo(78.75, 1e-6));

    final antSnap = parseAnthropicAdminUsage(
      'acc-ant',
      <String, dynamic>{
        'data': <Map<String, dynamic>>[
          <String, dynamic>{
            'results': <Map<String, dynamic>>[
              <String, dynamic>{'amount': '600.00', 'currency': 'USD'},
            ],
          },
        ],
      },
      usageJson: <String, dynamic>{
        'data': <Map<String, dynamic>>[
          <String, dynamic>{
            'results': <Map<String, dynamic>>[
              <String, dynamic>{
                'uncached_input_tokens': 5000,
                'output_tokens': 1500,
              },
            ],
          },
        ],
      },
      monthlyBudgetUsd: 30.0,
    );
    expect(antSnap.spentUsd, closeTo(6.0, 1e-6));
    expect(antSnap.tokensUsed, 6500);
    expect(antSnap.remainingPct, closeTo(80.0, 1e-6));

    final rlSnap = parseRateLimitProviderUsage(
      'acc-groq',
      <String, String>{
        'X-RateLimit-Remaining-Tokens': '15000',
        'X-RateLimit-Limit-Tokens': '100000',
        'X-RateLimit-Remaining-Requests': '28',
        'X-RateLimit-Limit-Requests': '30',
        'X-RateLimit-Reset-Tokens': '12s',
      },
    );
    expect(rlSnap.tokensRemaining, 15000);
    expect(rlSnap.tokensUsed, 85000);
    expect(rlSnap.remainingPct, closeTo(15.0, 1e-6));

    const acc = AiProviderAccount(
      id: 'acc-or',
      provider: AiProviderId.openrouter,
      label: 'OpenRouter',
      alertThresholdPct: 20.0,
      refreshIntervalSec: 300,
      enabled: true,
      apiKeyMasked: 'sk-o••••3210',
      createdAt: '',
      updatedAt: '',
    );
    expect(shouldTriggerLowQuotaAlert(acc, orSnap, '2026-12-09'), isTrue);

    const alreadyAlerted = AiProviderAccount(
      id: 'acc-or',
      provider: AiProviderId.openrouter,
      label: 'OpenRouter',
      alertThresholdPct: 20.0,
      refreshIntervalSec: 300,
      enabled: true,
      apiKeyMasked: 'sk-o••••3210',
      lastAlertedDate: '2026-12-09',
      createdAt: '',
      updatedAt: '',
    );
    expect(
      shouldTriggerLowQuotaAlert(alreadyAlerted, orSnap, '2026-12-09'),
      isFalse,
    );
  });

  test('AiTokenRepository simpan key di vault, simpan snapshot lokal, & tidak masuk syncTables', () async {
    expect(AppDatabase.syncTables.contains('ai_provider_accounts'), isFalse);
    expect(AppDatabase.syncTables.contains('ai_usage_snapshots'), isFalse);

    final db = await AppDatabase.openInMemory(
      deviceId: 'android-ai-test',
      deviceName: 'Pixel Test',
      platform: 'android',
    );
    addTearDown(db.close);

    final store = InMemorySecretStore();
    final repo = AiTokenRepository(db, store);

    final saved = await repo.upsertAccount(
      const AiProviderAccountInput(
        id: 'acc-test-1',
        provider: AiProviderId.deepseek,
        label: 'DeepSeek Pribadi',
        apiKey: 'sk-deepseek-1234567890abcd',
        monthlyBudgetUsd: 20.0,
        alertThresholdPct: 20.0,
        refreshIntervalSec: 300,
        enabled: true,
      ),
    );
    expect(saved.apiKeyMasked, 'sk-d••••abcd');
    expect(
      await store.readNamedSecret(AiTokenRepository.secretKeyForAccount(saved.id)),
      'sk-deepseek-1234567890abcd',
    );

    final edited = await repo.upsertAccount(
      const AiProviderAccountInput(
        id: 'acc-test-1',
        provider: AiProviderId.deepseek,
        label: 'DeepSeek Renamed',
        monthlyBudgetUsd: 25.0,
      ),
    );
    expect(edited.label, 'DeepSeek Renamed');
    expect(edited.apiKeyMasked, 'sk-d••••abcd');

    for (var i = 0; i < 95; i++) {
      await repo.insertSnapshot(
        AiUsageSnapshot(
          id: 'snap-$i',
          accountId: saved.id,
          fetchedAt: '2026-12-09T10:${i.toString().padLeft(2, '0')}:00Z',
          status: 'ok',
          metricKind: 'balance_usd',
          balanceUsd: 10.0 + i * 0.1,
          remainingPct: 50.0,
        ),
      );
    }

    final list = await repo.getAccounts();
    expect(list.length, 1);
    expect(list.first.latest?.id, 'snap-94');

    // P0 #4 regression: editing an account AFTER snapshots exist must NOT trigger ON DELETE CASCADE wipe!
    await repo.upsertAccount(
      const AiProviderAccountInput(
        id: 'acc-test-1',
        provider: AiProviderId.deepseek,
        label: 'DeepSeek Edited After Snapshots',
        monthlyBudgetUsd: 50.0,
      ),
    );
    final countAfterEdit = await db.db.rawQuery(
      'SELECT COUNT(*) AS c FROM ai_usage_snapshots WHERE account_id = ?',
      <Object?>[saved.id],
    );
    expect((countAfterEdit.first['c'] as num).toInt(), 90);

    final countRows = await db.db.rawQuery(
      'SELECT COUNT(*) AS c FROM ai_usage_snapshots WHERE account_id = ?',
      <Object?>[saved.id],
    );
    expect((countRows.first['c'] as num).toInt(), 90);

    await repo.deleteAccount(saved.id);
    expect(await repo.getAccounts(), isEmpty);
    expect(
      await store.readNamedSecret(AiTokenRepository.secretKeyForAccount(saved.id)),
      isNull,
    );
  });

  testWidgets('AiTokensScreen tampil responsif di layar mobile 390x844 tanpa overflow', (
    WidgetTester tester,
  ) async {
    tester.view.physicalSize = const Size(390, 844);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);

    late AppDatabase db;
    final store = InMemorySecretStore();
    await tester.runAsync(() async {
      db = await AppDatabase.openInMemory(
        deviceId: 'android-ui-ai',
        deviceName: 'Android UI',
        platform: 'android',
      );
      final repo = AiTokenRepository(db, store);
      await repo.upsertAccount(
        const AiProviderAccountInput(
          id: 'ui-acc-1',
          provider: AiProviderId.openrouter,
          label: 'OpenRouter Utama',
          apiKey: 'sk-or-v1-mobiletest9988',
          monthlyBudgetUsd: 20.0,
        ),
      );
      await repo.insertSnapshot(
        const AiUsageSnapshot(
          id: 'ui-snap-1',
          accountId: 'ui-acc-1',
          fetchedAt: '2026-12-09T11:30:00Z',
          status: 'ok',
          metricKind: 'balance_usd',
          balanceUsd: 14.5,
          spentUsd: 5.5,
          limitUsd: 20.0,
          remainingPct: 72.5,
        ),
      );
    });

    await tester.pumpWidget(
      ProviderScope(
        overrides: <Override>[
          appDatabaseProvider.overrideWithValue(db),
          secretStoreProvider.overrideWithValue(store),
        ],
        child: MaterialApp(
          theme: AwakenTheme.build(Brightness.dark),
          home: const AiTokensScreen(),
        ),
      ),
    );

    for (var i = 0; i < 6; i++) {
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 50)),
      );
      await tester.pump(const Duration(milliseconds: 100));
    }

    expect(find.text('AI Token & Kuota Online'), findsOneWidget);
    expect(find.text('OpenRouter Utama'), findsWidgets);
    expect(find.text('72.5%'), findsOneWidget);
    expect(tester.takeException(), isNull);

    await tester.pumpWidget(const SizedBox.shrink());
    for (var i = 0; i < 2; i++) {
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 40)),
      );
      await tester.pump(const Duration(milliseconds: 80));
    }
    await tester.runAsync(() => db.close());
  });

  test('v3.2.2 AiTokenService sends Gemini x-goog-api-key header, rejects http://, and paginates Anthropic cents', () async {
    final db = await AppDatabase.openInMemory(deviceId: 'ai-mock-1', platform: 'android');
    addTearDown(db.close);
    final store = InMemorySecretStore();
    final repo = AiTokenRepository(db, store);

    final seenUris = <Uri>[];
    final seenHeaders = <Map<String, String>>[];
    var antPage = 0;

    final client = MockClient((http.Request req) async {
      seenUris.add(req.url);
      seenHeaders.add(req.headers);
      if (req.url.host.contains('generativelanguage')) {
        return http.Response('{"models":[]}', 200);
      }
      if (req.url.path.endsWith('/cost_report')) {
        antPage += 1;
        if (antPage == 1) {
          return http.Response(
            jsonEncode(<String, dynamic>{
              'data': <Map<String, dynamic>>[
                <String, dynamic>{
                  'results': <Map<String, dynamic>>[
                    <String, dynamic>{'amount': '250'},
                  ],
                },
              ],
              'has_more': true,
              'next_page': 'cursor-2',
            }),
            200,
          );
        }
        return http.Response(
          jsonEncode(<String, dynamic>{
            'data': <Map<String, dynamic>>[
              <String, dynamic>{
                'results': <Map<String, dynamic>>[
                  <String, dynamic>{'amount': '350'},
                ],
              },
            ],
            'has_more': false,
          }),
          200,
        );
      }
      if (req.url.path.endsWith('/usage_report/messages')) {
        return http.Response('{"data":[]}', 200);
      }
      return http.Response('error', 500);
    });

    final service = AiTokenService(repo, client: client);
    addTearDown(service.dispose);

    // P0 #3: Gemini must NOT leak key in query string
    final gemAcc = await repo.upsertAccount(
      const AiProviderAccountInput(
        id: 'gem-1',
        provider: AiProviderId.gemini,
        label: 'Gemini Test',
        apiKey: 'AIzaSySecretKey123456',
      ),
    );
    final gemSnap = await service.fetchLiveSnapshot(gemAcc, 'AIzaSySecretKey123456');
    expect(gemSnap.status, 'ok');
    expect(seenUris.first.queryParameters.containsKey('key'), isFalse);
    expect(seenHeaders.first['x-goog-api-key'], 'AIzaSySecretKey123456');

    // P0 #11: Anthropic cents + next_page pagination + limit=31
    final antAcc = await repo.upsertAccount(
      const AiProviderAccountInput(
        id: 'ant-1',
        provider: AiProviderId.anthropicAdmin,
        label: 'Anthropic Test',
        apiKey: 'sk-ant-admin-1234567890',
        monthlyBudgetUsd: 20.0,
      ),
    );
    final antSnap = await service.fetchLiveSnapshot(antAcc, 'sk-ant-admin-1234567890');
    expect(antSnap.status, 'ok');
    expect(antSnap.spentUsd, closeTo(6.0, 1e-6));
    expect(seenUris.where((u) => u.path.endsWith('/cost_report')).first.queryParameters['limit'], '31');

    // P1 #17: http:// baseUrl rejected
    expect(
      () => repo.upsertAccount(
        const AiProviderAccountInput(
          id: 'bad-http',
          provider: AiProviderId.deepseek,
          label: 'Insecure',
          apiKey: 'sk-1234567890',
          baseUrl: 'http://insecure.example.com',
        ),
      ),
      throwsArgumentError,
    );

    // P0 #3: thrown exception containing Gemini API key URL must NOT leak AIza into errorMessage
    final throwingClient = MockClient((http.Request req) async {
      throw http.ClientException(
        'Connection failed for https://generativelanguage.googleapis.com/v1beta/models?key=AIzaSecretLeak999',
        req.url,
      );
    });
    final leakService = AiTokenService(repo, client: throwingClient);
    addTearDown(leakService.dispose);
    final errSnap = await leakService.fetchLiveSnapshot(gemAcc, 'AIzaSecretLeak999');
    expect(errSnap.status, 'error');
    expect(errSnap.errorMessage ?? '', isNot(contains('AIza')));
    expect(errSnap.errorMessage ?? '', isNot(contains('key=')));
  });
}
