import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart'
    show AnyhowException;

String describeError(Object error) {
  if (error is AnyhowException) {
    return error.message;
  }
  final text = error.toString();
  return text.startsWith('Exception: ') ? text.substring(11) : text;
}
