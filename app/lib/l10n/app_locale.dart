class AppLocale {
  AppLocale._();

  static String _code = 'en';

  static bool get isDari => _code == 'fa_AF';

  static void set(String code) {
    _code = code == 'fa_AF' ? 'fa_AF' : 'en';
  }

  static String get code => _code;

  static String tr(String input) {
    if (!isDari || input.isEmpty) {
      return input;
    }
    final exact = _fa[input];
    if (exact != null) {
      return exact;
    }
    final place = _countries[input] ?? _cities[input] ?? _exactPlaces[input];
    if (place != null) {
      return place;
    }
    for (final rule in _earlyRules) {
      final match = rule.$1.firstMatch(input);
      if (match != null) {
        return rule.$2(match);
      }
    }
    final location = _location(input);
    if (location != null) {
      return location;
    }
    final normalized = _normalized(input);
    if (normalized != null) {
      return normalized;
    }
    for (final rule in _rules) {
      final match = rule.$1.firstMatch(input);
      if (match != null) {
        return rule.$2(match);
      }
    }
    return input;
  }

  static String? _normalized(String input) {
    if (!RegExp(r'^[A-Z0-9 &·:\-…]+$').hasMatch(input) ||
        !RegExp(r'[A-Z]').hasMatch(input)) {
      return null;
    }
    final lower = input.toLowerCase();
    final candidates = <String>{
      lower.isEmpty ? lower : lower[0].toUpperCase() + lower.substring(1),
      lower
          .split(' ')
          .map((word) => word.isEmpty
              ? word
              : word[0].toUpperCase() + word.substring(1))
          .join(' '),
    };
    const acronyms = {'DNS', 'VPN', 'IP', 'QR', 'URL', 'TUN', 'QUIC', 'WARP'};
    final smart = lower
        .split(' ')
        .map((word) => acronyms.contains(word.toUpperCase())
            ? word.toUpperCase()
            : word.isEmpty
            ? word
            : word[0].toUpperCase() + word.substring(1))
        .join(' ');
    candidates.add(smart);
    final firstSpace = lower.indexOf(' ');
    if (firstSpace > 0) {
      final first = input.substring(0, firstSpace).toUpperCase();
      if (acronyms.contains(first)) {
        candidates.add('$first ${lower.substring(firstSpace + 1)}');
      }
    }
    for (final candidate in candidates) {
      final mapped =
          _fa[candidate] ??
          _countries[candidate] ??
          _cities[candidate] ??
          _exactPlaces[candidate];
      if (mapped != null) {
        return mapped;
      }
    }
    return null;
  }

  static String? _location(String input) {
    if (!input.contains(' · ')) {
      return null;
    }
    final parts = input.split(' · ');
    var translated = false;
    final output = <String>[];
    for (final raw in parts) {
      final part = raw.trim();
      final mapped =
          _fa[part] ??
          _countries[part] ??
          _cities[part] ??
          _exactPlaces[part];
      if (mapped != null) {
        output.add(mapped);
        translated = true;
      } else {
        output.add(part);
      }
    }
    return translated ? output.join(' · ') : null;
  }

  static String isolateTelemetry(String input) {
    if (!isDari || input.isEmpty) {
      return input;
    }
    final pattern = RegExp(
      r'(?:[a-zA-Z][a-zA-Z0-9+.-]*://\S+|\b(?:\d{1,3}\.){3}\d{1,3}(?::\d+)?\b|\b[a-zA-Z0-9-]+(?:\.[a-zA-Z0-9-]+)*\.[a-zA-Z]{2,}(?::\d+)?(?:/\S*)?\b|\b\d+(?:[.,]\d+)?\s?(?:ms|µs|Mbps|KB/s|MB/s|GB/s|KB|MB|GB)\b|\b\d+(?:\.\d+)?%)',
    );
    return input.replaceAllMapped(
      pattern,
      (match) => '\u2066${match[0]}\u2069',
    );
  }

  static bool looksLtr(String text) {
    if (text.isEmpty) {
      return false;
    }
    final hasArabic = RegExp(r'[\u0600-\u06FF]').hasMatch(text);
    if (hasArabic) {
      return false;
    }
    return RegExp(r'^[\x20-\x7E]+$').hasMatch(text);
  }

  static String relative(String value) {
    if (!isDari) {
      return value;
    }
    final exact = _relative[value];
    if (exact != null) {
      return exact;
    }
    final seconds = RegExp(r'^(\d+)s ago$').firstMatch(value);
    if (seconds != null) {
      return '${seconds[1]} ثانیه پیش';
    }
    final minutes = RegExp(r'^(\d+)m ago$').firstMatch(value);
    if (minutes != null) {
      return '${minutes[1]} دقیقه پیش';
    }
    final hours = RegExp(r'^(\d+)h ago$').firstMatch(value);
    if (hours != null) {
      return '${hours[1]} ساعت پیش';
    }
    final days = RegExp(r'^(\d+)d ago$').firstMatch(value);
    if (days != null) {
      return '${days[1]} روز پیش';
    }
    return value;
  }

  static const Map<String, String> _relative = {
    'just now': 'همین حالا',
  };

  static final List<(RegExp, String Function(Match))> _earlyRules = [
    (
      RegExp(r'^App Firewall · (\d+) apps restricted$'),
      (m) => 'فایروال برنامه‌ها · ${m[1]} برنامه محدود شد',
    ),
    (
      RegExp(r'^Active: (.+)$'),
      (m) => 'فعال: ${tr(m[1]!)}',
    ),
    (
      RegExp(r'^Stealth · (.*)$'),
      (m) => 'مخفی · ${m[1]!.split(' · ').map(tr).join(' · ')}',
    ),
  ];

  static final List<(RegExp, String Function(Match))> _rules = [
    (
      RegExp(r'^(\d+) cities · speeds measured just now$'),
      (m) => '${m[1]} شهر · سرعت‌ها همین حالا اندازه‌گیری شد',
    ),
    (
      RegExp(r'^(\d+) cities · speeds measured (\d+)s ago$'),
      (m) => '${m[1]} شهر · سرعت‌ها ${m[2]} ثانیه پیش اندازه‌گیری شد',
    ),
    (
      RegExp(r'^(\d+) cities · tap refresh to measure live speeds$'),
      (m) => '${m[1]} شهر · برای اندازه‌گیری سرعت‌های زنده تازه‌سازی را بزنید',
    ),
    (
      RegExp(r'^(\d+) (server|servers)$'),
      (m) => '${m[1]} سرور',
    ),
    (RegExp(r'^(\d+) apps$'), (m) => '${m[1]} برنامه'),
    (
      RegExp(r'^Listening on (.+) · (\d+) adapter(s?)$'),
      (m) => 'در حال گوش‌دادن روی ${m[1]} · ${m[2]} آداپتر',
    ),
    (
      RegExp(r'^QR image import failed: (.+)$'),
      (m) => 'واردکردن تصویر QR ناموفق شد: ${m[1]}',
    ),
    (
      RegExp(r'^Clipboard QR import failed: (.+)$'),
      (m) => 'واردکردن QR از حافظه ناموفق شد: ${m[1]}',
    ),
    (
      RegExp(r'^QR scan failed: (.+)$'),
      (m) => 'اسکن QR ناموفق شد: ${m[1]}',
    ),
    (
      RegExp(r'^Recovery restored networking with warnings: (.+)$'),
      (m) => 'بازیابی شبکه با هشدار انجام شد: ${m[1]}',
    ),
    (RegExp(r'^(\d+) saved$'), (m) => '${m[1]} ذخیره‌شده'),
    (RegExp(r'^(\d+) queries$'), (m) => '${m[1]} پرسش'),
    (
      RegExp(r'^(\d+) custom rules saved$'),
      (m) => '${m[1]} قانون سفارشی ذخیره شد',
    ),
    (
      RegExp(r'^Clear (\d+) overrides$'),
      (m) => 'پاک کردن ${m[1]} بازنویسی',
    ),
    (
      RegExp(r'^(\d+) rules · (.*)$'),
      (m) => '${m[1]} قانون · ${m[2]}',
    ),
    (
      RegExp(r'^Finding fastest… (\d+)/(\d+)$'),
      (m) => 'در حال یافتن سریع‌ترین… ${m[1]}/${m[2]}',
    ),
    (
      RegExp(r'^Connecting to (.*)$'),
      (m) => 'در حال وصل شدن به ${_place(m[1]!)}',
    ),
    (
      RegExp(r'^Attempt (\d+)/(\d+) · (.*)$'),
      (m) => 'تلاش ${m[1]}/${m[2]} · ${_place(m[3]!)}',
    ),
    (
      RegExp(r'^Attempt (\d+)/(\d+) start failed: (.*)$'),
      (m) => 'تلاش ${m[1]}/${m[2]} ناموفق بود: ${m[3]}',
    ),
    (
      RegExp(r'^Opening (\d+) verified candidate(?:s)?…$'),
      (m) => 'باز کردن ${m[1]} نامزد تأییدشده…',
    ),
    (
      RegExp(r'^(\d+) locations · (\d+) servers · updated (.*)$'),
      (m) => '${m[1]} موقعیت · ${m[2]} سرور · به‌روزرسانی ${relative(m[3]!)}',
    ),
    (
      RegExp(r'^updated (.*)$'),
      (m) => 'به‌روزرسانی ${relative(m[1]!)}',
    ),
    (
      RegExp(r'^(\d+) game servers cached · (.*)$'),
      (m) => '${m[1]} سرور بازی ذخیره‌شده · ${m[2]}',
    ),
    (
      RegExp(r'^([0-9.]+) ms jitter$'),
      (m) => '${m[1]} ms لرزش',
    ),
    (RegExp(r'^(\d+)s$'), (m) => '${m[1]} ثانیه'),
    (
      RegExp(r'^(\d+)m (\d+)s$'),
      (m) => '${m[1]} دقیقه ${m[2]} ثانیه',
    ),
    (
      RegExp(r'^(\d+)h (\d+)m$'),
      (m) => '${m[1]} ساعت ${m[2]} دقیقه',
    ),
    (
      RegExp(r'^Attempt (\d+)/(\d+)$'),
      (m) => 'تلاش ${m[1]}/${m[2]}',
    ),
    (
      RegExp(r'^(.+?) · (\d+) samples$'),
      (m) => '${tr(m[1]!)} · ${m[2]} نمونه',
    ),
    (
      RegExp(r'^Delete (.*)\?$'),
      (m) => 'حذف ${m[1]}؟',
    ),
    (
      RegExp(r'^Engine probe · (.*)$'),
      (m) => 'بررسی موتور · ${tr(m[1]!)}',
    ),
    (
      RegExp(r'^Establishing libbox.*$'),
      (m) => 'آماده‌سازی موتور تونل',
    ),
    (
      RegExp(r'^Verifying (.*)$'),
      (m) => 'در حال بررسی ${_place(m[1]!)}',
    ),
    (
      RegExp(r'^Switching to (.*)…$'),
      (m) => 'تغییر خودکار به ${_place(m[1]!)}…',
    ),
    (
      RegExp(r'^Auto-switched to (.*)$'),
      (m) => 'تغییر خودکار به ${_place(m[1]!)}',
    ),
    (
      RegExp(r'^Gaming · (.*)$'),
      (m) => 'حالت بازی · ${tr(m[1]!)}',
    ),
    (
      RegExp(r'^Reconnecting to another server…$'),
      (m) => 'در حال اتصال دوباره به سرور دیگر…',
    ),
    (
      RegExp(r'^Captive portal cleared · restoring DNS Shield$'),
      (m) => 'پورتال وای‌فای پاک شد · بازیابی سپر DNS',
    ),
    (
      RegExp(r'^(.*) · (\d+) queries · (\d+) blocked$'),
      (m) => '${_place(m[1]!)} · ${m[2]} پرسش · ${m[3]} مسدود',
    ),
    (
      RegExp(r'^(.+) · Encrypted$'),
      (m) => '${tr(m[1]!)} · رمزگذاری‌شده',
    ),
    (
      RegExp(r'^(.+) · Encrypted DNS$'),
      (m) => '${tr(m[1]!)} · DNS رمزگذاری‌شده',
    ),
    (
      RegExp(r'^Encrypted DNS · (.+)$'),
      (m) => 'DNS رمزگذاری‌شده · ${tr(m[1]!)}',
    ),
    (
      RegExp(r'^(.+) selected · Direct$'),
      (m) => '${m[1]} انتخاب شد · مستقیم',
    ),
    (
      RegExp(r'^(.+) selected · Double-Hop$'),
      (m) => '${m[1]} انتخاب شد · دو مرحله‌ای',
    ),
    (
      RegExp(r'^App Firewall · (\d+) apps restricted$'),
      (m) => 'فایروال برنامه‌ها · ${m[1]} برنامه محدود شد',
    ),
    (
      RegExp(r'^Active: (.+)$'),
      (m) => 'فعال: ${tr(m[1]!)}',
    ),
    (
      RegExp(r'^Stealth · (.*)$'),
      (m) => 'مخفی · ${m[1]!.split(' · ').map(tr).join(' · ')}',
    ),
  ];

  static String _place(String input) {
    final mapped = _location(input);
    if (mapped != null) {
      return mapped;
    }
    return input;
  }

  static const Map<String, String> _exactPlaces = {
    'automatic': 'خودکار',
    'fastest': 'سریع‌ترین',
    'no location pick': 'بدون انتخاب موقعیت',
  };

  static const Map<String, String> _fa = {
    'Diagnose': 'عیب‌یابی اتصال',
    'Connection Test': 'تست اتصال',
    'Run Connection Test & Copy Report': 'اجرای تست اتصال و کاپی گزارش',
    'Copy Report': 'کاپی گزارش',
    'Copied': 'کاپی شد',
    'Run Again': 'اجرای دوباره',
    'Running live 10-second connection test…': 'تست زندهٔ ۱۰ ثانیه‌ای اتصال در حال اجرا…',
    'Connection test failed — check network and retry.': 'تست اتصال ناکام شد · شبکه را بررسی کنید و دوباره امتحان کنید.',
    'Home': 'خانه',
    'Locations': 'موقعیت‌ها',
    'Customize': 'شخصی‌سازی',
    'Settings': 'تنظیمات',
    'Off': 'خاموش',
    'Windows': 'ویندوز',
    'Launch Vesper on Windows startup': 'اجرای Vesper هنگام شروع ویندوز',
    'Starts Vesper when this user signs in':
        'Vesper را هنگام ورود این کاربر اجرا می‌کند',
    'Minimize to System Tray on close': 'هنگام بستن به سینی سیستم کوچک شود',
    'Closing the window keeps the tunnel running':
        'بستن پنجره تونل را فعال نگه می‌دارد',
    'Full System TUN': 'TUN سراسری سیستم',
    'System Proxy': 'پراکسی سیستم',
    'Administrator session detected. TUN routes every app through the Wintun adapter.':
        'نشست مدیر تشخیص شد. TUN همهٔ برنامه‌ها را از آداپتر Wintun عبور می‌دهد.',
    'TUN needs Administrator elevation. Without it Vesper falls back to System Proxy for browsers.':
        'TUN به دسترسی مدیر نیاز دارد. بدون آن Vesper برای مرورگرها به پراکسی سیستم برمی‌گردد.',
    'TUN needs Administrator elevation. Vesper prompts for elevation when you connect with TUN.':
        'TUN به دسترسی مدیر نیاز دارد. Vesper هنگام اتصال با TUN درخواست دسترسی مدیر می‌دهد.',
    'Enable Full System TUN (Admin)': 'فعال‌سازی TUN سراسری (مدیر)',
    'Kill switch armed for elevated TUN sessions (VesperKillSwitch).':
        'کلید قطع برای نشست‌های TUN مدیر مسلح است (VesperKillSwitch).',
    'Kill switch is off in Customize.': 'کلید قطع در سفارشی‌سازی خاموش است.',
    'sing-box.exe or wintun.dll is missing beside vesper.exe. Reinstall Vesper.':
        'sing-box.exe یا wintun.dll در کنار vesper.exe نیست. Vesper را دوباره نصب کنید.',
    'Connect Fastest': 'اتصال به سریع‌ترین',
    'Switch to DNS Shield': 'تغییر به سپر DNS',
    'Switch to VPN': 'تغییر به VPN',
    'Open Vesper': 'باز کردن Vesper',
    'Update Required': 'به‌روزرسانی ضروری است',
    'Ready': 'آماده',
    'Windows setup & permissions': 'آماده‌سازی و مجوزهای ویندوز',
    'Vesper needs these to protect you from the first connect.':
        'وسپر برای محافظت از شما از نخستین اتصال به این موارد نیاز دارد.',
    'Full-System Protection Service': 'سرویس محافظت سراسری سیستم',
    'Runs the encrypted tunnel and system DNS with zero prompts after install.':
        'پس از نصب، تونل رمزنگاری‌شده و DNS سیستم را بدون هیچ پرسشی اجرا می‌کند.',
    'Service Active': 'سرویس فعال',
    'Administrator': 'مدیر سیستم',
    'UAC on connect': 'تأیید UAC هنگام اتصال',
    'Windows Firewall & Notifications': 'فایروال و اعلان‌های ویندوز',
    'Firewall service, toast alerts and update notifications readiness.':
        'آمادگی سرویس فایروال، هشدارهای اعلان و اعلان‌های به‌روزرسانی.',
    'Check Windows Security': 'امنیت ویندوز را بررسی کنید',
    'Launch Vesper at Windows Startup': 'اجرای وسپر هنگام شروع ویندوز',
    'Optional. Starts Vesper minimized with Windows.':
        'اختیاری. وسپر همراه ویندوز و کوچک‌شده آغاز می‌شود.',
    'Socials': 'شبکه‌های اجتماعی',
    'Follow': 'دنبال کنید',
    'ANTI-SPIKE': 'ضدجهش',
    'Wi-Fi ON': 'وای‌فای روشن',
    'Ethernet · Direct': 'اترنت · مستقیم',
    'Idle': 'بی‌کار',
    'JITTER': 'لرزش',
    'WARMED': 'پیش‌گرم',
    'Quit Vesper': 'خروج از Vesper',
    'Connect & Follow': 'شبکه‌های اجتماعی',
    'Official channels, releases & support':
        'کانال‌های رسمی، نسخه‌های جدید و پشتیبانی',
    'Creator & Socials': 'سازنده و شبکه‌های اجتماعی',
    'Official Channels & Support': 'کانال‌های رسمی و پشتیبانی',
    'Wi-Fi Low-Latency': 'وای‌فای کم‌تأخیر',
    'Ethernet Direct': 'اترنت مستقیم',
    'Direct Cellular': 'موبایل مستقیم',
    'Direct Link': 'پیوند مستقیم',
    'LINK': 'پیوند',
    'RESOLVER': 'تحلیل‌گر',
    'LOOKUP': 'جست‌وجو',
    'ROUTING': 'مسیریابی',
    'Geo-Optimal Routing': 'مسیریابی جغرافیایی بهینه',
    'Geo-Optimal ECS Routing': 'مسیریابی جغرافیایی بهینه',
    'GEO-OPTIMAL ROUTING': 'مسیریابی جغرافیایی بهینه',
    'GEO-OPTIMAL ECS ROUTING': 'مسیریابی جغرافیایی بهینه',
    'Prefers ECS resolvers within 8 ms so game CDNs resolve closest':
        'تحلیل‌گرهای جغرافیایی را تا ۸ میلی‌ثانیه ترجیح می‌دهد تا سرورهای بازی نزدیک‌تر باشند',
    'Welcome to Vesper': 'به Vesper خوش آمدید',
    'Private, fast, and effortless.': 'خصوصی، سریع و بی‌دردسر.',
    'Fastest Encrypted VPN': 'سریع‌ترین VPN رمزگذاری‌شده',
    'Connects automatically to the fastest verified server or Cloudflare WARP with zero-leak protection.': 'به‌طور خودکار به سریع‌ترین سرور تأییدشده یا Cloudflare WARP با حفاظت کامل در برابر نشت وصل می‌شود.',
    'Zero-Overhead DNS Shield & Gaming Mode': 'سپر DNS بدون هزینهٔ اضافی و حالت بازی',
    'Blocks ads and trackers locally and pre-warms gaming servers without routing game traffic through the tunnel.': 'تبلیغات و ردیاب‌ها را به‌صورت محلی مسدود می‌کند و سرورهای بازی را بدون عبور ترافیک بازی از تونل از پیش آماده می‌کند.',
    'Local-First Privacy': 'حریم خصوصی در اولویت دستگاه',
    'Zero accounts, zero ads, zero tracking. Credentials stay sealed on your device.': 'بدون حساب، بدون تبلیغ، بدون ردیابی. اطلاعات محرمانه در دستگاه شما محفوظ می‌ماند.',
    'Continue': 'ادامه',
    'Privacy you can verify': 'حریم خصوصی قابل بررسی',
    'Vesper has no user accounts and never logs your traffic. Routes use free public servers, Cloudflare WARP, or your own BYOS server.': 'Vesper هیچ حساب کاربری ندارد و هرگز ترافیک شما را ثبت نمی‌کند. مسیرها از سرورهای عمومی رایگان، Cloudflare WARP یا سرور شخصی BYOS شما استفاده می‌کنند.',
    'DNS filtering runs entirely on your device, and the app verifies its version online through a signed update check.': 'فیلتر DNS کاملاً روی دستگاه شما اجرا می‌شود و برنامه نسخهٔ خود را به‌صورت آنلاین و با بررسی امضاشدهٔ به‌روزرسانی تأیید می‌کند.',
    'I understand and agree to use Vesper': 'موافقم و ادامه می‌دهم',
    'Permissions setup': 'تنظیم دسترسی‌ها',
    'Vesper needs these to protect you from the first tap.': 'Vesper برای محافظت از همان اولین لمس به این دسترسی‌ها نیاز دارد.',
    'VPN Protection': 'حفاظت VPN',
    'Required so Android lets Vesper establish the encrypted tunnel.': 'لازم است تا اندروید اجازهٔ ایجاد تونل رمزگذاری‌شده را به Vesper بدهد.',
    'Notifications': 'اعلان‌ها',
    'Active shield status, quick disconnect, and update alerts. Android 13 and newer.': 'وضعیت سپر فعال، قطع سریع و هشدارهای به‌روزرسانی. اندروید ۱۳ و جدیدتر.',
    'Background stability': 'پایداری در پس‌زمینه',
    'Optional. Stops aggressive battery managers from killing active tunnels.': 'اختیاری. مانع بسته‌شدن تونل فعال توسط مدیریت تهاجمی باتری می‌شود.',
    'Granted': 'داده شد',
    'Optional': 'اختیاری',
    'Finish': 'پایان',
    'Import QR image': 'واردکردن تصویر QR',
    'QR from clipboard': 'QR از حافظه',
    'Browse .exe': 'انتخاب فایل .exe',
    'Chosen programs connect outside the VPN.':
        'برنامه‌های انتخاب‌شده بیرون از VPN وصل می‌شوند.',
    'No QR code was detected in the selected image':
        'در تصویر انتخاب‌شده هیچ کود QR یافت نشد',
    'The clipboard does not contain a QR image.':
        'در حافظه هیچ تصویر QR وجود ندارد.',
    'Starting the loopback DNS shield…':
        'در حال راه‌اندازی سپر DNS محلی…',
    'system-wide DNS Shield needs Administrator elevation to switch adapter DNS':
        'سپر DNS سراسری برای تغییر DNS آداپترها به دسترسی مدیر نیاز دارد',
    'disconnect the VPN tunnel before switching to DNS Shield':
        'پیش از تغییر به سپر DNS، تونل VPN را قطع کنید',
    'DNS Shield is not running': 'سپر DNS فعال نیست',
    'no DNS resolver answered the Gaming Mode race':
        'هیچ حل‌کنندهٔ DNS در مسابقهٔ حالت بازی پاسخ نداد',
    'no active network adapters were found for DNS Shield':
        'هیچ آداپتر شبکهٔ فعالی برای سپر DNS یافت نشد',
    'Enable administrator mode': 'فعال‌سازی حالت مدیر',
    'Administrator access is required to route Windows DNS or create the Wintun TUN adapter.':
        'برای مسیریابی DNS ویندوز یا ساخت آداپتر TUN به دسترسی مدیر نیاز است.',
    'On': 'روشن',
    'Use': 'استفاده',
    'Yes': 'بله',
    'No': 'نخیر',
    'All': 'همه',
    'Max': 'حداکثر',
    'Error': 'خطا',
    'Allowed override': 'بازنویسی مجاز',
    'Encrypted': 'رمزگذاری‌شده',
    'Engine, memory, keys, and checksums':
        'موتور، حافظه، کلیدها و سامه‌ها',
    'Double-Hop: WARP + Location': 'دو مرحله‌ای: WARP + موقعیت',
    'My resolver': 'ریزالور من',
    'Fastest race was cancelled.': 'مسابقه سریع‌ترین لغو شد.',
    'The verified directory has no locations yet.':
        'فهرست تأییدشده هنوز هیچ موقعیتی ندارد.',
    'A probe is already running for this server.':
        'برای این سرور یک بررسی در حال اجراست.',
    'DNS Shield did not report connected. Check the resolver or network.':
        'سپر DNS وضعیت وصل‌شده را گزارش نکرد. ریزالور یا شبکه را بررسی کنید.',
    'Gaming Mode needs at least one reachable resolver.':
        'حالت بازی به دست‌کم یک ریزالور قابل دسترس نیاز دارد.',
    'Android VPN consent was denied. DNS Shield cannot create its split route.':
        'اجازه VPN اندروید رد شد. سپر DNS نمی‌تواند مسیر جداگانه خود را بسازد.',
    'No directory source configured. Add a signed manifest URL in Settings.':
        'هیچ منبع فهرستی تنظیم نشده. نشانی مانیفست امضاشده را در تنظیمات اضافه کنید.',
    'Starting tunnel…': 'در حال شروع تونل…',
    'Creating the /32 DNS split route': 'ساخت مسیر تقسیم‌شده DNS',
    'Captive portal cleared · restoring DNS Shield':
        'پورتال وای‌فای پاک شد · بازیابی سپر DNS',
    'The tunnel engine did not start within 3 seconds.':
        'موتور تونل در ۳ ثانیه شروع نشد.',
    'Readiness probe interrupted': 'بررسی آماده‌بودن قطع شد',
    'The sealed DNS plan has no resolver settings.':
        'پلان مهروموم‌شده DNS تنظیمات ریزالور ندارد.',
    'Could not wait for a network.': 'انتظار برای شبکه ممکن نشد.',
    'The libbox command server is not running.':
        'سرور فرمان موتور تونل فعال نیست.',
    'Disconnected': 'قطع',
    'Connecting': 'در حال وصل شدن',
    'Connecting…': 'در حال وصل شدن…',
    'Connected': 'وصل شد',
    'Protected': 'محافظت‌شده',
    'Paused': 'متوقف',
    'Attention': 'توجه',
    'Needs attention': 'نیاز به توجه',
    'DNS Active': 'DNS فعال',
    'Finding': 'در حال یافتن',
    'Finding fastest': 'در حال یافتن سریع‌ترین',
    'Connecting DNS': 'در حال وصل شدن DNS',
    'Connecting to': 'در حال وصل شدن به',
    'Retry': 'دوباره',
    'Backgrounded': 'در پس‌زمینه',
    'Fastest': 'سریع‌ترین',
    'Fast Shield': 'سپر سریع',
    'Double-Hop': 'دو مرحله‌ای',
    'Double-Hop · extra privacy': 'دو مرحله‌ای · حریم خصوصی بیشتر',
    'Fast Shield · automatic': 'سپر سریع · خودکار',
    'Fast Shield · Cloudflare WARP': 'سپر سریع · Cloudflare WARP',
    'Fast Shield · automatic, no location pick':
        'سپر سریع · خودکار، بدون انتخاب موقعیت',
    'Choose a location': 'انتخاب موقعیت',
    'Selected location': 'موقعیت انتخاب‌شده',
    'Gaming': 'بازی',
    'Gaming Mode': 'حالت بازی',
    'Speed Test': 'آزمایش سرعت',
    'Speed test': 'آزمایش سرعت',
    'Activity': 'فعالیت',
    'Live Activity': 'فعالیت زنده',
    'Refresh': 'تازه‌سازی',
    'Refresh servers': 'تازه‌سازی سرورها',
    'Refresh diagnostics': 'تازه‌سازی تشخیص',
    'Sync': 'همگام‌سازی',
    'Update': 'به‌روزرسانی',
    'Back': 'بازگشت',
    'Close': 'بستن',
    'Cancel': 'لغو',
    'Save': 'ذخیره',
    'Delete': 'حذف',
    'Edit': 'ویرایش',
    'Copy': 'کاپی',
    'Dismiss': 'رد کردن',
    'Selected': 'انتخاب‌شده',
    'Switch': 'تغییر',
    'Test': 'آزمایش',
    'Testing': 'در حال آزمایش',
    'Testing…': 'در حال آزمایش…',
    'Save & verify': 'ذخیره و تأیید',
    'Save resolver': 'ذخیره ریزالور',
    'Connect': 'وصل شدن',
    'Disconnect': 'قطع اتصال',
    'Tap to cancel': 'برای لغو بزنید',
    'Tap to stop DNS': 'برای توقف DNS بزنید',
    'Tap to activate DNS Shield': 'برای فعال‌سازی سپر DNS بزنید',
    'Tap to disconnect': 'برای قطع اتصال بزنید',
    'Tap to protect this device': 'برای محافظت از این دستگاه بزنید',
    'Tap to retry': 'برای تلاش دوباره بزنید',
    'DNS Options': 'گزینه‌های DNS',
    'VPN Options': 'گزینه‌های VPN',
    'Auto-selects lowest latency': 'خودکار کم‌ترین تأخیر را انتخاب می‌کند',
    'Adaptive Fastest': 'سریع‌ترین تطبیقی',
    'Auto-negotiates WARP, Hysteria2, Reality and fragmented TLS':
        'خودکار میان WARP، Hysteria2، ریلیتی و TLS تکه‌تکه مذاکره می‌کند',
    'Adaptive Hyper-Race': 'مسابقهٔ تطبیقی پروتکل‌ها',
    'Adaptive Fastest…': 'سریع‌ترین تطبیقی…',
    'Bypass Local Domestic Traffic': 'عبور از ترافیک داخلی محلی',
    'Auto-detects your local region and keeps domestic sites and banking direct. Local LAN and private networks always stay direct.':
        'منطقهٔ محلی شما را خودکار تشخیص می‌دهد و سایت‌ها و خدمات بانکی داخلی را مستقیم نگه می‌دارد. شبکه‌های محلی و خصوصی همیشه مستقیم می‌مانند.',
    'Route All · every site exits through the encrypted tunnel. Local LAN and private networks always stay direct.':
        'مسیر کامل · همهٔ سایت‌ها از تونل رمزگذاری‌شده عبور می‌کنند. شبکه‌های محلی و خصوصی همیشه مستقیم می‌مانند.',
    'Local domestic bypass': 'عبور داخلی محلی',
    'Re-run Fastest check': 'بررسی مجدد سریع‌ترین',
    'Use Fastest location': 'استفاده از موقعیت سریع‌ترین',
    'BLOCKED': 'مسدود',
    'SPEED': 'سرعت',
    'PROTOCOL': 'پروتکل',
    'LOCATION': 'موقعیت',
    'DOWN': 'دریافت',
    'UP': 'ارسال',
    'PROTECTION MODE': 'حالت محافظت',
    'Protection mode': 'حالت محافظت',
    'Protocol': 'پروتکل',
    'SQLite': 'پایگاه‌داده',
    'AdGuard DNS': 'DNS AdGuard',
    'Unfiltered': 'بدون فیلتر',
    'AdBlock': 'مسدودکننده تبلیغات',
    'Free p0': 'رایگان p0',
    'Free p1': 'رایگان p1',
    'Free p2': 'رایگان p2',
    'Security': 'امنیتی',
    'ECS Fast': 'سریع',
    'Protective': 'محافظتی',
    'NoAds': 'بدون تبلیغات',
    'AdGuard DNS · Unfiltered': 'DNS AdGuard · بدون فیلتر',
    'AdGuard DNS · AdBlock': 'DNS AdGuard · مسدودکننده تبلیغات',
    'Control D · Free p0': 'Control D · رایگان p0',
    'Control D · Free p1': 'Control D · رایگان p1',
    'Control D · Free p2': 'Control D · رایگان p2',
    'Cloudflare · 1.1.1.1': 'Cloudflare · 1.1.1.1',
    'Cloudflare · 1.1.1.2': 'Cloudflare · 1.1.1.2',
    'Quad9 · Security': 'Quad9 · امنیتی',
    'Quad9 · ECS Fast': 'Quad9 · سریع',
    'DNS4EU · Unfiltered': 'DNS4EU · بدون فیلتر',
    'DNS4EU · Protective': 'DNS4EU · محافظتی',
    'DNS4EU · NoAds': 'DNS4EU · بدون تبلیغات',
    'Encrypted DNS': 'DNS رمزگذاری‌شده',
    'DNS provider': 'ارائه‌دهنده DNS',
    'DoH, DoT, DoQ, or plain DNS': 'DoH، DoT، DoQ یا DNS ساده',
    'Custom server': 'سرور سفارشی',
    'Add custom server': 'افزودن سرور سفارشی',
    'Add custom resolver': 'افزودن ریزالور سفارشی',
    'Edit custom resolver': 'ویرایش ریزالور سفارشی',
    'A custom resolver is private input, not a signed directory entry. Bootstrap IPs keep the first hop leak-free.':
        'ریزالور سفارشی ورودی خصوصی است، نه یک ورودی امضاشده فهرست. IPهای راه‌انداز اولین پرش را بدون نشت نگه می‌دارند.',
    'NAME': 'نام',
    'ENDPOINT': 'نقطه پایانی',
    'TLS HOSTNAME': 'نام میزبان امن',
    'BOOTSTRAP IPv4': 'IPv4 راه‌انداز',
    'BOOTSTRAP IPv6': 'IPv6 راه‌انداز',
    'Saving…': 'در حال ذخیره…',
    'Light': 'سبک',
    'Balanced': 'متعادل',
    'Strict': 'قوی',
    'Strong': 'قوی',
    'Maximum': 'حداکثر',
    'Malware Shield': 'سپر ضدبدافزار',
    'Adds threat-intelligence domains': 'دامنه‌های اطلاعات تهدید را اضافه می‌کند',
    'Protection filters': 'فیلترهای محافظتی',
    'Updating filters…': 'در حال به‌روزرسانی فیلترها…',
    'Activity & rules': 'فعالیت و قوانین',
    'Clear rules': 'پاک کردن قوانین',
    'Live DNS activity': 'فعالیت زنده DNS',
    'Search queries and allow or block a domain':
        'پرسش‌ها را جستجو کنید و دامنه‌ای را اجازه یا مسدود کنید',
    'Block mode & app bypass': 'حالت مسدودسازی و استثنای برنامه‌ها',
    'NXDOMAIN': 'NXDOMAIN',
    'Selected apps use your normal DNS':
        'برنامه‌های انتخاب‌شده از DNS معمولی شما استفاده می‌کنند',
    'DNS Shield needs attention.': 'سپر DNS نیاز به توجه دارد.',
    'Bypass DNS Shield': 'دور زدن سپر DNS',
    'Bypass the VPN': 'دور زدن VPN',
    'Installed app enumeration failed:': 'فهرست برنامه‌های نصب‌شده ناموفق بود:',
    'Chosen apps ask your normal network for DNS.':
        'برنامه‌های انتخاب‌شده DNS را از شبکه معمولی می‌پرسند.',
    'Chosen apps connect outside the VPN.':
        'برنامه‌های انتخاب‌شده بیرون از VPN وصل می‌شوند.',
    'Search apps': 'جستجوی برنامه‌ها',
    'None': 'هیچ',
    'Kill switch & Always-On': 'کلید قطع اضطراری و VPN همیشه فعال',
    'Open Android VPN settings': 'تنظیمات VPN اندروید را باز کنید',
    'Private servers': 'سرورهای شخصی',
    'Use public': 'استفاده از عمومی',
    'Your Private Servers': 'سرورهای شخصی شما',
    'Your private servers': 'سرورهای شخصی شما',
    'Private Servers': 'سرورهای شخصی',
    'Paste, scan, or add your own endpoint':
        'پیست، اسکن یا افزودن نقطه پایانی خودتان',
    'Selected private server': 'سرور شخصی انتخاب‌شده',
    'Changes apply the next time the tunnel connects.':
        'تغییرات در اتصال بعدی تونل اعمال می‌شود.',
    'Changes are saved immediately.': 'تغییرات فوراً ذخیره می‌شوند.',
    'Low-latency game DNS': 'DNS کم‌تأخیر برای بازی',
    'Pre-warms the fastest resolver for game domains':
        'سریع‌ترین ریزالور را برای دامنه‌های بازی آماده می‌کند',
    'Routing': 'مسیریابی',
    'Compatibility': 'سازگاری',
    'Chrome QUIC Compatibility': 'سازگاری QUIC کروم',
    'Prevents browser stalls on proxy servers':
        'از توقف مرورگر روی سرورهای پروکسی جلوگیری می‌کند',
    'Auto-Stealth': 'مخفی‌سازی خودکار',
    'Adapts the route on restricted Wi-Fi':
        'مسیر را در وای‌فای محدود تطبیق می‌دهد',
    'Protection': 'محافظت',
    'Ad & tracker blocker': 'مسدودکننده تبلیغات و ردیاب‌ها',
    'Blocks ad domains while the VPN is on':
        'دامنه‌های تبلیغاتی را هنگام روشن بودن VPN مسدود می‌کند',
    'App bypass': 'استثنای برنامه‌ها',
    'Choose apps that use your normal network':
        'برنامه‌هایی که از شبکه معمولی استفاده کنند را انتخاب کنید',
    'A verified server in the country you choose':
        'سرور تأییدشده در کشور انتخابی شما',
    'WARP first, then your selected country':
        'اول WARP، سپس کشور انتخاب‌شده',
    'Cloudflare WARP · automatic, no location pick':
        'Cloudflare WARP · خودکار، بدون انتخاب موقعیت',
    'Tune how Vesper connects and protects.':
        'تنظیم نحوه اتصال و محافظت Vesper.',
    'Choose your encrypted DNS and filters.':
        'DNS رمزگذاری‌شده و فیلترهای خود را انتخاب کنید.',
    'Refresh live latency': 'تازه‌سازی تأخیر زنده',
    'Search country or city': 'جستجوی کشور یا شهر',
    'Clear search': 'پاک کردن جستجو',
    'No matching locations': 'موقعیت مطابقت‌کننده نیست',
    'Try a country name, city, or two-letter country code.':
        'نام کشور، شهر یا کود دو حرفی کشور را امتحان کنید.',
    'Verified server directory': 'فهرست سرورهای تأییدشده',
    'Measuring live latency · real network probes':
        'اندازه‌گیری تأخیر زنده · بررسی واقعی شبکه',
    'Measuring': 'در حال اندازه‌گیری',
    'Measuring…': 'در حال اندازه‌گیری…',
    'Offline': 'آفلاین',
    'Not reachable': 'قابل دسترس نیست',
    'Not tested': 'آزمایش نشده',
    'N/A': 'ناموجود',
    'ACTIVE': 'فعال',
    'No locations yet': 'هنوز موقعیتی نیست',
    'Refresh the verified directory or set your server source in Settings.':
        'فهرست تأییدشده را تازه کنید یا منبع سرور را در تنظیمات مشخص کنید.',
    'requires the tunnel engine': 'به موتور تونل نیاز دارد',
    'Could not switch location:': 'تغییر موقعیت ناموفق بود:',
    'No saved tunnel plan. Open Vesper and connect again.':
        'هیچ پلان تونل ذخیره‌شده نیست. Vesper را باز کنید و دوباره وصل شوید.',
    'The saved tunnel plan could not be opened securely.':
        'پلان ذخیره‌شده تونل به‌صورت امن باز نشد.',
    'The tunnel plan has no fallback candidates.':
        'پلان تونل هیچ نامزد جایگزینی ندارد.',
    'The libbox engine could not start.': 'موتور تونل شروع نشد.',
    'Android did not establish the DNS Shield TUN.':
        'اندروید TUN مربوط به سپر DNS را ایجاد نکرد.',
    'The Rust DNS engine could not start.': 'موتور DNS راست شروع نشد.',
    'The Rust DNS engine returned no status.':
        'موتور DNS راست هیچ وضعیتی برنگرداند.',
    'Captive portal detected · DNS Shield paused':
        'پورتال وای‌فای شناسایی شد · سپر DNS متوقف شد',
    'The engine stopped the tunnel.': 'موتور تونل را متوقف کرد.',
    'The tunnel engine stopped responding. Try again.':
        'موتور تونل پاسخ نمی‌دهد. دوباره تلاش کنید.',
    'The tunnel did not finish connecting. Try again.':
        'تونل اتصال را کامل نکرد. دوباره تلاش کنید.',
    'Server busy · Tap Fastest or Fast Shield to connect':
        'سرور مشغول است · برای اتصال سریع‌ترین یا سپر سریع را بزنید',
    'Selected location unreachable right now · Try another city or Fast Shield':
        'موقعیت انتخاب‌شده اکنون در دسترس نیست · شهر دیگری یا سپر سریع را امتحان کنید',
    'Fast Shield unreachable right now · Try again in a moment':
        'سپر سریع اکنون در دسترس نیست · کمی بعد دوباره تلاش کنید',
    'Retrying with the next candidate…':
        'تلاش با نامزد بعدی…',
    'The VPN network did not become usable':
        'شبکه VPN قابل استفاده نشد',
    'Readiness probe timed out': 'بررسی آماده‌بودن زمان‌گیری شد',
    'Readiness probe failed': 'بررسی آماده‌بودن ناموفق بود',
    'The Android tunnel did not reach the verified exit within 150 seconds.':
        'تونل اندروید در ۱۵۰ ثانیه به خروج تأییدشده نرسید.',
    'Android VPN consent was denied. Vesper cannot create the TUN device.':
        'اجازه VPN اندروید رد شد. Vesper نمی‌تواند دستگاه TUN را بسازد.',
    'Choose a verified location before connecting.':
        'قبل از اتصال یک موقعیت تأییدشده انتخاب کنید.',
    'Enrolling the free WARP device…': 'ثبت دستگاه رایگان WARP…',
    'Preparing Android TUN…': 'آماده‌سازی TUN اندروید…',
    'Preparing the VPN tunnel…': 'آماده‌سازی تونل VPN…',
    'Establishing the encrypted tunnel…': 'ایجاد تونل رمزگذاری‌شده…',
    'The native tunnel stopped.': 'تونل بومی متوقف شد.',
    'Tunnel failed to connect.': 'اتصال تونل ناموفق بود.',
    'Tunnel stopped.': 'تونل متوقف شد.',
    'No directory loaded': 'هیچ فهرستی بارگذاری نشده',
    'Server source': 'منبع سرور',
    'Custom signed source': 'منبع امضاشده سفارشی',
    'Bundled verified directory': 'فهرست تأییدشده همراه برنامه',
    'Server directory': 'فهرست سرورها',
    'Syncing…': 'در حال همگام‌سازی…',
    'Server source cleared.': 'منبع سرور پاک شد.',
    'Server directory verified.': 'فهرست سرورها تأیید شد.',
    'Could not save the source:': 'ذخیره منبع ناموفق بود:',
    'Servers are already up to date.': 'سرورها قبلاً به‌روز هستند.',
    'Server directory refreshed.': 'فهرست سرورها تازه شد.',
    'Leak check failed:': 'آزمایش نشت ناموفق بود:',
    'Network leak check': 'آزمایش نشت شبکه',
    'Run test': 'اجرای آزمایش',
    'Exit country': 'کشور خروج',
    'Exit IP': 'IP خروج',
    'Not detected': 'شناسایی نشد',
    'Available': 'موجود',
    'Not exposed': 'آشکار نیست',
    'Advanced': 'پیشرفته',
    'Diagnostics': 'تشخیص تخنیکی',
    'Engine': 'موتور',
    'Tunnel engine': 'موتور تونل',
    'Unavailable': 'در دسترس نیست',
    'Missing': 'موجود نیست',
    'Engine checksum': 'سامه موتور',
    'Verified': 'تأییدشده',
    'Not verified': 'تأیید نشده',
    'Transport': 'انتقال',
    'Android TUN': 'TUN اندروید',
    'Tunnel state': 'وضعیت تونل',
    'Uptime': 'زمان فعالیت',
    'Engine memory': 'حافظه موتور',
    'Active connections': 'اتصالات فعال',
    'Exit address': 'آدرس خروج',
    'Directory & identity': 'فهرست و هویت',
    'Directory key': 'کلید فهرست',
    'Embedded key': 'کلید تعبیه‌شده',
    'Cached manifest key': 'کلید مانیفست ذخیره‌شده',
    'Manifest fetched': 'مانیفست دریافت‌شده',
    'Registration': 'ثبت',
    'Enrolled': 'ثبت‌شده',
    'Not enrolled': 'ثبت نشده',
    'Backend': 'بک‌اند',
    'Endpoint': 'نقطه پایانی',
    'Storage': 'ذخیره‌سازی',
    'Core version': 'نسخه هسته',
    'Database path': 'مسیر پایگاه‌داده',
    'Ping samples': 'نمونه‌های پینگ',
    'Last probe': 'آخرین بررسی',
    'Preferences': 'ترجیحات',
    'Routing mode': 'حالت مسیریابی',
    'QUIC compatibility': 'سازگاری QUIC',
    'Auto-stealth': 'مخفی‌سازی خودکار',
    'Split tunneling': 'استثنای برنامه‌ها',
    'Diagnostics load failed:': 'بارگذاری تشخیص ناموفق بود:',
    'Appearance': 'ظاهر',
    'Obsidian Black': 'سیاه عمیق',
    'Studio White': 'سفید روشن',
    'Background light motion': 'حرکت نور پس‌زمینه',
    'Turn off to save power on older devices':
        'برای صرفه‌جویی در باتری دستگاه‌های قدیمی خاموش کنید',
    'Appearance, servers, and diagnostics.': 'ظاهر، سرورها و تشخیص.',
    'Managed by Android system settings':
        'توسط تنظیمات سیستم اندروید مدیریت می‌شود',
    'Kill switch & Always-On VPN': 'کلید قطع اضطراری و VPN همیشه فعال',
    'Always-On': 'همیشه فعال',
    'Always-on': 'همیشه فعال',
    'Not connected': 'وصل نیست',
    'Language': 'زبان',
    'English': 'English',
    'Dari (Afghanistan)': 'دری (افغانستان)',
    'QUERY FEED · LIVE': 'پرسش‌های زنده',
    'DNS Shield decisions': 'تصمیم‌های سپر DNS',
    'Search a domain': 'جستجوی دامنه',
    'Blocked': 'مسدود',
    'Cached': 'ذخیره‌شده',
    'Forwarded': 'ارسال‌شده',
    'Allowed': 'مجاز',
    'Allow': 'اجازه',
    'Block': 'مسدود کردن',
    'Private DNS is active on the underlying network; system DoT can bypass this local filter.':
        'DNS خصوصی روی شبکه زیرین فعال است؛ DoT سیستم می‌تواند این فیلتر محلی را دور بزند.',
    'Waiting for DNS traffic': 'در انتظار ترافیک DNS',
    'DNS Shield is not active': 'سپر DNS فعال نیست',
    'Open a website or application; real queries will appear here with measured latency.':
        'یک وب‌سایت یا برنامه را باز کنید؛ پرسش‌های واقعی با تأخیر اندازه‌گیری‌شده اینجا ظاهر می‌شوند.',
    'Connect DNS Shield to stream real query decisions.':
        'برای پخش تصمیم‌های واقعی پرسش‌ها، سپر DNS را وصل کنید.',
    'ISP latency racer': 'مسابقه تأخیر ISP',
    'Five staggered encrypted probes per resolver. Median, P95, jitter and loss come from the live device path.':
        'برای هر ریزالور پنج بررسی رمزگذاری‌شده با فاصله انجام می‌شود. میانه، صدک ۹۵، لرزش و افت از مسیر زنده دستگاه می‌آید.',
    'Probing DoQ, DoH and DoT endpoints…':
        'بررسی نقاط پایانی DoQ، DoH و DoT…',
    'No resolver results yet.': 'هنوز نتیجه‌ای از ریزالور نیست.',
    'Racing…': 'در حال مسابقه…',
    'Race again': 'مسابقه دوباره',
    'All probes failed': 'همه بررسی‌ها ناموفق بودند',
    'Connect your own endpoint. Credentials stay encrypted on this device.':
        'نقطه پایانی خود را وصل کنید. اطلاعات اعتبار به‌صورت رمزگذاری‌شده در این دستگاه می‌ماند.',
    'Public directory': 'فهرست عمومی',
    'Paste from clipboard': 'چسپاندن از حافظه',
    'Scan QR code': 'اسکن کود QR',
    'Add manually': 'اضافه کردن دستی',
    'Saved servers': 'سرورهای ذخیره‌شده',
    'No private servers yet': 'هنوز سرور شخصی نیست',
    'Paste a server link, scan a QR code, or add one manually. Vesper validates it before saving.':
        'لینک سرور را پیست کنید، کود QR را اسکن کنید یا دستی اضافه کنید. Vesper قبل از ذخیره آن را تأیید می‌کند.',
    'The clipboard does not contain import text.':
        'حافظه حاوی متن واردکردنی نیست.',
    'Clipboard': 'حافظه',
    'No QR code was captured.': 'هیچ کود QR گرفته نشد.',
    'QR scan failed:': 'اسکن QR ناموفق بود:',
    'Import failed:': 'وارد کردن ناموفق بود:',
    'Probe unavailable:': 'بررسی در دسترس نیست:',
    'Probe failed:': 'بررسی ناموفق بود:',
    'Server added': 'سرور اضافه شد',
    'Server updated': 'سرور به‌روزرسانی شد',
    'Could not save server:': 'ذخیره سرور ناموفق بود:',
    'The sealed credentials will be removed from this device.':
        'اطلاعات اعتبار مهروموم‌شده از این دستگاه حذف می‌شود.',
    'Private server deleted': 'سرور شخصی حذف شد',
    'Delete failed:': 'حذف ناموفق بود:',
    'Private server': 'سرور شخصی',
    'AES-GCM sealed': 'مهروموم امن',
    'Extra privacy': 'حریم خصوصی بیشتر',
    'Edit server': 'ویرایش سرور',
    'Delete server': 'حذف سرور',
    'Add private server': 'افزودن سرور شخصی',
    'Edit private server': 'ویرایش سرور شخصی',
    'Label': 'برچسب',
    'e.g. Home WireGuard': 'مثلاً خانه WireGuard',
    'URI or WireGuard .conf': 'URI یا فایل .conf وایرگارد',
    'A label and server definition are required.':
        'برچسب و تعریف سرور لازم است.',
    'The Rust core did not start': 'هسته راست شروع نشد',
    'On desktop the native library must sit beside the app bundle. Build with the provided native build hook (flutter build windows / macOS Runner script) and relaunch. On Android the .so is packaged per ABI by the Gradle Rust task.':
        'در دسکتاپ کتابخانه بومی باید کنار بسته برنامه باشد. با قلاب ساخت بومی (flutter build windows / اسکریپت macOS Runner) بسازید و دوباره اجرا کنید. در اندروید فایل .so توسط وظیفه Gradle Rust برای هر ABI بسته‌بندی می‌شود.',
    'Power': 'توان',
    'Cloudflare WARP · automatic': 'Cloudflare WARP · خودکار',
    'Double-Hop enabled · WARP + selected country':
        'دو مرحله‌ای فعال · WARP + کشور انتخاب‌شده',
    'Double-Hop · WARP + Location': 'دو مرحله‌ای · WARP + موقعیت',
    'WARP Fast Shield': 'سپر سریع WARP',
    'Fastest Location': 'موقعیت سریع‌ترین',
    'Global Location': 'موقعیت جهانی',
    'Incorrect code or expired link.': 'کود نادرست یا لینک منقضی شده.',
    'Camera permission is required to scan a server QR code.':
        'برای اسکن کود QR سرور، اجازه دوربین لازم است.',
    'Place the server QR code inside the frame':
        'کود QR سرور را در کادر قرار دهید',
    'Integrity check failed': 'بررسی صحت برنامه ناکام شد',
    'Administrator access needed for TUN mode':
        'برای حالت TUN دسترسی مدیر لازم است',
    'VPN permission is required to connect.': 'برای اتصال، اجازه VPN لازم است.',
    'Server busy · Tap Fastest or try another location':
        'سرور مصروف است · سریع‌ترین را بزنید یا موقعیت دیگری را انتخاب کنید',
    'Unable to connect · Check your internet or try another server':
        'اتصال برقرار نشد · انترنت خود را بررسی کنید یا سرور دیگری را امتحان کنید',
    'Support': 'حمایت',
    'Support Vesper': 'حمایت از Vesper',
    'Auto': 'خودکار',
    'Stealth': 'مخفی',
    'Regional Bypass': 'عبور منطقه‌ای',
    'LAN': 'شبکه محلی',
    'Stealth · armed': 'مخفی · مسلح',
    'Local LAN & Private · only local and private networks stay direct.': 'شبکه محلی و خصوصی · فقط شبکه‌های محلی و خصوصی مستقیم می‌مانند.',
    'Route All · every site exits through the encrypted tunnel.': 'مسیر کامل · همه سایت‌ها از تونل رمزگذاری‌شده عبور می‌کنند.',
    'Firewall': 'فایروال',
    'App Firewall': 'فایروال برنامه‌ها',
    'Per-app network firewall': 'فایروال شبکه به تفکیک برنامه',
    'Reset All': 'بازنشانی همه',
    'No apps are restricted': 'هیچ برنامه‌ای محدود نشده است',
    'Turn Wi-Fi or Mobile Data off to block an app on that network. Both on keeps it allowed.': 'برای مسدودکردن یک برنامه در یک شبکه، وای‌فای یا داده موبایل را خاموش کنید. روشن بودن هر دو یعنی برنامه مجاز است.',
    'System Apps': 'برنامه‌های سیستمی',
    'No matching apps': 'برنامه مطابق یافت نشد',
    'Try another name or clear the filter.': 'نام دیگری را امتحان کنید یا فیلتر را پاک کنید.',
    'Administrator access is required to enforce Windows Firewall rules.': 'برای اجرای قوانین فایروال ویندوز دسترسی مدیر لازم است.',
    'Wi-Fi allowed': 'وای‌فای مجاز',
    'Wi-Fi blocked': 'وای‌فای مسدود',
    'Mobile Data allowed': 'داده موبایل مجاز',
    'Mobile Data blocked': 'داده موبایل مسدود',
    'Active: Wi-Fi': 'فعال: وای‌فای',
    'Active: Mobile Data': 'فعال: داده موبایل',
    'Active: Ethernet': 'فعال: اترنت',
    'Active: Unknown network': 'فعال: شبکه نامعلوم',
    'Restrict apps on Wi-Fi or Mobile Data': 'محدودکردن برنامه‌ها در وای‌فای یا داده موبایل',
    'Local LAN & Private': 'شبکه محلی و خصوصی',
    'Wi-Fi': 'وای‌فای',
    'Mobile Data': 'داده موبایل',
    'Ethernet': 'اترنت',
    'Unknown network': 'شبکه نامعلوم',
    'Active network is detected on the device': 'شبکه فعال روی دستگاه تشخیص داده می‌شود',
  };

  static const Map<String, String> _countries = {
    'Afghanistan': 'افغانستان',
    'Albania': 'آلبانیا',
    'Algeria': 'الجزایر',
    'Argentina': 'ارجنتاین',
    'Armenia': 'ارمنستان',
    'Australia': 'آسترالیا',
    'Austria': 'اتریش',
    'Azerbaijan': 'آذربایجان',
    'Bahrain': 'بحرین',
    'Bangladesh': 'بنگله‌دیش',
    'Belarus': 'بلاروس',
    'Belgium': 'بلجیم',
    'Bolivia': 'بولیویا',
    'Bosnia and Herzegovina': 'بوسنیا و هرزگوین',
    'Brazil': 'برازیل',
    'Bulgaria': 'بلغاریا',
    'Cambodia': 'کمبودیا',
    'Canada': 'کانادا',
    'Chile': 'چلی',
    'China': 'چین',
    'Colombia': 'کولمبیا',
    'Costa Rica': 'کوستاریکا',
    'Croatia': 'کرویشیا',
    'Cuba': 'کیوبا',
    'Cyprus': 'قبرس',
    'Czechia': 'چک',
    'Czech Republic': 'چک',
    'Denmark': 'دنمارک',
    'Dominican Republic': 'جمهوری دومینیکن',
    'Ecuador': 'اکوادور',
    'Egypt': 'مصر',
    'Estonia': 'استونیا',
    'Ethiopia': 'اتیوپیا',
    'Finland': 'فنلند',
    'France': 'فرانسه',
    'Georgia': 'جورجیا',
    'Germany': 'آلمان',
    'Ghana': 'غنا',
    'Greece': 'یونان',
    'Guatemala': 'گواتیمالا',
    'Honduras': 'هندوراس',
    'Hong Kong': 'هانگ کانگ',
    'Hungary': 'مجارستان',
    'Iceland': 'آیسلند',
    'India': 'هند',
    'Indonesia': 'اندونزیا',
    'Iran': 'ایران',
    'Iraq': 'عراق',
    'Ireland': 'ایرلند',
    'Israel': 'اسرائیل',
    'Italy': 'ایتالیا',
    'Japan': 'جاپان',
    'Jordan': 'اردن',
    'Kazakhstan': 'قزاقستان',
    'Kenya': 'کنیا',
    'Kuwait': 'کویت',
    'Kyrgyzstan': 'قرغزستان',
    'Latvia': 'لاتویا',
    'Lebanon': 'لبنان',
    'Lithuania': 'لیتوانیا',
    'Luxembourg': 'لوكسمبورگ',
    'Malaysia': 'مالیزیا',
    'Maldives': 'مالدیو',
    'Malta': 'مالتا',
    'Mexico': 'مکسیکو',
    'Moldova': 'مولداویا',
    'Mongolia': 'مغولستان',
    'Montenegro': 'مونته‌نگرو',
    'Morocco': 'مراکش',
    'Myanmar': 'میانمار',
    'Nepal': 'نیپال',
    'Netherlands': 'هالند',
    'The Netherlands': 'هالند',
    'New Zealand': 'نیوزیلند',
    'Nigeria': 'نیجریا',
    'North Macedonia': 'مقدونیه شمالی',
    'Norway': 'ناروی',
    'Oman': 'عمان',
    'Pakistan': 'پاکستان',
    'Panama': 'پاناما',
    'Paraguay': 'پاراگوئه',
    'Peru': 'پیرو',
    'Philippines': 'فیلیپین',
    'Poland': 'پولند',
    'Portugal': 'پرتگال',
    'Qatar': 'قطر',
    'Romania': 'رومانیا',
    'Russia': 'روسیه',
    'Saudi Arabia': 'عربستان سعودی',
    'Serbia': 'صربیا',
    'Singapore': 'سنگاپور',
    'Slovakia': 'سلواکیا',
    'Slovenia': 'سلوانیا',
    'South Africa': 'آفریقای جنوبی',
    'South Korea': 'کوریای جنوبی',
    'Spain': 'هسپانیه',
    'Sri Lanka': 'سریلانکا',
    'Sweden': 'سویدن',
    'Switzerland': 'سویس',
    'Syria': 'سوریه',
    'Taiwan': 'تایوان',
    'Tajikistan': 'تاجکستان',
    'Tanzania': 'تانزانیا',
    'Thailand': 'تایلند',
    'Tunisia': 'تونس',
    'Turkey': 'ترکیه',
    'Turkmenistan': 'ترکمنستان',
    'Uganda': 'اوگاندا',
    'Ukraine': 'اوکراین',
    'United Arab Emirates': 'امارات متحده عربی',
    'United Kingdom': 'بریتانیا',
    'United States': 'ایالات متحده',
    'Uruguay': 'اوروگوئه',
    'Uzbekistan': 'ازبکستان',
    'Venezuela': 'ونزوئلا',
    'Vietnam': 'ویتنام',
  };

  static const Map<String, String> _cities = {
    'Frankfurt am Main': 'فرانکفورت',
    'Frankfurt': 'فرانکفورت',
    'Düsseldorf': 'دوسلدورف',
    'Dusseldorf': 'دوسلدورف',
    'Nuremberg': 'نورنبرگ',
    'Berlin': 'برلین',
    'Munich': 'مونیخ',
    'Paris': 'پاریس',
    'Roubaix': 'روبه',
    'Strasbourg': 'استراسبورگ',
    'Marseille': 'مارسی',
    'Lyon': 'لیون',
    'Amsterdam': 'آمستردام',
    'Haarlem': 'هارلم',
    'Halfweg': 'هالف‌ویگ',
    'Rotterdam': 'روتردام',
    'Stockholm': 'استکهلم',
    'Helsinki': 'هلسینکی',
    'Almaty': 'آلماتی',
    'Warsaw': 'وارساو',
    'St Petersburg': 'سنت پترزبورگ',
    'Washington D.C.': 'واشنگتن دی‌سی',
    'Vilnius': 'ویلنیوس',
    'Mogi das Cruzes': 'موگی داس کروزس',
    'Minsk': 'مینسک',
    'Buchs': 'بوخس',
    'Oberengstringen': 'اوبرن‌اشترینگن',
    'Downham Market': 'داونهام مارکت',
    'Fort William': 'فورت ویلیام',
    'Stretford': 'استرتفورد',
    'London': 'لندن',
    'New York': 'نیویارک',
    'Los Angeles': 'لوس آنجلس',
    'Ashburn': 'اشبرن',
    'Singapore': 'سنگاپور',
    'Tokyo': 'توکیو',
    'Hong Kong': 'هانگ کانگ',
    'Seoul': 'سیول',
    'Toronto': 'تورنتو',
    'Sydney': 'سیدنی',
    'Zurich': 'زوریخ',
    'San Francisco': 'سان فرانسیسکو',
    'San Jose': 'سان خوزه',
    'Seattle': 'سیاتل',
    'Dallas': 'دالاس',
    'Miami': 'میامی',
    'Atlanta': 'آتلانتا',
    'Denver': 'دنور',
    'Phoenix': 'فینیکس',
    'Boston': 'بوستون',
    'Washington': 'واشنگتن',
    'Las Vegas': 'لاس وگاس',
    'Montreal': 'مونترال',
    'Vancouver': 'ونکوور',
    'Sao Paulo': 'سائو پائولو',
    'Rio de Janeiro': 'ریو دو ژانیرو',
    'Mexico City': 'مکسیکو سیتی',
    'Buenos Aires': 'بوینس آیرس',
    'Santiago': 'سانتیاگو',
    'Bogota': 'بوگوتا',
    'Lima': 'لیما',
    'Manchester': 'منچستر',
    'Dublin': 'دوبلین',
    'Brussels': 'بروکسل',
    'Madrid': 'مادرید',
    'Barcelona': 'بارسلونا',
    'Milan': 'میلان',
    'Rome': 'روم',
    'Lisbon': 'لیسبون',
    'Prague': 'پراگ',
    'Vienna': 'ویانا',
    'Copenhagen': 'کوپنهاگن',
    'Oslo': 'اسلو',
    'Bucharest': 'بوخارست',
    'Budapest': 'بوداپست',
    'Athens': 'آتن',
    'Kyiv': 'کیف',
    'Istanbul': 'استانبول',
    'Moscow': 'مسکو',
    'Dubai': 'دوبی',
    'Tel Aviv': 'تل آویو',
    'Mumbai': 'مومبای',
    'New Delhi': 'دهلی نو',
    'Osaka': 'اوزاکا',
    'Busan': 'بوسان',
    'Shanghai': 'شانگهای',
    'Taipei': 'تایپه',
    'Bangkok': 'بانکوک',
    'Kuala Lumpur': 'کوالالامپور',
    'Ho Chi Minh City': 'هو شی مین',
    'Jakarta': 'جاکارتا',
    'Manila': 'مانیلا',
    'Melbourne': 'ملبورن',
    'Perth': 'پرت',
    'Auckland': 'اوکلند',
    'Johannesburg': 'ژوهانسبورگ',
    'Cairo': 'قاهره',
    'Lagos': 'لاگوس',
    'Nairobi': 'نایروبی',
    'Riyadh': 'ریاض',
    'Karachi': 'کراچی',
    'Dhaka': 'داکا',
  };
}
