/* kdr_trainer.c — внешние читы ОРИГИНАЛЬНОГО kdgame.exe для сверки с портом.
 *
 * КДР/KDR-144-смежное: владелец сверяет поведение оригинала и порта глазами; в порте
 * уже есть отладочные клавиши A/O (999 ОЗ / 999 очков действия всему живому отряду).
 * Этот трейнер даёт те же клавиши оригиналу, БЕЗ правки exe и БЕЗ инъекций:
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
 *   - статы+0x18 -> +0x50 = максимум ОЗ (health.rs порта: **(pool[6])+80) — НЕ трогаем:
 *     неизвестно, шарится ли запись; чит «до первой раненой отметки», как в порте.
 *
 * exe имеет ASLR (DllCharacteristics 0x8140), поэтому база модуля берётся динамически
 * из снимка модулей, а все VA пересчитываются от неё (RVA = VA - 0x400000).
 *
 * Вывод пишется одновременно в консоль И в kdr_trainer.log рабочего каталога
 * (wineconsole не всегда связывает stdout с терминалом — лог-файл всегда живой).
 *
 * Управление — ТРИ входа, команды одинаковые:
 *   A — 999 ОЗ всем живым бойцам отряда игрока (сторона 4)
 *   O — 999 очков действия тем же
 *   P — напечатать отряд игрока (ОЗ/макс/ОД)
 *   L — напечатать ВСЕ сущности реестра (отладка соответствий)
 *   K — выйти из трейнера
 *
 * 1) Клавиатура (GetAsyncKeyState в окне игры) — работает на настоящей Windows;
 *    под wine (wow64) async key state НЕ виден чужому процессу (проверено живым
 *    прогоном 2026-09-09: аттач есть, клавиши молчат) — там пользоваться 2/3.
 * 2) UDP 127.0.0.1:5577 — `echo a | nc -w1 127.0.0.1 5577` из любого терминала.
 * 3) Файл cheat.cmd в рабочем каталоге — `echo a >> cheat.cmd`; поллинг, файл
 *    удаляется после разбора; каждая строка — команды (можно несколько букв).
 *
 * Не запускайте два трейнера сразу: оба прицепятся к игре и задвоят лог
 * (второй UDP-порт не получит — напишет в лог, на остальное не влияет).
 */

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <winsock2.h>
#include <tlhelp32.h>
#include <stdio.h>
#include <stdarg.h>
#include <string.h>
#include <stdlib.h>

#define CMD_PORT 5577
#define CMD_FILE "cheat.cmd"

#define GAME_EXE      "kdgame.exe"
#define LOG_FILE      "kdr_trainer.log"
#define IMAGE_BASE    0x400000u
#define REGISTRY_VA   0x70F648u          /* массив dword-слотов, 0x400 байт */
#define REGISTRY_RVA  (REGISTRY_VA - IMAGE_BASE)

#define OFF_KEY        0x08              /* entity+8: мл. байт сторона, биты 8..10 и 16..21 — фильтры */
#define OFF_PERSON     0x18              /* entity+0x18 -> person */
#define OFF_STATS      0x4C              /* person+0x4C -> статы */
#define OFF_MP         0x0C              /* статы+0x0C: очки действия */
#define OFF_HP         0x1C              /* статы+0x1C: текущее ОЗ */
#define OFF_MAXREF     0x18              /* статы+0x18 -> +0x50: максимум ОЗ (только чтение) */
#define OFF_MAXHP      0x50

#define SIDE_PLAYER    4
#define SIDE_ENEMY     2
#define SIDE_CIVILIAN  8

#define CHEAT_VALUE    999

/* ------------------------------------------------------------------- лог -- */

static FILE *g_log = NULL;

static void out(const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    vprintf(fmt, ap);
    va_end(ap);
    fflush(stdout);
    if (g_log) {
        va_start(ap, fmt);
        vfprintf(g_log, fmt, ap);
        va_end(ap);
        fflush(g_log);
    }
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
    DWORD stats;      /* адрес стат-блока */
    int   hp, maxhp;  /* текущее/максимум ОЗ (maxhp = 0, если недоступно) */
    int   mp;         /* очки действия */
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
        b.stats = person >= 0x10000 ? rd32(person + OFF_STATS) : 0;
        b.raw_ok = 0;
        if (b.stats >= 0x10000) {
            b.hp = (int)rd32(b.stats + OFF_HP);
            b.mp = (int)rd32(b.stats + OFF_MP);
            DWORD ref = rd32(b.stats + OFF_MAXREF);
            b.maxhp = ref >= 0x10000 ? (int)rd32(ref + OFF_MAXHP) : 0;
            /* санка «человек»: живые ОЗ/ОД в разумных пределах, максимум валиден */
            if (b.hp >= 0 && b.hp <= 2000 && b.maxhp >= 1 && b.maxhp <= 2000 &&
                b.mp >= -100 && b.mp <= 500)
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

static void dump_bodies(int who) {
    body_t bodies[300];
    int n = scan_registry(bodies, 300, who);
    const char *title = who == 0 ? "ALL entities" : side_name(who);
    out("---- %s: %d ----\n", title, n);
    for (int i = 0; i < n; i++) {
        body_t *b = &bodies[i];
        int side = who ? who : (int)(rd32(b->entity + OFF_KEY) & 0xFF);
        out("  ent=%08lx side=%s %s hp=%d/%d mp=%d\n",
            (unsigned long)b->entity, side_name(side),
            b->raw_ok ? "human-ok" : "RAW",
            b->hp, b->maxhp, b->mp);
    }
}

/* ---------------------------------------------------------------- команды -- */

/* Обработать одну букву-команду. Возвращает 1, если это команда выхода. */
static int handle_cmd(char c) {
    switch (c) {
        case 'a': case 'A': out("HP cheat: %d touched\n", apply_cheat(1, 0)); return 0;
        case 'o': case 'O': out("MP cheat: %d touched\n", apply_cheat(0, 1)); return 0;
        case 'p': case 'P': dump_bodies(SIDE_PLAYER); return 0;
        case 'l': case 'L': dump_bodies(0); return 0;
        case 'k': case 'K': case 'q': case 'Q': out("quit command\n"); return 1;
        default: return 0;                      /* переводы строк и прочее молча */
    }
}

/* Разобрать буфер команд: каждая буква — команда. */
static int handle_cmd_buf(const char *buf, int len) {
    int quit = 0;
    for (int i = 0; i < len; i++)
        quit |= handle_cmd(buf[i]);
    return quit;
}

/* UDP 127.0.0.1:5577 — неблокирующий слушатель. */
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
    return s;
}

static int cmd_socket_poll(void) {
    if (g_cmd_sock == INVALID_SOCKET) return 0;
    char buf[256];
    for (;;) {
        int n = recvfrom(g_cmd_sock, buf, sizeof buf - 1, 0, NULL, NULL);
        if (n <= 0) return 0;                   // WSAEWOULDBLOCK и пр. — просто пусто
        buf[n] = 0;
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
        quit = handle_cmd_buf(buf, (int)got);
    }
    CloseHandle(h);
    DeleteFileA(CMD_FILE);
    return quit;
}

/* ------------------------------------------------------------------ main -- */

int main(void) {
    SetConsoleOutputCP(65001);
    g_log = fopen(LOG_FILE, "a");
    out("\nkdr_trainer: start, waiting for " GAME_EXE " ...\n");
    g_cmd_sock = cmd_socket_init();

    for (;;) {
        g_pid = find_game_pid();
        if (g_pid) break;
        if (cmd_socket_poll()) goto quit;       /* команды ждать игру не мешают */
        if (cmd_file_poll()) goto quit;
        Sleep(200);
    }

    g_proc = OpenProcess(PROCESS_VM_READ | PROCESS_VM_WRITE | PROCESS_VM_OPERATION |
                         PROCESS_QUERY_INFORMATION, FALSE, g_pid);
    if (!g_proc) {
        out("OpenProcess(%lu) failed: %lu\n", (unsigned long)g_pid, (unsigned long)GetLastError());
        if (g_log) fclose(g_log);
        return 1;
    }
    g_base = find_game_base(g_pid);
    if (!g_base) {
        out("module base of " GAME_EXE " not found\n");
        if (g_log) fclose(g_log);
        return 1;
    }
    out("attached: pid=%lu base=%08lx registry=%08lx\n",
        (unsigned long)g_pid, (unsigned long)g_base,
        (unsigned long)(g_base + REGISTRY_RVA));
    out("commands: A=999 hp  O=999 mp  P=dump squad  L=dump all  K=quit\n");
    out("  keyboard in game window (real Windows) | `echo a | nc -w1 127.0.0.1 %d` | `echo a >> %s`\n",
        CMD_PORT, CMD_FILE);

    int prevA = 0, prevO = 0, prevP = 0, prevL = 0, prevK = 0;
    for (;;) {
        if (!find_game_pid()) {
            out("game process is gone, exiting\n");
            break;
        }
        int a = GetAsyncKeyState('A') & 0x8000 ? 1 : 0;
        int o = GetAsyncKeyState('O') & 0x8000 ? 1 : 0;
        int p = GetAsyncKeyState('P') & 0x8000 ? 1 : 0;
        int l = GetAsyncKeyState('L') & 0x8000 ? 1 : 0;
        int k = GetAsyncKeyState('K') & 0x8000 ? 1 : 0;
        if (a && !prevA) out("HP cheat: %d touched\n", apply_cheat(1, 0));
        if (o && !prevO) out("MP cheat: %d touched\n", apply_cheat(0, 1));
        if (p && !prevP) dump_bodies(SIDE_PLAYER);
        if (l && !prevL) dump_bodies(0);
        if (k && !prevK) { out("quit key\n"); break; }
        prevA = a; prevO = o; prevP = p; prevL = l; prevK = k;

        if (cmd_socket_poll()) break;
        if (cmd_file_poll()) break;
        Sleep(33);
    }

    if (g_proc) CloseHandle(g_proc);
quit:
    if (g_cmd_sock != INVALID_SOCKET) closesocket(g_cmd_sock);
    WSACleanup();
    out("kdr_trainer: bye\n");
    if (g_log) fclose(g_log);
    return 0;
}
