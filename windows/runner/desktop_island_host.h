#ifndef RUNNER_DESKTOP_ISLAND_HOST_H_
#define RUNNER_DESKTOP_ISLAND_HOST_H_

#include <flutter/binary_messenger.h>
#include <flutter/encodable_value.h>
#include <flutter/method_channel.h>
#include <windows.h>

#include <memory>
#include <optional>
#include <string>

/// Native Win32 host for AWAKEN Desktop Dynamic Island, System Tray,
/// click-through region masking, and fullscreen-aware global shortcuts.
class DesktopIslandHost {
 public:
  DesktopIslandHost(HWND hwnd, flutter::BinaryMessenger* messenger);
  ~DesktopIslandHost();

  /// Initializes MethodChannel, System Tray icon, hotkeys, and default normal rect.
  void Initialize();

  /// Cleans up System Tray icon, global hotkeys, and keyboard hook.
  void Shutdown();

  /// Intercepts relevant Win32 window messages. Returns handled LRESULT if consumed.
  std::optional<LRESULT> HandleMessage(HWND hwnd,
                                       UINT message,
                                       WPARAM wparam,
                                       LPARAM lparam);

  bool is_in_island_mode() const { return in_island_mode_; }

  /// Switches the window into frameless Always-on-Top transparent Dynamic Island mode.
  void EnterIslandMode(double canvas_width,
                       double canvas_height,
                       double top_margin);

  /// Restores the normal overlapped AWAKEN desktop window.
  void EnterFullWindowMode();

  /// Updates the clickable/hoverable rounded pill mask so transparent areas pass clicks through.
  void SetInteractiveRegion(double left,
                            double top,
                            double width,
                            double height,
                            double radius);

 private:
  static constexpr UINT kTrayCallbackMessage = WM_APP + 101;
  static constexpr UINT kDoubleEnterMessage = WM_APP + 102;
  static constexpr UINT kTrayIconId = 1;

  static constexpr int kHotkeyToggleIsland = 1001;
  static constexpr int kHotkeyToggleWindow = 1002;
  static constexpr int kHotkeySyncNow = 1003;
  static constexpr int kHotkeyNotifications = 1004;
  static constexpr int kHotkeySnooze = 1005;

  static constexpr UINT_PTR kCmdOpenFull = 2001;
  static constexpr UINT_PTR kCmdToggleIsland = 2002;
  static constexpr UINT_PTR kCmdSyncNow = 2003;
  static constexpr UINT_PTR kCmdToggleHost = 2004;
  static constexpr UINT_PTR kCmdExit = 2005;

  void HandleMethodCall(
      const flutter::MethodCall<flutter::EncodableValue>& call,
      std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);

  void AddTrayIcon();
  void RemoveTrayIcon();
  void UpdateTrayTooltip(const std::string& tooltip);
  void ShowTrayContextMenu();

  void RegisterGlobalHotkeys();
  void UnregisterGlobalHotkeys();

  void InstallKeyboardHook();
  void UninstallKeyboardHook();
  static LRESULT CALLBACK LowLevelKeyboardProc(int nCode,
                                               WPARAM wParam,
                                               LPARAM lParam);

  /// Returns true when user is in a fullscreen game/video/presentation or an Office app.
  bool ShouldSuppressShortcuts() const;

  void InvokeDartVoid(const std::string& method);
  void InvokeDartString(const std::string& method, const std::string& arg);

  double GetMonitorScaleFactor() const;
  int ScalePx(double logical_px, double scale) const;

  HWND hwnd_;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> channel_;

  bool in_island_mode_ = false;
  bool has_normal_rect_ = false;
  bool minimize_to_island_on_close_ = true;
  bool force_exit_ = false;
  bool tray_added_ = false;
  bool host_active_ = false;
  bool alarm_ringing_ = false;
  bool enter_released_since_last_ = true;
  ULONGLONG last_enter_tick_ = 0;

  double last_canvas_width_ = 460.0;
  double last_canvas_height_ = 340.0;
  double last_top_margin_ = 8.0;

  RECT normal_rect_{};
  HHOOK keyboard_hook_ = nullptr;
};

#endif  // RUNNER_DESKTOP_ISLAND_HOST_H_
