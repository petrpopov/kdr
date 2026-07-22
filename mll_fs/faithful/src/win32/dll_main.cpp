// Minimal DLL entry point for the faithful mll_fs.dll facade. The VFS logic lives in
// mllfs_api / core; this just satisfies the Windows loader.
#include <windows.h>

BOOL WINAPI DllMain(HINSTANCE, DWORD reason, LPVOID) {
    (void)reason;
    return TRUE;
}
