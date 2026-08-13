//! Platform-free video-mode value type and dedupe/sort. Ported from
//! `Options/faithful/src/core/video_modes.{hpp,cpp}`. Enumerating the actual OS/adapter modes is
//! a platform concern and stays out of this crate (the C++ split kept it in `win32/video_enum.*`
//! for the same reason).
use std::collections::BTreeSet;

/// A display mode enumerated from the OS. Plain data, no platform types.
///
/// `Ord` follows field declaration order (width, then height, then bpp, then refresh rate),
/// which is exactly the comparator `video_modes.cpp` hand-wrote — deriving it here keeps that
/// guarantee enforced by the type system instead of by a separately maintained closure.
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

#[cfg(test)]
mod tests {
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
