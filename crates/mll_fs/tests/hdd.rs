//! Real-filesystem oracle for HddSubFs: a temp dir IS the ground truth. Write files via the
//! sub-fs, then read/list/stat them back and compare to what we wrote.
use mll_fs::fs_path::FsPath;
use mll_fs::hdd::HddSubFs;
use mll_fs::sub_fs::SubFs;
use std::io::Write;

fn temp_root(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mllfs_hdd_{}_{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn disk_roundtrip() {
    let root = temp_root("roundtrip");
    let fs = HddSubFs::new(root.to_str().unwrap());

    let p = FsPath::new("sub/a.txt");
    fs.make_dir(&FsPath::new("sub")).unwrap();
    {
        let mut w = fs.write(&p, false).unwrap();
        w.write_all(b"hello disk").unwrap();
    }
    assert!(fs.file_exists(&p));
    assert_eq!(fs.file_size(&p), Some(10));
    assert_eq!(fs.read(&p).unwrap(), b"hello disk");
    assert!(fs.is_dir(&FsPath::new("sub")));
    assert!(!fs.is_dir(&p));
    assert!(!fs.system_readonly());
    assert!(fs.date(&p) > 0);

    let listed = fs.list(&FsPath::new("sub"));
    assert!(listed.contains(&"a.txt".to_string()), "list={listed:?}");

    fs.delete_file(&p).unwrap();
    assert!(!fs.file_exists(&p));

    // reading a missing file is an error (== the original's fs_stream_fail)
    assert!(fs.read(&p).is_err());

    let _ = std::fs::remove_dir_all(&root);
}
