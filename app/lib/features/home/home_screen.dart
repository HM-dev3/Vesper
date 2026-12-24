import 'package:flutter/foundation.dart'
    show TargetPlatform, defaultTargetPlatform, kIsWeb;
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import '../../core/app_lifecycle.dart';
import '../../core/directory_controller.dart';
import '../../core/dns_shield_controller.dart';
import '../../core/fastest_controller.dart';
import '../../core/firewall_controller.dart';
import '../../core/format.dart';
import '../../core/preferences_controller.dart';
import '../../core/private_vault_controller.dart';
import '../../core/tunnel_controller.dart';
import '../../core/windows_controller.dart';
import '../../theme/app_colors.dart';
import '../../theme/app_typography.dart';
import '../../widgets/country_flag_badge.dart';
import '../../widgets/connect_hub.dart';
import '../../widgets/engine_switch.dart';
import '../../widgets/gaming_optical_field.dart';
import '../../widgets/glass_button.dart';
import '../../widgets/monochrome_light_field.dart';
import '../../widgets/power_orb.dart';
import '../../widgets/support_button.dart';
import '../connect/dns_query_feed_screen.dart';
import '../connect/dns_racer_sheet.dart';
import '../firewall/app_firewall_screen.dart';
import '../config/diagnostics_screen.dart';
import '../../l10n/v_text.dart';
import '../../l10n/app_locale.dart';

String _friendlyTunnelError(TunnelSnapshot snapshot) {
  final raw = snapshot.message?.trim() ?? '';
  if (raw.isEmpty) {
    return 'Tap to retry';
  }
  final lower = raw.toLowerCase();
  if (lower.contains('administrator') ||
      lower.contains('elevation') ||
      lower.contains('elevated') ||
      lower.contains('wintun') ||
      lower.contains('access is denied') ||
      lower.contains('tun mode')) {
    return 'Administrator access needed for TUN mode';
  }
  if (lower.contains('vpn permission') ||
      lower.contains('permission_denied') ||
      lower.contains('permission denied')) {
    return 'VPN permission is required to connect.';
  }
  if (lower.contains('choose a verified location') ||
      lower.contains('no verified') ||
      lower.contains('no server')) {
    return 'Choose a verified location before connecting.';
  }
  if (lower.contains('busy') ||
      lower.contains('capacity') ||
      lower.contains('overload') ||
      lower.contains('timeout') ||
      lower.contains('timed out') ||
      lower.contains('refused') ||
      lower.contains('reset') ||
      lower.contains('quarantined') ||
      lower.contains('unavailable')) {
    return 'Server busy · Tap Fastest or try another location';
  }
  return 'Unable to connect · Check your internet or try another server';
}

class HomeScreen extends StatefulWidget {
  const HomeScreen({
    super.key,
    required this.active,
    required this.onOpenLocations,
    required this.onOpenCustomize,
    this.showSocialsButton = true,
  });

  final bool active;
  final VoidCallback onOpenLocations;
  final ValueChanged<String> onOpenCustomize;
  final bool showSocialsButton;

  @override
  State<HomeScreen> createState() => _HomeScreenState();
}

class _HomeScreenState extends State<HomeScreen> with WidgetsBindingObserver {
  final GlobalKey _stageKey = GlobalKey(debugLabel: 'gamingStage');
  final GlobalKey _orbKey = GlobalKey(debugLabel: 'gamingOrb');
  final ValueNotifier<GamingAnchor?> _gamingAnchor =
      ValueNotifier<GamingAnchor?>(null);

  void _scheduleAnchorSync() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) {
        return;
      }
      final orbBox = _orbKey.currentContext?.findRenderObject() as RenderBox?;
      final stageBox =
          _stageKey.currentContext?.findRenderObject() as RenderBox?;
      if (orbBox == null ||
          stageBox == null ||
          !orbBox.hasSize ||
          !stageBox.hasSize) {
        return;
      }
      final centerGlobal = orbBox.localToGlobal(
        orbBox.size.center(Offset.zero),
      );
      final centerLocal = stageBox.globalToLocal(centerGlobal);
      final radius = orbBox.size.shortestSide / 2;
      final previous = _gamingAnchor.value;
      if (previous == null ||
          (previous.center - centerLocal).distance > 0.25 ||
          (previous.radius - radius).abs() > 0.25) {
        _gamingAnchor.value = GamingAnchor(center: centerLocal, radius: radius);
      }
    });
  }

  String _gamingLinkLabel(DnsShieldController dns) {
    if (dns.gamingWifiOptimized) {
      return AppLocale.tr('Wi-Fi ON');
    }
    if (dns.gamingEthernetDirect) {
      return AppLocale.tr('Ethernet · Direct');
    }
    return AppLocale.tr('Idle');
  }

  bool _dnsSelected = false;
  bool _initialized = false;
  bool _resumed = true;
  DnsShieldController? _dnsController;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_initialized) {
      return;
    }
    _initialized = true;
    final dns = context.read<DnsShieldController>();
    _dnsController = dns;
    dns.addListener(_onDnsState);
    _dnsSelected = dns.isConnected || dns.isBusy || dns.isPaused;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) {
        _syncTelemetry();
      }
    });
  }

  @override
  void didUpdateWidget(covariant HomeScreen oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.active != widget.active && widget.active) {
      final dns = context.read<DnsShieldController>();
      final tunnel = context.read<TunnelController>();
      if (dns.isConnected || dns.isBusy || dns.isPaused) {
        _dnsSelected = true;
      } else if (tunnel.isConnected || tunnel.isBusy) {
        _dnsSelected = false;
      }
    }
    if (oldWidget.active != widget.active) {
      _syncTelemetry();
    }
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    _resumed = state == AppLifecycleState.resumed;
    _syncTelemetry();
  }

  bool _dnsViewActive(TunnelController tunnel, DnsShieldController dns) {
    return dns.isConnected ||
        dns.isBusy ||
        dns.isPaused ||
        (!tunnel.isConnected && !tunnel.isBusy && _dnsSelected);
  }

  void _onDnsState() {
    if (!mounted) {
      return;
    }
    final dns = _dnsController;
    if (dns == null) {
      return;
    }
    if (dns.isConnected || dns.isBusy || dns.isPaused) {
      if (!_dnsSelected) {
        setState(() => _dnsSelected = true);
      }
      _syncTelemetry();
    }
  }

  void _syncTelemetry() {
    if (!mounted) {
      return;
    }
    final tunnel = context.read<TunnelController>();
    final dns = context.read<DnsShieldController>();
    final dnsView = _dnsViewActive(tunnel, dns);
    tunnel.setTelemetryActive(widget.active && _resumed && !dnsView);
    if (widget.active && _resumed && dnsView) {
      dns.acquireTelemetry(this);
    } else {
      dns.releaseTelemetry(this);
    }
  }

  @override
  void dispose() {
    _gamingAnchor.dispose();
    WidgetsBinding.instance.removeObserver(this);
    _dnsController?.removeListener(_onDnsState);
    _dnsController?.releaseTelemetry(this);
    super.dispose();
  }

  Future<void> _toggle() async {
    final tunnel = context.read<TunnelController>();
    final dns = context.read<DnsShieldController>();
    final preferences = context.read<PreferencesController>();
    final directory = context.read<DirectoryController>();
    final vault = context.read<PrivateVaultController>();
    final fastest = context.read<FastestController>();
    if (fastest.racing) {
      await fastest.cancel();
      return;
    }
    if (fastest.connecting) {
      await fastest.cancel();
      await tunnel.disconnect();
      return;
    }
    if (_dnsViewActive(tunnel, dns)) {
      if (dns.isConnected || dns.isPaused) {
        await dns.disconnect();
      } else if (!dns.isBusy) {
        if (tunnel.isConnected || tunnel.isBusy) {
          await tunnel.disconnect();
        }
        await dns.connect();
      }
      return;
    }
    if (tunnel.isConnected || tunnel.isBusy) {
      await tunnel.disconnect();
      return;
    }
    final mode = preferences.value.tunnelMode;
    final privateServer = vault.byId(preferences.value.selectedPrivateId);
    if (mode == 'fastest') {
      await fastest.startAndConnect(directory.locations);
      return;
    }
    final node = privateServer?.node ?? directory.selectedNode;
    if (mode != 'warp_fast_shield' && node == null) {
      widget.onOpenLocations();
      return;
    }
    if (dns.isConnected || dns.isPaused) {
      await dns.disconnect();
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
    );
  }

  @override
  Widget build(BuildContext context) {
    final tunnel = context.watch<TunnelController>();
    final dns = context.watch<DnsShieldController>();
    final preferences = context.watch<PreferencesController>();
    final directory = context.watch<DirectoryController>();
    final vault = context.watch<PrivateVaultController>();
    final lifecycle = context.watch<AppLifecycleManager>();
    final fastest = context.watch<FastestController>();
    final windows = context.watch<WindowsController>();
    final firewall = context.watch<FirewallController>();
    final windowsHost =
        !kIsWeb && defaultTargetPlatform == TargetPlatform.windows;
    final needsAdmin =
        windowsHost &&
        (tunnel.snapshot.errorCode == 'elevation_required' ||
            dns.requiresElevation);

    final vpnConnected = tunnel.isConnected;
    final dnsConnected = dns.isConnected;
    final vpnBusy = tunnel.isBusy;
    final dnsBusy = dns.isBusy;
    final paused = dns.isPaused;
    final anyConnected = vpnConnected || dnsConnected;
    final anyBusy = vpnBusy || dnsBusy || fastest.busy;
    final dnsActiveView = _dnsViewActive(tunnel, dns);
    final mode = preferences.value.tunnelMode;
    final fastestMode = mode == 'fastest';
    final status = dnsConnected
        ? 'DNS Active'
        : fastest.racing
        ? 'Finding fastest'
        : vpnConnected
        ? 'Protected'
        : paused
        ? 'Paused'
        : anyBusy
        ? 'Connecting'
        : tunnel.snapshot.phase == TunnelPhase.error || dns.errorCode.isNotEmpty
        ? 'Attention'
        : 'Off';
    final lightState = anyConnected || (dnsActiveView && dns.gamingEnabled)
        ? LightFieldState.on
        : anyBusy
        ? LightFieldState.connecting
        : LightFieldState.off;

    final privateServer = vault.byId(preferences.value.selectedPrivateId);
    final node = privateServer?.node ?? directory.selectedNode;
    final bucket = node == null ? null : directory.bucketFor(node.id);
    final humanLocation = bucket == null
        ? _cleanLocation(node?.displayName ?? '')
        : '${bucket.countryName} · ${bucket.city}';
    final selectedLocation = fastestMode
        ? (fastest.winner == null
              ? 'Fastest'
              : '${fastest.winner!.countryName} · ${fastest.winner!.city}')
        : mode == 'warp_fast_shield' && privateServer == null
        ? 'Fast Shield'
        : privateServer?.label ??
              (humanLocation.isEmpty ? 'Choose a location' : humanLocation);
    final statusLocation = _cleanLocation(tunnel.status?.location ?? '');
    final stealthActive = vpnConnected && (tunnel.status?.stealth ?? false);
    final stealthLabel = stealthActive
        ? 'Stealth · ${_stealthProtocol(tunnel.status?.protocol ?? '')}'
        : '';
    final liveNote = vpnConnected ? (tunnel.status?.message ?? '').trim() : '';
    final rerouteNote = liveNote.startsWith('Re-') ? liveNote : '';
    final warpSpeedLabel = fastest.warpFirst && fastest.lastTunnelMbps != null
        ? ' · ${fastest.lastTunnelMbps!.toStringAsFixed(0)} Mbps'
        : '';
    final headline = dnsConnected
        ? 'DNS Active'
        : fastest.racing
        ? 'Finding fastest'
        : fastest.connecting
        ? 'Connecting'
        : vpnConnected
        ? 'Protected'
        : paused
        ? 'Paused'
        : anyBusy
        ? (dnsActiveView ? 'Connecting DNS' : 'Connecting')
        : tunnel.snapshot.phase == TunnelPhase.error || fastest.error != null
        ? 'Needs attention'
        : 'Off';
    final subline = dnsConnected
        ? '${dns.resolver} · ${dns.transport.isEmpty ? 'Encrypted' : dns.transport}'
        : fastest.racing || fastest.connecting
        ? fastest.progressLabel
        : vpnConnected
        ? (rerouteNote.isNotEmpty
              ? '$rerouteNote${stealthActive ? ' · $stealthLabel' : ''}'
              : mode == 'warp_fast_shield'
              ? 'Fast Shield · Cloudflare WARP'
              : mode == 'double_hop'
              ? 'Double-Hop · ${statusLocation.isEmpty ? selectedLocation : statusLocation}'
              : (stealthActive ? '$stealthLabel · ' : '') +
                    (statusLocation.isEmpty
                        ? selectedLocation
                        : statusLocation) +
                    (fastestMode ? warpSpeedLabel : ''))
        : dnsActiveView
        ? 'Encrypted DNS · ${dns.resolver}'
        : tunnel.snapshot.phase == TunnelPhase.error
        ? _friendlyTunnelError(tunnel.snapshot)
        : fastestMode
        ? (fastest.error ?? fastest.winnerLabel)
        : mode == 'warp_fast_shield'
        ? 'Fast Shield · automatic'
        : selectedLocation;

    _scheduleAnchorSync();
    return KeyedSubtree(
      key: _stageKey,
      child: MonochromeLightField(
        state: lightState,
        active: widget.active,
        motion: preferences.value.backgroundMotion,
        gaming: dns.gamingEnabled,
        anchor: _gamingAnchor,
        child: SafeArea(
          bottom: false,
          child: Padding(
            padding: const EdgeInsetsDirectional.fromSTEB(20, 12, 20, 0),
            child: LayoutBuilder(
              builder: (context, box) {
                final media = MediaQuery.of(context);
                final compact =
                    media.size.height < 700 || media.textScaler.scale(1) > 1.2;
                final content = Column(
                  children: [
                    Row(
                      children: [
                        Image.asset(
                          'assets/branding/vesper_shield.png',
                          width: 22,
                          height: 28,
                          fit: BoxFit.contain,
                          filterQuality: FilterQuality.high,
                        ),
                        const SizedBox(width: 9),
                        VText(
                          'VESPER',
                          style: AppTypography.ui(
                            15,
                            FontWeight.w600,
                            letterSpacing: 3.6,
                          ),
                        ),
                        const SizedBox(width: 10),
                        Expanded(
                          child: Align(
                            alignment: AlignmentDirectional.centerEnd,
                            child: FittedBox(
                              fit: BoxFit.scaleDown,
                              alignment: AlignmentDirectional.centerEnd,
                              child: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  const SupportButton(),
                                  const SizedBox(width: 8),
                                  if (widget.showSocialsButton) ...[
                                    const ConnectHubButton(),
                                    const SizedBox(width: 8),
                                  ],
                                  if (tunnel.snapshot.phase ==
                                      TunnelPhase.error) ...[
                                    GlassButton(
                                      label: 'Diagnose',
                                      onPressed: () {
                                        Navigator.of(context).push(
                                          MaterialPageRoute<void>(
                                            builder: (_) =>
                                                const DiagnosticsScreen(
                                                  autoRun: true,
                                                ),
                                          ),
                                        );
                                      },
                                    ),
                                    const SizedBox(width: 8),
                                  ],
                                  _StatusPill(
                                    label: status,
                                    connected: anyConnected,
                                    busy: anyBusy,
                                    warning:
                                        !anyBusy &&
                                        !anyConnected &&
                                        (tunnel.snapshot.phase ==
                                                TunnelPhase.error ||
                                            dns.errorCode.isNotEmpty),
                                    backgrounded: !lifecycle.foreground,
                                  ),
                                ],
                              ),
                            ),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 10),
                    EngineSwitch(
                      dnsSelected: dnsActiveView,
                      onChanged: (value) {
                        if (anyConnected || anyBusy || value == dnsActiveView) {
                          return;
                        }
                        setState(() => _dnsSelected = value);
                        _syncTelemetry();
                      },
                    ),
                    Expanded(
                      child: LayoutBuilder(
                        builder: (context, box) {
                          final maxTextWidth = (box.maxWidth - 16).clamp(
                            220.0,
                            520.0,
                          );
                          return Center(
                            child: FittedBox(
                              fit: BoxFit.scaleDown,
                              child: SizedBox(
                                width: box.maxWidth,
                                child: Column(
                                  mainAxisSize: MainAxisSize.min,
                                  children: [
                                    VText(
                                      headline,
                                      textAlign: TextAlign.center,
                                      style: AppTypography.ui(
                                        34,
                                        FontWeight.w600,
                                        height: 1.05,
                                        letterSpacing: -1.1,
                                      ),
                                    ),
                                    const SizedBox(height: 7),
                                    ConstrainedBox(
                                      constraints: BoxConstraints(
                                        maxWidth: maxTextWidth,
                                      ),
                                      child: VText(
                                        subline,
                                        maxLines: 2,
                                        overflow: TextOverflow.ellipsis,
                                        textAlign: TextAlign.center,
                                        style: AppTypography.ui(
                                          12,
                                          FontWeight.w400,
                                          color: AppColors.textSecondary,
                                        ),
                                      ),
                                    ),
                                    if (needsAdmin) ...[
                                      const SizedBox(height: 10),
                                      GlassButton(
                                        label: AppLocale.tr(
                                          'Enable administrator mode',
                                        ),
                                        icon:
                                            Icons.admin_panel_settings_outlined,
                                        onPressed: () =>
                                            windows.relaunchElevated(
                                              start: dns.requiresElevation
                                                  ? 'dns'
                                                  : 'connect',
                                            ),
                                      ),
                                      const SizedBox(height: 8),
                                      ConstrainedBox(
                                        constraints: BoxConstraints(
                                          maxWidth: maxTextWidth,
                                        ),
                                        child: VText(
                                          AppLocale.tr(
                                            'Administrator access is required to route Windows DNS or create the Wintun TUN adapter.',
                                          ),
                                          textAlign: TextAlign.center,
                                          style: AppTypography.ui(
                                            10,
                                            FontWeight.w400,
                                            color: AppColors.textMuted,
                                          ),
                                        ),
                                      ),
                                    ],
                                    const SizedBox(height: 26),
                                    KeyedSubtree(
                                      key: _orbKey,
                                      child: PowerOrb(
                                        key: const Key('powerOrbAnchor'),
                                        state: _orbState(
                                          dnsActiveView,
                                          tunnel,
                                          dns,
                                          fastest,
                                        ),
                                        stateLabel: _orbLabel(
                                          dnsActiveView,
                                          tunnel,
                                          dns,
                                          fastest,
                                        ),
                                        interactive: true,
                                        onTap: _toggle,
                                      ),
                                    ),
                                    const SizedBox(height: 14),
                                    VText(
                                      fastest.racing ||
                                              fastest.connecting ||
                                              vpnBusy
                                          ? 'Tap to cancel'
                                          : dnsActiveView
                                          ? (dnsConnected
                                                ? 'Tap to stop DNS'
                                                : 'Tap to activate DNS Shield')
                                          : (vpnConnected
                                                ? 'Tap to disconnect'
                                                : 'Tap to protect this device'),
                                      style: AppTypography.ui(
                                        10.5,
                                        FontWeight.w400,
                                        color: AppColors.textMuted,
                                      ),
                                    ),
                                  ],
                                ),
                              ),
                            ),
                          );
                        },
                      ),
                    ),
                    _DestinationBar(
                      icon: dnsActiveView
                          ? Icons.dns_outlined
                          : fastestMode
                          ? Icons.bolt_rounded
                          : mode == 'double_hop'
                          ? Icons.route_outlined
                          : mode == 'warp_fast_shield'
                          ? Icons.bolt_outlined
                          : Icons.public_rounded,
                      countryCode: !dnsActiveView && mode != 'warp_fast_shield'
                          ? (fastestMode
                                ? fastest.winner?.countryCode
                                : bucket?.countryCode)
                          : null,
                      fastestSelected: fastestMode,
                      onFastest: dnsActiveView
                          ? null
                          : () async {
                              if (fastest.busy || vpnBusy || dnsBusy) {
                                return;
                              }
                              await fastest.startAndConnect(
                                directory.locations,
                              );
                            },
                      title: dnsActiveView
                          ? dns.resolver
                          : fastestMode
                          ? 'Fastest'
                          : selectedLocation,
                      subtitle: dnsActiveView
                          ? (dns.transport.isEmpty
                                ? 'Encrypted DNS'
                                : '${dns.transport} · Encrypted DNS')
                          : fastestMode
                          ? fastest.progressLabel
                          : mode == 'warp_fast_shield'
                          ? 'Cloudflare WARP · automatic'
                          : _modeName(mode),
                      trailingLabel: dnsActiveView
                          ? 'DNS Options'
                          : 'VPN Options',
                      onTap: dnsActiveView
                          ? () => widget.onOpenCustomize('dns')
                          : widget.onOpenLocations,
                      onOptions: () =>
                          widget.onOpenCustomize(dnsActiveView ? 'dns' : 'vpn'),
                    ),
                    const SizedBox(height: 12),
                    _TelemetryBar(
                      values: dnsActiveView
                          ? [
                              ('BLOCKED', formatInteger(dns.blocked)),
                              ('SPEED', dns.avgCachedLabel),
                              (
                                'PROTOCOL',
                                dns.transport.isEmpty ? '—' : dns.transport,
                              ),
                            ]
                          : [
                              (
                                'LOCATION',
                                vpnConnected
                                    ? '${tunnel.status?.exitCountry ?? '—'} ${tunnel.status?.exitCity ?? ''}'
                                    : '—',
                              ),
                              (
                                'DOWN',
                                vpnConnected
                                    ? formatRate(tunnel.metrics?.downBps)
                                    : '—',
                              ),
                              (
                                'UP',
                                vpnConnected
                                    ? formatRate(tunnel.metrics?.upBps)
                                    : '—',
                              ),
                            ],
                    ),
                    const SizedBox(height: 10),
                    if (dns.gamingEnabled) ...[
                      _TelemetryBar(
                        values: [
                          ('LINK', _gamingLinkLabel(dns)),
                          (
                            'RESOLVER',
                            dns.gamingResolver.isEmpty
                                ? '—'
                                : dns.gamingResolver,
                          ),
                          (
                            'JITTER',
                            dns.gamingJitterMs > 0
                                ? '${dns.gamingJitterMs.toStringAsFixed(1)} ms'
                                : '—',
                          ),
                        ],
                      ),
                      const SizedBox(height: 8),
                      _TelemetryBar(
                        values: [
                          ('WARMED', '${dns.gamingPrewarmed}'),
                          (
                            'LOOKUP',
                            dns.gamingCacheHitUs > 0
                                ? '${(dns.gamingCacheHitUs / 1000).toStringAsFixed(2)} ms'
                                : '—',
                          ),
                          (
                            'ROUTING',
                            dns.ecsRoutingEnabled ? 'ECS' : 'Standard',
                          ),
                        ],
                      ),
                      const SizedBox(height: 10),
                    ],
                    if (!dnsActiveView) ...[
                      const SizedBox(height: 12),
                      Row(
                        children: [
                          Expanded(
                            child: _QuickAction(
                              label: 'Gaming',
                              icon: Icons.sports_esports_outlined,
                              highlighted: true,
                              value: dns.gamingEnabled ? 'On' : null,
                              onTap: () async {
                                if (tunnel.isConnected || tunnel.isBusy) {
                                  await tunnel.disconnect();
                                }
                                await dns.connectAndEnableGaming();
                              },
                            ),
                          ),
                          const SizedBox(width: 8),
                          Expanded(
                            child: _QuickAction(
                              label: 'Firewall',
                              icon: Icons.shield_outlined,
                              highlighted: true,
                              value: firewall.restrictedCount == 0
                                  ? null
                                  : '${firewall.restrictedCount}',
                              onTap: () => Navigator.of(context).push(
                                MaterialPageRoute<void>(
                                  builder: (_) => const AppFirewallScreen(),
                                ),
                              ),
                            ),
                          ),
                        ],
                      ),
                    ],
                    if (dnsActiveView)
                      Row(
                        children: [
                          Expanded(
                            child: _QuickAction(
                              label: 'Gaming',
                              icon: Icons.sports_esports_outlined,
                              highlighted: true,
                              value: dns.gamingEnabled ? 'On' : null,
                              onTap: dns.toggleGaming,
                            ),
                          ),
                          const SizedBox(width: 8),
                          Expanded(
                            child: _QuickAction(
                              label: 'Speed Test',
                              icon: Icons.speed_rounded,
                              onTap: () => showDnsRacerSheet(context),
                            ),
                          ),
                          const SizedBox(width: 8),
                          Expanded(
                            child: _QuickAction(
                              label: 'Activity',
                              icon: Icons.receipt_long_outlined,
                              onTap: () => Navigator.of(context).push(
                                MaterialPageRoute<void>(
                                  builder: (_) => const DnsQueryFeedScreen(),
                                ),
                              ),
                            ),
                          ),
                        ],
                      )
                    else if (mode == 'double_hop')
                      Row(
                        children: [
                          const Icon(Icons.route_outlined, size: 14),
                          const SizedBox(width: 7),
                          VText(
                            'Double-Hop enabled · WARP + selected country',
                            style: AppTypography.ui(
                              10.5,
                              FontWeight.w400,
                              color: AppColors.textMuted,
                            ),
                          ),
                        ],
                      ),
                    const SizedBox(height: 8),
                  ],
                );
                if (!compact) {
                  return content;
                }
                return SingleChildScrollView(
                  physics: const ClampingScrollPhysics(),
                  child: SizedBox(
                    height: box.maxHeight > 560 ? box.maxHeight : 560,
                    child: content,
                  ),
                );
              },
            ),
          ),
        ),
      ),
    );
  }

  PowerOrbState _orbState(
    bool dnsView,
    TunnelController tunnel,
    DnsShieldController dns,
    FastestController fastest,
  ) {
    if (dnsView) {
      if (dns.isPaused) {
        return PowerOrbState.paused;
      }
      if (dns.isConnected) {
        return PowerOrbState.connected;
      }
      if (dns.isBusy) {
        return PowerOrbState.connecting;
      }
      return dns.errorCode.isNotEmpty
          ? PowerOrbState.error
          : PowerOrbState.idle;
    }
    if (fastest.busy && !tunnel.isConnected) {
      return PowerOrbState.connecting;
    }
    return switch (tunnel.snapshot.phase) {
      TunnelPhase.connected => PowerOrbState.connected,
      TunnelPhase.error => PowerOrbState.error,
      TunnelPhase.disconnected => PowerOrbState.idle,
      _ => PowerOrbState.connecting,
    };
  }

  String _orbLabel(
    bool dnsView,
    TunnelController tunnel,
    DnsShieldController dns,
    FastestController fastest,
  ) {
    if (dnsView) {
      if (dns.isPaused) {
        return 'Paused';
      }
      if (dns.isConnected) {
        return 'DNS Active';
      }
      if (dns.isBusy) {
        return 'Connecting';
      }
      return 'Off';
    }
    if (fastest.busy && !tunnel.isConnected) {
      return fastest.racing ? 'Finding' : 'Connecting';
    }
    return switch (tunnel.snapshot.phase) {
      TunnelPhase.connected => 'Protected',
      TunnelPhase.error => 'Retry',
      TunnelPhase.disconnected => 'Off',
      _ => 'Connecting',
    };
  }

  String _stealthProtocol(String protocol) => switch (protocol.toUpperCase()) {
    'VLESS-REALITY' || 'VLESS REALITY' => 'VLESS Reality',
    'HYSTERIA2' || 'HYSTERIA 2' => 'Hysteria2',
    'TUIC' => 'TUIC',
    'TROJAN' => 'Trojan',
    'SHADOWSOCKS' => 'Shadowsocks',
    'MULTI' => 'Fastest',
    _ => protocol.isEmpty ? 'DPI Bypass' : protocol,
  };

  String _modeName(String mode) => switch (mode) {
    'warp_fast_shield' => 'Fast Shield · automatic',
    'double_hop' => 'Double-Hop · extra privacy',
    _ => 'Selected location',
  };

  String _cleanLocation(String value) {
    const suffixes = [
      'Shadowsocks',
      'VLESS Reality',
      'VLESS REALITY',
      'WireGuard',
      'Hysteria 2',
      'Trojan',
      'OpenVPN',
      'MASQUE',
      'TUIC',
    ];
    var cleaned = value.trim();
    for (final suffix in suffixes) {
      final tail = '· $suffix';
      if (cleaned.endsWith(tail)) {
        cleaned = cleaned.substring(0, cleaned.length - tail.length).trim();
      }
    }
    return cleaned;
  }
}

class _StatusPill extends StatelessWidget {
  const _StatusPill({
    required this.label,
    required this.connected,
    required this.busy,
    required this.warning,
    required this.backgrounded,
  });

  final String label;
  final bool connected;
  final bool busy;
  final bool warning;
  final bool backgrounded;

  @override
  Widget build(BuildContext context) {
    return AnimatedContainer(
      duration: const Duration(milliseconds: 240),
      padding: const EdgeInsets.symmetric(horizontal: 11, vertical: 6),
      decoration: BoxDecoration(
        color: connected
            ? AppColors.ink.withValues(alpha: 0.06)
            : Colors.transparent,
        borderRadius: BorderRadius.circular(999),
        border: Border.all(
          color: connected ? AppColors.activeHairline : AppColors.hairline,
        ),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (connected)
            Container(
              width: 6,
              height: 6,
              decoration: BoxDecoration(
                color: AppColors.ink,
                shape: BoxShape.circle,
                boxShadow: [
                  BoxShadow(
                    color: AppColors.glow.withValues(alpha: 0.55),
                    blurRadius: 7,
                  ),
                ],
              ),
            )
          else if (busy)
            SizedBox(
              width: 8,
              height: 8,
              child: CircularProgressIndicator(
                strokeWidth: 1.2,
                color: AppColors.textSecondary,
              ),
            )
          else
            Container(
              width: 7,
              height: 7,
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                border: Border.all(
                  color: warning ? AppColors.caution : AppColors.textMuted,
                  width: 1,
                ),
              ),
            ),
          const SizedBox(width: 7),
          VText(
            backgrounded ? 'Backgrounded' : label,
            style: AppTypography.ui(
              10,
              FontWeight.w600,
              color: connected ? AppColors.ink : AppColors.textSecondary,
              letterSpacing: 0.3,
            ),
          ),
        ],
      ),
    );
  }
}

class _DestinationBar extends StatelessWidget {
  const _DestinationBar({
    required this.icon,
    this.countryCode,
    this.fastestSelected = false,
    this.onFastest,
    required this.title,
    required this.subtitle,
    required this.trailingLabel,
    required this.onTap,
    required this.onOptions,
  });

  final IconData icon;
  final String? countryCode;
  final bool fastestSelected;
  final VoidCallback? onFastest;
  final String title;
  final String subtitle;
  final String trailingLabel;
  final VoidCallback onTap;
  final VoidCallback onOptions;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(14),
        splashColor: AppColors.ink.withValues(alpha: 0.06),
        child: Container(
          padding: const EdgeInsetsDirectional.fromSTEB(14, 11, 6, 11),
          decoration: BoxDecoration(
            color: AppColors.surface.withValues(
              alpha: AppColors.isLight ? 1 : 0.72,
            ),
            borderRadius: BorderRadius.circular(14),
            border: Border.all(color: AppColors.hairline),
          ),
          child: Row(
            children: [
              if (countryCode != null)
                CountryFlagBadge(countryCode: countryCode!, size: 26)
              else
                Icon(icon, size: 17, color: AppColors.textSecondary),
              const SizedBox(width: 11),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    VText(
                      title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: AppTypography.ui(13, FontWeight.w600),
                    ),
                    const SizedBox(height: 2),
                    VText(
                      subtitle,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: AppTypography.ui(
                        10.5,
                        FontWeight.w400,
                        color: AppColors.textMuted,
                      ),
                    ),
                  ],
                ),
              ),
              if (onFastest != null)
                Tooltip(
                  message: fastestSelected
                      ? AppLocale.tr('Re-run Fastest check')
                      : AppLocale.tr('Use Fastest location'),
                  child: IconButton(
                    onPressed: onFastest,
                    icon: const Icon(Icons.bolt_rounded, size: 17),
                    color: fastestSelected
                        ? AppColors.ink
                        : AppColors.textSecondary,
                    visualDensity: VisualDensity.compact,
                  ),
                ),
              Tooltip(
                message: AppLocale.tr(trailingLabel),
                child: IconButton(
                  onPressed: onOptions,
                  icon: const Icon(Icons.tune_rounded, size: 17),
                  color: AppColors.textSecondary,
                  visualDensity: VisualDensity.compact,
                ),
              ),
              const Icon(Icons.chevron_right_rounded, size: 18),
              const SizedBox(width: 4),
            ],
          ),
        ),
      ),
    );
  }
}

class _TelemetryBar extends StatelessWidget {
  const _TelemetryBar({required this.values});

  final List<(String, String)> values;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(vertical: 11),
      decoration: BoxDecoration(
        border: Border(
          top: BorderSide(color: AppColors.hairline, width: 0.5),
          bottom: BorderSide(color: AppColors.hairline, width: 0.5),
        ),
      ),
      child: Row(
        children: [
          for (final value in values)
            Expanded(
              child: Column(
                children: [
                  VText(
                    value.$1,
                    style: AppTypography.ui(
                      8.5,
                      FontWeight.w600,
                      color: AppColors.textMuted,
                      letterSpacing: 1.3,
                    ),
                  ),
                  const SizedBox(height: 5),
                  VText(
                    value.$2,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: AppTypography.mono(size: 13),
                  ),
                ],
              ),
            ),
        ],
      ),
    );
  }
}

class _QuickAction extends StatelessWidget {
  const _QuickAction({
    required this.label,
    this.icon,
    this.value,
    this.highlighted = false,
    required this.onTap,
  });

  final String label;
  final IconData? icon;
  final String? value;
  final bool highlighted;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(14),
        splashColor: AppColors.ink.withValues(alpha: 0.06),
        child: Container(
          height: 48,
          padding: const EdgeInsets.symmetric(horizontal: 10),
          decoration: BoxDecoration(
            color: highlighted ? AppColors.glassTint : AppColors.subtle,
            borderRadius: BorderRadius.circular(14),
            border: Border.all(
              color: highlighted
                  ? AppColors.activeHairline
                  : AppColors.hairline,
              width: highlighted ? 1.1 : 0.8,
            ),
            boxShadow: highlighted
                ? [
                    BoxShadow(
                      color: AppColors.glow.withValues(alpha: 0.10),
                      blurRadius: 10,
                      offset: const Offset(0, 2),
                    ),
                  ]
                : null,
          ),
          child: FittedBox(
            fit: BoxFit.scaleDown,
            alignment: Alignment.center,
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                if (icon != null) ...[
                  Icon(icon, size: 17, color: AppColors.ink),
                  const SizedBox(width: 7),
                ],
                VText(
                  label,
                  maxLines: 1,
                  style: AppTypography.ui(
                    12.5,
                    FontWeight.w600,
                    color: AppColors.ink,
                  ),
                ),
                if (value != null) ...[
                  const SizedBox(width: 7),
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 8,
                      vertical: 2,
                    ),
                    decoration: BoxDecoration(
                      color: AppColors.activeFill,
                      borderRadius: BorderRadius.circular(999),
                    ),
                    child: VText(
                      value!,
                      maxLines: 1,
                      style: AppTypography.ui(
                        10,
                        FontWeight.w700,
                        color: AppColors.onActive,
                      ),
                    ),
                  ),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}
