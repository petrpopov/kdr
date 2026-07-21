// win32/win_util.hpp — small Win32 helpers: UTF conversions + combo-box utilities.
#pragma once

#include <windows.h>
#include <string>

namespace options::win32 {

std::wstring toWide(const std::string& utf8);   ///< UTF-8  -> UTF-16
std::string  toUtf8(const std::wstring& w);      ///< UTF-16 -> UTF-8
std::string  toAcp (const std::wstring& w);      ///< UTF-16 -> ANSI (for CRT fopen paths)

/// @brief Text of the currently-selected combo item (empty if none).
std::wstring comboText(HWND combo);
/// @brief Select the item whose text matches @p text, else fall back to index 0.
void comboSelectByText(HWND combo, const std::wstring& text);

}  // namespace options::win32
