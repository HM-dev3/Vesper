import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

void main() {
  test('no country-named or manual stealth bypass UI strings remain', () {
    const banned = [
      'Stealth · Russia & Iran',
      'DPI Bypass for Russia & Iran',
      'Russia Direct',
      'Iran Direct',
      'Stealth Bypass',
      'Regional Direct Bypass',
      'regionalBypassTitle',
      'stealthRussiaIran',
      'regionalRussia',
      'regionalIran',
      'regionalRuHint',
      'regionalIrHint',
      'stealthModeHint',
    ];
    for (final path in const [
      'lib/features/config/customize_screen.dart',
      'lib/features/config/diagnostics_screen.dart',
      'lib/l10n/app_en.arb',
      'lib/l10n/app_fa.arb',
      'lib/l10n/app_fa_AF.arb',
    ]) {
      final source = File(path).readAsStringSync();
      for (final needle in banned) {
        expect(
          source.contains(needle),
          isFalse,
          reason: '$path still contains $needle',
        );
      }
      expect(source.contains('Russia'), isFalse, reason: '$path mentions Russia');
      expect(source.contains('Iran'), isFalse, reason: '$path mentions Iran');
    }
    final customize = File(
      'lib/features/config/customize_screen.dart',
    ).readAsStringSync();
    expect(customize.contains('Bypass Local Domestic Traffic'), isTrue);
    expect(customize.contains("('off', 'Off')"), isTrue);
    expect(customize.contains("('auto', 'Auto')"), isTrue);
    expect(customize.contains("title: 'Adaptive Fastest'"), isTrue);
    final locale = File('lib/l10n/app_locale.dart').readAsStringSync();
    for (final needle in const [
      'Russia Direct',
      'Iran Direct',
      'Stealth · Russia & Iran',
      'DPI Bypass for Russia & Iran',
      'Stealth Bypass',
      'Regional Direct Bypass',
    ]) {
      expect(
        locale.contains(needle),
        isFalse,
        reason: 'app_locale.dart still contains $needle',
      );
    }
    expect(locale.contains("'Russia': '"), isTrue);
    expect(locale.contains("'Iran': '"), isTrue);
  });
}
