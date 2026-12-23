import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'app_localizations_en.dart';
import 'app_localizations_fa.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of AppLocalizations
/// returned by `AppLocalizations.of(context)`.
///
/// Applications need to include `AppLocalizations.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'generated/app_localizations.dart';
///
/// return MaterialApp(
///   localizationsDelegates: AppLocalizations.localizationsDelegates,
///   supportedLocales: AppLocalizations.supportedLocales,
///   home: MyApplicationHome(),
/// );
/// ```
///
/// ## Update pubspec.yaml
///
/// Please make sure to update your pubspec.yaml to include the following
/// packages:
///
/// ```yaml
/// dependencies:
///   # Internationalization support.
///   flutter_localizations:
///     sdk: flutter
///   intl: any # Use the pinned version from flutter_localizations
///
///   # Rest of dependencies
/// ```
///
/// ## iOS Applications
///
/// iOS applications define key application metadata, including supported
/// locales, in an Info.plist file that is built into the application bundle.
/// To configure the locales supported by your app, you’ll need to edit this
/// file.
///
/// First, open your project’s ios/Runner.xcworkspace Xcode workspace file.
/// Then, in the Project Navigator, open the Info.plist file under the Runner
/// project’s Runner folder.
///
/// Next, select the Information Property List item, select Add Item from the
/// Editor menu, then select Localizations from the pop-up menu.
///
/// Select and expand the newly-created Localizations item then, for each
/// locale your application supports, add a new item and select the locale
/// you wish to add from the pop-up menu in the Value field. This list should
/// be consistent with the languages listed in the AppLocalizations.supportedLocales
/// property.
abstract class AppLocalizations {
  AppLocalizations(String locale)
    : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static AppLocalizations of(BuildContext context) {
    return Localizations.of<AppLocalizations>(context, AppLocalizations)!;
  }

  static const LocalizationsDelegate<AppLocalizations> delegate =
      _AppLocalizationsDelegate();

  /// A list of this localizations delegate along with the default localizations
  /// delegates.
  ///
  /// Returns a list of localizations delegates containing this delegate along with
  /// GlobalMaterialLocalizations.delegate, GlobalCupertinoLocalizations.delegate,
  /// and GlobalWidgetsLocalizations.delegate.
  ///
  /// Additional delegates can be added by appending to this list in
  /// MaterialApp. This list does not have to be used at all if a custom list
  /// of delegates is preferred or required.
  static const List<LocalizationsDelegate<dynamic>> localizationsDelegates =
      <LocalizationsDelegate<dynamic>>[
        delegate,
        GlobalMaterialLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
      ];

  /// A list of this localizations delegate's supported locales.
  static const List<Locale> supportedLocales = <Locale>[
    Locale('en'),
    Locale('fa'),
    Locale('fa', 'AF'),
  ];

  /// No description provided for @appTitle.
  ///
  /// In en, this message translates to:
  /// **'Vesper'**
  String get appTitle;

  /// No description provided for @language.
  ///
  /// In en, this message translates to:
  /// **'Language'**
  String get language;

  /// No description provided for @languageEnglish.
  ///
  /// In en, this message translates to:
  /// **'English'**
  String get languageEnglish;

  /// No description provided for @languageDari.
  ///
  /// In en, this message translates to:
  /// **'Dari (Afghanistan)'**
  String get languageDari;

  /// No description provided for @navHome.
  ///
  /// In en, this message translates to:
  /// **'Home'**
  String get navHome;

  /// No description provided for @navLocations.
  ///
  /// In en, this message translates to:
  /// **'Locations'**
  String get navLocations;

  /// No description provided for @navCustomize.
  ///
  /// In en, this message translates to:
  /// **'Customize'**
  String get navCustomize;

  /// No description provided for @navSettings.
  ///
  /// In en, this message translates to:
  /// **'Settings'**
  String get navSettings;

  /// No description provided for @windowsSection.
  ///
  /// In en, this message translates to:
  /// **'Windows'**
  String get windowsSection;

  /// No description provided for @launchAtStartup.
  ///
  /// In en, this message translates to:
  /// **'Launch Vesper on Windows startup'**
  String get launchAtStartup;

  /// No description provided for @minimizeToTray.
  ///
  /// In en, this message translates to:
  /// **'Minimize to System Tray on close'**
  String get minimizeToTray;

  /// No description provided for @transportMode.
  ///
  /// In en, this message translates to:
  /// **'Transport'**
  String get transportMode;

  /// No description provided for @fullSystemTun.
  ///
  /// In en, this message translates to:
  /// **'Full System TUN'**
  String get fullSystemTun;

  /// No description provided for @systemProxy.
  ///
  /// In en, this message translates to:
  /// **'System Proxy'**
  String get systemProxy;

  /// No description provided for @enableTunAdmin.
  ///
  /// In en, this message translates to:
  /// **'Enable Full System TUN (Admin)'**
  String get enableTunAdmin;

  /// No description provided for @importQrImage.
  ///
  /// In en, this message translates to:
  /// **'Import QR image'**
  String get importQrImage;

  /// No description provided for @qrFromClipboard.
  ///
  /// In en, this message translates to:
  /// **'QR from clipboard'**
  String get qrFromClipboard;

  /// No description provided for @browseExe.
  ///
  /// In en, this message translates to:
  /// **'Browse .exe'**
  String get browseExe;

  /// No description provided for @connectFastest.
  ///
  /// In en, this message translates to:
  /// **'Connect Fastest'**
  String get connectFastest;

  /// No description provided for @switchToDnsShield.
  ///
  /// In en, this message translates to:
  /// **'Switch to DNS Shield'**
  String get switchToDnsShield;

  /// No description provided for @switchToVpn.
  ///
  /// In en, this message translates to:
  /// **'Switch to VPN'**
  String get switchToVpn;

  /// No description provided for @openVesper.
  ///
  /// In en, this message translates to:
  /// **'Open Vesper'**
  String get openVesper;

  /// No description provided for @quitVesper.
  ///
  /// In en, this message translates to:
  /// **'Quit Vesper'**
  String get quitVesper;

  /// No description provided for @updateVerifying.
  ///
  /// In en, this message translates to:
  /// **'Verifying Vesper…'**
  String get updateVerifying;

  /// No description provided for @updateVerificationTitle.
  ///
  /// In en, this message translates to:
  /// **'Verification required'**
  String get updateVerificationTitle;

  /// No description provided for @updateVerificationBody.
  ///
  /// In en, this message translates to:
  /// **'Connect to the internet to verify Vesper.'**
  String get updateVerificationBody;

  /// No description provided for @updateRetry.
  ///
  /// In en, this message translates to:
  /// **'Retry'**
  String get updateRetry;

  /// No description provided for @updateRetrying.
  ///
  /// In en, this message translates to:
  /// **'Retrying…'**
  String get updateRetrying;

  /// No description provided for @updateStillOffline.
  ///
  /// In en, this message translates to:
  /// **'Still offline. Check your connection and try again.'**
  String get updateStillOffline;

  /// No description provided for @updateAvailableTitle.
  ///
  /// In en, this message translates to:
  /// **'Update v{version} available'**
  String updateAvailableTitle(String version);

  /// No description provided for @updateAction.
  ///
  /// In en, this message translates to:
  /// **'Update'**
  String get updateAction;

  /// No description provided for @updateLockTitle.
  ///
  /// In en, this message translates to:
  /// **'Update required'**
  String get updateLockTitle;

  /// No description provided for @updateLockBody.
  ///
  /// In en, this message translates to:
  /// **'This version of Vesper has expired. Download the latest release to continue.'**
  String get updateLockBody;

  /// No description provided for @updateNow.
  ///
  /// In en, this message translates to:
  /// **'Update now'**
  String get updateNow;

  /// No description provided for @updateLinkError.
  ///
  /// In en, this message translates to:
  /// **'Could not open the update link.'**
  String get updateLinkError;

  /// No description provided for @updateRemainingDaysHours.
  ///
  /// In en, this message translates to:
  /// **'{days}d {hours}h'**
  String updateRemainingDaysHours(int days, int hours);

  /// No description provided for @updateRemainingHoursMinutes.
  ///
  /// In en, this message translates to:
  /// **'{hours}h {minutes}m'**
  String updateRemainingHoursMinutes(int hours, int minutes);

  /// No description provided for @updateRemainingMinutes.
  ///
  /// In en, this message translates to:
  /// **'{minutes}m'**
  String updateRemainingMinutes(int minutes);

  /// No description provided for @updateRemainingLessThanMinute.
  ///
  /// In en, this message translates to:
  /// **'<1 min'**
  String get updateRemainingLessThanMinute;

  /// No description provided for @updateRemainingSuffix.
  ///
  /// In en, this message translates to:
  /// **'left'**
  String get updateRemainingSuffix;

  /// No description provided for @updateNotificationTitle.
  ///
  /// In en, this message translates to:
  /// **'A new Vesper version is available'**
  String get updateNotificationTitle;

  /// No description provided for @updateNotificationBody.
  ///
  /// In en, this message translates to:
  /// **'Version {version} is ready. {time} before this version expires.'**
  String updateNotificationBody(String version, String time);

  /// No description provided for @updateNotificationBodyNoDeadline.
  ///
  /// In en, this message translates to:
  /// **'Version {version} is ready. Update to receive it.'**
  String updateNotificationBodyNoDeadline(String version);

  /// No description provided for @updateNotificationLockTitle.
  ///
  /// In en, this message translates to:
  /// **'Vesper update required'**
  String get updateNotificationLockTitle;

  /// No description provided for @updateNotificationLockBody.
  ///
  /// In en, this message translates to:
  /// **'This version has expired. Open Vesper to update.'**
  String get updateNotificationLockBody;

  /// No description provided for @updateChannelName.
  ///
  /// In en, this message translates to:
  /// **'Vesper updates'**
  String get updateChannelName;

  /// No description provided for @updateChannelDescription.
  ///
  /// In en, this message translates to:
  /// **'Background version checks for Vesper'**
  String get updateChannelDescription;

  /// No description provided for @socials.
  ///
  /// In en, this message translates to:
  /// **'Socials'**
  String get socials;

  /// No description provided for @socialsHeader.
  ///
  /// In en, this message translates to:
  /// **'Connect & Follow'**
  String get socialsHeader;

  /// No description provided for @socialsSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Official channels, releases & support'**
  String get socialsSubtitle;

  /// No description provided for @socialsSettingsEntry.
  ///
  /// In en, this message translates to:
  /// **'Creator & Socials'**
  String get socialsSettingsEntry;

  /// No description provided for @socialsDockLabel.
  ///
  /// In en, this message translates to:
  /// **'Official Channels & Support'**
  String get socialsDockLabel;

  /// No description provided for @updateBannerTitle.
  ///
  /// In en, this message translates to:
  /// **'Update v{version}'**
  String updateBannerTitle(String version);

  /// No description provided for @onboardingWelcomeTitle.
  ///
  /// In en, this message translates to:
  /// **'Welcome to Vesper'**
  String get onboardingWelcomeTitle;

  /// No description provided for @onboardingWelcomeSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Private, fast, and effortless.'**
  String get onboardingWelcomeSubtitle;

  /// No description provided for @onboardingFeature1Title.
  ///
  /// In en, this message translates to:
  /// **'Fastest Encrypted VPN'**
  String get onboardingFeature1Title;

  /// No description provided for @onboardingFeature1Body.
  ///
  /// In en, this message translates to:
  /// **'Connects automatically to the fastest verified server or Cloudflare WARP with zero-leak protection.'**
  String get onboardingFeature1Body;

  /// No description provided for @onboardingFeature2Title.
  ///
  /// In en, this message translates to:
  /// **'Zero-Overhead DNS Shield & Gaming Mode'**
  String get onboardingFeature2Title;

  /// No description provided for @onboardingFeature2Body.
  ///
  /// In en, this message translates to:
  /// **'Blocks ads and trackers locally and pre-warms gaming servers without routing game traffic through the tunnel.'**
  String get onboardingFeature2Body;

  /// No description provided for @onboardingFeature3Title.
  ///
  /// In en, this message translates to:
  /// **'Local-First Privacy'**
  String get onboardingFeature3Title;

  /// No description provided for @onboardingFeature3Body.
  ///
  /// In en, this message translates to:
  /// **'Zero accounts, zero ads, zero tracking. Credentials stay sealed on your device.'**
  String get onboardingFeature3Body;

  /// No description provided for @onboardingContinue.
  ///
  /// In en, this message translates to:
  /// **'Continue'**
  String get onboardingContinue;

  /// No description provided for @onboardingPrivacyTitle.
  ///
  /// In en, this message translates to:
  /// **'Privacy you can verify'**
  String get onboardingPrivacyTitle;

  /// No description provided for @onboardingPrivacyBody1.
  ///
  /// In en, this message translates to:
  /// **'Vesper has no user accounts and never logs your traffic. Routes use free public servers, Cloudflare WARP, or your own BYOS server.'**
  String get onboardingPrivacyBody1;

  /// No description provided for @onboardingPrivacyBody2.
  ///
  /// In en, this message translates to:
  /// **'DNS filtering runs entirely on your device, and the app verifies its version online through a signed update check.'**
  String get onboardingPrivacyBody2;

  /// No description provided for @onboardingAgreement.
  ///
  /// In en, this message translates to:
  /// **'I understand and agree to use Vesper'**
  String get onboardingAgreement;

  /// No description provided for @onboardingPermissionsTitle.
  ///
  /// In en, this message translates to:
  /// **'Permissions setup'**
  String get onboardingPermissionsTitle;

  /// No description provided for @onboardingPermissionsSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Vesper needs these to protect you from the first tap.'**
  String get onboardingPermissionsSubtitle;

  /// No description provided for @onboardingVpnTitle.
  ///
  /// In en, this message translates to:
  /// **'VPN Protection'**
  String get onboardingVpnTitle;

  /// No description provided for @onboardingVpnBody.
  ///
  /// In en, this message translates to:
  /// **'Required so Android lets Vesper establish the encrypted tunnel.'**
  String get onboardingVpnBody;

  /// No description provided for @onboardingNotificationsTitle.
  ///
  /// In en, this message translates to:
  /// **'Notifications'**
  String get onboardingNotificationsTitle;

  /// No description provided for @onboardingNotificationsBody.
  ///
  /// In en, this message translates to:
  /// **'Active shield status, quick disconnect, and update alerts. Android 13 and newer.'**
  String get onboardingNotificationsBody;

  /// No description provided for @onboardingBatteryTitle.
  ///
  /// In en, this message translates to:
  /// **'Background stability'**
  String get onboardingBatteryTitle;

  /// No description provided for @onboardingBatteryBody.
  ///
  /// In en, this message translates to:
  /// **'Optional. Stops aggressive battery managers from killing active tunnels.'**
  String get onboardingBatteryBody;

  /// No description provided for @onboardingGranted.
  ///
  /// In en, this message translates to:
  /// **'Granted'**
  String get onboardingGranted;

  /// No description provided for @onboardingAllow.
  ///
  /// In en, this message translates to:
  /// **'Allow'**
  String get onboardingAllow;

  /// No description provided for @onboardingOptional.
  ///
  /// In en, this message translates to:
  /// **'Optional'**
  String get onboardingOptional;

  /// No description provided for @onboardingFinish.
  ///
  /// In en, this message translates to:
  /// **'Finish'**
  String get onboardingFinish;

  /// No description provided for @follow.
  ///
  /// In en, this message translates to:
  /// **'Follow'**
  String get follow;

  /// No description provided for @gamingAntiSpike.
  ///
  /// In en, this message translates to:
  /// **'ANTI-SPIKE'**
  String get gamingAntiSpike;

  /// No description provided for @gamingWifiOn.
  ///
  /// In en, this message translates to:
  /// **'Wi-Fi ON'**
  String get gamingWifiOn;

  /// No description provided for @gamingEthernetDirect.
  ///
  /// In en, this message translates to:
  /// **'Ethernet · Direct'**
  String get gamingEthernetDirect;

  /// No description provided for @gamingIdle.
  ///
  /// In en, this message translates to:
  /// **'Idle'**
  String get gamingIdle;

  /// No description provided for @gamingJitter.
  ///
  /// In en, this message translates to:
  /// **'JITTER'**
  String get gamingJitter;

  /// No description provided for @gamingWarmed.
  ///
  /// In en, this message translates to:
  /// **'WARMED'**
  String get gamingWarmed;

  /// No description provided for @gamingLinkWifiLowLatency.
  ///
  /// In en, this message translates to:
  /// **'Wi-Fi Low-Latency'**
  String get gamingLinkWifiLowLatency;

  /// No description provided for @gamingLinkEthernet.
  ///
  /// In en, this message translates to:
  /// **'Ethernet Direct'**
  String get gamingLinkEthernet;

  /// No description provided for @gamingLinkCellular.
  ///
  /// In en, this message translates to:
  /// **'Direct Cellular'**
  String get gamingLinkCellular;

  /// No description provided for @gamingLinkDirect.
  ///
  /// In en, this message translates to:
  /// **'Direct Link'**
  String get gamingLinkDirect;

  /// No description provided for @gamingLabelLink.
  ///
  /// In en, this message translates to:
  /// **'LINK'**
  String get gamingLabelLink;

  /// No description provided for @gamingLabelResolver.
  ///
  /// In en, this message translates to:
  /// **'RESOLVER'**
  String get gamingLabelResolver;

  /// No description provided for @gamingLabelWarmed.
  ///
  /// In en, this message translates to:
  /// **'WARMED'**
  String get gamingLabelWarmed;

  /// No description provided for @gamingLabelLookup.
  ///
  /// In en, this message translates to:
  /// **'LOOKUP'**
  String get gamingLabelLookup;

  /// No description provided for @gamingLabelRouting.
  ///
  /// In en, this message translates to:
  /// **'ROUTING'**
  String get gamingLabelRouting;

  /// No description provided for @gamingEcsSection.
  ///
  /// In en, this message translates to:
  /// **'Geo-Optimal Routing'**
  String get gamingEcsSection;

  /// No description provided for @gamingEcsTitle.
  ///
  /// In en, this message translates to:
  /// **'Geo-Optimal ECS Routing'**
  String get gamingEcsTitle;

  /// No description provided for @gamingEcsSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Prefers ECS resolvers within 8 ms so game CDNs resolve closest'**
  String get gamingEcsSubtitle;

  /// No description provided for @firewallTitle.
  ///
  /// In en, this message translates to:
  /// **'App Firewall'**
  String get firewallTitle;

  /// No description provided for @firewallSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Per-app network firewall'**
  String get firewallSubtitle;

  /// No description provided for @firewallResetAll.
  ///
  /// In en, this message translates to:
  /// **'Reset All'**
  String get firewallResetAll;

  /// No description provided for @firewallNoneRestricted.
  ///
  /// In en, this message translates to:
  /// **'No apps are restricted'**
  String get firewallNoneRestricted;

  /// No description provided for @firewallHint.
  ///
  /// In en, this message translates to:
  /// **'Turn Wi-Fi or Mobile Data off to block an app on that network. Both on keeps it allowed.'**
  String get firewallHint;

  /// No description provided for @firewallFilterBlocked.
  ///
  /// In en, this message translates to:
  /// **'Blocked'**
  String get firewallFilterBlocked;

  /// No description provided for @firewallFilterSystem.
  ///
  /// In en, this message translates to:
  /// **'System Apps'**
  String get firewallFilterSystem;

  /// No description provided for @firewallActiveWifi.
  ///
  /// In en, this message translates to:
  /// **'Active: Wi-Fi'**
  String get firewallActiveWifi;

  /// No description provided for @firewallActiveMobile.
  ///
  /// In en, this message translates to:
  /// **'Active: Mobile Data'**
  String get firewallActiveMobile;

  /// No description provided for @firewallActiveEthernet.
  ///
  /// In en, this message translates to:
  /// **'Active: Ethernet'**
  String get firewallActiveEthernet;

  /// No description provided for @firewallActiveUnknown.
  ///
  /// In en, this message translates to:
  /// **'Active: Unknown network'**
  String get firewallActiveUnknown;

  /// No description provided for @firewallNeedsAdmin.
  ///
  /// In en, this message translates to:
  /// **'Administrator access is required to enforce Windows Firewall rules.'**
  String get firewallNeedsAdmin;

  /// No description provided for @firewallWifiAllowed.
  ///
  /// In en, this message translates to:
  /// **'Wi-Fi allowed'**
  String get firewallWifiAllowed;

  /// No description provided for @firewallWifiBlocked.
  ///
  /// In en, this message translates to:
  /// **'Wi-Fi blocked'**
  String get firewallWifiBlocked;

  /// No description provided for @firewallMobileAllowed.
  ///
  /// In en, this message translates to:
  /// **'Mobile Data allowed'**
  String get firewallMobileAllowed;

  /// No description provided for @firewallMobileBlocked.
  ///
  /// In en, this message translates to:
  /// **'Mobile Data blocked'**
  String get firewallMobileBlocked;

  /// No description provided for @firewallEmptyTitle.
  ///
  /// In en, this message translates to:
  /// **'No matching apps'**
  String get firewallEmptyTitle;

  /// No description provided for @firewallEmptyBody.
  ///
  /// In en, this message translates to:
  /// **'Try another name or clear the filter.'**
  String get firewallEmptyBody;

  /// No description provided for @firewallRestrictApps.
  ///
  /// In en, this message translates to:
  /// **'Restrict apps on Wi-Fi or Mobile Data'**
  String get firewallRestrictApps;

  /// No description provided for @stealthBypassTitle.
  ///
  /// In en, this message translates to:
  /// **'Stealth Bypass'**
  String get stealthBypassTitle;

  /// No description provided for @stealthAuto.
  ///
  /// In en, this message translates to:
  /// **'Auto'**
  String get stealthAuto;

  /// No description provided for @stealthMode.
  ///
  /// In en, this message translates to:
  /// **'Stealth'**
  String get stealthMode;

  /// No description provided for @stealthArmed.
  ///
  /// In en, this message translates to:
  /// **'Stealth · armed'**
  String get stealthArmed;

  /// No description provided for @stealthRussiaIran.
  ///
  /// In en, this message translates to:
  /// **'Stealth · Russia & Iran'**
  String get stealthRussiaIran;

  /// No description provided for @stealthAutoHint.
  ///
  /// In en, this message translates to:
  /// **'Engages Stealth Bypass automatically if the first handshake fails or stalls.'**
  String get stealthAutoHint;

  /// No description provided for @stealthModeHint.
  ///
  /// In en, this message translates to:
  /// **'DPI Bypass for Russia & Iran · prefers VLESS Reality, Hysteria2, TUIC and SS-2022 with TLS fragmentation.'**
  String get stealthModeHint;

  /// No description provided for @regionalBypassTitle.
  ///
  /// In en, this message translates to:
  /// **'Regional Direct Bypass'**
  String get regionalBypassTitle;

  /// No description provided for @regionalOff.
  ///
  /// In en, this message translates to:
  /// **'Off'**
  String get regionalOff;

  /// No description provided for @regionalRussia.
  ///
  /// In en, this message translates to:
  /// **'Russia'**
  String get regionalRussia;

  /// No description provided for @regionalIran.
  ///
  /// In en, this message translates to:
  /// **'Iran'**
  String get regionalIran;

  /// No description provided for @regionalLan.
  ///
  /// In en, this message translates to:
  /// **'LAN'**
  String get regionalLan;

  /// No description provided for @regionalOffHint.
  ///
  /// In en, this message translates to:
  /// **'Route All · every site exits through the encrypted tunnel.'**
  String get regionalOffHint;

  /// No description provided for @regionalRuHint.
  ///
  /// In en, this message translates to:
  /// **'Russia Direct · .ru, .рф and Russian banks & government sites stay direct. Local LAN & private networks always stay direct.'**
  String get regionalRuHint;

  /// No description provided for @regionalIrHint.
  ///
  /// In en, this message translates to:
  /// **'Iran Direct · .ir and Iranian banks & domestic services stay direct. Local LAN & private networks always stay direct.'**
  String get regionalIrHint;

  /// No description provided for @regionalLanHint.
  ///
  /// In en, this message translates to:
  /// **'Local LAN & Private · only local and private networks stay direct.'**
  String get regionalLanHint;

  /// No description provided for @shortcutFirewall.
  ///
  /// In en, this message translates to:
  /// **'Firewall'**
  String get shortcutFirewall;

  /// No description provided for @firewallRestrictedCount.
  ///
  /// In en, this message translates to:
  /// **'App Firewall · {count} apps restricted'**
  String firewallRestrictedCount(String count);
}

class _AppLocalizationsDelegate
    extends LocalizationsDelegate<AppLocalizations> {
  const _AppLocalizationsDelegate();

  @override
  Future<AppLocalizations> load(Locale locale) {
    return SynchronousFuture<AppLocalizations>(lookupAppLocalizations(locale));
  }

  @override
  bool isSupported(Locale locale) =>
      <String>['en', 'fa'].contains(locale.languageCode);

  @override
  bool shouldReload(_AppLocalizationsDelegate old) => false;
}

AppLocalizations lookupAppLocalizations(Locale locale) {
  // Lookup logic when language+country codes are specified.
  switch (locale.languageCode) {
    case 'fa':
      {
        switch (locale.countryCode) {
          case 'AF':
            return AppLocalizationsFaAf();
        }
        break;
      }
  }

  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en':
      return AppLocalizationsEn();
    case 'fa':
      return AppLocalizationsFa();
  }

  throw FlutterError(
    'AppLocalizations.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.',
  );
}
