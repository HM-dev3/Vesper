import 'package:material_ui/material_ui.dart';

import '../../core/social_links.dart';
import '../../core/update/update_strings.dart';
import '../../l10n/v_text.dart';
import '../../theme/app_colors.dart';
import '../../theme/app_typography.dart';
import '../../widgets/glass_panel.dart';
import '../../widgets/monochrome_light_field.dart';
import '../../widgets/obsidian_backdrop.dart';
import '../../widgets/social_medallion.dart';
import 'update_widgets.dart';

class IntegrityAlertScreen extends StatefulWidget {
  const IntegrityAlertScreen({
    super.key,
    required this.strings,
    required this.onUpdate,
    this.motion = true,
    this.opener = openSocialUrl,
  });

  final UpdateStrings strings;
  final Future<bool> Function() onUpdate;
  final bool motion;
  final SocialLinkOpener opener;

  @override
  State<IntegrityAlertScreen> createState() => _IntegrityAlertScreenState();
}

class _IntegrityAlertScreenState extends State<IntegrityAlertScreen> {
  bool _opening = false;
  bool _failed = false;

  Future<void> _tap() async {
    if (_opening) {
      return;
    }
    setState(() {
      _opening = true;
      _failed = false;
    });
    final opened = await widget.onUpdate();
    if (!mounted) {
      return;
    }
    setState(() {
      _opening = false;
      _failed = !opened;
    });
  }

  @override
  Widget build(BuildContext context) {
    final strings = widget.strings;
    return PopScope(
      canPop: false,
      child: Scaffold(
        backgroundColor: AppColors.canvas,
        body: MonochromeLightField(
          state: LightFieldState.off,
          active: true,
          motion: widget.motion,
          child: ObsidianBackdrop(
            child: SafeArea(
              child: Center(
                child: SingleChildScrollView(
                  padding: const EdgeInsets.all(24),
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 460),
                    child: GlassPanel(
                      radius: 24,
                      padding: const EdgeInsets.fromLTRB(28, 30, 28, 26),
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Image.asset(
                            'assets/branding/vesper_shield.png',
                            width: 38,
                            height: 44,
                            fit: BoxFit.contain,
                            filterQuality: FilterQuality.high,
                          ),
                          const SizedBox(height: 18),
                          VText(
                            strings.integrityTitle,
                            textAlign: TextAlign.center,
                            style: AppTypography.ui(
                              26,
                              FontWeight.w600,
                              height: 1.15,
                              letterSpacing: -0.4,
                            ),
                          ),
                          const SizedBox(height: 12),
                          VText(
                            strings.integrityBody,
                            textAlign: TextAlign.center,
                            style: AppTypography.ui(
                              13,
                              FontWeight.w400,
                              color: AppColors.textSecondary,
                              height: 1.55,
                            ),
                          ),
                          const SizedBox(height: 24),
                          UpdatePrimaryButton(
                            key: const Key('integrityUpdateAction'),
                            label: strings.updateNow,
                            onTap: _tap,
                            height: 52,
                            expand: true,
                            busy: _opening,
                          ),
                          if (_failed) ...[
                            const SizedBox(height: 12),
                            VText(
                              strings.linkError,
                              textAlign: TextAlign.center,
                              style: AppTypography.ui(
                                11,
                                FontWeight.w400,
                                color: AppColors.textMuted,
                                height: 1.4,
                              ),
                            ),
                          ],
                          const SizedBox(height: 22),
                          Container(height: 0.6, color: AppColors.hairline),
                          const SizedBox(height: 14),
                          VText(
                            strings.dockLabel,
                            textAlign: TextAlign.center,
                            style: AppTypography.ui(
                              9.5,
                              FontWeight.w600,
                              color: AppColors.textMuted,
                              letterSpacing: 1.2,
                            ),
                          ),
                          const SizedBox(height: 12),
                          Wrap(
                            alignment: WrapAlignment.center,
                            spacing: 12,
                            runSpacing: 10,
                            children: [
                              for (final link in SocialLinks.all)
                                SocialMedallion(
                                  key: Key(
                                    'integritySocial_${link.platform.name}',
                                  ),
                                  link: link,
                                  size: 44,
                                  opener: widget.opener,
                                ),
                            ],
                          ),
                        ],
                      ),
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
