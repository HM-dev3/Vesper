import 'package:material_ui/material_ui.dart';

import '../theme/app_colors.dart';
import '../theme/app_typography.dart';
import '../l10n/v_text.dart';
import '../l10n/app_locale.dart';
import 'glass_panel.dart';

class EngineSwitch extends StatelessWidget {
  const EngineSwitch({
    super.key,
    required this.dnsSelected,
    required this.onChanged,
  });

  final bool dnsSelected;
  final ValueChanged<bool> onChanged;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      container: true,
      label: AppLocale.tr('Protection mode'),
      child: Container(
        height: 50,
        padding: const EdgeInsets.all(4),
        decoration: liquidGlassDecoration(radius: 999, strong: true),
        child: ClipRRect(
          borderRadius: BorderRadius.circular(999),
          child: CustomPaint(
            foregroundPainter: const LiquidGlassRimPainter(radius: 999),
            child: LayoutBuilder(
              builder: (context, box) {
                final width = box.maxWidth.isFinite ? box.maxWidth / 2 : 0.0;
                final option = _EngineOption(
                  label: 'VPN',
                  icon: Icons.shield_rounded,
                  selected: !dnsSelected,
                  onTap: () => onChanged(false),
                );
                final dnsOption = _EngineOption(
                  label: 'DNS',
                  icon: Icons.bolt_rounded,
                  selected: dnsSelected,
                  onTap: () => onChanged(true),
                );
                return Stack(
                  children: [
                    if (width > 0)
                      AnimatedPositioned(
                        duration: const Duration(milliseconds: 240),
                        curve: const Cubic(0.22, 1.15, 0.36, 1),
                        left: dnsSelected ? width : 0,
                        top: 0,
                        bottom: 0,
                        width: width,
                        child: DecoratedBox(
                          decoration: BoxDecoration(
                            gradient: liquidGlassGradient(accent: true),
                            borderRadius: BorderRadius.circular(999),
                            border: Border.all(
                              color: AppColors.accentBright.withValues(
                                alpha: 0.6,
                              ),
                            ),
                            boxShadow: [
                              BoxShadow(
                                color: AppColors.accent.withValues(alpha: 0.32),
                                blurRadius: 14,
                              ),
                            ],
                          ),
                        ),
                      ),
                    Row(
                      children: width > 0
                          ? [
                              SizedBox(width: width, child: option),
                              SizedBox(width: width, child: dnsOption),
                            ]
                          : [
                              Expanded(child: option),
                              Expanded(child: dnsOption),
                            ],
                    ),
                  ],
                );
              },
            ),
          ),
        ),
      ),
    );
  }
}

class _EngineOption extends StatelessWidget {
  const _EngineOption({
    required this.label,
    required this.icon,
    required this.selected,
    required this.onTap,
  });

  final String label;
  final IconData icon;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      selected: selected,
      label: label,
      child: Material(
        color: Colors.transparent,
        child: InkWell(
          onTap: onTap,
          borderRadius: BorderRadius.circular(999),
          splashColor: AppColors.accent.withValues(alpha: 0.20),
          child: SizedBox(
            height: 42,
            child: Row(
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                Icon(
                  icon,
                  size: 16,
                  color: selected ? AppColors.ink : AppColors.textSecondary,
                ),
                const SizedBox(width: 7),
                Flexible(
                  child: VText(
                    label,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: AppTypography.ui(
                      12.5,
                      FontWeight.w700,
                      color: selected ? AppColors.ink : AppColors.textSecondary,
                    ),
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
