// win32/app_context.hpp — shared state for the Options dialog (replaces file globals).
#pragma once

#include <string>
#include <vector>

#include "core/config.hpp"
#include "core/mod_scan.hpp"
#include "win32/video_enum.hpp"

namespace options::win32 {

/// @brief Everything the dialog + page procs need. Owned by WinMain, passed by pointer.
struct AppContext {
    options::Config cfg;
    std::string     cfgPath;    ///< ANSI path for CRT fopen (system.cfg)
    std::wstring    dir;        ///< game/exe working directory
    void*           hInst = nullptr;  ///< HINSTANCE (as void* to keep the header windows.h-light)
    bool            launch = false;
    bool            selftest = false;
    std::vector<VideoDriver>     video;
    std::vector<options::ModInfo> mods;
};

}  // namespace options::win32
