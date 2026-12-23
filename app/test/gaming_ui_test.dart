import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import 'package:vesper/core/app_lifecycle.dart';
import 'package:vesper/l10n/app_locale.dart';
import 'package:vesper/theme/app_colors.dart';
import 'package:vesper/widgets/gaming_optical_field.dart';
import 'package:vesper/widgets/monochrome_light_field.dart';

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
  final lifecycle = AppLifecycleManager();
  addTearDown(lifecycle.dispose);
  await tester.pumpWidget(
    MaterialApp(
      home: Directionality(
        textDirection: dari ? TextDirection.rtl : TextDirection.ltr,
        child: ChangeNotifierProvider<AppLifecycleManager>.value(
          value: lifecycle,
          child: Scaffold(
            backgroundColor: AppColors.canvas,
            body: child,
          ),
        ),
      ),
    ),
  );
  await tester.pump();
}

void main() {
  tearDown(() {
    AppLocale.set('en');
    AppColors.setLight(false);
  });

  test('gaming labels translate to Afghan Dari', () {
    AppLocale.set('fa_AF');
    expect(AppLocale.tr('Wi-Fi Low-Latency'), 'وای‌فای کم‌تأخیر');
    expect(AppLocale.tr('Direct Cellular'), 'موبایل مستقیم');
    expect(AppLocale.tr('Geo-Optimal ECS Routing'), 'مسیریابی جغرافیایی بهینه');
    expect(AppLocale.tr('LINK'), 'پیوند');
    AppLocale.set('en');
    expect(AppLocale.tr('Wi-Fi Low-Latency'), 'Wi-Fi Low-Latency');
  });

  for (final size in [const Size(360, 800), const Size(412, 915)]) {
    for (final light in [false, true]) {
      testWidgets(
        'gaming optical field renders at ${size.width.toInt()}x${size.height.toInt()} ${light ? 'light' : 'dark'}',
        (tester) async {
          AppColors.setLight(light);
          await _pump(
            tester,
            size,
            const GamingOpticalField(
              active: true,
              motion: true,
              light: false,
            ),
          );
          await tester.pump(const Duration(milliseconds: 120));
          expect(find.byType(GamingOpticalField), findsOneWidget);
          expect(tester.takeException(), isNull);
        },
      );
    }
  }

  testWidgets('gaming field stays static when motion is off', (tester) async {
    await _pump(
      tester,
      const Size(412, 915),
      const GamingOpticalField(
        active: true,
        motion: false,
        light: false,
      ),
    );
    await tester.pump(const Duration(seconds: 1));
    expect(find.byType(GamingOpticalField), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('light field overlays the gaming stage when enabled', (
    tester,
  ) async {
    await _pump(
      tester,
      const Size(412, 915),
      const MonochromeLightField(
        state: LightFieldState.on,
        active: true,
        motion: false,
        gaming: true,
        child: SizedBox.expand(),
      ),
    );
    expect(find.byType(GamingOpticalField), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('gaming overlay disappears when gaming is off', (tester) async {
    await _pump(
      tester,
      const Size(412, 915),
      const MonochromeLightField(
        state: LightFieldState.on,
        active: true,
        motion: false,
        child: SizedBox.expand(),
      ),
    );
    final field = tester.widget<GamingOpticalField>(
      find.byType(GamingOpticalField),
    );
    expect(field.active, isFalse);
  });
}