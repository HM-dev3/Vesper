class UpdateCountdownSegment {
  const UpdateCountdownSegment(this.text, {required this.numeric});

  final String text;
  final bool numeric;
}

class UpdateStrings {
  const UpdateStrings(this.language);

  final String language;

  bool get dari => language == 'fa_AF';

  static UpdateStrings of(String? language) =>
      UpdateStrings(language == 'fa_AF' ? 'fa_AF' : 'en');

  String get verifying => dari ? 'در حال تأیید Vesper…' : 'Verifying Vesper…';

  String get verificationTitle =>
      dari ? 'تأیید لازم است' : 'Verification required';

  String get verificationBody => dari
      ? 'برای تأیید Vesper، به اینترنت وصل شوید.'
      : 'Connect to the internet to verify Vesper.';

  String get retry => dari ? 'تلاش دوباره' : 'Retry';

  String get retrying => dari ? 'در حال تلاش…' : 'Retrying…';

  String get stillOffline => dari
      ? 'هنوز آفلاین هستید. اتصال خود را بررسی کنید و دوباره تلاش کنید.'
      : 'Still offline. Check your connection and try again.';

  String updateAvailableTitle(String version) =>
      dari ? 'نسخه جدید $version آماده است' : 'Update v$version available';

  String bannerTitle(String version) =>
      dari ? 'نسخه جدید $version' : 'Update v$version';

  String get dockLabel => dari
      ? 'کانال‌های رسمی و پشتیبانی'
      : 'Official Channels & Support';

  String get updateAction => dari ? 'به‌روزرسانی' : 'Update';

  String get lockTitle => dari ? 'به‌روزرسانی ضروری است' : 'Update required';

  String get lockBody => dari
      ? 'این نسخهٔ Vesper منقضی شده است. برای ادامه، آخرین نسخه را دانلود کنید.'
      : 'This version of Vesper has expired. Download the latest release to continue.';

  String get updateNow => dari ? 'به‌روزرسانی اکنون' : 'Update now';

  String get integrityTitle => dari
      ? 'بررسی یکپارچگی ناموفق شد'
      : 'Integrity check failed';

  String get integrityBody => dari
      ? 'این نسخه از Vesper قابل تأیید نیست. برای ادامه، فقط نسخهٔ رسمی و دست‌نخورده را از GitHub دانلود کنید.'
      : 'This Vesper installation could not be verified. Download the official untouched build from GitHub to continue.';

  String get linkError => dari
      ? 'باز کردن پیوند به‌روزرسانی ممکن نشد.'
      : 'Could not open the update link.';

  String get channelName => dari ? 'به‌روزرسانی‌های Vesper' : 'Vesper updates';

  String get channelDescription => dari
      ? 'بررسی نسخه‌های جدید در پس‌زمینه'
      : 'Background version checks for Vesper';

  String get notificationTitle => dari
      ? 'نسخه جدید Vesper آماده است'
      : 'A new Vesper version is available';

  String notificationBody(String version, [Duration? remaining]) {
    return dari
        ? 'نسخه $version آماده است. برای دریافت آن به‌روزرسانی کنید.'
        : 'Version $version is ready. Update to receive it.';
  }

  String get notificationLockTitle =>
      dari ? 'به‌روزرسانی Vesper ضروری است' : 'Vesper update required';

  String get notificationLockBody => dari
      ? 'این نسخه منقضی شده است. برای به‌روزرسانی، Vesper را باز کنید.'
      : 'This version has expired. Open Vesper to update.';

  List<UpdateCountdownSegment> remainingSegments(Duration remaining) {
    return [
      ..._coreSegments(remaining),
      UpdateCountdownSegment(' $remainingSuffix', numeric: false),
    ];
  }

  List<UpdateCountdownSegment> pillSegments(Duration remaining) {
    final core = _coreSegments(remaining);
    if (dari) {
      return core;
    }
    return [...core, const UpdateCountdownSegment(' left', numeric: false)];
  }

  List<UpdateCountdownSegment> _coreSegments(Duration remaining) {
    final safeMs = remaining.inMilliseconds < 0 ? 0 : remaining.inMilliseconds;
    final totalMinutes = safeMs ~/ 60000;
    final days = safeMs ~/ Duration.millisecondsPerDay;
    final hours = (safeMs ~/ Duration.millisecondsPerHour) % 24;
    final segments = <UpdateCountdownSegment>[];
    if (days > 0) {
      if (dari) {
        segments.add(UpdateCountdownSegment('$days', numeric: true));
        segments.add(const UpdateCountdownSegment(' روز و ', numeric: false));
        segments.add(UpdateCountdownSegment('$hours', numeric: true));
        segments.add(const UpdateCountdownSegment(' ساعت', numeric: false));
      } else {
        segments.add(
          UpdateCountdownSegment('${days}d ${hours}h', numeric: true),
        );
      }
    } else {
      final fullHours = safeMs ~/ Duration.millisecondsPerHour;
      if (fullHours > 0) {
        final minutes = totalMinutes - fullHours * 60;
        if (dari) {
          segments.add(UpdateCountdownSegment('$fullHours', numeric: true));
          segments.add(const UpdateCountdownSegment(' ساعت و ', numeric: false));
          segments.add(UpdateCountdownSegment('$minutes', numeric: true));
          segments.add(const UpdateCountdownSegment(' دقیقه', numeric: false));
        } else {
          segments.add(
            UpdateCountdownSegment(
              '${fullHours}h ${minutes.toString()}m',
              numeric: true,
            ),
          );
        }
      } else if (totalMinutes > 0) {
        if (dari) {
          segments.add(UpdateCountdownSegment('$totalMinutes', numeric: true));
          segments.add(const UpdateCountdownSegment(' دقیقه', numeric: false));
        } else {
          segments.add(UpdateCountdownSegment('${totalMinutes}m', numeric: true));
        }
      } else {
        segments.add(
          UpdateCountdownSegment(
            dari ? 'کمتر از یک دقیقه' : '<1 min',
            numeric: false,
          ),
        );
      }
    }
    return segments;
  }

  String get remainingSuffix => dari ? 'باقی‌مانده' : 'left';

  String remainingPlain(Duration remaining) =>
      remainingSegments(remaining).map((segment) => segment.text).join();

  String remainingPillPlain(Duration remaining) =>
      pillSegments(remaining).map((segment) => segment.text).join();

  String? notes({String? notesEn, String? notesFaAf}) {
    final chosen = dari ? notesFaAf : notesEn;
    if (chosen == null) {
      return null;
    }
    final trimmed = chosen.trim();
    return trimmed.isEmpty ? null : trimmed;
  }
}