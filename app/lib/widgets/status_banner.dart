import 'package:material_ui/material_ui.dart';

import '../theme/app_colors.dart';
import '../theme/app_typography.dart';
import 'glass_panel.dart';
import '../l10n/v_text.dart';

enum StatusTone { success, warning, danger, neutral }

class StatusBanner extends StatelessWidget {
  const StatusBanner({
    super.key,
    required this.message,
    this.tone = StatusTone.neutral,
    this.actionLabel,
    this.onAction,
    this.dense = false,
  });

  final String message;
  final StatusTone tone;
  final String? actionLabel;
  final VoidCallback? onAction;
  final bool dense;

  Color get _toneColor {
    return switch (tone) {
      StatusTone.success => AppColors.live,
      StatusTone.warning => AppColors.caution,
      StatusTone.danger => AppColors.alert,
      StatusTone.neutral => AppColors.textSecondary,
    };
  }

  @override
  Widget build(BuildContext context) {
    return Semantics(
      liveRegion: true,
      child: GlassPanel(
        padding: EdgeInsets.symmetric(
          horizontal: 14,
          vertical: dense ? 10 : 14,
        ),
        radius: 14,
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Padding(
              padding: const EdgeInsets.only(top: 5),
              child: Container(
                width: 7,
                height: 7,
                decoration: BoxDecoration(
                  color: _toneColor,
                  shape: BoxShape.circle,
                ),
              ),
            ),
            const SizedBox(width: 10),
            Expanded(
              child: VText(
                message,
                style: AppTypography.ui(
                  12.5,
                  FontWeight.w400,
                  color: AppColors.textSecondary,
                  height: 1.45,
                ),
              ),
            ),
            if (actionLabel != null && onAction != null) ...<Widget>[
              const SizedBox(width: 8),
              TextButton(
                onPressed: onAction,
                style: TextButton.styleFrom(
                  foregroundColor: AppColors.ink,
                  padding: const EdgeInsets.symmetric(horizontal: 8),
                  minimumSize: const Size(0, 30),
                  tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                  textStyle: AppTypography.ui(12, FontWeight.w600),
                ),
                child: VText(actionLabel!),
              ),
            ],
          ],
        ),
      ),
    );
  }
}
