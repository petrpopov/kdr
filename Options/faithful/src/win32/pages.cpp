// win32/pages.cpp — per-page populate/readback for the four tab pages.
//
// Faithful move of the page helpers from the original monolithic main.cpp: same
// control IDs, messages (CB_*, TBM_*, BST_*), ranges and scales. The only change
// is that the former file-scope globals (g_cfg/g_video/g_mods) are now threaded
// through an AppContext reference.
// UNICODE / _UNICODE are defined by the CMake target (see CMakeLists.txt); not redefined here.
#include <windows.h>
#include <commctrl.h>
#include <algorithm>
#include <cstdio>
#include <cwchar>
#include <string>
#include <vector>

#include "win32/pages.hpp"
#include "win32/win_util.hpp"
#include "win32/debug_log.hpp"
#include "resource.h"

namespace options::win32 {

// ---- data tables (public: shared with main_dialog for the tab layout) ----
// [ДИЗ 0x40595f..0x4059ab] the original inserts tabs in the order «Видео» (0x40d4c0),
// «Управление» (0x40d4c8), «Игра» (0x40d4d4), «Модификации» (0x40d4dc) — TCM_INSERTITEM
// (0x1307) indexes 0..3; a «Моды» string does not exist in the binary.
const int kPages[] = {IDD_VIDEO, IDD_INPUT, IDD_GAME, IDD_MOD};
const wchar_t* kTabs[] = {L"Видео", L"Управление", L"Игра", L"Модификации"};
// kNPages is defined inline constexpr in pages.hpp (single source of truth).

// ---- simple controls: data-driven checkbox / trackbar bindings (file-local) ----
namespace {

enum Kind { CHECK, TRK_I, TRK_F };
struct Bind {
    int page;
    int ctrl;
    const char* key;
    Kind kind;
};

// clang-format off
const Bind kBinds[] = {
    { IDD_VIDEO, IDC_VID_WINDOWED,       "system.video.windowed",        CHECK },
    { IDD_VIDEO, IDC_VID_MIPMAP,         "system.video.mipmap",          CHECK },
    { IDD_VIDEO, IDC_VID_TRIPLE,         "system.video.triple",          CHECK },
    { IDD_VIDEO, IDC_VID_COMPRESS,       "system.video.usecompressing",  CHECK },
    { IDD_VIDEO, IDC_VID_TLOPT,          "system.video.tl_optimization", CHECK },
    { IDD_VIDEO, IDC_VID_LIGHTMAPS,      "system.video.lightmaps",       CHECK },
    { IDD_VIDEO, IDC_VID_REFLECTION,     "system.video.reflection",      CHECK },
    { IDD_VIDEO, IDC_VID_INTEL,          "system.video.intel",           CHECK },
    { IDD_VIDEO, IDC_VID_TEXQUALITY,     "system.video.texquality",      TRK_I },
    { IDD_VIDEO, IDC_VID_GAMMA,          "system.video.gamma",           TRK_F },
    { IDD_VIDEO, IDC_VID_EFFECTSQUALITY, "system.video.effectsquality",  TRK_F },
    { IDD_VIDEO, IDC_VID_SHADOWQUALITY,  "system.video.shadowquality",   TRK_I },
    { IDD_GAME,  IDC_GAME_ANIMSPEED,     "game.anispeed",                TRK_F },
    { IDD_GAME,  IDC_GAME_CAMERASPEED,   "game.camera_speed",            TRK_F },
    { IDD_GAME,  IDC_GAME_BACKGROUND,    "game.environment",             CHECK },
    { IDD_GAME,  IDC_GAME_DYNLIGHTS,     "game.dynamic_lights",          CHECK },
    { IDD_GAME,  IDC_GAME_MARKPATH,      "game.mark_path",               CHECK },
    { IDD_GAME,  IDC_GAME_LANDINGZONE,   "game.mark_lands",              CHECK },
    { IDD_GAME,  IDC_GAME_TRANSITIONZONE,"game.mark_exit_zone",          CHECK },
    { IDD_GAME,  IDC_GAME_REACHABLE,     "game.mark_wave_front",         CHECK },
    { IDD_GAME,  IDC_GAME_FOOTPRINTS,    "game.marks_on_walls",          CHECK },
    { IDD_GAME,  IDC_GAME_ASSISTANT,     "game.helper",                  CHECK },
    { IDD_INPUT, IDC_INP_SENSITIVITY,    "system.input.sensitivity",     TRK_F },
};
// clang-format on
const int kNBinds = (int)(sizeof(kBinds) / sizeof(kBinds[0]));
const float TRK_F_SCALE = 100.0f;

} // namespace

// ---- Video page ----
int currentDriver(const AppContext& app, HWND page) {
    int i = (int)SendMessageW(GetDlgItem(page, IDC_VID_DRIVER), CB_GETCURSEL, 0, 0);
    return (i < 0 || i >= (int)app.video.size()) ? 0 : i;
}
void populateVideoModes(AppContext& app, HWND page, int driverIndex) {
    if (app.video.empty())
        return;
    const options::win32::VideoDriver& d = app.video[driverIndex];
    HWND dev = GetDlgItem(page, IDC_VID_DEVICE);
    HWND res = GetDlgItem(page, IDC_VID_RESOLUTION);
    HWND bpp = GetDlgItem(page, IDC_VID_BPP);
    HWND frq = GetDlgItem(page, IDC_VID_FREQ);
    for (HWND c : {dev, res, bpp, frq})
        SendMessageW(c, CB_RESETCONTENT, 0, 0);

    for (const auto& v : d.devices)
        SendMessageW(dev, CB_ADDSTRING, 0, (LPARAM)v.name.c_str());
    SendMessageW(dev, CB_SETCURSEL,
                 std::min(app.cfg.getInt("system.video.device"), (int)d.devices.size() - 1), 0);

    std::vector<std::wstring> seenR, seenB, seenF;
    for (const auto& m : d.modes) {
        wchar_t s[32];
        wsprintfW(s, L"%dx%d", m.w, m.h);
        if (std::find(seenR.begin(), seenR.end(), s) == seenR.end()) {
            seenR.push_back(s);
            SendMessageW(res, CB_ADDSTRING, 0, (LPARAM)s);
        }
        wsprintfW(s, L"%d", m.bpp);
        if (m.bpp && std::find(seenB.begin(), seenB.end(), s) == seenB.end()) {
            seenB.push_back(s);
            SendMessageW(bpp, CB_ADDSTRING, 0, (LPARAM)s);
        }
        wsprintfW(s, L"%d", m.freq);
        if (m.freq && std::find(seenF.begin(), seenF.end(), s) == seenF.end()) {
            seenF.push_back(s);
            SendMessageW(frq, CB_ADDSTRING, 0, (LPARAM)s);
        }
    }
    wchar_t cur[32];
    wsprintfW(cur, L"%dx%d", app.cfg.getInt("system.video.width", 1024),
              app.cfg.getInt("system.video.height", 768));
    comboSelectByText(res, cur);
    wsprintfW(cur, L"%d", app.cfg.getInt("system.video.bpp", 16));
    comboSelectByText(bpp, cur);
    wsprintfW(cur, L"%d", app.cfg.getInt("system.video.freq", 85));
    comboSelectByText(frq, cur);
}
static void fillVideoPage(AppContext& app, HWND page) {
    HWND drvc = GetDlgItem(page, IDC_VID_DRIVER);
    SendMessageW(drvc, CB_RESETCONTENT, 0, 0);
    for (const auto& d : app.video)
        SendMessageW(drvc, CB_ADDSTRING, 0, (LPARAM)d.name.c_str());
    int drv = app.cfg.getInt("system.video.driver");
    if (drv < 0 || drv >= (int)app.video.size())
        drv = 0;
    SendMessageW(drvc, CB_SETCURSEL, drv, 0);
    populateVideoModes(app, page, drv);
}
static void readVideoPage(AppContext& app, HWND page) {
    app.cfg.setInt("system.video.driver",
                   (int)SendMessageW(GetDlgItem(page, IDC_VID_DRIVER), CB_GETCURSEL, 0, 0));
    app.cfg.setInt("system.video.device",
                   (int)SendMessageW(GetDlgItem(page, IDC_VID_DEVICE), CB_GETCURSEL, 0, 0));
    int w = 0, h = 0;
    if (swscanf(comboText(GetDlgItem(page, IDC_VID_RESOLUTION)).c_str(), L"%dx%d", &w, &h) == 2 &&
        w && h) {
        app.cfg.setInt("system.video.width", w);
        app.cfg.setInt("system.video.height", h);
    }
    app.cfg.setInt("system.video.bpp", _wtoi(comboText(GetDlgItem(page, IDC_VID_BPP)).c_str()));
    app.cfg.setInt("system.video.freq", _wtoi(comboText(GetDlgItem(page, IDC_VID_FREQ)).c_str()));
}

// ---- Mod page ----
void showModInfo(AppContext& app, HWND page, int index) {
    if (index < 0 || index >= (int)app.mods.size())
        return;
    SetDlgItemTextW(page, IDC_MOD_AUTHOR, toWide(app.mods[index].author).c_str());
    SetDlgItemTextW(page, IDC_MOD_DESC, toWide(app.mods[index].desc).c_str());
}
static void fillModPage(AppContext& app, HWND page) {
    HWND cb = GetDlgItem(page, IDC_MOD_LIST);
    SendMessageW(cb, CB_RESETCONTENT, 0, 0);
    int sel = 0;
    for (int i = 0; i < (int)app.mods.size(); ++i) {
        SendMessageW(cb, CB_ADDSTRING, 0, (LPARAM)toWide(app.mods[i].name).c_str());
        if (app.mods[i].dir == app.cfg.getStr("game.mod"))
            sel = i;
    }
    SendMessageW(cb, CB_SETCURSEL, sel, 0);
    showModInfo(app, page, sel);
}
static void readModPage(AppContext& app, HWND page) {
    int i = (int)SendMessageW(GetDlgItem(page, IDC_MOD_LIST), CB_GETCURSEL, 0, 0);
    if (i >= 0 && i < (int)app.mods.size())
        app.cfg.setStr("game.mod", app.mods[i].dir);
}

// ---- Game page: difficulty combo (game.type) ----
// [ДИЗ] original sub_405130 fills FOUR items: CB_ADDSTRING(0x143) x4 with the strings at
// 0x40d404/0x40d420/0x40d438/0x40d450 (xrefs 0x4051cd/0x4051df/0x4051f0/0x405201):
// «Розовый мир (наилегчайший)», «Жизнь в раю (легкий)», «Реальность (нормальный)»,
// «Герои умирают первыми (тяжелый)» => game.type ∈ 0..3, default 2 (golden defaults/case0).
inline constexpr int kNDifficulty = 4;
static void fillDifficulty(AppContext& app, HWND page) {
    HWND cb = GetDlgItem(page, IDC_GAME_DIFFICULTY);
    SendMessageW(cb, CB_RESETCONTENT, 0, 0);
    for (const wchar_t* s : {L"Розовый мир (наилегчайший)", L"Жизнь в раю (легкий)",
                             L"Реальность (нормальный)", L"Герои умирают первыми (тяжелый)"})
        SendMessageW(cb, CB_ADDSTRING, 0, (LPARAM)s);
    // [ДИЗ] sub_405300 tail: plain CB_SETCURSEL(0x14E) with the raw config value, no clamping.
    SendMessageW(cb, CB_SETCURSEL, app.cfg.getInt("game.type", 2), 0);
}

// ---- generic checkbox/trackbar populate & readback ----
static void populateBinds(AppContext& app, HWND page, int dlgId) {
    for (int i = 0; i < kNBinds; ++i) {
        const Bind& b = kBinds[i];
        if (b.page != dlgId)
            continue;
        HWND c = GetDlgItem(page, b.ctrl);
        if (!c)
            continue;
        if (b.kind == CHECK) {
            CheckDlgButton(page, b.ctrl, app.cfg.getInt(b.key) ? BST_CHECKED : BST_UNCHECKED);
        } else if (b.kind == TRK_I) {
            SendMessageW(c, TBM_SETRANGE, TRUE, MAKELONG(0, 10));
            SendMessageW(c, TBM_SETPOS, TRUE, app.cfg.getInt(b.key));
        } else { // TRK_F
            SendMessageW(c, TBM_SETRANGE, TRUE, MAKELONG(0, (int)(4 * TRK_F_SCALE)));
            SendMessageW(c, TBM_SETPOS, TRUE, (int)(app.cfg.getFloat(b.key) * TRK_F_SCALE));
        }
    }
}
static void readbackBinds(AppContext& app, HWND page, int dlgId) {
    for (int i = 0; i < kNBinds; ++i) {
        const Bind& b = kBinds[i];
        if (b.page != dlgId)
            continue;
        HWND c = GetDlgItem(page, b.ctrl);
        if (!c)
            continue;
        if (b.kind == CHECK)
            app.cfg.setInt(b.key, IsDlgButtonChecked(page, b.ctrl) == BST_CHECKED ? 1 : 0);
        else if (b.kind == TRK_I)
            app.cfg.setInt(b.key, (int)SendMessageW(c, TBM_GETPOS, 0, 0));
        else
            app.cfg.setFloat(b.key, (float)SendMessageW(c, TBM_GETPOS, 0, 0) / TRK_F_SCALE);
    }
}

void populatePage(AppContext& app, HWND page, int dlgId) {
    traceLogf("populatePage %d: begin", dlgId);
    populateBinds(app, page, dlgId);
    if (dlgId == IDD_VIDEO)
        fillVideoPage(app, page);
    else if (dlgId == IDD_MOD)
        fillModPage(app, page);
    else if (dlgId == IDD_GAME)
        fillDifficulty(app, page);
    traceLogf("populatePage %d: end", dlgId);
}
void readbackPage(AppContext& app, HWND page, int dlgId) {
    readbackBinds(app, page, dlgId);
    if (dlgId == IDD_VIDEO)
        readVideoPage(app, page);
    else if (dlgId == IDD_MOD)
        readModPage(app, page);
    else if (dlgId == IDD_GAME) {
        // [ДИЗ] the original's ONLY game.type write is sub_404EA0's WM_COMMAND branch for
        // ctrl 1019 on notification 1 (CBN_SELENDOK): CB_GETCURSEL(0x147) of a selection the
        // user just made, so the stored value is always a valid 0..3. There is no OK-time
        // readback of game.type => a failed/out-of-range CB_GETCURSEL (CB_ERR = -1, e.g. a
        // config game.type beyond the item count where CB_SETCURSEL missed) must KEEP the
        // previous config value, never write -1 (config corruption).
        int i = (int)SendMessageW(GetDlgItem(page, IDC_GAME_DIFFICULTY), CB_GETCURSEL, 0, 0);
        if (i >= 0 && i < kNDifficulty)
            app.cfg.setInt("game.type", i);
    }
}

} // namespace options::win32
