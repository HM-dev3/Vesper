import 'package:flutter/widgets.dart';

class AppLifecycleManager extends ChangeNotifier with WidgetsBindingObserver {
  AppLifecycleManager() {
    WidgetsBinding.instance.addObserver(this);
    _resumed =
        WidgetsBinding.instance.lifecycleState != AppLifecycleState.paused;
  }

  bool _resumed = true;
  bool _windowVisible = true;
  bool _sessionLocked = false;

  bool get resumed => _resumed;
  bool get windowVisible => _windowVisible;
  bool get sessionLocked => _sessionLocked;
  bool get foreground => _resumed && _windowVisible && !_sessionLocked;

  void setWindowVisible(bool visible) {
    if (_windowVisible == visible) {
      return;
    }
    _windowVisible = visible;
    notifyListeners();
  }

  void setSessionLocked(bool locked) {
    if (_sessionLocked == locked) {
      return;
    }
    _sessionLocked = locked;
    notifyListeners();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    final resumed = state == AppLifecycleState.resumed;
    if (_resumed == resumed) {
      return;
    }
    _resumed = resumed;
    notifyListeners();
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }
}
