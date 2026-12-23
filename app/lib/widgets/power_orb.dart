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
    final halo = _active
        ? [
            BoxShadow(
              color: AppColors.glow.withValues(alpha: 0.12),
              blurRadius: 72,
              spreadRadius: 12,
            ),
            BoxShadow(
              color: AppColors.glow.withValues(alpha: 0.10),
              blurRadius: 24,
              spreadRadius: 2,
            ),
          ]
        : const <BoxShadow>[];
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
                color: _active ? AppColors.activeFill : AppColors.surface,
                border: Border.all(
                  color: _active
                      ? AppColors.activeFill
                      : AppColors.activeHairline,
                ),
                boxShadow: halo,
              ),
              padding: const EdgeInsets.all(5),
              child: Container(
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  color: _active ? AppColors.activeFill : AppColors.subtle,
                  border: Border.all(
                    color: _active
                        ? AppColors.onActive.withValues(alpha: 0.10)
                        : AppColors.hairline,
                  ),
                ),
                child: Column(
                  mainAxisAlignment: MainAxisAlignment.center,
                  children: [
                    if (widget.state == PowerOrbState.connecting)
                      SizedBox(
                        width: 26,
                        height: 26,
                        child: CircularProgressIndicator(
                          strokeWidth: 1.5,
                          color: AppColors.ink,
                        ),
                      )
                    else
                      Icon(
                        Icons.power_settings_new_rounded,
                        size: 38,
                        color: _active ? AppColors.onActive : AppColors.ink,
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
                            FontWeight.w600,
                            color: _active
                                ? AppColors.onActive.withValues(alpha: 0.72)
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
