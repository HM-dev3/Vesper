import 'package:flutter/foundation.dart';

import '../src/rust/api.dart' as rust;
import '../src/rust/models.dart';
import 'errors.dart';

class PrivateVaultController extends ChangeNotifier {
  List<PrivateServer> _servers = const [];
  bool _loading = false;
  bool _importing = false;
  String? _error;
  final Set<String> _probing = <String>{};

  List<PrivateServer> get servers => _servers;
  bool get loading => _loading;
  bool get importing => _importing;
  String? get error => _error;

  PrivateServer? byId(String id) {
    for (final server in _servers) {
      if (server.id == id) {
        return server;
      }
    }
    return null;
  }

  bool isProbing(String id) => _probing.contains(id);

  Future<void> load() async {
    _loading = true;
    _error = null;
    notifyListeners();
    try {
      _servers = await rust.privateServers();
    } catch (error) {
      _error = describeError(error);
    } finally {
      _loading = false;
      notifyListeners();
    }
  }

  Future<PrivateImportResult> importText(
    String text, {
    String? labelPrefix,
  }) async {
    _importing = true;
    _error = null;
    notifyListeners();
    try {
      final result = await rust.importPrivateServers(
        text: text,
        labelPrefix: labelPrefix,
      );
      _servers = result.servers;
      return result;
    } catch (error) {
      _error = describeError(error);
      rethrow;
    } finally {
      _importing = false;
      notifyListeners();
    }
  }

  Future<PrivateServer> saveServer({
    String? id,
    required String label,
    required String raw,
  }) async {
    _importing = true;
    _error = null;
    notifyListeners();
    try {
      final saved = await rust.savePrivateServer(
        id: id,
        label: label,
        raw: raw,
      );
      final next = [..._servers];
      final index = next.indexWhere((server) => server.id == saved.id);
      if (index >= 0) {
        next[index] = saved;
      } else {
        next.add(saved);
      }
      next.sort(
        (left, right) =>
            left.label.toLowerCase().compareTo(right.label.toLowerCase()),
      );
      _servers = next;
      return saved;
    } catch (error) {
      _error = describeError(error);
      rethrow;
    } finally {
      _importing = false;
      notifyListeners();
    }
  }

  Future<void> deleteServer(String id) async {
    try {
      await rust.deletePrivateServer(id: id);
      _servers = _servers
          .where((server) => server.id != id)
          .toList(growable: false);
      notifyListeners();
    } catch (error) {
      _error = describeError(error);
      notifyListeners();
      rethrow;
    }
  }

  Future<PingResult> probe(String id) async {
    if (!_probing.add(id)) {
      return PingResult(
        nodeId: id,
        ok: false,
        method: 'busy',
        latencyMs: null,
        jitterMs: null,
        samples: 0,
        error: 'A probe is already running for this server.',
      );
    }
    notifyListeners();
    try {
      final result = await rust.probePrivateServer(id: id);
      await load();
      return result;
    } finally {
      _probing.remove(id);
      notifyListeners();
    }
  }

  void clearError() {
    if (_error == null) {
      return;
    }
    _error = null;
    notifyListeners();
  }
}
