/* Direct-call oracle harness (Plan 4).
 *
 * Loads the ORIGINAL mll_fs.dll and drives it to capture ground-truth outputs for behaviors
 * that have no static ground truth — here, fs_path normalization. Built with mingw i686 and
 * run under wine on macOS (no VM). It is a throwaway TEST tool that exercises the *original*
 * (STLport/MSVC) binary; it is NOT part of our shipped Rust port.
 *
 * We use `mll::fs::fs_path::fs_path(const char*)` (mangled ??0fs_path@fs@mll@@QAE@PBD@Z, thiscall):
 * it takes a plain C string, so no STLport string needs to be constructed on input. After the
 * ctor runs, the normalized path lives in the fs_path's embedded STLport basic_string at object
 * offset 0, laid out as [char* begin][char* end] (confirmed in analyzeRawData). We read it back
 * and print JSON: {"input": "...", "norm": "..."}.
 *
 * Usage:  wine harness.exe "Some\\Raw/PATH/"
 */
#include <windows.h>
#include <stdio.h>
#include <string.h>

typedef void*(__thiscall* fs_path_ctor_t)(void* self, const char* raw);

static void print_escaped(const char* p, int len) {
    for (int i = 0; i < len; i++) {
        char c = p[i];
        if (c == '\\' || c == '"') {
            putchar('\\');
            putchar(c);
        } else {
            putchar(c);
        }
    }
}

int main(int argc, char** argv) {
    if (argc < 2) {
        fprintf(stderr, "usage: harness <raw-path>\n");
        return 2;
    }
    HMODULE h = LoadLibraryA("mll_fs.dll");
    if (!h) {
        fprintf(stderr, "LoadLibrary(mll_fs.dll) failed: %lu\n", (unsigned long)GetLastError());
        return 3;
    }
    fs_path_ctor_t ctor =
        (fs_path_ctor_t)(void*)GetProcAddress(h, "??0fs_path@fs@mll@@QAE@PBD@Z");
    if (!ctor) {
        fprintf(stderr, "GetProcAddress(fs_path ctor) failed\n");
        return 4;
    }

    /* fs_path object: an STLport basic_string (offset 0) + a component list. 128 bytes is
     * comfortably larger than the object; zero it so a short read is well-defined. */
    unsigned char obj[128];
    memset(obj, 0, sizeof(obj));
    ctor(obj, argv[1]);

    char* begin = *(char**)(obj + 0);
    char* end = *(char**)(obj + 4);
    int len = (int)(end - begin);
    if (len < 0 || len > 4096) {
        fprintf(stderr, "implausible normalized length %d\n", len);
        return 5;
    }

    printf("{\"input\":\"");
    print_escaped(argv[1], (int)strlen(argv[1]));
    printf("\",\"norm\":\"");
    print_escaped(begin, len);
    printf("\"}\n");
    return 0;
}
