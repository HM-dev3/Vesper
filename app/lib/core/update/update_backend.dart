import '../../src/rust/api.dart' as rust_api;
import '../../src/rust/models.dart' as rust_models;
import 'update_models.dart';

abstract interface class GateBackend {
  Future<String> manifestUrl();

  Future<bool> authorize(String digestHex);

  Future<UpdateEvaluation> verify(
    UpdateFetchOutcome outcome, {
    required String currentVersion,
    int? currentBuild,
    required bool preferWindowsDownload,
    required bool allowDevOrigin,
  });

  Future<UpdateEvaluation> offline({
    required String currentVersion,
    int? currentBuild,
    required bool preferWindowsDownload,
  });
}

class RustGateBackend implements GateBackend {
  const RustGateBackend();

  @override
  Future<String> manifestUrl() => rust_api.updateManifestUrl();

  @override
  Future<bool> authorize(String digestHex) {
    return rust_api.socialsAuthorize(digest: digestHex);
  }

  @override
  Future<UpdateEvaluation> verify(
    UpdateFetchOutcome outcome, {
    required String currentVersion,
    int? currentBuild,
    required bool preferWindowsDownload,
    required bool allowDevOrigin,
  }) async {
    final report = await rust_api.gateVerify(
      manifest: outcome.manifestBytes,
      signatureB64: outcome.signatureB64,
      httpDateUtcMs: outcome.serverDateUtcMs,
      sourceUrl: outcome.sourceUrl,
      currentVersion: currentVersion,
      currentBuild: currentBuild,
      preferWindowsDownload: preferWindowsDownload,
      allowDevOrigin: allowDevOrigin,
    );
    return mapGateReport(report);
  }

  @override
  Future<UpdateEvaluation> offline({
    required String currentVersion,
    int? currentBuild,
    required bool preferWindowsDownload,
  }) async {
    final report = await rust_api.gateOffline(
      currentVersion: currentVersion,
      currentBuild: currentBuild,
      preferWindowsDownload: preferWindowsDownload,
    );
    return mapGateReport(report);
  }
}

UpdateStatus statusFromNative(String id) {
  return switch (id) {
    'verified' => UpdateStatus.upToDate,
    'update_available' => UpdateStatus.updateAvailable,
    'locked' => UpdateStatus.locked,
    'tamper_detected' => UpdateStatus.tamperDetected,
    _ => UpdateStatus.verificationRequired,
  };
}

UpdateEvaluation mapGateReport(rust_models.GateReport report) {
  return UpdateEvaluation(
    status: statusFromNative(report.status),
    failure: report.failure,
    trustedUtcMs: report.trustedUtcMs,
    deadlineUtcMs: report.deadlineUtcMs,
    latestVersion: report.latestVersion,
    latestBuild: report.latestBuild,
    downloadUrl: report.downloadUrl,
    releasePageUrl: report.releasePageUrl,
    notesEn: report.notesEn,
    notesFaAf: report.notesFaAf,
    remainingMsValue: report.remainingMs,
    platformOk: report.platformOk,
    platformReason: report.platformReason,
    socialsDigest: report.socialsDigest,
  );
}
