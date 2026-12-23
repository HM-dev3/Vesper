import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import '../../core/app_config.dart';
import '../../core/app_lifecycle.dart';
import '../../core/preferences_controller.dart';
import '../../core/social_links.dart';
import '../../core/support_gate_store.dart';
import '../../l10n/v_text.dart';
import '../../theme/app_colors.dart';
import '../../theme/app_typography.dart';
import '../../widgets/monochrome_light_field.dart';
import '../../widgets/obsidian_backdrop.dart';
import '../update/update_widgets.dart';
import 'support_accounts.dart';

class SupportGate extends StatefulWidget {
  const SupportGate({
    super.key,
    required this.child,
    this.store,
    this.opener = openSocialUrl,
  });

  final Widget child;
  final SupportGateStore? store;
  final SocialLinkOpener opener;

  @override
  State<SupportGate> createState() => _SupportGateState();
}

class _SupportGateState extends State<SupportGate> {
  late final SupportGateStore _store =
      widget.store ?? SecureSupportGateStore(AppConfig.version);
  bool _loading = true;
  bool _completed = false;
  bool _revealed = false;
  final Set<String> _clicked = <String>{};
  String? _opening;
  String? _error;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final completed = await _store.isCompleted();
    Set<String> clicked = const <String>{};
    if (!completed) {
      clicked = await _store.clickedAccounts();
    }
    if (!mounted) {
      return;
    }
    final allClicked = kSupportAccounts.every(
      (account) => clicked.contains(account.id),
    );
    setState(() {
      _clicked
        ..clear()
        ..addAll(clicked);
      _completed = completed || allClicked;
      _revealed = completed || allClicked;
      _loading = false;
    });
    if (!completed && allClicked) {
      await _store.markCompleted();
    }
  }

  Future<void> _open(SupportAccount account) async {
    if (_opening != null) {
      return;
    }
    setState(() {
      _opening = account.id;
      _error = null;
    });
    var opened = false;
    try {
      opened = await widget.opener(account.url);
    } catch (_) {
      opened = false;
    }
    if (!mounted) {
      return;
    }
    if (opened) {
      await _store.markClicked(account.id);
      _clicked.add(account.id);
      if (!_completed &&
          kSupportAccounts.every((item) => _clicked.contains(item.id))) {
        await _store.markCompleted();
        _completed = true;
        _scheduleAutoContinue();
      }
    }
    if (!mounted) {
      return;
    }
    setState(() {
      _opening = null;
      if (!opened) {
        _error = 'Could not open ${account.platform}. Please try again.';
      }
    });
  }

  void _continue() {
    if (!_completed) {
      return;
    }
    setState(() => _revealed = true);
  }

  void _scheduleAutoContinue() {
    Future<void>.delayed(const Duration(milliseconds: 900), () {
      if (!mounted || !_completed || _revealed) {
        return;
      }
      setState(() => _revealed = true);
    });
  }

  @override
  Widget build(BuildContext context) {
    if (_revealed) {
      return widget.child;
    }
    if (_loading) {
      return const _SupportSplash();
    }
    final preferences = context.watch<PreferencesController>();
    final lifecycle = context.watch<AppLifecycleManager>();
    final motion = preferences.value.backgroundMotion && lifecycle.foreground;
    final opened = kSupportAccounts
        .where((account) => _clicked.contains(account.id))
        .length;
    final total = kSupportAccounts.length;
    final ready = _completed || opened == total;
    return Scaffold(
      backgroundColor: AppColors.canvas,
      body: MonochromeLightField(
        state: LightFieldState.off,
        active: true,
        motion: motion,
        child: ObsidianBackdrop(
          child: SafeArea(
            child: Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 480),
                child: SingleChildScrollView(
                  padding: const EdgeInsets.fromLTRB(24, 18, 24, 24),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      Row(
                        children: [
                          Image.asset(
                            'assets/branding/vesper_shield.png',
                            width: 22,
                            height: 26,
                            fit: BoxFit.contain,
                            filterQuality: FilterQuality.high,
                          ),
                          const SizedBox(width: 9),
                          const VesperWordmark(size: 14),
                        ],
                      ),
                      const SizedBox(height: 22),
                      Center(
                        child: Container(
                          padding: const EdgeInsets.all(12),
                          decoration: BoxDecoration(
                            shape: BoxShape.circle,
                            boxShadow: [
                              BoxShadow(
                                color: AppColors.glow.withValues(alpha: 0.16),
                                blurRadius: 28,
                                spreadRadius: 3,
                              ),
                            ],
                          ),
                          child: Image.asset(
                            'assets/branding/vesper_shield.png',
                            width: 54,
                            height: 62,
                            fit: BoxFit.contain,
                            filterQuality: FilterQuality.high,
                          ),
                        ),
                      ),
                      const SizedBox(height: 16),
                      VText(
                        'Support Vesper',
                        textAlign: TextAlign.center,
                        style: AppTypography.ui(
                          26,
                          FontWeight.w600,
                          height: 1.12,
                          letterSpacing: -0.5,
                        ),
                      ),
                      const SizedBox(height: 8),
                      VText(
                        'This is the only support we ask for.',
                        textAlign: TextAlign.center,
                        style: AppTypography.ui(
                          13.5,
                          FontWeight.w500,
                          color: AppColors.textSecondary,
                        ),
                      ),
                      const SizedBox(height: 10),
                      VText(
                        'Vesper is free. Please subscribe on YouTube and follow '
                        'on Instagram and TikTok. Open each account below to '
                        'unlock the app.',
                        textAlign: TextAlign.center,
                        style: AppTypography.ui(
                          11.5,
                          FontWeight.w400,
                          color: AppColors.textSecondary,
                          height: 1.5,
                        ),
                      ),
                      const SizedBox(height: 18),
                      Row(
                        children: [
                          Expanded(
                            child: VText(
                              'FOLLOW & SUBSCRIBE',
                              style: AppTypography.ui(
                                9.5,
                                FontWeight.w600,
                                color: AppColors.textMuted,
                                letterSpacing: 1.6,
                              ),
                            ),
                          ),
                          VText(
                            '$opened / $total opened',
                            style: AppTypography.mono(
                              size: 10.5,
                              weight: FontWeight.w500,
                              color: AppColors.textMuted,
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: 8),
                      for (final account in kSupportAccounts) ...[
                        _SupportAccountTile(
                          account: account,
                          opened: _clicked.contains(account.id),
                          busy: _opening == account.id,
                          onTap: () => _open(account),
                        ),
                        const SizedBox(height: 10),
                      ],
                      if (_error != null) ...[
                        const SizedBox(height: 2),
                        VText(
                          _error!,
                          textAlign: TextAlign.center,
                          style: AppTypography.ui(
                            11,
                            FontWeight.w500,
                            color: AppColors.textSecondary,
                          ),
                        ),
                        const SizedBox(height: 10),
                      ],
                      VText(
                        ready
                            ? 'Thank you for supporting Vesper.'
                            : 'Open every account above to unlock Vesper.',
                        textAlign: TextAlign.center,
                        style: AppTypography.ui(
                          11,
                          FontWeight.w400,
                          color: AppColors.textMuted,
                        ),
                      ),
                      const SizedBox(height: 12),
                      Opacity(
                        opacity: ready ? 1 : 0.45,
                        child: UpdatePrimaryButton(
                          key: const Key('supportContinue'),
                          label: 'Continue to Vesper',
                          height: 50,
                          expand: true,
                          onTap: ready ? _continue : null,
                        ),
                      ),
                    ],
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

class _SupportAccountTile extends StatelessWidget {
  const _SupportAccountTile({
    required this.account,
    required this.opened,
    required this.busy,
    required this.onTap,
  });

  final SupportAccount account;
  final bool opened;
  final bool busy;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        key: Key('supportAccount_${account.id}'),
        onTap: busy ? null : onTap,
        borderRadius: BorderRadius.circular(16),
        splashColor: AppColors.ink.withValues(alpha: 0.05),
        highlightColor: AppColors.ink.withValues(alpha: 0.03),
        child: Ink(
          decoration: BoxDecoration(
            color: opened ? AppColors.glassTint : AppColors.surface,
            borderRadius: BorderRadius.circular(16),
            border: Border.all(
              color: opened ? AppColors.activeHairline : AppColors.hairline,
              width: opened ? 1 : 0.6,
            ),
          ),
          padding: const EdgeInsetsDirectional.fromSTEB(14, 12, 14, 12),
          child: Row(
            children: [
              Container(
                width: 38,
                height: 38,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  border: Border.all(color: AppColors.hairline),
                  color: AppColors.glassTint.withValues(alpha: 0.6),
                ),
                child: busy
                    ? const Padding(
                        padding: EdgeInsets.all(11),
                        child: CircularProgressIndicator(strokeWidth: 1.5),
                      )
                    : Icon(account.icon, size: 18, color: AppColors.ink),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    VText(
                      account.platform,
                      style: AppTypography.ui(
                        13.5,
                        FontWeight.w600,
                        height: 1.25,
                      ),
                    ),
                    const SizedBox(height: 2),
                    VText(
                      '${account.handle} · ${account.action}',
                      style: AppTypography.ui(
                        11,
                        FontWeight.w400,
                        color: AppColors.textSecondary,
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(width: 10),
              if (opened)
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(
                      Icons.check_circle_rounded,
                      size: 16,
                      color: AppColors.ink,
                    ),
                    const SizedBox(width: 6),
                    VText(
                      'Opened',
                      style: AppTypography.mono(
                        size: 10.5,
                        weight: FontWeight.w500,
                        color: AppColors.ink,
                      ),
                    ),
                  ],
                )
              else
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 6,
                  ),
                  decoration: BoxDecoration(
                    borderRadius: BorderRadius.circular(999),
                    border: Border.all(color: AppColors.activeHairline),
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(
                        Icons.open_in_new_rounded,
                        size: 12,
                        color: AppColors.ink,
                      ),
                      const SizedBox(width: 5),
                      VText(
                        account.action,
                        style: AppTypography.ui(
                          11,
                          FontWeight.w600,
                          color: AppColors.ink,
                        ),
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

class _SupportSplash extends StatelessWidget {
  const _SupportSplash();

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: AppColors.canvas,
      body: ObsidianBackdrop(
        child: Center(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Image.asset(
                'assets/branding/vesper_shield.png',
                width: 44,
                height: 52,
                fit: BoxFit.contain,
                filterQuality: FilterQuality.high,
              ),
              const SizedBox(height: 14),
              VText(
                'VESPER',
                style: AppTypography.ui(
                  14,
                  FontWeight.w600,
                  letterSpacing: 4,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
