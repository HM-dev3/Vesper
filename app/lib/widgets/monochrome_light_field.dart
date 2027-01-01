import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import '../core/app_lifecycle.dart';
import '../theme/app_colors.dart';
import 'gaming_optical_field.dart';

enum LightFieldState { off, connecting, on, gaming }

class MonochromeLightField extends StatefulWidget {
  const MonochromeLightField({
    super.key,
    required this.state,
    required this.active,
    required this.motion,
    required this.child,
    this.gaming = false,
    this.anchor,
  });

  final LightFieldState state;
  final bool active;
  final bool motion;
  final bool gaming;
  final ValueListenable<GamingAnchor?>? anchor;
  final Widget child;

  @override
  State<MonochromeLightField> createState() => _MonochromeLightFieldState();
}

class _MonochromeLightFieldState extends State<MonochromeLightField>
    with TickerProviderStateMixin {
  late final AnimationController _pulse = AnimationController(
    vsync: this,
    duration: const Duration(seconds: 14),
  );
  late final AnimationController _blend = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 700),
  );
  AppLifecycleManager? _lifecycle;
  late double _from;
  late double _to;

  double get _target => switch (widget.state) {
    LightFieldState.off => 0.18,
    LightFieldState.connecting => 0.55,
    LightFieldState.on => 1,
    LightFieldState.gaming => 1,
  };

  @override
  void initState() {
    super.initState();
    _from = _target;
    _to = _target;
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final lifecycle = context.read<AppLifecycleManager>();
    if (!identical(_lifecycle, lifecycle)) {
      _lifecycle?.removeListener(_sync);
      _lifecycle = lifecycle..addListener(_sync);
    }
    _sync();
  }

  @override
  void didUpdateWidget(covariant MonochromeLightField oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.state != widget.state) {
      _from = _current;
      _to = _target;
      _blend.forward(from: 0);
    }
    _sync();
  }

  double get _current => _from + (_to - _from) * _blend.value;

  void _sync() {
    final running =
        widget.active &&
        widget.motion &&
        (_lifecycle?.foreground ?? true) &&
        widget.state != LightFieldState.off;
    if (running && !_pulse.isAnimating) {
      _pulse.repeat();
    } else if (!running && _pulse.isAnimating) {
      _pulse.stop();
    }
  }

  @override
  void dispose() {
    _lifecycle?.removeListener(_sync);
    _pulse.dispose();
    _blend.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return RepaintBoundary(
      child: AnimatedBuilder(
        animation: Listenable.merge([_pulse, _blend]),
        builder: (context, child) {
          return Stack(
            fit: StackFit.passthrough,
            children: [
              CustomPaint(
                painter: _LightFieldPainter(
                  phase: _pulse.value,
                  intensity: _current,
                  state: widget.state,
                  light: AppColors.isLight,
                ),
                child: child,
              ),
              Positioned.fill(
                child: IgnorePointer(
                  child: GamingOpticalField(
                    active:
                        widget.gaming &&
                        widget.active &&
                        (_lifecycle?.foreground ?? true),
                    motion: widget.motion,
                    light: AppColors.isLight,
                    anchor: widget.anchor,
                  ),
                ),
              ),
            ],
          );
        },
        child: widget.child,
      ),
    );
  }
}

class _LightFieldPainter extends CustomPainter {
  _LightFieldPainter({
    required this.phase,
    required this.intensity,
    required this.state,
    required this.light,
  });

  final double phase;
  final double intensity;
  final LightFieldState state;
  final bool light;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.isEmpty) {
      return;
    }
    final tone = light ? AppColors.ink : const Color(0xFFFFFFFF);
    final accent = AppColors.accent;
    final accentDeep = AppColors.accentDeep;
    final breath = 0.5 + 0.5 * math.sin(phase * math.pi * 2 - math.pi / 2);
    final center = Offset(size.width * 0.5, size.height * 0.30);

    if (state == LightFieldState.on) {
      final crown = Rect.fromCircle(
        center: center,
        radius: size.shortestSide * (0.92 + breath * 0.04),
      );
      canvas.drawRect(
        Offset.zero & size,
        Paint()
          ..shader = RadialGradient(
            colors: [
              accentDeep.withValues(
                alpha: light ? 0.16 * intensity : 0.30 * intensity,
              ),
              accent.withValues(alpha: light ? 0.05 : 0.09),
              accent.withValues(alpha: 0),
            ],
            stops: const [0, 0.45, 1],
          ).createShader(crown),
      );
      final under = Rect.fromCircle(
        center: Offset(size.width * 0.5, size.height * 0.92),
        radius: size.width * 0.9,
      );
      canvas.drawRect(
        Offset.zero & size,
        Paint()
          ..shader = RadialGradient(
            colors: [
              accent.withValues(alpha: light ? 0.06 : 0.10),
              accent.withValues(alpha: 0),
            ],
          ).createShader(under),
      );
    } else if (state == LightFieldState.connecting) {
      final radius = size.shortestSide * (0.36 + breath * 0.06);
      final focus = Rect.fromCircle(center: center, radius: radius);
      canvas.drawRect(
        Offset.zero & size,
        Paint()
          ..shader = RadialGradient(
            colors: [
              accent.withValues(alpha: light ? 0.07 : 0.15 * intensity),
              accent.withValues(alpha: 0),
            ],
          ).createShader(focus),
      );
    } else {
      final mist = Rect.fromCircle(
        center: Offset(size.width * 0.5, size.height * 0.82),
        radius: size.width * 0.85,
      );
      canvas.drawRect(
        Offset.zero & size,
        Paint()
          ..shader = RadialGradient(
            colors: [
              accentDeep.withValues(alpha: light ? 0.04 : 0.08),
              accentDeep.withValues(alpha: 0),
            ],
          ).createShader(mist),
      );
    }

    final waveStrength = ((intensity - 0.18) / 0.82).clamp(0.0, 1.0);
    final lineAlpha = light
        ? 0.030 + 0.110 * waveStrength
        : 0.055 + 0.250 * waveStrength;
    final glowPaint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 8
      ..strokeCap = StrokeCap.round
      ..color = accent.withValues(alpha: lineAlpha * 0.42);
    final wavePaint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.15
      ..strokeCap = StrokeCap.round
      ..color = tone.withValues(alpha: lineAlpha);
    final cycle = phase * math.pi * 2;
    for (var band = 0; band < 4; band++) {
      final baseY = size.height * (0.52 + band * 0.088);
      final amplitude = (light ? 10.0 : 17.0) * (band.isOdd ? 1.3 : 1);
      final offset = band * 0.9;
      final points = <Offset>[];
      for (var x = 0.0; x <= size.width + 24; x += 12) {
        final angle = x / size.width * math.pi * 2;
        final y =
            baseY +
            math.sin(angle * 2 + cycle * 2 + offset) * amplitude * 0.56 +
            math.sin(angle * 3 - cycle * 4 + offset * 1.4) * amplitude * 0.26 +
            math.sin(cycle + offset) * amplitude * 0.10;
        points.add(Offset(x, y));
      }
      final path = _smoothPath(points);
      final bandAlpha = band == 1
          ? 1.35
          : band == 2
          ? 1.0
          : 0.68;
      glowPaint.color = accent.withValues(alpha: lineAlpha * 0.42 * bandAlpha);
      wavePaint.color = tone.withValues(alpha: lineAlpha * bandAlpha);
      canvas.drawPath(path, glowPaint);
      canvas.drawPath(path, wavePaint);
    }
  }

  Path _smoothPath(List<Offset> points) {
    final path = Path();
    if (points.isEmpty) {
      return path;
    }
    path.moveTo(points.first.dx, points.first.dy);
    if (points.length == 1) {
      return path;
    }
    for (var index = 0; index < points.length - 1; index++) {
      final p0 = index == 0 ? points[index] : points[index - 1];
      final p1 = points[index];
      final p2 = points[index + 1];
      final p3 = index + 2 < points.length ? points[index + 2] : p2;
      final c1 = Offset(
        p1.dx + (p2.dx - p0.dx) / 6,
        p1.dy + (p2.dy - p0.dy) / 6,
      );
      final c2 = Offset(
        p2.dx - (p3.dx - p1.dx) / 6,
        p2.dy - (p3.dy - p1.dy) / 6,
      );
      path.cubicTo(c1.dx, c1.dy, c2.dx, c2.dy, p2.dx, p2.dy);
    }
    return path;
  }

  @override
  bool shouldRepaint(covariant _LightFieldPainter oldDelegate) {
    return oldDelegate.phase != phase ||
        oldDelegate.intensity != intensity ||
        oldDelegate.state != state ||
        oldDelegate.light != light;
  }
}
