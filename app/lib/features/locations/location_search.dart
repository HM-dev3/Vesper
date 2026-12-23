import '../../src/rust/manifest.dart';
import '../../l10n/app_locale.dart';

int bestLatency(LocationBucket location) {
  return location.nodes
      .map((node) => node.ciLatencyMs > 0 ? node.ciLatencyMs : node.latencyMs)
      .fold<int>(1 << 30, (best, value) => value < best ? value : best);
}

List<LocationBucket> rankLocations(
  List<LocationBucket> locations,
  String query,
) {
  final normalized = query.trim().toLowerCase();
  if (normalized.isEmpty) {
    return locations.toList(growable: false)..sort((left, right) {
      final country = left.countryName.compareTo(right.countryName);
      if (country != 0) {
        return country;
      }
      return bestLatency(left).compareTo(bestLatency(right));
    });
  }
  final codeQuery = normalized == 'uk' ? 'gb' : normalized;
  final scored = <(int, LocationBucket)>[];
  for (final location in locations) {
    final country = location.countryName.toLowerCase();
    final city = location.city.toLowerCase();
    final code = location.countryCode.toLowerCase();
    final localCountry = AppLocale.tr(location.countryName).toLowerCase();
    final localCity = AppLocale.tr(location.city).toLowerCase();
    final score = switch (true) {
      _ when code == codeQuery => 0,
      _ when country.startsWith(normalized) ||
          localCountry.startsWith(normalized) =>
        1,
      _ when city.startsWith(normalized) || localCity.startsWith(normalized) =>
        2,
      _ when country.contains(normalized) ||
          localCountry.contains(normalized) =>
        3,
      _ when city.contains(normalized) || localCity.contains(normalized) => 4,
      _ => -1,
    };
    if (score >= 0) {
      scored.add((score, location));
    }
  }
  scored.sort((left, right) {
    final byScore = left.$1.compareTo(right.$1);
    if (byScore != 0) {
      return byScore;
    }
    final byCountry = left.$2.countryName.compareTo(right.$2.countryName);
    if (byCountry != 0) {
      return byCountry;
    }
    return bestLatency(left.$2).compareTo(bestLatency(right.$2));
  });
  return scored.map((entry) => entry.$2).toList(growable: false);
}
