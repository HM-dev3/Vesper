import 'package:material_ui/material_ui.dart';

class SupportAccount {
  const SupportAccount({
    required this.id,
    required this.platform,
    required this.handle,
    required this.action,
    required this.icon,
    required this.url,
  });

  final String id;
  final String platform;
  final String handle;
  final String action;
  final IconData icon;
  final String url;
}

String _decode(List<int> codes) => String.fromCharCodes(codes);

final List<SupportAccount> kSupportAccounts = <SupportAccount>[
  SupportAccount(
    id: 'youtube',
    platform: 'YouTube',
    handle: '@Hasib_on',
    action: 'Subscribe',
    icon: Icons.smart_display_rounded,
    url: _decode([
      104, 116, 116, 112, 115, 58, 47, 47, 119, 119, 119, 46, 121, 111, 117,
      116, 117, 98, 101, 46, 99, 111, 109, 47, 64, 72, 97, 115, 105, 98, 95,
      111, 110,
    ]),
  ),
  SupportAccount(
    id: 'instagram',
    platform: 'Instagram',
    handle: '@hasib_on_',
    action: 'Follow',
    icon: Icons.camera_alt_outlined,
    url: _decode([
      104, 116, 116, 112, 115, 58, 47, 47, 119, 119, 119, 46, 105, 110, 115,
      116, 97, 103, 114, 97, 109, 46, 99, 111, 109, 47, 104, 97, 115, 105, 98,
      95, 111, 110, 95, 47,
    ]),
  ),
  SupportAccount(
    id: 'tiktok',
    platform: 'TikTok',
    handle: '@hasib_on',
    action: 'Follow',
    icon: Icons.music_note_rounded,
    url: _decode([
      104, 116, 116, 112, 115, 58, 47, 47, 119, 119, 119, 46, 116, 105, 107,
      116, 111, 107, 46, 99, 111, 109, 47, 64, 104, 97, 115, 105, 98, 95, 111,
      110,
    ]),
  ),
];
