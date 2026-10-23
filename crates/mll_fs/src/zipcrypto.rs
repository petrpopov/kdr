//! Traditional PKWARE ("ZipCrypto") stream cipher — the encryption used by the KDR
//! `.pak` files. Three 32-bit keys, seeded from constants + the password, advanced one
//! step per decrypted plaintext byte.
use crate::crc32::crc32_byte;

pub struct ZipCrypto {
    k0: u32,
    k1: u32,
    k2: u32,
}

impl ZipCrypto {
    pub fn new(password: &[u8]) -> Self {
        let mut z = ZipCrypto {
            k0: 0x1234_5678,
            k1: 0x2345_6789,
            k2: 0x3456_7890,
        };
        for &b in password {
            z.update(b);
        }
        z
    }

    /// Шифр, уже прошедший ввод пароля: три ключа из [`Self::keys`] (так порт хранит пароли паков).
    pub fn from_keys([k0, k1, k2]: [u32; 3]) -> Self {
        ZipCrypto { k0, k1, k2 }
    }

    /// Текущее состояние трёх ключей.
    pub fn keys(&self) -> [u32; 3] {
        [self.k0, self.k1, self.k2]
    }

    fn update(&mut self, plain: u8) {
        self.k0 = crc32_byte(self.k0, plain);
        self.k1 = self.k1.wrapping_add(self.k0 & 0xff);
        self.k1 = self.k1.wrapping_mul(134_775_813).wrapping_add(1);
        self.k2 = crc32_byte(self.k2, (self.k1 >> 24) as u8);
    }

    /// Decrypt one ciphertext byte, returning the plaintext and advancing the keys.
    pub fn decrypt_byte(&mut self, cipher: u8) -> u8 {
        let t = ((self.k2 | 2) & 0xffff) as u16;
        let ks = (t.wrapping_mul(t ^ 1) >> 8) as u8;
        let plain = cipher ^ ks;
        self.update(plain);
        plain
    }

    /// Расшифровать срез на месте: те же шаги, что и [`Self::decrypt_byte`], но ключи живут в регистрах на весь срез.
    pub fn decrypt_in_place(&mut self, data: &mut [u8]) {
        let (mut k0, mut k1, mut k2) = (self.k0, self.k1, self.k2);
        for b in data {
            let t = (k2 | 2) & 0xffff;
            let ks = (t.wrapping_mul(t ^ 1) >> 8) as u8;
            let plain = *b ^ ks;
            *b = plain;
            k0 = crc32_byte(k0, plain);
            k1 = k1
                .wrapping_add(k0 & 0xff)
                .wrapping_mul(134_775_813)
                .wrapping_add(1);
            k2 = crc32_byte(k2, (k1 >> 24) as u8);
        }
        (self.k0, self.k1, self.k2) = (k0, k1, k2);
    }
}
