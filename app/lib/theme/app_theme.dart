import 'package:material_ui/material_ui.dart';

import 'app_colors.dart';
import 'app_typography.dart';

ThemeData buildAppTheme() {
  final scheme = ColorScheme(
    brightness: AppColors.isLight ? Brightness.light : Brightness.dark,
    primary: AppColors.activeFill,
    onPrimary: AppColors.onActive,
    secondary: AppColors.ink,
    onSecondary: AppColors.canvas,
    tertiary: AppColors.caution,
    onTertiary: AppColors.canvas,
    error: AppColors.alert,
    onError: AppColors.onActive,
    surface: AppColors.canvas,
    onSurface: AppColors.ink,
  );

  final base = ThemeData(
    useMaterial3: true,
    brightness: scheme.brightness,
    colorScheme: scheme,
    scaffoldBackgroundColor: AppColors.canvas,
    canvasColor: AppColors.canvas,
    splashFactory: InkSparkle.splashFactory,
  );

  return base.copyWith(
    textTheme: AppTypography.textTheme().apply(
      bodyColor: AppColors.ink,
      displayColor: AppColors.ink,
    ),
    iconTheme: IconThemeData(color: AppColors.ink, size: 20),
    dividerTheme: DividerThemeData(
      color: AppColors.hairline,
      thickness: 1,
      space: 1,
    ),
    switchTheme: SwitchThemeData(
      thumbColor: WidgetStateProperty.resolveWith((states) {
        return states.contains(WidgetState.selected)
            ? AppColors.onActive
            : AppColors.textSecondary;
      }),
      trackColor: WidgetStateProperty.resolveWith((states) {
        return states.contains(WidgetState.selected)
            ? AppColors.activeFill
            : AppColors.subtle;
      }),
      trackOutlineColor: WidgetStateProperty.resolveWith((states) {
        return states.contains(WidgetState.selected)
            ? AppColors.active
            : AppColors.hairline;
      }),
      overlayColor: WidgetStateProperty.all(
        AppColors.activeFill.withValues(alpha: 0.12),
      ),
    ),
    progressIndicatorTheme: ProgressIndicatorThemeData(
      color: AppColors.ink,
      linearTrackColor: AppColors.subtle,
      circularTrackColor: AppColors.subtle,
    ),
    snackBarTheme: SnackBarThemeData(
      behavior: SnackBarBehavior.floating,
      backgroundColor: AppColors.surface,
      contentTextStyle: AppTypography.ui(13, FontWeight.w400),
      actionTextColor: AppColors.ink,
      elevation: 0,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(12),
        side: BorderSide(color: AppColors.hairline),
      ),
    ),
    tooltipTheme: TooltipThemeData(
      decoration: BoxDecoration(
        color: AppColors.surface,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: AppColors.hairline),
      ),
      textStyle: AppTypography.ui(12, FontWeight.w400),
    ),
    textSelectionTheme: TextSelectionThemeData(
      cursorColor: AppColors.ink,
      selectionColor: AppColors.activeFill.withValues(alpha: 0.30),
      selectionHandleColor: AppColors.ink,
    ),
    scrollbarTheme: ScrollbarThemeData(
      thumbColor: WidgetStateProperty.all(
        AppColors.textMuted.withValues(alpha: 0.55),
      ),
      radius: const Radius.circular(8),
      thickness: WidgetStateProperty.all(5),
    ),
    bottomSheetTheme: BottomSheetThemeData(
      backgroundColor: AppColors.surface,
      surfaceTintColor: Colors.transparent,
      modalBarrierColor: const Color(0xB3000000),
    ),
  );
}
