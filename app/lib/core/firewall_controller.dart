import 'dart:io';

import 'package:flutter/foundation.dart';

import '../src/rust/api.dart' as rust;
import '../src/rust/models.dart';
import 'android_vpn_bridge.dart';

class FirewallController extends ChangeNotifier {
  final AndroidVpnBridge _bridge = AndroidVpnBridge();
  List<AppFirewallRule> _rules = const <AppFirewallRule>[];
  WindowsFirewallStatus? _windowsStatus;
  bool _loading = false;

  List<AppFirewallRule> get rules => _rules;
  WindowsFirewallStatus? get windowsStatus => _windowsStatus;
  bool get loading => _loading;

  int get restrictedCount =>
      _rules.where((rule) => !rule.allowWifi || !rule.allowMobile).length;

  AppFirewallRule? ruleFor(String id) {
    for (final rule in _rules) {
      if (rule.id == id) {
        return rule;
      }
    }
    return null;
  }

  bool allowsWifi(String id) => ruleFor(id)?.allowWifi ?? true;
  bool allowsMobile(String id) => ruleFor(id)?.allowMobile ?? true;

  @visibleForTesting
  void seedForTest(List<AppFirewallRule> rules) {
    _rules = List<AppFirewallRule>.unmodifiable(rules);
    notifyListeners();
  }

  Future<void> load() async {
    _loading = true;
    notifyListeners();
    try {
      _rules = await rust.firewallRules();
      await _refreshWindowsStatus();
    } catch (error) {
      debugPrint('Firewall rule load failed: $error');
    } finally {
      _loading = false;
      notifyListeners();
    }
  }

  Future<void> setTransport({
    required String id,
    required String label,
    required bool allowWifi,
    required bool allowMobile,
  }) async {
    if (allowWifi && allowMobile) {
      _rules = await rust.firewallRemoveRule(id: id);
    } else {
      _rules = await rust.firewallSaveRule(
        id: id,
        label: label,
        allowWifi: allowWifi,
        allowMobile: allowMobile,
      );
    }
    await _syncPlatform();
    notifyListeners();
  }

  Future<void> remove(String id) async {
    _rules = await rust.firewallRemoveRule(id: id);
    await _syncPlatform();
    notifyListeners();
  }

  Future<void> resetAll() async {
    _rules = await rust.firewallReset();
    await _syncPlatform();
    notifyListeners();
  }

  Future<void> _syncPlatform() async {
    if (Platform.isAndroid) {
      final payload = _rules
          .map(
            (rule) => <String, dynamic>{
              'id': rule.id,
              'label': rule.label,
              'allowWifi': rule.allowWifi,
              'allowMobile': rule.allowMobile,
            },
          )
          .toList(growable: false);
      await _bridge.setFirewallRules(payload).catchError((Object error) {
        debugPrint('Android firewall sync failed: $error');
      });
      return;
    }
    if (Platform.isWindows) {
      await _refreshWindowsStatus();
    }
  }

  Future<void> _refreshWindowsStatus() async {
    if (!Platform.isWindows) {
      return;
    }
    try {
      _windowsStatus = await rust.windowsFirewallSync();
    } catch (error) {
      debugPrint('Windows firewall sync failed: $error');
      try {
        _windowsStatus = await rust.windowsFirewallStatus();
      } catch (_) {}
    }
  }

  Future<void> refreshTransport() async {
    if (Platform.isWindows) {
      await _refreshWindowsStatus();
      notifyListeners();
    }
  }
}
