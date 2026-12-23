import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import 'package:vesper/core/app_lifecycle.dart';
import 'package:vesper/theme/app_colors.dart';
import 'package:vesper/widgets/gaming_optical_field.dart';
import 'package:vesper/widgets/monochrome_light_field.dart';

Widget _harness({required bool light, required bool gaming}) {
  return ChangeNotifierProvider<AppLifecycleManager>(
    create: (_) => AppLifecycleManager(),
    child: MaterialApp(
    home: Scaffold(
      backgroundColor: light ? const Color(0xFFFFFFFF) : AppColors.canvas,
      body: MonochromeLightField(
        state: LightFieldState.on,
        active: true,
        motion: false,
        gaming: gaming,
        child: const SizedBox.expand(),
      ),
    ),
  ),
  );
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  for (final light in [false, true]) {
    testWidgets(
        'gaming optical field renders ${light ? 'Studio White' : 'Obsidian'} '
        'without exceptions', (tester) async {
      tester.view.physicalSize = const Size(1280, 800);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      await tester.pumpWidget(_harness(light: light, gaming: true));
      await tester.pump(const Duration(milliseconds: 100));
      expect(find.byType(GamingOpticalField), findsOneWidget);
      expect(tester.takeException(), isNull);
      await tester.pumpWidget(_harness(light: light, gaming: false));
      await tester.pump(const Duration(milliseconds: 800));
      expect(tester.takeException(), isNull);
    });
  }
}
