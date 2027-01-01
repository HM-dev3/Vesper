import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../theme/app_colors.dart';
import '../theme/app_typography.dart';
import '../l10n/v_text.dart';
import '../l10n/app_locale.dart';

enum PowerOrbState { idle, connecting, connected, error, paused }

class PowerOrb extends StatefulWidget {
  const PowerOrb({
    super.key,
    required this.onTap,
    required this.stateLabel,
    required this.state,
    this.interactive = true,
  });

  final VoidCallback onTap;
  final String stateLabel;
  final PowerOrbState state;
  final bool interactive;

  @override
  State<PowerOrb> createState() => _PowerOrbState();
}

class _PowerOrbState extends State<PowerOrb> {
  bool _pressed = false;

  bool get _active => widget.state == PowerOrbState.connected;

  @override
  Widget build(BuildContext context) {
    final connecting = widget.state == PowerOrbState.connecting;
    final halo = _active
        ? [
            BoxShadow(
              color: AppColors.accent.withValues(alpha: 0.34),
              blurRadius: 72,
              spreadRadius: 12,
            ),
            BoxShadow(
              color: AppColors.accent.withValues(alpha: 0.24),
              blurRadius: 24,
              spreadRadius: 2,
            ),
          ]
        : connecting
        ? [
            BoxShadow(
              color: AppColors.accent.withValues(alpha: 0.18),
              blurRadius: 40,
              spreadRadius: 4,
            ),
          ]
        : const <BoxShadow>[];
    final surfaceGradient = _active
        ? LinearGradient(
            begin: Alignment.topLeft,
            end: Alignment.bottomRight,
            colors: [
              AppColors.accentBright,
              AppColors.accent,
              AppColors.accentDeep,
            ],
            stops: const [0, 0.48, 1],
          )
        : LinearGradient(
            begin: Alignment.topLeft,
            end: Alignment.bottomRight,
            colors: [
              AppColors.glassHigh,
              AppColors.glassMid,
              AppColors.glassLow,
            ],
            stops: const [0, 0.5, 1],
          );
    final foreground = _active ? AppColors.onActive : AppColors.ink;
    final rimColor = _active
        ? Colors.white.withValues(alpha: 0.34)
        : AppColors.glassBorder;
    return Semantics(
      button: true,
      enabled: widget.interactive,
      label: AppLocale.tr('Power'),
      value: AppLocale.tr(widget.stateLabel),
      child: GestureDetector(
        onTapDown: widget.interactive
            ? (_) => setState(() => _pressed = true)
            : null,
        onTapCancel: () => setState(() => _pressed = false),
        onTapUp: widget.interactive
            ? (_) {
                setState(() => _pressed = false);
                HapticFeedback.mediumImpact();
                widget.onTap();
              }
            : null,
        child: RepaintBoundary(
          child: AnimatedScale(
            scale: _pressed ? 0.96 : 1,
            duration: const Duration(milliseconds: 110),
            curve: Curves.easeOutCubic,
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 700),
              curve: Curves.easeOutCubic,
              width: 184,
              height: 184,
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                gradient: surfaceGradient,
                border: Border.all(color: rimColor, width: 1.2),
                boxShadow: halo,
              ),
              padding: const EdgeInsets.all(6),
              child: Container(
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  gradient: LinearGradient(
                    begin: Alignment.topCenter,
                    end: Alignment.center,
                    colors: [
                      Colors.white.withValues(alpha: _active ? 0.30 : 0.24),
                      Colors.white.withValues(alpha: 0),
                    ],
                  ),
                  border: Border.all(
                    color: Colors.white.withValues(
                      alpha: _active ? 0.24 : 0.14,
                    ),
                  ),
                ),
                child: Column(
                  mainAxisAlignment: MainAxisAlignment.center,
                  children: [
                    if (connecting)
                      SizedBox(
                        width: 26,
                        height: 26,
                        child: CircularProgressIndicator(
                          strokeWidth: 1.6,
                          color: _active
                              ? AppColors.onActive
                              : AppColors.accent,
                        ),
                      )
                    else
                      Icon(
                        Icons.power_settings_new_rounded,
                        size: 38,
                        color: foreground,
                      ),
                    const SizedBox(height: 14),
                    Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        if (_active) ...[
                          Container(
                            width: 5,
                            height: 5,
                            decoration: BoxDecoration(
                              color: AppColors.onActive,
                              shape: BoxShape.circle,
                            ),
                          ),
                          const SizedBox(width: 7),
                        ],
                        AnimatedDefaultTextStyle(
                          duration: const Duration(milliseconds: 700),
                          style: AppTypography.ui(
                            10,
                            FontWeight.w700,
                            color: _active
                                ? AppColors.onActive.withValues(alpha: 0.86)
                                : AppColors.textSecondary,
                            letterSpacing: 2.2,
                          ),
                          child: VText(widget.stateLabel.toUpperCase()),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
