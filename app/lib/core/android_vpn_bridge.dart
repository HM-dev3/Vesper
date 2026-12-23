import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';

class DirectProbeBindings {
  DirectProbeBindings._();

  static final DirectProbeBindings instance = DirectProbeBindings._();

  final AndroidVpnBridge _bridge = AndroidVpnBridge();
  int _holds = 0;

  Future<bool> acquire() async {
    if (!Platform.isAndroid) {
      return false;
    }
    if (_holds == 0) {
      await _bridge.beginDirectProbes().catchError((_) => false);
    }
    _holds++;
    return true;
  }

  Future<void> release() async {
    if (!Platform.isAndroid) {
      return;
    }
    if (_holds == 0) {
      return;
    }
    _holds--;
    if (_holds == 0) {
      await _bridge.endDirectProbes().catchError((_) {});
    }
  }
}

class InstalledApp {
  const InstalledApp({
    required this.packageName,
    required this.label,
    this.icon,
    this.system = false,
  });

  final String packageName;
  final String label;
  final Uint8List? icon;
  final bool system;
}

class AndroidVpnBridge {
  static const MethodChannel _channel = MethodChannel('com.vesper.vesper/vpn');
  static const EventChannel _events = EventChannel(
    'com.vesper.vesper/vpn_events',
  );
  static const EventChannel _dnsEvents = EventChannel(
    'com.vesper.vesper/dns_events',
  );

  Stream<Map<String, dynamic>> get events => _events
      .receiveBroadcastStream()
      .map((event) => jsonDecode(event as String) as Map<String, dynamic>);

  Stream<Map<String, dynamic>> get dnsEvents => _dnsEvents
      .receiveBroadcastStream()
      .map((event) => jsonDecode(event as String) as Map<String, dynamic>);

  Future<bool> prepareVpn() async =>
      await _channel.invokeMethod<bool>('prepareVpn') ?? false;

  Future<void> startTunnel(String planJson) =>
      _channel.invokeMethod<void>('startTunnel', {'planJson': planJson});

  Future<void> stopTunnel() => _channel.invokeMethod<void>('stopTunnel');

  Future<void> setTelemetry(bool active) =>
      _channel.invokeMethod<void>('setTelemetry', {'active': active});

  Future<Map<String, dynamic>> getState() async {
    final raw = await _channel.invokeMethod<String>('getState');
    if (raw == null || raw.isEmpty) {
      return const {'phase': 'disconnected'};
    }
    return jsonDecode(raw) as Map<String, dynamic>;
  }

  Future<List<InstalledApp>> listInstalledApps() async {
    final raw = await _channel.invokeMethod<String>('listInstalledApps');
    if (raw == null || raw.isEmpty) {
      return const [];
    }
    final decoded = jsonDecode(raw) as List<dynamic>;
    return decoded
        .map((entry) {
          final map = entry as Map<String, dynamic>;
          final encodedIcon = map['icon'] as String?;
          return InstalledApp(
            packageName: map['packageName'] as String,
            label: map['label'] as String,
            icon: encodedIcon == null ? null : base64Decode(encodedIcon),
            system: map['system'] == true,
          );
        })
        .toList(growable: false);
  }

  Future<void> openSystemVpnSettings() =>
      _channel.invokeMethod<void>('openSystemVpnSettings');

  Future<bool> openBatterySettings() async =>
      await _channel.invokeMethod<bool>('openBatterySettings') ?? false;

  Future<void> openWirelessSettings() =>
      _channel.invokeMethod<void>('openWirelessSettings');

  Future<bool> beginDirectProbes() async =>
      await _channel.invokeMethod<bool>('beginDirectProbes') ?? false;

  Future<void> setLanguage(String language) =>
      _channel.invokeMethod<void>('setLanguage', {'language': language});

  Future<void> endDirectProbes() =>
      _channel.invokeMethod<void>('endDirectProbes');

  Future<String> networkFingerprint() async =>
      await _channel.invokeMethod<String>('networkFingerprint') ?? 'unknown';

  Future<String> currentTransport() async =>
      await _channel.invokeMethod<String>('currentTransport') ?? 'unknown';

  Future<void> setFirewallRules(List<Map<String, dynamic>> rules) =>
      _channel.invokeMethod<void>('setFirewallRules', {
        'rulesJson': jsonEncode(rules),
      });

  Future<void> reloadDnsFilter() =>
      _channel.invokeMethod<void>('reloadDnsFilter');

  Future<void> clearDnsOverrides() =>
      _channel.invokeMethod<void>('clearDnsOverrides');

  Future<void> setDnsGaming({
    required bool enabled,
    required String resolverId,
    required double jitterMs,
  }) => _channel.invokeMethod<void>('setDnsGaming', {
    'enabled': enabled,
    'resolverId': resolverId,
    'jitterMs': jitterMs,
  });

  Future<bool> applyDnsOverride(String domain, bool allow) async =>
      await _channel.invokeMethod<bool>('applyDnsOverride', {
        'domain': domain,
        'allow': allow,
      }) ??
      false;

  Future<bool> removeDnsOverride(String domain) async =>
      await _channel.invokeMethod<bool>('removeDnsOverride', {
        'domain': domain,
      }) ??
      false;

  Future<String?> scanQrCode() => _channel.invokeMethod<String>('scanQrCode');
}
