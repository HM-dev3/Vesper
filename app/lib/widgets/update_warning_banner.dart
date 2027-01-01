import 'dart:async';
import 'dart:ui' show ImageFilter;

import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import '../core/update/update_gate_controller.dart';
import '../core/update/update_strings.dart';
import '../l10n/v_text.dart';
import '../theme/app_colors.dart';
import '../theme/app_typography.dart';
import 'glass_panel.dart';

class UpdateWarningBannerHost extends StatefulWidget {
  const UpdateWarningBannerHost({super.key});

  @override
  State<UpdateWarningBannerHost> createState() =>
      _UpdateWarningBannerHostState();
}

class _UpdateWarningBannerHostState extends State<UpdateWarningBannerHost> {
  bool _failed = false;

  Future<void> _open() async {
    final gate = context.read<UpdateGateController>();
    final opened = await gate.openUpdateLink();
    if (!mounted) {
      return;
    }
    setState(() => _failed = !opened);
  }

  @override
  Widget build(BuildContext context) {
    final gate = context.watch<UpdateGateController>();
    final evaluation = gate.evaluation;
    if (gate.phase != UpdateGatePhase.updateAvailable || evaluation == null) {
      return const SizedBox.shrink();
    }
    final strings = gate.strings;
    return UpdateWarningBanner(
      strings: strings,
      version: evaluation.latestVersion ?? '',
      remaining: gate.countdown,
      notes: strings.notes(
        notesEn: evaluation.notesEn,
        notesFaAf: evaluation.notesFaAf,
      ),
      failed: _failed,
      onUpdate: () => unawaited(_open()),
    );
  }
}

class UpdateWarningBanner extends StatefulWidget {
  const UpdateWarningBanner({
    super.key,
    required this.strings,
    required this.version,
    required this.onUpdate,
    this.remaining,
    this.notes,
    this.failed = false,
  });

  final UpdateStrings strings;
  final String version;
  final Duration? remaining;
  final String? notes;
  final bool failed;
  final VoidCallback onUpdate;

  @override
  State<UpdateWarningBanner> createState() => _UpdateWarningBannerState();
}

class _UpdateWarningBannerState extends State<UpdateWarningBanner>
    with SingleTickerProviderStateMixin {
  late final AnimationController _pulse = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 1500),
  )..repeat(reverse: true);

  @override
  void dispose() {
    _pulse.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final light = AppColors.isLight;
    final strings = widget.strings;
    return ClipRRect(
      borderRadius: BorderRadius.circular(22),
      child: BackdropFilter(
        filter: ImageFilter.blur(sigmaX: 16, sigmaY: 16),
        child: Container(
          decoration: liquidGlassDecoration(radius: 22, accent: true),
          child: Stack(
            children: [
              Positioned(
                top: 0,
                left: 16,
                right: 16,
                child: IgnorePointer(
                  child: Container(
                    height: 1,
                    decoration: BoxDecoration(
                      gradient: LinearGradient(
                        colors: [
                          AppColors.specular.withValues(alpha: 0),
                          AppColors.specular.withValues(
                            alpha: light ? 0.5 : 0.9,
                          ),
                          AppColors.specular.withValues(alpha: 0),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
              Padding(
                padding: const EdgeInsetsDirectional.fromSTEB(14, 11, 10, 10),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Row(
                      children: [
                        _PulseDot(animation: _pulse),
                        const SizedBox(width: 9),
                        Expanded(
                          child: VText(
                            strings.bannerTitle(widget.version),
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: AppTypography.ui(12.5, FontWeight.w600),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 9),
                    Row(
                      children: [
                        Expanded(
                          child: VText(
                            widget.failed
                                ? strings.linkError
                                : widget.notes ?? '',
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: AppTypography.ui(
                              10.5,
                              FontWeight.w400,
                              color: AppColors.textMuted,
                            ),
                          ),
                        ),
                        const SizedBox(width: 10),
                        _BannerActionButton(
                          label: strings.updateAction,
                          onTap: widget.onUpdate,
                        ),
                      ],
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _PulseDot extends StatelessWidget {
  const _PulseDot({required this.animation});

  final Animation<double> animation;

  @override
  Widget build(BuildContext context) {
    final glow = AppColors.glow;
    return AnimatedBuilder(
      animation: animation,
      builder: (context, _) {
        final value = 0.45 + 0.55 * animation.value;
        return Container(
          width: 7,
          height: 7,
          decoration: BoxDecoration(
            color: AppColors.ink.withValues(alpha: value),
            shape: BoxShape.circle,
            boxShadow: [
              BoxShadow(
                color: glow.withValues(alpha: 0.45 * animation.value),
                blurRadius: 8,
                spreadRadius: 1,
              ),
            ],
          ),
        );
      },
    );
  }
}

class _BannerActionButton extends StatelessWidget {
  const _BannerActionButton({required this.label, required this.onTap});

  final String label;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final radius = BorderRadius.circular(999);
    return Material(
      color: Colors.transparent,
      child: InkWell(
        key: const Key('updateBannerAction'),
        onTap: onTap,
        borderRadius: radius,
        splashColor: AppColors.onActive.withValues(alpha: 0.16),
        highlightColor: AppColors.onActive.withValues(alpha: 0.08),
        child: Ink(
          height: 36,
          decoration: BoxDecoration(
            gradient: liquidGlassSolidGradient(),
            borderRadius: radius,
            border: Border.all(color: Colors.white.withValues(alpha: 0.4)),
            boxShadow: [
              BoxShadow(
                color: AppColors.glow.withValues(alpha: 0.26),
                blurRadius: 14,
                spreadRadius: 0.2,
              ),
            ],
          ),
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 16),
            child: Center(
              widthFactor: 1,
              child: VText(
                label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: AppTypography.ui(
                  12,
                  FontWeight.w700,
                  color: AppColors.onActive,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
