#include "core/fs_path.hpp"

namespace mllfs {

void FsPath::analyze(const std::string& raw) {
    parts_.clear();
    std::string s = raw;

    // 1. lowercase (ASCII / "C" locale, as the original's ctype<char>::tolower facet);
    //    bytes >= 0x80 (CP1251 Cyrillic) are left untouched, matching the C locale.
    for (char& c : s)
        if (c >= 'A' && c <= 'Z') c = static_cast<char>(c - 'A' + 'a');
    // 2. backslash -> forward slash
    for (char& c : s)
        if (c == '\\') c = '/';
    // 3. strip one leading '/'
    if (!s.empty() && s.front() == '/') s.erase(s.begin());
    // 4. strip one trailing '/'
    if (!s.empty() && s.back() == '/') s.pop_back();
    // 5. split on '/' into components (empty segments from '//' are kept, as the
    //    original does no collapsing)
    if (s.empty()) return;
    std::size_t start = 0;
    while (true) {
        std::size_t slash = s.find('/', start);
        if (slash == std::string::npos) { parts_.push_back(s.substr(start)); break; }
        parts_.push_back(s.substr(start, slash - start));
        start = slash + 1;
    }
}

std::string FsPath::toStr() const {
    std::string out;
    for (std::size_t i = 0; i < parts_.size(); ++i) {
        if (i) out += '/';
        out += parts_[i];
    }
    return out;
}

void FsPath::popFront() {
    if (!parts_.empty()) parts_.erase(parts_.begin());
}
void FsPath::popBack() {
    if (!parts_.empty()) parts_.pop_back();
}

} // namespace mllfs
