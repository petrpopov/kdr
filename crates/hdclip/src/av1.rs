//! Декодер AV1 поверх `rav1d` (порт dav1d на Rust): безопасная оболочка над его C-интерфейсом.
//!
//! Кадры идут «один пакет — один кадр» (`max_frame_delay = 1`: без задержки на кадровые потоки,
//! параллелится внутри кадра по плиткам и строкам). Только 8 бит 4:2:0.
#![allow(unsafe_code)]

use crate::color::{yuv420_to_argb, Coeffs};
use crate::Error;
use rav1d::include::dav1d::data::Dav1dData;
use rav1d::include::dav1d::dav1d::{Dav1dContext, Dav1dSettings};
use rav1d::include::dav1d::picture::Dav1dPicture;
use rav1d::src::lib::{
    dav1d_close, dav1d_data_create, dav1d_data_unref, dav1d_default_settings, dav1d_flush,
    dav1d_get_picture, dav1d_open, dav1d_picture_unref, dav1d_send_data,
};
use std::mem::MaybeUninit;
use std::ptr::NonNull;

/// Размер кадра и матрица, как их записал кодировщик.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameInfo {
    pub width: u32,
    pub height: u32,
}

/// Декодер AV1.
pub struct Decoder {
    ctx: Option<Dav1dContext>,
}

// SAFETY: контекст rav1d не привязан к потоку (внутри `Arc` с замками); интерфейс требует лишь,
// чтобы им пользовался один поток за раз, а `Decoder` отдаёт его только по `&mut self`.
unsafe impl Send for Decoder {}

fn eagain() -> i32 {
    -libc::EAGAIN
}

impl Decoder {
    /// `threads` — потоки декодера (0 — по числу ядер).
    pub fn new(threads: u32, frame_delay: u32) -> Result<Self, Error> {
        let mut settings = MaybeUninit::<Dav1dSettings>::uninit();
        // SAFETY: указатель на память под `Dav1dSettings`, функция её целиком заполняет.
        let settings = unsafe {
            dav1d_default_settings(NonNull::new_unchecked(settings.as_mut_ptr()));
            settings.assume_init_mut()
        };
        settings.n_threads = i32::try_from(threads).unwrap_or(0);
        settings.max_frame_delay = i32::try_from(frame_delay).unwrap_or(1);
        settings.apply_grain = 1;
        let mut ctx: Option<Dav1dContext> = None;
        // SAFETY: оба указателя годны для записи/чтения; `ctx` получает контекст при успехе.
        let rc = unsafe {
            dav1d_open(
                Some(NonNull::from(&mut ctx)),
                Some(NonNull::from(&mut *settings)),
            )
        };
        if rc.0 != 0 || ctx.is_none() {
            return Err(Error::Av1(format!("dav1d_open: {}", rc.0)));
        }
        Ok(Self { ctx })
    }

    /// Сбросить внутреннее состояние (перемотка в начало).
    pub fn flush(&mut self) {
        if let Some(ctx) = self.ctx {
            // SAFETY: контекст из `dav1d_open`, ещё не закрыт.
            unsafe { dav1d_flush(ctx) };
        }
    }

    /// Подать пакет (OBU одной временной единицы). Если кадр вышел, он переведён в слова `0xAARRGGBB` в `out`, возвращается его размер.
    pub fn decode_argb(
        &mut self,
        packet: &[u8],
        out: &mut Vec<u32>,
    ) -> Result<Option<FrameInfo>, Error> {
        if packet.is_empty() {
            return Ok(None);
        }
        let ctx = self.ctx.as_ref().ok_or(Error::Av1("закрыт".into()))?;
        let mut data = Dav1dData::default();
        // SAFETY: `data` пуст; функция выделяет буфер `packet.len()` байт и пишет его в `data`.
        let buf = unsafe { dav1d_data_create(Some(NonNull::from(&mut data)), packet.len()) };
        let Some(buf) = NonNull::new(buf) else {
            return Err(Error::Av1("нет памяти под пакет".into()));
        };
        // SAFETY: буфер выделен ровно под `packet.len()` байт и ни с кем не разделяется.
        unsafe { std::ptr::copy_nonoverlapping(packet.as_ptr(), buf.as_ptr(), packet.len()) };
        let mut got = None;
        let mut result = Ok(());
        while data.sz > 0 {
            // SAFETY: контекст жив, `data` — пакет, созданный выше.
            let rc = unsafe { dav1d_send_data(Some(*ctx), Some(NonNull::from(&mut data))) };
            if rc.0 < 0 && rc.0 != eagain() {
                result = Err(Error::Av1(format!("dav1d_send_data: {}", rc.0)));
                break;
            }
            match Self::take_picture(ctx, out) {
                Ok(Some(info)) => got = Some(info),
                Ok(None) => {}
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
        }
        // SAFETY: `data` — пакет из `dav1d_data_create`; повторный вызов на пустом безопасен.
        unsafe { dav1d_data_unref(Some(NonNull::from(&mut data))) };
        result?;
        if got.is_none() {
            got = Self::take_picture(ctx, out)?;
        }
        Ok(got)
    }

    /// Забрать кадр, застрявший в кадровых потоках после последнего пакета (`frame_delay` больше 1); `None` — больше нет.
    pub fn drain_argb(&mut self, out: &mut Vec<u32>) -> Result<Option<FrameInfo>, Error> {
        let ctx = self.ctx.as_ref().ok_or(Error::Av1("закрыт".into()))?;
        Self::take_picture(ctx, out)
    }

    fn take_picture(ctx: &Dav1dContext, out: &mut Vec<u32>) -> Result<Option<FrameInfo>, Error> {
        let mut pic = MaybeUninit::<Dav1dPicture>::uninit();
        // SAFETY: контекст жив; при успехе `pic` заполнен целиком, при ошибке не читается.
        let rc = unsafe {
            dav1d_get_picture(Some(*ctx), Some(NonNull::new_unchecked(pic.as_mut_ptr())))
        };
        if rc.0 == eagain() {
            return Ok(None);
        }
        if rc.0 < 0 {
            return Err(Error::Av1(format!("dav1d_get_picture: {}", rc.0)));
        }
        // SAFETY: `rc == 0` — картинка получена и принадлежит нам до `dav1d_picture_unref`.
        let mut pic = unsafe { pic.assume_init() };
        let info = Self::convert(&pic, out);
        // SAFETY: картинка получена выше и ещё не освобождена.
        unsafe { dav1d_picture_unref(Some(NonNull::from(&mut pic))) };
        info.map(Some)
    }

    fn convert(pic: &Dav1dPicture, out: &mut Vec<u32>) -> Result<FrameInfo, Error> {
        let (w, h) = (pic.p.w as usize, pic.p.h as usize);
        if pic.p.bpc != 8 {
            return Err(Error::Av1(format!("{} бит на канал, нужно 8", pic.p.bpc)));
        }
        // I420 — 1 (I400 = 0, I422 = 2, I444 = 3).
        if pic.p.layout != 1 {
            return Err(Error::Av1("нужен формат 4:2:0".into()));
        }
        let (Some(yp), Some(up), Some(vp)) = (pic.data[0], pic.data[1], pic.data[2]) else {
            return Err(Error::Av1("у кадра нет плоскостей".into()));
        };
        let (ys, cs) = (pic.stride[0], pic.stride[1]);
        if ys <= 0 || cs <= 0 || (ys as usize) < w || (cs as usize) < w.div_ceil(2) {
            return Err(Error::Av1("шаг строки не годится".into()));
        }
        let (ys, cs) = (ys as usize, cs as usize);
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        // SAFETY: плоскости rav1d занимают не меньше `stride * (rows - 1) + width` байт каждая
        // и живут до `dav1d_picture_unref`, который вызывается уже после перевода.
        let (y, u, v) = unsafe {
            (
                std::slice::from_raw_parts(yp.as_ptr().cast::<u8>(), ys * (h - 1) + w),
                std::slice::from_raw_parts(up.as_ptr().cast::<u8>(), cs * (ch - 1) + cw),
                std::slice::from_raw_parts(vp.as_ptr().cast::<u8>(), cs * (ch - 1) + cw),
            )
        };
        let (matrix, full) = match pic.seq_hdr {
            // SAFETY: заголовок последовательности жив, пока жива картинка.
            Some(hdr) => unsafe {
                let hdr = hdr.as_ref();
                (hdr.mtrx, hdr.color_range != 0)
            },
            None => (2, false),
        };
        // Своим пулом потоков: общий пул `rayon` нужен кадру сцены.
        crate::pixel_pool().install(|| {
            yuv420_to_argb(
                w,
                h,
                (y, ys),
                (u, cs),
                (v, cs),
                Coeffs::from_sequence(matrix, full),
                out,
            );
        });
        Ok(FrameInfo {
            width: w as u32,
            height: h as u32,
        })
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        if let Some(ctx) = self.ctx.take() {
            let mut slot = Some(ctx);
            // SAFETY: контекст из `dav1d_open`; закрытие забирает его из `slot`.
            unsafe { dav1d_close(Some(NonNull::from(&mut slot))) };
        }
    }
}
