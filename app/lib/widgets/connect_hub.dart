import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'glass_button.dart';
import 'socials_sheet.dart';

class ConnectHubButton extends StatelessWidget {
  const ConnectHubButton({super.key});

  @override
  Widget build(BuildContext context) {
    return GlassIconButton(
      key: const Key('connectHubButton'),
      icon: Icons.hub_outlined,
      size: 34,
      tooltip: 'Socials',
      onPressed: () {
        HapticFeedback.lightImpact();
        showSocialsSheet(context);
      },
    );
  }
}
