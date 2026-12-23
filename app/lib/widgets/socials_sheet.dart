import 'package:flutter/foundation.dart'
    show TargetPlatform, defaultTargetPlatform, kIsWeb;
import 'package:material_ui/material_ui.dart';

import '../core/social_links.dart';
import '../l10n/app_locale.dart';
import '../l10n/v_text.dart';
import '../theme/app_colors.dart';
import '../theme/app_typography.dart';
import 'glass_panel.dart';
import 'social_medallion.dart';

Future<void> showSocialsSheet(
  BuildContext context, {
  SocialLinkOpener opener = openSocialUrl,
}) {
  final mobile =
      !kIsWeb &&
      (defaultTargetPlatform == TargetPlatform.android ||
          defaultTargetPlatform == TargetPlatform.iOS);
  if (mobile) {
    return showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      useSafeArea: true,
      backgroundColor: Colors.transparent,
      barrierColor: AppColors.canvas.withValues(alpha: 0.5),
      builder: (_) => GlassChrome(
        radius: 26,
        padding: EdgeInsets.zero,
        child: SafeArea(
          top: false,
          child: SingleChildScrollView(
            padding: const EdgeInsets.fromLTRB(20, 12, 20, 20),
            child: SocialsSheet(opener: opener),
          ),
        ),
      ),
    );
  }
  return showDialog<void>(
    context: context,
    barrierColor: AppColors.canvas.withValues(alpha: 0.5),
    builder: (_) => Dialog(
      backgroundColor: Colors.transparent,
      elevation: 0,
      insetPadding: const EdgeInsets.all(24),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 440),
        child: GlassChrome(
          radius: 24,
          padding: EdgeInsets.zero,
          child: SingleChildScrollView(
            padding: const EdgeInsets.fromLTRB(22, 18, 22, 22),
            child: SocialsSheet(opener: opener, sheet: false),
          ),
        ),
      ),
    ),
  );
}

class SocialsSheet extends StatelessWidget {
  const SocialsSheet({
    super.key,
    this.opener = openSocialUrl,
    this.sheet = true,
  });

  final SocialLinkOpener opener;
  final bool sheet;

  @override
  Widget build(BuildContext context) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        if (sheet)
          Center(
            child: Container(
              width: 38,
              height: 4,
              margin: const EdgeInsets.only(bottom: 16),
              decoration: BoxDecoration(
                color: AppColors.activeHairline,
                borderRadius: BorderRadius.circular(999),
              ),
            ),
          ),
        Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  VText(
                    'Connect & Follow',
                    style: AppTypography.ui(
                      18,
                      FontWeight.w600,
                      letterSpacing: -0.3,
                    ),
                  ),
                  const SizedBox(height: 4),
                  VText(
                    'Official channels, releases & support',
                    style: AppTypography.ui(
                      10.5,
                      FontWeight.w400,
                      color: AppColors.textMuted,
                      height: 1.4,
                    ),
                  ),
                ],
              ),
            ),
            const SizedBox(width: 8),
            IconButton(
              key: const Key('socialsSheetClose'),
              onPressed: () => Navigator.of(context).maybePop(),
              icon: const Icon(Icons.close_rounded, size: 18),
              color: AppColors.textSecondary,
              visualDensity: VisualDensity.compact,
              tooltip: AppLocale.tr('Close'),
            ),
          ],
        ),
        const SizedBox(height: 16),
        LayoutBuilder(
          builder: (context, constraints) {
            final twoColumns = constraints.maxWidth >= 300;
            final width = twoColumns
                ? (constraints.maxWidth - 10) / 2
                : constraints.maxWidth;
            return Wrap(
              spacing: 10,
              runSpacing: 10,
              children: [
                for (final link in SocialLinks.all)
                  SizedBox(
                    width: width,
                    child: _SocialCard(
                      link: link,
                      opener: opener,
                      compact: !twoColumns,
                    ),
                  ),
              ],
            );
          },
        ),
      ],
    );
  }
}

class _SocialCard extends StatelessWidget {
  const _SocialCard({
    required this.link,
    required this.opener,
    required this.compact,
  });

  final SocialLink link;
  final SocialLinkOpener opener;
  final bool compact;

  Future<void> _open() async {
    await opener(link.url);
  }

  @override
  Widget build(BuildContext context) {
    final rtl = Directionality.of(context) == TextDirection.rtl;
    return Material(
      color: Colors.transparent,
      child: InkWell(
        key: Key('socialCard_${link.platform.name}'),
        onTap: _open,
        borderRadius: BorderRadius.circular(14),
        splashColor: AppColors.activeFill.withValues(alpha: 0.14),
        highlightColor: AppColors.activeFill.withValues(alpha: 0.06),
        child: Ink(
          padding: EdgeInsets.symmetric(
            horizontal: compact ? 12 : 10,
            vertical: compact ? 10 : 9,
          ),
          decoration: BoxDecoration(
            color: AppColors.glassTint.withValues(alpha: 0.55),
            borderRadius: BorderRadius.circular(14),
            border: Border.all(color: AppColors.hairline, width: 0.7),
          ),
          child: Row(
            children: [
              SocialMedallion(
                link: link,
                size: compact ? 32 : 34,
                opener: opener,
              ),
              const SizedBox(width: 9),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    VText(
                      link.name,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: AppTypography.ui(12, FontWeight.w600),
                    ),
                    if (!link.handleIsLabel) ...[
                      const SizedBox(height: 2),
                      VText(
                        link.handle,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: AppTypography.mono(
                          size: 9.5,
                          weight: FontWeight.w400,
                          color: AppColors.textMuted,
                        ),
                      ),
                    ],
                  ],
                ),
              ),
              const SizedBox(width: 4),
              Icon(
                rtl ? Icons.north_west_rounded : Icons.north_east_rounded,
                size: 13,
                color: AppColors.textMuted,
              ),
            ],
          ),
        ),
      ),
    );
  }
}