//! Установщик Inno Setup, данные версии **5.5.0 (unicode)** — КДР 1.8.0 и ВЗ 1.64.
//!
//! Устройство файла (сверено с исходниками `innoextract` 1.9+ и с нашими двумя установщиками):
//! * таблица смещений загрузчика — ресурс 11111 exe, ищется по сигнатуре
//!   `rDlPtS\xCD\xE6\xD7{\x0B*` (или `nS5W7dT\x83\xAA\x1B\x0Fj`) в начале файла и проверяется
//!   CRC32: `u32` ревизия (1), `u32` полный размер, `u32` смещение exe, `u32` размер exe, `u32` CRC exe,
//!   `u32` смещение заголовков, `u32` смещение данных, `u32` CRC32 предыдущих 40 байт;
//! * по смещению заголовков — 64 байта строки версии `Inno Setup Setup Data (5.5.0) (u)`, затем
//!   два блока: `u32` CRC, `u32` размер, `u8` сжат ли (LZMA1); тело — куски по 4096 байт, каждому
//!   предшествует CRC32. Первый блок — заголовок установки и списки (языки, сообщения, …, файлы),
//!   второй — записи данных (где лежит содержимое каждого файла);
//! * по смещению данных — «куски» (`zlb\x1A` + сжатое LZMA1/LZMA2), в одном куске подряд лежат
//!   несколько файлов (сплошное сжатие). Контрольная сумма файла — SHA-1.
//!
//! Строки в unicode-версии — UTF-16LE, так что имена приходят сразу в Юникоде (кириллица без
//! угадывания кодовой страницы). ANSI-версии (CP1251) у наших установщиков нет.
use crate::sink::{from_filetime, OutFile, Sink};
use crate::{read_up_to, Result, UnpackError};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};

const LOADER_MAGICS: [&[u8; 12]; 2] = [b"rDlPtS\xCD\xE6\xD7{\x0B*", b"nS5W7dT\x83\xAA\x1B\x0Fj"];
/// Где искать таблицу загрузчика: загрузчик Inno — несколько сотен КБ в начале файла.
const LOADER_SEARCH: u64 = 8 << 20;
/// Единственная поддержанная версия данных.
const SUPPORTED: &str = "Inno Setup Setup Data (5.5.0) (u)";
const CHUNK_MAGIC: &[u8; 4] = b"zlb\x1A";

/// Флаги заголовка 5.5.0: всего 46, индексы нужных.
const HEADER_FLAG_BYTES: usize = 6;
const HEADER_FLAG_PASSWORD: usize = 10;
const HEADER_FLAG_ENCRYPTION: usize = 37;

/// Флаги записи данных 5.5.0 (9 штук, 2 байта).
const DATA_CALL_FILTER: u16 = 1 << 4;
const DATA_ENCRYPTED: u16 = 1 << 6;
const DATA_COMPRESSED: u16 = 1 << 7;

/// Сжатие кусков (`stored_compression_method_3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Compression {
    Stored,
    Zlib,
    Bzip2,
    Lzma1,
    Lzma2,
}

/// Таблица загрузчика.
#[derive(Debug, Clone, Copy)]
struct Offsets {
    header: u64,
    data: u64,
}

/// Файл установки (раздел `[Files]`).
#[derive(Debug, Clone)]
struct FileEntry {
    destination: String,
    /// Номер записи данных; `u32::MAX` — внешний файл (не в установщике).
    location: u32,
}

/// Запись данных: где лежит содержимое.
#[derive(Debug, Clone)]
struct DataEntry {
    first_slice: u32,
    chunk_offset: u32,
    file_offset: u64,
    file_size: u64,
    chunk_size: u64,
    sha1: [u8; 20],
    filetime: u64,
    flags: u16,
}

/// Разобранные заголовки.
#[derive(Debug)]
struct Setup {
    compression: Compression,
    files: Vec<FileEntry>,
    data: Vec<DataEntry>,
}

/// Версия данных Inno Setup, если это установщик Inno (любой версии).
pub(crate) fn probe(file: &mut File) -> Result<Option<String>> {
    let Some(offsets) = find_offsets(file)? else {
        return Ok(None);
    };
    Ok(Some(read_version(file, offsets.header)?))
}

/// Распаковывает файлы `{app}\…` в `sink`.
pub(crate) fn extract(file: &mut File, sink: &mut Sink<'_>) -> Result<()> {
    let offsets = find_offsets(file)?.ok_or(UnpackError::UnknownFormat)?;
    let version = read_version(file, offsets.header)?;
    if version != SUPPORTED {
        return Err(UnpackError::UnsupportedInno(version));
    }
    if offsets.data == 0 {
        return Err(UnpackError::Unsupported(
            "данные установщика лежат в отдельных файлах setup-*.bin".into(),
        ));
    }
    file.seek(SeekFrom::Start(offsets.header + 64))?;
    let mut input = BufReader::new(&mut *file);
    let primary = read_block(&mut input)?;
    let secondary = read_block(&mut input)?;
    drop(input);
    let setup = parse_setup(&primary, &secondary)?;
    extract_files(file, offsets.data, &setup, sink)
}

/// Что откуда писать: кусок → файлы в нём по порядку.
type Plan = BTreeMap<(u32, u32), Vec<(usize, Vec<String>)>>;

fn plan(setup: &Setup, sink: &mut Sink<'_>) -> Result<Plan> {
    // Номер записи данных → пути назначения (одна запись бывает у нескольких файлов).
    let mut targets: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for entry in &setup.files {
        let Some(rel) = app_relative(&entry.destination) else {
            sink.skip(&entry.destination);
            continue;
        };
        if entry.location == u32::MAX {
            // Внешний файл (с диска пользователя), в установщике его нет.
            sink.skip(&entry.destination);
            continue;
        }
        let index = entry.location as usize;
        if index >= setup.data.len() {
            return Err(UnpackError::Corrupt(format!(
                "файл {} ссылается на запись данных {index} из {}",
                entry.destination,
                setup.data.len()
            )));
        }
        if !sink.wants(&rel) {
            continue;
        }
        targets.entry(index).or_default().push(rel);
    }
    let mut plan = Plan::new();
    for (index, rels) in targets {
        let data = &setup.data[index];
        if data.flags & DATA_ENCRYPTED != 0 {
            return Err(UnpackError::Encrypted);
        }
        plan.entry((data.first_slice, data.chunk_offset))
            .or_default()
            .push((index, rels));
    }
    for files in plan.values_mut() {
        files.sort_by_key(|(index, _)| setup.data[*index].file_offset);
    }
    Ok(plan)
}

fn extract_files(
    file: &mut File,
    data_offset: u64,
    setup: &Setup,
    sink: &mut Sink<'_>,
) -> Result<()> {
    let plan = plan(setup, sink)?;
    let file_len = file.metadata()?.len();
    let total: u64 = plan
        .values()
        .map(|files| setup.data[files[0].0].chunk_size + 4)
        .sum();
    sink.set_total(total);
    for (&(slice, chunk_offset), files) in &plan {
        if slice != 0 {
            return Err(UnpackError::Unsupported("многотомный установщик".into()));
        }
        let first = &setup.data[files[0].0];
        if data_offset + u64::from(chunk_offset) + 4 + first.chunk_size > file_len {
            return Err(UnpackError::Corrupt(format!(
                "кусок по смещению {chunk_offset} выходит за конец файла"
            )));
        }
        // Полный размер куска: конец самого дальнего файла в нём (среди ВСЕХ записей куска).
        let chunk_end = setup
            .data
            .iter()
            .filter(|d| d.first_slice == slice && d.chunk_offset == chunk_offset)
            .map(|d| d.file_offset + d.file_size)
            .max()
            .unwrap_or(0);
        file.seek(SeekFrom::Start(data_offset + u64::from(chunk_offset)))?;
        let mut magic = [0u8; 4];
        file.read_exact(&mut magic)?;
        if magic != *CHUNK_MAGIC {
            return Err(UnpackError::Corrupt(format!(
                "нет метки куска по смещению {chunk_offset}"
            )));
        }
        let compression = if first.flags & DATA_COMPRESSED != 0 {
            setup.compression
        } else {
            Compression::Stored
        };
        let raw =
            BufReader::with_capacity(1 << 20, sink.counting((&mut *file).take(first.chunk_size)));
        let mut chunk = decoder(raw, compression, chunk_end)?;
        let mut pos = 0u64;
        for (index, rels) in files {
            let data = &setup.data[*index];
            if data.file_offset < pos {
                return Err(UnpackError::Corrupt("файлы куска перекрываются".into()));
            }
            skip(&mut chunk, data.file_offset - pos)?;
            write_entry(&mut chunk, data, rels, sink)?;
            pos = data.file_offset + data.file_size;
        }
    }
    Ok(())
}

/// Распаковщик куска.
fn decoder<'r, R: Read + 'r>(
    mut raw: R,
    compression: Compression,
    size: u64,
) -> Result<Box<dyn Read + 'r>> {
    Ok(match compression {
        Compression::Stored => Box::new(raw),
        Compression::Zlib => Box::new(flate2::read::ZlibDecoder::new(raw)),
        Compression::Lzma1 => {
            let mut props = [0u8; 5];
            raw.read_exact(&mut props)?;
            let dict = u32::from_le_bytes([props[1], props[2], props[3], props[4]]);
            Box::new(
                lzma_rust2::LzmaReader::new_with_props(raw, size, props[0], dict, None)
                    .map_err(|e| UnpackError::Corrupt(format!("LZMA: {e}")))?,
            )
        }
        Compression::Lzma2 => {
            let mut prop = [0u8; 1];
            raw.read_exact(&mut prop)?;
            let dict = lzma2_dict_size(prop[0])?;
            Box::new(lzma_rust2::Lzma2Reader::new(raw, dict, None))
        }
        Compression::Bzip2 => {
            return Err(UnpackError::Unsupported("сжатие bzip2".into()));
        }
    })
}

fn lzma2_dict_size(prop: u8) -> Result<u32> {
    match prop {
        0..=39 => Ok((2 | u32::from(prop & 1)) << (prop / 2 + 11)),
        40 => Ok(u32::MAX),
        _ => Err(UnpackError::Corrupt(format!("LZMA2: свойство {prop}"))),
    }
}

fn skip(reader: &mut dyn Read, count: u64) -> Result<()> {
    let skipped = std::io::copy(&mut reader.take(count), &mut std::io::sink())?;
    if skipped == count {
        Ok(())
    } else {
        Err(UnpackError::Corrupt("кусок короче, чем записано".into()))
    }
}

/// Пишет один файл куска во все его места назначения, сверяя SHA-1.
fn write_entry(
    chunk: &mut dyn Read,
    data: &DataEntry,
    rels: &[String],
    sink: &mut Sink<'_>,
) -> Result<()> {
    let mut outs: Vec<OutFile> = Vec::with_capacity(rels.len());
    for rel in rels {
        outs.push(sink.begin(rel)?);
    }
    let mut filter = (data.flags & DATA_CALL_FILTER != 0).then(CallFilter::default);
    let mut sha = sha1_smol::Sha1::new();
    let mut left = data.file_size;
    let mut buf = vec![0u8; 1 << 18];
    while left > 0 {
        let want = buf.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        chunk.read_exact(&mut buf[..want])?;
        left -= want as u64;
        let filtered;
        let piece: &[u8] = match filter.as_mut() {
            Some(filter) => {
                filtered = filter.feed(&buf[..want], left == 0);
                &filtered
            }
            None => &buf[..want],
        };
        sha.update(piece);
        for out in &mut outs {
            sink.write(out, piece)?;
        }
    }
    if sha.digest().bytes() != data.sha1 {
        return Err(UnpackError::Corrupt(format!(
            "контрольная сумма {} не сходится",
            rels.join(", ")
        )));
    }
    for out in outs {
        sink.finish_file(out, from_filetime(data.filetime))?;
    }
    Ok(())
}

/// Обратное преобразование адресов CALL/JMP (Inno 5.3.9+, `TransformCallInstructions`):
/// у `E8`/`E9` с адресом, старший байт которого 00 или FF, младшие три байта хранились
/// абсолютными; инструкции, пересекающие границу блока 64 КБ, не трогаются.
#[derive(Debug, Default)]
struct CallFilter {
    /// Сколько байт подано всего.
    fed: u64,
    /// Незаконченная инструкция с конца прошлой порции.
    pending: Vec<u8>,
}

impl CallFilter {
    const BLOCK: u64 = 0x10000;

    fn feed(&mut self, data: &[u8], last: bool) -> Vec<u8> {
        let base = self.fed - self.pending.len() as u64;
        self.fed += data.len() as u64;
        let mut buf = std::mem::take(&mut self.pending);
        buf.extend_from_slice(data);
        let mut i = 0;
        while i < buf.len() {
            if buf[i] != 0xE8 && buf[i] != 0xE9 {
                i += 1;
                continue;
            }
            let at = base + i as u64;
            if Self::BLOCK - at % Self::BLOCK < 5 {
                i += 1;
                continue;
            }
            if i + 5 > buf.len() {
                if !last {
                    self.pending = buf.split_off(i);
                }
                break;
            }
            let addr = buf[i + 1..i + 5].try_into().expect("4 байта");
            let [b0, b1, b2, b3]: [u8; 4] = addr;
            if b3 == 0x00 || b3 == 0xFF {
                let next = ((at + 5) & 0xFF_FFFF) as u32;
                let rel = (u32::from(b0) | (u32::from(b1) << 8) | (u32::from(b2) << 16))
                    .wrapping_sub(next);
                buf[i + 1] = rel as u8;
                buf[i + 2] = (rel >> 8) as u8;
                buf[i + 3] = (rel >> 16) as u8;
                if rel & 0x80_0000 != 0 {
                    buf[i + 4] = !b3;
                }
            }
            i += 5;
        }
        buf
    }
}

/// `{app}\Data\Res.pak` → `Data/Res.pak`; другие каталоги (`{tmp}`, `{sys}`, …) — `None`.
fn app_relative(destination: &str) -> Option<String> {
    let rest = destination
        .get(..5)
        .filter(|p| p.eq_ignore_ascii_case("{app}"))
        .map(|_| &destination[5..])?;
    let rest = rest.trim_start_matches(['\\', '/']);
    (!rest.is_empty()).then(|| rest.replace('\\', "/"))
}

// ---------------------------------------------------------------- загрузчик и блоки

fn find_offsets(file: &mut File) -> Result<Option<Offsets>> {
    let len = file.metadata()?.len();
    let window = len.min(LOADER_SEARCH);
    file.seek(SeekFrom::Start(0))?;
    let mut head = vec![0u8; window as usize];
    let n = read_up_to(file, &mut head)?;
    head.truncate(n);
    if head.len() < 2 || &head[..2] != b"MZ" {
        return Ok(None);
    }
    // Сигнатура встречается и в коде загрузчика (с чем он сравнивает), поэтому верна та, у
    // которой сходится CRC таблицы.
    for magic in LOADER_MAGICS {
        let mut from = 0;
        while let Some(p) = find(&head[from..], magic) {
            let at = from + p;
            if let Some(offsets) = parse_offsets(&head[at..]) {
                return Ok(Some(offsets));
            }
            from = at + 1;
        }
    }
    Ok(None)
}

fn parse_offsets(table: &[u8]) -> Option<Offsets> {
    // magic(12) + 7 полей u32 + CRC.
    const LEN: usize = 12 + 7 * 4;
    if table.len() < LEN + 4 {
        return None;
    }
    let mut crc = flate2::Crc::new();
    crc.update(&table[..LEN]);
    let stored = u32::from_le_bytes(table[LEN..LEN + 4].try_into().ok()?);
    if crc.sum() != stored {
        return None;
    }
    let field = |i: usize| u32::from_le_bytes(table[12 + i * 4..16 + i * 4].try_into().expect("4"));
    Some(Offsets {
        header: u64::from(field(5)),
        data: u64::from(field(6)),
    })
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn read_version(file: &mut File, header: u64) -> Result<String> {
    file.seek(SeekFrom::Start(header))?;
    let mut raw = [0u8; 64];
    file.read_exact(&mut raw)?;
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    Ok(String::from_utf8_lossy(&raw[..end]).into_owned())
}

/// Блок заголовков: проверка CRC, склейка кусков по 4096, распаковка LZMA1.
fn read_block(input: &mut impl Read) -> Result<Vec<u8>> {
    let mut head = [0u8; 9];
    input.read_exact(&mut head)?;
    let mut crc = flate2::Crc::new();
    crc.update(&head[4..]);
    if crc.sum() != u32::from_le_bytes(head[..4].try_into().expect("4")) {
        return Err(UnpackError::Corrupt("CRC заголовка блока".into()));
    }
    let stored = u32::from_le_bytes(head[4..8].try_into().expect("4")) as usize;
    let compressed = head[8] != 0;
    let mut raw = vec![0u8; stored];
    input.read_exact(&mut raw)?;
    let mut body = Vec::with_capacity(stored);
    for piece in raw.chunks(4 + 4096) {
        if piece.len() < 5 {
            return Err(UnpackError::Corrupt("обрезанный кусок блока".into()));
        }
        let mut crc = flate2::Crc::new();
        crc.update(&piece[4..]);
        if crc.sum() != u32::from_le_bytes(piece[..4].try_into().expect("4")) {
            return Err(UnpackError::Corrupt("CRC куска блока".into()));
        }
        body.extend_from_slice(&piece[4..]);
    }
    if !compressed {
        return Ok(body);
    }
    if body.len() < 5 {
        return Err(UnpackError::Corrupt("короткий блок LZMA".into()));
    }
    let dict = u32::from_le_bytes(body[1..5].try_into().expect("4"));
    decode_unsized_lzma1(body[0], dict, &body[5..])
}

/// Поток LZMA1 блока: без метки конца и без размера, конец — конец входа. Декодеры (и
/// потоковый `Read`, и без ввода-вывода) на таком хвосте не отдают последний кусок: им не
/// хватает байт впереди, чтобы закончить символы. Поэтому за входом — нули: верное начало
/// выхода от них не зависит, а мусор после настоящего конца разбор заголовков не читает
/// (первый блок разбирается до списка файлов, второй обрезается по числу записей).
fn decode_unsized_lzma1(props: u8, dict: u32, body: &[u8]) -> Result<Vec<u8>> {
    use lzma_rust2::{Action, LzmaStream, Status};
    const PAD: usize = 4096;
    let mut padded = body.to_vec();
    padded.resize(body.len() + PAD, 0);
    let mut input = &padded[..];
    let mut stream = LzmaStream::new_with_props(u64::MAX, props, dict, None)
        .map_err(|e| UnpackError::Corrupt(format!("LZMA блока: {e}")))?;
    let mut out = Vec::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let step = match stream.process(input, &mut buf, Action::Run) {
            Ok(step) => step,
            // Ошибка, когда настоящий вход уже весь отдан, — это нули за концом.
            Err(_) if stream.total_in() >= body.len() as u64 => break,
            Err(e) => return Err(UnpackError::Corrupt(format!("LZMA блока: {e}"))),
        };
        input = &input[step.bytes_consumed..];
        out.extend_from_slice(&buf[..step.bytes_produced]);
        if step.status == Status::StreamEnd
            || (step.bytes_consumed == 0 && step.bytes_produced == 0)
        {
            break;
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- разбор заголовков 5.5.0 (u)

/// Читатель полей блока.
struct Fields<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Fields<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|&e| e <= self.bytes.len())
            .ok_or_else(|| {
                UnpackError::Corrupt(format!("заголовок обрывается на байте {}", self.pos))
            })?;
        let out = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(out)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().expect("2")))
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("4")))
    }

    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().expect("8")))
    }

    /// Строка с длиной `u32` в байтах (сырые байты).
    fn bytes_string(&mut self) -> Result<&'a [u8]> {
        let len = self.u32()? as usize;
        self.take(len)
    }

    /// Строка UTF-16LE.
    fn string(&mut self) -> Result<String> {
        let raw = self.bytes_string()?;
        if raw.len() % 2 != 0 {
            return Err(UnpackError::Corrupt("строка UTF-16 нечётной длины".into()));
        }
        let units: Vec<u16> = raw
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        Ok(String::from_utf16_lossy(&units))
    }

    fn skip_strings(&mut self, count: usize) -> Result<()> {
        for _ in 0..count {
            self.bytes_string()?;
        }
        Ok(())
    }

    /// Диапазон версий Windows (`windows_version_range`, от и до): каждая — 2 × (u16 сборка,
    /// u8, u8) + 2 × u8 пакета обновлений, всего 20 байт.
    fn skip_winver(&mut self) -> Result<()> {
        self.take(20).map(|_| ())
    }
}

/// Счётчики списков заголовка в порядке файла.
#[derive(Debug)]
struct Counts {
    languages: u32,
    messages: u32,
    permissions: u32,
    types: u32,
    components: u32,
    tasks: u32,
    directories: u32,
    files: u32,
    data: u32,
}

fn parse_setup(primary: &[u8], secondary: &[u8]) -> Result<Setup> {
    let mut f = Fields::new(primary);
    // Заголовок: 31 строка (имя приложения … compiled_code; лицензия/информация — ANSI-байты,
    // но тоже с длиной).
    f.skip_strings(31)?;
    let counts = Counts {
        languages: f.u32()?,
        messages: f.u32()?,
        permissions: f.u32()?,
        types: f.u32()?,
        components: f.u32()?,
        tasks: f.u32()?,
        directories: f.u32()?,
        files: f.u32()?,
        data: f.u32()?,
    };
    // icon, ini, registry, delete, uninstall delete, run, uninstall run.
    f.take(7 * 4)?;
    f.skip_winver()?;
    f.take(3 * 4)?; // back_color, back_color2, image_back_color
    f.take(20 + 8)?; // SHA-1 пароля и соль
    f.take(8 + 4)?; // extra_disk_space, slices_per_disk
    f.take(5)?; // uninstall_log_mode, dir_exists_warning, privileges, show_language_dialog, language_detection
    let compression = match f.u8()? {
        0 => Compression::Stored,
        1 => Compression::Zlib,
        2 => Compression::Bzip2,
        3 => Compression::Lzma1,
        4 => Compression::Lzma2,
        other => return Err(UnpackError::Corrupt(format!("метод сжатия {other}"))),
    };
    f.take(2)?; // architectures_allowed, installed_in_64bit_mode
    f.take(2)?; // disable_dir_page, disable_program_group_page
    f.u64()?; // uninstall_display_size
    let flags = f.take(HEADER_FLAG_BYTES)?;
    let flag = |i: usize| flags[i / 8] & (1 << (i % 8)) != 0;
    if flag(HEADER_FLAG_PASSWORD) || flag(HEADER_FLAG_ENCRYPTION) {
        return Err(UnpackError::Encrypted);
    }

    // Языки: 10 строк, id, 4 размера шрифтов, справа-налево.
    for _ in 0..counts.languages {
        f.skip_strings(10)?;
        f.take(4 + 4 * 4 + 1)?;
    }
    // Сообщения: имя, текст, номер языка.
    for _ in 0..counts.messages {
        f.skip_strings(2)?;
        f.u32()?;
    }
    for _ in 0..counts.permissions {
        f.skip_strings(1)?;
    }
    // Типы установки: 4 строки, версии, флаги, тип, размер.
    for _ in 0..counts.types {
        f.skip_strings(4)?;
        f.skip_winver()?;
        f.take(1 + 1 + 8)?;
    }
    // Компоненты: 5 строк, доп. место, уровень, used, версии, флаги, размер.
    for _ in 0..counts.components {
        f.skip_strings(5)?;
        f.take(8 + 4 + 1)?;
        f.skip_winver()?;
        f.take(1 + 8)?;
    }
    // Задачи: 6 строк, уровень, used, версии, флаги.
    for _ in 0..counts.tasks {
        f.skip_strings(6)?;
        f.take(4 + 1)?;
        f.skip_winver()?;
        f.take(1)?;
    }
    // Каталоги: имя + 6 строк условий, атрибуты, версии, права, флаги.
    for _ in 0..counts.directories {
        f.skip_strings(7)?;
        f.u32()?;
        f.skip_winver()?;
        f.take(2 + 1)?;
    }
    // Файлы: источник, назначение, шрифт, сборка + 6 строк условий, версии, номер данных,
    // атрибуты, внешний размер, права, флаги (32 → 4 байта), тип.
    let mut files = Vec::with_capacity(counts.files as usize);
    for _ in 0..counts.files {
        f.bytes_string()?;
        let destination = f.string()?;
        f.skip_strings(2 + 6)?;
        f.skip_winver()?;
        let location = f.u32()?;
        f.u32()?;
        f.u64()?;
        f.take(2 + 4)?;
        // Тип: 0 — файл пользователя, 1 — деинсталлятор (без пути, порту не нужен).
        if f.u8()? != 0 {
            continue;
        }
        if !destination.starts_with('{') {
            return Err(UnpackError::Corrupt(format!(
                "заголовок разобран неверно: путь файла {destination:?}"
            )));
        }
        files.push(FileEntry {
            destination,
            location,
        });
    }

    // Второй блок — только записи данных, по 74 байта.
    let mut d = Fields::new(secondary);
    let mut data = Vec::with_capacity(counts.data as usize);
    for _ in 0..counts.data {
        let first_slice = d.u32()?;
        let _last_slice = d.u32()?;
        let chunk_offset = d.u32()?;
        let file_offset = d.u64()?;
        let file_size = d.u64()?;
        let chunk_size = d.u64()?;
        let sha1: [u8; 20] = d.take(20)?.try_into().expect("20");
        let filetime = d.u64()?;
        d.take(8)?; // версия файла
        let flags = d.u16()?;
        data.push(DataEntry {
            first_slice,
            chunk_offset,
            file_offset,
            file_size,
            chunk_size,
            sha1,
            filetime,
            flags,
        });
    }
    // Второй блок мог быть прочитан с мусором после конца (см. `decode_unsized_lzma1`): лишнее
    // не читается. Правдоподобие записей проверяет `extract_files` (куски внутри файла).
    Ok(Setup {
        compression,
        files,
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_paths_map_to_game_paths() {
        assert_eq!(
            app_relative("{app}\\Data\\Res.pak").as_deref(),
            Some("Data/Res.pak")
        );
        assert_eq!(
            app_relative("{APP}\\readme.txt").as_deref(),
            Some("readme.txt")
        );
        assert_eq!(app_relative("{tmp}\\vcredist_x86.exe"), None);
        assert_eq!(app_relative("{app}"), None);
    }

    #[test]
    fn lzma2_dictionary_sizes() {
        assert_eq!(lzma2_dict_size(0).unwrap(), 4 << 10);
        assert_eq!(lzma2_dict_size(1).unwrap(), 6 << 10);
        assert_eq!(lzma2_dict_size(18).unwrap(), 2 << 20);
        assert_eq!(lzma2_dict_size(40).unwrap(), u32::MAX);
        assert!(lzma2_dict_size(41).is_err());
    }

    /// Прямое преобразование, как в компиляторе Inno (`TransformCallInstructions`, Encode).
    fn encode(data: &mut [u8]) {
        let mut i = 0usize;
        while i + 4 < data.len() {
            if data[i] == 0xE8 || data[i] == 0xE9 {
                let at = i as u64;
                if 0x10000 - at % 0x10000 < 5 {
                    i += 1;
                    continue;
                }
                let b3 = data[i + 4];
                if b3 == 0 || b3 == 0xFF {
                    let next = ((at + 5) & 0xFF_FFFF) as u32;
                    let rel = u32::from(data[i + 1])
                        | (u32::from(data[i + 2]) << 8)
                        | (u32::from(data[i + 3]) << 16);
                    if rel & 0x80_0000 != 0 {
                        data[i + 4] = !b3;
                    }
                    let abs = rel.wrapping_add(next);
                    data[i + 1] = abs as u8;
                    data[i + 2] = (abs >> 8) as u8;
                    data[i + 3] = (abs >> 16) as u8;
                }
                i += 5;
            } else {
                i += 1;
            }
        }
    }

    #[test]
    fn call_filter_undoes_the_compiler_transform_across_portions() {
        let mut original = Vec::new();
        let mut seed = 7u32;
        for i in 0..200_000u32 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            original.push(match i % 13 {
                0 => 0xE8,
                5 => 0xE9,
                4 | 9 => {
                    if seed & 1 == 0 {
                        0x00
                    } else {
                        0xFF
                    }
                }
                _ => (seed >> 16) as u8,
            });
        }
        let mut stored = original.clone();
        encode(&mut stored);
        assert_ne!(stored, original);
        for portion in [1usize, 3, 4096, 65_536, 100_000] {
            let mut filter = CallFilter::default();
            let mut out = Vec::new();
            let pieces: Vec<&[u8]> = stored.chunks(portion).collect();
            for (n, piece) in pieces.iter().enumerate() {
                out.extend(filter.feed(piece, n + 1 == pieces.len()));
            }
            assert_eq!(out, original, "порция {portion}");
        }
    }
}
