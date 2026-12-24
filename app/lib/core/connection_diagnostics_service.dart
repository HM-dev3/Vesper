import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../src/rust/api.dart' as rust;
import '../src/rust/manifest.dart';
import 'android_vpn_bridge.dart';
import 'app_config.dart';

typedef DiagnosticPrepareFn = Future<String> Function({
  required List<EndpointNode> nodes,
  required String appVersion,
  required String osLabel,
  required String transportLabel,
  required int loadedNodes,
  required int loadedStealth,
  required String loadedSource,
  required String stealthMode,
  required String regionalBypass,
});

typedef DiagnosticDesktopProtocolsFn = Future<String> Function({
  required String planConfigJson,
  required String targetsJson,
});

typedef DiagnosticFormatReportFn = Future<String> Function({
  required String prepJson,
  required String resultsEnvelopeJson,
});

class ConnectionDiagnosticsService {
  ConnectionDiagnosticsService({
    this.methodChannel = const MethodChannel('com.vesper.vesper/vpn'),
    DiagnosticPrepareFn? prepareFn,
    DiagnosticDesktopProtocolsFn? desktopProtocolsFn,
    DiagnosticFormatReportFn? formatReportFn,
    this.isAndroidOverride,
    this.isWindowsOverride,
    this.directProbes,
  }) : _prepareFn = prepareFn ?? rust.diagnosticPrepare,
       _desktopProtocolsFn = desktopProtocolsFn ?? rust.diagnosticDesktopProtocols,
       _formatReportFn = formatReportFn ?? rust.diagnosticFormatReport;

  final MethodChannel methodChannel;
  final DiagnosticPrepareFn _prepareFn;
  final DiagnosticDesktopProtocolsFn _desktopProtocolsFn;
  final DiagnosticFormatReportFn _formatReportFn;
  final bool? isAndroidOverride;
  final bool? isWindowsOverride;
  final DirectProbeBindings? directProbes;

  Future<String> run({
    required List<EndpointNode> nodes,
    required int loadedNodes,
    required int loadedStealth,
    required String loadedSource,
    required String stealthMode,
    required String regionalBypass,
    String appVersion = AppConfig.version,
  }) async {
    final stopwatch = Stopwatch()..start();
    final isAndroid = isAndroidOverride ?? (!kIsWeb && Platform.isAndroid);
    final isWindows = isWindowsOverride ?? (!kIsWeb && Platform.isWindows);
    final probes = directProbes ?? DirectProbeBindings.instance;
    var probesHeld = false;
    if (isAndroid) {
      try {
        probesHeld = await probes.acquire();
      } catch (_) {}
    }
    try {
      final hostInfo = await _resolveHostInfo(isAndroid);
      final prepJson = await _prepareFn(
        nodes: nodes,
        appVersion: appVersion,
        osLabel: hostInfo.$1,
        transportLabel: hostInfo.$2,
        loadedNodes: loadedNodes,
        loadedStealth: loadedStealth,
        loadedSource: loadedSource,
        stealthMode: stealthMode,
        regionalBypass: regionalBypass,
      );
      final prep = (jsonDecode(prepJson) as Map).cast<String, dynamic>();
      final configJson = prep['planConfigJson']?.toString() ?? '{}';
      final targetsRaw = (prep['targets'] as List?) ?? const <dynamic>[];
      final targetsJson = jsonEncode(targetsRaw);

      final List<Map<String, dynamic>> results;
      if (isAndroid) {
        results = await _runAndroidTargets(targetsRaw, configJson, targetsJson);
      } else if (isWindows) {
        results = await _runDesktopTargets(targetsRaw, configJson, targetsJson);
      } else {
        results = [
          for (final target in targetsRaw)
            <String, dynamic>{
              'key': ((target as Map)['key'] ?? '').toString(),
              'detail': 'Protocol runner is supported on Android and Windows',
            },
        ];
      }

      final envelopeJson = jsonEncode(<String, dynamic>{
        'elapsedMs': stopwatch.elapsedMilliseconds,
        'results': results,
      });
      final report = await _formatReportFn(
        prepJson: prepJson,
        resultsEnvelopeJson: envelopeJson,
      );
      await _persistEvidenceCopy(report);
      debugPrint('VESPER_DIAG_REPORT_BEGIN\n$report\nVESPER_DIAG_REPORT_END');
      return report;
    } finally {
      if (isAndroid && probesHeld) {
        try {
          await probes.release();
        } catch (_) {}
      }
    }
  }

  Future<(String, String)> _resolveHostInfo(bool isAndroid) async {
    if (isAndroid) {
      try {
        final info = await methodChannel
            .invokeMethod<Map<dynamic, dynamic>>('diagnosticHostInfo')
            .timeout(const Duration(milliseconds: 1800));
        if (info != null) {
          final release = info['osRelease']?.toString() ?? '';
          final sdk = info['sdkInt']?.toString() ?? '';
          final transport = info['transport']?.toString() ?? 'unknown';
          final engine = info['engineVersion']?.toString() ?? '';
          final os = release.isNotEmpty
              ? 'Android $release${sdk.isNotEmpty ? ' (SDK $sdk)' : ''}'
              : 'Android';
          final transportLabel = _transportLabel(transport);
          final fullOs = engine.isNotEmpty ? '$os · libbox $engine' : os;
          return (fullOs, transportLabel);
        }
      } catch (_) {}
      return ('Android (${Platform.operatingSystemVersion})', 'unknown');
    }
    if (!kIsWeb && Platform.isWindows) {
      var transport = 'Windows host network';
      try {
        final interfaces = await NetworkInterface.list(
          type: InternetAddressType.IPv4,
          includeLoopback: false,
        ).timeout(const Duration(seconds: 1));
        final names = interfaces.map((i) => i.name.toLowerCase()).join(' ');
        if (names.contains('wi-fi') || names.contains('wlan') || names.contains('wireless')) {
          transport = 'Wi-Fi';
        } else if (names.contains('ethernet')) {
          transport = 'Ethernet';
        }
      } catch (_) {}
      return ('${Platform.operatingSystem} (${Platform.operatingSystemVersion})', transport);
    }
    return ('${Platform.operatingSystem} (${Platform.operatingSystemVersion})', 'host');
  }

  String _transportLabel(String raw) {
    return switch (raw.toLowerCase()) {
      'wifi' || 'wlan' => 'Wi-Fi',
      'mobile' || 'cell' || 'cellular' => 'Mobile Data',
      'ethernet' || 'eth' => 'Ethernet',
      _ => raw,
    };
  }

  Future<List<Map<String, dynamic>>> _runAndroidTargets(
    List<dynamic> targets,
    String configJson,
    String targetsJson,
  ) async {
    var rawRows = <Map<String, dynamic>>[];
    String? runnerFailure;
    try {
      final result = await methodChannel
          .invokeMethod<List<dynamic>>('runProtocolDiagnostics', <String, dynamic>{
            'configJson': configJson,
            'targetsJson': targetsJson,
          })
          .timeout(const Duration(seconds: 12));
      rawRows = (result ?? const <dynamic>[])
          .whereType<Map>()
          .map((m) => m.map((k, v) => MapEntry(k.toString(), v)))
          .toList();
    } catch (error) {
      runnerFailure = 'Android protocol channel failed: $error';
    }

    final byKey = <String, Map<String, dynamic>>{};
    for (final row in rawRows) {
      final key = row['key']?.toString() ?? '';
      if (key == '__runner_error__') {
        runnerFailure = row['detail']?.toString() ?? 'Android runner failed';
      } else if (key.isNotEmpty) {
        byKey[key] = row;
      }
    }
    return [
      for (final target in targets)
        if (byKey.containsKey(((target as Map)['key'] ?? '').toString()))
          byKey[(target)['key'].toString()]!
        else
          <String, dynamic>{
            'key': (target)['key']?.toString() ?? '',
            'detail': runnerFailure ?? 'Android protocol runner returned no result for this row',
          },
    ];
  }

  Future<List<Map<String, dynamic>>> _runDesktopTargets(
    List<dynamic> targets,
    String configJson,
    String targetsJson,
  ) async {
    var rawRows = <Map<String, dynamic>>[];
    String? runnerFailure;
    try {
      final resultJson = await _desktopProtocolsFn(
        planConfigJson: configJson,
        targetsJson: targetsJson,
      );
      final decoded = jsonDecode(resultJson) as List? ?? const <dynamic>[];
      rawRows = decoded
          .whereType<Map>()
          .map((m) => m.map((k, v) => MapEntry(k.toString(), v)))
          .toList();
    } catch (error) {
      runnerFailure = 'Desktop sing-box diagnostic runner failed: $error';
    }

    final byKey = <String, Map<String, dynamic>>{};
    for (final row in rawRows) {
      final key = row['key']?.toString() ?? '';
      if (key.isNotEmpty) byKey[key] = row;
    }
    return [
      for (final target in targets)
        if (byKey.containsKey(((target as Map)['key'] ?? '').toString()))
          byKey[(target)['key'].toString()]!
        else
          <String, dynamic>{
            'key': (target)['key']?.toString() ?? '',
            'detail': runnerFailure ?? 'Desktop protocol runner returned no result for this row',
          },
    ];
  }

  Future<void> _persistEvidenceCopy(String report) async {
    try {
      final file = File(
        '${Directory.systemTemp.path}${Platform.pathSeparator}vesper_last_diagnostic_report.txt',
      );
      await file.writeAsString(report, flush: true);
    } catch (_) {}
  }
}
