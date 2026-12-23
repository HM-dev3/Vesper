import 'package:url_launcher/url_launcher.dart';

Future<bool> openVerifiedUpdateUrl(String? raw) async {
  final uri = Uri.tryParse(raw ?? '');
  if (uri == null || uri.scheme != 'https' || !uri.hasAuthority) {
    return false;
  }
  try {
    return await launchUrl(uri, mode: LaunchMode.externalApplication);
  } catch (_) {
    return false;
  }
}