import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// Abstraksi jembatan platform antara Flutter dan host Win32 Dynamic Island.
abstract class DesktopIslandBridge {
  bool get isSupported;

  void setEventCallbacks({
    VoidCallback? onCloseRequested,
    VoidCallback? onWindowFocusLost,
    void Function(String action)? onTrayAction,
    void Function(String shortcut)? onGlobalShortcut,
  });

  Future<void> enterIslandMode({
    double canvasWidth = 460,
    double canvasHeight = 340,
    double topMargin = 8,
  });

  Future<void> enterFullWindowMode();

  Future<void> setInteractiveRegion({
    required double left,
    required double top,
    required double width,
    required double height,
    required double radius,
  });

  Future<void> setMinimizeToIslandOnClose(bool enabled);

  Future<void> setAlarmRingingState(bool ringing);

  Future<void> updateTrayTooltip(String tooltip);

  Future<void> updateTrayHostState(bool hostActive);

  Future<void> exitApp();
}

/// Implementasi `MethodChannel` ke `DesktopIslandHost` di Windows runner C++.
class MethodChannelDesktopIslandBridge implements DesktopIslandBridge {
  static const MethodChannel _channel =
      MethodChannel('com.nerium.awaken/desktop_island');

  VoidCallback? _onCloseRequested;
  VoidCallback? _onWindowFocusLost;
  void Function(String action)? _onTrayAction;
  void Function(String shortcut)? _onGlobalShortcut;
  bool _handlerAttached = false;

  @override
  bool get isSupported => !kIsWeb && Platform.isWindows;

  @override
  void setEventCallbacks({
    VoidCallback? onCloseRequested,
    VoidCallback? onWindowFocusLost,
    void Function(String action)? onTrayAction,
    void Function(String shortcut)? onGlobalShortcut,
  }) {
    _onCloseRequested = onCloseRequested;
    _onWindowFocusLost = onWindowFocusLost;
    _onTrayAction = onTrayAction;
    _onGlobalShortcut = onGlobalShortcut;

    if (!isSupported || _handlerAttached) return;
    _handlerAttached = true;
    _channel.setMethodCallHandler((call) async {
      switch (call.method) {
        case 'onCloseRequested':
          _onCloseRequested?.call();
        case 'onWindowFocusLost':
          _onWindowFocusLost?.call();
        case 'onTrayAction':
          final action = call.arguments;
          if (action is String) {
            _onTrayAction?.call(action);
          }
        case 'onGlobalShortcut':
          final shortcut = call.arguments;
          if (shortcut is String) {
            _onGlobalShortcut?.call(shortcut);
          }
      }
    });
  }

  @override
  Future<void> enterIslandMode({
    double canvasWidth = 460,
    double canvasHeight = 340,
    double topMargin = 8,
  }) async {
    await _invoke<void>('enterIslandMode', <String, Object>{
      'canvasWidth': canvasWidth,
      'canvasHeight': canvasHeight,
      'topMargin': topMargin,
    });
  }

  @override
  Future<void> enterFullWindowMode() async {
    await _invoke<void>('enterFullWindowMode');
  }

  @override
  Future<void> setInteractiveRegion({
    required double left,
    required double top,
    required double width,
    required double height,
    required double radius,
  }) async {
    await _invoke<void>('setInteractiveRegion', <String, Object>{
      'left': left,
      'top': top,
      'width': width,
      'height': height,
      'radius': radius,
    });
  }

  @override
  Future<void> setMinimizeToIslandOnClose(bool enabled) async {
    await _invoke<void>('setMinimizeToIslandOnClose', enabled);
  }

  @override
  Future<void> setAlarmRingingState(bool ringing) async {
    await _invoke<void>('setAlarmRingingState', ringing);
  }

  @override
  Future<void> updateTrayTooltip(String tooltip) async {
    await _invoke<void>('updateTrayTooltip', tooltip);
  }

  @override
  Future<void> updateTrayHostState(bool hostActive) async {
    await _invoke<void>('updateTrayHostState', hostActive);
  }

  @override
  Future<void> exitApp() async {
    await _invoke<void>('exitApp');
  }

  Future<T?> _invoke<T>(String method, [Object? arguments]) async {
    if (!isSupported) return null;
    try {
      return await _channel.invokeMethod<T>(method, arguments);
    } on MissingPluginException {
      return null;
    } on PlatformException {
      return null;
    }
  }
}
