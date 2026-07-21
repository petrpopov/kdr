// modscan.cpp — reimplementation of Options.exe ModPageDlg mod scan (sub_408380).
#include "modscan.h"

#include <windows.h>
#include <cstdio>
#include <vector>

static std::wstring cp1251(const std::string& s) {   // info.txt values are CP1251
    if (s.empty()) return L"";
    int n = MultiByteToWideChar(1251, 0, s.c_str(), (int)s.size(), nullptr, 0);
    std::wstring w(n, 0);
    MultiByteToWideChar(1251, 0, s.c_str(), (int)s.size(), &w[0], n);
    return w;
}

// Parse info.txt lines of the form:  key = "value"  (spaces/'=' optional).
static void parseInfo(const std::wstring& path, ModInfo& m) {
    FILE* f = _wfopen(path.c_str(), L"rb");
    if (!f) return;
    fseek(f, 0, SEEK_END); long sz = ftell(f); fseek(f, 0, SEEK_SET);
    std::vector<char> buf(sz > 0 ? sz + 1 : 1, 0);
    if (sz > 0) { size_t r = fread(buf.data(), 1, sz, f); (void)r; }
    fclose(f);

    const char* p = buf.data();
    const char* end = p + (sz > 0 ? sz : 0);
    while (p < end) {
        while (p < end && (*p == ' ' || *p == '\t' || *p == '\r' || *p == '\n')) ++p;
        const char* ks = p;
        while (p < end && (isalpha((unsigned char)*p) || *p == '_')) ++p;
        std::string key(ks, p);
        while (p < end && *p != '"' && *p != '\n') ++p;   // skip '=' and spaces
        if (p >= end || *p != '"') { while (p < end && *p != '\n') ++p; continue; }
        ++p;
        const char* vs = p;
        while (p < end && *p != '"') ++p;
        std::string val(vs, p);
        if (p < end) ++p;
        if (key == "name") m.name = cp1251(val);
        else if (key == "author") m.author = cp1251(val);
        else if (key == "desc") m.desc = cp1251(val);
    }
}

std::vector<ModInfo> ScanMods(const std::wstring& baseDir) {
    std::vector<ModInfo> mods;
    mods.push_back({L"", L"(без модификации)", L"", L""});   // default entry

    std::wstring root = baseDir + L"\\Mods";
    WIN32_FIND_DATAW fd;
    HANDLE h = FindFirstFileW((root + L"\\*").c_str(), &fd);
    if (h == INVALID_HANDLE_VALUE) return mods;
    do {
        if (!(fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY)) continue;
        if (wcscmp(fd.cFileName, L".") == 0 || wcscmp(fd.cFileName, L"..") == 0) continue;
        ModInfo m;
        m.dir = fd.cFileName;
        parseInfo(root + L"\\" + fd.cFileName + L"\\info.txt", m);
        if (m.name.empty()) m.name = fd.cFileName;   // fall back to folder name
        mods.push_back(m);
    } while (FindNextFileW(h, &fd));
    FindClose(h);
    return mods;
}
