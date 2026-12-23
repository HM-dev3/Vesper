import 'package:material_ui/material_ui.dart';

abstract final class AppColors {
  static bool _light = false;

  static void setLight(bool light) {
    _light = light;
  }

  static bool get isLight => _light;

  static Color get canvas =>
      _light ? const Color(0xFFFFFFFF) : const Color(0xFF000000);
  static Color get surface =>
      _light ? const Color(0xFFF4F4F6) : const Color(0xFF0B0B0D);
  static Color get subtle =>
      _light ? const Color(0xFFEAEAEF) : const Color(0xFF141418);
  static Color get glassTint =>
      _light ? const Color(0xFFEAEAEF) : const Color(0xFF1A1A20);
  static Color get hairline =>
      _light ? const Color(0x1A000000) : const Color(0x17FFFFFF);
  static Color get activeHairline =>
      _light ? const Color(0x2E000000) : const Color(0x3DFFFFFF);
  static Color get specular =>
      _light ? const Color(0x14000000) : const Color(0x24FFFFFF);

  static Color get activeFill =>
      _light ? const Color(0xFF000000) : const Color(0xFFFFFFFF);
  static Color get active =>
      _light ? const Color(0xFF1A1A1E) : const Color(0xFFF4F4F5);
  static Color get activePressed =>
      _light ? const Color(0xFF27272A) : const Color(0xFFE4E4E7);

  static Color get ink =>
      _light ? const Color(0xFF000000) : const Color(0xFFFFFFFF);
  static Color get textSecondary =>
      _light ? const Color(0xFF52525B) : const Color(0xFFA1A1AA);
  static Color get textMuted =>
      _light ? const Color(0xFF6B6B72) : const Color(0xFF52525B);

  static Color get live => ink;
  static Color get glow =>
      _light ? const Color(0xFF000000) : const Color(0xFFE4E4E7);
  static Color get caution =>
      _light ? const Color(0xFF52525B) : const Color(0xFFA1A1AA);
  static Color get alert => ink;
  static Color get alertBright => ink;

  static Color get onActive =>
      _light ? const Color(0xFFFFFFFF) : const Color(0xFF000000);

  static List<Color> get corePalette => [
    canvas,
    surface,
    subtle,
    glassTint,
    hairline,
    activeHairline,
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
  ];
}
