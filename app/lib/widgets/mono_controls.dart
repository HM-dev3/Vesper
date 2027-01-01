import 'package:material_ui/material_ui.dart';

import '../theme/app_colors.dart';
import '../theme/app_typography.dart';
import '../l10n/v_text.dart';
import 'glass_panel.dart';

class MonoSection extends StatelessWidget {
  const MonoSection({
    super.key,
    required this.title,
    required this.child,
    this.trailing,
  });

  final String title;
  final Widget child;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(top: 16),
      child: GlassPanel(
        radius: 24,
        padding: const EdgeInsets.fromLTRB(16, 14, 16, 8),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Expanded(
                  child: VText(
                    title.toUpperCase(),
                    style: AppTypography.ui(
                      10.5,
                      FontWeight.w700,
                      color: AppColors.textSecondary,
                      letterSpacing: 1.6,
                    ),
                  ),
                ),
                ?trailing,
              ],
            ),
            const SizedBox(height: 4),
            child,
          ],
        ),
      ),
    );
  }
}

/// Liquid-glass toggle: 82×44 glass capsule, 38×36 glass knob travelling
/// 36 px, bright glow and dot when on. Matches the liquid-glass reference.
class LiquidToggle extends StatelessWidget {
  const LiquidToggle({
    super.key,
    required this.value,
    required this.onChanged,
    this.semanticLabel,
  });

  final bool value;
  final ValueChanged<bool>? onChanged;
  final String? semanticLabel;

  static const double width = 82;
  static const double height = 44;
  static const double knobWidth = 38;
  static const double knobHeight = 36;

  @override
  Widget build(BuildContext context) {
    final enabled = onChanged != null;
    return Semantics(
      button: true,
      toggled: value,
      enabled: enabled,
      label: semanticLabel,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: enabled ? () => onChanged!(!value) : null,
        child: Opacity(
          opacity: enabled ? 1 : 0.45,
          child: Container(
            width: width,
            height: height,
            decoration: liquidGlassDecoration(radius: 999, strong: true),
            child: ClipRRect(
              borderRadius: BorderRadius.circular(999),
              child: CustomPaint(
                foregroundPainter: LiquidGlassRimPainter(
                  radius: 999,
                  accent: value,
                ),
                child: Stack(
                  children: [
                    Positioned.fill(
                      child: Padding(
                        padding: const EdgeInsets.all(3),
                        child: AnimatedOpacity(
                          duration: const Duration(milliseconds: 200),
                          opacity: value ? 1 : 0,
                          child: DecoratedBox(
                            decoration: BoxDecoration(
                              color: AppColors.accent.withValues(alpha: 0.24),
                              borderRadius: BorderRadius.circular(999),
                              boxShadow: [
                                BoxShadow(
                                  color: AppColors.accent.withValues(
                                    alpha: 0.28,
                                  ),
                                  blurRadius: 8,
                                ),
                              ],
                            ),
                          ),
                        ),
                      ),
                    ),
                    Positioned.fill(
                      child: Align(
                        alignment: value
                            ? Alignment.centerLeft
                            : Alignment.centerRight,
                        child: Padding(
                          padding: const EdgeInsets.symmetric(horizontal: 13),
                          child: AnimatedContainer(
                            duration: const Duration(milliseconds: 200),
                            width: 9,
                            height: 9,
                            decoration: BoxDecoration(
                              shape: BoxShape.circle,
                              color: value
                                  ? AppColors.accent
                                  : AppColors.offDot,
                              boxShadow: value
                                  ? [
                                      BoxShadow(
                                        color: AppColors.accent,
                                        blurRadius: 10,
                                      ),
                                    ]
                                  : null,
                            ),
                          ),
                        ),
                      ),
                    ),
                    Positioned.fill(
                      child: Padding(
                        padding: const EdgeInsets.all(4),
                        child: AnimatedAlign(
                          duration: const Duration(milliseconds: 220),
                          curve: const Cubic(0.22, 1.25, 0.36, 1),
                          alignment: value
                              ? Alignment.centerRight
                              : Alignment.centerLeft,
                          child: Container(
                            width: knobWidth,
                            height: knobHeight,
                            decoration: BoxDecoration(
                              borderRadius: BorderRadius.circular(999),
                              gradient: const LinearGradient(
                                begin: Alignment.topLeft,
                                end: Alignment.bottomRight,
                                colors: [Color(0xFFFFFFFF), Color(0xFFE2E2EC)],
                              ),
                              border: Border.all(
                                color: AppColors.thumbRim,
                                width: 1,
                              ),
                              boxShadow: [
                                BoxShadow(
                                  color: Colors.black.withValues(alpha: 0.36),
                                  blurRadius: 10,
                                  offset: const Offset(0, 3),
                                ),
                              ],
                            ),
                            child: DecoratedBox(
                              decoration: BoxDecoration(
                                borderRadius: BorderRadius.circular(999),
                                gradient: LinearGradient(
                                  begin: Alignment.topCenter,
                                  end: Alignment.center,
                                  colors: [
                                    Colors.white.withValues(alpha: 0.62),
                                    Colors.white.withValues(alpha: 0),
                                  ],
                                ),
                              ),
                            ),
                          ),
                        ),
                      ),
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

class MonoSwitchRow extends StatelessWidget {
  const MonoSwitchRow({
    super.key,
    required this.title,
    this.subtitle,
    required this.value,
    required this.onChanged,
  });

  final String title;
  final String? subtitle;
  final bool value;
  final ValueChanged<bool>? onChanged;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(vertical: 10),
      decoration: BoxDecoration(
        border: Border(
          bottom: BorderSide(color: AppColors.hairline, width: 0.5),
        ),
      ),
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                VText(title, style: AppTypography.ui(13, FontWeight.w500)),
                if (subtitle != null) ...[
                  const SizedBox(height: 2),
                  VText(
                    subtitle!,
                    style: AppTypography.ui(
                      10.5,
                      FontWeight.w400,
                      color: AppColors.textMuted,
                      height: 1.35,
                    ),
                  ),
                ],
              ],
            ),
          ),
          const SizedBox(width: 12),
          LiquidToggle(
            value: value,
            onChanged: onChanged,
            semanticLabel: title,
          ),
        ],
      ),
    );
  }
}

class MonoTapRow extends StatelessWidget {
  const MonoTapRow({
    super.key,
    required this.title,
    this.subtitle,
    this.value,
    required this.onTap,
    this.icon,
  });

  final String title;
  final String? subtitle;
  final String? value;
  final VoidCallback onTap;
  final IconData? icon;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(16),
        splashColor: AppColors.accent.withValues(alpha: 0.16),
        child: Container(
          padding: const EdgeInsets.symmetric(vertical: 12),
          decoration: BoxDecoration(
            border: Border(
              bottom: BorderSide(color: AppColors.hairline, width: 0.5),
            ),
          ),
          child: Row(
            children: [
              if (icon != null) ...[
                Icon(icon, size: 16, color: AppColors.textSecondary),
                const SizedBox(width: 10),
              ],
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    VText(title, style: AppTypography.ui(13, FontWeight.w500)),
                    if (subtitle != null) ...[
                      const SizedBox(height: 2),
                      VText(
                        subtitle!,
                        style: AppTypography.ui(
                          10.5,
                          FontWeight.w400,
                          color: AppColors.textMuted,
                        ),
                      ),
                    ],
                  ],
                ),
              ),
              if (value != null) ...[
                const SizedBox(width: 10),
                VText(
                  value!,
                  style: AppTypography.ui(
                    11.5,
                    FontWeight.w500,
                    color: AppColors.textSecondary,
                  ),
                ),
              ],
              const SizedBox(width: 4),
              Icon(
                Icons.chevron_right_rounded,
                size: 18,
                color: AppColors.textSecondary,
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class MonoChoiceRow extends StatelessWidget {
  const MonoChoiceRow({
    super.key,
    required this.title,
    required this.subtitle,
    required this.selected,
    required this.onTap,
  });

  final String title;
  final String subtitle;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(20),
        splashColor: AppColors.accent.withValues(alpha: 0.16),
        child: Container(
          margin: const EdgeInsets.only(bottom: 8),
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
          decoration: liquidGlassDecoration(radius: 20, accent: selected),
          child: Row(
            children: [
              Container(
                width: 18,
                height: 18,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  color: selected
                      ? AppColors.accent.withValues(alpha: 0.22)
                      : Colors.transparent,
                  border: Border.all(
                    color: selected ? AppColors.accent : AppColors.textMuted,
                    width: selected ? 1.6 : 1.2,
                  ),
                ),
                child: selected
                    ? Center(
                        child: Container(
                          width: 8,
                          height: 8,
                          decoration: BoxDecoration(
                            shape: BoxShape.circle,
                            color: AppColors.accent,
                            boxShadow: [
                              BoxShadow(
                                color: AppColors.accent.withValues(alpha: 0.8),
                                blurRadius: 8,
                              ),
                            ],
                          ),
                        ),
                      )
                    : null,
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    VText(
                      title,
                      style: AppTypography.ui(
                        13,
                        selected ? FontWeight.w600 : FontWeight.w500,
                      ),
                    ),
                    const SizedBox(height: 2),
                    VText(
                      subtitle,
                      style: AppTypography.ui(
                        10.5,
                        FontWeight.w400,
                        color: AppColors.textMuted,
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Liquid-glass segmented cluster: glass pill track with a white-tinted
/// sliding capsule behind the active segment.
class MonoSegmented extends StatelessWidget {
  const MonoSegmented({
    super.key,
    required this.values,
    required this.selected,
    required this.onSelected,
  });

  final List<(String, String)> values;
  final String selected;
  final ValueChanged<String> onSelected;

  @override
  Widget build(BuildContext context) {
    final count = values.length;
    if (count == 0) {
      return const SizedBox.shrink();
    }
    final selectedIndex = values
        .indexWhere((value) => value.$1 == selected)
        .clamp(0, count - 1);
    return Container(
      height: 50,
      padding: const EdgeInsets.all(4),
      decoration: liquidGlassDecoration(radius: 999, strong: true),
      child: ClipRRect(
        borderRadius: BorderRadius.circular(999),
        child: CustomPaint(
          foregroundPainter: const LiquidGlassRimPainter(radius: 999),
          child: LayoutBuilder(
            builder: (context, constraints) {
              final maxWidth = constraints.hasBoundedWidth
                  ? constraints.maxWidth
                  : 0.0;
              final segmentWidth = maxWidth > 0 ? maxWidth / count : 0.0;
              return Stack(
                children: [
                  if (segmentWidth > 0)
                    AnimatedPositioned(
                      duration: const Duration(milliseconds: 240),
                      curve: const Cubic(0.22, 1.15, 0.36, 1),
                      left: selectedIndex * segmentWidth,
                      top: 0,
                      bottom: 0,
                      width: segmentWidth,
                      child: DecoratedBox(
                        decoration: BoxDecoration(
                          color: AppColors.accentSoft,
                          borderRadius: BorderRadius.circular(999),
                          border: Border.all(
                            color: AppColors.accent.withValues(alpha: 0.50),
                          ),
                          boxShadow: [
                            BoxShadow(
                              color: AppColors.accent.withValues(alpha: 0.28),
                              blurRadius: 14,
                            ),
                          ],
                        ),
                      ),
                    ),
                  Row(
                    children: [
                      if (segmentWidth > 0)
                        for (var index = 0; index < count; index++)
                          SizedBox(
                            width: segmentWidth,
                            child: _segment(
                              values[index],
                              index == selectedIndex,
                            ),
                          )
                      else
                        for (var index = 0; index < count; index++)
                          Expanded(
                            child: _segment(
                              values[index],
                              index == selectedIndex,
                            ),
                          ),
                    ],
                  ),
                ],
              );
            },
          ),
        ),
      ),
    );
  }

  Widget _segment((String, String) value, bool active) {
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: () => onSelected(value.$1),
      child: SizedBox(
        height: 42,
        child: Center(
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 5),
            child: VText(
              value.$2,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: AppTypography.ui(
                12.5,
                active ? FontWeight.w700 : FontWeight.w600,
                color: active ? AppColors.ink : AppColors.textSecondary,
              ),
            ),
          ),
        ),
      ),
    );
  }
}
