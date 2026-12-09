/// Konstanta global aplikasi AWAKEN dan parameter protokol sinkronisasi LAN.
class AppConstants {
  AppConstants._();

  static const String appName = 'AWAKEN';
  static const String appVersion = '3.0.1';
  static const int protocolVersion = 1;

  // Parameter jaringan & discovery LAN
  static const int defaultSyncPort = 54321;
  static const int discoveryUdpPort = 54322;
  static const String mdnsServiceType = '_awaken._tcp';
  static const String udpProbePayload = 'AWAKEN_DISCOVER_V1';
  static const String udpReplyPrefix = 'AWAKEN_HERE_V1';

  // Parameter keamanan & replay protection
  static const int pairingWindowSeconds = 60;
  static const int maxPairingAttempts = 3;
  static const int replayWindowSeconds = 60;
  static const int nonceTtlSeconds = 120;
  static const int maxClockSkewSeconds = 30;

  // Parameter habit & alarm
  static const List<int> streakMilestones = <int>[3, 7, 14, 30, 60, 100];
  static const int minSnoozeMinutes = 1;
  static const int maxSnoozeMinutes = 60;
}
