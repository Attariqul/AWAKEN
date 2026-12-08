import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../core/theme/awaken_theme.dart';
import '../../core/utils/currency_formatter.dart';
import '../../core/widgets/awaken_ui.dart';
import '../../data/models/transaction_model.dart';
import '../../domain/services/finance_calculator.dart';

/// Bagian visualisasi diagram keuangan AWAKEN dengan timeline Harian, Mingguan, Bulanan, dan Tahunan.
class FinanceChartsSection extends StatefulWidget {
  final List<TransactionModel> transactions;
  final FinanceCalculator calculator;
  final String referenceDateYmd;

  const FinanceChartsSection({
    super.key,
    required this.transactions,
    required this.calculator,
    required this.referenceDateYmd,
  });

  @override
  State<FinanceChartsSection> createState() => _FinanceChartsSectionState();
}

class _FinanceChartsSectionState extends State<FinanceChartsSection> {
  FinanceTimeline _timeline = FinanceTimeline.daily;
  int _periodOffset = 0;
  int? _selectedBucketIndex;

  void _selectTimeline(FinanceTimeline timeline) {
    if (_timeline == timeline) return;
    setState(() {
      _timeline = timeline;
      _periodOffset = 0;
      _selectedBucketIndex = null;
    });
  }

  void _shiftPeriod(int delta) {
    setState(() {
      _periodOffset += delta;
      _selectedBucketIndex = null;
    });
  }

  void _resetPeriod() {
    if (_periodOffset == 0) return;
    setState(() {
      _periodOffset = 0;
      _selectedBucketIndex = null;
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final series = widget.calculator.calculateTimelineSeries(
      widget.transactions,
      timeline: _timeline,
      referenceDateYmd: widget.referenceDateYmd,
      periodOffset: _periodOffset,
    );

    final bucketCount = series.buckets.length;
    final rawSelected = _selectedBucketIndex ??
        series.activeBucketIndex ??
        (bucketCount > 0 ? bucketCount - 1 : 0);
    final selectedIndex =
        bucketCount == 0 ? 0 : rawSelected.clamp(0, bucketCount - 1);
    final selectedBucket =
        bucketCount == 0 ? null : series.buckets[selectedIndex];

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _buildCashFlowDiagramCard(
          context: context,
          t: t,
          series: series,
          selectedIndex: selectedIndex,
          selectedBucket: selectedBucket,
        ),
        const SizedBox(height: AwakenSpace.md),
        _buildCategoryCompositionCard(
          context: context,
          t: t,
          series: series,
        ),
      ],
    );
  }

  Widget _buildCashFlowDiagramCard({
    required BuildContext context,
    required AwakenTokens t,
    required FinanceTimelineSeries series,
    required int selectedIndex,
    required FinanceChartBucket? selectedBucket,
  }) {
    final hasAnyData = series.totalIncome > 0 || series.totalExpense > 0;
    final niceMax = _computeNiceCeiling(series.maxBarValue);

    return AwakenSurfaceCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          AwakenSectionHeader(
            icon: Icons.insights_rounded,
            iconColor: t.primary,
            title: 'Diagram Arus Kas',
            subtitle: '${series.timeline.label} · ${series.periodTitle}',
          ),
          const SizedBox(height: AwakenSpace.md),

          // Switcher timeline: Harian | Mingguan | Bulanan | Tahunan
          SizedBox(
            width: double.infinity,
            child: SegmentedButton<FinanceTimeline>(
              showSelectedIcon: false,
              style: ButtonStyle(
                visualDensity: VisualDensity.compact,
                padding: const WidgetStatePropertyAll<EdgeInsetsGeometry>(
                  EdgeInsets.symmetric(horizontal: 6, vertical: 8),
                ),
                textStyle: WidgetStatePropertyAll<TextStyle?>(
                  Theme.of(context).textTheme.labelMedium?.copyWith(
                        fontSize: 12,
                        fontWeight: FontWeight.w700,
                      ),
                ),
              ),
              segments: FinanceTimeline.values
                  .map(
                    (timeline) => ButtonSegment<FinanceTimeline>(
                      value: timeline,
                      label: Text(
                        timeline.label,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                  )
                  .toList(),
              selected: <FinanceTimeline>{_timeline},
              onSelectionChanged: (sel) => _selectTimeline(sel.first),
            ),
          ),
          const SizedBox(height: AwakenSpace.sm),

          // Baris navigasi rentang periode
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 4),
            decoration: BoxDecoration(
              color: t.surfaceSubtle,
              borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
              border: Border.all(color: t.border),
            ),
            child: Row(
              children: <Widget>[
                IconButton(
                  tooltip: 'Periode Sebelumnya',
                  visualDensity: VisualDensity.compact,
                  onPressed: () => _shiftPeriod(-1),
                  icon: const Icon(Icons.chevron_left_rounded),
                ),
                Expanded(
                  child: Row(
                    mainAxisAlignment: MainAxisAlignment.center,
                    children: <Widget>[
                      Flexible(
                        child: Text(
                          series.periodTitle,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: Theme.of(context)
                              .textTheme
                              .titleSmall
                              ?.copyWith(fontWeight: FontWeight.w700),
                        ),
                      ),
                      if (_periodOffset != 0) ...<Widget>[
                        const SizedBox(width: 8),
                        TextButton(
                          onPressed: _resetPeriod,
                          style: TextButton.styleFrom(
                            visualDensity: VisualDensity.compact,
                            minimumSize: const Size(0, 28),
                            padding: const EdgeInsets.symmetric(
                              horizontal: 8,
                              vertical: 2,
                            ),
                          ),
                          child: const Text('Kini'),
                        ),
                      ],
                    ],
                  ),
                ),
                IconButton(
                  tooltip: 'Periode Berikutnya',
                  visualDensity: VisualDensity.compact,
                  onPressed: () => _shiftPeriod(1),
                  icon: const Icon(Icons.chevron_right_rounded),
                ),
              ],
            ),
          ),
          const SizedBox(height: AwakenSpace.md),

          // Ringkasan total periode terpilih
          LayoutBuilder(
            builder: (context, constraints) {
              final netColor = series.totalNet > 0
                  ? t.accent
                  : (series.totalNet < 0 ? t.danger : t.primary);
              final items = <Widget>[
                _PeriodTotalChip(
                  label: 'Pemasukan',
                  value: CurrencyFormatter.formatRupiah(series.totalIncome),
                  color: t.accent,
                ),
                _PeriodTotalChip(
                  label: 'Pengeluaran',
                  value: CurrencyFormatter.formatRupiah(series.totalExpense),
                  color: t.danger,
                ),
                _PeriodTotalChip(
                  label: 'Arus Bersih',
                  value: CurrencyFormatter.formatRupiah(
                    series.totalNet,
                    showSign: true,
                  ),
                  color: netColor,
                ),
              ];
              if (constraints.maxWidth >= 520) {
                return Row(
                  children: <Widget>[
                    Expanded(child: items[0]),
                    const SizedBox(width: AwakenSpace.sm),
                    Expanded(child: items[1]),
                    const SizedBox(width: AwakenSpace.sm),
                    Expanded(child: items[2]),
                  ],
                );
              }
              return Column(
                children: <Widget>[
                  Row(
                    children: <Widget>[
                      Expanded(child: items[0]),
                      const SizedBox(width: AwakenSpace.sm),
                      Expanded(child: items[1]),
                    ],
                  ),
                  const SizedBox(height: AwakenSpace.sm),
                  SizedBox(width: double.infinity, child: items[2]),
                ],
              );
            },
          ),
          const SizedBox(height: AwakenSpace.md),

          // Legenda diagram
          Wrap(
            spacing: 16,
            runSpacing: 6,
            children: <Widget>[
              _LegendDot(color: t.accent, label: 'Pemasukan'),
              _LegendDot(color: t.danger, label: 'Pengeluaran'),
              _LegendDot(color: t.primary, label: 'Tren Bersih', isLine: true),
            ],
          ),
          const SizedBox(height: AwakenSpace.md),

          // Kanvas grafik batang + garis tren
          SizedBox(
            height: 210,
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                SizedBox(
                  width: 50,
                  child: Padding(
                    padding: const EdgeInsets.only(top: 10, bottom: 38),
                    child: Column(
                      mainAxisAlignment: MainAxisAlignment.spaceBetween,
                      crossAxisAlignment: CrossAxisAlignment.end,
                      children: <Widget>[
                        _axisTickLabel(context, t, niceMax),
                        _axisTickLabel(context, t, (niceMax * 2) ~/ 3),
                        _axisTickLabel(context, t, niceMax ~/ 3),
                        _axisTickLabel(context, t, 0),
                      ],
                    ),
                  ),
                ),
                const SizedBox(width: 8),
                Expanded(
                  child: LayoutBuilder(
                    builder: (context, constraints) {
                      final availableWidth = math.max(120.0, constraints.maxWidth);
                      final minBucketWidth =
                          series.buckets.length >= 10 ? 42.0 : 48.0;
                      final naturalWidth =
                          series.buckets.length * minBucketWidth;
                      final chartWidth = math.max(availableWidth, naturalWidth);
                      final bucketWidth = series.buckets.isEmpty
                          ? chartWidth
                          : chartWidth / series.buckets.length;

                      Widget chartSurface = TweenAnimationBuilder<double>(
                        key: ValueKey<String>(
                          '${series.timeline.name}_${series.rangeStartYmd}_$_periodOffset',
                        ),
                        tween: Tween<double>(begin: 0.0, end: 1.0),
                        duration: AwakenSpace.normal,
                        curve: Curves.easeOutCubic,
                        builder: (context, anim, _) {
                          return GestureDetector(
                            behavior: HitTestBehavior.opaque,
                            onTapDown: (details) {
                              if (series.buckets.isEmpty) return;
                              final tapped = (details.localPosition.dx /
                                      bucketWidth)
                                  .floor()
                                  .clamp(0, series.buckets.length - 1);
                              setState(() => _selectedBucketIndex = tapped);
                            },
                            child: SizedBox(
                              width: chartWidth,
                              height: 210,
                              child: CustomPaint(
                                painter: _CashFlowChartPainter(
                                  buckets: series.buckets,
                                  selectedIndex: selectedIndex,
                                  niceMax: niceMax,
                                  animationProgress: anim,
                                  tokens: t,
                                  labelStyle:
                                      Theme.of(context).textTheme.bodySmall,
                                ),
                              ),
                            ),
                          );
                        },
                      );

                      if (chartWidth > availableWidth + 1) {
                        chartSurface = SingleChildScrollView(
                          scrollDirection: Axis.horizontal,
                          child: chartSurface,
                        );
                      }

                      return Stack(
                        children: <Widget>[
                          chartSurface,
                          if (!hasAnyData)
                            Positioned.fill(
                              bottom: 34,
                              child: Center(
                                child: Container(
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 14,
                                    vertical: 8,
                                  ),
                                  decoration: BoxDecoration(
                                    color: t.surfaceSubtle.withValues(
                                      alpha: 0.92,
                                    ),
                                    borderRadius: BorderRadius.circular(999),
                                    border: Border.all(color: t.border),
                                  ),
                                  child: Text(
                                    'Belum ada transaksi pada rentang ini',
                                    style: Theme.of(context)
                                        .textTheme
                                        .bodySmall
                                        ?.copyWith(fontWeight: FontWeight.w600),
                                  ),
                                ),
                              ),
                            ),
                        ],
                      );
                    },
                  ),
                ),
              ],
            ),
          ),

          if (selectedBucket != null) ...<Widget>[
            const SizedBox(height: AwakenSpace.md),
            _buildSelectedBucketInspector(
              context: context,
              t: t,
              bucket: selectedBucket,
            ),
          ],
        ],
      ),
    );
  }

  Widget _axisTickLabel(BuildContext context, AwakenTokens t, int amount) {
    return Text(
      CurrencyFormatter.formatCompactRupiah(amount),
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
      style: AwakenTheme.tabular(
        TextStyle(
          fontSize: 10.5,
          fontWeight: FontWeight.w600,
          color: t.textMuted,
        ),
      ),
    );
  }

  Widget _buildSelectedBucketInspector({
    required BuildContext context,
    required AwakenTokens t,
    required FinanceChartBucket bucket,
  }) {
    final netColor =
        bucket.net > 0 ? t.accent : (bucket.net < 0 ? t.danger : t.textPrimary);

    return Container(
      width: double.infinity,
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: t.surfaceSubtle,
        borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
        border: Border.all(color: t.borderStrong),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Row(
            children: <Widget>[
              Icon(Icons.touch_app_rounded, size: 15, color: t.primary),
              const SizedBox(width: 6),
              Expanded(
                child: Text(
                  bucket.fullLabel,
                  style: const TextStyle(
                    fontWeight: FontWeight.w700,
                    fontSize: 13.5,
                  ),
                ),
              ),
              AwakenStatusBadge(
                compact: true,
                label: '${bucket.transactionCount} transaksi',
                color: t.primary,
              ),
            ],
          ),
          const SizedBox(height: 10),
          Wrap(
            spacing: 16,
            runSpacing: 8,
            children: <Widget>[
              _InspectorMetric(
                label: 'Masuk',
                value: CurrencyFormatter.formatRupiah(bucket.income),
                color: t.accent,
              ),
              _InspectorMetric(
                label: 'Keluar',
                value: CurrencyFormatter.formatRupiah(bucket.expense),
                color: t.danger,
              ),
              _InspectorMetric(
                label: 'Bersih',
                value: CurrencyFormatter.formatRupiah(
                  bucket.net,
                  showSign: true,
                ),
                color: netColor,
              ),
            ],
          ),
        ],
      ),
    );
  }

  Widget _buildCategoryCompositionCard({
    required BuildContext context,
    required AwakenTokens t,
    required FinanceTimelineSeries series,
  }) {
    final sortedCategories = series.expenseByCategory.entries.toList()
      ..sort((a, b) => b.value.compareTo(a.value));
    final totalExpense = series.totalExpense;
    final palette = _categoryPalette(t);

    return AwakenSurfaceCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          AwakenSectionHeader(
            icon: Icons.donut_large_rounded,
            iconColor: t.accent,
            title: 'Komposisi Pengeluaran',
            subtitle: sortedCategories.isEmpty
                ? '${series.timeline.label} · ${series.periodTitle}'
                : '${series.periodTitle} · ${sortedCategories.length} kategori',
          ),
          const SizedBox(height: AwakenSpace.md),
          if (sortedCategories.isEmpty)
            Text(
              'Belum ada pengeluaran tercatat pada rentang ${series.periodTitle}.',
              style: Theme.of(context).textTheme.bodySmall,
            )
          else
            LayoutBuilder(
              builder: (context, constraints) {
                final slices = <_CategorySlice>[
                  for (var i = 0; i < sortedCategories.length; i++)
                    _CategorySlice(
                      category: sortedCategories[i].key,
                      amount: sortedCategories[i].value,
                      ratio: totalExpense > 0
                          ? (sortedCategories[i].value / totalExpense)
                              .clamp(0.0, 1.0)
                          : 0.0,
                      color: palette[i % palette.length],
                    ),
                ];

                final donutWidget = SizedBox(
                  width: 156,
                  height: 156,
                  child: Stack(
                    alignment: Alignment.center,
                    children: <Widget>[
                      TweenAnimationBuilder<double>(
                        key: ValueKey<String>(
                          'donut_${series.timeline.name}_${series.rangeStartYmd}_$_periodOffset',
                        ),
                        tween: Tween<double>(begin: 0.0, end: 1.0),
                        duration: AwakenSpace.slow,
                        curve: Curves.easeOutCubic,
                        builder: (context, anim, _) {
                          return CustomPaint(
                            size: const Size(156, 156),
                            painter: _CategoryDonutPainter(
                              slices: slices,
                              progress: anim,
                              trackColor: t.surfaceSubtle,
                            ),
                          );
                        },
                      ),
                      Column(
                        mainAxisSize: MainAxisSize.min,
                        children: <Widget>[
                          Text(
                            'TOTAL KELUAR',
                            style: TextStyle(
                              fontSize: 9.5,
                              fontWeight: FontWeight.w700,
                              letterSpacing: 0.5,
                              color: t.textMuted,
                            ),
                          ),
                          const SizedBox(height: 2),
                          Text(
                            CurrencyFormatter.formatCompactRupiah(
                              totalExpense,
                              includePrefix: true,
                            ),
                            style: AwakenTheme.tabular(
                              Theme.of(context).textTheme.titleSmall?.copyWith(
                                    fontWeight: FontWeight.w800,
                                    color: t.textPrimary,
                                  ),
                            ),
                          ),
                        ],
                      ),
                    ],
                  ),
                );

                final legendList = Column(
                  children: slices.map((slice) {
                    final pct = (slice.ratio * 100).round();
                    return Padding(
                      padding: const EdgeInsets.only(bottom: 10),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          Row(
                            children: <Widget>[
                              Container(
                                width: 10,
                                height: 10,
                                decoration: BoxDecoration(
                                  color: slice.color,
                                  borderRadius: BorderRadius.circular(3),
                                ),
                              ),
                              const SizedBox(width: 8),
                              Expanded(
                                child: Text(
                                  slice.category,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: const TextStyle(
                                    fontWeight: FontWeight.w600,
                                  ),
                                ),
                              ),
                              const SizedBox(width: 8),
                              Text(
                                '$pct%',
                                style: AwakenTheme.tabular(
                                  TextStyle(
                                    fontSize: 12,
                                    fontWeight: FontWeight.w700,
                                    color: t.textMuted,
                                  ),
                                ),
                              ),
                              const SizedBox(width: 8),
                              Text(
                                CurrencyFormatter.formatRupiah(slice.amount),
                                style: AwakenTheme.tabular(
                                  const TextStyle(fontWeight: FontWeight.w700),
                                ),
                              ),
                            ],
                          ),
                          const SizedBox(height: 5),
                          ClipRRect(
                            borderRadius: BorderRadius.circular(999),
                            child: LinearProgressIndicator(
                              value: slice.ratio,
                              minHeight: 7,
                              backgroundColor: t.surfaceSubtle,
                              color: slice.color,
                            ),
                          ),
                        ],
                      ),
                    );
                  }).toList(),
                );

                if (constraints.maxWidth >= 560) {
                  return Row(
                    crossAxisAlignment: CrossAxisAlignment.center,
                    children: <Widget>[
                      donutWidget,
                      const SizedBox(width: AwakenSpace.xl),
                      Expanded(child: legendList),
                    ],
                  );
                }

                return Column(
                  children: <Widget>[
                    Center(child: donutWidget),
                    const SizedBox(height: AwakenSpace.lg),
                    legendList,
                  ],
                );
              },
            ),
        ],
      ),
    );
  }

  List<Color> _categoryPalette(AwakenTokens t) {
    return <Color>[
      t.primary,
      t.accent,
      t.warning,
      t.danger,
      const Color(0xFF8B5CF6), // violet
      const Color(0xFF06B6D4), // cyan
      const Color(0xFFEC4899), // rose
      const Color(0xFF64748B), // slate
    ];
  }

  static int _computeNiceCeiling(int rawMax) {
    if (rawMax <= 0) return 100000;
    const steps = <double>[1, 1.5, 2, 3, 4, 5, 6, 8, 10];
    final magnitude =
        math.pow(10, (math.log(rawMax) / math.ln10).floor()).toDouble();
    for (final s in steps) {
      final candidate = (s * magnitude).ceil();
      if (candidate >= rawMax) {
        return candidate;
      }
    }
    return (10 * magnitude).ceil();
  }
}

class _PeriodTotalChip extends StatelessWidget {
  final String label;
  final String value;
  final Color color;

  const _PeriodTotalChip({
    required this.label,
    required this.value,
    required this.color,
  });

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
      decoration: BoxDecoration(
        color: t.surfaceSubtle,
        borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
        border: Border.all(color: t.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Text(
            label.toUpperCase(),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(
              fontSize: 10,
              fontWeight: FontWeight.w700,
              letterSpacing: 0.5,
              color: t.textMuted,
            ),
          ),
          const SizedBox(height: 2),
          Text(
            value,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: AwakenTheme.tabular(
              TextStyle(
                fontSize: 13.5,
                fontWeight: FontWeight.w800,
                color: color,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _LegendDot extends StatelessWidget {
  final Color color;
  final String label;
  final bool isLine;

  const _LegendDot({
    required this.color,
    required this.label,
    this.isLine = false,
  });

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        Container(
          width: isLine ? 14 : 10,
          height: isLine ? 3 : 10,
          decoration: BoxDecoration(
            color: color,
            borderRadius: BorderRadius.circular(isLine ? 2 : 3),
          ),
        ),
        const SizedBox(width: 6),
        Text(
          label,
          style: TextStyle(
            fontSize: 12,
            fontWeight: FontWeight.w600,
            color: t.textSecondary,
          ),
        ),
      ],
    );
  }
}

class _InspectorMetric extends StatelessWidget {
  final String label;
  final String value;
  final Color color;

  const _InspectorMetric({
    required this.label,
    required this.value,
    required this.color,
  });

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[
        Text(
          label,
          style: TextStyle(
            fontSize: 11,
            fontWeight: FontWeight.w600,
            color: t.textMuted,
          ),
        ),
        Text(
          value,
          style: AwakenTheme.tabular(
            TextStyle(
              fontSize: 13,
              fontWeight: FontWeight.w800,
              color: color,
            ),
          ),
        ),
      ],
    );
  }
}

class _CategorySlice {
  final String category;
  final int amount;
  final double ratio;
  final Color color;

  const _CategorySlice({
    required this.category,
    required this.amount,
    required this.ratio,
    required this.color,
  });
}

class _CashFlowChartPainter extends CustomPainter {
  final List<FinanceChartBucket> buckets;
  final int selectedIndex;
  final int niceMax;
  final double animationProgress;
  final AwakenTokens tokens;
  final TextStyle? labelStyle;

  const _CashFlowChartPainter({
    required this.buckets,
    required this.selectedIndex,
    required this.niceMax,
    required this.animationProgress,
    required this.tokens,
    required this.labelStyle,
  });

  @override
  void paint(Canvas canvas, Size size) {
    if (buckets.isEmpty) return;

    const topPad = 10.0;
    const bottomPad = 38.0;
    final plotHeight = math.max(20.0, size.height - topPad - bottomPad);
    final plotBottom = topPad + plotHeight;
    final bucketWidth = size.width / buckets.length;

    // 1. Garis kisi horizontal (4 tingkat)
    final gridPaint = Paint()
      ..color = tokens.border
      ..strokeWidth = 1;
    for (var i = 0; i <= 3; i++) {
      final y = topPad + (plotHeight * i / 3);
      canvas.drawLine(Offset(0, y), Offset(size.width, y), gridPaint);
    }

    // 2. Sorotan kolom terpilih
    if (selectedIndex >= 0 && selectedIndex < buckets.length) {
      final highlightRect = RRect.fromRectAndRadius(
        Rect.fromLTWH(
          selectedIndex * bucketWidth + 2,
          topPad - 4,
          math.max(8, bucketWidth - 4),
          plotHeight + 34,
        ),
        const Radius.circular(8),
      );
      final highlightPaint = Paint()
        ..color = tokens.primary.withValues(
          alpha: tokens.isDark ? 0.16 : 0.08,
        );
      canvas.drawRRect(highlightRect, highlightPaint);
    }

    // 3. Batang Pemasukan & Pengeluaran per bucket
    final incomePaint = Paint()..color = tokens.accent;
    final expensePaint = Paint()..color = tokens.danger;
    final barWidth = (bucketWidth * 0.28).clamp(5.0, 18.0);
    const barGap = 3.0;
    final netPoints = <Offset>[];

    for (var i = 0; i < buckets.length; i++) {
      final bucket = buckets[i];
      final centerX = (i + 0.5) * bucketWidth;

      final incomeHeight = niceMax > 0
          ? (bucket.income / niceMax).clamp(0.0, 1.0) *
              plotHeight *
              animationProgress
          : 0.0;
      final expenseHeight = niceMax > 0
          ? (bucket.expense / niceMax).clamp(0.0, 1.0) *
              plotHeight *
              animationProgress
          : 0.0;

      if (incomeHeight > 0) {
        final left = centerX - barWidth - (barGap / 2);
        final rect = RRect.fromRectAndCorners(
          Rect.fromLTWH(
            left,
            plotBottom - incomeHeight,
            barWidth,
            math.max(2, incomeHeight),
          ),
          topLeft: const Radius.circular(4),
          topRight: const Radius.circular(4),
        );
        canvas.drawRRect(rect, incomePaint);
      }

      if (expenseHeight > 0) {
        final left = centerX + (barGap / 2);
        final rect = RRect.fromRectAndCorners(
          Rect.fromLTWH(
            left,
            plotBottom - expenseHeight,
            barWidth,
            math.max(2, expenseHeight),
          ),
          topLeft: const Radius.circular(4),
          topRight: const Radius.circular(4),
        );
        canvas.drawRRect(rect, expensePaint);
      }

      if (niceMax > 0) {
        final netRatio = (bucket.net / niceMax).clamp(0.0, 1.0);
        final netY = plotBottom - (netRatio * plotHeight * animationProgress);
        netPoints.add(Offset(centerX, netY));
      }

      // Label sumbu X
      final isSelected = i == selectedIndex;
      final labelPainter = TextPainter(
        text: TextSpan(
          text: bucket.label,
          style: (labelStyle ?? const TextStyle()).copyWith(
            fontSize: 10.5,
            fontWeight: isSelected ? FontWeight.w800 : FontWeight.w600,
            color: isSelected
                ? (tokens.isDark ? tokens.textPrimary : tokens.primary)
                : tokens.textMuted,
          ),
        ),
        textDirection: TextDirection.ltr,
        maxLines: 1,
      )..layout(maxWidth: math.max(16, bucketWidth - 4));

      labelPainter.paint(
        canvas,
        Offset(centerX - labelPainter.width / 2, plotBottom + 6),
      );

      if (bucket.subLabel != null && bucket.subLabel!.isNotEmpty) {
        final subPainter = TextPainter(
          text: TextSpan(
            text: bucket.subLabel,
            style: (labelStyle ?? const TextStyle()).copyWith(
              fontSize: 9.5,
              fontWeight: FontWeight.w500,
              color: tokens.textMuted,
            ),
          ),
          textDirection: TextDirection.ltr,
          maxLines: 1,
        )..layout(maxWidth: math.max(16, bucketWidth - 4));

        subPainter.paint(
          canvas,
          Offset(centerX - subPainter.width / 2, plotBottom + 20),
        );
      }
    }

    // 4. Garis tren arus bersih positif (hanya jika ada transaksi pada periode)
    final hasValues = buckets.any((b) => b.income > 0 || b.expense > 0);
    if (hasValues && netPoints.length >= 2) {
      final linePaint = Paint()
        ..color = tokens.primary
        ..strokeWidth = 2.0
        ..style = PaintingStyle.stroke
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round;

      final path = Path()..moveTo(netPoints.first.dx, netPoints.first.dy);
      for (var i = 1; i < netPoints.length; i++) {
        path.lineTo(netPoints[i].dx, netPoints[i].dy);
      }
      canvas.drawPath(path, linePaint);

      final dotFill = Paint()..color = tokens.primary;
      final dotRing = Paint()..color = tokens.surface;
      for (var i = 0; i < netPoints.length; i++) {
        final pt = netPoints[i];
        final radius = i == selectedIndex ? 4.5 : 3.2;
        canvas.drawCircle(pt, radius + 1.5, dotRing);
        canvas.drawCircle(pt, radius, dotFill);
      }
    }
  }

  @override
  bool shouldRepaint(covariant _CashFlowChartPainter oldDelegate) {
    return oldDelegate.buckets != buckets ||
        oldDelegate.selectedIndex != selectedIndex ||
        oldDelegate.niceMax != niceMax ||
        oldDelegate.animationProgress != animationProgress ||
        oldDelegate.tokens != tokens;
  }
}

class _CategoryDonutPainter extends CustomPainter {
  final List<_CategorySlice> slices;
  final double progress;
  final Color trackColor;

  const _CategoryDonutPainter({
    required this.slices,
    required this.progress,
    required this.trackColor,
  });

  @override
  void paint(Canvas canvas, Size size) {
    final strokeWidth = size.width * 0.17;
    final center = Offset(size.width / 2, size.height / 2);
    final radius = (math.min(size.width, size.height) - strokeWidth) / 2;
    final rect = Rect.fromCircle(center: center, radius: radius);

    final trackPaint = Paint()
      ..color = trackColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = strokeWidth;
    canvas.drawCircle(center, radius, trackPaint);

    if (slices.isEmpty) return;

    final gapRadians = slices.length > 1 ? 0.04 : 0.0;
    var startAngle = -math.pi / 2;

    for (final slice in slices) {
      final fullSweep = slice.ratio * 2 * math.pi * progress;
      final sweep = math.max(0.0, fullSweep - gapRadians);
      if (sweep > 0.01) {
        final paint = Paint()
          ..color = slice.color
          ..style = PaintingStyle.stroke
          ..strokeWidth = strokeWidth
          ..strokeCap = StrokeCap.butt;
        canvas.drawArc(rect, startAngle, sweep, false, paint);
      }
      startAngle += fullSweep;
    }
  }

  @override
  bool shouldRepaint(covariant _CategoryDonutPainter oldDelegate) {
    return oldDelegate.slices != slices ||
        oldDelegate.progress != progress ||
        oldDelegate.trackColor != trackColor;
  }
}
