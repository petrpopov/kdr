/* load_spike.c — NON-VERIFYING: prove the ORIGINAL vis_mesh.dll + its dependency DLLs LOAD under
 * wine and one trivial exported getter is callable, without a crash. This diffs NOTHING: no MASCEV04
 * mesh ships to trace (see ../../DEFERRED-ORACLE.md), so there is no output to compare. It only
 * de-risks the FUTURE differential oracle's transport (LoadLibrary/GetProcAddress under wine, the
 * DLL direct-call transport per docs/archive/00-canonical-module-flow.md — no Frida).
 *
 * Build+run:  ./build.sh   (i686-w64-mingw32-gcc -> load_spike.exe, stages the DLLs in a run dir)
 *             wine load_spike.exe <game_dir>
 * Prints "LOAD OK" on success. On failure it prints exactly which step failed (which DLL, or the
 * getter), so a wine/dep/ABI problem is diagnosable. Gates NOTHING — this task is optional.
 */
#include <windows.h>
#include <stdio.h>

/* vis_mesh.dll's import table lists: stlport, mll_fs, Storage, mutual, vis (+ KERNEL32, MSVCR110).
 * Load leaf-first so each DLL's own imports are already resolved when it loads. */
static const char *DEPS[] = {"stlport", "mutual", "mll_fs", "Storage", "vis", "vis_mesh"};
static const int   NDEPS  = (int)(sizeof(DEPS) / sizeof(DEPS[0]));

/* ?instance@MeshMgr@Vis@@SAPAV12@XZ  ==  static MeshMgr* __cdecl Vis::MeshMgr::instance(void).
 * Side-effect-free-ish: returns the process's MeshMgr singleton pointer. No mesh, no trace. */
static const char *GETTER = "?instance@MeshMgr@Vis@@SAPAV12@XZ";
typedef void *(__cdecl *instance_fn)(void);

int main(int argc, char **argv) {
    const char *dir = (argc > 1) ? argv[1] : ".";
    /* Let LoadLibrary resolve co-located deps from the run dir. */
    SetDllDirectoryA(dir);

    HMODULE mods[16] = {0};
    for (int i = 0; i < NDEPS; i++) {
        char path[MAX_PATH];
        snprintf(path, sizeof(path), "%s\\%s.dll", dir, DEPS[i]);
        mods[i] = LoadLibraryA(path);
        if (!mods[i]) {
            printf("LOAD FAIL: %s.dll (GetLastError=%lu)\n", DEPS[i],
                   (unsigned long)GetLastError());
            fflush(stdout);
            return 1;
        }
        printf("  loaded %s.dll @ %p\n", DEPS[i], (void *)mods[i]);
        fflush(stdout);
    }

    HMODULE vm = mods[NDEPS - 1]; /* vis_mesh.dll */
    FARPROC p = GetProcAddress(vm, GETTER);
    if (!p) {
        printf("LOAD FAIL: GetProcAddress(%s) (GetLastError=%lu)\n", GETTER,
               (unsigned long)GetLastError());
        fflush(stdout);
        return 2;
    }
    printf("  resolved MeshMgr::instance @ %p\n", (void *)p);
    fflush(stdout);

    /* Call the getter. If this crashes under wine the log stops here (loaded OK, call unstable);
     * that is a transport note, not a verification result. */
    instance_fn instance = (instance_fn)p;
    void *mgr = instance();
    printf("  MeshMgr::instance() -> %p\n", mgr);
    fflush(stdout);

    printf("LOAD OK\n");
    fflush(stdout);
    return 0;
}
