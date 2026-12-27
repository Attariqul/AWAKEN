/// Model data lokal untuk fitur Durasi Penggunaan Layar (14 hari terakhir, non-sync).
class ScreenTimePoint {
  final String dateYmd;
  final String shortLabel;
  final String fullLabel;
  final int activeSeconds;
  final String topApp;

  const ScreenTimePoint({
    required this.dateYmd,
    required this.shortLabel,
    required this.fullLabel,
    required this.activeSeconds,
    required this.topApp,
  });
}

class AppUsageItem {
  final String appName;
  final int activeSeconds;

  const AppUsageItem({
    required this.appName,
    required this.activeSeconds,
  });
}

class ScreenTimeSummary {
  final int total14dSeconds;
  final int todaySeconds;
  final int avgDailySeconds;
  final double deltaPct;
  final double todayVsAvgPct;
  final List<ScreenTimePoint> points;
  final List<AppUsageItem> topAppsToday;
  final List<AppUsageItem> topApps14d;
  final bool usageAccessGranted;
  final bool isAndroidNative;

  const ScreenTimeSummary({
    required this.total14dSeconds,
    required this.todaySeconds,
    required this.avgDailySeconds,
    required this.deltaPct,
    required this.todayVsAvgPct,
    required this.points,
    required this.topAppsToday,
    required this.topApps14d,
    this.usageAccessGranted = false,
    this.isAndroidNative = false,
  });

  static const ScreenTimeSummary empty = ScreenTimeSummary(
    total14dSeconds: 0,
    todaySeconds: 0,
    avgDailySeconds: 0,
    deltaPct: 0,
    todayVsAvgPct: 0,
    points: <ScreenTimePoint>[],
    topAppsToday: <AppUsageItem>[],
    topApps14d: <AppUsageItem>[],
  );
}

/// Format durasi dalam Bahasa Indonesia ringkas (paritas dengan Desktop Rust `format_duration_id`).
String formatDurationId(int secs) {
  final total = secs < 0 ? 0 : secs;
  final hours = total ~/ 3600;
  final mins = (total % 3600) ~/ 60;
  if (hours > 0 && mins > 0) {
    return '${hours}j ${mins}m';
  }
  if (hours > 0) {
    return '${hours}j';
  }
  return '${mins}m';
}
