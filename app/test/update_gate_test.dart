import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import 'package:vesper/core/app_lifecycle.dart';
import 'package:vesper/core/preferences_controller.dart';
import 'package:vesper/core/social_links.dart';
import 'package:vesper/core/update/update_backend.dart';
import 'package:vesper/core/update/update_client.dart';
import 'package:vesper/core/update/update_gate_controller.dart';
import 'package:vesper/core/update/update_gate_service.dart';
import 'package:vesper/core/update/update_models.dart';
import 'package:vesper/core/update/update_notifier.dart';
import 'package:vesper/core/update/update_store.dart';
import 'package:vesper/core/update/update_strings.dart';
import 'package:vesper/features/update/integrity_alert_screen.dart';
import 'package:vesper/features/update/update_gate.dart';
import 'package:vesper/features/update/update_lock_screen.dart';
import 'package:vesper/features/update/update_screens.dart';
import 'package:vesper/widgets/update_warning_banner.dart';
import 'package:vesper/l10n/app_locale.dart';
import 'package:vesper/src/rust/models.dart' as rust_models;
import 'package:vesper/theme/app_colors.dart';
import 'package:vesper/theme/app_theme.dart';

const int _nowMs = 1764547200000;

const List<SocialLink> _fixtureSocials = [
  SocialLink(
    platform: SocialPlatform.github,
    name: 'GitHub',
    handle: '@HM-dev3',
    url: 'https://github.com/HM-dev3',
  ),
  SocialLink(
    platform: SocialPlatform.telegram,
    name: 'Telegram',
    handle: '@hasib_on',
    url: 'https://t.me/hasib_on',
  ),
  SocialLink(
    platform: SocialPlatform.x,
    name: 'X',
    handle: '@hasib_on',
    url: 'https://x.com/hasib_on',
  ),
  SocialLink(
    platform: SocialPlatform.instagram,
    name: 'Instagram',
    handle: '@hasib_on_',
    url: 'https://www.instagram.com/hasib_on_?jplx=MTV6bnNvMDF1c3V1cA==',
  ),
  SocialLink(
    platform: SocialPlatform.tiktok,
    name: 'TikTok',
    handle: '@hasib_on',
    url: 'https://tiktok.com/@hasib_on',
  ),
  SocialLink(
    platform: SocialPlatform.facebook,
    name: 'Facebook',
    handle: 'Facebook',
    url: 'https://www.facebook.com/share/19vHjuY2Ys/',
  ),
];

class MemoryUpdateStore implements UpdateStore {
  MemoryUpdateStore([this.state = const StoredUpdateState()]);

  StoredUpdateState state;

  @override
  Future<StoredUpdateState> read() async => state;

  @override
  Future<void> write(StoredUpdateState state) async {
    this.state = state;
  }

  @override
  Future<void> update(
    StoredUpdateState Function(StoredUpdateState) mutate,
  ) async {
    state = mutate(state);
  }
}

class FakeClient implements UpdateHttpClient {
  FakeClient({this.outcome, this.error});

  UpdateFetchOutcome? outcome;
  Object? error;

  @override
  Future<UpdateFetchOutcome> fetch(String url) async {
    final failure = error;
    if (failure != null) {
      throw failure;
    }
    return outcome ?? _outcome();
  }
}

UpdateFetchOutcome _outcome() {
  return const UpdateFetchOutcome(
    manifestBytes: [123, 125],
    signatureB64: 'c2ln',
    serverDateUtcMs: _nowMs,
    sourceUrl: 'https://hasibm.com/vesper/version.json',
  );
}

class FakeBackend implements GateBackend {
  FakeBackend({
    this.online,
    this.offlineResult,
    this.onlineError,
    this.offlineError,
    this.authorizeResult = true,
    this.url = 'https://hasibm.com/vesper/version.json',
  });

  UpdateEvaluation? online;
  UpdateEvaluation? offlineResult;
  Object? onlineError;
  Object? offlineError;
  bool authorizeResult;
  final List<String> authorizedDigests = [];
  final String url;
  String? lastCurrentVersion;

  @override
  Future<String> manifestUrl() async => url;

  @override
  Future<bool> authorize(String digestHex) async {
    authorizedDigests.add(digestHex);
    return authorizeResult;
  }

  @override
  Future<UpdateEvaluation> verify(
    UpdateFetchOutcome outcome, {
    required String currentVersion,
    int? currentBuild,
    required bool preferWindowsDownload,
    required bool allowDevOrigin,
  }) async {
    lastCurrentVersion = currentVersion;
    final failure = onlineError;
    if (failure != null) {
      throw failure;
    }
    return online ?? _upToDate();
  }

  @override
  Future<UpdateEvaluation> offline({
    required String currentVersion,
    int? currentBuild,
    required bool preferWindowsDownload,
  }) async {
    final failure = offlineError;
    if (failure != null) {
      throw failure;
    }
    return offlineResult ?? _unverified('unanchored');
  }
}

class FakeNotifier extends UpdateNotifier {
  int notifyCount = 0;

  @override
  Future<void> initialize({void Function(String payload)? onPayload}) async {}

  @override
  Future<String?> launchPayload() async => null;

  @override
  Future<bool> requestPermission() async => true;

  @override
  Future<bool> notificationsEnabled() async => true;

  @override
  Future<void> maybeNotify({
    required UpdateEvaluation evaluation,
    required UpdateStore store,
    required String language,
  }) async {
    notifyCount++;
  }
}

UpdateEvaluation _upToDate() {
  return const UpdateEvaluation(
    status: UpdateStatus.upToDate,
    trustedUtcMs: _nowMs,
    latestVersion: '0.1.0',
    downloadUrl: 'https://github.com/HM-dev3/Vesper/releases/latest',
  );
}

UpdateEvaluation _available({
  String version = '0.2.0',
  int remainingMs = 2 * 86400000,
}) {
  return UpdateEvaluation(
    status: UpdateStatus.updateAvailable,
    trustedUtcMs: _nowMs,
    deadlineUtcMs: _nowMs + remainingMs,
    latestVersion: version,
    downloadUrl:
        'https://github.com/HM-dev3/Vesper/releases/download/v$version/app.apk',
    notesEn: 'Performance and stability.',
    notesFaAf: 'کارایی و پایداری.',
    remainingMsValue: remainingMs,
  );
}

UpdateEvaluation _locked() {
  return const UpdateEvaluation(
    status: UpdateStatus.locked,
    trustedUtcMs: _nowMs,
    latestVersion: '0.2.0',
    downloadUrl: 'https://github.com/HM-dev3/Vesper/releases/latest',
  );
}

UpdateEvaluation _tamper() {
  return const UpdateEvaluation(
    status: UpdateStatus.tamperDetected,
    failure: 'certificate_mismatch',
    downloadUrl: 'https://github.com/HM-dev3/Vesper/releases/latest',
    platformOk: false,
    platformReason: 'certificate_mismatch',
  );
}

UpdateEvaluation _unverified(String failure) {
  return UpdateEvaluation(
    status: UpdateStatus.verificationRequired,
    failure: failure,
  );
}

UpdateGateController _controller({
  required FakeBackend backend,
  FakeClient? client,
  FakeNotifier? notifier,
}) {
  return UpdateGateController(
    store: MemoryUpdateStore(),
    client: client ?? FakeClient(),
    backend: backend,
    notifier: notifier ?? FakeNotifier(),
    versionProbe: () async => const AppVersion('0.1.0', 1),
  );
}

Future<Uri> _serve({
  String manifestBody = '{"latest_version":"0.2.0"}',
  String sigBody = 'c2ln\n',
  String? date,
  int status = 200,
  List<String>? requestPaths,
}) async {
  final server = await ServerSocket.bind(InternetAddress.loopbackIPv4, 0);
  addTearDown(server.close);
  server.listen((socket) {
    final buffer = <int>[];
    var responded = false;
    socket.listen((data) {
      buffer.addAll(data);
      final text = String.fromCharCodes(buffer);
      if (!text.contains('\r\n\r\n')) {
        return;
      }
      if (responded) {
        return;
      }
      responded = true;
      final requestLine = text.split('\r\n').first;
      final path = requestLine.split(' ').length > 1
          ? requestLine.split(' ')[1]
          : '/';
      requestPaths?.add(path);
      final signature = path.endsWith('.sig');
      final body = signature ? sigBody : manifestBody;
      final code = signature ? 200 : status;
      final reason = code == 200 ? 'OK' : 'Error';
      final builder = StringBuffer('HTTP/1.1 $code $reason\r\n');
      if (date != null) {
        builder.write('Date: $date\r\n');
      }
      builder.write('Content-Type: application/json\r\n');
      builder.write('Content-Length: ${utf8.encode(body).length}\r\n');
      builder.write('Connection: close\r\n\r\n');
      builder.write(body);
      socket.write(builder.toString());
      socket.destroy();
    });
  });
  return Uri.parse('http://127.0.0.1:${server.port}/vesper/version.json');
}

Future<void> _pumpSized(
  WidgetTester tester,
  Size size,
  Widget child, {
  bool dari = false,
  bool lifecycle = false,
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  AppLocale.set(dari ? 'fa_AF' : 'en');
  Widget surface = child;
  if (lifecycle) {
    final manager = AppLifecycleManager();
    addTearDown(manager.dispose);
    surface = ChangeNotifierProvider<AppLifecycleManager>.value(
      value: manager,
      child: child,
    );
  }
  await tester.pumpWidget(
    MaterialApp(
      theme: buildAppTheme(),
      home: Directionality(
        textDirection: dari ? TextDirection.rtl : TextDirection.ltr,
        child: surface,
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

void main() {
  setUpAll(() {
    HttpOverrides.global = null;
    SocialLinks.hydrate(_fixtureSocials, 'a' * 64);
  });

  tearDown(() {
    AppLocale.set('en');
    AppColors.setLight(false);
  });

  group('signed manifest client', () {
    test('fetches version.json and its sibling signature with the date', () async {
      final date = DateTime.utc(2026, 11, 20, 10, 30);
      final paths = <String>[];
      final uri = await _serve(
        manifestBody: '{"latest_version":"0.2.0"}',
        sigBody: 'c2ln\n',
        date: HttpDate.format(date),
        requestPaths: paths,
      );
      final outcome = await IoUpdateHttpClient(allowInsecure: true).fetch(
        uri.toString(),
      );
      expect(outcome.serverDateUtcMs, date.millisecondsSinceEpoch);
      expect(utf8.decode(outcome.manifestBytes), '{"latest_version":"0.2.0"}');
      expect(outcome.signatureB64, 'c2ln');
      expect(outcome.sourceUrl, uri.toString());
      expect(paths, contains('/vesper/version.json'));
      expect(paths, contains('/vesper/version.sig'));
    });

    test('rejects responses without a Date header', () async {
      final uri = await _serve();
      await expectLater(
        IoUpdateHttpClient(allowInsecure: true).fetch(uri.toString()),
        throwsA(
          isA<UpdateFetchException>().having(
            (error) => error.reason,
            'reason',
            'missing_date',
          ),
        ),
      );
    });

    test('rejects malformed Date headers', () async {
      final uri = await _serve(date: 'not-a-date');
      await expectLater(
        IoUpdateHttpClient(allowInsecure: true).fetch(uri.toString()),
        throwsA(
          isA<UpdateFetchException>().having(
            (error) => error.reason,
            'reason',
            'invalid_date',
          ),
        ),
      );
    });

    test('refuses cleartext endpoints unless explicitly allowed', () async {
      await expectLater(
        IoUpdateHttpClient(allowInsecure: false).fetch(
          'http://127.0.0.1:1/vesper/version.json',
        ),
        throwsA(
          isA<UpdateFetchException>().having(
            (error) => error.reason,
            'reason',
            'insecure_url',
          ),
        ),
      );
    });

    test('surfaces non-200 manifest responses', () async {
      final uri = await _serve(
        status: 503,
        date: HttpDate.format(DateTime.utc(2026, 12, 1)),
      );
      await expectLater(
        IoUpdateHttpClient(allowInsecure: true).fetch(uri.toString()),
        throwsA(
          isA<UpdateFetchException>().having(
            (error) => error.reason,
            'reason',
            'status_503',
          ),
        ),
      );
    });
  });

  group('native report mapping', () {
    test('maps every native gate status', () {
      expect(statusFromNative('verified'), UpdateStatus.upToDate);
      expect(statusFromNative('update_available'), UpdateStatus.updateAvailable);
      expect(statusFromNative('locked'), UpdateStatus.locked);
      expect(
        statusFromNative('offline_unverified'),
        UpdateStatus.verificationRequired,
      );
      expect(statusFromNative('tamper_detected'), UpdateStatus.tamperDetected);
      expect(statusFromNative('anything-else'), UpdateStatus.verificationRequired);
    });

    test('carries countdown, notes and download URL from Rust', () {
      final report = rust_models.GateReport(
        status: 'update_available',
        failure: null,
        latestVersion: '1.1.0',
        latestBuild: 2,
        releaseUtcMs: _nowMs,
        deadlineUtcMs: _nowMs + 604800000,
        trustedUtcMs: _nowMs,
        remainingMs: 518400000,
        daysLeft: 6,
        downloadUrl:
            'https://github.com/HM-dev3/Vesper/releases/download/v1.1.0/app.apk',
        releasePageUrl: 'https://github.com/HM-dev3/Vesper/releases/latest',
        notesEn: 'notes',
        notesFaAf: 'یادداشت',
        platformOk: true,
        platformReason: null,
        socialsDigest: 'a' * 64,
      );
      final evaluation = mapGateReport(report);
      expect(evaluation.status, UpdateStatus.updateAvailable);
      expect(evaluation.remainingMs, 518400000);
      expect(evaluation.latestVersion, '1.1.0');
      expect(evaluation.downloadUrl, contains('app.apk'));
      expect(evaluation.outdated, isTrue);
    });
  });

  group('gate service', () {
    test('passes fetched bytes straight to the native verifier', () async {
      final backend = FakeBackend(online: _available());
      final service = UpdateGateService(
        client: FakeClient(),
        backend: backend,
        manifestUrl: 'https://hasibm.com/vesper/version.json',
        currentVersion: '0.1.0',
        currentBuild: 1,
      );
      final evaluation = await service.verifyOnline();
      expect(evaluation.status, UpdateStatus.updateAvailable);
      expect(backend.lastCurrentVersion, '0.1.0');
    });

    test('offline evaluation delegates to the native anchors', () async {
      final backend = FakeBackend(offlineResult: _unverified('offline_expired'));
      final service = UpdateGateService(
        client: FakeClient(error: const UpdateFetchException('network')),
        backend: backend,
        manifestUrl: 'https://hasibm.com/vesper/version.json',
        currentVersion: '0.1.0',
      );
      final evaluation = await service.evaluateOffline();
      expect(evaluation.status, UpdateStatus.verificationRequired);
      expect(evaluation.failure, 'offline_expired');
    });
  });

  group('controller gate', () {
    testWidgets('offline fresh install stays ready without blocking UI', (
      tester,
    ) async {
      final controller = _controller(
        backend: FakeBackend(),
        client: FakeClient(error: const UpdateFetchException('network')),
      );
      await controller.start();
      expect(controller.phase, UpdateGatePhase.ready);
      expect(controller.countdown, isNull);
      controller.dispose();
    });

    testWidgets(
      'an online check with an update shows the banner state without a countdown',
      (tester) async {
        final controller = _controller(
          backend: FakeBackend(
            online: _available(remainingMs: 2 * 86400000),
          ),
        );
        await controller.start();
        expect(controller.phase, UpdateGatePhase.updateAvailable);
        expect(controller.countdown, isNull);
        controller.dispose();
      },
    );

    testWidgets('a locked report maps to updateAvailable without locking access', (
      tester,
    ) async {
      final controller = _controller(backend: FakeBackend(online: _locked()));
      await controller.start();
      expect(controller.phase, UpdateGatePhase.updateAvailable);
      expect(controller.countdown, isNull);
      controller.dispose();
    });

    testWidgets('a tampered platform shows the integrity phase', (tester) async {
      final controller = _controller(backend: FakeBackend(online: _tamper()));
      await controller.start();
      expect(controller.phase, UpdateGatePhase.tamperDetected);
      expect(controller.evaluation?.platformOk, isFalse);
      controller.dispose();
    });

    testWidgets('disabled gate stays ready without native checks', (
      tester,
    ) async {
      final controller = UpdateGateController(
        store: MemoryUpdateStore(),
        client: FakeClient(),
        backend: FakeBackend(),
        enabled: false,
      );
      await controller.start();
      expect(controller.phase, UpdateGatePhase.ready);
      controller.dispose();
    });

    testWidgets(
      'authorizes SocialLinks.digest on mismatch and locks on rejection',
      (tester) async {
        final backend = FakeBackend(
          online: UpdateEvaluation(
            status: UpdateStatus.upToDate,
            trustedUtcMs: _nowMs,
            latestVersion: '0.1.0',
            downloadUrl: 'https://github.com/HM-dev3/Vesper/releases/latest',
            socialsDigest: 'b' * 64,
          ),
          authorizeResult: false,
        );
        final controller = _controller(backend: backend);
        await controller.start();
        await tester.pump();
        expect(backend.authorizedDigests, [SocialLinks.digest]);
        expect(controller.phase, UpdateGatePhase.tamperDetected);
        controller.dispose();
      },
    );

    testWidgets(
      're-triggers notification when permission is granted after load',
      (tester) async {
        final notifier = FakeNotifier();
        final controller = _controller(
          backend: FakeBackend(online: _available(remainingMs: 2 * 86400000)),
          notifier: notifier,
        );
        await controller.start();
        await tester.pump();
        notifier.notifyCount = 0;
        controller.onNotificationsPermissionGranted();
        await tester.pump();
        expect(notifier.notifyCount, 1);
        controller.dispose();
      },
    );

    testWidgets(
      'UpdateGate renders child for locked and verificationRequired, and '
      'IntegrityAlertScreen only for tamperDetected',
      (tester) async {
        final prefs = PreferencesController(
          const rust_models.Preferences(
            adBlockDns: true,
            autoStealth: true,
            killSwitch: false,
            splitTunneling: false,
            tunnelMode: 'fastest',
            transportMode: 'proxy',
            manifestUrl: '',
            selectedNodeId: '',
            selectedPrivateId: '',
            excludedPackages: [],
            quicCompatibility: true,
            backgroundMotion: false,
            appLanguage: 'en',
            launchAtStartup: false,
            minimizeToTray: true,
            stealthMode: 'auto',
            regionalBypass: 'off',
          ),
          defaultManifestUrl: '',
        );
        for (final eval in [_locked(), _unverified('offline_expired')]) {
          final controller = _controller(
            backend: FakeBackend(online: eval, offlineResult: eval),
          );
          await controller.start();
          await _pumpSized(
            tester,
            const Size(412, 915),
            ChangeNotifierProvider<PreferencesController>.value(
              value: prefs,
              child: UpdateGate(
                controller: controller,
                child: const Scaffold(body: Text('home_content')),
              ),
            ),
            lifecycle: true,
          );
          expect(find.text('home_content'), findsOneWidget);
          expect(find.byType(IntegrityAlertScreen), findsNothing);
          controller.dispose();
        }

        final tamperController = _controller(
          backend: FakeBackend(online: _tamper()),
        );
        await tamperController.start();
        await _pumpSized(
          tester,
          const Size(412, 915),
          ChangeNotifierProvider<PreferencesController>.value(
            value: prefs,
            child: UpdateGate(
              controller: tamperController,
              child: const Scaffold(body: Text('home_content')),
            ),
          ),
          lifecycle: true,
        );
        expect(find.text('home_content'), findsNothing);
        expect(find.byType(IntegrityAlertScreen), findsOneWidget);
        tamperController.dispose();
      },
    );
  });

  group('countdown copy', () {
    test('notificationBody omits expiry and countdown copy', () {
      final enBody = const UpdateStrings(
        'en',
      ).notificationBody('1.1.0', const Duration(days: 2));
      final faBody = const UpdateStrings(
        'fa_AF',
      ).notificationBody('1.1.0', const Duration(days: 2));
      expect(enBody, 'Version 1.1.0 is ready. Update to receive it.');
      expect(enBody.toLowerCase(), isNot(contains('expire')));
      expect(enBody.toLowerCase(), isNot(contains('left')));
      expect(faBody, 'نسخه 1.1.0 آماده است. برای دریافت آن به‌روزرسانی کنید.');
      expect(faBody, isNot(contains('منقضی')));
      expect(faBody, isNot(contains('باقی')));
    });
    test('formats English and Dari durations', () {
      const en = UpdateStrings('en');
      const fa = UpdateStrings('fa_AF');
      const twoDays = Duration(days: 2, hours: 14, minutes: 5);
      const twoHours = Duration(hours: 2, minutes: 5);
      const twoMinutes = Duration(minutes: 2);
      expect(en.remainingPlain(twoDays), '2d 14h left');
      expect(fa.remainingPlain(twoDays), '2 روز و 14 ساعت باقی‌مانده');
      expect(en.remainingPillPlain(twoDays), '2d 14h left');
      expect(fa.remainingPillPlain(twoDays), '2 روز و 14 ساعت');
      expect(en.remainingPlain(twoHours), '2h 5m left');
      expect(fa.remainingPlain(twoHours), '2 ساعت و 5 دقیقه باقی‌مانده');
      expect(en.remainingPlain(twoMinutes), '2m left');
      expect(fa.remainingPlain(twoMinutes), '2 دقیقه باقی‌مانده');
      expect(
        en.remainingPlain(const Duration(seconds: 20)),
        '<1 min left',
      );
    });
  });

  group('update widgets', () {
    const sizes = [
      Size(360, 800),
      Size(412, 915),
      Size(840, 600),
      Size(1280, 800),
    ];

    Future<List<String>> pumpLock(
      WidgetTester tester,
      Size size, {
      required UpdateStrings strings,
      required bool light,
      bool dari = false,
      Future<bool> Function()? onUpdate,
    }) async {
      AppColors.setLight(light);
      final tapped = <String>[];
      await _pumpSized(
        tester,
        size,
        UpdateLockScreen(
          strings: strings,
          currentVersion: '0.1.0',
          latestVersion: '0.2.0',
          notes: strings.notes(
            notesEn: 'Faster connect and steadier DNS Shield.',
            notesFaAf: 'اتصال سریع‌تر و پایدارتر.',
          ),
          motion: false,
          onUpdate: onUpdate ?? () async => true,
          opener: (url) async {
            tapped.add(url);
            return true;
          },
        ),
        dari: dari,
        lifecycle: true,
      );
      return tapped;
    }

    for (final size in sizes) {
      for (final light in [false, true]) {
        for (final dari in [false, true]) {
          final label =
              '${size.width.toInt()}x${size.height.toInt()} '
              '${light ? 'light' : 'dark'} ${dari ? 'Dari' : 'English'}';

          testWidgets('warning banner fits $label', (tester) async {
            AppColors.setLight(light);
            await _pumpSized(
              tester,
              size,
              SizedBox(
                width: size.width > 600 ? 600 : size.width - 32,
                child: UpdateWarningBanner(
                  strings: UpdateStrings(dari ? 'fa_AF' : 'en'),
                  version: '1.1.0',
                  remaining: const Duration(days: 2, hours: 14),
                  notes: dari
                      ? 'اتصال سریع‌تر و پایدارتر.'
                      : 'Faster connect and steadier DNS Shield.',
                  onUpdate: () {},
                ),
              ),
              dari: dari,
            );
            if (dari) {
              expect(find.textContaining('1.1.0'), findsOneWidget);
              expect(find.textContaining('14 ساعت'), findsNothing);
              expect(find.textContaining('available'), findsNothing);
              expect(find.textContaining('left'), findsNothing);
            } else {
              expect(find.text('Update v1.1.0'), findsOneWidget);
              expect(find.textContaining('2d 14h left'), findsNothing);
            }
            expect(
              find.byKey(const Key('updateBannerAction')),
              findsOneWidget,
            );
            expect(tester.takeException(), isNull);
            _expectNoBannedHues(tester);
          });

          testWidgets('lock screen fits $label with tappable socials', (
            tester,
          ) async {
            final strings = UpdateStrings(dari ? 'fa_AF' : 'en');
            final tapped = await pumpLock(
              tester,
              size,
              strings: strings,
              light: light,
              dari: dari,
            );
            expect(find.text(strings.lockTitle), findsOneWidget);
            expect(find.text('v0.1.0  →  v0.2.0'), findsOneWidget);
            expect(
              find.byKey(const Key('updateLockAction')),
              findsOneWidget,
            );
            expect(find.byType(TextButton), findsNothing);
            final popScope = tester.widget<PopScope>(
              find.byType(PopScope),
            );
            expect(popScope.canPop, isFalse);
            for (final link in SocialLinks.all) {
              final finder = find.byKey(
                Key('lockSocial_${link.platform.name}'),
              );
              expect(finder, findsOneWidget);
              await tester.ensureVisible(finder);
              await tester.pump();
              await tester.tap(finder, warnIfMissed: false);
              await tester.pump();
            }
            expect(
              tapped,
              SocialLinks.all.map((link) => link.url).toList(),
            );
            if (dari) {
              expect(find.textContaining('Update'), findsNothing);
              expect(find.textContaining('required'), findsNothing);
              expect(find.textContaining('expired'), findsNothing);
            }
            expect(tester.takeException(), isNull);
            _expectNoBannedHues(tester);
          });
        }
      }
    }

    testWidgets('integrity alert shows only update and the six socials', (
      tester,
    ) async {
      for (final dari in [false, true]) {
        final strings = UpdateStrings(dari ? 'fa_AF' : 'en');
        final tapped = <String>[];
        await _pumpSized(
          tester,
          const Size(412, 915),
          IntegrityAlertScreen(
            strings: strings,
            motion: false,
            onUpdate: () async => true,
            opener: (url) async {
              tapped.add(url);
              return true;
            },
          ),
          dari: dari,
          lifecycle: true,
        );
        expect(find.text(strings.integrityTitle), findsOneWidget);
        expect(find.byKey(const Key('integrityUpdateAction')), findsOneWidget);
        for (final link in SocialLinks.all) {
          expect(
            find.byKey(Key('integritySocial_${link.platform.name}')),
            findsOneWidget,
          );
        }
        final popScope = tester.widget<PopScope>(find.byType(PopScope));
        expect(popScope.canPop, isFalse);
        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        expect(find.text(strings.integrityTitle), findsOneWidget);
        expect(tester.takeException(), isNull);
        _expectNoBannedHues(tester);
      }
    });

    testWidgets('lock screen blocks back navigation in both languages', (
      tester,
    ) async {
      for (final dari in [false, true]) {
        final strings = UpdateStrings(dari ? 'fa_AF' : 'en');
        await pumpLock(
          tester,
          const Size(412, 915),
          strings: strings,
          light: false,
          dari: dari,
        );
        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        expect(find.text(strings.lockTitle), findsOneWidget);
      }
    });

    testWidgets('lock screen reports a failed update link', (tester) async {
      await pumpLock(
        tester,
        const Size(360, 800),
        strings: const UpdateStrings('en'),
        light: false,
        onUpdate: () async => false,
      );
      final action = find.byKey(const Key('updateLockAction'));
      await tester.ensureVisible(action);
      await tester.pump();
      await tester.tap(action);
      await tester.pumpAndSettle();
      expect(find.text('Could not open the update link.'), findsOneWidget);
    });

    testWidgets('verification screen blocks entry in both languages', (
      tester,
    ) async {
      for (final dari in [false, true]) {
        final strings = UpdateStrings(dari ? 'fa_AF' : 'en');
        await _pumpSized(
          tester,
          const Size(360, 800),
          UpdateVerificationScreen(
            strings: strings,
            retrying: false,
            problem: 'unanchored',
            onRetry: () {},
          ),
          dari: dari,
        );
        expect(find.text(strings.verificationTitle), findsOneWidget);
        expect(find.byKey(const Key('updateRetryAction')), findsOneWidget);
        final popScope = tester.widget<PopScope>(find.byType(PopScope));
        expect(popScope.canPop, isFalse);
        await tester.binding.handlePopRoute();
        await tester.pumpAndSettle();
        expect(find.text(strings.verificationTitle), findsOneWidget);
        if (dari) {
          expect(find.textContaining('Verification'), findsNothing);
          expect(find.textContaining('Connect'), findsNothing);
        }
        expect(tester.takeException(), isNull);
        _expectNoBannedHues(tester);
      }
    });
  });
}
