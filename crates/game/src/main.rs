//! KDR — final linked game binary. Aggregates every reimplemented engine module crate
//! into ONE executable (no runtime DLL boundaries; DevilutionX-style). Currently a stub:
//! it grows an actual entry point as the engine modules (vis, mll_core, ...) come online.
//! For now it just proves the workspace links the module crates into a binary.

fn main() {
    // Smoke: reference a symbol from a module crate so the binary actually links it.
    let _ = mll_fs::FsPath::new("");
    println!("kdr: engine modules linked (stub). Modules ported so far: mll_fs (read path).");
}
