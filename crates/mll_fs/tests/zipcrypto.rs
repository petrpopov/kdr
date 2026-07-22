use mll_fs::zipcrypto::ZipCrypto;

#[test]
fn reference_vector() {
    // password "test", plaintext {0..7}; ciphertext from the canonical PKWARE encryptor.
    let cipher = [0xdf, 0xdf, 0x8a, 0x8c, 0xbd, 0xb0, 0xfb, 0x9c];
    let mut zc = ZipCrypto::new(b"test");
    let plain: Vec<u8> = cipher.iter().map(|&c| zc.decrypt_byte(c)).collect();
    assert_eq!(plain, vec![0, 1, 2, 3, 4, 5, 6, 7]);
}
