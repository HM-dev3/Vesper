import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'package:vesper/core/format.dart';
import 'package:vesper/theme/app_colors.dart';
import 'package:vesper/theme/app_theme.dart';
import 'package:vesper/theme/app_typography.dart';
import 'package:vesper/widgets/glass_panel.dart';

void main() {
  tearDown(() => AppColors.setLight(false));

  test(
    'palette never contains purple, violet or indigo hues in either theme',
    () {
      for (final light in [false, true]) {
        AppColors.setLight(light);
        for (final color in AppColors.corePalette) {
          final hsl = HSLColor.fromColor(color);
          if (hsl.saturation < 0.25) {
            continue;
          }
          expect(
            hsl.hue >= 250 && hsl.hue <= 300,
            isFalse,
            reason: 'banned hue ${hsl.hue} in $color',
          );
        }
      }
      AppColors.setLight(false);
    },
  );

  test('telemetry typography is tabular monospace', () {
    final style = AppTypography.mono(size: 15);
    expect(style.fontFamily, AppTypography.monoFamily);
    expect(style.fontFeatures, isNotNull);
    expect(style.fontFeatures, isNotEmpty);
    expect(formatMillis(42), '42 ms');
    expect(formatMillis(null), '—');
    expect(formatInteger(1234567), '1,234,567');
    expect(shortKey('c4337b851760fd3d'), 'c4337b85…fd3d');
  });

  testWidgets('liquid glass panels render in both themes with blur', (
    tester,
  ) async {
    for (final light in [false, true]) {
      AppColors.setLight(light);
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(),
          home: Scaffold(
            backgroundColor: AppColors.canvas,
            body: Center(child: GlassPanel(child: Text('verified'))),
          ),
        ),
      );
      expect(find.text('verified'), findsOneWidget);
      final panel = tester.widget<GlassPanel>(find.byType(GlassPanel));
      expect(panel.blurSigma, greaterThan(0));
      expect(find.byType(BackdropFilter), findsOneWidget);
    }
    AppColors.setLight(false);
  });
}
