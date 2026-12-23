import 'dart:math' as math;

import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:material_ui/material_ui.dart';

class GamingAnchor {
  const GamingAnchor({required this.center, required this.radius});

  final Offset center;
  final double radius;
}

class GamingOpticalField extends StatefulWidget {
  const GamingOpticalField({
    super.key,
    required this.active,
    required this.motion,
    required this.light,
    this.anchor,
  });

  final bool active;
  final bool motion;
  final bool light;
  final ValueListenable<GamingAnchor?>? anchor;

  @override
  State<GamingOpticalField> createState() => _GamingOpticalFieldState();
}

class _GamingOpticalFieldState extends State<GamingOpticalField>
    with TickerProviderStateMixin {
  late final AnimationController _presence = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 650),
  );
  late final AnimationController _phase = AnimationController(
    vsync: this,
    duration: const Duration(seconds: 14),
  );

  @override
  void initState() {
    super.initState();
    if (widget.active) {
      _presence.value = 1;
    }
    _sync();
  }

  @override
  void didUpdateWidget(covariant GamingOpticalField oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.active != oldWidget.active) {
      if (widget.active) {
        _presence.forward();
      } else {
        _presence.reverse();
      }
    }
    _sync();
  }

  void _sync() {
    final running = widget.motion && widget.active;
    if (running && !_phase.isAnimating) {
      _phase.repeat();
    } else if (!running && _phase.isAnimating) {
      _phase.stop();
    }
  }

  @override
  void dispose() {
    _phase.dispose();
    _presence.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final painter = _GamingFieldPainter(
      presence: _presence,
      phase: _phase,
      light: widget.light,
      anchor: widget.anchor,
    );
    final listenable = widget.anchor;
    if (listenable == null) {
      return RepaintBoundary(
        child: CustomPaint(
          painter: painter,
          size: Size.infinite,
          willChange: true,
        ),
      );
    }
    return RepaintBoundary(
      child: ValueListenableBuilder<GamingAnchor?>(
        valueListenable: listenable,
        builder: (context, anchor, _) {
          return Stack(
            fit: StackFit.passthrough,
            children: [
              CustomPaint(
                painter: painter,
                size: Size.infinite,
                willChange: true,
              ),
              ?(anchor == null
                  ? null
                  : Positioned(
                      left: anchor.center.dx,
                      top: anchor.center.dy,
                      child: const SizedBox.shrink(
                        key: Key('gamingAnchor'),
                      ),
                    )),
            ],
          );
        },
      ),
    );
  }
}

class _GamingFieldPainter extends CustomPainter {
  _GamingFieldPainter({
    required this.presence,
    required this.phase,
    required this.light,
    this.anchor,
  }) : super(
         repaint: Listenable.merge([
           presence,
           phase,
           ?anchor,
         ]),
       );

  final Animation<double> presence;
  final Animation<double> phase;
  final bool light;
  final ValueListenable<GamingAnchor?>? anchor;

  static const int _rays = 20;
  static const int _filaments = 12;
  static const int _horizonLines = 10;

  final Paint _linePaint = Paint()..style = PaintingStyle.stroke;
  final Paint _rayPaint = Paint()..style = PaintingStyle.stroke;
  final Paint _filamentPaint = Paint()
    ..style = PaintingStyle.stroke
    ..strokeCap = StrokeCap.round;
  final Paint _ringPaint = Paint()..style = PaintingStyle.stroke;

  @override
  void paint(Canvas canvas, Size size) {
    final weight = presence.value;
    if (size.isEmpty || weight <= 0.001) {
      return;
    }
    final tone = light ? const Color(0xFF16161A) : const Color(0xFFE9E9EE);
    final silver = light ? const Color(0xFF3F3F46) : const Color(0xFFA1A1AA);
    final live = anchor?.value;
    final center =
        live?.center ?? Offset(size.width * 0.5, size.height * 0.52);
    final orbRadius = live?.radius ?? size.shortestSide * 0.16;
    final phaseValue = phase.value;
    final wave = math.sin(phaseValue * math.pi * 2);
    _paintGrid(
      canvas,
      size,
      center,
      phaseValue,
      weight,
      wave,
      tone,
      silver,
    );
    _paintFilaments(canvas, size, center, phaseValue, weight, tone);
    _paintHalo(canvas, center, orbRadius, phaseValue, wave, weight, tone);
  }

  void _paintGrid(
    Canvas canvas,
    Size size,
    Offset vanish,
    double phaseValue,
    double weight,
    double wave,
    Color tone,
    Color silver,
  ) {
    final horizon = vanish.dy;
    final drift = phaseValue;
    for (var line = 0; line < _horizonLines; line++) {
      final t = ((line / _horizonLines) + drift) % 1.0;
      final depth = math.pow(t, 2.25).toDouble();
      final y = horizon + (size.height - horizon + 40) * depth;
      if (y > size.height + 40) {
        continue;
      }
      final fade = (1 - depth) * (0.4 + 0.6 * math.sin(t * math.pi));
      _linePaint
        ..strokeWidth = 0.7
        ..color = tone.withValues(
          alpha: (light ? 0.09 : 0.15) * weight * fade.clamp(0.0, 1.0),
        );
      canvas.drawLine(Offset(0, y), Offset(size.width, y), _linePaint);
    }
    for (var ray = 0; ray <= _rays; ray++) {
      final spread = (ray / _rays - 0.5) * math.pi * 1.7;
      final end = Offset(
        vanish.dx + math.sin(spread) * size.width * 1.35,
        size.height + 24,
      );
      final strength =
          (1 - ((ray / _rays - 0.5).abs() * 1.35)).clamp(0.0, 1.0);
      _rayPaint
        ..strokeWidth = 0.55
        ..color = silver.withValues(
          alpha: (light ? 0.05 : 0.10) * weight * strength,
        );
      canvas.drawLine(vanish, end, _rayPaint);
    }
    _linePaint
      ..strokeWidth = 0.8
      ..color = tone.withValues(alpha: (light ? 0.16 : 0.26) * weight);
    final horizonY = vanish.dy + wave * 2;
    canvas.drawLine(
      Offset(0, horizonY),
      Offset(size.width, horizonY),
      _linePaint,
    );
  }

  void _paintFilaments(
    Canvas canvas,
    Size size,
    Offset vanish,
    double phaseValue,
    double weight,
    Color tone,
  ) {
    final length = size.height * 1.05;
    for (var index = 0; index < _filaments; index++) {
      final seed = (index * 0.6180339887) % 1.0;
      final speed = 1 + (index % 3);
      final travel = (seed + phaseValue * speed) % 1.0;
      final spread = (seed - 0.5) * math.pi * 1.45;
      final dir = Offset(math.sin(spread), 1).normalized();
      final startRadius = travel * length;
      final streakLength = 26.0 + (index % 4) * 22.0;
      final start = vanish + dir * startRadius;
      final end = vanish + dir * (startRadius + streakLength);
      if (start.dy > size.height + 40) {
        continue;
      }
      final edgeFade = math.sin(travel * math.pi);
      final alpha =
          (light ? 0.16 : 0.30) * weight * edgeFade.clamp(0.0, 1.0);
      _filamentPaint
        ..strokeWidth = index % 3 == 0 ? 1.1 : 0.7
        ..color = tone.withValues(alpha: alpha);
      canvas.drawLine(start, end, _filamentPaint);
    }
  }

  void _paintHalo(
    Canvas canvas,
    Offset core,
    double orbRadius,
    double phaseValue,
    double wave,
    double weight,
    Color tone,
  ) {
    for (var ring = 0; ring < 2; ring++) {
      final pulse = math.sin(phaseValue * math.pi * 2 + ring * math.pi);
      final radius = orbRadius + (ring == 0 ? 8 : 22) + pulse * 1.5;
      final alpha =
          (ring == 0 ? 0.30 : 0.18) * weight * (0.75 + 0.25 * wave);
      _ringPaint
        ..strokeWidth = ring == 0 ? 1.2 : 0.8
        ..color = tone.withValues(alpha: alpha.clamp(0.0, 1.0));
      canvas.drawCircle(core, radius, _ringPaint);
    }
    _ringPaint
      ..strokeWidth = 0.7
      ..color = tone.withValues(alpha: (light ? 0.08 : 0.13) * weight);
    canvas.drawCircle(core, orbRadius + 40, _ringPaint);
    final bloomRect = Rect.fromCircle(center: core, radius: orbRadius * 2.4);
    final bloomPaint = Paint()
      ..shader = RadialGradient(
        colors: [
          tone.withValues(alpha: (light ? 0.05 : 0.09) * weight),
          tone.withValues(alpha: 0),
        ],
        stops: const [0.35, 1],
      ).createShader(bloomRect);
    canvas.drawCircle(core, orbRadius * 2.4, bloomPaint);
  }

  @override
  bool shouldRepaint(covariant _GamingFieldPainter oldDelegate) =>
      oldDelegate.light != light || oldDelegate.anchor != anchor;
}

extension on Offset {
  Offset normalized() {
    final magnitude = math.sqrt(dx * dx + dy * dy);
    if (magnitude == 0) {
      return this;
    }
    return Offset(dx / magnitude, dy / magnitude);
  }
}