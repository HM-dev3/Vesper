import 'package:flutter_secure_storage/flutter_secure_storage.dart';

abstract interface class SupportGateStore {
  Future<Set<String>> clickedAccounts();

  Future<void> markClicked(String accountId);

  Future<bool> isCompleted();

  Future<void> markCompleted();
}

class SecureSupportGateStore implements SupportGateStore {
  SecureSupportGateStore(this.version, [FlutterSecureStorage? storage])
    : _storage = storage ?? const FlutterSecureStorage();

  final String version;
  final FlutterSecureStorage _storage;

  String get _clickedKey => 'vesper.support.$version.clicked';

  String get _completedKey => 'vesper.support.$version.completed';

  @override
  Future<Set<String>> clickedAccounts() async {
    try {
      final raw = await _storage.read(key: _clickedKey);
      if (raw == null || raw.isEmpty) {
        return <String>{};
      }
      return raw.split(',').where((id) => id.isNotEmpty).toSet();
    } catch (_) {
      return <String>{};
    }
  }

  @override
  Future<void> markClicked(String accountId) async {
    final current = await clickedAccounts();
    current.add(accountId);
    final sorted = current.toList()..sort();
    try {
      await _storage.write(key: _clickedKey, value: sorted.join(','));
    } catch (_) {}
  }

  @override
  Future<bool> isCompleted() async {
    try {
      return await _storage.read(key: _completedKey) == 'true';
    } catch (_) {
      return false;
    }
  }

  @override
  Future<void> markCompleted() async {
    try {
      await _storage.write(key: _completedKey, value: 'true');
    } catch (_) {}
  }
}

class MemorySupportGateStore implements SupportGateStore {
  MemorySupportGateStore({Set<String>? clicked, this.completed = false})
    : clickedIds = <String>{...?clicked};

  final Set<String> clickedIds;
  bool completed;

  @override
  Future<Set<String>> clickedAccounts() async => Set<String>.from(clickedIds);

  @override
  Future<void> markClicked(String accountId) async {
    clickedIds.add(accountId);
  }

  @override
  Future<bool> isCompleted() async => completed;

  @override
  Future<void> markCompleted() async {
    completed = true;
  }
}
