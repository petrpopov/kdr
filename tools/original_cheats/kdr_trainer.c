/* kdr_trainer.c — внешние читы ОРИГИНАЛЬНОГО kdgame.exe для сверки с портом.
 *
 * КДР/KDR-144-смежное: владелец сверяет поведение оригинала и порта глазами; в порте
 * уже есть отладочные клавиши A/O (999 ОЗ / 999 очков действия всему живому отряду).
 * Этот трейнер даёт те же команды оригиналу, БЕЗ правки exe и БЕЗ инъекций:
 * отдельный процесс читает/пишет память игры через Read/WriteProcessMemory.
 * Работает и под wine (Mac/Linux), и под настоящей Windows (Parallels).
 *
 * Разведка (все смещения — диз kdgame.exe 1.64, кеш recon):
 *   - реестр сущностей: статический массив 0x400 байт dword-слотов на VA 0x70F648
 *     (обход sub_50DBC0: sub_516550 -> sub_5205F0/513AF0; слот -> сама сущность);
 *   - фильтр итератора оригинала «все существа» (sub_513AF0): ключ & 0x700,
 *     ключ & 0xFF, ключ & 0x3B0000 — ключ живёт на entity+8;
 *   - младший байт entity+8 — СТОРОНА (sub_516670; печать DebugCursorMgr sub_561A90):
 *     4 = PLAYER, 2 = ENEMY, 8 = CIVILIAN;
 *   - entity+0x18 -> «person» (sub_538050 = *(this+6));
 *   - person+0x4C -> стат-блок (sub_516680 = *(this+19));
 *   - статы+0x0C = очки действия (writer sub_51FCC0: this[3] = max(0, value));
 *   - статы+0x1C = текущее ОЗ (геттер sub_516340 = *(this+7), writer sub_5142C0);
 *   - максимум ОЗ — по дизу writer'а sub_5142C0 (v3 чинит цепочку: живой прогон
 *     юзера 2026-09-09 показал hp/mp читаются верно, а max по stats+0x18 не живёт):
 *     ctx = *(статы+0x6C) (он же гейт: *(ctx+8) & 0x100000 блокирует родную запись
 *     ОЗ); A = *(ctx+0x18); B = *(A+0x50); max = *B. Максимум только читается —
 *     неизвестно, шарится ли запись; чит «до первой раненой отметки», как в порте.
 *
 * exe имеет ASLR (DllCharacteristics 0x8140), поэтому база модуля берётся динамически
 * из снимка модулей, а все VA пересчитываются от неё (RVA = VA - 0x400000).
 *
 * Вывод пишется в kdr_trainer.log рабочего каталога + краткий статус в окно трейнера.
 *
 * Входы (команды одни: A/O/P/L/K):
 * 1) Глобальные хоткеи Alt+A/Alt+O/Alt+P/Alt+L (Alt+K — выход) — RegisterHotKey;
 *    срабатывают, когда фокус в ОКНЕ ИГРЫ (и на настоящей Windows, и под wine).
 *    Обычные «голые» клавиши без Alt НЕ работают через чужой процесс: под wine
 *    GetAsyncKeyState чужому процессу ввода не видит (проверено 2026-09-09).
 * 2) Кнопки в окне трейнера.
 * 3) UDP 127.0.0.1:5577 — `echo a | nc -u -w1 127.0.0.1 5577` (⚠️ macOS nc без -u
 *    шлёт TCP и молча умирает).
 * 4) Файл cheat.cmd в рабочем каталоге — `echo a >> cheat.cmd`; поллинг, файл
 *    удаляется после разбора.
 */

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <winsock2.h>
#include <tlhelp32.h>
#include <stdio.h>
#include <stdarg.h>
#include <string.h>
#include <stdlib.h>

#define GAME_EXE      "kdgame.exe"
#define LOG_FILE      "kdr_trainer.log"
#define CMD_FILE      "cheat.cmd"
#define CMD_PORT      5577
#define IMAGE_BASE    0x400000u
#define REGISTRY_VA   0x70F648u          /* массив dword-слотов, 0x400 байт */
#define REGISTRY_RVA  (REGISTRY_VA - IMAGE_BASE)

#define OFF_KEY        0x08              /* entity+8: мл. байт сторона, биты 8..10 и 16..21 — фильтры */
#define OFF_PERSON     0x18              /* entity+0x18 -> person */
#define OFF_STATS      0x4C              /* person+0x4C -> статы */
#define OFF_MP         0x0C              /* статы+0x0C: очки действия */
#define OFF_HP         0x1C              /* статы+0x1C: текущее ОЗ */
#define OFF_CTX        0x6C              /* статы+0x6C -> контекст (гейт HP + путь к максимуму) */
#define OFF_CTX_FLAGS  0x08              /* ctx+8: бит 0x100000 запирает родную запись ОЗ */
#define OFF_CTX_A      0x18              /* ctx+0x18 -> A (прототип) */
#define OFF_A_MAXPTR   0x50              /* A+0x50 -> указатель на максимум ОЗ */

#define SIDE_PLAYER    4
#define SIDE_ENEMY     2
#define SIDE_CIVILIAN  8

#define CHEAT_VALUE    999

/* id кнопок/хоткеев/таймера */
#define IDC_HP      101
#define IDC_MP      102
#define IDC_SQUAD   103
#define IDC_ALL     104
#define IDC_QUIT    105
#define IDC_WATCH   106
#define IDC_STATUS  200
#define TIMER_TICK  1

/* ------------------------------------------------------------------- лог -- */

static FILE *g_log = NULL;

static void out(const char *fmt, ...) {
    va_list ap;
    if (g_log) {
        va_start(ap, fmt);
        vfprintf(g_log, fmt, ap);
        va_end(ap);
        fflush(g_log);
    }
}

static HWND g_hwnd_main = NULL;

static void set_status(const char *fmt, ...) {
    if (!g_hwnd_main) return;
    char utf8[512];
    wchar_t wide[512];
    va_list ap;
    va_start(ap, fmt);
    _vsnprintf(utf8, sizeof utf8 - 1, fmt, ap);
    va_end(ap);
    MultiByteToWideChar(CP_UTF8, 0, utf8, -1, wide, 512);
    SetDlgItemTextW(g_hwnd_main, IDC_STATUS, wide);
}

/* ------------------------------------------------------------------ память -- */

static HANDLE g_proc = NULL;
static DWORD  g_pid  = 0;
static DWORD  g_base = 0;                /* фактическая база kdgame.exe в процессе */

static int rd(DWORD addr, void *buf, SIZE_T n) {
    SIZE_T got = 0;
    if (!ReadProcessMemory(g_proc, (LPCVOID)(ULONG_PTR)addr, buf, n, &got) || got != n)
        return 0;
    return 1;
}

static DWORD rd32(DWORD addr) {
    DWORD v = 0;
    return rd(addr, &v, sizeof v) ? v : 0;
}

static int wr32(DWORD addr, DWORD v) {
    SIZE_T got = 0;
    return WriteProcessMemory(g_proc, (LPVOID)(ULONG_PTR)addr, &v, sizeof v, &got) && got == sizeof v;
}

/* ------------------------------------------------------------------ поиск -- */

static DWORD find_game_pid(void) {
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snap == INVALID_HANDLE_VALUE) return 0;
    PROCESSENTRY32 pe;
    pe.dwSize = sizeof pe;
    DWORD pid = 0;
    if (Process32First(snap, &pe)) {
        do {
            if (_stricmp(pe.szExeFile, GAME_EXE) == 0) { pid = pe.th32ProcessID; break; }
        } while (Process32Next(snap, &pe));
    }
    CloseHandle(snap);
    return pid;
}

static DWORD find_game_base(DWORD pid) {
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
    if (snap == INVALID_HANDLE_VALUE) return 0;
    MODULEENTRY32 me;
    me.dwSize = sizeof me;
    DWORD base = 0;
    if (Module32First(snap, &me)) {
        do {
            if (_stricmp(me.szModule, GAME_EXE) == 0) { base = (DWORD)(ULONG_PTR)me.modBaseAddr; break; }
        } while (Module32Next(snap, &me));
    }
    CloseHandle(snap);
    return base;
}

/* ------------------------------------------------------------------ отряд -- */

typedef struct {
    DWORD entity;     /* адрес сущности */
    DWORD person;     /* адрес person-блока */
    DWORD stats;      /* адрес стат-блока */
    int   hp, maxhp;  /* текущее/максимум ОЗ (maxhp = 0, если цепочка не прочиталась) */
    int   mp;         /* очки действия */
    int   parts[5];   /* «части тела» person+0x5C..0x6C (sub_51FAA0/sub_515D60) */
    int   hp_locked;  /* родной гейт записи ОЗ взведён (ctx+8 & 0x100000) */
    int   raw_ok;     /* прошла ли числовая санка (человек, а не мусор техники) */
} body_t;

static const char *side_name(int side) {
    switch (side) {
        case SIDE_PLAYER:   return "PLAYER";
        case SIDE_ENEMY:    return "ENEMY";
        case SIDE_CIVILIAN: return "CIVILIAN";
        default:            return "?";
    }
}

/* Обход реестра: повтор семантики sub_513AF0/sub_50DBC0 дословно — слоты dword,
 * непустой слот -> сущность, фильтры ключа. who: 0 = все стороны, иначе конкретная. */
static int scan_registry(body_t *out, int max_out, int who) {
    int n = 0;
    if (!g_proc) return 0;
    DWORD slot0 = g_base + REGISTRY_RVA;
    for (int i = 0; i < 256 && n < max_out; i++) {
        DWORD ent = rd32(slot0 + 4 * i);
        if (ent < 0x10000) continue;
        DWORD key = rd32(ent + OFF_KEY);
        if ((key & 0x700) == 0 || (key & 0xFF) == 0 || (key & 0x3B0000) == 0) continue;
        int side = key & 0xFF;
        if (who != 0 && side != who) continue;

        body_t b;
        memset(&b, 0, sizeof b);
        b.entity = ent;
        DWORD person = rd32(ent + OFF_PERSON);
        b.person = person;
        b.stats = person >= 0x10000 ? rd32(person + OFF_STATS) : 0;
        b.raw_ok = 0;
        if (b.stats >= 0x10000) {
            b.hp = (int)rd32(b.stats + OFF_HP);
            b.mp = (int)rd32(b.stats + OFF_MP);
            /* «части тела» — person+0x5C..0x6C (sub_51FAA0 пишет, sub_515D60 читает;
             * sub_526B50 раскидывает дельту урона по 5 частям, при полном HP зануляет) */
            for (int j = 0; j < 5; j++)
                b.parts[j] = (int)rd32(person + 0x5C + 4 * j);
            /* максимум ОЗ — core[0]: core = *(person+0x50) (sub_515D10),
             * sub_516500(core) = *(core+0); именно это HUD и sub_526B50 сравнивают
             * с текущим. Цепочка writer'а sub_5142C0 (ctx=A,B) сохранена второй. */
            DWORD core = rd32(person + 0x50);
            if (core >= 0x10000)
                b.maxhp = (int)rd32(core);
            DWORD ctx = rd32(b.stats + OFF_CTX);
            if (ctx >= 0x10000) {
                b.hp_locked = (rd32(ctx + OFF_CTX_FLAGS) & 0x100000) != 0;
                if (b.maxhp == 0) {
                    DWORD a = rd32(ctx + OFF_CTX_A);
                    if (a >= 0x10000) {
                        DWORD bp = rd32(a + OFF_A_MAXPTR);
                        if (bp >= 0x10000)
                            b.maxhp = (int)rd32(bp);
                    }
                }
            }
            /* санка «человек»: правдоподобные ЖИВЫЕ числа (живой прогон 2026-09-09:
             * hp=20/60 mp=53/92 — реальные бойцы; maxhp сюда НЕ входит: цепочка
             * бывает нечитаемой, и v3 на этом терял отряд целиком) */
            if (b.hp >= 0 && b.hp <= 2000 && b.mp >= -100 && b.mp <= 500)
                b.raw_ok = 1;
        }
        out[n++] = b;
    }
    return n;
}

static int apply_cheat(int do_hp, int do_mp) {
    body_t bodies[300];
    int n = scan_registry(bodies, 300, SIDE_PLAYER);
    int touched = 0;
    for (int i = 0; i < n; i++) {
        body_t *b = &bodies[i];
        if (!b->raw_ok || b->hp <= 0) continue;   /* мёртвых не трогаем, как в порте */
        int ok = 1;
        if (do_hp && !wr32(b->stats + OFF_HP, CHEAT_VALUE)) ok = 0;
        if (do_mp && !wr32(b->stats + OFF_MP, CHEAT_VALUE)) ok = 0;
        if (ok) {
            touched++;
            out("  [ok] ent=%08lx  hp %d -> %d, mp %d -> %d\n",
                (unsigned long)b->entity, b->hp, do_hp ? CHEAT_VALUE : b->hp,
                b->mp, do_mp ? CHEAT_VALUE : b->mp);
        } else {
            out("  [write failed] ent=%08lx stats=%08lx\n",
                (unsigned long)b->entity, (unsigned long)b->stats);
        }
    }
    return touched;
}

static int dump_bodies(int who) {
    body_t bodies[300];
    int n = scan_registry(bodies, 300, who);
    const char *title = who == 0 ? "ALL entities" : side_name(who);
    out("---- %s: %d ----\n", title, n);
    for (int i = 0; i < n; i++) {
        body_t *b = &bodies[i];
        int side = who ? who : (int)(rd32(b->entity + OFF_KEY) & 0xFF);
        out("  ent=%08lx side=%s %s hp=%d/%d mp=%d parts=%d,%d,%d,%d,%d%s\n",
            (unsigned long)b->entity, side_name(side),
            b->raw_ok ? "human-ok" : "RAW",
            b->hp, b->maxhp, b->mp,
            b->parts[0], b->parts[1], b->parts[2], b->parts[3], b->parts[4],
            b->hp_locked ? " [hp-locked]" : "");
    }
    return n;
}

/* ------------------------------------------------------- режим слежения -- */
/* Команда w: раз в тик сравниваем состояние PLAYER-тел с прошлым тиком и пишем
 * в лог ТОЛЬКО изменения hp/mp/parts — юзер проживает бой, лог показывает
 * точный момент, куда девается записанный 999 (выстрел/ход/своё пересчёт). */

static int g_watch = 0;

static int body_differs(const body_t *a, const body_t *b) {
    if (a->hp != b->hp || a->mp != b->mp) return 1;
    for (int j = 0; j < 5; j++)
        if (a->parts[j] != b->parts[j]) return 1;
    return 0;
}

static void watch_tick(void) {
    static body_t prev[300];
    static int prev_n = 0;
    static int have_prev = 0;

    body_t now[300];
    int n = scan_registry(now, 300, SIDE_PLAYER);

    for (int i = 0; i < n; i++) {
        body_t *cur = &now[i];
        const body_t *old = NULL;
        for (int j = 0; have_prev && j < prev_n; j++)
            if (prev[j].entity == cur->entity) { old = &prev[j]; break; }
        if (!old) {
            out("[watch] +ent=%08lx hp=%d/%d mp=%d parts=%d,%d,%d,%d,%d\n",
                (unsigned long)cur->entity, cur->hp, cur->maxhp, cur->mp,
                cur->parts[0], cur->parts[1], cur->parts[2], cur->parts[3], cur->parts[4]);
            continue;
        }
        if (body_differs(old, cur))
            out("[watch] ent=%08lx hp %d->%d mp %d->%d parts %d,%d,%d,%d,%d -> %d,%d,%d,%d,%d\n",
                (unsigned long)cur->entity,
                old->hp, cur->hp, old->mp, cur->mp,
                old->parts[0], old->parts[1], old->parts[2], old->parts[3], old->parts[4],
                cur->parts[0], cur->parts[1], cur->parts[2], cur->parts[3], cur->parts[4]);
    }
    for (int j = 0; have_prev && j < prev_n; j++) {
        int gone = 1;
        for (int i = 0; i < n; i++)
            if (now[i].entity == prev[j].entity) { gone = 0; break; }
        if (gone)
            out("[watch] -ent=%08lx (исчез из реестра; был hp=%d parts=%d,%d,%d,%d,%d)\n",
                (unsigned long)prev[j].entity, prev[j].hp,
                prev[j].parts[0], prev[j].parts[1], prev[j].parts[2],
                prev[j].parts[3], prev[j].parts[4]);
    }
    memcpy(prev, now, sizeof(body_t) * (size_t)n);
    prev_n = n;
    have_prev = 1;
}

/* ---------------------------------------------------------------- команды -- */

/* Обработать одну букву-команду; краткий итог — в статус окна. 1 = выход. */
static int handle_cmd(char c) {
    switch (c) {
        case 'a': case 'A': {
            int t = apply_cheat(1, 0);
            out("HP cheat: %d touched\n", t);
            set_status("HP=999: %d боец(ов)", t);
            return 0;
        }
        case 'o': case 'O': {
            int t = apply_cheat(0, 1);
            out("MP cheat: %d touched\n", t);
            set_status("ОД=999: %d боец(ов)", t);
            return 0;
        }
        case 'p': case 'P': {
            int n = dump_bodies(SIDE_PLAYER);
            set_status("отряд: %d тел — см. kdr_trainer.log", n);
            return 0;
        }
        case 'l': case 'L': {
            int n = dump_bodies(0);
            set_status("все сущности: %d — см. kdr_trainer.log", n);
            return 0;
        }
        case 'w': case 'W':
            g_watch = !g_watch;
            out("watch: %s\n", g_watch ? "ON (изменения hp/mp/parts пишутся в лог)" : "off");
            set_status("watch %s", g_watch ? "вкл" : "выкл");
            return 0;
        case 'k': case 'K': case 'q': case 'Q':
            out("quit command\n");
            return 1;
        default: return 0;                      /* переводы строк и прочее молча */
    }
}

static int handle_cmd_buf(const char *buf, int len) {
    int quit = 0;
    for (int i = 0; i < len; i++)
        quit |= handle_cmd(buf[i]);
    return quit;
}

/* UDP 127.0.0.1:5577 — неблокирующий слушатель (с диагностикой в лог). */
static SOCKET g_cmd_sock = INVALID_SOCKET;

static SOCKET cmd_socket_init(void) {
    WSADATA wsa;
    if (WSAStartup(MAKEWORD(2, 2), &wsa) != 0) {
        out("cmd socket: WSAStartup failed\n");
        return INVALID_SOCKET;
    }
    SOCKET s = socket(AF_INET, SOCK_DGRAM, 0);
    if (s == INVALID_SOCKET) {
        out("cmd socket: socket failed: %d\n", WSAGetLastError());
        return INVALID_SOCKET;
    }
    struct sockaddr_in addr;
    memset(&addr, 0, sizeof addr);
    addr.sin_family = AF_INET;
    addr.sin_port = htons(CMD_PORT);
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    if (bind(s, (struct sockaddr *)&addr, sizeof addr) == SOCKET_ERROR) {
        out("cmd socket: bind 127.0.0.1:%d failed: %d (второй трейнер? файл-команды живы)\n",
            CMD_PORT, WSAGetLastError());
        closesocket(s);
        return INVALID_SOCKET;
    }
    u_long nb = 1;
    ioctlsocket(s, FIONBIO, &nb);
    out("cmd socket: listening on 127.0.0.1:%d\n", CMD_PORT);
    return s;
}

static int cmd_socket_poll(void) {
    if (g_cmd_sock == INVALID_SOCKET) return 0;
    char buf[256];
    for (;;) {
        int n = recvfrom(g_cmd_sock, buf, sizeof buf - 1, 0, NULL, NULL);
        if (n <= 0) return 0;                   // WSAEWOULDBLOCK и пр. — просто пусто
        buf[n] = 0;
        out("cmd socket: got %d bytes: %s\n", n, buf);
        if (handle_cmd_buf(buf, n)) return 1;
    }
}

/* Файл-команды: cheat.cmd в рабочем каталоге, после разбора удаляется. */
static int cmd_file_poll(void) {
    HANDLE h = CreateFileA(CMD_FILE, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE,
                           NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    if (h == INVALID_HANDLE_VALUE) return 0;
    char buf[1024];
    DWORD got = 0;
    int quit = 0;
    if (ReadFile(h, buf, sizeof buf - 1, &got, NULL) && got > 0) {
        buf[got] = 0;
        out("cmd file: got %lu bytes\n", (unsigned long)got);
        quit = handle_cmd_buf(buf, (int)got);
    }
    CloseHandle(h);
    DeleteFileA(CMD_FILE);
    return quit;
}

/* ------------------------------------------------------------------- GUI -- */
/* Все тексты окна — через широкие (W) функции: русские строки заданы в UTF-8
 * (исходник) и конвертятся в UTF-16 явно; ANSI-варианты рисовали кракозябры,
 * потому что ждали CP1251. */

static const wchar_t WND_CLASS[] = L"KdrTrainerClass";

static void make_button(HWND parent, int id, const wchar_t *text, int x, int y, int w, int h) {
    CreateWindowExW(0, L"BUTTON", text, WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON,
                    x, y, w, h, parent, (HMENU)(ULONG_PTR)id, NULL, NULL);
}

static LRESULT CALLBACK wnd_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
        case WM_CREATE: {
            g_hwnd_main = hwnd;
            make_button(hwnd, IDC_HP,    L"A: 999 здоровья", 10, 10, 150, 32);
            make_button(hwnd, IDC_MP,    L"O: 999 очков",   170, 10, 150, 32);
            make_button(hwnd, IDC_SQUAD, L"P: отряд (лог)",  10, 48, 150, 32);
            make_button(hwnd, IDC_ALL,   L"L: все (лог)",   170, 48, 150, 32);
            make_button(hwnd, IDC_QUIT,  L"K: выход",       10, 86, 150, 32);
            make_button(hwnd, IDC_WATCH, L"W: слежение",    170, 86, 150, 32);
            CreateWindowExW(0, L"STATIC",
                L"жду kdgame.exe ...",
                WS_CHILD | WS_VISIBLE, 10, 128, 310, 40, hwnd,
                (HMENU)(ULONG_PTR)IDC_STATUS, NULL, NULL);
            SetTimer(hwnd, TIMER_TICK, 200, NULL);
            /* Глобальные хоткеи: фокус в игре — Alt+A/Alt+O/Alt+P/Alt+L, Alt+K — выход. */
            struct { int id; int vk; const char *name; } hks[] = {
                {IDC_HP, 'A', "Alt+A"}, {IDC_MP, 'O', "Alt+O"}, {IDC_SQUAD, 'P', "Alt+P"},
                {IDC_ALL, 'L', "Alt+L"}, {IDC_QUIT, 'K', "Alt+K"},
            };
            for (int i = 0; i < 5; i++)
                out("hotkey %s: %s\n", hks[i].name,
                    RegisterHotKey(hwnd, hks[i].id, MOD_ALT, hks[i].vk)
                        ? "registered"
                        : "FAILED (кнопки/UDP/файл живы)");
            return 0;
        }
        case WM_COMMAND: {
            int id = LOWORD(wp);
            int quit = 0;
            if (id == IDC_HP || id == IDC_MP || id == IDC_SQUAD || id == IDC_ALL)
                quit = handle_cmd(id == IDC_HP ? 'a' : id == IDC_MP ? 'o' :
                                 id == IDC_SQUAD ? 'p' : 'l');
            else if (id == IDC_WATCH)
                quit = handle_cmd('w');
            else if (id == IDC_QUIT)
                quit = handle_cmd('k');
            if (quit) DestroyWindow(hwnd);
            return 0;
        }
        case WM_HOTKEY: {
            int quit = handle_cmd((char)wp == IDC_HP ? 'a' : (char)wp == IDC_MP ? 'o' :
                                 (char)wp == IDC_SQUAD ? 'p' : (char)wp == IDC_ALL ? 'l' : 'k');
            if (quit) DestroyWindow(hwnd);
            return 0;
        }
        case WM_TIMER: {
            if (wp != TIMER_TICK) return 0;
            if (g_proc) {
                if (WaitForSingleObject(g_proc, 0) == WAIT_OBJECT_0) {
                    CloseHandle(g_proc);
                    g_proc = NULL; g_pid = 0; g_base = 0;
                    out("game process is gone, waiting again\n");
                    set_status("игра закрылась — жду новую ...");
                }
            }
            if (!g_proc) {
                g_pid = find_game_pid();
                if (g_pid) {
                    g_proc = OpenProcess(PROCESS_VM_READ | PROCESS_VM_WRITE |
                                         PROCESS_VM_OPERATION | PROCESS_QUERY_INFORMATION |
                                         SYNCHRONIZE, FALSE, g_pid);
                    if (g_proc) g_base = find_game_base(g_pid);
                    if (g_proc && g_base) {
                        out("attached: pid=%lu base=%08lx registry=%08lx\n",
                            (unsigned long)g_pid, (unsigned long)g_base,
                            (unsigned long)(g_base + REGISTRY_RVA));
                        set_status("attached pid=%lu base=%08lx", (unsigned long)g_pid,
                                   (unsigned long)g_base);
                    } else {
                        out("attach failed: pid=%lu err=%lu\n",
                            (unsigned long)g_pid, (unsigned long)GetLastError());
                        if (g_proc) { CloseHandle(g_proc); g_proc = NULL; }
                        set_status("attach failed — см. kdr_trainer.log");
                    }
                }
            }
            if (g_watch && g_proc)
                watch_tick();
            if (cmd_socket_poll() || cmd_file_poll())
                DestroyWindow(hwnd);
            return 0;
        }
        case WM_DESTROY:
            PostQuitMessage(0);
            return 0;
        default:
            return DefWindowProcW(hwnd, msg, wp, lp);
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmdline, int show) {
    (void)prev; (void)cmdline; (void)show;
    g_log = fopen(LOG_FILE, "a");
    out("\nkdr_trainer v5: start\n");
    g_cmd_sock = cmd_socket_init();

    WNDCLASSW wc;
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = wnd_proc;
    wc.hInstance = inst;
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.lpszClassName = WND_CLASS;
    RegisterClassW(&wc);

    HWND hwnd = CreateWindowExW(0, WND_CLASS,
        L"kdr_trainer — читы оригинала (Alt+A/Alt+O в окне игры)",
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
        CW_USEDEFAULT, CW_USEDEFAULT, 336 + 2 * GetSystemMetrics(SM_CXDLGFRAME),
        210 + GetSystemMetrics(SM_CYCAPTION) + 2 * GetSystemMetrics(SM_CYDLGFRAME),
        NULL, NULL, inst, NULL);
    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);

    MSG msg;
    while (GetMessageW(&msg, NULL, 0, 0) > 0) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    if (g_proc) CloseHandle(g_proc);
    if (g_cmd_sock != INVALID_SOCKET) closesocket(g_cmd_sock);
    WSACleanup();
    out("kdr_trainer: bye\n");
    if (g_log) fclose(g_log);
    return 0;
}
