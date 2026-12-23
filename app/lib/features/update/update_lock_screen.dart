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

class UpdateLockScreen extends StatefulWidget {
  const UpdateLockScreen({
    super.key,
    required this.strings,
    required this.onUpdate,
    this.currentVersion,
    this.latestVersion,
    this.notes,
    this.motion = true,
    this.opener = openSocialUrl,
  });

  final UpdateStrings strings;
  final Future<bool> Function() onUpdate;
  final String? currentVersion;
  final String? latestVersion;
  final String? notes;
  final bool motion;
  final SocialLinkOpener opener;

  @override
  State<UpdateLockScreen> createState() => _UpdateLockScreenState();
}

class _UpdateLockScreenState extends State<UpdateLockScreen> {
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
    final current = widget.currentVersion;
    final latest = widget.latestVersion;
    final showTransition =
        current != null && latest != null && latest.isNotEmpty;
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
                          Container(
                            padding: const EdgeInsets.all(10),
                            decoration: BoxDecoration(
                              shape: BoxShape.circle,
                              boxShadow: [
                                BoxShadow(
                                  color: AppColors.glow.withValues(
                                    alpha: 0.18,
                                  ),
                                  blurRadius: 24,
                                  spreadRadius: 2,
                                ),
                              ],
                            ),
                            child: Image.asset(
                              'assets/branding/vesper_shield.png',
                              width: 38,
                              height: 44,
                              fit: BoxFit.contain,
                              filterQuality: FilterQuality.high,
                            ),
                          ),
                          const SizedBox(height: 18),
                          VText(
                            strings.lockTitle,
                            textAlign: TextAlign.center,
                            style: AppTypography.ui(
                              26,
                              FontWeight.w600,
                              height: 1.15,
                              letterSpacing: -0.4,
                            ),
                          ),
                          if (showTransition) ...[
                            const SizedBox(height: 12),
                            _VersionTransitionPill(
                              from: 'v$current',
                              to: 'v$latest',
                            ),
                          ],
                          const SizedBox(height: 12),
                          VText(
                            strings.lockBody,
                            textAlign: TextAlign.center,
                            style: AppTypography.ui(
                              13,
                              FontWeight.w400,
                              color: AppColors.textSecondary,
                              height: 1.55,
                            ),
                          ),
                          if (widget.notes != null) ...[
                            const SizedBox(height: 10),
                            VText(
                              widget.notes!,
                              textAlign: TextAlign.center,
                              maxLines: 3,
                              overflow: TextOverflow.ellipsis,
                              style: AppTypography.ui(
                                11.5,
                                FontWeight.w400,
                                color: AppColors.textMuted,
                                height: 1.45,
                              ),
                            ),
                          ],
                          const SizedBox(height: 24),
                          UpdatePrimaryButton(
                            key: const Key('updateLockAction'),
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
                          Container(
                            height: 0.6,
                            color: AppColors.hairline,
                          ),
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
                          LayoutBuilder(
                            builder: (context, constraints) {
                              final medallions = [
                                for (final link in SocialLinks.all)
                                  SocialMedallion(
                                    key: Key(
                                      'lockSocial_${link.platform.name}',
                                    ),
                                    link: link,
                                    size: 44,
                                    opener: widget.opener,
                                  ),
                              ];
                              if (constraints.maxWidth >= 340) {
                                return Wrap(
                                  alignment: WrapAlignment.center,
                                  spacing: 12,
                                  runSpacing: 10,
                                  children: medallions,
                                );
                              }
                              return Column(
                                children: [
                                  Row(
                                    mainAxisAlignment:
                                        MainAxisAlignment.center,
                                    children: [
                                      for (var index = 0; index < 3; index++)
                                        Padding(
                                          padding:
                                              const EdgeInsets.symmetric(
                                                horizontal: 5,
                                              ),
                                          child: medallions[index],
                                        ),
                                    ],
                                  ),
                                  const SizedBox(height: 10),
                                  Row(
                                    mainAxisAlignment:
                                        MainAxisAlignment.center,
                                    children: [
                                      for (var index = 3; index < 6; index++)
                                        Padding(
                                          padding:
                                              const EdgeInsets.symmetric(
                                                horizontal: 5,
                                              ),
                                          child: medallions[index],
                                        ),
                                    ],
                                  ),
                                ],
                              );
                            },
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

class _VersionTransitionPill extends StatelessWidget {
  const _VersionTransitionPill({required this.from, required this.to});

  final String from;
  final String to;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 5),
      decoration: BoxDecoration(
        color: AppColors.glassTint.withValues(alpha: 0.55),
        borderRadius: BorderRadius.circular(999),
        border: Border.all(color: AppColors.hairline, width: 0.7),
      ),
      child: Directionality(
        textDirection: TextDirection.ltr,
        child: Text(
          '$from  →  $to',
          style: AppTypography.mono(
            size: 11,
            weight: FontWeight.w500,
            color: AppColors.textSecondary,
          ),
        ),
      ),
    );
  }
}