import 'package:flutter_localizations/flutter_localizations.dart'
    hide GlobalMaterialLocalizations, GlobalCupertinoLocalizations;
import 'package:cupertino_ui/cupertino_ui.dart'
    show GlobalCupertinoLocalizations;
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
import 'package:vesper/features/config/customize_screen.dart';
import 'package:vesper/features/firewall/app_firewall_screen.dart';
import 'package:vesper/features/home/home_screen.dart';
import 'package:vesper/l10n/app_locale.dart';
import 'package:vesper/src/rust/manifest.dart';
import 'package:vesper/src/rust/models.dart';
import 'package:vesper/src/rust/warp.dart';
import 'package:vesper/theme/app_colors.dart';
import 'package:vesper/theme/app_theme.dart';

class _FakeTunnel extends TunnelController {
  _FakeTunnel({
    this.connected = false,
    this.stealth = false,
    this.protocol = '',
  });

  final bool connected;
  final bool stealth;
  final String protocol;

  @override
  TunnelSnapshot get snapshot => connected
      ? const TunnelSnapshot(phase: TunnelPhase.connected)
      : const TunnelSnapshot.disconnected();
  @override
  TunnelStatus? get status => connected
      ? TunnelStatus(
          phase: 'connected',
          mode: 'global_location',
          transport: 'tun',
          protocol: protocol,
          location: 'Germany · Frankfurt',
          warp: false,
          stealth: stealth,
        )
      : null;
  @override
  TunnelMetrics? get metrics => null;
  @override
  EngineSupport? get engine => const EngineSupport(
    available: true,
    binaryPath: 'libbox.aar · arm64-v8a',
    version: '1.14.10',
    sha256: '',
    hashVerified: true,
    masqueCapable: false,
    tunSupported: true,
    elevated: false,
  );
  @override
  WarpStatus? get warp => null;
  @override
  bool get isConnected => connected;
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

Preferences _preferences({
  String language = 'en',
  String stealthMode = 'auto',
  String regionalBypass = 'off',
}) => Preferences(
  adBlockDns: true,
  autoStealth: true,
  killSwitch: false,
  splitTunneling: false,
  tunnelMode: 'global_location',
  transportMode: 'tun',
  manifestUrl: '',
  selectedNodeId: '',
  selectedPrivateId: '',
  excludedPackages: const [],
  quicCompatibility: true,
  backgroundMotion: false,
  appLanguage: language,
  launchAtStartup: false,
  minimizeToTray: true,
  stealthMode: stealthMode,
  regionalBypass: regionalBypass,
);

class _RecordingPreferences extends PreferencesController {
  _RecordingPreferences(super.value) : super(defaultManifestUrl: '');

  final List<String> stealthCalls = <String>[];
  final List<String> regionalCalls = <String>[];

  @override
  Future<void> setStealthMode(String mode) async {
    stealthCalls.add(mode);
    seedForTest(_copy(stealthMode: mode));
  }

  @override
  Future<void> setRegionalBypass(String value) async {
    regionalCalls.add(value);
    seedForTest(_copy(regionalBypass: value));
  }

  Preferences _copy({String? stealthMode, String? regionalBypass}) {
    final current = value;
    return Preferences(
      adBlockDns: current.adBlockDns,
      autoStealth: current.autoStealth,
      killSwitch: current.killSwitch,
      splitTunneling: current.splitTunneling,
      tunnelMode: current.tunnelMode,
      transportMode: current.transportMode,
      manifestUrl: current.manifestUrl,
      selectedNodeId: current.selectedNodeId,
      selectedPrivateId: current.selectedPrivateId,
      excludedPackages: current.excludedPackages,
      quicCompatibility: current.quicCompatibility,
      backgroundMotion: current.backgroundMotion,
      appLanguage: current.appLanguage,
      launchAtStartup: current.launchAtStartup,
      minimizeToTray: current.minimizeToTray,
      stealthMode: stealthMode ?? current.stealthMode,
      regionalBypass: regionalBypass ?? current.regionalBypass,
    );
  }
}

class _FakeFirewall extends FirewallController {
  final List<String> calls = <String>[];

  @override
  Future<void> setTransport({
    required String id,
    required String label,
    required bool allowWifi,
    required bool allowMobile,
  }) async {
    calls.add('$id wifi=$allowWifi mobile=$allowMobile');
    final next = <AppFirewallRule>[
      ...rules.where((rule) => rule.id != id),
      AppFirewallRule(
        id: id,
        label: label,
        allowWifi: allowWifi,
        allowMobile: allowMobile,
      ),
    ];
    seedForTest(next);
  }

  @override
  Future<void> remove(String id) async {
    calls.add('remove:$id');
    seedForTest(rules.where((rule) => rule.id != id).toList(growable: false));
  }

  @override
  Future<void> resetAll() async {
    calls.add('reset');
    seedForTest(const <AppFirewallRule>[]);
  }
}

class _Harness {
  _Harness({
    _FakeTunnel? tunnel,
    Preferences? preferences,
    _FakeFirewall? firewall,
  }) : tunnel = tunnel ?? _FakeTunnel(),
       firewall = firewall ?? _FakeFirewall() {
    prefs = _RecordingPreferences(preferences ?? _preferences());
    directory = DirectoryController(preferences: prefs);
    fastest = FastestController(
      directory: directory,
      preferences: prefs,
      tunnel: this.tunnel,
      dns: DnsShieldController(),
    );
  }

  final _FakeTunnel tunnel;
  final _FakeFirewall firewall;
  late final _RecordingPreferences prefs;
  late final DirectoryController directory;
  late final FastestController fastest;
  final DnsShieldController dns = DnsShieldController();
  final PrivateVaultController vault = PrivateVaultController();
  final ThemeController theme = ThemeController();
  final AppLifecycleManager lifecycle = AppLifecycleManager();
  final WindowsController windows = WindowsController();

  Widget wrap(Widget child, {bool dari = false}) {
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
        ChangeNotifierProvider<FirewallController>.value(value: firewall),
      ],
      child: MaterialApp(
        theme: buildAppTheme(),
        locale: dari ? const Locale('fa', 'AF') : const Locale('en'),
        supportedLocales: const [Locale('en'), Locale('fa', 'AF')],
        localizationsDelegates: const [
          GlobalMaterialLocalizations.delegate,
          GlobalCupertinoLocalizations.delegate,
          GlobalWidgetsLocalizations.delegate,
        ],
        home: Scaffold(body: child),
      ),
    );
  }
}

const _englishAllowlist = <String>{
  'vesper',
  'vpn',
  'dns',
  'warp',
  'ip',
  'mtu',
  'quic',
  'qr',
  'url',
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
  'exe',
  'dpi',
  'tls',
  'ss-2022',
  'ss2022',
  'ms',
  'mbps',
  'kb',
  'mb',
  'gb',
  'com',
  'run',
  'ru',
  'su',
  'ir',
  'рф',
};

void expectNoEnglishLeaks(
  WidgetTester tester, {
  String context = '',
  Set<String> extra = const <String>{},
}) {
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
      final token = match
          .group(0)!
          .replaceAll(RegExp(r'^[.+#/-]+|[.+#/-]+$'), '');
      if (token.isEmpty || RegExp(r'\d').hasMatch(token)) {
        continue;
      }
      if (token.length <= 1) {
        continue;
      }
      if (_englishAllowlist.contains(token.toLowerCase()) ||
          extra.contains(token.toLowerCase())) {
        continue;
      }
      offenders.add(token);
    }
  }
  expect(
    offenders,
    isEmpty,
    reason: 'English leak in Dari UI $context: $offenders',
  );
}

Future<void> _pumpSized(
  WidgetTester tester,
  Widget app, {
  required Size size,
  double ratio = 1,
}) async {
  tester.view.devicePixelRatio = ratio;
  tester.view.physicalSize = Size(size.width * ratio, size.height * ratio);
  addTearDown(tester.view.reset);
  await tester.pumpWidget(app);
  await tester.pump(const Duration(milliseconds: 60));
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  tearDown(() {
    AppColors.setLight(false);
    AppLocale.set('en');
  });

  testWidgets('App Firewall exposes two independent toggles per app', (
    tester,
  ) async {
    final firewall = _FakeFirewall();
    final harness = _Harness(firewall: firewall);
    await _pumpSized(
      tester,
      harness.wrap(
        const AppFirewallScreen(
          debugApps: [
            (id: 'com.example.chat', label: 'Chat'),
            (id: 'com.example.game', label: 'Game'),
          ],
        ),
      ),
      size: const Size(412, 915),
    );
    await tester.pumpAndSettle();
    expect(
      find.byKey(const Key('wifiToggle_com.example.chat')),
      findsOneWidget,
    );
    expect(
      find.byKey(const Key('mobileToggle_com.example.chat')),
      findsOneWidget,
    );
    expect(
      find.byKey(const Key('wifiToggle_com.example.game')),
      findsOneWidget,
    );
    expect(
      find.byKey(const Key('mobileToggle_com.example.game')),
      findsOneWidget,
    );
    expect(tester.takeException(), isNull);

    await tester.tap(find.byKey(const Key('wifiToggle_com.example.chat')));
    await tester.pump();
    expect(firewall.calls, contains('com.example.chat wifi=false mobile=true'));
    expect(harness.firewall.allowsWifi('com.example.chat'), isFalse);
    expect(harness.firewall.allowsMobile('com.example.chat'), isTrue);

    await tester.tap(find.byKey(const Key('mobileToggle_com.example.chat')));
    await tester.pump();
    expect(
      firewall.calls,
      contains('com.example.chat wifi=false mobile=false'),
    );

    await tester.tap(find.byKey(const Key('wifiToggle_com.example.chat')));
    await tester.pump();
    expect(firewall.calls, contains('com.example.chat wifi=true mobile=false'));

    await tester.tap(find.byKey(const Key('mobileToggle_com.example.game')));
    await tester.pump();
    expect(firewall.calls, contains('com.example.game wifi=true mobile=false'));
    expect(tester.takeException(), isNull);

    await tester.tap(find.byKey(const Key('firewallResetAll')));
    await tester.pump();
    expect(firewall.calls, contains('reset'));
    expect(firewall.restrictedCount, 0);
  });

  testWidgets(
    'Bypass Local Domestic Traffic Off/Auto and Adaptive Fastest persist choices',
    (tester) async {
      final harness = _Harness();
      await _pumpSized(
        tester,
        harness.wrap(const CustomizeScreen(initialMode: 'vpn')),
        size: const Size(412, 915),
      );
      await tester.pumpAndSettle();
      await tester.scrollUntilVisible(
        find.text('Adaptive Fastest'),
        220,
        scrollable: find.byType(Scrollable).first,
      );
      expect(find.text('Adaptive Fastest'), findsOneWidget);
      expect(find.text('STEALTH BYPASS'), findsNothing);

      await tester.scrollUntilVisible(
        find.text('BYPASS LOCAL DOMESTIC TRAFFIC'),
        220,
        scrollable: find.byType(Scrollable).first,
      );
      expect(find.text('BYPASS LOCAL DOMESTIC TRAFFIC'), findsOneWidget);
      expect(find.text('REGIONAL DIRECT BYPASS'), findsNothing);
      final autoChip = find.text('Auto');
      expect(autoChip, findsWidgets);
      await tester.tap(autoChip.first);
      await tester.pump();
      expect(harness.prefs.regionalCalls, contains('auto'));
      expect(harness.prefs.value.regionalBypass, 'auto');
      await tester.tap(find.text('Off').last);
      await tester.pump();
      expect(harness.prefs.regionalCalls, contains('off'));
      expect(harness.prefs.value.regionalBypass, 'off');

      await tester.scrollUntilVisible(
        find.text('App Firewall'),
        220,
        scrollable: find.byType(Scrollable).first,
      );
      expect(find.text('App Firewall'), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );

  test('core palette stays strictly monochrome', () {
    for (final color in AppColors.corePalette) {
      final r = (color.r * 255).round();
      final g = (color.g * 255).round();
      final b = (color.b * 255).round();
      expect(
        (r - g).abs() <= 12 && (g - b).abs() <= 12,
        isTrue,
        reason: 'non-monochrome color rgb($r,$g,$b)',
      );
    }
  });

  testWidgets(
    'Home shows the Stealth indicator while connected in stealth mode',
    (tester) async {
      final harness = _Harness(
        tunnel: _FakeTunnel(
          connected: true,
          stealth: true,
          protocol: 'VLESS-REALITY',
        ),
      );
      await _pumpSized(
        tester,
        harness.wrap(
          HomeScreen(
            active: true,
            onOpenLocations: () {},
            onOpenCustomize: (_) {},
          ),
        ),
        size: const Size(412, 915),
      );
      await tester.pump(const Duration(milliseconds: 60));
      expect(
        find.textContaining('Stealth · VLESS Reality', findRichText: true),
        findsWidgets,
      );
      expect(tester.takeException(), isNull);
    },
  );

  for (final size in const <Size>[
    Size(360, 800),
    Size(412, 915),
    Size(840, 600),
    Size(1280, 800),
  ]) {
    for (final dari in [false, true]) {
      testWidgets(
        'App Firewall and Customize fit ${size.width.toInt()}×${size.height.toInt()} '
        '${dari ? 'Dari RTL' : 'English'}',
        (tester) async {
          AppLocale.set(dari ? 'fa_AF' : 'en');
          final firewall = _FakeFirewall()
            ..seedForTest(const [
              AppFirewallRule(
                id: 'com.example.chat',
                label: 'Chat',
                allowWifi: false,
                allowMobile: true,
              ),
            ]);
          final harness = _Harness(
            firewall: firewall,
            preferences: _preferences(
              language: dari ? 'fa_AF' : 'en',
              stealthMode: 'stealth',
            ),
          );
          await _pumpSized(
            tester,
            harness.wrap(
              const AppFirewallScreen(
                debugApps: [
                  (id: 'com.example.chat', label: 'Chat'),
                  (id: 'com.example.video', label: 'Video'),
                ],
              ),
              dari: dari,
            ),
            size: size,
          );
          await tester.pumpAndSettle();
          expect(tester.takeException(), isNull);
          if (dari) {
            expectNoEnglishLeaks(
              tester,
              context: 'firewall ${size.width}×${size.height}',
              extra: const {'chat', 'video'},
            );
          }
          await _pumpSized(
            tester,
            harness.wrap(const CustomizeScreen(initialMode: 'vpn'), dari: dari),
            size: size,
          );
          await tester.pump(const Duration(milliseconds: 80));
          expect(tester.takeException(), isNull);
          if (dari) {
            expectNoEnglishLeaks(
              tester,
              context: 'customize ${size.width}×${size.height}',
            );
          }
        },
      );
    }
  }
}
