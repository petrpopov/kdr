//! Сеть: манифест паков и скачивание файла с докачкой.
//!
//! Файл качается в `<имя>.part` рядом с местом установки. Повторная попытка (после отмены или
//! обрыва) продолжает с длины `.part` запросом `Range`; сервер, который диапазон не понял (ответ 200
//! вместо 206), отдаёт файл заново — `.part` переписывается с начала. Сумма sha256 проверяется уже
//! после скачивания ([`super::archive::sha256_files`]).
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Манифест паков по умолчанию (публичный репозиторий HD-ресурсов).
pub const DEFAULT_MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/petrpopov/kdrport-hd/main/packs.json";
/// Подмена адреса манифеста (разработка, стенды).
pub const MANIFEST_URL_ENV: &str = "KDR_HD_MANIFEST_URL";
/// Токен GitHub для приватного репозитория HD-ресурсов (только разработка; выпуску не нужен).
pub const TOKEN_ENV: &str = "KDR_HD_TOKEN";

/// Адрес манифеста: [`MANIFEST_URL_ENV`], иначе [`DEFAULT_MANIFEST_URL`].
#[must_use]
pub fn manifest_url() -> String {
    std::env::var(MANIFEST_URL_ENV)
        .ok()
        .filter(|url| !url.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_MANIFEST_URL.to_owned())
}

fn token() -> Option<String> {
    std::env::var(TOKEN_ENV)
        .ok()
        .filter(|token| !token.trim().is_empty())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .user_agent(format!("kdrport-options/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent()
}

/// GET с токеном (если задан). Адрес API GitHub (`api.github.com/.../releases/assets/<id>`) отдаёт
/// сам файл только с `Accept: application/octet-stream` — так качаются выпуски приватного репозитория.
/// При переходе по редиректу ureq заголовок `Authorization` не переносит (подписанные ссылки
/// хранилища GitHub его и не ждут).
fn get(url: &str, range_from: Option<u64>) -> Result<ureq::http::Response<ureq::Body>, String> {
    let mut request = agent().get(url);
    if let Some(token) = token() {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    if url.starts_with("https://api.github.com/") {
        request = request.header("Accept", "application/octet-stream");
    }
    if let Some(from) = range_from.filter(|from| *from > 0) {
        request = request.header("Range", format!("bytes={from}-"));
    }
    request.call().map_err(|error| human_error(&error))
}

/// Скачивает и разбирает манифест.
///
/// # Errors
/// Сеть или разбор — человеческим текстом.
pub fn fetch_manifest() -> Result<super::Manifest, String> {
    let url = manifest_url();
    let mut response = get(&url, None)?;
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|error| human_error(&error))?;
    super::Manifest::parse(&text)
}

/// Итог скачивания одного файла.
#[derive(Debug, PartialEq, Eq)]
pub enum Fetched {
    Done,
    Cancelled,
}

/// Качает `url` в `part` (докачка с длины файла). `expected` — размер из манифеста (0 — неизвестен);
/// `on_bytes(скачано всего)` зовётся по ходу. Отмена (`cancel`) оставляет `.part` для докачки.
///
/// # Errors
/// Сеть, диск или размер не сошёлся — человеческим текстом.
pub fn download(
    url: &str,
    part: &Path,
    expected: u64,
    cancel: &AtomicBool,
    on_bytes: &mut dyn FnMut(u64),
) -> Result<Fetched, String> {
    let mut have = std::fs::metadata(part).map_or(0, |meta| meta.len());
    if expected > 0 && have > expected {
        // Остаток чужой или испорченной попытки: начать заново.
        std::fs::remove_file(part).map_err(|error| disk_error(part, &error))?;
        have = 0;
    }
    if expected > 0 && have == expected {
        on_bytes(have);
        return Ok(Fetched::Done);
    }
    let mut response = get(url, Some(have))?;
    let resumed = response.status().as_u16() == 206;
    let mut file = if resumed {
        OpenOptions::new()
            .append(true)
            .open(part)
            .map_err(|error| disk_error(part, &error))?
    } else {
        have = 0;
        File::create(part).map_err(|error| disk_error(part, &error))?
    };
    on_bytes(have);
    let mut reader = response.body_mut().as_reader();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            file.flush().map_err(|error| disk_error(part, &error))?;
            return Ok(Fetched::Cancelled);
        }
        let read = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(io_net_error(&error)),
        };
        file.write_all(&buf[..read])
            .map_err(|error| disk_error(part, &error))?;
        have += read as u64;
        on_bytes(have);
    }
    file.flush().map_err(|error| disk_error(part, &error))?;
    if expected > 0 && have != expected {
        return Err(format!(
            "скачано {} из {} — связь оборвалась, попробуйте ещё раз (скачивание продолжится)",
            super::format_bytes(have),
            super::format_bytes(expected)
        ));
    }
    Ok(Fetched::Done)
}

/// Ошибка ureq человеческим текстом.
#[must_use]
pub fn human_error(error: &ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(404) => {
            "файл на сервере не найден (404): возможно, выпуск HD-ресурсов ещё не опубликован".to_owned()
        }
        ureq::Error::StatusCode(401 | 403) => {
            "сервер отказал в доступе (401/403): репозиторий HD-ресурсов закрыт или превышен лимит запросов GitHub — попробуйте позже".to_owned()
        }
        ureq::Error::StatusCode(416) => {
            "сервер не принял продолжение скачивания (416): нажмите «Скачать» ещё раз".to_owned()
        }
        ureq::Error::StatusCode(code) if *code >= 500 => {
            format!("сервер временно недоступен ({code}), попробуйте позже")
        }
        ureq::Error::StatusCode(code) => format!("сервер ответил ошибкой {code}"),
        ureq::Error::HostNotFound => {
            "нет связи с сервером: адрес не найден (нет интернета или DNS)".to_owned()
        }
        ureq::Error::ConnectionFailed => "не удалось подключиться к серверу".to_owned(),
        ureq::Error::Timeout(_) => "сервер не отвечает (истекло время ожидания)".to_owned(),
        ureq::Error::Tls(_) => {
            "ошибка защищённого соединения (TLS): проверьте дату и время системы".to_owned()
        }
        ureq::Error::TooManyRedirects => "слишком много перенаправлений".to_owned(),
        ureq::Error::Io(io) => io_net_error(io),
        other => format!("ошибка сети: {other}"),
    }
}

fn io_net_error(error: &std::io::Error) -> String {
    use std::io::ErrorKind;
    match error.kind() {
        ErrorKind::TimedOut | ErrorKind::WouldBlock => {
            "сервер перестал отвечать (истекло время ожидания)".to_owned()
        }
        ErrorKind::ConnectionRefused => "сервер отказал в соединении".to_owned(),
        ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::UnexpectedEof => {
            "связь оборвалась, попробуйте ещё раз (скачивание продолжится)".to_owned()
        }
        _ => format!("ошибка сети: {error}"),
    }
}

/// Ошибка диска с путём.
#[must_use]
pub fn disk_error(path: &Path, error: &std::io::Error) -> String {
    let what = match error.kind() {
        std::io::ErrorKind::PermissionDenied => "нет прав на запись".to_owned(),
        std::io::ErrorKind::StorageFull => "на диске нет места".to_owned(),
        _ => error.to_string(),
    };
    format!("{}: {what}", path.display())
}
