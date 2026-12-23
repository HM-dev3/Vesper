import 'dart:async';
import 'dart:io';

import 'package:flutter_local_notifications/flutter_local_notifications.dart';

import '../app_config.dart';
import 'update_models.dart';
import 'update_store.dart';
import 'update_strings.dart';

class UpdateNotifier {
  UpdateNotifier({FlutterLocalNotificationsPlugin? plugin})
    : _plugin = plugin ?? FlutterLocalNotificationsPlugin();

  final FlutterLocalNotificationsPlugin _plugin;
  bool _initialized = false;
  Future<void>? _initFuture;

  static const String channelId = 'vesper_updates';
  static const int _availableNotificationId = 0x565051;

  Future<void> initialize({void Function(String payload)? onPayload}) async {
    if (_initialized) {
      return;
    }
    final pending = _initFuture;
    if (pending != null) {
      await pending;
      return;
    }
    final completer = Completer<void>();
    _initFuture = completer.future;
    try {
      final settings = InitializationSettings(
        android: Platform.isAndroid
            ? const AndroidInitializationSettings('@drawable/ic_vesper_tile')
            : null,
        windows: Platform.isWindows
            ? const WindowsInitializationSettings(
                appName: 'Vesper',
                appUserModelId: kWindowsAppUserModelId,
                guid: kWindowsToastActivatorGuid,
              )
            : null,
      );
      await _plugin.initialize(
        settings: settings,
        onDidReceiveNotificationResponse: (response) {
          final payload = response.payload;
          if (payload != null && payload.isNotEmpty) {
            onPayload?.call(payload);
          }
        },
      );
      _initialized = true;
      completer.complete();
    } catch (error, stackTrace) {
      _initFuture = null;
      completer.completeError(error, stackTrace);
      rethrow;
    }
  }

  Future<String?> launchPayload() async {
    try {
      final details = await _plugin.getNotificationAppLaunchDetails();
      if (details == null || !details.didNotificationLaunchApp) {
        return null;
      }
      return details.notificationResponse?.payload;
    } catch (_) {
      return null;
    }
  }

  Future<bool> requestPermission() async {
    if (!Platform.isAndroid) {
      return true;
    }
    try {
      final android = _plugin
          .resolvePlatformSpecificImplementation<
            AndroidFlutterLocalNotificationsPlugin
          >();
      return await android?.requestNotificationsPermission() ?? false;
    } catch (_) {
      return false;
    }
  }

  Future<bool> notificationsEnabled() async {
    if (!Platform.isAndroid) {
      return true;
    }
    try {
      final android = _plugin
          .resolvePlatformSpecificImplementation<
            AndroidFlutterLocalNotificationsPlugin
          >();
      return await android?.areNotificationsEnabled() ?? false;
    } catch (_) {
      return false;
    }
  }

  Future<void> maybeNotify({
    required UpdateEvaluation evaluation,
    required UpdateStore store,
    required String language,
  }) async {
    if (!Platform.isAndroid && !Platform.isWindows) {
      return;
    }
    if (evaluation.status != UpdateStatus.updateAvailable &&
        evaluation.status != UpdateStatus.locked) {
      return;
    }
    if (!await notificationsEnabled()) {
      return;
    }
    final version = evaluation.latestVersion;
    if (version == null || version.isEmpty) {
      return;
    }
    final strings = UpdateStrings.of(language);
    final stored = await store.read();
    if (stored.lastNotifiedVersion == version) {
      return;
    }
    try {
      await initialize();
      if (Platform.isAndroid) {
        final android = _plugin
            .resolvePlatformSpecificImplementation<
              AndroidFlutterLocalNotificationsPlugin
            >();
        await android?.createNotificationChannel(
          AndroidNotificationChannel(
            channelId,
            strings.channelName,
            description: strings.channelDescription,
            importance: Importance.high,
          ),
        );
      }
      final title = strings.notificationTitle;
      final body = strings.notificationBody(version, null);
      await _plugin.show(
        id: _availableNotificationId,
        title: title,
        body: body,
        notificationDetails: NotificationDetails(
          android: Platform.isAndroid
              ? AndroidNotificationDetails(
                  channelId,
                  strings.channelName,
                  channelDescription: strings.channelDescription,
                  importance: Importance.high,
                  priority: Priority.high,
                  onlyAlertOnce: true,
                  autoCancel: true,
                )
              : null,
          windows: Platform.isWindows
              ? const WindowsNotificationDetails()
              : null,
        ),
        payload: evaluation.downloadUrl,
      );
      await store.update(
        (state) => state.copyWith(lastNotifiedVersion: version),
      );
    } catch (_) {}
  }
}
