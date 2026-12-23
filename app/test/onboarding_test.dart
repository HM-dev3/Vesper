import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import 'package:vesper/core/app_lifecycle.dart';
import 'package:vesper/core/onboarding_store.dart';
import 'package:vesper/core/firewall_controller.dart';
import 'package:vesper/core/preferences_controller.dart';
import 'package:vesper/core/windows_controller.dart';
import 'package:vesper/features/onboarding/onboarding_gate.dart';
import 'package:vesper/features/onboarding/onboarding_screen.dart';
import 'package:vesper/l10n/app_locale.dart';
import 'package:vesper/src/rust/models.dart';
import 'package:vesper/theme/app_colors.dart';
import 'package:vesper/theme/app_theme.dart';

Preferences _preferences({String language = 'en'}) => Preferences(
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
  appLanguage: language,
  launchAtStartup: false,
  minimizeToTray: true,
  stealthMode: 'auto',
  regionalBypass: 'off',
);

Future<void> _pump(
  WidgetTester tester,
  Size size,
  Widget child, {
  bool dari = false,
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  AppLocale.set(dari ? 'fa_AF' : 'en');
  final manager = AppLifecycleManager();
  addTearDown(manager.dispose);
  await tester.pumpWidget(
    MaterialApp(
      theme: buildAppTheme(),
      home: Directionality(
        textDirection: dari ? TextDirection.rtl : TextDirection.ltr,
        child: ChangeNotifierProvider<AppLifecycleManager>.value(
          value: manager,
          child: child,
        ),
      ),
    ),
  );
  await tester.pump();
}

void _expectNoBannedHues(WidgetTester tester) {
  for (final richText in tester.widgetList<RichText>(find.byType(RichText))) {
    richText.text.visitChildren((child) {
      if (child is TextSpan) {
        final color = child.style?.color;
        if (color != null) {
          final hsl = HSLColor.fromColor(color);
          if (hsl.saturation >= 0.25) {
            expect(hsl.hue >= 250 && hsl.hue <= 300, isFalse);
          }
        }
      }
      return true;
    });
  }
}

Widget _screen({
  ValueChanged<String>? onLanguage,
  VoidCallback? onCompleted,
  OnboardingPermissionRequest? requestVpn,
  String language = 'en',
}) {
  return OnboardingScreen(
    initialLanguage: language,
    motion: false,
    onLanguageChanged: onLanguage ?? (_) {},
    onCompleted: onCompleted ?? () {},
    requestVpn: requestVpn ?? () async => true,
    requestNotifications: () async => true,
    openBatterySettings: () async {},
  );
}

void main() {
  tearDown(() {
    AppLocale.set('en');
    AppColors.setLight(false);
  });

  group('onboarding screen', () {
    const sizes = [Size(360, 800), Size(412, 915)];

    for (final size in sizes) {
      for (final light in [false, true]) {
        for (final dari in [false, true]) {
          final label =
              '${size.width.toInt()}x${size.height.toInt()} '
              '${light ? 'light' : 'dark'} ${dari ? 'Dari' : 'English'}';
          testWidgets('welcome step fits $label', (tester) async {
            AppColors.setLight(light);
            await _pump(
              tester,
              size,
              _screen(language: dari ? 'fa_AF' : 'en'),
              dari: dari,
            );
            if (dari) {
              expect(find.text('به Vesper خوش آمدید'), findsOneWidget);
              expect(find.textContaining('Welcome'), findsNothing);
              expect(find.textContaining('Fastest Encrypted VPN'), findsNothing);
              expect(find.textContaining('Continue'), findsNothing);
            } else {
              expect(find.text('Welcome to Vesper'), findsOneWidget);
              expect(find.text('Fastest Encrypted VPN'), findsOneWidget);
            }
            expect(tester.takeException(), isNull);
            _expectNoBannedHues(tester);
          });
        }
      }
    }

    testWidgets('agreement is required before continuing', (tester) async {
      await _pump(tester, const Size(412, 915), _screen());
      await tester.tap(find.byKey(const Key('onboardingContinue')));
      await tester.pumpAndSettle();
      expect(find.text('Privacy you can verify'), findsOneWidget);
      await tester.tap(find.byKey(const Key('onboardingContinue')));
      await tester.pumpAndSettle();
      expect(find.text('Privacy you can verify'), findsOneWidget);
      await tester.tap(find.byKey(const Key('onboardingAgreement')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('onboardingContinue')));
      await tester.pumpAndSettle();
      expect(find.text('Permissions setup'), findsOneWidget);
    });

    testWidgets('vpn grant unlocks finish and completes onboarding', (
      tester,
    ) async {
      var completed = false;
      await _pump(
        tester,
        const Size(412, 915),
        _screen(onCompleted: () => completed = true),
      );
      await tester.tap(find.byKey(const Key('onboardingContinue')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('onboardingAgreement')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('onboardingContinue')));
      await tester.pumpAndSettle();
      expect(find.text('Permissions setup'), findsOneWidget);
      await tester.tap(find.byKey(const Key('onboardingVpnRow')));
      await tester.pumpAndSettle();
      expect(find.text('Granted'), findsOneWidget);
      await tester.tap(find.byKey(const Key('onboardingContinue')));
      await tester.pumpAndSettle();
      expect(completed, isTrue);
    });

    testWidgets('onboarding stays English with no Dari switcher', (tester) async {
      final picked = <String>[];
      await _pump(
        tester,
        const Size(412, 915),
        _screen(onLanguage: picked.add),
      );
      expect(find.text('دری (افغانستان)'), findsNothing);
      expect(find.text('Welcome to Vesper'), findsOneWidget);
      expect(picked, isEmpty);
    });
  });

  testWidgets('onboarding gate shows once and never again', (tester) async {
    tester.view.physicalSize = const Size(412, 915);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final store = MemoryOnboardingStore();
    final prefs = PreferencesController(
      _preferences(),
      defaultManifestUrl: '',
    );
    final lifecycle = AppLifecycleManager();
    addTearDown(lifecycle.dispose);
    final windows = WindowsController();
    addTearDown(windows.dispose);

    Widget gate() => MultiProvider(
      providers: [
        ChangeNotifierProvider<PreferencesController>.value(value: prefs),
        ChangeNotifierProvider<AppLifecycleManager>.value(value: lifecycle),
        ChangeNotifierProvider<WindowsController>.value(value: windows),
        ChangeNotifierProvider<FirewallController>.value(value: FirewallController()),
      ],
      child: MaterialApp(
        theme: buildAppTheme(),
        home: Directionality(
          textDirection: TextDirection.ltr,
          child: OnboardingGate(
            store: store,
            requestVpn: () async => true,
            requestNotifications: () async => true,
            openBatterySettings: () async {},
            child: const Scaffold(body: Center(child: Text('HOME'))),
          ),
        ),
      ),
    );

    await tester.pumpWidget(gate());
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 350));
    expect(find.text('Welcome to Vesper'), findsOneWidget);
    expect(find.text('HOME'), findsNothing);

    Future<void> tapKey(String key) async {
      final finder = find.byKey(Key(key));
      await tester.ensureVisible(finder);
      await tester.pump();
      await tester.tap(finder, warnIfMissed: false);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 350));
    }

    await tapKey('onboardingContinue');
    await tapKey('onboardingAgreement');
    await tapKey('onboardingContinue');
    if (!Platform.isWindows) {
      await tapKey('onboardingVpnRow');
    }
    await tapKey('onboardingContinue');
    expect(find.text('HOME'), findsOneWidget);

    await tester.pumpWidget(gate());
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 350));
    expect(find.text('HOME'), findsOneWidget);
    expect(find.text('Welcome to Vesper'), findsNothing);
  }, skip: Platform.isWindows);
}