// core/mod_scan.hpp — scan the Mods\ directory (platform-free; UTF-8 strings).
#pragma once

#include <string>
#include <vector>

namespace options {

/// @brief One entry in the mods list. All text is UTF-8.
/// @note Reimpl of the record built by ModPageDlg's scan (sub_408380).
struct ModInfo {
    std::string dir;     ///< folder name, stored into game.mod; empty = "no mod"
    std::string name;    ///< display name from info.txt (or folder name)
    std::string author;
    std::string desc;
};

/// @brief Scan `<baseDir>/Mods/*` for subfolders with info.txt (`key = "value"`, CP1251).
///        Always returns a leading "no mod" entry first.
/// @param baseDir game/exe directory (UTF-8).
/// @note Reimpl of sub_408380 @ 0x408380. Uses std::filesystem so it builds natively.
std::vector<ModInfo> scanMods(const std::string& baseDir);

}  // namespace options
