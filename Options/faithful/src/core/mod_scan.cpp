// core/mod_scan.cpp — reimplementation of Options' ModPageDlg mod scan (sub_408380).
#include "core/mod_scan.hpp"

#include <algorithm>
#include <cctype>
#include <filesystem>
#include <fstream>
#include <sstream>

namespace fs = std::filesystem;

namespace options {
namespace {

// CP1251 0x80..0xFF -> Unicode code point (0xFFFD = undefined).
// clang-format off
constexpr unsigned short kCp1251[128] = {
    0x0402, 0x0403, 0x201A, 0x0453, 0x201E, 0x2026, 0x2020, 0x2021,
    0x20AC, 0x2030, 0x0409, 0x2039, 0x040A, 0x040C, 0x040B, 0x040F,
    0x0452, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0xFFFD, 0x2122, 0x0459, 0x203A, 0x045A, 0x045C, 0x045B, 0x045F,
    0x00A0, 0x040E, 0x045E, 0x0408, 0x00A4, 0x0490, 0x00A6, 0x00A7,
    0x0401, 0x00A9, 0x0404, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x0407,
    0x00B0, 0x00B1, 0x0406, 0x0456, 0x0491, 0x00B5, 0x00B6, 0x00B7,
    0x0451, 0x2116, 0x0454, 0x00BB, 0x0458, 0x0405, 0x0455, 0x0457,
    0x0410, 0x0411, 0x0412, 0x0413, 0x0414, 0x0415, 0x0416, 0x0417,
    0x0418, 0x0419, 0x041A, 0x041B, 0x041C, 0x041D, 0x041E, 0x041F,
    0x0420, 0x0421, 0x0422, 0x0423, 0x0424, 0x0425, 0x0426, 0x0427,
    0x0428, 0x0429, 0x042A, 0x042B, 0x042C, 0x042D, 0x042E, 0x042F,
    0x0430, 0x0431, 0x0432, 0x0433, 0x0434, 0x0435, 0x0436, 0x0437,
    0x0438, 0x0439, 0x043A, 0x043B, 0x043C, 0x043D, 0x043E, 0x043F,
    0x0440, 0x0441, 0x0442, 0x0443, 0x0444, 0x0445, 0x0446, 0x0447,
    0x0448, 0x0449, 0x044A, 0x044B, 0x044C, 0x044D, 0x044E, 0x044F,
};
// clang-format on

/// @brief Decode a CP1251 byte string to UTF-8.
std::string cp1251ToUtf8(const std::string& s) {
    std::string out;
    out.reserve(s.size());
    for (unsigned char c : s) {
        unsigned cp = (c < 0x80) ? c : kCp1251[c - 0x80];
        if (cp < 0x80) {
            out.push_back(static_cast<char>(cp));
        } else if (cp < 0x800) {
            out.push_back(static_cast<char>(0xC0 | (cp >> 6)));
            out.push_back(static_cast<char>(0x80 | (cp & 0x3F)));
        } else {
            out.push_back(static_cast<char>(0xE0 | (cp >> 12)));
            out.push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3F)));
            out.push_back(static_cast<char>(0x80 | (cp & 0x3F)));
        }
    }
    return out;
}

/// @brief Parse info.txt lines of the form `key = "value"` (spaces/'=' optional).
void parseInfo(const fs::path& path, ModInfo& m) {
    std::ifstream f(path, std::ios::binary);
    if (!f)
        return;
    std::ostringstream ss;
    ss << f.rdbuf();
    const std::string buf = ss.str();

    const char* p = buf.data();
    const char* end = p + buf.size();
    while (p < end) {
        while (p < end && (*p == ' ' || *p == '\t' || *p == '\r' || *p == '\n'))
            ++p;
        const char* ks = p;
        while (p < end && (std::isalpha((unsigned char)*p) || *p == '_'))
            ++p;
        std::string key(ks, p);
        while (p < end && *p != '"' && *p != '\n')
            ++p; // skip '=' and spaces
        if (p >= end || *p != '"') {
            while (p < end && *p != '\n')
                ++p;
            continue;
        }
        ++p;
        const char* vs = p;
        while (p < end && *p != '"')
            ++p;
        std::string val(vs, p);
        if (p < end)
            ++p;
        if (key == "name")
            m.name = cp1251ToUtf8(val);
        else if (key == "author")
            m.author = cp1251ToUtf8(val);
        else if (key == "desc")
            m.desc = cp1251ToUtf8(val);
    }
}

} // namespace

std::vector<ModInfo> scanMods(const std::string& baseDir) {
    std::vector<ModInfo> mods;
    // Leading "no mod" entry. [ДИЗ] label string `<нет>` @0x40d758, xref @0x408449 inside the
    // mod scan (sub_408380) — the original never had "(без модификации)".
    mods.push_back({"", "<нет>", "", ""});

    std::error_code ec;
    const fs::path root = fs::u8path(baseDir) / "Mods";
    if (!fs::is_directory(root, ec))
        return mods;

    std::vector<fs::directory_entry> entries;
    for (const auto& e : fs::directory_iterator(root, ec))
        if (e.is_directory(ec))
            entries.push_back(e);
    // Deterministic order (FindFirstFile returns sorted on NTFS; match it).
    std::sort(entries.begin(), entries.end(),
              [](const fs::directory_entry& a, const fs::directory_entry& b) {
                  return a.path().filename().u8string() < b.path().filename().u8string();
              });

    for (const auto& e : entries) {
        ModInfo m;
        m.dir = e.path().filename().u8string();
        parseInfo(e.path() / "info.txt", m);
        if (m.name.empty())
            m.name = m.dir; // fall back to folder name
        mods.push_back(std::move(m));
    }
    return mods;
}

} // namespace options
