import 'package:awaken/core/database/app_database.dart';
import 'package:awaken/core/providers/app_providers.dart';
import 'package:awaken/core/theme/awaken_theme.dart';
import 'package:awaken/core/widgets/awaken_ui.dart';
import 'package:awaken/data/models/ai_token_models.dart';
import 'package:awaken/data/models/screen_time_models.dart';
import 'package:awaken/features/ai_tokens/ai_tokens_screen.dart';
import 'package:awaken/features/dashboard/screen_time_chart_card.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('AwakenTokens dark & light text/accent pairs pass WCAG AA (>= 4.5:1)', () {
    final dark = AwakenTokens.dark;
    for (final bg in <Color>[
      dark.canvas,
      dark.surface,
      dark.surfaceSubtle,
      dark.surfaceElevated,
    ]) {
      expect(AwakenTheme.contrastRatio(dark.textPrimary, bg), greaterThanOrEqualTo(4.5));
      expect(AwakenTheme.contrastRatio(dark.textSecondary, bg), greaterThanOrEqualTo(4.5));
      expect(AwakenTheme.contrastRatio(dark.textMuted, bg), greaterThanOrEqualTo(4.5));
      expect(AwakenTheme.contrastRatio(dark.accent, bg), greaterThanOrEqualTo(4.5));
      expect(AwakenTheme.contrastRatio(dark.warning, bg), greaterThanOrEqualTo(4.5));
      expect(AwakenTheme.contrastRatio(dark.danger, bg), greaterThanOrEqualTo(4.5));
    }
    expect(AwakenTheme.contrastRatio(dark.onPrimary, dark.primary), greaterThanOrEqualTo(4.5));
    expect(AwakenTheme.contrastRatio(dark.accent, dark.accentSoft), greaterThanOrEqualTo(4.5));
    expect(AwakenTheme.contrastRatio(dark.warning, dark.warningSoft), greaterThanOrEqualTo(4.5));
    expect(AwakenTheme.contrastRatio(dark.danger, dark.dangerSoft), greaterThanOrEqualTo(4.5));

    final light = AwakenTokens.light;
    for (final bg in <Color>[
      light.canvas,
      light.surface,
      light.surfaceSubtle,
      light.surfaceElevated,
    ]) {
      expect(AwakenTheme.contrastRatio(light.textPrimary, bg), greaterThanOrEqualTo(4.5));
      expect(AwakenTheme.contrastRatio(light.textSecondary, bg), greaterThanOrEqualTo(4.5));
      expect(AwakenTheme.contrastRatio(light.textMuted, bg), greaterThanOrEqualTo(4.5));
      expect(AwakenTheme.contrastRatio(light.accent, bg), greaterThanOrEqualTo(4.5));
      expect(AwakenTheme.contrastRatio(light.warning, bg), greaterThanOrEqualTo(4.5));
      expect(AwakenTheme.contrastRatio(light.danger, bg), greaterThanOrEqualTo(4.5));
    }
    expect(AwakenTheme.contrastRatio(light.onPrimary, light.primary), greaterThanOrEqualTo(4.5));
    expect(AwakenTheme.contrastRatio(light.accent, light.accentSoft), greaterThanOrEqualTo(4.5));
    expect(AwakenTheme.contrastRatio(light.warning, light.warningSoft), greaterThanOrEqualTo(4.5));
    expect(AwakenTheme.contrastRatio(light.danger, light.dangerSoft), greaterThanOrEqualTo(4.5));
    expect(AwakenTheme.contrastRatio(Colors.white, light.danger), greaterThanOrEqualTo(4.5));
  });

  test('aiProviderAccentColor passes WCAG AA (>= 4.5:1) on dark & light surfaces', () {
    for (final provider in AiProviderId.values) {
      final darkColor = aiProviderAccentColor(provider, isDark: true);
      expect(
        AwakenTheme.contrastRatio(darkColor, AwakenTokens.dark.surface),
        greaterThanOrEqualTo(4.5),
        reason: 'dark surface failed for $provider',
      );
      expect(
        AwakenTheme.contrastRatio(darkColor, AwakenTokens.dark.surfaceElevated),
        greaterThanOrEqualTo(4.5),
        reason: 'dark surfaceElevated failed for $provider',
      );

      final lightColor = aiProviderAccentColor(provider, isDark: false);
      expect(
        AwakenTheme.contrastRatio(lightColor, AwakenTokens.light.surface),
        greaterThanOrEqualTo(4.5),
        reason: 'light surface failed for $provider',
      );
      expect(
        AwakenTheme.contrastRatio(lightColor, AwakenTokens.light.surfaceElevated),
        greaterThanOrEqualTo(4.5),
        reason: 'light surfaceElevated failed for $provider',
      );
    }
  });

  test('ThemeModeNotifier persists light/dark mode to AppDatabase and restores it', () async {
    final db = await AppDatabase.openInMemory(
      deviceId: 'test-theme-device',
      deviceName: 'Test Theme',
      platform: 'windows',
    );
    addTearDown(db.close);

    final container1 = ProviderContainer(
      overrides: <Override>[appDatabaseProvider.overrideWithValue(db)],
    );
    addTearDown(container1.dispose);

    expect(container1.read(themeModeProvider), ThemeMode.dark);
    await container1.read(themeModeProvider.notifier).setMode(ThemeMode.light);
    expect(container1.read(themeModeProvider), ThemeMode.light);
    expect(await db.getMeta('theme_mode'), 'light');

    final container2 = ProviderContainer(
      overrides: <Override>[appDatabaseProvider.overrideWithValue(db)],
    );
    addTearDown(container2.dispose);
    // Allow async _load() microtask/IO to complete
    container2.read(themeModeProvider);
    await Future<void>.delayed(const Duration(milliseconds: 80));
    expect(container2.read(themeModeProvider), ThemeMode.light);

    await container2.read(themeModeProvider.notifier).toggle();
    expect(container2.read(themeModeProvider), ThemeMode.dark);
    expect(await db.getMeta('theme_mode'), 'dark');
  });

  testWidgets('Light-mode mobile (360x800) renders AwakenMark(showTile: false) & ScreenTimeChartCard cleanly', (tester) async {
    tester.view.physicalSize = const Size(360, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);

    final semantics = tester.ensureSemantics();
    try {
      const summary = ScreenTimeSummary(
        points: <ScreenTimePoint>[
          ScreenTimePoint(
            dateYmd: '2026-12-27',
            shortLabel: '27',
            fullLabel: '27 Des',
            activeSeconds: 3600,
            topApp: 'VS Code',
          ),
          ScreenTimePoint(
            dateYmd: '2026-12-28',
            shortLabel: '28',
            fullLabel: '28 Des',
            activeSeconds: 5400,
            topApp: 'Chrome',
          ),
        ],
        topAppsToday: <AppUsageItem>[
          AppUsageItem(appName: 'Chrome', activeSeconds: 5400),
        ],
        topApps14d: <AppUsageItem>[
          AppUsageItem(appName: 'Chrome', activeSeconds: 5400),
        ],
        todaySeconds: 5400,
        avgDailySeconds: 4500,
        total14dSeconds: 9000,
        deltaPct: 25.0,
        todayVsAvgPct: 20.0,
        usageAccessGranted: true,
        isAndroidNative: false,
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: AwakenTheme.build(Brightness.light),
          home: Scaffold(
            body: SingleChildScrollView(
              padding: const EdgeInsets.all(16),
              child: Column(
                children: <Widget>[
                  const AwakenMark(size: 40, showTile: false),
                  const SizedBox(height: 12),
                  ScreenTimeChartCard(summary: summary),
                ],
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(tester.takeException(), isNull);
      expect(find.byType(AwakenMark), findsOneWidget);
      expect(find.byType(Tooltip), findsOneWidget);
      expect(
        find.bySemanticsLabel(
          'Grafik durasi layar 14 hari, total ${formatDurationId(summary.total14dSeconds)}',
        ),
        findsOneWidget,
      );
    } finally {
      semantics.dispose();
    }
  });
}
