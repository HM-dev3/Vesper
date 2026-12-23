import 'package:cupertino_ui/cupertino_ui.dart'
    show GlobalCupertinoLocalizations;
import 'package:flutter_localizations/flutter_localizations.dart'
    hide GlobalMaterialLocalizations, GlobalCupertinoLocalizations;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import 'package:vesper/core/app_lifecycle.dart';
import 'package:vesper/core/firewall_controller.dart';
import 'package:vesper/core/windows_controller.dart';
import 'package:vesper/features/onboarding/onboarding_screen.dart';
import 'package:vesper/features/onboarding/onboarding_windows.dart';
import 'package:vesper/l10n/app_locale.dart';
import 'package:vesper/l10n/generated/app_localizations.dart';
import 'package:vesper/src/rust/models.dart';
import 'package:vesper/theme/app_theme.dart';

class _FakeWindowsController extends WindowsController {
  bool launchAtStartup = false;

  @override
  bool get supported => true;

  @override
  WindowsPlatformStatus get status => WindowsPlatformStatus(
    elevated: false,
    launchAtStartup: launchAtStartup,
    minimizeToTray: true,
    killSwitchActive: false,
    wintunPresent: true,
    enginePresent: true,
    recoveryPending: false,
    recovery: const WindowsRecoveryStatus(
      recovered: false,
      restoredProxy: false,
      restoredDns: false,
      removedKillSwitch: false,
      removedFirewallRules: false,
      killedEngine: false,
      errors: <String>[],
    ),
  );

  @override
  bool get elevated => false;

  @override
  Future<void> initialize() async {}

  @override
  Future<void> refresh() async {}

  @override
  Future<bool> setLaunchAtStartup(bool enabled) async {
    launchAtStartup = enabled;
    notifyListeners();
    return enabled;
  }
}

const Set<String> _allowlist = {
  'vesper',
  'vpn',
  'dns',
  'tun',
  'uac',
  'ip',
  'qr',
  'on',
  'off',
  'exe',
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

Widget _harness({
  required bool dari,
  required _FakeWindowsController controller,
}) {
  final language = dari ? 'fa_AF' : 'en';
  AppLocale.set(language);
  return MultiProvider(
    providers: [
      ChangeNotifierProvider<AppLifecycleManager>(
        create: (_) => AppLifecycleManager(),
      ),
      ChangeNotifierProvider<WindowsController>.value(value: controller),
      ChangeNotifierProvider<FirewallController>.value(value: FirewallController()),
    ],
    child: MaterialApp(
      theme: buildAppTheme(),
      locale: dari ? const Locale('fa', 'AF') : const Locale('en'),
      supportedLocales: const [Locale('en'), Locale('fa', 'AF')],
      localizationsDelegates: const [
        AppLocalizations.delegate,
        GlobalMaterialLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
      ],
      home: OnboardingScreen(
        initialLanguage: language,
        motion: false,
        maxWidth: 540,
        desktopSetup: const WindowsSetupPanel(
          serviceProbe: _serviceReady,
          firewallProbe: _serviceReady,
          notificationsProbe: _serviceReady,
        ),
        onLanguageChanged: (_) {},
        onCompleted: () {},
      ),
    ),
  );
}

Future<bool> _serviceReady() async => true;

Future<void> _advanceToSetup(WidgetTester tester) async {
  final continueButton = find.byKey(const Key('onboardingContinue'));
  await tester.ensureVisible(continueButton);
  await tester.tap(continueButton);
  await tester.pumpAndSettle();
  final agreement = find.byKey(const Key('onboardingAgreement'));
  await tester.ensureVisible(agreement);
  await tester.tap(agreement);
  await tester.pumpAndSettle();
  await tester.ensureVisible(continueButton);
  await tester.tap(continueButton);
  await tester.pumpAndSettle();
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  testWidgets('Windows setup step shows live readiness pills and startup '
      'toggle at 840×600', (tester) async {
    tester.view.physicalSize = const Size(840, 600);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    final controller = _FakeWindowsController();
    await tester.pumpWidget(
      _harness(dari: false, controller: controller),
    );
    await _advanceToSetup(tester);
    expect(find.text('Windows setup & permissions'), findsOneWidget);
    expect(find.text('Service Active'), findsOneWidget);
    expect(find.text('Ready'), findsOneWidget);
    expect(find.text('Launch Vesper at Windows Startup'), findsOneWidget);
    expect(find.text('Off'), findsOneWidget);
    await tester.ensureVisible(find.text('Off'));
    await tester.tap(find.text('Off'));
    await tester.pumpAndSettle();
    expect(controller.launchAtStartup, isTrue);
    expect(find.text('On'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('Windows setup step mirrors to RTL Dari with zero English leaks',
      (tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    final controller = _FakeWindowsController();
    await tester.pumpWidget(
      _harness(dari: true, controller: controller),
    );
    await _advanceToSetup(tester);
    expect(find.text('آماده‌سازی و مجوزهای ویندوز'), findsOneWidget);
    expect(find.text('سرویس فعال'), findsOneWidget);
    expect(find.text('آماده'), findsOneWidget);
    final direction = Directionality.of(
      tester.element(find.byType(OnboardingScreen)),
    );
    expect(direction, TextDirection.rtl);
    _expectNoEnglishLeaks(tester);
    expect(tester.takeException(), isNull);
  });
}
