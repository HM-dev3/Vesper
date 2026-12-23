// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for Persian (`fa`).
class AppLocalizationsFa extends AppLocalizations {
  AppLocalizationsFa([String locale = 'fa']) : super(locale);

  @override
  String get appTitle => 'Vesper';

  @override
  String get language => 'زبان';

  @override
  String get languageEnglish => 'English';

  @override
  String get languageDari => 'دری (افغانستان)';

  @override
  String get navHome => 'خانه';

  @override
  String get navLocations => 'موقعیت‌ها';

  @override
  String get navCustomize => 'شخصی‌سازی';

  @override
  String get navSettings => 'تنظیمات';

  @override
  String get windowsSection => 'ویندوز';

  @override
  String get launchAtStartup => 'اجرای Vesper هنگام شروع ویندوز';

  @override
  String get minimizeToTray => 'هنگام بستن به سینی سیستم کوچک شود';

  @override
  String get transportMode => 'انتقال';

  @override
  String get fullSystemTun => 'TUN سراسری سیستم';

  @override
  String get systemProxy => 'پراکسی سیستم';

  @override
  String get enableTunAdmin => 'فعال‌سازی TUN سراسری (مدیر)';

  @override
  String get importQrImage => 'واردکردن تصویر QR';

  @override
  String get qrFromClipboard => 'QR از حافظه';

  @override
  String get browseExe => 'انتخاب فایل .exe';

  @override
  String get connectFastest => 'اتصال به سریع‌ترین';

  @override
  String get switchToDnsShield => 'تغییر به سپر DNS';

  @override
  String get switchToVpn => 'تغییر به VPN';

  @override
  String get openVesper => 'باز کردن Vesper';

  @override
  String get quitVesper => 'خروج از Vesper';

  @override
  String get updateVerifying => 'در حال تأیید Vesper…';

  @override
  String get updateVerificationTitle => 'تأیید لازم است';

  @override
  String get updateVerificationBody =>
      'برای تأیید Vesper، به اینترنت وصل شوید.';

  @override
  String get updateRetry => 'تلاش دوباره';

  @override
  String get updateRetrying => 'در حال تلاش…';

  @override
  String get updateStillOffline =>
      'هنوز آفلاین هستید. اتصال خود را بررسی کنید و دوباره تلاش کنید.';

  @override
  String updateAvailableTitle(String version) {
    return 'نسخه جدید $version آماده است';
  }

  @override
  String get updateAction => 'به‌روزرسانی';

  @override
  String get updateLockTitle => 'به‌روزرسانی ضروری است';

  @override
  String get updateLockBody =>
      'این نسخهٔ Vesper منقضی شده است. برای ادامه، آخرین نسخه را دانلود کنید.';

  @override
  String get updateNow => 'به‌روزرسانی اکنون';

  @override
  String get updateLinkError => 'باز کردن پیوند به‌روزرسانی ممکن نشد.';

  @override
  String updateRemainingDaysHours(int days, int hours) {
    return '$days روز و $hours ساعت';
  }

  @override
  String updateRemainingHoursMinutes(int hours, int minutes) {
    return '$hours ساعت و $minutes دقیقه';
  }

  @override
  String updateRemainingMinutes(int minutes) {
    return '$minutes دقیقه';
  }

  @override
  String get updateRemainingLessThanMinute => 'کمتر از یک دقیقه';

  @override
  String get updateRemainingSuffix => 'باقی‌مانده';

  @override
  String get updateNotificationTitle => 'نسخه جدید Vesper آماده است';

  @override
  String updateNotificationBody(String version, String time) {
    return 'نسخه $version آماده است. $time تا پایان اعتبار این نسخه باقی مانده است.';
  }

  @override
  String updateNotificationBodyNoDeadline(String version) {
    return 'نسخه $version آماده است. برای دریافت آن به‌روزرسانی کنید.';
  }

  @override
  String get updateNotificationLockTitle => 'به‌روزرسانی Vesper ضروری است';

  @override
  String get updateNotificationLockBody =>
      'این نسخه منقضی شده است. برای به‌روزرسانی، Vesper را باز کنید.';

  @override
  String get updateChannelName => 'به‌روزرسانی‌های Vesper';

  @override
  String get updateChannelDescription => 'بررسی نسخه‌های جدید در پس‌زمینه';

  @override
  String get socials => 'شبکه‌های اجتماعی';

  @override
  String get socialsHeader => 'شبکه‌های اجتماعی';

  @override
  String get socialsSubtitle => 'کانال‌های رسمی، نسخه‌های جدید و پشتیبانی';

  @override
  String get socialsSettingsEntry => 'سازنده و شبکه‌های اجتماعی';

  @override
  String get socialsDockLabel => 'کانال‌های رسمی و پشتیبانی';

  @override
  String updateBannerTitle(String version) {
    return 'نسخه جدید $version';
  }

  @override
  String get onboardingWelcomeTitle => 'به Vesper خوش آمدید';

  @override
  String get onboardingWelcomeSubtitle => 'خصوصی، سریع و بی‌دردسر.';

  @override
  String get onboardingFeature1Title => 'سریع‌ترین VPN رمزگذاری‌شده';

  @override
  String get onboardingFeature1Body =>
      'به‌طور خودکار به سریع‌ترین سرور تأییدشده یا Cloudflare WARP با حفاظت کامل در برابر نشت وصل می‌شود.';

  @override
  String get onboardingFeature2Title => 'سپر DNS بدون هزینهٔ اضافی و حالت بازی';

  @override
  String get onboardingFeature2Body =>
      'تبلیغات و ردیاب‌ها را به‌صورت محلی مسدود می‌کند و سرورهای بازی را بدون عبور ترافیک بازی از تونل از پیش آماده می‌کند.';

  @override
  String get onboardingFeature3Title => 'حریم خصوصی در اولویت دستگاه';

  @override
  String get onboardingFeature3Body =>
      'بدون حساب، بدون تبلیغ، بدون ردیابی. اطلاعات محرمانه در دستگاه شما محفوظ می‌ماند.';

  @override
  String get onboardingContinue => 'ادامه';

  @override
  String get onboardingPrivacyTitle => 'حریم خصوصی قابل بررسی';

  @override
  String get onboardingPrivacyBody1 =>
      'Vesper هیچ حساب کاربری ندارد و هرگز ترافیک شما را ثبت نمی‌کند. مسیرها از سرورهای عمومی رایگان، Cloudflare WARP یا سرور شخصی BYOS شما استفاده می‌کنند.';

  @override
  String get onboardingPrivacyBody2 =>
      'فیلتر DNS کاملاً روی دستگاه شما اجرا می‌شود و برنامه نسخهٔ خود را به‌صورت آنلاین و با بررسی امضاشدهٔ به‌روزرسانی تأیید می‌کند.';

  @override
  String get onboardingAgreement => 'موافقم و ادامه می‌دهم';

  @override
  String get onboardingPermissionsTitle => 'تنظیم دسترسی‌ها';

  @override
  String get onboardingPermissionsSubtitle =>
      'Vesper برای محافظت از همان اولین لمس به این دسترسی‌ها نیاز دارد.';

  @override
  String get onboardingVpnTitle => 'حفاظت VPN';

  @override
  String get onboardingVpnBody =>
      'لازم است تا اندروید اجازهٔ ایجاد تونل رمزگذاری‌شده را به Vesper بدهد.';

  @override
  String get onboardingNotificationsTitle => 'اعلان‌ها';

  @override
  String get onboardingNotificationsBody =>
      'وضعیت سپر فعال، قطع سریع و هشدارهای به‌روزرسانی. اندروید ۱۳ و جدیدتر.';

  @override
  String get onboardingBatteryTitle => 'پایداری در پس‌زمینه';

  @override
  String get onboardingBatteryBody =>
      'اختیاری. مانع بسته‌شدن تونل فعال توسط مدیریت تهاجمی باتری می‌شود.';

  @override
  String get onboardingGranted => 'داده شد';

  @override
  String get onboardingAllow => 'اجازه';

  @override
  String get onboardingOptional => 'اختیاری';

  @override
  String get onboardingFinish => 'پایان';

  @override
  String get follow => 'دنبال کنید';

  @override
  String get gamingAntiSpike => 'ضدجهش';

  @override
  String get gamingWifiOn => 'وای‌فای روشن';

  @override
  String get gamingEthernetDirect => 'اترنت · مستقیم';

  @override
  String get gamingIdle => 'بی‌کار';

  @override
  String get gamingJitter => 'لرزش';

  @override
  String get gamingWarmed => 'پیش‌گرم';

  @override
  String get gamingLinkWifiLowLatency => 'وای‌فای کم‌تأخیر';

  @override
  String get gamingLinkEthernet => 'اترنت مستقیم';

  @override
  String get gamingLinkCellular => 'موبایل مستقیم';

  @override
  String get gamingLinkDirect => 'پیوند مستقیم';

  @override
  String get gamingLabelLink => 'پیوند';

  @override
  String get gamingLabelResolver => 'تحلیل‌گر';

  @override
  String get gamingLabelWarmed => 'آماده';

  @override
  String get gamingLabelLookup => 'جست‌وجو';

  @override
  String get gamingLabelRouting => 'مسیریابی';

  @override
  String get gamingEcsSection => 'مسیریابی جغرافیایی بهینه';

  @override
  String get gamingEcsTitle => 'مسیریابی جغرافیایی بهینه';

  @override
  String get gamingEcsSubtitle =>
      'تحلیل‌گرهای جغرافیایی را تا ۸ میلی‌ثانیه ترجیح می‌دهد تا سرورهای بازی نزدیک‌تر باشند';

  @override
  String get firewallTitle => 'فایروال برنامه‌ها';

  @override
  String get firewallSubtitle => 'فایروال شبکه به تفکیک برنامه';

  @override
  String get firewallResetAll => 'بازنشانی همه';

  @override
  String get firewallNoneRestricted => 'هیچ برنامه‌ای محدود نشده است';

  @override
  String get firewallHint =>
      'برای مسدودکردن یک برنامه در یک شبکه، وای‌فای یا داده موبایل را خاموش کنید. روشن بودن هر دو یعنی برنامه مجاز است.';

  @override
  String get firewallFilterBlocked => 'مسدود';

  @override
  String get firewallFilterSystem => 'برنامه‌های سیستمی';

  @override
  String get firewallActiveWifi => 'فعال: وای‌فای';

  @override
  String get firewallActiveMobile => 'فعال: داده موبایل';

  @override
  String get firewallActiveEthernet => 'فعال: اترنت';

  @override
  String get firewallActiveUnknown => 'فعال: شبکه نامعلوم';

  @override
  String get firewallNeedsAdmin =>
      'برای اجرای قوانین فایروال ویندوز دسترسی مدیر لازم است.';

  @override
  String get firewallWifiAllowed => 'وای‌فای مجاز';

  @override
  String get firewallWifiBlocked => 'وای‌فای مسدود';

  @override
  String get firewallMobileAllowed => 'داده موبایل مجاز';

  @override
  String get firewallMobileBlocked => 'داده موبایل مسدود';

  @override
  String get firewallEmptyTitle => 'برنامه مطابق یافت نشد';

  @override
  String get firewallEmptyBody =>
      'نام دیگری را امتحان کنید یا فیلتر را پاک کنید.';

  @override
  String get firewallRestrictApps =>
      'محدودکردن برنامه‌ها در وای‌فای یا داده موبایل';

  @override
  String get stealthBypassTitle => 'عبور مخفیانه';

  @override
  String get stealthAuto => 'خودکار';

  @override
  String get stealthMode => 'مخفی';

  @override
  String get stealthArmed => 'مخفی · مسلح';

  @override
  String get stealthRussiaIran => 'مخفی · روسیه و ایران';

  @override
  String get stealthAutoHint =>
      'اگر نخستین دست‌دادن ناموفق شود یا متوقف شود، عبور مخفیانه به‌طور خودکار فعال می‌شود.';

  @override
  String get stealthModeHint =>
      'عبور از DPI برای روسیه و ایران · ترجیح VLESS Reality، Hysteria2، TUIC و SS-2022 با تکه‌تکه‌سازی TLS.';

  @override
  String get regionalBypassTitle => 'عبور مستقیم منطقه‌ای';

  @override
  String get regionalOff => 'خاموش';

  @override
  String get regionalRussia => 'روسیه';

  @override
  String get regionalIran => 'ایران';

  @override
  String get regionalLan => 'شبکه محلی';

  @override
  String get regionalOffHint =>
      'مسیر کامل · همه سایت‌ها از تونل رمزگذاری‌شده عبور می‌کنند.';

  @override
  String get regionalRuHint =>
      'مستقیم روسیه · دامنه‌های .ru، .рф و بانک‌ها و سایت‌های دولتی روسیه مستقیم می‌مانند. شبکه محلی و خصوصی همیشه مستقیم است.';

  @override
  String get regionalIrHint =>
      'مستقیم ایران · دامنه‌های .ir و بانک‌ها و سرویس‌های داخلی ایران مستقیم می‌مانند. شبکه محلی و خصوصی همیشه مستقیم است.';

  @override
  String get regionalLanHint =>
      'شبکه محلی و خصوصی · فقط شبکه‌های محلی و خصوصی مستقیم می‌مانند.';

  @override
  String get shortcutFirewall => 'فایروال';

  @override
  String firewallRestrictedCount(String count) {
    return 'فایروال برنامه‌ها · $count برنامه محدود شد';
  }
}

/// The translations for Persian, as used in Afghanistan (`fa_AF`).
class AppLocalizationsFaAf extends AppLocalizationsFa {
  AppLocalizationsFaAf() : super('fa_AF');

  @override
  String get appTitle => 'Vesper';

  @override
  String get language => 'زبان';

  @override
  String get languageEnglish => 'English';

  @override
  String get languageDari => 'دری (افغانستان)';

  @override
  String get navHome => 'خانه';

  @override
  String get navLocations => 'موقعیت‌ها';

  @override
  String get navCustomize => 'شخصی‌سازی';

  @override
  String get navSettings => 'تنظیمات';

  @override
  String get windowsSection => 'ویندوز';

  @override
  String get launchAtStartup => 'اجرای Vesper هنگام شروع ویندوز';

  @override
  String get minimizeToTray => 'هنگام بستن به سینی سیستم کوچک شود';

  @override
  String get transportMode => 'انتقال';

  @override
  String get fullSystemTun => 'TUN سراسری سیستم';

  @override
  String get systemProxy => 'پراکسی سیستم';

  @override
  String get enableTunAdmin => 'فعال‌سازی TUN سراسری (مدیر)';

  @override
  String get importQrImage => 'واردکردن تصویر QR';

  @override
  String get qrFromClipboard => 'QR از حافظه';

  @override
  String get browseExe => 'انتخاب فایل .exe';

  @override
  String get connectFastest => 'اتصال به سریع‌ترین';

  @override
  String get switchToDnsShield => 'تغییر به سپر DNS';

  @override
  String get switchToVpn => 'تغییر به VPN';

  @override
  String get openVesper => 'باز کردن Vesper';

  @override
  String get quitVesper => 'خروج از Vesper';

  @override
  String get updateVerifying => 'در حال تأیید Vesper…';

  @override
  String get updateVerificationTitle => 'تأیید لازم است';

  @override
  String get updateVerificationBody =>
      'برای تأیید Vesper، به اینترنت وصل شوید.';

  @override
  String get updateRetry => 'تلاش دوباره';

  @override
  String get updateRetrying => 'در حال تلاش…';

  @override
  String get updateStillOffline =>
      'هنوز آفلاین هستید. اتصال خود را بررسی کنید و دوباره تلاش کنید.';

  @override
  String updateAvailableTitle(String version) {
    return 'نسخه جدید $version آماده است';
  }

  @override
  String get updateAction => 'به‌روزرسانی';

  @override
  String get updateLockTitle => 'به‌روزرسانی ضروری است';

  @override
  String get updateLockBody =>
      'این نسخهٔ Vesper منقضی شده است. برای ادامه، آخرین نسخه را دانلود کنید.';

  @override
  String get updateNow => 'به‌روزرسانی اکنون';

  @override
  String get updateLinkError => 'باز کردن پیوند به‌روزرسانی ممکن نشد.';

  @override
  String updateRemainingDaysHours(int days, int hours) {
    return '$days روز و $hours ساعت';
  }

  @override
  String updateRemainingHoursMinutes(int hours, int minutes) {
    return '$hours ساعت و $minutes دقیقه';
  }

  @override
  String updateRemainingMinutes(int minutes) {
    return '$minutes دقیقه';
  }

  @override
  String get updateRemainingLessThanMinute => 'کمتر از یک دقیقه';

  @override
  String get updateRemainingSuffix => 'باقی‌مانده';

  @override
  String get updateNotificationTitle => 'نسخه جدید Vesper آماده است';

  @override
  String updateNotificationBody(String version, String time) {
    return 'نسخه $version آماده است. $time تا پایان اعتبار این نسخه باقی مانده است.';
  }

  @override
  String updateNotificationBodyNoDeadline(String version) {
    return 'نسخه $version آماده است. برای دریافت آن به‌روزرسانی کنید.';
  }

  @override
  String get updateNotificationLockTitle => 'به‌روزرسانی Vesper ضروری است';

  @override
  String get updateNotificationLockBody =>
      'این نسخه منقضی شده است. برای به‌روزرسانی، Vesper را باز کنید.';

  @override
  String get updateChannelName => 'به‌روزرسانی‌های Vesper';

  @override
  String get updateChannelDescription => 'بررسی نسخه‌های جدید در پس‌زمینه';

  @override
  String get socials => 'شبکه‌های اجتماعی';

  @override
  String get socialsHeader => 'شبکه‌های اجتماعی';

  @override
  String get socialsSubtitle => 'کانال‌های رسمی، نسخه‌های جدید و پشتیبانی';

  @override
  String get socialsSettingsEntry => 'سازنده و شبکه‌های اجتماعی';

  @override
  String get socialsDockLabel => 'کانال‌های رسمی و پشتیبانی';

  @override
  String updateBannerTitle(String version) {
    return 'نسخه جدید $version';
  }

  @override
  String get onboardingWelcomeTitle => 'به Vesper خوش آمدید';

  @override
  String get onboardingWelcomeSubtitle => 'خصوصی، سریع و بی‌دردسر.';

  @override
  String get onboardingFeature1Title => 'سریع‌ترین VPN رمزگذاری‌شده';

  @override
  String get onboardingFeature1Body =>
      'به‌طور خودکار به سریع‌ترین سرور تأییدشده یا Cloudflare WARP با حفاظت کامل در برابر نشت وصل می‌شود.';

  @override
  String get onboardingFeature2Title => 'سپر DNS بدون هزینهٔ اضافی و حالت بازی';

  @override
  String get onboardingFeature2Body =>
      'تبلیغات و ردیاب‌ها را به‌صورت محلی مسدود می‌کند و سرورهای بازی را بدون عبور ترافیک بازی از تونل از پیش آماده می‌کند.';

  @override
  String get onboardingFeature3Title => 'حریم خصوصی در اولویت دستگاه';

  @override
  String get onboardingFeature3Body =>
      'بدون حساب، بدون تبلیغ، بدون ردیابی. اطلاعات محرمانه در دستگاه شما محفوظ می‌ماند.';

  @override
  String get onboardingContinue => 'ادامه';

  @override
  String get onboardingPrivacyTitle => 'حریم خصوصی قابل بررسی';

  @override
  String get onboardingPrivacyBody1 =>
      'Vesper هیچ حساب کاربری ندارد و هرگز ترافیک شما را ثبت نمی‌کند. مسیرها از سرورهای عمومی رایگان، Cloudflare WARP یا سرور شخصی BYOS شما استفاده می‌کنند.';

  @override
  String get onboardingPrivacyBody2 =>
      'فیلتر DNS کاملاً روی دستگاه شما اجرا می‌شود و برنامه نسخهٔ خود را به‌صورت آنلاین و با بررسی امضاشدهٔ به‌روزرسانی تأیید می‌کند.';

  @override
  String get onboardingAgreement => 'موافقم و ادامه می‌دهم';

  @override
  String get onboardingPermissionsTitle => 'تنظیم دسترسی‌ها';

  @override
  String get onboardingPermissionsSubtitle =>
      'Vesper برای محافظت از همان اولین لمس به این دسترسی‌ها نیاز دارد.';

  @override
  String get onboardingVpnTitle => 'حفاظت VPN';

  @override
  String get onboardingVpnBody =>
      'لازم است تا اندروید اجازهٔ ایجاد تونل رمزگذاری‌شده را به Vesper بدهد.';

  @override
  String get onboardingNotificationsTitle => 'اعلان‌ها';

  @override
  String get onboardingNotificationsBody =>
      'وضعیت سپر فعال، قطع سریع و هشدارهای به‌روزرسانی. اندروید ۱۳ و جدیدتر.';

  @override
  String get onboardingBatteryTitle => 'پایداری در پس‌زمینه';

  @override
  String get onboardingBatteryBody =>
      'اختیاری. مانع بسته‌شدن تونل فعال توسط مدیریت تهاجمی باتری می‌شود.';

  @override
  String get onboardingGranted => 'داده شد';

  @override
  String get onboardingAllow => 'اجازه';

  @override
  String get onboardingOptional => 'اختیاری';

  @override
  String get onboardingFinish => 'پایان';

  @override
  String get follow => 'دنبال کنید';

  @override
  String get gamingAntiSpike => 'ضدجهش';

  @override
  String get gamingWifiOn => 'وای‌فای روشن';

  @override
  String get gamingEthernetDirect => 'اترنت · مستقیم';

  @override
  String get gamingIdle => 'بی‌کار';

  @override
  String get gamingJitter => 'لرزش';

  @override
  String get gamingWarmed => 'پیش‌گرم';

  @override
  String get gamingLinkWifiLowLatency => 'وای‌فای کم‌تأخیر';

  @override
  String get gamingLinkEthernet => 'اترنت مستقیم';

  @override
  String get gamingLinkCellular => 'موبایل مستقیم';

  @override
  String get gamingLinkDirect => 'پیوند مستقیم';

  @override
  String get gamingLabelLink => 'پیوند';

  @override
  String get gamingLabelResolver => 'تحلیل‌گر';

  @override
  String get gamingLabelWarmed => 'آماده';

  @override
  String get gamingLabelLookup => 'جست‌وجو';

  @override
  String get gamingLabelRouting => 'مسیریابی';

  @override
  String get gamingEcsSection => 'مسیریابی جغرافیایی بهینه';

  @override
  String get gamingEcsTitle => 'مسیریابی جغرافیایی بهینه';

  @override
  String get gamingEcsSubtitle =>
      'تحلیل‌گرهای جغرافیایی را تا ۸ میلی‌ثانیه ترجیح می‌دهد تا سرورهای بازی نزدیک‌تر باشند';

  @override
  String get firewallTitle => 'فایروال برنامه‌ها';

  @override
  String get firewallSubtitle => 'فایروال شبکه به تفکیک برنامه';

  @override
  String get firewallResetAll => 'بازنشانی همه';

  @override
  String get firewallNoneRestricted => 'هیچ برنامه‌ای محدود نشده است';

  @override
  String get firewallHint =>
      'برای مسدودکردن یک برنامه در یک شبکه، وای‌فای یا داده موبایل را خاموش کنید. روشن بودن هر دو یعنی برنامه مجاز است.';

  @override
  String get firewallFilterBlocked => 'مسدود';

  @override
  String get firewallFilterSystem => 'برنامه‌های سیستمی';

  @override
  String get firewallActiveWifi => 'فعال: وای‌فای';

  @override
  String get firewallActiveMobile => 'فعال: داده موبایل';

  @override
  String get firewallActiveEthernet => 'فعال: اترنت';

  @override
  String get firewallActiveUnknown => 'فعال: شبکه نامعلوم';

  @override
  String get firewallNeedsAdmin =>
      'برای اجرای قوانین فایروال ویندوز دسترسی مدیر لازم است.';

  @override
  String get firewallWifiAllowed => 'وای‌فای مجاز';

  @override
  String get firewallWifiBlocked => 'وای‌فای مسدود';

  @override
  String get firewallMobileAllowed => 'داده موبایل مجاز';

  @override
  String get firewallMobileBlocked => 'داده موبایل مسدود';

  @override
  String get firewallEmptyTitle => 'برنامه مطابق یافت نشد';

  @override
  String get firewallEmptyBody =>
      'نام دیگری را امتحان کنید یا فیلتر را پاک کنید.';

  @override
  String get firewallRestrictApps =>
      'محدودکردن برنامه‌ها در وای‌فای یا داده موبایل';

  @override
  String get stealthBypassTitle => 'عبور مخفیانه';

  @override
  String get stealthAuto => 'خودکار';

  @override
  String get stealthMode => 'مخفی';

  @override
  String get stealthArmed => 'مخفی · مسلح';

  @override
  String get stealthRussiaIran => 'مخفی · روسیه و ایران';

  @override
  String get stealthAutoHint =>
      'اگر نخستین دست‌دادن ناموفق شود یا متوقف شود، عبور مخفیانه به‌طور خودکار فعال می‌شود.';

  @override
  String get stealthModeHint =>
      'عبور از DPI برای روسیه و ایران · ترجیح VLESS Reality، Hysteria2، TUIC و SS-2022 با تکه‌تکه‌سازی TLS.';

  @override
  String get regionalBypassTitle => 'عبور مستقیم منطقه‌ای';

  @override
  String get regionalOff => 'خاموش';

  @override
  String get regionalRussia => 'روسیه';

  @override
  String get regionalIran => 'ایران';

  @override
  String get regionalLan => 'شبکه محلی';

  @override
  String get regionalOffHint =>
      'مسیر کامل · همه سایت‌ها از تونل رمزگذاری‌شده عبور می‌کنند.';

  @override
  String get regionalRuHint =>
      'مستقیم روسیه · دامنه‌های .ru، .рф و بانک‌ها و سایت‌های دولتی روسیه مستقیم می‌مانند. شبکه محلی و خصوصی همیشه مستقیم است.';

  @override
  String get regionalIrHint =>
      'مستقیم ایران · دامنه‌های .ir و بانک‌ها و سرویس‌های داخلی ایران مستقیم می‌مانند. شبکه محلی و خصوصی همیشه مستقیم است.';

  @override
  String get regionalLanHint =>
      'شبکه محلی و خصوصی · فقط شبکه‌های محلی و خصوصی مستقیم می‌مانند.';

  @override
  String get shortcutFirewall => 'فایروال';

  @override
  String firewallRestrictedCount(String count) {
    return 'فایروال برنامه‌ها · $count برنامه محدود شد';
  }
}
