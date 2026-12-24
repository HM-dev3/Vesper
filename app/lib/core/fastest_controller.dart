import 'dart:async';

import 'package:flutter/foundation.dart';

import '../src/rust/manifest.dart';
import '../src/rust/api.dart' as rust;
import '../src/rust/models.dart';
import 'directory_controller.dart';
import 'dns_shield_controller.dart';
import 'errors.dart';
import 'preferences_controller.dart';
import 'tunnel_controller.dart';

class FastestController extends ChangeNotifier {
  FastestController({
    required this.directory,
    required this.preferences,
    required this.tunnel,
    required this.dns,
  });

  final DirectoryController directory;
  final PreferencesController preferences;
  final TunnelController tunnel;
  final DnsShieldController dns;

  bool _connecting = false;
  String? _error;
  int _attemptEpoch = 0;

  FastestRaceStatus get status => const FastestRaceStatus(
    running: false,
    phase: 'hyper-race',
    scanned: 0,
    total: 0,
    cancelled: false,
    cached: false,
    elapsedMs: 0,
    candidates: [],
  );
  FastestRaceCandidate? get winner => null;
  double? get lastTunnelMbps => null;
  bool get warpFirst => false;
  bool get racing => false;
  bool get connecting => _connecting;
  bool get busy => _connecting;
  String? get error => _error;
  String get winnerLabel => 'Adaptive Hyper-Race';
  String get progressLabel =>
      _connecting ? 'Adaptive Fastest…' : winnerLabel;

  Future<void> beginPrewarm(List<LocationBucket> locations) async {
    if (locations.isEmpty) {
      return;
    }
    try {
      unawaited(
        rust
            .warpEnsureDevice()
            .then((_) {})
            .catchError((Object error) {
              debugPrint('WARP prewarm skipped: ${describeError(error)}');
            }),
      );
    } catch (_) {}
  }

  Future<void> suspendForBackground() async {
    await cancel();
  }

  Future<bool> startAndConnect(List<LocationBucket> locations) async {
    if (_connecting) {
      return false;
    }
    if (locations.isEmpty) {
      _error = 'The verified directory has no locations yet.';
      notifyListeners();
      return false;
    }
    final tapAt = DateTime.now();
    final epoch = ++_attemptEpoch;
    _error = null;
    _connecting = true;
    notifyListeners();
    try {
      await preferences.setTunnelMode('fastest');
      if (epoch != _attemptEpoch) {
        return false;
      }
      final pool = _racePool(locations);
      if (pool.isEmpty) {
        _error = 'The verified directory has no servers yet.';
        return false;
      }
      await tunnel.connect(
        mode: 'fastest',
        transport: preferences.value.transportMode,
        nodes: pool,
        reconnect: tunnel.isConnected,
      );
      if (epoch != _attemptEpoch) {
        return false;
      }
      if (!tunnel.isConnected) {
        _error = tunnel.snapshot.message ?? 'No protocol class could connect.';
      }
      debugPrint(
        '[vesper-timing] adaptive fastest tap-to-connect '
        '${DateTime.now().difference(tapAt).inMilliseconds}ms',
      );
      return tunnel.isConnected;
    } catch (error) {
      if (epoch != _attemptEpoch) {
        return false;
      }
      _error = describeError(error);
      return false;
    } finally {
      if (epoch == _attemptEpoch) {
        _connecting = false;
        notifyListeners();
      }
    }
  }

  List<EndpointNode> _racePool(List<LocationBucket> locations) {
    final seen = <String>{};
    final all = <EndpointNode>[];
    for (final bucket in locations) {
      for (final node in bucket.nodes) {
        if (seen.add(node.id)) {
          all.add(node);
        }
      }
    }
    all.sort((left, right) {
      final byQuality = right.qualityScore.compareTo(left.qualityScore);
      if (byQuality != 0) {
        return byQuality;
      }
      final leftLatency = left.ciLatencyMs > 0
          ? left.ciLatencyMs
          : left.latencyMs;
      final rightLatency = right.ciLatencyMs > 0
          ? right.ciLatencyMs
          : right.latencyMs;
      return leftLatency.compareTo(rightLatency);
    });
    return all.take(48).toList(growable: false);
  }

  Future<void> cancel() async {
    _attemptEpoch++;
    if (_connecting) {
      _connecting = false;
      notifyListeners();
    }
  }

  void clearWinner() {
    notifyListeners();
  }
}
