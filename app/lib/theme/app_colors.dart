import 'package:material_ui/material_ui.dart';

/// Monochrome liquid-glass palette: near-black canvas, white ink, frosted
/// translucent glass surfaces with bright white rims. No chromatic accents.
abstract final class AppColors {
  static bool _light = false;

  static void setLight(bool light) {
    _light = light;
  }

  static bool get isLight => _light;

  // Liquid-glass active states (monochrome: white on dark, black on light).
  static Color get accent =>
      _light ? const Color(0xFF000000) : const Color(0xFFFFFFFF);
  static Color get accentBright =>
      _light ? const Color(0xFF1A1A1E) : const Color(0xFFF4F4F5);
  static Color get accentDeep =>
      _light ? const Color(0xFF27272A) : const Color(0xFFC9C9D4);
  static Color get accentSoft => accent.withValues(alpha: _light ? 0.10 : 0.16);
  static Color get accentGlow => accent.withValues(alpha: _light ? 0.20 : 0.32);
  static Color get accentTint => accent.withValues(alpha: _light ? 0.06 : 0.10);

  // Canvas and glass fills.
  static Color get canvas =>
      _light ? const Color(0xFFF2F2F6) : const Color(0xFF030305);
  static Color get surface =>
      _light ? const Color(0xB8FFFFFF) : const Color(0x9914141A);
  static Color get subtle =>
      _light ? const Color(0x0D000000) : const Color(0x12FFFFFF);
  static Color get glassTint =>
      _light ? const Color(0x99FFFFFF) : const Color(0x1FFFFFFF);
  static Color get glassHigh =>
      _light ? const Color(0xD9FFFFFF) : const Color(0x8A1E1E26);
  static Color get glassMid =>
      _light ? const Color(0xA6FFFFFF) : const Color(0x661A1A22);
  static Color get glassLow =>
      _light ? const Color(0x80FFFFFF) : const Color(0x4D16161C);
  static Color get glassBorder =>
      _light ? const Color(0x1A000000) : const Color(0x2EFFFFFF);
  static Color get rimHighlight =>
      _light ? const Color(0x57FFFFFF) : const Color(0x73FFFFFF);
  static Color get hairline =>
      _light ? const Color(0x17000000) : const Color(0x24FFFFFF);
  static Color get activeHairline =>
      _light ? const Color(0x33000000) : const Color(0x57FFFFFF);
  static Color get specular =>
      _light ? const Color(0x1F000000) : const Color(0x47FFFFFF);

  static Color get activeFill => accent;
  static Color get active => accentBright;
  static Color get activePressed => accentDeep;

  // Typography inks.
  static Color get ink =>
      _light ? const Color(0xFF0E0E12) : const Color(0xFFFFFFFF);
  static Color get textSecondary =>
      _light ? const Color(0x9E0E0E12) : const Color(0x9EFFFFFF);
  static Color get textMuted =>
      _light ? const Color(0x660E0E12) : const Color(0x66FFFFFF);

  static Color get live => accent;
  static Color get glow => accent;
  static Color get caution =>
      _light ? const Color(0xFF52525B) : const Color(0xFFC9C9D4);
  static Color get alert => ink;
  static Color get alertBright => ink;

  static Color get onActive =>
      _light ? const Color(0xFFFFFFFF) : const Color(0xFF000000);

  // Glass control tokens (liquid toggle, lens, slider track).
  static Color get trackBg =>
      _light ? const Color(0x1A000000) : const Color(0x3DFFFFFF);
  static Color get thumbRim =>
      _light ? const Color(0x47000000) : const Color(0x94FFFFFF);
  static Color get offDot =>
      _light ? const Color(0x3D000000) : const Color(0x47FFFFFF);

  static List<Color> get corePalette => [
    canvas,
    surface,
    subtle,
    glassTint,
    glassHigh,
    glassMid,
    glassLow,
    glassBorder,
    rimHighlight,
    hairline,
    activeHairline,
    specular,
    activeFill,
    active,
    activePressed,
    ink,
    textSecondary,
    textMuted,
    live,
    glow,
    caution,
    alert,
    alertBright,
    onActive,
    accent,
    accentBright,
    accentDeep,
    accentSoft,
    accentGlow,
    accentTint,
    trackBg,
    thumbRim,
    offDot,
  ];
}
