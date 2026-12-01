import 'package:flutter/material.dart';

/// Token desain semantik AWAKEN untuk mode Gelap dan Terang dengan kontras WCAG AA (>= 4.5:1).
@immutable
class AwakenTokens extends ThemeExtension<AwakenTokens> {
  final Color canvas;
  final Color surface;
  final Color surfaceElevated;
  final Color surfaceSubtle;
  final Color border;
  final Color borderStrong;
  final Color primary;
  final Color primarySoft;
  final Color onPrimary;
  final Color accent;
  final Color accentSoft;
  final Color warning;
  final Color warningSoft;
  final Color danger;
  final Color dangerSoft;
  final Color textPrimary;
  final Color textSecondary;
  final Color textMuted;
  final Color heroStart;
  final Color heroEnd;
  final bool isDark;

  const AwakenTokens({
    required this.canvas,
    required this.surface,
    required this.surfaceElevated,
    required this.surfaceSubtle,
    required this.border,
    required this.borderStrong,
    required this.primary,
    required this.primarySoft,
    required this.onPrimary,
    required this.accent,
    required this.accentSoft,
    required this.warning,
    required this.warningSoft,
    required this.danger,
    required this.dangerSoft,
    required this.textPrimary,
    required this.textSecondary,
    required this.textMuted,
    required this.heroStart,
    required this.heroEnd,
    required this.isDark,
  });

  static const AwakenTokens dark = AwakenTokens(
    canvas: Color(0xFF0B1120),
    surface: Color(0xFF131C31),
    surfaceElevated: Color(0xFF1B2742),
    surfaceSubtle: Color(0xFF0F172A),
    border: Color(0xFF26334D),
    borderStrong: Color(0xFF334569),
    primary: Color(0xFF3B82F6),
    primarySoft: Color(0xFF1E3A8A),
    onPrimary: Color(0xFFFFFFFF),
    accent: Color(0xFF10B981),
    accentSoft: Color(0xFF064E3B),
    warning: Color(0xFFF59E0B),
    warningSoft: Color(0xFF78350F),
    danger: Color(0xFFEF4444),
    dangerSoft: Color(0xFF7F1D1D),
    textPrimary: Color(0xFFF8FAFC),
    textSecondary: Color(0xFFCBD5E1),
    textMuted: Color(0xFF94A3B8),
    heroStart: Color(0xFF1E3A8A),
    heroEnd: Color(0xFF0F172A),
    isDark: true,
  );

  static const AwakenTokens light = AwakenTokens(
    canvas: Color(0xFFF3F6FB),
    surface: Color(0xFFFFFFFF),
    surfaceElevated: Color(0xFFF8FAFC),
    surfaceSubtle: Color(0xFFEEF2F7),
    border: Color(0xFFDCE3EE),
    borderStrong: Color(0xFFC4D0E2),
    primary: Color(0xFF1D4ED8),
    primarySoft: Color(0xFFDBEAFE),
    onPrimary: Color(0xFFFFFFFF),
    accent: Color(0xFF059669),
    accentSoft: Color(0xFFD1FAE5),
    warning: Color(0xFFD97706),
    warningSoft: Color(0xFFFEF3C7),
    danger: Color(0xFFDC2626),
    dangerSoft: Color(0xFFFEE2E2),
    textPrimary: Color(0xFF0F172A),
    textSecondary: Color(0xFF334155),
    textMuted: Color(0xFF475569),
    heroStart: Color(0xFF1E40AF),
    heroEnd: Color(0xFF1D4ED8),
    isDark: false,
  );

  @override
  AwakenTokens copyWith({
    Color? canvas,
    Color? surface,
    Color? surfaceElevated,
    Color? surfaceSubtle,
    Color? border,
    Color? borderStrong,
    Color? primary,
    Color? primarySoft,
    Color? onPrimary,
    Color? accent,
    Color? accentSoft,
    Color? warning,
    Color? warningSoft,
    Color? danger,
    Color? dangerSoft,
    Color? textPrimary,
    Color? textSecondary,
    Color? textMuted,
    Color? heroStart,
    Color? heroEnd,
    bool? isDark,
  }) {
    return AwakenTokens(
      canvas: canvas ?? this.canvas,
      surface: surface ?? this.surface,
      surfaceElevated: surfaceElevated ?? this.surfaceElevated,
      surfaceSubtle: surfaceSubtle ?? this.surfaceSubtle,
      border: border ?? this.border,
      borderStrong: borderStrong ?? this.borderStrong,
      primary: primary ?? this.primary,
      primarySoft: primarySoft ?? this.primarySoft,
      onPrimary: onPrimary ?? this.onPrimary,
      accent: accent ?? this.accent,
      accentSoft: accentSoft ?? this.accentSoft,
      warning: warning ?? this.warning,
      warningSoft: warningSoft ?? this.warningSoft,
      danger: danger ?? this.danger,
      dangerSoft: dangerSoft ?? this.dangerSoft,
      textPrimary: textPrimary ?? this.textPrimary,
      textSecondary: textSecondary ?? this.textSecondary,
      textMuted: textMuted ?? this.textMuted,
      heroStart: heroStart ?? this.heroStart,
      heroEnd: heroEnd ?? this.heroEnd,
      isDark: isDark ?? this.isDark,
    );
  }

  @override
  AwakenTokens lerp(ThemeExtension<AwakenTokens>? other, double t) {
    if (other is! AwakenTokens) return this;
    return AwakenTokens(
      canvas: Color.lerp(canvas, other.canvas, t)!,
      surface: Color.lerp(surface, other.surface, t)!,
      surfaceElevated: Color.lerp(surfaceElevated, other.surfaceElevated, t)!,
      surfaceSubtle: Color.lerp(surfaceSubtle, other.surfaceSubtle, t)!,
      border: Color.lerp(border, other.border, t)!,
      borderStrong: Color.lerp(borderStrong, other.borderStrong, t)!,
      primary: Color.lerp(primary, other.primary, t)!,
      primarySoft: Color.lerp(primarySoft, other.primarySoft, t)!,
      onPrimary: Color.lerp(onPrimary, other.onPrimary, t)!,
      accent: Color.lerp(accent, other.accent, t)!,
      accentSoft: Color.lerp(accentSoft, other.accentSoft, t)!,
      warning: Color.lerp(warning, other.warning, t)!,
      warningSoft: Color.lerp(warningSoft, other.warningSoft, t)!,
      danger: Color.lerp(danger, other.danger, t)!,
      dangerSoft: Color.lerp(dangerSoft, other.dangerSoft, t)!,
      textPrimary: Color.lerp(textPrimary, other.textPrimary, t)!,
      textSecondary: Color.lerp(textSecondary, other.textSecondary, t)!,
      textMuted: Color.lerp(textMuted, other.textMuted, t)!,
      heroStart: Color.lerp(heroStart, other.heroStart, t)!,
      heroEnd: Color.lerp(heroEnd, other.heroEnd, t)!,
      isDark: t < 0.5 ? isDark : other.isDark,
    );
  }
}

/// Konstanta ritme spasi, radius, dan durasi animasi AWAKEN.
abstract final class AwakenSpace {
  static const double xs = 4;
  static const double sm = 8;
  static const double md = 12;
  static const double lg = 16;
  static const double xl = 20;
  static const double xxl = 24;
  static const double xxxl = 32;

  static const double radiusSm = 10;
  static const double radiusMd = 14;
  static const double radiusLg = 18;
  static const double radiusXl = 22;

  static const Duration fast = Duration(milliseconds: 120);
  static const Duration normal = Duration(milliseconds: 220);
  static const Duration slow = Duration(milliseconds: 300);
}

/// Akses cepat token semantik dari [BuildContext].
extension AwakenThemeContext on BuildContext {
  AwakenTokens get tokens =>
      Theme.of(this).extension<AwakenTokens>() ?? AwakenTokens.light;
}

/// Pembangun `ThemeData` Material 3 yang kohesif untuk AWAKEN.
abstract final class AwakenTheme {
  static TextStyle tabular(TextStyle? base) {
    return (base ?? const TextStyle()).copyWith(
      fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
    );
  }

  static ThemeData build(Brightness brightness) {
    final isDark = brightness == Brightness.dark;
    final t = isDark ? AwakenTokens.dark : AwakenTokens.light;

    final colorScheme = ColorScheme(
      brightness: brightness,
      primary: t.primary,
      onPrimary: t.onPrimary,
      primaryContainer: t.primarySoft,
      onPrimaryContainer: t.isDark ? t.textPrimary : const Color(0xFF1E3A8A),
      secondary: t.accent,
      onSecondary: const Color(0xFFFFFFFF),
      secondaryContainer: t.accentSoft,
      onSecondaryContainer: t.isDark ? t.textPrimary : const Color(0xFF064E3B),
      tertiary: t.warning,
      onTertiary: const Color(0xFF0F172A),
      tertiaryContainer: t.warningSoft,
      onTertiaryContainer: t.textPrimary,
      error: t.danger,
      onError: const Color(0xFFFFFFFF),
      errorContainer: t.dangerSoft,
      onErrorContainer: t.textPrimary,
      surface: t.surface,
      onSurface: t.textPrimary,
      onSurfaceVariant: t.textSecondary,
      outline: t.borderStrong,
      outlineVariant: t.border,
      surfaceContainerLowest: t.canvas,
      surfaceContainerLow: t.surfaceSubtle,
      surfaceContainer: t.surface,
      surfaceContainerHigh: t.surfaceElevated,
      surfaceContainerHighest: t.surfaceElevated,
      shadow: const Color(0xFF000000),
      scrim: const Color(0xFF000000),
      inverseSurface:
          isDark ? const Color(0xFFF8FAFC) : const Color(0xFF0F172A),
      onInverseSurface:
          isDark ? const Color(0xFF0F172A) : const Color(0xFFF8FAFC),
      inversePrimary: t.primary,
    );

    final baseText =
        (isDark ? Typography.material2021().white : Typography.material2021().black)
            .apply(
      bodyColor: t.textPrimary,
      displayColor: t.textPrimary,
    );

    final textTheme = baseText.copyWith(
      headlineMedium: baseText.headlineMedium?.copyWith(
        fontWeight: FontWeight.w800,
        letterSpacing: -0.5,
      ),
      titleLarge: baseText.titleLarge?.copyWith(
        fontWeight: FontWeight.w700,
        letterSpacing: -0.3,
      ),
      titleMedium: baseText.titleMedium?.copyWith(
        fontWeight: FontWeight.w700,
        letterSpacing: -0.15,
      ),
      titleSmall: baseText.titleSmall?.copyWith(
        fontWeight: FontWeight.w600,
      ),
      bodyMedium: baseText.bodyMedium?.copyWith(
        color: t.textPrimary,
        height: 1.45,
      ),
      bodySmall: baseText.bodySmall?.copyWith(
        color: t.textSecondary,
        height: 1.4,
      ),
      labelMedium: baseText.labelMedium?.copyWith(
        color: t.textMuted,
        fontWeight: FontWeight.w600,
      ),
    );

    return ThemeData(
      useMaterial3: true,
      brightness: brightness,
      colorScheme: colorScheme,
      scaffoldBackgroundColor: t.canvas,
      textTheme: textTheme,
      extensions: <ThemeExtension<dynamic>>[t],
      dividerTheme: DividerThemeData(
        color: t.border,
        thickness: 1,
        space: 1,
      ),
      cardTheme: CardThemeData(
        color: t.surface,
        elevation: 0,
        margin: EdgeInsets.zero,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(AwakenSpace.radiusLg),
          side: BorderSide(color: t.border),
        ),
      ),
      appBarTheme: AppBarTheme(
        centerTitle: false,
        elevation: 0,
        scrolledUnderElevation: 0,
        backgroundColor: t.canvas,
        foregroundColor: t.textPrimary,
        surfaceTintColor: Colors.transparent,
        titleTextStyle: TextStyle(
          fontSize: 20,
          fontWeight: FontWeight.w800,
          letterSpacing: -0.3,
          color: t.textPrimary,
        ),
      ),
      inputDecorationTheme: InputDecorationTheme(
        filled: true,
        fillColor: t.surfaceSubtle,
        contentPadding: const EdgeInsets.symmetric(
          horizontal: 14,
          vertical: 14,
        ),
        labelStyle: TextStyle(color: t.textSecondary),
        hintStyle: TextStyle(color: t.textMuted),
        enabledBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
          borderSide: BorderSide(color: t.border),
        ),
        focusedBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
          borderSide: BorderSide(color: t.primary, width: 1.6),
        ),
        errorBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
          borderSide: BorderSide(color: t.danger),
        ),
        focusedErrorBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
          borderSide: BorderSide(color: t.danger, width: 1.6),
        ),
      ),
      filledButtonTheme: FilledButtonThemeData(
        style: FilledButton.styleFrom(
          minimumSize: const Size(0, 44),
          padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 12),
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
          ),
          textStyle: const TextStyle(fontWeight: FontWeight.w600),
        ),
      ),
      outlinedButtonTheme: OutlinedButtonThemeData(
        style: OutlinedButton.styleFrom(
          minimumSize: const Size(0, 44),
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
          side: BorderSide(color: t.borderStrong),
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
          ),
          textStyle: const TextStyle(fontWeight: FontWeight.w600),
        ),
      ),
      textButtonTheme: TextButtonThemeData(
        style: TextButton.styleFrom(
          minimumSize: const Size(0, 40),
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
          ),
          textStyle: const TextStyle(fontWeight: FontWeight.w600),
        ),
      ),
      segmentedButtonTheme: SegmentedButtonThemeData(
        style: ButtonStyle(
          backgroundColor: WidgetStateProperty.resolveWith((states) {
            if (states.contains(WidgetState.selected)) {
              return t.primarySoft;
            }
            return t.surface;
          }),
          foregroundColor: WidgetStateProperty.resolveWith((states) {
            if (states.contains(WidgetState.selected)) {
              return t.isDark ? t.textPrimary : t.primary;
            }
            return t.textSecondary;
          }),
          side: WidgetStatePropertyAll(BorderSide(color: t.border)),
          shape: WidgetStatePropertyAll(
            RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
            ),
          ),
          padding: const WidgetStatePropertyAll(
            EdgeInsets.symmetric(horizontal: 14, vertical: 10),
          ),
        ),
      ),
      chipTheme: ChipThemeData(
        backgroundColor: t.surfaceSubtle,
        selectedColor: t.primarySoft,
        side: BorderSide(color: t.border),
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(AwakenSpace.radiusSm),
        ),
        labelStyle: TextStyle(
          color: t.textPrimary,
          fontSize: 12.5,
          fontWeight: FontWeight.w600,
        ),
      ),
      dialogTheme: DialogThemeData(
        backgroundColor: t.surface,
        surfaceTintColor: Colors.transparent,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(AwakenSpace.radiusXl),
          side: BorderSide(color: t.border),
        ),
      ),
      bottomSheetTheme: BottomSheetThemeData(
        backgroundColor: t.surface,
        surfaceTintColor: Colors.transparent,
        shape: RoundedRectangleBorder(
          borderRadius: const BorderRadius.vertical(
            top: Radius.circular(AwakenSpace.radiusXl),
          ),
          side: BorderSide(color: t.border),
        ),
      ),
      navigationBarTheme: NavigationBarThemeData(
        backgroundColor: t.surface,
        indicatorColor: t.primarySoft,
        surfaceTintColor: Colors.transparent,
        labelTextStyle: WidgetStateProperty.resolveWith((states) {
          final selected = states.contains(WidgetState.selected);
          return TextStyle(
            fontSize: 12,
            fontWeight: selected ? FontWeight.w700 : FontWeight.w500,
            color: selected
                ? (t.isDark ? t.textPrimary : t.primary)
                : t.textMuted,
          );
        }),
      ),
      snackBarTheme: SnackBarThemeData(
        behavior: SnackBarBehavior.floating,
        backgroundColor:
            isDark ? const Color(0xFF1E293B) : const Color(0xFF0F172A),
        contentTextStyle: const TextStyle(color: Color(0xFFF8FAFC)),
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
        ),
      ),
      floatingActionButtonTheme: FloatingActionButtonThemeData(
        backgroundColor: t.primary,
        foregroundColor: t.onPrimary,
        elevation: 2,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(AwakenSpace.radiusMd),
        ),
      ),
    );
  }
}
