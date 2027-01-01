import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../theme/app_colors.dart';
import '../l10n/app_locale.dart';

class CountryFlagBadge extends StatelessWidget {
  const CountryFlagBadge({
    super.key,
    required this.countryCode,
    this.size = 30,
  });

  final String countryCode;
  final double size;

  static const supportedCountryCodes = <String>[
    'AE',
    'AL',
    'AR',
    'AT',
    'AU',
    'BE',
    'BG',
    'BR',
    'BY',
    'CA',
    'CH',
    'CZ',
    'DE',
    'DK',
    'EE',
    'ES',
    'FI',
    'FR',
    'GB',
    'HK',
    'HR',
    'IE',
    'IL',
    'IN',
    'IS',
    'IT',
    'JP',
    'KH',
    'KR',
    'KZ',
    'LK',
    'LT',
    'LU',
    'LV',
    'MD',
    'MX',
    'MY',
    'NG',
    'NL',
    'NO',
    'NZ',
    'PH',
    'PL',
    'PT',
    'RO',
    'RS',
    'RU',
    'SE',
    'SG',
    'SK',
    'TH',
    'TJ',
    'TM',
    'TR',
    'TW',
    'UA',
    'US',
    'VN',
    'ZA',
  ];

  static const flagPalette = <Color>[
    _FlagColors.red,
    _FlagColors.blue,
    _FlagColors.navy,
    _FlagColors.white,
    _FlagColors.green,
    _FlagColors.yellow,
    _FlagColors.gold,
    _FlagColors.black,
    _FlagColors.orange,
    _FlagColors.maroon,
    _FlagColors.lightBlue,
    _FlagColors.darkGreen,
    _FlagColors.silver,
  ];

  @override
  Widget build(BuildContext context) {
    final code = countryCode.trim().toUpperCase();
    return Semantics(
      image: true,
      label: AppLocale.isDari ? code : '$code flag',
      child: RepaintBoundary(
        child: Container(
          width: size,
          height: size,
          padding: const EdgeInsets.all(1.5),
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            color: AppColors.surface,
            border: Border.all(color: AppColors.hairline, width: 0.8),
            boxShadow: [
              BoxShadow(
                color: Colors.black.withValues(
                  alpha: AppColors.isLight ? 0.16 : 0.40,
                ),
                blurRadius: 8,
                offset: const Offset(0, 2),
              ),
            ],
          ),
          child: ClipOval(
            child: ColorFiltered(
              colorFilter: const ColorFilter.matrix(_cinematicFilter),
              child: CustomPaint(
                painter: _FlagPainter(code),
                size: Size.square(size),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

const _cinematicFilter = <double>[
  0.6704,
  0.1722,
  0.0174,
  0,
  0,
  0.0512,
  0.7914,
  0.0174,
  0,
  0,
  0.0512,
  0.1722,
  0.6366,
  0,
  0,
  0,
  0,
  0,
  1,
  0,
];

abstract final class _FlagColors {
  static const red = Color(0xFFD52B1E);
  static const blue = Color(0xFF0055A4);
  static const navy = Color(0xFF012169);
  static const white = Color(0xFFFFFFFF);
  static const green = Color(0xFF009B48);
  static const darkGreen = Color(0xFF006B3F);
  static const yellow = Color(0xFFFCD116);
  static const gold = Color(0xFFFFC400);
  static const black = Color(0xFF111111);
  static const orange = Color(0xFFFF8200);
  static const maroon = Color(0xFF9E1B32);
  static const lightBlue = Color(0xFF74ACDF);
  static const silver = Color(0xFFD8D8D8);
}

class _FlagPainter extends CustomPainter {
  _FlagPainter(this.code);

  final String code;

  @override
  void paint(Canvas canvas, Size size) {
    final rect = Offset.zero & size;
    if (!CountryFlagBadge.supportedCountryCodes.contains(code)) {
      _fallback(canvas, rect);
      _glass(canvas, rect);
      return;
    }
    switch (code) {
      case 'US':
        _unitedStates(canvas, rect);
      case 'GB':
        _unionJack(canvas, rect);
      case 'AU':
      case 'NZ':
        _southernCross(canvas, rect, code == 'NZ');
      case 'CA':
        _canada(canvas, rect);
      case 'BR':
        _brazil(canvas, rect);
      case 'AR':
        _argentina(canvas, rect);
      case 'MX':
        _vertical(canvas, rect, const [
          _FlagColors.green,
          _FlagColors.white,
          _FlagColors.red,
        ]);
        _circle(
          canvas,
          rect.center,
          rect.shortestSide * 0.12,
          _FlagColors.gold.withValues(alpha: 0.9),
        );
      case 'CH':
        _switzerland(canvas, rect);
      case 'DK':
        _nordic(canvas, rect, _FlagColors.red, _FlagColors.white, null);
      case 'NO':
        _nordic(
          canvas,
          rect,
          _FlagColors.red,
          _FlagColors.white,
          _FlagColors.navy,
        );
      case 'SE':
        _nordic(canvas, rect, _FlagColors.blue, _FlagColors.yellow, null);
      case 'FI':
        _nordic(canvas, rect, _FlagColors.white, _FlagColors.blue, null);
      case 'IS':
        _nordic(
          canvas,
          rect,
          _FlagColors.blue,
          _FlagColors.white,
          _FlagColors.red,
        );
      case 'FR':
        _vertical(canvas, rect, const [
          _FlagColors.blue,
          _FlagColors.white,
          _FlagColors.red,
        ]);
      case 'IT':
        _vertical(canvas, rect, const [
          _FlagColors.green,
          _FlagColors.white,
          _FlagColors.red,
        ]);
      case 'IE':
        _vertical(canvas, rect, const [
          _FlagColors.green,
          _FlagColors.white,
          _FlagColors.orange,
        ]);
      case 'BE':
        _vertical(canvas, rect, const [
          _FlagColors.black,
          _FlagColors.yellow,
          _FlagColors.red,
        ]);
      case 'NG':
        _vertical(canvas, rect, const [
          _FlagColors.green,
          _FlagColors.white,
          _FlagColors.green,
        ]);
      case 'RO':
      case 'MD':
        _vertical(canvas, rect, const [
          _FlagColors.blue,
          _FlagColors.yellow,
          _FlagColors.red,
        ]);
      case 'DE':
        _horizontal(canvas, rect, const [
          _FlagColors.black,
          _FlagColors.red,
          _FlagColors.gold,
        ]);
      case 'EE':
        _horizontal(canvas, rect, const [
          _FlagColors.blue,
          _FlagColors.black,
          _FlagColors.white,
        ]);
      case 'NL':
        _horizontal(canvas, rect, const [
          _FlagColors.red,
          _FlagColors.white,
          _FlagColors.blue,
        ]);
      case 'AT':
        _horizontal(canvas, rect, const [
          _FlagColors.red,
          _FlagColors.white,
          _FlagColors.red,
        ]);
      case 'PL':
        _horizontal(canvas, rect, const [_FlagColors.white, _FlagColors.red]);
      case 'UA':
        _horizontal(canvas, rect, const [_FlagColors.blue, _FlagColors.yellow]);
      case 'RU':
        _horizontal(canvas, rect, const [
          _FlagColors.white,
          _FlagColors.blue,
          _FlagColors.red,
        ]);
      case 'BG':
        _horizontal(canvas, rect, const [
          _FlagColors.white,
          _FlagColors.green,
          _FlagColors.red,
        ]);
      case 'LT':
        _horizontal(canvas, rect, const [
          _FlagColors.yellow,
          _FlagColors.green,
          _FlagColors.red,
        ]);
      case 'LV':
        _horizontal(
          canvas,
          rect,
          const [_FlagColors.maroon, _FlagColors.white, _FlagColors.maroon],
          weights: const [2, 1, 2],
        );
      case 'TH':
        _horizontal(
          canvas,
          rect,
          const [
            _FlagColors.red,
            _FlagColors.white,
            _FlagColors.blue,
            _FlagColors.white,
            _FlagColors.red,
          ],
          weights: const [1, 1, 2, 1, 1],
        );
      case 'ES':
        _horizontal(
          canvas,
          rect,
          const [_FlagColors.red, _FlagColors.yellow, _FlagColors.red],
          weights: const [1, 2, 1],
        );
      case 'PT':
        _portugal(canvas, rect);
      case 'CZ':
        _czechia(canvas, rect);
      case 'TR':
        _turkey(canvas, rect);
      case 'JP':
        _japan(canvas, rect);
      case 'KR':
        _korea(canvas, rect);
      case 'SG':
        _singapore(canvas, rect);
      case 'HK':
        _hongKong(canvas, rect);
      case 'TW':
        _taiwan(canvas, rect);
      case 'VN':
        _vietnam(canvas, rect);
      case 'IN':
        _india(canvas, rect);
      case 'AE':
        _emirates(canvas, rect);
      case 'IL':
        _israel(canvas, rect);
      case 'ZA':
        _southAfrica(canvas, rect);
      case 'KZ':
        _kazakhstan(canvas, rect);
      case 'AL':
        _albania(canvas, rect);
      case 'BY':
        _belarus(canvas, rect);
      case 'HR':
        _horizontal(canvas, rect, const [
          _FlagColors.red,
          _FlagColors.white,
          _FlagColors.blue,
        ]);
        final hrShield = Rect.fromCenter(
          center: rect.center,
          width: rect.shortestSide * 0.2,
          height: rect.shortestSide * 0.22,
        );
        canvas.drawRect(hrShield, Paint()..color = _FlagColors.red);
        for (var row = 0; row < 4; row++) {
          for (var col = 0; col < 4; col++) {
            if ((row + col).isEven) {
              final cw = hrShield.width / 4;
              canvas.drawRect(
                Rect.fromLTWH(
                  hrShield.left + col * cw,
                  hrShield.top + row * cw,
                  cw + 0.2,
                  cw + 0.2,
                ),
                Paint()..color = _FlagColors.white,
              );
            }
          }
        }
      case 'KH':
        _horizontal(
          canvas,
          rect,
          const [_FlagColors.blue, _FlagColors.red, _FlagColors.blue],
          weights: const [1, 2, 1],
        );
        final khC = rect.center;
        final khW = rect.shortestSide * 0.34;
        canvas.drawRect(
          Rect.fromCenter(
            center: Offset(khC.dx, khC.dy + khW * 0.22),
            width: khW,
            height: khW * 0.16,
          ),
          Paint()..color = _FlagColors.white,
        );
        for (final dx in [-0.3, 0.0, 0.3]) {
          canvas.drawRect(
            Rect.fromCenter(
              center: Offset(
                khC.dx + khW * dx,
                khC.dy - khW * (dx == 0 ? 0.02 : -0.05),
              ),
              width: khW * 0.16,
              height: khW * (dx == 0 ? 0.52 : 0.4),
            ),
            Paint()..color = _FlagColors.white,
          );
        }
      case 'LK':
        canvas.drawRect(rect, Paint()..color = _FlagColors.green);
        canvas.drawRect(
          Rect.fromLTWH(
            rect.left + rect.width * 0.12,
            rect.top,
            rect.width * 0.12,
            rect.height,
          ),
          Paint()..color = _FlagColors.orange,
        );
        final lkField = Rect.fromLTWH(
          rect.left + rect.width * 0.27,
          rect.top + rect.height * 0.08,
          rect.width * 0.67,
          rect.height * 0.84,
        );
        canvas.drawRect(lkField, Paint()..color = _FlagColors.maroon);
        _star(
          canvas,
          lkField.center,
          lkField.shortestSide * 0.26,
          _FlagColors.gold,
          4,
        );
      case 'LU':
        _horizontal(canvas, rect, const [
          _FlagColors.red,
          _FlagColors.white,
          _FlagColors.lightBlue,
        ]);
      case 'MY':
        for (var i = 0; i < 14; i++) {
          final sh = rect.height / 14;
          canvas.drawRect(
            Rect.fromLTWH(rect.left, rect.top + i * sh, rect.width, sh + 0.3),
            Paint()..color = i.isEven ? _FlagColors.red : _FlagColors.white,
          );
        }
        final myCanton = Rect.fromLTWH(
          rect.left,
          rect.top,
          rect.width * 0.52,
          rect.height * 8 / 14,
        );
        canvas.drawRect(myCanton, Paint()..color = _FlagColors.navy);
        final myMc = Offset(
          myCanton.left + myCanton.width * 0.3,
          myCanton.center.dy,
        );
        _circle(canvas, myMc, myCanton.height * 0.3, _FlagColors.yellow);
        _circle(
          canvas,
          Offset(myMc.dx + myCanton.height * 0.12, myMc.dy),
          myCanton.height * 0.25,
          _FlagColors.navy,
        );
        _star(
          canvas,
          Offset(myCanton.left + myCanton.width * 0.7, myCanton.center.dy),
          myCanton.height * 0.2,
          _FlagColors.yellow,
          14,
        );
      case 'PH':
        _horizontal(canvas, rect, const [_FlagColors.blue, _FlagColors.red]);
        final phTri = Path()
          ..moveTo(rect.left, rect.top)
          ..lineTo(rect.left + rect.width * 0.42, rect.center.dy)
          ..lineTo(rect.left, rect.bottom)
          ..close();
        canvas.drawPath(phTri, Paint()..color = _FlagColors.white);
        _star(
          canvas,
          Offset(rect.left + rect.width * 0.12, rect.center.dy),
          rect.shortestSide * 0.1,
          _FlagColors.gold,
          8,
        );
      case 'RS':
        _horizontal(canvas, rect, const [
          _FlagColors.red,
          _FlagColors.blue,
          _FlagColors.white,
        ]);
        final rsC = Offset(
          rect.left + rect.width * 0.36,
          rect.center.dy + rect.height * 0.05,
        );
        final rsShield = Rect.fromCenter(
          center: rsC,
          width: rect.shortestSide * 0.2,
          height: rect.shortestSide * 0.24,
        );
        canvas.drawRect(rsShield, Paint()..color = _FlagColors.red);
        final rsCrossW = rsShield.width * 0.22;
        canvas.drawRect(
          Rect.fromCenter(
            center: rsShield.center,
            width: rsCrossW,
            height: rsShield.height * 0.8,
          ),
          Paint()..color = _FlagColors.white,
        );
        canvas.drawRect(
          Rect.fromCenter(
            center: rsShield.center,
            width: rsShield.width * 0.8,
            height: rsCrossW,
          ),
          Paint()..color = _FlagColors.white,
        );
      case 'SK':
        _horizontal(canvas, rect, const [
          _FlagColors.white,
          _FlagColors.blue,
          _FlagColors.red,
        ]);
        final skShield = Path()
          ..moveTo(rect.left + rect.width * 0.2, rect.top + rect.height * 0.2)
          ..lineTo(rect.left + rect.width * 0.38, rect.top + rect.height * 0.2)
          ..lineTo(rect.left + rect.width * 0.38, rect.top + rect.height * 0.62)
          ..lineTo(rect.left + rect.width * 0.29, rect.top + rect.height * 0.78)
          ..lineTo(rect.left + rect.width * 0.2, rect.top + rect.height * 0.62)
          ..close();
        canvas.drawPath(skShield, Paint()..color = _FlagColors.red);
        final skMid = Offset(
          rect.left + rect.width * 0.29,
          rect.top + rect.height * 0.42,
        );
        canvas.drawRect(
          Rect.fromCenter(
            center: skMid,
            width: rect.shortestSide * 0.03,
            height: rect.shortestSide * 0.24,
          ),
          Paint()..color = _FlagColors.white,
        );
        canvas.drawRect(
          Rect.fromCenter(
            center: skMid,
            width: rect.shortestSide * 0.13,
            height: rect.shortestSide * 0.03,
          ),
          Paint()..color = _FlagColors.white,
        );
      case 'TJ':
        _horizontal(
          canvas,
          rect,
          const [_FlagColors.red, _FlagColors.white, _FlagColors.darkGreen],
          weights: const [1, 2, 1],
        );
        final tjC = rect.center;
        canvas.drawRect(
          Rect.fromCenter(
            center: Offset(tjC.dx, tjC.dy + rect.shortestSide * 0.05),
            width: rect.shortestSide * 0.28,
            height: rect.shortestSide * 0.08,
          ),
          Paint()..color = _FlagColors.gold,
        );
        for (var i = -2; i <= 2; i++) {
          _star(
            canvas,
            Offset(
              tjC.dx + i * rect.shortestSide * 0.06,
              tjC.dy - rect.shortestSide * 0.05,
            ),
            rect.shortestSide * 0.02,
            _FlagColors.gold,
            5,
          );
        }
      case 'TM':
        canvas.drawRect(rect, Paint()..color = _FlagColors.darkGreen);
        canvas.drawRect(
          Rect.fromLTWH(rect.left, rect.top, rect.width * 0.24, rect.height),
          Paint()..color = _FlagColors.maroon,
        );
        for (var i = 0; i < 3; i++) {
          final gy = rect.top + rect.height * (0.2 + i * 0.3);
          canvas.drawRect(
            Rect.fromCenter(
              center: Offset(rect.left + rect.width * 0.12, gy),
              width: rect.shortestSide * 0.08,
              height: rect.shortestSide * 0.08,
            ),
            Paint()..color = _FlagColors.gold,
          );
        }
        final tmMc = Offset(rect.left + rect.width * 0.56, rect.center.dy);
        _circle(canvas, tmMc, rect.shortestSide * 0.18, _FlagColors.white);
        _circle(
          canvas,
          Offset(tmMc.dx + rect.shortestSide * 0.07, tmMc.dy),
          rect.shortestSide * 0.15,
          _FlagColors.darkGreen,
        );
        for (var i = 0; i < 5; i++) {
          _star(
            canvas,
            Offset(
              tmMc.dx + rect.shortestSide * (0.08 + (i % 3) * 0.05),
              tmMc.dy + rect.shortestSide * (-0.12 + i * 0.06),
            ),
            rect.shortestSide * 0.02,
            _FlagColors.white,
            5,
          );
        }
      default:
        _fallback(canvas, rect);
    }
    _glass(canvas, rect);
  }

  void _horizontal(
    Canvas canvas,
    Rect rect,
    List<Color> colors, {
    List<int>? weights,
  }) {
    final totals = weights ?? List<int>.filled(colors.length, 1);
    final total = totals.fold<int>(0, (sum, value) => sum + value);
    var top = rect.top;
    for (var index = 0; index < colors.length; index++) {
      final height = rect.height * totals[index] / total;
      canvas.drawRect(
        Rect.fromLTWH(rect.left, top, rect.width, height + 0.5),
        Paint()..color = colors[index],
      );
      top += height;
    }
  }

  void _vertical(Canvas canvas, Rect rect, List<Color> colors) {
    final width = rect.width / colors.length;
    for (var index = 0; index < colors.length; index++) {
      canvas.drawRect(
        Rect.fromLTWH(
          rect.left + width * index,
          rect.top,
          width + 0.5,
          rect.height,
        ),
        Paint()..color = colors[index],
      );
    }
  }

  void _circle(Canvas canvas, Offset center, double radius, Color color) {
    canvas.drawCircle(center, radius, Paint()..color = color);
  }

  void _cross(
    Canvas canvas,
    Rect rect,
    Color color, {
    double thickness = 0.2,
    double? verticalOffset,
  }) {
    final bar = rect.shortestSide * thickness;
    final centerX = verticalOffset ?? rect.center.dx;
    canvas.drawRect(
      Rect.fromCenter(
        center: Offset(centerX, rect.center.dy),
        width: bar,
        height: rect.height,
      ),
      Paint()..color = color,
    );
    canvas.drawRect(
      Rect.fromCenter(center: rect.center, width: rect.width, height: bar),
      Paint()..color = color,
    );
  }

  void _nordic(
    Canvas canvas,
    Rect rect,
    Color background,
    Color cross,
    Color? inner,
  ) {
    canvas.drawRect(rect, Paint()..color = background);
    final centerX = rect.left + rect.width * 0.36;
    final crossWidth = rect.shortestSide * 0.2;
    canvas.drawRect(
      Rect.fromCenter(
        center: Offset(centerX, rect.center.dy),
        width: crossWidth,
        height: rect.height,
      ),
      Paint()..color = cross,
    );
    canvas.drawRect(
      Rect.fromCenter(
        center: rect.center,
        width: rect.width,
        height: crossWidth,
      ),
      Paint()..color = cross,
    );
    if (inner != null) {
      final innerWidth = crossWidth * 0.5;
      canvas.drawRect(
        Rect.fromCenter(
          center: Offset(centerX, rect.center.dy),
          width: innerWidth,
          height: rect.height,
        ),
        Paint()..color = inner,
      );
      canvas.drawRect(
        Rect.fromCenter(
          center: rect.center,
          width: rect.width,
          height: innerWidth,
        ),
        Paint()..color = inner,
      );
    }
  }

  void _switzerland(Canvas canvas, Rect rect) {
    canvas.drawRect(rect, Paint()..color = _FlagColors.red);
    _cross(canvas, rect, _FlagColors.white, thickness: 0.2);
  }

  void _unionJack(Canvas canvas, Rect rect) {
    canvas.drawRect(rect, Paint()..color = _FlagColors.navy);
    final diagonal = Paint()
      ..color = _FlagColors.white
      ..strokeWidth = rect.shortestSide * 0.22
      ..style = PaintingStyle.stroke;
    final redDiagonal = Paint()
      ..color = _FlagColors.red
      ..strokeWidth = rect.shortestSide * 0.10
      ..style = PaintingStyle.stroke;
    canvas.drawLine(rect.topLeft, rect.bottomRight, diagonal);
    canvas.drawLine(rect.topRight, rect.bottomLeft, diagonal);
    canvas.drawLine(rect.topLeft, rect.bottomRight, redDiagonal);
    canvas.drawLine(rect.topRight, rect.bottomLeft, redDiagonal);
    _cross(canvas, rect, _FlagColors.white, thickness: 0.3);
    _cross(canvas, rect, _FlagColors.red, thickness: 0.16);
  }

  void _unitedStates(Canvas canvas, Rect rect) {
    for (var stripe = 0; stripe < 13; stripe++) {
      canvas.drawRect(
        Rect.fromLTWH(
          rect.left,
          rect.top + rect.height * stripe / 13,
          rect.width,
          rect.height / 13 + 0.5,
        ),
        Paint()..color = stripe.isEven ? _FlagColors.red : _FlagColors.white,
      );
    }
    final canton = Rect.fromLTWH(
      rect.left,
      rect.top,
      rect.width * 0.42,
      rect.height * 7 / 13,
    );
    canvas.drawRect(canton, Paint()..color = _FlagColors.navy);
    final star = Paint()..color = _FlagColors.white;
    for (var row = 0; row < 4; row++) {
      for (var column = 0; column < 5; column++) {
        canvas.drawCircle(
          Offset(
            canton.left + canton.width * (0.12 + column * 0.19),
            canton.top + canton.height * (0.16 + row * 0.23),
          ),
          rect.shortestSide * 0.018,
          star,
        );
      }
    }
  }

  void _southernCross(Canvas canvas, Rect rect, bool newZealand) {
    canvas.drawRect(rect, Paint()..color = _FlagColors.navy);
    final canton = Rect.fromLTWH(
      rect.left,
      rect.top,
      rect.width * 0.48,
      rect.height * 0.48,
    );
    canvas.save();
    canvas.clipRect(canton);
    _unionJack(canvas, canton);
    canvas.restore();
    final paint = Paint()..color = _FlagColors.white;
    final points = [
      Offset(rect.left + rect.width * 0.62, rect.top + rect.height * 0.32),
      Offset(rect.left + rect.width * 0.78, rect.top + rect.height * 0.46),
      Offset(rect.left + rect.width * 0.62, rect.top + rect.height * 0.70),
      Offset(rect.left + rect.width * 0.50, rect.top + rect.height * 0.52),
    ];
    for (final point in points) {
      _star(canvas, point, rect.shortestSide * 0.065, paint.color, 5);
    }
    if (newZealand) {
      _star(
        canvas,
        Offset(rect.left + rect.width * 0.56, rect.top + rect.height * 0.42),
        rect.shortestSide * 0.09,
        _FlagColors.red,
        5,
      );
    }
  }

  void _canada(Canvas canvas, Rect rect) {
    _vertical(canvas, rect, const [
      _FlagColors.red,
      _FlagColors.white,
      _FlagColors.red,
    ]);
    final path = Path()
      ..moveTo(rect.center.dx, rect.top + rect.height * 0.28)
      ..lineTo(
        rect.center.dx + rect.width * 0.09,
        rect.top + rect.height * 0.44,
      )
      ..lineTo(
        rect.center.dx + rect.width * 0.04,
        rect.top + rect.height * 0.44,
      )
      ..lineTo(
        rect.center.dx + rect.width * 0.12,
        rect.top + rect.height * 0.62,
      )
      ..lineTo(
        rect.center.dx + rect.width * 0.03,
        rect.top + rect.height * 0.60,
      )
      ..lineTo(rect.center.dx, rect.top + rect.height * 0.76)
      ..lineTo(
        rect.center.dx - rect.width * 0.03,
        rect.top + rect.height * 0.60,
      )
      ..lineTo(
        rect.center.dx - rect.width * 0.12,
        rect.top + rect.height * 0.62,
      )
      ..lineTo(
        rect.center.dx - rect.width * 0.04,
        rect.top + rect.height * 0.44,
      )
      ..lineTo(
        rect.center.dx - rect.width * 0.09,
        rect.top + rect.height * 0.44,
      )
      ..close();
    canvas.drawPath(path, Paint()..color = _FlagColors.red);
  }

  void _brazil(Canvas canvas, Rect rect) {
    canvas.drawRect(rect, Paint()..color = _FlagColors.green);
    final diamond = Path()
      ..moveTo(rect.center.dx, rect.top + rect.height * 0.20)
      ..lineTo(rect.right - rect.width * 0.12, rect.center.dy)
      ..lineTo(rect.center.dx, rect.bottom - rect.height * 0.20)
      ..lineTo(rect.left + rect.width * 0.12, rect.center.dy)
      ..close();
    canvas.drawPath(diamond, Paint()..color = _FlagColors.yellow);
    _circle(canvas, rect.center, rect.shortestSide * 0.19, _FlagColors.blue);
    final band = Paint()
      ..color = _FlagColors.white
      ..strokeWidth = rect.shortestSide * 0.06
      ..style = PaintingStyle.stroke;
    canvas.drawArc(
      Rect.fromCircle(center: rect.center, radius: rect.shortestSide * 0.18),
      math.pi * 1.1,
      math.pi * 0.8,
      false,
      band,
    );
  }

  void _argentina(Canvas canvas, Rect rect) {
    _horizontal(canvas, rect, const [
      _FlagColors.lightBlue,
      _FlagColors.white,
      _FlagColors.lightBlue,
    ]);
    _circle(canvas, rect.center, rect.shortestSide * 0.10, _FlagColors.gold);
  }

  void _portugal(Canvas canvas, Rect rect) {
    canvas.drawRect(rect, Paint()..color = _FlagColors.red);
    canvas.drawRect(
      Rect.fromLTWH(rect.left, rect.top, rect.width * 0.4, rect.height),
      Paint()..color = _FlagColors.green,
    );
    _circle(
      canvas,
      Offset(rect.left + rect.width * 0.4, rect.center.dy),
      rect.shortestSide * 0.17,
      _FlagColors.yellow,
    );
  }

  void _czechia(Canvas canvas, Rect rect) {
    _horizontal(canvas, rect, const [_FlagColors.white, _FlagColors.red]);
    final triangle = Path()
      ..moveTo(rect.left, rect.top)
      ..lineTo(rect.left + rect.width * 0.5, rect.center.dy)
      ..lineTo(rect.left, rect.bottom)
      ..close();
    canvas.drawPath(triangle, Paint()..color = _FlagColors.navy);
  }

  void _turkey(Canvas canvas, Rect rect) {
    canvas.drawRect(rect, Paint()..color = _FlagColors.red);
    _circle(
      canvas,
      Offset(rect.left + rect.width * 0.42, rect.center.dy),
      rect.shortestSide * 0.21,
      _FlagColors.white,
    );
    _circle(
      canvas,
      Offset(rect.left + rect.width * 0.48, rect.center.dy),
      rect.shortestSide * 0.17,
      _FlagColors.red,
    );
    _star(
      canvas,
      Offset(rect.left + rect.width * 0.62, rect.center.dy),
      rect.shortestSide * 0.11,
      _FlagColors.white,
      5,
    );
  }

  void _japan(Canvas canvas, Rect rect) {
    canvas.drawRect(rect, Paint()..color = _FlagColors.white);
    _circle(canvas, rect.center, rect.shortestSide * 0.28, _FlagColors.red);
  }

  void _korea(Canvas canvas, Rect rect) {
    canvas.drawRect(rect, Paint()..color = _FlagColors.white);
    final radius = rect.shortestSide * 0.22;
    canvas.drawArc(
      Rect.fromCircle(center: rect.center, radius: radius),
      math.pi,
      math.pi,
      true,
      Paint()..color = _FlagColors.red,
    );
    canvas.drawArc(
      Rect.fromCircle(center: rect.center, radius: radius),
      0,
      math.pi,
      true,
      Paint()..color = _FlagColors.blue,
    );
    final bar = Paint()
      ..color = _FlagColors.black
      ..strokeWidth = rect.shortestSide * 0.035
      ..strokeCap = StrokeCap.round;
    for (final offset in const [-0.28, -0.18, 0.18, 0.28]) {
      final center = Offset(
        rect.center.dx + rect.width * offset,
        rect.center.dy,
      );
      canvas.drawLine(center.translate(-5, -8), center.translate(5, 8), bar);
      canvas.drawLine(center.translate(-2, -10), center.translate(8, 6), bar);
    }
  }

  void _singapore(Canvas canvas, Rect rect) {
    _horizontal(canvas, rect, const [_FlagColors.red, _FlagColors.white]);
    _circle(
      canvas,
      Offset(rect.left + rect.width * 0.34, rect.top + rect.height * 0.27),
      rect.shortestSide * 0.16,
      _FlagColors.white,
    );
    _circle(
      canvas,
      Offset(rect.left + rect.width * 0.40, rect.top + rect.height * 0.27),
      rect.shortestSide * 0.14,
      _FlagColors.red,
    );
    for (var index = 0; index < 5; index++) {
      final angle = -math.pi / 2 + index * math.pi * 2 / 5;
      _star(
        canvas,
        Offset(
          rect.left +
              rect.width * 0.50 +
              math.cos(angle) * rect.shortestSide * 0.14,
          rect.top +
              rect.height * 0.27 +
              math.sin(angle) * rect.shortestSide * 0.14,
        ),
        rect.shortestSide * 0.045,
        _FlagColors.white,
        5,
      );
    }
  }

  void _hongKong(Canvas canvas, Rect rect) {
    canvas.drawRect(rect, Paint()..color = _FlagColors.red);
    final center = rect.center;
    final petal = Paint()..color = _FlagColors.white;
    for (var index = 0; index < 5; index++) {
      final angle = -math.pi / 2 + index * math.pi * 2 / 5;
      _circle(
        canvas,
        Offset(
          center.dx + math.cos(angle) * rect.shortestSide * 0.12,
          center.dy + math.sin(angle) * rect.shortestSide * 0.12,
        ),
        rect.shortestSide * 0.09,
        petal.color,
      );
    }
    _circle(canvas, center, rect.shortestSide * 0.04, _FlagColors.red);
  }

  void _taiwan(Canvas canvas, Rect rect) {
    canvas.drawRect(rect, Paint()..color = _FlagColors.red);
    final canton = Rect.fromLTWH(
      rect.left,
      rect.top,
      rect.width * 0.55,
      rect.height * 0.55,
    );
    canvas.drawRect(canton, Paint()..color = _FlagColors.navy);
    final sun = Paint()..color = _FlagColors.white;
    _circle(canvas, canton.center, canton.shortestSide * 0.18, sun.color);
    for (var index = 0; index < 12; index++) {
      final angle = index * math.pi / 6;
      final start = Offset(
        canton.center.dx + math.cos(angle) * canton.shortestSide * 0.22,
        canton.center.dy + math.sin(angle) * canton.shortestSide * 0.22,
      );
      final end = Offset(
        canton.center.dx + math.cos(angle) * canton.shortestSide * 0.34,
        canton.center.dy + math.sin(angle) * canton.shortestSide * 0.34,
      );
      canvas.drawLine(
        start,
        end,
        Paint()
          ..color = _FlagColors.white
          ..strokeWidth = canton.shortestSide * 0.035,
      );
    }
  }

  void _vietnam(Canvas canvas, Rect rect) {
    canvas.drawRect(rect, Paint()..color = _FlagColors.red);
    _star(canvas, rect.center, rect.shortestSide * 0.24, _FlagColors.yellow, 5);
  }

  void _india(Canvas canvas, Rect rect) {
    _horizontal(canvas, rect, const [
      Color(0xFFFF9933),
      _FlagColors.white,
      Color(0xFF138808),
    ]);
    _circle(canvas, rect.center, rect.shortestSide * 0.13, _FlagColors.navy);
    _circle(canvas, rect.center, rect.shortestSide * 0.10, _FlagColors.white);
    final spoke = Paint()
      ..color = _FlagColors.navy
      ..strokeWidth = rect.shortestSide * 0.012;
    for (var index = 0; index < 12; index++) {
      final angle = index * math.pi / 6;
      canvas.drawLine(
        rect.center,
        Offset(
          rect.center.dx + math.cos(angle) * rect.shortestSide * 0.10,
          rect.center.dy + math.sin(angle) * rect.shortestSide * 0.10,
        ),
        spoke,
      );
    }
  }

  void _emirates(Canvas canvas, Rect rect) {
    _horizontal(canvas, rect, const [
      _FlagColors.green,
      _FlagColors.white,
      _FlagColors.black,
    ]);
    canvas.drawRect(
      Rect.fromLTWH(rect.left, rect.top, rect.width * 0.26, rect.height),
      Paint()..color = _FlagColors.red,
    );
  }

  void _israel(Canvas canvas, Rect rect) {
    canvas.drawRect(rect, Paint()..color = _FlagColors.white);
    final stripe = Paint()..color = _FlagColors.blue;
    canvas.drawRect(
      Rect.fromLTWH(
        rect.left,
        rect.top + rect.height * 0.12,
        rect.width,
        rect.height * 0.14,
      ),
      stripe,
    );
    canvas.drawRect(
      Rect.fromLTWH(
        rect.left,
        rect.bottom - rect.height * 0.26,
        rect.width,
        rect.height * 0.14,
      ),
      stripe,
    );
    final trianglePaint = Paint()
      ..color = _FlagColors.blue
      ..style = PaintingStyle.stroke
      ..strokeWidth = rect.shortestSide * 0.035;
    final top = Path()
      ..moveTo(rect.center.dx, rect.center.dy - rect.shortestSide * 0.17)
      ..lineTo(
        rect.center.dx + rect.shortestSide * 0.15,
        rect.center.dy + rect.shortestSide * 0.10,
      )
      ..lineTo(
        rect.center.dx - rect.shortestSide * 0.15,
        rect.center.dy + rect.shortestSide * 0.10,
      )
      ..close();
    final bottom = Path()
      ..moveTo(rect.center.dx, rect.center.dy + rect.shortestSide * 0.17)
      ..lineTo(
        rect.center.dx + rect.shortestSide * 0.15,
        rect.center.dy - rect.shortestSide * 0.10,
      )
      ..lineTo(
        rect.center.dx - rect.shortestSide * 0.15,
        rect.center.dy - rect.shortestSide * 0.10,
      )
      ..close();
    canvas.drawPath(top, trianglePaint);
    canvas.drawPath(bottom, trianglePaint);
  }

  void _southAfrica(Canvas canvas, Rect rect) {
    canvas.drawRect(rect, Paint()..color = _FlagColors.red);
    canvas.drawRect(
      Rect.fromLTWH(
        rect.left,
        rect.top + rect.height * 0.33,
        rect.width,
        rect.height * 0.34,
      ),
      Paint()..color = _FlagColors.white,
    );
    canvas.drawRect(
      Rect.fromLTWH(
        rect.left,
        rect.top + rect.height * 0.39,
        rect.width,
        rect.height * 0.22,
      ),
      Paint()..color = _FlagColors.green,
    );
    canvas.drawRect(
      Rect.fromLTWH(rect.left, rect.top, rect.width, rect.height * 0.30),
      Paint()..color = _FlagColors.red,
    );
    canvas.drawRect(
      Rect.fromLTWH(
        rect.left,
        rect.bottom - rect.height * 0.30,
        rect.width,
        rect.height * 0.30,
      ),
      Paint()..color = _FlagColors.blue,
    );
    final triangle = Path()
      ..moveTo(rect.left, rect.top)
      ..lineTo(rect.left + rect.width * 0.35, rect.center.dy)
      ..lineTo(rect.left, rect.bottom)
      ..close();
    canvas.drawPath(triangle, Paint()..color = _FlagColors.black);
  }

  void _kazakhstan(Canvas canvas, Rect rect) {
    canvas.drawRect(rect, Paint()..color = const Color(0xFF00AFCA));
    _circle(
      canvas,
      Offset(rect.center.dx, rect.top + rect.height * 0.36),
      rect.shortestSide * 0.12,
      _FlagColors.gold,
    );
    final wings = Path()
      ..moveTo(rect.left + rect.width * 0.28, rect.top + rect.height * 0.58)
      ..quadraticBezierTo(
        rect.center.dx,
        rect.top + rect.height * 0.40,
        rect.right - rect.width * 0.28,
        rect.top + rect.height * 0.58,
      )
      ..quadraticBezierTo(
        rect.center.dx,
        rect.top + rect.height * 0.52,
        rect.left + rect.width * 0.28,
        rect.top + rect.height * 0.58,
      )
      ..close();
    canvas.drawPath(wings, Paint()..color = _FlagColors.gold);
  }

  void _albania(Canvas canvas, Rect rect) {
    canvas.drawRect(rect, Paint()..color = _FlagColors.red);
    final eagle = Paint()
      ..color = _FlagColors.black
      ..style = PaintingStyle.stroke
      ..strokeWidth = rect.shortestSide * 0.055
      ..strokeJoin = StrokeJoin.round;
    final path = Path()
      ..moveTo(rect.center.dx, rect.top + rect.height * 0.32)
      ..lineTo(
        rect.center.dx + rect.width * 0.16,
        rect.top + rect.height * 0.50,
      )
      ..lineTo(
        rect.center.dx + rect.width * 0.05,
        rect.top + rect.height * 0.48,
      )
      ..lineTo(
        rect.center.dx + rect.width * 0.09,
        rect.top + rect.height * 0.68,
      )
      ..lineTo(rect.center.dx, rect.top + rect.height * 0.58)
      ..lineTo(
        rect.center.dx - rect.width * 0.09,
        rect.top + rect.height * 0.68,
      )
      ..lineTo(
        rect.center.dx - rect.width * 0.05,
        rect.top + rect.height * 0.48,
      )
      ..lineTo(
        rect.center.dx - rect.width * 0.16,
        rect.top + rect.height * 0.50,
      )
      ..close();
    canvas.drawPath(path, eagle);
  }

  void _belarus(Canvas canvas, Rect rect) {
    canvas.drawRect(rect, Paint()..color = _FlagColors.green);
    canvas.drawRect(
      Rect.fromLTWH(rect.left, rect.top, rect.width, rect.height * 0.32),
      Paint()..color = _FlagColors.red,
    );
    final ornament = Paint()
      ..color = _FlagColors.white
      ..strokeWidth = rect.shortestSide * 0.025;
    for (var index = 0; index < 4; index++) {
      final x = rect.left + rect.width * (0.08 + index * 0.12);
      canvas.drawLine(Offset(x, rect.top), Offset(x, rect.bottom), ornament);
    }
  }

  void _star(
    Canvas canvas,
    Offset center,
    double radius,
    Color color,
    int points,
  ) {
    final path = Path();
    for (var index = 0; index < points * 2; index++) {
      final r = index.isEven ? radius : radius * 0.42;
      final angle = -math.pi / 2 + index * math.pi / points;
      final point = Offset(
        center.dx + math.cos(angle) * r,
        center.dy + math.sin(angle) * r,
      );
      if (index == 0) {
        path.moveTo(point.dx, point.dy);
      } else {
        path.lineTo(point.dx, point.dy);
      }
    }
    path.close();
    canvas.drawPath(path, Paint()..color = color);
  }

  void _glass(Canvas canvas, Rect rect) {
    final sheen = Rect.fromLTWH(0, 0, rect.width, rect.height * 0.46);
    canvas.drawRect(
      sheen,
      Paint()
        ..shader = const LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: [Color(0x24FFFFFF), Color(0x00FFFFFF)],
        ).createShader(sheen),
    );
    canvas.drawRect(
      rect,
      Paint()
        ..shader = const RadialGradient(
          center: Alignment(0.1, -0.2),
          radius: 0.9,
          colors: [Color(0x00FFFFFF), Color(0x26000000)],
          stops: [0.55, 1],
        ).createShader(rect),
    );
  }

  void _fallback(Canvas canvas, Rect rect) {
    final paint = Paint()
      ..shader = LinearGradient(
        begin: Alignment.topLeft,
        end: Alignment.bottomRight,
        colors: [AppColors.surface, AppColors.subtle],
      ).createShader(rect);
    canvas.drawRect(rect, paint);
    final text = TextPainter(
      text: TextSpan(
        text: code.isEmpty ? '?' : code,
        style: TextStyle(
          fontFamily: 'JetBrainsMono',
          fontSize: rect.shortestSide * 0.30,
          fontWeight: FontWeight.w600,
          color: AppColors.textSecondary,
          letterSpacing: 0.2,
        ),
      ),
      textDirection: TextDirection.ltr,
      maxLines: 1,
    )..layout(maxWidth: rect.width);
    text.paint(
      canvas,
      Offset(rect.center.dx - text.width / 2, rect.center.dy - text.height / 2),
    );
  }

  @override
  bool shouldRepaint(covariant _FlagPainter oldDelegate) {
    return oldDelegate.code != code;
  }
}
