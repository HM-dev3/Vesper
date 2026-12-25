import 'dart:io';

import 'package:flutter/foundation.dart';

import '../src/rust/api.dart' as rust;
import '../src/rust/models.dart';
import 'desktop_bridge.dart';

class WindowsController extends ChangeNotifier {
  WindowsPlatformStatus? _status;
  KillSwitchStatus? _killSwitch;
  String? _message;
  bool _busy = false;

  bool get supported => !kIsWeb && (Platform.isWindows || Platform.isLinux);
  WindowsPlatformStatus? get status => _status;
  KillSwitchStatus? get killSwitch => _killSwitch;
  String? get message => _message;
  bool get busy => _busy;
  bool get elevated => _status?.elevated ?? false;

  Future<void> initialize() async {
    if (!supported) {
      return;
    }
    await refresh();
  }

  Future<void> refresh() async {
    if (!supported) {
      return;
    }
    try {
      _status = await rust.windowsPlatformStatus();
      if (_status?.killSwitchActive == true) {
        _killSwitch = await rust.windowsKillSwitchStatus();
      } else {
        _killSwitch = null;
      }
      _message = null;
    } catch (error) {
      _message = '$error';
    }
    notifyListeners();
  }

  Future<bool> setLaunchAtStartup(bool enabled) async {
    if (!supported) {
      return false;
    }
    _busy = true;
    notifyListeners();
    try {
      final active = await rust.windowsSetLaunchAtStartup(enabled: enabled);
      await refresh();
      return active;
    } catch (error) {
      _message = '$error';
      return false;
    } finally {
      _busy = false;
      notifyListeners();
    }
  }

  Future<void> relaunchElevated({String? start}) async {
    if (!supported) {
      return;
    }
    try {
      await rust.windowsRelaunchElevated(start: start);
      await Future<void>.delayed(const Duration(milliseconds: 600));
      await DesktopBridge.instance.exitApplication();
    } catch (error) {
      _message = '$error';
      notifyListeners();
    }
  }
}
