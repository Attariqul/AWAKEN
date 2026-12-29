import 'package:awaken/core/database/app_database.dart';
import 'package:awaken/core/theme/awaken_theme.dart';
import 'package:awaken/core/widgets/awaken_ui.dart';
import 'package:awaken/data/models/screen_time_models.dart';
import 'package:awaken/data/repositories/screen_time_repository.dart';
import 'package:awaken/domain/services/screen_time_service.dart';
import 'package:awaken/features/dashboard/screen_time_chart_card.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('formatDurationId formats hours and minutes cleanly', () {
    expect(formatDurationId(0), '0m');
    expect(formatDurationId(-120), '0m');
    expect(formatDurationId(1800), '30m');
    expect(formatDurationId(3600), '1j');
    expect(formatDurationId(5400), '1j 30m');
    expect(formatDurationId(7320), '2j 2m');
  });

  test(
    'ScreenTimeRepository aggregates 14 days, delta, top apps, and stays excluded from syncTables',
    () async {
      expect(
        AppDatabase.syncTables.contains('screen_time_daily'),
        isFalse,
        reason: 'screen_time_daily wajib lokal (non-sync)',
      );

      final db = await AppDatabase.openInMemory(
        deviceId: 'dev-screen-time',
        deviceName: 'Test Android',
        platform: 'android',
      );
      addTearDown(db.close);

      final repo = ScreenTimeRepository(db);
      final now = DateTime(2026, 12, 28, 12, 0);

      // Previous 7 days: 1 day @ 3600s
      await repo.addScreenTime(
        '2026-12-18',
        3600,
        <String, int>{'Discord': 2400, 'Chrome': 1200},
      );
      // Last 7 days: 2 days @ 5400s + 1800s = 7200s
      await repo.addScreenTime(
        '2026-12-27',
        5400,
        <String, int>{'VS Code': 3600, 'Discord': 1800},
      );
      await repo.upsertDailySnapshot(
        '2026-12-28',
        1800,
        <String, int>{'AWAKEN': 1200, 'Chrome': 600},
      );
      // Direct overwrite fixes inflated UTC/WIB double-counted totals
      await repo.upsertDailySnapshot(
        '2026-12-28',
        900,
        <String, int>{'AWAKEN': 300},
      );

      final summary = await repo.getSummary14d(
        now: now,
        usageAccessGranted: true,
        isAndroidNative: true,
      );

      expect(summary.points.length, 14);
      expect(summary.todaySeconds, 900);
      expect(summary.total14dSeconds, 9900);
      expect(summary.avgDailySeconds, 3300);
      expect(summary.deltaPct, closeTo(75.0, 1e-6));
      expect(summary.points.last.dateYmd, '2026-12-28');
      expect(summary.points.last.topApp, 'AWAKEN');
      expect(summary.topApps14d.first.appName, 'Discord');
      expect(summary.topApps14d.first.activeSeconds, 4200);
      expect(summary.topAppsToday.first.appName, 'AWAKEN');

      // Local-midnight interval partitioning test (P0 #8)
      final parts = ScreenTimeService.splitIntervalByLocalMidnight(
        DateTime(2026, 12, 27, 23, 30),
        DateTime(2026, 12, 28, 0, 45),
      );
      expect(parts['2026-12-27'], 1800);
      expect(parts['2026-12-28'], 2700);

      // 90-day pruning test (P1 #17)
      await repo.addScreenTime('2026-01-01', 120, <String, int>{'Old': 120});
      await repo.pruneOlderThan(retentionDays: 90, now: now);
      final oldRows = await db.db.query(
        'screen_time_daily',
        where: 'date_ymd = ?',
        whereArgs: <Object?>['2026-01-01'],
      );
      expect(oldRows, isEmpty);
    },
  );

  testWidgets(
    'ScreenTimeChartCard & AwakenMark render cleanly in Obsidian Dark & Light without overflow',
    (WidgetTester tester) async {
      final points = List<ScreenTimePoint>.generate(14, (i) {
        final day = 15 + i;
        return ScreenTimePoint(
          dateYmd: '2026-12-$day',
          shortLabel: '$day Des',
          fullLabel: 'Har, $day Des',
          activeSeconds: (i % 5 + 1) * 1800,
          topApp: i.isEven ? 'Discord' : 'Chrome',
        );
      });
      final summary = ScreenTimeSummary(
        total14dSeconds: points.fold<int>(0, (s, p) => s + p.activeSeconds),
        todaySeconds: points.last.activeSeconds,
        avgDailySeconds: 5400,
        deltaPct: -8.5,
        todayVsAvgPct: 12.0,
        points: points,
        topAppsToday: const <AppUsageItem>[
          AppUsageItem(appName: 'Discord', activeSeconds: 3600),
        ],
        topApps14d: const <AppUsageItem>[
          AppUsageItem(appName: 'Discord', activeSeconds: 18000),
          AppUsageItem(appName: 'Chrome', activeSeconds: 10800),
        ],
        usageAccessGranted: false,
        isAndroidNative: true,
      );

      for (final brightness in const <Brightness>[
        Brightness.dark,
        Brightness.light,
      ]) {
        for (final size in const <Size>[Size(390, 844), Size(1280, 800)]) {
          tester.view.physicalSize = size;
          tester.view.devicePixelRatio = 1.0;

          await tester.pumpWidget(
            MaterialApp(
              theme: AwakenTheme.build(brightness),
              home: const Scaffold(
                body: SingleChildScrollView(
                  padding: EdgeInsets.all(16),
                  child: Column(
                    children: <Widget>[
                      AwakenMark(size: 40),
                    ],
                  ),
                ),
              ),
            ),
          );
          await tester.pumpAndSettle();
          expect(tester.takeException(), isNull);

          await tester.pumpWidget(
            MaterialApp(
              theme: AwakenTheme.build(brightness),
              home: Scaffold(
                body: SingleChildScrollView(
                  padding: const EdgeInsets.all(16),
                  child: ScreenTimeChartCard(
                    summary: summary,
                    onOpenUsageSettings: () {},
                  ),
                ),
              ),
            ),
          );
          await tester.pumpAndSettle();
          expect(tester.takeException(), isNull);
          expect(find.text('Durasi Penggunaan Layar'), findsOneWidget);
          expect(find.text('Aktifkan'), findsOneWidget);

          // Tap chart area to trigger interactive selection glide
          await tester.tap(find.byType(GestureDetector).first);
          await tester.pumpAndSettle();
          expect(tester.takeException(), isNull);
        }
      }

      tester.view.resetPhysicalSize();
      tester.view.resetDevicePixelRatio();
    },
  );
}
