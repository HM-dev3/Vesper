import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../l10n/app_locale.dart';
import '../../l10n/v_text.dart';
import '../../theme/app_colors.dart';
import '../../theme/app_typography.dart';
import '../../widgets/glass_panel.dart';
import '../../widgets/monochrome_light_field.dart';
import '../../widgets/obsidian_backdrop.dart';
import '../update/update_widgets.dart';

typedef OnboardingPermissionRequest = Future<bool> Function();

class OnboardingScreen extends StatefulWidget {
  const OnboardingScreen({
    super.key,
    required this.onCompleted,
    required this.onLanguageChanged,
    this.initialLanguage = 'en',
    this.requestVpn,
    this.requestNotifications,
    this.openBatterySettings,
    this.desktopSetup,
    this.maxWidth = 560,
    this.motion = true,
  });

  final VoidCallback onCompleted;
  final ValueChanged<String> onLanguageChanged;
  final String initialLanguage;
  final OnboardingPermissionRequest? requestVpn;
  final OnboardingPermissionRequest? requestNotifications;
  final Future<void> Function()? openBatterySettings;
  final Widget? desktopSetup;
  final double maxWidth;
  final bool motion;

  @override
  State<OnboardingScreen> createState() => _OnboardingScreenState();
}

class _OnboardingScreenState extends State<OnboardingScreen> {
  int _step = 0;
  final String _language = 'en';
  bool _agreed = false;
  bool _busyVpn = false;
  bool _busyNotifications = false;
  bool _vpnGranted = false;
  bool _notificationsGranted = false;
  bool _batteryOpened = false;

  @override
  void initState() {
    super.initState();
    _vpnGranted = widget.requestVpn == null;
  }

  Future<void> _grantVpn() async {
    final request = widget.requestVpn;
    if (_vpnGranted || _busyVpn || request == null) {
      return;
    }
    setState(() => _busyVpn = true);
    var granted = false;
    try {
      granted = await request();
    } catch (_) {}
    if (!mounted) {
      return;
    }
    setState(() {
      _busyVpn = false;
      _vpnGranted = granted;
    });
  }

  Future<void> _grantNotifications() async {
    final request = widget.requestNotifications;
    if (_notificationsGranted || _busyNotifications || request == null) {
      return;
    }
    setState(() => _busyNotifications = true);
    var granted = false;
    try {
      granted = await request();
    } catch (_) {}
    if (!mounted) {
      return;
    }
    setState(() {
      _busyNotifications = false;
      _notificationsGranted = granted;
    });
  }

  Future<void> _openBattery() async {
    final open = widget.openBatterySettings;
    if (open == null) {
      setState(() => _batteryOpened = true);
      return;
    }
    try {
      await open();
    } catch (_) {}
    if (mounted) {
      setState(() => _batteryOpened = true);
    }
  }

  void _continue() {
    HapticFeedback.lightImpact();
    if (_step < 2) {
      setState(() => _step += 1);
      return;
    }
    widget.onCompleted();
  }

  bool get _canContinue {
    return switch (_step) {
      0 => true,
      1 => _agreed,
      _ => widget.desktopSetup != null || (_vpnGranted && !_busyVpn),
    };
  }

  @override
  Widget build(BuildContext context) {
    return PopScope(
      canPop: _step == 0,
      onPopInvokedWithResult: (didPop, result) {
        if (!didPop && _step > 0) {
          setState(() => _step -= 1);
        }
      },
      child: Scaffold(
        backgroundColor: AppColors.canvas,
        body: MonochromeLightField(
          state: LightFieldState.off,
          active: true,
          motion: widget.motion,
          child: ObsidianBackdrop(
            child: SafeArea(
              child: Center(
                child: ConstrainedBox(
                  constraints: BoxConstraints(maxWidth: widget.maxWidth),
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
                        const SizedBox(height: 18),
                        _StepIndicator(step: _step),
                        const SizedBox(height: 16),
                        AnimatedSwitcher(
                          duration: const Duration(milliseconds: 220),
                          child: switch (_step) {
                            0 => _WelcomeStep(
                              key: ValueKey('welcome-$_language'),
                            ),
                            1 => _AgreementStep(
                              key: ValueKey('agreement-$_language'),
                              agreed: _agreed,
                              onChanged: (value) =>
                                  setState(() => _agreed = value),
                            ),
                            _ => widget.desktopSetup != null
                                ? KeyedSubtree(
                                    key: ValueKey('desktop-$_language'),
                                    child: widget.desktopSetup!,
                                  )
                                : _PermissionsStep(
                                    key: ValueKey('permissions-$_language'),
                                    vpnGranted: _vpnGranted,
                                    notificationsGranted:
                                        _notificationsGranted,
                                    batteryOpened: _batteryOpened,
                                    busyVpn: _busyVpn,
                                    busyNotifications: _busyNotifications,
                                    onVpn: _grantVpn,
                                    onNotifications: _grantNotifications,
                                    onBattery: _openBattery,
                                  ),
                          },
                        ),
                        const SizedBox(height: 18),
                        if (_step > 0) ...[
                          Align(
                            alignment: AlignmentDirectional.centerStart,
                            child: TextButton(
                              onPressed: () =>
                                  setState(() => _step -= 1),
                              style: TextButton.styleFrom(
                                foregroundColor: AppColors.textSecondary,
                                padding: const EdgeInsets.symmetric(
                                  horizontal: 6,
                                ),
                                minimumSize: const Size(0, 32),
                                tapTargetSize:
                                    MaterialTapTargetSize.shrinkWrap,
                                textStyle: AppTypography.ui(
                                  11.5,
                                  FontWeight.w500,
                                ),
                              ),
                              child: VText('Back'),
                            ),
                          ),
                          const SizedBox(height: 6),
                        ],
                        Opacity(
                          opacity: _canContinue ? 1 : 0.45,
                          child: UpdatePrimaryButton(
                            key: const Key('onboardingContinue'),
                            label: _step == 2
                                ? AppLocale.tr('Finish')
                                : AppLocale.tr('Continue'),
                            height: 50,
                            expand: true,
                            onTap: _canContinue ? _continue : null,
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
      ),
    );
  }
}

class _StepIndicator extends StatelessWidget {
  const _StepIndicator({required this.step});

  final int step;

  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        for (var index = 0; index < 3; index++) ...[
          if (index > 0) const SizedBox(width: 6),
          Expanded(
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 220),
              height: 2,
              decoration: BoxDecoration(
                color: index <= step ? AppColors.ink : AppColors.hairline,
                borderRadius: BorderRadius.circular(2),
              ),
            ),
          ),
        ],
      ],
    );
  }
}

class _WelcomeStep extends StatelessWidget {
  const _WelcomeStep({super.key});

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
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
        const SizedBox(height: 18),
        VText(
          'Welcome to Vesper',
          textAlign: TextAlign.center,
          style: AppTypography.ui(
            26,
            FontWeight.w600,
            height: 1.12,
            letterSpacing: -0.5,
          ),
        ),
        const SizedBox(height: 6),
        VText(
          'Private, fast, and effortless.',
          textAlign: TextAlign.center,
          style: AppTypography.ui(
            12,
            FontWeight.w400,
            color: AppColors.textSecondary,
          ),
        ),
        const SizedBox(height: 20),
        _FeatureRow(
          icon: Icons.bolt_rounded,
          title: 'Fastest Encrypted VPN',
          body:
              'Connects automatically to the fastest verified server or '
              'Cloudflare WARP with zero-leak protection.',
        ),
        const SizedBox(height: 12),
        _FeatureRow(
          icon: Icons.dns_outlined,
          title: 'Zero-Overhead DNS Shield & Gaming Mode',
          body:
              'Blocks ads and trackers locally and pre-warms gaming servers '
              'without routing game traffic through the tunnel.',
        ),
        const SizedBox(height: 12),
        _FeatureRow(
          icon: Icons.lock_outline_rounded,
          title: 'Local-First Privacy',
          body:
              'Zero accounts, zero ads, zero tracking. Credentials stay '
              'sealed on your device.',
        ),
      ],
    );
  }
}

class _FeatureRow extends StatelessWidget {
  const _FeatureRow({
    required this.icon,
    required this.title,
    required this.body,
  });

  final IconData icon;
  final String title;
  final String body;

  @override
  Widget build(BuildContext context) {
    return GlassPanel(
      radius: 16,
      padding: const EdgeInsetsDirectional.fromSTEB(14, 12, 14, 12),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Container(
            width: 34,
            height: 34,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              border: Border.all(color: AppColors.hairline),
              color: AppColors.glassTint.withValues(alpha: 0.6),
            ),
            child: Icon(icon, size: 17, color: AppColors.ink),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                VText(
                  title,
                  style: AppTypography.ui(13, FontWeight.w600, height: 1.3),
                ),
                const SizedBox(height: 3),
                VText(
                  body,
                  style: AppTypography.ui(
                    11,
                    FontWeight.w400,
                    color: AppColors.textSecondary,
                    height: 1.5,
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _AgreementStep extends StatelessWidget {
  const _AgreementStep({
    super.key,
    required this.agreed,
    required this.onChanged,
  });

  final bool agreed;
  final ValueChanged<bool> onChanged;

  @override
  Widget build(BuildContext context) {
    return GlassPanel(
      radius: 18,
      padding: const EdgeInsets.fromLTRB(20, 20, 20, 18),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          VText(
            'Privacy you can verify',
            style: AppTypography.ui(22, FontWeight.w600, height: 1.15),
          ),
          const SizedBox(height: 10),
          VText(
            'Vesper has no user accounts and never logs your traffic. '
            'Routes use free public servers, Cloudflare WARP, or your own '
            'BYOS server.',
            style: AppTypography.ui(
              12,
              FontWeight.w400,
              color: AppColors.textSecondary,
              height: 1.55,
            ),
          ),
          const SizedBox(height: 8),
          VText(
            'DNS filtering runs entirely on your device, and the app verifies '
            'its version online through a signed update check.',
            style: AppTypography.ui(
              12,
              FontWeight.w400,
              color: AppColors.textSecondary,
              height: 1.55,
            ),
          ),
          const SizedBox(height: 16),
          Material(
            color: Colors.transparent,
            child: InkWell(
              key: const Key('onboardingAgreement'),
              onTap: () => onChanged(!agreed),
              borderRadius: BorderRadius.circular(12),
              splashColor: AppColors.activeFill.withValues(alpha: 0.10),
              child: Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 12,
                  vertical: 11,
                ),
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(12),
                  border: Border.all(
                    color: agreed
                        ? AppColors.activeHairline
                        : AppColors.hairline,
                  ),
                ),
                child: Row(
                  children: [
                    AnimatedContainer(
                      duration: const Duration(milliseconds: 160),
                      width: 18,
                      height: 18,
                      decoration: BoxDecoration(
                        color: agreed
                            ? AppColors.activeFill
                            : Colors.transparent,
                        borderRadius: BorderRadius.circular(5),
                        border: Border.all(
                          color: agreed
                              ? AppColors.activeFill
                              : AppColors.textMuted,
                          width: 1.2,
                        ),
                      ),
                      child: agreed
                          ? Icon(
                              Icons.check_rounded,
                              size: 13,
                              color: AppColors.onActive,
                            )
                          : null,
                    ),
                    const SizedBox(width: 10),
                    Expanded(
                      child: VText(
                        'I understand and agree to use Vesper',
                        style: AppTypography.ui(
                          12.5,
                          FontWeight.w500,
                          height: 1.35,
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _PermissionsStep extends StatelessWidget {
  const _PermissionsStep({
    super.key,
    required this.vpnGranted,
    required this.notificationsGranted,
    required this.batteryOpened,
    required this.busyVpn,
    required this.busyNotifications,
    required this.onVpn,
    required this.onNotifications,
    required this.onBattery,
  });

  final bool vpnGranted;
  final bool notificationsGranted;
  final bool batteryOpened;
  final bool busyVpn;
  final bool busyNotifications;
  final VoidCallback onVpn;
  final VoidCallback onNotifications;
  final VoidCallback onBattery;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        VText(
          'Permissions setup',
          style: AppTypography.ui(22, FontWeight.w600, height: 1.15),
        ),
        const SizedBox(height: 6),
        VText(
          'Vesper needs these to protect you from the first tap.',
          style: AppTypography.ui(
            12,
            FontWeight.w400,
            color: AppColors.textSecondary,
            height: 1.5,
          ),
        ),
        const SizedBox(height: 14),
        _PermissionRow(
          key: const Key('onboardingVpnRow'),
          icon: Icons.shield_outlined,
          title: 'VPN Protection',
          body:
              'Required so Android lets Vesper establish the encrypted '
              'tunnel.',
          status: vpnGranted
              ? _PermissionStatus.granted
              : _PermissionStatus.allow,
          busy: busyVpn,
          onTap: onVpn,
        ),
        const SizedBox(height: 10),
        _PermissionRow(
          key: const Key('onboardingNotificationsRow'),
          icon: Icons.notifications_none_rounded,
          title: 'Notifications',
          body:
              'Active shield status, quick disconnect, and update alerts. '
              'Android 13 and newer.',
          status: notificationsGranted
              ? _PermissionStatus.granted
              : _PermissionStatus.allow,
          busy: busyNotifications,
          onTap: onNotifications,
        ),
        const SizedBox(height: 10),
        _PermissionRow(
          key: const Key('onboardingBatteryRow'),
          icon: Icons.battery_charging_full_rounded,
          title: 'Background stability',
          body:
              'Optional. Stops aggressive battery managers from killing '
              'active tunnels.',
          status: batteryOpened
              ? _PermissionStatus.granted
              : _PermissionStatus.optional,
          busy: false,
          onTap: onBattery,
        ),
      ],
    );
  }
}

enum _PermissionStatus { granted, allow, optional }

class _PermissionRow extends StatelessWidget {
  const _PermissionRow({
    super.key,
    required this.icon,
    required this.title,
    required this.body,
    required this.status,
    required this.busy,
    required this.onTap,
  });

  final IconData icon;
  final String title;
  final String body;
  final _PermissionStatus status;
  final bool busy;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final chipLabel = switch (status) {
      _PermissionStatus.granted => AppLocale.tr('Granted'),
      _PermissionStatus.allow => AppLocale.tr('Allow'),
      _PermissionStatus.optional => AppLocale.tr('Optional'),
    };
    final elevated = status == _PermissionStatus.allow;
    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(16),
        splashColor: AppColors.activeFill.withValues(alpha: 0.10),
        highlightColor: AppColors.activeFill.withValues(alpha: 0.05),
        child: GlassPanel(
          radius: 16,
          padding: const EdgeInsetsDirectional.fromSTEB(14, 12, 12, 12),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.center,
            children: [
              Container(
                width: 32,
                height: 32,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  border: Border.all(color: AppColors.hairline),
                  color: AppColors.glassTint.withValues(alpha: 0.6),
                ),
                child: Icon(icon, size: 16, color: AppColors.ink),
              ),
              const SizedBox(width: 11),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    VText(
                      title,
                      style: AppTypography.ui(12.5, FontWeight.w600),
                    ),
                    const SizedBox(height: 2),
                    VText(
                      body,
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
              if (busy)
                SizedBox(
                  width: 16,
                  height: 16,
                  child: CircularProgressIndicator(
                    strokeWidth: 1.5,
                    valueColor: AlwaysStoppedAnimation<Color>(
                      AppColors.textSecondary,
                    ),
                  ),
                )
              else
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 6,
                  ),
                  decoration: BoxDecoration(
                    color: elevated
                        ? AppColors.activeFill
                        : Colors.transparent,
                    borderRadius: BorderRadius.circular(999),
                    border: Border.all(
                      color: elevated
                          ? AppColors.activeFill
                          : AppColors.hairline,
                    ),
                  ),
                  child: VText(
                    chipLabel,
                    maxLines: 1,
                    style: AppTypography.ui(
                      10.5,
                      FontWeight.w600,
                      color: elevated
                          ? AppColors.onActive
                          : AppColors.textSecondary,
                    ),
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}