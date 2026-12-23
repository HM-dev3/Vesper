// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class AppLocalizationsEn extends AppLocalizations {
  AppLocalizationsEn([String locale = 'en']) : super(locale);

  @override
  String get appTitle => 'Vesper';

  @override
  String get language => 'Language';

  @override
  String get languageEnglish => 'English';

  @override
  String get languageDari => 'Dari (Afghanistan)';

  @override
  String get navHome => 'Home';

  @override
  String get navLocations => 'Locations';

  @override
  String get navCustomize => 'Customize';

  @override
  String get navSettings => 'Settings';

  @override
  String get windowsSection => 'Windows';

  @override
  String get launchAtStartup => 'Launch Vesper on Windows startup';

  @override
  String get minimizeToTray => 'Minimize to System Tray on close';

  @override
  String get transportMode => 'Transport';

  @override
  String get fullSystemTun => 'Full System TUN';

  @override
  String get systemProxy => 'System Proxy';

  @override
  String get enableTunAdmin => 'Enable Full System TUN (Admin)';

  @override
  String get importQrImage => 'Import QR image';

  @override
  String get qrFromClipboard => 'QR from clipboard';

  @override
  String get browseExe => 'Browse .exe';

  @override
  String get connectFastest => 'Connect Fastest';

  @override
  String get switchToDnsShield => 'Switch to DNS Shield';

  @override
  String get switchToVpn => 'Switch to VPN';

  @override
  String get openVesper => 'Open Vesper';

  @override
  String get quitVesper => 'Quit Vesper';

  @override
  String get updateVerifying => 'Verifying Vesper…';

  @override
  String get updateVerificationTitle => 'Verification required';

  @override
  String get updateVerificationBody =>
      'Connect to the internet to verify Vesper.';

  @override
  String get updateRetry => 'Retry';

  @override
  String get updateRetrying => 'Retrying…';

  @override
  String get updateStillOffline =>
      'Still offline. Check your connection and try again.';

  @override
  String updateAvailableTitle(String version) {
    return 'Update v$version available';
  }

  @override
  String get updateAction => 'Update';

  @override
  String get updateLockTitle => 'Update required';

  @override
  String get updateLockBody =>
      'This version of Vesper has expired. Download the latest release to continue.';

  @override
  String get updateNow => 'Update now';

  @override
  String get updateLinkError => 'Could not open the update link.';

  @override
  String updateRemainingDaysHours(int days, int hours) {
    return '${days}d ${hours}h';
  }

  @override
  String updateRemainingHoursMinutes(int hours, int minutes) {
    return '${hours}h ${minutes}m';
  }

  @override
  String updateRemainingMinutes(int minutes) {
    return '${minutes}m';
  }

  @override
  String get updateRemainingLessThanMinute => '<1 min';

  @override
  String get updateRemainingSuffix => 'left';

  @override
  String get updateNotificationTitle => 'A new Vesper version is available';

  @override
  String updateNotificationBody(String version, String time) {
    return 'Version $version is ready. $time before this version expires.';
  }

  @override
  String updateNotificationBodyNoDeadline(String version) {
    return 'Version $version is ready. Update to receive it.';
  }

  @override
  String get updateNotificationLockTitle => 'Vesper update required';

  @override
  String get updateNotificationLockBody =>
      'This version has expired. Open Vesper to update.';

  @override
  String get updateChannelName => 'Vesper updates';

  @override
  String get updateChannelDescription => 'Background version checks for Vesper';

  @override
  String get socials => 'Socials';

  @override
  String get socialsHeader => 'Connect & Follow';

  @override
  String get socialsSubtitle => 'Official channels, releases & support';

  @override
  String get socialsSettingsEntry => 'Creator & Socials';

  @override
  String get socialsDockLabel => 'Official Channels & Support';

  @override
  String updateBannerTitle(String version) {
    return 'Update v$version';
  }

  @override
  String get onboardingWelcomeTitle => 'Welcome to Vesper';

  @override
  String get onboardingWelcomeSubtitle => 'Private, fast, and effortless.';

  @override
  String get onboardingFeature1Title => 'Fastest Encrypted VPN';

  @override
  String get onboardingFeature1Body =>
      'Connects automatically to the fastest verified server or Cloudflare WARP with zero-leak protection.';

  @override
  String get onboardingFeature2Title =>
      'Zero-Overhead DNS Shield & Gaming Mode';

  @override
  String get onboardingFeature2Body =>
      'Blocks ads and trackers locally and pre-warms gaming servers without routing game traffic through the tunnel.';

  @override
  String get onboardingFeature3Title => 'Local-First Privacy';

  @override
  String get onboardingFeature3Body =>
      'Zero accounts, zero ads, zero tracking. Credentials stay sealed on your device.';

  @override
  String get onboardingContinue => 'Continue';

  @override
  String get onboardingPrivacyTitle => 'Privacy you can verify';

  @override
  String get onboardingPrivacyBody1 =>
      'Vesper has no user accounts and never logs your traffic. Routes use free public servers, Cloudflare WARP, or your own BYOS server.';

  @override
  String get onboardingPrivacyBody2 =>
      'DNS filtering runs entirely on your device, and the app verifies its version online through a signed update check.';

  @override
  String get onboardingAgreement => 'I understand and agree to use Vesper';

  @override
  String get onboardingPermissionsTitle => 'Permissions setup';

  @override
  String get onboardingPermissionsSubtitle =>
      'Vesper needs these to protect you from the first tap.';

  @override
  String get onboardingVpnTitle => 'VPN Protection';

  @override
  String get onboardingVpnBody =>
      'Required so Android lets Vesper establish the encrypted tunnel.';

  @override
  String get onboardingNotificationsTitle => 'Notifications';

  @override
  String get onboardingNotificationsBody =>
      'Active shield status, quick disconnect, and update alerts. Android 13 and newer.';

  @override
  String get onboardingBatteryTitle => 'Background stability';

  @override
  String get onboardingBatteryBody =>
      'Optional. Stops aggressive battery managers from killing active tunnels.';

  @override
  String get onboardingGranted => 'Granted';

  @override
  String get onboardingAllow => 'Allow';

  @override
  String get onboardingOptional => 'Optional';

  @override
  String get onboardingFinish => 'Finish';

  @override
  String get follow => 'Follow';

  @override
  String get gamingAntiSpike => 'ANTI-SPIKE';

  @override
  String get gamingWifiOn => 'Wi-Fi ON';

  @override
  String get gamingEthernetDirect => 'Ethernet · Direct';

  @override
  String get gamingIdle => 'Idle';

  @override
  String get gamingJitter => 'JITTER';

  @override
  String get gamingWarmed => 'WARMED';

  @override
  String get gamingLinkWifiLowLatency => 'Wi-Fi Low-Latency';

  @override
  String get gamingLinkEthernet => 'Ethernet Direct';

  @override
  String get gamingLinkCellular => 'Direct Cellular';

  @override
  String get gamingLinkDirect => 'Direct Link';

  @override
  String get gamingLabelLink => 'LINK';

  @override
  String get gamingLabelResolver => 'RESOLVER';

  @override
  String get gamingLabelWarmed => 'WARMED';

  @override
  String get gamingLabelLookup => 'LOOKUP';

  @override
  String get gamingLabelRouting => 'ROUTING';

  @override
  String get gamingEcsSection => 'Geo-Optimal Routing';

  @override
  String get gamingEcsTitle => 'Geo-Optimal ECS Routing';

  @override
  String get gamingEcsSubtitle =>
      'Prefers ECS resolvers within 8 ms so game CDNs resolve closest';

  @override
  String get firewallTitle => 'App Firewall';

  @override
  String get firewallSubtitle => 'Per-app network firewall';

  @override
  String get firewallResetAll => 'Reset All';

  @override
  String get firewallNoneRestricted => 'No apps are restricted';

  @override
  String get firewallHint =>
      'Turn Wi-Fi or Mobile Data off to block an app on that network. Both on keeps it allowed.';

  @override
  String get firewallFilterBlocked => 'Blocked';

  @override
  String get firewallFilterSystem => 'System Apps';

  @override
  String get firewallActiveWifi => 'Active: Wi-Fi';

  @override
  String get firewallActiveMobile => 'Active: Mobile Data';

  @override
  String get firewallActiveEthernet => 'Active: Ethernet';

  @override
  String get firewallActiveUnknown => 'Active: Unknown network';

  @override
  String get firewallNeedsAdmin =>
      'Administrator access is required to enforce Windows Firewall rules.';

  @override
  String get firewallWifiAllowed => 'Wi-Fi allowed';

  @override
  String get firewallWifiBlocked => 'Wi-Fi blocked';

  @override
  String get firewallMobileAllowed => 'Mobile Data allowed';

  @override
  String get firewallMobileBlocked => 'Mobile Data blocked';

  @override
  String get firewallEmptyTitle => 'No matching apps';

  @override
  String get firewallEmptyBody => 'Try another name or clear the filter.';

  @override
  String get firewallRestrictApps => 'Restrict apps on Wi-Fi or Mobile Data';

  @override
  String get stealthBypassTitle => 'Stealth Bypass';

  @override
  String get stealthAuto => 'Auto';

  @override
  String get stealthMode => 'Stealth';

  @override
  String get stealthArmed => 'Stealth · armed';

  @override
  String get stealthRussiaIran => 'Stealth · Russia & Iran';

  @override
  String get stealthAutoHint =>
      'Engages Stealth Bypass automatically if the first handshake fails or stalls.';

  @override
  String get stealthModeHint =>
      'DPI Bypass for Russia & Iran · prefers VLESS Reality, Hysteria2, TUIC and SS-2022 with TLS fragmentation.';

  @override
  String get regionalBypassTitle => 'Regional Direct Bypass';

  @override
  String get regionalOff => 'Off';

  @override
  String get regionalRussia => 'Russia';

  @override
  String get regionalIran => 'Iran';

  @override
  String get regionalLan => 'LAN';

  @override
  String get regionalOffHint =>
      'Route All · every site exits through the encrypted tunnel.';

  @override
  String get regionalRuHint =>
      'Russia Direct · .ru, .рф and Russian banks & government sites stay direct. Local LAN & private networks always stay direct.';

  @override
  String get regionalIrHint =>
      'Iran Direct · .ir and Iranian banks & domestic services stay direct. Local LAN & private networks always stay direct.';

  @override
  String get regionalLanHint =>
      'Local LAN & Private · only local and private networks stay direct.';

  @override
  String get shortcutFirewall => 'Firewall';

  @override
  String firewallRestrictedCount(String count) {
    return 'App Firewall · $count apps restricted';
  }
}
