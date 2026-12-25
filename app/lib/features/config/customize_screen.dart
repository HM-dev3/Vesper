import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart'
    show defaultTargetPlatform, debugPrint, kIsWeb, TargetPlatform;
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import '../../core/android_vpn_bridge.dart';
import '../../core/directory_controller.dart';
import '../../core/dns_shield_controller.dart';
import '../../core/firewall_controller.dart';
import '../../core/format.dart';
import '../../core/preferences_controller.dart';
import '../../core/private_vault_controller.dart';
import '../../core/tunnel_controller.dart';
import '../../src/rust/api.dart' as rust;
import '../../src/rust/models.dart';
import '../../theme/app_colors.dart';
import '../../theme/app_typography.dart';
import '../../widgets/mono_controls.dart';
import '../connect/dns_custom_resolver_sheet.dart';
import '../connect/dns_query_feed_screen.dart';
import '../connect/dns_racer_sheet.dart';
import '../firewall/app_firewall_screen.dart';
import '../locations/private_vault_view.dart';
import '../../l10n/v_text.dart';
import '../../l10n/app_locale.dart';

class CustomizeScreen extends StatefulWidget {
  const CustomizeScreen({super.key, required this.initialMode});

  final String initialMode;

  @override
  State<CustomizeScreen> createState() => _CustomizeScreenState();
}

class _CustomizeScreenState extends State<CustomizeScreen> {
  late String _mode = widget.initialMode == 'dns' ? 'dns' : 'vpn';
  final AndroidVpnBridge _bridge = AndroidVpnBridge();

  @override
  Widget build(BuildContext context) {
    final preferences = context.watch<PreferencesController>();
    final tunnel = context.watch<TunnelController>();
    final dns = context.watch<DnsShieldController>();
    final vault = context.watch<PrivateVaultController>();
    final firewall = context.watch<FirewallController>();
    return SafeArea(
      bottom: false,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsetsDirectional.fromSTEB(20, 16, 20, 10),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                VText(
                  'Customize',
                  style: AppTypography.ui(
                    30,
                    FontWeight.w600,
                    letterSpacing: -0.9,
                  ),
                ),
                const SizedBox(height: 4),
                VText(
                  _mode == 'vpn'
                      ? 'Tune how Vesper connects and protects.'
                      : 'Choose your encrypted DNS and filters.',
                  style: AppTypography.ui(
                    11,
                    FontWeight.w400,
                    color: AppColors.textMuted,
                  ),
                ),
                const SizedBox(height: 14),
                MonoSegmented(
                  values: const [('vpn', 'VPN'), ('dns', 'DNS')],
                  selected: _mode,
                  onSelected: (value) => setState(() => _mode = value),
                ),
              ],
            ),
          ),
          Expanded(
            child: SingleChildScrollView(
              padding: const EdgeInsetsDirectional.fromSTEB(20, 0, 20, 22),
              child: _mode == 'vpn'
                  ? _vpn(context, preferences, tunnel, vault, firewall)
                  : _dns(context, dns, preferences),
            ),
          ),
        ],
      ),
    );
  }

  Widget _vpn(
    BuildContext context,
    PreferencesController preferences,
    TunnelController tunnel,
    PrivateVaultController vault,
    FirewallController firewall,
  ) {
    final mode = preferences.value.tunnelMode;
    final privateServer = vault.byId(preferences.value.selectedPrivateId);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        MonoSection(
          title: 'Routing',
          child: Column(
            children: [
              MonoChoiceRow(
                title: 'Fast Shield',
                subtitle: 'Cloudflare WARP · automatic, no location pick',
                selected: mode == 'warp_fast_shield',
                onTap: () => preferences.setTunnelMode('warp_fast_shield'),
              ),
              MonoChoiceRow(
                title: 'Selected location',
                subtitle: 'A verified server in the country you choose',
                selected: mode == 'global_location',
                onTap: () => preferences.setTunnelMode('global_location'),
              ),
              MonoChoiceRow(
                title: 'Double-Hop',
                subtitle: 'WARP first, then your selected country',
                selected: mode == 'double_hop',
                onTap: () => preferences.setTunnelMode('double_hop'),
              ),
            ],
          ),
        ),
        MonoSection(
          title: 'Stealth Bypass',
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              MonoSegmented(
                values: const [('auto', 'Auto'), ('stealth', 'Stealth')],
                selected: preferences.value.stealthMode == 'stealth'
                    ? 'stealth'
                    : 'auto',
                onSelected: preferences.setStealthMode,
              ),
              const SizedBox(height: 8),
              VText(
                preferences.value.stealthMode == 'stealth'
                    ? 'DPI Bypass for Russia & Iran · prefers VLESS Reality, Hysteria2, TUIC and SS-2022 with TLS fragmentation.'
                    : 'Engages Stealth Bypass automatically if the first handshake fails or stalls.',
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
        MonoSection(
          title: 'Regional Direct Bypass',
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              MonoSegmented(
                values: const [
                  ('off', 'Off'),
                  ('ru', 'Russia'),
                  ('ir', 'Iran'),
                  ('lan', 'LAN'),
                ],
                selected: preferences.value.regionalBypass,
                onSelected: preferences.setRegionalBypass,
              ),
              const SizedBox(height: 8),
              VText(
                _regionalHint(preferences.value.regionalBypass),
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
        MonoSection(
          title: 'Compatibility',
          child: Column(
            children: [
              MonoSwitchRow(
                title: 'Chrome QUIC Compatibility',
                subtitle: 'Prevents browser stalls on proxy servers',
                value: preferences.value.quicCompatibility,
                onChanged: preferences.setQuicCompatibility,
              ),
            ],
          ),
        ),
        MonoSection(
          title: 'Protection',
          child: Column(
            children: [
              MonoSwitchRow(
                title: 'Ad & tracker blocker',
                subtitle: 'Blocks ad domains while the VPN is on',
                value: preferences.value.adBlockDns,
                onChanged: preferences.setAdBlockDns,
              ),
              MonoTapRow(
                title: 'App Firewall',
                subtitle: firewall.restrictedCount == 0
                    ? 'Restrict apps on Wi-Fi or Mobile Data'
                    : 'App Firewall · ${firewall.restrictedCount} apps restricted',
                value: firewall.restrictedCount == 0
                    ? 'None'
                    : '${firewall.restrictedCount} apps',
                icon: Icons.shield_outlined,
                onTap: () => Navigator.of(context).push(
                  MaterialPageRoute<void>(
                    builder: (_) => const AppFirewallScreen(),
                  ),
                ),
              ),
              MonoTapRow(
                title: 'App bypass',
                subtitle: 'Choose apps that use your normal network',
                value: preferences.value.excludedPackages.isEmpty
                    ? 'None'
                    : '${preferences.value.excludedPackages.length} apps',
                onTap: () => _showAppPicker(context, preferences),
              ),
              MonoTapRow(
                title: 'Kill switch & Always-On',
                subtitle: 'Open Android VPN settings',
                onTap: defaultTargetPlatform == TargetPlatform.android
                    ? _bridge.openSystemVpnSettings
                    : () {},
              ),
            ],
          ),
        ),
        MonoSection(
          title: 'Private servers',
          trailing: privateServer == null
              ? null
              : TextButton(
                  onPressed: preferences.clearPrivateServer,
                  child: const VText('Use public'),
                ),
          child: MonoTapRow(
            title: privateServer?.label ?? 'Your Private Servers',
            subtitle: privateServer == null
                ? 'Paste, scan, or add your own endpoint'
                : 'Selected private server',
            icon: Icons.key_rounded,
            onTap: () => Navigator.of(context).push(
              MaterialPageRoute<void>(
                builder: (_) => Scaffold(
                  body: SafeArea(
                    child: PrivateVaultView(
                      onOpenConnect: () => Navigator.of(context).pop(),
                      onBackToPublic: () => Navigator.of(context).pop(),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
        const SizedBox(height: 14),
        VText(
          tunnel.isConnected || tunnel.isBusy
              ? 'Changes apply the next time the tunnel connects.'
              : 'Changes are saved immediately.',
          style: AppTypography.ui(
            10.5,
            FontWeight.w400,
            color: AppColors.textMuted,
          ),
        ),
      ],
    );
  }

  Widget _dns(
    BuildContext context,
    DnsShieldController dns,
    PreferencesController preferences,
  ) {
    final providers = <String, DnsPreset>{};
    for (final preset in dns.presets) {
      providers.putIfAbsent(preset.provider, () => preset);
    }
    final level = _filterLevel(
      dns.filterSettings.baseTier,
      dns.filterSettings.tifTier,
    );
    final tifEnabled = dns.filterSettings.tifTier != 'off';
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        MonoSection(
          title: 'DNS provider',
          trailing: TextButton(
            onPressed: dns.raceRunning
                ? null
                : () => showDnsRacerSheet(context),
            child: VText(dns.raceRunning ? 'Testing…' : 'Speed test'),
          ),
          child: Column(
            children: [
              for (final preset in providers.values)
                _ProviderRow(
                  title: preset.provider,
                  subtitle: preset.label,
                  selected: dns.settings.resolverId == preset.id,
                  onTap: () => dns.applyResolver(preset.id),
                ),
              for (final custom in dns.customResolvers)
                _ProviderRow(
                  title: custom.name,
                  subtitle: 'Custom server',
                  selected: dns.settings.resolverId == custom.id,
                  onTap: () => dns.applyResolver(custom.id),
                ),
              MonoTapRow(
                title: 'Add custom server',
                subtitle: 'DoH, DoT, DoQ, or plain DNS',
                icon: Icons.add_rounded,
                onTap: () => showCustomResolverSheet(context),
              ),
            ],
          ),
        ),
        MonoSection(
          title: 'Gaming Mode',
          child: MonoSwitchRow(
            title: 'Low-latency game DNS',
            subtitle: dns.gamingEnabled
                ? '${formatInteger(dns.gamingPrewarmed)} game servers cached · '
                      '${dns.gamingJitterMs.toStringAsFixed(1)} ms jitter'
                : 'Pre-warms the fastest resolver for game domains',
            value: dns.gamingEnabled,
            onChanged: dns.isConnected ? (_) => dns.toggleGaming() : null,
          ),
        ),
        MonoSection(
          title: 'Geo-Optimal Routing',
          child: MonoSwitchRow(
            title: 'Geo-Optimal ECS Routing',
            subtitle:
                'Prefers ECS resolvers within 8 ms so game CDNs resolve closest',
            value: dns.ecsRoutingEnabled,
            onChanged: dns.setEcsRouting,
          ),
        ),
        MonoSection(
          title: 'Protection filters',
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              MonoSegmented(
                values: const [
                  ('off', 'Off'),
                  ('light', 'Light'),
                  ('balanced', 'Balanced'),
                  ('strict', 'Strict'),
                  ('max', 'Max'),
                ],
                selected: level,
                onSelected: (value) => _setFilterLevel(dns, value),
              ),
              const SizedBox(height: 8),
              MonoSwitchRow(
                title: 'Malware Shield',
                subtitle: 'Adds threat-intelligence domains',
                value: tifEnabled,
                onChanged: dns.filterUpdating
                    ? null
                    : (value) => _setMalwareShield(dns, value),
              ),
              const SizedBox(height: 8),
              Row(
                children: [
                  Expanded(
                    child: VText(
                      dns.filterUpdating
                          ? (dns.filterUpdate?.message ?? 'Updating filters…')
                          : '${formatInteger(dns.filterSettings.compiledCount)} rules · '
                                '${formatBytes(dns.filterSettings.vftBytes)}',
                      style: AppTypography.ui(
                        10.5,
                        FontWeight.w400,
                        color: AppColors.textMuted,
                      ),
                    ),
                  ),
                  if (dns.filterUpdating)
                    const SizedBox(
                      width: 14,
                      height: 14,
                      child: CircularProgressIndicator(strokeWidth: 1.4),
                    )
                  else
                    TextButton(
                      onPressed: () => _refreshFilters(dns),
                      child: const VText('Update'),
                    ),
                ],
              ),
            ],
          ),
        ),
        MonoSection(
          title: 'Activity & rules',
          trailing: dns.overrides.isEmpty
              ? null
              : TextButton(
                  onPressed: dns.clearOverrides,
                  child: const VText('Clear rules'),
                ),
          child: MonoTapRow(
            title: 'Live DNS activity',
            subtitle: dns.overrides.isEmpty
                ? 'Search queries and allow or block a domain'
                : '${dns.overrides.length} custom rules saved',
            icon: Icons.receipt_long_outlined,
            onTap: () => Navigator.of(context).push(
              MaterialPageRoute<void>(
                builder: (_) => const DnsQueryFeedScreen(),
              ),
            ),
          ),
        ),
        MonoSection(
          title: 'Block mode & app bypass',
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              const SizedBox(height: 4),
              MonoSegmented(
                values: const [('zero', '0.0.0.0'), ('nxdomain', 'NXDOMAIN')],
                selected: dns.settings.blockMode,
                onSelected: dns.setBlockMode,
              ),
              const SizedBox(height: 4),
              MonoTapRow(
                title: 'App bypass',
                subtitle: 'Selected apps use your normal DNS',
                value: preferences.value.excludedPackages.isEmpty
                    ? 'None'
                    : '${preferences.value.excludedPackages.length} apps',
                onTap: () => _showAppPicker(context, preferences, dns: true),
              ),
            ],
          ),
        ),
        if (dns.errorCode.isNotEmpty) ...[
          const SizedBox(height: 14),
          VText(
            dns.message.isEmpty ? 'DNS Shield needs attention.' : dns.message,
            style: AppTypography.ui(
              11,
              FontWeight.w400,
              color: AppColors.textSecondary,
            ),
          ),
        ],
      ],
    );
  }

  String _regionalHint(String value) {
    return switch (value) {
      'ru' =>
        'Russia Direct · .ru, .рф and Russian banks & government sites stay direct. Local LAN & private networks always stay direct.',
      'ir' =>
        'Iran Direct · .ir and Iranian banks & domestic services stay direct. Local LAN & private networks always stay direct.',
      'lan' =>
        'Local LAN & Private · only local and private networks stay direct.',
      _ => 'Route All · every site exits through the encrypted tunnel.',
    };
  }

  String _filterLevel(String base, String tif) {
    if (base == 'off') {
      return 'off';
    }
    if (base == 'light') {
      return 'light';
    }
    if (base == 'normal') {
      return 'balanced';
    }
    if (base == 'pro') {
      return tif == 'tif_full' ? 'max' : 'strict';
    }
    return tif == 'off' ? 'light' : 'balanced';
  }

  Future<void> _setFilterLevel(DnsShieldController dns, String level) async {
    if (dns.filterUpdating) {
      return;
    }
    final (base, tif) = switch (level) {
      'off' => ('off', 'off'),
      'light' => ('light', 'off'),
      'strict' => ('pro', 'tif_mini'),
      'max' => ('pro', 'tif_full'),
      _ => ('pro_mini', 'tif_mini'),
    };
    await dns.updateFilter(base, tif);
  }

  Future<void> _setMalwareShield(DnsShieldController dns, bool enabled) async {
    final base = dns.filterSettings.baseTier == 'off'
        ? 'pro_mini'
        : dns.filterSettings.baseTier;
    final tif = enabled
        ? (dns.filterSettings.tifTier == 'off'
              ? 'tif_mini'
              : dns.filterSettings.tifTier)
        : 'off';
    await dns.updateFilter(base, tif);
  }

  Future<void> _refreshFilters(DnsShieldController dns) async {
    final base = dns.filterSettings.baseTier;
    final tif = dns.filterSettings.tifTier;
    await dns.updateFilter(
      base == 'off' ? 'pro_mini' : base,
      tif == 'off' ? 'tif_mini' : tif,
    );
  }

  Future<void> _showAppPicker(
    BuildContext context,
    PreferencesController preferences, {
    bool dns = false,
  }) async {
    await showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      backgroundColor: Colors.transparent,
      barrierColor: Colors.black.withValues(alpha: 0.62),
      builder: (_) => _AppPickerSheet(
        preferences: preferences,
        title: dns ? 'Bypass DNS Shield' : 'Bypass the VPN',
        dns: dns,
      ),
    );
    if (!mounted) {
      return;
    }
    await _reapplyBypass(dns: dns);
  }

  Future<void> _reapplyBypass({required bool dns}) async {
    final tunnel = context.read<TunnelController>();
    final shield = context.read<DnsShieldController>();
    final preferences = context.read<PreferencesController>();
    if (dns) {
      if (shield.isConnected || shield.isBusy) {
        await shield.connect();
      }
      return;
    }
    if (!tunnel.isConnected && !tunnel.isBusy) {
      return;
    }
    final directory = context.read<DirectoryController>();
    final vault = context.read<PrivateVaultController>();
    final privateServer = vault.byId(preferences.value.selectedPrivateId);
    final node = privateServer?.node ?? directory.selectedNode;
    final selectedMode = preferences.value.tunnelMode;
    final mode = selectedMode == 'fastest' ? 'global_location' : selectedMode;
    if (mode != 'warp_fast_shield' && node == null) {
      return;
    }
    await tunnel.connect(
      mode: mode,
      transport: preferences.value.transportMode,
      nodes: directory.connectionPool(
        limit: 12,
        preferred: privateServer != null
            ? [
                privateServer.node,
                ...vault.servers.map((server) => server.node),
              ]
            : const [],
      ),
      reconnect: true,
    );
  }
}

class _ProviderRow extends StatelessWidget {
  const _ProviderRow({
    required this.title,
    required this.subtitle,
    required this.selected,
    required this.onTap,
  });

  final String title;
  final String subtitle;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return MonoTapRow(
      title: title,
      subtitle: subtitle,
      value: selected ? 'Selected' : null,
      onTap: onTap,
    );
  }
}

class _AppPickerSheet extends StatefulWidget {
  const _AppPickerSheet({
    required this.preferences,
    required this.title,
    required this.dns,
  });

  final PreferencesController preferences;
  final String title;
  final bool dns;

  @override
  State<_AppPickerSheet> createState() => _AppPickerSheetState();
}

class _PickerApp {
  const _PickerApp({
    required this.label,
    required this.identifier,
  });

  final String label;
  final String identifier;
}

class _AppPickerSheetState extends State<_AppPickerSheet> {
  final AndroidVpnBridge _bridge = AndroidVpnBridge();
  final TextEditingController _search = TextEditingController();
  final Set<String> _selected = <String>{};
  List<_PickerApp> _apps = const [];
  bool _loading = true;
  bool _browsing = false;
  String _query = '';

  bool get _isWindows => !kIsWeb && Platform.isWindows;
  bool get _isAndroid => !kIsWeb && Platform.isAndroid;

  @override
  void initState() {
    super.initState();
    _selected.addAll(widget.preferences.value.excludedPackages);
    unawaited(_load());
  }

  @override
  void dispose() {
    _search.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    try {
      final List<_PickerApp> apps;
      if (_isWindows) {
        final entries = await rust.windowsInstalledApps();
        apps = entries
            .map(
              (entry) => _PickerApp(label: entry.name, identifier: entry.path),
            )
            .toList(growable: false);
      } else if (_isAndroid) {
        final entries = await _bridge.listInstalledApps();
        apps = entries
            .map(
              (entry) =>
                  _PickerApp(label: entry.label, identifier: entry.packageName),
            )
            .toList(growable: false);
      } else {
        // Linux: no process/package picker API yet; manual entry only.
        apps = const <_PickerApp>[];
      }
      if (mounted) {
        setState(() {
          _apps = apps;
          _loading = false;
        });
      }
    } catch (error) {
      debugPrint('Installed app enumeration failed: $error');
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
        setState(() {
          _apps = [
            ..._apps.where((entry) => entry.identifier != path),
            _PickerApp(label: name, identifier: path),
          ];
        });
        await _toggle(path, true);
      }
    } catch (error) {
      debugPrint('Executable picker failed: $error');
    } finally {
      if (mounted) {
        setState(() => _browsing = false);
      }
    }
  }

  Future<void> _toggle(String identifier, bool excluded) async {
    setState(() {
      if (excluded) {
        _selected.add(identifier);
      } else {
        _selected.remove(identifier);
      }
    });
    final ordered = _selected.toList()..sort();
    await widget.preferences.setSplitTunneling(_selected.isNotEmpty);
    await widget.preferences.setExcludedPackages(ordered);
  }

  @override
  Widget build(BuildContext context) {
    final filtered = _apps
        .where((app) {
          final query = _query.trim().toLowerCase();
          return query.isEmpty ||
              app.label.toLowerCase().contains(query) ||
              app.identifier.toLowerCase().contains(query);
        })
        .toList(growable: false);
    return Container(
      height: MediaQuery.sizeOf(context).height * 0.84,
      decoration: BoxDecoration(
        color: AppColors.surface,
        borderRadius: BorderRadius.vertical(top: Radius.circular(22)),
      ),
      padding: EdgeInsetsDirectional.fromSTEB(
        18,
        14,
        18,
        18 + MediaQuery.paddingOf(context).bottom,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Expanded(
                child: VText(
                  widget.title,
                  style: AppTypography.ui(18, FontWeight.w600),
                ),
              ),
              if (_isWindows)
                TextButton.icon(
                  onPressed: _browsing ? null : _browseExecutable,
                  icon: const Icon(Icons.folder_open_rounded, size: 16),
                  label: VText(
                    'Browse .exe',
                    style: AppTypography.ui(11, FontWeight.w500),
                  ),
                ),
              IconButton(
                onPressed: () => Navigator.of(context).pop(),
                icon: const Icon(Icons.close_rounded, size: 19),
                color: AppColors.textSecondary,
              ),
            ],
          ),
          VText(
            widget.dns
                ? 'Chosen apps ask your normal network for DNS.'
                : _isWindows
                ? 'Chosen programs connect outside the VPN.'
                : 'Chosen apps connect outside the VPN.',
            style: AppTypography.ui(
              10.5,
              FontWeight.w400,
              color: AppColors.textMuted,
            ),
          ),
          const SizedBox(height: 10),
          TextField(
            controller: _search,
            onChanged: (value) => setState(() => _query = value),
            style: AppTypography.ui(12.5, FontWeight.w400),
            decoration: InputDecoration(
              hintText: AppLocale.tr('Search apps'),
              hintStyle: AppTypography.ui(
                12.5,
                FontWeight.w400,
                color: AppColors.textMuted,
              ),
              prefixIcon: const Icon(Icons.search_rounded, size: 18),
              filled: true,
              fillColor: AppColors.subtle,
              enabledBorder: OutlineInputBorder(
                borderRadius: BorderRadius.circular(10),
                borderSide: BorderSide(color: AppColors.hairline),
              ),
              focusedBorder: OutlineInputBorder(
                borderRadius: BorderRadius.circular(10),
                borderSide: BorderSide(color: AppColors.activeHairline),
              ),
            ),
          ),
          const SizedBox(height: 8),
          Expanded(
            child: _loading
                ? const Center(
                    child: SizedBox(
                      width: 18,
                      height: 18,
                      child: CircularProgressIndicator(strokeWidth: 1.5),
                    ),
                  )
                : ListView.builder(
                    itemCount: filtered.length,
                    itemBuilder: (context, index) {
                      final app = filtered[index];
                      return SwitchListTile(
                        contentPadding: EdgeInsets.zero,
                        title: VText(
                          app.label,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: AppTypography.ui(12.5, FontWeight.w500),
                        ),
                        value: _selected.contains(app.identifier),
                        onChanged: (value) => _toggle(app.identifier, value),
                      );
                    },
                  ),
          ),
        ],
      ),
    );
  }
}
