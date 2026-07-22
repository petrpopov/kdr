// Links mllfs_core and exercises a trivial path through it — proves the native core
// library builds & links.
#include "core/fs_path.hpp"
int main() {
    mllfs::FsPath p("A/B");
    return p.length() == 2 ? 0 : 1;
}
