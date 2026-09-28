// win32/pages.hpp — per-page populate/readback for the four tab pages.
#pragma once

#include <windows.h>

#include "win32/app_context.hpp"

namespace options::win32 {

/// @brief Load config values into a page's controls.
void populatePage(AppContext& app, HWND page, int dlgId);
/// @brief Read a page's controls back into config.
void readbackPage(AppContext& app, HWND page, int dlgId);
/// @brief Refresh the device/resolution/bpp/freq combos for the selected driver.
void populateVideoModes(AppContext& app, HWND page, int driverIndex);
/// @brief Current driver index for a video page (clamped to the enumerated set).
int currentDriver(const AppContext& app, HWND page);
/// @brief Update the mod author/description statics for the selected mod.
void showModInfo(AppContext& app, HWND page, int index);

extern const int kPages[];        ///< IDD_VIDEO/INPUT/GAME/MOD in tab order («Видео/Управление/Игра/Модификации»)
extern const wchar_t* kTabs[];    ///< tab captions
inline constexpr int kNPages = 4; ///< tab-page count (single source of truth)

} // namespace options::win32
