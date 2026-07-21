// main.cpp — reconstructed Options.exe (Paradise Cracked / Власть Закона config tool)
//
// Unicode 32-bit build. Faithful behaviour:
//  - settings store + system.cfg load/save (config.cpp, exact schema from sub_407C20).
//  - config path = %APPDATA%\KDRemaster\system.cfg  (sub_406560 + "KDRemaster").
//  - main dialog hosts a tab control with Video/Game/Input/Mod child page dialogs.
//  - Video combos populated by real DirectDraw7/Direct3D7 enumeration (video_enum.cpp).
//  - Mod page populated by a real Mods\ scan reading info.txt (core/mod_scan.cpp).
//  - Apply -> save, Launch -> save + run game, Cancel -> exit.
#define UNICODE
#define _UNICODE
#include <windows.h>
#include <commctrl.h>
#include <shlobj.h>
#include <algorithm>
#include <cstdio>
#include <cwchar>
#include <string>
#include <vector>

#include "resource.h"
#include "core/config.hpp"
#include "win32/video_enum.hpp"
#include "core/mod_scan.hpp"

// --- lightweight trace log, only active when OPT_SELFTEST is set (debugging aid).
static void dbg(const char* m) {
    static int on = -1;
    if (on < 0) on = GetEnvironmentVariableW(L"OPT_SELFTEST", nullptr, 0) > 0 ? 1 : 0;
    if (!on) return;
    if (FILE* f = fopen("options_debug.log", "a")) { fputs(m, f); fputc('\n', f); fclose(f); }
}
static void dbgf(const char* fmt, int a) {
    char b[128]; _snprintf(b, sizeof(b), fmt, a); dbg(b);
}

static options::Config g_cfg;
static std::string g_cfgPath;              // ANSI path for CRT fopen (config.cpp)
static std::wstring g_dir;                 // game/exe working directory
static HINSTANCE   g_hInst;
static bool        g_launch = false;
static bool        g_selftest = false;   // OPT_SELFTEST=1: headless exercise of the UI
static std::vector<options::win32::VideoDriver> g_video;   // enumerated once at startup
static std::vector<options::ModInfo> g_mods;

static std::wstring towide(const std::string& s) {
    if (s.empty()) return L"";
    int n = MultiByteToWideChar(CP_UTF8, 0, s.c_str(), (int)s.size(), nullptr, 0);
    std::wstring w(n, 0); MultiByteToWideChar(CP_UTF8, 0, s.c_str(), (int)s.size(), &w[0], n);
    return w;
}
static std::string toutf8(const std::wstring& w) {
    if (w.empty()) return "";
    int n = WideCharToMultiByte(CP_UTF8, 0, w.c_str(), (int)w.size(), nullptr, 0, nullptr, nullptr);
    std::string s(n, 0); WideCharToMultiByte(CP_UTF8, 0, w.c_str(), (int)w.size(), &s[0], n, nullptr, nullptr);
    return s;
}
static std::string toacp(const std::wstring& w) {   // for fopen paths
    if (w.empty()) return "";
    int n = WideCharToMultiByte(CP_ACP, 0, w.c_str(), (int)w.size(), nullptr, 0, nullptr, nullptr);
    std::string s(n, 0); WideCharToMultiByte(CP_ACP, 0, w.c_str(), (int)w.size(), &s[0], n, nullptr, nullptr);
    return s;
}

// ---- simple controls: data-driven checkbox / trackbar bindings ----
enum Kind { CHECK, TRK_I, TRK_F };
struct Bind { int page; int ctrl; const char* key; Kind kind; };

static const int     kPages[] = { IDD_VIDEO, IDD_GAME, IDD_INPUT, IDD_MOD };
static const wchar_t* kTabs[] = { L"Видео", L"Игра", L"Управление", L"Моды" };
static const int      kNPages = 4;

static const Bind kBinds[] = {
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
static const int   kNBinds     = (int)(sizeof(kBinds) / sizeof(kBinds[0]));
static const float TRK_F_SCALE = 100.0f;

static std::wstring comboText(HWND cb) {
    int i = (int)SendMessageW(cb, CB_GETCURSEL, 0, 0);
    if (i < 0) return L"";
    int len = (int)SendMessageW(cb, CB_GETLBTEXTLEN, i, 0);
    std::wstring s(len, 0);
    SendMessageW(cb, CB_GETLBTEXT, i, (LPARAM)&s[0]);
    return s;
}
static void comboSelectByText(HWND cb, const std::wstring& t) {
    if (SendMessageW(cb, CB_SELECTSTRING, (WPARAM)-1, (LPARAM)t.c_str()) == CB_ERR)
        SendMessageW(cb, CB_SETCURSEL, 0, 0);
}

// ---- Video page ----
static int curDriver(HWND page) {
    int i = (int)SendMessageW(GetDlgItem(page, IDC_VID_DRIVER), CB_GETCURSEL, 0, 0);
    return (i < 0 || i >= (int)g_video.size()) ? 0 : i;
}
static void fillVideoDependent(HWND page, int drv) {
    if (g_video.empty()) return;
    const options::win32::VideoDriver& d = g_video[drv];
    HWND dev = GetDlgItem(page, IDC_VID_DEVICE);
    HWND res = GetDlgItem(page, IDC_VID_RESOLUTION);
    HWND bpp = GetDlgItem(page, IDC_VID_BPP);
    HWND frq = GetDlgItem(page, IDC_VID_FREQ);
    for (HWND c : {dev, res, bpp, frq}) SendMessageW(c, CB_RESETCONTENT, 0, 0);

    for (const auto& v : d.devices) SendMessageW(dev, CB_ADDSTRING, 0, (LPARAM)v.name.c_str());
    SendMessageW(dev, CB_SETCURSEL,
                 std::min(g_cfg.getInt("system.video.device"), (int)d.devices.size() - 1), 0);

    std::vector<std::wstring> seenR, seenB, seenF;
    for (const auto& m : d.modes) {
        wchar_t s[32];
        wsprintfW(s, L"%dx%d", m.w, m.h);
        if (std::find(seenR.begin(), seenR.end(), s) == seenR.end()) {
            seenR.push_back(s); SendMessageW(res, CB_ADDSTRING, 0, (LPARAM)s);
        }
        wsprintfW(s, L"%d", m.bpp);
        if (m.bpp && std::find(seenB.begin(), seenB.end(), s) == seenB.end()) {
            seenB.push_back(s); SendMessageW(bpp, CB_ADDSTRING, 0, (LPARAM)s);
        }
        wsprintfW(s, L"%d", m.freq);
        if (m.freq && std::find(seenF.begin(), seenF.end(), s) == seenF.end()) {
            seenF.push_back(s); SendMessageW(frq, CB_ADDSTRING, 0, (LPARAM)s);
        }
    }
    wchar_t cur[32];
    wsprintfW(cur, L"%dx%d", g_cfg.getInt("system.video.width", 1024),
              g_cfg.getInt("system.video.height", 768));
    comboSelectByText(res, cur);
    wsprintfW(cur, L"%d", g_cfg.getInt("system.video.bpp", 16));  comboSelectByText(bpp, cur);
    wsprintfW(cur, L"%d", g_cfg.getInt("system.video.freq", 85)); comboSelectByText(frq, cur);
}
static void fillVideoPage(HWND page) {
    HWND drvc = GetDlgItem(page, IDC_VID_DRIVER);
    SendMessageW(drvc, CB_RESETCONTENT, 0, 0);
    for (const auto& d : g_video) SendMessageW(drvc, CB_ADDSTRING, 0, (LPARAM)d.name.c_str());
    int drv = g_cfg.getInt("system.video.driver");
    if (drv < 0 || drv >= (int)g_video.size()) drv = 0;
    SendMessageW(drvc, CB_SETCURSEL, drv, 0);
    fillVideoDependent(page, drv);
}
static void readVideoPage(HWND page) {
    g_cfg.setInt("system.video.driver", (int)SendMessageW(GetDlgItem(page, IDC_VID_DRIVER), CB_GETCURSEL, 0, 0));
    g_cfg.setInt("system.video.device", (int)SendMessageW(GetDlgItem(page, IDC_VID_DEVICE), CB_GETCURSEL, 0, 0));
    int w = 0, h = 0;
    if (swscanf(comboText(GetDlgItem(page, IDC_VID_RESOLUTION)).c_str(), L"%dx%d", &w, &h) == 2 && w && h) {
        g_cfg.setInt("system.video.width", w);
        g_cfg.setInt("system.video.height", h);
    }
    g_cfg.setInt("system.video.bpp",  _wtoi(comboText(GetDlgItem(page, IDC_VID_BPP)).c_str()));
    g_cfg.setInt("system.video.freq", _wtoi(comboText(GetDlgItem(page, IDC_VID_FREQ)).c_str()));
}

// ---- Mod page ----
static void showModInfo(HWND page, int idx) {
    if (idx < 0 || idx >= (int)g_mods.size()) return;
    SetDlgItemTextW(page, IDC_MOD_AUTHOR, towide(g_mods[idx].author).c_str());
    SetDlgItemTextW(page, IDC_MOD_DESC,   towide(g_mods[idx].desc).c_str());
}
static void fillModPage(HWND page) {
    HWND cb = GetDlgItem(page, IDC_MOD_LIST);
    SendMessageW(cb, CB_RESETCONTENT, 0, 0);
    int sel = 0;
    for (int i = 0; i < (int)g_mods.size(); ++i) {
        SendMessageW(cb, CB_ADDSTRING, 0, (LPARAM)towide(g_mods[i].name).c_str());
        if (g_mods[i].dir == g_cfg.getStr("game.mod")) sel = i;
    }
    SendMessageW(cb, CB_SETCURSEL, sel, 0);
    showModInfo(page, sel);
}
static void readModPage(HWND page) {
    int i = (int)SendMessageW(GetDlgItem(page, IDC_MOD_LIST), CB_GETCURSEL, 0, 0);
    if (i >= 0 && i < (int)g_mods.size())
        g_cfg.setStr("game.mod", g_mods[i].dir);
}

// ---- Game page: difficulty combo (game.type) ----
static void fillDifficulty(HWND page) {
    HWND cb = GetDlgItem(page, IDC_GAME_DIFFICULTY);
    SendMessageW(cb, CB_RESETCONTENT, 0, 0);
    for (const wchar_t* s : {L"Лёгкая", L"Нормальная", L"Сложная"})
        SendMessageW(cb, CB_ADDSTRING, 0, (LPARAM)s);
    SendMessageW(cb, CB_SETCURSEL, g_cfg.getInt("game.type", 2), 0);
}

// ---- generic checkbox/trackbar populate & readback ----
static void populateBinds(HWND page, int dlgId) {
    for (int i = 0; i < kNBinds; ++i) {
        const Bind& b = kBinds[i];
        if (b.page != dlgId) continue;
        HWND c = GetDlgItem(page, b.ctrl);
        if (!c) continue;
        if (b.kind == CHECK) {
            CheckDlgButton(page, b.ctrl, g_cfg.getInt(b.key) ? BST_CHECKED : BST_UNCHECKED);
        } else if (b.kind == TRK_I) {
            SendMessageW(c, TBM_SETRANGE, TRUE, MAKELONG(0, 10));
            SendMessageW(c, TBM_SETPOS, TRUE, g_cfg.getInt(b.key));
        } else {  // TRK_F
            SendMessageW(c, TBM_SETRANGE, TRUE, MAKELONG(0, (int)(4 * TRK_F_SCALE)));
            SendMessageW(c, TBM_SETPOS, TRUE, (int)(g_cfg.getFloat(b.key) * TRK_F_SCALE));
        }
    }
}
static void readbackBinds(HWND page, int dlgId) {
    for (int i = 0; i < kNBinds; ++i) {
        const Bind& b = kBinds[i];
        if (b.page != dlgId) continue;
        HWND c = GetDlgItem(page, b.ctrl);
        if (!c) continue;
        if (b.kind == CHECK)
            g_cfg.setInt(b.key, IsDlgButtonChecked(page, b.ctrl) == BST_CHECKED ? 1 : 0);
        else if (b.kind == TRK_I)
            g_cfg.setInt(b.key, (int)SendMessageW(c, TBM_GETPOS, 0, 0));
        else
            g_cfg.setFloat(b.key, (float)SendMessageW(c, TBM_GETPOS, 0, 0) / TRK_F_SCALE);
    }
}

static void populatePage(HWND page, int dlgId) {
    dbgf("populatePage %d: begin", dlgId);
    populateBinds(page, dlgId);
    if (dlgId == IDD_VIDEO) fillVideoPage(page);
    else if (dlgId == IDD_MOD) fillModPage(page);
    else if (dlgId == IDD_GAME) fillDifficulty(page);
    dbgf("populatePage %d: end", dlgId);
}
static void readbackPage(HWND page, int dlgId) {
    readbackBinds(page, dlgId);
    if (dlgId == IDD_VIDEO) readVideoPage(page);
    else if (dlgId == IDD_MOD) readModPage(page);
    else if (dlgId == IDD_GAME)
        g_cfg.setInt("game.type", (int)SendMessageW(GetDlgItem(page, IDC_GAME_DIFFICULTY), CB_GETCURSEL, 0, 0));
}

// Child page proc: stores its page id; handles combo change notifications.
static INT_PTR CALLBACK PageProc(HWND hPage, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_INITDIALOG) {
        SetWindowLongPtrW(hPage, GWLP_USERDATA, (LONG_PTR)lp);   // lp = page dlg id
        return TRUE;
    }
    if (msg == WM_COMMAND && HIWORD(wp) == CBN_SELCHANGE) {
        int dlgId = (int)GetWindowLongPtrW(hPage, GWLP_USERDATA);
        if (dlgId == IDD_VIDEO && LOWORD(wp) == IDC_VID_DRIVER)
            fillVideoDependent(hPage, curDriver(hPage));
        else if (dlgId == IDD_MOD && LOWORD(wp) == IDC_MOD_LIST) {
            int i = (int)SendMessageW((HWND)lp, CB_GETCURSEL, 0, 0);
            showModInfo(hPage, i);
            if (i >= 0 && i < (int)g_mods.size()) g_cfg.setStr("game.mod", g_mods[i].dir);
        }
        return TRUE;
    }
    return FALSE;
}

struct MainState { HWND page[kNPages]; int cur; };
static void showPage(MainState* st, int idx) {
    for (int i = 0; i < kNPages; ++i)
        ShowWindow(st->page[i], i == idx ? SW_SHOW : SW_HIDE);
    st->cur = idx;
}

static INT_PTR CALLBACK MainProc(HWND hDlg, UINT msg, WPARAM wp, LPARAM lp) {
    static MainState st;
    switch (msg) {
    case WM_INITDIALOG: {
        dbg("MainProc: WM_INITDIALOG begin");
        HWND tab = GetDlgItem(hDlg, IDC_TAB);
        for (int i = 0; i < kNPages; ++i) {
            wchar_t buf[64]; lstrcpynW(buf, kTabs[i], 63);
            TCITEMW it; ZeroMemory(&it, sizeof(it));
            it.mask = TCIF_TEXT; it.pszText = buf; it.cchTextMax = lstrlenW(buf);
            SendMessageW(tab, TCM_INSERTITEMW, i, (LPARAM)&it);
        }
        dbg("MainProc: tabs inserted");
        // Pages are children of the MAIN dialog (standard property-sheet pattern),
        // positioned over the tab's display area. (Parenting them to the tab control
        // caused a paint/interaction deadlock when opening a combo before tab nav.)
        RECT rc; GetWindowRect(tab, &rc);
        MapWindowPoints(nullptr, hDlg, (POINT*)&rc, 2);
        SendMessageW(tab, TCM_ADJUSTRECT, FALSE, (LPARAM)&rc);
        for (int i = 0; i < kNPages; ++i) {
            st.page[i] = CreateDialogParamW(g_hInst, MAKEINTRESOURCEW(kPages[i]),
                                            hDlg, PageProc, (LPARAM)kPages[i]);
            SetWindowPos(st.page[i], HWND_TOP, rc.left, rc.top,
                         rc.right - rc.left, rc.bottom - rc.top, SWP_HIDEWINDOW);
            populatePage(st.page[i], kPages[i]);
        }
        showPage(&st, 0);
        SetForegroundWindow(hDlg);          // config dialog should come to front
        dbg("MainProc: WM_INITDIALOG end");
        if (g_selftest) SetTimer(hDlg, 1, 400, nullptr);
        return TRUE;
    }
    case WM_TIMER: {
        static int step = 0;
        HWND tab = GetDlgItem(hDlg, IDC_TAB);
        switch (step++) {
        case 0: {  // reproduce the user's "click the dropdown immediately" path via a
                   // real mouse-down (enters the combo's capture/tracking modal loop)
            dbg("selftest: click driver combo (WM_LBUTTONDOWN)");
            HWND dc = GetDlgItem(st.page[0], IDC_VID_DRIVER);
            PostMessageW(dc, WM_LBUTTONUP, 0, MAKELPARAM(6, 6));   // let the loop exit
            SendMessageW(dc, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(6, 6));
            dbg("selftest: click done");
            break;
        }
        case 1: dbg("selftest: tab1");   TabCtrl_SetCurSel(tab, 1); showPage(&st, 1); dbg("selftest: tab1 ok"); break;
        case 2: dbg("selftest: tab2");   TabCtrl_SetCurSel(tab, 2); showPage(&st, 2); dbg("selftest: tab2 ok"); break;
        case 3: dbg("selftest: tab3");   TabCtrl_SetCurSel(tab, 3); showPage(&st, 3); dbg("selftest: tab3 ok"); break;
        case 4: dbg("selftest: tab0");   TabCtrl_SetCurSel(tab, 0); showPage(&st, 0); dbg("selftest: tab0 ok"); break;
        case 5: {
            dbg("selftest: driver change");
            HWND p = st.page[0], dc = GetDlgItem(p, IDC_VID_DRIVER);
            int n = (int)SendMessageW(dc, CB_GETCOUNT, 0, 0);
            if (n > 1) { SendMessageW(dc, CB_SETCURSEL, (curDriver(p) + 1) % n, 0); fillVideoDependent(p, curDriver(p)); }
            dbg("selftest: driver ok");
            break;
        }
        case 6: dbg("selftest: readback");
            for (int i = 0; i < kNPages; ++i) readbackPage(st.page[i], kPages[i]);
            dbg("selftest: readback ok"); break;
        default: dbg("selftest: closing"); KillTimer(hDlg, 1); EndDialog(hDlg, 0); break;
        }
        return TRUE;
    }
    case WM_NOTIFY: {
        LPNMHDR nm = (LPNMHDR)lp;
        if (nm->idFrom == IDC_TAB && nm->code == TCN_SELCHANGE)
            showPage(&st, (int)SendMessageW(nm->hwndFrom, TCM_GETCURSEL, 0, 0));
        return 0;
    }
    case WM_COMMAND:
        switch (LOWORD(wp)) {
        case IDOK:
        case IDC_LAUNCH:
            for (int i = 0; i < kNPages; ++i) readbackPage(st.page[i], kPages[i]);
            g_cfg.save(g_cfgPath);
            if (LOWORD(wp) == IDC_LAUNCH) { g_launch = true; EndDialog(hDlg, IDC_LAUNCH); }
            return TRUE;
        case IDCANCEL:
            EndDialog(hDlg, IDCANCEL);
            return TRUE;
        }
        return 0;
    }
    return 0;
}

int WINAPI WinMain(HINSTANCE hInst, HINSTANCE, LPSTR, int) {
    g_hInst = hInst;
    g_selftest = GetEnvironmentVariableW(L"OPT_SELFTEST", nullptr, 0) > 0;
    INITCOMMONCONTROLSEX ic = { sizeof(ic), ICC_TAB_CLASSES | ICC_BAR_CLASSES };
    InitCommonControlsEx(&ic);

    wchar_t dir[MAX_PATH]; GetCurrentDirectoryW(MAX_PATH, dir);
    g_dir = dir;

    // config path = %APPDATA%\KDRemaster\system.cfg  (sub_406560 + "KDRemaster")
    wchar_t appdata[MAX_PATH] = L"";
    SHGetFolderPathW(nullptr, CSIDL_APPDATA, nullptr, 0, appdata);
    std::wstring cfgDir = std::wstring(appdata) + L"\\KDRemaster";
    CreateDirectoryW(cfgDir.c_str(), nullptr);
    g_cfgPath = toacp(cfgDir + L"\\system.cfg");

    dbg("WinMain: enumerating video...");
    g_video = options::win32::enumerateVideo();
    dbgf("WinMain: video drivers=%d", (int)g_video.size());
    g_mods  = options::scanMods(toutf8(g_dir));
    dbgf("WinMain: mods=%d", (int)g_mods.size());

    g_cfg.loadDefaults();
    g_cfg.load(g_cfgPath);
    dbg("WinMain: config loaded, opening dialog");

    DialogBoxParamW(hInst, MAKEINTRESOURCEW(IDD_MAIN), nullptr, MainProc, 0);
    dbg("WinMain: dialog closed");

    if (g_launch)
        ShellExecuteW(nullptr, L"open", L"kdgame.exe", nullptr, g_dir.c_str(), SW_SHOW);
    return 0;
}
