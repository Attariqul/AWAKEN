import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:bonsoir/bonsoir.dart';

import '../core/constants/app_constants.dart';

/// Peer AWAKEN yang ditemukan pada jaringan lokal melalui UDP broadcast atau mDNS.
class DiscoveredPeer {
  final String deviceId;
  final String deviceName;
  final String platform;
  final String ip;
  final int port;
  final String source;

  const DiscoveredPeer({
    required this.deviceId,
    required this.deviceName,
    required this.platform,
    required this.ip,
    required this.port,
    required this.source,
  });

  @override
  String toString() =>
      'DiscoveredPeer($deviceName @ $ip:$port via $source)';
}

/// Layanan penemuan perangkat AWAKEN di LAN (UDP broadcast port 54322 + mDNS `_awaken._tcp`).
class LanDiscoveryService {
  RawDatagramSocket? _responderSocket;
  BonsoirBroadcast? _mdnsBroadcast;

  /// Mengambil daftar alamat IPv4 lokal aktif perangkat (mengabaikan loopback & link-local).
  Future<List<String>> getLocalLanAddresses() async {
    final ips = <String>[];
    try {
      final interfaces = await NetworkInterface.list(
        type: InternetAddressType.IPv4,
        includeLoopback: false,
      );
      for (final iface in interfaces) {
        for (final addr in iface.addresses) {
          final ip = addr.address;
          if (ip.startsWith('127.') || ip.startsWith('169.254.')) continue;
          if (!ips.contains(ip)) {
            ips.add(ip);
          }
        }
      }
      ips.sort();
    } catch (_) {
      // Aman jika lingkungan uji tidak memiliki antarmuka jaringan.
    }
    return ips;
  }

  /// Menyiarkan keberadaan host AWAKEN di LAN via responder UDP dan mDNS (best-effort).
  Future<void> startAdvertising({
    required String deviceId,
    required String deviceName,
    required String platform,
    int syncPort = AppConstants.defaultSyncPort,
  }) async {
    await stopAdvertising();

    // 1. Responder UDP broadcast port 54322
    try {
      final socket = await RawDatagramSocket.bind(
        InternetAddress.anyIPv4,
        AppConstants.discoveryUdpPort,
        reuseAddress: true,
      );
      socket.broadcastEnabled = true;
      _responderSocket = socket;

      final safeName = deviceName.replaceAll('|', ' ');
      final replyBytes = utf8.encode(
        '${AppConstants.udpReplyPrefix}|$deviceId|$safeName|$platform|$syncPort',
      );

      socket.listen((RawSocketEvent event) {
        if (event != RawSocketEvent.read) return;
        final datagram = socket.receive();
        if (datagram == null) return;
        final text = utf8.decode(datagram.data, allowMalformed: true).trim();
        if (text == AppConstants.udpProbePayload) {
          try {
            socket.send(replyBytes, datagram.address, datagram.port);
          } catch (_) {}
        }
      });
    } catch (_) {
      // Port UDP mungkin sedang dipakai atau dibatasi firewall; fallback manual IP tetap jalan.
    }

    // 2. Siaran mDNS via bonsoir (best-effort; aman di lingkungan headless/test).
    try {
      final service = BonsoirService(
        name: deviceName,
        type: AppConstants.mdnsServiceType,
        port: syncPort,
        attributes: <String, String>{
          'device_id': deviceId,
          'platform': platform,
        },
      );
      final broadcast = BonsoirBroadcast(service: service, printLogs: false);
      await broadcast.ready;
      await broadcast.start();
      _mdnsBroadcast = broadcast;
    } catch (_) {
      _mdnsBroadcast = null;
    }
  }

  /// Menghentikan responder UDP dan siaran mDNS.
  Future<void> stopAdvertising() async {
    _responderSocket?.close();
    _responderSocket = null;

    final mdns = _mdnsBroadcast;
    _mdnsBroadcast = null;
    if (mdns != null) {
      try {
        await mdns.stop();
      } catch (_) {}
    }
  }

  /// Memindai host AWAKEN di LAN menggunakan UDP broadcast dan mDNS (paralel, aman terhadap error).
  Future<List<DiscoveredPeer>> discoverPeers({
    Duration timeout = const Duration(seconds: 2),
    String? excludeDeviceId,
  }) async {
    final discoveredByKey = <String, DiscoveredPeer>{};

    await Future.wait<void>(<Future<void>>[
      _discoverViaUdp(
        discoveredByKey,
        timeout: timeout,
        excludeDeviceId: excludeDeviceId,
      ),
      _discoverViaMdns(
        discoveredByKey,
        timeout: timeout,
        excludeDeviceId: excludeDeviceId,
      ),
    ]);

    return discoveredByKey.values.toList(growable: false);
  }

  Future<void> _discoverViaUdp(
    Map<String, DiscoveredPeer> target, {
    required Duration timeout,
    String? excludeDeviceId,
  }) async {
    RawDatagramSocket? socket;
    try {
      socket = await RawDatagramSocket.bind(InternetAddress.anyIPv4, 0);
      socket.broadcastEnabled = true;

      final probeBytes = utf8.encode(AppConstants.udpProbePayload);
      socket.listen((RawSocketEvent event) {
        if (event != RawSocketEvent.read) return;
        final datagram = socket?.receive();
        if (datagram == null) return;
        final text = utf8.decode(datagram.data, allowMalformed: true).trim();
        final parts = text.split('|');
        if (parts.length < 5 || parts[0] != AppConstants.udpReplyPrefix) return;

        final deviceId = parts[1];
        final deviceName = parts[2];
        final platform = parts[3];
        final port = int.tryParse(parts[4]) ?? AppConstants.defaultSyncPort;
        if (excludeDeviceId != null && deviceId == excludeDeviceId) return;

        target[deviceId] = DiscoveredPeer(
          deviceId: deviceId,
          deviceName: deviceName,
          platform: platform,
          ip: datagram.address.address,
          port: port,
          source: 'udp',
        );
      });

      // Kirim broadcast global dan broadcast per-subnet (mis. 192.168.1.255).
      final broadcastTargets = <InternetAddress>{
        InternetAddress('255.255.255.255'),
      };
      final localIps = await getLocalLanAddresses();
      for (final ip in localIps) {
        final octets = ip.split('.');
        if (octets.length == 4) {
          final subnetBroadcast =
              InternetAddress.tryParse('${octets[0]}.${octets[1]}.${octets[2]}.255');
          if (subnetBroadcast != null) {
            broadcastTargets.add(subnetBroadcast);
          }
        }
      }

      for (final addr in broadcastTargets) {
        try {
          socket.send(probeBytes, addr, AppConstants.discoveryUdpPort);
        } catch (_) {}
      }

      await Future<void>.delayed(timeout);
    } catch (_) {
      // Abaikan jika socket UDP diblokir jaringan; pengguna tetap bisa input IP manual.
    } finally {
      socket?.close();
    }
  }

  Future<void> _discoverViaMdns(
    Map<String, DiscoveredPeer> target, {
    required Duration timeout,
    String? excludeDeviceId,
  }) async {
    BonsoirDiscovery? discovery;
    StreamSubscription<BonsoirDiscoveryEvent>? sub;
    try {
      discovery = BonsoirDiscovery(
        type: AppConstants.mdnsServiceType,
        printLogs: false,
      );
      await discovery.ready;

      sub = discovery.eventStream?.listen((BonsoirDiscoveryEvent event) {
        if (event.type == BonsoirDiscoveryEventType.discoveryServiceFound &&
            event.service != null) {
          event.service!.resolve(discovery!.serviceResolver);
        } else if (event.type ==
                BonsoirDiscoveryEventType.discoveryServiceResolved &&
            event.service is ResolvedBonsoirService) {
          final resolved = event.service! as ResolvedBonsoirService;
          final host = resolved.host;
          if (host == null || host.isEmpty) return;

          final attrs = resolved.attributes;
          final deviceId = attrs['device_id'] ?? '${host}_${resolved.port}';
          if (excludeDeviceId != null && deviceId == excludeDeviceId) return;

          target.putIfAbsent(
            deviceId,
            () => DiscoveredPeer(
              deviceId: deviceId,
              deviceName: resolved.name,
              platform: attrs['platform'] ?? 'unknown',
              ip: host,
              port: resolved.port,
              source: 'mdns',
            ),
          );
        }
      });

      await discovery.start();
      await Future<void>.delayed(timeout);
    } catch (_) {
      // Aman di lingkungan headless/test atau perangkat tanpa mDNS daemon.
    } finally {
      await sub?.cancel();
      if (discovery != null) {
        try {
          await discovery.stop();
        } catch (_) {}
      }
    }
  }

  Future<void> dispose() => stopAdvertising();
}
