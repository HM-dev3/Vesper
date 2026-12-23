import 'package:material_ui/material_ui.dart';

import 'app_colors.dart';

abstract final class AppTypography {
  static const uiFamily = 'SpaceGrotesk';
  static const monoFamily = 'JetBrainsMono';

  static TextStyle ui(
    double size,
    FontWeight weight, {
    Color? color,
    double? height,
    double? letterSpacing,
  }) {
    return TextStyle(
      fontFamily: uiFamily,
      fontSize: size,
      fontWeight: weight,
      fontVariations: <FontVariation>[
        FontVariation('wght', weight.value.toDouble()),
      ],
      color: color ?? AppColors.ink,
      height: height,
      letterSpacing: letterSpacing,
    );
  }

  static TextStyle mono({
    double size = 13,
    FontWeight weight = FontWeight.w500,
    Color? color,
    double? letterSpacing,
    double? height,
  }) {
    return TextStyle(
      fontFamily: monoFamily,
      fontSize: size,
      fontWeight: weight,
      fontVariations: <FontVariation>[
        FontVariation('wght', weight.value.toDouble()),
      ],
      fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
      color: color ?? AppColors.ink,
      letterSpacing: letterSpacing,
      height: height ?? 1.25,
    );
  }

  static TextTheme textTheme() {
    return TextTheme(
      displayLarge: ui(56, FontWeight.w600, height: 1.02, letterSpacing: -1.8),
      displayMedium: ui(42, FontWeight.w600, height: 1.05, letterSpacing: -1.2),
      headlineLarge: ui(32, FontWeight.w600, height: 1.1, letterSpacing: -0.8),
      headlineMedium: ui(
        26,
        FontWeight.w600,
        height: 1.15,
        letterSpacing: -0.5,
      ),
      headlineSmall: ui(22, FontWeight.w600, height: 1.2, letterSpacing: -0.3),
      titleLarge: ui(19, FontWeight.w600),
      titleMedium: ui(16, FontWeight.w600),
      titleSmall: ui(14, FontWeight.w600, color: AppColors.textSecondary),
      bodyLarge: ui(15, FontWeight.w400, height: 1.5),
      bodyMedium: ui(
        14,
        FontWeight.w400,
        height: 1.45,
        color: AppColors.textSecondary,
      ),
      bodySmall: ui(
        12.5,
        FontWeight.w400,
        height: 1.4,
        color: AppColors.textMuted,
      ),
      labelLarge: ui(13, FontWeight.w600, letterSpacing: 0.2),
      labelMedium: ui(
        11,
        FontWeight.w600,
        letterSpacing: 0.9,
        color: AppColors.textSecondary,
      ),
      labelSmall: ui(
        10,
        FontWeight.w600,
        letterSpacing: 1.2,
        color: AppColors.textMuted,
      ),
    );
  }
}
