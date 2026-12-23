#ifndef VESPER_ATL_COMPAT_H_
#define VESPER_ATL_COMPAT_H_

#include <windows.h>

#include <string>
#include <utility>

class VesperAnsiToWide {
 public:
  explicit VesperAnsiToWide(const char* text, UINT codepage = CP_ACP) {
    if (text == nullptr) {
      return;
    }
    const int size = MultiByteToWideChar(codepage, 0, text, -1, nullptr, 0);
    if (size <= 1) {
      return;
    }
    std::wstring buffer(static_cast<size_t>(size), L'\0');
    MultiByteToWideChar(codepage, 0, text, -1, buffer.data(), size);
    buffer.resize(static_cast<size_t>(size - 1));
    value_ = std::move(buffer);
    m_psz = const_cast<wchar_t*>(value_.c_str());
  }

  operator const wchar_t*() const { return value_.c_str(); }
  const wchar_t* c_str() const { return value_.c_str(); }
  wchar_t* m_psz = nullptr;

 private:
  std::wstring value_;
};

class VesperWideToAnsi {
 public:
  explicit VesperWideToAnsi(const wchar_t* text, UINT codepage = CP_ACP) {
    if (text == nullptr) {
      return;
    }
    const int size =
        WideCharToMultiByte(codepage, 0, text, -1, nullptr, 0, nullptr, nullptr);
    if (size <= 1) {
      return;
    }
    std::string buffer(static_cast<size_t>(size), '\0');
    WideCharToMultiByte(codepage, 0, text, -1, buffer.data(), size, nullptr,
                        nullptr);
    buffer.resize(static_cast<size_t>(size - 1));
    value_ = std::move(buffer);
    m_psz = const_cast<char*>(value_.c_str());
  }

  operator std::string() const { return value_; }
  const char* c_str() const { return value_.c_str(); }
  char* m_psz = nullptr;

 private:
  std::string value_;
};

#define CA2W VesperAnsiToWide
#define CW2A VesperWideToAnsi

#endif
