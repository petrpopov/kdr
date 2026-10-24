//! Заливка текстур в видеопамять ВО ВРЕМЯ загрузки уровня: фоновый поток берёт декодированные текстуры, пока главный поток читает остальную карту, и кладёт их в кеш ([`super::cache`]). К первому кадру уровня пул уже на видеокарте, и [`GpuLevel::create`] находит текстуры в кеше вместо заливки.
//!
//! Включается только там, где у экрана загрузки есть живая видеокарта ([`skin_ui::scene::Presenter::gpu`]); без неё (тесты, примеры) предзаливки нет, и всё идёт как раньше, на первом кадре. Картинку это не меняет: заливается тот же массив тем же кодом ([`upload_texture`]); не угаданное заранее (`nomipmap`, текстуры без `Arc`) заливается на первом кадре, как и раньше.

use super::*;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread::JoinHandle;

/// Что залить: текстура, подпись для диагностики и вариант (`single` — один уровень, для тел; иначе с mip-цепочкой, для пула уровня).
struct Job {
    texture: Arc<DecodedTexture>,
    key: String,
    single: bool,
}

fn sink() -> &'static Mutex<Option<Sender<Job>>> {
    static SINK: OnceLock<Mutex<Option<Sender<Job>>>> = OnceLock::new();
    SINK.get_or_init(|| Mutex::new(None))
}

/// Фоновая предзаливка на время одной загрузки уровня. Завершается (с ожиданием остатка очереди) на [`Self::finish`] или при выходе из области видимости.
pub struct EarlyUploader {
    thread: Option<JoinHandle<()>>,
}

impl EarlyUploader {
    /// Запускает поток заливки на устройстве `gpu`; до `finish` текстуры из [`offer`] идут в очередь.
    #[must_use]
    pub fn begin(gpu: skin_ui::scene::GpuHandle) -> Self {
        // Кеш работает только для зарегистрированного устройства хозяина.
        cache::register(&gpu.device);
        // Прогрев конвейеров идёт рядом с чтением карты; поток отпущен (результат — в кеше устройства), ждать его незачем.
        let warm_device = Arc::clone(&gpu.device);
        let _ = std::thread::Builder::new()
            .name("gpu-pipeline-warm".to_owned())
            .spawn(move || super::warm::warm_level_pipelines(&warm_device));
        let (sender, receiver) = channel::<Job>();
        *sink()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(sender);
        let thread = std::thread::Builder::new()
            .name("gpu-early-upload".to_owned())
            .spawn(move || {
                let limits = gpu.device.limits();
                for job in receiver {
                    let no_mipmap = job.single;
                    if cache::find(&gpu.device, &job.texture, !job.single).is_some() {
                        continue;
                    }
                    // Ошибка заливки не теряется: первый кадр повторит её и вернёт как обычно.
                    let _ = cache::texture(&gpu.device, &job.texture, no_mipmap, || {
                        upload_texture(
                            &gpu.device,
                            &gpu.queue,
                            &job.key,
                            &job.texture,
                            no_mipmap,
                            &limits,
                        )
                    });
                }
            })
            .ok();
        Self { thread }
    }

    /// Закрывает очередь и ждёт, пока поток зальёт всё принятое.
    pub fn finish(mut self) {
        self.stop();
    }

    fn stop(&mut self) {
        *sink()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for EarlyUploader {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Предлагает фоновой заливке текстуры (`single` — одноуровневые, для тел). Без запущенной предзаливки ничего не делает.
pub(in crate::level) fn offer<'a>(
    textures: impl IntoIterator<Item = (&'a str, &'a Arc<DecodedTexture>)>,
    single: bool,
) {
    let guard = sink()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(sender) = guard.as_ref() else {
        return;
    };
    for (key, texture) in textures {
        let _ = sender.send(Job {
            texture: Arc::clone(texture),
            key: key.to_owned(),
            single,
        });
    }
}
