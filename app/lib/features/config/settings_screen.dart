import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart'
    show TargetPlatform, defaultTargetPlatform, kIsWeb;
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import '../../core/android_vpn_bridge.dart';
import '../../core/app_config.dart';
import '../../core/desktop_bridge.dart';
import '../../core/directory_controller.dart';
import '../../core/format.dart';
import '../../core/preferences_controller.dart';
import '../../core/theme_controller.dart';
import '../../core/tunnel_controller.dart';
import '../../core/windows_controller.dart';
import '../../src/rust/api.dart' as rust;
import '../../src/rust/models.dart';
import '../../theme/app_colors.dart';
import '../../theme/app_typography.dart';
import '../../widgets/glass_button.dart';
import '../../widgets/mono_controls.dart';
import '../../widgets/socials_sheet.dart';
import 'diagnostics_screen.dart';
import '../../l10n/v_text.dart';

class SettingsScreen extends StatefulWidget {
  const SettingsScreen({super.key});

  @override
  State<SettingsScreen> createState() => _SettingsScreenState();
}

class _SettingsScreenState extends State<SettingsScreen> {
  late final TextEditingController _urlController;
  final ExpansibleController _sourceController = ExpansibleController();
  final AndroidVpnBridge _bridge = AndroidVpnBridge();
  bool _applying = false;
  bool _leakRunning = false;
  LeakReport? _leak;
  String? _notice;
  String? _error;

  @override
  void initState() {
    super.initState();
    _urlController = TextEditingController(
      text: context.read<PreferencesController>().effectiveManifestUrl,
    );
  }

  @override
  void dispose() {
    _urlController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final preferences = context.watch<PreferencesController>();
    final directory = context.watch<DirectoryController>();
    final tunnel = context.watch<TunnelController>();
    final theme = context.watch<ThemeController>();
    final windows = context.watch<WindowsController>();
    final load = directory.load;

    return SafeArea(
      bottom: false,
      child: SingleChildScrollView(
        padding: const EdgeInsetsDirectional.fromSTEB(20, 16, 20, 24),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            VText(
              'Settings',
              style: AppTypography.ui(30, FontWeight.w600, letterSpacing: -0.9),
            ),
            const SizedBox(height: 4),
            VText(
              'Appearance, servers, and diagnostics.',
              style: AppTypography.ui(
                11,
                FontWeight.w400,
                color: AppColors.textMuted,
              ),
            ),
            if (_error != null) ...[
              const SizedBox(height: 14),
              _Notice(text: _error!, error: true),
            ],
            if (_notice != null) ...[
              const SizedBox(height: 14),
              _Notice(text: _notice!, error: false),
            ],
            MonoSection(
              title: 'Appearance',
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  const SizedBox(height: 4),
                  MonoSegmented(
                    values: const [
                      ('dark', 'Obsidian Black'),
                      ('light', 'Studio White'),
                    ],
                    selected: theme.light ? 'light' : 'dark',
                    onSelected: (value) => theme.setLight(value == 'light'),
                  ),
                  const SizedBox(height: 4),
                  MonoSwitchRow(
                    title: 'Background light motion',
                    subtitle: 'Turn off to save power on older devices',
                    value: preferences.value.backgroundMotion,
                    onChanged: preferences.setBackgroundMotion,
                  ),
                ],
              ),
            ),
            MonoSection(
              title: 'Creator & Socials',
              child: MonoTapRow(
                icon: Icons.hub_outlined,
                title: 'Connect & Follow',
                subtitle: 'Official channels, releases & support',
                onTap: () => showSocialsSheet(context),
              ),
            ),
            MonoSection(
              title: 'Server directory',
              trailing: TextButton(
                onPressed: directory.loading ? null : () => _refresh(directory),
                child: VText(directory.loading ? 'Syncing…' : 'Refresh'),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Container(
                    padding: const EdgeInsets.symmetric(vertical: 10),
                    decoration: BoxDecoration(
                      border: Border(
                        bottom: BorderSide(
                          color: AppColors.hairline,
                          width: 0.5,
                        ),
                      ),
                    ),
                    child: Row(
                      children: [
                        Container(
                          width: 6,
                          height: 6,
                          decoration: BoxDecoration(
                            color: directory.isVerified
                                ? AppColors.ink
                                : AppColors.textMuted,
                            shape: BoxShape.circle,
                          ),
                        ),
                        const SizedBox(width: 8),
                        Expanded(
                          child: VText(
                            load == null
                                ? 'No directory loaded'
                                : '${formatInteger(load.manifest.totalLocations)} locations · '
                                      '${formatInteger(load.manifest.totalNodes)} servers · '
                                      'updated ${formatRelative(load.manifest.generatedAt)}',
                            style: AppTypography.ui(
                              11.5,
                              FontWeight.w400,
                              color: AppColors.textSecondary,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
                  Theme(
                    data: Theme.of(context).copyWith(
                      dividerColor: Colors.transparent,
                      splashColor: Colors.transparent,
                      highlightColor: Colors.transparent,
                    ),
                    child: ExpansionTile(
                      controller: _sourceController,
                      tilePadding: EdgeInsets.zero,
                      childrenPadding: const EdgeInsets.only(bottom: 8),
                      iconColor: AppColors.textSecondary,
                      collapsedIconColor: AppColors.textMuted,
                      title: VText(
                        'Server source',
                        style: AppTypography.ui(13, FontWeight.w500),
                      ),
                      subtitle: VText(
                        directory.hasRemoteSource
                            ? 'Custom signed source'
                            : 'Bundled verified directory',
                        style: AppTypography.ui(
                          10.5,
                          FontWeight.w400,
                          color: AppColors.textMuted,
                        ),
                      ),
                      children: [
                        TextField(
                          controller: _urlController,
                          enabled: !_applying,
                          autocorrect: false,
                          enableSuggestions: false,
                          keyboardType: TextInputType.url,
                          style: AppTypography.mono(size: 11.5),
                          decoration: InputDecoration(
                            hintText: 'https://…/manifest.json',
                            hintStyle: AppTypography.mono(
                              size: 11.5,
                              color: AppColors.textMuted,
                            ),
                            filled: true,
                            fillColor: AppColors.subtle,
                            contentPadding: const EdgeInsets.symmetric(
                              horizontal: 12,
                              vertical: 12,
                            ),
                            enabledBorder: OutlineInputBorder(
                              borderRadius: BorderRadius.circular(10),
                              borderSide: BorderSide(color: AppColors.hairline),
                            ),
                            focusedBorder: OutlineInputBorder(
                              borderRadius: BorderRadius.circular(10),
                              borderSide: BorderSide(
                                color: AppColors.activeHairline,
                              ),
                            ),
                          ),
                        ),
                        const SizedBox(height: 8),
                        Align(
                          alignment: Alignment.centerLeft,
                          child: GlassButton(
                            label: 'Save & verify',
                            icon: Icons.check_rounded,
                            variant: GlassButtonVariant.primary,
                            busy: _applying,
                            onPressed: _applying
                                ? null
                                : () => _apply(preferences, directory),
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
            ),
            MonoSection(
              title: 'Network leak check',
              trailing: TextButton(
                onPressed: _leakRunning ? null : _runLeakCheck,
                child: VText(_leakRunning ? 'Testing…' : 'Run test'),
              ),
              child: Column(
                children: [
                  _InfoRow(
                    label: 'Exit country',
                    value:
                        _leak?.exitCountry ??
                        (_leak == null ? 'Not tested' : 'Unavailable'),
                  ),
                  _InfoRow(
                    label: 'Exit IP',
                    value:
                        _leak?.exitIp ??
                        (_leak == null ? 'Not tested' : 'Unavailable'),
                    mono: true,
                  ),
                  _InfoRow(
                    label: 'Encrypted DNS',
                    value: _leak == null
                        ? 'Not tested'
                        : _leak!.dnsSecure
                        ? 'Yes'
                        : 'Not detected',
                  ),
                  _InfoRow(
                    label: 'IPv6',
                    value: _leak == null
                        ? 'Not tested'
                        : (_leak!.ipv6ExitIp?.isNotEmpty ?? false)
                        ? 'Available'
                        : 'Not exposed',
                  ),
                  if (_leak?.message != null && _leak!.message!.isNotEmpty)
                    Padding(
                      padding: const EdgeInsets.only(top: 6),
                      child: Align(
                        alignment: Alignment.centerLeft,
                        child: VText(
                          _leak!.message!,
                          style: AppTypography.ui(
                            10.5,
                            FontWeight.w400,
                            color: AppColors.textMuted,
                          ),
                        ),
                      ),
                    ),
                ],
              ),
            ),
            if (!kIsWeb && (defaultTargetPlatform == TargetPlatform.windows || defaultTargetPlatform == TargetPlatform.linux))
              MonoSection(
                title: defaultTargetPlatform == TargetPlatform.windows ? 'Windows' : 'Desktop',
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    if (defaultTargetPlatform == TargetPlatform.windows)
                      MonoSwitchRow(
                        title: 'Launch Vesper on Windows startup',
                        subtitle: 'Starts Vesper when this user signs in',
                        value: windows.status?.launchAtStartup ?? false,
                        onChanged: windows.busy
                            ? null
                            : (value) => windows.setLaunchAtStartup(value),
                      ),
                    if (defaultTargetPlatform == TargetPlatform.windows)
                      MonoSwitchRow(
                        title: 'Minimize to System Tray on close',
                        subtitle: 'Closing the window keeps the tunnel running',
                        value: preferences.value.minimizeToTray,
                        onChanged: (value) async {
                          await preferences.setMinimizeToTray(value);
                          await DesktopBridge.instance.setCloseBehavior(
                            minimizeToTray: value,
                          );
                        },
                      ),
                    const SizedBox(height: 12),
                    VText(
                      'TRANSPORT',
                      style: AppTypography.mono(
                        size: 9.5,
                        color: AppColors.textMuted,
                      ),
                    ),
                    const SizedBox(height: 6),
                    MonoSegmented(
                      values: const [
                        ('tun', 'Full System TUN'),
                        ('proxy', 'System Proxy'),
                      ],
                      selected: preferences.value.transportMode == 'tun'
                          ? 'tun'
                          : 'proxy',
                      onSelected: (value) =>
                          preferences.setTransportMode(value),
                    ),
                    const SizedBox(height: 8),
                    VText(
                      defaultTargetPlatform == TargetPlatform.windows
                          ? (windows.elevated
                              ? 'Administrator session detected. TUN routes every app through the Wintun adapter.'
                              : 'TUN needs Administrator elevation. Vesper prompts for elevation when you connect with TUN.')
                          : (windows.elevated
                              ? 'Root session detected. TUN routes system traffic through sing-box.'
                              : 'TUN needs root on Linux. Run Vesper with pkexec / as root for TUN, or use System Proxy (GNOME/gsettings desktops; no root required).'),
                      style: AppTypography.ui(
                        10.5,
                        FontWeight.w400,
                        color: AppColors.textMuted,
                        height: 1.5,
                      ),
                    ),
                    if (defaultTargetPlatform == TargetPlatform.windows && !windows.elevated) ...[
                      const SizedBox(height: 8),
                      GlassButton(
                        label: 'Enable Full System TUN (Admin)',
                        icon: Icons.shield_outlined,
                        onPressed: windows.relaunchElevated,
                        expand: true,
                      ),
                    ],
                    if (defaultTargetPlatform == TargetPlatform.windows &&
                        (windows.status?.killSwitchActive == true ||
                            tunnel.isConnected)) ...[
                      const SizedBox(height: 10),
                      _Notice(
                        text: preferences.value.killSwitch
                            ? 'Kill switch armed for elevated TUN sessions (VesperKillSwitch).'
                            : 'Kill switch is off in Customize.',
                        error: false,
                      ),
                    ],
                    if (Platform.isWindows &&
                        (windows.status?.enginePresent == false ||
                            windows.status?.wintunPresent == false)) ...[
                      const SizedBox(height: 10),
                      const _Notice(
                        text:
                            'sing-box.exe or wintun.dll is missing beside vesper.exe. Reinstall Vesper.',
                        error: true,
                      ),
                    ],
                    if (windows.status?.recovery.errors.isNotEmpty ==
                        true) ...[
                      const SizedBox(height: 10),
                      _Notice(
                        text:
                            'Recovery restored networking with warnings: '
                            '${windows.status!.recovery.errors.join(' · ')}',
                        error: true,
                      ),
                    ],
                  ],
                ),
              ),
            MonoSection(
              title: 'Advanced',
              child: MonoTapRow(
                title: 'Diagnostics',
                subtitle: 'Engine, memory, keys, and checksums',
                icon: Icons.monitor_heart_outlined,
                onTap: () => Navigator.of(context).push(
                  MaterialPageRoute<void>(
                    builder: (_) => const DiagnosticsScreen(),
                  ),
                ),
              ),
            ),
            if (defaultTargetPlatform == TargetPlatform.android)
              MonoSection(
                title: 'Always-On',
              child: MonoTapRow(
                title: 'Kill switch & Always-On VPN',
                subtitle: 'Managed by Android system settings',
                icon: Icons.lock_outline_rounded,
                onTap: defaultTargetPlatform == TargetPlatform.android
                    ? _bridge.openSystemVpnSettings
                    : () {},
              ),
            ),
            const SizedBox(height: 26),
            VText(
              '${AppConfig.productName} v${AppConfig.version}',
              style: AppTypography.mono(size: 9.5, color: AppColors.textMuted),
            ),
            const SizedBox(height: 3),
            VText(
              tunnel.isConnected ? 'Protected' : 'Not connected',
              style: AppTypography.ui(
                10,
                FontWeight.w400,
                color: AppColors.textMuted,
              ),
            ),
          ],
        ),
      ),
    );
  }

  Future<void> _apply(
    PreferencesController preferences,
    DirectoryController directory,
  ) async {
    final raw = _urlController.text.trim();
    if (raw.isNotEmpty) {
      final uri = Uri.tryParse(raw);
      final valid =
          uri != null &&
          (uri.scheme == 'https' ||
              (uri.scheme == 'http' &&
                  (uri.host == '127.0.0.1' || uri.host == 'localhost')));
      if (!valid) {
        setState(() {
          _error = 'Enter an https:// server address.';
          _notice = null;
        });
        return;
      }
    }
    setState(() {
      _applying = true;
      _error = null;
      _notice = null;
    });
    try {
      await preferences.setManifestUrl(raw);
      if (raw.isEmpty) {
        setState(() => _notice = 'Server source cleared.');
        return;
      }
      await directory.refresh(url: raw);
      if (!mounted) {
        return;
      }
      if (directory.error != null) {
        setState(() => _error = directory.error);
      } else {
        setState(() => _notice = 'Server directory verified.');
      }
    } catch (error) {
      if (mounted) {
        setState(() => _error = 'Could not save the source: $error');
      }
    } finally {
      if (mounted) {
        setState(() => _applying = false);
      }
    }
  }

  Future<void> _refresh(DirectoryController directory) async {
    await directory.refresh();
    if (!mounted) {
      return;
    }
    setState(() {
      if (directory.error != null) {
        _error = directory.error;
      } else {
        _error = null;
        _notice = directory.lastSyncUnchanged
            ? 'Servers are already up to date.'
            : 'Server directory refreshed.';
      }
    });
  }

  Future<void> _runLeakCheck() async {
    setState(() => _leakRunning = true);
    try {
      final report = await rust.androidLeakCheck();
      if (mounted) {
        setState(() => _leak = report);
      }
    } catch (error) {
      if (mounted) {
        setState(() => _error = 'Leak check failed: $error');
      }
    } finally {
      if (mounted) {
        setState(() => _leakRunning = false);
      }
    }
  }
}

class _Notice extends StatelessWidget {
  const _Notice({required this.text, required this.error});

  final String text;
  final bool error;

  @override
  Widget build(BuildContext context) {
    return Container(
      width: double.infinity,
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
      decoration: BoxDecoration(
        color: AppColors.surface,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(
          color: error ? AppColors.activeHairline : AppColors.hairline,
        ),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Icon(
            error ? Icons.error_outline_rounded : Icons.check_rounded,
            size: 15,
            color: AppColors.textSecondary,
          ),
          const SizedBox(width: 8),
          Expanded(
            child: VText(
              text,
              style: AppTypography.ui(
                11,
                FontWeight.w400,
                color: AppColors.textSecondary,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _InfoRow extends StatelessWidget {
  const _InfoRow({required this.label, required this.value, this.mono = false});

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
                  ? AppTypography.mono(
                      size: 10.5,
                      color: AppColors.textSecondary,
                    )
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
