import 'dart:async';

import 'update_backend.dart';
import 'update_client.dart';
import 'update_models.dart';

class UpdateGateService {
  UpdateGateService({
    required this.client,
    required this.backend,
    required this.manifestUrl,
    required this.currentVersion,
    this.currentBuild,
    this.preferWindowsDownload = false,
    this.allowDevOrigin = false,
    this.mirrorUrls = const <String>[],
    this.mirrorTimeout = const Duration(seconds: 4),
    this.totalBudget = const Duration(seconds: 14),
  });

  final UpdateHttpClient client;
  final GateBackend backend;
  final String manifestUrl;
  final String currentVersion;
  final int? currentBuild;
  final bool preferWindowsDownload;
  final bool allowDevOrigin;
  final List<String> mirrorUrls;
  final Duration mirrorTimeout;
  final Duration totalBudget;

  List<String> _lastMirrorErrors = <String>[];
  String? _lastSourceUrl;

  List<String> get lastMirrorErrors => List<String>.unmodifiable(_lastMirrorErrors);
  String? get lastSourceUrl => _lastSourceUrl;

  Future<UpdateEvaluation> verifyOnline() async {
    final chain = <String>[
      manifestUrl,
      for (final url in mirrorUrls)
        if (url != manifestUrl) url,
    ];
    final errors = <String>[];
    final sw = Stopwatch()..start();
    for (final url in chain) {
      if (errors.isNotEmpty && sw.elapsed >= totalBudget) {
        errors.add('total mirror budget exceeded after ${sw.elapsedMilliseconds} ms');
        break;
      }
      try {
        final outcome = await client.fetch(url).timeout(mirrorTimeout);
        final evaluation = await backend.verify(
          outcome,
          currentVersion: currentVersion,
          currentBuild: currentBuild,
          preferWindowsDownload: preferWindowsDownload,
          allowDevOrigin: allowDevOrigin,
        );
        _lastMirrorErrors = errors;
        _lastSourceUrl = url;
        return evaluation;
      } on TimeoutException {
        errors.add('$url -> timeout');
      } on UpdateFetchException catch (error) {
        errors.add('$url -> ${error.reason}');
      } catch (error) {
        errors.add('$url -> $error');
      }
    }
    _lastMirrorErrors = errors;
    throw UpdateFetchException('all_mirrors_failed (${errors.length})');
  }

  Future<UpdateEvaluation> evaluateOffline() {
    return backend.offline(
      currentVersion: currentVersion,
      currentBuild: currentBuild,
      preferWindowsDownload: preferWindowsDownload,
    );
  }

  Future<UpdateEvaluation> snapshot() => evaluateOffline();
}
