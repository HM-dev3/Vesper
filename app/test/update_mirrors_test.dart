import 'dart:async';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:vesper/core/app_config.dart';
import 'package:vesper/core/update/update_backend.dart';
import 'package:vesper/core/update/update_client.dart';
import 'package:vesper/core/update/update_gate_service.dart';
import 'package:vesper/core/update/update_models.dart';

class _FakeClient implements UpdateHttpClient {
  _FakeClient(this.behavior);

  final Future<UpdateFetchOutcome> Function(String url) behavior;
  final List<String> fetched = <String>[];

  @override
  Future<UpdateFetchOutcome> fetch(String url) {
    fetched.add(url);
    return behavior(url);
  }
}

class _FakeBackend implements GateBackend {
  final List<String> verifiedUrls = <String>[];

  @override
  Future<String> manifestUrl() async => 'https://hasibm.com/vesper/version.json';

  @override
  Future<bool> authorize(String digestHex) async => true;

  @override
  Future<UpdateEvaluation> verify(
    UpdateFetchOutcome outcome, {
    required String currentVersion,
    int? currentBuild,
    required bool preferWindowsDownload,
    required bool allowDevOrigin,
  }) async {
    verifiedUrls.add(outcome.sourceUrl);
    return UpdateEvaluation(
      status: UpdateStatus.upToDate,
      trustedUtcMs: outcome.serverDateUtcMs,
      latestVersion: '1.1.0',
      latestBuild: 2,
    );
  }

  @override
  Future<UpdateEvaluation> offline({
    required String currentVersion,
    int? currentBuild,
    required bool preferWindowsDownload,
  }) async {
    return const UpdateEvaluation(status: UpdateStatus.verificationRequired);
  }
}

UpdateFetchOutcome _ok(String url) => UpdateFetchOutcome(
  manifestBytes: utf8.encode('{"latest_version":"1.1.0"}'),
  signatureB64: 'c2ln',
  serverDateUtcMs: 1798046062000,
  sourceUrl: url,
);

UpdateGateService _service(
  _FakeClient client,
  _FakeBackend backend,
  List<String> urls, {
  Duration mirrorTimeout = const Duration(milliseconds: 300),
}) {
  return UpdateGateService(
    client: client,
    backend: backend,
    manifestUrl: urls.first,
    currentVersion: '1.1.0',
    currentBuild: 2,
    mirrorUrls: urls.skip(1).toList(),
    mirrorTimeout: mirrorTimeout,
    totalBudget: const Duration(seconds: 5),
  );
}

void main() {
  test('AppConfig exposes the exact four directory mirrors and six version mirrors', () {
    expect(AppConfig.manifestMirrors, <String>[
      'https://hasibm.com/vesper/manifest.json',
      'https://hm-dev3.github.io/Vesper/manifest.json',
      'https://raw.githubusercontent.com/HM-dev3/Vesper/gh-pages/manifest.json',
      'https://cdn.jsdelivr.net/gh/HM-dev3/Vesper@gh-pages/manifest.json',
    ]);
    expect(AppConfig.versionMirrors.length, 6);
    expect(AppConfig.versionMirrors[0], 'https://hasibm.com/vesper/version.json');
    expect(AppConfig.versionMirrors[1], 'https://hm-dev3.github.io/Vesper/version.json');
    expect(
      AppConfig.versionMirrors[2],
      'https://raw.githubusercontent.com/HM-dev3/Vesper/gh-pages/version.json',
    );
    expect(
      AppConfig.versionMirrors[3],
      'https://cdn.jsdelivr.net/gh/HM-dev3/Vesper@gh-pages/version.json',
    );
    expect(
      AppConfig.versionMirrors[4],
      'https://raw.githubusercontent.com/HM-dev3/Vesper/main/version.json',
    );
    expect(AppConfig.versionMirrors[4], isNot(startsWith('https://hasibm.com')));
  });

  test('version.json mirror chain skips 3 broken mirrors and uses the fourth mirror', () async {
    final urls = <String>[
      'https://m1.example/version.json',
      'https://m2.example/version.json',
      'https://m3.example/version.json',
      'https://m4.example/version.json',
    ];
    final client = _FakeClient((url) async {
      if (url != urls[3]) {
        throw const UpdateFetchException('status_404');
      }
      return _ok(url);
    });
    final backend = _FakeBackend();
    final service = _service(client, backend, urls);

    final result = await service.verifyOnline();
    expect(result.status, UpdateStatus.upToDate);
    expect(client.fetched, urls);
    expect(backend.verifiedUrls, <String>[urls[3]]);
    expect(service.lastSourceUrl, urls[3]);
    expect(service.lastMirrorErrors.length, 3);
    expect(service.lastMirrorErrors[0], contains('status_404'));
  });

  test('version.json mirror timeout falls back to next mirror without hanging', () async {
    final urls = <String>[
      'https://slow.example/version.json',
      'https://fast.example/version.json',
    ];
    final hanging = Completer<UpdateFetchOutcome>();
    final client = _FakeClient((url) {
      if (url == urls.first) return hanging.future;
      return Future<UpdateFetchOutcome>.value(_ok(url));
    });
    final service = _service(
      client,
      _FakeBackend(),
      urls,
      mirrorTimeout: const Duration(milliseconds: 60),
    );

    final sw = Stopwatch()..start();
    final result = await service.verifyOnline();
    expect(result.status, UpdateStatus.upToDate);
    expect(sw.elapsedMilliseconds, lessThan(1500));
    expect(service.lastMirrorErrors.single, contains('timeout'));
  });

  test('all version.json mirrors failing records exact per-mirror errors and offline eval stays non-blocking', () async {
    final urls = <String>[
      'https://a.example/version.json',
      'https://b.example/version.json',
    ];
    final client = _FakeClient((url) async {
      throw UpdateFetchException(url.contains('a.example') ? 'timeout' : 'status_503');
    });
    final service = _service(client, _FakeBackend(), urls);

    await expectLater(service.verifyOnline(), throwsA(isA<UpdateFetchException>()));
    expect(service.lastMirrorErrors.length, 2);
    expect(service.lastMirrorErrors[0], contains('a.example'));
    expect(service.lastMirrorErrors[0], contains('timeout'));
    expect(service.lastMirrorErrors[1], contains('status_503'));

    final offline = await service.evaluateOffline();
    expect(offline.status, UpdateStatus.verificationRequired);
  });
}
