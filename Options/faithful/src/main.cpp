// main.cpp — Options entry point (startup, enumerate, load, run dialog, launch game).
// UNICODE / _UNICODE are defined by the CMake target (see CMakeLists.txt); not redefined here.
#include <windows.h>
#include <commctrl.h>
#include <shlobj.h>
#include <string>

#include "win32/app_context.hpp"
#include "win32/debug_log.hpp"
#include "win32/main_dialog.hpp"
#include "win32/video_enum.hpp"
#include "win32/win_util.hpp"

int WINAPI WinMain(HINSTANCE hInst, HINSTANCE, LPSTR, int) {
    using namespace options::win32;

    AppContext app;
    app.hInst = hInst;
    app.selftest = selftestEnabled();

    INITCOMMONCONTROLSEX ic = {sizeof(ic), ICC_TAB_CLASSES | ICC_BAR_CLASSES};
    InitCommonControlsEx(&ic);

    wchar_t dir[MAX_PATH];
    GetCurrentDirectoryW(MAX_PATH, dir);
    app.dir = dir;

    // config path = %APPDATA%\KDRemaster\system.cfg  (sub_406560 + "KDRemaster")
    wchar_t appdata[MAX_PATH] = L"";
    SHGetFolderPathW(nullptr, CSIDL_APPDATA, nullptr, 0, appdata);
    std::wstring cfgDir = std::wstring(appdata) + L"\\KDRemaster";
    CreateDirectoryW(cfgDir.c_str(), nullptr);
    app.cfgPath = toAcp(cfgDir + L"\\system.cfg");

    traceLog("WinMain: enumerating video...");
    app.video = enumerateVideo();
    traceLogf("WinMain: video drivers=%d", (int)app.video.size());
    app.mods = options::scanMods(toUtf8(app.dir));
    traceLogf("WinMain: mods=%d", (int)app.mods.size());

    app.cfg.loadDefaults();
    app.cfg.load(app.cfgPath);
    traceLog("WinMain: config loaded, opening dialog");

    runOptionsDialog(app);
    traceLog("WinMain: dialog closed");

    if (app.launch)
        ShellExecuteW(nullptr, L"open", L"kdgame.exe", nullptr, app.dir.c_str(), SW_SHOW);
    return 0;
}
