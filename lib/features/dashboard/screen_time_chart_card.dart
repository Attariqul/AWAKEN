import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../core/theme/awaken_theme.dart';
import '../../core/widgets/awaken_ui.dart';
import '../../data/models/screen_time_models.dart';

/// Kartu centerpiece "Durasi Penggunaan Layar" 14 hari dengan grafik area gradien monokrom interaktif.
class ScreenTimeChartCard extends StatefulWidget {
  final ScreenTimeSummary summary;
  final VoidCallback? onOpenUsageSettings;

  const ScreenTimeChartCard({
    super.key,
    required this.summary,
    this.onOpenUsageSettings,
  });

  @override
  State<ScreenTimeChartCard> createState() => _ScreenTimeChartCardState();
}

class _ScreenTimeChartCardState extends State<ScreenTimeChartCard> {
  int? _selectedIndex;

  int get _activeIndex {
    final len = widget.summary.points.length;
    if (len == 0) return 0;
    final idx = _selectedIndex ?? (len - 1);
    return idx.clamp(0, len - 1);
  }

  void _selectFromDx(double dx, double plotLeft, double plotWidth) {
    final len = widget.summary.points.length;
    if (len < 2 || plotWidth <= 0) return;
    final norm = ((dx - plotLeft) / plotWidth).clamp(0.0, 1.0);
    final idx = (norm * (len - 1)).round().clamp(0, len - 1);
    if (idx != _selectedIndex) {
      setState(() => _selectedIndex = idx);
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final s = widget.summary;
    final points = s.points;
    final isUpGood = s.deltaPct <= 5.0;
    final deltaColor = isUpGood ? t.accent : t.danger;
    final deltaLabel =
        '${s.deltaPct <= 0 ? '↓' : '↑'} ${s.deltaPct.abs().toStringAsFixed(1)}% vs minggu lalu';
    final topApps = s.topApps14d.isNotEmpty ? s.topApps14d : s.topAppsToday;
    final activePoint = points.isNotEmpty ? points[_activeIndex] : null;

    return AwakenSurfaceCard(
      padding: const EdgeInsets.fromLTRB(18, 16, 18, 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Wrap(
            alignment: WrapAlignment.spaceBetween,
            crossAxisAlignment: WrapCrossAlignment.center,
            spacing: 8,
            runSpacing: 6,
            children: <Widget>[
              Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  Flexible(
                    child: Text(
                      'Durasi Penggunaan Layar',
                      style: TextStyle(
                        fontSize: 12.5,
                        fontWeight: FontWeight.w600,
                        color: t.textSecondary,
                      ),
                    ),
                  ),
                  const SizedBox(width: 6),
                  Tooltip(
                    message:
                        'Statistik durasi layar disimpan lokal per hari (WIB) selama 14 hari terakhir.',
                    child: Icon(
                      Icons.info_outline_rounded,
                      size: 13.5,
                      color: t.textMuted,
                    ),
                  ),
                ],
              ),
              AwakenStatusBadge(
                compact: true,
                label: deltaLabel,
                color: deltaColor,
              ),
            ],
          ),
          const SizedBox(height: 8),
          Wrap(
            crossAxisAlignment: WrapCrossAlignment.end,
            spacing: 10,
            runSpacing: 6,
            children: <Widget>[
              Text(
                formatDurationId(s.total14dSeconds),
                style: AwakenTheme.tabular(
                  TextStyle(
                    fontSize: 26,
                    fontWeight: FontWeight.w800,
                    letterSpacing: -0.6,
                    color: t.textPrimary,
                  ),
                ),
              ),
              Padding(
                padding: const EdgeInsets.only(bottom: 4),
                child: Text(
                  'Hari ini ${formatDurationId(s.todaySeconds)} · 14 hari terakhir',
                  style: TextStyle(
                    fontSize: 11.5,
                    color: t.textMuted,
                  ),
                ),
              ),
            ],
          ),
          if (s.isAndroidNative && !s.usageAccessGranted) ...<Widget>[
            const SizedBox(height: 10),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 9),
              decoration: BoxDecoration(
                color: t.surfaceSubtle,
                borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
                border: Border.all(color: t.border),
              ),
              child: Row(
                children: <Widget>[
                  Icon(
                    Icons.privacy_tip_outlined,
                    size: 16,
                    color: t.textSecondary,
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text(
                      'Data disimpan lokal. Aktifkan Akses Penggunaan agar statistik semua aplikasi tercatat.',
                      style: TextStyle(
                        fontSize: 11.5,
                        color: t.textSecondary,
                      ),
                    ),
                  ),
                  const SizedBox(width: 8),
                  TextButton(
                    onPressed: widget.onOpenUsageSettings,
                    style: TextButton.styleFrom(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 10,
                        vertical: 6,
                      ),
                      minimumSize: const Size(0, 32),
                      backgroundColor: t.primarySoft,
                      foregroundColor: t.textPrimary,
                    ),
                    child: const Text(
                      'Aktifkan',
                      style: TextStyle(
                        fontSize: 11.5,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ],
          const SizedBox(height: 14),
          if (points.length >= 2)
            LayoutBuilder(
              builder: (context, constraints) {
                const plotLeft = 36.0;
                const plotRight = 12.0;
                const chartHeight = 196.0;
                final plotWidth =
                    math.max(40.0, constraints.maxWidth - plotLeft - plotRight);
                return Semantics(
                  container: true,
                  label:
                      'Grafik durasi layar 14 hari, total ${formatDurationId(s.total14dSeconds)}',
                  child: GestureDetector(
                    behavior: HitTestBehavior.opaque,
                    onTapDown: (d) =>
                        _selectFromDx(d.localPosition.dx, plotLeft, plotWidth),
                    onHorizontalDragUpdate: (d) =>
                        _selectFromDx(d.localPosition.dx, plotLeft, plotWidth),
                    child: SizedBox(
                      height: chartHeight,
                      width: constraints.maxWidth,
                      child: TweenAnimationBuilder<double>(
                        tween: Tween<double>(end: _activeIndex.toDouble()),
                        duration: const Duration(milliseconds: 220),
                        curve: Curves.easeOutCubic,
                        builder: (context, animatedIndex, _) {
                          return CustomPaint(
                            painter: _ScreenTimeAreaPainter(
                              points: points,
                              animatedIndex: animatedIndex,
                              tokens: t,
                              plotLeft: plotLeft,
                              plotRight: plotRight,
                            ),
                          );
                        },
                      ),
                    ),
                  ),
                );
              },
            )
          else
            Container(
              height: 120,
              alignment: Alignment.center,
              decoration: BoxDecoration(
                color: t.surfaceSubtle,
                borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
                border: Border.all(color: t.border),
              ),
              child: Text(
                'Belum ada data penggunaan layar.',
                style: TextStyle(color: t.textMuted, fontSize: 12),
              ),
            ),
          if (activePoint != null || topApps.isNotEmpty) ...<Widget>[
            const SizedBox(height: 10),
            Divider(color: t.border, height: 1),
            const SizedBox(height: 10),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: <Widget>[
                if (activePoint != null)
                  Container(
                    padding:
                        const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
                    decoration: BoxDecoration(
                      color: t.surfaceSubtle,
                      borderRadius: BorderRadius.circular(8),
                      border: Border.all(color: t.border),
                    ),
                    child: Text(
                      activePoint.topApp.isNotEmpty
                          ? '${activePoint.fullLabel}: ${formatDurationId(activePoint.activeSeconds)} · ${activePoint.topApp}'
                          : '${activePoint.fullLabel}: ${formatDurationId(activePoint.activeSeconds)}',
                      style: AwakenTheme.tabular(
                        TextStyle(
                          fontSize: 11,
                          fontWeight: FontWeight.w600,
                          color: t.textPrimary,
                        ),
                      ),
                    ),
                  ),
                for (final app in topApps.take(3))
                  Container(
                    padding:
                        const EdgeInsets.symmetric(horizontal: 9, vertical: 5),
                    decoration: BoxDecoration(
                      color: t.surfaceElevated,
                      borderRadius: BorderRadius.circular(8),
                      border: Border.all(color: t.border),
                    ),
                    child: Text(
                      '${app.appName} · ${formatDurationId(app.activeSeconds)}',
                      style: AwakenTheme.tabular(
                        TextStyle(
                          fontSize: 11,
                          color: t.textSecondary,
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ],
        ],
      ),
    );
  }
}

class _ScreenTimeAreaPainter extends CustomPainter {
  final List<ScreenTimePoint> points;
  final double animatedIndex;
  final AwakenTokens tokens;
  final double plotLeft;
  final double plotRight;

  const _ScreenTimeAreaPainter({
    required this.points,
    required this.animatedIndex,
    required this.tokens,
    required this.plotLeft,
    required this.plotRight,
  });

  @override
  void paint(Canvas canvas, Size size) {
    if (points.length < 2) return;

    const plotTop = 34.0;
    const plotBottomMargin = 30.0;
    final plotWidth = math.max(10.0, size.width - plotLeft - plotRight);
    final plotHeight = math.max(20.0, size.height - plotTop - plotBottomMargin);
    final plotBottom = plotTop + plotHeight;

    final maxSec = points.fold<int>(
      0,
      (prev, p) => p.activeSeconds > prev ? p.activeSeconds : prev,
    );
    final maxHours = (((maxSec / 3600.0).ceil().clamp(4, 24)) / 2.0).ceil() * 2;
    final yMax = maxHours * 3600.0;

    final gridColor =
        tokens.isDark ? const Color(0xFF1F1F24) : const Color(0xFFE4E4E7);
    final gridPaint = Paint()
      ..color = gridColor
      ..strokeWidth = 1.0;

    for (var step = 0; step <= 4; step++) {
      final frac = step / 4.0;
      final gy = plotBottom - frac * plotHeight;
      canvas.drawLine(
        Offset(plotLeft, gy),
        Offset(plotLeft + plotWidth, gy),
        gridPaint,
      );
      final hVal = (maxHours * frac).round();
      final tp = TextPainter(
        text: TextSpan(
          text: '${hVal}j',
          style: TextStyle(
            fontSize: 10,
            color: tokens.textMuted,
            fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
          ),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(canvas, Offset(plotLeft - tp.width - 8, gy - tp.height / 2));
    }

    final n = points.length;
    final coords = <Offset>[];
    for (var i = 0; i < n; i++) {
      final px = plotLeft + (i / (n - 1)) * plotWidth;
      final norm = (points[i].activeSeconds / yMax).clamp(0.0, 1.0);
      final py = plotBottom - norm * (plotHeight - 6);
      coords.add(Offset(px, py));
    }

    final areaPath = Path()..moveTo(coords.first.dx, plotBottom);
    for (final pt in coords) {
      areaPath.lineTo(pt.dx, pt.dy);
    }
    areaPath
      ..lineTo(coords.last.dx, plotBottom)
      ..close();

    final areaPaint = Paint()
      ..shader = LinearGradient(
        begin: Alignment.topCenter,
        end: Alignment.bottomCenter,
        colors: tokens.isDark
            ? <Color>[
                Colors.white.withValues(alpha: 0.18),
                Colors.white.withValues(alpha: 0.0),
              ]
            : <Color>[
                const Color(0xFF09090B).withValues(alpha: 0.12),
                const Color(0xFF09090B).withValues(alpha: 0.0),
              ],
      ).createShader(Rect.fromLTWH(plotLeft, plotTop, plotWidth, plotHeight));
    canvas.drawPath(areaPath, areaPaint);

    final linePath = Path()..moveTo(coords.first.dx, coords.first.dy);
    for (var i = 1; i < n; i++) {
      linePath.lineTo(coords[i].dx, coords[i].dy);
    }
    canvas.drawPath(
      linePath,
      Paint()
        ..color =
            tokens.isDark ? const Color(0xFFE4E4E7) : const Color(0xFF18181B)
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.9
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round
        ..isAntiAlias = true,
    );

    final f = animatedIndex.clamp(0.0, (n - 1).toDouble());
    final lo = f.floor();
    final hi = math.min(lo + 1, n - 1);
    final frac = f - lo;
    final sx = coords[lo].dx + (coords[hi].dx - coords[lo].dx) * frac;
    final sy = coords[lo].dy + (coords[hi].dy - coords[lo].dy) * frac;
    final selIdx = f.round().clamp(0, n - 1);
    final selPt = points[selIdx];

    // Crosshair + halo dot
    canvas.drawLine(
      Offset(sx, plotTop),
      Offset(sx, plotBottom),
      Paint()
        ..color =
            tokens.isDark ? const Color(0xFF52525B) : const Color(0xFFA1A1AA)
        ..strokeWidth = 1.0,
    );
    canvas.drawCircle(
      Offset(sx, sy),
      7.5,
      Paint()
        ..color = tokens.isDark
            ? Colors.white.withValues(alpha: 0.16)
            : const Color(0xFF09090B).withValues(alpha: 0.12),
    );
    canvas.drawCircle(
      Offset(sx, sy),
      4.4,
      Paint()..color = tokens.textPrimary,
    );
    canvas.drawCircle(
      Offset(sx, sy),
      4.4,
      Paint()
        ..color = tokens.surface
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.4,
    );

    // Sparse X-axis labels
    const labelStep = 4;
    for (var i = 0; i < n; i++) {
      final isEdge = i == 0 || i == n - 1 || i % labelStep == 0;
      if (!isEdge) continue;
      if ((coords[i].dx - sx).abs() < 34) continue;
      final tp = TextPainter(
        text: TextSpan(
          text: points[i].shortLabel,
          style: TextStyle(fontSize: 9.8, color: tokens.textMuted),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      final lx = (coords[i].dx - tp.width / 2)
          .clamp(plotLeft - 6, size.width - tp.width - 2);
      tp.paint(canvas, Offset(lx, plotBottom + 10));
    }

    // Gliding high-contrast active date pill on X-axis
    final pillText = TextPainter(
      text: TextSpan(
        text: selPt.shortLabel,
        style: TextStyle(
          fontSize: 10,
          fontWeight: FontWeight.w700,
          color: tokens.isDark
              ? const Color(0xFF09090B)
              : const Color(0xFFFAFAFA),
        ),
      ),
      textDirection: TextDirection.ltr,
    )..layout();
    final pillW = pillText.width + 16;
    const pillH = 20.0;
    final pillX = (sx - pillW / 2).clamp(plotLeft - 4, size.width - pillW);
    final pillY = plotBottom + 6;
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromLTWH(pillX, pillY, pillW, pillH),
        const Radius.circular(999),
      ),
      Paint()..color = tokens.textPrimary,
    );
    pillText.paint(
      canvas,
      Offset(pillX + 8, pillY + (pillH - pillText.height) / 2),
    );

    // Compact floating tooltip above selected point
    final tipText = TextPainter(
      text: TextSpan(
        text: '${selPt.fullLabel}  ·  ${formatDurationId(selPt.activeSeconds)}',
        style: TextStyle(
          fontSize: 10.5,
          fontWeight: FontWeight.w600,
          color: tokens.textPrimary,
          fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
        ),
      ),
      textDirection: TextDirection.ltr,
    )..layout();
    final tipW = tipText.width + 18;
    const tipH = 22.0;
    final tipX = (sx - tipW / 2).clamp(plotLeft, size.width - tipW - 2);
    const tipY = 4.0;
    final tipRRect = RRect.fromRectAndRadius(
      Rect.fromLTWH(tipX, tipY, tipW, tipH),
      const Radius.circular(7),
    );
    canvas.drawRRect(
      tipRRect,
      Paint()..color = tokens.surfaceElevated,
    );
    canvas.drawRRect(
      tipRRect,
      Paint()
        ..color = tokens.borderStrong
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.0,
    );
    tipText.paint(
      canvas,
      Offset(tipX + 9, tipY + (tipH - tipText.height) / 2),
    );
  }

  @override
  bool shouldRepaint(covariant _ScreenTimeAreaPainter oldDelegate) {
    return oldDelegate.points != points ||
        oldDelegate.animatedIndex != animatedIndex ||
        oldDelegate.tokens != tokens;
  }
}
