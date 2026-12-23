import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import 'package:vesper/core/app_lifecycle.dart';
import 'package:vesper/core/preferences_controller.dart';
import 'package:vesper/core/support_gate_store.dart';
import 'package:vesper/features/support/support_accounts.dart';
import 'package:vesper/features/support/support_gate.dart';
import 'package:vesper/l10n/app_locale.dart';
import 'package:vesper/src/rust/models.dart';
import 'package:vesper/theme/app_theme.dart';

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
  backgroundMotion: false,
  appLanguage: 'en',
  launchAtStartup: false,
  minimizeToTray: true,
  stealthMode: 'auto',
  regionalBypass: 'off',
);

Widget _gate(
  SupportGateStore store,
  Future<bool> Function(String url) opener,
) {
  final prefs = PreferencesController(_preferences(), defaultManifestUrl: '');
  final lifecycle = AppLifecycleManager();
  return MultiProvider(
    providers: [
      ChangeNotifierProvider<PreferencesController>.value(value: prefs),
      ChangeNotifierProvider<AppLifecycleManager>.value(value: lifecycle),
    ],
    child: MaterialApp(
      theme: buildAppTheme(),
      home: Directionality(
        textDirection: TextDirection.ltr,
        child: SupportGate(
          store: store,
          opener: opener,
          child: const Scaffold(body: Center(child: Text('HOME'))),
        ),
      ),
    ),
  );
}

Future<void> _settle(WidgetTester tester) async {
  await tester.pump();
  await tester.pump(const Duration(milliseconds: 50));
}

Future<void> _tapAccount(WidgetTester tester, String id) async {
  final finder = find.byKey(Key('supportAccount_$id'));
  await tester.ensureVisible(finder);
  await tester.pump();
  await tester.tap(finder);
  await _settle(tester);
}

void main() {
  test('support account urls decode to the verified handles', () {
    final urls = {for (final account in kSupportAccounts) account.id: account.url};
    expect(urls['youtube'], 'https://www.youtube.com/@Hasib_on');
    expect(urls['instagram'], 'https://www.instagram.com/hasib_on_/');
    expect(urls['tiktok'], 'https://www.tiktok.com/@hasib_on');
    expect(kSupportAccounts.length, 3);
  });

  testWidgets('gate blocks until all three accounts are opened and remembers it', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(412, 915);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    AppLocale.set('en');
    final store = MemorySupportGateStore();
    final opened = <String>[];
    Future<bool> opener(String url) async {
      opened.add(url);
      return true;
    }

    await tester.pumpWidget(_gate(store, opener));
    await _settle(tester);
    expect(find.text('Support Vesper'), findsOneWidget);
    expect(find.text('This is the only support we ask for.'), findsOneWidget);
    expect(find.text('HOME'), findsNothing);

    final continueFinder = find.byKey(const Key('supportContinue'));
    await tester.ensureVisible(continueFinder);
    await tester.tap(continueFinder, warnIfMissed: false);
    await _settle(tester);
    expect(find.text('HOME'), findsNothing);

    await _tapAccount(tester, 'youtube');
    expect(opened, ['https://www.youtube.com/@Hasib_on']);
    expect(find.text('1 / 3 opened'), findsOneWidget);
    expect(find.text('HOME'), findsNothing);

    await _tapAccount(tester, 'instagram');
    expect(opened.last, 'https://www.instagram.com/hasib_on_/');
    expect(find.text('2 / 3 opened'), findsOneWidget);
    expect(find.text('HOME'), findsNothing);
    expect(await store.isCompleted(), isFalse);

    await _tapAccount(tester, 'tiktok');
    expect(opened.last, 'https://www.tiktok.com/@hasib_on');
    expect(find.text('3 / 3 opened'), findsOneWidget);
    expect(find.text('Thank you for supporting Vesper.'), findsOneWidget);
    expect(await store.isCompleted(), isTrue);
    expect(store.clickedIds, {'youtube', 'instagram', 'tiktok'});
    expect(find.text('HOME'), findsNothing);

    await tester.pump(const Duration(milliseconds: 1000));
    await _settle(tester);
    expect(find.text('HOME'), findsOneWidget);

    await tester.pumpWidget(_gate(store, opener));
    await _settle(tester);
    expect(find.text('HOME'), findsOneWidget);
    expect(find.text('Support Vesper'), findsNothing);
  });

  testWidgets('a failed launch is not counted and shows an error', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(412, 915);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    AppLocale.set('en');
    final store = MemorySupportGateStore();

    await tester.pumpWidget(_gate(store, (url) async => false));
    await _settle(tester);
    await _tapAccount(tester, 'instagram');
    expect(find.text('0 / 3 opened'), findsOneWidget);
    expect(
      find.text('Could not open Instagram. Please try again.'),
      findsOneWidget,
    );
    expect(store.clickedIds, isEmpty);
    expect(await store.isCompleted(), isFalse);
  });

  testWidgets('partial progress is restored after a restart', (tester) async {
    tester.view.physicalSize = const Size(412, 915);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    AppLocale.set('en');
    final store = MemorySupportGateStore(clicked: {'youtube'});

    await tester.pumpWidget(_gate(store, (url) async => true));
    await _settle(tester);
    expect(find.text('1 / 3 opened'), findsOneWidget);
    expect(find.text('Opened'), findsOneWidget);
    expect(find.text('HOME'), findsNothing);
    await _tapAccount(tester, 'instagram');
    await _tapAccount(tester, 'tiktok');
    expect(find.text('3 / 3 opened'), findsOneWidget);
    expect(await store.isCompleted(), isTrue);
    expect(await store.clickedAccounts(), {'youtube', 'instagram', 'tiktok'});
    final continueFinder = find.byKey(const Key('supportContinue'));
    await tester.ensureVisible(continueFinder);
    await tester.tap(continueFinder);
    await _settle(tester);
    expect(find.text('HOME'), findsOneWidget);
    await tester.pump(const Duration(milliseconds: 1000));
  });
}
