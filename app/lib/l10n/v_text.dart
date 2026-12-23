import 'package:flutter/widgets.dart';

import '../theme/app_typography.dart';
import 'app_locale.dart';

class VText extends StatelessWidget {
  const VText(
    this.data, {
    super.key,
    this.style,
    this.strutStyle,
    this.textAlign,
    this.textDirection,
    this.locale,
    this.softWrap,
    this.overflow,
    this.textScaler,
    this.maxLines,
    this.semanticsLabel,
    this.textWidthBasis,
    this.textHeightBehavior,
  });

  final String data;
  final TextStyle? style;
  final StrutStyle? strutStyle;
  final TextAlign? textAlign;
  final TextDirection? textDirection;
  final Locale? locale;
  final bool? softWrap;
  final TextOverflow? overflow;
  final TextScaler? textScaler;
  final int? maxLines;
  final String? semanticsLabel;
  final TextWidthBasis? textWidthBasis;
  final TextHeightBehavior? textHeightBehavior;

  @override
  Widget build(BuildContext context) {
    final translated = AppLocale.isolateTelemetry(AppLocale.tr(data));
    final mono = style?.fontFamily == AppTypography.monoFamily;
    TextStyle? effective = style;
    if (AppLocale.isDari && !mono) {
      final base = style ?? DefaultTextStyle.of(context).style;
      effective = base.copyWith(
        fontFamily: 'Vazirmatn',
        letterSpacing: 0,
        height: base.height == null || base.height! < 1.3 ? 1.4 : base.height,
      );
    }
    Widget child = Text(
      translated,
      style: effective,
      strutStyle: strutStyle,
      textAlign: textAlign,
      textDirection: textDirection,
      locale: locale,
      softWrap: softWrap,
      overflow: overflow,
      textScaler: textScaler,
      maxLines: maxLines,
      semanticsLabel: semanticsLabel,
      textWidthBasis: textWidthBasis,
      textHeightBehavior: textHeightBehavior,
    );
    if (AppLocale.isDari && (mono || AppLocale.looksLtr(translated))) {
      child = Directionality(textDirection: TextDirection.ltr, child: child);
    }
    return child;
  }
}
