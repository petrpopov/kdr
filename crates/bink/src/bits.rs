//! Чтение битов Bink: поток — 32-битные слова little-endian, биты берутся с МЛАДШЕГО
//! (wiki multimedia.cx «Bink Video»: «Bitstream is read LSB from 32-bit little-endian words»).
//! Для LE-слов это то же, что побайтово с младшего бита, поэтому читаем прямо байты.
//!
//! Чтение за концом не паникует: отдаёт нули и взводит [`BitReader::overrun`] — повреждённый
//! пакет даёт мусорный кадр, а не падение игры.

pub struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    overrun: bool,
}

impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            overrun: false,
        }
    }

    /// Сколько бит всего в буфере.
    pub fn len_bits(&self) -> usize {
        self.data.len() * 8
    }

    /// Текущая позиция в битах от начала.
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// Сколько бит осталось (0, если позиция ушла за конец).
    pub fn left(&self) -> usize {
        self.len_bits().saturating_sub(self.pos)
    }

    /// Было ли чтение за концом буфера.
    pub fn overrun(&self) -> bool {
        self.overrun
    }

    /// Следующие `n` (≤ 32) бит без сдвига позиции; за концом — нули.
    #[inline]
    pub fn peek(&self, n: u32) -> u32 {
        debug_assert!(n <= 32);
        if n == 0 {
            return 0;
        }
        let byte = self.pos >> 3;
        let shift = (self.pos & 7) as u32;
        let mut word = [0u8; 8];
        if byte < self.data.len() {
            let end = (byte + 8).min(self.data.len());
            word[..end - byte].copy_from_slice(&self.data[byte..end]);
        }
        let v = u64::from_le_bytes(word) >> shift;
        (v & ((1u64 << n) - 1)) as u32
    }

    /// Сдвинуть позицию на `n` бит.
    #[inline]
    pub fn skip(&mut self, n: usize) {
        self.pos += n;
        if self.pos > self.len_bits() {
            self.overrun = true;
        }
    }

    /// Прочитать `n` (≤ 32) бит.
    #[inline]
    pub fn read(&mut self, n: u32) -> u32 {
        let v = self.peek(n);
        self.skip(n as usize);
        v
    }

    /// Один бит как `bool`.
    #[inline]
    pub fn bit(&mut self) -> bool {
        self.read(1) != 0
    }

    /// Выровнять позицию на границу 32-битного слова.
    pub fn align32(&mut self) {
        let rem = self.pos & 31;
        if rem != 0 {
            self.skip(32 - rem);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lsb_first_across_bytes() {
        // 0b1010_1100, 0b0000_0011
        let data = [0xAC, 0x03];
        let mut br = BitReader::new(&data);
        assert_eq!(br.read(2), 0b00);
        assert_eq!(br.read(3), 0b011);
        assert_eq!(br.read(5), 0b11_101);
        assert_eq!(br.read(6), 0);
        assert!(!br.overrun());
        assert_eq!(br.read(4), 0);
        assert!(br.overrun());
    }

    #[test]
    fn align_goes_to_next_word() {
        let data = [0xFF; 8];
        let mut br = BitReader::new(&data);
        br.read(1);
        br.align32();
        assert_eq!(br.pos(), 32);
        br.align32();
        assert_eq!(br.pos(), 32);
    }
}
