//! Декодер видео Bink 1, ревизия `i`.
//!
//! Устройство кадра (wiki multimedia.cx «Bink Video»): три плоскости Y, U, V (4:2:0), каждая
//! делится на блоки 8×8. Перед плоскостями ревизии `i` — 32-битное слово размера (пропускаем).
//! Плоскость начинается с описаний девяти «пачек» значений (тип блока, подтип, цвета, узоры,
//! смещения X/Y, DC внутри- и межкадровых блоков, длины серий); дальше по строкам блоков:
//! в начале строки каждая пачка, если её запас исчерпан, дочитывает следующую порцию, потом
//! блоки строки берут из пачек значения по порядку. Плоскость заканчивается выравниванием на
//! 32 бита.
//!
//! Типы блоков: 0 пропуск (копия из прошлого кадра), 1 блок 16×16 (подтип 3/5/6/8/9, кадр 8×8
//! растягивается вдвое), 2 сдвиг, 3 серия, 4 сдвиг + остаток, 5 внутрикадровый DCT, 6 заливка,
//! 7 сдвиг + DCT, 8 два цвета по узору, 9 сырые пиксели.
//!
//! Таблицы (порядок обхода, узоры, деревья Хаффмана, деквантование) сняты из `binkw32.dll`
//! самой игры (`tables.rs`, генератор `tools/bink_tables.py`). Разбор коэффициентов DCT и
//! «остатка», целочисленное обратное DCT и ширины счётчиков пачек на wiki не описаны —
//! {ВЫВ}: восстановлены по описанию формата и сверены с эталонным декодированием
//! (`tests/reference.rs`: совпадение плоскостей YUV побайтно на роликах всех игр).

use crate::bits::BitReader;
use crate::container::{Error, Result};
use crate::tables;

// Номера пачек.
const BLOCK_TYPES: usize = 0;
const SUB_BLOCK_TYPES: usize = 1;
const COLORS: usize = 2;
const PATTERN: usize = 3;
const X_OFF: usize = 4;
const Y_OFF: usize = 5;
const INTRA_DC: usize = 6;
const INTER_DC: usize = 7;
const RUN: usize = 8;
const BUNDLES: usize = 9;

// Типы блоков.
const SKIP: i32 = 0;
const SCALED: i32 = 1;
const MOTION: i32 = 2;
const RUN_BLOCK: i32 = 3;
const RESIDUE: i32 = 4;
const INTRA: i32 = 5;
const FILL: i32 = 6;
const INTER: i32 = 7;
const PATTERN_BLOCK: i32 = 8;
const RAW: i32 = 9;

/// DC читается 11 битами (у межкадрового — 10 бит + знак).
const DC_START_BITS: u32 = 11;

/// Таблица быстрого декодирования одного из 16 деревьев: индекс — следующие 7 бит потока,
/// значение — (номер кода, длина). Самый длинный код дерева — 7 бит.
struct HuffTable {
    lut: [(u8, u8); 128],
}

impl HuffTable {
    fn build(tree: usize) -> Self {
        let mut lut = [(0u8, 0u8); 128];
        for sym in 0..16 {
            let len = tables::TREE_LENS[tree][sym] as usize;
            let code = tables::TREE_CODES[tree][sym] as usize;
            for ext in 0..(1usize << (7 - len)) {
                lut[code | (ext << len)] = (sym as u8, len as u8);
            }
        }
        Self { lut }
    }
}

/// Дерево из потока: номер одного из 16 стандартных деревьев + перестановка символов.
#[derive(Clone, Copy)]
struct Tree {
    table: usize,
    syms: [u8; 16],
}

impl Default for Tree {
    fn default() -> Self {
        Self {
            table: 0,
            syms: std::array::from_fn(|i| i as u8),
        }
    }
}

impl Tree {
    /// Описание дерева: 4 бита номер; у ненулевого — либо явный список первых символов
    /// (флаг 1, 3 бита «сколько минус один», по 4 бита символ; остальные по порядку), либо
    /// перемешивание слияниями (флаг 0, 2 бита глубины; на каждом шаге соседние группы
    /// размера 1, 2, 4, 8 сливаются по битам из потока) — wiki «Bink Video», Huffman trees.
    fn read(br: &mut BitReader) -> Self {
        let table = br.read(4) as usize;
        let mut syms: [u8; 16] = std::array::from_fn(|i| i as u8);
        if table == 0 {
            return Self { table, syms };
        }
        if br.bit() {
            let count = br.read(3) as usize + 1;
            let mut used = [false; 16];
            let mut out = Vec::with_capacity(16);
            for _ in 0..count {
                let s = br.read(4) as usize;
                out.push(s as u8);
                used[s] = true;
            }
            for (s, u) in used.iter().enumerate() {
                if !u {
                    out.push(s as u8);
                }
            }
            // Повтор символа в явном списке дал бы больше 16 — лишнее отбрасываем.
            for (i, s) in out.into_iter().take(16).enumerate() {
                syms[i] = s;
            }
        } else {
            let depth = br.read(2) as usize;
            for level in 0..=depth {
                let size = 1usize << level;
                let mut merged = [0u8; 16];
                for start in (0..16).step_by(size * 2) {
                    let (a, b) = (
                        &syms[start..start + size],
                        &syms[start + size..start + 2 * size],
                    );
                    let (mut i, mut j, mut k) = (0, 0, start);
                    while i < size && j < size {
                        if br.bit() {
                            merged[k] = b[j];
                            j += 1;
                        } else {
                            merged[k] = a[i];
                            i += 1;
                        }
                        k += 1;
                    }
                    for &v in a[i..].iter().chain(&b[j..]) {
                        merged[k] = v;
                        k += 1;
                    }
                }
                syms = merged;
            }
        }
        Self { table, syms }
    }
}

/// Пачка значений: порция, дочитываемая в начале строки блоков, и курсор потребления.
#[derive(Default)]
struct Bundle {
    tree: Tree,
    /// Ширина счётчика порции в битах.
    count_bits: u32,
    values: Vec<i32>,
    read_pos: usize,
    /// Порция нулевой длины — пачка в этой плоскости кончилась.
    ended: bool,
}

impl Bundle {
    fn reset(&mut self) {
        self.values.clear();
        self.read_pos = 0;
        self.ended = false;
    }

    /// Начало новой порции: `None`, если запас ещё не съеден или пачка кончилась.
    fn begin(&mut self, br: &mut BitReader) -> Option<usize> {
        if self.ended || self.values.len() > self.read_pos {
            return None;
        }
        let count = br.read(self.count_bits) as usize;
        if count == 0 {
            self.ended = true;
            return None;
        }
        Some(count)
    }

    #[inline]
    fn next(&mut self) -> i32 {
        let v = self.values.get(self.read_pos).copied().unwrap_or(0);
        self.read_pos += 1;
        v
    }
}

/// Одна плоскость с запасом по краям: блок 16×16 у последнего столбца/строки пишет на 8
/// пикселей дальше сетки 8×8.
#[derive(Clone)]
struct Plane {
    width: usize,
    height: usize,
    stride: usize,
    rows: usize,
    data: Vec<u8>,
}

impl Plane {
    fn new(width: usize, height: usize) -> Self {
        let stride = (width.div_ceil(8) + 1) * 8;
        let rows = (height.div_ceil(8) + 1) * 8;
        Self {
            width,
            height,
            stride,
            rows,
            data: vec![0; stride * rows],
        }
    }
}

/// Декодер видео одного ролика: держит прошлый кадр для пропусков и сдвигов.
pub struct VideoDecoder {
    width: usize,
    height: usize,
    cur: [Plane; 3],
    prev: [Plane; 3],
    huff: Vec<HuffTable>,
    bundles: [Bundle; BUNDLES],
    /// Деревья старшего полубайта цвета — по одному на каждое значение прошлого старшего.
    color_high: [Tree; 16],
    color_last: usize,
    frames: u64,
}

/// Кадр в YUV 4:2:0 без запаса по краям — то, что видит зритель.
pub struct Yuv<'a> {
    pub width: usize,
    pub height: usize,
    pub y: Vec<&'a [u8]>,
    pub u: Vec<&'a [u8]>,
    pub v: Vec<&'a [u8]>,
}

impl VideoDecoder {
    pub fn new(width: u32, height: u32) -> Self {
        let (w, h) = (width as usize, height as usize);
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let planes = [Plane::new(w, h), Plane::new(cw, ch), Plane::new(cw, ch)];
        Self {
            width: w,
            height: h,
            cur: planes.clone(),
            prev: planes,
            huff: (0..16).map(HuffTable::build).collect(),
            bundles: Default::default(),
            color_high: [Tree::default(); 16],
            color_last: 0,
            frames: 0,
        }
    }

    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }

    /// Декодировать пакет видео одного кадра. После успеха кадр доступен через [`Self::yuv`]
    /// и [`Self::write_rgba`].
    pub fn decode(&mut self, packet: &[u8]) -> Result<()> {
        std::mem::swap(&mut self.cur, &mut self.prev);
        let mut br = BitReader::new(packet);
        // Ревизия `i`: перед яркостью 32-битный размер данных плоскости.
        br.skip(32);
        // Порядок плоскостей в потоке ревизии `i` — Y, V, U {ВЫВ, сверено эталоном: при
        // порядке Y, U, V яркость совпадает побайтно, а цвет перепутан}.
        for plane in [0, 2, 1] {
            self.decode_plane(&mut br, plane)?;
            if br.pos() >= br.len_bits() {
                break;
            }
        }
        self.frames += 1;
        Ok(())
    }

    #[inline]
    fn huff(&self, br: &mut BitReader, tree: &Tree) -> i32 {
        let (idx, len) = self.huff[tree.table].lut[br.peek(7) as usize];
        br.skip(len as usize);
        tree.syms[idx as usize] as i32
    }

    fn decode_plane(&mut self, br: &mut BitReader, plane: usize) -> Result<()> {
        let (pw, ph) = (self.cur[plane].width, self.cur[plane].height);
        let bw = pw.div_ceil(8);
        let bh = ph.div_ceil(8);
        self.init_counts(pw.max(8), bw);
        // Описания пачек: у цветов ещё 16 деревьев старшего полубайта; у DC деревьев нет.
        for b in 0..BUNDLES {
            if b == COLORS {
                for t in 0..16 {
                    self.color_high[t] = Tree::read(br);
                }
                self.color_last = 0;
            }
            if b != INTRA_DC && b != INTER_DC {
                self.bundles[b].tree = Tree::read(br);
            }
            self.bundles[b].reset();
        }

        let stride = self.cur[plane].stride;
        let mut block = [0i32; 64];
        let mut pixels = [0u8; 64];
        for by in 0..bh {
            self.fill_block_types(br, BLOCK_TYPES);
            self.fill_block_types(br, SUB_BLOCK_TYPES);
            self.fill_colors(br);
            self.fill_patterns(br);
            self.fill_offsets(br, X_OFF);
            self.fill_offsets(br, Y_OFF);
            self.fill_dcs(br, INTRA_DC, false);
            self.fill_dcs(br, INTER_DC, true);
            self.fill_runs(br);

            let mut bx = 0;
            while bx < bw {
                let x = bx * 8;
                let y = by * 8;
                let at = y * stride + x;
                let kind = self.bundles[BLOCK_TYPES].next();
                // Нечётная строка: блок 16×16 уже нарисован строкой выше, занимает два столбца.
                if by & 1 == 1 && kind == SCALED {
                    bx += 2;
                    continue;
                }
                match kind {
                    SKIP => copy_block(
                        &self.prev[plane].data,
                        at,
                        &mut self.cur[plane].data,
                        at,
                        stride,
                    ),
                    SCALED => {
                        let sub = self.bundles[SUB_BLOCK_TYPES].next();
                        match sub {
                            RUN_BLOCK => {
                                self.read_run_block(br, &mut pixels);
                                scale_block(&pixels, &mut self.cur[plane].data, at, stride);
                            }
                            INTRA => {
                                block.fill(0);
                                block[0] = self.bundles[INTRA_DC].next();
                                read_dct(br, &mut block, &tables::INTRA_QUANT);
                                idct_put(&mut block, &mut pixels, 0, 8);
                                scale_block(&pixels, &mut self.cur[plane].data, at, stride);
                            }
                            FILL => {
                                let c = self.bundles[COLORS].next() as u8;
                                for r in 0..16 {
                                    self.cur[plane].data[at + r * stride..at + r * stride + 16]
                                        .fill(c);
                                }
                            }
                            PATTERN_BLOCK => {
                                self.read_pattern_block(&mut pixels);
                                scale_block(&pixels, &mut self.cur[plane].data, at, stride);
                            }
                            RAW => {
                                for p in pixels.iter_mut() {
                                    *p = self.bundles[COLORS].next() as u8;
                                }
                                scale_block(&pixels, &mut self.cur[plane].data, at, stride);
                            }
                            other => {
                                return Err(Error::Corrupt(format!(
                                    "плоскость {plane}, блок ({bx},{by}): подтип 16×16 {other}"
                                )))
                            }
                        }
                        bx += 2;
                        continue;
                    }
                    MOTION => {
                        let src = self.motion_source(plane, x, y)?;
                        copy_block(
                            &self.prev[plane].data,
                            src,
                            &mut self.cur[plane].data,
                            at,
                            stride,
                        );
                    }
                    RUN_BLOCK => {
                        self.read_run_block(br, &mut pixels);
                        put_block(&pixels, &mut self.cur[plane].data, at, stride);
                    }
                    RESIDUE => {
                        let src = self.motion_source(plane, x, y)?;
                        copy_block(
                            &self.prev[plane].data,
                            src,
                            &mut self.cur[plane].data,
                            at,
                            stride,
                        );
                        block.fill(0);
                        let budget = br.read(7) as i32;
                        read_residue(br, &mut block, budget);
                        add_wrapping(&block, &mut self.cur[plane].data, at, stride);
                    }
                    INTRA => {
                        block.fill(0);
                        block[0] = self.bundles[INTRA_DC].next();
                        read_dct(br, &mut block, &tables::INTRA_QUANT);
                        idct_put(&mut block, &mut self.cur[plane].data, at, stride);
                    }
                    FILL => {
                        let c = self.bundles[COLORS].next() as u8;
                        for r in 0..8 {
                            self.cur[plane].data[at + r * stride..at + r * stride + 8].fill(c);
                        }
                    }
                    INTER => {
                        let src = self.motion_source(plane, x, y)?;
                        copy_block(
                            &self.prev[plane].data,
                            src,
                            &mut self.cur[plane].data,
                            at,
                            stride,
                        );
                        block.fill(0);
                        block[0] = self.bundles[INTER_DC].next();
                        read_dct(br, &mut block, &tables::INTER_QUANT);
                        idct_add(&mut block, &mut self.cur[plane].data, at, stride);
                    }
                    PATTERN_BLOCK => {
                        self.read_pattern_block(&mut pixels);
                        put_block(&pixels, &mut self.cur[plane].data, at, stride);
                    }
                    RAW => {
                        for p in pixels.iter_mut() {
                            *p = self.bundles[COLORS].next() as u8;
                        }
                        put_block(&pixels, &mut self.cur[plane].data, at, stride);
                    }
                    other => {
                        return Err(Error::Corrupt(format!(
                            "плоскость {plane}, блок ({bx},{by}): тип {other}"
                        )))
                    }
                }
                bx += 1;
            }
        }
        br.align32();
        if br.overrun() {
            return Err(Error::Corrupt(format!(
                "плоскость {plane}: пакет кончился раньше"
            )));
        }
        Ok(())
    }

    /// Начало исходного блока в прошлом кадре по смещениям из пачек; за пределами плоскости —
    /// ошибка данных.
    fn motion_source(&mut self, plane: usize, x: usize, y: usize) -> Result<usize> {
        let dx = self.bundles[X_OFF].next();
        let dy = self.bundles[Y_OFF].next();
        let p = &self.prev[plane];
        let sx = x as i64 + dx as i64;
        let sy = y as i64 + dy as i64;
        if sx < 0 || sy < 0 || sx as usize + 8 > p.stride || sy as usize + 8 > p.rows {
            return Err(Error::Corrupt(format!(
                "плоскость {plane}: сдвиг ({dx},{dy}) из ({x},{y}) за край"
            )));
        }
        Ok(sy as usize * p.stride + sx as usize)
    }

    /// Ширины счётчиков порций: столько бит, чтобы вместить число значений одной строки
    /// блоков с запасом 511 {ВЫВ, сверено эталоном}.
    fn init_counts(&mut self, width: usize, bw: usize) {
        let width = width.next_multiple_of(8);
        let bits = |n: usize| usize::BITS - (n + 511).leading_zeros();
        self.bundles[BLOCK_TYPES].count_bits = bits(width >> 3);
        self.bundles[SUB_BLOCK_TYPES].count_bits = bits(width >> 4);
        self.bundles[COLORS].count_bits = bits(bw * 64);
        for b in [INTRA_DC, INTER_DC, X_OFF, Y_OFF] {
            self.bundles[b].count_bits = bits(width >> 3);
        }
        self.bundles[PATTERN].count_bits = bits(bw * 8);
        self.bundles[RUN].count_bits = bits(bw * 48);
    }

    /// Типы и подтипы блоков: серия одним значением (флаг + 4 бита) или коды дерева, где
    /// 12..15 — повтор прошлого значения 4/8/12/32 раза (wiki: «4 bit RLE bundle»).
    fn fill_block_types(&mut self, br: &mut BitReader, b: usize) {
        let Some(count) = self.bundles[b].begin(br) else {
            return;
        };
        if br.bit() {
            let v = br.read(4) as i32;
            self.bundles[b].values.extend(std::iter::repeat_n(v, count));
            return;
        }
        let tree = self.bundles[b].tree;
        let mut last = 0;
        let mut produced = 0;
        while produced < count {
            let v = self.huff(br, &tree);
            if v < 12 {
                last = v;
                self.bundles[b].values.push(v);
                produced += 1;
            } else {
                let run = [4, 8, 12, 32][(v - 12) as usize];
                self.bundles[b]
                    .values
                    .extend(std::iter::repeat_n(last, run));
                produced += run;
            }
            if br.overrun() {
                break;
            }
        }
    }

    /// Цвета: старший полубайт деревом, выбранным прошлым старшим, младший — деревом пачки.
    fn fill_colors(&mut self, br: &mut BitReader) {
        let Some(count) = self.bundles[COLORS].begin(br) else {
            return;
        };
        let tree = self.bundles[COLORS].tree;
        if br.bit() {
            let hi = self.huff(br, &self.color_high[self.color_last]);
            self.color_last = hi as usize;
            let lo = self.huff(br, &tree);
            let v = (hi << 4) | lo;
            self.bundles[COLORS]
                .values
                .extend(std::iter::repeat_n(v, count));
            return;
        }
        for _ in 0..count {
            let hi = self.huff(br, &self.color_high[self.color_last]);
            self.color_last = hi as usize;
            let lo = self.huff(br, &tree);
            self.bundles[COLORS].values.push((hi << 4) | lo);
            if br.overrun() {
                break;
            }
        }
    }

    /// Узоры: байт из двух полубайтов, младший первым.
    fn fill_patterns(&mut self, br: &mut BitReader) {
        let Some(count) = self.bundles[PATTERN].begin(br) else {
            return;
        };
        let tree = self.bundles[PATTERN].tree;
        for _ in 0..count {
            let lo = self.huff(br, &tree);
            let hi = self.huff(br, &tree);
            self.bundles[PATTERN].values.push(lo | (hi << 4));
            if br.overrun() {
                break;
            }
        }
    }

    /// Смещения: 4 бита модуль + знак у ненулевого (wiki: «4 bit signed bundle»).
    fn fill_offsets(&mut self, br: &mut BitReader, b: usize) {
        let Some(count) = self.bundles[b].begin(br) else {
            return;
        };
        let signed = |br: &mut BitReader, v: i32| if v != 0 && br.bit() { -v } else { v };
        if br.bit() {
            let v = br.read(4) as i32;
            let v = signed(br, v);
            self.bundles[b].values.extend(std::iter::repeat_n(v, count));
            return;
        }
        let tree = self.bundles[b].tree;
        for _ in 0..count {
            let v = self.huff(br, &tree);
            let v = signed(br, v);
            self.bundles[b].values.push(v);
            if br.overrun() {
                break;
            }
        }
    }

    /// Длины серий: одно значение (флаг + 4 бита) или коды дерева.
    fn fill_runs(&mut self, br: &mut BitReader) {
        let Some(count) = self.bundles[RUN].begin(br) else {
            return;
        };
        if br.bit() {
            let v = br.read(4) as i32;
            self.bundles[RUN]
                .values
                .extend(std::iter::repeat_n(v, count));
            return;
        }
        let tree = self.bundles[RUN].tree;
        for _ in 0..count {
            let v = self.huff(br, &tree);
            self.bundles[RUN].values.push(v);
            if br.overrun() {
                break;
            }
        }
    }

    /// DC: первое значение целиком, дальше приращения группами по 8 с общей шириной
    /// (wiki: «16 bit delta»).
    fn fill_dcs(&mut self, br: &mut BitReader, b: usize, has_sign: bool) {
        let Some(count) = self.bundles[b].begin(br) else {
            return;
        };
        let mut v = br.read(DC_START_BITS - has_sign as u32) as i32;
        if v != 0 && has_sign && br.bit() {
            v = -v;
        }
        let values = &mut self.bundles[b].values;
        values.push(v);
        let rest = count - 1;
        let mut i = 0;
        while i < rest {
            let group = (rest - i).min(8);
            let width = br.read(4);
            if width == 0 {
                values.extend(std::iter::repeat_n(v, group));
            } else {
                for _ in 0..group {
                    let mut d = br.read(width) as i32;
                    if d != 0 && br.bit() {
                        d = -d;
                    }
                    v += d;
                    values.push(v);
                }
            }
            i += group;
            if br.overrun() {
                break;
            }
        }
    }

    /// Блок «серия»: порядок обхода из 16 узоров, дальше серии из пачки длин: флаг 1 — одним
    /// цветом, 0 — каждый пиксель своим цветом; добор до 64.
    fn read_run_block(&mut self, br: &mut BitReader, out: &mut [u8; 64]) {
        let scan = &tables::PATTERNS[br.read(4) as usize];
        let mut i = 0usize;
        while i < 63 {
            let run = (self.bundles[RUN].next() + 1) as usize;
            let run = run.min(64 - i);
            if br.bit() {
                let c = self.bundles[COLORS].next() as u8;
                for k in 0..run {
                    out[scan[i + k] as usize] = c;
                }
            } else {
                for k in 0..run {
                    out[scan[i + k] as usize] = self.bundles[COLORS].next() as u8;
                }
            }
            i += run;
            if br.overrun() {
                break;
            }
        }
        if i == 63 {
            out[scan[63] as usize] = self.bundles[COLORS].next() as u8;
        }
    }

    /// Блок «узор»: два цвета, по байту узора на строку, младший бит — левый пиксель.
    fn read_pattern_block(&mut self, out: &mut [u8; 64]) {
        let c = [
            self.bundles[COLORS].next() as u8,
            self.bundles[COLORS].next() as u8,
        ];
        for row in 0..8 {
            let mut bits = self.bundles[PATTERN].next();
            for col in 0..8 {
                out[row * 8 + col] = c[(bits & 1) as usize];
                bits >>= 1;
            }
        }
    }

    /// Текущий кадр без запаса по краям.
    pub fn yuv(&self) -> Yuv<'_> {
        fn rows(p: &Plane) -> Vec<&[u8]> {
            (0..p.height)
                .map(|r| &p.data[r * p.stride..r * p.stride + p.width])
                .collect()
        }
        Yuv {
            width: self.width,
            height: self.height,
            y: rows(&self.cur[0]),
            u: rows(&self.cur[1]),
            v: rows(&self.cur[2]),
        }
    }

    /// Текущий кадр в RGBA (`width × height × 4`), см. [`crate::color::yuv420_to_rgba`].
    pub fn write_rgba(&self, out: &mut Vec<u8>) {
        crate::color::yuv420_to_rgba(
            self.width,
            self.height,
            (&self.cur[0].data, self.cur[0].stride),
            (&self.cur[1].data, self.cur[1].stride),
            (&self.cur[2].data, self.cur[2].stride),
            out,
        );
    }
}

/// Коэффициенты DCT: обход списком «кандидатов» по битовым плоскостям от старшей.
///
/// {ВЫВ, сверено эталоном}. Кандидат — группа коэффициентов (по номеру в порядке [`tables::SCAN`])
/// с режимом: 0 — «большая» группа из 16 (4 четвёрки), раскрывается в одну четвёрку + три
/// новых группы-четвёрки; 2 — четвёрка; 3 — одиночный коэффициент. На каждой плоскости
/// (ширина `bits` убывает) кандидат, отмеченный битом 1, раскрывается: каждый из 4
/// коэффициентов четвёрки либо получает значение (бит 0: модуль `1<<bits | читаемые bits` и
/// знак), либо становится одиночным кандидатом (бит 1) для следующих плоскостей. Начальный
/// список: группы с 4, 24 и 44 и одиночные 1, 2, 3; коэффициент 0 — DC из пачки. После —
/// 4 бита уровня деквантования; `коэф = коэф × множитель[позиция] >> 11`.
fn read_dct(br: &mut BitReader, block: &mut [i32; 64], quant: &[[u32; 64]; 16]) {
    let mut list = CandidateList::new(&[(4, 0), (24, 0), (44, 0), (1, 3), (2, 3), (3, 3)]);
    let planes = br.read(4) as i32;
    let mut nonzero = [false; 64];
    nonzero[0] = true;
    for bits in (0..planes).rev() {
        let read_value = |br: &mut BitReader| -> i32 {
            if bits == 0 {
                if br.bit() {
                    -1
                } else {
                    1
                }
            } else {
                let m = (br.read(bits as u32) | (1 << bits)) as i32;
                if br.bit() {
                    -m
                } else {
                    m
                }
            }
        };
        list.pass(br, |br, idx| {
            let pos = tables::SCAN[idx] as usize;
            block[pos] = read_value(br);
            nonzero[pos] = true;
            true
        });
        if br.overrun() {
            break;
        }
    }
    let q = &quant[br.read(4) as usize];
    for pos in 0..64 {
        if nonzero[pos] {
            block[pos] = ((block[pos] as i64 * q[pos] as i64) >> 11) as i32;
        }
    }
}

/// «Остаток» блока сдвиг + остаток: та же схема кандидатов, но в пространстве пикселей, без
/// DCT; плоскости — степени двойки от `1 << 3 бита` вниз; на каждой плоскости сначала уже
/// ненулевые коэффициенты уточняются (бит 1 — модуль растёт на `mask`), затем раскрываются
/// новые (знак + `mask`). `budget` (7 бит) — сколько значений всего прочитать.
/// Начальный список: группы с 4, 24, 44 и четвёрка с 0. {ВЫВ, сверено эталоном}
fn read_residue(br: &mut BitReader, block: &mut [i32; 64], mut budget: i32) {
    let mut list = CandidateList::new(&[(4, 0), (24, 0), (44, 0), (0, 2)]);
    let mut nonzero: Vec<usize> = Vec::with_capacity(64);
    let mut mask = 1i32 << br.read(3);
    while mask != 0 {
        for &pos in &nonzero {
            if !br.bit() {
                continue;
            }
            if block[pos] < 0 {
                block[pos] -= mask;
            } else {
                block[pos] += mask;
            }
            budget -= 1;
            if budget < 0 {
                return;
            }
        }
        let mut exhausted = false;
        list.pass(br, |br, idx| {
            let pos = tables::SCAN[idx] as usize;
            nonzero.push(pos);
            block[pos] = if br.bit() { -mask } else { mask };
            budget -= 1;
            if budget < 0 {
                exhausted = true;
                return false;
            }
            true
        });
        if exhausted || br.overrun() {
            return;
        }
        mask >>= 1;
    }
}

/// Список кандидатов общих для DCT и остатка. Новые одиночные кандидаты встают в НАЧАЛО
/// списка (их проходят на следующей плоскости раньше старых), новые четвёрки — в КОНЕЦ (их
/// проходят ещё на этой же плоскости).
struct CandidateList {
    items: std::collections::VecDeque<(usize, u8)>,
}

impl CandidateList {
    fn new(initial: &[(usize, u8)]) -> Self {
        Self {
            items: initial.iter().copied().collect(),
        }
    }

    /// Один проход плоскости. `value(br, idx)` читает значение коэффициента номер `idx` (в
    /// порядке обхода) и возвращает `false`, чтобы оборвать разбор.
    fn pass(&mut self, br: &mut BitReader, mut value: impl FnMut(&mut BitReader, usize) -> bool) {
        let mut i = 0usize;
        while i < self.items.len() {
            let (idx, mode) = self.items[i];
            // Пустая запись (израсходованная) или кандидат, не отмеченный в этой плоскости.
            if (idx == 0 && mode == 0) || !br.bit() {
                i += 1;
                continue;
            }
            match mode {
                0 | 2 => {
                    let first;
                    if mode == 0 {
                        // Большая группа: первая четвёрка раскрывается сразу, три следующих
                        // встают в конец как четвёрки; сама запись становится «четвёркой»
                        // со сдвигом на 4 (чтобы не раскрыться повторно как большая).
                        self.items[i] = (idx + 4, 1);
                        first = idx;
                    } else {
                        self.items[i] = (0, 0);
                        i += 1;
                        first = idx;
                    }
                    for k in 0..4 {
                        let c = first + k;
                        if br.bit() {
                            self.items.push_front((c, 3));
                            i += 1;
                        } else if !value(br, c) {
                            return;
                        }
                    }
                }
                1 => {
                    self.items[i] = (idx, 2);
                    for k in 1..=3 {
                        self.items.push_back((idx + 4 * k, 2));
                    }
                }
                _ => {
                    if !value(br, idx) {
                        return;
                    }
                    self.items[i] = (0, 0);
                    i += 1;
                }
            }
        }
    }
}

fn copy_block(src: &[u8], from: usize, dst: &mut [u8], to: usize, stride: usize) {
    for r in 0..8 {
        let (s, d) = (from + r * stride, to + r * stride);
        dst[d..d + 8].copy_from_slice(&src[s..s + 8]);
    }
}

fn put_block(px: &[u8; 64], dst: &mut [u8], at: usize, stride: usize) {
    for r in 0..8 {
        dst[at + r * stride..at + r * stride + 8].copy_from_slice(&px[r * 8..r * 8 + 8]);
    }
}

/// Растянуть 8×8 вдвое по обеим осям.
fn scale_block(px: &[u8; 64], dst: &mut [u8], at: usize, stride: usize) {
    for r in 0..16 {
        let row = &px[(r / 2) * 8..(r / 2) * 8 + 8];
        let d = &mut dst[at + r * stride..at + r * stride + 16];
        for c in 0..16 {
            d[c] = row[c / 2];
        }
    }
}

/// Прибавка к кадру (остаток и межкадровое DCT) идёт БЕЗ насыщения, по модулю 256 {ВЫВ,
/// сверено эталоном: с насыщением расходились единичные блоки ВЗ `Binks/bink*.bik`, `map.bik`,
/// `binks-kdr/logo.bik`}.
fn add_wrapping(block: &[i32; 64], dst: &mut [u8], at: usize, stride: usize) {
    for r in 0..8 {
        for c in 0..8 {
            let p = &mut dst[at + r * stride + c];
            *p = (*p as i32).wrapping_add(block[r * 8 + c]) as u8;
        }
    }
}

// Целочисленное обратное DCT Bink {ВЫВ, сверено эталоном}: множители — cos(π/4), и
// поворотная пара 3π/8 в формате с 11 дробными битами.
const C4: i32 = 2896; // √2/2 · 4096 — с >> 11 даёт ×√2
const C2: i32 = 2217;
const C6: i32 = 3784;
const C26: i32 = -5352;

/// Одномерное преобразование восьми значений `s[i·step]`.
#[inline]
fn idct8(s: [i32; 8]) -> [i32; 8] {
    let e0 = s[0] + s[4];
    let e1 = s[0] - s[4];
    let e2 = s[2] + s[6];
    let e3 = (C4 * (s[2] - s[6])) >> 11;
    let o4 = s[5] + s[3];
    let o5 = s[5] - s[3];
    let o6 = s[1] + s[7];
    let o7 = s[1] - s[7];
    let t0 = o4 + o6;
    let t1 = (C6 * (o5 + o7)) >> 11;
    let t2 = ((C26 * o5) >> 11) - t0 + t1;
    let t3 = ((C4 * (o6 - o4)) >> 11) - t2;
    let t4 = ((C2 * o7) >> 11) + t3 - t1;
    [
        e0 + e2 + t0,
        e1 + e3 - e2 + t2,
        e1 - e3 + e2 + t3,
        e0 - e2 - t4,
        e0 - e2 + t4,
        e1 - e3 + e2 - t3,
        e1 + e3 - e2 - t2,
        e0 + e2 - t0,
    ]
}

/// Столбцы, затем строки; результат строки — с округлением `(x + 127) >> 8`.
fn idct(block: &mut [i32; 64]) {
    for c in 0..8 {
        let col = idct8(std::array::from_fn(|r| block[r * 8 + c]));
        for r in 0..8 {
            block[r * 8 + c] = col[r];
        }
    }
    for r in 0..8 {
        let row = idct8(std::array::from_fn(|c| block[r * 8 + c]));
        for c in 0..8 {
            block[r * 8 + c] = (row[c] + 0x7F) >> 8;
        }
    }
}

/// Запись результата — младший байт, без насыщения {ВЫВ, сверено эталоном: с насыщением
/// расходились два кадра `outro.bik`/`add_final.bik`}.
fn idct_put(block: &mut [i32; 64], dst: &mut [u8], at: usize, stride: usize) {
    idct(block);
    for r in 0..8 {
        for c in 0..8 {
            dst[at + r * stride + c] = block[r * 8 + c] as u8;
        }
    }
}

fn idct_add(block: &mut [i32; 64], dst: &mut [u8], at: usize, stride: usize) {
    idct(block);
    add_wrapping(block, dst, at, stride);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn huffman_tables_are_prefix_free_and_complete() {
        for t in 0..16 {
            let h = HuffTable::build(t);
            // Каждый из 128 входов заполнен (дерево полное), и длины совпадают с таблицей.
            for (i, &(sym, len)) in h.lut.iter().enumerate() {
                assert!(len > 0, "дерево {t}: дыра на {i:#x}");
                assert_eq!(tables::TREE_LENS[t][sym as usize], len);
                let code = tables::TREE_CODES[t][sym as usize] as usize;
                assert_eq!(i & ((1 << len) - 1), code);
            }
        }
    }

    #[test]
    fn idct_of_dc_is_flat() {
        let mut b = [0i32; 64];
        // DC 1024 после деквантования (×1.0 >> 11 даёт 32 × 1024 / 64): плоский блок.
        b[0] = 1024 * 32;
        idct(&mut b);
        assert!(b.iter().all(|&v| v == b[0]), "{b:?}");
        assert_eq!(b[0], (1024 * 32 + 0x7F) >> 8);
    }

    #[test]
    fn tree_shuffle_depth_zero_swaps_pairs() {
        // номер 1, флаг 0, глубина 0, затем 8 бит перестановки пар: 1,0,0,...
        // биты (младший первым): 0001 | 0 | 00 | 1 0000000
        let bits: u32 = 0b1 | (1 << 7); // флаг и глубина — нули
        let data = bits.to_le_bytes();
        let mut br = BitReader::new(&data);
        let tree = Tree::read(&mut br);
        assert_eq!(tree.table, 1);
        assert_eq!(&tree.syms[..4], &[1, 0, 2, 3]);
    }
}
