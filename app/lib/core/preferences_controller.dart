import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';

import '../src/rust/api.dart' as rust;
import 'android_vpn_bridge.dart';
import '../src/rust/models.dart';

class PreferencesController extends ChangeNotifier {
  PreferencesController(this._value, {required this.defaultManifestUrl});

  Preferences _value;
  final String defaultManifestUrl;
  bool _saving = false;
  final AndroidVpnBridge _bridge = AndroidVpnBridge();

  Preferences get value => _value;
  bool get saving => _saving;

  @visibleForTesting
  void seedForTest(Preferences next) {
    _value = next;
    notifyListeners();
  }

  String get appLanguage => _value.appLanguage;

  Future<void> setAppLanguage(String language) =>
      _persist(_copy(appLanguage: language));

  String get effectiveManifestUrl =>
      _value.manifestUrl.isNotEmpty ? _value.manifestUrl : defaultManifestUrl;

  Future<void> setAdBlockDns(bool value) => _persist(_copy(adBlockDns: value));

  Future<void> setAutoStealth(bool value) =>
      _persist(_copy(autoStealth: value));

  Future<void> setKillSwitch(bool value) => _persist(_copy(killSwitch: value));

  Future<void> setSplitTunneling(bool value) =>
      _persist(_copy(splitTunneling: value));

  Future<void> setTunnelMode(String mode) => _persist(_copy(tunnelMode: mode));

  Future<void> setTransportMode(String mode) =>
      _persist(_copy(transportMode: mode));

  Future<void> selectNode(String nodeId) =>
      _persist(_copy(selectedNodeId: nodeId, selectedPrivateId: ''));

  Future<void> selectPrivateServer(String id) =>
      _persist(_copy(selectedPrivateId: id, selectedNodeId: ''));

  Future<void> clearPrivateServer() => _persist(_copy(selectedPrivateId: ''));

  Future<void> setExcludedPackages(List<String> packages) =>
      _persist(_copy(excludedPackages: packages));

  Future<void> setManifestUrl(String url) =>
      _persist(_copy(manifestUrl: url.trim()));

  Future<void> setQuicCompatibility(bool value) =>
      _persist(_copy(quicCompatibility: value));

  Future<void> setBackgroundMotion(bool value) =>
      _persist(_copy(backgroundMotion: value));

  Future<void> setLaunchAtStartup(bool value) =>
      _persist(_copy(launchAtStartup: value));

  Future<void> setMinimizeToTray(bool value) =>
      _persist(_copy(minimizeToTray: value));

  Future<void> setStealthMode(String mode) =>
      _persist(_copy(stealthMode: mode));

  Future<void> setRegionalBypass(String value) =>
      _persist(_copy(regionalBypass: value));

  Future<void> _persist(Preferences next) async {
    if (next == _value) {
      return;
    }
    _saving = true;
    notifyListeners();
    try {
      _value = await rust.savePreferences(preferences: next);
      if (Platform.isAndroid) {
        unawaited(_bridge.setLanguage(_value.appLanguage).catchError((_) {}));
      }
    } finally {
      _saving = false;
      notifyListeners();
    }
  }

  Preferences _copy({
    bool? adBlockDns,
    bool? autoStealth,
    bool? killSwitch,
    bool? splitTunneling,
    String? tunnelMode,
    String? transportMode,
    String? manifestUrl,
    String? selectedNodeId,
    String? selectedPrivateId,
    List<String>? excludedPackages,
    bool? quicCompatibility,
    bool? backgroundMotion,
    String? appLanguage,
    bool? launchAtStartup,
    bool? minimizeToTray,
    String? stealthMode,
    String? regionalBypass,
  }) {
    return Preferences(
      adBlockDns: adBlockDns ?? _value.adBlockDns,
      autoStealth: autoStealth ?? _value.autoStealth,
      killSwitch: killSwitch ?? _value.killSwitch,
      splitTunneling: splitTunneling ?? _value.splitTunneling,
      tunnelMode: tunnelMode ?? _value.tunnelMode,
      transportMode: transportMode ?? _value.transportMode,
      manifestUrl: manifestUrl ?? _value.manifestUrl,
      selectedNodeId: selectedNodeId ?? _value.selectedNodeId,
      selectedPrivateId: selectedPrivateId ?? _value.selectedPrivateId,
      excludedPackages: excludedPackages ?? _value.excludedPackages,
      quicCompatibility: quicCompatibility ?? _value.quicCompatibility,
      backgroundMotion: backgroundMotion ?? _value.backgroundMotion,
      appLanguage: appLanguage ?? _value.appLanguage,
      launchAtStartup: launchAtStartup ?? _value.launchAtStartup,
      minimizeToTray: minimizeToTray ?? _value.minimizeToTray,
      stealthMode: stealthMode ?? _value.stealthMode,
      regionalBypass: regionalBypass ?? _value.regionalBypass,
    );
  }
}
