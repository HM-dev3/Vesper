import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart' show debugPrint, kIsWeb;
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import '../../core/android_vpn_bridge.dart';
import '../../core/dns_shield_controller.dart';
import '../../core/firewall_controller.dart';
import '../../l10n/app_locale.dart';
import '../../l10n/v_text.dart';
import '../../src/rust/api.dart' as rust;
import '../../theme/app_colors.dart';
import '../../theme/app_typography.dart';
import '../../widgets/empty_state.dart';
import '../../widgets/glass_button.dart';
import '../../widgets/glass_panel.dart';
import '../../widgets/mono_controls.dart';
import '../../widgets/obsidian_backdrop.dart';

enum _FirewallFilter { all, blocked, system }

class _FirewallApp {
  const _FirewallApp({
    required this.id,
    required this.label,
    this.system = false,
  });

  final String id;
  final String label;
  final bool system;
}

class AppFirewallScreen extends StatefulWidget {
  const AppFirewallScreen({super.key, this.debugApps});

  final List<({String id, String label})>? debugApps;

  @override
  State<AppFirewallScreen> createState() => _AppFirewallScreenState();
}

class _AppFirewallScreenState extends State<AppFirewallScreen> {
  final AndroidVpnBridge _bridge = AndroidVpnBridge();
  final TextEditingController _search = TextEditingController();
  List<_FirewallApp> _apps = const <_FirewallApp>[];
  bool _loading = true;
  bool _browsing = false;
  String _query = '';
  _FirewallFilter _filter = _FirewallFilter.all;

  bool get _isWindows => !kIsWeb && Platform.isWindows;
  bool get _isAndroid => !kIsWeb && Platform.isAndroid;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  @override
  void dispose() {
    _search.dispose();
    super.dispose();
  }

  bool _isSystemApp(String id, String label, {bool hint = false}) {
    if (hint) {
      return true;
    }
    final lowerId = id.toLowerCase();
    final lowerLabel = label.toLowerCase();
    if (_isAndroid) {
      return lowerId.startsWith('android.') ||
          lowerId.startsWith('com.android.') ||
          lowerId.startsWith('com.google.android.') ||
          lowerId.startsWith('com.samsung.') ||
          lowerId.startsWith('com.qualcomm.') ||
          lowerId.startsWith('com.mediatek.');
    }
    if (_isWindows) {
      final normalized = id.replaceAll('/', '\\').toLowerCase();
      return normalized.contains('\\windows\\') ||
          lowerLabel.contains('microsoft') ||
          lowerLabel.contains('windows');
    }
    return false;
  }

  Future<void> _load() async {
    try {
      final List<_FirewallApp> apps;
      final debug = widget.debugApps;
      if (debug != null) {
        apps = debug
            .map(
              (entry) => _FirewallApp(
                id: entry.id,
                label: entry.label,
                system: _isSystemApp(entry.id, entry.label),
              ),
            )
            .toList(growable: false);
      } else if (_isWindows) {
        final entries = await rust.windowsInstalledApps();
        apps = entries
            .map(
              (entry) => _FirewallApp(
                id: entry.path,
                label: entry.name,
                system: _isSystemApp(entry.path, entry.name),
              ),
            )
            .toList(growable: false);
      } else {
        final entries = await _bridge.listInstalledApps();
        apps = entries
            .map(
              (entry) => _FirewallApp(
                id: entry.packageName,
                label: entry.label,
                system: entry.system || _isSystemApp(entry.packageName, entry.label),
              ),
            )
            .toList(growable: false);
      }
      if (mounted) {
        setState(() {
          _apps = apps;
          _loading = false;
        });
      }
    } catch (error) {
      debugPrint('Firewall app enumeration failed: $error');
      if (mounted) {
        setState(() => _loading = false);
      }
    }
  }

  Future<void> _browseExecutable() async {
    if (_browsing) {
      return;
    }
    setState(() => _browsing = true);
    try {
      final path = await rust.windowsPickExecutable();
      if (path != null && path.isNotEmpty) {
        final name = path.split(Platform.pathSeparator).last;
        if (mounted) {
          setState(() {
            _apps = <_FirewallApp>[
              ..._apps.where((entry) => entry.id.toLowerCase() != path.toLowerCase()),
              _FirewallApp(
                id: path,
                label: name,
                system: _isSystemApp(path, name),
              ),
            ];
          });
        }
      }
    } catch (error) {
      debugPrint('Executable picker failed: $error');
    } finally {
      if (mounted) {
        setState(() => _browsing = false);
      }
    }
  }

  Future<void> _setWifi(FirewallController firewall, _FirewallApp app, bool allow) async {
    if (allow && firewall.allowsMobile(app.id)) {
      await firewall.remove(app.id);
      await _reapplyDnsShield();
      return;
    }
    await firewall.setTransport(
      id: app.id,
      label: app.label,
      allowWifi: allow,
      allowMobile: firewall.allowsMobile(app.id),
    );
    await _reapplyDnsShield();
  }

  Future<void> _setMobile(FirewallController firewall, _FirewallApp app, bool allow) async {
    if (allow && firewall.allowsWifi(app.id)) {
      await firewall.remove(app.id);
      await _reapplyDnsShield();
      return;
    }
    await firewall.setTransport(
      id: app.id,
      label: app.label,
      allowWifi: firewall.allowsWifi(app.id),
      allowMobile: allow,
    );
    await _reapplyDnsShield();
  }

  Future<void> _reapplyDnsShield() async {
    if (!mounted || !_isAndroid) {
      return;
    }
    final dns = context.read<DnsShieldController>();
    if (dns.isConnected || dns.isBusy) {
      await dns.connect();
    }
  }

  String _transportLabel(FirewallController firewall) {
    final status = firewall.windowsStatus;
    if (status != null) {
      final transport = status.transport;
      if (transport == 'wifi') {
        return 'Active: Wi-Fi';
      }
      if (transport == 'mobile') {
        return 'Active: Mobile Data';
      }
      if (transport == 'ethernet') {
        return 'Active: Ethernet';
      }
      return 'Active: Unknown network';
    }
    return 'Active network is detected on the device';
  }

  @override
  Widget build(BuildContext context) {
    final firewall = context.watch<FirewallController>();
    final query = _query.trim().toLowerCase();
    final filtered = _apps.where((app) {
      if (query.isNotEmpty &&
          !app.label.toLowerCase().contains(query) &&
          !app.id.toLowerCase().contains(query)) {
        return false;
      }
      return switch (_filter) {
        _FirewallFilter.all => true,
        _FirewallFilter.blocked =>
          !firewall.allowsWifi(app.id) || !firewall.allowsMobile(app.id),
        _FirewallFilter.system => app.system,
      };
    }).toList(growable: false);
    final restricted = firewall.restrictedCount;

    return Scaffold(
      backgroundColor: AppColors.canvas,
      body: ObsidianBackdrop(
        child: SafeArea(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Padding(
                padding: const EdgeInsetsDirectional.fromSTEB(20, 14, 20, 8),
                child: Row(
                  children: [
                    GlassIconButton(
                      icon: Icons.arrow_back_rounded,
                      tooltip: AppLocale.tr('Back'),
                      onPressed: () => Navigator.of(context).pop(),
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          VText(
                            'APP FIREWALL',
                            style: AppTypography.ui(
                              9.5,
                              FontWeight.w600,
                              color: AppColors.textMuted,
                              letterSpacing: 1.6,
                            ),
                          ),
                          const SizedBox(height: 3),
                          VText(
                            'Per-app network firewall',
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: AppTypography.ui(
                              22,
                              FontWeight.w600,
                              letterSpacing: -0.5,
                            ),
                          ),
                        ],
                      ),
                    ),
                    TextButton(
                      key: const Key('firewallResetAll'),
                      onPressed: restricted == 0
                          ? null
                          : () async {
                              await firewall.resetAll();
                              await _reapplyDnsShield();
                            },
                      child: const VText('Reset All'),
                    ),
                  ],
                ),
              ),
              Expanded(
                child: ListView(
                  padding: const EdgeInsetsDirectional.fromSTEB(20, 0, 20, 24),
                  children: [
                    GlassPanel(
                      radius: 14,
                      padding: const EdgeInsets.symmetric(
                        horizontal: 14,
                        vertical: 10,
                      ),
                      child: Row(
                        children: [
                          Icon(
                            Icons.shield_outlined,
                            size: 15,
                            color: AppColors.textSecondary,
                          ),
                          const SizedBox(width: 9),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                VText(
                                  restricted == 0
                                      ? 'No apps are restricted'
                                      : 'App Firewall · $restricted apps restricted',
                                  maxLines: 2,
                                  overflow: TextOverflow.ellipsis,
                                  style: AppTypography.ui(
                                    11.5,
                                    FontWeight.w500,
                                    color: AppColors.textSecondary,
                                  ),
                                ),
                                if (_isWindows) ...[
                                  const SizedBox(height: 2),
                                  VText(
                                    _transportLabel(firewall),
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: AppTypography.ui(
                                      10,
                                      FontWeight.w400,
                                      color: AppColors.textMuted,
                                    ),
                                  ),
                                ],
                              ],
                            ),
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 12),
                    VText(
                      'Turn Wi-Fi or Mobile Data off to block an app on that network. Both on keeps it allowed.',
                      style: AppTypography.ui(
                        10.5,
                        FontWeight.w400,
                        color: AppColors.textMuted,
                        height: 1.4,
                      ),
                    ),
                    const SizedBox(height: 10),
                    MonoSegmented(
                      values: const [
                        ('all', 'All'),
                        ('blocked', 'Blocked'),
                        ('system', 'System Apps'),
                      ],
                      selected: _filter.name,
                      onSelected: (value) => setState(() {
                        _filter = switch (value) {
                          'blocked' => _FirewallFilter.blocked,
                          'system' => _FirewallFilter.system,
                          _ => _FirewallFilter.all,
                        };
                      }),
                    ),
                    const SizedBox(height: 10),
                    Row(
                      children: [
                        Expanded(
                          child: TextField(
                            controller: _search,
                            onChanged: (value) =>
                                setState(() => _query = value),
                            style: AppTypography.ui(12.5, FontWeight.w400),
                            decoration: InputDecoration(
                              isDense: true,
                              hintText: AppLocale.tr('Search apps'),
                              hintStyle: AppTypography.ui(
                                12.5,
                                FontWeight.w400,
                                color: AppColors.textMuted,
                              ),
                              prefixIcon: const Icon(
                                Icons.search_rounded,
                                size: 18,
                              ),
                              filled: true,
                              fillColor: AppColors.subtle,
                              enabledBorder: OutlineInputBorder(
                                borderRadius: BorderRadius.circular(10),
                                borderSide: BorderSide(
                                  color: AppColors.hairline,
                                ),
                              ),
                              focusedBorder: OutlineInputBorder(
                                borderRadius: BorderRadius.circular(10),
                                borderSide: BorderSide(
                                  color: AppColors.activeHairline,
                                ),
                              ),
                            ),
                          ),
                        ),
                        if (_isWindows) ...[
                          const SizedBox(width: 8),
                          GlassButton(
                            label: 'Browse .exe',
                            icon: Icons.folder_open_rounded,
                            busy: _browsing,
                            onPressed: _browsing ? null : _browseExecutable,
                          ),
                        ],
                      ],
                    ),
                    if (_isWindows &&
                        firewall.windowsStatus != null &&
                        firewall.windowsStatus!.elevated == false) ...[
                      const SizedBox(height: 8),
                      VText(
                        'Administrator access is required to enforce Windows Firewall rules.',
                        style: AppTypography.ui(
                          10,
                          FontWeight.w400,
                          color: AppColors.caution,
                        ),
                      ),
                    ],
                    const SizedBox(height: 10),
                    if (_loading)
                      const Padding(
                        padding: EdgeInsets.symmetric(vertical: 40),
                        child: Center(
                          child: SizedBox(
                            width: 18,
                            height: 18,
                            child: CircularProgressIndicator(strokeWidth: 1.5),
                          ),
                        ),
                      )
                    else if (filtered.isEmpty)
                      Padding(
                        padding: const EdgeInsets.symmetric(vertical: 24),
                        child: EmptyState(
                          icon: Icons.shield_outlined,
                          title: 'No matching apps',
                          message: 'Try another name or clear the filter.',
                        ),
                      )
                    else
                      for (final app in filtered)
                        _FirewallAppRow(
                          app: app,
                          allowWifi: firewall.allowsWifi(app.id),
                          allowMobile: firewall.allowsMobile(app.id),
                          onWifi: (value) => _setWifi(firewall, app, value),
                          onMobile: (value) =>
                              _setMobile(firewall, app, value),
                        ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _FirewallAppRow extends StatelessWidget {
  const _FirewallAppRow({
    required this.app,
    required this.allowWifi,
    required this.allowMobile,
    required this.onWifi,
    required this.onMobile,
  });

  final _FirewallApp app;
  final bool allowWifi;
  final bool allowMobile;
  final ValueChanged<bool> onWifi;
  final ValueChanged<bool> onMobile;

  @override
  Widget build(BuildContext context) {
    final initial = app.label.trim().isEmpty
        ? '?'
        : app.label.trim().characters.first.toUpperCase();
    return Container(
      height: 62,
      decoration: BoxDecoration(
        border: Border(
          bottom: BorderSide(color: AppColors.hairline, width: 0.5),
        ),
      ),
      child: Row(
        children: [
          Container(
            width: 32,
            height: 32,
            alignment: Alignment.center,
            decoration: BoxDecoration(
              color: AppColors.subtle,
              shape: BoxShape.circle,
              border: Border.all(color: AppColors.hairline),
            ),
            child: VText(
              initial,
              style: AppTypography.ui(
                13,
                FontWeight.w600,
                color: AppColors.textSecondary,
              ),
            ),
          ),
          const SizedBox(width: 11),
          Expanded(
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                VText(
                  app.label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: AppTypography.ui(12.5, FontWeight.w500),
                ),
                const SizedBox(height: 2),
                VText(
                  app.id,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: AppTypography.ui(
                    9.5,
                    FontWeight.w400,
                    color: AppColors.textMuted,
                  ),
                ),
              ],
            ),
          ),
          const SizedBox(width: 8),
          _TogglePill(
            key: Key('wifiToggle_${app.id}'),
            icon: Icons.wifi_rounded,
            blockedIcon: Icons.wifi_off_rounded,
            allowed: allowWifi,
            semanticLabel: allowWifi ? 'Wi-Fi allowed' : 'Wi-Fi blocked',
            onChanged: onWifi,
          ),
          const SizedBox(width: 6),
          _TogglePill(
            key: Key('mobileToggle_${app.id}'),
            icon: Icons.signal_cellular_alt_rounded,
            blockedIcon: Icons.signal_cellular_off_rounded,
            allowed: allowMobile,
            semanticLabel:
                allowMobile ? 'Mobile Data allowed' : 'Mobile Data blocked',
            onChanged: onMobile,
          ),
        ],
      ),
    );
  }
}

class _TogglePill extends StatelessWidget {
  const _TogglePill({
    super.key,
    required this.icon,
    required this.blockedIcon,
    required this.allowed,
    required this.semanticLabel,
    required this.onChanged,
  });

  final IconData icon;
  final IconData blockedIcon;
  final bool allowed;
  final String semanticLabel;
  final ValueChanged<bool> onChanged;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      toggled: allowed,
      label: semanticLabel,
      child: Tooltip(
        message: AppLocale.tr(semanticLabel),
        child: InkWell(
          onTap: () => onChanged(!allowed),
          borderRadius: BorderRadius.circular(999),
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 160),
            width: 40,
            height: 30,
            decoration: BoxDecoration(
              color: allowed ? AppColors.activeFill : Colors.transparent,
              borderRadius: BorderRadius.circular(999),
              border: Border.all(
                color: allowed ? AppColors.activeFill : AppColors.hairline,
                width: 1,
              ),
            ),
            alignment: Alignment.center,
            child: Icon(
              allowed ? icon : blockedIcon,
              size: 16,
              color: allowed ? AppColors.onActive : AppColors.textMuted,
            ),
          ),
        ),
      ),
    );
  }
}
