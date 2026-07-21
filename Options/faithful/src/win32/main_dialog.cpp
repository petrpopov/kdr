// win32/main_dialog.cpp — the Options main dialog (tab host + page lifecycle).
//
// Faithful move of MainProc/PageProc/showPage + the OPT_SELFTEST timer sequence
// from the original monolithic main.cpp. The former file-scope globals are now
// reached through an AppContext* stored in the dialog's GWLP_USERDATA (main
// dialog) / a PageParam* (each child page).
// UNICODE / _UNICODE are defined by the CMake target (see CMakeLists.txt); not redefined here.
#include <windows.h>
#include <commctrl.h>

#include "win32/main_dialog.hpp"
#include "win32/pages.hpp"
#include "win32/debug_log.hpp"
#include "resource.h"

namespace options::win32 {

namespace {

/// @brief Per-page callback payload: the shared context + the page's dialog id.
struct PageParam {
    AppContext* app;
    int dlgId;
};

} // namespace

// Child page proc: carries its PageParam; handles combo change notifications.
static INT_PTR CALLBACK PageProc(HWND hPage, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_INITDIALOG) {
        SetWindowLongPtrW(hPage, GWLP_USERDATA, lp); // lp = PageParam*
        return TRUE;
    }
    if (msg == WM_COMMAND && HIWORD(wp) == CBN_SELCHANGE) {
        PageParam* pp = (PageParam*)GetWindowLongPtrW(hPage, GWLP_USERDATA);
        if (!pp)
            return (INT_PTR)FALSE;
        if (pp->dlgId == IDD_VIDEO && LOWORD(wp) == IDC_VID_DRIVER)
            populateVideoModes(*pp->app, hPage, currentDriver(*pp->app, hPage));
        else if (pp->dlgId == IDD_MOD && LOWORD(wp) == IDC_MOD_LIST) {
            int i = (int)SendMessageW((HWND)lp, CB_GETCURSEL, 0, 0);
            showModInfo(*pp->app, hPage, i);
            if (i >= 0 && i < (int)pp->app->mods.size())
                pp->app->cfg.setStr("game.mod", pp->app->mods[i].dir);
        }
        return TRUE;
    }
    return FALSE;
}

struct MainState {
    HWND page[kNPages];
    PageParam pp[kNPages];
    int cur;
};
static void showPage(MainState* st, int idx) {
    for (int i = 0; i < kNPages; ++i)
        ShowWindow(st->page[i], i == idx ? SW_SHOW : SW_HIDE);
    st->cur = idx;
}

static INT_PTR CALLBACK MainProc(HWND hDlg, UINT msg, WPARAM wp, LPARAM lp) {
    static MainState st;
    AppContext* app = (AppContext*)GetWindowLongPtrW(hDlg, GWLP_USERDATA);
    if (!app && msg != WM_INITDIALOG)
        return (INT_PTR)FALSE;
    switch (msg) {
    case WM_INITDIALOG: {
        app = (AppContext*)lp;
        SetWindowLongPtrW(hDlg, GWLP_USERDATA, (LONG_PTR)lp);
        traceLog("MainProc: WM_INITDIALOG begin");
        HWND tab = GetDlgItem(hDlg, IDC_TAB);
        for (int i = 0; i < kNPages; ++i) {
            wchar_t buf[64];
            lstrcpynW(buf, kTabs[i], 63);
            TCITEMW it;
            ZeroMemory(&it, sizeof(it));
            it.mask = TCIF_TEXT;
            it.pszText = buf;
            it.cchTextMax = lstrlenW(buf);
            SendMessageW(tab, TCM_INSERTITEMW, i, (LPARAM)&it);
        }
        traceLog("MainProc: tabs inserted");
        // Pages are children of the MAIN dialog (standard property-sheet pattern),
        // positioned over the tab's display area. (Parenting them to the tab control
        // caused a paint/interaction deadlock when opening a combo before tab nav.)
        RECT rc;
        GetWindowRect(tab, &rc);
        MapWindowPoints(nullptr, hDlg, (POINT*)&rc, 2);
        SendMessageW(tab, TCM_ADJUSTRECT, FALSE, (LPARAM)&rc);
        for (int i = 0; i < kNPages; ++i) {
            st.pp[i] = {app, kPages[i]};
            st.page[i] = CreateDialogParamW((HINSTANCE)app->hInst, MAKEINTRESOURCEW(kPages[i]),
                                            hDlg, PageProc, (LPARAM)&st.pp[i]);
            SetWindowPos(st.page[i], HWND_TOP, rc.left, rc.top, rc.right - rc.left,
                         rc.bottom - rc.top, SWP_HIDEWINDOW);
            populatePage(*app, st.page[i], kPages[i]);
        }
        showPage(&st, 0);
        SetForegroundWindow(hDlg); // config dialog should come to front
        traceLog("MainProc: WM_INITDIALOG end");
        if (app->selftest)
            SetTimer(hDlg, 1, 400, nullptr);
        return TRUE;
    }
    case WM_TIMER: {
        static int step = 0;
        HWND tab = GetDlgItem(hDlg, IDC_TAB);
        switch (step++) {
        case 0: { // reproduce the user's "click the dropdown immediately" path via a
                  // real mouse-down (enters the combo's capture/tracking modal loop)
            traceLog("selftest: click driver combo (WM_LBUTTONDOWN)");
            HWND dc = GetDlgItem(st.page[0], IDC_VID_DRIVER);
            PostMessageW(dc, WM_LBUTTONUP, 0, MAKELPARAM(6, 6)); // let the loop exit
            SendMessageW(dc, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(6, 6));
            traceLog("selftest: click done");
            break;
        }
        case 1:
            traceLog("selftest: tab1");
            TabCtrl_SetCurSel(tab, 1);
            showPage(&st, 1);
            traceLog("selftest: tab1 ok");
            break;
        case 2:
            traceLog("selftest: tab2");
            TabCtrl_SetCurSel(tab, 2);
            showPage(&st, 2);
            traceLog("selftest: tab2 ok");
            break;
        case 3:
            traceLog("selftest: tab3");
            TabCtrl_SetCurSel(tab, 3);
            showPage(&st, 3);
            traceLog("selftest: tab3 ok");
            break;
        case 4:
            traceLog("selftest: tab0");
            TabCtrl_SetCurSel(tab, 0);
            showPage(&st, 0);
            traceLog("selftest: tab0 ok");
            break;
        case 5: {
            traceLog("selftest: driver change");
            HWND p = st.page[0], dc = GetDlgItem(p, IDC_VID_DRIVER);
            int n = (int)SendMessageW(dc, CB_GETCOUNT, 0, 0);
            if (n > 1) {
                SendMessageW(dc, CB_SETCURSEL, (currentDriver(*app, p) + 1) % n, 0);
                populateVideoModes(*app, p, currentDriver(*app, p));
            }
            traceLog("selftest: driver ok");
            break;
        }
        case 6:
            traceLog("selftest: readback");
            for (int i = 0; i < kNPages; ++i)
                readbackPage(*app, st.page[i], kPages[i]);
            traceLog("selftest: readback ok");
            break;
        default:
            traceLog("selftest: closing");
            KillTimer(hDlg, 1);
            EndDialog(hDlg, 0);
            break;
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
            for (int i = 0; i < kNPages; ++i)
                readbackPage(*app, st.page[i], kPages[i]);
            app->cfg.save(app->cfgPath);
            if (LOWORD(wp) == IDC_LAUNCH) {
                app->launch = true;
                EndDialog(hDlg, IDC_LAUNCH);
            }
            return TRUE;
        case IDCANCEL:
            EndDialog(hDlg, IDCANCEL);
            return TRUE;
        }
        return 0;
    }
    return 0;
}

INT_PTR runOptionsDialog(AppContext& app) {
    return DialogBoxParamW((HINSTANCE)app.hInst, MAKEINTRESOURCEW(IDD_MAIN), nullptr, MainProc,
                           (LPARAM)&app);
}

} // namespace options::win32
