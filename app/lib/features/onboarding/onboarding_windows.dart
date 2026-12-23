import 'dart:io';

import 'package:flutter_local_notifications/flutter_local_notifications.dart';
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import '../../core/app_config.dart';
import '../../core/windows_controller.dart';
import '../../l10n/app_locale.dart';
import '../../l10n/v_text.dart';
import '../../theme/app_colors.dart';
import '../../theme/app_typography.dart';
import '../../widgets/glass_panel.dart';

typedef WindowsSetupProbe = Future<bool> Function();

class WindowsSetupPanel extends StatefulWidget {
  const WindowsSetupPanel({
    super.key,
    this.serviceProbe,
    this.firewallProbe,
    this.notificationsProbe,
  });

  final WindowsSetupProbe? serviceProbe;
  final WindowsSetupProbe? firewallProbe;
  final WindowsSetupProbe? notificationsProbe;

  @override
  State<WindowsSetupPanel> createState() => _WindowsSetupPanelState();
}

class _WindowsSetupPanelState extends State<WindowsSetupPanel> {
  bool _serviceActive = false;
  bool _firewallReady = false;
  bool _notificationsReady = false;
  bool _elevated = false;
  bool _launchAtStartup = false;
  bool _busyStartup = false;
  bool _probed = false;

  @override
  void initState() {
    super.initState();
    _probe();
  }

  Future<void> _probe() async {
    final controller = context.read<WindowsController>();
    try {
      await controller.refresh();
    } catch (_) {}
    final service = await _probeService();
    final firewall = await _probeFirewall();
    final notifications = await _probeNotifications();
    if (!mounted) {
      return;
    }
    setState(() {
      _serviceActive = service;
      _firewallReady = firewall;
      _notificationsReady = notifications;
      _elevated = controller.elevated;
      _launchAtStartup = controller.status?.launchAtStartup ?? false;
      _probed = true;
    });
  }

  Future<bool> _probeService() async {
    final probe = widget.serviceProbe;
    if (probe != null) {
      return probe();
    }
    try {
      final result = await Process.run('sc', ['query', 'VesperCoreService']);
      return result.exitCode == 0 &&
          '${result.stdout}'.toUpperCase().contains('RUNNING');
    } catch (_) {
      return false;
    }
  }

  Future<bool> _probeFirewall() async {
    final probe = widget.firewallProbe;
    if (probe != null) {
      return probe();
    }
    try {
      final result = await Process.run('sc', ['query', 'MpsSvc']);
      return result.exitCode == 0 &&
          '${result.stdout}'.toUpperCase().contains('RUNNING');
    } catch (_) {
      return false;
    }
  }

  Future<bool> _probeNotifications() async {
    final probe = widget.notificationsProbe;
    if (probe != null) {
      return probe();
    }
    try {
      final plugin = FlutterLocalNotificationsPlugin();
      return await plugin.initialize(
            settings: const InitializationSettings(
              windows: WindowsInitializationSettings(
                appName: 'Vesper',
                appUserModelId: kWindowsAppUserModelId,
                guid: kWindowsToastActivatorGuid,
              ),
            ),
          ) ??
          false;
    } catch (_) {
      return false;
    }
  }

  Future<void> _toggleStartup() async {
    if (_busyStartup) {
      return;
    }
    setState(() => _busyStartup = true);
    final controller = context.read<WindowsController>();
    final target = !_launchAtStartup;
    var applied = _launchAtStartup;
    try {
      applied = await controller.setLaunchAtStartup(target);
    } catch (_) {}
    if (!mounted) {
      return;
    }
    setState(() {
      _launchAtStartup = applied;
      _busyStartup = false;
    });
  }

  String get _protectionLabel {
    if (_serviceActive) {
      return AppLocale.tr('Service Active');
    }
    if (_elevated) {
      return AppLocale.tr('Administrator');
    }
    return AppLocale.tr('UAC on connect');
  }

  String get _readinessLabel {
    if (_firewallReady && _notificationsReady) {
      return AppLocale.tr('Ready');
    }
    return AppLocale.tr('Check Windows Security');
  }

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        VText(
          'Windows setup & permissions',
          style: AppTypography.ui(22, FontWeight.w600, height: 1.15),
        ),
        const SizedBox(height: 6),
        VText(
          'Vesper needs these to protect you from the first connect.',
          style: AppTypography.ui(
            12,
            FontWeight.w400,
            color: AppColors.textSecondary,
            height: 1.5,
          ),
        ),
        const SizedBox(height: 14),
        _SetupRow(
          key: const Key('onboardingProtectionRow'),
          icon: Icons.shield_outlined,
          title: 'Full-System Protection Service',
          body:
              'Runs the encrypted tunnel and system DNS with zero prompts '
              'after install.',
          status: _protectionLabel,
          ready: _serviceActive || _elevated,
          busy: !_probed,
        ),
        const SizedBox(height: 10),
        _SetupRow(
          key: const Key('onboardingReadinessRow'),
          icon: Icons.notifications_none_rounded,
          title: 'Windows Firewall & Notifications',
          body:
              'Firewall service, toast alerts and update notifications '
              'readiness.',
          status: _readinessLabel,
          ready: _firewallReady && _notificationsReady,
          busy: !_probed,
        ),
        const SizedBox(height: 10),
        _SetupRow(
          key: const Key('onboardingStartupRow'),
          icon: Icons.power_settings_new_rounded,
          title: 'Launch Vesper at Windows Startup',
          body: 'Optional. Starts Vesper minimized with Windows.',
          status: _launchAtStartup
              ? AppLocale.tr('On')
              : AppLocale.tr('Off'),
          ready: _launchAtStartup,
          busy: _busyStartup,
          onTap: _toggleStartup,
        ),
      ],
    );
  }
}

class _SetupRow extends StatelessWidget {
  const _SetupRow({
    super.key,
    required this.icon,
    required this.title,
    required this.body,
    required this.status,
    required this.ready,
    required this.busy,
    this.onTap,
  });

  final IconData icon;
  final String title;
  final String body;
  final String status;
  final bool ready;
  final bool busy;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    return GlassPanel(
      radius: 16,
      padding: const EdgeInsetsDirectional.fromSTEB(14, 12, 12, 12),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          Container(
            width: 32,
            height: 32,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              border: Border.all(color: AppColors.hairline),
              color: AppColors.glassTint.withValues(alpha: 0.6),
            ),
            child: Icon(icon, size: 16, color: AppColors.ink),
          ),
          const SizedBox(width: 11),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                VText(
                  title,
                  style: AppTypography.ui(12.5, FontWeight.w600),
                ),
                const SizedBox(height: 2),
                VText(
                  body,
                  style: AppTypography.ui(
                    10.5,
                    FontWeight.w400,
                    color: AppColors.textMuted,
                    height: 1.4,
                  ),
                ),
              ],
            ),
          ),
          const SizedBox(width: 8),
          if (busy)
            SizedBox(
              width: 16,
              height: 16,
              child: CircularProgressIndicator(
                strokeWidth: 1.5,
                valueColor: AlwaysStoppedAnimation<Color>(
                  AppColors.textSecondary,
                ),
              ),
            )
          else
            Material(
              color: Colors.transparent,
              child: InkWell(
                onTap: onTap,
                borderRadius: BorderRadius.circular(999),
                child: Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 6,
                  ),
                  decoration: BoxDecoration(
                    color: ready
                        ? AppColors.activeFill
                        : Colors.transparent,
                    borderRadius: BorderRadius.circular(999),
                    border: Border.all(
                      color: ready
                          ? AppColors.activeFill
                          : AppColors.hairline,
                    ),
                  ),
                  child: VText(
                    status,
                    maxLines: 1,
                    style: AppTypography.ui(
                      10.5,
                      FontWeight.w600,
                      color: ready
                          ? AppColors.onActive
                          : AppColors.textSecondary,
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}
