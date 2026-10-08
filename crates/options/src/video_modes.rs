//! Platform-free video-mode value type and dedupe/sort. Ported from the
//! former C++ reconstruction (`video_modes.{hpp,cpp}`, removed). Enumerating the actual OS/adapter modes is
//! a platform concern and stays out of this crate (the original kept it in its Win32 layer
//! for the same reason).
use std::collections::BTreeSet;

/// Режим дисплея от ОС: простые данные без платформенных типов. `Ord` по порядку полей (ширина,
/// высота, bpp, частота) — ровно компаратор `video_modes.cpp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct VideoMode {
    /// Pixel width.
    pub w: i32,
    /// Pixel height.
    pub h: i32,
    /// Bit depth.
    pub bpp: i32,
    /// Refresh rate, Hz.
    pub freq: i32,
}

/// Sort by `(w, h, bpp, freq)` ascending and remove exact duplicates, in place.
pub fn dedupe_sort_modes(modes: &mut Vec<VideoMode>) {
    // A BTreeSet both sorts and dedupes in one pass; collecting back to Vec preserves the
    // (w,h,bpp,freq) order `Ord` defines, same as `std::sort` + `std::unique` on the sorted run.
    let deduped: BTreeSet<VideoMode> = modes.iter().copied().collect();
    modes.clear();
    modes.extend(deduped);
}

/// Типовые размеры окна для списка в `Options` (ширина, высота): 4:3 (родной вид игры), 16:10, 16:9, 21:9 и 32:9; от холста меню 800×600 до 8K.
pub const WINDOW_PRESETS: &[(u32, u32)] = &[
    (800, 600),
    (1024, 768),
    (1280, 720),
    (1280, 960),
    (1366, 768),
    (1440, 900),
    (1600, 900),
    (1600, 1200),
    (1680, 1050),
    (1920, 1080),
    (1920, 1200),
    (2560, 1080),
    (2560, 1440),
    (2560, 1600),
    (3440, 1440),
    (3840, 1600),
    (3840, 2160),
    (5120, 1440),
    (5120, 2880),
    (7680, 4320),
];

/// Размеры окна, из которых игрок выбирает в `Options` (по возрастанию площади): типовые [`WINDOW_PRESETS`], что помещаются в `monitor` (логические точки; `None` — монитор неизвестен, берутся все до 4K), плюс размер самого монитора и `current` (чтобы нынешняя настройка всегда была в списке).
#[must_use]
pub fn window_size_choices(monitor: Option<(u32, u32)>, current: (u32, u32)) -> Vec<(u32, u32)> {
    let fits = |size: &(u32, u32)| match monitor {
        Some((width, height)) => size.0 <= width && size.1 <= height,
        None => size.0 <= 3840 && size.1 <= 2160,
    };
    let mut sizes: Vec<(u32, u32)> = WINDOW_PRESETS.iter().copied().filter(fits).collect();
    sizes.extend(monitor);
    sizes.push(current);
    sizes.sort_by_key(|&(width, height)| (u64::from(width) * u64::from(height), width));
    sizes.dedup();
    sizes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_choices_fit_the_monitor_and_always_keep_the_current_size() {
        let on_2k = window_size_choices(Some((2560, 1440)), (1600, 1200));
        assert!(on_2k.contains(&(1920, 1080)) && on_2k.contains(&(2560, 1440)));
        assert!(
            !on_2k.contains(&(3840, 2160)),
            "4K на мониторе 2K не предлагается"
        );
        assert!(on_2k.contains(&(1600, 1200)));
        // Нестандартный монитор и нестандартный текущий размер попадают в список; повторов нет.
        let odd = window_size_choices(Some((1366, 768)), (1000, 700));
        assert!(odd.contains(&(1366, 768)) && odd.contains(&(1000, 700)));
        let mut unique = odd.clone();
        unique.dedup();
        assert_eq!(odd, unique);
        let areas: Vec<u64> = odd
            .iter()
            .map(|s| u64::from(s.0) * u64::from(s.1))
            .collect();
        assert!(areas.windows(2).all(|pair| pair[0] <= pair[1]));
        // Монитор неизвестен: до 4K.
        let unknown = window_size_choices(None, (1600, 1200));
        assert!(unknown.contains(&(3840, 2160)) && !unknown.contains(&(5120, 1440)));
    }

    use super::*;

    #[test]
    fn sorts_by_width_then_height_then_bpp_then_freq() {
        let mut modes = vec![
            VideoMode {
                w: 800,
                h: 600,
                bpp: 32,
                freq: 60,
            },
            VideoMode {
                w: 640,
                h: 480,
                bpp: 16,
                freq: 60,
            },
            VideoMode {
                w: 800,
                h: 600,
                bpp: 16,
                freq: 75,
            },
        ];
        dedupe_sort_modes(&mut modes);
        assert_eq!(
            modes,
            vec![
                VideoMode {
                    w: 640,
                    h: 480,
                    bpp: 16,
                    freq: 60
                },
                VideoMode {
                    w: 800,
                    h: 600,
                    bpp: 16,
                    freq: 75
                },
                VideoMode {
                    w: 800,
                    h: 600,
                    bpp: 32,
                    freq: 60
                },
            ]
        );
    }

    #[test]
    fn removes_exact_duplicates() {
        let mut modes = vec![
            VideoMode {
                w: 1024,
                h: 768,
                bpp: 32,
                freq: 60,
            },
            VideoMode {
                w: 1024,
                h: 768,
                bpp: 32,
                freq: 60,
            },
        ];
        dedupe_sort_modes(&mut modes);
        assert_eq!(modes.len(), 1);
    }
}
