import 'dart:io';

import 'package:flutter/foundation.dart' show kIsWeb;
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import '../../core/android_vpn_bridge.dart';
import '../../core/preferences_controller.dart';
import '../../core/private_vault_controller.dart';
import '../../src/rust/api.dart' as rust;
import '../../src/rust/models.dart';
import '../../theme/app_colors.dart';
import '../../theme/app_typography.dart';
import '../../widgets/glass_button.dart';
import '../../widgets/glass_panel.dart';
import '../../widgets/page_header.dart';
import '../../widgets/screen_scroll.dart';
import '../../widgets/section_label.dart';
import '../../widgets/status_banner.dart';
import '../../l10n/v_text.dart';
import '../../l10n/app_locale.dart';

class PrivateVaultView extends StatelessWidget {
  const PrivateVaultView({
    super.key,
    required this.onOpenConnect,
    required this.onBackToPublic,
  });

  final VoidCallback onOpenConnect;
  final VoidCallback onBackToPublic;

  @override
  Widget build(BuildContext context) {
    final vault = context.watch<PrivateVaultController>();
    final preferences = context.watch<PreferencesController>();
    final selectedId = preferences.value.selectedPrivateId;
    return ScreenScroll(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          PageHeader(
            eyebrow: 'Your private servers',
            title: 'Private Servers',
            subtitle: 'Connect your own endpoint. Credentials stay encrypted on this device.',
            trailing: GlassIconButton(
              icon: Icons.public_rounded,
              tooltip: AppLocale.tr('Public directory'),
              onPressed: onBackToPublic,
            ),
          ),
          const SizedBox(height: 18),
          GlassPanel(
            padding: const EdgeInsets.all(16),
            child: Wrap(
              spacing: 10,
              runSpacing: 10,
              children: [
                GlassButton(
                  label: 'Paste from clipboard',
                  icon: Icons.content_paste_rounded,
                  variant: GlassButtonVariant.primary,
                  busy: vault.importing,
                  onPressed: vault.importing
                      ? null
                      : () => _importClipboard(context, vault, preferences),
                ),
                GlassButton(
                  label: (!kIsWeb && Platform.isWindows)
                      ? 'Import QR image'
                      : 'Scan QR code',
                  icon: (!kIsWeb && Platform.isWindows)
                      ? Icons.image_outlined
                      : Icons.qr_code_scanner_rounded,
                  busy: vault.importing,
                  onPressed: vault.importing
                      ? null
                      : () => _scanQr(context, vault, preferences),
                ),
                if (!kIsWeb && Platform.isWindows)
                  GlassButton(
                    label: 'QR from clipboard',
                    icon: Icons.content_paste_search_rounded,
                    busy: vault.importing,
                    onPressed: vault.importing
                        ? null
                        : () => _clipboardQr(context, vault, preferences),
                  ),
                GlassButton(
                  label: 'Add manually',
                  icon: Icons.edit_note_rounded,
                  onPressed: vault.importing
                      ? null
                      : () => _editServer(context, vault, null),
                ),
              ],
            ),
          ),
          if (vault.error != null) ...[
            const SizedBox(height: 12),
            StatusBanner(
              tone: StatusTone.danger,
              message: vault.error!,
              actionLabel: 'Dismiss',
              onAction: vault.clearError,
            ),
          ],
          const SizedBox(height: 20),
          SectionLabel(
            'Saved servers',
            trailing: VText(
              '${vault.servers.length} saved',
              style: AppTypography.mono(size: 10, color: AppColors.textMuted),
            ),
          ),
          const SizedBox(height: 10),
          if (vault.loading)
            const Padding(
              padding: EdgeInsets.symmetric(vertical: 36),
              child: Center(
                child: SizedBox(
                  width: 18,
                  height: 18,
                  child: CircularProgressIndicator(strokeWidth: 1.6),
                ),
              ),
            )
          else if (vault.servers.isEmpty)
            GlassPanel(
              padding: const EdgeInsets.all(24),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  VText(
                    'No private servers yet',
                    style: AppTypography.ui(14, FontWeight.w600),
                  ),
                  const SizedBox(height: 6),
                  VText(
                    'Paste a server link, scan a QR code, or add one manually. '
                    'Vesper validates it before saving.',
                    style: AppTypography.ui(
                      11.5,
                      FontWeight.w400,
                      color: AppColors.textMuted,
                      height: 1.5,
                    ),
                  ),
                ],
              ),
            )
          else
            for (final server in vault.servers) ...[
              _VaultServerCard(
                server: server,
                selected: server.id == selectedId,
                probing: vault.isProbing(server.id),
                onSelect: () => preferences.selectPrivateServer(server.id),
                onDirect: () =>
                    _useServer(context, preferences, server, 'global_location'),
                onDoubleHop: () =>
                    _useServer(context, preferences, server, 'double_hop'),
                onProbe: () => _probe(context, vault, server),
                onEdit: () => _editServer(context, vault, server),
                onDelete: () =>
                    _deleteServer(context, vault, preferences, server),
              ),
              const SizedBox(height: 10),
            ],
        ],
      ),
    );
  }

  Future<void> _importClipboard(
    BuildContext context,
    PrivateVaultController vault,
    PreferencesController preferences,
  ) async {
    final clipboard = await Clipboard.getData(Clipboard.kTextPlain);
    if (!context.mounted) {
      return;
    }
    final text = clipboard?.text?.trim() ?? '';
    if (text.isEmpty) {
      _snack(context, 'The clipboard does not contain import text.');
      return;
    }
    await _importText(context, vault, preferences, text, 'Clipboard');
  }

  Future<void> _scanQr(
    BuildContext context,
    PrivateVaultController vault,
    PreferencesController preferences,
  ) async {
    if (!kIsWeb && Platform.isWindows) {
      try {
        final path = await rust.windowsPickImage();
        if (path == null || path.isEmpty) {
          return;
        }
        final text = await rust.windowsDecodeQrImage(path: path);
        if (!context.mounted) {
          return;
        }
        await _importText(context, vault, preferences, text, 'QR');
      } catch (error) {
        if (context.mounted) {
          _snack(context, 'QR image import failed: $error');
        }
      }
      return;
    }
    try {
      final text = await AndroidVpnBridge().scanQrCode();
      if (!context.mounted) {
        return;
      }
      if (text == null || text.trim().isEmpty) {
        _snack(context, 'No QR code was captured.');
        return;
      }
      await _importText(context, vault, preferences, text, 'QR');
    } catch (error) {
      if (context.mounted) {
        _snack(context, 'QR scan failed: $error');
      }
    }
  }

  Future<void> _clipboardQr(
    BuildContext context,
    PrivateVaultController vault,
    PreferencesController preferences,
  ) async {
    try {
      final text = await rust.windowsImportQrClipboard();
      if (!context.mounted) {
        return;
      }
      if (text == null || text.trim().isEmpty) {
        _snack(context, 'The clipboard does not contain a QR image.');
        return;
      }
      await _importText(context, vault, preferences, text, 'QR');
    } catch (error) {
      if (context.mounted) {
        _snack(context, 'Clipboard QR import failed: $error');
      }
    }
  }

  Future<void> _importText(
    BuildContext context,
    PrivateVaultController vault,
    PreferencesController preferences,
    String text,
    String source,
  ) async {
    try {
      final result = await vault.importText(text);
      if (result.servers.length == 1 &&
          preferences.value.selectedPrivateId.isEmpty) {
        await preferences.selectPrivateServer(result.servers.first.id);
      }
      if (!context.mounted) {
        return;
      }
      final errors = result.errors.isEmpty
          ? ''
          : ' · ${result.errors.length} rejected: ${result.errors.first}';
      _snack(
        context,
        '$source · ${result.added} added · ${result.duplicates} duplicate$errors',
      );
    } catch (error) {
      if (context.mounted) {
        _snack(context, 'Import failed: $error');
      }
    }
  }

  Future<void> _useServer(
    BuildContext context,
    PreferencesController preferences,
    PrivateServer server,
    String mode,
  ) async {
    try {
      await preferences.selectPrivateServer(server.id);
      await preferences.setTunnelMode(mode);
      if (!context.mounted) {
        return;
      }
      onOpenConnect();
      _snack(
        context,
        mode == 'double_hop'
            ? '${server.label} selected · Double-Hop'
            : '${server.label} selected · Direct',
      );
    } catch (error) {
      if (context.mounted) {
        _snack(context, 'Could not select server: $error');
      }
    }
  }

  Future<void> _probe(
    BuildContext context,
    PrivateVaultController vault,
    PrivateServer server,
  ) async {
    try {
      final result = await vault.probe(server.id);
      if (!context.mounted) {
        return;
      }
      _snack(
        context,
        result.ok
            ? '${result.method} · ${result.latencyMs} ms · ${result.samples} samples'
            : 'Probe unavailable: ${result.error ?? result.method}',
      );
    } catch (error) {
      if (context.mounted) {
        _snack(context, 'Probe failed: $error');
      }
    }
  }

  Future<void> _editServer(
    BuildContext context,
    PrivateVaultController vault,
    PrivateServer? server,
  ) async {
    final result = await showDialog<_ServerEditResult>(
      context: context,
      builder: (context) => _ServerEditDialog(server: server),
    );
    if (result == null) {
      return;
    }
    try {
      final saved = await vault.saveServer(
        id: server?.id,
        label: result.label,
        raw: result.raw,
      );
      if (!context.mounted) {
        return;
      }
      await context.read<PreferencesController>().selectPrivateServer(saved.id);
      if (!context.mounted) {
        return;
      }
      _snack(context, server == null ? 'Server added' : 'Server updated');
    } catch (error) {
      if (context.mounted) {
        _snack(context, 'Could not save server: $error');
      }
    }
  }

  Future<void> _deleteServer(
    BuildContext context,
    PrivateVaultController vault,
    PreferencesController preferences,
    PrivateServer server,
  ) async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        backgroundColor: AppColors.surface,
        title: VText(
          'Delete ${server.label}?',
          style: AppTypography.ui(16, FontWeight.w600),
        ),
        content: VText(
          'The sealed credentials will be removed from this device.',
          style: AppTypography.ui(
            12,
            FontWeight.w400,
            color: AppColors.textSecondary,
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const VText('Cancel'),
          ),
          TextButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: const VText('Delete'),
          ),
        ],
      ),
    );
    if (confirmed != true) {
      return;
    }
    try {
      await vault.deleteServer(server.id);
      if (preferences.value.selectedPrivateId == server.id) {
        await preferences.clearPrivateServer();
      }
      if (context.mounted) {
        _snack(context, 'Private server deleted');
      }
    } catch (error) {
      if (context.mounted) {
        _snack(context, 'Delete failed: $error');
      }
    }
  }

  void _snack(BuildContext context, String message) {
    if (!context.mounted) {
      return;
    }
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: VText(message)));
  }
}

class _VaultServerCard extends StatelessWidget {
  const _VaultServerCard({
    required this.server,
    required this.selected,
    required this.probing,
    required this.onSelect,
    required this.onDirect,
    required this.onDoubleHop,
    required this.onProbe,
    required this.onEdit,
    required this.onDelete,
  });

  final PrivateServer server;
  final bool selected;
  final bool probing;
  final VoidCallback onSelect;
  final VoidCallback onDirect;
  final VoidCallback onDoubleHop;
  final VoidCallback onProbe;
  final VoidCallback onEdit;
  final VoidCallback onDelete;

  @override
  Widget build(BuildContext context) {
    final probe = server.lastProbeError != null
        ? 'Not reachable'
        : server.lastProbeMs == null
        ? 'Not tested'
        : '${server.lastProbeMs} ms';
    return GlassPanel(
      padding: const EdgeInsets.all(16),
      border: Border.all(
        color: selected
            ? AppColors.active.withValues(alpha: 0.8)
            : AppColors.hairline,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Container(
                width: 38,
                height: 38,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  gradient: liquidGlassGradient(accent: selected),
                  border: Border.all(
                    color: selected
                        ? AppColors.accentBright.withValues(alpha: 0.6)
                        : AppColors.glassBorder,
                  ),
                  boxShadow: [
                    BoxShadow(
                      color: AppColors.accent.withValues(
                        alpha: selected ? 0.30 : 0.0,
                      ),
                      blurRadius: 14,
                    ),
                  ],
                ),
                child: Icon(
                  Icons.vpn_lock_rounded,
                  size: 18,
                  color: selected ? AppColors.onActive : AppColors.ink,
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    VText(
                      server.label,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: AppTypography.ui(13, FontWeight.w600),
                    ),
                    const SizedBox(height: 3),
                    VText(
                      'Private server',
                      style: AppTypography.ui(
                        10.5,
                        FontWeight.w400,
                        color: AppColors.textMuted,
                      ),
                    ),
                  ],
                ),
              ),
              if (selected)
                Icon(
                  Icons.check_circle_rounded,
                  size: 18,
                  color: AppColors.live,
                ),
            ],
          ),
          const SizedBox(height: 10),
          Row(
            children: [
              Container(
                width: 6,
                height: 6,
                decoration: BoxDecoration(
                  color: server.lastProbeError == null
                      ? AppColors.live
                      : AppColors.caution,
                  shape: BoxShape.circle,
                ),
              ),
              const SizedBox(width: 7),
              Expanded(
                child: VText(
                  'Engine probe · $probe',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: AppTypography.mono(
                    size: 9.5,
                    color: AppColors.textMuted,
                  ),
                ),
              ),
              VText(
                'AES-GCM sealed',
                style: AppTypography.mono(size: 9, color: AppColors.textMuted),
              ),
            ],
          ),
          const SizedBox(height: 12),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              GlassButton(
                label: 'Use',
                icon: Icons.check_rounded,
                variant: selected
                    ? GlassButtonVariant.primary
                    : GlassButtonVariant.quiet,
                onPressed: onSelect,
              ),
              GlassButton(
                label: 'Connect',
                icon: Icons.north_east_rounded,
                onPressed: onDirect,
              ),
              GlassButton(
                label: 'Extra privacy',
                icon: Icons.alt_route_rounded,
                onPressed: onDoubleHop,
              ),
              GlassButton(
                label: probing ? 'Testing' : 'Test',
                icon: Icons.speed_rounded,
                busy: probing,
                onPressed: probing ? null : onProbe,
              ),
              GlassIconButton(
                icon: Icons.edit_rounded,
                tooltip: AppLocale.tr('Edit server'),
                onPressed: onEdit,
              ),
              GlassIconButton(
                icon: Icons.delete_outline_rounded,
                tooltip: AppLocale.tr('Delete server'),
                onPressed: onDelete,
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _ServerEditResult {
  const _ServerEditResult(this.label, this.raw);

  final String label;
  final String raw;
}

class _ServerEditDialog extends StatefulWidget {
  const _ServerEditDialog({this.server});

  final PrivateServer? server;

  @override
  State<_ServerEditDialog> createState() => _ServerEditDialogState();
}

class _ServerEditDialogState extends State<_ServerEditDialog> {
  late final TextEditingController _label;
  late final TextEditingController _raw;
  String? _error;

  @override
  void initState() {
    super.initState();
    _label = TextEditingController(text: widget.server?.label ?? '');
    _raw = TextEditingController(text: widget.server?.raw ?? '');
  }

  @override
  void dispose() {
    _label.dispose();
    _raw.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      backgroundColor: AppColors.surface,
      title: VText(
        widget.server == null ? 'Add private server' : 'Edit private server',
        style: AppTypography.ui(16, FontWeight.w600),
      ),
      content: SizedBox(
        width: 460,
        child: SingleChildScrollView(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              TextField(
                controller: _label,
                style: AppTypography.ui(12, FontWeight.w400),
                decoration: InputDecoration(
                  labelText: AppLocale.tr('Label'),
                  hintText: AppLocale.tr('e.g. Home WireGuard'),
                ),
              ),
              const SizedBox(height: 14),
              TextField(
                controller: _raw,
                minLines: 5,
                maxLines: 10,
                style: AppTypography.mono(size: 10.5),
                decoration: InputDecoration(
                  labelText: AppLocale.tr('URI or WireGuard .conf'),
                  hintText: AppLocale.tr(
                    'vless://…  |  hysteria2://…  |  [Interface]…',
                  ),
                  alignLabelWithHint: true,
                ),
              ),
              if (_error != null) ...[
                const SizedBox(height: 10),
                VText(
                  _error!,
                  style: AppTypography.ui(
                    10.5,
                    FontWeight.w400,
                    color: AppColors.alert,
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const VText('Cancel'),
        ),
        TextButton(onPressed: _submit, child: const VText('Save')),
      ],
    );
  }

  void _submit() {
    final label = _label.text.trim();
    final raw = _raw.text.trim();
    if (label.isEmpty || raw.isEmpty) {
      setState(() => _error = 'A label and server definition are required.');
      return;
    }
    Navigator.of(context).pop(_ServerEditResult(label, raw));
  }
}
