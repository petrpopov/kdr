// win32/win_util.cpp — small Win32 helpers: UTF conversions + combo-box utilities.
#include "win32/win_util.hpp"

namespace options::win32 {

std::wstring toWide(const std::string& s) {
    if (s.empty())
        return L"";
    int n = MultiByteToWideChar(CP_UTF8, 0, s.c_str(), (int)s.size(), nullptr, 0);
    std::wstring w(n, 0);
    MultiByteToWideChar(CP_UTF8, 0, s.c_str(), (int)s.size(), &w[0], n);
    return w;
}
std::string toUtf8(const std::wstring& w) {
    if (w.empty())
        return "";
    int n = WideCharToMultiByte(CP_UTF8, 0, w.c_str(), (int)w.size(), nullptr, 0, nullptr, nullptr);
    std::string s(n, 0);
    WideCharToMultiByte(CP_UTF8, 0, w.c_str(), (int)w.size(), &s[0], n, nullptr, nullptr);
    return s;
}
std::string toAcp(const std::wstring& w) { // for fopen paths
    if (w.empty())
        return "";
    int n = WideCharToMultiByte(CP_ACP, 0, w.c_str(), (int)w.size(), nullptr, 0, nullptr, nullptr);
    std::string s(n, 0);
    WideCharToMultiByte(CP_ACP, 0, w.c_str(), (int)w.size(), &s[0], n, nullptr, nullptr);
    return s;
}

std::wstring comboText(HWND cb) {
    int i = (int)SendMessageW(cb, CB_GETCURSEL, 0, 0);
    if (i < 0)
        return L"";
    int len = (int)SendMessageW(cb, CB_GETLBTEXTLEN, i, 0);
    std::wstring s(len, 0);
    SendMessageW(cb, CB_GETLBTEXT, i, (LPARAM)&s[0]);
    return s;
}
void comboSelectByText(HWND cb, const std::wstring& t) {
    if (SendMessageW(cb, CB_SELECTSTRING, (WPARAM)-1, (LPARAM)t.c_str()) == CB_ERR)
        SendMessageW(cb, CB_SETCURSEL, 0, 0);
}

} // namespace options::win32
