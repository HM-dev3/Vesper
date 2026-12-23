import 'package:material_ui/material_ui.dart';

import '../theme/app_colors.dart';
import '../theme/app_typography.dart';
import '../l10n/v_text.dart';
import '../l10n/app_locale.dart';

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
    final Color background;
    final Color foreground;
    final Color borderColor;
    switch (variant) {
      case GlassButtonVariant.primary:
        background = AppColors.activeFill;
        foreground = AppColors.onActive;
        borderColor = AppColors.active.withValues(alpha: 0.7);
      case GlassButtonVariant.danger:
        background = AppColors.alert.withValues(alpha: 0.16);
        foreground = AppColors.onActive;
        borderColor = AppColors.alert.withValues(alpha: 0.45);
      case GlassButtonVariant.quiet:
        background = AppColors.glassTint.withValues(alpha: 0.72);
        foreground = AppColors.ink;
        borderColor = AppColors.hairline;
    }

    return Opacity(
      opacity: enabled ? 1 : 0.45,
      child: Material(
        color: Colors.transparent,
        child: InkWell(
          onTap: enabled ? onPressed : null,
          borderRadius: BorderRadius.circular(10),
          splashColor: AppColors.activeFill.withValues(alpha: 0.22),
          highlightColor: AppColors.activeFill.withValues(alpha: 0.10),
          child: Ink(
            decoration: BoxDecoration(
              color: background,
              borderRadius: BorderRadius.circular(10),
              border: Border.all(color: borderColor),
            ),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 11),
              child: Row(
                mainAxisSize: expand ? MainAxisSize.max : MainAxisSize.min,
                mainAxisAlignment: MainAxisAlignment.center,
                children: [
                  if (busy)
                    const SizedBox(
                      width: 14,
                      height: 14,
                      child: CircularProgressIndicator(strokeWidth: 1.6),
                    )
                  else if (icon != null)
                    Icon(icon, size: 16, color: foreground),
                  if (icon != null || busy) const SizedBox(width: 8),
                  Flexible(
                    child: VText(
                      label,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: AppTypography.ui(
                        12.5,
                        FontWeight.w600,
                        color: foreground,
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class GlassIconButton extends StatelessWidget {
  const GlassIconButton({
    super.key,
    required this.icon,
    required this.onPressed,
    required this.tooltip,
    this.busy = false,
    this.size = 38,
  });

  final IconData icon;
  final VoidCallback? onPressed;
  final String tooltip;
  final bool busy;
  final double size;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: AppLocale.tr(tooltip),
      child: Material(
        color: Colors.transparent,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(10),
          side: BorderSide(color: AppColors.hairline),
        ),
        child: InkWell(
          onTap: onPressed,
          borderRadius: BorderRadius.circular(10),
          splashColor: AppColors.activeFill.withValues(alpha: 0.22),
          child: Container(
            width: size,
            height: size,
            decoration: BoxDecoration(
              color: AppColors.glassTint.withValues(alpha: 0.6),
              borderRadius: BorderRadius.circular(10),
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
                    size: 17,
                    color: onPressed == null
                        ? AppColors.textMuted
                        : AppColors.ink,
                  ),
          ),
        ),
      ),
    );
  }
}
