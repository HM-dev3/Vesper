import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import 'package:vesper/core/app_lifecycle.dart';
import 'package:vesper/core/directory_controller.dart';
import 'package:vesper/core/dns_shield_controller.dart';
import 'package:vesper/core/fastest_controller.dart';
import 'package:vesper/core/firewall_controller.dart';
import 'package:vesper/core/preferences_controller.dart';
import 'package:vesper/core/private_vault_controller.dart';
import 'package:vesper/core/theme_controller.dart';
import 'package:vesper/core/tunnel_controller.dart';
import 'package:vesper/core/update/update_client.dart';

import 'package:vesper/core/update/update_gate_controller.dart';
import 'package:vesper/core/update/update_store.dart';
import 'package:vesper/core/windows_controller.dart';
import 'package:vesper/features/config/settings_screen.dart';
import 'package:vesper/features/home/home_screen.dart';
import 'package:vesper/features/shell/app_shell.dart';
import 'package:vesper/l10n/app_locale.dart';
import 'package:vesper/src/rust/manifest.dart';
import 'package:vesper/src/rust/models.dart';
import 'package:vesper/src/rust/warp.dart';
import 'package:vesper/theme/app_colors.dart';
import 'package:vesper/theme/app_theme.dart';

class _FakeTunnel extends TunnelController {
  @override
  TunnelSnapshot get snapshot => const TunnelSnapshot.disconnected();
  @override
  TunnelStatus? get status => null;
  @override
  TunnelMetrics? get metrics => null;
  @override
  EngineSupport? get engine => const EngineSupport(
    available: true,
    binaryPath: 'libbox.aar · arm64-v8a',
    version: '1.14.4',
    sha256: '',
    hashVerified: true,
    masqueCapable: false,
    tunSupported: true,
    elevated: false,
  );
  @override
  WarpStatus? get warp => null;
  @override
  bool get isConnected => false;
  @override
  bool get isBusy => false;
  @override
  bool get telemetryActive => false;
  @override
  Future<void> initialize() async {}
  @override
  Future<void> refreshEnvironment() async {}
  @override
  Future<WarpStatus> ensureWarp() async => throw UnimplementedError();
  @override
  Future<void> connect({
    required String mode,
    required String transport,
    required List<EndpointNode> nodes,
    bool reconnect = false,
  }) async {}
  @override
  Future<void> disconnect() async {}
  @override
  Future<void> refreshStatus() async {}
  @override
  Future<void> setTelemetryActive(bool active) async {}
  @override
  Future<void> suspendForBackground() async {}
  @override
  Future<void> resumeFromForeground() async {}
  @override
  void clearError() {}
}

class _MutableTunnel extends _FakeTunnel {
  TunnelSnapshot _snapshot = const TunnelSnapshot.disconnected();
  TunnelStatus? _status;
  TunnelMetrics? _metrics;

  @override
  TunnelSnapshot get snapshot => _snapshot;
  @override
  TunnelStatus? get status => _status;
  @override
  TunnelMetrics? get metrics => _metrics;
  @override
  bool get isConnected => _snapshot.phase == TunnelPhase.connected;
  @override
  bool get isBusy => _snapshot.isBusy;

  void emit(
    TunnelSnapshot snapshot, {
    TunnelStatus? status,
    TunnelMetrics? metrics,
  }) {
    _snapshot = snapshot;
    _status = status ?? _status;
    _metrics = metrics;
    notifyListeners();
  }
}

class _SpyDirectory extends DirectoryController {
  _SpyDirectory({required super.preferences});

  final List<String> syncedLocations = <String>[];
  int quarantineRefreshes = 0;

  @override
  Future<void> syncSelectionWithLocation(String location) async {
    syncedLocations.add(location);
  }

  @override
  Future<void> refreshQuarantine() async {
    quarantineRefreshes++;
  }
}

class _FakeDns extends DnsShieldController {
  @override
  bool get isConnected => true;
  @override
  bool get isBusy => false;
  @override
  bool get isPaused => false;
  @override
  bool get gamingEnabled => true;
  @override
  String get gamingResolver => 'Google · ECS';
  @override
  double get gamingJitterMs => 47.2;
  @override
  int get gamingPrewarmed => 49;
  @override
  int get gamingCacheHitUs => 10;
  @override
  bool get gamingWifiOptimized => true;
  @override
  String get gamingWifiAdapter => 'wifi';
  @override
  bool get gamingEthernetDirect => false;
  @override
  bool get ecsRoutingEnabled => true;
  @override
  String get resolver => 'Google · ECS';
  @override
  String get transport => 'DoH';
  @override
  int get blocked => 3;
  @override
  String get avgCachedLabel => '0.01 ms';
  @override
  String get errorCode => '';
  @override
  String get phase => 'connected';
}

Preferences _preferences() => Preferences(
  adBlockDns: true,
  autoStealth: true,
  killSwitch: false,
  splitTunneling: false,
  tunnelMode: 'fastest',
  transportMode: 'tun',
  manifestUrl: '',
  selectedNodeId: '',
  selectedPrivateId: '',
  excludedPackages: const [],
  quicCompatibility: true,
  backgroundMotion: true,
  appLanguage: 'en',
  launchAtStartup: false,
  minimizeToTray: true,
  stealthMode: 'auto',
  regionalBypass: 'off',
);

class _Harness {
  _Harness({_FakeTunnel? tunnel, DirectoryController? directory})
    : prefs = PreferencesController(_preferences(), defaultManifestUrl: ''),
      lifecycle = AppLifecycleManager(),
      tunnel = tunnel ?? _FakeTunnel(),
      dns = _FakeDns(),
      theme = ThemeController(),
      vault = PrivateVaultController(),
      windows = WindowsController() {
    this.directory =
        directory ??
        DirectoryController(
          preferences: PreferencesController(
            _preferences(),
            defaultManifestUrl: '',
          ),
        );
    fastest = FastestController(
      directory: this.directory,
      preferences: prefs,
      tunnel: this.tunnel,
      dns: dns,
    );
    gate = UpdateGateController(
      store: SecureUpdateStore(),
      client: IoUpdateHttpClient(),
      enabled: false,
    );
  }

  final PreferencesController prefs;
  final AppLifecycleManager lifecycle;
  final _FakeTunnel tunnel;
  final _FakeDns dns;
  final ThemeController theme;
  final PrivateVaultController vault;
  final WindowsController windows;
  late final DirectoryController directory;
  late final FastestController fastest;
  late final UpdateGateController gate;

  Widget wrap(Widget child) {
    return MultiProvider(
      providers: [
        ChangeNotifierProvider<PreferencesController>.value(value: prefs),
        ChangeNotifierProvider<AppLifecycleManager>.value(value: lifecycle),
        ChangeNotifierProvider<TunnelController>.value(value: tunnel),
        ChangeNotifierProvider<DnsShieldController>.value(value: dns),
        ChangeNotifierProvider<FastestController>.value(value: fastest),
        ChangeNotifierProvider<DirectoryController>.value(value: directory),
        ChangeNotifierProvider<PrivateVaultController>.value(value: vault),
        ChangeNotifierProvider<ThemeController>.value(value: theme),
        ChangeNotifierProvider<WindowsController>.value(value: windows),
        ChangeNotifierProvider<FirewallController>.value(value: FirewallController()),
        ChangeNotifierProvider<UpdateGateController>.value(value: gate),
      ],
      child: child,
    );
  }

  void dispose() {
    gate.dispose();
    lifecycle.dispose();
    windows.dispose();
    theme.dispose();
  }
}

Future<void> _pumpSized(
  WidgetTester tester,
  Size size,
  Widget child, {
  bool dari = false,
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  AppLocale.set(dari ? 'fa_AF' : 'en');
  await tester.pumpWidget(
    Directionality(
      textDirection: dari ? TextDirection.rtl : TextDirection.ltr,
      child: child,
    ),
  );
  await tester.pump();
  await tester.pump(const Duration(milliseconds: 60));
}

void main() {
  tearDown(() {
    AppLocale.set('en');
    AppColors.setLight(false);
  });

  testWidgets('theme toggle never recreates AppShell or resets tab and scroll', (
    tester,
  ) async {
    final harness = _Harness();
    addTearDown(harness.dispose);
    await _pumpSized(
      tester,
      const Size(412, 915),
      harness.wrap(
        Consumer<ThemeController>(
          builder: (context, theme, _) {
            return MaterialApp(
              key: ValueKey<String>(AppLocale.code),
              theme: buildAppTheme(),
              themeAnimationDuration: const Duration(milliseconds: 220),
              home: const AppShell(),
            );
          },
        ),
      ),
    );
    await tester.tap(find.text('Settings').last);
    await tester.pumpAndSettle();
    expect(find.byType(SettingsScreen), findsOneWidget);
    final scrollable = find
        .descendant(
          of: find.byType(SettingsScreen),
          matching: find.byType(Scrollable),
        )
        .first;
    await tester.drag(scrollable, const Offset(0, -420));
    await tester.pumpAndSettle();
    final before = tester.state<ScrollableState>(scrollable).position.pixels;
    final shellState = tester.state(find.byType(AppShell));

    harness.theme.setLight(true);
    await tester.pumpAndSettle();
    harness.theme.setLight(false);
    await tester.pumpAndSettle();

    expect(identical(tester.state(find.byType(AppShell)), shellState), isTrue);
    expect(find.byType(SettingsScreen), findsOneWidget);
    expect(find.text('Welcome to Vesper'), findsNothing);
    final after = tester.state<ScrollableState>(scrollable).position.pixels;
    expect((after - before).abs() <= 0.01, isTrue);
  });

  testWidgets('connected metrics ticks do not re-sync location or quarantine', (
    tester,
  ) async {
    final tunnel = _MutableTunnel();
    final spyDir = _SpyDirectory(
      preferences: PreferencesController(_preferences(), defaultManifestUrl: ''),
    );
    final harness = _Harness(tunnel: tunnel, directory: spyDir);
    addTearDown(harness.dispose);
    await _pumpSized(
      tester,
      const Size(412, 915),
      harness.wrap(
        MaterialApp(
          theme: buildAppTheme(),
          home: const AppShell(),
        ),
      ),
    );

    const statusFi = TunnelStatus(
      phase: 'connected',
      mode: 'global_location',
      transport: 'tun',
      protocol: 'VLESS Reality',
      location: 'Finland · Helsinki',
      warp: false,
      stealth: false,
    );
    tunnel.emit(const TunnelSnapshot(phase: TunnelPhase.connected), status: statusFi);
    await tester.pump();

    for (var i = 1; i <= 5; i++) {
      tunnel.emit(
        const TunnelSnapshot(phase: TunnelPhase.connected),
        status: statusFi,
        metrics: TunnelMetrics(
          ok: true,
          downBps: i * 1024,
          upBps: i * 512,
          activeConnections: 2,
          memoryBytes: 12000000,
          uptimeSecs: i,
          warp: false,
        ),
      );
      await tester.pump();
    }
    expect(spyDir.syncedLocations, ['Finland · Helsinki']);
    await tester.pump(const Duration(seconds: 1));
    expect(spyDir.quarantineRefreshes, 1);

    const statusSe = TunnelStatus(
      phase: 'connected',
      mode: 'global_location',
      transport: 'tun',
      protocol: 'Shadowsocks',
      location: 'Sweden · Stockholm',
      warp: false,
      stealth: false,
    );
    tunnel.emit(const TunnelSnapshot(phase: TunnelPhase.connected), status: statusSe);
    await tester.pump();
    expect(spyDir.syncedLocations, ['Finland · Helsinki', 'Sweden · Stockholm']);
    await tester.pump(const Duration(seconds: 1));
    expect(spyDir.quarantineRefreshes, 2);

    tunnel.emit(const TunnelSnapshot.disconnected());
    await tester.pump();
    tunnel.emit(const TunnelSnapshot(phase: TunnelPhase.connected), status: statusSe);
    await tester.pump();
    expect(spyDir.syncedLocations, [
      'Finland · Helsinki',
      'Sweden · Stockholm',
      'Sweden · Stockholm',
    ]);
    await tester.pump(const Duration(seconds: 1));
    expect(spyDir.quarantineRefreshes, 3);
    expect(tester.takeException(), isNull);
  });

  const viewports = [
    Size(360, 800),
    Size(412, 915),
    Size(840, 600),
    Size(1020, 700),
    Size(1280, 800),
  ];

  for (final size in viewports) {
    for (final dari in [false, true]) {
      for (final withBanner in [false, true]) {
        final label =
            '${size.width.toInt()}x${size.height.toInt()} '
            '${dari ? 'Dari' : 'English'} ${withBanner ? 'banner' : 'no-banner'}';
        testWidgets('gaming rings lock to power orb center at $label', (
          tester,
        ) async {
          final harness = _Harness();
          addTearDown(harness.dispose);
          Widget home = HomeScreen(
            active: true,
            onOpenLocations: () {},
            onOpenCustomize: (_) {},
          );
          if (withBanner) {
            home = Column(
              children: [
                Container(
                  key: const Key('updateBannerStandIn'),
                  height: 64,
                  color: AppColors.surface,
                ),
                Expanded(child: home),
              ],
            );
          }
          await _pumpSized(
            tester,
            size,
            harness.wrap(
              Consumer<ThemeController>(
                builder: (context, theme, _) => MaterialApp(
                  key: ValueKey<String>(AppLocale.code),
                  theme: buildAppTheme(),
                  home: home,
                ),
              ),
            ),
            dari: dari,
          );
          await tester.pump(const Duration(milliseconds: 120));
          final orbCenter = tester.getCenter(
            find.byKey(const Key('powerOrbAnchor')),
          );
          final ringCenter = tester.getCenter(
            find.byKey(const Key('gamingAnchor')),
          );
          expect(
            (orbCenter - ringCenter).distance <= 0.5,
            isTrue,
            reason:
                'delta=${(orbCenter - ringCenter).distance} '
                'orb=$orbCenter rings=$ringCenter',
          );
          expect(tester.takeException(), isNull);
        });
      }
    }
  }
}