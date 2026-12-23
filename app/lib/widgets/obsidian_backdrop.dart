import 'package:material_ui/material_ui.dart';

import '../theme/app_colors.dart';

class ObsidianBackdrop extends StatelessWidget {
  const ObsidianBackdrop({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: AppColors.canvas,
      child: child,
    );
  }
}
