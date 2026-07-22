/* Direct-call oracle harness.
 *
 * Loads the ORIGINAL mll_fs.dll (+ its stlport.dll dependency) and drives them to capture
 * ground-truth outputs for behaviors that have no static ground truth. Built with mingw i686
 * and run under wine on macOS (no VM). It is a throwaway TEST tool that exercises the *original*
 * (STLport/MSVC) binaries; it is NOT part of our shipped Rust port.
 *
 * Subcommands (added incrementally per the oracle plan):
 *   fspath <raw>          -> {"input":..,"norm":..}      fs_path normalization (const char* ctor)
 *   strtest <s>           -> {"in":..,"out":..}          STLport basic_string round-trip (smoke)
 *
 * Function resolution: we take the load base of each DLL (HMODULE == base address under
 * Win/wine) and add the IDA RVAs. This is robust and does not depend on export-by-name. The
 * mll_fs image base in IDA is 0x10000000, so its RVA = (IDA address - 0x10000000); the values
 * below are those RVAs. stlport RVAs are relative to stlport's own base.
 */
#include <windows.h>
#include <stdio.h>
#include <string.h>

/* ------------------------------------------------------------------ module bases + RVA fns */
static HMODULE g_stl; /* stlport.dll */
static HMODULE g_fs;  /* mll_fs.dll  */

#define STL_FN(rva, ty) ((ty)(void*)((char*)g_stl + (rva)))
#define FS_FN(rva, ty) ((ty)(void*)((char*)g_fs + (rva)))

/* stlport.dll RVAs (from the plan's recon) */
#define RVA_STR_CTOR 0x6F40 /* basic_string(const char*, const allocator&) */
#define RVA_STR_CSTR 0x8DD0 /* const char* c_str() const                   */
#define RVA_STR_DTOR 0x7780 /* ~basic_string()                             */

/* mll_fs.dll RVAs */
#define RVA_FS_PATH_CTOR 0x49C0  /* fs_path(const char*)                       */
#define RVA_MASK_CTOR 0x8020     /* mask_regex(const basic_string& mask)       */
#define RVA_MASK_IS_VALID 0x8F30 /* bool is_valid(const basic_string&) const   */
/* zip_sub_fs (all __thiscall, take a const fs_path*) */
#define RVA_ZIP_CTOR 0xF3F0   /* zip_sub_fs(const basic_string& pak, const basic_string& pw) */
#define RVA_ZIP_EXISTS 0xFC70 /* bool file_exists(const fs_path&) const     */
#define RVA_ZIP_SIZE 0xFCF0   /* unsigned file_size(const fs_path&) const   */
#define RVA_ZIP_ISDIR 0xFD80  /* bool is_dir(const fs_path&) const          */
#define RVA_ZIP_DATE 0xFA10   /* __int64 date(const fs_path&) const         */
/* hdd_sub_fs (disk fs mounted at a root; ops take a const fs_path* relative to the root) */
#define RVA_HDD_CTOR 0x57A0   /* hdd_sub_fs(const basic_string& root)       */
#define RVA_HDD_EXISTS 0x5EB0 /* bool file_exists(const fs_path&) const     */
#define RVA_HDD_SIZE 0x5F20   /* unsigned file_size(const fs_path&) const   */
#define RVA_HDD_ISDIR 0x5FA0  /* bool is_dir(const fs_path&) const          */
#define RVA_HDD_DATE 0x5DA0   /* __int64 date(const fs_path&) const         */

/* ------------------------------------------------------------------ STLport basic_string */
typedef void*(__thiscall* stl_str_ctor_t)(void* self, const char* s, const void* alloc);
typedef const char*(__thiscall* stl_str_cstr_t)(void* self);
typedef void(__thiscall* stl_str_dtor_t)(void* self);

/* An STLport basic_string object is small; 256 zeroed bytes is comfortably larger. The
 * allocator<char> is empty/stateless, so any valid pointer works as the `alloc` argument. */
#define OBJ_BYTES 256

/* Construct an STLport basic_string(s) into caller-provided buf (>= OBJ_BYTES, will be zeroed). */
static void* mk_string(unsigned char* buf, const char* s) {
    static char dummy_alloc; /* stateless allocator<char> */
    memset(buf, 0, OBJ_BYTES);
    STL_FN(RVA_STR_CTOR, stl_str_ctor_t)(buf, s, &dummy_alloc);
    return buf;
}

static const char* str_cstr(void* bs) {
    return STL_FN(RVA_STR_CSTR, stl_str_cstr_t)(bs);
}

static void str_dtor(void* bs) {
    STL_FN(RVA_STR_DTOR, stl_str_dtor_t)(bs);
}

/* ------------------------------------------------------------------ fs_path */
typedef void*(__thiscall* fs_path_ctor_t)(void* self, const char* raw);

/* ------------------------------------------------------------------ mask_regex */
typedef void*(__thiscall* mask_ctor_t)(void* self, const void* mask_str);
typedef char(__thiscall* mask_is_valid_t)(void* self, const void* name_str);

/* ------------------------------------------------------------------ zip_sub_fs */
typedef void*(__thiscall* zip_ctor_t)(void* self, const void* pak_str, const void* pw_str);
typedef char(__thiscall* zip_bool_t)(void* self, const void* fs_path);
typedef unsigned(__thiscall* zip_uint_t)(void* self, const void* fs_path);
typedef long long(__thiscall* zip_i64_t)(void* self, const void* fs_path);

/* ------------------------------------------------------------------ hdd_sub_fs */
/* Query ops share the (self, const fs_path*) shape with zip_sub_fs above. */
typedef void*(__thiscall* hdd_ctor_t)(void* self, const void* root_str);

/* ------------------------------------------------------------------ util */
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

static int load_dlls(void) {
    g_fs = LoadLibraryA("mll_fs.dll"); /* pulls in stlport/boost_regex/zlib as deps */
    if (!g_fs) {
        fprintf(stderr, "LoadLibrary(mll_fs.dll) failed: %lu\n", (unsigned long)GetLastError());
        return 0;
    }
    g_stl = LoadLibraryA("stlport.dll"); /* already loaded as a dep; ups the refcount */
    if (!g_stl) {
        fprintf(stderr, "LoadLibrary(stlport.dll) failed: %lu\n", (unsigned long)GetLastError());
        return 0;
    }
    return 1;
}

/* ------------------------------------------------------------------ subcommands */

/* fspath <raw>: run fs_path(const char*) and read back the normalized STLport string, which
 * lives in the fs_path's embedded basic_string at object offset 0 ([char* begin][char* end]). */
static int cmd_fspath(const char* raw) {
    unsigned char obj[OBJ_BYTES];
    memset(obj, 0, sizeof(obj));
    FS_FN(RVA_FS_PATH_CTOR, fs_path_ctor_t)(obj, raw);

    char* begin = *(char**)(obj + 0);
    char* end = *(char**)(obj + 4);
    int len = (int)(end - begin);
    if (len < 0 || len > 4096) {
        fprintf(stderr, "implausible normalized length %d\n", len);
        return 5;
    }
    printf("{\"input\":\"");
    print_escaped(raw, (int)strlen(raw));
    printf("\",\"norm\":\"");
    print_escaped(begin, len);
    printf("\"}\n");
    return 0;
}

/* strtest <s>: build an STLport basic_string from s, read it back via c_str(), print the
 * round-trip. Smoke test that the string helpers (ctor/c_str) work under wine. */
static int cmd_strtest(const char* s) {
    unsigned char bs[OBJ_BYTES];
    mk_string(bs, s);
    const char* got = str_cstr(bs);
    printf("{\"in\":\"");
    print_escaped(s, (int)strlen(s));
    printf("\",\"out\":\"");
    if (got) {
        print_escaped(got, (int)strlen(got));
    }
    printf("\"}\n");
    str_dtor(bs);
    return 0;
}

/* mask <mask> <name>: construct mask_regex(mask), call is_valid(name), print the boolean.
 * The mask_regex copies the mask string into a boost regex, so we destruct our input strings
 * afterwards; the mask_regex object itself leaks (fine for a one-shot process). */
static int cmd_mask(const char* mask, const char* name) {
    unsigned char s_mask[OBJ_BYTES], s_name[OBJ_BYTES], mask_obj[OBJ_BYTES];
    mk_string(s_mask, mask);
    mk_string(s_name, name);
    memset(mask_obj, 0, sizeof(mask_obj));
    FS_FN(RVA_MASK_CTOR, mask_ctor_t)(mask_obj, s_mask);
    char m = FS_FN(RVA_MASK_IS_VALID, mask_is_valid_t)(mask_obj, s_name);

    printf("{\"mask\":\"");
    print_escaped(mask, (int)strlen(mask));
    printf("\",\"name\":\"");
    print_escaped(name, (int)strlen(name));
    printf("\",\"match\":%s}\n", (m & 1) ? "true" : "false");

    str_dtor(s_mask);
    str_dtor(s_name);
    return 0;
}

/* zip <pak> <pw> <path>: construct zip_sub_fs(pak, pw), build fs_path(path), and query all four
 * metadata ops. Prints one line with every field so a single wine call yields a full golden.
 * The zip_sub_fs object may embed sizeable state, so we give it a generous zeroed buffer. */
static int cmd_zip(const char* pak, const char* pw, const char* path) {
    unsigned char s_pak[OBJ_BYTES], s_pw[OBJ_BYTES], fsp[OBJ_BYTES];
    static unsigned char zip_obj[4096]; /* generous; static so it's zero-initialized */
    mk_string(s_pak, pak);
    mk_string(s_pw, pw);
    memset(zip_obj, 0, sizeof(zip_obj));
    FS_FN(RVA_ZIP_CTOR, zip_ctor_t)(zip_obj, s_pak, s_pw);

    memset(fsp, 0, sizeof(fsp));
    FS_FN(RVA_FS_PATH_CTOR, fs_path_ctor_t)(fsp, path);

    char ex = FS_FN(RVA_ZIP_EXISTS, zip_bool_t)(zip_obj, fsp);
    unsigned sz = FS_FN(RVA_ZIP_SIZE, zip_uint_t)(zip_obj, fsp);
    char dir = FS_FN(RVA_ZIP_ISDIR, zip_bool_t)(zip_obj, fsp);
    long long dt = FS_FN(RVA_ZIP_DATE, zip_i64_t)(zip_obj, fsp);

    printf("{\"path\":\"");
    print_escaped(path, (int)strlen(path));
    printf("\",\"exists\":%s,\"size\":%u,\"is_dir\":%s,\"date\":%lld}\n", (ex & 1) ? "true" : "false",
           sz, (dir & 1) ? "true" : "false", dt);

    str_dtor(s_pak);
    str_dtor(s_pw);
    return 0;
}

/* hdd <root> <path>: construct hdd_sub_fs(root), build fs_path(path), query all four metadata
 * ops on the real disk under the wine-visible <root>. Same output shape as `zip`. */
static int cmd_hdd(const char* root, const char* path) {
    unsigned char s_root[OBJ_BYTES], fsp[OBJ_BYTES];
    static unsigned char hdd_obj[4096];
    mk_string(s_root, root);
    memset(hdd_obj, 0, sizeof(hdd_obj));
    FS_FN(RVA_HDD_CTOR, hdd_ctor_t)(hdd_obj, s_root);

    memset(fsp, 0, sizeof(fsp));
    FS_FN(RVA_FS_PATH_CTOR, fs_path_ctor_t)(fsp, path);

    /* For a NON-existent path the original's file_size/date return UNINITIALIZED garbage (the
     * _finddata struct is never populated) — non-deterministic, so we don't query or record them
     * (see oracle/KNOWN_DIVERGENCES.md). Only the well-defined `exists`==false is meaningful. */
    char ex = FS_FN(RVA_HDD_EXISTS, zip_bool_t)(hdd_obj, fsp);
    unsigned sz = 0;
    char dir = 0;
    long long dt = 0;
    if (ex & 1) {
        sz = FS_FN(RVA_HDD_SIZE, zip_uint_t)(hdd_obj, fsp);
        dir = FS_FN(RVA_HDD_ISDIR, zip_bool_t)(hdd_obj, fsp);
        dt = FS_FN(RVA_HDD_DATE, zip_i64_t)(hdd_obj, fsp);
    }

    printf("{\"path\":\"");
    print_escaped(path, (int)strlen(path));
    printf("\",\"exists\":%s,\"size\":%u,\"is_dir\":%s,\"date\":%lld}\n", (ex & 1) ? "true" : "false",
           sz, (dir & 1) ? "true" : "false", dt);

    str_dtor(s_root);
    return 0;
}

static int dispatch(int argc, char** argv) {
    const char* cmd = argv[1];
    if (strcmp(cmd, "fspath") == 0 && argc >= 3) {
        return cmd_fspath(argv[2]);
    }
    if (strcmp(cmd, "strtest") == 0 && argc >= 3) {
        return cmd_strtest(argv[2]);
    }
    if (strcmp(cmd, "mask") == 0 && argc >= 4) {
        return cmd_mask(argv[2], argv[3]);
    }
    if (strcmp(cmd, "zip") == 0 && argc >= 5) {
        return cmd_zip(argv[2], argv[3], argv[4]);
    }
    if (strcmp(cmd, "hdd") == 0 && argc >= 4) {
        return cmd_hdd(argv[2], argv[3]);
    }
    fprintf(stderr, "unknown subcommand or missing args: %s\n", cmd);
    return 2;
}

/* The ORIGINAL code throws C++ exceptions (via boost_regex) on degenerate inputs — e.g. an
 * empty or otherwise un-compilable mask. Under wine an *unhandled* one pops a GUI crash dialog
 * (winedbg) and aborts the whole capture. mingw's GCC has no `__try/__except`, so we install a
 * top-level unhandled-exception filter (which REPLACES wine's default dialog-popping handler):
 * it prints {"error":"exception"} and exits cleanly. Combined with SetErrorMode, no dialog
 * appears. We only capture well-defined inputs; degenerate cases are excluded from the goldens
 * and documented — never fabricated. */
static LONG WINAPI on_unhandled(EXCEPTION_POINTERS* ep) {
    fprintf(stderr, "harness: unhandled exception 0x%lx\n",
            (unsigned long)ep->ExceptionRecord->ExceptionCode);
    printf("{\"error\":\"exception\"}\n");
    fflush(stdout);
    fflush(stderr);
    ExitProcess(42);
    return EXCEPTION_EXECUTE_HANDLER; /* unreached */
}

int main(int argc, char** argv) {
    SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    SetUnhandledExceptionFilter(on_unhandled);
    if (argc < 2) {
        fprintf(stderr, "usage: harness <subcommand> [args]\n"
                        "  fspath <raw>        fs_path normalization\n"
                        "  strtest <s>         STLport basic_string round-trip (smoke)\n"
                        "  mask <mask> <name>  does <name> match DOS-mask <mask>\n"
                        "  zip <pak> <pw> <path>   zip_sub_fs exists/size/is_dir/date for <path>\n");
        return 2;
    }
    if (!load_dlls()) {
        return 3;
    }
    return dispatch(argc, argv);
}
