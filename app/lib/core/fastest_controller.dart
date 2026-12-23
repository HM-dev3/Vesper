import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';

import '../src/rust/api.dart' as rust;
import '../src/rust/manifest.dart';
import '../src/rust/models.dart';
import 'android_vpn_bridge.dart';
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
  }) {
    tunnel.addListener(_onTunnelState);
  }

  final DirectoryController directory;
  final PreferencesController preferences;
  final TunnelController tunnel;
  final DnsShieldController dns;
  final AndroidVpnBridge _bridge = AndroidVpnBridge();

  static const Duration _prewarmTick = Duration(seconds: 10);
  static const Duration _prewarmFreshFor = Duration(seconds: 75);

  FastestRaceStatus _status = const FastestRaceStatus(
    running: false,
    phase: 'idle',
    scanned: 0,
    total: 0,
    cancelled: false,
    cached: false,
    elapsedMs: 0,
    candidates: [],
  );
  FastestRaceCandidate? _winner;
  double? _lastTunnelMbps;
  bool _warpFirst = false;
  Timer? _poll;
  Timer? _prewarmTimer;
  Completer<FastestRaceStatus?>? _completion;
  bool _connecting = false;
  bool _polling = false;
  bool _prewarming = false;
  bool _userRace = false;
  bool _prewarmRace = false;
  int _attemptEpoch = 0;
  bool _disposed = false;
  String? _error;
  String _prewarmFingerprint = '';
  DateTime? _prewarmAppliedAt;
  List<LocationBucket> _prewarmLocations = const [];
  bool _leaseHeld = false;

  FastestRaceStatus get status => _status;
  FastestRaceCandidate? get winner => _winner;
  double? get lastTunnelMbps => _lastTunnelMbps;
  bool get warpFirst => _warpFirst;
  bool get racing => _userRace && _status.running;
  bool get connecting => _connecting;
  bool get busy => racing || _connecting;
  String? get error => _error;

  void _notify() {
    if (!_disposed) {
      notifyListeners();
    }
  }

  String get winnerLabel {
    final winner = _winner;
    if (winner == null) {
      return 'Auto-selects lowest latency';
    }
    return '${winner.countryName} · ${winner.city} · ${winner.medianMs} ms';
  }

  String get progressLabel {
    if (racing) {
      return 'Finding fastest… ${_status.scanned}/${_status.total}';
    }
    if (_connecting) {
      return 'Connecting to ${_winner == null ? 'fastest' : '${_winner!.city} · ${_winner!.medianMs} ms'}';
    }
    return winnerLabel;
  }

  Future<void> beginPrewarm(List<LocationBucket> locations) async {
    if (_disposed) {
      return;
    }
    _prewarmLocations = List<LocationBucket>.unmodifiable(locations);
    _prewarmTimer ??= Timer.periodic(_prewarmTick, (_) {
      unawaited(_prewarmTickNow());
    });
    await _prewarmTickNow();
  }

  Future<void> suspendForBackground() async {
    _prewarmTimer?.cancel();
    _prewarmTimer = null;
    debugPrint('[vesper-timing] prewarm suspended');
    await cancel();
  }

  Future<void> _prewarmTickNow() async {
    if (_disposed || _prewarming || _userRace || _connecting) {
      return;
    }
    if (_status.running && _prewarmRace) {
      return;
    }
    final locations = _prewarmLocations;
    if (locations.isEmpty) {
      return;
    }
    final fingerprint = await _readFingerprint();
    if (_disposed) {
      return;
    }
    final applied = _prewarmAppliedAt;
    if (fingerprint == _prewarmFingerprint &&
        applied != null &&
        DateTime.now().difference(applied) < _prewarmFreshFor) {
      return;
    }
    await _startPrewarm(locations, fingerprint);
  }

  Future<void> _startPrewarm(
    List<LocationBucket> locations,
    String fingerprint,
  ) async {
    _prewarming = true;
    try {
      await _acquireDirectProbes();
      final initial = await rust.fastestRaceStart(
        options: FastestRaceOptions(
          locations: locations,
          networkFingerprint: fingerprint,
        ),
      );
      _prewarmFingerprint = fingerprint;
      _status = initial;
      if (!initial.running) {
        debugPrint(
          '[vesper-timing] prewarm cache hit (${initial.elapsedMs}ms race, cached=${initial.cached})',
        );
        _applyRaceResult(initial);
        _prewarmRace = false;
        await _releaseDirectProbes();
        _notify();
        return;
      }
      debugPrint('[vesper-timing] prewarm race armed');
      _prewarmRace = true;
      _notify();
      _startPolling();
    } catch (error) {
      debugPrint('Fastest pre-warm failed: ${describeError(error)}');
      await _releaseDirectProbes();
    } finally {
      _prewarming = false;
    }
  }

  Future<bool> startAndConnect(List<LocationBucket> locations) async {
    if (busy) {
      return false;
    }
    if (locations.isEmpty) {
      _error = 'The verified directory has no locations yet.';
      _notify();
      return false;
    }
    final tapAt = DateTime.now();
    final epoch = ++_attemptEpoch;
    _error = null;
    _userRace = true;
    directory.cancelLatencyRefresh();
    try {
      await preferences.setTunnelMode('fastest');
      if (epoch != _attemptEpoch) {
        return false;
      }
      if (!kIsWeb && Platform.isWindows) {
        final warpConnected = await _tryWarpFirst();
        if (epoch != _attemptEpoch) {
          return false;
        }
        if (warpConnected) {
          debugPrint(
            '[vesper-timing] warp-first connected in ${DateTime.now().difference(tapAt).inMilliseconds}ms '
            'at ${_lastTunnelMbps?.toStringAsFixed(1) ?? '?'} Mbps',
          );
          return true;
        }
      }
      final fingerprint = await _readFingerprint();
      if (epoch != _attemptEpoch) {
        return false;
      }
      await _acquireDirectProbes();
      if (epoch != _attemptEpoch) {
        return false;
      }
      final initial = await rust.fastestRaceStart(
        options: FastestRaceOptions(
          locations: locations,
          networkFingerprint: fingerprint,
        ),
      );
      if (epoch != _attemptEpoch) {
        return false;
      }
      _status = initial;
      FastestRaceStatus? result;
      if (!initial.running && initial.candidates.isNotEmpty) {
        result = initial;
        debugPrint(
          '[vesper-timing] fastest cache=${initial.cached} race=${initial.elapsedMs}ms',
        );
      } else {
        _completion = Completer<FastestRaceStatus?>();
        _startPolling();
        _notify();
        result = await _completion!.future;
        if (epoch != _attemptEpoch) {
          return false;
        }
      }
      if (result == null || result.candidates.isEmpty) {
        _error = result?.error ?? 'Fastest race was cancelled.';
        _releaseDirectProbes();
        _notify();
        return false;
      }
      _status = result;
      _applyRaceResult(result);
      await directory.selectNode(_winner!.node);
      if (epoch != _attemptEpoch) {
        return false;
      }
      _connecting = true;
      _notify();
      await tunnel.connect(
        mode: 'global_location',
        transport: preferences.value.transportMode,
        nodes: directory.connectionPool(
          limit: 12,
          preferred: result.candidates
              .map((candidate) => candidate.node)
              .toList(growable: false),
        ),
        reconnect: tunnel.isConnected,
      );
      if (epoch != _attemptEpoch) {
        return false;
      }
      if (tunnel.isConnected) {
        await directory.syncSelectionWithLocation(
          tunnel.status?.location ?? '',
        );
        if (epoch != _attemptEpoch) {
          return false;
        }
      }
      debugPrint(
        '[vesper-timing] fastest tap-to-connect-call ${DateTime.now().difference(tapAt).inMilliseconds}ms',
      );
      _connecting = false;
      _notify();
      return true;
    } catch (error) {
      if (epoch != _attemptEpoch) {
        return false;
      }
      _error = describeError(error);
      _connecting = false;
      _notify();
      return false;
    } finally {
      if (epoch == _attemptEpoch) {
        _userRace = false;
        _stopPolling();
        _completion = null;
      }
      await _releaseDirectProbes();
    }
  }

  void _qaLog(String message) {
    if (!kDebugMode || kIsWeb || !Platform.isWindows) {
      return;
    }
    try {
      final base = Platform.environment['LOCALAPPDATA'];
      if (base == null || base.isEmpty) {
        return;
      }
      final file = File(base + r'\Vesper\fastest.log');
      file.parent.createSync(recursive: true);
      file.writeAsStringSync(
        '${DateTime.now().toIso8601String()} $message\n',
        mode: FileMode.append,
        flush: true,
      );
    } catch (_) {}
  }

  Future<bool> _tryWarpFirst() async {
    _warpFirst = false;
    _connecting = true;
    _notify();
    _qaLog('warp-first start');
    try {
      await tunnel.ensureWarp();
      _qaLog('warp ensure ok');
      await tunnel.connect(
        mode: 'warp_fast_shield',
        transport: preferences.value.transportMode,
        nodes: const [],
      );
      if (!tunnel.isConnected) {
        _qaLog(
          'warp connect failed: ${tunnel.snapshot.errorCode} ${tunnel.snapshot.message}',
        );
        return false;
      }
      _qaLog('warp connected: ${tunnel.status?.location}');
      final mbps = await _measureTunnelMbps();
      _lastTunnelMbps = mbps;
      _qaLog('warp measured ${mbps?.toStringAsFixed(2) ?? 'null'} Mbps');
      if (mbps == null) {
        debugPrint(
          '[vesper-timing] WARP passed readiness but the speed source was rate-limited; '
          'keeping WARP Fast Shield',
        );
        _warpFirst = true;
        _winner = null;
        return true;
      }
      if (mbps >= 10.0) {
        _warpFirst = true;
        _winner = null;
        return true;
      }
      debugPrint(
        '[vesper-timing] WARP measured ${mbps.toStringAsFixed(1)} Mbps; '
        'falling back to the directory race',
      );
      await tunnel.disconnect();
      return false;
    } catch (error) {
      _qaLog('warp-first exception: ${describeError(error)}');
      debugPrint('WARP-first check failed: ${describeError(error)}');
      try {
        if (tunnel.isConnected) {
          await tunnel.disconnect();
        }
      } catch (_) {}
      return false;
    } finally {
      _connecting = false;
      _notify();
    }
  }

  Future<double?> _measureTunnelMbps() async {
    final status = tunnel.status;
    final port = status?.mixedPort;
    final sources = <(String, String?)>[
      ('https://speed.cloudflare.com/__down?bytes=2097152', null),
      ('https://proof.ovh.net/files/10Mb.dat', 'bytes=0-2097151'),
    ];
    for (final source in sources) {
      final mbps = await _measureFrom(source.$1, source.$2, status, port);
      if (mbps != null) {
        return mbps;
      }
    }
    return null;
  }

  Future<double?> _measureFrom(
    String url,
    String? range,
    TunnelStatus? status,
    int? port,
  ) async {
    final client = HttpClient()
      ..connectionTimeout = const Duration(seconds: 10);
    try {
      if (status?.transport == 'proxy' && port != null) {
        client.findProxy = (_) => 'PROXY 127.0.0.1:$port';
      }
      final request = await client
          .getUrl(Uri.parse(url))
          .timeout(const Duration(seconds: 15));
      if (range != null) {
        request.headers.set(HttpHeaders.rangeHeader, range);
      }
      final stopwatch = Stopwatch()..start();
      final response = await request.close().timeout(
        const Duration(seconds: 20),
      );
      if (response.statusCode >= 400) {
        return null;
      }
      var bytes = 0;
      await for (final chunk in response.timeout(
        const Duration(seconds: 20),
      )) {
        bytes += chunk.length;
      }
      stopwatch.stop();
      final seconds = stopwatch.elapsedMicroseconds / 1e6;
      if (bytes < 262144 || seconds <= 0) {
        return null;
      }
      return (bytes * 8) / 1e6 / seconds;
    } catch (error) {
      debugPrint('Tunnel speed source failed: ${describeError(error)}');
      return null;
    } finally {
      client.close(force: true);
    }
  }
  void _applyRaceResult(FastestRaceStatus result) {
    if (result.candidates.isEmpty) {
      return;
    }
    _winner = result.candidates.first;
    if (!result.cached) {
      _prewarmAppliedAt = DateTime.now();
    }
    directory.applyFastestCandidates(result.candidates);
    debugPrint(
      'Fastest finalists (${result.elapsedMs} ms, cached=${result.cached}): '
      '${result.candidates.map((candidate) => '${candidate.countryName}/${candidate.city} '
          '${candidate.medianMs}ms j${candidate.jitterMs}').join(' | ')}',
    );
  }

  void _onTunnelState() {
    if (_status.candidates.isEmpty) {
      return;
    }
    final location = tunnel.status?.location ?? '';
    if (location.isEmpty || !tunnel.isConnected) {
      return;
    }
    for (final candidate in _status.candidates) {
      if (location.contains(candidate.countryName) &&
          location.contains(candidate.city)) {
        if (_winner?.node.id != candidate.node.id) {
          _winner = candidate;
          _notify();
        }
        return;
      }
    }
  }

  Future<void> cancel() async {
    _attemptEpoch++;
    final wasRacing = _status.running;
    if (wasRacing) {
      try {
        _status = await rust.fastestRaceCancel();
      } catch (error) {
        debugPrint('Fastest race cancel failed: ${describeError(error)}');
      }
    }
    _stopPolling();
    _prewarmRace = false;
    final completion = _completion;
    if (completion != null && !completion.isCompleted) {
      completion.complete(null);
    }
    _completion = null;
    if (_connecting || wasRacing) {
      _connecting = false;
    }
    if (_leaseHeld) {
      _leaseHeld = false;
      await DirectProbeBindings.instance.release();
    }
    _notify();
  }

  void clearWinner() {
    _winner = null;
    _notify();
  }

  void _startPolling() {
    _stopPolling();
    _poll = Timer.periodic(const Duration(milliseconds: 110), (_) {
      unawaited(_pollStatus());
    });
  }

  void _stopPolling() {
    _poll?.cancel();
    _poll = null;
  }

  Future<void> _pollStatus() async {
    if (_polling) {
      return;
    }
    _polling = true;
    try {
      final status = await rust.fastestRaceStatus();
      _status = status;
      _notify();
      if (!status.running) {
        _stopPolling();
        if (!status.cancelled && status.error == null) {
          _applyRaceResult(status);
        }
        if (_prewarmRace) {
          debugPrint(
            '[vesper-timing] prewarm race complete in ${status.elapsedMs}ms',
          );
        }
        _prewarmRace = false;
        unawaited(_releaseDirectProbes());
        final completion = _completion;
        if (completion != null && !completion.isCompleted) {
          completion.complete(
            status.cancelled || status.error != null ? null : status,
          );
        }
      }
    } catch (error) {
      debugPrint('Fastest race poll failed: ${describeError(error)}');
    } finally {
      _polling = false;
    }
  }

  Future<String> _readFingerprint() async {
    if (!Platform.isAndroid) {
      return 'desktop';
    }
    try {
      return await _bridge.networkFingerprint();
    } catch (error) {
      debugPrint('Network fingerprint failed: ${describeError(error)}');
      return 'unknown';
    }
  }

  Future<void> _acquireDirectProbes() async {
    if (_leaseHeld) {
      return;
    }
    _leaseHeld = await DirectProbeBindings.instance.acquire();
  }

  Future<void> _releaseDirectProbes() async {
    if (!_leaseHeld) {
      return;
    }
    _leaseHeld = false;
    await DirectProbeBindings.instance.release();
  }

  @override
  void dispose() {
    _disposed = true;
    tunnel.removeListener(_onTunnelState);
    _stopPolling();
    _prewarmTimer?.cancel();
    _prewarmTimer = null;
    unawaited(rust.fastestRaceCancel().catchError((_) => _status));
    if (_leaseHeld) {
      _leaseHeld = false;
      unawaited(DirectProbeBindings.instance.release());
    }
    super.dispose();
  }
}
