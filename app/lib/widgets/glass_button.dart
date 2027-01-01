import 'package:material_ui/material_ui.dart';

import '../theme/app_colors.dart';
import '../theme/app_typography.dart';
import '../l10n/v_text.dart';
import '../l10n/app_locale.dart';
import 'glass_panel.dart';

enum GlassButtonVariant { primary, quiet, danger }

class GlassButton extends StatelessWidget {
  const GlassButton({
    super.key,
    required this.label,
    required this.onPressed,
    this.icon,
    this.variant = GlassButtonVariant.quiet,
    this.busy = false,
    this.expand = false,
  });

  final String label;
  final VoidCallback? onPressed;
  final IconData? icon;
  final GlassButtonVariant variant;
  final bool busy;
  final bool expand;

  @override
  Widget build(BuildContext context) {
    final enabled = onPressed != null && !busy;
    final primary = variant == GlassButtonVariant.primary;
    final danger = variant == GlassButtonVariant.danger;
    final foreground = AppColors.ink;
    final pill = BorderRadius.circular(999);
    final gradient = primary
        ? liquidGlassSolidGradient()
        : danger
        ? LinearGradient(
            begin: Alignment.topLeft,
            end: Alignment.bottomRight,
            colors: [
              AppColors.ink.withValues(alpha: 0.30),
              AppColors.ink.withValues(alpha: 0.20),
            ],
          )
        : liquidGlassGradient(strong: true);
    final borderColor = primary
        ? Colors.white.withValues(alpha: 0.42)
        : danger
        ? AppColors.ink.withValues(alpha: 0.45)
        : AppColors.glassBorder;
    final textColor = primary ? AppColors.onActive : foreground;

    final content = ConstrainedBox(
      constraints: BoxConstraints(
        minHeight: 52,
        minWidth: expand ? double.infinity : 0,
      ),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 24),
        child: Row(
          mainAxisSize: expand ? MainAxisSize.max : MainAxisSize.min,
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            if (busy)
              SizedBox(
                width: 14,
                height: 14,
                child: CircularProgressIndicator(
                  strokeWidth: 1.6,
                  color: textColor,
                ),
              )
            else if (icon != null)
              Icon(icon, size: 17, color: textColor),
            if (icon != null || busy) const SizedBox(width: 8),
            Flexible(
              child: VText(
                label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: AppTypography.ui(
                  13.5,
                  FontWeight.w700,
                  color: textColor,
                  letterSpacing: 0.1,
                ),
              ),
            ),
          ],
        ),
      ),
    );

    Widget button = Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: enabled ? onPressed : null,
        borderRadius: pill,
        splashColor: AppColors.accent.withValues(alpha: 0.24),
        highlightColor: AppColors.accent.withValues(alpha: 0.10),
        child: CustomPaint(
          foregroundPainter: LiquidGlassRimPainter(
            radius: 999,
            accent: primary || danger,
          ),
          child: Ink(
            decoration: BoxDecoration(
              gradient: gradient,
              borderRadius: pill,
              border: Border.all(color: borderColor),
            ),
            child: content,
          ),
        ),
      ),
    );

    if (primary || danger) {
      button = DecoratedBox(
        decoration: BoxDecoration(
          borderRadius: pill,
          boxShadow: [
            BoxShadow(
              color: AppColors.glow.withValues(alpha: primary ? 0.32 : 0.18),
              blurRadius: 20,
              offset: const Offset(0, 8),
            ),
          ],
        ),
        child: button,
      );
    }

    return Opacity(opacity: enabled ? 1 : 0.45, child: button);
  }
}

class GlassIconButton extends StatelessWidget {
  const GlassIconButton({
    super.key,
    required this.icon,
    required this.onPressed,
    required this.tooltip,
    this.busy = false,
    this.size = 44,
  });

  final IconData icon;
  final VoidCallback? onPressed;
  final String tooltip;
  final bool busy;
  final double size;

  @override
  Widget build(BuildContext context) {
    final circle = BorderRadius.circular(999);
    return Tooltip(
      message: AppLocale.tr(tooltip),
      child: Material(
        color: Colors.transparent,
        child: InkWell(
          onTap: onPressed,
          borderRadius: circle,
          splashColor: AppColors.accent.withValues(alpha: 0.22),
          highlightColor: AppColors.accent.withValues(alpha: 0.10),
          child: CustomPaint(
            foregroundPainter: const LiquidGlassRimPainter(radius: 999),
            child: Ink(
              width: size,
              height: size,
              decoration: BoxDecoration(
                gradient: liquidGlassGradient(strong: true),
                shape: BoxShape.circle,
                border: Border.all(color: AppColors.glassBorder),
              ),
              child: busy
                  ? const Center(
                      child: SizedBox(
                        width: 14,
                        height: 14,
                        child: CircularProgressIndicator(strokeWidth: 1.6),
                      ),
                    )
                  : Icon(
                      icon,
                      size: 18,
                      color: onPressed == null
                          ? AppColors.textMuted
                          : AppColors.ink,
                    ),
            ),
          ),
        ),
      ),
    );
  }
}
