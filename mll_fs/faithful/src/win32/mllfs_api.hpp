#pragma once
#include <cstdint>
#include <memory>
#include <string>
#include <vector>

namespace mllfs {
class PakReader;
}

namespace mllfs {
namespace win {

// A minimal reimplemented VFS facade over the portable core — the Windows-side shape
// of mll::fs::system (mount paks, query, read). This is a CLEAN C++ API, NOT the
// original STLport-mangled export ABI (see the faithful README, "Not yet faithful").
class Vfs {
public:
    Vfs();
    ~Vfs();
    Vfs(Vfs&&) noexcept;
    Vfs& operator=(Vfs&&) noexcept;

    // Mount a .pak. Later mounts shadow earlier ones for the same entry name.
    // Returns false if the archive can't be opened/parsed.
    bool mountPak(const std::string& pakPath, const std::string& password);

    bool exists(const std::string& name) const;                 // non-dir entry present?
    std::vector<std::uint8_t> read(const std::string& name) const; // throws if not found

private:
    std::vector<std::unique_ptr<PakReader>> mounts_;
};

} // namespace win
} // namespace mllfs
