// modscan.h — scan the Mods\ directory (faithful to sub_408380)
#pragma once
#include <string>
#include <vector>

struct ModInfo {
    std::wstring dir;     // folder name (stored into game.mod); empty = no mod
    std::wstring name;    // display name from info.txt
    std::wstring author;
    std::wstring desc;
};

// Scan <baseDir>\Mods\* for subfolders with info.txt (key = "value", CP1251).
// Always returns a leading "no mod" entry.
std::vector<ModInfo> ScanMods(const std::wstring& baseDir);
