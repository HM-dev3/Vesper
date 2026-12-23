import 'package:cupertino_ui/cupertino_ui.dart'
    show GlobalCupertinoLocalizations;
import 'package:flutter_localizations/flutter_localizations.dart'
    hide GlobalMaterialLocalizations, GlobalCupertinoLocalizations;
import 'package:flutter/foundation.dart' show debugDefaultTargetPlatformOverride, TargetPlatform;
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
import 'package:vesper/features/shell/app_shell.dart';
import 'package:vesper/l10n/app_locale.dart';
import 'package:vesper/src/rust/manifest.dart';
import 'package:vesper/src/rust/models.dart';
import 'package:vesper/src/rust/warp.dart';
import 'package:vesper/theme/app_colors.dart';
import 'package:vesper/theme/app_theme.dart';

class _DesktopFakeTunnel extends TunnelController {
  _DesktopFakeTunnel({TunnelSnapshot? initialSnapshot})
    : _snapshot = initialSnapshot ?? const TunnelSnapshot.disconnected();

  final TunnelSnapshot _snapshot;

  @override
  TunnelSnapshot get snapshot => _snapshot;
  @override
  TunnelStatus? get status => null;
  @override
  TunnelMetrics? get metrics => null;
  @override
  EngineSupport? get engine => const EngineSupport(
    available: true,
    binaryPath: 'sing-box.exe',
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

Preferences _preferences() => Preferences(
  adBlockDns: true,
  autoStealth: true,
  killSwitch: false,
  splitTunneling: false,
  tunnelMode: 'fastest',
  transportMode: 'proxy',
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

const Set<String> _allowlist = {
  'vesper',
  'vesper.',
  'vpn',
  'dns',
  'tun',
  'wintun',
  'sing-box.exe',
  'wintun.dll',
  'vesper.exe',
  'exe',
  'ip',
  'qr',
  'warp',
  'quic',
  'doh',
  'doq',
  'dot',
  'dnssec',
  'https',
  'tls',
  'udp',
  'tcp',
  'ms',
  'µs',
  'kb',
  'mb',
  'gb',
  'kb/s',
  'mb/s',
  'gb/s',
  'mbps',
  'adguard',
  'cloudflare',
  'controld',
  'quad9',
  'dns4eu',
  'hagezi',
  'english',
};

void _expectNoEnglishLeaks(WidgetTester tester) {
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
      if (_allowlist.contains(token.toLowerCase())) {
        continue;
      }
      offenders.add(token);
    }
  }
  expect(offenders, isEmpty, reason: 'English leak in Dari UI: $offenders');
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const viewports = <(double, double)>[(840, 600), (1280, 800)];

  tearDown(() {
    AppColors.setLight(false);
    AppLocale.set('en');
  });

  Future<void> pumpShell(
    WidgetTester tester, {
    required (double, double) size,
    required bool light,
    required bool dari,
    TunnelSnapshot? tunnelSnapshot,
  }) async {
    AppLocale.set(dari ? 'fa_AF' : 'en');
    AppColors.setLight(light);
    debugDefaultTargetPlatformOverride = TargetPlatform.windows;
    addTearDown(() => debugDefaultTargetPlatformOverride = null);
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(size.$1, size.$2);
    addTearDown(tester.view.reset);
    final prefs = PreferencesController(_preferences(), defaultManifestUrl: '');
    final lifecycle = AppLifecycleManager();
    addTearDown(lifecycle.dispose);
    final directory = DirectoryController(preferences: prefs);
    final tunnel = _DesktopFakeTunnel(initialSnapshot: tunnelSnapshot);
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
          ChangeNotifierProvider<FirewallController>.value(value: FirewallController()),
          ChangeNotifierProvider<UpdateGateController>.value(
            value: UpdateGateController(
              store: SecureUpdateStore(),
              client: IoUpdateHttpClient(),
                            enabled: false,
            ),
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
          home: const AppShell(),
        ),
      ),
    );
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
  }

  for (final size in viewports) {
    final suffix = '${size.$1.toInt()}×${size.$2.toInt()}';
    for (final light in [false, true]) {
      testWidgets('Desktop $suffix ${light ? 'Studio White' : 'Obsidian'} '
          'English renders without overflow', (tester) async {
        await pumpShell(
          tester,
          size: size,
          light: light,
          dari: false,
        );
        expect(tester.takeException(), isNull);
        expect(find.text('VESPER'), findsWidgets);
        expect(find.text('Settings'), findsWidgets);
        expect(find.byKey(const Key('connectHubButton')), findsNothing);
        expect(find.byKey(const Key('supportButton')), findsOneWidget);
        expect(find.byKey(const Key('railFollowButton')), findsOneWidget);
        final direction = Directionality.of(
          tester.element(find.byType(AppShell)),
        );
        expect(direction, TextDirection.ltr);
      });
      testWidgets('Desktop $suffix ${light ? 'Studio White' : 'Obsidian'} '
          'Dari RTL renders without overflow or English leaks', (tester) async {
        await pumpShell(
          tester,
          size: size,
          light: light,
          dari: true,
        );
        expect(tester.takeException(), isNull);
        final direction = Directionality.of(
          tester.element(find.byType(AppShell)),
        );
        expect(direction, TextDirection.rtl);
        expect(find.text('تنظیمات'), findsWidgets);
        expect(find.byKey(const Key('supportButton')), findsOneWidget);
        expect(find.text('حمایت'), findsOneWidget);
        expect(find.byKey(const Key('connectHubButton')), findsNothing);
        expect(find.byKey(const Key('railFollowButton')), findsOneWidget);
        _expectNoEnglishLeaks(tester);
      });
    }
  }

  for (final dari in [false, true]) {
    testWidgets(
      'Windows error state with long raw message keeps PowerOrb full size '
      'in ${dari ? 'Dari' : 'English'}',
      (tester) async {
        final rawTail = 'x' * 500;
        await pumpShell(
          tester,
          size: (1280, 800),
          light: false,
          dari: dari,
          tunnelSnapshot: TunnelSnapshot(
            phase: TunnelPhase.error,
            message: 'sing-box failed: $rawTail',
          ),
        );
        expect(tester.takeException(), isNull);
        final orbSize = tester.getSize(
          find.byKey(const Key('powerOrbAnchor')),
        );
        expect(orbSize.width, greaterThanOrEqualTo(160));
        expect(orbSize.height, greaterThanOrEqualTo(160));
        expect(find.textContaining('xxxxxxxxxx'), findsNothing);
        if (dari) {
          expect(
            find.text(
              'اتصال برقرار نشد · انترنت خود را بررسی کنید یا سرور دیگری را امتحان کنید',
            ),
            findsOneWidget,
          );
          _expectNoEnglishLeaks(tester);
        } else {
          expect(
            find.text(
              'Unable to connect · Check your internet or try another server',
            ),
            findsOneWidget,
          );
        }
      },
    );
  }
}
