import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../src/rust/api.dart' as rust;
import '../src/rust/manifest.dart';
import '../src/rust/models.dart';
import '../src/rust/warp.dart';
import 'android_vpn_bridge.dart';
import 'errors.dart';
import 'tunnel_controller.dart';

class AndroidTunnelController extends TunnelController {
  AndroidTunnelController({AndroidVpnBridge? bridge})
    : _bridge = bridge ?? AndroidVpnBridge();

  final AndroidVpnBridge _bridge;
  StreamSubscription<Map<String, dynamic>>? _subscription;
  TunnelSnapshot _snapshot = const TunnelSnapshot.disconnected();
  TunnelStatus? _status;
  TunnelMetrics? _metrics;
  EngineSupport? _engine;
  WarpStatus? _warp;
  bool _telemetryActive = false;
  Timer? _connectTimeout;
  Timer? _stateWatchdog;
  DateTime? _connectStartedAt;
  Future<void>? _adblockFuture;
  int _connectEpoch = 0;
  DateTime? _ignoreConnectedUntil;
  final Set<String> _quarantinedThisAttempt = <String>{};
  final Set<String> _healedThisAttempt = <String>{};
  String _currentFingerprint = '';
  int _recordedEpoch = -1;
  static bool _adblockInstalled = false;

  Future<List<String>> _blockedPackagesNow() async {
    try {
      final transport = await _bridge.currentTransport();
      if (transport != 'wifi' && transport != 'mobile') {
        return const <String>[];
      }
      return await rust.firewallBlockedIds(transport: transport);
    } catch (error) {
      debugPrint('Firewall blocked-package lookup failed: ${describeError(error)}');
      return const <String>[];
    }
  }

  @override
  TunnelSnapshot get snapshot => _snapshot;
  @override
  TunnelStatus? get status => _status;
  @override
  TunnelMetrics? get metrics => _metrics;
  @override
  EngineSupport? get engine => _engine;
  @override
  WarpStatus? get warp => _warp;
  @override
  bool get isConnected => _snapshot.phase == TunnelPhase.connected;
  @override
  bool get isBusy => _snapshot.isBusy;
  @override
  bool get telemetryActive => _telemetryActive;

  Future<void> _attachEvents() {
    _subscription ??= _bridge.events.listen(
      _onEvent,
      onError: (Object error) {
        debugPrint('Android VPN event stream failed: $error');
      },
    );
    return Future<void>.value();
  }

  @override
  Future<void> initialize() async {
    await refreshEnvironment();
    _adblockFuture = _installAdblockIfEnabled();
    await _attachEvents();
    await refreshStatus();
  }

  @override
  Future<void> suspendForBackground() async {
    _connectTimeout?.cancel();
    final subscription = _subscription;
    _subscription = null;
    await subscription?.cancel();
    if (_telemetryActive) {
      await _bridge.setTelemetry(false).catchError((_) {});
    }
  }

  @override
  Future<void> resumeFromForeground() async {
    await _attachEvents();
    await refreshStatus();
    if (_telemetryActive) {
      await _bridge.setTelemetry(true).catchError((_) {});
    }
  }

  @override
  Future<void> refreshEnvironment() async {
    try {
      _engine = await rust.engineSupport();
      _warp = await rust.warpDeviceStatus();
    } catch (error) {
      _engine = null;
      _warp = null;
      debugPrint('Android engine/warp status failed: ${describeError(error)}');
    }
    notifyListeners();
  }

  @override
  Future<WarpStatus> ensureWarp() async {
    final status = await rust.warpEnsureDevice();
    _warp = status;
    notifyListeners();
    return status;
  }

  @override
  Future<void> connect({
    required String mode,
    required String transport,
    required List<EndpointNode> nodes,
    bool reconnect = false,
  }) async {
    if (isBusy) {
      return;
    }
    final needsNode = mode != 'warp_fast_shield';
    if (needsNode && nodes.isEmpty) {
      _setError(
        'Choose a verified location before connecting.',
        'node_required',
      );
      return;
    }
    final previousConnected = isConnected;
    final usesWarp = mode == 'warp_fast_shield' || mode == 'double_hop';
    final epoch = ++_connectEpoch;
    _ignoreConnectedUntil = null;
    _quarantinedThisAttempt.clear();
    _healedThisAttempt.clear();
    _connectTimeout?.cancel();
    _stopStateWatchdog();
    _metrics = null;
    _connectStartedAt = DateTime.now();
    _armConnectTimeout();
    _snapshot = TunnelSnapshot(
      phase: previousConnected
          ? TunnelPhase.reconnecting
          : (usesWarp ? TunnelPhase.enrollingWarp : TunnelPhase.connecting),
      message: usesWarp
          ? 'Enrolling the free WARP device…'
          : 'Preparing Android TUN…',
    );
    notifyListeners();

    try {
      if (usesWarp && nodes.isEmpty) {
        await ensureWarp();
        _snapshot = TunnelSnapshot(
          phase: previousConnected
              ? TunnelPhase.reconnecting
              : TunnelPhase.connecting,
          message: 'Preparing the VpnService tunnel…',
        );
        notifyListeners();
      }
      await (_adblockFuture ??= _installAdblockIfEnabled());
      _currentFingerprint = await _bridge
          .networkFingerprint()
          .catchError((_) => '');
      final consent = await _bridge.prepareVpn();
      if (!consent) {
        throw const TunnelException(
          'Android VPN consent was denied. Vesper cannot create the TUN device.',
          code: 'vpn_consent',
        );
      }
      final planStarted = DateTime.now();
      final blockedPackages = await _blockedPackagesNow();
      final bundle = await rust.androidPrepareTunnel(
        options: TunnelConnectOptions(
          mode: mode,
          transport: 'tun',
          nodes: nodes
              .take(mode == 'fastest' ? 48 : 12)
              .toList(growable: false),
          blockedPackages: blockedPackages,
          networkFingerprint: _currentFingerprint,
        ),
      );
      if (epoch != _connectEpoch) {
        await _bridge.stopTunnel().catchError((_) {});
        return;
      }
      debugPrint(
        '[vesper-timing] plan build ${DateTime.now().difference(planStarted).inMilliseconds}ms '
        '(${bundle.planCount} candidates)',
      );
      _snapshot = TunnelSnapshot(
        phase: previousConnected
            ? TunnelPhase.reconnecting
            : TunnelPhase.connecting,
        message:
            'Opening ${bundle.planCount} verified candidate'
            '${bundle.planCount == 1 ? '' : 's'}…',
      );
      notifyListeners();
      final startAt = DateTime.now();
      await _bridge.startTunnel(bundle.json);
      if (epoch != _connectEpoch) {
        await _bridge.stopTunnel().catchError((_) {});
        return;
      }
      debugPrint(
        '[vesper-timing] plan handoff ${DateTime.now().difference(startAt).inMilliseconds}ms',
      );
      _armStateWatchdog();
    } catch (error) {
      _connectTimeout?.cancel();
      _stopStateWatchdog();
      debugPrint('Android tunnel connect failed: ${describeError(error)}');
      await _bridge.stopTunnel().catchError((_) {});
      if (epoch == _connectEpoch) {
        _setError(describeError(error), 'connect_failed');
      }
    }
  }

  Future<void> _waitForNativeStop() async {
    for (var attempt = 0; attempt < 25; attempt++) {
      try {
        final state = await _bridge.getState();
        final phase = (state['phase'] as String?) ?? 'disconnected';
        if (phase == 'disconnected' || phase == 'error') {
          return;
        }
      } catch (error) {
        debugPrint('Native stop probe failed: ${describeError(error)}');
      }
      await Future<void>.delayed(const Duration(milliseconds: 80));
    }
  }

  @override
  Future<void> disconnect() async {
    final wasDisconnected = _snapshot.phase == TunnelPhase.disconnected;
    _connectEpoch++;
    _ignoreConnectedUntil = DateTime.now().add(const Duration(seconds: 3));
    _connectTimeout?.cancel();
    _stopStateWatchdog();
    _metrics = null;
    _status = _status == null
        ? null
        : _statusFromMap(const <String, dynamic>{'phase': 'disconnected'});
    _snapshot = const TunnelSnapshot(phase: TunnelPhase.disconnected);
    notifyListeners();
    if (wasDisconnected) {
      return;
    }
    try {
      await _bridge.stopTunnel();
    } catch (error) {
      debugPrint('Android tunnel stop failed: ${describeError(error)}');
    }
    unawaited(_waitForNativeStop());
  }

  @override
  Future<void> refreshStatus() async {
    try {
      final state = await _bridge.getState();
      _applyState(state, notify: false);
    } catch (error) {
      debugPrint('Android status refresh failed: ${describeError(error)}');
    }
    notifyListeners();
  }

  @override
  Future<void> setTelemetryActive(bool active) async {
    if (_telemetryActive == active) {
      return;
    }
    _telemetryActive = active;
    try {
      await _bridge.setTelemetry(active);
    } catch (error) {
      debugPrint('Android telemetry toggle failed: ${describeError(error)}');
    }
    notifyListeners();
  }

  @override
  void clearError() {
    if (_snapshot.phase == TunnelPhase.error) {
      _snapshot = const TunnelSnapshot.disconnected();
      notifyListeners();
    }
  }

  @override
  void dispose() {
    _connectEpoch++;
    _connectTimeout?.cancel();
    _stopStateWatchdog();
    unawaited(_subscription?.cancel());
    unawaited(_bridge.setTelemetry(false).catchError((_) {}));
    super.dispose();
  }

  Future<void> _installAdblockIfEnabled() async {
    if (_adblockInstalled) {
      return;
    }
    final preferences = await rust.getPreferences();
    if (!preferences.adBlockDns) {
      return;
    }
    final data = await rootBundle.load('assets/shield/adblock.srs');
    await rust.androidInstallAdblock(
      bytes: data.buffer.asUint8List(data.offsetInBytes, data.lengthInBytes),
    );
    _adblockInstalled = true;
  }

  void _onEvent(Map<String, dynamic> event) {
    final kind = event['kind'] as String?;
    if (kind == 'metrics') {
      final metrics = event['metrics'] as Map<String, dynamic>?;
      if (metrics == null) {
        return;
      }
      _metrics = TunnelMetrics(
        ok: metrics['ok'] == true,
        downBps: _int(metrics['downBps']),
        upBps: _int(metrics['upBps']),
        activeConnections: _int(metrics['activeConnections']),
        memoryBytes: _int(metrics['memoryBytes']),
        uptimeSecs: _int(metrics['uptimeSecs']),
        exitIp: metrics['exitIp'] as String?,
        exitCountry: metrics['exitCountry'] as String?,
        warp: metrics['warp'] == true,
        message: metrics['message'] as String?,
      );
      notifyListeners();
      return;
    }
    if (kind == 'state') {
      final state = event['state'] as Map<String, dynamic>?;
      if (state != null) {
        _applyState(state, notify: true);
      }
    }
  }

  void _applyState(Map<String, dynamic> state, {required bool notify}) {
    if (state['engine'] == 'dns') {
      _metrics = null;
      _snapshot = const TunnelSnapshot(phase: TunnelPhase.disconnected);
      if (notify) {
        notifyListeners();
      }
      return;
    }
    final status = _statusFromMap(state);
    _status = status;
    final phase = status.phase;
    if (phase != 'connecting' && phase != 'reconnecting') {
      _connectTimeout?.cancel();
      _stopStateWatchdog();
    }
    final failedNodes = state['failedNodes'];
    if (failedNodes is List && failedNodes.isNotEmpty) {
      debugPrint('[vesper-quarantine] native failedNodes=$failedNodes phase=$phase');
    }
    if (failedNodes is List) {
      final fresh = failedNodes
          .whereType<String>()
          .where((id) => id.isNotEmpty && !_quarantinedThisAttempt.contains(id))
          .toList(growable: false);
      if (fresh.isNotEmpty) {
        _quarantinedThisAttempt.addAll(fresh);
        unawaited(
          rust
              .quarantineNodes(nodeIds: fresh)
              .catchError((Object error) {
                debugPrint('Node quarantine failed: ${describeError(error)}');
                return 0;
              }),
        );
      }
    }
    final healedNodes = state['healedNodes'];
    if (healedNodes is List) {
      final freshHealed = healedNodes
          .whereType<String>()
          .where((id) => id.isNotEmpty && !_healedThisAttempt.contains(id))
          .toList(growable: false);
      if (freshHealed.isNotEmpty) {
        _healedThisAttempt.addAll(freshHealed);
        unawaited(
          rust
              .quarantineNodesFor(nodeIds: freshHealed, seconds: 1800)
              .catchError((Object error) {
                debugPrint('Auto-heal quarantine failed: ${describeError(error)}');
                return 0;
              }),
        );
      }
    }
    switch (phase) {
      case 'connected':
        final ignore = _ignoreConnectedUntil;
        if (ignore != null && DateTime.now().isBefore(ignore)) {
          return;
        }
        _snapshot = TunnelSnapshot(
          phase: TunnelPhase.connected,
          message: status.message,
        );
        final winnerClass = (state['winnerClass'] as String?) ?? '';
        if (winnerClass.isNotEmpty && _recordedEpoch != _connectEpoch) {
          _recordedEpoch = _connectEpoch;
          unawaited(
            rust
                .recordNetworkWinner(
                  fingerprint: _currentFingerprint,
                  winningClass: winnerClass,
                  nodeIds: const <String>[],
                )
                .catchError((Object error) {
                  debugPrint(
                    'Network profile save failed: ${describeError(error)}',
                  );
                }),
          );
        }
        final startedAt = _connectStartedAt;
        if (startedAt != null) {
          debugPrint(
            '[vesper-timing] connected in ${DateTime.now().difference(startedAt).inMilliseconds}ms '
            '(plan + service + readiness)',
          );
          _connectStartedAt = null;
        }
        unawaited(_bridge.setTelemetry(_telemetryActive).catchError((_) {}));
        unawaited(refreshEnvironment());
      case 'connecting':
        _snapshot = TunnelSnapshot(
          phase: TunnelPhase.connecting,
          message: status.message,
        );
      case 'reconnecting':
        _snapshot = TunnelSnapshot(
          phase: TunnelPhase.reconnecting,
          message: status.message,
        );
      case 'error':
        _metrics = null;
        _snapshot = TunnelSnapshot(
          phase: TunnelPhase.error,
          message: status.message ?? 'The native tunnel stopped.',
          errorCode: status.errorCode ?? 'tunnel_failed',
        );
      case 'disconnecting':
        _snapshot = const TunnelSnapshot(phase: TunnelPhase.disconnecting);
      default:
        _metrics = null;
        if (_snapshot.phase != TunnelPhase.error) {
          _snapshot = const TunnelSnapshot.disconnected();
        }
    }
    if (notify) {
      notifyListeners();
    }
  }

  TunnelStatus _statusFromMap(Map<String, dynamic> map) {
    return TunnelStatus(
      phase: (map['phase'] as String?) ?? 'disconnected',
      mode: (map['mode'] as String?) ?? 'global_location',
      transport: (map['transport'] as String?) ?? 'tun',
      protocol: (map['protocol'] as String?) ?? '',
      location: (map['location'] as String?) ?? '',
      exitIp: map['exitIp'] as String?,
      exitCountry: map['exitCountry'] as String?,
      exitCity: map['exitCity'] as String?,
      warp: map['warp'] == true,
      engineVersion: map['engineVersion'] as String?,
      startedAt: map['startedAt'] == null ? null : _int(map['startedAt']),
      message: map['message'] as String?,
      errorCode: map['errorCode'] as String?,
      stealth: map['stealth'] == true,
    );
  }

  void _armConnectTimeout() {
    _connectTimeout?.cancel();
    _connectTimeout = Timer(const Duration(milliseconds: 28000), () async {
      if (!isBusy) {
        return;
      }
      try {
        final state = await _bridge.getState();
        final nativePhase = state['phase'] as String?;
        if (nativePhase == 'connected' || nativePhase == 'error') {
          _applyState(state, notify: true);
          return;
        }
      } catch (_) {}
      if (!isBusy) {
        return;
      }
      _connectEpoch++;
      _ignoreConnectedUntil = DateTime.now().add(const Duration(seconds: 3));
      unawaited(_bridge.stopTunnel().catchError((_) {}));
      _setError(
        'Server busy · Tap Fastest or Fast Shield to connect',
        'connect_deadline',
      );
    });
  }

  void _armStateWatchdog() {
    _stopStateWatchdog();
    _stateWatchdog = Timer.periodic(const Duration(seconds: 2), (_) {
      unawaited(_resyncState());
    });
  }

  void _stopStateWatchdog() {
    _stateWatchdog?.cancel();
    _stateWatchdog = null;
  }

  Future<void> _resyncState() async {
    final phase = _snapshot.phase;
    if (phase != TunnelPhase.connecting && phase != TunnelPhase.reconnecting) {
      _stopStateWatchdog();
      return;
    }
    try {
      final state = await _bridge.getState();
      final nativePhase = state['phase'] as String?;
      if (nativePhase == 'connected' ||
          nativePhase == 'error' ||
          nativePhase == 'disconnected') {
        _applyState(state, notify: true);
      }
    } catch (error) {
      debugPrint('State resync failed: ${describeError(error)}');
    }
  }

  void _setError(String message, String code) {
    _connectTimeout?.cancel();
    _stopStateWatchdog();
    _snapshot = TunnelSnapshot(
      phase: TunnelPhase.error,
      message: message,
      errorCode: code,
    );
    notifyListeners();
  }

  static int _int(Object? value) {
    if (value is int) {
      return value;
    }
    if (value is num) {
      return value.toInt();
    }
    if (value is String) {
      return int.tryParse(value) ?? 0;
    }
    return 0;
  }
}

class TunnelException implements Exception {
  const TunnelException(this.message, {required this.code});

  final String message;
  final String code;

  @override
  String toString() => message;
}
