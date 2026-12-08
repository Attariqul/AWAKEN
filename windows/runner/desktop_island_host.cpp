#include "desktop_island_host.h"

#include <dwmapi.h>
#include <flutter/standard_method_codec.h>
#include <flutter_windows.h>
#include <shellapi.h>

#include <algorithm>
#include <cmath>
#include <cwctype>
#include <vector>

#include "resource.h"

namespace {

constexpr const char kChannelName[] = "com.nerium.awaken/desktop_island";

#ifndef DWMWA_WINDOW_CORNER_PREFERENCE
#define DWMWA_WINDOW_CORNER_PREFERENCE 33
#endif
#ifndef DWMWCP_DEFAULT
#define DWMWCP_DEFAULT 0
#endif
#ifndef DWMWCP_DONOTROUND
#define DWMWCP_DONOTROUND 1
#endif
#ifndef DWMWA_BORDER_COLOR
#define DWMWA_BORDER_COLOR 34
#endif
#ifndef DWMWA_COLOR_NONE
#define DWMWA_COLOR_NONE 0xFFFFFFFE
#endif
#ifndef DWMWA_COLOR_DEFAULT
#define DWMWA_COLOR_DEFAULT 0xFFFFFFFF
#endif
#ifndef MOD_NOREPEAT
#define MOD_NOREPEAT 0x4000
#endif

DesktopIslandHost* g_hook_instance = nullptr;

std::wstring Utf8ToWide(const std::string& utf8) {
  if (utf8.empty()) {
    return L"";
  }
  const int len =
      ::MultiByteToWideChar(CP_UTF8, 0, utf8.c_str(), -1, nullptr, 0);
  if (len <= 0) {
    return L"";
  }
  std::wstring wide(static_cast<size_t>(len), L'\0');
  ::MultiByteToWideChar(CP_UTF8, 0, utf8.c_str(), -1, wide.data(), len);
  if (!wide.empty() && wide.back() == L'\0') {
    wide.pop_back();
  }
  return wide;
}

std::wstring ToLowerWide(std::wstring s) {
  for (wchar_t& ch : s) {
    ch = static_cast<wchar_t>(::towlower(ch));
  }
  return s;
}

double GetArgDouble(const flutter::EncodableMap& map,
                    const char* key,
                    double fallback) {
  const auto it = map.find(flutter::EncodableValue(key));
  if (it == map.end()) {
    return fallback;
  }
  if (const auto* d = std::get_if<double>(&it->second)) {
    return *d;
  }
  if (const auto* i = std::get_if<int32_t>(&it->second)) {
    return static_cast<double>(*i);
  }
  if (const auto* l = std::get_if<int64_t>(&it->second)) {
    return static_cast<double>(*l);
  }
  return fallback;
}

}  // namespace

DesktopIslandHost::DesktopIslandHost(HWND hwnd,
                                     flutter::BinaryMessenger* messenger)
    : hwnd_(hwnd) {
  channel_ = std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
      messenger, kChannelName, &flutter::StandardMethodCodec::GetInstance());
}

DesktopIslandHost::~DesktopIslandHost() {
  Shutdown();
}

void DesktopIslandHost::Initialize() {
  // Compute a centered 1280x720 default normal rect on the primary work area.
  const HMONITOR monitor = ::MonitorFromWindow(hwnd_, MONITOR_DEFAULTTOPRIMARY);
  MONITORINFO mi{};
  mi.cbSize = sizeof(mi);
  if (::GetMonitorInfo(monitor, &mi)) {
    const UINT dpi = FlutterDesktopGetDpiForMonitor(monitor);
    const double scale = dpi > 0 ? (dpi / 96.0) : 1.0;
    const int width = ScalePx(1280.0, scale);
    const int height = ScalePx(720.0, scale);
    const int work_w = mi.rcWork.right - mi.rcWork.left;
    const int work_h = mi.rcWork.bottom - mi.rcWork.top;
    normal_rect_.left = mi.rcWork.left + std::max(0, (work_w - width) / 2);
    normal_rect_.top = mi.rcWork.top + std::max(0, (work_h - height) / 2);
    normal_rect_.right = normal_rect_.left + width;
    normal_rect_.bottom = normal_rect_.top + height;
    has_normal_rect_ = true;
  }

  channel_->SetMethodCallHandler(
      [this](const auto& call, auto result) {
        HandleMethodCall(call, std::move(result));
      });

  AddTrayIcon();
  RegisterGlobalHotkeys();

  // Launch directly into Dynamic Island mode before the first frame is shown.
  EnterIslandMode(last_canvas_width_, last_canvas_height_, last_top_margin_);
  SetInteractiveRegion(102.0, 6.0, 256.0, 40.0, 20.0);
}

void DesktopIslandHost::Shutdown() {
  UninstallKeyboardHook();
  UnregisterGlobalHotkeys();
  RemoveTrayIcon();
  if (channel_) {
    channel_->SetMethodCallHandler(nullptr);
    channel_.reset();
  }
}

void DesktopIslandHost::HandleMethodCall(
    const flutter::MethodCall<flutter::EncodableValue>& call,
    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  const std::string& method = call.method_name();

  if (method == "enterIslandMode") {
    double canvas_w = 460.0;
    double canvas_h = 340.0;
    double top_margin = 8.0;
    if (const auto* map =
            std::get_if<flutter::EncodableMap>(call.arguments())) {
      canvas_w = GetArgDouble(*map, "canvasWidth", canvas_w);
      canvas_h = GetArgDouble(*map, "canvasHeight", canvas_h);
      top_margin = GetArgDouble(*map, "topMargin", top_margin);
    }
    EnterIslandMode(canvas_w, canvas_h, top_margin);
    result->Success();
    return;
  }

  if (method == "enterFullWindowMode") {
    EnterFullWindowMode();
    result->Success();
    return;
  }

  if (method == "setInteractiveRegion") {
    if (const auto* map =
            std::get_if<flutter::EncodableMap>(call.arguments())) {
      const double left = GetArgDouble(*map, "left", 108.0);
      const double top = GetArgDouble(*map, "top", 6.0);
      const double width = GetArgDouble(*map, "width", 244.0);
      const double height = GetArgDouble(*map, "height", 40.0);
      const double radius = GetArgDouble(*map, "radius", 20.0);
      SetInteractiveRegion(left, top, width, height, radius);
      result->Success();
    } else {
      result->Error("INVALID_ARGS", "Expected map for setInteractiveRegion");
    }
    return;
  }

  if (method == "setMinimizeToIslandOnClose") {
    if (const auto* b = std::get_if<bool>(call.arguments())) {
      minimize_to_island_on_close_ = *b;
    }
    result->Success();
    return;
  }

  if (method == "setAlarmRingingState") {
    if (const auto* b = std::get_if<bool>(call.arguments())) {
      alarm_ringing_ = *b;
      if (alarm_ringing_) {
        last_enter_tick_ = 0;
        enter_released_since_last_ = true;
        InstallKeyboardHook();
      } else {
        UninstallKeyboardHook();
      }
    }
    result->Success();
    return;
  }

  if (method == "updateTrayTooltip") {
    if (const auto* text = std::get_if<std::string>(call.arguments())) {
      UpdateTrayTooltip(*text);
    }
    result->Success();
    return;
  }

  if (method == "updateTrayHostState") {
    if (const auto* b = std::get_if<bool>(call.arguments())) {
      host_active_ = *b;
    }
    result->Success();
    return;
  }

  if (method == "exitApp") {
    force_exit_ = true;
    Shutdown();
    if (hwnd_ && ::IsWindow(hwnd_)) {
      ::DestroyWindow(hwnd_);
    }
    result->Success();
    return;
  }

  result->NotImplemented();
}

void DesktopIslandHost::EnterIslandMode(double canvas_width,
                                        double canvas_height,
                                        double top_margin) {
  if (!hwnd_ || !::IsWindow(hwnd_)) {
    return;
  }

  if (!in_island_mode_ && ::IsWindowVisible(hwnd_) && !::IsIconic(hwnd_)) {
    RECT current{};
    if (::GetWindowRect(hwnd_, &current) &&
        (current.right - current.left) >= 480 &&
        (current.bottom - current.top) >= 360) {
      normal_rect_ = current;
      has_normal_rect_ = true;
    }
  }

  last_canvas_width_ = canvas_width;
  last_canvas_height_ = canvas_height;
  last_top_margin_ = top_margin;
  in_island_mode_ = true;

  const HMONITOR monitor = ::MonitorFromWindow(hwnd_, MONITOR_DEFAULTTOPRIMARY);
  MONITORINFO mi{};
  mi.cbSize = sizeof(mi);
  ::GetMonitorInfo(monitor, &mi);

  const UINT dpi = FlutterDesktopGetDpiForMonitor(monitor);
  const double scale = dpi > 0 ? (dpi / 96.0) : 1.0;

  const int w_px = ScalePx(canvas_width, scale);
  const int h_px = ScalePx(canvas_height, scale);
  const int top_px = ScalePx(top_margin, scale);
  const int work_w = mi.rcWork.right - mi.rcWork.left;
  const int x_px = mi.rcWork.left + (work_w - w_px) / 2;
  const int y_px = mi.rcWork.top + top_px;

  const LONG_PTR style = WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;
  ::SetWindowLongPtr(hwnd_, GWL_STYLE, style);

  LONG_PTR ex_style = ::GetWindowLongPtr(hwnd_, GWL_EXSTYLE);
  ex_style |= (WS_EX_TOPMOST | WS_EX_TOOLWINDOW);
  ::SetWindowLongPtr(hwnd_, GWL_EXSTYLE, ex_style);

  // Enable transparent DWM composition & remove Windows 11 rectangular shadow/border.
  const MARGINS margins = {-1, -1, -1, -1};
  ::DwmExtendFrameIntoClientArea(hwnd_, &margins);

  DWMNCRENDERINGPOLICY policy = DWMNCRP_DISABLED;
  ::DwmSetWindowAttribute(hwnd_, DWMWA_NCRENDERING_POLICY, &policy,
                          sizeof(policy));

  DWORD corner_pref = DWMWCP_DONOTROUND;
  ::DwmSetWindowAttribute(hwnd_, DWMWA_WINDOW_CORNER_PREFERENCE, &corner_pref,
                          sizeof(corner_pref));

  COLORREF border_color = DWMWA_COLOR_NONE;
  ::DwmSetWindowAttribute(hwnd_, DWMWA_BORDER_COLOR, &border_color,
                          sizeof(border_color));

  ::SetWindowPos(hwnd_, HWND_TOPMOST, x_px, y_px, w_px, h_px,
                 SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_SHOWWINDOW);
}

void DesktopIslandHost::EnterFullWindowMode() {
  if (!hwnd_ || !::IsWindow(hwnd_)) {
    return;
  }

  in_island_mode_ = false;
  ::SetWindowRgn(hwnd_, nullptr, TRUE);

  ::SetWindowLongPtr(hwnd_, GWL_STYLE, WS_OVERLAPPEDWINDOW | WS_VISIBLE);

  LONG_PTR ex_style = ::GetWindowLongPtr(hwnd_, GWL_EXSTYLE);
  ex_style &= ~(WS_EX_TOPMOST | WS_EX_TOOLWINDOW);
  ::SetWindowLongPtr(hwnd_, GWL_EXSTYLE, ex_style);

  const MARGINS zero_margins = {0, 0, 0, 0};
  ::DwmExtendFrameIntoClientArea(hwnd_, &zero_margins);

  DWMNCRENDERINGPOLICY policy = DWMNCRP_USEWINDOWSTYLE;
  ::DwmSetWindowAttribute(hwnd_, DWMWA_NCRENDERING_POLICY, &policy,
                          sizeof(policy));

  DWORD corner_pref = DWMWCP_DEFAULT;
  ::DwmSetWindowAttribute(hwnd_, DWMWA_WINDOW_CORNER_PREFERENCE, &corner_pref,
                          sizeof(corner_pref));

  COLORREF border_color = DWMWA_COLOR_DEFAULT;
  ::DwmSetWindowAttribute(hwnd_, DWMWA_BORDER_COLOR, &border_color,
                          sizeof(border_color));

  if (!has_normal_rect_) {
    const double scale = GetMonitorScaleFactor();
    normal_rect_ = RECT{100, 80, 100 + ScalePx(1280.0, scale),
                        80 + ScalePx(720.0, scale)};
    has_normal_rect_ = true;
  }

  const int w_px = normal_rect_.right - normal_rect_.left;
  const int h_px = normal_rect_.bottom - normal_rect_.top;

  ::SetWindowPos(hwnd_, HWND_NOTOPMOST, normal_rect_.left, normal_rect_.top,
                 w_px, h_px, SWP_FRAMECHANGED | SWP_SHOWWINDOW);
  if (::IsIconic(hwnd_)) {
    ::ShowWindow(hwnd_, SW_RESTORE);
  }
  ::SetForegroundWindow(hwnd_);
}

void DesktopIslandHost::SetInteractiveRegion(double left,
                                             double top,
                                             double width,
                                             double height,
                                             double radius) {
  if (!hwnd_ || !::IsWindow(hwnd_) || !in_island_mode_) {
    return;
  }

  const double scale = GetMonitorScaleFactor();
  const int l_px = ScalePx(left, scale);
  const int t_px = ScalePx(top, scale);
  const int r_px = ScalePx(left + width, scale);
  const int b_px = ScalePx(top + height, scale);
  const int d_px = std::max(2, ScalePx(radius * 2.0, scale));

  HRGN rgn = ::CreateRoundRectRgn(l_px, t_px, r_px, b_px, d_px, d_px);
  if (rgn != nullptr) {
    // Windows takes ownership of rgn when SetWindowRgn succeeds (non-zero).
    if (::SetWindowRgn(hwnd_, rgn, TRUE) == 0) {
      ::DeleteObject(rgn);
    }
  }
}

void DesktopIslandHost::AddTrayIcon() {
  if (tray_added_ || !hwnd_) {
    return;
  }

  NOTIFYICONDATAW nid{};
  nid.cbSize = sizeof(nid);
  nid.hWnd = hwnd_;
  nid.uID = kTrayIconId;
  nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
  nid.uCallbackMessage = kTrayCallbackMessage;
  nid.hIcon = ::LoadIcon(::GetModuleHandle(nullptr), MAKEINTRESOURCE(IDI_APP_ICON));
  wcsncpy_s(nid.szTip, L"AWAKEN - Dynamic Island", _TRUNCATE);

  if (::Shell_NotifyIconW(NIM_ADD, &nid)) {
    tray_added_ = true;
  }
}

void DesktopIslandHost::RemoveTrayIcon() {
  if (!tray_added_ || !hwnd_) {
    return;
  }
  NOTIFYICONDATAW nid{};
  nid.cbSize = sizeof(nid);
  nid.hWnd = hwnd_;
  nid.uID = kTrayIconId;
  ::Shell_NotifyIconW(NIM_DELETE, &nid);
  tray_added_ = false;
}

void DesktopIslandHost::UpdateTrayTooltip(const std::string& tooltip) {
  if (!tray_added_ || !hwnd_) {
    return;
  }
  NOTIFYICONDATAW nid{};
  nid.cbSize = sizeof(nid);
  nid.hWnd = hwnd_;
  nid.uID = kTrayIconId;
  nid.uFlags = NIF_TIP;
  const std::wstring wide = Utf8ToWide(tooltip);
  wcsncpy_s(nid.szTip, wide.c_str(), _TRUNCATE);
  ::Shell_NotifyIconW(NIM_MODIFY, &nid);
}

void DesktopIslandHost::ShowTrayContextMenu() {
  HMENU menu = ::CreatePopupMenu();
  if (!menu) {
    return;
  }

  ::AppendMenuW(menu, MF_STRING, kCmdOpenFull,
                L"Buka AWAKEN (Jendela Penuh)");
  ::AppendMenuW(menu, MF_STRING, kCmdToggleIsland,
                in_island_mode_ ? L"Tampilkan Jendela Penuh"
                                : L"Mode Dynamic Island");
  ::AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
  ::AppendMenuW(menu, MF_STRING, kCmdSyncNow, L"Sinkronisasi LAN Sekarang");
  ::AppendMenuW(menu, MF_STRING, kCmdToggleHost,
                host_active_ ? L"Matikan Host LAN" : L"Aktifkan Host LAN");
  ::AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
  ::AppendMenuW(menu, MF_STRING, kCmdExit, L"Keluar AWAKEN");

  POINT cursor{};
  ::GetCursorPos(&cursor);
  ::SetForegroundWindow(hwnd_);

  const UINT cmd = ::TrackPopupMenu(
      menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, cursor.x, cursor.y,
      0, hwnd_, nullptr);
  ::DestroyMenu(menu);
  ::PostMessage(hwnd_, WM_NULL, 0, 0);

  switch (cmd) {
    case kCmdOpenFull:
      InvokeDartString("onTrayAction", "open_full");
      break;
    case kCmdToggleIsland:
      InvokeDartString("onTrayAction", "toggle_island");
      break;
    case kCmdSyncNow:
      InvokeDartString("onTrayAction", "sync_now");
      break;
    case kCmdToggleHost:
      InvokeDartString("onTrayAction", "toggle_host");
      break;
    case kCmdExit:
      InvokeDartString("onTrayAction", "exit");
      break;
    default:
      break;
  }
}

void DesktopIslandHost::RegisterGlobalHotkeys() {
  if (!hwnd_) {
    return;
  }
  ::RegisterHotKey(hwnd_, kHotkeyToggleIsland,
                   MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'I');
  ::RegisterHotKey(hwnd_, kHotkeyToggleWindow,
                   MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'W');
  ::RegisterHotKey(hwnd_, kHotkeySyncNow,
                   MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'S');
  ::RegisterHotKey(hwnd_, kHotkeyNotifications,
                   MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'N');
  ::RegisterHotKey(hwnd_, kHotkeySnooze,
                   MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'Z');
}

void DesktopIslandHost::UnregisterGlobalHotkeys() {
  if (!hwnd_) {
    return;
  }
  ::UnregisterHotKey(hwnd_, kHotkeyToggleIsland);
  ::UnregisterHotKey(hwnd_, kHotkeyToggleWindow);
  ::UnregisterHotKey(hwnd_, kHotkeySyncNow);
  ::UnregisterHotKey(hwnd_, kHotkeyNotifications);
  ::UnregisterHotKey(hwnd_, kHotkeySnooze);
}

void DesktopIslandHost::InstallKeyboardHook() {
  if (keyboard_hook_ != nullptr) {
    return;
  }
  g_hook_instance = this;
  keyboard_hook_ = ::SetWindowsHookExW(
      WH_KEYBOARD_LL, &DesktopIslandHost::LowLevelKeyboardProc,
      ::GetModuleHandle(nullptr), 0);
}

void DesktopIslandHost::UninstallKeyboardHook() {
  if (keyboard_hook_ != nullptr) {
    ::UnhookWindowsHookEx(keyboard_hook_);
    keyboard_hook_ = nullptr;
  }
  if (g_hook_instance == this) {
    g_hook_instance = nullptr;
  }
}

// static
LRESULT CALLBACK DesktopIslandHost::LowLevelKeyboardProc(int nCode,
                                                         WPARAM wParam,
                                                         LPARAM lParam) {
  if (nCode == HC_ACTION && g_hook_instance != nullptr) {
    const auto* kbd = reinterpret_cast<const KBDLLHOOKSTRUCT*>(lParam);
    if (kbd != nullptr && kbd->vkCode == VK_RETURN) {
      if (wParam == WM_KEYUP || wParam == WM_SYSKEYUP) {
        g_hook_instance->enter_released_since_last_ = true;
      } else if ((wParam == WM_KEYDOWN || wParam == WM_SYSKEYDOWN) &&
                 g_hook_instance->enter_released_since_last_) {
        g_hook_instance->enter_released_since_last_ = false;
        if (g_hook_instance->alarm_ringing_ &&
            !g_hook_instance->ShouldSuppressShortcuts()) {
          const ULONGLONG now = ::GetTickCount64();
          if (g_hook_instance->last_enter_tick_ > 0 &&
              (now - g_hook_instance->last_enter_tick_) <= 450) {
            g_hook_instance->last_enter_tick_ = 0;
            ::PostMessage(g_hook_instance->hwnd_, kDoubleEnterMessage, 0, 0);
          } else {
            g_hook_instance->last_enter_tick_ = now;
          }
        }
      }
    }
  }
  return ::CallNextHookEx(nullptr, nCode, wParam, lParam);
}

bool DesktopIslandHost::ShouldSuppressShortcuts() const {
  const HWND fg = ::GetForegroundWindow();
  if (fg == hwnd_) {
    return false;
  }

  QUERY_USER_NOTIFICATION_STATE state = QUNS_ACCEPTS_NOTIFICATIONS;
  if (SUCCEEDED(::SHQueryUserNotificationState(&state))) {
    if (state == QUNS_BUSY || state == QUNS_RUNNING_D3D_FULL_SCREEN ||
        state == QUNS_PRESENTATION_MODE) {
      return true;
    }
  }

  if (fg != nullptr && ::IsWindowVisible(fg) && !::IsIconic(fg)) {
    wchar_t class_name[128] = {};
    ::GetClassNameW(fg, class_name, 128);
    const std::wstring cls = ToLowerWide(class_name);
    const bool is_shell_desktop =
        cls == L"shell_traywnd" || cls == L"shell_secondarytraywnd" ||
        cls == L"progman" || cls == L"workerw";

    if (!is_shell_desktop) {
      // Suppress during borderless fullscreen windows (games, fullscreen video, slides).
      RECT win_rect{};
      const HMONITOR monitor = ::MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
      MONITORINFO mi{};
      mi.cbSize = sizeof(mi);
      if (::GetWindowRect(fg, &win_rect) && ::GetMonitorInfo(monitor, &mi)) {
        if (win_rect.left <= mi.rcMonitor.left &&
            win_rect.top <= mi.rcMonitor.top &&
            win_rect.right >= mi.rcMonitor.right &&
            win_rect.bottom >= mi.rcMonitor.bottom) {
          return true;
        }
      }

      // Suppress while user is actively working inside Microsoft Office / LibreOffice / WPS.
      DWORD pid = 0;
      ::GetWindowThreadProcessId(fg, &pid);
      if (pid != 0) {
        HANDLE proc =
            ::OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
        if (proc != nullptr) {
          wchar_t exe_path[MAX_PATH] = {};
          DWORD size = MAX_PATH;
          const BOOL ok = ::QueryFullProcessImageNameW(proc, 0, exe_path, &size);
          ::CloseHandle(proc);
          if (ok) {
            std::wstring full = ToLowerWide(exe_path);
            const size_t slash = full.find_last_of(L"\\/");
            const std::wstring base =
                (slash == std::wstring::npos) ? full : full.substr(slash + 1);
            static const wchar_t* const kOfficeExes[] = {
                L"winword.exe", L"excel.exe",   L"powerpnt.exe",
                L"outlook.exe", L"onenote.exe", L"msaccess.exe",
                L"mspub.exe",   L"visio.exe",   L"olk.exe",
                L"soffice.bin", L"wps.exe",     L"et.exe",
                L"wpp.exe",
            };
            for (const wchar_t* blocked : kOfficeExes) {
              if (base == blocked) {
                return true;
              }
            }
          }
        }
      }
    }
  }

  return false;
}

std::optional<LRESULT> DesktopIslandHost::HandleMessage(HWND hwnd,
                                                        UINT message,
                                                        WPARAM wparam,
                                                        LPARAM lparam) {
  switch (message) {
    case WM_CLOSE:
      if (!force_exit_ && minimize_to_island_on_close_) {
        InvokeDartVoid("onCloseRequested");
        return 0;
      }
      return std::nullopt;

    case WM_ACTIVATE:
      if (in_island_mode_ && LOWORD(wparam) == WA_INACTIVE) {
        InvokeDartVoid("onWindowFocusLost");
      }
      return std::nullopt;

    case WM_ERASEBKGND:
      if (in_island_mode_) {
        return 1;
      }
      return std::nullopt;

    case WM_DPICHANGED:
      if (in_island_mode_) {
        EnterIslandMode(last_canvas_width_, last_canvas_height_,
                        last_top_margin_);
        return 0;
      }
      return std::nullopt;

    case WM_HOTKEY:
      if (!ShouldSuppressShortcuts()) {
        switch (static_cast<int>(wparam)) {
          case kHotkeyToggleIsland:
            InvokeDartString("onGlobalShortcut", "toggle_island_expand");
            break;
          case kHotkeyToggleWindow:
            InvokeDartString("onGlobalShortcut", "toggle_window_mode");
            break;
          case kHotkeySyncNow:
            InvokeDartString("onGlobalShortcut", "sync_now");
            break;
          case kHotkeyNotifications:
            InvokeDartString("onGlobalShortcut", "open_notifications");
            break;
          case kHotkeySnooze:
            InvokeDartString("onGlobalShortcut", "snooze_alarm");
            break;
          default:
            break;
        }
      }
      return 0;

    case kDoubleEnterMessage:
      if (alarm_ringing_ && !ShouldSuppressShortcuts()) {
        InvokeDartString("onGlobalShortcut", "dismiss_alarm");
      }
      return 0;

    case kTrayCallbackMessage:
      switch (LOWORD(lparam)) {
        case WM_LBUTTONUP:
        case WM_LBUTTONDBLCLK:
          InvokeDartString("onTrayAction", "open_full");
          return 0;
        case WM_RBUTTONUP:
        case WM_CONTEXTMENU:
          ShowTrayContextMenu();
          return 0;
        default:
          return std::nullopt;
      }

    default:
      return std::nullopt;
  }
}

void DesktopIslandHost::InvokeDartVoid(const std::string& method) {
  if (!channel_) {
    return;
  }
  channel_->InvokeMethod(method, nullptr);
}

void DesktopIslandHost::InvokeDartString(const std::string& method,
                                         const std::string& arg) {
  if (!channel_) {
    return;
  }
  channel_->InvokeMethod(method,
                         std::make_unique<flutter::EncodableValue>(arg));
}

double DesktopIslandHost::GetMonitorScaleFactor() const {
  const HMONITOR monitor = ::MonitorFromWindow(hwnd_, MONITOR_DEFAULTTOPRIMARY);
  const UINT dpi = FlutterDesktopGetDpiForMonitor(monitor);
  return dpi > 0 ? (dpi / 96.0) : 1.0;
}

int DesktopIslandHost::ScalePx(double logical_px, double scale) const {
  return static_cast<int>(std::lround(logical_px * scale));
}
