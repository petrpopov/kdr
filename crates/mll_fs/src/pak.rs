//! `zip_sub_fs` read path: open a `.pak`, and read entries (decrypt + inflate + CRC verify).
use crate::crc32::crc32;
use crate::error::{FsError, FsResult};
use crate::inflate::inflate_raw;
use crate::zip_archive::{parse_central_directory, parse_central_directory_slice, ZipEntry};
use crate::zipcrypto::ZipCrypto;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};

const LOCAL_SIG: u32 = 0x0403_4b50;
const EOCD_SIG: u32 = 0x0605_4b50;
const ENC_HEADER: usize = 12;

/// Чтение `buf.len()` байтов с позиции `offset`, не двигая общий указатель файла.
fn read_exact_at(file: &std::fs::File, buf: &mut [u8], offset: u64) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        file.read_exact_at(buf, offset)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileExt;
        let mut done = 0;
        while done < buf.len() {
            let n = file.seek_read(&mut buf[done..], offset + done as u64)?;
            if n == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            done += n;
        }
        Ok(())
    }
}

fn rd16(b: &[u8], p: usize) -> u16 {
    u16::from_le_bytes([b[p], b[p + 1]])
}
fn rd32(b: &[u8], p: usize) -> u32 {
    u32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]])
}

/// Where a `PakReader`'s bytes live. The oracle path keeps the whole image in memory (the
/// direct-call harness feeds buffers); a mounted game VFS cannot — the shipped set is ~2.1 GiB
/// of paks — so [`PakReader::open_lazy`] keeps the file open and reads entry data with seeks.
/// Both backings produce byte-identical entry reads (the CRC-32 check re-verifies every read).
enum Backing {
    Image(Vec<u8>),
    File { file: std::fs::File, len: u64 },
}

pub struct PakReader {
    backing: Backing,
    /// Ключи шифра после ввода пароля ([`ZipCrypto::keys`]); пароль как строка не хранится.
    keys: [u32; 3],
    source: String, // pak path (for disk_path()); "" for in-memory
    entries: Vec<ZipEntry>,
    index: HashMap<String, usize>, // exact stored name -> idx (for byte-exact reads)
    ci_index: HashMap<String, usize>, // lowercased name -> idx (for fs_path-keyed lookups)
}

impl PakReader {
    /// Parse the central directory of an in-memory archive.
    pub fn new(image: Vec<u8>, password: impl Into<String>) -> FsResult<Self> {
        let entries = parse_central_directory(&image)?;
        let index = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.name.clone(), i))
            .collect();
        // Entry names are stored mixed-case but fs_path lowercases, so keep a
        // lowercased index for path-keyed queries (the original's lookup is case-insensitive).
        let ci_index = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.name.to_ascii_lowercase(), i))
            .collect();
        Ok(PakReader {
            backing: Backing::Image(image),
            keys: ZipCrypto::new(password.into().as_bytes()).keys(),
            source: String::new(),
            entries,
            index,
            ci_index,
        })
    }

    /// Load a `.pak` from disk.
    pub fn open_file(path: &str, password: &str) -> FsResult<Self> {
        let image = std::fs::read(path).map_err(|e| pak_io("read", path, e))?;
        let mut pak = Self::new(image, password)?;
        pak.source = path.to_string();
        Ok(pak)
    }

    /// Load a `.pak` from disk WITHOUT slurping it: reads only the tail that holds the
    /// end-of-central-directory record and the central directory, then serves entry data from
    /// the kept-open file handle. Entry bytes are identical to [`Self::open_file`]; only the
    /// storage differs (the mounted game VFS cannot hold every pak image in memory).
    pub fn open_lazy(path: &str, password: &str) -> FsResult<Self> {
        let mut file = std::fs::File::open(path).map_err(|e| pak_io("open", path, e))?;
        let len = file.metadata().map_err(|e| pak_io("stat", path, e))?.len();
        if len < 22 {
            return Err(FsError::PakTooSmall {
                path: path.to_string(),
            });
        }
        // EOCD lives in the last 22 + 65535 bytes at most (fixed record + comment). Read the
        // whole legal window once; the shipped paks carry no comment at all.
        let window = (len as usize).min(22 + 65_535);
        file.seek(SeekFrom::End(-(window as i64)))
            .map_err(|e| pak_io("seek", path, e))?;
        let mut tail = vec![0u8; window];
        file.read_exact(&mut tail)
            .map_err(|e| pak_io("read tail of", path, e))?;
        // Same backwards EOCD scan + comment-length disambiguation as the in-memory parse
        // (the recorded comment must reach exactly the end of the file).
        let eocd = tail
            .windows(4)
            .rposition(|w| w == EOCD_SIG.to_le_bytes())
            .filter(|&pos| {
                pos + 22 <= window && pos + 22 + rd16(&tail, pos + 20) as usize == window
            })
            .ok_or_else(|| FsError::PakNoEocd {
                path: path.to_string(),
            })?;
        let total = rd16(&tail, eocd + 10) as usize;
        let cd_size = rd32(&tail, eocd + 12) as usize;
        let cd_off = rd32(&tail, eocd + 16) as usize;
        if cd_off + cd_size > len as usize {
            return Err(FsError::PakCentralOutOfBounds {
                path: path.to_string(),
            });
        }
        file.seek(SeekFrom::Start(cd_off as u64))
            .map_err(|e| pak_io("seek", path, e))?;
        let mut cd = vec![0u8; cd_size];
        file.read_exact(&mut cd)
            .map_err(|e| pak_io("read central directory of", path, e))?;
        let entries = parse_central_directory_slice(&cd, 0, cd_size, total).map_err(|e| {
            FsError::PakCentral {
                path: path.to_string(),
                source: Box::new(e),
            }
        })?;
        let index = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.name.clone(), i))
            .collect();
        let ci_index = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.name.to_ascii_lowercase(), i))
            .collect();
        Ok(PakReader {
            backing: Backing::File { file, len },
            keys: ZipCrypto::new(password.as_bytes()).keys(),
            source: path.to_string(),
            entries,
            index,
            ci_index,
        })
    }

    /// [`Self::open_file`] без пароля, ключ подбирается как в [`Self::open_lazy_known`].
    pub fn open_file_known(path: &str) -> FsResult<Self> {
        let mut pak = Self::open_file(path, "")?;
        pak.detect_keys(crate::pak_keys::KNOWN_KEYS)?;
        Ok(pak)
    }

    /// [`Self::open_lazy`] без пароля: ключ шифра подбирается из [`crate::pak_keys::KNOWN_KEYS`]
    /// ([`Self::detect_keys`]). Так подключает паки игра — у каждой версии свой пароль, и паки
    /// разных версий (ремастер, `polmis`, моды) могут лежать рядом.
    pub fn open_lazy_known(path: &str) -> FsResult<Self> {
        let mut pak = Self::open_lazy(path, "")?;
        pak.detect_keys(crate::pak_keys::KNOWN_KEYS)?;
        Ok(pak)
    }

    /// Подбирает ключ шифра: самая маленькая зашифрованная запись читается целиком с каждым
    /// кандидатом по очереди, подходит тот, с которым сошлись и проверочный байт заголовка, и
    /// CRC-32 записи (один байт ошибается в 1 случае из 256, CRC — нет). Возвращает метку
    /// подошедшего ключа; `None` — в паке нет зашифрованных записей, ключ не нужен.
    pub fn detect_keys(
        &mut self,
        candidates: &[(&'static str, [u32; 3])],
    ) -> FsResult<Option<&'static str>> {
        let Some(probe) = self
            .entries
            .iter()
            .filter(|e| !e.is_dir() && e.encrypted())
            .min_by_key(|e| e.comp_size)
            .map(|e| e.name.clone())
        else {
            return Ok(None);
        };
        for &(label, keys) in candidates {
            self.keys = keys;
            if self.read(&probe).is_ok() {
                return Ok(Some(label));
            }
        }
        Err(FsError::PakUnknownKey {
            path: self.source.clone(),
        })
    }

    /// Bytes `[offset, offset+len)` of the archive image, from whichever backing holds it.
    fn bytes_at(&self, offset: usize, len: usize) -> FsResult<Vec<u8>> {
        match &self.backing {
            Backing::Image(image) => {
                let end = offset.checked_add(len).ok_or(FsError::PakOffsetOverflow)?;
                if end > image.len() {
                    return Err(FsError::PakBytesOutOfBounds);
                }
                Ok(image[offset..end].to_vec())
            }
            Backing::File { file, len: flen } => {
                let end = offset.checked_add(len).ok_or(FsError::PakOffsetOverflow)?;
                if end > *flen as usize {
                    return Err(FsError::PakBytesOutOfBounds);
                }
                // Позиционное чтение без замка: потоки читают разные записи одного пака одновременно (на медленном внешнем диске это очередь запросов глубже одного); расшифровка и распаковка и так идут вне любого замка.
                let mut out = vec![0u8; len];
                read_exact_at(file, &mut out, offset as u64).map_err(FsError::PakReadFailed)?;
                Ok(out)
            }
        }
    }

    pub fn entries(&self) -> &[ZipEntry] {
        &self.entries
    }

    fn find(&self, name: &str) -> Option<&ZipEntry> {
        self.index.get(name).map(|&i| &self.entries[i])
    }

    pub fn file_exists(&self, name: &str) -> bool {
        self.find(name).is_some_and(|e| !e.is_dir())
    }

    pub fn file_size(&self, name: &str) -> Option<u32> {
        self.find(name)
            .filter(|e| !e.is_dir())
            .map(|e| e.uncomp_size)
    }

    /// Read one entry: decrypt (if encrypted) + inflate (if method 8) + CRC-32 verify.
    pub fn read(&self, name: &str) -> FsResult<Vec<u8>> {
        let e = self.find(name).ok_or_else(|| FsError::PakNotFound {
            name: name.to_string(),
        })?;
        if e.is_dir() {
            return Err(FsError::PakIsDirectory {
                name: name.to_string(),
            });
        }
        let lh = e.local_header_offset as usize;
        if lh + 30 > self.len() {
            return Err(FsError::PakLocalHeaderOutOfBounds);
        }
        let header = self.bytes_at(lh, 30)?;
        if rd32(&header, 0) != LOCAL_SIG {
            return Err(FsError::PakBadLocalSignature {
                name: name.to_string(),
            });
        }
        let l_name = rd16(&header, 26) as usize;
        let l_extra = rd16(&header, 28) as usize;
        let data_off = lh + 30 + l_name + l_extra;
        let data_len = e.comp_size as usize;
        if data_off + data_len > self.len() {
            return Err(FsError::PakDataOutOfBounds {
                name: name.to_string(),
            });
        }
        let mut src = self.bytes_at(data_off, data_len)?;

        // Decrypt if needed: the first 12 bytes are the encryption header; its last byte
        // must equal the password-check byte. Расшифровка идёт прямо в `src` (без второго буфера).
        let body_start = if e.encrypted() {
            if data_len < ENC_HEADER {
                return Err(FsError::PakEncryptedTooShort {
                    name: name.to_string(),
                });
            }
            let mut zc = ZipCrypto::from_keys(self.keys);
            let (head, body) = src.split_at_mut(ENC_HEADER);
            zc.decrypt_in_place(head);
            let check = if e.has_data_descriptor() {
                (e.dos_time >> 8) as u8
            } else {
                (e.crc32 >> 24) as u8
            };
            if head[ENC_HEADER - 1] != check {
                return Err(FsError::PakWrongPassword {
                    name: name.to_string(),
                });
            }
            zc.decrypt_in_place(body);
            ENC_HEADER
        } else {
            0
        };

        let out = match e.method {
            0 => {
                src.drain(..body_start);
                src
            }
            8 => inflate_raw(&src[body_start..], e.uncomp_size as usize)?,
            method => {
                return Err(FsError::PakUnknownMethod {
                    method,
                    name: name.to_string(),
                })
            }
        };
        if out.len() != e.uncomp_size as usize {
            return Err(FsError::PakSizeMismatch {
                name: name.to_string(),
            });
        }
        if crc32(&out) != e.crc32 {
            return Err(FsError::PakCrcMismatch {
                name: name.to_string(),
            });
        }
        Ok(out)
    }

    fn len(&self) -> usize {
        match &self.backing {
            Backing::Image(image) => image.len(),
            Backing::File { len, .. } => *len as usize,
        }
    }

    // fs_path-keyed (case-insensitive) lookup of a stored entry index.
    fn find_ci(&self, path: &crate::fs_path::FsPath) -> Option<&ZipEntry> {
        self.ci_index.get(&path.to_str()).map(|&i| &self.entries[i])
    }

    /// A stored FILE entry named exactly by this (normalized) path, if any.
    fn file_entry(&self, path: &crate::fs_path::FsPath) -> Option<&ZipEntry> {
        self.find_ci(path).filter(|e| !e.is_dir())
    }

    /// A stored DIRECTORY entry for this path. The original stores directories with a trailing
    /// '/' ("Scripts/") and looks them up by exact (case-insensitive) name — no prefix guessing
    /// — so `path` names a directory iff `path + "/"` is a stored dir entry. The archive root
    /// (empty path) is not itself an entry. Confirmed against the original DLL (direct-call oracle:
    /// `zip` goldens — "Scripts"→dir, "Scr"/"scripts/camera"→neither).
    fn dir_entry(&self, path: &crate::fs_path::FsPath) -> Option<&ZipEntry> {
        if path.is_empty() {
            return None;
        }
        let key = format!("{}/", path.to_str());
        self.ci_index
            .get(&key)
            .map(|&i| &self.entries[i])
            .filter(|e| e.is_dir())
    }
}

/// Convert a DOS date/time pair to a unix timestamp (seconds). Howard Hinnant's civil-days
/// algorithm; used so `SubFs::date` has the same (unix) meaning as the disk fs.
fn dos_to_unix(date: u16, time: u16) -> i64 {
    let day = (date & 0x1f) as i64;
    let month = ((date >> 5) & 0xf) as i64;
    let year = ((date >> 9) & 0x7f) as i64 + 1980;
    let sec = ((time & 0x1f) as i64) * 2;
    let min = ((time >> 5) & 0x3f) as i64;
    let hour = ((time >> 11) & 0x1f) as i64;
    let y = if month <= 2 { year - 1 } else { year };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    days * 86400 + hour * 3600 + min * 60 + sec
}

/// `zip_sub_fs` is a READ-ONLY mount: reads work; any write/delete/make_dir throws the
/// original's `fs_zip_restrictions` error. Iteration is central-directory order.
impl crate::sub_fs::SubFs for PakReader {
    /// A path "exists" if it names a stored file OR a stored directory (the original's
    /// `file_exists` returns true for directories too — confirmed by the direct-call oracle).
    fn file_exists(&self, path: &crate::fs_path::FsPath) -> bool {
        self.file_entry(path).is_some() || self.dir_entry(path).is_some()
    }
    /// Size of the named file; directories and missing paths report 0 (the original returns 0
    /// for a directory).
    fn file_size(&self, path: &crate::fs_path::FsPath) -> Option<u64> {
        self.file_entry(path).map(|e| e.uncomp_size as u64)
    }
    fn is_dir(&self, path: &crate::fs_path::FsPath) -> bool {
        self.dir_entry(path).is_some()
    }
    fn is_readonly(&self, _path: &crate::fs_path::FsPath) -> bool {
        true
    }
    /// Modification time (unix seconds, UTC) of the file or directory entry; 0 if absent.
    ///
    /// The original reads the entry's DOS date/time as *local* time (host-timezone-dependent); the
    /// port deliberately uses UTC to stay deterministic.
    fn date(&self, path: &crate::fs_path::FsPath) -> i64 {
        self.file_entry(path)
            .or_else(|| self.dir_entry(path))
            .map_or(0, |e| dos_to_unix(e.dos_date, e.dos_time))
    }
    fn read(&self, path: &crate::fs_path::FsPath) -> FsResult<Vec<u8>> {
        let name = self
            .file_entry(path)
            .ok_or_else(|| FsError::PakNotFound {
                name: path.to_str(),
            })?
            .name
            .clone();
        self.read(&name)
    }
    fn write(
        &self,
        _path: &crate::fs_path::FsPath,
        _append: bool,
    ) -> FsResult<Box<dyn std::io::Write>> {
        Err(FsError::ArchiveWrite)
    }
    fn make_dir(&self, _path: &crate::fs_path::FsPath) -> FsResult<()> {
        Err(FsError::ArchiveMakeDir)
    }
    fn delete_file(&self, _path: &crate::fs_path::FsPath) -> FsResult<()> {
        Err(FsError::ArchiveDelete)
    }
    fn list(&self, dir: &crate::fs_path::FsPath) -> Vec<String> {
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{}/", dir.to_str())
        };
        let mut out = Vec::new();
        for e in &self.entries {
            let lname = e.name.to_ascii_lowercase();
            if !lname.starts_with(&prefix) {
                continue;
            }
            let rem_orig = &e.name[prefix.len()..];
            let rem = rem_orig.strip_suffix('/').unwrap_or(rem_orig);
            if !rem.is_empty() && !rem.contains('/') {
                out.push(rem.to_string()); // immediate child, central-directory order
            }
        }
        out
    }
    fn disk_path(&self) -> String {
        self.source.clone()
    }
    fn system_readonly(&self) -> bool {
        true
    }
}

/// Ошибка ввода-вывода при работе с pak-файлом `path`.
fn pak_io(action: &'static str, path: &str, source: std::io::Error) -> FsError {
    FsError::PakIo {
        action,
        path: path.to_string(),
        source,
    }
}
