/* Direct-call oracle harness for mll_core's io::vprintf.
 *
 * Loads the ORIGINAL mll_core.dll (+ its stlport.dll / MSVCR110.dll dependencies) and drives the
 * real STLport/MSVC printf engine to capture ground-truth formatted output. Built with mingw i686
 * and run under wine on macOS (no VM). It is a throwaway TEST tool exercising the *original* binary;
 * it is NOT part of our shipped Rust port.
 *
 * Subcommand:
 *   printf <fmt> [arg ...]  -> {"fmt":..,"args":[..],"out":".."}
 *
 * The ORIGINAL export we call:
 *   ?vprintf@io@mll@@YA?AV?$basic_string@DV?$char_traits@D@_STL@@V?$allocator@D@2@@_STL@@PBDPAD@Z
 *   == `_STL::basic_string<char> __cdecl mll::io::vprintf(const char* fmt, char* va_list)`.
 * Under MSVC's __cdecl class-by-value ABI the real call is
 *   vprintf(basic_string* ret, const char* fmt, va_list ap)  -- hidden RVO pointer is the 1st arg.
 * `va_list` on x86 cdecl is just a `char*` to a contiguous block of the promoted vararg bytes:
 *   %d/%i/%u/%x/%X/%o/%c -> a 4-byte int; %f/%e/%g -> an 8-byte double (float promotes to double);
 *   %s -> a 4-byte pointer to a NUL-terminated string. We build that block from typed CLI tokens.
 *
 * Arg token grammar (natural x86-cdecl vararg layout):
 *   i:<dec>    signed int   (4 bytes)      json {"i":N}
 *   u:<dec>    unsigned int (4 bytes)      json {"u":N}
 *   f:<dec>    double       (8 bytes)      json {"f":X}   (emitted %.17g so Rust parses the exact f64)
 *   s:<ascii>  char* to literal argv text  json {"s":".."}
 *   sx:<hex>   char* to hex-decoded bytes   json {"s":".."}  (codepage-safe channel for non-ASCII)
 *
 * The harness emits the WHOLE golden line itself (fmt + args echoed from the tokens it parsed + the
 * captured out) so the escaping is consistent and the `out` field can only come from the DLL.
 */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* Exact mangled export name of mll::io::vprintf (see objdump -p mll_core.dll, ordinal 110). */
#define VPRINTF_MANGLED \
    "?vprintf@io@mll@@YA?AV?$basic_string@DV?$char_traits@D@_STL@@V?$allocator@D@2@@_STL@@PBDPAD@Z"
#define VPRINTF_RVA 0x8230 /* fallback if GetProcAddress fails */

static HMODULE g_core; /* mll_core.dll */

/* MSVC __cdecl, class-by-value: hidden return-object pointer is the first stack arg, returned in
 * EAX. `ap` is the va_list (a char* to our packed vararg block). */
typedef void*(__cdecl* vprintf_t)(void* ret, const char* fmt, void* ap);
static vprintf_t VP;

/* ------------------------------------------------------------------ packed va_list block */
static unsigned char g_va[8192];
static int g_va_off;

static void va_put(const void* src, int n) {
    if (g_va_off + n > (int)sizeof(g_va)) {
        fprintf(stderr, "harness: va block overflow\n");
        ExitProcess(9);
    }
    memcpy(g_va + g_va_off, src, n);
    g_va_off += n;
}

/* ------------------------------------------------------------------ JSON string escaping */
/* Escape for a JSON string: quote/backslash and C0 controls are escaped; every other byte
 * (including UTF-8 high bytes, e.g. Cyrillic) passes through literally so the golden stays valid
 * UTF-8 JSON that serde_json parses byte-for-byte. */
static void json_escape(const char* p, int len) {
    for (int i = 0; i < len; i++) {
        unsigned char c = (unsigned char)p[i];
        switch (c) {
            case '"': fputs("\\\"", stdout); break;
            case '\\': fputs("\\\\", stdout); break;
            case '\n': fputs("\\n", stdout); break;
            case '\r': fputs("\\r", stdout); break;
            case '\t': fputs("\\t", stdout); break;
            default:
                if (c < 0x20) {
                    printf("\\u%04x", c);
                } else {
                    putchar(c);
                }
        }
    }
}

/* ------------------------------------------------------------------ hex decode */
static int hexnib(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

/* Decode a hex string into a freshly malloc'd, NUL-terminated buffer; sets *out_len to byte count. */
static char* hex_decode(const char* hex, int* out_len) {
    int hl = (int)strlen(hex);
    int n = hl / 2;
    char* buf = (char*)malloc(n + 1);
    for (int i = 0; i < n; i++) {
        int hi = hexnib(hex[2 * i]);
        int lo = hexnib(hex[2 * i + 1]);
        if (hi < 0 || lo < 0) {
            fprintf(stderr, "harness: bad hex\n");
            ExitProcess(9);
        }
        buf[i] = (char)((hi << 4) | lo);
    }
    buf[n] = 0;
    *out_len = n;
    return buf;
}

/* Register a NUL-terminated string payload: store its pointer in the va block and echo JSON. The
 * buffer is intentionally leaked (one-shot process); the pointer must stay live across the call. */
static void arg_string(const char* bytes, int len) {
    char* dup = (char*)malloc(len + 1);
    memcpy(dup, bytes, len);
    dup[len] = 0;
    char* ptr = dup;
    va_put(&ptr, (int)sizeof(char*)); /* 4-byte pointer on i686 */
    fputs("{\"s\":\"", stdout);
    json_escape(dup, len);
    fputs("\"}", stdout);
}

/* Parse one CLI arg token: pack its bytes into the va block AND echo its JSON object. */
static void handle_arg(const char* tok) {
    if (strncmp(tok, "i:", 2) == 0) {
        long v = strtol(tok + 2, NULL, 10);
        int iv = (int)v;
        va_put(&iv, 4);
        printf("{\"i\":%ld}", (long)iv);
    } else if (strncmp(tok, "u:", 2) == 0) {
        unsigned long v = strtoul(tok + 2, NULL, 10);
        unsigned int uv = (unsigned int)v;
        va_put(&uv, 4);
        printf("{\"u\":%lu}", (unsigned long)uv);
    } else if (strncmp(tok, "f:", 2) == 0) {
        double d = strtod(tok + 2, NULL);
        va_put(&d, 8);
        printf("{\"f\":%.17g}", d);
    } else if (strncmp(tok, "sx:", 3) == 0) {
        int len = 0;
        char* bytes = hex_decode(tok + 3, &len);
        arg_string(bytes, len);
        free(bytes);
    } else if (strncmp(tok, "s:", 2) == 0) {
        arg_string(tok + 2, (int)strlen(tok + 2));
    } else {
        fprintf(stderr, "harness: unknown arg token %s\n", tok);
        ExitProcess(9);
    }
}

/* ------------------------------------------------------------------ printf subcommand */
static int cmd_printf(int argc, char** argv) {
    const char* fmt = argv[2];

    fputs("{\"fmt\":\"", stdout);
    json_escape(fmt, (int)strlen(fmt));
    fputs("\",\"args\":[", stdout);
    for (int i = 3; i < argc; i++) {
        if (i > 3) putchar(',');
        handle_arg(argv[i]);
    }
    putchar(']');

    /* Drive the ORIGINAL formatter: basic_string ret = mll::io::vprintf(fmt, va_block). */
    unsigned char obj[256];
    memset(obj, 0, sizeof(obj));
    VP(obj, fmt, g_va);

    /* STLport basic_string layout: [char* _M_start][char* _M_finish][...]. len = finish - start. */
    char* begin = *(char**)(obj + 0);
    char* end = *(char**)(obj + 4);
    long len = (long)(end - begin);
    if (len < 0 || len > (1 << 20)) {
        fprintf(stderr, "harness: implausible result length %ld\n", len);
        return 5;
    }
    fputs(",\"out\":\"", stdout);
    json_escape(begin, (int)len);
    fputs("\"}\n", stdout);
    return 0;
}

/* ------------------------------------------------------------------ setup */
static int load_dll(void) {
    g_core = LoadLibraryA("mll_core.dll"); /* pulls in stlport.dll + MSVCR110.dll as deps */
    if (!g_core) {
        fprintf(stderr, "LoadLibrary(mll_core.dll) failed: %lu\n", (unsigned long)GetLastError());
        return 0;
    }
    VP = (vprintf_t)(void*)GetProcAddress(g_core, VPRINTF_MANGLED);
    if (!VP) {
        VP = (vprintf_t)(void*)((char*)g_core + VPRINTF_RVA); /* fallback: base + IDA RVA */
    }
    return 1;
}

/* The original path shouldn't throw for well-defined printf inputs, but keep wine from popping a
 * crash dialog if something degenerate slips through: report + exit cleanly (never fabricate). */
static LONG WINAPI on_unhandled(EXCEPTION_POINTERS* ep) {
    fprintf(stderr, "harness: unhandled exception 0x%lx\n",
            (unsigned long)ep->ExceptionRecord->ExceptionCode);
    printf("{\"error\":\"exception\"}\n");
    fflush(stdout);
    ExitProcess(42);
    return EXCEPTION_EXECUTE_HANDLER; /* unreached */
}

int main(int argc, char** argv) {
    SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    SetUnhandledExceptionFilter(on_unhandled);
    if (argc < 3 || strcmp(argv[1], "printf") != 0) {
        fprintf(stderr, "usage: harness printf <fmt> [i:N|u:N|f:X|s:ascii|sx:hex ...]\n");
        return 2;
    }
    if (!load_dll()) {
        return 3;
    }
    return cmd_printf(argc, argv);
}
