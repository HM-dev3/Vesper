import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

import '../../core/preferences_controller.dart';
import '../../core/update/update_gate_controller.dart';
import 'integrity_alert_screen.dart';

class UpdateGate extends StatelessWidget {
  const UpdateGate({
    super.key,
    required this.controller,
    required this.child,
  });

  final UpdateGateController controller;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: controller,
      builder: (context, _) {
        if (controller.phase == UpdateGatePhase.tamperDetected) {
          final motion = context
              .watch<PreferencesController>()
              .value
              .backgroundMotion;
          return IntegrityAlertScreen(
            strings: controller.strings,
            motion: motion,
            onUpdate: controller.openUpdateLink,
          );
        }
        return child;
      },
    );
  }
}