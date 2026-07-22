use mll_fs::zip_archive::parse_central_directory;

#[test]
fn tiny_zip() {
    let img = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/tiny.zip")).unwrap();
    let e = parse_central_directory(&img).unwrap();
    assert_eq!(e.len(), 3);
    assert!(e[0].name == "dir/" && e[0].is_dir());
    assert!(e[1].name == "dir/a.txt" && e[1].uncomp_size == 5 && e[1].method == 8);
    assert!(e[2].name == "b.bin" && e[2].uncomp_size == 30 && e[2].method == 8);
}
