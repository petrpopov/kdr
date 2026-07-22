//! System VFS: mount a disk fs and a pak, resolve/read across mounts, shadowing, and walk a
//! directory via FsGuider. Ground truth = a real temp dir + the committed enc_tiny.pak.
use mll_fs::fs_guider::FsGuider;
use mll_fs::fs_path::FsPath;
use mll_fs::hdd::HddSubFs;
use mll_fs::pak::PakReader;
use mll_fs::system::System;
use std::io::Write;
use std::sync::Arc;

const PAK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/enc_tiny.pak");

fn temp_root(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mllfs_sys_{}_{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn mount_resolve_read() {
    let root = temp_root("resolve");
    let disk = HddSubFs::new(root.to_str().unwrap());
    {
        let mut w = disk.write_at("only_on_disk.txt", b"disk data");
        w.flush().unwrap();
    }

    let mut sys = System::new();
    sys.mount(Arc::new(HddSubFs::new(root.to_str().unwrap())));
    sys.mount(Arc::new(PakReader::open_file(PAK, "pw123").unwrap()));

    // reads resolve to whichever mount owns the file
    assert_eq!(
        sys.read(&FsPath::new("only_on_disk.txt")).unwrap(),
        b"disk data"
    );
    assert_eq!(sys.read(&FsPath::new("f.txt")).unwrap(), b"hello mll_fs\n"); // from the pak
    assert!(sys.file_exists(&FsPath::new("big.txt")));
    assert_eq!(sys.file_size(&FsPath::new("f.txt")), Some(13));
    assert!(sys.read(&FsPath::new("nope")).is_err());

    // FsGuider walks the root: sees the pak's entries + the disk file
    let mut g = FsGuider::new(&sys, &FsPath::new(""));
    let mut names = Vec::new();
    while !g.is_done() {
        names.push(g.item().unwrap().name());
        g.next();
    }
    assert!(names.contains(&"f.txt".to_string()));
    assert!(names.contains(&"big.txt".to_string()));
    assert!(
        names.contains(&"only_on_disk.txt".to_string()),
        "names={names:?}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn later_mount_shadows() {
    let a = temp_root("shadow_a");
    let b = temp_root("shadow_b");
    HddSubFs::new(a.to_str().unwrap()).write_at("x.txt", b"from A");
    HddSubFs::new(b.to_str().unwrap()).write_at("x.txt", b"from B");

    let mut sys = System::new();
    sys.mount(Arc::new(HddSubFs::new(a.to_str().unwrap())));
    sys.mount(Arc::new(HddSubFs::new(b.to_str().unwrap()))); // shadows A
    assert_eq!(sys.read(&FsPath::new("x.txt")).unwrap(), b"from B");

    let _ = std::fs::remove_dir_all(&a);
    let _ = std::fs::remove_dir_all(&b);
}

// small test helper on HddSubFs
trait WriteAt {
    fn write_at(&self, name: &str, data: &[u8]) -> Box<dyn Write>;
}
impl WriteAt for HddSubFs {
    fn write_at(&self, name: &str, data: &[u8]) -> Box<dyn Write> {
        use mll_fs::sub_fs::SubFs;
        let mut w = self.write(&FsPath::new(name), false).unwrap();
        w.write_all(data).unwrap();
        w.flush().unwrap();
        w
    }
}
