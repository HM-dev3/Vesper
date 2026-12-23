import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../core/social_links.dart';
import '../l10n/app_locale.dart';
import '../l10n/v_text.dart';
import '../theme/app_colors.dart';
import '../theme/app_typography.dart';

const String kSupportUrl = 'https://buymeacoffee.com/Lite.Wallpaper';

class SupportButton extends StatelessWidget {
  const SupportButton({super.key, this.opener});

  final SocialLinkOpener? opener;

  @override
  Widget build(BuildContext context) {
    final label = AppLocale.tr('Support Vesper');
    return Semantics(
      button: true,
      label: label,
      child: Tooltip(
        message: label,
        child: Material(
          color: Colors.transparent,
          child: InkWell(
            key: const Key('supportButton'),
            borderRadius: BorderRadius.circular(999),
            splashColor: AppColors.activeFill.withValues(alpha: 0.22),
            onTap: () {
              HapticFeedback.lightImpact();
              (opener ?? openSocialUrl)(kSupportUrl);
            },
            child: Ink(
              height: 34,
              padding: const EdgeInsets.symmetric(horizontal: 12),
              decoration: BoxDecoration(
                borderRadius: BorderRadius.circular(999),
                gradient: LinearGradient(
                  begin: Alignment.topLeft,
                  end: Alignment.bottomRight,
                  colors: [
                    AppColors.ink.withValues(
                      alpha: AppColors.isLight ? 0.08 : 0.12,
                    ),
                    AppColors.glassTint.withValues(
                      alpha: AppColors.isLight ? 0.90 : 0.65,
                    ),
                  ],
                ),
                border: Border.all(
                  color: AppColors.ink.withValues(
                    alpha: AppColors.isLight ? 0.22 : 0.26,
                  ),
                ),
                boxShadow: [
                  BoxShadow(
                    color: AppColors.glow.withValues(
                      alpha: AppColors.isLight ? 0.10 : 0.16,
                    ),
                    blurRadius: 10,
                    offset: const Offset(0, 2),
                  ),
                ],
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Icon(Icons.local_cafe_rounded, size: 14, color: AppColors.ink),
                  const SizedBox(width: 6),
                  VText(
                    'Support',
                    maxLines: 1,
                    style: AppTypography.ui(
                      11.5,
                      FontWeight.w600,
                      color: AppColors.ink,
                      letterSpacing: 0.2,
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
