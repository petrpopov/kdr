//! HD-картинки интерфейса: опция, множитель и ОДНА проверка «можно ли брать HD-файл вместо оригинала». Общая для меню (CPU-холст, [`crate::shell`]) и уровня (GPU-квады, [`crate::level::assets`]): правило «опись + сумма оригинала + ровно в [`HD_SCALE`] раз больше» живёт здесь и нигде не повторяется.

use super::vfs::{Assets, HD_MANIFEST_NAME};

/// Во сколько раз HD-картинка больше оригинала (решение владельца: AI-увеличение в 4 раза).
pub const HD_SCALE: u32 = 4;

/// Включена ли опция HD-картинок ([`crate::core::config::HD_ART_KEY`]).
pub fn hd_art_enabled() -> bool {
    if let Some(forced) = HD_ART_FORCED.with(std::cell::Cell::get) {
        return forced;
    }
    crate::core::config::registry_flag(crate::core::config::HD_ART_KEY)
}

thread_local! {
    static HD_ART_FORCED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Только для тестов: на время жизни стража опция HD-картинок в ЭТОМ потоке принудительно `enabled` (тесты по настоящим данным не должны зависеть от того, лежит ли у машины `kdrport_hd/`).
#[doc(hidden)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn force_hd_art(enabled: bool) -> impl Drop {
    struct Restore(Option<bool>);
    impl Drop for Restore {
        fn drop(&mut self) {
            HD_ART_FORCED.with(|cell| cell.set(self.0));
        }
    }
    Restore(HD_ART_FORCED.with(|cell| cell.replace(Some(enabled))))
}

/// Сделан ли HD-файл `hd_path` из оригинала `logical` с суммой `original_crc`: в описи ([`HD_MANIFEST_NAME`]) должна стоять именно эта сумма. Нет записи или другая сумма — `false` и строка в журнал. Общая проверка и для картинок ([`load_checked`]), и для роликов ([`crate::data::clip`]).
#[must_use]
pub fn source_matches(
    assets: &Assets,
    logical: &str,
    hd_path: &std::path::Path,
    original_crc: u32,
) -> bool {
    if assets.hd_source_crc(logical) == Some(original_crc) {
        return true;
    }
    eprintln!(
        "kdrport hd: {} сделан не из того оригинала, который открывает игра (нет в описи {} или другая сумма); берётся оригинал",
        hd_path.display(),
        HD_MANIFEST_NAME
    );
    false
}

/// Прочитанный и проверенный HD-файл картинки `logical`: берётся только если он есть в `kdrport_hd/`, в описи ([`HD_MANIFEST_NAME`]) стоит сумма ИМЕННО того оригинала, который открывает игра, и размер ровно в [`HD_SCALE`] раз больше оригинала. Иначе `None` (в журнал — причина, кроме «файла нет»). Холст без множителя: его выставляет вызывающий.
pub fn load_checked(assets: &Assets, logical: &str) -> Option<skin_ui::raster::Canvas> {
    let path = assets.hd_picture(logical)?;
    let original = std::fs::read(assets.asset(logical)).ok()?;
    if !source_matches(assets, logical, &path, crc32fast::hash(&original)) {
        return None;
    }
    let expected = skin_ui::tga::header_size(&original)?;
    let canvas = match std::fs::read(&path)
        .map_err(|error| error.to_string())
        .and_then(|bytes| skin_ui::tga::decode(&bytes).map_err(|error| error.to_string()))
    {
        Ok(canvas) => canvas,
        Err(error) => {
            eprintln!(
                "kdrport hd: {} не читается ({error}); берётся оригинал",
                path.display()
            );
            return None;
        }
    };
    if (canvas.w, canvas.h) != (expected.0 * HD_SCALE, expected.1 * HD_SCALE) {
        eprintln!(
            "kdrport hd: {} {}x{}, ожидалось {}x{} (оригинал {}x{} в {HD_SCALE} раза больше); берётся оригинал",
            path.display(),
            canvas.w,
            canvas.h,
            expected.0 * HD_SCALE,
            expected.1 * HD_SCALE,
            expected.0,
            expected.1,
        );
        return None;
    }
    Some(canvas)
}

/// Размер HD-файла `logical` в текселях по заголовку TGA (читаются 18 байт); `None` — файла нет или он короче заголовка. Без описи и без проверки оригинала: только чтобы решить, грузить ли картинку сразу ([`is_heavy`]).
#[must_use]
pub fn peek_size(assets: &Assets, logical: &str) -> Option<(u32, u32)> {
    use std::io::Read as _;
    let path = assets.hd_picture(logical)?;
    let mut header = [0u8; 18];
    std::fs::File::open(path)
        .ok()?
        .read_exact(&mut header)
        .ok()?;
    skin_ui::tga::header_size(&header)
}

/// С какого числа текселей HD-картинка считается «тяжёлой» (512×512 = 1 МиБ в RGBA8, с mip-цепочкой на треть больше): такие грузятся не при заходе на уровень, а когда экран впервые понадобился.
pub const HEAVY_TEXELS: u64 = 512 * 512;

/// Тяжёлая ли HD-картинка `logical` ([`HEAVY_TEXELS`]): HD-файл есть и его площадь не меньше порога. Картинки без HD-файла (или с выключенной опцией) тяжёлыми не бывают — они грузятся сразу, как раньше.
#[must_use]
pub fn is_heavy(assets: &Assets, logical: &str) -> bool {
    peek_size(assets, logical).is_some_and(|(w, h)| u64::from(w) * u64::from(h) >= HEAVY_TEXELS)
}
