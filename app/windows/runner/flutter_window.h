#ifndef RUNNER_FLUTTER_WINDOW_H_
#define RUNNER_FLUTTER_WINDOW_H_

#include <flutter/dart_project.h>
#include <flutter/encodable_value.h>
#include <flutter/flutter_view_controller.h>
#include <flutter/method_channel.h>
#include <shellapi.h>

#include <memory>
#include <string>

#include "win32_window.h"

class FlutterWindow : public Win32Window {
 public:
  explicit FlutterWindow(const flutter::DartProject& project);
  virtual ~FlutterWindow();

  static constexpr UINT kTrayCallbackMessage = WM_APP + 101;

 protected:
  bool OnCreate() override;
  void OnDestroy() override;
  LRESULT MessageHandler(HWND window, UINT const message, WPARAM const wparam,
                         LPARAM const lparam) noexcept override;

 private:
  void RegisterChannel();
  void HandleChannelCall(
      const flutter::MethodCall<flutter::EncodableValue>& call,
      std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);
  void SendToDart(const std::string& method,
                  const flutter::EncodableValue& arguments);
  void SetDarkChrome(bool dark);
  void CreateTrayIcon();
  void RemoveTrayIcon();
  void UpdateTrayIcon();
  void ShowTrayMenu();
  void HideToTray();
  void RestoreFromTray();
  void SendVisibility(bool visible);

  flutter::DartProject project_;
  std::unique_ptr<flutter::FlutterViewController> flutter_controller_;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> channel_;
  NOTIFYICONDATAW tray_{};
  bool tray_created_ = false;
  bool minimize_to_tray_ = true;
  bool allow_close_ = false;
  bool dark_chrome_ = true;
  bool connected_ = false;
  bool dns_active_ = false;
  bool locked_ = false;
  bool hidden_to_tray_ = false;
  bool window_visible_ = true;
  std::wstring status_line_ = L"Off";
  std::wstring lock_status_ = L"Update Required";
  std::wstring connect_label_ = L"Connect Fastest";
  std::wstring disconnect_label_ = L"Disconnect";
  std::wstring switch_label_ = L"Switch to DNS Shield";
  std::wstring open_label_ = L"Open Vesper";
  std::wstring quit_label_ = L"Quit Vesper";
};

#endif
