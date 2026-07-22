#pragma once
#include <string>
#include <vector>

namespace mllfs {

// Mirrors mll::fs::fs_path: a filesystem path normalized into '/'-separated
// components. Normalization (from fs_path::analyzeRawData, see recon/RECON.md):
//   1. lowercase everything,
//   2. replace every '\' with '/',
//   3. strip one leading '/', then one trailing '/',
//   4. split the remainder on '/' into components.
// No '.'/'..' collapsing is performed (the original does none).
class FsPath {
public:
    FsPath() = default;
    explicit FsPath(const std::string& raw) { analyze(raw); }

    const std::vector<std::string>& components() const { return parts_; }
    std::size_t length() const { return parts_.size(); }
    bool empty() const { return parts_.empty(); }

    // Join the components back with '/'. == fs_path::to_str.
    std::string toStr() const;

    const std::string& front() const { return parts_.front(); }
    const std::string& back() const { return parts_.back(); }
    void popFront();
    void popBack();
    void clear() { parts_.clear(); }

private:
    void analyze(const std::string& raw);
    std::vector<std::string> parts_;
};

} // namespace mllfs
