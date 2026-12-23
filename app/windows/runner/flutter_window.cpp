#include "flutter_window.h"

#include <flutter/standard_method_codec.h>
#include <wtsapi32.h>

#include <algorithm>
#include <optional>

#include "flutter/generated_plugin_registrant.h"
#include "resource.h"

namespace {

constexpr UINT kTrayMenuStatus = 1;
constexpr UINT kTrayMenuToggle = 2;
constexpr UINT kTrayMenuSwitch = 3;
constexpr UINT kTrayMenuOpen = 4;
constexpr UINT kTrayMenuQuit = 5;
constexpr UINT_PTR kCloseTimerId = 7;

std::wstring WideFromUtf8(const std::string& text) {
  if (text.empty()) {
    return std::wstring();
  }
  int size = MultiByteToWideChar(CP_UTF8, 0, text.data(),
                                 static_cast<int>(text.size()), nullptr, 0);
  if (size <= 0) {
    return std::wstring();
  }
  std::wstring wide(static_cast<size_t>(size), L'\0');
  MultiByteToWideChar(CP_UTF8, 0, text.data(),
                      static_cast<int>(text.size()), wide.data(), size);
  return wide;
}

const flutter::EncodableValue* FindValue(const flutter::EncodableMap& map,
                                         const char* key) {
  auto iterator = map.find(flutter::EncodableValue(key));
  if (iterator == map.end()) {
    return nullptr;
  }
  return &iterator->second;
}

std::wstring StringValue(const flutter::EncodableMap& map, const char* key) {
  const flutter::EncodableValue* value = FindValue(map, key);
  if (value == nullptr) {
    return std::wstring();
  }
  const auto* text = std::get_if<std::string>(value);
  return text == nullptr ? std::wstring() : WideFromUtf8(*text);
}

bool BoolValue(const flutter::EncodableMap& map, const char* key,
               bool fallback) {
  const flutter::EncodableValue* value = FindValue(map, key);
  if (value == nullptr) {
    return fallback;
  }
  const auto* flag = std::get_if<bool>(value);
  return flag == nullptr ? fallback : *flag;
}

}

FlutterWindow::FlutterWindow(const flutter::DartProject& project)
    : project_(project) {}

FlutterWindow::~FlutterWindow() {}

bool FlutterWindow::OnCreate() {
  if (!Win32Window::OnCreate()) {
    return false;
  }

  RECT frame = GetClientArea();

  flutter_controller_ = std::make_unique<flutter::FlutterViewController>(
      frame.right - frame.left, frame.bottom - frame.top, project_);
  if (!flutter_controller_->engine() || !flutter_controller_->view()) {
    return false;
  }
  RegisterPlugins(flutter_controller_->engine());
  SetChildContent(flutter_controller_->view()->GetNativeWindow());
  RegisterChannel();
  CreateTrayIcon();
  WTSRegisterSessionNotification(GetHandle(), NOTIFY_FOR_THIS_SESSION);

  flutter_controller_->engine()->SetNextFrameCallback([&]() {
    this->Show();
    HWND handle = GetHandle();
    if (handle == nullptr) {
      return;
    }
    RECT window_rect{};
    if (!GetWindowRect(handle, &window_rect)) {
      return;
    }
    HMONITOR monitor = MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST);
    MONITORINFO info{};
    info.cbSize = sizeof(info);
    if (!GetMonitorInfo(monitor, &info)) {
      return;
    }
    const int max_width = info.rcWork.right - info.rcWork.left;
    const int max_height = info.rcWork.bottom - info.rcWork.top;
    const int width = window_rect.right - window_rect.left;
    const int height = window_rect.bottom - window_rect.top;
    if (width > max_width || height > max_height) {
      const int fitted_width = width > max_width ? max_width : width;
      const int fitted_height = height > max_height ? max_height : height;
      const int x = info.rcWork.left + (max_width - fitted_width) / 2;
      const int y = info.rcWork.top + (max_height - fitted_height) / 2;
      SetWindowPos(handle, nullptr, x, y, fitted_width, fitted_height,
                   SWP_NOZORDER | SWP_NOACTIVATE);
    }
  });

  flutter_controller_->ForceRedraw();

  return true;
}

void FlutterWindow::OnDestroy() {
  WTSUnRegisterSessionNotification(GetHandle());
  RemoveTrayIcon();
  if (channel_) {
    channel_->SetMethodCallHandler(nullptr);
    channel_.reset();
  }
  if (flutter_controller_) {
    flutter_controller_ = nullptr;
  }

  Win32Window::OnDestroy();
}

void FlutterWindow::RegisterChannel() {
  channel_ = std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
      flutter_controller_->engine()->messenger(), "vesper/desktop",
      &flutter::StandardMethodCodec::GetInstance());
  channel_->SetMethodCallHandler(
      [this](const flutter::MethodCall<flutter::EncodableValue>& call,
             std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>>
                 result) { HandleChannelCall(call, std::move(result)); });
}

void FlutterWindow::HandleChannelCall(
    const flutter::MethodCall<flutter::EncodableValue>& call,
    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  const std::string& method = call.method_name();
  const auto* arguments =
      std::get_if<flutter::EncodableMap>(call.arguments());
  if (method == "theme.set") {
    bool dark = true;
    if (arguments != nullptr) {
      dark = BoolValue(*arguments, "dark", true);
    }
    SetDarkChrome(dark);
    result->Success();
    return;
  }
  if (method == "close.behavior") {
    if (arguments != nullptr) {
      minimize_to_tray_ = BoolValue(*arguments, "minimizeToTray", true);
    }
    result->Success();
    return;
  }
  if (method == "close.tray") {
    HideToTray();
    result->Success();
    return;
  }
  if (method == "window.show") {
    RestoreFromTray();
    result->Success();
    return;
  }
  if (method == "window.exit") {
    allow_close_ = true;
    PostMessage(GetHandle(), WM_CLOSE, 0, 0);
    result->Success();
    return;
  }
  if (method == "tray.update") {
    if (arguments != nullptr) {
      const std::wstring status = StringValue(*arguments, "status");
      if (!status.empty()) {
        status_line_ = status;
      }
      const std::wstring connect = StringValue(*arguments, "connect");
      if (!connect.empty()) {
        connect_label_ = connect;
      }
      const std::wstring disconnect = StringValue(*arguments, "disconnect");
      if (!disconnect.empty()) {
        disconnect_label_ = disconnect;
      }
      const std::wstring switch_label = StringValue(*arguments, "switch");
      if (!switch_label.empty()) {
        switch_label_ = switch_label;
      }
      const std::wstring open = StringValue(*arguments, "open");
      if (!open.empty()) {
        open_label_ = open;
      }
      const std::wstring quit = StringValue(*arguments, "quit");
      if (!quit.empty()) {
        quit_label_ = quit;
      }
      connected_ = BoolValue(*arguments, "connected", connected_);
      dns_active_ = BoolValue(*arguments, "dnsActive", dns_active_);
      locked_ = BoolValue(*arguments, "locked", locked_);
      const std::wstring lock_status = StringValue(*arguments, "lockStatus");
      if (!lock_status.empty()) {
        lock_status_ = lock_status;
      }
    }
    UpdateTrayIcon();
    result->Success();
    return;
  }
  if (method == "tray.visible") {
    bool visible = true;
    if (arguments != nullptr) {
      visible = BoolValue(*arguments, "visible", true);
    }
    if (visible) {
      CreateTrayIcon();
      UpdateTrayIcon();
    } else {
      RemoveTrayIcon();
    }
    result->Success();
    return;
  }
  result->NotImplemented();
}

void FlutterWindow::SendToDart(const std::string& method,
                               const flutter::EncodableValue& arguments) {
  if (!channel_) {
    return;
  }
  channel_->InvokeMethod(method,
                         std::make_unique<flutter::EncodableValue>(arguments));
}

void FlutterWindow::SetDarkChrome(bool dark) {
  dark_chrome_ = dark;
  ApplyTheme(GetHandle(), dark);
  SetWindowPos(GetHandle(), nullptr, 0, 0, 0, 0,
               SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
  RedrawWindow(GetHandle(), nullptr, nullptr,
               RDW_INVALIDATE | RDW_FRAME | RDW_UPDATENOW);
}

void FlutterWindow::CreateTrayIcon() {
  if (tray_created_) {
    return;
  }
  tray_ = {};
  tray_.cbSize = sizeof(NOTIFYICONDATAW);
  tray_.hWnd = GetHandle();
  tray_.uID = 1;
  tray_.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
  tray_.uCallbackMessage = kTrayCallbackMessage;
  tray_.hIcon =
      LoadIcon(GetModuleHandle(nullptr), MAKEINTRESOURCE(IDI_APP_ICON));
  wcsncpy_s(tray_.szTip, _countof(tray_.szTip), L"Vesper", _TRUNCATE);
  Shell_NotifyIconW(NIM_ADD, &tray_);
  tray_created_ = true;
}

void FlutterWindow::RemoveTrayIcon() {
  if (!tray_created_) {
    return;
  }
  Shell_NotifyIconW(NIM_DELETE, &tray_);
  tray_created_ = false;
}

void FlutterWindow::UpdateTrayIcon() {
  if (!tray_created_) {
    return;
  }
  const std::wstring line = locked_ ? lock_status_ : status_line_;
  std::wstring tooltip = L"Vesper · " + line;
  wcsncpy_s(tray_.szTip, _countof(tray_.szTip), tooltip.c_str(), _TRUNCATE);
  Shell_NotifyIconW(NIM_MODIFY, &tray_);
}

void FlutterWindow::ShowTrayMenu() {
  HMENU menu = CreatePopupMenu();
  if (menu == nullptr) {
    return;
  }
  if (locked_) {
    AppendMenuW(menu, MF_STRING | MF_DISABLED | MF_GRAYED, kTrayMenuStatus,
                lock_status_.c_str());
    AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
    AppendMenuW(menu, MF_STRING, kTrayMenuOpen, open_label_.c_str());
    AppendMenuW(menu, MF_STRING, kTrayMenuQuit, quit_label_.c_str());
  } else {
    AppendMenuW(menu, MF_STRING | MF_DISABLED | MF_GRAYED, kTrayMenuStatus,
                status_line_.c_str());
    AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
    AppendMenuW(menu, MF_STRING, kTrayMenuToggle,
                connected_ ? disconnect_label_.c_str()
                           : connect_label_.c_str());
    AppendMenuW(menu, MF_STRING, kTrayMenuSwitch, switch_label_.c_str());
    AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
    AppendMenuW(menu, MF_STRING, kTrayMenuOpen, open_label_.c_str());
    AppendMenuW(menu, MF_STRING, kTrayMenuQuit, quit_label_.c_str());
  }

  POINT cursor;
  GetCursorPos(&cursor);
  SetForegroundWindow(GetHandle());
  UINT command = TrackPopupMenu(
      menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, cursor.x,
      cursor.y, 0, GetHandle(), nullptr);
  DestroyMenu(menu);
  PostMessage(GetHandle(), WM_NULL, 0, 0);

  switch (command) {
    case kTrayMenuToggle:
      SendToDart("tray.action", flutter::EncodableValue("toggle"));
      break;
    case kTrayMenuSwitch:
      SendToDart("tray.action", flutter::EncodableValue("switch"));
      break;
    case kTrayMenuOpen:
      RestoreFromTray();
      SendToDart("tray.action", flutter::EncodableValue("open"));
      break;
    case kTrayMenuQuit:
      SendToDart("tray.action", flutter::EncodableValue("quit"));
      break;
    default:
      break;
  }
}

void FlutterWindow::HideToTray() {
  if (!hidden_to_tray_) {
    hidden_to_tray_ = true;
    ShowWindow(GetHandle(), SW_HIDE);
    SendVisibility(false);
  }
}

void FlutterWindow::RestoreFromTray() {
  hidden_to_tray_ = false;
  HWND handle = GetHandle();
  ShowWindow(handle, IsIconic(handle) ? SW_RESTORE : SW_SHOW);
  SetForegroundWindow(handle);
  SendVisibility(true);
}

void FlutterWindow::SendVisibility(bool visible) {
  if (window_visible_ == visible) {
    return;
  }
  window_visible_ = visible;
  SendToDart("window.visibility", flutter::EncodableValue(visible));
}

LRESULT
FlutterWindow::MessageHandler(HWND hwnd, UINT const message,
                              WPARAM const wparam,
                              LPARAM const lparam) noexcept {
  if (message == WM_CLOSE) {
    if (allow_close_) {
      Destroy();
      PostQuitMessage(0);
      return 0;
    }
    if (minimize_to_tray_) {
      HideToTray();
      return 0;
    }
    SendToDart("window.closeRequested", flutter::EncodableValue(true));
    SetTimer(hwnd, kCloseTimerId, 8000, nullptr);
    return 0;
  }
  if (message == WM_SIZE) {
    if (wparam == SIZE_MINIMIZED) {
      SendVisibility(false);
    } else if ((wparam == SIZE_RESTORED || wparam == SIZE_MAXIMIZED) &&
               !hidden_to_tray_) {
      SendVisibility(true);
    }
  }
  if (flutter_controller_) {
    std::optional<LRESULT> result =
        flutter_controller_->HandleTopLevelWindowProc(hwnd, message, wparam,
                                                      lparam);
    if (result) {
      return *result;
    }
  }

  switch (message) {
    case WM_FONTCHANGE:
      if (flutter_controller_ && flutter_controller_->engine()) {
        flutter_controller_->engine()->ReloadSystemFonts();
      }
      break;
    case WM_TIMER:
      if (wparam == kCloseTimerId) {
        KillTimer(hwnd, kCloseTimerId);
        if (!allow_close_) {
          allow_close_ = true;
          Destroy();
          PostQuitMessage(0);
        }
      }
      return 0;
    case WM_GETMINMAXINFO: {
      auto* info = reinterpret_cast<MINMAXINFO*>(lparam);
      UINT dpi = GetDpiForWindow(hwnd);
      if (dpi == 0) {
        dpi = 96;
      }
      info->ptMinTrackSize.x = MulDiv(840, static_cast<int>(dpi), 96);
      info->ptMinTrackSize.y = MulDiv(600, static_cast<int>(dpi), 96);
      return 0;
    }
    case WM_QUERYENDSESSION:
      return TRUE;
    case WM_ENDSESSION:
      if (wparam == TRUE) {
        allow_close_ = true;
        RemoveTrayIcon();
      }
      return 0;
    case WM_WTSSESSION_CHANGE:
      if (wparam == WTS_SESSION_LOCK) {
        SendToDart("window.session", flutter::EncodableValue(true));
      } else if (wparam == WTS_SESSION_UNLOCK) {
        SendToDart("window.session", flutter::EncodableValue(false));
      }
      break;
    case kTrayCallbackMessage:
      if (LOWORD(lparam) == WM_LBUTTONUP ||
          LOWORD(lparam) == WM_LBUTTONDBLCLK) {
        RestoreFromTray();
        SendToDart("tray.action", flutter::EncodableValue("open"));
      } else if (LOWORD(lparam) == WM_RBUTTONUP ||
                 LOWORD(lparam) == WM_CONTEXTMENU) {
        ShowTrayMenu();
      }
      return 0;
    case WM_SHOWWINDOW:
      if (wparam == TRUE) {
        hidden_to_tray_ = false;
        SendVisibility(true);
      }
      break;
  }

  return Win32Window::MessageHandler(hwnd, message, wparam, lparam);
}
