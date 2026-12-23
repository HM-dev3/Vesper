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

Future<void> showCustomResolverSheet(
  BuildContext context, {
  DnsCustomResolver? resolver,
}) {
  return showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    backgroundColor: Colors.transparent,
    barrierColor: Colors.black.withValues(alpha: 0.62),
    builder: (_) => DnsCustomResolverSheet(resolver: resolver),
  );
}

class DnsCustomResolverSheet extends StatefulWidget {
  const DnsCustomResolverSheet({super.key, this.resolver});

  final DnsCustomResolver? resolver;

  @override
  State<DnsCustomResolverSheet> createState() => _DnsCustomResolverSheetState();
}

class _DnsCustomResolverSheetState extends State<DnsCustomResolverSheet> {
  late final TextEditingController _name;
  late final TextEditingController _endpoint;
  late final TextEditingController _hostname;
  late final TextEditingController _bootstrapV4;
  late final TextEditingController _bootstrapV6;
  late String _protocol;
  bool _saving = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    final resolver = widget.resolver;
    _name = TextEditingController(text: resolver?.name ?? '');
    _endpoint = TextEditingController(text: resolver?.endpoint ?? '');
    _hostname = TextEditingController(text: resolver?.hostname ?? '');
    _bootstrapV4 = TextEditingController(
      text: resolver?.bootstrapV4.join(', ') ?? '',
    );
    _bootstrapV6 = TextEditingController(
      text: resolver?.bootstrapV6.join(', ') ?? '',
    );
    _protocol = resolver?.protocol ?? 'doh';
  }

  @override
  void dispose() {
    _name.dispose();
    _endpoint.dispose();
    _hostname.dispose();
    _bootstrapV4.dispose();
    _bootstrapV6.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    setState(() {
      _saving = true;
      _error = null;
    });
    try {
      final controller = context.read<DnsShieldController>();
      await controller.saveCustomResolver(
        id: widget.resolver?.id,
        name: _name.text,
        protocol: _protocol,
        endpoint: _endpoint.text,
        hostname: _hostname.text,
        bootstrapV4: _split(_bootstrapV4.text),
        bootstrapV6: _split(_bootstrapV6.text),
      );
      if (mounted) {
        Navigator.of(context).pop();
      }
    } catch (error) {
      if (mounted) {
        setState(() {
          _saving = false;
          _error = '$error';
        });
      }
    }
  }

  List<String> _split(String value) => value
      .split(',')
      .map((entry) => entry.trim())
      .where((entry) => entry.isNotEmpty)
      .toList(growable: false);

  @override
  Widget build(BuildContext context) {
    final bottom = MediaQuery.viewInsetsOf(context).bottom;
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
          child: SingleChildScrollView(
            padding: EdgeInsetsDirectional.fromSTEB(20, 14, 20, 20 + bottom),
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
                      child: VText(
                        widget.resolver == null
                            ? 'Add custom resolver'
                            : 'Edit custom resolver',
                        style: Theme.of(context).textTheme.headlineSmall,
                      ),
                    ),
                    GlassIconButton(
                      icon: Icons.close_rounded,
                      tooltip: AppLocale.tr('Close'),
                      onPressed: () => Navigator.of(context).pop(),
                    ),
                  ],
                ),
                const SizedBox(height: 8),
                VText(
                  'A custom resolver is private input, not a signed directory entry. Bootstrap IPs keep the first hop leak-free.',
                  style: AppTypography.ui(
                    11.5,
                    FontWeight.w400,
                    color: AppColors.textMuted,
                    height: 1.45,
                  ),
                ),
                const SizedBox(height: 16),
                _Field(label: 'NAME', controller: _name, hint: 'My resolver'),
                _ProtocolPicker(
                  value: _protocol,
                  onChanged: (value) => setState(() => _protocol = value),
                ),
                _Field(
                  label: 'ENDPOINT',
                  controller: _endpoint,
                  hint: _protocol == 'doh'
                      ? 'https://dns.example/dns-query'
                      : _protocol == 'doq' || _protocol == 'dot'
                      ? 'dns.example:853'
                      : '203.0.113.53:53',
                ),
                _Field(
                  label: 'TLS HOSTNAME',
                  controller: _hostname,
                  hint: 'dns.example',
                ),
                _Field(
                  label: 'BOOTSTRAP IPv4',
                  controller: _bootstrapV4,
                  hint: '203.0.113.53, 203.0.113.54',
                ),
                _Field(
                  label: 'BOOTSTRAP IPv6',
                  controller: _bootstrapV6,
                  hint: '2001:db8::53',
                ),
                if (_error != null) ...[
                  const SizedBox(height: 10),
                  VText(
                    _error!,
                    style: AppTypography.ui(
                      11,
                      FontWeight.w400,
                      color: AppColors.alert,
                    ),
                  ),
                ],
                const SizedBox(height: 16),
                Row(
                  children: [
                    Expanded(
                      child: GlassButton(
                        label: _saving ? 'Saving…' : 'Save resolver',
                        icon: Icons.save_rounded,
                        busy: _saving,
                        onPressed: _saving ? null : _save,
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

class _Field extends StatelessWidget {
  const _Field({
    required this.label,
    required this.controller,
    required this.hint,
  });

  final String label;
  final TextEditingController controller;
  final String hint;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: GlassPanel(
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
        radius: 12,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            VText(
              label,
              style: AppTypography.ui(
                9,
                FontWeight.w600,
                color: AppColors.textMuted,
                letterSpacing: 1.3,
              ),
            ),
            TextField(
              controller: controller,
              style: AppTypography.mono(size: 12, color: AppColors.ink),
              decoration: InputDecoration(
                isDense: true,
                hintText: AppLocale.tr(hint),
                hintStyle: AppTypography.ui(
                  11,
                  FontWeight.w400,
                  color: AppColors.textMuted,
                ),
                border: InputBorder.none,
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _ProtocolPicker extends StatelessWidget {
  const _ProtocolPicker({required this.value, required this.onChanged});

  final String value;
  final ValueChanged<String> onChanged;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: Row(
        children: [
          for (final protocol in const ['doq', 'doh', 'dot', 'udp']) ...[
            Expanded(
              child: GestureDetector(
                onTap: () => onChanged(protocol),
                child: Container(
                  padding: const EdgeInsets.symmetric(vertical: 9),
                  alignment: Alignment.center,
                  decoration: BoxDecoration(
                    color: value == protocol
                        ? AppColors.activeFill.withValues(alpha: 0.35)
                        : AppColors.surface,
                    borderRadius: BorderRadius.circular(9),
                    border: Border.all(
                      color: value == protocol
                          ? AppColors.active.withValues(alpha: 0.7)
                          : AppColors.hairline,
                    ),
                  ),
                  child: VText(
                    protocol.toUpperCase(),
                    style: AppTypography.mono(
                      size: 10.5,
                      color: value == protocol
                          ? AppColors.ink
                          : AppColors.textSecondary,
                    ),
                  ),
                ),
              ),
            ),
            if (protocol != 'udp') const SizedBox(width: 6),
          ],
        ],
      ),
    );
  }
}
