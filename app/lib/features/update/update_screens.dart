import 'package:material_ui/material_ui.dart';

import '../../core/update/update_strings.dart';
import '../../l10n/v_text.dart';
import '../../theme/app_colors.dart';
import '../../theme/app_typography.dart';
import '../../widgets/glass_button.dart';
import '../../widgets/glass_panel.dart';
import '../../widgets/obsidian_backdrop.dart';
import 'update_widgets.dart';

class UpdateVerifyingScreen extends StatelessWidget {
  const UpdateVerifyingScreen({super.key, required this.strings});

  final UpdateStrings strings;

  @override
  Widget build(BuildContext context) {
    return PopScope(
      canPop: false,
      child: Scaffold(
        backgroundColor: AppColors.canvas,
        body: ObsidianBackdrop(
          child: Center(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                const VesperWordmark(size: 16),
                const SizedBox(height: 22),
                VText(
                  strings.verifying,
                  style: AppTypography.ui(
                    12.5,
                    FontWeight.w400,
                    color: AppColors.textSecondary,
                  ),
                ),
                const SizedBox(height: 18),
                SizedBox(
                  width: 18,
                  height: 18,
                  child: CircularProgressIndicator(
                    strokeWidth: 1.5,
                    valueColor: AlwaysStoppedAnimation<Color>(
                      AppColors.textSecondary,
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

class UpdateVerificationScreen extends StatelessWidget {
  const UpdateVerificationScreen({
    super.key,
    required this.strings,
    required this.retrying,
    required this.onRetry,
    this.problem,
  });

  final UpdateStrings strings;
  final bool retrying;
  final VoidCallback onRetry;
  final String? problem;

  @override
  Widget build(BuildContext context) {
    return _UpdateGateCard(
      children: [
        const VesperWordmark(),
        const SizedBox(height: 24),
        VText(
          strings.verificationTitle,
          style: AppTypography.ui(24, FontWeight.w600, height: 1.15),
        ),
        const SizedBox(height: 10),
        VText(
          strings.verificationBody,
          style: AppTypography.ui(
            13,
            FontWeight.w400,
            color: AppColors.textSecondary,
            height: 1.6,
          ),
        ),
        if (problem != null) ...[
          const SizedBox(height: 16),
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Container(
                width: 6,
                height: 6,
                margin: const EdgeInsets.only(top: 5),
                decoration: BoxDecoration(
                  color: AppColors.caution,
                  shape: BoxShape.circle,
                ),
              ),
              const SizedBox(width: 9),
              Expanded(
                child: VText(
                  strings.stillOffline,
                  style: AppTypography.ui(
                    11.5,
                    FontWeight.w400,
                    color: AppColors.textMuted,
                    height: 1.5,
                  ),
                ),
              ),
            ],
          ),
        ],
        const SizedBox(height: 24),
        Align(
          alignment: AlignmentDirectional.centerStart,
          child: GlassButton(
            key: const Key('updateRetryAction'),
            label: retrying ? strings.retrying : strings.retry,
            busy: retrying,
            onPressed: retrying ? null : onRetry,
          ),
        ),
      ],
    );
  }
}

class _UpdateGateCard extends StatelessWidget {
  const _UpdateGateCard({required this.children});

  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    return PopScope(
      canPop: false,
      child: Scaffold(
        backgroundColor: AppColors.canvas,
        body: ObsidianBackdrop(
          child: SafeArea(
            child: Center(
              child: SingleChildScrollView(
                padding: const EdgeInsets.all(24),
                child: ConstrainedBox(
                  constraints: const BoxConstraints(maxWidth: 420),
                  child: GlassPanel(
                    radius: 22,
                    padding: const EdgeInsets.fromLTRB(28, 30, 28, 28),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      mainAxisSize: MainAxisSize.min,
                      children: children,
                    ),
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