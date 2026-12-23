import 'package:material_ui/material_ui.dart';

class ScreenScroll extends StatelessWidget {
  const ScreenScroll({super.key, required this.child, this.padding});

  final Widget child;
  final EdgeInsetsGeometry? padding;

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final desktop = constraints.maxWidth >= 1000;
        final resolvedPadding =
            padding ??
            EdgeInsetsDirectional.fromSTEB(
              desktop ? 36 : 20,
              desktop ? 28 : 18,
              desktop ? 36 : 20,
              desktop ? 28 : 32,
            );
        return SingleChildScrollView(
          padding: resolvedPadding,
          child: Align(
            alignment: Alignment.topCenter,
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 1120),
              child: child,
            ),
          ),
        );
      },
    );
  }
}
