//! Распаковщик на маленьких синтетических установщиках: Inno Setup 5.5.0 (u) с кусками
//! LZMA1/LZMA2/без сжатия и фильтром адресов, PyInstaller с `data.zip`, простой zip; ошибки
//! (не та версия, мусор), отмена. Устройство файлов — как в доккомментариях модулей крейта;
//! настоящие установщики проверены отдельно (multi-game.md, этап 11).
use flate2::write::{DeflateEncoder, ZlibEncoder};
use flate2::{Compression, Crc};
use lzma_rust2::{Lzma2Options, Lzma2Writer, LzmaOptions, LzmaWriter};
use std::io::Write;
use std::path::{Path, PathBuf};

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kdr-unpack-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = Crc::new();
    crc.update(data);
    crc.sum()
}

fn le32(v: u32) -> [u8; 4] {
    v.to_le_bytes()
}

/// Содержимое «файла» заданной длины, сжимаемое, но не тривиальное.
fn content(seed: u8, len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| (i as u8).wrapping_mul(seed) ^ ((i / 97) as u8))
        .collect()
}

// ------------------------------------------------------------------ Inno Setup

/// Сырой поток LZMA1 с 5 байтами свойств впереди (как у Inno), без метки конца.
fn lzma1(data: &[u8]) -> Vec<u8> {
    let options = LzmaOptions::with_preset(6);
    let mut writer = LzmaWriter::new_no_header(Vec::new(), &options, false).unwrap();
    writer.write_all(data).unwrap();
    let props = writer.props();
    let raw = writer.finish().unwrap();
    let mut out = vec![props];
    out.extend_from_slice(&le32(options.dict_size));
    out.extend(raw);
    out
}

/// Поток LZMA2 с байтом размера словаря впереди (как у Inno).
fn lzma2(data: &[u8]) -> Vec<u8> {
    let options = Lzma2Options::with_preset(6);
    let dict = options.lzma_options.dict_size;
    let prop = (0u8..40)
        .find(|&p| (2u64 | u64::from(p & 1)) << (p / 2 + 11) >= u64::from(dict))
        .unwrap();
    let mut writer = Lzma2Writer::new(Vec::new(), options);
    writer.write_all(data).unwrap();
    let mut out = vec![prop];
    out.extend(writer.finish().unwrap());
    out
}

fn wstr(text: &str) -> Vec<u8> {
    let units: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = le32(units.len() as u32).to_vec();
    out.extend(units);
    out
}

/// Блок заголовков: CRC, размер, флаг сжатия, куски по 4096 с CRC.
fn block(body: &[u8], compressed: bool) -> Vec<u8> {
    let mut stored = Vec::new();
    for piece in body.chunks(4096) {
        stored.extend_from_slice(&le32(crc32(piece)));
        stored.extend_from_slice(piece);
    }
    let mut head = le32(stored.len() as u32).to_vec();
    head.push(u8::from(compressed));
    let mut out = le32(crc32(&head)).to_vec();
    out.extend(head);
    out.extend(stored);
    out
}

/// Прямое преобразование адресов CALL/JMP компилятора Inno (5.3.9+).
fn encode_calls(data: &mut [u8]) {
    let mut i = 0usize;
    while i + 4 < data.len() {
        if data[i] != 0xE8 && data[i] != 0xE9 || 0x10000 - (i as u64) % 0x10000 < 5 {
            i += 1;
            continue;
        }
        let b3 = data[i + 4];
        if b3 == 0 || b3 == 0xFF {
            let next = ((i as u64 + 5) & 0xFF_FFFF) as u32;
            let rel = u32::from(data[i + 1])
                | (u32::from(data[i + 2]) << 8)
                | (u32::from(data[i + 3]) << 16);
            if rel & 0x80_0000 != 0 {
                data[i + 4] = !b3;
            }
            let abs = rel.wrapping_add(next);
            data[i + 1..i + 4].copy_from_slice(&abs.to_le_bytes()[..3]);
        }
        i += 5;
    }
}

/// Файл установщика: путь назначения, содержимое, номер куска, фильтр адресов.
struct InnoFile {
    dest: &'static str,
    data: Vec<u8>,
    chunk: usize,
    filtered: bool,
}

/// Метод сжатия куска: 0 — без сжатия, 3 — LZMA1, 4 — LZMA2.
fn inno_exe(version: &str, method: u8, files: &[InnoFile]) -> Vec<u8> {
    const DATA_OFFSET: usize = 0x400;
    let mut exe = b"MZ".to_vec();
    exe.resize(DATA_OFFSET, 0);

    // Куски: в каждом подряд файлы своего номера.
    let chunk_count = files.iter().map(|f| f.chunk + 1).max().unwrap_or(0);
    // (смещение куска, сжатый размер, смещение файла в куске, сжат ли)
    let mut placed = vec![(0u32, 0u64, 0u64, false); files.len()];
    for chunk in 0..chunk_count {
        let mut plain = Vec::new();
        for (i, file) in files.iter().enumerate().filter(|(_, f)| f.chunk == chunk) {
            placed[i].2 = plain.len() as u64;
            let mut stored = file.data.clone();
            if file.filtered {
                encode_calls(&mut stored);
            }
            plain.extend(stored);
        }
        // Последний кусок — всегда без сжатия (флаг ChunkCompressed снят).
        let compressed = method != 0 && chunk + 1 < chunk_count.max(2);
        let body = match (compressed, method) {
            (false, _) => plain,
            (true, 3) => lzma1(&plain),
            (true, 4) => lzma2(&plain),
            _ => unreachable!(),
        };
        let offset = (exe.len() - DATA_OFFSET) as u32;
        exe.extend_from_slice(b"zlb\x1A");
        exe.extend_from_slice(&body);
        for (i, file) in files.iter().enumerate() {
            if file.chunk == chunk {
                placed[i].0 = offset;
                placed[i].1 = body.len() as u64;
                placed[i].3 = compressed;
            }
        }
    }

    // Заголовок установки 5.5.0 (u): 31 строка, счётчики, поля, флаги.
    let mut primary = Vec::new();
    for _ in 0..31 {
        primary.extend(wstr(""));
    }
    let user_files = files.len() + 1; // + деинсталлятор
    for count in [
        0u32,
        0,
        0,
        0,
        0,
        0,
        0,
        user_files as u32,
        files.len() as u32,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
    ] {
        primary.extend_from_slice(&le32(count));
    }
    primary.extend_from_slice(&[0u8; 20]); // версии Windows
    primary.extend_from_slice(&[0u8; 12]); // цвета
    primary.extend_from_slice(&[0u8; 28]); // пароль и соль
    primary.extend_from_slice(&[0u8; 8]);
    primary.extend_from_slice(&le32(1)); // slices_per_disk
    primary.extend_from_slice(&[0, 0, 2, 0, 0]);
    primary.push(method);
    primary.extend_from_slice(&[0u8; 4]);
    primary.extend_from_slice(&[0u8; 8]);
    primary.extend_from_slice(&[0u8; 6]); // флаги: без пароля
                                          // Деинсталлятор: тип 1, без пути.
    for _ in 0..10 {
        primary.extend(wstr(""));
    }
    primary.extend_from_slice(&[0u8; 20]);
    primary.extend_from_slice(&le32(u32::MAX));
    primary.extend_from_slice(&[0u8; 4 + 8 + 2 + 4]);
    primary.push(1);
    for (i, file) in files.iter().enumerate() {
        primary.extend(wstr(""));
        primary.extend(wstr(file.dest));
        for _ in 0..8 {
            primary.extend(wstr(""));
        }
        primary.extend_from_slice(&[0u8; 20]);
        primary.extend_from_slice(&le32(i as u32));
        primary.extend_from_slice(&[0u8; 4 + 8 + 2 + 4]);
        primary.push(0);
    }
    // Хвост первого блока (картинки и т.п.) распаковщику не нужен — его нет.
    let mut secondary = Vec::new();
    for (i, file) in files.iter().enumerate() {
        let (chunk_offset, chunk_size, file_offset, compressed) = placed[i];
        secondary.extend_from_slice(&le32(0));
        secondary.extend_from_slice(&le32(0));
        secondary.extend_from_slice(&le32(chunk_offset));
        secondary.extend_from_slice(&file_offset.to_le_bytes());
        secondary.extend_from_slice(&(file.data.len() as u64).to_le_bytes());
        secondary.extend_from_slice(&chunk_size.to_le_bytes());
        let mut sha = sha1_smol::Sha1::new();
        sha.update(&file.data);
        secondary.extend_from_slice(&sha.digest().bytes());
        // 2001-09-09 01:46:40 UTC.
        secondary.extend_from_slice(
            &(116_444_736_000_000_000u64 + 10_000_000_000_000_000).to_le_bytes(),
        );
        secondary.extend_from_slice(&[0u8; 8]);
        let flags: u16 = (u16::from(file.filtered) << 4) | (u16::from(compressed) << 7);
        secondary.extend_from_slice(&flags.to_le_bytes());
    }

    let header_offset = exe.len();
    let mut version_field = version.as_bytes().to_vec();
    version_field.resize(64, 0);
    exe.extend(version_field);
    exe.extend(block(&lzma1(&primary), true));
    exe.extend(block(&secondary, false));

    // Таблица загрузчика в начале файла (на месте ресурса 11111).
    let mut table = b"rDlPtS\xCD\xE6\xD7{\x0B*".to_vec();
    for field in [
        1u32,
        exe.len() as u32,
        0,
        0,
        0,
        header_offset as u32,
        DATA_OFFSET as u32,
    ] {
        table.extend_from_slice(&le32(field));
    }
    let crc = crc32(&table);
    table.extend_from_slice(&le32(crc));
    exe[0x100..0x100 + table.len()].copy_from_slice(&table);
    exe
}

fn call_heavy(len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| match i % 11 {
            0 => 0xE8,
            4 => 0x00,
            6 => 0xE9,
            10 => 0xFF,
            _ => (i * 7 / 3) as u8,
        })
        .collect()
}

fn inno_files() -> Vec<InnoFile> {
    vec![
        InnoFile {
            dest: "{app}\\Data\\Res.pak",
            data: content(3, 70_000),
            chunk: 0,
            filtered: false,
        },
        InnoFile {
            dest: "{app}\\polmis.exe",
            data: content(5, 3_000),
            chunk: 0,
            filtered: true,
        },
        InnoFile {
            dest: "{app}\\Видео\\ролик.bik",
            data: content(7, 9_000),
            chunk: 0,
            filtered: false,
        },
        InnoFile {
            dest: "{app}\\Data\\code.bin",
            data: call_heavy(150_000),
            chunk: 0,
            filtered: true,
        },
        InnoFile {
            dest: "{tmp}\\vcredist_x86.exe",
            data: content(9, 500),
            chunk: 1,
            filtered: false,
        },
        InnoFile {
            dest: "{app}\\readme.txt",
            data: b"hello".to_vec(),
            chunk: 1,
            filtered: false,
        },
    ]
}

fn check_inno_output(dest: &Path, summary: &unpack::Summary, files: &[InnoFile]) {
    for file in files {
        let rel = file.dest.trim_start_matches("{app}\\").replace('\\', "/");
        let path = dest.join(&rel);
        let wanted = file.dest.starts_with("{app}") && !rel.ends_with(".exe");
        assert_eq!(path.is_file(), wanted, "{rel}");
        if wanted {
            assert_eq!(std::fs::read(&path).unwrap(), file.data, "{rel}");
        }
    }
    assert_eq!(summary.files, 4);
    assert!(summary.skipped.contains(&"polmis.exe".to_owned()));
    assert!(summary
        .skipped
        .contains(&"{tmp}\\vcredist_x86.exe".to_owned()));
    let modified = std::fs::metadata(dest.join("readme.txt"))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(
        modified,
        std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000)
    );
}

#[test]
fn inno_lzma1_chunks_filters_and_names() {
    let dir = scratch("inno1");
    let files = inno_files();
    let exe = dir.join("setup.exe");
    std::fs::write(
        &exe,
        inno_exe("Inno Setup Setup Data (5.5.0) (u)", 3, &files),
    )
    .unwrap();
    assert_eq!(
        unpack::identify(&exe).unwrap(),
        unpack::Format::InnoSetup("Inno Setup Setup Data (5.5.0) (u)".into())
    );
    let dest = dir.join("game");
    let mut last = None;
    let summary = unpack::unpack(&exe, &dest, &mut |p| {
        last = Some(p.clone());
        true
    })
    .unwrap();
    check_inno_output(&dest, &summary, &files);
    let last = last.unwrap();
    assert_eq!(last.done, last.total);
}

#[test]
fn inno_lzma2_chunks() {
    let dir = scratch("inno2");
    let files = inno_files();
    let exe = dir.join("setup.exe");
    std::fs::write(
        &exe,
        inno_exe("Inno Setup Setup Data (5.5.0) (u)", 4, &files),
    )
    .unwrap();
    let dest = dir.join("game");
    let summary = unpack::unpack(&exe, &dest, &mut |_| true).unwrap();
    check_inno_output(&dest, &summary, &files);
}

#[test]
fn inno_stored_chunks() {
    let dir = scratch("inno0");
    let files = inno_files();
    let exe = dir.join("setup.exe");
    std::fs::write(
        &exe,
        inno_exe("Inno Setup Setup Data (5.5.0) (u)", 0, &files),
    )
    .unwrap();
    let dest = dir.join("game");
    let summary = unpack::unpack(&exe, &dest, &mut |_| true).unwrap();
    check_inno_output(&dest, &summary, &files);
}

#[test]
fn other_inno_versions_are_refused_by_name() {
    let dir = scratch("inno-ver");
    let exe = dir.join("setup.exe");
    std::fs::write(
        &exe,
        inno_exe("Inno Setup Setup Data (6.4.0)", 3, &inno_files()),
    )
    .unwrap();
    let error = unpack::unpack(&exe, &dir.join("game"), &mut |_| true).unwrap_err();
    assert!(matches!(error, unpack::UnpackError::UnsupportedInno(ref v) if v.contains("6.4.0")));
}

#[test]
fn a_damaged_file_is_reported_not_written() {
    let dir = scratch("inno-bad");
    let mut bytes = inno_exe("Inno Setup Setup Data (5.5.0) (u)", 0, &inno_files());
    // Порча содержимого первого файла: SHA-1 не сойдётся.
    bytes[0x400 + 4 + 10] ^= 0xFF;
    let exe = dir.join("setup.exe");
    std::fs::write(&exe, bytes).unwrap();
    let dest = dir.join("game");
    let error = unpack::unpack(&exe, &dest, &mut |_| true).unwrap_err();
    assert!(matches!(error, unpack::UnpackError::Corrupt(_)), "{error}");
    assert!(!dest.join("Data").join("Res.pak").exists());
    assert!(!dest.join("Data").join("Res.pak.kdrpart").exists());
}

// ------------------------------------------------------------------ zip и PyInstaller

/// Zip: (имя, содержимое, сжимать ли). Имена с не-ASCII — с флагом UTF-8.
fn zip(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data, deflate) in entries {
        let body = if *deflate {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            enc.write_all(data).unwrap();
            enc.finish().unwrap()
        } else {
            data.to_vec()
        };
        let flags: u16 = if name.is_ascii() { 0 } else { 0x800 };
        let method: u16 = if *deflate { 8 } else { 0 };
        let offset = out.len() as u32;
        let mut common = Vec::new();
        common.extend_from_slice(&flags.to_le_bytes());
        common.extend_from_slice(&method.to_le_bytes());
        common.extend_from_slice(&0u16.to_le_bytes()); // время
        common.extend_from_slice(&((21u16 << 9) | (9 << 5) | 9).to_le_bytes()); // 2001-09-09
        common.extend_from_slice(&le32(crc32(data)));
        common.extend_from_slice(&le32(body.len() as u32));
        common.extend_from_slice(&le32(data.len() as u32));
        common.extend_from_slice(&(name.len() as u16).to_le_bytes());
        common.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&le32(0x0403_4b50));
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&common);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&body);
        central.extend_from_slice(&le32(0x0201_4b50));
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&common);
        central.extend_from_slice(&[0u8; 2 + 2 + 2 + 4]);
        central.extend_from_slice(&le32(offset));
        central.extend_from_slice(name.as_bytes());
    }
    let central_offset = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&le32(0x0605_4b50));
    out.extend_from_slice(&[0u8; 4]);
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&le32(central.len() as u32));
    out.extend_from_slice(&le32(central_offset));
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn game_zip() -> (Vec<u8>, Vec<(&'static str, Vec<u8>)>) {
    let kept = vec![
        ("Data/Res.pak", content(3, 50_000)),
        ("binks-kdr/logo.bik", content(5, 7_000)),
        ("Шрифты/мила.mlf", b"font".to_vec()),
    ];
    let res = kept[0].1.clone();
    let logo = kept[1].1.clone();
    let entries: Vec<(&str, &[u8], bool)> = vec![
        ("kdgame.exe", b"MZ program", true),
        ("Data/", b"", false),
        ("Data/Res.pak", &res, true),
        ("binks-kdr/logo.bik", &logo, false),
        ("D3D9.dll", b"MZ dll", true),
        ("dgVoodoo.conf", b"[General]", false),
        ("Шрифты/мила.mlf", b"font", true),
    ];
    (zip(&entries), kept)
}

fn check_zip_output(dest: &Path, summary: &unpack::Summary, kept: &[(&str, Vec<u8>)]) {
    for (name, data) in kept {
        assert_eq!(&std::fs::read(dest.join(name)).unwrap(), data, "{name}");
    }
    assert_eq!(summary.files, kept.len());
    assert!(!dest.join("kdgame.exe").exists());
    assert!(!dest.join("D3D9.dll").exists());
    assert!(!dest.join("dgVoodoo.conf").exists());
    assert_eq!(
        summary.skipped,
        vec!["kdgame.exe", "D3D9.dll", "dgVoodoo.conf"]
    );
}

/// Установщик PyInstaller: заглушка exe, `data.zip` (zlib), лишняя запись, оглавление, печенье.
fn pyinstaller_exe(data_zip: &[u8]) -> Vec<u8> {
    let mut exe = b"MZ".to_vec();
    exe.resize(4096, 0x90);
    let archive_start = exe.len();
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(data_zip).unwrap();
    let packed = enc.finish().unwrap();
    let mut toc = Vec::new();
    let add = |toc: &mut Vec<u8>, name: &str, pos: usize, comp: usize, size: usize, zlib: u8| {
        let mut rec = vec![0u8; 4];
        for v in [pos, comp, size] {
            rec.extend_from_slice(&(v as u32).to_be_bytes());
        }
        rec.push(zlib);
        rec.push(b'b');
        rec.extend_from_slice(name.as_bytes());
        rec.resize(rec.len().div_ceil(16) * 16, 0);
        let len = rec.len() as u32;
        rec[..4].copy_from_slice(&len.to_be_bytes());
        toc.extend(rec);
    };
    let data_pos = exe.len() - archive_start;
    exe.extend_from_slice(&packed);
    add(
        &mut toc,
        "data.zip",
        data_pos,
        packed.len(),
        data_zip.len(),
        1,
    );
    let pyz_pos = exe.len() - archive_start;
    exe.extend_from_slice(b"PYZ junk");
    add(&mut toc, "PYZ.pyz", pyz_pos, 8, 8, 0);
    let toc_pos = exe.len() - archive_start;
    exe.extend_from_slice(&toc);
    let package_len = exe.len() - archive_start + 88;
    exe.extend_from_slice(b"MEI\x0C\x0B\x0A\x0B\x0E");
    for v in [package_len, toc_pos, toc.len(), 311] {
        exe.extend_from_slice(&(v as u32).to_be_bytes());
    }
    let mut lib = b"python311.dll".to_vec();
    lib.resize(64, 0);
    exe.extend(lib);
    exe
}

#[test]
fn pyinstaller_data_zip_is_unpacked_without_programs() {
    let dir = scratch("pyi");
    let (data_zip, kept) = game_zip();
    let exe = dir.join("ParadiseCrackedRemaster_Setup.exe");
    std::fs::write(&exe, pyinstaller_exe(&data_zip)).unwrap();
    assert_eq!(unpack::identify(&exe).unwrap(), unpack::Format::PyInstaller);
    let dest = dir.join("game");
    let summary = unpack::unpack(&exe, &dest, &mut |_| true).unwrap();
    check_zip_output(&dest, &summary, &kept);
}

#[test]
fn a_plain_zip_is_unpacked_too() {
    let dir = scratch("zip");
    let (data_zip, kept) = game_zip();
    let file = dir.join("data.zip");
    std::fs::write(&file, &data_zip).unwrap();
    assert_eq!(unpack::identify(&file).unwrap(), unpack::Format::Zip);
    let dest = dir.join("game");
    let summary = unpack::unpack(&file, &dest, &mut |_| true).unwrap();
    check_zip_output(&dest, &summary, &kept);
}

#[test]
fn reinstalling_over_a_used_folder_preserves_progress() {
    let dir = scratch("zip-reinstall");
    let file = dir.join("setup.zip");
    let dest = dir.join("setup");
    std::fs::create_dir(&dest).unwrap();
    let bytes = zip(&[("saves/save0.json", b"initial", false)]);
    std::fs::write(&file, bytes).unwrap();
    unpack::unpack(&file, &dest, &mut |_| true).unwrap();
    let save = dest.join("saves/save0.json");
    std::fs::write(&save, b"user progress").unwrap();

    let result = unpack::unpack(&file, &dest, &mut |_| true);
    assert_eq!(std::fs::read(save).unwrap(), b"user progress");
    assert!(result.is_err());
}

#[test]
fn a_nonempty_folder_is_refused_even_without_a_name_collision() {
    let dir = scratch("zip-occupied");
    let file = dir.join("setup.zip");
    let dest = dir.join("setup");
    std::fs::create_dir(&dest).unwrap();
    std::fs::write(dest.join("other.txt"), b"mine").unwrap();
    std::fs::write(&file, game_zip().0).unwrap();
    assert!(unpack::unpack(&file, &dest, &mut |_| true).is_err());
    assert_eq!(std::fs::read(dest.join("other.txt")).unwrap(), b"mine");
    assert_eq!(std::fs::read_dir(dest).unwrap().count(), 1);
}

#[test]
fn a_zip_interrupted_between_files_is_not_a_complete_install() {
    let dir = scratch("zip-interrupted");
    let file = dir.join("data.zip");
    let dest = dir.join("game");
    let mut bytes = zip(&[
        ("Data/Res.pak", b"one", false),
        ("Maps/h_house.mllev", b"two", false),
        ("Data/next.pak", b"three", false),
    ]);
    // Успели получить два целых файла, но даже не начали заголовок третьего.
    let third = bytes.windows(4).rposition(|w| w == b"PK\x03\x04").unwrap();
    bytes.truncate(third);
    std::fs::write(&file, bytes).unwrap();
    assert!(unpack::unpack(&file, &dest, &mut |_| true).is_err());
    assert!(!dest.exists() || std::fs::read_dir(dest).unwrap().next().is_none());
}

#[test]
fn a_bad_second_zip_entry_rolls_back_the_first_file() {
    let dir = scratch("zip-bad-second");
    let file = dir.join("data.zip");
    let dest = dir.join("game");
    std::fs::create_dir(&dest).unwrap();
    let mut bytes = zip(&[
        ("Data/Res.pak", b"first", false),
        ("Maps/h_house.mllev", b"second", false),
    ]);
    let body = bytes.windows(6).position(|w| w == b"second").unwrap();
    bytes[body] ^= 1;
    std::fs::write(&file, bytes).unwrap();
    assert!(matches!(
        unpack::unpack(&file, &dest, &mut |_| true),
        Err(unpack::UnpackError::Corrupt(_))
    ));
    assert!(std::fs::read_dir(dest).unwrap().next().is_none());
}

#[test]
fn cancelling_after_one_file_rolls_back_and_allows_retry() {
    let dir = scratch("zip-cancel-late");
    let file = dir.join("data.zip");
    let dest = dir.join("game");
    let (bytes, kept) = game_zip();
    std::fs::write(&file, bytes).unwrap();
    let result = unpack::unpack(&file, &dest, &mut |p| p.file != "binks-kdr/logo.bik");
    assert!(matches!(result, Err(unpack::UnpackError::Cancelled)));
    assert!(!dest.exists() || std::fs::read_dir(&dest).unwrap().next().is_none());
    let summary = unpack::unpack(&file, &dest, &mut |_| true).unwrap();
    check_zip_output(&dest, &summary, &kept);
}

#[test]
fn cancelling_stops_and_leaves_no_partial_file() {
    let dir = scratch("cancel");
    let (data_zip, _) = game_zip();
    let file = dir.join("data.zip");
    std::fs::write(&file, &data_zip).unwrap();
    let dest = dir.join("game");
    let error = unpack::unpack(&file, &dest, &mut |p| p.file != "Data/Res.pak").unwrap_err();
    assert!(matches!(error, unpack::UnpackError::Cancelled));
    assert!(!dest.join("Data").join("Res.pak").exists());
    assert!(!dest.join("Data").join("Res.pak.kdrpart").exists());
}

#[test]
fn garbage_is_not_an_installer() {
    let dir = scratch("junk");
    let file = dir.join("junk.exe");
    std::fs::write(&file, b"MZ just some program, no installer inside").unwrap();
    assert!(matches!(
        unpack::identify(&file),
        Err(unpack::UnpackError::UnknownFormat)
    ));
}

#[test]
fn a_truncated_central_directory_is_not_an_install() {
    let dir = scratch("zip-tail");
    let file = dir.join("data.zip");
    let dest = dir.join("game");
    let mut bytes = game_zip().0;
    bytes.truncate(bytes.len() - 3);
    std::fs::write(&file, bytes).unwrap();
    assert!(unpack::unpack(&file, &dest, &mut |_| true).is_err());
    assert!(!dest.exists());
}

#[test]
fn a_file_created_during_extraction_prevents_publication() {
    let dir = scratch("occupied-late");
    let file = dir.join("data.zip");
    let dest = dir.join("game");
    std::fs::create_dir(&dest).unwrap();
    std::fs::write(&file, game_zip().0).unwrap();
    let result = unpack::unpack(&file, &dest, &mut |_| {
        std::fs::write(dest.join("mine"), b"value").unwrap();
        true
    });
    assert!(result.is_err());
    assert_eq!(std::fs::read(dest.join("mine")).unwrap(), b"value");
    assert_eq!(std::fs::read_dir(dest).unwrap().count(), 1);
}

#[test]
fn cancel_at_final_progress_does_not_publish_the_game() {
    let dir = scratch("zip-last-progress");
    let file = dir.join("data.zip");
    let dest = dir.join("game");
    std::fs::write(&file, game_zip().0).unwrap();
    let result = unpack::unpack(&file, &dest, &mut |p| !p.file.is_empty());
    assert!(matches!(result, Err(unpack::UnpackError::Cancelled)));
    assert!(!dest.exists());
}
