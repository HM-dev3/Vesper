import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import '../../core/dns_shield_controller.dart';
import '../../src/rust/models.dart';
import '../../theme/app_colors.dart';
import '../../theme/app_typography.dart';
import '../../widgets/glass_button.dart';
import '../../widgets/glass_panel.dart';
import '../../l10n/v_text.dart';
import '../../l10n/app_locale.dart';

Future<void> showDnsRacerSheet(BuildContext context) {
  return showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    backgroundColor: Colors.transparent,
    barrierColor: Colors.black.withValues(alpha: 0.62),
    builder: (_) => const DnsRacerSheet(),
  );
}

class DnsRacerSheet extends StatefulWidget {
  const DnsRacerSheet({super.key});

  @override
  State<DnsRacerSheet> createState() => _DnsRacerSheetState();
}

class _DnsRacerSheetState extends State<DnsRacerSheet> {
  bool _started = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_started) {
      return;
    }
    _started = true;
    final dns = context.read<DnsShieldController>();
    if (dns.raceResults.isEmpty) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) {
          dns.race();
        }
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final dns = context.watch<DnsShieldController>();
    final results = dns.raceResults;
    final maxMedian = results.fold<double>(
      1,
      (value, result) => result.medianMs > value ? result.medianMs : value,
    );
    return FractionallySizedBox(
      heightFactor: 0.88,
      child: Container(
        decoration: BoxDecoration(
          color: AppColors.surface,
          borderRadius: BorderRadius.vertical(top: Radius.circular(26)),
          border: Border(top: BorderSide(color: AppColors.hairline)),
        ),
        child: SafeArea(
          top: false,
          child: Padding(
            padding: const EdgeInsetsDirectional.fromSTEB(20, 12, 20, 20),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Center(
                  child: Container(
                    width: 42,
                    height: 4,
                    decoration: BoxDecoration(
                      color: AppColors.textMuted,
                      borderRadius: BorderRadius.circular(2),
                    ),
                  ),
                ),
                const SizedBox(height: 16),
                Row(
                  children: [
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          VText(
                            'ISP latency racer',
                            style: Theme.of(context).textTheme.headlineSmall,
                          ),
                          const SizedBox(height: 6),
                          VText(
                            'Five staggered encrypted probes per resolver. Median, P95, jitter and loss come from the live device path.',
                            style: AppTypography.ui(
                              11.5,
                              FontWeight.w400,
                              color: AppColors.textMuted,
                              height: 1.45,
                            ),
                          ),
                        ],
                      ),
                    ),
                    GlassIconButton(
                      icon: Icons.close_rounded,
                      tooltip: AppLocale.tr('Close'),
                      onPressed: () => Navigator.of(context).pop(),
                    ),
                  ],
                ),
                const SizedBox(height: 16),
                if (dns.raceRunning && results.isEmpty)
                  Expanded(
                    child: Center(
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          const CircularProgressIndicator(strokeWidth: 1.8),
                          const SizedBox(height: 14),
                          VText(
                            'Probing DoQ, DoH and DoT endpoints…',
                            style: AppTypography.mono(
                              size: 11.5,
                              color: AppColors.textSecondary,
                            ),
                          ),
                        ],
                      ),
                    ),
                  )
                else if (results.isEmpty)
                  Expanded(
                    child: Center(
                      child: VText(
                        dns.message.isEmpty
                            ? 'No resolver results yet.'
                            : dns.message,
                        textAlign: TextAlign.center,
                        style: AppTypography.ui(
                          12,
                          FontWeight.w400,
                          color: AppColors.textMuted,
                        ),
                      ),
                    ),
                  )
                else
                  Expanded(
                    child: ListView.separated(
                      itemCount: results.length,
                      separatorBuilder: (_, _) => const SizedBox(height: 10),
                      itemBuilder: (context, index) {
                        final result = results[index];
                        return _RaceRow(
                          result: result,
                          maxMedian: maxMedian,
                          connected: dns.isConnected,
                          current: dns.settings.resolverId == result.presetId,
                          onApply: () async {
                            Navigator.of(context).pop();
                            await dns.applyResolver(result.presetId);
                          },
                        );
                      },
                    ),
                  ),
                const SizedBox(height: 10),
                Row(
                  children: [
                    Expanded(
                      child: GlassButton(
                        label: dns.raceRunning ? 'Racing…' : 'Race again',
                        icon: Icons.speed_rounded,
                        busy: dns.raceRunning,
                        onPressed: dns.raceRunning ? null : dns.race,
                        expand: true,
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _RaceRow extends StatelessWidget {
  const _RaceRow({
    required this.result,
    required this.maxMedian,
    required this.connected,
    required this.current,
    required this.onApply,
  });

  final DnsRaceResult result;
  final double maxMedian;
  final bool connected;
  final bool current;
  final VoidCallback onApply;

  @override
  Widget build(BuildContext context) {
    final success = result.successes > 0;
    final ratio = success
        ? (result.medianMs / maxMedian).clamp(0.04, 1.0)
        : 1.0;
    return GlassPanel(
      padding: const EdgeInsets.all(13),
      radius: 14,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Expanded(
                child: VText(
                  result.label,
                  style: AppTypography.ui(
                    12.5,
                    FontWeight.w600,
                    color: AppColors.ink,
                  ),
                ),
              ),
              if (result.fallback)
                Padding(
                  padding: const EdgeInsetsDirectional.only(end: 8),
                  child: VText(
                    result.protocol,
                    style: AppTypography.mono(
                      size: 9,
                      color: AppColors.caution,
                    ),
                  ),
                ),
              VText(
                success
                    ? '${result.medianMs.toStringAsFixed(1)} ms'
                    : 'unreachable',
                style: AppTypography.mono(
                  size: 12.5,
                  color: success ? AppColors.ink : AppColors.alert,
                ),
              ),
            ],
          ),
          const SizedBox(height: 9),
          ClipRRect(
            borderRadius: BorderRadius.circular(4),
            child: SizedBox(
              height: 7,
              child: Stack(
                children: [
                  Container(color: AppColors.glassTint),
                  TweenAnimationBuilder<double>(
                    tween: Tween(begin: 0, end: ratio),
                    duration: const Duration(milliseconds: 700),
                    curve: Curves.easeOutCubic,
                    builder: (context, value, child) {
                      return FractionallySizedBox(
                        widthFactor: value,
                        child: Container(
                          decoration: BoxDecoration(
                            gradient: LinearGradient(
                              colors: success
                                  ? [AppColors.active, AppColors.live]
                                  : [AppColors.alert, AppColors.activeFill],
                            ),
                          ),
                        ),
                      );
                    },
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(height: 8),
          Row(
            children: [
              Expanded(
                child: VText(
                  success
                      ? '${result.protocol} · jitter ${result.jitterMs.toStringAsFixed(1)} ms · P95 ${result.p95Ms.toStringAsFixed(0)} ms · loss ${result.lossPct.toStringAsFixed(0)}%'
                      : (result.lastError ?? 'All probes failed'),
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: AppTypography.ui(
                    10,
                    FontWeight.w400,
                    color: AppColors.textMuted,
                    height: 1.35,
                  ),
                ),
              ),
              const SizedBox(width: 8),
              if (success)
                GlassButton(
                  label: current
                      ? 'Selected'
                      : connected
                      ? 'Switch'
                      : 'Use',
                  onPressed: current ? null : onApply,
                ),
            ],
          ),
        ],
      ),
    );
  }
}
