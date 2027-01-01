import 'dart:ui';

import 'package:material_ui/material_ui.dart';

import '../theme/app_colors.dart';

/// Shared liquid-glass surface fill: frosted translucent gradient with a
/// thin rim, either neutral glass or bright monochrome active glass.
LinearGradient liquidGlassGradient({bool strong = false, bool accent = false}) {
  if (accent) {
    return LinearGradient(
      begin: Alignment.topLeft,
      end: Alignment.bottomRight,
      colors: [
        AppColors.accentBright.withValues(alpha: 0.42),
        AppColors.accent.withValues(alpha: 0.34),
        AppColors.accentDeep.withValues(alpha: 0.30),
      ],
      stops: const [0, 0.52, 1],
    );
  }
  final high = strong ? AppColors.glassHigh : AppColors.glassMid;
  final mid = strong ? AppColors.glassMid : AppColors.glassLow;
  final low = strong
      ? AppColors.glassLow
      : AppColors.glassLow.withValues(alpha: 0.16);
  return LinearGradient(
    begin: Alignment.topLeft,
    end: Alignment.bottomRight,
    colors: [high, mid, low],
    stops: const [0, 0.5, 1],
  );
}

BoxDecoration liquidGlassDecoration({
  double radius = 24,
  Color? tint,
  BoxBorder? border,
  bool strong = false,
  bool accent = false,
}) {
  final borderRadius = radius > 0 ? BorderRadius.circular(radius) : null;
  final rimBorder =
      border ??
      Border.all(
        color: accent
            ? AppColors.accentBright.withValues(alpha: 0.6)
            : AppColors.glassBorder,
        width: 1,
      );
  if (tint != null) {
    return BoxDecoration(
      color: tint,
      borderRadius: borderRadius,
      border: rimBorder,
    );
  }
  return BoxDecoration(
    gradient: liquidGlassGradient(strong: strong, accent: accent),
    borderRadius: borderRadius,
    border: rimBorder,
  );
}

/// Opaque bright (dark theme) / ink (light theme) gradient for primary
/// action pills; pair with [AppColors.onActive] foreground.
LinearGradient liquidGlassSolidGradient() {
  return LinearGradient(
    begin: Alignment.topLeft,
    end: Alignment.bottomRight,
    colors: [AppColors.accentBright, AppColors.accent, AppColors.accentDeep],
    stops: const [0, 0.5, 1],
  );
}

/// Paints the bright top-left liquid rim and top sheen over a glass surface.
class LiquidGlassRimPainter extends CustomPainter {
  const LiquidGlassRimPainter({
    required this.radius,
    this.accent = false,
    this.opacity = 1.0,
  });

  final double radius;
  final bool accent;
  final double opacity;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.isEmpty) {
      return;
    }
    final clamped = radius > size.shortestSide / 2
        ? size.shortestSide / 2
        : radius;
    final rrect = RRect.fromRectAndRadius(
      Offset.zero & size,
      Radius.circular(clamped),
    );
    final rimColors = accent
        ? <Color>[
            Colors.white.withValues(alpha: 0.58 * opacity),
            Colors.white.withValues(alpha: 0.28 * opacity),
            Colors.white.withValues(alpha: 0.20 * opacity),
          ]
        : <Color>[
            AppColors.rimHighlight.withValues(alpha: 0.46 * opacity),
            AppColors.specular.withValues(alpha: 0.22 * opacity),
            AppColors.glassBorder.withValues(alpha: 0.42 * opacity),
          ];
    final rim = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.2
      ..shader = LinearGradient(
        begin: Alignment.topLeft,
        end: Alignment.bottomRight,
        colors: rimColors,
        stops: const [0, 0.45, 1],
      ).createShader(Offset.zero & size);
    final sheen = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.4
      ..shader = LinearGradient(
        begin: Alignment.topCenter,
        end: Alignment.center,
        colors: <Color>[
          Colors.white.withValues(
            alpha: (AppColors.isLight ? 0.6 : 0.34) * opacity,
          ),
          Colors.white.withValues(alpha: 0),
        ],
      ).createShader(Offset.zero & size);
    canvas.save();
    canvas.clipRRect(rrect);
    canvas.drawRRect(rrect.deflate(0.8), rim);
    canvas.drawRRect(rrect.deflate(1.7), sheen);
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant LiquidGlassRimPainter oldDelegate) {
    return oldDelegate.radius != radius ||
        oldDelegate.accent != accent ||
        oldDelegate.opacity != opacity;
  }
}

class GlassPanel extends StatelessWidget {
  const GlassPanel({
    super.key,
    required this.child,
    this.padding = const EdgeInsets.all(20),
    this.radius = 24,
    this.blurSigma = 14,
    this.tint,
    this.border,
    this.clipBehavior = Clip.antiAlias,
    this.accent = false,
    this.shadow = false,
  });

  final Widget child;
  final EdgeInsetsGeometry padding;
  final double radius;
  final double blurSigma;
  final Color? tint;
  final BoxBorder? border;
  final Clip clipBehavior;
  final bool accent;
  final bool shadow;

  @override
  Widget build(BuildContext context) {
    final shape = BorderRadius.circular(radius);
    Widget surface = DecoratedBox(
      decoration: liquidGlassDecoration(
        radius: radius,
        tint: tint,
        border: border,
        accent: accent,
      ),
      child: Padding(padding: padding, child: child),
    );
    if (blurSigma > 0) {
      surface = BackdropFilter(
        filter: ImageFilter.blur(
          sigmaX: blurSigma,
          sigmaY: blurSigma,
          tileMode: TileMode.clamp,
        ),
        child: surface,
      );
    }
    surface = ClipRRect(
      borderRadius: shape,
      clipBehavior: clipBehavior,
      child: CustomPaint(
        foregroundPainter: LiquidGlassRimPainter(
          radius: radius,
          accent: accent,
        ),
        child: surface,
      ),
    );
    if (shadow) {
      surface = DecoratedBox(
        decoration: BoxDecoration(
          borderRadius: shape,
          boxShadow: [
            BoxShadow(
              color: Colors.black.withValues(
                alpha: AppColors.isLight ? 0.12 : 0.38,
              ),
              blurRadius: 26,
              offset: const Offset(0, 12),
            ),
          ],
        ),
        child: surface,
      );
    }
    return surface;
  }
}

class GlassChrome extends StatelessWidget {
  const GlassChrome({
    super.key,
    required this.child,
    this.radius = 32,
    this.padding = EdgeInsets.zero,
    this.blurSigma = 24,
    this.shadow = true,
  });

  final Widget child;
  final double radius;
  final EdgeInsetsGeometry padding;
  final double blurSigma;
  final bool shadow;

  @override
  Widget build(BuildContext context) {
    final shape = BorderRadius.circular(radius);
    Widget surface = DecoratedBox(
      decoration: liquidGlassDecoration(radius: radius, strong: true),
      child: Padding(padding: padding, child: child),
    );
    if (blurSigma > 0) {
      surface = BackdropFilter(
        filter: ImageFilter.blur(
          sigmaX: blurSigma,
          sigmaY: blurSigma,
          tileMode: TileMode.clamp,
        ),
        child: surface,
      );
    }
    surface = ClipRRect(
      borderRadius: shape,
      clipBehavior: Clip.antiAlias,
      child: CustomPaint(
        foregroundPainter: LiquidGlassRimPainter(radius: radius),
        child: surface,
      ),
    );
    if (shadow) {
      surface = DecoratedBox(
        decoration: BoxDecoration(
          borderRadius: shape,
          boxShadow: [
            BoxShadow(
              color: Colors.black.withValues(
                alpha: AppColors.isLight ? 0.14 : 0.42,
              ),
              blurRadius: 28,
              offset: const Offset(0, 14),
            ),
          ],
        ),
        child: surface,
      );
    }
    return surface;
  }
}
