import 'package:material_ui/material_ui.dart';

import '../../core/update/update_strings.dart';
import '../../l10n/v_text.dart';
import '../../theme/app_colors.dart';
import '../../theme/app_typography.dart';
import '../../widgets/glass_panel.dart';

class VesperWordmark extends StatelessWidget {
  const VesperWordmark({super.key, this.size = 15});

  final double size;

  @override
  Widget build(BuildContext context) {
    return VText(
      'VESPER',
      style: AppTypography.ui(
        size,
        FontWeight.w600,
        letterSpacing: size * 0.28,
      ),
    );
  }
}

class UpdatePrimaryButton extends StatelessWidget {
  const UpdatePrimaryButton({
    super.key,
    required this.label,
    required this.onTap,
    this.height = 46,
    this.expand = false,
    this.busy = false,
  });

  final String label;
  final VoidCallback? onTap;
  final double height;
  final bool expand;
  final bool busy;

  @override
  Widget build(BuildContext context) {
    final radius = BorderRadius.circular(999);
    final enabled = onTap != null && !busy;
    return Opacity(
      opacity: enabled ? 1 : 0.6,
      child: Material(
        color: Colors.transparent,
        child: InkWell(
          onTap: enabled ? onTap : null,
          borderRadius: radius,
          splashColor: AppColors.onActive.withValues(alpha: 0.14),
          highlightColor: AppColors.onActive.withValues(alpha: 0.08),
          child: Ink(
            height: height,
            width: expand ? double.infinity : null,
            decoration: BoxDecoration(
              gradient: liquidGlassSolidGradient(),
              borderRadius: radius,
              border: Border.all(color: Colors.white.withValues(alpha: 0.4)),
              boxShadow: [
                BoxShadow(
                  color: AppColors.glow.withValues(alpha: 0.28),
                  blurRadius: 18,
                  spreadRadius: 0.4,
                ),
              ],
            ),
            child: Padding(
              padding: EdgeInsets.symmetric(horizontal: height >= 48 ? 24 : 16),
              child: Center(
                widthFactor: expand ? null : 1,
                child: busy
                    ? SizedBox(
                        width: 16,
                        height: 16,
                        child: CircularProgressIndicator(
                          strokeWidth: 1.6,
                          valueColor: AlwaysStoppedAnimation<Color>(
                            AppColors.onActive,
                          ),
                        ),
                      )
                    : VText(
                        label,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: AppTypography.ui(
                          height >= 48 ? 14 : 13,
                          FontWeight.w700,
                          color: AppColors.onActive,
                        ),
                      ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class UpdateCountdownLine extends StatelessWidget {
  const UpdateCountdownLine({
    super.key,
    required this.strings,
    required this.remaining,
  });

  final UpdateStrings strings;
  final Duration remaining;

  @override
  Widget build(BuildContext context) {
    final numericStyle = AppTypography.mono(
      size: 12.5,
      weight: FontWeight.w500,
      color: AppColors.textSecondary,
    );
    final baseWord = AppTypography.ui(
      11.5,
      FontWeight.w400,
      color: AppColors.textSecondary,
      height: 1.4,
    );
    final wordStyle = strings.dari
        ? baseWord.copyWith(fontFamily: 'Vazirmatn', letterSpacing: 0)
        : baseWord;
    return Text.rich(
      TextSpan(
        children: [
          for (final segment in strings.remainingSegments(remaining))
            TextSpan(
              text: segment.text,
              style: segment.numeric ? numericStyle : wordStyle,
            ),
        ],
      ),
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
      textDirection: Directionality.of(context),
    );
  }
}
