import 'dart:async';
import 'dart:ui' show AppExitResponse;

import 'package:flutter/foundation.dart'
    show TargetPlatform, defaultTargetPlatform, kIsWeb;
import 'package:flutter/services.dart' show MethodCall;
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import '../../core/app_lifecycle.dart';
import '../../core/desktop_bridge.dart';
import '../../core/directory_controller.dart';
import '../../core/dns_shield_controller.dart';
import '../../core/fastest_controller.dart';
import '../../core/preferences_controller.dart';
import '../../core/private_vault_controller.dart';
import '../../core/theme_controller.dart';
import '../../core/tunnel_controller.dart';
import '../../core/update/update_gate_controller.dart';
import '../../l10n/app_locale.dart';
import '../../theme/app_colors.dart';
import '../../theme/app_typography.dart';
import '../../widgets/glass_panel.dart';
import '../../widgets/obsidian_backdrop.dart';
import '../config/customize_screen.dart';
import '../config/settings_screen.dart';
import '../home/home_screen.dart';
import '../../widgets/socials_sheet.dart';
import '../locations/locations_screen.dart';
import '../../widgets/update_warning_banner.dart';
import '../../l10n/v_text.dart';

class AppShell extends StatefulWidget {
  const AppShell({super.key, this.startupAction});

  final String? startupAction;

  @override
  State<AppShell> createState() => _AppShellState();
}

class _AppShellState extends State<AppShell> with WidgetsBindingObserver {
  int _index = 0;
  String _customizeMode = 'vpn';
  DirectoryController? _directory;
  TunnelController? _tunnel;
  DnsShieldController? _dns;
  PreferencesController? _preferences;
  ThemeController? _theme;
  AppLifecycleManager? _lifecycle;
  int _prewarmSignature = 0;
  String _desktopSignature = '';
  bool _shuttingDown = false;
  TunnelPhase _lastTunnelPhase = TunnelPhase.disconnected;
  String _lastSyncedConnectedLocation = '';

  static const _destinations = <_Destination>[
    _Destination('Home', Icons.home_outlined, Icons.home_rounded),
    _Destination('Locations', Icons.public_outlined, Icons.public_rounded),
    _Destination('Customize', Icons.tune_outlined, Icons.tune_rounded),
    _Destination('Settings', Icons.settings_outlined, Icons.settings_rounded),
  ];

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    DesktopBridge.instance.bind(_onDesktopCall);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _syncPrewarm();
      _syncDesktop();
      _runStartupAction();
    });
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final directory = context.read<DirectoryController>();
    if (!identical(_directory, directory)) {
      _directory?.removeListener(_onDirectoryChanged);
      _directory = directory..addListener(_onDirectoryChanged);
    }
    final tunnel = context.read<TunnelController>();
    if (!identical(_tunnel, tunnel)) {
      _tunnel?.removeListener(_onTunnelChanged);
      _tunnel = tunnel..addListener(_onTunnelChanged);
    }
    final dns = context.read<DnsShieldController>();
    if (!identical(_dns, dns)) {
      _dns?.removeListener(_onDesktopChanged);
      _dns = dns..addListener(_onDesktopChanged);
    }
    final preferences = context.read<PreferencesController>();
    if (!identical(_preferences, preferences)) {
      _preferences?.removeListener(_onDesktopChanged);
      _preferences = preferences..addListener(_onDesktopChanged);
    }
    final theme = context.read<ThemeController>();
    if (!identical(_theme, theme)) {
      _theme?.removeListener(_onDesktopChanged);
      _theme = theme..addListener(_onDesktopChanged);
    }
    final lifecycle = context.read<AppLifecycleManager>();
    if (!identical(_lifecycle, lifecycle)) {
      _lifecycle?.removeListener(_onDesktopChanged);
      _lifecycle = lifecycle..addListener(_onDesktopChanged);
    }
  }

  void _onTunnelChanged() {
    _onDesktopChanged();
    final tunnel = _tunnel;
    if (tunnel == null) {
      return;
    }
    final phase = tunnel.snapshot.phase;
    final phaseChanged = phase != _lastTunnelPhase;
    _lastTunnelPhase = phase;
    if (phase != TunnelPhase.connected) {
      _lastSyncedConnectedLocation = '';
    }
    if (phase != TunnelPhase.error && phase != TunnelPhase.connected) {
      return;
    }
    final directory = _directory;
    if (directory == null) {
      return;
    }
    final location = tunnel.status?.location ?? '';
    final locationChanged =
        phase == TunnelPhase.connected &&
        location.isNotEmpty &&
        location != _lastSyncedConnectedLocation;
    if (locationChanged) {
      _lastSyncedConnectedLocation = location;
      unawaited(directory.syncSelectionWithLocation(location));
    }
    if (phaseChanged || locationChanged) {
      unawaited(
        Future<void>.delayed(
          const Duration(milliseconds: 900),
          directory.refreshQuarantine,
        ),
      );
    }
  }

  void _onDesktopChanged() {
    if (!mounted) {
      return;
    }
    _syncDesktop();
  }

  void _syncDesktop() {
    if (!mounted || !DesktopBridge.isWindows) {
      return;
    }
    final tunnel = context.read<TunnelController>();
    final dns = context.read<DnsShieldController>();
    final preferences = context.read<PreferencesController>();
    final theme = context.read<ThemeController>();
    final location = tunnel.status?.location ?? '';
    final resolver = dns.resolver;
    final status = dns.isConnected
        ? '${AppLocale.tr('DNS Active')} · ${AppLocale.tr(resolver)}'
        : tunnel.isConnected
        ? '${AppLocale.tr('Protected')}${location.isEmpty ? '' : ' · ${AppLocale.tr(location)}'}'
        : tunnel.isBusy || dns.isBusy
        ? AppLocale.tr('Connecting…')
        : AppLocale.tr('Off');
    final signature =
        '$status|${tunnel.isConnected}|${dns.isConnected}|${preferences.value.appLanguage}|${theme.light}|${preferences.value.minimizeToTray}';
    if (signature == _desktopSignature) {
      return;
    }
    _desktopSignature = signature;
    unawaited(
      DesktopBridge.instance.updateTray(
        status: status,
        connected: tunnel.isConnected,
        dnsActive: dns.isConnected,
        connect: AppLocale.tr('Connect Fastest'),
        disconnect: AppLocale.tr('Disconnect'),
        switchMode: dns.isConnected
            ? AppLocale.tr('Switch to VPN')
            : AppLocale.tr('Switch to DNS Shield'),
        open: AppLocale.tr('Open Vesper'),
        quit: AppLocale.tr('Quit Vesper'),
      ),
    );
    unawaited(
      DesktopBridge.instance.setCloseBehavior(
        minimizeToTray: preferences.value.minimizeToTray,
      ),
    );
    unawaited(DesktopBridge.instance.setTheme(dark: !theme.light));
  }

  Future<dynamic> _onDesktopCall(MethodCall call) async {
    switch (call.method) {
      case 'window.visibility':
        final visible = call.arguments as bool? ?? true;
        final lifecycle = context.read<AppLifecycleManager>();
        lifecycle.setWindowVisible(visible);
        if (visible) {
          context.read<UpdateGateController>().onWindowRestored();
          await _resumeForeground();
        } else {
          await _suspendBackground();
        }
        return null;
      case 'window.session':
        final locked = call.arguments as bool? ?? false;
        final lifecycle = context.read<AppLifecycleManager>();
        lifecycle.setSessionLocked(locked);
        context.read<DnsShieldController>().setScreenActive(!locked);
        if (locked) {
          await _suspendBackground();
        } else {
          await _resumeForeground();
        }
        return null;
      case 'window.closeRequested':
        await _shutdownNetwork();
        await DesktopBridge.instance.exitApplication();
        return null;
      case 'tray.action':
        await _handleTrayAction(call.arguments as String? ?? '');
        return null;
    }
    return null;
  }

  Future<void> _suspendBackground() async {
    final tunnel = context.read<TunnelController>();
    final dns = context.read<DnsShieldController>();
    final directory = context.read<DirectoryController>();
    final fastest = context.read<FastestController>();
    await tunnel.suspendForBackground();
    await dns.suspendForBackground();
    directory.cancelLatencyRefresh();
    await fastest.suspendForBackground();
  }

  Future<void> _resumeForeground() async {
    final tunnel = context.read<TunnelController>();
    final dns = context.read<DnsShieldController>();
    final directory = context.read<DirectoryController>();
    final fastest = context.read<FastestController>();
    await tunnel.resumeFromForeground();
    await dns.resumeFromForeground();
    unawaited(fastest.beginPrewarm(directory.locations));
  }

  Future<void> _shutdownNetwork() async {
    if (_shuttingDown) {
      return;
    }
    _shuttingDown = true;
    final tunnel = context.read<TunnelController>();
    final dns = context.read<DnsShieldController>();
    final fastest = context.read<FastestController>();
    try {
      await fastest.cancel();
    } catch (_) {}
    try {
      if (tunnel.isConnected || tunnel.isBusy) {
        await tunnel.disconnect();
      }
    } catch (_) {}
    try {
      if (dns.isConnected || dns.isBusy) {
        await dns.disconnect();
      }
    } catch (_) {}
  }

  void _runStartupAction() {
    final action = widget.startupAction;
    if (action == null || !mounted) {
      return;
    }
    if (action == 'dns') {
      unawaited(context.read<DnsShieldController>().connect());
    } else if (action == 'connect') {
      unawaited(_connectFastest());
    }
  }

  Future<void> _handleTrayAction(String action) async {
    switch (action) {
      case 'open':
        return;
      case 'quit':
        await _shutdownNetwork();
        await DesktopBridge.instance.exitApplication();
        return;
      case 'toggle':
        await _trayToggle();
        return;
      case 'switch':
        await _traySwitch();
        return;
    }
  }

  Future<void> _trayToggle() async {
    final tunnel = context.read<TunnelController>();
    final dns = context.read<DnsShieldController>();
    final fastest = context.read<FastestController>();
    if (tunnel.isBusy || dns.isBusy || fastest.busy || _shuttingDown) {
      return;
    }
    if (tunnel.isConnected) {
      await tunnel.disconnect();
      return;
    }
    if (dns.isConnected) {
      await dns.disconnect();
      return;
    }
    await _connectFastest();
  }

  Future<void> _traySwitch() async {
    final tunnel = context.read<TunnelController>();
    final dns = context.read<DnsShieldController>();
    final fastest = context.read<FastestController>();
    if (tunnel.isBusy || dns.isBusy || fastest.busy || _shuttingDown) {
      return;
    }
    if (tunnel.isConnected) {
      await tunnel.disconnect();
      await dns.connect();
      return;
    }
    if (dns.isConnected) {
      await dns.disconnect();
      await _connectFastest();
      return;
    }
    await dns.connect();
  }

  Future<void> _connectFastest() async {
    final directory = context.read<DirectoryController>();
    final fastest = context.read<FastestController>();
    final tunnel = context.read<TunnelController>();
    final preferences = context.read<PreferencesController>();
    final vault = context.read<PrivateVaultController>();
    if (directory.locations.isEmpty) {
      await _resumeForeground();
      return;
    }
    await fastest.startAndConnect(directory.locations);
    if (tunnel.isConnected || fastest.busy) {
      return;
    }
    final fallback = directory.connectionPool(limit: 12);
    if (fallback.length > 1) {
      await tunnel.connect(
        mode: 'global_location',
        transport: preferences.value.transportMode,
        nodes: fallback,
      );
      if (tunnel.isConnected) {
        await directory.syncSelectionWithLocation(
          tunnel.status?.location ?? '',
        );
        return;
      }
    }
    final mode = preferences.value.tunnelMode;
    final privateServer = vault.byId(preferences.value.selectedPrivateId);
    final node = privateServer?.node ?? directory.selectedNode;
    final pool = directory.connectionPool(
      limit: 12,
      preferred: privateServer != null
          ? [privateServer.node, ...vault.servers.map((server) => server.node)]
          : const [],
    );
    if (mode == 'warp_fast_shield') {
      await tunnel.connect(
        mode: mode,
        transport: preferences.value.transportMode,
        nodes: pool,
      );
      return;
    }
    if (node == null && pool.isEmpty) {
      return;
    }
    await tunnel.connect(
      mode: mode == 'fastest' ? 'global_location' : mode,
      transport: preferences.value.transportMode,
      nodes: pool,
    );
  }

  void _onDirectoryChanged() {
    _syncPrewarm();
  }

  void _syncPrewarm() {
    if (!mounted) {
      return;
    }
    final directory = _directory;
    if (directory == null || directory.locations.isEmpty) {
      return;
    }
    final signature = Object.hash(
      directory.load?.fetchedAt,
      directory.locations.length,
    );
    if (signature == _prewarmSignature) {
      return;
    }
    _prewarmSignature = signature;
    unawaited(
      context.read<FastestController>().beginPrewarm(directory.locations),
    );
  }

  @override
  void dispose() {
    _directory?.removeListener(_onDirectoryChanged);
    _tunnel?.removeListener(_onDesktopChanged);
    _dns?.removeListener(_onDesktopChanged);
    _preferences?.removeListener(_onDesktopChanged);
    _theme?.removeListener(_onDesktopChanged);
    _lifecycle?.removeListener(_onDesktopChanged);
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  Future<AppExitResponse> didRequestAppExit() async {
    if (defaultTargetPlatform != TargetPlatform.android) {
      await _shutdownNetwork();
    }
    return AppExitResponse.exit;
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    final tunnel = context.read<TunnelController>();
    final dns = context.read<DnsShieldController>();
    final directory = context.read<DirectoryController>();
    final fastest = context.read<FastestController>();
    if (state == AppLifecycleState.resumed) {
      tunnel.resumeFromForeground();
      dns.resumeFromForeground();
      unawaited(fastest.beginPrewarm(directory.locations));
      return;
    }
    tunnel.suspendForBackground();
    dns.suspendForBackground();
    directory.cancelLatencyRefresh();
    unawaited(fastest.suspendForBackground());
  }

  void _select(int index) {
    if (_index == index) {
      return;
    }
    setState(() => _index = index);
  }

  void _openCustomize(String mode) {
    setState(() {
      _customizeMode = mode;
      _index = 2;
    });
  }

  @override
  Widget build(BuildContext context) {
    final updateVisible = context.select<UpdateGateController, bool>(
      (gate) => gate.phase == UpdateGatePhase.updateAvailable,
    );

    return Scaffold(
      body: ObsidianBackdrop(
        child: LayoutBuilder(
          builder: (context, constraints) {
            final mobilePlatform =
                !kIsWeb &&
                (defaultTargetPlatform == TargetPlatform.android ||
                    defaultTargetPlatform == TargetPlatform.iOS);
            final useRail = !mobilePlatform && constraints.maxWidth >= 820;
            final screens = <Widget>[
              HomeScreen(
                active: _index == 0,
                onOpenLocations: () => _select(1),
                onOpenCustomize: _openCustomize,
                showSocialsButton: !useRail,
              ),
              LocationsScreen(
                active: _index == 1,
                onOpenSettings: () => _select(3),
                onOpenConnect: () => _select(0),
              ),
              CustomizeScreen(
                key: ValueKey<String>(_customizeMode),
                initialMode: _customizeMode,
              ),
              const SettingsScreen(),
            ];
            if (useRail) {
              return SafeArea(
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    _SideRail(index: _index, onSelected: _select),
                    Expanded(
                      child: Column(
                        children: [
                          if (updateVisible)
                            const Padding(
                              padding: EdgeInsets.fromLTRB(20, 14, 20, 0),
                              child: UpdateWarningBannerHost(),
                            ),
                          Expanded(
                            child: IndexedStack(
                              index: _index,
                              children: screens,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
              );
            }
            final bottomInset = MediaQuery.paddingOf(context).bottom;
            return SafeArea(
              bottom: false,
              child: Column(
                children: [
                  if (updateVisible)
                    const Padding(
                      padding: EdgeInsets.fromLTRB(16, 8, 16, 0),
                      child: UpdateWarningBannerHost(),
                    ),
                  Expanded(
                    child: IndexedStack(index: _index, children: screens),
                  ),
                  Padding(
                    padding: EdgeInsets.fromLTRB(16, 4, 16, 10 + bottomInset),
                    child: _FloatingDock(
                      index: _index,
                      destinations: _destinations,
                      onSelected: _select,
                    ),
                  ),
                ],
              ),
            );
          },
        ),
      ),
    );
  }
}

class _Destination {
  const _Destination(this.label, this.icon, this.activeIcon);

  final String label;
  final IconData icon;
  final IconData activeIcon;
}

class _FloatingDock extends StatelessWidget {
  const _FloatingDock({
    required this.index,
    required this.destinations,
    required this.onSelected,
  });

  final int index;
  final List<_Destination> destinations;
  final ValueChanged<int> onSelected;

  @override
  Widget build(BuildContext context) {
    return GlassChrome(
      radius: 32,
      padding: const EdgeInsets.all(5),
      child: SizedBox(
        height: 54,
        child: LayoutBuilder(
          builder: (context, box) {
            final count = destinations.length;
            final itemWidth = count == 0 ? 0.0 : box.maxWidth / count;
            return Stack(
              children: [
                if (itemWidth > 0)
                  AnimatedPositioned(
                    duration: const Duration(milliseconds: 280),
                    curve: const Cubic(0.22, 1.25, 0.36, 1),
                    left: index * itemWidth + 2,
                    top: 0,
                    bottom: 0,
                    width: itemWidth - 4,
                    child: CustomPaint(
                      foregroundPainter: const LiquidGlassRimPainter(
                        radius: 999,
                        accent: true,
                      ),
                      child: DecoratedBox(
                        decoration: BoxDecoration(
                          gradient: liquidGlassGradient(accent: true),
                          borderRadius: BorderRadius.circular(999),
                          border: Border.all(
                            color: AppColors.accentBright.withValues(
                              alpha: 0.62,
                            ),
                          ),
                          boxShadow: [
                            BoxShadow(
                              color: AppColors.accent.withValues(alpha: 0.38),
                              blurRadius: 18,
                              spreadRadius: 1,
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                Row(
                  children: [
                    for (var item = 0; item < destinations.length; item++)
                      Expanded(
                        child: _DockItem(
                          destination: destinations[item],
                          selected: item == index,
                          onTap: () => onSelected(item),
                        ),
                      ),
                  ],
                ),
              ],
            );
          },
        ),
      ),
    );
  }
}

class _DockItem extends StatelessWidget {
  const _DockItem({
    required this.destination,
    required this.selected,
    required this.onTap,
  });

  final _Destination destination;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      selected: selected,
      button: true,
      child: Material(
        color: Colors.transparent,
        child: InkWell(
          onTap: onTap,
          borderRadius: BorderRadius.circular(999),
          splashColor: AppColors.accent.withValues(alpha: 0.18),
          highlightColor: Colors.transparent,
          child: AnimatedScale(
            scale: selected ? 1.12 : 1.0,
            duration: const Duration(milliseconds: 240),
            curve: const Cubic(0.22, 1.25, 0.36, 1),
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                Icon(
                  selected ? destination.activeIcon : destination.icon,
                  size: 19,
                  color: selected ? AppColors.ink : AppColors.textSecondary,
                ),
                const SizedBox(height: 3),
                VText(
                  destination.label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: AppTypography.ui(
                    10.5,
                    selected ? FontWeight.w700 : FontWeight.w500,
                    color: selected ? AppColors.ink : AppColors.textSecondary,
                    letterSpacing: 0.1,
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _SideRail extends StatelessWidget {
  const _SideRail({required this.index, required this.onSelected});

  final int index;
  final ValueChanged<int> onSelected;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      width: 212,
      child: GlassPanel(
        radius: 0,
        padding: const EdgeInsetsDirectional.fromSTEB(14, 22, 14, 18),
        border: BorderDirectional(
          end: BorderSide(color: AppColors.hairline, width: 1),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Container(
                  width: 8,
                  height: 8,
                  decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    color: AppColors.accent,
                    boxShadow: [
                      BoxShadow(
                        color: AppColors.accent.withValues(alpha: 0.8),
                        blurRadius: 10,
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: 10),
                VText(
                  'VESPER',
                  style: AppTypography.ui(
                    15,
                    FontWeight.w700,
                    letterSpacing: 3.6,
                  ),
                ),
              ],
            ),
            const SizedBox(height: 26),
            for (
              var item = 0;
              item < _AppShellState._destinations.length;
              item++
            ) ...[
              _RailItem(
                destination: _AppShellState._destinations[item],
                selected: item == index,
                onTap: () => onSelected(item),
              ),
              const SizedBox(height: 3),
            ],
            const Spacer(),
            _RailFollow(onTap: () => showSocialsSheet(context)),
          ],
        ),
      ),
    );
  }
}

class _RailFollow extends StatelessWidget {
  const _RailFollow({required this.onTap});

  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        key: const Key('railFollowButton'),
        onTap: onTap,
        borderRadius: BorderRadius.circular(12),
        splashColor: AppColors.activeFill.withValues(alpha: 0.10),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 9),
          child: Row(
            children: [
              Icon(
                Icons.alternate_email_rounded,
                size: 15,
                color: AppColors.textMuted,
              ),
              const SizedBox(width: 10),
              Expanded(
                child: VText(
                  AppLocale.tr('Follow'),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: AppTypography.ui(
                    11.5,
                    FontWeight.w500,
                    color: AppColors.textMuted,
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _RailItem extends StatelessWidget {
  const _RailItem({
    required this.destination,
    required this.selected,
    required this.onTap,
  });

  final _Destination destination;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      selected: selected,
      button: true,
      child: Material(
        color: Colors.transparent,
        child: InkWell(
          onTap: onTap,
          borderRadius: BorderRadius.circular(10),
          splashColor: AppColors.ink.withValues(alpha: 0.05),
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 180),
            height: 44,
            padding: const EdgeInsets.symmetric(horizontal: 10),
            decoration: BoxDecoration(
              color: selected ? AppColors.accentSoft : Colors.transparent,
              borderRadius: BorderRadius.circular(999),
              border: Border.all(
                color: selected
                    ? AppColors.accentBright.withValues(alpha: 0.55)
                    : Colors.transparent,
              ),
              boxShadow: selected
                  ? [
                      BoxShadow(
                        color: AppColors.accent.withValues(alpha: 0.28),
                        blurRadius: 14,
                      ),
                    ]
                  : null,
            ),
            child: Row(
              children: [
                Icon(
                  selected ? destination.activeIcon : destination.icon,
                  size: 17,
                  color: selected ? AppColors.ink : AppColors.textSecondary,
                ),
                const SizedBox(width: 10),
                VText(
                  destination.label,
                  style: AppTypography.ui(
                    12.5,
                    selected ? FontWeight.w700 : FontWeight.w500,
                    color: selected ? AppColors.ink : AppColors.textSecondary,
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
