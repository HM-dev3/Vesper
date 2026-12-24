import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';
import 'package:vesper/core/connection_diagnostics_service.dart';
import 'package:vesper/core/directory_controller.dart';
import 'package:vesper/core/firewall_controller.dart';
import 'package:vesper/core/preferences_controller.dart';
import 'package:vesper/core/tunnel_controller.dart';
import 'package:vesper/features/config/diagnostics_screen.dart';
import 'package:vesper/l10n/app_locale.dart';
import 'package:vesper/src/rust/manifest.dart';
import 'package:vesper/src/rust/models.dart';
import 'package:vesper/src/rust/warp.dart';
import 'package:vesper/theme/app_theme.dart';

const String kReportText = '=== VESPER REPORT ===\nVLESS Reality: 64 KiB OK\n';

List<EndpointNode> _sampleNodes() {
  return [
    EndpointNode(
      id: 'n1',
      host: '185.10.0.1',
      port: 443,
      protocol: ProtocolKind.vlessReality,
      displayName: 'DE · F · R',
      credentialHash: 'a' * 64,
      latencyMs: 50,
      ciLatencyMs: 50,
      medianRttMs: 50,
      jitterMs: 4,
      uptimeRatio: 0.99,
      packetStability: 0.99,
      qualityScore: 0.9,
      throughputKbps: 2000,
      stealthCapable: true,
      exitIp: '185.10.0.1',
      verifiedAt: 1,
      config: const NodeConfig(alpn: <String>[]),
      transport: 'grpc',
      asnGroup: 'as64512:test',
      tspuThrottledAsn: false,
    ),
  ];
}

Preferences _prefs() => const Preferences(
  adBlockDns: true,
  autoStealth: true,
  killSwitch: false,
  splitTunneling: false,
  tunnelMode: 'global_location',
  transportMode: 'tun',
  manifestUrl: '',
  selectedNodeId: '',
  selectedPrivateId: '',
  excludedPackages: <String>[],
  quicCompatibility: true,
  backgroundMotion: false,
  appLanguage: 'en',
  launchAtStartup: false,
  minimizeToTray: true,
  stealthMode: 'auto',
  regionalBypass: 'auto',
);

class _FakeTunnel extends TunnelController {
  @override
  TunnelSnapshot get snapshot => const TunnelSnapshot.disconnected();
  @override
  TunnelStatus? get status => null;
  @override
  TunnelMetrics? get metrics => null;
  @override
  EngineSupport? get engine => null;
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

class _FakeDiagService extends ConnectionDiagnosticsService {
  int calls = 0;

  @override
  Future<String> run({
    required List<EndpointNode> nodes,
    required int loadedNodes,
    required int loadedStealth,
    required String loadedSource,
    required String stealthMode,
    required String regionalBypass,
    String appVersion = '1.1.0',
  }) async {
    calls++;
    return kReportText;
  }
}

Map<String, dynamic> _prepJson() {
  return {
    'planConfigJson': '{"dns":{}}',
    'targets': [
      {'key': 'reality_nonraw'},
      {'key': 'reality_vision'},
      {'key': 'hysteria2'},
      {'key': 'tls_fragment_ws'},
      {'key': 'warp'},
    ],
  };
}

void main() {
  const channel = MethodChannel('com.vesper.vesper/vpn');

  Map<String, dynamic>? mockClipboard;
  setUp(() {
    AppLocale.set('en');
    mockClipboard = null;
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(SystemChannels.platform, (call) async {
      switch (call.method) {
        case 'Clipboard.setData':
          mockClipboard = (call.arguments as Map).cast<String, dynamic>();
          return null;
        case 'Clipboard.getData':
          return mockClipboard ?? <String, dynamic>{'text': null};
        case 'Clipboard.hasStrings':
          return <String, dynamic>{
            'value': (mockClipboard?['text']?.toString().isNotEmpty ?? false),
          };
      }
      return null;
    });
  });

  tearDown(() {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(channel, null);
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(SystemChannels.platform, null);
    AppLocale.set('en');
  });

  test('Android diagnostic service maps transport, invokes runner, and formats report', () async {
    String? capturedTransport;
    String? capturedOs;
    String? capturedRunnerConfig;

    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(channel, (call) async {
          switch (call.method) {
            case 'diagnosticHostInfo':
              return <String, dynamic>{
                'osRelease': '17',
                'sdkInt': 36,
                'transport': 'mobile',
                'engineVersion': '1.14.11',
              };
            case 'beginDirectProbes':
              return true;
            case 'endDirectProbes':
              return true;
            case 'runProtocolDiagnostics':
              final args = (call.arguments as Map).cast<String, dynamic>();
              capturedRunnerConfig = args['configJson'] as String?;
              return [
                for (final t in ((args['targetsJson'] != null)
                    ? (jsonDecode(args['targetsJson'] as String) as List)
                    : const <dynamic>[]))
                  <String, dynamic>{
                    'key': (t as Map)['key'],
                    'tcpMs': 120,
                    'tls204Ok': true,
                    'streamOk': true,
                    'streamBytes': 65536,
                  },
              ];
          }
          return null;
        });

    String? envelopeSeen;
    final service = ConnectionDiagnosticsService(
      isAndroidOverride: true,
      isWindowsOverride: false,
      prepareFn: ({
        required nodes,
        required appVersion,
        required osLabel,
        required transportLabel,
        required loadedNodes,
        required loadedStealth,
        required loadedSource,
        required stealthMode,
        required regionalBypass,
      }) async {
        capturedTransport = transportLabel;
        capturedOs = osLabel;
        return jsonEncode(_prepJson());
      },
      formatReportFn: ({
        required prepJson,
        required resultsEnvelopeJson,
      }) async {
        envelopeSeen = resultsEnvelopeJson;
        return kReportText;
      },
    );

    final report = await service.run(
      nodes: _sampleNodes(),
      loadedNodes: 1,
      loadedStealth: 1,
      loadedSource: 'seed',
      stealthMode: 'auto',
      regionalBypass: 'auto',
    );
    expect(report, kReportText);
    expect(capturedTransport, 'Mobile Data');
    expect(capturedOs, contains('Android 17'));
    expect(capturedOs, contains('libbox 1.14.11'));
    expect(capturedRunnerConfig, '{"dns":{}}');
    final decoded = jsonDecode(envelopeSeen!) as Map<String, dynamic>;
    final results = decoded['results'] as List;
    expect(results.length, 5);
  });

  test('Android diagnostic service maps __runner_error__ onto every protocol row', () async {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(channel, (call) async {
          switch (call.method) {
            case 'diagnosticHostInfo':
              return <String, dynamic>{
                'osRelease': '17',
                'sdkInt': 36,
                'transport': 'wifi',
                'engineVersion': '1.14.11',
              };
            case 'beginDirectProbes':
            case 'endDirectProbes':
              return true;
            case 'runProtocolDiagnostics':
              return [
                {'key': '__runner_error__', 'detail': 'libbox checkConfig failed: invalid DNS tag'},
              ];
          }
          return null;
        });

    var verifiedRows = 0;
    final service = ConnectionDiagnosticsService(
      isAndroidOverride: true,
      isWindowsOverride: false,
      prepareFn: ({
        required nodes,
        required appVersion,
        required osLabel,
        required transportLabel,
        required loadedNodes,
        required loadedStealth,
        required loadedSource,
        required stealthMode,
        required regionalBypass,
      }) async {
        expect(transportLabel, 'Wi-Fi');
        return jsonEncode(_prepJson());
      },
      formatReportFn: ({
        required prepJson,
        required resultsEnvelopeJson,
      }) async {
        final decoded = jsonDecode(resultsEnvelopeJson) as Map<String, dynamic>;
        final results = (decoded['results'] as List).cast<Map<String, dynamic>>();
        for (final row in results) {
          if (row['detail'] == 'libbox checkConfig failed: invalid DNS tag') {
            verifiedRows++;
          }
        }
        return 'mapped error report';
      },
    );

    final report = await service.run(
      nodes: _sampleNodes(),
      loadedNodes: 1,
      loadedStealth: 1,
      loadedSource: 'seed',
      stealthMode: 'auto',
      regionalBypass: 'auto',
    );
    expect(report, 'mapped error report');
    expect(verifiedRows, 5);
  });

  test('Windows diagnostic service runs desktop protocols and passes results to formatter', () async {
    var desktopCalled = 0;
    var rowsSeen = 0;
    final service = ConnectionDiagnosticsService(
      isAndroidOverride: false,
      isWindowsOverride: true,
      prepareFn: ({
        required nodes,
        required appVersion,
        required osLabel,
        required transportLabel,
        required loadedNodes,
        required loadedStealth,
        required loadedSource,
        required stealthMode,
        required regionalBypass,
      }) async {
        return jsonEncode(_prepJson());
      },
      desktopProtocolsFn: ({
        required planConfigJson,
        required targetsJson,
      }) async {
        desktopCalled++;
        expect(planConfigJson, '{"dns":{}}');
        return jsonEncode([
          for (final t in (jsonDecode(targetsJson) as List))
            {'key': (t as Map)['key'], 'streamOk': true, 'streamBytes': 65536},
        ]);
      },
      formatReportFn: ({
        required prepJson,
        required resultsEnvelopeJson,
      }) async {
        final decoded = jsonDecode(resultsEnvelopeJson) as Map<String, dynamic>;
        rowsSeen = (decoded['results'] as List).length;
        return kReportText;
      },
    );
    final report = await service.run(
      nodes: _sampleNodes(),
      loadedNodes: 1,
      loadedStealth: 1,
      loadedSource: 'seed',
      stealthMode: 'stealth',
      regionalBypass: 'auto',
    );
    expect(report, kReportText);
    expect(desktopCalled, 1);
    expect(rowsSeen, 5);
  });

  Widget wrapScreen(Widget child, PreferencesController prefs) {
    return MultiProvider(
      providers: [
        ChangeNotifierProvider<PreferencesController>.value(value: prefs),
        ChangeNotifierProvider<TunnelController>.value(value: _FakeTunnel()),
        ChangeNotifierProvider<DirectoryController>.value(
          value: DirectoryController(preferences: prefs),
        ),
        ChangeNotifierProvider<FirewallController>.value(
          value: FirewallController(),
        ),
      ],
      child: MaterialApp(theme: buildAppTheme(), home: child),
    );
  }

  testWidgets('DiagnosticsScreen autoRun runs once, auto-copies, and 1-tap Copy Report copies report', (tester) async {
    final fake = _FakeDiagService();
    final prefs = PreferencesController(_prefs(), defaultManifestUrl: 'https://example.invalid/m.json');
    await tester.pumpWidget(
      wrapScreen(
        DiagnosticsScreen(diagnosticsService: fake, autoRun: true),
        prefs,
      ),
    );
    await tester.pumpAndSettle();

    expect(fake.calls, 1);
    expect(find.textContaining('VESPER REPORT'), findsOneWidget);
    expect(find.text('Copied'), findsOneWidget);

    final initialClip = await Clipboard.getData('text/plain');
    expect(initialClip?.text, kReportText);

    await tester.tap(find.text('Copied'));
    await tester.pumpAndSettle();
    final afterTap = await Clipboard.getData('text/plain');
    expect(afterTap?.text, kReportText);
    expect(tester.takeException(), isNull);
  });

  testWidgets('DiagnosticsScreen manual button runs on tap and shows Copy Report button', (tester) async {
    final fake = _FakeDiagService();
    final prefs = PreferencesController(_prefs(), defaultManifestUrl: 'https://example.invalid/m.json');
    await tester.pumpWidget(
      wrapScreen(
        DiagnosticsScreen(diagnosticsService: fake),
        prefs,
      ),
    );
    await tester.pumpAndSettle();
    expect(fake.calls, 0);

    await tester.tap(find.text('Run Connection Test & Copy Report'));
    await tester.pumpAndSettle();
    expect(fake.calls, 1);
    expect(find.text('Copied'), findsOneWidget);
    expect(find.text('Run Again'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  test('new diagnostic labels carry Dari strings for AppLocale.tr without switching runtime locale', () {
    AppLocale.set('fa_AF');
    expect(AppLocale.tr('Diagnose'), isNot('Diagnose'));
    expect(AppLocale.tr('Run Connection Test & Copy Report'), isNot('Run Connection Test & Copy Report'));
    AppLocale.set('en');
    expect(AppLocale.tr('Diagnose'), 'Diagnose');
  });
}
