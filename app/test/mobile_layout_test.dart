import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:cupertino_ui/cupertino_ui.dart'
    show GlobalCupertinoLocalizations;
import 'package:flutter_localizations/flutter_localizations.dart'
    hide GlobalMaterialLocalizations, GlobalCupertinoLocalizations;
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
import 'package:vesper/core/windows_controller.dart';
import 'package:vesper/core/update/update_client.dart';
import 'package:vesper/core/update/update_gate_controller.dart';
import 'package:vesper/core/update/update_store.dart';
import 'package:vesper/features/shell/app_shell.dart';
import 'package:vesper/features/config/customize_screen.dart';
import 'package:vesper/features/config/settings_screen.dart';
import 'package:vesper/features/connect/dns_query_feed_screen.dart';
import 'package:vesper/features/home/home_screen.dart';
import 'package:vesper/features/locations/private_vault_view.dart';
import 'package:vesper/features/locations/location_search.dart';
import 'package:vesper/features/locations/locations_screen.dart';
import 'package:vesper/l10n/app_locale.dart';
import 'package:vesper/src/rust/manifest.dart';
import 'package:vesper/src/rust/models.dart';
import 'package:vesper/src/rust/warp.dart';
import 'package:vesper/theme/app_colors.dart';
import 'package:vesper/theme/app_theme.dart';
import 'package:vesper/widgets/country_flag_badge.dart';

class FakeTunnel extends TunnelController {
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

Preferences preferences({
  String mode = 'warp_fast_shield',
  String selectedNodeId = '',
}) => Preferences(
  adBlockDns: true,
  autoStealth: true,
  killSwitch: false,
  splitTunneling: false,
  tunnelMode: mode,
  transportMode: 'tun',
  manifestUrl: '',
  selectedNodeId: selectedNodeId,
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

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const sizes = <(double, double)>[(360, 800), (412, 915)];

  tearDown(() {
    AppColors.setLight(false);
    AppLocale.set('en');
  });

  Future<void> pump(
    WidgetTester tester,
    Widget child, {
    required (double, double) size,
    required bool light,
    String mode = 'warp_fast_shield',
    bool dari = false,
    bool settle = true,
  }) async {
    AppLocale.set(dari ? 'fa_AF' : 'en');
    AppColors.setLight(light);
    tester.view.devicePixelRatio = 3;
    tester.view.physicalSize = Size(size.$1 * 3, size.$2 * 3);
    addTearDown(tester.view.reset);
    final prefs = PreferencesController(
      preferences(mode: mode),
      defaultManifestUrl: '',
    );
    final lifecycle = AppLifecycleManager();
    addTearDown(lifecycle.dispose);
    final directory = DirectoryController(preferences: prefs);
    final tunnel = FakeTunnel();
    final dns = DnsShieldController();
    final fastest = FastestController(
      directory: directory,
      preferences: prefs,
      tunnel: tunnel,
      dns: dns,
    );
    await tester.pumpWidget(
      MultiProvider(
        providers: [
          ChangeNotifierProvider<PreferencesController>.value(value: prefs),
          ChangeNotifierProvider<DirectoryController>.value(value: directory),
          ChangeNotifierProvider<TunnelController>.value(value: tunnel),
          ChangeNotifierProvider<PrivateVaultController>.value(
            value: PrivateVaultController(),
          ),
          ChangeNotifierProvider<DnsShieldController>.value(value: dns),
          ChangeNotifierProvider<FastestController>.value(value: fastest),
          ChangeNotifierProvider<ThemeController>.value(
            value: ThemeController(),
          ),
          ChangeNotifierProvider<AppLifecycleManager>.value(value: lifecycle),
          ChangeNotifierProvider<WindowsController>.value(
            value: WindowsController(),
          ),
          ChangeNotifierProvider<FirewallController>.value(
            value: FirewallController(),
          ),
        ],
        child: MaterialApp(
          theme: buildAppTheme(),
          locale: dari ? const Locale('fa', 'AF') : const Locale('en'),
          supportedLocales: const [
            Locale('en'),
            Locale('fa', 'AF'),
            Locale('fa'),
          ],
          localizationsDelegates: const [
            GlobalMaterialLocalizations.delegate,
            GlobalCupertinoLocalizations.delegate,
            GlobalWidgetsLocalizations.delegate,
          ],
          home: Scaffold(body: child),
        ),
      ),
    );
    if (settle) {
      await tester.pumpAndSettle();
    } else {
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 50));
    }
  }

  for (final light in [false, true]) {
    for (final size in sizes) {
      testWidgets(
        'Home VPN ${light ? 'light' : 'dark'} ${size.$1.toInt()}×${size.$2.toInt()}',
        (tester) async {
          await pump(
            tester,
            HomeScreen(
              active: true,
              onOpenLocations: () {},
              onOpenCustomize: (_) {},
            ),
            size: size,
            light: light,
          );
          expect(tester.takeException(), isNull);
          expect(find.text('VESPER'), findsOneWidget);
          expect(find.text('Off'), findsWidgets);
          expect(find.text('IDLE'), findsNothing);
          expect(find.byKey(const Key('supportButton')), findsOneWidget);
          expect(find.byKey(const Key('connectHubButton')), findsOneWidget);
        },
      );
      testWidgets(
        'Home fastest ${light ? 'light' : 'dark'} ${size.$1.toInt()}×${size.$2.toInt()}',
        (tester) async {
          await pump(
            tester,
            HomeScreen(
              active: true,
              onOpenLocations: () {},
              onOpenCustomize: (_) {},
            ),
            size: size,
            light: light,
            mode: 'fastest',
          );
          expect(tester.takeException(), isNull);
          expect(find.text('Fastest'), findsOneWidget);
          expect(find.text('Adaptive Hyper-Race'), findsWidgets);
        },
      );
      testWidgets(
        'Home DNS ${light ? 'light' : 'dark'} ${size.$1.toInt()}×${size.$2.toInt()}',
        (tester) async {
          await pump(
            tester,
            HomeScreen(
              active: true,
              onOpenLocations: () {},
              onOpenCustomize: (_) {},
            ),
            size: size,
            light: light,
          );
          await tester.tap(find.text('DNS').first);
          await tester.pumpAndSettle();
          expect(tester.takeException(), isNull);
          expect(find.text('BLOCKED'), findsOneWidget);
          expect(find.text('Gaming'), findsOneWidget);
        },
      );
    }
  }

  for (final size in sizes) {
    testWidgets(
      'Locations has no overflow at ${size.$1.toInt()}×${size.$2.toInt()}',
      (tester) async {
        await pump(
          tester,
          LocationsScreen(
            active: true,
            onOpenSettings: () {},
            onOpenConnect: () {},
          ),
          size: size,
          light: false,
        );
        expect(tester.takeException(), isNull);
        expect(find.text('Locations'), findsOneWidget);
      },
    );
    testWidgets(
      'Customize VPN and DNS have no overflow at ${size.$1.toInt()}×${size.$2.toInt()}',
      (tester) async {
        await pump(
          tester,
          const CustomizeScreen(initialMode: 'vpn'),
          size: size,
          light: false,
        );
        expect(tester.takeException(), isNull);
        expect(find.text('ROUTING'), findsOneWidget);
        await tester.tap(find.text('DNS').first);
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(find.text('PROTECTION FILTERS'), findsOneWidget);
      },
    );
    testWidgets(
      'Settings has no overflow at ${size.$1.toInt()}×${size.$2.toInt()}',
      (tester) async {
        await pump(tester, const SettingsScreen(), size: size, light: false);
        expect(tester.takeException(), isNull);
        expect(find.text('APPEARANCE'), findsOneWidget);
      },
    );
  }

  testWidgets('strict monochrome liquid-glass palette in both themes', (
    tester,
  ) async {
    for (final light in [false, true]) {
      AppColors.setLight(light);
      for (final color in AppColors.corePalette) {
        final r = (color.r * 255).round();
        final g = (color.g * 255).round();
        final b = (color.b * 255).round();
        expect(
          (r - g).abs() <= 12 && (g - b).abs() <= 12,
          isTrue,
          reason: 'palette color $color is not monochrome',
        );
      }
      if (!light) {
        expect(AppColors.canvas, const Color(0xFF030305));
        expect(AppColors.ink, const Color(0xFFFFFFFF));
        expect((AppColors.textSecondary.a * 255).round(), 0x9E);
        expect(AppColors.accent, const Color(0xFFFFFFFF));
      } else {
        expect(AppColors.accent, const Color(0xFF000000));
      }
    }
  });

  test('no chromatic colors exist in app/lib', () {
    final banned = RegExp(
      r'(?<![A-Za-z_])Colors\.(red|pink|purple|deepPurple|indigo|cyan|teal|green|lime|amber|orange|deepOrange|brown)',
    );
    final hex = RegExp(r'0x([0-9A-Fa-f]{6,8})');
    final files = Directory('lib')
        .listSync(recursive: true)
        .whereType<File>()
        .where((file) => file.path.endsWith('.dart'));
    for (final file in files) {
      final source = file.readAsStringSync();
      expect(
        RegExp(r'[\u{1F1E6}-\u{1F1FF}]', unicode: true).hasMatch(source),
        isFalse,
        reason: '${file.path} contains a raw flag emoji',
      );
      expect(
        banned.hasMatch(source),
        isFalse,
        reason: '${file.path} uses a chromatic Material color',
      );
      if (file.path.endsWith('country_flag_badge.dart')) {
        continue;
      }
      for (final match in hex.allMatches(source)) {
        final value = match.group(1)!;
        final rgb = value.length == 8 ? value.substring(2) : value;
        final r = rgb.substring(0, 2);
        final g = rgb.substring(2, 4);
        final b = rgb.substring(4, 6);
        final rv = int.parse(r, radix: 16);
        final gv = int.parse(g, radix: 16);
        final bv = int.parse(b, radix: 16);
        expect(
          (rv - gv).abs() <= 12 && (gv - bv).abs() <= 12,
          isTrue,
          reason: '${file.path} has non-monochrome 0x$value',
        );
      }
    }
  });

  test('android APK variants share one scaled versionCode', () {
    final gradle = File('android/app/build.gradle.kts').readAsStringSync();
    expect(
      gradle.contains('versionCode = flutter.versionCode * 10000'),
      isTrue,
      reason: 'versionCode must scale past legacy per-ABI split codes',
    );
    final props = File('android/gradle.properties').readAsStringSync();
    expect(
      props.contains('force-version-code-ignoring-abi=true'),
      isTrue,
      reason: 'universal and split APKs must share the same versionCode',
    );
  });

  test('country flags cover the catalog without purple hues', () {
    final manifest = jsonDecode(
      File('assets/directory/manifest.json').readAsStringSync(),
    ) as Map<String, dynamic>;
    final codes = <String>{
      for (final location in manifest['locations'] as List<dynamic>)
        (location as Map<String, dynamic>)['country_code'] as String,
    };
    for (final code in codes) {
      expect(
        CountryFlagBadge.supportedCountryCodes.contains(code),
        isTrue,
        reason: 'missing vector flag for $code',
      );
    }
    for (final color in CountryFlagBadge.flagPalette) {
      final hsl = HSLColor.fromColor(color);
      if (hsl.saturation < 0.2) {
        continue;
      }
      expect(
        hsl.hue >= 250 && hsl.hue <= 330,
        isFalse,
        reason: 'purple/violet hue in flag palette: $color',
      );
    }
  });

  testWidgets('country flag medallions render without errors', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: Wrap(
            children: [
              for (final code in CountryFlagBadge.supportedCountryCodes)
                CountryFlagBadge(countryCode: code, size: 34),
              const CountryFlagBadge(countryCode: 'ZZ', size: 34),
            ],
          ),
        ),
      ),
    );
    await tester.pump();
    expect(tester.takeException(), isNull);
    expect(
      find.byType(CountryFlagBadge),
      findsNWidgets(CountryFlagBadge.supportedCountryCodes.length + 1),
    );
  });

  test('latency refresh streams results and cancels cleanly', () async {
    final prefs = PreferencesController(
      preferences(mode: 'global_location'),
      defaultManifestUrl: '',
    );
    var calls = 0;
    final nodes = List<EndpointNode>.generate(
      8,
      (index) => makeNode('n$index'),
    );
    final location = LocationBucket(
      countryCode: 'FR',
      countryName: 'France',
      city: 'Paris',
      tier: LocationTier.tier1,
      nodes: nodes,
    );
    final controller = DirectoryController(
      preferences: prefs,
      pingBatch: (batch) async {
        calls++;
        await Future<void>.delayed(const Duration(milliseconds: 4));
        return [
          for (final node in batch)
            PingResult(
              nodeId: node.id,
              ok: true,
              method: 'tcp_connect',
              latencyMs: 40 + int.parse(node.id.substring(1)),
              jitterMs: 4,
              samples: 3,
            ),
        ];
      },
    );
    final sweep = controller.refreshLatencies([location]);
    expect(controller.latencyRefreshing, isTrue);
    await sweep;
    expect(controller.latencyRefreshing, isFalse);
    expect(controller.lastLatencyRefresh, isNotNull);
    expect(calls, nodes.length);
    expect(controller.pingFor('n7')?.latencyMs, 47);

    final hang = Completer<List<PingResult>>();
    final cancelled = DirectoryController(
      preferences: prefs,
      pingBatch: (_) => hang.future,
    );
    final pending = cancelled.refreshLatencies([location]);
    await Future<void>.delayed(Duration.zero);
    expect(cancelled.latencyRefreshing, isTrue);
    cancelled.cancelLatencyRefresh();
    expect(cancelled.latencyRefreshing, isFalse);
    hang.complete(const []);
    await pending;
    expect(cancelled.pingFor('n0'), isNull);
  });

  test('connectionPool balances runtime latency, country diversity, and quarantine tail', () async {
    EndpointNode node(
      String id, {
      required String countryCode,
      required String countryName,
      required String city,
      double quality = 0.8,
      int latencyMs = 120,
    }) => EndpointNode(
      id: id,
      host: 'edge.example.com',
      port: 443,
      protocol: ProtocolKind.shadowsocks,
      displayName: '$countryName · $city · $id',
      credentialHash:
          'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
      latencyMs: latencyMs,
      ciLatencyMs: latencyMs,
      medianRttMs: latencyMs,
      jitterMs: 5,
      uptimeRatio: 0.99,
      packetStability: 0.99,
      qualityScore: quality,
      throughputKbps: 1000,
      stealthCapable: false,
      exitIp: '203.0.113.7',
      transport: 'tcp',
      asnGroup: 'as-test',
      tspuThrottledAsn: false,
      verifiedAt: 1_900_000_000,
      config: const NodeConfig(alpn: []),
    );

    final prefs = PreferencesController(
      preferences(mode: 'global_location', selectedNodeId: 'fr-paris-1'),
      defaultManifestUrl: '',
    );
    final controller = DirectoryController(preferences: prefs);
    final locations = <LocationBucket>[
      LocationBucket(
        countryCode: 'FR',
        countryName: 'France',
        city: 'Paris',
        tier: LocationTier.tier1,
        nodes: [
          node(
            'fr-paris-1',
            countryCode: 'FR',
            countryName: 'France',
            city: 'Paris',
            quality: 0.95,
          ),
          node(
            'fr-paris-2',
            countryCode: 'FR',
            countryName: 'France',
            city: 'Paris',
            quality: 0.90,
          ),
          node(
            'fr-paris-3',
            countryCode: 'FR',
            countryName: 'France',
            city: 'Paris',
            quality: 0.88,
          ),
        ],
      ),
      LocationBucket(
        countryCode: 'FR',
        countryName: 'France',
        city: 'Marseille',
        tier: LocationTier.tier1,
        nodes: [
          node(
            'fr-mrs-1',
            countryCode: 'FR',
            countryName: 'France',
            city: 'Marseille',
            quality: 0.85,
          ),
        ],
      ),
      LocationBucket(
        countryCode: 'DE',
        countryName: 'Germany',
        city: 'Frankfurt',
        tier: LocationTier.tier1,
        nodes: [
          node(
            'de-fra-1',
            countryCode: 'DE',
            countryName: 'Germany',
            city: 'Frankfurt',
            quality: 0.92,
          ),
          node(
            'de-fra-2',
            countryCode: 'DE',
            countryName: 'Germany',
            city: 'Frankfurt',
            quality: 0.70,
          ),
        ],
      ),
      LocationBucket(
        countryCode: 'NL',
        countryName: 'Netherlands',
        city: 'Amsterdam',
        tier: LocationTier.tier1,
        nodes: [
          node(
            'nl-ams-1',
            countryCode: 'NL',
            countryName: 'Netherlands',
            city: 'Amsterdam',
            quality: 0.91,
          ),
          node(
            'nl-ams-q',
            countryCode: 'NL',
            countryName: 'Netherlands',
            city: 'Amsterdam',
            quality: 0.99,
          ),
        ],
      ),
      LocationBucket(
        countryCode: 'JP',
        countryName: 'Japan',
        city: 'Tokyo',
        tier: LocationTier.tier1,
        nodes: [
          node(
            'jp-tyo-1',
            countryCode: 'JP',
            countryName: 'Japan',
            city: 'Tokyo',
            quality: 0.60,
          ),
        ],
      ),
      LocationBucket(
        countryCode: 'US',
        countryName: 'United States',
        city: 'New York',
        tier: LocationTier.tier1,
        nodes: [
          node(
            'us-nyc-1',
            countryCode: 'US',
            countryName: 'United States',
            city: 'New York',
            quality: 0.89,
          ),
        ],
      ),
    ];

    controller.seedForTest(
      Manifest(
        schemaVersion: 1,
        generatedAt: 1_900_000_000,
        expiresAt: 1_900_600_000,
        keyId: 'test',
        totalLocations: locations.length,
        totalNodes: 10,
        locations: locations,
      ),
      quarantined: const {'nl-ams-q'},
      pings: const {
        'jp-tyo-1': PingResult(
          nodeId: 'jp-tyo-1',
          ok: true,
          method: 'tcp_connect',
          latencyMs: 18,
          jitterMs: 2,
          samples: 3,
        ),
        'de-fra-1': PingResult(
          nodeId: 'de-fra-1',
          ok: true,
          method: 'tcp_connect',
          latencyMs: 32,
          jitterMs: 3,
          samples: 3,
        ),
      },
    );

    final diversified = controller
        .connectionPool(limit: 8)
        .map((item) => item.id)
        .toList();
    expect(diversified, [
      'fr-paris-1',
      'fr-paris-2',
      'fr-mrs-1',
      'jp-tyo-1',
      'de-fra-1',
      'nl-ams-1',
      'us-nyc-1',
      'fr-paris-3',
    ]);

    final withTail = controller
        .connectionPool(limit: 12)
        .map((item) => item.id)
        .toList();
    expect(withTail.length, 10);
    expect(withTail.last, 'nl-ams-q');
  });

  const englishAllowlist = <String>{
    'vesper',
    'vpn',
    'dns',
    'warp',
    'ip',
    'mtu',
    'quic',
    'qr',
    'url',
    'sha-256',
    'tun',
    'doq',
    'doh',
    'dot',
    'udp',
    'tcp',
    'vless',
    'reality',
    'hysteria',
    'hysteria2',
    'tuic',
    'wireguard',
    'shadowsocks',
    'trojan',
    'nxdomain',
    'cloudflare',
    'adguard',
    'control',
    'd',
    'quad9',
    'dns4eu',
    'hagezi',
    'english',
    'ms',
    'µs',
    'kb',
    'mb',
    'gb',
    'b',
    'kb/s',
    'mb/s',
    'gb/s',
    'mbps',
  };

  void expectNoEnglishLeaks(WidgetTester tester) {
    final latin = RegExp(r'[A-Za-zµ][A-Za-z0-9µ.+#/-]*');
    final technical = RegExp(
      r'(https?://\S+|[\w.-]+\.(?:[a-z]{2,}|json|conf)\b|(?:\d{1,3}\.){3}\d{1,3}\S*|[\w.-]+:\d+)',
      caseSensitive: false,
    );
    final offenders = <String>{};
    for (final widget in tester.widgetList<Text>(
      find.byType(Text, skipOffstage: false),
    )) {
      final data = widget.data;
      if (data == null || data.trim().isEmpty) {
        continue;
      }
      final cleaned = data.replaceAll(technical, ' ');
      for (final match in latin.allMatches(cleaned)) {
        final token = match.group(0)!;
        if (RegExp(r'\d').hasMatch(token)) {
          continue;
        }
        if (englishAllowlist.contains(token.toLowerCase())) {
          continue;
        }
        offenders.add(token);
      }
    }
    expect(offenders, isEmpty, reason: 'English leak in Dari UI: $offenders');
  }

  for (final size in sizes) {
    final suffix = '${size.$1.toInt()}×${size.$2.toInt()}';
    testWidgets('Dari Home VPN $suffix has zero overflow and English leaks', (
      tester,
    ) async {
      await pump(
        tester,
        HomeScreen(
          active: true,
          onOpenLocations: () {},
          onOpenCustomize: (_) {},
        ),
        size: size,
        light: false,
        dari: true,
      );
      expect(tester.takeException(), isNull);
      expect(find.text('VESPER'), findsOneWidget);
      expect(find.text('خاموش'), findsWidgets);
      expect(find.text('Off'), findsNothing);
      expect(find.byKey(const Key('supportButton')), findsOneWidget);
      expect(find.text('حمایت'), findsOneWidget);
      expect(find.byKey(const Key('connectHubButton')), findsOneWidget);
      expectNoEnglishLeaks(tester);
    });
    testWidgets('Dari Home DNS $suffix has zero overflow and English leaks', (
      tester,
    ) async {
      await pump(
        tester,
        HomeScreen(
          active: true,
          onOpenLocations: () {},
          onOpenCustomize: (_) {},
        ),
        size: size,
        light: false,
        dari: true,
      );
      await tester.tap(find.text('DNS').first);
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(find.text('مسدود'), findsOneWidget);
      expect(find.text('بازی'), findsOneWidget);
      expectNoEnglishLeaks(tester);
    });
    testWidgets('Dari Locations $suffix has zero overflow and English leaks', (
      tester,
    ) async {
      await pump(
        tester,
        LocationsScreen(
          active: true,
          onOpenSettings: () {},
          onOpenConnect: () {},
        ),
        size: size,
        light: false,
        dari: true,
      );
      expect(tester.takeException(), isNull);
      expect(find.text('موقعیت‌ها'), findsWidgets);
      expectNoEnglishLeaks(tester);
    });
    testWidgets('Dari Customize $suffix has zero overflow and English leaks', (
      tester,
    ) async {
      await pump(
        tester,
        const CustomizeScreen(initialMode: 'vpn'),
        size: size,
        light: false,
        dari: true,
      );
      expect(tester.takeException(), isNull);
      expect(find.text('مسیریابی'), findsOneWidget);
      await tester.tap(find.text('DNS').first);
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(find.text('فیلترهای محافظتی'), findsOneWidget);
      expectNoEnglishLeaks(tester);
    });
    testWidgets('Dari Settings $suffix has zero overflow and English leaks', (
      tester,
    ) async {
      await pump(
        tester,
        const SettingsScreen(),
        size: size,
        light: false,
        dari: true,
      );
      expect(tester.takeException(), isNull);
      expect(find.text('ظاهر'), findsOneWidget);
      expect(find.text('زبان'), findsNothing);
      expect(find.text('دری (افغانستان)'), findsNothing);
      expectNoEnglishLeaks(tester);
    });
    testWidgets('Dari Private Vault $suffix has zero overflow and leaks', (
      tester,
    ) async {
      await pump(
        tester,
        PrivateVaultView(onOpenConnect: () {}, onBackToPublic: () {}),
        size: size,
        light: false,
        dari: true,
      );
      expect(tester.takeException(), isNull);
      expect(find.text('سرورهای شخصی'), findsWidgets);
      expect(find.text('هنوز سرور شخصی نیست'), findsOneWidget);
      expectNoEnglishLeaks(tester);
    });
    testWidgets('Dari Query Feed $suffix has zero overflow and leaks', (
      tester,
    ) async {
      await pump(
        tester,
        const DnsQueryFeedScreen(),
        size: size,
        light: false,
        dari: true,
        settle: false,
      );
      expect(tester.takeException(), isNull);
      expect(find.text('پرسش‌های زنده'), findsOneWidget);
      expect(find.text('سپر DNS فعال نیست'), findsOneWidget);
      expectNoEnglishLeaks(tester);
    });
  }

  testWidgets('fa_AF locale flips directionality and English restores', (
    tester,
  ) async {
    await pump(
      tester,
      HomeScreen(active: true, onOpenLocations: () {}, onOpenCustomize: (_) {}),
      size: sizes.first,
      light: false,
      dari: true,
    );
    expect(
      Directionality.of(tester.element(find.byType(HomeScreen))),
      TextDirection.rtl,
    );
    await pump(
      tester,
      HomeScreen(active: true, onOpenLocations: () {}, onOpenCustomize: (_) {}),
      size: sizes.first,
      light: false,
    );
    expect(
      Directionality.of(tester.element(find.byType(HomeScreen))),
      TextDirection.ltr,
    );
  });

  test('Dari search matches Dari, English, and ISO country names', () {
    AppLocale.set('fa_AF');
    final locations = [
      bucket('FR', 'France', 'Paris'),
      bucket('DE', 'Germany', 'Frankfurt'),
      bucket('NL', 'Netherlands', 'Amsterdam'),
    ];
    expect(rankLocations(locations, 'فرانسه').first.countryCode, 'FR');
    expect(rankLocations(locations, 'آلمان').first.countryCode, 'DE');
    expect(rankLocations(locations, 'هالند').first.countryCode, 'NL');
    expect(rankLocations(locations, 'France').first.countryCode, 'FR');
    expect(rankLocations(locations, 'Germany').first.countryCode, 'DE');
    expect(rankLocations(locations, 'nl').first.countryCode, 'NL');
  });

  test('Dari isolates LTR telemetry runs inside RTL text', () {
    AppLocale.set('fa_AF');
    final line = AppLocale.isolateTelemetry('قزاقستان · آلماتی · 22 ms');
    expect(line.contains('\u206622 ms\u2069'), isTrue);
    expect(
      AppLocale.isolateTelemetry('104.28.1.1')
          .contains('\u2066104.28.1.1\u2069'),
      isTrue,
    );
    expect(
      AppLocale.isolateTelemetry('1.4 MB/s').contains('\u20661.4 MB/s\u2069'),
      isTrue,
    );
  });

  test('Dari translates provider composites and uppercase orb labels', () {
    AppLocale.set('fa_AF');
    expect(
      AppLocale.tr('AdGuard DNS · Unfiltered · DoQ'),
      'DNS AdGuard · بدون فیلتر · DoQ',
    );
    expect(AppLocale.tr('DNS ACTIVE'), 'DNS فعال');
    expect(AppLocale.tr('Quad9 · ECS Fast'), 'Quad9 · سریع');
    expect(AppLocale.tr('FRANCE'), 'فرانسه');
    expect(AppLocale.tr('UNITED STATES'), 'ایالات متحده');
    expect(AppLocale.tr('N/A'), 'ناموجود');
  });

  test('ISO search ranks United States first for us and France for fr', () {
    final locations = [
      bucket('AT', 'Austria', 'Vienna'),
      bucket('US', 'United States', 'New York'),
      bucket('FR', 'France', 'Paris'),
      bucket('US', 'United States', 'Dallas'),
    ];
    expect(rankLocations(locations, 'us').first.countryCode, 'US');
    expect(rankLocations(locations, 'fr').first.countryCode, 'FR');
    expect(
      rankLocations(locations, 'united').first.countryName,
      'United States',
    );
    expect(rankLocations(locations, 'par').first.city, 'Paris');
  });

  Future<void> pumpShell(
    WidgetTester tester, {
    required Size size,
    double topInset = 24,
    double bottomInset = 0,
    double textScale = 1.0,
    bool light = false,
  }) async {
    AppLocale.set('en');
    AppColors.setLight(light);
    tester.view.devicePixelRatio = 3;
    tester.view.physicalSize = Size(size.width * 3, size.height * 3);
    addTearDown(tester.view.reset);
    final prefs = PreferencesController(
      preferences(mode: 'fastest'),
      defaultManifestUrl: '',
    );
    final lifecycle = AppLifecycleManager();
    addTearDown(lifecycle.dispose);
    final directory = DirectoryController(preferences: prefs);
    final tunnel = FakeTunnel();
    final dns = DnsShieldController();
    final fastest = FastestController(
      directory: directory,
      preferences: prefs,
      tunnel: tunnel,
      dns: dns,
    );
    final gate = UpdateGateController(
      store: SecureUpdateStore(),
      client: IoUpdateHttpClient(),
      enabled: false,
    );
    addTearDown(gate.dispose);
    await tester.pumpWidget(
      MultiProvider(
        providers: [
          ChangeNotifierProvider<PreferencesController>.value(value: prefs),
          ChangeNotifierProvider<DirectoryController>.value(value: directory),
          ChangeNotifierProvider<TunnelController>.value(value: tunnel),
          ChangeNotifierProvider<PrivateVaultController>.value(
            value: PrivateVaultController(),
          ),
          ChangeNotifierProvider<DnsShieldController>.value(value: dns),
          ChangeNotifierProvider<FastestController>.value(value: fastest),
          ChangeNotifierProvider<ThemeController>.value(
            value: ThemeController(),
          ),
          ChangeNotifierProvider<AppLifecycleManager>.value(value: lifecycle),
          ChangeNotifierProvider<WindowsController>.value(
            value: WindowsController(),
          ),
          ChangeNotifierProvider<FirewallController>.value(
            value: FirewallController(),
          ),
          ChangeNotifierProvider<UpdateGateController>.value(value: gate),
        ],
        child: MaterialApp(
          theme: buildAppTheme(),
          supportedLocales: const [
            Locale('en'),
            Locale('fa', 'AF'),
            Locale('fa'),
          ],
          localizationsDelegates: const [
            GlobalMaterialLocalizations.delegate,
            GlobalCupertinoLocalizations.delegate,
            GlobalWidgetsLocalizations.delegate,
          ],
          builder: (context, child) {
            final mq = MediaQuery.of(context);
            final insets = EdgeInsets.only(top: topInset, bottom: bottomInset);
            return MediaQuery(
              data: mq.copyWith(
                padding: insets,
                viewPadding: insets,
                textScaler: TextScaler.linear(textScale),
              ),
              child: child!,
            );
          },
          home: const AppShell(),
        ),
      ),
    );
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 500));
  }

  const shellCases = <(String, Size, double, double, double)>[
    ('Galaxy A12 3-button nav', Size(360, 800), 24, 48, 1.0),
    ('compact 320x568 3-button nav', Size(320, 568), 24, 48, 1.0),
    ('short 360x640 3-button nav', Size(360, 640), 24, 48, 1.0),
    ('landscape 640x360', Size(640, 360), 24, 0, 1.0),
    ('small 320x480 3-button nav', Size(320, 480), 24, 48, 1.0),
    ('short 360x640 large text', Size(360, 640), 24, 48, 1.3),
    ('Galaxy A12 large text', Size(360, 800), 24, 48, 1.3),
  ];

  for (final item in shellCases) {
    testWidgets('bottom dock never overlaps content — ${item.$1}', (
      tester,
    ) async {
      final size = item.$2;
      final bottomInset = item.$4;
      await pumpShell(
        tester,
        size: size,
        topInset: item.$3,
        bottomInset: bottomInset,
        textScale: item.$5,
      );
      expect(tester.takeException(), isNull);
      final dockFinder = find.byWidgetPredicate(
        (w) => w.runtimeType.toString() == '_FloatingDock',
      );
      expect(dockFinder, findsOneWidget);
      final dock = tester.getRect(dockFinder);
      expect(
        dock.bottom,
        lessThanOrEqualTo(size.height - bottomInset + 0.5),
        reason: 'dock must stay above the system navigation bar',
      );

      final gaming = find.text('Gaming');
      expect(gaming, findsWidgets);
      await tester.ensureVisible(gaming.last);
      await tester.pump();
      expect(tester.takeException(), isNull);
      final card = tester.getRect(
        find.ancestor(of: gaming.last, matching: find.byType(InkWell)).first,
      );
      expect(
        card.bottom,
        lessThanOrEqualTo(dock.top + 0.5),
        reason: 'Home quick actions must never sit under the dock',
      );
      expect(card.top, greaterThanOrEqualTo(0));

      for (final tab in const ['Locations', 'Customize', 'Settings']) {
        final dockLabel = find.descendant(
          of: dockFinder,
          matching: find.text(tab),
        );
        expect(dockLabel, findsOneWidget);
        await tester.tap(dockLabel);
        await tester.pump(const Duration(milliseconds: 500));
        expect(tester.takeException(), isNull, reason: '$tab layout failed');
        for (final element in find.byType(Scrollable).evaluate()) {
          final rect = tester.getRect(
            find.byElementPredicate((e) => e == element),
          );
          expect(
            rect.bottom,
            lessThanOrEqualTo(dock.top + 0.5),
            reason: '$tab scrollable must end above the dock',
          );
        }
        final scrollables = find.byType(Scrollable);
        if (scrollables.evaluate().isNotEmpty) {
          await tester.drag(scrollables.first, const Offset(0, -1200));
          await tester.pump(const Duration(milliseconds: 300));
          expect(tester.takeException(), isNull);
        }
      }

      await tester.tap(
        find.descendant(of: dockFinder, matching: find.text('Home')),
      );
      await tester.pump(const Duration(milliseconds: 400));
      expect(tester.takeException(), isNull);
    });
  }
}

EndpointNode makeNode(String id) => EndpointNode(
  id: id,
  host: 'edge.example.com',
  port: 443,
  protocol: ProtocolKind.shadowsocks,
  displayName: 'France · Paris · Edge',
  credentialHash:
      'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
  latencyMs: 120,
  ciLatencyMs: 120,
  medianRttMs: 120,
  jitterMs: 8,
  uptimeRatio: 0.9,
  packetStability: 0.9,
  qualityScore: 0.8,
  throughputKbps: 0,
  stealthCapable: false,
  exitIp: '203.0.113.7',
  transport: 'tcp',
  asnGroup: 'as-test',
  tspuThrottledAsn: false,
  verifiedAt: 1_900_000_000,
  config: const NodeConfig(alpn: []),
);

LocationBucket bucket(String code, String country, String city) {
  return LocationBucket(
    countryCode: code,
    countryName: country,
    city: city,
    tier: LocationTier.tier1,
    nodes: [
      EndpointNode(
        id: '$code-$city',
        host: 'edge.example.com',
        port: 443,
        protocol: ProtocolKind.shadowsocks,
        displayName: '$country · $city · Edge',
        credentialHash:
            'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
        latencyMs: 120,
        ciLatencyMs: 120,
        medianRttMs: 120,
        jitterMs: 8,
        uptimeRatio: 0.9,
        packetStability: 0.9,
        qualityScore: 0.8,
        throughputKbps: 0,
        stealthCapable: false,
        exitIp: '203.0.113.7',
        transport: 'tcp',
        asnGroup: 'as-test',
        tspuThrottledAsn: false,
        verifiedAt: 1_900_000_000,
        config: const NodeConfig(alpn: []),
      ),
    ],
  );
}
