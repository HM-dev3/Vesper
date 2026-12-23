import 'package:url_launcher/url_launcher.dart';

enum SocialPlatform { github, telegram, x, instagram, tiktok, facebook }

class SocialLink {
  const SocialLink({
    required this.platform,
    required this.name,
    required this.handle,
    required this.url,
  });

  final SocialPlatform platform;
  final String name;
  final String handle;
  final String url;

  bool get handleIsLabel => handle == name;
}

typedef SocialLinkOpener = Future<bool> Function(String url);

abstract final class SocialLinks {
  static List<SocialLink> _all = const [];
  static String _digest = '';

  static List<SocialLink> get all => _all;

  static String get digest => _digest;

  static bool get hydrated => _all.isNotEmpty;

  static SocialPlatform? platformFromId(String id) {
    return switch (id) {
      'github' => SocialPlatform.github,
      'telegram' => SocialPlatform.telegram,
      'x' => SocialPlatform.x,
      'instagram' => SocialPlatform.instagram,
      'tiktok' => SocialPlatform.tiktok,
      'facebook' => SocialPlatform.facebook,
      _ => null,
    };
  }

  static void hydrate(Iterable<SocialLink> entries, String digest) {
    final list = entries.toList(growable: false);
    if (list.length != 6) {
      throw StateError('The native socials registry returned ${list.length} entries.');
    }
    if (digest.length != 64) {
      throw StateError('The native socials digest is malformed.');
    }
    for (final link in list) {
      final uri = Uri.tryParse(link.url);
      if (uri == null || uri.scheme != 'https' || !uri.hasAuthority) {
        throw StateError('The native socials registry contains an invalid URL.');
      }
    }
    _all = List<SocialLink>.unmodifiable(list);
    _digest = digest;
  }
}

Future<bool> openSocialUrl(String url) async {
  final uri = Uri.tryParse(url);
  if (uri == null || uri.scheme != 'https' || !uri.hasAuthority) {
    return false;
  }
  try {
    if (await launchUrl(uri, mode: LaunchMode.externalApplication)) {
      return true;
    }
  } catch (_) {}
  try {
    return await launchUrl(uri, mode: LaunchMode.platformDefault);
  } catch (_) {
    return false;
  }
}
