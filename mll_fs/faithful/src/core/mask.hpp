#pragma once
#include <regex>
#include <string>

namespace mllfs {

// Mirrors mll::fs::mask_regex: a DOS-style file mask ('*', '?') matched against a
// name. Translation (from the mask_regex ctor, see recon/RECON.md):
//   - a regex metachar [ ] \ + { } | ^ . - $  is escaped,
//   - a run of one-or-more '*'  ->  [a-zA-Z0-9_`~!@#$%^&.{}() -]*
//   - a single '?'              ->  [a-zA-Z0-9_`~!@#$%^&.{}() -]
// So '*'/'?' match only that restricted class (notably NOT '/'), and matching is
// effectively case-insensitive (fs_path lowercases before it reaches here).
class Mask {
public:
    explicit Mask(const std::string& mask);

    bool isValid() const { return valid_; }             // == mask_regex::is_valid
    bool matches(const std::string& name) const;

private:
    std::regex regex_;      // compiled once at construction
    bool valid_ = true;
};

} // namespace mllfs
