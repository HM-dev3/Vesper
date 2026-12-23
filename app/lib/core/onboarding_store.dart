import 'package:flutter_secure_storage/flutter_secure_storage.dart';

abstract interface class OnboardingStore {
  Future<bool> isCompleted();

  Future<void> markCompleted();
}

class SecureOnboardingStore implements OnboardingStore {
  SecureOnboardingStore([FlutterSecureStorage? storage])
    : _storage = storage ?? const FlutterSecureStorage();

  final FlutterSecureStorage _storage;

  static const String _key = 'vesper.onboarding.completed';

  @override
  Future<bool> isCompleted() async {
    try {
      return await _storage.read(key: _key) == 'true';
    } catch (_) {
      return false;
    }
  }

  @override
  Future<void> markCompleted() async {
    try {
      await _storage.write(key: _key, value: 'true');
    } catch (_) {}
  }
}

class MemoryOnboardingStore implements OnboardingStore {
  MemoryOnboardingStore({bool completed = false}) {
    _completed = completed;
  }

  bool _completed = false;

  @override
  Future<bool> isCompleted() async => _completed;

  @override
  Future<void> markCompleted() async {
    _completed = true;
  }
}