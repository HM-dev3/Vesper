import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../theme/app_colors.dart';

/// Liquid-glass canvas: near-black backdrop with a soft radial glow at
/// 35%/45% and a large low-contrast wordmark.
class ObsidianBackdrop extends StatelessWidget {
  const ObsidianBackdrop({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: AppColors.canvas,
      child: CustomPaint(
        painter: _LiquidBackdropPainter(light: AppColors.isLight),
        child: child,
      ),
    );
  }
}

class _LiquidBackdropPainter extends CustomPainter {
  const _LiquidBackdropPainter({required this.light});

  final bool light;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.isEmpty) {
      return;
    }
    final w = size.width;
    final h = size.height;
    final rect = Offset.zero & size;
    canvas.drawRect(rect, Paint()..color = AppColors.canvas);

    final glowCenter = Offset(w * 0.35, h * 0.45);
    final glowRect = Rect.fromCircle(
      center: glowCenter,
      radius: math.min(w, h) * 0.42,
    );
    canvas.drawRect(
      rect,
      Paint()
        ..shader = RadialGradient(
          colors: [
            AppColors.glow.withValues(alpha: light ? 0.06 : 0.10),
            AppColors.glow.withValues(alpha: light ? 0.02 : 0.04),
            AppColors.glow.withValues(alpha: 0),
          ],
          stops: const [0, 0.42, 1],
        ).createShader(glowRect),
    );

    final titleSize = math.max(36.0, math.min(w * 0.09, 118.0));
    _paintWatermark(
      canvas,
      'VESPER',
      Offset(w * 0.5, h * 0.42),
      titleSize,
      fillColor: AppColors.ink.withValues(alpha: light ? 0.08 : 0.09),
    );
  }

  void _paintWatermark(
    Canvas canvas,
    String text,
    Offset center,
    double fontSize, {
    Color? fillColor,
    Color? strokeColor,
  }) {
    final style = TextStyle(
      fontFamily: 'SpaceGrotesk',
      fontSize: fontSize,
      fontWeight: FontWeight.w800,
      fontVariations: const [FontVariation('wght', 800)],
      letterSpacing: fontSize * 0.06,
      color: strokeColor == null ? fillColor : null,
      foreground: strokeColor == null
          ? null
          : (Paint()
              ..style = PaintingStyle.stroke
              ..strokeWidth = 1.2
              ..color = strokeColor),
    );
    final painter = TextPainter(
      text: TextSpan(text: text, style: style),
      textDirection: TextDirection.ltr,
    )..layout();
    painter.paint(
      canvas,
      Offset(center.dx - painter.width / 2, center.dy - painter.height / 2),
    );
  }

  @override
  bool shouldRepaint(covariant _LiquidBackdropPainter oldDelegate) {
    return oldDelegate.light != light;
  }
}
