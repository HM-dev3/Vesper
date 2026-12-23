import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import '../../core/dns_shield_controller.dart';
import '../../theme/app_colors.dart';
import '../../theme/app_typography.dart';
import '../../widgets/empty_state.dart';
import '../../widgets/glass_button.dart';
import '../../widgets/glass_panel.dart';
import '../../widgets/obsidian_backdrop.dart';
import '../../l10n/v_text.dart';
import '../../l10n/app_locale.dart';

enum _FeedFilter { all, blocked, cached }

class DnsQueryFeedScreen extends StatefulWidget {
  const DnsQueryFeedScreen({super.key});

  @override
  State<DnsQueryFeedScreen> createState() => _DnsQueryFeedScreenState();
}

class _DnsQueryFeedScreenState extends State<DnsQueryFeedScreen>
    with WidgetsBindingObserver {
  final Object _telemetryOwner = Object();
  final TextEditingController _search = TextEditingController();
  DnsShieldController? _controller;
  _FeedFilter _filter = _FeedFilter.all;
  bool _resumed = true;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) {
        _syncTelemetry();
      }
    });
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _controller ??= context.read<DnsShieldController>();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    _resumed = state == AppLifecycleState.resumed;
    _syncTelemetry();
  }

  void _syncTelemetry() {
    final controller = _controller;
    if (controller == null) {
      return;
    }
    if (_resumed) {
      controller.acquireTelemetry(_telemetryOwner);
    } else {
      controller.releaseTelemetry(_telemetryOwner);
    }
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _controller?.releaseTelemetry(_telemetryOwner);
    _search.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final dns = context.watch<DnsShieldController>();
    final query = _search.text.trim().toLowerCase();
    final entries = dns.events.reversed
        .where((entry) {
          if (query.isNotEmpty && !entry.domain.contains(query)) {
            return false;
          }
          return switch (_filter) {
            _FeedFilter.all => true,
            _FeedFilter.blocked => entry.decision == 'blocked',
            _FeedFilter.cached =>
              entry.decision == 'cached' ||
                  entry.decision == 'allowed_override',
          };
        })
        .toList(growable: false);

    return Scaffold(
      backgroundColor: AppColors.canvas,
      body: ObsidianBackdrop(
        child: SafeArea(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Padding(
                padding: const EdgeInsetsDirectional.fromSTEB(20, 14, 20, 10),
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
                            'QUERY FEED · LIVE',
                            style: AppTypography.ui(
                              9.5,
                              FontWeight.w600,
                              color: AppColors.textMuted,
                              letterSpacing: 1.6,
                            ),
                          ),
                          const SizedBox(height: 4),
                          VText(
                            'DNS Shield decisions',
                            style: Theme.of(context).textTheme.headlineSmall,
                          ),
                        ],
                      ),
                    ),
                    Column(
                      crossAxisAlignment: CrossAxisAlignment.end,
                      children: [
                        VText(
                          '${dns.queries} queries',
                          style: AppTypography.mono(
                            size: 11,
                            color: AppColors.textSecondary,
                          ),
                        ),
                        if (dns.overrides.isNotEmpty)
                          TextButton(
                            onPressed: dns.clearOverrides,
                            style: TextButton.styleFrom(
                              padding: EdgeInsets.zero,
                              minimumSize: const Size(0, 24),
                              tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                            ),
                            child: VText(
                              'Clear ${dns.overrides.length} overrides',
                              style: AppTypography.ui(
                                9.5,
                                FontWeight.w600,
                                color: AppColors.caution,
                              ),
                            ),
                          ),
                      ],
                    ),
                  ],
                ),
              ),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 20),
                child: GlassPanel(
                  padding: const EdgeInsets.all(12),
                  child: Column(
                    children: [
                      TextField(
                        controller: _search,
                        onChanged: (_) => setState(() {}),
                        style: AppTypography.mono(
                          size: 12,
                          color: AppColors.ink,
                        ),
                        decoration: InputDecoration(
                          isDense: true,
                          hintText: AppLocale.tr('Search a domain'),
                          hintStyle: AppTypography.ui(
                            12,
                            FontWeight.w400,
                            color: AppColors.textMuted,
                          ),
                          prefixIcon: Icon(
                            Icons.search_rounded,
                            size: 18,
                            color: AppColors.textMuted,
                          ),
                          border: InputBorder.none,
                        ),
                      ),
                      const SizedBox(height: 8),
                      Row(
                        children: [
                          _FilterChip(
                            label: 'All',
                            selected: _filter == _FeedFilter.all,
                            onTap: () =>
                                setState(() => _filter = _FeedFilter.all),
                          ),
                          const SizedBox(width: 6),
                          _FilterChip(
                            label: 'Blocked',
                            selected: _filter == _FeedFilter.blocked,
                            onTap: () =>
                                setState(() => _filter = _FeedFilter.blocked),
                          ),
                          const SizedBox(width: 6),
                          _FilterChip(
                            label: 'Cached',
                            selected: _filter == _FeedFilter.cached,
                            onTap: () =>
                                setState(() => _filter = _FeedFilter.cached),
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
              ),
              const SizedBox(height: 10),
              if (dns.privateDnsActive)
                Padding(
                  padding: const EdgeInsetsDirectional.fromSTEB(20, 0, 20, 10),
                  child: VText(
                    'Private DNS is active on the underlying network; system DoT can bypass this local filter.',
                    style: AppTypography.ui(
                      10.5,
                      FontWeight.w400,
                      color: AppColors.caution,
                    ),
                  ),
                ),
              Expanded(
                child: entries.isEmpty
                    ? EmptyState(
                        icon: Icons.receipt_long_rounded,
                        title: dns.isConnected
                            ? 'Waiting for DNS traffic'
                            : 'DNS Shield is not active',
                        message: dns.isConnected
                            ? 'Open a website or application; real queries will appear here with measured latency.'
                            : 'Connect DNS Shield to stream real query decisions.',
                      )
                    : ListView.separated(
                        padding: const EdgeInsetsDirectional.fromSTEB(20, 4, 20, 24),
                        itemCount: entries.length,
                        separatorBuilder: (_, _) => const SizedBox(height: 8),
                        itemBuilder: (context, index) {
                          final entry = entries[index];
                          return _QueryRow(
                            entry: entry,
                            overrideAction: dns.overrideFor(entry.domain),
                            onAllow: () =>
                                dns.applyOverride(entry.domain, true),
                            onBlock: () =>
                                dns.applyOverride(entry.domain, false),
                          );
                        },
                      ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _FilterChip extends StatelessWidget {
  const _FilterChip({
    required this.label,
    required this.selected,
    required this.onTap,
  });

  final String label;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Expanded(
      child: Material(
        color: Colors.transparent,
        child: InkWell(
          onTap: onTap,
          borderRadius: BorderRadius.circular(8),
          child: Container(
            padding: const EdgeInsets.symmetric(vertical: 7),
            alignment: Alignment.center,
            decoration: BoxDecoration(
              color: selected
                  ? AppColors.activeFill.withValues(alpha: 0.4)
                  : Colors.transparent,
              borderRadius: BorderRadius.circular(8),
              border: Border.all(
                color: selected
                    ? AppColors.active.withValues(alpha: 0.65)
                    : AppColors.hairline,
              ),
            ),
            child: VText(
              label,
              style: AppTypography.ui(
                10.5,
                FontWeight.w600,
                color: selected ? AppColors.ink : AppColors.textMuted,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _QueryRow extends StatelessWidget {
  const _QueryRow({
    required this.entry,
    required this.overrideAction,
    required this.onAllow,
    required this.onBlock,
  });

  final DnsQueryEntry entry;
  final String? overrideAction;
  final VoidCallback onAllow;
  final VoidCallback onBlock;

  Color get _decisionColor => switch (entry.decision) {
    'blocked' => AppColors.alert,
    'cached' => AppColors.live,
    'allowed_override' => AppColors.caution,
    'error' => AppColors.alert,
    _ => AppColors.textSecondary,
  };

  @override
  Widget build(BuildContext context) {
    return GlassPanel(
      padding: const EdgeInsetsDirectional.fromSTEB(12, 10, 10, 10),
      radius: 12,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Expanded(
                child: VText(
                  entry.domain,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: AppTypography.mono(size: 12, color: AppColors.ink),
                ),
              ),
              const SizedBox(width: 8),
              VText(
                entry.qtype,
                style: AppTypography.mono(
                  size: 9.5,
                  color: AppColors.textMuted,
                ),
              ),
              const SizedBox(width: 8),
              VText(
                entry.latencyLabel,
                style: AppTypography.mono(
                  size: 10.5,
                  color: AppColors.textSecondary,
                ),
              ),
            ],
          ),
          const SizedBox(height: 7),
          Row(
            children: [
              _Badge(
                label: entry.decision.replaceAll('_', ' ').toUpperCase(),
                color: _decisionColor,
              ),
              const SizedBox(width: 6),
              Flexible(
                child: VText(
                  '${entry.protocol} · ${entry.upstreamName}',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: AppTypography.ui(
                    9.5,
                    FontWeight.w400,
                    color: AppColors.textMuted,
                  ),
                ),
              ),
              const Spacer(),
              _OverrideAction(
                label: 'Allow',
                selected: overrideAction == 'allow',
                onTap: onAllow,
              ),
              const SizedBox(width: 4),
              _OverrideAction(
                label: 'Block',
                selected: overrideAction == 'block',
                onTap: onBlock,
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _Badge extends StatelessWidget {
  const _Badge({required this.label, required this.color});

  final String label;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 3),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.14),
        borderRadius: BorderRadius.circular(5),
        border: Border.all(color: color.withValues(alpha: 0.38)),
      ),
      child: VText(label, style: AppTypography.mono(size: 8.5, color: color)),
    );
  }
}

class _OverrideAction extends StatelessWidget {
  const _OverrideAction({
    required this.label,
    required this.selected,
    required this.onTap,
  });

  final String label;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: selected ? null : onTap,
        borderRadius: BorderRadius.circular(6),
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 4),
          decoration: BoxDecoration(
            color: selected
                ? AppColors.activeFill.withValues(alpha: 0.45)
                : Colors.transparent,
            borderRadius: BorderRadius.circular(6),
            border: Border.all(
              color: selected
                  ? AppColors.active.withValues(alpha: 0.6)
                  : AppColors.hairline,
            ),
          ),
          child: VText(
            label,
            style: AppTypography.ui(
              9.5,
              FontWeight.w600,
              color: selected ? AppColors.ink : AppColors.textSecondary,
            ),
          ),
        ),
      ),
    );
  }
}
