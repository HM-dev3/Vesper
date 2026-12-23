import 'package:flutter_secure_storage/flutter_secure_storage.dart';

import 'update_models.dart';

abstract interface class UpdateStore {
  Future<StoredUpdateState> read();

  Future<void> write(StoredUpdateState state);

  Future<void> update(StoredUpdateState Function(StoredUpdateState) mutate);
}

class SecureUpdateStore implements UpdateStore {
  SecureUpdateStore([FlutterSecureStorage? storage])
    : _storage = storage ?? const FlutterSecureStorage();

  final FlutterSecureStorage _storage;

  static const String _lastNotifiedKey = 'vesper.update.lastNotifiedVersion';
  static const String _notified3dKey = 'vesper.update.notified3dVersion';
  static const String _notified24hKey = 'vesper.update.notified24hVersion';
  static const String _notifiedLockKey = 'vesper.update.notifiedLockVersion';
  static const String _languageKey = 'vesper.update.language';

  @override
  Future<StoredUpdateState> read() async {
    final values = await _storage.readAll();
    return StoredUpdateState(
      lastNotifiedVersion: _string(values[_lastNotifiedKey]),
      notified3dVersion: _string(values[_notified3dKey]),
      notified24hVersion: _string(values[_notified24hKey]),
      notifiedLockVersion: _string(values[_notifiedLockKey]),
      language: _string(values[_languageKey]),
    );
  }

  @override
  Future<void> write(StoredUpdateState state) async {
    await _put(_lastNotifiedKey, state.lastNotifiedVersion);
    await _put(_notified3dKey, state.notified3dVersion);
    await _put(_notified24hKey, state.notified24hVersion);
    await _put(_notifiedLockKey, state.notifiedLockVersion);
    await _put(_languageKey, state.language);
  }

  @override
  Future<void> update(
    StoredUpdateState Function(StoredUpdateState) mutate,
  ) async {
    final current = await read();
    await write(mutate(current));
  }

  Future<void> _put(String key, Object? value) async {
    if (value == null) {
      await _storage.delete(key: key);
    } else {
      await _storage.write(key: key, value: value.toString());
    }
  }

  static String? _string(String? raw) =>
      raw == null || raw.isEmpty ? null : raw;
}
