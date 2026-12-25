import 'dart:async';

import 'package:cupertino_ui/cupertino_ui.dart' show GlobalCupertinoLocalizations;
import 'package:flutter_localizations/flutter_localizations.dart'
    hide GlobalMaterialLocalizations, GlobalCupertinoLocalizations;
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import 'core/app_lifecycle.dart';
import 'core/app_services.dart';
import 'core/desktop_bridge.dart';
import 'core/directory_controller.dart';
import 'core/dns_shield_controller.dart';
import 'core/errors.dart';
import 'core/fastest_controller.dart';
import 'core/firewall_controller.dart';
import 'core/preferences_controller.dart';
import 'core/private_vault_controller.dart';
import 'core/theme_controller.dart';
import 'core/tunnel_controller.dart';
import 'core/update/update_gate_controller.dart';
import 'core/windows_controller.dart';
import 'l10n/app_locale.dart';
import 'l10n/generated/app_localizations.dart';
import 'features/onboarding/onboarding_gate.dart';
import 'features/shell/app_shell.dart';
import 'features/support/support_gate.dart';
import 'features/update/update_gate.dart';
import 'theme/app_colors.dart';
import 'theme/app_typography.dart';
import 'theme/app_theme.dart';
import 'widgets/glass_panel.dart';
import 'widgets/obsidian_backdrop.dart';
import 'widgets/status_banner.dart';

import 'package:flutter/services.dart';
import 'l10n/v_text.dart';

class VesperApp extends StatefulWidget {
  const VesperApp({
    super.key,
    required this.services,
    required this.updateGate,
    this.startupAction,
  });

  final AppServices services;
  final UpdateGateController updateGate;
  final String? startupAction;

  @override
  State<VesperApp> createState() => _VesperAppState();
}

class _VesperAppState extends State<VesperApp> {
  final AppLifecycleManager _lifecycle = AppLifecycleManager();
  String _trayLockSignature = '';

  @override
  void initState() {
    super.initState();
    widget.services.theme.addListener(_syncNativeTheme);
    widget.services.preferences.addListener(_syncTrayLockState);
    widget.updateGate.addListener(_syncTrayLockState);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _syncNativeTheme();
      _syncTrayLockState();
    });
  }

  void _syncTrayLockState() {
    if (!DesktopBridge.isDesktop) {
      return;
    }
    final phase = widget.updateGate.phase;
    if (phase != UpdateGatePhase.tamperDetected) {
      _trayLockSignature = '';
      return;
    }
    final language = widget.services.preferences.value.appLanguage;
    final signature = '${phase.name}|$language';
    if (signature == _trayLockSignature) {
      return;
    }
    _trayLockSignature = signature;
    final label = AppLocale.tr('Integrity check failed');
    unawaited(
      DesktopBridge.instance.updateTray(
        status: label,
        connected: false,
        dnsActive: false,
        connect: AppLocale.tr('Connect Fastest'),
        disconnect: AppLocale.tr('Disconnect'),
        switchMode: AppLocale.tr('Switch to DNS Shield'),
        open: AppLocale.tr('Open Vesper'),
        quit: AppLocale.tr('Quit Vesper'),
        locked: true,
        lockStatus: label,
      ),
    );
  }

  void _syncNativeTheme() {
    if (!DesktopBridge.isDesktop) {
      return;
    }
    unawaited(
      DesktopBridge.instance.setTheme(dark: !widget.services.theme.light),
    );
  }

  @override
  void dispose() {
    widget.services.theme.removeListener(_syncNativeTheme);
    widget.services.preferences.removeListener(_syncTrayLockState);
    widget.updateGate.removeListener(_syncTrayLockState);
    _lifecycle.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final services = widget.services;
    return MultiProvider(
      providers: [
        Provider<AppServices>.value(value: services),
        ChangeNotifierProvider<AppLifecycleManager>.value(value: _lifecycle),
        ChangeNotifierProvider<PreferencesController>.value(
          value: services.preferences,
        ),
        ChangeNotifierProvider<DirectoryController>.value(
          value: services.directory,
        ),
        ChangeNotifierProvider<TunnelController>.value(value: services.tunnel),
        ChangeNotifierProvider<PrivateVaultController>.value(
          value: services.privateVault,
        ),
        ChangeNotifierProvider<DnsShieldController>.value(
          value: services.dnsShield,
        ),
        ChangeNotifierProvider<FastestController>.value(
          value: services.fastest,
        ),
        ChangeNotifierProvider<ThemeController>.value(value: services.theme),
        ChangeNotifierProvider<WindowsController>.value(value: services.windows),
        ChangeNotifierProvider<FirewallController>.value(
          value: services.firewall,
        ),
        ChangeNotifierProvider<UpdateGateController>.value(
          value: widget.updateGate,
        ),
      ],
      child: Consumer<PreferencesController>(
        builder: (context, preferences, _) {
          const language = 'en';
          AppLocale.set(language);
          widget.updateGate.setLanguage(language);
          const locale = Locale('en');
          return Consumer<ThemeController>(
            builder: (context, theme, _) {
              return AnnotatedRegion<SystemUiOverlayStyle>(
                value: SystemUiOverlayStyle(
                  statusBarColor: Colors.transparent,
                  systemNavigationBarColor: Colors.transparent,
                  statusBarIconBrightness: theme.light
                      ? Brightness.dark
                      : Brightness.light,
                  statusBarBrightness: theme.light
                      ? Brightness.light
                      : Brightness.dark,
                  systemNavigationBarIconBrightness: theme.light
                      ? Brightness.dark
                      : Brightness.light,
                  systemNavigationBarContrastEnforced: false,
                  systemStatusBarContrastEnforced: false,
                ),
                child: MaterialApp(
                  key: ValueKey<String>(language),
                  title: 'Vesper',
                  debugShowCheckedModeBanner: false,
                  theme: buildAppTheme(),
                  themeAnimationDuration: const Duration(milliseconds: 220),
                  locale: locale,
                  supportedLocales: const [Locale('en')],
                  localizationsDelegates: const [
                    AppLocalizations.delegate,
                    GlobalMaterialLocalizations.delegate,
                    GlobalCupertinoLocalizations.delegate,
                    GlobalWidgetsLocalizations.delegate,
                  ],
                  home: Consumer<AppLifecycleManager>(
                    builder: (context, lifecycle, _) => TickerMode(
                      enabled: lifecycle.foreground,
                      child: UpdateGate(
                        controller: widget.updateGate,
                        child: OnboardingGate(
                          child: SupportGate(
                            child: _HomeGate(
                              startupAction: widget.startupAction,
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              );
            },
          );
        },
      ),
    );
  }
}

class _HomeGate extends StatelessWidget {
  const _HomeGate({this.startupAction});

  final String? startupAction;

  @override
  Widget build(BuildContext context) {
    final lifecycle = context.watch<AppLifecycleManager>();
    return TickerMode(
      enabled: lifecycle.foreground,
      child: AppShell(startupAction: startupAction),
    );
  }
}

class StartupFailureApp extends StatelessWidget {
  const StartupFailureApp({super.key, required this.error});

  final Object error;

  @override
  Widget build(BuildContext context) {
    final theme = buildAppTheme();
    return MaterialApp(
      title: 'Vesper',
      debugShowCheckedModeBanner: false,
      theme: theme,
      home: Scaffold(
        body: ObsidianBackdrop(
          child: Center(
            child: SingleChildScrollView(
              padding: const EdgeInsets.all(24),
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 560),
                child: GlassPanel(
                  padding: const EdgeInsets.all(26),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      VText(
                        'VESPER',
                        style: AppTypography.ui(
                          16,
                          FontWeight.w600,
                          letterSpacing: 4,
                        ),
                      ),
                      const SizedBox(height: 18),
                      VText(
                        'The Rust core did not start',
                        style: theme.textTheme.headlineMedium,
                      ),
                      const SizedBox(height: 10),
                      StatusBanner(
                        tone: StatusTone.danger,
                        message: describeError(error),
                      ),
                      const SizedBox(height: 16),
                      VText(
                        'On desktop the native library must sit beside the app bundle. '
                        'Build with the provided native build hook (flutter build windows / '
                        'flutter build linux / macOS Runner script) and relaunch. On Android '
                        'the .so is packaged per ABI by the Gradle Rust task.',
                        style: AppTypography.ui(
                          12,
                          FontWeight.w400,
                          color: AppColors.textSecondary,
                          height: 1.55,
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
