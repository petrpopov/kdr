//! THROWAWAY: raw general/lightmap/dat headers across the corpus.
use kdgame::level::document::LevelDocument;
use std::fs;
fn main() {
    let dir = "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps";
    let mut files: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "mllev"))
        .collect();
    files.sort();
    for path in files {
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let bytes = fs::read(&path).unwrap();
        // Parse with the lightmap reader disabled by locating the section directly.
        let doc = match LevelDocument::parse(&name, &bytes) {
            Ok(d) => d,
            Err(e) => {
                // find the section from the error-free structural walk is impossible; scan manually
                eprintln!("{name}: parse err {e}");
                continue;
            }
        };
        let Some(sec) = doc
            .sections
            .iter()
            .find(|s| s.path == "root/general/lightmap/dat")
        else {
            println!("{name}: no lightmap/dat");
            continue;
        };
        let entry = &bytes[sec.range.clone()];
        let nul = entry.iter().position(|&b| b == 0).unwrap();
        let so = nul + 1 + 4;
        let psize = u32::from_le_bytes(entry[so..so + 4].try_into().unwrap()) as usize;
        let p = &entry[so + 4..so + 4 + psize];
        let w = |i: usize| u32::from_le_bytes(p[i * 4..i * 4 + 4].try_into().unwrap());
        println!(
            "{name}: payload={psize} hdr w={} h={} bpp={} size={} (w*h*3={})",
            w(0),
            w(1),
            w(2),
            w(3),
            w(0) as u64 * w(1) as u64 * 3
        );
    }
}
