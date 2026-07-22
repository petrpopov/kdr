#include "core/mask.hpp"
#include <regex>

namespace mllfs {
namespace {

// The exact character class the original mask_regex expands '*'/'?' into (from the
// mask_regex ctor). Written so it is valid verbatim inside an ECMAScript bracket
// expression: '^' sits mid-class (literal) and '-' is last (literal).
const char* kWildClass = "[a-zA-Z0-9_`~!@#$%^&.{}() -]";

// Regex metacharacters the original escapes (group 1 of its translation regex).
bool isEscaped(char c) {
    switch (c) {
        case '[': case ']': case '\\': case '+': case '{': case '}':
        case '|': case '^': case '.': case '-': case '$':
            return true;
        default: return false;
    }
}

} // namespace

Mask::Mask(const std::string& mask) {
    std::string re;
    for (std::size_t i = 0; i < mask.size();) {
        char c = mask[i];
        if (c == '*') {                       // a run of one-or-more '*'
            re += kWildClass; re += '*';
            while (i < mask.size() && mask[i] == '*') ++i;
        } else if (c == '?') {                // a single wildcard char
            re += kWildClass; ++i;
        } else if (isEscaped(c)) {
            re += '\\'; re += c; ++i;
        } else {
            re += c; ++i;
        }
    }
    pattern_ = re;
    try {
        std::regex probe(pattern_, std::regex::ECMAScript);
        (void)probe;
        valid_ = true;
    } catch (const std::regex_error&) {
        valid_ = false;
    }
}

bool Mask::matches(const std::string& name) const {
    if (!valid_) return false;
    try {
        std::regex re(pattern_, std::regex::ECMAScript);
        return std::regex_match(name, re);
    } catch (const std::regex_error&) {
        return false;
    }
}

} // namespace mllfs
