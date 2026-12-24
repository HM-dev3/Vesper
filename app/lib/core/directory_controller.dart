import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../src/rust/api.dart' as rust;
import '../src/rust/manifest.dart';
import '../src/rust/models.dart';
import 'app_config.dart';
import 'android_vpn_bridge.dart';
import 'errors.dart';
import 'preferences_controller.dart';

typedef PingBatch = Future<List<PingResult>> Function(List<EndpointNode> nodes);

class DirectoryController extends ChangeNotifier {
  DirectoryController({required this.preferences, PingBatch? pingBatch})
    : _pingBatch = pingBatch ?? ((nodes) => rust.pingNodes(nodes: nodes));

  final PreferencesController preferences;
  final PingBatch _pingBatch;
  Manifest? _manifest;
  DirectoryLoad? _load;
  bool _loading = false;
  String? _error;
  String? _pingError;
  String? _syncNote;
  final Map<String, PingResult> _pings = <String, PingResult>{};
  Set<String> _quarantined = <String>{};
  final Set<String> _pinging = <String>{};
  bool _latencyRefreshing = false;
  DateTime? _lastLatencyRefresh;
  int _probeGeneration = 0;

  Manifest? get manifest => _manifest;
  DirectoryLoad? get load => _load;
  bool get loading => _loading;
  String? get error => _error;
  String? get pingError => _pingError;
  String? get syncNote => _syncNote;
  String get configuredUrl => preferences.effectiveManifestUrl;
  List<LocationBucket> get locations {
    final buckets = _manifest?.locations ?? const <LocationBucket>[];
    return buckets
        .map(
          (bucket) => LocationBucket(
            countryCode: bucket.countryCode,
            countryName: bucket.countryName,
            city: bucket.city,
            tier: bucket.tier,
            nodes: bucket.nodes
                .where(
                  (node) =>
                      !Platform.isAndroid || _androidProtocolSupported(node),
                )
                .toList(growable: false),
          ),
        )
        .where((bucket) => bucket.nodes.isNotEmpty)
        .toList(growable: false);
  }

  Set<String> get quarantinedNodeIds => Set<String>.unmodifiable(_quarantined);

  Future<void> refreshQuarantine() async {
    try {
      final ids = await rust.quarantinedNodeIds();
      debugPrint('[vesper-quarantine] store ids=$ids');
      final next = ids.toSet();
      if (setEquals(next, _quarantined)) {
        return;
      }
      _quarantined = next;
      notifyListeners();
    } catch (error) {
      debugPrint('Quarantine refresh failed: ${describeError(error)}');
    }
  }

  bool _androidProtocolSupported(EndpointNode node) {
    if (node.protocol == ProtocolKind.openvpnVpngate ||
        node.protocol == ProtocolKind.masque) {
      return false;
    }
    return InternetAddress.tryParse(node.exitIp) is InternetAddress &&
        InternetAddress.tryParse(node.exitIp)!.type == InternetAddressType.IPv4;
  }

  bool get hasDirectory => _manifest != null;
  bool get isVerified => _load != null;
  bool get isBundledSeed => _load?.url.startsWith('asset://') ?? false;
  bool get hasRemoteSource => configuredUrl.isNotEmpty;
  bool get lastSyncUnchanged => _load?.httpStatus == 304;

  PingResult? pingFor(String nodeId) => _pings[nodeId];
  bool isPinging(String nodeId) => _pinging.contains(nodeId);
  bool get latencyRefreshing => _latencyRefreshing;
  DateTime? get lastLatencyRefresh => _lastLatencyRefresh;
  bool get latencyStale {
    final last = _lastLatencyRefresh;
    return last == null ||
        DateTime.now().difference(last) > const Duration(minutes: 5);
  }

  Future<void> refreshLatencies(Iterable<LocationBucket> buckets) async {
    if (_latencyRefreshing) {
      return;
    }
    final nodes = <EndpointNode>[];
    final seen = <String>{};
    for (final bucket in buckets) {
      for (final node in bucket.nodes) {
        if (seen.add(node.id)) {
          nodes.add(node);
        }
      }
    }
    if (nodes.isEmpty) {
      return;
    }
    final token = ++_probeGeneration;
    _latencyRefreshing = true;
    _pingError = null;
    final direct = await DirectProbeBindings.instance.acquire();
    debugPrint('Latency sweep: ${nodes.length} real probes started');
    notifyListeners();
    var next = 0;
    Future<void> worker() async {
      while (true) {
        if (token != _probeGeneration) {
          return;
        }
        if (next >= nodes.length) {
          return;
        }
        final node = nodes[next++];
        _pinging.add(node.id);
        notifyListeners();
        try {
          final results = await _pingBatch([node]);
          if (token != _probeGeneration) {
            return;
          }
          for (final result in results) {
            _pings[result.nodeId] = result;
          }
        } catch (error) {
          if (token == _probeGeneration) {
            _pingError = describeError(error);
          }
        } finally {
          _pinging.remove(node.id);
          if (token == _probeGeneration) {
            notifyListeners();
          }
        }
      }
    }

    final workers = <Future<void>>[];
    final parallel = nodes.length < 6 ? nodes.length : 6;
    for (var index = 0; index < parallel; index++) {
      workers.add(worker());
    }
    await Future.wait(workers);
    if (direct) {
      await DirectProbeBindings.instance.release();
    }
    if (token != _probeGeneration) {
      return;
    }
    _latencyRefreshing = false;
    _lastLatencyRefresh = DateTime.now();
    debugPrint('Latency sweep: complete');
    notifyListeners();
  }

  void applyFastestCandidates(List<FastestRaceCandidate> candidates) {
    for (final candidate in candidates) {
      _pings[candidate.node.id] = PingResult(
        nodeId: candidate.node.id,
        ok: true,
        method: candidate.protocol,
        latencyMs: candidate.medianMs,
        jitterMs: candidate.jitterMs,
        samples: candidate.samples,
      );
    }
    _lastLatencyRefresh = DateTime.now();
    notifyListeners();
  }

  void cancelLatencyRefresh() {
    _probeGeneration++;
    final changed = _latencyRefreshing || _pinging.isNotEmpty;
    _latencyRefreshing = false;
    _pinging.clear();
    if (changed && hasListeners) {
      notifyListeners();
    }
  }

  EndpointNode? nodeById(String nodeId) {
    if (nodeId.isEmpty) {
      return null;
    }
    for (final location in locations) {
      for (final node in location.nodes) {
        if (node.id == nodeId) {
          return node;
        }
      }
    }
    return null;
  }

  EndpointNode? get selectedNode => nodeById(preferences.value.selectedNodeId);

  LocationBucket? bucketFor(String nodeId) {
    for (final location in locations) {
      for (final node in location.nodes) {
        if (node.id == nodeId) {
          return location;
        }
      }
    }
    return null;
  }

  Future<void> loadCached() async {
    DirectoryLoad? cached;
    String? cacheError;
    try {
      cached = await rust.loadCachedDirectory();
    } catch (error) {
      cacheError =
          'Cached directory could not be verified: ${describeError(error)}';
    }
    DirectoryLoad? bundled;
    String? seedError;
    try {
      final manifest = await rootBundle.load('assets/directory/manifest.json');
      final signature = await rootBundle.load('assets/directory/manifest.sig');
      bundled = await rust.loadDirectorySeed(
        manifest: manifest.buffer.asUint8List(
          manifest.offsetInBytes,
          manifest.lengthInBytes,
        ),
        signature: signature.buffer.asUint8List(
          signature.offsetInBytes,
          signature.lengthInBytes,
        ),
      );
    } catch (error) {
      seedError =
          'Bundled signed directory failed verification: ${describeError(error)}';
    }
    final chosen = cached == null
        ? bundled
        : bundled == null
        ? cached
        : bundled.manifest.generatedAt > cached.manifest.generatedAt
        ? bundled
        : cached;
    if (chosen != null) {
      _apply(chosen);
      _error = null;
    } else {
      _error = cacheError ?? seedError;
    }
    notifyListeners();
  }

  Future<void> autoRefreshIfNeeded() async {
    final url = configuredUrl;
    if (url.isEmpty) {
      return;
    }
    final current = _load;
    final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
    final fresh =
        current != null &&
        !current.stale &&
        now - current.fetchedAt < AppConfig.directoryFreshness.inSeconds;
    if (fresh) {
      return;
    }
    await refresh(url: url, background: true);
  }

  Future<void> refresh({String? url, bool background = false}) async {
    if (_loading) {
      return;
    }
    final target = (url ?? configuredUrl).trim();
    if (target.isEmpty) {
      _error = 'No directory source configured. Add a signed manifest URL in Settings.';
      notifyListeners();
      return;
    }
    _loading = true;
    _error = null;
    notifyListeners();
    Object? lastError;
    try {
      // The Rust core walks the primary source and the three signed mirrors
      // with short per-mirror timeouts and falls back to the verified cache.
      final loaded = await rust.loadDirectory(url: target);
      final current = _manifest;
      if (current != null &&
          loaded.manifest.generatedAt < current.generatedAt) {
        _syncNote =
            'Kept the newer signed directory; the mirror copy is older.';
        debugPrint(
          'Directory downgrade blocked: mirror=${loaded.manifest.generatedAt} current=${current.generatedAt}',
        );
        return;
      }
      _apply(loaded);
      _pings.clear();
      _lastLatencyRefresh = null;
      _syncNote = loaded.warning;
      if (loaded.warning != null) {
        debugPrint('Directory sync note: ${loaded.warning}');
      }
    } catch (error) {
      lastError = error;
      debugPrint('Directory source failed ($target): ${describeError(error)}');
      if (!(background && _manifest != null)) {
        _error = describeError(lastError);
      }
    } finally {
      _loading = false;
      notifyListeners();
    }
  }

  Future<void> selectNode(EndpointNode node) async {
    await preferences.selectNode(node.id);
    notifyListeners();
  }

  Future<List<PingResult>> pingNodes(Iterable<EndpointNode> nodes) async {
    final targets = nodes.toList(growable: false);
    if (targets.isEmpty) {
      return const [];
    }
    final ids = targets.map((node) => node.id).toSet();
    _pinging.addAll(ids);
    _pingError = null;
    notifyListeners();
    try {
      final results = await _pingBatch(targets);
      for (final result in results) {
        _pings[result.nodeId] = result;
      }
      return results;
    } catch (error) {
      _pingError = describeError(error);
      rethrow;
    } finally {
      _pinging.removeAll(ids);
      notifyListeners();
    }
  }

  Future<List<PingResult>> pingCity(LocationBucket location) =>
      pingNodes(location.nodes);

  List<EndpointNode> connectionNodes() => connectionPool();

  int _byQuality(EndpointNode left, EndpointNode right) {
    final byQuality = right.qualityScore.compareTo(left.qualityScore);
    if (byQuality != 0) {
      return byQuality;
    }
    return (left.ciLatencyMs > 0 ? left.ciLatencyMs : left.latencyMs).compareTo(
      right.ciLatencyMs > 0 ? right.ciLatencyMs : right.latencyMs,
    );
  }

  int _byRuntimeQuality(EndpointNode left, EndpointNode right) {
    final leftPing = _pings[left.id];
    final rightPing = _pings[right.id];
    final leftLatency = (leftPing != null && leftPing.ok)
        ? leftPing.latencyMs
        : null;
    final rightLatency = (rightPing != null && rightPing.ok)
        ? rightPing.latencyMs
        : null;
    if ((leftLatency != null) != (rightLatency != null)) {
      return leftLatency != null ? -1 : 1;
    }
    if (leftLatency != null && rightLatency != null) {
      final byLatency = leftLatency.compareTo(rightLatency);
      if (byLatency != 0) {
        return byLatency;
      }
    }
    final leftFailed = leftPing != null && !leftPing.ok;
    final rightFailed = rightPing != null && !rightPing.ok;
    if (leftFailed != rightFailed) {
      return leftFailed ? 1 : -1;
    }
    return _byQuality(left, right);
  }

  List<EndpointNode> connectionPool({
    int limit = 12,
    EndpointNode? primary,
    List<EndpointNode> preferred = const <EndpointNode>[],
  }) {
    if (limit <= 0) {
      return const <EndpointNode>[];
    }
    final ordered = <EndpointNode>[];
    final seen = <String>{};
    void add(EndpointNode node) {
      if (ordered.length >= limit || !seen.add(node.id)) {
        return;
      }
      ordered.add(node);
    }

    for (final node in preferred) {
      if (!_quarantined.contains(node.id)) {
        add(node);
      }
    }
    final selected = selectedNode;
    final targetPrimary = primary ?? selected;
    if (primary != null) {
      add(primary);
    } else if (selected != null && !_quarantined.contains(selected.id)) {
      add(selected);
    }

    final anchor =
        (targetPrimary != null &&
            (primary != null || !_quarantined.contains(targetPrimary.id)))
        ? targetPrimary
        : (ordered.isNotEmpty ? ordered.first : null);
    final anchorBucket = anchor == null ? null : bucketFor(anchor.id);
    if (anchorBucket != null) {
      final sameCity =
          anchorBucket.nodes
              .where(
                (node) =>
                    !_quarantined.contains(node.id) && !seen.contains(node.id),
              )
              .toList(growable: false)
            ..sort(_byRuntimeQuality);
      if (sameCity.isNotEmpty) {
        add(sameCity.first);
      }
      final sameCountry =
          locations
              .where(
                (location) =>
                    location.countryCode == anchorBucket.countryCode &&
                    location.city != anchorBucket.city,
              )
              .expand((location) => location.nodes)
              .where(
                (node) =>
                    !_quarantined.contains(node.id) && !seen.contains(node.id),
              )
              .toList(growable: false)
            ..sort(_byRuntimeQuality);
      if (sameCountry.isNotEmpty) {
        add(sameCountry.first);
      }
    }

    final byCountry = <String, List<EndpointNode>>{};
    final poolSeen = Set<String>.from(seen);
    for (final bucket in locations) {
      final key = bucket.countryCode.isNotEmpty
          ? bucket.countryCode
          : bucket.countryName;
      for (final node in bucket.nodes) {
        if (!_quarantined.contains(node.id) && poolSeen.add(node.id)) {
          byCountry.putIfAbsent(key, () => <EndpointNode>[]).add(node);
        }
      }
    }
    final countryQueues =
        byCountry.values
            .map((list) => list..sort(_byRuntimeQuality))
            .where((list) => list.isNotEmpty)
            .toList(growable: false)
          ..sort((left, right) => _byRuntimeQuality(left.first, right.first));

    var depth = 0;
    while (ordered.length < limit) {
      var progressed = false;
      for (final queue in countryQueues) {
        if (depth < queue.length) {
          add(queue[depth]);
          progressed = true;
          if (ordered.length >= limit) {
            break;
          }
        }
      }
      if (!progressed) {
        break;
      }
      depth++;
    }

    if (ordered.length < limit) {
      final quarantinedTail = <EndpointNode>[];
      final tailSeen = Set<String>.from(seen);
      for (final node in preferred) {
        if (_quarantined.contains(node.id) && tailSeen.add(node.id)) {
          quarantinedTail.add(node);
        }
      }
      if (selected != null &&
          _quarantined.contains(selected.id) &&
          tailSeen.add(selected.id)) {
        quarantinedTail.add(selected);
      }
      final directoryQuarantined =
          locations
              .expand((bucket) => bucket.nodes)
              .where(
                (node) =>
                    _quarantined.contains(node.id) && tailSeen.add(node.id),
              )
              .toList(growable: false)
            ..sort(_byRuntimeQuality);
      quarantinedTail.addAll(directoryQuarantined);
      for (final node in quarantinedTail) {
        add(node);
      }
    }
    return ordered;
  }

  @visibleForTesting
  void seedForTest(
    Manifest manifest, {
    Set<String> quarantined = const <String>{},
    Map<String, PingResult> pings = const <String, PingResult>{},
  }) {
    _manifest = manifest;
    _quarantined = Set<String>.from(quarantined);
    _pings
      ..clear()
      ..addAll(pings);
  }

  Future<void> syncSelectionWithLocation(String location) async {
    if (location.isEmpty) {
      return;
    }
    for (final bucket in locations) {
      for (final node in bucket.nodes) {
        if (node.displayName == location) {
          await selectNode(node);
          return;
        }
      }
    }
  }

  void _apply(DirectoryLoad loaded) {
    _load = loaded;
    _manifest = loaded.manifest;
  }
}
