#include "win32/mllfs_api.hpp"
#include "core/pak_reader.hpp"
#include <stdexcept>

namespace mllfs {
namespace win {

Vfs::Vfs() = default;
Vfs::~Vfs() = default;
Vfs::Vfs(Vfs&&) noexcept = default;
Vfs& Vfs::operator=(Vfs&&) noexcept = default;

bool Vfs::mountPak(const std::string& pakPath, const std::string& password) {
    try {
        mounts_.push_back(std::make_unique<PakReader>(PakReader::openFile(pakPath, password)));
        return true;
    } catch (const std::exception&) {
        return false;
    }
}

bool Vfs::exists(const std::string& name) const {
    for (auto it = mounts_.rbegin(); it != mounts_.rend(); ++it)
        if ((*it)->fileExists(name)) return true;
    return false;
}

std::vector<std::uint8_t> Vfs::read(const std::string& name) const {
    for (auto it = mounts_.rbegin(); it != mounts_.rend(); ++it)
        if ((*it)->fileExists(name)) return (*it)->readFile(name);
    throw std::runtime_error("vfs: entry not found: " + name);
}

} // namespace win
} // namespace mllfs
