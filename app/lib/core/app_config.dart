abstract final class AppConfig {
  static String _decode(List<int> codes) => String.fromCharCodes(codes);

  static final String defaultManifestUrl = _decode([
    104,
    116,
    116,
    112,
    115,
    58,
    47,
    47,
    104,
    97,
    115,
    105,
    98,
    109,
    46,
    99,
    111,
    109,
    47,
    118,
    101,
    115,
    112,
    101,
    114,
    47,
    109,
    97,
    110,
    105,
    102,
    101,
    115,
    116,
    46,
    106,
    115,
    111,
    110,
  ]);

  static const String _manifestOverride = String.fromEnvironment(
    'MANIFEST_URL',
  );

  static final String manifestUrl = _manifestOverride.isNotEmpty
      ? _manifestOverride
      : defaultManifestUrl;

  static final List<String> manifestMirrors = <String>[
    defaultManifestUrl,
    'https://hm-dev3.github.io/Vesper/manifest.json',
    'https://raw.githubusercontent.com/HM-dev3/Vesper/gh-pages/manifest.json',
    'https://cdn.jsdelivr.net/gh/HM-dev3/Vesper@gh-pages/manifest.json',
  ];

  static List<String> get versionMirrors => <String>[
    'https://hasibm.com/vesper/version.json',
    'https://hm-dev3.github.io/Vesper/version.json',
    'https://raw.githubusercontent.com/HM-dev3/Vesper/gh-pages/version.json',
    'https://cdn.jsdelivr.net/gh/HM-dev3/Vesper@gh-pages/version.json',
    'https://raw.githubusercontent.com/HM-dev3/Vesper/main/version.json',
    'https://cdn.jsdelivr.net/gh/HM-dev3/Vesper@main/version.json',
  ];

  static const String productName = 'Vesper';
  static const String version = '1.1.2';
  static const String tagline = 'Verifiable privacy, quietly engineered.';

  static const Duration directoryFreshness = Duration(minutes: 15);
}

const String kDefaultUpdateUrl = String.fromEnvironment('UPDATE_URL');

const bool kUpdateInsecureAllowed = bool.fromEnvironment(
  'ALLOW_INSECURE_UPDATE_URL',
);

const Duration kUpdateFetchTimeout = Duration(seconds: 8);

const Duration kUpdateOfflineCeiling = Duration(hours: 24);

const Duration kUpdateCheckFrequency = Duration(hours: 6);

const Duration kUpdateCheckInitialDelay = Duration(minutes: 1);

const String kWindowsAppUserModelId = 'HMdev.Vesper.VPN';

const String kWindowsToastActivatorGuid =
    '9f2a5c40-7c1b-4a93-9f5e-3b7d2e6a8c11';
