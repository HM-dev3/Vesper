import 'package:material_ui/material_ui.dart';

import '../theme/app_colors.dart';
import '../theme/app_typography.dart';
import '../l10n/v_text.dart';

class SectionLabel extends StatelessWidget {
  const SectionLabel(this.label, {super.key, this.trailing});

  final String label;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        VText(
          label.toUpperCase(),
          style: AppTypography.ui(
            10,
            FontWeight.w600,
            color: AppColors.textMuted,
            letterSpacing: 1.6,
          ),
        ),
        const Spacer(),
        ?trailing,
      ],
    );
  }
}
