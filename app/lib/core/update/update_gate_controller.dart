import 'dart:async';
import 'dart:io';

import 'package:flutter/widgets.dart';
import 'package:package_info_plus/package_info_plus.dart';

import '../app_config.dart';
import '../social_links.dart';
import 'update_backend.dart';
import 'update_background.dart';
import 'update_client.dart';
import 'update_gate_service.dart';
import 'update_launcher.dart';
import 'update_models.dart';
import 'update_notifier.dart';
import 'update_store.dart';
import 'update_strings.dart';

enum UpdateGatePhase {
  verifying,
  verificationRequired,
  ready,
  updateAvailable,
  locked,
  tamperDetected,
}

class AppVersion {
  const AppVersion(this.version, this.build);

  final String version;
  final int? build;
}

typedef AppVersionProbe = Future<AppVersion> Function();

class UpdateGateController extends ChangeNotifier with WidgetsBindingObserver {
  UpdateGateController({
    required this.store,
    required this.client,
    GateBackend? backend,
    this.enabled = true,
    UpdateNotifier? notifier,
    AppVersionProbe? versionProbe,
  }) : backend = backend ?? const RustGateBackend(),
       _notifier = notifier ?? UpdateNotifier(),
       _versionProbe = versionProbe ?? _readPackageVersion;

  static Future<AppVersion> _readPackageVersion() async {
    final info = await PackageInfo.fromPlatform();
    return AppVersion(info.version, int.tryParse(info.buildNumber));
  }

  final UpdateStore store;
  final UpdateHttpClient client;
  final GateBackend backend;
  final bool enabled;
  final UpdateNotifier _notifier;
  final AppVersionProbe _versionProbe;

  UpdateGateService? _service;
  UpdateGatePhase _phase = UpdateGatePhase.ready;
  UpdateEvaluation? _evaluation;
  Duration? _countdown;
  String _language = 'en';
  bool _languageWritten = false;
  String? _currentVersion;
  int? _currentBuild;
  Timer? _desktopCheckTimer;
  bool _checking = false;
  bool _retrying = false;
  bool _started = false;
  bool _disposed = false;
  bool _permissionRequested = false;
  bool _observerAttached = false;
  bool _launchPayloadHandled = false;

  UpdateGatePhase get phase => _phase;
  UpdateEvaluation? get evaluation => _evaluation;
  Duration? get countdown => _countdown;
  String? get currentVersion => _currentVersion;
  bool get retrying => _retrying;
  String? get problem => _evaluation?.failure;
  List<String> get lastMirrorErrors => _service?.lastMirrorErrors ?? const <String>[];
  UpdateStrings get strings => UpdateStrings.of(_language);

  Future<void> start() async {
    if (_started || _disposed) {
      return;
    }
    _started = true;
    if (!enabled) {
      _phase = UpdateGatePhase.ready;
      _notify();
      return;
    }
    if (!_observerAttached) {
      WidgetsBinding.instance.addObserver(this);
      _observerAttached = true;
    }
    unawaited(
      _notifier.initialize(
        onPayload: (payload) => unawaited(openVerifiedUpdateUrl(payload)),
      ),
    );
    try {
      final version = await _versionProbe();
      _currentVersion = version.version;
      _currentBuild = version.build;
    } catch (_) {
      _currentVersion = AppConfig.version;
    }
    String manifestUrl;
    try {
      manifestUrl = kDefaultUpdateUrl.isNotEmpty
          ? kDefaultUpdateUrl
          : await backend.manifestUrl();
    } catch (_) {
      _phase = UpdateGatePhase.ready;
      _notify();
      return;
    }
    _service = UpdateGateService(
      client: client,
      backend: backend,
      manifestUrl: manifestUrl,
      currentVersion: _currentVersion ?? AppConfig.version,
      currentBuild: _currentBuild,
      preferWindowsDownload: Platform.isWindows,
      allowDevOrigin: kUpdateInsecureAllowed,
      mirrorUrls: kDefaultUpdateUrl.isEmpty && manifestUrl == AppConfig.versionMirrors.first
          ? AppConfig.versionMirrors
          : const <String>[],
    );
    unawaited(_registerBackgroundCheck());
    await _refresh();
    unawaited(_openLaunchPayloadOnce());
  }

  Future<void> retry() async {
    if (_checking || !enabled) {
      return;
    }
    _retrying = true;
    _notify();
    await _refresh();
    _retrying = false;
    _notify();
  }

  void setLanguage(String code) {
    final normalized = code == 'fa_AF' ? 'fa_AF' : 'en';
    if (normalized == _language && _languageWritten) {
      return;
    }
    _language = normalized;
    _languageWritten = true;
    unawaited(
      store
          .update((state) => state.copyWith(language: normalized))
          .catchError((_) {}),
    );
    final binding = WidgetsBinding.instance;
    binding.addPostFrameCallback((_) {
      if (!_disposed) {
        notifyListeners();
      }
    });
  }

  Future<bool> openUpdateLink() async {
    final url = _evaluation?.downloadUrl;
    return openVerifiedUpdateUrl(url);
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (!enabled || _service == null || _disposed) {
      return;
    }
    if (state == AppLifecycleState.resumed) {
      unawaited(_refresh());
      return;
    }
  }

  @override
  void dispose() {
    _disposed = true;
    _desktopCheckTimer?.cancel();
    _desktopCheckTimer = null;
    if (_observerAttached) {
      WidgetsBinding.instance.removeObserver(this);
      _observerAttached = false;
    }
    super.dispose();
  }

  Future<void> _refresh() async {
    final service = _service;
    if (service == null || _disposed) {
      return;
    }
    if (_checking) {
      return;
    }
    _checking = true;
    try {
      try {
        final evaluation = await service.verifyOnline();
        _apply(evaluation);
        unawaited(_notifyIfNeeded(evaluation));
      } catch (_) {
        try {
          final evaluation = await service.evaluateOffline();
          _apply(evaluation);
          unawaited(_notifyIfNeeded(evaluation));
        } catch (_) {
          // Stay non-blocking when offline or manifest endpoint is unreachable.
        }
      }
    } finally {
      _checking = false;
      _notify();
    }
  }

  void _apply(UpdateEvaluation evaluation) {
    _evaluation = evaluation;
    final digest = evaluation.socialsDigest;
    if (digest != null &&
        SocialLinks.hydrated &&
        digest != SocialLinks.digest) {
      unawaited(_verifySocialsAuthorization());
    }
    _countdown = null;
    switch (evaluation.status) {
      case UpdateStatus.upToDate:
      case UpdateStatus.verificationRequired:
        _phase = UpdateGatePhase.ready;
      case UpdateStatus.updateAvailable:
      case UpdateStatus.locked:
        _phase = UpdateGatePhase.updateAvailable;
      case UpdateStatus.tamperDetected:
        _phase = UpdateGatePhase.tamperDetected;
    }
  }

  Future<void> _notifyIfNeeded(UpdateEvaluation evaluation) async {
    if (!evaluation.outdated) {
      return;
    }
    unawaited(_requestPermissionOnce());
    try {
      await _notifier.maybeNotify(
        evaluation: evaluation,
        store: store,
        language: _language,
      );
    } catch (_) {}
  }

  Future<void> _requestPermissionOnce() async {
    if (_permissionRequested || !Platform.isAndroid) {
      return;
    }
    _permissionRequested = true;
    final granted = await _notifier.requestPermission();
    final evaluation = _evaluation;
    if (granted && evaluation != null && !_disposed) {
      unawaited(_notifyIfNeeded(evaluation));
    }
  }

  Future<void> _registerBackgroundCheck() async {
    if (Platform.isWindows) {
      _desktopCheckTimer?.cancel();
      _desktopCheckTimer = Timer.periodic(
        kUpdateCheckFrequency,
        (_) => unawaited(_refresh()),
      );
      return;
    }
    if (!Platform.isAndroid) {
      return;
    }
    try {
      await registerUpdateBackgroundCheck();
    } catch (_) {}
  }

  Future<void> _openLaunchPayloadOnce() async {
    if (_launchPayloadHandled || !Platform.isAndroid) {
      return;
    }
    _launchPayloadHandled = true;
    try {
      await _notifier.initialize(
        onPayload: (payload) => unawaited(openVerifiedUpdateUrl(payload)),
      );
      final payload = await _notifier.launchPayload();
      if (payload != null) {
        await openVerifiedUpdateUrl(payload);
      }
    } catch (_) {}
  }

  Future<void> _verifySocialsAuthorization() async {
    try {
      final ok = await backend.authorize(SocialLinks.digest);
      if (!ok && !_disposed) {
        _phase = UpdateGatePhase.tamperDetected;
        _countdown = null;
        _notify();
      }
    } catch (_) {}
  }

  void onNotificationsPermissionGranted() {
    final evaluation = _evaluation;
    if (evaluation != null && evaluation.outdated && !_disposed) {
      unawaited(_notifyIfNeeded(evaluation));
    }
  }

  void onWindowRestored() {
    if (enabled && _service != null && !_disposed) {
      unawaited(_refresh());
    }
  }

  void _notify() {
    if (!_disposed) {
      notifyListeners();
    }
  }
}
