import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart' show debugPrint;
import 'package:flutter/services.dart' show rootBundle;

import '../src/rust/api.dart' as rust;
import '../src/rust/models.dart';
import 'app_config.dart';
import 'directory_controller.dart';
import 'firewall_controller.dart';
import 'preferences_controller.dart';
import 'private_vault_controller.dart';
import 'android_tunnel_controller.dart';
import 'android_vpn_bridge.dart';
import 'dns_shield_controller.dart';
import 'fastest_controller.dart';
import 'theme_controller.dart';
import 'tunnel_controller.dart';
import 'windows_controller.dart';

class AppServices {
  AppServices({
    required this.core,
    required this.preferences,
    required this.directory,
    required this.tunnel,
    required this.privateVault,
    required this.dnsShield,
    required this.theme,
    required this.fastest,
    required this.windows,
    required this.firewall,
  });

  final CoreStatus core;
  final PreferencesController preferences;
  final DirectoryController directory;
  final TunnelController tunnel;
  final PrivateVaultController privateVault;
  final DnsShieldController dnsShield;
  final ThemeController theme;
  final FastestController fastest;
  final WindowsController windows;
  final FirewallController firewall;

  static Future<void> _installRulesets() async {
    try {
      final ru = await rootBundle.load('assets/rulesets/direct-ru.srs');
      final ir = await rootBundle.load('assets/rulesets/direct-ir.srs');
      await rust.rulesetsInstall(
        ru: ru.buffer.asUint8List(ru.offsetInBytes, ru.lengthInBytes),
        ir: ir.buffer.asUint8List(ir.offsetInBytes, ir.lengthInBytes),
      );
    } catch (error) {
      debugPrint('Regional rule-set install skipped: $error');
    }
  }

  static Future<AppServices> bootstrap(CoreStatus core) async {
    final stored = await rust.getPreferences();
    final preferences = PreferencesController(
      stored,
      defaultManifestUrl: AppConfig.manifestUrl,
    );
    if (Platform.isAndroid) {
      unawaited(
        AndroidVpnBridge()
            .setLanguage(stored.appLanguage)
            .catchError((_) {}),
      );
    }
    final directory = DirectoryController(preferences: preferences);
    final tunnel = Platform.isAndroid
        ? AndroidTunnelController()
        : RustTunnelController();
    final privateVault = PrivateVaultController();
    final dnsShield = DnsShieldController();
    final fastest = FastestController(
      directory: directory,
      preferences: preferences,
      tunnel: tunnel,
      dns: dnsShield,
    );
    final theme = ThemeController();
    final windows = WindowsController();
    final firewall = FirewallController();
    await theme.load();
    await privateVault.load();
    await _installRulesets();
    if (preferences.value.selectedPrivateId.isNotEmpty &&
        privateVault.byId(preferences.value.selectedPrivateId) == null) {
      await preferences.clearPrivateServer();
    }
    final services = AppServices(
      core: core,
      preferences: preferences,
      directory: directory,
      tunnel: tunnel,
      privateVault: privateVault,
      dnsShield: dnsShield,
      theme: theme,
      fastest: fastest,
      windows: windows,
      firewall: firewall,
    );
    await tunnel.initialize();
    await dnsShield.initialize();
    await windows.initialize();
    await firewall.load();
    await directory.loadCached();
    await directory.refreshQuarantine();
    unawaited(directory.autoRefreshIfNeeded());
    return services;
  }

  Future<Diagnostics> diagnostics() => rust.diagnostics();
}
