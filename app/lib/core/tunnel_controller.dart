import 'dart:async';

import 'package:flutter/foundation.dart';

import '../src/rust/api.dart' as rust;
import '../src/rust/manifest.dart';
import '../src/rust/models.dart';
import '../src/rust/warp.dart';
import 'errors.dart';

enum TunnelPhase {
  disconnected,
  enrollingWarp,
  connecting,
  connected,
  reconnecting,
  disconnecting,
  error,
}

class TunnelSnapshot {
  const TunnelSnapshot({required this.phase, this.message, this.errorCode});

  const TunnelSnapshot.disconnected()
    : phase = TunnelPhase.disconnected,
      message = null,
      errorCode = null;

  final TunnelPhase phase;
  final String? message;
  final String? errorCode;

  bool get isConnected => phase == TunnelPhase.connected;
  bool get isBusy =>
      phase == TunnelPhase.enrollingWarp ||
      phase == TunnelPhase.connecting ||
      phase == TunnelPhase.reconnecting ||
      phase == TunnelPhase.disconnecting;
}

abstract class TunnelController extends ChangeNotifier {
  TunnelSnapshot get snapshot;
  TunnelStatus? get status;
  TunnelMetrics? get metrics;
  EngineSupport? get engine;
  WarpStatus? get warp;
  bool get isConnected;
  bool get isBusy;
  bool get telemetryActive;

  Future<void> initialize();
  Future<void> refreshEnvironment();
  Future<WarpStatus> ensureWarp();

  Future<void> connect({
    required String mode,
    required String transport,
    required List<EndpointNode> nodes,
    bool reconnect = false,
  });

  Future<void> disconnect();
  Future<void> refreshStatus();
  Future<void> setTelemetryActive(bool active);
  Future<void> suspendForBackground();
  Future<void> resumeFromForeground();
  void clearError();
}

class RustTunnelController extends TunnelController {
  RustTunnelController();

  TunnelSnapshot _snapshot = const TunnelSnapshot.disconnected();
  TunnelStatus? _status;
  TunnelMetrics? _metrics;
  EngineSupport? _engine;
  WarpStatus? _warp;
  bool _telemetryActive = false;
  bool _tickInFlight = false;
  bool _autoRecoveryAttempted = false;
  String? _lastMode;
  String? _lastTransport;
  List<EndpointNode> _lastNodes = const [];
  Timer? _timer;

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

  @override
  Future<void> initialize() async {
    await refreshEnvironment();
    try {
      _status = await rust.tunnelStatus();
      if (_status?.phase == 'connected') {
        _snapshot = TunnelSnapshot(
          phase: TunnelPhase.connected,
          message: _status?.message,
        );
        _maybeStartTimer();
      }
    } catch (error) {
      _snapshot = TunnelSnapshot(
        phase: TunnelPhase.error,
        message: describeError(error),
        errorCode: 'status_failed',
      );
    }
    notifyListeners();
  }

  @override
  Future<void> refreshEnvironment() async {
    try {
      _engine = await rust.engineSupport();
      _warp = await rust.warpDeviceStatus();
    } catch (error) {
      _engine = null;
      _warp = null;
      debugPrint('engine/warp status failed: ${describeError(error)}');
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
  }) => _connectInternal(
    mode: mode,
    transport: transport,
    nodes: nodes,
    reconnect: reconnect,
  );

  Future<void> _connectInternal({
    required String mode,
    required String transport,
    required List<EndpointNode> nodes,
    bool reconnect = false,
    String? pendingMessage,
  }) async {
    if (isBusy) {
      return;
    }
    final effectiveTransport = transport;
    final usesWarp = mode == 'warp_fast_shield' || mode == 'double_hop';
    final needsNode =
        mode == 'global_location' || mode == 'double_hop' || mode == 'fastest';
    if (needsNode && nodes.isEmpty) {
      _snapshot = const TunnelSnapshot(
        phase: TunnelPhase.error,
        message: 'Choose a verified location before connecting.',
        errorCode: 'node_required',
      );
      notifyListeners();
      return;
    }

    _stopTimer();
    if (!reconnect) {
      _autoRecoveryAttempted = false;
    }
    _lastMode = mode;
    _lastTransport = effectiveTransport;
    _lastNodes = nodes.take(12).toList(growable: false);
    final previousConnected = isConnected;
    _snapshot = TunnelSnapshot(
      phase: previousConnected
          ? TunnelPhase.reconnecting
          : (usesWarp ? TunnelPhase.enrollingWarp : TunnelPhase.connecting),
      message:
          pendingMessage ??
          (usesWarp ? 'Enrolling the free WARP device…' : 'Starting tunnel…'),
    );
    _metrics = null;
    notifyListeners();

    try {
      if (usesWarp && nodes.isEmpty) {
        await ensureWarp();
        _snapshot = TunnelSnapshot(
          phase: previousConnected
              ? TunnelPhase.reconnecting
              : TunnelPhase.connecting,
          message: 'Establishing the encrypted tunnel…',
        );
        notifyListeners();
      }
      final result = await rust.tunnelConnect(
        options: TunnelConnectOptions(
          mode: mode,
          transport: effectiveTransport,
          nodes: _lastNodes,
          blockedPackages: const <String>[],
          networkFingerprint: '',
        ),
      );
      _status = result;
      if (result.phase == 'connected') {
        _snapshot = TunnelSnapshot(
          phase: TunnelPhase.connected,
          message: result.message,
        );
        _maybeStartTimer();
        unawaited(_tickMetrics());
      } else {
        _snapshot = TunnelSnapshot(
          phase: TunnelPhase.error,
          message: result.message ?? 'Tunnel failed to connect.',
          errorCode: result.errorCode ?? 'tunnel_failed',
        );
      }
    } catch (error) {
      _snapshot = TunnelSnapshot(
        phase: TunnelPhase.error,
        message: describeError(error),
        errorCode: 'exception',
      );
      try {
        _status = await rust.tunnelStatus();
      } catch (statusError) {
        debugPrint('Tunnel status recovery failed: $statusError');
      }
    }
    notifyListeners();
  }

  @override
  Future<void> disconnect() async {
    if (_snapshot.phase == TunnelPhase.disconnected || isBusy) {
      if (_snapshot.phase == TunnelPhase.error) {
        _snapshot = const TunnelSnapshot.disconnected();
        notifyListeners();
      }
      return;
    }
    _stopTimer();
    _autoRecoveryAttempted = false;
    _lastMode = null;
    _lastTransport = null;
    _lastNodes = const [];
    _snapshot = const TunnelSnapshot(phase: TunnelPhase.disconnecting);
    notifyListeners();
    try {
      _status = await rust.tunnelDisconnect();
      _snapshot = const TunnelSnapshot.disconnected();
      _metrics = null;
    } catch (error) {
      _snapshot = TunnelSnapshot(
        phase: TunnelPhase.error,
        message: describeError(error),
        errorCode: 'disconnect_failed',
      );
      try {
        _status = await rust.tunnelStatus();
      } catch (statusError) {
        debugPrint('Tunnel status recovery failed: $statusError');
      }
    }
    notifyListeners();
  }

  @override
  Future<void> refreshStatus() async {
    try {
      _status = await rust.tunnelStatus();
      if (_status?.phase == 'connected') {
        _snapshot = TunnelSnapshot(
          phase: TunnelPhase.connected,
          message: _status?.message,
        );
        _maybeStartTimer();
      } else if (_snapshot.phase == TunnelPhase.connected) {
        _snapshot = const TunnelSnapshot.disconnected();
      }
    } catch (error) {
      debugPrint('status refresh failed: ${describeError(error)}');
    }
    notifyListeners();
  }

  @override
  Future<void> setTelemetryActive(bool active) async {
    if (_telemetryActive == active) {
      return;
    }
    _telemetryActive = active;
    if (active) {
      _maybeStartTimer();
      if (isConnected) {
        unawaited(_tickMetrics());
      }
    } else {
      _stopTimer();
    }
    notifyListeners();
  }

  @override
  Future<void> suspendForBackground() async {
    _stopTimer();
  }

  @override
  Future<void> resumeFromForeground() async {
    await refreshStatus();
    _maybeStartTimer();
  }

  @override
  void clearError() {
    if (_snapshot.phase == TunnelPhase.error) {
      _snapshot = const TunnelSnapshot.disconnected();
      notifyListeners();
    }
  }

  void _maybeStartTimer() {
    if (!_telemetryActive || !isConnected || _timer != null) {
      return;
    }
    _timer = Timer.periodic(const Duration(seconds: 1), (_) {
      unawaited(_tickMetrics());
    });
  }


  void _stopTimer() {
    _timer?.cancel();
    _timer = null;
  }

  Future<void> _tickMetrics() async {
    if (_tickInFlight || !isConnected) {
      return;
    }
    _tickInFlight = true;
    ({String mode, String transport, List<EndpointNode> nodes})? recovery;
    try {
      final metrics = await rust.tunnelMetrics();
      _metrics = metrics;
      notifyListeners();
      if (!metrics.ok) {
        final status = await rust.tunnelStatus();
        _status = status;
        if (status.phase != 'connected') {
          _stopTimer();
          if (!_autoRecoveryAttempted && _lastMode != null) {
            _autoRecoveryAttempted = true;
            final droppedLocation = status.location;
            final rotated = [
              ..._lastNodes.where((node) => node.displayName != droppedLocation),
              ..._lastNodes.where((node) => node.displayName == droppedLocation),
            ];
            recovery = (
              mode: _lastMode!,
              transport: _lastTransport ?? 'tun',
              nodes: rotated,
            );
          } else {
            _snapshot = TunnelSnapshot(
              phase: TunnelPhase.error,
              message: metrics.message ?? status.message ?? 'Tunnel stopped.',
              errorCode: status.errorCode ?? 'engine_exited',
            );
            notifyListeners();
          }
        }
      }
    } catch (error) {
      debugPrint('telemetry failed: ${describeError(error)}');
    } finally {
      _tickInFlight = false;
    }
    if (recovery != null) {
      await _connectInternal(
        mode: recovery.mode,
        transport: recovery.transport,
        nodes: recovery.nodes,
        reconnect: true,
        pendingMessage: 'Reconnecting to another server…',
      );
    }
  }
}
