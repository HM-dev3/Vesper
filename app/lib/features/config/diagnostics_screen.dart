import 'package:flutter/foundation.dart'
    show defaultTargetPlatform, debugPrint, TargetPlatform;
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:provider/provider.dart';

import '../../core/app_services.dart';
import '../../core/connection_diagnostics_service.dart';
import '../../core/directory_controller.dart';
import '../../core/firewall_controller.dart';
import '../../core/format.dart';
import '../../core/preferences_controller.dart';
import '../../core/tunnel_controller.dart';
import '../../src/rust/models.dart';
import '../../theme/app_colors.dart';
import '../../theme/app_typography.dart';
import '../../widgets/mono_controls.dart';
import '../../widgets/glass_button.dart';
import '../../widgets/glass_panel.dart';
import '../../widgets/obsidian_backdrop.dart';
import '../../l10n/v_text.dart';
import '../../l10n/app_locale.dart';

class DiagnosticsScreen extends StatefulWidget {
  const DiagnosticsScreen({
    super.key,
    this.autoRun = false,
    this.diagnosticsService,
  });

  final bool autoRun;
  final ConnectionDiagnosticsService? diagnosticsService;

  @override
  State<DiagnosticsScreen> createState() => _DiagnosticsScreenState();
}

class _DiagnosticsScreenState extends State<DiagnosticsScreen> {
  Diagnostics? _diagnostics;
  bool _running = false;
  bool _copied = false;
  bool _failed = false;
  String? _report;

  @override
  void initState() {
    super.initState();
    _load();
    if (widget.autoRun) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) {
          _runConnectionTest();
        }
      });
    }
  }

  Future<void> _runConnectionTest() async {
    if (_running) return;
    setState(() {
      _running = true;
      _copied = false;
      _failed = false;
    });
    try {
      final directory = context.read<DirectoryController>();
      final preferences = context.read<PreferencesController>();
      if (directory.manifest == null) {
        try {
          await directory.loadCached();
        } catch (_) {}
      }
      final manifest = directory.manifest;
      final allNodes = manifest == null
          ? const <dynamic>[]
          : manifest.locations.expand((bucket) => bucket.nodes).toList();
      final loadedNodes = manifest?.totalNodes ?? allNodes.length;
      final loadedStealth = allNodes
          .where((node) => node.stealthCapable)
          .length;
      final service =
          widget.diagnosticsService ?? ConnectionDiagnosticsService();
      final report = await service.run(
        nodes: allNodes.cast(),
        loadedNodes: loadedNodes,
        loadedStealth: loadedStealth,
        loadedSource: directory.load?.url ?? directory.configuredUrl,
        stealthMode: preferences.value.stealthMode,
        regionalBypass: preferences.value.regionalBypass,
      );
      if (!mounted) return;
      setState(() {
        _running = false;
        _report = report;
        _copied = true;
      });
      await Clipboard.setData(ClipboardData(text: report))
          .timeout(const Duration(seconds: 3));
    } catch (error) {
      debugPrint('Connection diagnostics failed: $error');
      if (!mounted) return;
      setState(() {
        _running = false;
        _failed = true;
      });
    }
  }

  Future<void> _copyReport() async {
    final report = _report;
    if (report == null) return;
    if (mounted) {
      setState(() => _copied = true);
    }
    await Clipboard.setData(ClipboardData(text: report))
        .timeout(const Duration(seconds: 3));
  }

  Widget _buildConnectionTestSection() {
    final report = _report;
    return MonoSection(
      title: 'Connection Test',
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          GlassButton(
            label: 'Run Connection Test & Copy Report',
            icon: Icons.network_check_rounded,
            variant: GlassButtonVariant.primary,
            expand: true,
            busy: _running,
            onPressed: _running ? null : _runConnectionTest,
          ),
          if (_running) ...[
            const SizedBox(height: 10),
            VText(
              'Running live 10-second connection test…',
              style: AppTypography.ui(
                11.5,
                FontWeight.w400,
                color: AppColors.textSecondary,
              ),
            ),
          ] else if (_failed) ...[
            const SizedBox(height: 10),
            VText(
              'Connection test failed — check network and retry.',
              style: AppTypography.ui(
                11.5,
                FontWeight.w400,
                color: AppColors.textSecondary,
              ),
            ),
          ],
          if (report != null) ...[
            const SizedBox(height: 12),
            Row(
              children: [
                Expanded(
                  child: GlassButton(
                    label: _copied ? 'Copied' : 'Copy Report',
                    icon: Icons.copy_rounded,
                    expand: true,
                    onPressed: _copyReport,
                  ),
                ),
                const SizedBox(width: 8),
                Expanded(
                  child: GlassButton(
                    label: 'Run Again',
                    expand: true,
                    onPressed: _running ? null : _runConnectionTest,
                  ),
                ),
              ],
            ),
            const SizedBox(height: 12),
            Container(
              width: double.infinity,
              padding: const EdgeInsets.all(14),
              decoration: liquidGlassDecoration(radius: 20),
              child: SelectableText(
                report,
                style: AppTypography.mono(size: 10.5, height: 1.35),
              ),
            ),
          ],
        ],
      ),
    );
  }

  Future<void> _load() async {
    try {
      final value = await context.read<AppServices>().diagnostics();
      if (mounted) {
        setState(() => _diagnostics = value);
      }
    } catch (error) {
      debugPrint('Diagnostics load failed: $error');
    }
  }

  @override
  Widget build(BuildContext context) {
    final tunnel = context.watch<TunnelController>();
    final directory = context.watch<DirectoryController>();
    final preferences = context.watch<PreferencesController>();
    final engine = tunnel.engine;
    final warp = tunnel.warp;
    final metrics = tunnel.metrics;
    final diagnostics = _diagnostics;
    return ObsidianBackdrop(
      child: Scaffold(
        backgroundColor: Colors.transparent,
        appBar: AppBar(
          backgroundColor: Colors.transparent,
          surfaceTintColor: Colors.transparent,
          elevation: 0,
          title: VText(
            'Diagnostics',
            style: AppTypography.ui(17, FontWeight.w700),
          ),
          actions: [
            GlassIconButton(
              tooltip: AppLocale.tr('Refresh diagnostics'),
              onPressed: _load,
              icon: Icons.refresh_rounded,
            ),
            const SizedBox(width: 8),
          ],
        ),
        body: SafeArea(
          top: false,
          child: SingleChildScrollView(
            padding: const EdgeInsetsDirectional.fromSTEB(20, 4, 20, 24),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                _buildConnectionTestSection(),
                MonoSection(
                  title: 'Engine',
                  child: Column(
                    children: [
                      _Row(
                        label: 'Tunnel engine',
                        value: engine == null
                            ? 'Unavailable'
                            : engine.available
                            ? 'v${engine.version}'
                            : 'Missing',
                      ),
                      _Row(
                        label: 'Engine checksum',
                        value: engine?.hashVerified == true
                            ? 'Verified'
                            : 'Not verified',
                      ),
                      _Row(
                        label: 'Transport',
                        value: defaultTargetPlatform == TargetPlatform.android
                            ? 'Android TUN'
                            : tunnel.status?.transport ?? '—',
                      ),
                      _Row(
                        label: 'Tunnel state',
                        value: tunnel.isConnected
                            ? 'Connected'
                            : tunnel.snapshot.phase.name,
                      ),
                      _Row(
                        label: 'Protocol',
                        value: tunnel.status?.protocol.isNotEmpty == true
                            ? tunnel.status!.protocol
                            : '—',
                      ),
                      _Row(
                        label: 'Stealth',
                        value:
                            tunnel.isConnected &&
                                (tunnel.status?.stealth ?? false)
                            ? 'Stealth · ${tunnel.status!.protocol}'
                            : preferences.value.stealthMode == 'stealth'
                            ? 'Stealth · armed'
                            : 'Auto',
                      ),
                      _Row(
                        label: 'Uptime',
                        value: metrics == null
                            ? '—'
                            : _duration(metrics.uptimeSecs),
                      ),
                      _Row(
                        label: 'Engine memory',
                        value: metrics == null
                            ? '—'
                            : formatBytes(metrics.memoryBytes),
                      ),
                      _Row(
                        label: 'Active connections',
                        value: metrics == null
                            ? '—'
                            : formatInteger(metrics.activeConnections),
                      ),
                      _Row(
                        label: 'Exit address',
                        value: tunnel.status?.exitIp ?? '—',
                        mono: true,
                      ),
                    ],
                  ),
                ),
                MonoSection(
                  title: 'Directory & identity',
                  child: Column(
                    children: [
                      _Row(
                        label: 'Directory key',
                        value: directory.load == null
                            ? '—'
                            : directory.load!.manifest.keyId,
                        mono: true,
                      ),
                      _Row(
                        label: 'Embedded key',
                        value: diagnostics?.embeddedKeyId ?? '—',
                        mono: true,
                      ),
                      _Row(
                        label: 'Cached manifest key',
                        value: diagnostics?.cachedManifestKeyId ?? '—',
                        mono: true,
                      ),
                      _Row(
                        label: 'Manifest fetched',
                        value: diagnostics?.cachedManifestFetchedAt == null
                            ? '—'
                            : formatTimestamp(
                                diagnostics!.cachedManifestFetchedAt!,
                              ),
                      ),
                    ],
                  ),
                ),
                MonoSection(
                  title: 'WARP',
                  child: Column(
                    children: [
                      _Row(
                        label: 'Registration',
                        value: warp?.enrolled == true
                            ? 'Enrolled'
                            : 'Not enrolled',
                      ),
                      _Row(
                        label: 'Backend',
                        value: warp?.enrolled == true ? warp!.backend : '—',
                      ),
                      _Row(
                        label: 'Endpoint',
                        value: warp?.enrolled == true ? warp!.endpoint : '—',
                        mono: true,
                      ),
                    ],
                  ),
                ),
                MonoSection(
                  title: 'Storage',
                  child: Column(
                    children: [
                      _Row(
                        label: 'Core version',
                        value: diagnostics?.coreVersion ?? '—',
                      ),
                      _Row(
                        label: 'SQLite',
                        value: diagnostics?.sqliteVersion ?? '—',
                      ),
                      _Row(
                        label: 'Database path',
                        value: diagnostics?.dbPath ?? '—',
                        mono: true,
                      ),
                      _Row(
                        label: 'Ping samples',
                        value: diagnostics == null
                            ? '—'
                            : formatInteger(diagnostics.pingSampleCount),
                      ),
                      _Row(
                        label: 'Last probe',
                        value: diagnostics?.lastProbeAt == null
                            ? '—'
                            : formatRelative(diagnostics!.lastProbeAt!),
                      ),
                    ],
                  ),
                ),
                MonoSection(
                  title: 'Preferences',
                  child: Column(
                    children: [
                      _Row(
                        label: 'Routing mode',
                        value: preferences.value.tunnelMode,
                      ),
                      _Row(
                        label: 'QUIC compatibility',
                        value: preferences.value.quicCompatibility
                            ? 'On'
                            : 'Off',
                      ),
                      _Row(
                        label: 'Auto-stealth',
                        value: preferences.value.autoStealth ? 'On' : 'Off',
                      ),
                      _Row(
                        label: 'Local domestic bypass',
                        value: preferences.value.regionalBypass == 'auto'
                            ? 'Auto'
                            : 'Off',
                      ),
                      _Row(
                        label: 'App Firewall',
                        value:
                            context
                                    .watch<FirewallController>()
                                    .restrictedCount ==
                                0
                            ? 'None'
                            : '${context.watch<FirewallController>().restrictedCount} apps restricted',
                      ),
                      _Row(
                        label: 'Split tunneling',
                        value: preferences.value.splitTunneling
                            ? '${preferences.value.excludedPackages.length} apps'
                            : 'Off',
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  String _duration(int seconds) {
    if (seconds < 60) {
      return '${seconds}s';
    }
    final minutes = seconds ~/ 60;
    if (minutes < 60) {
      return '${minutes}m ${seconds % 60}s';
    }
    return '${minutes ~/ 60}h ${minutes % 60}m';
  }
}

class _Row extends StatelessWidget {
  const _Row({required this.label, required this.value, this.mono = false});

  final String label;
  final String value;
  final bool mono;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(vertical: 9),
      decoration: BoxDecoration(
        border: Border(
          bottom: BorderSide(color: AppColors.hairline, width: 0.5),
        ),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Expanded(
            child: VText(
              label,
              style: AppTypography.ui(
                11.5,
                FontWeight.w400,
                color: AppColors.textMuted,
              ),
            ),
          ),
          const SizedBox(width: 12),
          Flexible(
            child: VText(
              value,
              textAlign: TextAlign.right,
              style: mono
                  ? AppTypography.mono(size: 10, color: AppColors.textSecondary)
                  : AppTypography.ui(
                      11.5,
                      FontWeight.w500,
                      color: AppColors.textSecondary,
                    ),
            ),
          ),
        ],
      ),
    );
  }
}
