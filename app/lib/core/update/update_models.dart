enum UpdateStatus {
  upToDate,
  updateAvailable,
  locked,
  verificationRequired,
  tamperDetected,
}

class UpdateFetchOutcome {
  const UpdateFetchOutcome({
    required this.manifestBytes,
    required this.signatureB64,
    required this.serverDateUtcMs,
    required this.sourceUrl,
  });

  final List<int> manifestBytes;
  final String signatureB64;
  final int serverDateUtcMs;
  final String sourceUrl;
}

class StoredUpdateState {
  const StoredUpdateState({
    this.lastNotifiedVersion,
    this.notified3dVersion,
    this.notified24hVersion,
    this.notifiedLockVersion,
    this.language,
  });

  final String? lastNotifiedVersion;
  final String? notified3dVersion;
  final String? notified24hVersion;
  final String? notifiedLockVersion;
  final String? language;

  StoredUpdateState copyWith({
    String? lastNotifiedVersion,
    String? notified3dVersion,
    String? notified24hVersion,
    String? notifiedLockVersion,
    String? language,
  }) {
    return StoredUpdateState(
      lastNotifiedVersion: lastNotifiedVersion ?? this.lastNotifiedVersion,
      notified3dVersion: notified3dVersion ?? this.notified3dVersion,
      notified24hVersion: notified24hVersion ?? this.notified24hVersion,
      notifiedLockVersion: notifiedLockVersion ?? this.notifiedLockVersion,
      language: language ?? this.language,
    );
  }
}

class UpdateEvaluation {
  const UpdateEvaluation({
    required this.status,
    this.failure,
    this.trustedUtcMs,
    this.deadlineUtcMs,
    this.latestVersion,
    this.latestBuild,
    this.downloadUrl,
    this.releasePageUrl,
    this.notesEn,
    this.notesFaAf,
    this.remainingMsValue,
    this.platformOk = true,
    this.platformReason,
    this.socialsDigest,
  });

  final UpdateStatus status;
  final String? failure;
  final int? trustedUtcMs;
  final int? deadlineUtcMs;
  final String? latestVersion;
  final int? latestBuild;
  final String? downloadUrl;
  final String? releasePageUrl;
  final String? notesEn;
  final String? notesFaAf;
  final int? remainingMsValue;
  final bool platformOk;
  final String? platformReason;
  final String? socialsDigest;

  bool get outdated =>
      status == UpdateStatus.updateAvailable || status == UpdateStatus.locked;

  int? get remainingMs => remainingMsValue;
}
