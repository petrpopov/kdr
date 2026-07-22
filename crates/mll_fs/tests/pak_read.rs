use mll_fs::pak::PakReader;

const PAK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/enc_tiny.pak");

#[test]
fn read_encrypted_pak() {
    let pak = PakReader::open_file(PAK, "pw123").unwrap();
    assert!(pak.file_exists("f.txt"));
    assert!(!pak.file_exists("nope.txt"));
    assert_eq!(pak.file_size("f.txt"), Some(13));
    assert_eq!(pak.read("f.txt").unwrap(), b"hello mll_fs\n");
    let big = "paradise cracked ".repeat(400).into_bytes();
    assert_eq!(pak.read("big.txt").unwrap(), big);
}

#[test]
fn wrong_password_rejected() {
    let pak = PakReader::open_file(PAK, "wrongpw").unwrap();
    assert!(pak.read("f.txt").is_err());
}
