import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';

import '../src/rust/api.dart' as rust;
import '../src/rust/models.dart';
import 'android_vpn_bridge.dart';
import 'errors.dart';

bool get _isWindowsPlatform => !kIsWeb && Platform.isWindows;
bool get _isAndroidPlatform => !kIsWeb && Platform.isAndroid;

class DnsQueryEntry {
  const DnsQueryEntry({
    required this.seq,
    required this.domain,
    required this.qtype,
    required this.decision,
    required this.latencyUs,
    required this.protocol,
    required this.upstreamName,
    required this.timestampMs,
  });

  final int seq;
  final String domain;
  final String qtype;
  final String decision;
  final int latencyUs;
  final String protocol;
  final String upstreamName;
  final int timestampMs;

  String get latencyLabel {
    if (latencyUs < 1000) {
      return '${(latencyUs / 1000).toStringAsFixed(2)} ms';
    }
    return '${(latencyUs / 1000).round()} ms';
  }
}

class DnsShieldController extends ChangeNotifier {
  DnsShieldController({AndroidVpnBridge? bridge})
    : _bridge = bridge ?? AndroidVpnBridge();

  final AndroidVpnBridge _bridge;
  static const FlutterSecureStorage _secureStorage = FlutterSecureStorage();
  static const String _ecsRoutingKey = 'vesper.dns.ecs_gaming';
  StreamSubscription<Map<String, dynamic>>? _subscription;
  final Set<Object> _telemetryOwners = <Object>{};

  List<DnsPreset> _presets = const [];
  DnsSettings _settings = const DnsSettings(
    resolverId: 'adguard-unfiltered',
    blockMode: 'zero',
  );
  List<DnsOverride> _overrides = const [];
  List<DnsRaceResult> _raceResults = const [];
  List<DnsCustomResolver> _customResolvers = const [];
  DnsFilterSettings _filterSettings = const DnsFilterSettings(
    baseTier: 'pro_mini',
    tifTier: 'tif_mini',
    activeVft: '',
    compiledCount: 0,
    vftBytes: 0,
    updatedAt: 0,
    loadMs: 0,
  );
  DnsFilterUpdateStatus? _filterUpdate;
  Timer? _filterPoll;
  Timer? _windowsPoll;
  final List<DnsQueryEntry> _events = [];
  Timer? _connectTimeout;
  Timer? _connectPoll;

  String _phase = 'disconnected';
  String _message = '';
  String _errorCode = '';
  String _resolver = '';
  String _transport = '';
  int _queries = 0;
  int _blocked = 0;
  int _cacheHits = 0;
  int _cacheSamples = 0;
  int _avgCachedLatencyUs = 0;
  int _filterRules = 0;
  int _filterBytes = 0;
  int _filterLoadMs = 0;
  bool _privateDnsActive = false;
  String _privateDnsName = '';
  bool _captivePortal = false;
  bool _libboxLoaded = false;
  bool _vpnEngineActive = false;
  bool _raceRunning = false;
  bool _gamingEnabled = false;
  String _gamingResolver = '';
  double _gamingJitterMs = 0;
  int _gamingPrewarmed = 0;
  int _gamingCacheHitUs = 0;
  bool _gamingWifiOptimized = false;
  String _gamingWifiAdapter = '';
  bool _gamingEthernetDirect = false;
  String _gamingWlanMessage = '';
  bool _gamingBusy = false;
  bool _gamingPending = false;
  Timer? _gamingPendingTimer;
  bool _microRacing = false;
  bool _ecsRouting = true;
  bool _serviceSubscribed = false;
  bool _pendingConnect = false;
  int _lastSeq = 0;

  List<DnsPreset> get presets => _presets;
  DnsSettings get settings => _settings;
  List<DnsOverride> get overrides => _overrides;
  List<DnsRaceResult> get raceResults => _raceResults;
  List<DnsCustomResolver> get customResolvers => _customResolvers;
  DnsFilterSettings get filterSettings => _filterSettings;
  DnsFilterUpdateStatus? get filterUpdate => _filterUpdate;
  bool get filterUpdating => _filterUpdate?.running == true;
  int get filterRules => _filterRules;
  int get filterBytes => _filterBytes;
  int get filterLoadMs => _filterLoadMs;
  bool get gamingEnabled => _gamingEnabled || _gamingPending;
  bool get ecsRoutingEnabled => _ecsRouting;
  String get gamingResolver => _gamingResolver;
  double get gamingJitterMs => _gamingJitterMs;
  int get gamingPrewarmed => _gamingPrewarmed;
  int get gamingCacheHitUs => _gamingCacheHitUs;
  bool get gamingWifiOptimized => _gamingWifiOptimized;
  String get gamingWifiAdapter => _gamingWifiAdapter;
  bool get gamingEthernetDirect => _gamingEthernetDirect;
  String get gamingWlanMessage => _gamingWlanMessage;
  bool get gamingBusy => _gamingBusy;
  List<DnsQueryEntry> get events => List.unmodifiable(_events);
  String get phase => _phase;
  String get message => _message;
  String get errorCode => _errorCode;
  String get resolver {
    if (_resolver.isNotEmpty) {
      return _resolver;
    }
    final preset = presetFor(_settings.resolverId);
    if (preset != null) {
      return preset.label;
    }
    for (final custom in _customResolvers) {
      if (custom.id == _settings.resolverId) {
        return custom.name;
      }
    }
    return _providerPrefixes[_settings.resolverId.split('-').first] ??
        _settings.resolverId;
  }

  static const Map<String, String> _providerPrefixes = {
    'adguard': 'AdGuard',
    'controld': 'Control D',
    'cloudflare': 'Cloudflare',
    'quad9': 'Quad9',
    'dns4eu': 'DNS4EU',
  };
  String get transport => _transport;
  int get queries => _queries;
  int get blocked => _blocked;
  int get cacheHits => _cacheHits;
  int get cacheSamples => _cacheSamples;
  int get avgCachedLatencyUs => _avgCachedLatencyUs;
  bool get privateDnsActive => _privateDnsActive;
  String get privateDnsName => _privateDnsName;
  bool get captivePortal => _captivePortal;
  bool get libboxLoaded => _libboxLoaded;
  bool get vpnEngineActive => _vpnEngineActive;
  bool get raceRunning => _raceRunning;
  bool get isConnected => _phase == 'connected';
  bool get isBusy =>
      _phase == 'connecting' || _phase == 'reconnecting' || _phase == 'pausing';
  bool get isPaused => _phase == 'paused_captive_portal';

  bool get requiresElevation {
    final text = _message.toLowerCase();
    return _errorCode == 'elevation_required' ||
        text.contains('administrator') ||
        text.contains('elevation');
  }

  double get cacheHitRate =>
      _queries == 0 ? 0 : (_cacheHits / _queries).clamp(0, 1).toDouble();

  String get avgCachedLabel {
    if (_cacheSamples == 0) {
      return '—';
    }
    if (_avgCachedLatencyUs < 1000) {
      return '${(_avgCachedLatencyUs / 1000).toStringAsFixed(2)} ms';
    }
    return '${(_avgCachedLatencyUs / 1000).round()} ms';
  }

  DnsPreset? presetFor(String id) {
    for (final preset in _presets) {
      if (preset.id == id) {
        return preset;
      }
    }
    return null;
  }

  String resolverLabel(String id) {
    final preset = presetFor(id);
    if (preset != null) {
      return preset.label;
    }
    for (final custom in _customResolvers) {
      if (custom.id == id) {
        return custom.name;
      }
    }
    return id;
  }

  Future<void> updateFilter(String baseTier, String tifTier) async {
    if (filterUpdating) {
      return;
    }
    try {
      _filterUpdate = await rust.dnsFilterUpdateStart(
        baseTier: baseTier,
        tifTier: tifTier,
      );
      notifyListeners();
      _filterPoll?.cancel();
      _filterPoll = Timer.periodic(const Duration(milliseconds: 400), (
        _,
      ) async {
        final status = await rust.dnsFilterUpdateStatus();
        _filterUpdate = status;
        notifyListeners();
        if (!status.running) {
          _filterPoll?.cancel();
          _filterPoll = null;
          if (status.error == null && status.result != null) {
            _filterSettings = await rust.dnsFilterSettings();
            if (isConnected) {
              if (_isWindowsPlatform) {
                await rust.windowsDnsReloadFilter();
              } else {
                await _bridge.reloadDnsFilter();
              }
            }
            await refreshStatus();
          }
          notifyListeners();
        }
      });
    } catch (error) {
      _message = describeError(error);
      notifyListeners();
    }
  }

  Future<void> toggleGaming() async {
    if (_isWindowsPlatform) {
      await _toggleGamingWindows();
      return;
    }
    if (_gamingEnabled) {
      await _bridge.setDnsGaming(enabled: false, resolverId: '', jitterMs: 0);
      _gamingEnabled = false;
      _gamingPending = false;
      _gamingPendingTimer?.cancel();
      _gamingResolver = '';
      _gamingJitterMs = 0;
      _gamingPrewarmed = 0;
      _gamingCacheHitUs = 0;
      notifyListeners();
      return;
    }
    final preset = _immediateGamingPreset();
    final resolverId = preset?.id ?? _settings.resolverId;
    _gamingPending = true;
    _gamingPendingTimer?.cancel();
    _gamingPendingTimer = Timer(const Duration(milliseconds: 2500), () {
      if (!_gamingEnabled) {
        _gamingPending = false;
        notifyListeners();
      }
    });
    _gamingResolver = preset?.label ?? _gamingResolver;
    _gamingJitterMs = 0;
    _gamingPrewarmed = 0;
    _gamingCacheHitUs = 0;
    notifyListeners();
    if (!isConnected) {
      await connect();
      await _awaitConnected();
    }
    if (!isConnected) {
      _gamingPending = false;
      _message = 'Gaming Mode needs an active DNS Shield.';
      notifyListeners();
      return;
    }
    await _bridge.setDnsGaming(
      enabled: true,
      resolverId: resolverId,
      jitterMs: 0,
    );
    unawaited(_microRaceGaming());
  }

  Future<void> connectAndEnableGaming() async {
    if (_isWindowsPlatform) {
      await _toggleGamingWindows();
      return;
    }
    if (!isConnected) {
      await connect();
      await _awaitConnected();
    }
    if (!isConnected) {
      return;
    }
    if (!gamingEnabled) {
      await toggleGaming();
    }
  }

  Future<bool> _awaitConnected({int timeoutMs = 12000}) async {
    final watch = Stopwatch()..start();
    while (watch.elapsedMilliseconds < timeoutMs) {
      if (isConnected) {
        return true;
      }
      if (_phase == 'error' || _phase == 'disconnected') {
        return false;
      }
      await Future<void>.delayed(const Duration(milliseconds: 80));
    }
    return isConnected;
  }

  Future<void> setEcsRouting(bool enabled) async {
    _ecsRouting = enabled;
    notifyListeners();
    try {
      await _secureStorage.write(
        key: _ecsRoutingKey,
        value: enabled ? 'true' : 'false',
      );
    } catch (_) {}
  }

  bool _isEcsPreset(String id) => id == 'google-ecs' || id == 'quad9-ecs';

  DnsPreset? _immediateGamingPreset() {
    final byId = {for (final preset in _presets) preset.id: preset};
    final cached = _rankGaming(_raceResults);
    if (cached != null) {
      final preset = byId[cached.presetId];
      if (preset != null) {
        return preset;
      }
    }
    if (_ecsRouting) {
      final google = byId['google-ecs'];
      if (google != null) {
        return google;
      }
    }
    return byId['cloudflare-fast'] ??
        byId[_settings.resolverId] ??
        (_presets.isEmpty ? null : _presets.first);
  }

  DnsRaceResult? _rankGaming(List<DnsRaceResult> results) {
    final viable = results
        .where((result) => result.successes > 0 && result.lossPct == 0)
        .toList();
    if (viable.isEmpty) {
      return null;
    }
    viable.sort((left, right) {
      final jitter = left.jitterMs.compareTo(right.jitterMs);
      if (jitter != 0) {
        return jitter;
      }
      return left.medianMs.compareTo(right.medianMs);
    });
    final best = viable.first;
    if (_ecsRouting) {
      DnsRaceResult? ecsBest;
      for (final result in viable) {
        if (!_isEcsPreset(result.presetId)) {
          continue;
        }
        if (ecsBest == null || result.medianMs < ecsBest.medianMs) {
          ecsBest = result;
        }
      }
      if (ecsBest != null && ecsBest.medianMs <= best.medianMs + 8.0) {
        return ecsBest;
      }
    }
    return best;
  }

  Future<void> _microRaceGaming() async {
    if (_microRacing || _isWindowsPlatform) {
      return;
    }
    final available = _presets.map((preset) => preset.id).toSet();
    final presetIds = <String>[
      'google-ecs',
      'quad9-ecs',
      'adguard-unfiltered',
      'cloudflare-fast',
    ].where(available.contains).toList(growable: false);
    if (presetIds.length < 2) {
      return;
    }
    _microRacing = true;
    try {
      final results = await rust.dnsRace(
        options: DnsRaceOptions(
          presetIds: presetIds,
          directResolver: null,
          samples: 4,
        ),
      );
      if (!gamingEnabled) {
        return;
      }
      final ranked = _rankGaming(results);
      if (ranked == null) {
        return;
      }
      final changed =
          ranked.label != _gamingResolver ||
          (_gamingJitterMs == 0 && ranked.jitterMs > 0) ||
          (ranked.jitterMs - _gamingJitterMs).abs() >= 0.5;
      if (!changed) {
        return;
      }
      _gamingResolver = ranked.label;
      _gamingJitterMs = ranked.jitterMs;
      notifyListeners();
      await _bridge.setDnsGaming(
        enabled: true,
        resolverId: ranked.presetId,
        jitterMs: ranked.jitterMs,
      );
    } catch (_) {
    } finally {
      _microRacing = false;
    }
  }

  Future<void> _toggleGamingWindows() async {
    if (_gamingBusy) {
      return;
    }
    final turningOn = !_gamingEnabled;
    _gamingBusy = true;
    if (turningOn) {
      _gamingEnabled = true;
      _gamingJitterMs = 0;
      _gamingPrewarmed = 0;
      _gamingCacheHitUs = 0;
      _gamingWifiOptimized = false;
      _gamingEthernetDirect = false;
      _gamingWlanMessage = '';
      if (_gamingResolver.isEmpty) {
        _gamingResolver = 'Cloudflare';
      }
    } else {
      _gamingEnabled = false;
      _gamingJitterMs = 0;
      _gamingPrewarmed = 0;
    }
    notifyListeners();
    try {
      if (turningOn && !isConnected) {
        await connect();
        if (!isConnected) {
          _gamingEnabled = false;
          return;
        }
      }
      final status = await rust.windowsDnsToggleGaming();
      _gamingEnabled = status.enabled;
      _gamingResolver = status.pinnedResolver;
      _gamingJitterMs = status.jitterMs;
      _gamingPrewarmed = status.prewarmedDomains;
      _gamingCacheHitUs = status.cacheHitUs;
      _gamingWifiOptimized = status.wifiOptimized;
      _gamingWifiAdapter = status.wifiAdapter ?? '';
      _gamingEthernetDirect = status.ethernetDirect;
      _gamingWlanMessage = status.wlanMessage ?? '';
      if (status.enabled && _windowsPoll == null) {
        _startWindowsPoll();
      }
    } catch (error) {
      _gamingEnabled = !turningOn;
      _message = describeError(error);
    } finally {
      _gamingBusy = false;
      notifyListeners();
    }
  }

  Future<void> clearOverrides() async {
    try {
      _overrides = await rust.dnsClearOverrides();
      if (isConnected) {
        if (_isWindowsPlatform) {
          await rust.windowsDnsClearRuntimeOverrides();
        } else {
          await _bridge.clearDnsOverrides();
        }
      }
      notifyListeners();
    } catch (error) {
      _message = describeError(error);
      notifyListeners();
    }
  }

  Future<void> saveCustomResolver({
    String? id,
    required String name,
    required String protocol,
    required String endpoint,
    required String hostname,
    required List<String> bootstrapV4,
    required List<String> bootstrapV6,
  }) async {
    await rust.dnsSaveCustomResolver(
      id: id,
      name: name,
      protocol: protocol,
      endpoint: endpoint,
      hostname: hostname,
      bootstrapV4: bootstrapV4,
      bootstrapV6: bootstrapV6,
    );
    _customResolvers = await rust.dnsCustomResolvers();
    notifyListeners();
  }

  Future<void> deleteCustomResolver(String id) async {
    await rust.dnsDeleteCustomResolver(id: id);
    _customResolvers = await rust.dnsCustomResolvers();
    notifyListeners();
  }

  Future<void> initialize() async {
    try {
      _presets = await rust.dnsPresets();
      _settings = await rust.dnsSettings();
      _overrides = await rust.dnsOverrides();
      _filterSettings = await rust.dnsFilterSettings();
      _customResolvers = await rust.dnsCustomResolvers();
      final storedEcs = await _secureStorage.read(key: _ecsRoutingKey);
      _ecsRouting = storedEcs != 'false';
    } catch (error) {
      debugPrint('DNS Shield initialization failed: ${describeError(error)}');
    }
    if (_isAndroidPlatform) {
      await _attachEvents();
    }
    await refreshStatus();
    notifyListeners();
  }

  Future<void> _attachEvents() {
    if (!_isAndroidPlatform) {
      return Future<void>.value();
    }
    _subscription ??= _bridge.dnsEvents.listen(
      _onEvent,
      onError: (Object error) {
        debugPrint('DNS Shield event stream failed: $error');
      },
    );
    return Future<void>.value();
  }

  Future<void> suspendForBackground() async {
    _connectTimeout?.cancel();
    _stopConnectPoll();
    _filterPoll?.cancel();
    _filterPoll = null;
    _stopWindowsPoll();
    final subscription = _subscription;
    _subscription = null;
    await subscription?.cancel();
    _serviceSubscribed = false;
    if (_isAndroidPlatform) {
      await _bridge.setTelemetry(false).catchError((_) {});
    }
  }

  Future<void> resumeFromForeground() async {
    await _attachEvents();
    await refreshStatus();
    if (_telemetryOwners.isNotEmpty) {
      _pushTelemetry(true);
    }
    notifyListeners();
  }

  void _startConnectPoll() {
    _stopConnectPoll();
    _connectPoll = Timer.periodic(const Duration(seconds: 2), (_) async {
      if (!isBusy) {
        _stopConnectPoll();
        return;
      }
      try {
        final state = await _bridge.getState();
        final phase = (state['phase'] as String?) ?? 'disconnected';
        if (phase == 'connecting' ||
            phase == 'reconnecting' ||
            phase == 'connected' ||
            phase == 'error') {
          _applyState(state);
          notifyListeners();
        }
      } catch (error) {
        debugPrint('DNS Shield connect resync failed: ${describeError(error)}');
      }
    });
  }

  void _stopConnectPoll() {
    _connectPoll?.cancel();
    _connectPoll = null;
  }

  Future<void> refreshStatus() async {
    try {
      if (_isWindowsPlatform) {
        _applyWindowsStatus(await rust.windowsDnsStatus());
      } else if (_isAndroidPlatform) {
        _applyState(await _bridge.getState());
      }
    } catch (error) {
      debugPrint('DNS Shield status refresh failed: ${describeError(error)}');
    }
    notifyListeners();
  }

  Future<List<String>> _androidBlockedPackages() async {
    try {
      final transport = await _bridge.currentTransport();
      if (transport != 'wifi' && transport != 'mobile') {
        return const <String>[];
      }
      return await rust.firewallBlockedIds(transport: transport);
    } catch (_) {
      return const <String>[];
    }
  }

  Future<void> connect() async {
    if (_isWindowsPlatform) {
      await _connectWindows();
      return;
    }
    if (!_isAndroidPlatform) {
      _phase = 'disconnected';
      _errorCode = 'unsupported_platform';
      _message = 'The loopback DNS Shield is not available on Linux. Use VPN mode with encrypted DNS in sing-box instead.';
      notifyListeners();
      return;
    }
    if (isBusy && !_vpnEngineActive) {
      return;
    }
    _pendingConnect = true;
    _connectTimeout?.cancel();
    _phase = 'connecting';
    _message = 'Preparing the /32 split route…';
    _errorCode = '';
    notifyListeners();
    try {
      final consent = await _bridge.prepareVpn();
      if (!consent) {
        throw Exception(
          'Android VPN consent was denied. DNS Shield cannot create its split route.',
        );
      }
      final blockedPackages = await _androidBlockedPackages();
      final bundle = await rust.androidPrepareDnsShield(
        options: DnsConnectOptions(
          resolverId: _settings.resolverId,
          blockMode: _settings.blockMode,
          blockedPackages: blockedPackages,
        ),
      );
      _message = '${bundle.resolverLabel} · opening the TUN split route…';
      notifyListeners();
      await _bridge.startTunnel(bundle.json);
      _startConnectPoll();
      _connectTimeout = Timer(const Duration(seconds: 30), () {
        if (!isBusy) {
          return;
        }
        _phase = 'error';
        _message = 'DNS Shield did not report connected. Check the resolver or network.';
        _errorCode = 'dns_connect_timeout';
        notifyListeners();
      });
    } catch (error) {
      _connectTimeout?.cancel();
      _stopConnectPoll();
      _pendingConnect = false;
      _phase = 'error';
      _message = describeError(error);
      _errorCode = 'dns_connect_failed';
      notifyListeners();
    }
  }

  Future<void> disconnect() async {
    _connectTimeout?.cancel();
    _stopConnectPoll();
    _pendingConnect = false;
    if (_isWindowsPlatform) {
      _stopWindowsPoll();
      try {
        _applyWindowsStatus(await rust.windowsDnsDisconnect());
      } catch (error) {
        _message = describeError(error);
      }
      _resetLiveState();
      notifyListeners();
      return;
    }
    try {
      await _bridge.stopTunnel();
      await _waitForNativeStop();
    } catch (error) {
      debugPrint('DNS Shield stop failed: ${describeError(error)}');
    }
    _phase = 'disconnected';
    _message = '';
    _resetLiveState();
    notifyListeners();
  }

  void _resetLiveState() {
    _queries = 0;
    _blocked = 0;
    _cacheHits = 0;
    _cacheSamples = 0;
    _avgCachedLatencyUs = 0;
    _lastSeq = 0;
    _events.clear();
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
        debugPrint('DNS native stop probe failed: ${describeError(error)}');
      }
      await Future<void>.delayed(const Duration(milliseconds: 80));
    }
  }

  Future<void> selectResolver(String id) async {
    if (_settings.resolverId == id) {
      return;
    }
    final next = DnsSettings(resolverId: id, blockMode: _settings.blockMode);
    _settings = next;
    notifyListeners();
    try {
      _settings = await rust.dnsSaveSettings(settings: next);
    } catch (error) {
      debugPrint('DNS resolver save failed: ${describeError(error)}');
    }
    notifyListeners();
  }

  Future<void> setBlockMode(String mode) async {
    if (_settings.blockMode == mode) {
      return;
    }
    final next = DnsSettings(resolverId: _settings.resolverId, blockMode: mode);
    _settings = next;
    notifyListeners();
    try {
      _settings = await rust.dnsSaveSettings(settings: next);
    } catch (error) {
      debugPrint('DNS block mode save failed: ${describeError(error)}');
    }
    notifyListeners();
  }

  Future<void> applyResolver(String id) async {
    await selectResolver(id);
    if (isConnected || isBusy) {
      await connect();
    }
  }

  Future<void> applyOverride(String domain, bool allow) async {
    final normalized = domain.trim().toLowerCase();
    if (normalized.isEmpty) {
      return;
    }
    try {
      _overrides = allow
          ? await rust.dnsSetOverride(domain: normalized, allow: true)
          : await rust.dnsSetOverride(domain: normalized, allow: false);
      if (isConnected) {
        if (_isWindowsPlatform) {
          await rust.windowsDnsApplyOverride(
            domain: normalized,
            allow: allow,
          );
        } else {
          await _bridge.applyDnsOverride(normalized, allow);
        }
      }
      notifyListeners();
    } catch (error) {
      _message = describeError(error);
      notifyListeners();
    }
  }

  Future<void> clearOverride(String domain) async {
    try {
      _overrides = await rust.dnsRemoveOverride(domain: domain);
      if (isConnected) {
        if (_isWindowsPlatform) {
          await rust.windowsDnsApplyOverride(domain: domain, allow: false);
        } else {
          await _bridge.removeDnsOverride(domain);
        }
      }
      notifyListeners();
    } catch (error) {
      _message = describeError(error);
      notifyListeners();
    }
  }

  String? overrideFor(String domain) {
    final normalized = domain.trim().toLowerCase();
    for (final entry in _overrides) {
      if (entry.domain == normalized) {
        return entry.action;
      }
    }
    return null;
  }

  Future<void> openNetworkSettings() async {
    if (_isWindowsPlatform) {
      return;
    }
    await _bridge.openWirelessSettings();
  }

  void setScreenActive(bool active) {
    if (_isWindowsPlatform) {
      unawaited(
        rust.windowsDnsSetScreen(screenOn: active).catchError((_) => false),
      );
    }
  }

  Future<void> race() async {
    if (_raceRunning || _presets.isEmpty) {
      return;
    }
    _raceRunning = true;
    notifyListeners();
    try {
      _raceResults = await rust.dnsRace(
        options: DnsRaceOptions(
          presetIds: _presets
              .map((preset) => preset.id)
              .toList(growable: false),
          directResolver: null,
          samples: 5,
        ),
      );
    } catch (error) {
      _message = describeError(error);
    } finally {
      _raceRunning = false;
      notifyListeners();
    }
  }

  void acquireTelemetry(Object owner) {
    if (!_telemetryOwners.add(owner)) {
      return;
    }
    if (_telemetryOwners.length == 1 && isConnected && !_serviceSubscribed) {
      _pushTelemetry(true);
    }
  }

  void releaseTelemetry(Object owner) {
    if (!_telemetryOwners.remove(owner)) {
      return;
    }
    if (_telemetryOwners.isEmpty && _serviceSubscribed) {
      _pushTelemetry(false);
    }
  }

  void _pushTelemetry(bool active) {
    _serviceSubscribed = active;
    if (_isWindowsPlatform) {
      if (active) {
        _startWindowsPoll();
      } else {
        _stopWindowsPoll();
      }
      return;
    }
    unawaited(_bridge.setTelemetry(active).catchError((_) {}));
  }

  Future<void> _connectWindows() async {
    _phase = 'connecting';
    _message = 'Starting the loopback DNS shield…';
    _errorCode = '';
    notifyListeners();
    try {
      final status = await rust.windowsDnsConnect(
        options: DnsConnectOptions(
          resolverId: _settings.resolverId,
          blockMode: _settings.blockMode,
          blockedPackages: const <String>[],
        ),
      );
      _applyWindowsStatus(status);
      if (_telemetryOwners.isNotEmpty) {
        _startWindowsPoll();
      }
    } catch (error) {
      _phase = 'error';
      _message = describeError(error);
      _errorCode = 'dns_connect_failed';
    }
    notifyListeners();
  }

  void _applyWindowsStatus(DnsRuntimeStatus status) {
    _phase = status.phase;
    _message = status.message;
    _errorCode = status.errorCode ?? '';
    _resolver = status.resolverLabel.isNotEmpty
        ? status.resolverLabel
        : resolverLabel(_settings.resolverId);
    _transport = status.transport;
    _queries = status.queries;
    _blocked = status.blocked;
    _cacheHits = status.cacheHits;
    _cacheSamples = status.cacheSamples;
    _avgCachedLatencyUs = status.avgCachedLatencyUs;
    _gamingEnabled = status.gamingEnabled;
    _gamingResolver = status.gamingResolver;
    _gamingJitterMs = status.gamingJitterMs;
    _gamingPrewarmed = status.gamingPrewarmed;
    _gamingCacheHitUs = status.gamingCacheHitUs;
    _gamingWifiOptimized = status.wifiOptimized;
    _gamingWifiAdapter = status.wifiAdapter ?? '';
    _gamingEthernetDirect = status.ethernetDirect;
    _gamingWlanMessage = status.wlanMessage ?? '';
    _privateDnsActive = false;
    _captivePortal = false;
    _libboxLoaded = false;
    _vpnEngineActive = false;
    if (status.phase == 'connected' &&
        _telemetryOwners.isNotEmpty &&
        !_serviceSubscribed) {
      _pushTelemetry(true);
    }
    if (status.phase != 'connected') {
      _serviceSubscribed = false;
      _stopWindowsPoll();
    }
  }

  void _startWindowsPoll() {
    if (_windowsPoll != null) {
      return;
    }
    _serviceSubscribed = true;
    _windowsPoll = Timer.periodic(const Duration(milliseconds: 900), (_) {
      unawaited(_pollWindows());
    });
  }

  void _stopWindowsPoll() {
    _windowsPoll?.cancel();
    _windowsPoll = null;
  }

  Future<void> _pollWindows() async {
    try {
      final live = await rust.windowsDnsLive(sinceSeq: _lastSeq, limit: 200);
      var added = false;
      for (final event in live.events) {
        if (event.seq <= _lastSeq) {
          continue;
        }
        _lastSeq = event.seq;
        _events.add(
          DnsQueryEntry(
            seq: event.seq,
            domain: event.domain,
            qtype: event.qtype,
            decision: event.decision,
            latencyUs: event.latencyUs,
            protocol: event.protocol,
            upstreamName: event.upstreamName,
            timestampMs: event.timestampMs,
          ),
        );
        added = true;
      }
      if (added && _events.length > 500) {
        _events.removeRange(0, _events.length - 500);
      }
      _applyWindowsStatus(await rust.windowsDnsStatus());
      notifyListeners();
    } catch (error) {
      debugPrint('DNS live polling failed: ${describeError(error)}');
    }
  }

  void _onEvent(Map<String, dynamic> event) {
    if (event['kind'] != 'state') {
      return;
    }
    final state = event['state'] as Map<String, dynamic>?;
    if (state == null) {
      return;
    }
    _applyState(state);
    if (state['engine'] == 'dns') {
      final rawEvents = event['events'];
      if (rawEvents is List) {
        var added = false;
        for (final raw in rawEvents) {
          final map = raw as Map<String, dynamic>;
          final seq = _int(map['seq']);
          if (seq <= _lastSeq) {
            continue;
          }
          _lastSeq = seq;
          _events.add(
            DnsQueryEntry(
              seq: seq,
              domain: (map['domain'] as String?) ?? '',
              qtype: (map['qtype'] as String?) ?? '',
              decision: (map['decision'] as String?) ?? '',
              latencyUs: _int(map['latency_us']),
              protocol: (map['protocol'] as String?) ?? '',
              upstreamName: (map['upstream_name'] as String?) ?? '',
              timestampMs: _int(map['timestamp_ms']),
            ),
          );
          added = true;
        }
        if (added) {
          if (_events.length > 500) {
            _events.removeRange(0, _events.length - 500);
          }
        }
      }
    }
    notifyListeners();
  }

  void _applyState(Map<String, dynamic> state) {
    final phase = (state['phase'] as String?) ?? 'disconnected';
    final engine = (state['engine'] as String?) ?? 'vpn';
    if (engine != 'dns') {
      _vpnEngineActive = phase == 'connected';
      if (_pendingConnect) {
        _phase = 'reconnecting';
      } else {
        _phase = 'disconnected';
        _transport = '';
        _resolver = '';
        _stopConnectPoll();
      }
      return;
    }
    _vpnEngineActive = false;
    if (phase == 'connected' || phase == 'error') {
      _pendingConnect = false;
    }
    _connectTimeout?.cancel();
    if (phase != 'connecting' && phase != 'reconnecting' && phase != 'pausing') {
      _stopConnectPoll();
    }
    if (phase == 'connecting' || phase == 'reconnecting') {
      if (_phase == 'disconnected' || _phase == 'error') {
        _events.clear();
        _lastSeq = 0;
      }
    }
    if (phase != 'connected') {
      _serviceSubscribed = false;
    }
    _phase = phase;
    _message = (state['message'] as String?) ?? '';
    _errorCode = (state['errorCode'] as String?) ?? '';
    _resolver = (state['resolver'] as String?) ?? _resolver;
    _transport = (state['dnsTransport'] as String?) ?? _transport;
    _queries = _int(state['queries']);
    _blocked = _int(state['blocked']);
    _cacheHits = _int(state['cacheHits']);
    _cacheSamples = _int(state['cacheSamples']);
    _avgCachedLatencyUs = _int(state['avgCachedLatencyUs']);
    _filterRules = _int(state['filterRules']);
    _filterBytes = _int(state['filterBytes']);
    _filterLoadMs = _int(state['filterLoadMs']);
    _gamingEnabled = state['gamingEnabled'] == true;
    _gamingResolver = (state['gamingResolver'] as String?) ?? _gamingResolver;
    _gamingJitterMs =
        (state['gamingJitterMs'] as num?)?.toDouble() ?? _gamingJitterMs;
    _gamingPrewarmed = _int(state['gamingPrewarmed']);
    _gamingCacheHitUs = _int(state['gamingCacheHitUs']);
    if (_gamingEnabled) {
      _gamingPending = false;
      _gamingPendingTimer?.cancel();
    }
    _gamingWifiOptimized = state['gamingWifiOptimized'] == true;
    _gamingWifiAdapter = (state['gamingWifiAdapter'] as String?) ?? '';
    _gamingEthernetDirect = state['gamingEthernetDirect'] == true;
    _gamingWlanMessage = (state['gamingWlanMessage'] as String?) ?? '';
    _privateDnsActive = state['privateDnsActive'] == true;
    _privateDnsName = (state['privateDnsName'] as String?) ?? '';
    _captivePortal = state['captivePortal'] == true;
    _libboxLoaded = state['libboxLoaded'] == true;
    if (phase == 'connected' &&
        _telemetryOwners.isNotEmpty &&
        !_serviceSubscribed) {
      _pushTelemetry(true);
    }
  }

  int _int(Object? value) {
    if (value is int) {
      return value;
    }
    if (value is num) {
      return value.toInt();
    }
    return int.tryParse('$value') ?? 0;
  }

  @override
  void dispose() {
    _connectTimeout?.cancel();
    _stopConnectPoll();
    _gamingPendingTimer?.cancel();
    _filterPoll?.cancel();
    _stopWindowsPoll();
    unawaited(_subscription?.cancel());
    if (_telemetryOwners.isNotEmpty && !_isWindowsPlatform) {
      unawaited(_bridge.setTelemetry(false).catchError((_) {}));
    }
    super.dispose();
  }
}
