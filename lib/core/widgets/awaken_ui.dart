import 'package:flutter/material.dart';

import '../theme/awaken_theme.dart';

/// Kontainer halaman responsif yang menjaga lebar baca optimal pada Desktop dan gutter nyaman di Mobile.
class AwakenPageBody extends StatelessWidget {
  final Widget child;
  final double maxWidth;

  const AwakenPageBody({
    super.key,
    required this.child,
    this.maxWidth = 1240,
  });

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final horizontalPadding = constraints.maxWidth >= 1024
            ? 28.0
            : constraints.maxWidth >= 680
                ? 22.0
                : 16.0;
        return Align(
          alignment: Alignment.topCenter,
          child: ConstrainedBox(
            constraints: BoxConstraints(maxWidth: maxWidth),
            child: Padding(
              padding: EdgeInsets.symmetric(horizontal: horizontalPadding),
              child: child,
            ),
          ),
        );
      },
    );
  }
}

/// Kartu permukaan bergaya shadcn/ui dengan border halus dan efek hover responsif.
class AwakenSurfaceCard extends StatefulWidget {
  final Widget child;
  final EdgeInsetsGeometry padding;
  final VoidCallback? onTap;
  final Color? borderColor;
  final Color? backgroundColor;
  final double radius;

  const AwakenSurfaceCard({
    super.key,
    required this.child,
    this.padding = const EdgeInsets.all(AwakenSpace.lg),
    this.onTap,
    this.borderColor,
    this.backgroundColor,
    this.radius = AwakenSpace.radiusLg,
  });

  @override
  State<AwakenSurfaceCard> createState() => _AwakenSurfaceCardState();
}

class _AwakenSurfaceCardState extends State<AwakenSurfaceCard> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final interactive = widget.onTap != null;
    final resolvedBg = widget.backgroundColor ??
        (_hovered && interactive ? t.surfaceElevated : t.surface);
    final resolvedBorder = widget.borderColor ??
        (_hovered && interactive ? t.borderStrong : t.border);

    return MouseRegion(
      cursor: interactive ? SystemMouseCursors.click : MouseCursor.defer,
      onEnter: interactive ? (_) => setState(() => _hovered = true) : null,
      onExit: interactive ? (_) => setState(() => _hovered = false) : null,
      child: AnimatedContainer(
        duration: AwakenSpace.fast,
        curve: Curves.easeOutCubic,
        decoration: BoxDecoration(
          color: resolvedBg,
          borderRadius: BorderRadius.circular(widget.radius),
          border: Border.all(color: resolvedBorder),
        ),
        child: Material(
          color: Colors.transparent,
          borderRadius: BorderRadius.circular(widget.radius),
          child: InkWell(
            onTap: widget.onTap,
            borderRadius: BorderRadius.circular(widget.radius),
            child: Padding(
              padding: widget.padding,
              child: widget.child,
            ),
          ),
        ),
      ),
    );
  }
}

/// Kartu Hero bergradien Obsidian Carbon untuk metrik utama seperti Total Saldo.
class AwakenHeroCard extends StatelessWidget {
  final Widget child;
  final EdgeInsetsGeometry padding;

  const AwakenHeroCard({
    super.key,
    required this.child,
    this.padding = const EdgeInsets.all(AwakenSpace.xl),
  });

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Container(
      decoration: BoxDecoration(
        gradient: LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: <Color>[t.heroStart, t.heroEnd],
        ),
        borderRadius: BorderRadius.circular(AwakenSpace.radiusXl),
        border: Border.all(
          color: t.isDark ? t.borderStrong : const Color(0xFF27272A),
        ),
        boxShadow: <BoxShadow>[
          BoxShadow(
            color: Colors.black.withValues(alpha: t.isDark ? 0.36 : 0.16),
            blurRadius: 22,
            offset: const Offset(0, 10),
          ),
        ],
      ),
      child: Padding(
        padding: padding,
        child: child,
      ),
    );
  }
}

/// Ikon vektor brand monokrom AWAKEN (`AwakenMark`) — paritas dengan Desktop Rust `IconKind::AwakenMark`.
class AwakenMark extends StatelessWidget {
  final double size;
  final bool showTile;

  const AwakenMark({
    super.key,
    this.size = 34,
    this.showTile = true,
  });

  @override
  Widget build(BuildContext context) {
    final strokeColor = showTile ? Colors.white : context.tokens.textPrimary;
    return SizedBox(
      width: size,
      height: size,
      child: CustomPaint(
        painter: _AwakenMarkPainter(
          showTile: showTile,
          strokeColor: strokeColor,
        ),
      ),
    );
  }
}

class _AwakenMarkPainter extends CustomPainter {
  final bool showTile;
  final Color strokeColor;

  const _AwakenMarkPainter({
    required this.showTile,
    required this.strokeColor,
  });

  @override
  void paint(Canvas canvas, Size size) {
    final f = size.shortestSide;
    final pad = showTile ? (f * 0.04).clamp(0.5, 4.0) : 0.0;
    final inner = f - pad * 2.0;

    if (showTile) {
      final r = inner * 0.235;
      final rrect = RRect.fromRectAndRadius(
        Rect.fromLTWH(pad, pad, inner, inner),
        Radius.circular(r),
      );
      canvas.drawRRect(
        rrect,
        Paint()
          ..color = const Color(0xFF0A0B0E)
          ..style = PaintingStyle.fill
          ..isAntiAlias = true,
      );
      canvas.drawRRect(
        RRect.fromRectAndRadius(
          Rect.fromLTWH(pad + 0.5, pad + 0.5, inner - 1.0, inner - 1.0),
          Radius.circular((r - 0.5).clamp(1.0, r)),
        ),
        Paint()
          ..color = Colors.white.withValues(alpha: 0.14)
          ..style = PaintingStyle.stroke
          ..strokeWidth = (f * 0.02).clamp(0.8, 1.5)
          ..isAntiAlias = true,
      );
    }

    final s = inner * 0.68;
    final cx = size.width * 0.5;
    final cy = size.height * 0.51;

    final arch = Path()
      ..moveTo(cx - s * 0.33, cy + s * 0.31)
      ..lineTo(cx - s * 0.045, cy - s * 0.24)
      ..quadraticBezierTo(cx, cy - s * 0.35, cx + s * 0.045, cy - s * 0.24)
      ..lineTo(cx + s * 0.33, cy + s * 0.31);

    canvas.drawPath(
      arch,
      Paint()
        ..color = strokeColor
        ..style = PaintingStyle.stroke
        ..strokeWidth = s * 0.21
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round
        ..isAntiAlias = true,
    );

    canvas.drawCircle(
      Offset(cx, cy + s * 0.23),
      s * 0.092,
      Paint()
        ..color = strokeColor
        ..style = PaintingStyle.fill
        ..isAntiAlias = true,
    );
  }

  @override
  bool shouldRepaint(covariant _AwakenMarkPainter oldDelegate) =>
      oldDelegate.showTile != showTile ||
      oldDelegate.strokeColor != strokeColor;
}

/// Pill status semantik dengan ikon vektor + label teks (tidak mengandalkan warna saja).
class AwakenStatusBadge extends StatelessWidget {
  final String label;
  final IconData? icon;
  final Color color;
  final Color? backgroundColor;
  final bool compact;

  const AwakenStatusBadge({
    super.key,
    required this.label,
    required this.color,
    this.icon,
    this.backgroundColor,
    this.compact = false,
  });

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final bg = backgroundColor ??
        color.withValues(alpha: t.isDark ? 0.18 : 0.12);
    final textColor = t.isDark ? t.textPrimary : color;

    return Semantics(
      label: label,
      child: Container(
        padding: EdgeInsets.symmetric(
          horizontal: compact ? 8 : 10,
          vertical: compact ? 4 : 6,
        ),
        decoration: BoxDecoration(
          color: bg,
          borderRadius: BorderRadius.circular(999),
          border: Border.all(color: color.withValues(alpha: 0.4)),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            if (icon != null) ...<Widget>[
              Icon(icon, size: compact ? 13 : 15, color: color),
              SizedBox(width: compact ? 4 : 6),
            ],
            Flexible(
              child: Text(
                label,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: compact ? 11.5 : 12,
                  fontWeight: FontWeight.w700,
                  color: textColor,
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Header bagian dengan lencana ikon berlatar lembut, judul, subjudul, dan aksi kanan opsional.
class AwakenSectionHeader extends StatelessWidget {
  final IconData icon;
  final String title;
  final String? subtitle;
  final Color? iconColor;
  final Widget? trailing;

  const AwakenSectionHeader({
    super.key,
    required this.icon,
    required this.title,
    this.subtitle,
    this.iconColor,
    this.trailing,
  });

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final color = iconColor ?? t.primary;

    return Row(
      crossAxisAlignment: CrossAxisAlignment.center,
      children: <Widget>[
        Container(
          width: 36,
          height: 36,
          decoration: BoxDecoration(
            color: color.withValues(alpha: t.isDark ? 0.18 : 0.12),
            borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
            border: Border.all(color: color.withValues(alpha: 0.28)),
          ),
          child: Icon(icon, size: 19, color: color),
        ),
        const SizedBox(width: AwakenSpace.md),
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              Text(
                title,
                style: Theme.of(context).textTheme.titleMedium?.copyWith(
                      fontWeight: FontWeight.w700,
                      color: t.textPrimary,
                    ),
              ),
              if (subtitle != null && subtitle!.isNotEmpty)
                Text(
                  subtitle!,
                  style: Theme.of(context).textTheme.bodySmall?.copyWith(
                        color: t.textMuted,
                      ),
                ),
            ],
          ),
        ),
        if (trailing != null) ...<Widget>[
          const SizedBox(width: AwakenSpace.sm),
          trailing!,
        ],
      ],
    );
  }
}

/// Kartu keadaan kosong yang informatif dan konsisten di seluruh modul.
class AwakenEmptyState extends StatelessWidget {
  final IconData icon;
  final String title;
  final String description;
  final Widget? action;
  final Color? iconColor;

  const AwakenEmptyState({
    super.key,
    required this.icon,
    required this.title,
    required this.description,
    this.action,
    this.iconColor,
  });

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final color = iconColor ?? t.primary;

    return AwakenSurfaceCard(
      padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 28),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          Container(
            width: 56,
            height: 56,
            decoration: BoxDecoration(
              color: color.withValues(alpha: t.isDark ? 0.18 : 0.12),
              borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
              border: Border.all(color: color.withValues(alpha: 0.25)),
            ),
            child: Icon(icon, size: 28, color: color),
          ),
          const SizedBox(height: AwakenSpace.lg),
          Text(
            title,
            textAlign: TextAlign.center,
            style: Theme.of(context).textTheme.titleMedium?.copyWith(
                  fontWeight: FontWeight.w700,
                ),
          ),
          const SizedBox(height: 6),
          ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 440),
            child: Text(
              description,
              textAlign: TextAlign.center,
              style: Theme.of(context).textTheme.bodySmall?.copyWith(
                    color: t.textSecondary,
                  ),
            ),
          ),
          if (action != null) ...<Widget>[
            const SizedBox(height: AwakenSpace.lg),
            action!,
          ],
        ],
      ),
    );
  }
}

/// Blok metrik ringkas dengan label atas uppercase dan angka tabular.
class AwakenMetricTile extends StatelessWidget {
  final String label;
  final String value;
  final IconData? icon;
  final Color? valueColor;
  final Color? backgroundColor;

  const AwakenMetricTile({
    super.key,
    required this.label,
    required this.value,
    this.icon,
    this.valueColor,
    this.backgroundColor,
  });

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
      decoration: BoxDecoration(
        color: backgroundColor ?? t.surfaceSubtle,
        borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
        border: Border.all(color: t.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Row(
            children: <Widget>[
              if (icon != null) ...<Widget>[
                Icon(icon, size: 14, color: valueColor ?? t.textMuted),
                const SizedBox(width: 6),
              ],
              Expanded(
                child: Text(
                  label.toUpperCase(),
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 11,
                    fontWeight: FontWeight.w700,
                    letterSpacing: 0.6,
                    color: t.textMuted,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 6),
          Text(
            value,
            style: AwakenTheme.tabular(
              Theme.of(context).textTheme.titleMedium?.copyWith(
                    fontWeight: FontWeight.w800,
                    color: valueColor ?? t.textPrimary,
                  ),
            ),
          ),
        ],
      ),
    );
  }
}
