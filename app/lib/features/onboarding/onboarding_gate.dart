import 'dart:io';

import 'package:flutter_local_notifications/flutter_local_notifications.dart';
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import '../../core/android_vpn_bridge.dart';
import '../../core/app_lifecycle.dart';
import '../../core/onboarding_store.dart';
import '../../core/preferences_controller.dart';
import '../../core/update/update_gate_controller.dart';
import '../../l10n/app_locale.dart';
import '../../l10n/v_text.dart';
import '../../theme/app_colors.dart';
import '../../theme/app_typography.dart';
import '../../widgets/obsidian_backdrop.dart';
import 'onboarding_screen.dart';
import 'onboarding_windows.dart';

class OnboardingGate extends StatefulWidget {
  const OnboardingGate({
    super.key,
    required this.child,
    this.store,
    this.requestVpn,
    this.requestNotifications,
    this.openBatterySettings,
  });

  final Widget child;
  final OnboardingStore? store;
  final OnboardingPermissionRequest? requestVpn;
  final OnboardingPermissionRequest? requestNotifications;
  final Future<void> Function()? openBatterySettings;

  @override
  State<OnboardingGate> createState() => _OnboardingGateState();
}

class _OnboardingGateState extends State<OnboardingGate> {
  late final OnboardingStore _store = widget.store ?? SecureOnboardingStore();
  bool _loading = true;
  bool _completed = false;

  static final AndroidVpnBridge _bridge = AndroidVpnBridge();

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final completed = await _store.isCompleted();
    if (!mounted) {
      return;
    }
    setState(() {
      _completed = completed;
      _loading = false;
    });
  }

  Future<bool> _requestVpn() async {
    if (widget.requestVpn != null) {
      return widget.requestVpn!();
    }
    if (!Platform.isAndroid) {
      return true;
    }
    try {
      return await _bridge.prepareVpn();
    } catch (_) {
      return false;
    }
  }

  Future<bool> _requestNotifications() async {
    if (widget.requestNotifications != null) {
      return widget.requestNotifications!();
    }
    if (!Platform.isAndroid) {
      return true;
    }
    try {
      final plugin = FlutterLocalNotificationsPlugin();
      final android = plugin
          .resolvePlatformSpecificImplementation<
            AndroidFlutterLocalNotificationsPlugin
          >();
      final granted = await android?.requestNotificationsPermission() ?? false;
      if (granted && mounted) {
        try {
          context.read<UpdateGateController>().onNotificationsPermissionGranted();
        } catch (_) {}
      }
      return granted;
    } catch (_) {
      return false;
    }
  }

  Future<void> _openBattery() async {
    if (widget.openBatterySettings != null) {
      return widget.openBatterySettings!();
    }
    if (!Platform.isAndroid) {
      return;
    }
    try {
      await _bridge.openBatterySettings();
    } catch (_) {}
  }

  Future<void> _finish() async {
    await _store.markCompleted();
    if (!mounted) {
      return;
    }
    setState(() => _completed = true);
  }

  @override
  Widget build(BuildContext context) {
    if (_completed) {
      return widget.child;
    }
    if (_loading) {
      return const _OnboardingSplash();
    }
    final preferences = context.watch<PreferencesController>();
    final lifecycle = context.watch<AppLifecycleManager>();
    const language = 'en';
    AppLocale.set(language);
    return OnboardingScreen(
      initialLanguage: language,
      motion: preferences.value.backgroundMotion && lifecycle.foreground,
      requestVpn: _requestVpn,
      requestNotifications: _requestNotifications,
      openBatterySettings: _openBattery,
      desktopSetup: Platform.isWindows ? const WindowsSetupPanel() : null,
      maxWidth: Platform.isWindows ? 540 : 560,
      onLanguageChanged: (code) => preferences.setAppLanguage(code),
      onCompleted: _finish,
    );
  }
}

class _OnboardingSplash extends StatelessWidget {
  const _OnboardingSplash();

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