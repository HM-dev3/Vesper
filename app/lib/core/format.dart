import '../src/rust/manifest.dart';

String twoDigits(int value) => value.toString().padLeft(2, '0');

String formatLatency(int? milliseconds) =>
    milliseconds == null ? '—' : formatInteger(milliseconds);

String formatMillis(int? milliseconds) =>
    milliseconds == null ? '—' : '${formatInteger(milliseconds)} ms';

String formatTimestamp(int epochSeconds) {
  final time = DateTime.fromMillisecondsSinceEpoch(epochSeconds * 1000)
      .toLocal();
  return '${time.year}-${twoDigits(time.month)}-${twoDigits(time.day)} '
      '${twoDigits(time.hour)}:${twoDigits(time.minute)}';
}

String formatRelative(int epochSeconds) {
  final then = DateTime.fromMillisecondsSinceEpoch(epochSeconds * 1000);
  final difference = DateTime.now().difference(then);
  if (difference.isNegative) {
    return 'just now';
  }
  if (difference.inSeconds < 60) {
    return '${difference.inSeconds}s ago';
  }
  if (difference.inMinutes < 60) {
    return '${difference.inMinutes}m ago';
  }
  if (difference.inHours < 48) {
    return '${difference.inHours}h ago';
  }
  return '${difference.inDays}d ago';
}

String formatInteger(int value) {
  final digits = value.abs().toString();
  final buffer = StringBuffer();
  for (var index = 0; index < digits.length; index++) {
    if (index > 0 && (digits.length - index) % 3 == 0) {
      buffer.write(',');
    }
    buffer.write(digits[index]);
  }
  return '${value < 0 ? '-' : ''}$buffer';
}

String shortKey(String key) {
  if (key.length <= 12) {
    return key;
  }
  return '${key.substring(0, 8)}…${key.substring(key.length - 4)}';
}

String protocolLabel(ProtocolKind protocol) {
  return switch (protocol) {
    ProtocolKind.masque => 'MASQUE',
    ProtocolKind.wireguard => 'WireGuard',
    ProtocolKind.vlessReality => 'VLESS Reality',
    ProtocolKind.hysteria2 => 'Hysteria 2',
    ProtocolKind.tuic => 'TUIC',
    ProtocolKind.shadowsocks => 'Shadowsocks',
    ProtocolKind.trojan => 'Trojan',
    ProtocolKind.openvpnVpngate => 'OpenVPN',
  };
}

String tierLabel(LocationTier tier) {
  return switch (tier) {
    LocationTier.tier1 => 'Tier 1',
    LocationTier.tier2 => 'Tier 2',
    LocationTier.tier3 => 'Tier 3',
    LocationTier.tier4 => 'Tier 4',
  };
}

String tierShort(LocationTier tier) {
  return switch (tier) {
    LocationTier.tier1 => 'T1',
    LocationTier.tier2 => 'T2',
    LocationTier.tier3 => 'T3',
    LocationTier.tier4 => 'T4',
  };
}

String modeLabel(String mode) {
  return switch (mode) {
    'warp_fast_shield' => 'WARP Fast Shield',
    'double_hop' => 'Double-Hop: WARP + Location',
    'fastest' => 'Fastest Location',
    _ => 'Global Location',
  };
}

String formatRate(int? bitsPerSecond) {
  if (bitsPerSecond == null) {
    return '—';
  }
  if (bitsPerSecond <= 0) {
    return '0 B/s';
  }
  final bytesPerSecond = bitsPerSecond / 8;
  if (bytesPerSecond < 1024) {
    return '${bytesPerSecond.toStringAsFixed(0)} B/s';
  }
  if (bytesPerSecond < 1024 * 1024) {
    return '${(bytesPerSecond / 1024).toStringAsFixed(1)} KB/s';
  }
  return '${(bytesPerSecond / (1024 * 1024)).toStringAsFixed(2)} MB/s';
}

String formatUptime(int seconds) {
  final hours = seconds ~/ 3600;
  final minutes = (seconds % 3600) ~/ 60;
  final secs = seconds % 60;
  return '${twoDigits(hours)}:${twoDigits(minutes)}:${twoDigits(secs)}';
}

String formatBytes(int bytes) {
  if (bytes < 1024) {
    return '$bytes B';
  }
  if (bytes < 1024 * 1024) {
    return '${(bytes / 1024).toStringAsFixed(1)} KB';
  }
  return '${(bytes / (1024 * 1024)).toStringAsFixed(1)} MB';
}
