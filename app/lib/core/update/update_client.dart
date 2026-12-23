import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import '../app_config.dart';
import 'update_models.dart';

class UpdateFetchException implements Exception {
  const UpdateFetchException(this.reason);

  final String reason;

  @override
  String toString() => 'UpdateFetchException($reason)';
}

abstract interface class UpdateHttpClient {
  Future<UpdateFetchOutcome> fetch(String url);
}

class IoUpdateHttpClient implements UpdateHttpClient {
  IoUpdateHttpClient({this.timeout = kUpdateFetchTimeout, bool? allowInsecure})
    : allowInsecure = allowInsecure ?? kUpdateInsecureAllowed;

  final Duration timeout;
  final bool allowInsecure;

  static const int _maxManifestBytes = 131072;
  static const int _maxSignatureBytes = 4096;

  @override
  Future<UpdateFetchOutcome> fetch(String url) async {
    final uri = Uri.tryParse(url.trim());
    if (uri == null || !uri.hasAuthority) {
      throw const UpdateFetchException('invalid_url');
    }
    if (uri.scheme != 'https' && !(allowInsecure && uri.scheme == 'http')) {
      throw const UpdateFetchException('insecure_url');
    }
    final signatureUri = _signatureUri(uri);
    final manifest = await _get(uri, _maxManifestBytes);
    final signature = await _get(signatureUri, _maxSignatureBytes);
    final dateHeader = manifest.dateHeader;
    if (dateHeader == null) {
      throw const UpdateFetchException('missing_date');
    }
    final DateTime serverDate;
    try {
      serverDate = HttpDate.parse(dateHeader).toUtc();
    } catch (_) {
      throw const UpdateFetchException('invalid_date');
    }
    final signatureText =
        (signature.body.isNotEmpty &&
                signature.body.last == 0x0a)
            ? signature.body.sublist(0, signature.body.length - 1)
            : signature.body;
    return UpdateFetchOutcome(
      manifestBytes: manifest.body,
      signatureB64: String.fromCharCodes(signatureText).trim(),
      serverDateUtcMs: serverDate.millisecondsSinceEpoch,
      sourceUrl: uri.toString(),
    );
  }

  Uri _signatureUri(Uri manifest) {
    final segments = List<String>.from(manifest.pathSegments);
    if (segments.isEmpty || segments.last.isEmpty) {
      return manifest.replace(path: '${manifest.path}.sig');
    }
    final last = segments.removeLast();
    final lower = last.toLowerCase();
    segments.add(
      lower.endsWith('.json')
          ? '${last.substring(0, last.length - 5)}.sig'
          : '$last.sig',
    );
    return manifest.replace(pathSegments: segments);
  }

  Future<({List<int> body, String? dateHeader})> _get(Uri uri, int limit) async {
    final client = HttpClient()..connectionTimeout = timeout;
    try {
      final request = await client.getUrl(uri).timeout(timeout);
      request.headers.set(HttpHeaders.cacheControlHeader, 'no-cache');
      request.headers.set(HttpHeaders.pragmaHeader, 'no-cache');
      request.headers.set(
        HttpHeaders.acceptHeader,
        uri.path.endsWith('.sig') ? 'application/octet-stream' : 'application/json',
      );
      final response = await request.close().timeout(timeout);
      final dateHeader = response.headers.value(HttpHeaders.dateHeader);
      if (response.statusCode != HttpStatus.ok) {
        await response.drain<void>().timeout(timeout);
        throw UpdateFetchException('status_${response.statusCode}');
      }
      final builder = BytesBuilder(copy: false);
      await for (final chunk in response.timeout(timeout)) {
        builder.add(chunk);
        if (builder.length > limit) {
          throw const UpdateFetchException('body_too_large');
        }
      }
      return (body: builder.takeBytes(), dateHeader: dateHeader);
    } on UpdateFetchException {
      rethrow;
    } on TimeoutException {
      throw const UpdateFetchException('timeout');
    } catch (_) {
      throw const UpdateFetchException('network');
    } finally {
      client.close(force: true);
    }
  }
}
