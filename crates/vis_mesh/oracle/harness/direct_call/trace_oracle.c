/* trace_oracle.c — the DIFFERENTIAL ORACLE's original-side agent for `vis_mesh.dll`.
 *
 * Transport: DLL direct-call under wine (docs/archive/00-canonical-module-flow.md — LoadLibrary +
 * GetProcAddress, NO Frida; Frida is the exe/kdgame transport). The load half of this was already
 * de-risked by load_spike.c (see README.md).
 *
 * What it does, in the original binary:
 *     MeshMgr mgr(nullptr);                                   // ??0MeshMgr@Vis@@QAE@PAVAppFront@1@@Z
 *     MlObjHandle<Mesh> h = mgr.embedMesh(name, ifstream(masce_path), MlObjHandle());
 *     MeshState state(h);                                     // ??0MeshState@Vis@@QAE@V?$MlObjHandle...
 *     state.setWorld(world);                                  // identity unless -world is given
 *     for each ray in rays.txt:  printf("%d %.9g\n", i, state.traceRay(ray));
 *
 * The exact same MASCEV04 bytes and the exact same ray list are fed to the Rust port
 * (`cargo run -p vis_mesh --example trace_rays`), and the two distance streams are diffed. Nothing
 * here fabricates a golden: both sides are driven from one input file.
 *
 * ABI notes (each pinned from the DLL's own disassembly, not assumed):
 *   * Everything is MSVC __thiscall: `this` in ECX, args pushed right-to-left, callee pops.
 *   * `MlObjHandle<T>` is a 4-byte refcounted pointer: `??0MeshState@Vis@@QAE@V?$MlObjHandle...`
 *     ends in `ret $0x4` and stores its single dword arg into `this+8` before incrementing
 *     `[arg+4]`.
 *   * `embedMesh` returns a class by value, so MSVC passes a hidden return pointer as the FIRST
 *     STACK argument (after `this` in ECX): the function ends in `ret $0x10` == 4 dwords ==
 *     {retptr, name, istream, ownerHandle}. kdgame's own call site decompiles the same way.
 *   * `traceRay` and `setWorld` both end in `ret $0x4` (one by-reference argument each);
 *     `traceRay` returns its float in ST0, which is the C ABI on i686 anyway.
 *   * Object sizes are not exported, so every object this harness constructs lives in a
 *     generously over-sized, zeroed buffer. Over-allocating is safe; guessing a size is not.
 *
 * Build+run:  ./build.sh   (i686-w64-mingw32-gcc, stages the original DLLs in a run dir)
 *             wine trace_oracle.exe <dll_dir> <mesh.masce> <rays.txt>
 */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* vis_mesh.dll's import chain, leaf-first (same order load_spike.c proved). */
static const char *DEPS[] = {"stlport", "mutual", "mll_fs", "Storage", "vis", "vis_mesh"};
static const int NDEPS = (int)(sizeof(DEPS) / sizeof(DEPS[0]));

/* STLport's ios_base::openmode bits are a compile-time enum (not exported):
 * app=0x01 ate=0x02 binary=0x04 in=0x08 out=0x10 trunc=0x20. A mesh stream must be binary. */
#define STL_IOS_IN 0x08
#define STL_IOS_BINARY 0x04

#define STL_STRING_CTOR                                                                            \
    "??0?$basic_string@DV?$char_traits@D@_STL@@V?$allocator@D@2@@_STL@@QAE@PBDABV?$allocator@D@1@@Z"
#define STL_IFSTREAM_CTOR "??0?$basic_ifstream@DV?$char_traits@D@_STL@@@_STL@@QAE@PBDH@Z"
/* mutual.dll's process-wide resource registry. A freshly loaded `Mesh` registers itself through
 * `MlResourceMgr::instance()->insertResource(...)`, and `instance()` returns the static
 * `m_instance` that only a CONSTRUCTED MlResourceMgr sets — so without this, embedMesh faults on a
 * null `this` inside `mutual!insertResource` (measured: page fault at mutual+0x1181,
 * `mov (%ecx),%ecx` with ECX=0, reached from vis_mesh+0xae7b). kdgame's own call site does exactly
 * this too: `sub_431620` constructs an `MlResourceMgr` immediately before `MeshMgr(nullptr)`. */
#define MUTUAL_RESOURCEMGR_CTOR "??0MlResourceMgr@@QAE@XZ"
#define VM_MESHMGR_CTOR "??0MeshMgr@Vis@@QAE@PAVAppFront@1@@Z"
#define VM_EMBED_MESH                                                                              \
    "?embedMesh@MeshMgr@Vis@@QAE?AV?$MlObjHandle@VMesh@Vis@@@@ABV?$basic_string@DV?$char_traits@"   \
    "D@_STL@@V?$allocator@D@2@@_STL@@AAV?$basic_istream@DV?$char_traits@D@_STL@@@5@V?$MlObjHandle@" \
    "VMlObject@@@@@Z"
#define VM_MESHSTATE_CTOR "??0MeshState@Vis@@QAE@V?$MlObjHandle@VMesh@Vis@@@@@Z"
#define VM_SET_WORLD "?setWorld@MeshState@Vis@@QAEXABV?$base_matrix3@M@algebra@mll@@@Z"
#define VM_TRACE_RAY "?traceRay@MeshState@Vis@@QBEMABV?$base_ray3@M@geometry@mll@@@Z"
#define VM_TRACE_RAY_TYPED                                                                         \
    "?traceRay@MeshState@Vis@@QBEMABV?$base_ray3@M@geometry@mll@@W4TraceType@2@@Z"

typedef void *(__thiscall *ctor_fn)(void *self);
typedef void *(__thiscall *ctor_p_fn)(void *self, const void *arg);
typedef void *(__thiscall *ctor_pi_fn)(void *self, const char *path, int mode);
typedef void *(__thiscall *ctor_pp_fn)(void *self, const char *text, const void *allocator);
typedef void *(__thiscall *embed_fn)(void *self, void *ret, const void *name, void *stream,
                                     void *owner);
typedef void(__thiscall *set_world_fn)(void *self, const void *matrix);
typedef float(__thiscall *trace_fn)(void *self, const void *ray);
typedef float(__thiscall *trace_typed_fn)(void *self, const void *ray, int type);

/* base_ray3<float> — 24 bytes: { Vector3 direction @0 ; Point3 origin @12 } (RECON §4b/§6, the
 * same layout crates/vis_mesh/src/geometry.rs::Ray3 pins). */
typedef struct {
    float dir[3];
    float origin[3];
} Ray3;

/* Object scratch: no size is exported, so give every constructed object far more room than any
 * plausible layout needs and zero it first. */
#define OBJ_SLOP 4096
static char g_mgr[OBJ_SLOP];
static char g_state[OBJ_SLOP];
static char g_stream[OBJ_SLOP];
static char g_name[OBJ_SLOP];
static char g_resources[OBJ_SLOP];
static char g_allocator[64];

static void *must(HMODULE module, const char *symbol) {
    FARPROC p = GetProcAddress(module, symbol);
    if (!p) {
        printf("FAIL: GetProcAddress(%.60s...) err=%lu\n", symbol, (unsigned long)GetLastError());
        fflush(stdout);
        exit(2);
    }
    return (void *)p;
}

int main(int argc, char **argv) {
    if (argc < 4) {
        printf("usage: trace_oracle.exe <dll_dir> <mesh.masce> <rays.txt> [trace_type]\n");
        return 1;
    }
    const char *dir = argv[1];
    const char *mesh_path = argv[2];
    const char *rays_path = argv[3];
    int trace_type = (argc > 4) ? atoi(argv[4]) : -1; /* -1 == the untyped traceRay overload */

    SetDllDirectoryA(dir);
    HMODULE mods[8] = {0};
    for (int i = 0; i < NDEPS; i++) {
        char path[MAX_PATH];
        snprintf(path, sizeof(path), "%s\\%s.dll", dir, DEPS[i]);
        mods[i] = LoadLibraryA(path);
        if (!mods[i]) {
            printf("FAIL: LoadLibrary(%s.dll) err=%lu\n", DEPS[i], (unsigned long)GetLastError());
            return 1;
        }
    }
    HMODULE stl = mods[0], vm = mods[NDEPS - 1];

    HMODULE mutual = mods[1];
    ctor_fn resourcemgr_ctor = (ctor_fn)must(mutual, MUTUAL_RESOURCEMGR_CTOR);
    ctor_pp_fn string_ctor = (ctor_pp_fn)must(stl, STL_STRING_CTOR);
    ctor_pi_fn ifstream_ctor = (ctor_pi_fn)must(stl, STL_IFSTREAM_CTOR);
    ctor_p_fn meshmgr_ctor = (ctor_p_fn)must(vm, VM_MESHMGR_CTOR);
    embed_fn embed_mesh = (embed_fn)must(vm, VM_EMBED_MESH);
    ctor_p_fn meshstate_ctor = (ctor_p_fn)must(vm, VM_MESHSTATE_CTOR);
    set_world_fn set_world = (set_world_fn)must(vm, VM_SET_WORLD);
    trace_fn trace_ray = (trace_fn)must(vm, VM_TRACE_RAY);
    trace_typed_fn trace_ray_typed = (trace_typed_fn)must(vm, VM_TRACE_RAY_TYPED);
    printf("  resolved every symbol\n");
    fflush(stdout);

    /* _STL::basic_string<char> name("oracle") — the allocator argument is an empty class; a zeroed
     * buffer is a valid object for it. */
    memset(g_name, 0, sizeof(g_name));
    memset(g_allocator, 0, sizeof(g_allocator));
    string_ctor(g_name, "oracle", g_allocator);

    /* _STL::basic_ifstream<char> stream(mesh_path, in|binary). basic_ifstream derives (non-
     * virtually) from basic_istream, which is its first base, so the object address IS the
     * basic_istream& the callee wants. */
    memset(g_stream, 0, sizeof(g_stream));
    ifstream_ctor(g_stream, mesh_path, STL_IOS_IN | STL_IOS_BINARY);
    printf("  opened %s\n", mesh_path);
    fflush(stdout);

    memset(g_resources, 0, sizeof(g_resources));
    resourcemgr_ctor(g_resources); /* sets mutual's static m_instance — see the #define above */
    printf("  MlResourceMgr constructed\n");
    fflush(stdout);

    memset(g_mgr, 0, sizeof(g_mgr));
    meshmgr_ctor(g_mgr, NULL); /* AppFront* == NULL, exactly what kdgame's sub_431620 passes */
    printf("  MeshMgr constructed\n");
    fflush(stdout);

    void *handle = NULL;
    embed_mesh(g_mgr, &handle, g_name, g_stream, NULL);
    printf("  embedMesh -> handle %p\n", handle);
    fflush(stdout);
    if (!handle) {
        printf("FAIL: embedMesh returned a null handle (the stream was not accepted)\n");
        return 3;
    }

    memset(g_state, 0, sizeof(g_state));
    meshstate_ctor(g_state, handle);
    printf("  MeshState constructed\n");
    fflush(stdout);

    /* Identity world (row-major 4x4), so the traced geometry is the mesh's own model space and any
     * divergence is the tracer's, not a pose convention's. */
    static const float world[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    set_world(g_state, world);

    FILE *rays = fopen(rays_path, "r");
    if (!rays) {
        printf("FAIL: cannot open %s\n", rays_path);
        return 4;
    }
    char line[512];
    int index = 0;
    printf("RAYS BEGIN\n");
    while (fgets(line, sizeof(line), rays)) {
        Ray3 ray;
        if (sscanf(line, "%f %f %f %f %f %f", &ray.dir[0], &ray.dir[1], &ray.dir[2], &ray.origin[0],
                   &ray.origin[1], &ray.origin[2]) != 6) {
            continue;
        }
        float distance = (trace_type < 0) ? trace_ray(g_state, &ray)
                                          : trace_ray_typed(g_state, &ray, trace_type);
        printf("%d %.9g\n", index, (double)distance);
        index++;
    }
    fclose(rays);
    printf("RAYS END %d\n", index);
    fflush(stdout);
    return 0;
}
