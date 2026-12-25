use super::archive::{self, Unpacked};
use super::manifest::{is_newer, is_sha256, Manifest};
use super::net::{self, Fetched};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kdr-hd-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn the_manifest_parses_and_finds_the_game_pack() {
    let text = format!(
        r#"{{"version":"2026.11","packs":[
            {{"game":"kdr","file":"kdrport-hd-kdr-2026.11.tar.zst",
              "url":"https://github.com/petrpopov/kdrport-hd/releases/download/hd-2026.11/kdrport-hd-kdr-2026.11.tar.zst",
              "sha256":"{SUM}","size":123,"files":1648}},
            {{"game":"vz","file":"kdrport-hd-vz-2026.11.tar.zst","sha256":"","size":0,
              "parts":[{{"file":"kdrport-hd-vz-2026.11.tar.zst.001","url":"https://x/1","sha256":"{SUM}","size":10}},
                       {{"file":"kdrport-hd-vz-2026.11.tar.zst.002","url":"https://x/2","sha256":"{SUM}","size":5}}]}}]}}"#
    );
    let manifest = Manifest::parse(&text).unwrap();
    assert_eq!(manifest.version, "2026.11");
    let kdr = manifest.pack_for("kdr").unwrap();
    assert_eq!((kdr.size, kdr.files), (123, 1648));
    assert_eq!(kdr.downloads().len(), 1);
    assert_eq!(kdr.downloads()[0].url, kdr.url);
    let vz = manifest.pack_for("vz").unwrap();
    assert_eq!(vz.downloads().len(), 2);
    assert_eq!(vz.total_size(), 15);
    assert!(manifest.pack_for("pc18").is_none());
}

/// Пак с адресом и суммой; `version` — `None`, если поля нет (манифест старого вида).
fn pack_json(game: &str, version: Option<&str>) -> String {
    let file = format!("kdrport-hd-{game}-{}.tar.zst", version.unwrap_or("2026.11"));
    let field = version
        .map(|v| format!(r#""version":"{v}","#))
        .unwrap_or_default();
    format!(
        r#"{{"game":"{game}",{field}"file":"{file}","url":"https://x/{file}","sha256":"{SUM}","size":1}}"#
    )
}

/// Старый манифест (одна версия на все паки): версия пака — верхняя, обновление — как раньше.
#[test]
fn an_old_manifest_without_pack_versions_uses_the_top_version() {
    let packs = ["kdr", "pc18", "vz"]
        .map(|game| pack_json(game, None))
        .join(",");
    let manifest =
        Manifest::parse(&format!(r#"{{"version":"2026.11","packs":[{packs}]}}"#)).unwrap();
    for game in ["kdr", "pc18", "vz"] {
        assert_eq!(manifest.pack_for(game).unwrap().version, "2026.11");
        assert_eq!(manifest.update_for(game, Some("2026.11")), None);
        assert_eq!(manifest.update_for(game, Some("2026.09")), Some("2026.11"));
        assert_eq!(manifest.update_for(game, None), Some("2026.11"));
    }
    assert_eq!(manifest.update_for("other", None), None);
}

/// Вышел новый пак одной игры (в своём выпуске), остальные ссылаются на прежний: обновление
/// предлагается только ей.
#[test]
fn only_the_updated_pack_offers_an_update() {
    let packs = [
        pack_json("kdr", Some("2026.11")),
        pack_json("pc18", Some("2026.11")),
        pack_json("vz", Some("2027.01")),
    ]
    .join(",");
    let manifest =
        Manifest::parse(&format!(r#"{{"version":"2027.01","packs":[{packs}]}}"#)).unwrap();
    assert_eq!(manifest.pack_for("kdr").unwrap().version, "2026.11");
    assert_eq!(manifest.update_for("kdr", Some("2026.11")), None);
    assert_eq!(manifest.update_for("pc18", Some("2026.11")), None);
    assert_eq!(manifest.update_for("vz", Some("2026.11")), Some("2027.01"));
    assert_eq!(manifest.update_for("vz", Some("2027.01")), None);
    // Установленная новее манифеста (откат выпуска) — не «обновление».
    assert_eq!(manifest.update_for("kdr", Some("2027.01")), None);
    assert_eq!(manifest.update_for("kdr", None), Some("2026.11"));
}

/// Метка, записанная прежним окном (верхняя версия манифеста одной строкой), читается и
/// сравнивается с версией пака своей игры.
#[test]
fn an_old_version_stamp_compares_with_its_pack_version() {
    let root = scratch("old-stamp").join("kdrport_hd");
    for game in ["kdr", "vz"] {
        let dir = root.join(game);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.tga"), b"hd").unwrap();
        std::fs::write(dir.join(options::paths::HD_VERSION_FILE), "2026.11\n").unwrap();
    }
    let packs = [
        pack_json("kdr", Some("2026.11")),
        pack_json("vz", Some("2027.01")),
    ]
    .join(",");
    let manifest =
        Manifest::parse(&format!(r#"{{"version":"2027.01","packs":[{packs}]}}"#)).unwrap();
    let installed = |game: &str| {
        let found = archive::find_installed(&[(root.clone(), false)], game);
        found[0].version.clone()
    };
    assert_eq!(installed("kdr").as_deref(), Some("2026.11"));
    assert_eq!(
        manifest.update_for("kdr", installed("kdr").as_deref()),
        None
    );
    assert_eq!(
        manifest.update_for("vz", installed("vz").as_deref()),
        Some("2027.01")
    );
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

#[test]
fn versions_compare_by_dotted_numbers() {
    assert!(is_newer("2027.01", "2026.11"));
    assert!(is_newer("2026.11", "2026.9"));
    assert!(is_newer("2026.11.1", "2026.11"));
    assert!(!is_newer("2026.11", "2026.11"));
    assert!(!is_newer(" 2026.11 ", "2026.11"));
    assert!(!is_newer("2026.11", "2027.01"));
    assert!(is_newer("2026.11b", "2026.11a"));
}

#[test]
fn a_bad_manifest_is_refused_with_a_reason() {
    assert!(Manifest::parse("not json").is_err());
    assert!(Manifest::parse(r#"{"version":"","packs":[]}"#).is_err());
    // Без адреса, с кривой суммой, с путём в имени файла.
    for pack in [
        format!(r#"{{"game":"kdr","file":"a.tar.zst","sha256":"{SUM}","size":1}}"#),
        r#"{"game":"kdr","file":"a.tar.zst","url":"https://x/a","sha256":"zz","size":1}"#
            .to_owned(),
        format!(r#"{{"game":"kdr","file":"../a.tar.zst","url":"https://x/a","sha256":"{SUM}"}}"#),
    ] {
        let text = format!(r#"{{"version":"1","packs":[{pack}]}}"#);
        assert!(Manifest::parse(&text).is_err(), "{pack}");
    }
    assert!(is_sha256(SUM));
    assert!(!is_sha256(&SUM[1..]));
}

#[test]
fn sha256_of_files_is_the_sum_of_their_concatenation() {
    let dir = scratch("sha");
    let (a, b) = (dir.join("a"), dir.join("b"));
    std::fs::write(&a, b"ab").unwrap();
    std::fs::write(&b, b"c").unwrap();
    // sha256("abc") — известный вектор.
    let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let mut seen = 0;
    let sum = archive::sha256_files(&[a.clone(), b], &mut |bytes| seen = bytes).unwrap();
    assert_eq!(sum, abc);
    assert_eq!(seen, 3);
    assert!(archive::sha256_matches(&sum, &abc.to_uppercase()));
    assert!(!archive::sha256_matches(
        &archive::sha256_files(&[a], &mut |_| {}).unwrap(),
        abc
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

/// `.tar.zst` из пар (путь, содержимое) — собирается в тесте, бинарной фикстуры в репозитории нет.
fn tar_zst(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for (path, data) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_entry_type(tar::EntryType::Regular);
        // `set_path` отказывает в `..`: кривые пути пишутся в заголовок напрямую.
        let name = &mut header.as_old_mut().name;
        name[..path.len()].copy_from_slice(path.as_bytes());
        header.set_cksum();
        builder.append(&header, *data).unwrap();
    }
    let tar = builder.into_inner().unwrap();
    let mut encoder = zstd::stream::write::Encoder::new(Vec::new(), 3).unwrap();
    encoder.write_all(&tar).unwrap();
    encoder.finish().unwrap()
}

#[test]
fn a_pack_unpacks_atomically_with_a_version_stamp_and_replaces_the_old_one() {
    let root = scratch("unpack").join("kdrport_hd");
    let archive_bytes = tar_zst(&[
        ("kdr/hd_manifest.txt", b"0\tpictures/a.tga\n"),
        ("kdr/Pictures/a.tga", b"hd"),
        ("kdr/Video/intro.mkv", b"film"),
    ]);
    let cancel = AtomicBool::new(false);
    let mut seen = 0;
    let done = archive::unpack(
        archive_bytes.as_slice(),
        &root,
        "kdr",
        "2026.11",
        &cancel,
        &mut |files| seen = files,
    )
    .unwrap();
    assert_eq!(done, Unpacked::Done(3));
    assert_eq!(seen, 3);
    assert_eq!(
        std::fs::read(root.join("kdr/Pictures/a.tga")).unwrap(),
        b"hd"
    );
    assert_eq!(
        archive::read_version(&root.join("kdr")).as_deref(),
        Some("2026.11")
    );
    assert!(!root.join(".kdr.unpacking").exists());
    let found = archive::find_installed(&[(root.clone(), false)], "kdr");
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].version.as_deref(), found[0].files),
        (Some("2026.11"), 3)
    );

    // Новая версия заменяет прежнюю целиком: старых файлов не остаётся.
    let newer = tar_zst(&[("kdr/Pictures/b.tga", b"hd2")]);
    archive::unpack(
        newer.as_slice(),
        &root,
        "kdr",
        "2026.12",
        &cancel,
        &mut |_| {},
    )
    .unwrap();
    assert!(!root.join("kdr/Pictures/a.tga").exists());
    assert!(root.join("kdr/Pictures/b.tga").is_file());
    assert_eq!(
        archive::read_version(&root.join("kdr")).as_deref(),
        Some("2026.12")
    );
    assert!(!root.join(".kdr.old").exists());

    archive::remove(&root, "kdr").unwrap();
    assert!(!root.exists(), "пустой корень убран");
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

#[test]
fn foreign_or_broken_archives_leave_the_installed_pack_alone() {
    let root = scratch("unpack-bad").join("kdrport_hd");
    let cancel = AtomicBool::new(false);
    let good = tar_zst(&[("vz/a.tga", b"x")]);
    archive::unpack(good.as_slice(), &root, "vz", "1", &cancel, &mut |_| {}).unwrap();
    for bad in [
        tar_zst(&[("kdr/a.tga", b"x")]),
        tar_zst(&[("vz/../../evil.txt", b"x")]),
        b"not zstd at all".to_vec(),
    ] {
        assert!(archive::unpack(bad.as_slice(), &root, "vz", "2", &cancel, &mut |_| {}).is_err());
        assert_eq!(
            archive::read_version(&root.join("vz")).as_deref(),
            Some("1")
        );
        assert!(!root.join(".vz.unpacking").exists());
    }
    assert!(!root.parent().unwrap().join("evil.txt").exists());
    // Положенное вручную (без метки) окно не удаляет.
    std::fs::remove_file(root.join("vz").join(options::paths::HD_VERSION_FILE)).unwrap();
    assert!(archive::remove(&root, "vz").is_err());
    assert!(root.join("vz/a.tga").is_file());
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

/// Однозапросный HTTP-сервер: отдаёт `body`, понимая `Range: bytes=N-` (если `ranges`).
fn serve_once(body: Vec<u8>, ranges: bool) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/pack.tar.zst", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut from = 0usize;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                from = value.trim().trim_end_matches('-').parse().unwrap();
            }
        }
        let mut stream = stream;
        let (status, slice) = if ranges && from > 0 {
            ("206 Partial Content", &body[from..])
        } else {
            ("200 OK", &body[..])
        };
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            slice.len()
        );
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(slice).unwrap();
    });
    url
}

fn fetch(url: &str, part: &Path, expected: u64) -> Result<Fetched, String> {
    net::download(url, part, expected, &AtomicBool::new(false), &mut |_| {})
}

#[test]
fn a_download_resumes_from_the_part_file() {
    let dir = scratch("resume");
    let part = dir.join("pack.tar.zst.part");
    let body: Vec<u8> = (0..=255u8).cycle().take(10_000).collect();
    std::fs::write(&part, &body[..4000]).unwrap();
    let url = serve_once(body.clone(), true);
    assert_eq!(
        fetch(&url, &part, body.len() as u64).unwrap(),
        Fetched::Done
    );
    assert_eq!(std::fs::read(&part).unwrap(), body);

    // Сервер без диапазонов (200): файл переписывается с начала.
    std::fs::write(&part, b"garbage").unwrap();
    let url = serve_once(body.clone(), false);
    assert_eq!(
        fetch(&url, &part, body.len() as u64).unwrap(),
        Fetched::Done
    );
    assert_eq!(std::fs::read(&part).unwrap(), body);

    // Уже скачанный целиком — без запроса.
    assert_eq!(
        fetch("http://127.0.0.1:9/never", &part, body.len() as u64).unwrap(),
        Fetched::Done
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn network_errors_read_like_sentences() {
    assert!(net::human_error(&ureq::Error::StatusCode(404)).contains("не найден"));
    assert!(net::human_error(&ureq::Error::HostNotFound).contains("интернет"));
    assert!(net::human_error(&ureq::Error::StatusCode(503)).contains("позже"));
}

#[test]
fn sizes_are_shown_in_human_units() {
    assert_eq!(super::format_bytes(512), "512 Б");
    assert_eq!(super::format_bytes(1536), "1,5 КБ");
    assert_eq!(super::format_bytes(3 * 1024 * 1024 * 1024), "3,0 ГБ");
}

/// HTTP-сервер на `count` запросов: путь → тело (без диапазонов).
fn serve_paths(routes: Vec<(&'static str, Vec<u8>)>, count: usize) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for _ in 0..count {
            let Ok((stream, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
            }
            let path = first.split_whitespace().nth(1).unwrap_or("").to_owned();
            let mut stream = stream;
            match routes.iter().find(|(route, _)| *route == path) {
                Some((_, body)) => {
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    stream.write_all(head.as_bytes()).unwrap();
                    stream.write_all(body).unwrap();
                }
                None => stream
                    .write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .unwrap(),
            }
        }
    });
    base
}

/// Вся установка в потоке: манифест → скачивание → sha256 → распаковка → метка версии; `.part` убран.
/// Метка и итог — версия пака, а не верхняя версия манифеста.
#[test]
fn install_end_to_end_from_a_local_server() {
    let game = scratch("e2e");
    let archive_bytes = tar_zst(&[
        ("pc18/Pictures/a.tga", b"hd"),
        ("pc18/hd_manifest.txt", b""),
    ]);
    let dir = scratch("e2e-sum");
    std::fs::write(dir.join("a"), &archive_bytes).unwrap();
    let sum = archive::sha256_files(&[dir.join("a")], &mut |_| {}).unwrap();
    let manifest = |base: &str, sum: &str| {
        format!(
            r#"{{"version":"2027.01","packs":[{{"game":"pc18","version":"2026.11","file":"kdrport-hd-pc18-2026.11.tar.zst","url":"{base}/pack","sha256":"{sum}","size":{},"files":2}}]}}"#,
            archive_bytes.len()
        )
    };
    // Два сервера: первый отдаёт архив, второй — манифест со ссылкой на первый.
    let serve = |sum: &str| {
        let pack_base = serve_paths(vec![("/pack", archive_bytes.clone())], 1);
        let manifest_base = serve_paths(
            vec![("/packs.json", manifest(&pack_base, sum).into_bytes())],
            1,
        );
        std::env::set_var(
            super::net::MANIFEST_URL_ENV,
            format!("{manifest_base}/packs.json"),
        );
    };
    let cancel = AtomicBool::new(false);
    let part = game
        .join(options::paths::HD_SUBDIR)
        .join("kdrport-hd-pc18-2026.11.tar.zst.part");

    // Сумма не сошлась: ошибка, `.part` удалён, пак не поставлен.
    serve(&"0".repeat(64));
    let failed = super::job::install_for_test(&game, "pc18", &cancel, &mut |_| {});
    assert!(
        matches!(&failed, super::job::Outcome::Failed(text) if text.contains("контрольная сумма")),
        "{failed:?}"
    );
    assert!(!part.exists());
    assert!(!game.join(options::paths::HD_SUBDIR).join("pc18").exists());

    serve(&sum);
    let mut stages = Vec::new();
    let outcome =
        super::job::install_for_test(&game, "pc18", &cancel, &mut |p| stages.push(p.stage));
    std::env::remove_var(super::net::MANIFEST_URL_ENV);
    let root = game.join(options::paths::HD_SUBDIR);
    assert_eq!(
        outcome,
        super::job::Outcome::Installed {
            version: "2026.11".to_owned(),
            files: 2,
            root: root.clone()
        }
    );
    use super::job::Stage;
    for stage in [
        Stage::Manifest,
        Stage::Download,
        Stage::Verify,
        Stage::Unpack,
    ] {
        assert!(stages.contains(&stage), "{stage:?}");
    }
    assert_eq!(
        std::fs::read(root.join("pc18/Pictures/a.tga")).unwrap(),
        b"hd"
    );
    assert_eq!(
        archive::read_version(&root.join("pc18")).as_deref(),
        Some("2026.11")
    );
    assert!(!root.join("kdrport-hd-pc18-2026.11.tar.zst.part").exists());
    let _ = std::fs::remove_dir_all(&game);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn shared_layers_install_together_and_bad_updates_preserve_previous_pack() {
    let dir = scratch("layers");
    let cancel = AtomicBool::new(false);
    let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let name = format!("objects/{hash}.tga");
    let map = format!("# kdr\n12345678\ta.tga\t{hash}\n11111111\tb.tga\t{hash}\n");
    let paths = [dir.join("common"), dir.join("game")];
    let write = |i: usize, name: &str, data: &[u8]| {
        std::fs::write(&paths[i], tar_zst(&[(name, data)])).unwrap()
    };
    let install =
        |version| archive::unpack_layers(&paths, &dir, "kdr", version, &cancel, &mut |_| {});
    write(0, &name, b"abc");
    write(1, "hd_manifest.txt", map.as_bytes());
    assert_eq!(install("1").unwrap(), Unpacked::Done(2));
    assert_eq!(std::fs::read(dir.join("kdr").join(&name)).unwrap(), b"abc");
    write(
        1,
        "hd_manifest.txt",
        map.replace("# kdr", "# vz").as_bytes(),
    );
    assert!(install("2").is_err());
    write(1, "hd_manifest.txt", map.as_bytes());
    for (bad, data) in [
        (&name[..], "bad"),
        ("escape.tga", "abc"),
        ("hd_manifest.txt", "abc"),
    ] {
        write(0, bad, data.as_bytes());
        assert!(install("2").is_err());
    }
    write(0, &name, b"abc");
    write(1, "hd_manifest.txt", map.replace(hash, SUM).as_bytes());
    assert!(install("2").is_err());
    assert_eq!(
        archive::read_version(&dir.join("kdr")).as_deref(),
        Some("1")
    );
    assert!(!dir.join(".kdr.unpacking").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn layer_downloads_are_not_split_archive_parts() {
    let layer =
        format!(r#"{{"file":"common.tar.zst","url":"https://x/a","size":10,"sha256":"{SUM}"}}"#);
    let parse = |extra: &str| {
        Manifest::parse(&format!(
            r#"{{"version":"1","packs":[{{"game":"kdr","file":"kdr","layers":[{layer}]{extra}}}]}}"#
        ))
    };
    let manifest = parse("").unwrap();
    let pack = manifest.pack_for("kdr").unwrap();
    assert_eq!(pack.downloads(), pack.layers);
    assert_eq!(pack.total_size(), 10);
    assert!(parse(&format!(r#","parts":[{layer}]"#)).is_err());
}

/// Запускать отдельно с KDR_HD_MANIFEST_URL и новым пустым KDR_HD_TEST_ROOT.
#[test]
#[ignore = "скачивает все паки в отдельный тестовый каталог"]
fn verify_release_layers() {
    let root = PathBuf::from(std::env::var("KDR_HD_TEST_ROOT").unwrap());
    assert!(!root.exists());
    for game in ["kdr", "pc18", "vz"] {
        let base = root.join(game);
        std::fs::create_dir_all(&base).unwrap();
        let result =
            super::job::install_for_test(&base, game, &AtomicBool::new(false), &mut |_| {});
        assert!(
            matches!(result, super::job::Outcome::Installed { .. }),
            "{result:?}"
        );
    }
}

#[test]
fn a_manual_or_modified_hd_layer_cannot_be_replaced_or_deleted() {
    let root = scratch("protect-hd");
    let dir = root.join("kdr");
    let manual = dir.join("mine.tga");
    let pack = tar_zst(&[("kdr/owned.tga", b"from Options")]);
    let install = || {
        archive::unpack(
            &pack[..],
            &root,
            "kdr",
            "v1",
            &AtomicBool::new(false),
            &mut |_| {},
        )
    };
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&manual, b"mine").unwrap();
    assert!(install().is_err());
    assert_eq!(std::fs::read(&manual).unwrap(), b"mine");
    std::fs::remove_file(&manual).unwrap();
    install().unwrap();
    std::fs::write(&manual, b"added").unwrap();
    assert!(archive::remove(&root, "kdr").is_err());
    assert!(install().is_err());
    assert_eq!(std::fs::read(&manual).unwrap(), b"added");
    std::fs::remove_file(&manual).unwrap();
    std::fs::write(dir.join("owned.tga"), b"user changes").unwrap();
    assert!(install().is_err());
    assert!(archive::remove(&root, "kdr").is_err());
    assert_eq!(
        std::fs::read(dir.join("owned.tga")).unwrap(),
        b"user changes"
    );
}

#[test]
fn cancelling_at_last_hd_file_keeps_previous_pack_and_unrelated_folders() {
    let root = scratch("hd-cancel-last");
    let cancel = AtomicBool::new(false);
    let initial = tar_zst(&[("kdr/a", b"old")]);
    archive::unpack(&initial[..], &root, "kdr", "v1", &cancel, &mut |_| {}).unwrap();
    for sibling in [".kdr.old", ".kdr.unpacking"] {
        std::fs::create_dir(root.join(sibling)).unwrap();
        std::fs::write(root.join(sibling).join("user"), b"mine").unwrap();
    }
    let fresh = tar_zst(&[("kdr/a", b"new")]);
    let result = archive::unpack(&fresh[..], &root, "kdr", "v2", &cancel, &mut |_| {
        cancel.store(true, std::sync::atomic::Ordering::Relaxed)
    })
    .unwrap();
    assert_eq!(result, Unpacked::Cancelled);
    assert_eq!(std::fs::read(root.join("kdr/a")).unwrap(), b"old");
    for sibling in [".kdr.old", ".kdr.unpacking"] {
        assert_eq!(
            std::fs::read(root.join(sibling).join("user")).unwrap(),
            b"mine"
        );
    }
}

#[test]
fn legacy_upgrade_saves_the_entire_previous_folder_and_never_clobbers_a_backup() {
    let root = scratch("hd-backup");
    let dir = root.join("kdr");
    std::fs::create_dir(&dir).unwrap();
    let stamp = dir.join(options::paths::HD_VERSION_FILE);
    std::fs::write(&stamp, "legacy\n").unwrap();
    std::fs::write(dir.join("mine"), b"user").unwrap();
    let pack = tar_zst(&[("kdr/owned", b"pack")]);
    let install = || {
        archive::unpack(
            &pack[..],
            &root,
            "kdr",
            "v2",
            &AtomicBool::new(false),
            &mut |_| {},
        )
    };
    install().unwrap();
    assert_eq!(
        std::fs::read(root.join("kdr.backup/mine")).unwrap(),
        b"user"
    );
    assert_eq!(std::fs::read(dir.join("owned")).unwrap(), b"pack");
    std::fs::write(&stamp, "legacy2\n").unwrap();
    assert!(install().is_err());
    assert!(archive::remove(&root, "kdr").is_err());
    assert_eq!(
        std::fs::read(root.join("kdr.backup/mine")).unwrap(),
        b"user"
    );
    assert_eq!(std::fs::read(dir.join("owned")).unwrap(), b"pack");
}
