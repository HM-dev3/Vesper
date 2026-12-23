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
  });

  final UpdateHttpClient client;
  final GateBackend backend;
  final String manifestUrl;
  final String currentVersion;
  final int? currentBuild;
  final bool preferWindowsDownload;
  final bool allowDevOrigin;

  Future<UpdateEvaluation> verifyOnline() async {
    final outcome = await client.fetch(manifestUrl);
    return backend.verify(
      outcome,
      currentVersion: currentVersion,
      currentBuild: currentBuild,
      preferWindowsDownload: preferWindowsDownload,
      allowDevOrigin: allowDevOrigin,
    );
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
