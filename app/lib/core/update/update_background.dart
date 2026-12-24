import 'dart:async';
import 'dart:io';
import 'dart:ui' show DartPluginRegistrant;

import 'package:flutter/foundation.dart';
import 'package:package_info_plus/package_info_plus.dart';
import 'package:workmanager/workmanager.dart';

import '../app_config.dart';
import '../../src/rust/api.dart' as rust_api;
import '../../src/rust/frb_generated.dart';
import 'update_backend.dart';
import 'update_client.dart';
import 'update_gate_service.dart';
import 'update_models.dart';
import 'update_notifier.dart';
import 'update_store.dart';

const String kUpdateCheckTask = 'vesper_update_check';

String _androidAppDataDir() {
  final cache = Directory.systemTemp;
  final appRoot = cache.parent;
  return '${appRoot.path}${Platform.pathSeparator}files'
      '${Platform.pathSeparator}vesper';
}

@pragma('vm:entry-point')
void updateCheckDispatcher() {
  Workmanager().executeTask((task, inputData) async {
    debugPrint('Vesper update check started');
    DartPluginRegistrant.ensureInitialized();
    try {
      await RustLib.init();
      await rust_api.initCore(appDataDir: _androidAppDataDir());
      final info = await PackageInfo.fromPlatform();
      const backend = RustGateBackend();
      final manifestUrl = kDefaultUpdateUrl.isNotEmpty
          ? kDefaultUpdateUrl
          : await backend.manifestUrl();
      final service = UpdateGateService(
        client: IoUpdateHttpClient(),
        backend: backend,
        manifestUrl: manifestUrl,
        mirrorUrls: kDefaultUpdateUrl.isEmpty &&
                manifestUrl == AppConfig.versionMirrors.first
            ? AppConfig.versionMirrors
            : const <String>[],
        currentVersion: info.version,
        currentBuild: int.tryParse(info.buildNumber),
        allowDevOrigin: kUpdateInsecureAllowed,
      );
      UpdateEvaluation evaluation;
      try {
        evaluation = await service.verifyOnline();
      } catch (_) {
        evaluation = await service.evaluateOffline();
      }
      debugPrint('Vesper update check: ${evaluation.status}');
      final language =
          (await SecureUpdateStore().read()).language ?? 'en';
      await UpdateNotifier().maybeNotify(
        evaluation: evaluation,
        store: SecureUpdateStore(),
        language: language,
      );
    } catch (error, stackTrace) {
      debugPrint('Vesper update check failed: $error\n$stackTrace');
    }
    return true;
  });
}

Future<void> registerUpdateBackgroundCheck() async {
  await Workmanager().initialize(updateCheckDispatcher);
  await Workmanager().registerPeriodicTask(
    kUpdateCheckTask,
    kUpdateCheckTask,
    frequency: kUpdateCheckFrequency,
    initialDelay: kUpdateCheckInitialDelay,
    constraints: Constraints(networkType: NetworkType.connected),
    existingWorkPolicy: ExistingPeriodicWorkPolicy.keep,
  );
}
