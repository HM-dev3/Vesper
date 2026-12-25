import 'dart:io';

import 'package:flutter/foundation.dart' show kIsWeb;
import 'package:flutter/services.dart';

class DesktopBridge {
  DesktopBridge._();

  static final DesktopBridge instance = DesktopBridge._();

  static const MethodChannel _channel = MethodChannel('vesper/desktop');

  static bool get isWindows => !kIsWeb && Platform.isWindows;
  static bool get isLinux => !kIsWeb && Platform.isLinux;
  static bool get isDesktop => isWindows || isLinux;

  Future<void> setTheme({required bool dark}) =>
      _invoke('theme.set', <String, Object>{'dark': dark});

  Future<void> setCloseBehavior({required bool minimizeToTray}) =>
      _invoke('close.behavior', <String, Object>{
        'minimizeToTray': minimizeToTray,
      });

  Future<void> closeToTray() => _invoke('close.tray', const <String, Object>{});

  Future<void> showWindow() => _invoke('window.show', const <String, Object>{});

  Future<void> exitApplication() =>
      _invoke('window.exit', const <String, Object>{});

  Future<void> updateTray({
    required String status,
    required bool connected,
    required bool dnsActive,
    required String connect,
    required String disconnect,
    required String switchMode,
    required String open,
    required String quit,
    bool locked = false,
    String lockStatus = '',
  }) => _invoke('tray.update', <String, Object>{
    'status': status,
    'connected': connected,
    'dnsActive': dnsActive,
    'connect': connect,
    'disconnect': disconnect,
    'switch': switchMode,
    'open': open,
    'quit': quit,
    'locked': locked,
    'lockStatus': lockStatus,
  });

  Future<void> setTrayVisible(bool visible) =>
      _invoke('tray.visible', <String, Object>{'visible': visible});

  void bind(Future<dynamic> Function(MethodCall call) handler) {
    if (!isDesktop) {
      return;
    }
    _channel.setMethodCallHandler(handler);
  }

  Future<void> _invoke(String method, Map<String, Object> arguments) async {
    if (!isDesktop) {
      return;
    }
    try {
      await _channel.invokeMethod<void>(method, arguments);
    } catch (_) {}
  }
}
