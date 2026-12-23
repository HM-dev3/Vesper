import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../core/social_links.dart';
import '../theme/app_colors.dart';

class SocialMedallion extends StatelessWidget {
  const SocialMedallion({
    super.key,
    required this.link,
    this.size = 42,
    this.opener = openSocialUrl,
  });

  final SocialLink link;
  final double size;
  final SocialLinkOpener opener;

  Future<void> _open() async {
    HapticFeedback.lightImpact();
    await opener(link.url);
  }

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: link.name,
      child: Material(
        color: Colors.transparent,
        child: InkWell(
          onTap: _open,
          customBorder: const CircleBorder(),
          splashColor: AppColors.activeFill.withValues(alpha: 0.16),
          highlightColor: AppColors.activeFill.withValues(alpha: 0.07),
          child: Ink(
            width: size,
            height: size,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              gradient: LinearGradient(
                begin: Alignment.topLeft,
                end: Alignment.bottomRight,
                colors: [
                  AppColors.glassTint.withValues(alpha: 0.92),
                  AppColors.surface,
                ],
              ),
              border: Border.all(
                color: AppColors.activeHairline,
                width: 0.8,
              ),
            ),
            child: Stack(
              alignment: Alignment.center,
              children: [
                Positioned.fill(
                  child: IgnorePointer(
                    child: CustomPaint(
                      painter: _RimPainter(color: AppColors.specular),
                    ),
                  ),
                ),
                CustomPaint(
                  size: Size.square(size * 0.5),
                  painter: SocialGlyphPainter(
                    platform: link.platform,
                    color: AppColors.ink,
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _RimPainter extends CustomPainter {
  const _RimPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final rect = (Offset.zero & size).deflate(0.9);
    canvas.drawArc(
      rect,
      -math.pi * 0.86,
      math.pi * 0.72,
      false,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1
        ..strokeCap = StrokeCap.round
        ..color = color,
    );
  }

  @override
  bool shouldRepaint(covariant _RimPainter oldDelegate) =>
      oldDelegate.color != color;
}

class SocialGlyphPainter extends CustomPainter {
  const SocialGlyphPainter({required this.platform, required this.color});

  final SocialPlatform platform;
  final Color color;

  static final Path _github = Path()
    ..moveTo(12, 0.297)
    ..cubicTo(5.37, 0.297, 0, 5.67, 0, 12.297)
    ..cubicTo(0, 17.6, 3.438, 22.097, 8.205, 23.682)
    ..cubicTo(8.805, 23.795, 9.025, 23.424, 9.025, 23.105)
    ..cubicTo(9.025, 22.82, 9.015, 22.065, 9.01, 21.065)
    ..cubicTo(5.672, 21.789, 4.968, 19.455, 4.968, 19.455)
    ..cubicTo(4.422, 18.07, 3.633, 17.7, 3.633, 17.7)
    ..cubicTo(2.546, 16.956, 3.717, 16.971, 3.717, 16.971)
    ..cubicTo(4.922, 17.055, 5.555, 18.207, 5.555, 18.207)
    ..cubicTo(6.625, 20.042, 8.364, 19.512, 9.05, 19.205)
    ..cubicTo(9.158, 18.429, 9.467, 17.9, 9.81, 17.6)
    ..cubicTo(7.145, 17.3, 4.344, 16.268, 4.344, 11.67)
    ..cubicTo(4.344, 10.36, 4.809, 9.29, 5.579, 8.45)
    ..cubicTo(5.444, 8.147, 5.039, 6.927, 5.684, 5.274)
    ..cubicTo(5.684, 5.274, 6.689, 4.952, 8.984, 6.504)
    ..cubicTo(9.944, 6.237, 10.964, 6.105, 11.984, 6.099)
    ..cubicTo(13.004, 6.105, 14.024, 6.237, 14.984, 6.504)
    ..cubicTo(17.264, 4.952, 18.269, 5.274, 18.269, 5.274)
    ..cubicTo(18.914, 6.927, 18.509, 8.147, 18.389, 8.45)
    ..cubicTo(19.154, 9.29, 19.619, 10.36, 19.619, 11.67)
    ..cubicTo(19.619, 16.28, 16.814, 17.295, 14.144, 17.59)
    ..cubicTo(14.564, 17.95, 14.954, 18.686, 14.954, 19.81)
    ..cubicTo(14.954, 21.416, 14.939, 22.706, 14.939, 23.096)
    ..cubicTo(14.939, 23.411, 15.149, 23.786, 15.764, 23.666)
    ..cubicTo(20.565, 22.092, 24, 17.592, 24, 12.297)
    ..cubicTo(24, 5.67, 18.627, 0.297, 12, 0.297)
    ..close();

  static final Path _x = Path()
    ..moveTo(18.901, 1.153)
    ..lineTo(22.581, 1.153)
    ..lineTo(14.541, 10.343)
    ..lineTo(24, 22.846)
    ..lineTo(16.594, 22.846)
    ..lineTo(10.794, 15.262)
    ..lineTo(4.156, 22.846)
    ..lineTo(0.474, 22.846)
    ..lineTo(9.074, 13.016)
    ..lineTo(0, 1.154)
    ..lineTo(7.594, 1.154)
    ..lineTo(12.837, 8.086)
    ..close()
    ..moveTo(17.61, 20.644)
    ..lineTo(19.649, 20.644)
    ..lineTo(6.486, 3.24)
    ..lineTo(4.298, 3.24)
    ..close();

  @override
  void paint(Canvas canvas, Size size) {
    final scale = size.shortestSide / 24;
    canvas.save();
    canvas.scale(scale, scale);
    final fill = Paint()
      ..style = PaintingStyle.fill
      ..color = color;
    final stroke = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.7
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round
      ..color = color;
    switch (platform) {
      case SocialPlatform.github:
        canvas.drawPath(_github, fill);
      case SocialPlatform.x:
        canvas.drawPath(_x, fill);
      case SocialPlatform.telegram:
        _paintTelegram(canvas, stroke);
      case SocialPlatform.instagram:
        _paintInstagram(canvas, stroke, fill);
      case SocialPlatform.tiktok:
        _paintTikTok(canvas, stroke);
      case SocialPlatform.facebook:
        _paintFacebook(canvas, fill);
    }
    canvas.restore();
  }

  void _paintTelegram(Canvas canvas, Paint stroke) {
    final plane = Path()
      ..moveTo(2.8, 11.4)
      ..lineTo(21.2, 3.3)
      ..lineTo(15, 20.7)
      ..lineTo(11.2, 14.6)
      ..close();
    canvas.drawPath(plane, stroke);
    final fold = Path()
      ..moveTo(11.2, 14.6)
      ..lineTo(21.2, 3.3);
    canvas.drawPath(fold, stroke);
  }

  void _paintInstagram(Canvas canvas, Paint stroke, Paint fill) {
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        const Rect.fromLTWH(4, 4, 16, 16),
        const Radius.circular(5.2),
      ),
      stroke,
    );
    canvas.drawCircle(const Offset(12, 12), 4.1, stroke);
    canvas.drawCircle(const Offset(17.1, 6.9), 1.25, fill);
  }

  void _paintTikTok(Canvas canvas, Paint stroke) {
    final note = Path()
      ..moveTo(14.2, 3.2)
      ..lineTo(14.2, 14.6)
      ..cubicTo(14.2, 17, 12.4, 18.4, 10.4, 18.4)
      ..cubicTo(8.4, 18.4, 6.9, 17, 6.9, 15.2)
      ..cubicTo(6.9, 13.3, 8.4, 11.9, 10.4, 11.9)
      ..cubicTo(10.9, 11.9, 11.4, 12, 11.8, 12.1);
    canvas.drawPath(note, stroke);
    final hook = Path()
      ..moveTo(14.2, 3.2)
      ..cubicTo(14.4, 6.2, 16.4, 8.2, 19.4, 8.5);
    canvas.drawPath(hook, stroke);
  }

  void _paintFacebook(Canvas canvas, Paint fill) {
    final f = Path()
      ..moveTo(13.6, 21)
      ..lineTo(13.6, 13.5)
      ..lineTo(16.3, 13.5)
      ..lineTo(16.9, 10.4)
      ..lineTo(13.6, 10.4)
      ..lineTo(13.6, 8.6)
      ..cubicTo(13.6, 7.6, 14, 6.8, 15.5, 6.8)
      ..lineTo(17.1, 6.8)
      ..lineTo(17.1, 4.1)
      ..cubicTo(16.8, 4.05, 15.8, 4, 14.6, 4)
      ..cubicTo(12, 4, 10.3, 5.6, 10.3, 8.3)
      ..lineTo(10.3, 10.4)
      ..lineTo(7.5, 10.4)
      ..lineTo(7.5, 13.5)
      ..lineTo(10.3, 13.5)
      ..lineTo(10.3, 21)
      ..close();
    canvas.drawPath(f, fill);
  }

  @override
  bool shouldRepaint(covariant SocialGlyphPainter oldDelegate) =>
      oldDelegate.platform != platform || oldDelegate.color != color;
}