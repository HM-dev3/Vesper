import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'package:vesper/core/social_links.dart';
import 'package:vesper/l10n/app_locale.dart';
import 'package:vesper/theme/app_colors.dart';
import 'package:vesper/theme/app_theme.dart';
import 'package:vesper/widgets/connect_hub.dart';
import 'package:vesper/widgets/socials_sheet.dart';
import 'package:vesper/widgets/support_button.dart';

Future<void> _pump(
  WidgetTester tester,
  Size size,
  Widget child, {
  bool dari = false,
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  AppLocale.set(dari ? 'fa_AF' : 'en');
  await tester.pumpWidget(
    MaterialApp(
      theme: buildAppTheme(),
      home: Directionality(
        textDirection: dari ? TextDirection.rtl : TextDirection.ltr,
        child: Scaffold(
          backgroundColor: AppColors.canvas,
          body: Center(child: child),
        ),
      ),
    ),
  );
  await tester.pump();
}

void _expectNoBannedHues(WidgetTester tester) {
  for (final richText in tester.widgetList<RichText>(find.byType(RichText))) {
    richText.text.visitChildren((child) {
      if (child is TextSpan) {
        final color = child.style?.color;
        if (color != null) {
          final hsl = HSLColor.fromColor(color);
          if (hsl.saturation >= 0.25) {
            expect(hsl.hue >= 250 && hsl.hue <= 300, isFalse);
          }
        }
      }
      return true;
    });
  }
}

void main() {
  setUpAll(() {
    SocialLinks.hydrate(const [
      SocialLink(
        platform: SocialPlatform.github,
        name: 'GitHub',
        handle: '@HM-dev3',
        url: 'https://github.com/HM-dev3',
      ),
      SocialLink(
        platform: SocialPlatform.telegram,
        name: 'Telegram',
        handle: '@hasib_on',
        url: 'https://t.me/hasib_on',
      ),
      SocialLink(
        platform: SocialPlatform.x,
        name: 'X',
        handle: '@hasib_on',
        url: 'https://x.com/hasib_on',
      ),
      SocialLink(
        platform: SocialPlatform.instagram,
        name: 'Instagram',
        handle: '@hasib_on_',
        url:
            'https://www.instagram.com/hasib_on_?jplx=MTV6bnNvMDF1c3V1cA==',
      ),
      SocialLink(
        platform: SocialPlatform.tiktok,
        name: 'TikTok',
        handle: '@hasib_on',
        url: 'https://tiktok.com/@hasib_on',
      ),
      SocialLink(
        platform: SocialPlatform.facebook,
        name: 'Facebook',
        handle: 'Facebook',
        url: 'https://www.facebook.com/share/19vHjuY2Ys/',
      ),
    ], 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa');
  });

  tearDown(() {
    AppLocale.set('en');
    AppColors.setLight(false);
  });

  test('registry keeps the exact six verified links', () {
    expect(SocialLinks.all.length, 6);
    SocialLink by(SocialPlatform platform) =>
        SocialLinks.all.firstWhere((link) => link.platform == platform);
    expect(by(SocialPlatform.github).handle, '@HM-dev3');
    expect(by(SocialPlatform.github).url, 'https://github.com/HM-dev3');
    expect(by(SocialPlatform.telegram).handle, '@hasib_on');
    expect(by(SocialPlatform.telegram).url, 'https://t.me/hasib_on');
    expect(by(SocialPlatform.x).handle, '@hasib_on');
    expect(by(SocialPlatform.x).url, 'https://x.com/hasib_on');
    expect(by(SocialPlatform.instagram).handle, '@hasib_on_');
    expect(
      by(SocialPlatform.instagram).url,
      'https://www.instagram.com/hasib_on_?jplx=MTV6bnNvMDF1c3V1cA==',
    );
    expect(by(SocialPlatform.tiktok).handle, '@hasib_on');
    expect(by(SocialPlatform.tiktok).url, 'https://tiktok.com/@hasib_on');
    expect(by(SocialPlatform.facebook).url,
        'https://www.facebook.com/share/19vHjuY2Ys/');
    for (final link in SocialLinks.all) {
      expect(Uri.parse(link.url).scheme, 'https');
    }
  });

  group('socials sheet', () {
    const sizes = [
      Size(360, 800),
      Size(412, 915),
      Size(840, 600),
      Size(1280, 800),
    ];

    for (final size in sizes) {
      for (final dari in [false, true]) {
        final label =
            '${size.width.toInt()}x${size.height.toInt()} '
            '${dari ? 'Dari' : 'English'}';
        testWidgets('renders all six platforms at $label', (tester) async {
          await _pump(
            tester,
            size,
            SizedBox(
              width: size.width > 600 ? 440 : size.width,
              child: SocialsSheet(
                opener: (url) async => true,
              ),
            ),
            dari: dari,
          );
          for (final link in SocialLinks.all) {
            expect(find.text(link.name), findsOneWidget);
          }
          expect(find.text('@HM-dev3'), findsOneWidget);
          expect(find.text('@hasib_on_'), findsOneWidget);
          if (dari) {
            expect(find.text('شبکه‌های اجتماعی'), findsOneWidget);
            expect(find.textContaining('Connect & Follow'), findsNothing);
            expect(
              find.textContaining('Official channels'),
              findsNothing,
            );
          } else {
            expect(find.text('Connect & Follow'), findsOneWidget);
          }
          expect(tester.takeException(), isNull);
          _expectNoBannedHues(tester);
        });
      }
    }

    testWidgets('every platform card opens its exact URL', (tester) async {
      final tapped = <String>[];
      await _pump(
        tester,
        const Size(412, 915),
        SizedBox(
          width: 412,
          child: SocialsSheet(
            opener: (url) async {
              tapped.add(url);
              return true;
            },
          ),
        ),
      );
      for (final link in SocialLinks.all) {
        final card = find.byKey(
          Key('socialCard_${link.platform.name}'),
        );
        await tester.ensureVisible(card);
        await tester.pump();
        await tester.tap(card, warnIfMissed: false);
        await tester.pump();
      }
      expect(tapped, SocialLinks.all.map((link) => link.url).toList());
    });
  });

  testWidgets('dashboard socials button opens the sheet', (tester) async {
    AppLocale.set('en');
    AppColors.setLight(false);
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(),
        home: const Scaffold(
          body: Center(child: ConnectHubButton()),
        ),
      ),
    );
    await tester.tap(find.byKey(const Key('connectHubButton')));
    await tester.pumpAndSettle();
    expect(find.text('Connect & Follow'), findsOneWidget);
    for (final link in SocialLinks.all) {
      expect(find.text(link.name), findsOneWidget);
    }
    expect(find.byKey(const Key('socialsSheetClose')), findsOneWidget);
  });

  testWidgets(
    'dashboard support button is separate from socials and opens Buy Me a Coffee',
    (tester) async {
      for (final dari in [false, true]) {
        final opened = <String>[];
        await _pump(
          tester,
          const Size(412, 915),
          SupportButton(
            opener: (url) async {
              opened.add(url);
              return true;
            },
          ),
          dari: dari,
        );
        expect(find.byKey(const Key('supportButton')), findsOneWidget);
        expect(find.text(dari ? 'حمایت' : 'Support'), findsOneWidget);
        await tester.tap(find.byKey(const Key('supportButton')));
        await tester.pump();
        expect(opened, ['https://buymeacoffee.com/Lite.Wallpaper']);
        expect(SocialLinks.all.length, 6);
        expect(tester.takeException(), isNull);
        _expectNoBannedHues(tester);
      }
    },
  );
}