//! Generic scene driver + a codec-agnostic frame source. skin_ui knows nothing about H.264/Bink;
//! a decoder crate (e.g. `video`) implements `FrameSource`.
use crate::raster::Canvas;
use crate::text::TextRenderer;
use std::time::Duration;
use winit::keyboard::KeyCode;

/// A source of decoded RGBA video frames. `next_rgba` returns the current frame's pixels
/// (tightly packed RGBA8, `w*h*4` bytes) after advancing playback by `dt`, or `None` if no new
/// frame is due this tick. `finished()` is true once the clip ends (non-looping sources).
pub trait FrameSource {
    fn next_rgba(&mut self, dt: Duration) -> Option<(&[u8], u32, u32)>;
    fn finished(&self) -> bool;
}

/// A renderer-neutral key state.  It deliberately mirrors winit without exposing a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiElementState {
    Pressed,
    Released,
}

/// Mouse buttons expressed without a platform window handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiMouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
    Other(u16),
}

/// Wheel motion in physical window coordinates. Lines retain their native units; pixels are
/// physical pixels and are never Canvas-scaled for GPU scenes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UiWheelDelta {
    Lines(f32, f32),
    Pixels(f64, f64),
}

/// Input events delivered to a scene. Canvas pointer coordinates are logical pixels; all GPU
/// coordinates, resize values and relative deltas are physical surface pixels.
///
/// ⭐ KDR-147: because of the [`UiEvent::Text`](UiEvent::Text) variant carrying owned text this
/// enum is [`Clone`] but no longer `Copy`; every scene hook already takes its event by value.
#[derive(Clone, Debug, PartialEq)]
pub enum UiEvent {
    MouseMove {
        x: i32,
        y: i32,
    },
    MouseDown,
    MouseUp,
    MouseButton {
        button: UiMouseButton,
        state: UiElementState,
    },
    Key {
        code: KeyCode,
        state: UiElementState,
        repeat: bool,
    },
    /// ⭐ KDR-147: the text a key press PRODUCED, not which key was pressed — what an
    /// edit field wants. Sourced from winit's `KeyEvent::text` (layout-aware, so a Russian
    /// layout types Cyrillic) and from `Ime::Commit` (dead keys, IME); one variant because
    /// a scene should not care which of the two carried the characters. May arrive alongside
    /// a [`UiEvent::Key`] for the same physical press and carries the raw control
    /// characters (`"\r"`, `"\x7f"`, `"\x1b"`) that winit includes for Enter/Backspace/Escape —
    /// their semantics stay with `Key`, so a text consumer filters controls itself.
    Text(String),
    Wheel(UiWheelDelta),
    CursorPosition {
        physical: (f64, f64),
    },
    RelativeMouseMotion {
        delta: (f64, f64),
    },
    Resized {
        physical_size: (u32, u32),
    },
    ScaleFactorChanged {
        scale_factor: f64,
        physical_size: (u32, u32),
    },
    Focused(bool),
    /// ⭐ The CURRENT state of the modifier keys, as the platform knows it — not an edge.
    ///
    /// winit reports this whenever the modifier set changes, including when a window regains the
    /// focus with a modifier already held, so it is the one source that cannot go stale. A scene
    /// that rebuilds "is Shift down" from key press/release edges alone loses the release that
    /// happened while another application had the focus; `kdgame`'s cursor chain reads a HELD-key
    /// array (`byte_70DC88[DIK]`, kept live by DirectInput) and needs the same guarantee.
    Modifiers {
        shift: bool,
        ctrl: bool,
        alt: bool,
        /// Cmd on macOS, the Windows key elsewhere. Carried for completeness; no scene reads it
        /// yet.
        logo: bool,
    },
    Close,
}

/// Cursor ownership requested by the active scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorMode {
    /// The OS pointer is visible and free. The default, and what every menu scene wants.
    #[default]
    Released,
    /// The pointer is grabbed AND hidden — first-person free-look. `set_cursor_grab` means the
    /// pointer stops producing absolute positions, so this is not usable by a scene that needs to
    /// know where the mouse is.
    Captured,
    /// ⭐ 2026-08-13: hidden, but **not grabbed** — the scene draws a cursor picture of its own
    /// and the OS arrow would double it. Added for `kdgame`'s tactical cursor, which blits
    /// `Cursors.txt`'s own `.tga` at the pointer position (`kdgame::level::cursor_draw`, the port
    /// of `sub_47AB80`) and therefore needs absolute cursor events to keep arriving. `Captured`
    /// could not serve: it takes the pointer away.
    Hidden,
}

/// What a scene asks the driver to do next.
pub enum SceneCmd {
    Continue,
    Redraw,
    Switch(SceneNode),
    Quit,
}

/// Either legacy CPU Canvas presentation or direct rendering into the shared wgpu surface.
pub enum SceneNode {
    Canvas(Box<dyn Scene>),
    Gpu(Box<dyn GpuScene>),
}

/// Ручной Present: положить готовый холст на экран ПРЯМО СЕЙЧАС, не возвращая управление драйверу.
///
/// ⭐ Это не удобство, а форма оригинала. У `kdgame.exe` Present во время загрузки уровня — прыжок
/// через глобальный указатель, `sub_4931C0` = `jmp dword_70D994`, и каждый `setProgress`/`setText`
/// экрана загрузки сам делает `Clear` → отрисовку интерфейса (`sub_46B3B0`) → этот прыжок
/// (`docs/superpowers/specs/2026-08-15-loading-screen.md` §1.9). Цикла сообщений внутри загрузки
/// нет вовсе: загрузка остаётся ОДНИМ блокирующим вызовом, а кадры на экране меняет она сама.
///
/// Порт устроен наоборот — сцена отдаёт [`Canvas`], а презентует драйвер, и до этого шва обработчик
/// события поверхности не видел. Отсюда и трейт: он отдаёт сцене ровно ту одну способность, которой
/// не хватало, и ровно на время вызова, не пуская её ни к устройству, ни к очереди.
///
/// ⛔ Живой презентер приходит ТОЛЬКО в [`Scene::tick`]/[`Scene::on_event`] (и их GPU-близнецы) —
/// в `render` он `None` намеренно: презентовать изнутри отрисовки значило бы войти в презентацию
/// повторно, пока драйвер уже держит кадр.
pub trait Presenter {
    /// Загрузить холст в презентационную текстуру и показать его. Холст обязан быть логического
    /// размера окна (`WindowPolicy::logical_canvas`) — текстура создаётся ровно под него.
    fn present(&mut self, canvas: &Canvas);
}

/// Per-call context handed to scenes (side-effect capabilities without owning them).
pub struct SceneCtx<'a> {
    pub sound: &'a dyn crate::audio::SoundPlayer,
    pub text: &'a TextRenderer,
    /// Ручной Present — см. [`Presenter`]. `None` там, где поверхности нет: в тестах, в примерах и
    /// внутри самой отрисовки.
    pub present: Option<&'a mut dyn Presenter>,
}

/// Borrowed state of a single acquired surface frame. GPU scenes encode into `encoder`; the
/// driver remains the sole owner of submission and presentation.
pub struct GpuFrame<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub encoder: &'a mut wgpu::CommandEncoder,
    pub color: &'a wgpu::TextureView,
    pub format: wgpu::TextureFormat,
    /// Physical surface pixels — see [`Self::scale_factor`].
    pub width: u32,
    /// Physical surface pixels — see [`Self::scale_factor`].
    pub height: u32,
    /// ⭐ HiDPI: OS scale factor (`window.scale_factor()`) of the window this frame belongs to.
    /// `1.0` wherever a real window is absent (offscreen captures, tests), so a host that never
    /// heard of it sees no change. The whole-number UI scale derived from it lives in
    /// [`Self::ui_scale`] — why it is WHOLE and who divides by it is that method's story.
    pub scale_factor: f32,
}

impl GpuFrame<'_> {
    /// ⭐ HiDPI-фактор интерфейсного слоя, ЦЕЛОЧИСЛЕННЫЙ: [`Self::whole_ui_scale`].
    ///
    /// Порт раскладывает интерфейс в логические пиксели «физика ÷ [`Self::ui_scale`]» и умножает
    /// квады обратно при заливке вершин (`kdgame::level::ui_pass`), потому что иначе на retina
    /// (фактор 2) HUD 640×480 ложился бы в физические пиксели 1:1 и выглядел вдвое меньше
    /// задуманного. `1.0` (и вообще всё ниже `0.5`) даёт множитель 1 — ни одного другого
    /// поведения хост без HiDPI не видит.
    #[must_use]
    pub fn ui_scale(&self) -> u32 {
        Self::whole_ui_scale(self.scale_factor)
    }

    /// Целый масштаб интерфейса из дробного фактора ОС: `max(1, round(f))`.
    ///
    /// Дробные факторы (1.25 Windows, 1.5 Linux) округляются до соседнего целого: квад-умножение
    /// на целый множитель сохраняет пиксель-точность пиксельной графики, дробный — рассыпал бы её
    /// так же, как дробный letterbox ([`crate::window::letterbox`]'s own doc), только в самом
    /// интерфейсе. `max(1)` — страховка: ноль или отрицательное делили бы холст на ноль.
    #[must_use]
    pub fn whole_ui_scale(scale_factor: f32) -> u32 {
        if !scale_factor.is_finite() {
            return 1;
        }
        (scale_factor.round() as u32).max(1)
    }
}

/// A full-window unit of the UI. Each scene renders an owned `Canvas` (window-sized); the driver
/// presents it through the existing wgpu path. Scenes own their own sub-state (e.g. the menu's
/// screen stack), so the driver stays a thin pump.
pub trait Scene {
    fn tick(&mut self, _dt: Duration, _ctx: &mut SceneCtx) -> SceneCmd {
        SceneCmd::Continue
    }
    fn on_event(&mut self, _ev: UiEvent, _ctx: &mut SceneCtx) -> SceneCmd {
        SceneCmd::Continue
    }
    fn render(&mut self, ctx: &mut SceneCtx) -> Canvas;
    /// Даункаст-шов для хостов без окна (`kdr-harness`): получив [`SceneNode`] обратно из
    /// [`SceneCmd::Switch`], такой хост не знает конкретный тип сцены, а спросить у неё
    /// «какая сейчас форма меню» без типа нельзя. Живой оконный драйвер шва не трогает.
    fn as_any(&self) -> &dyn std::any::Any;
    /// То же на запись — отладочные швы сцены принимают `&mut self`.
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any;
}

/// A direct wgpu scene. It shares the driver's device, queue, surface and frame lifecycle.
pub trait GpuScene {
    fn tick(&mut self, dt: Duration, ctx: &mut SceneCtx) -> SceneCmd;
    fn on_event(&mut self, event: UiEvent, ctx: &mut SceneCtx) -> SceneCmd;
    fn render(&mut self, ctx: &mut SceneCtx, frame: &mut GpuFrame<'_>);
    fn cursor_mode(&self) -> CursorMode;
    /// Даункаст-шов для хостов без окна — см. [`Scene::as_any`].
    fn as_any(&self) -> &dyn std::any::Any;
    /// То же на запись — см. [`Scene::as_any_mut`].
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any;
}

/// Small headless reducer used by the live window driver and tests. Scene switching never owns or
/// recreates graphics resources; `graphics_generation` only changes when the window driver says a
/// surface/device was actually recreated.
pub struct SceneDriver {
    scene: SceneNode,
    graphics_generation: u64,
}

impl SceneDriver {
    pub fn new(scene: SceneNode) -> Self {
        Self {
            scene,
            graphics_generation: 0,
        }
    }
    pub fn graphics_generation(&self) -> u64 {
        self.graphics_generation
    }
    pub fn scene(&self) -> &SceneNode {
        &self.scene
    }
    pub fn scene_mut(&mut self) -> &mut SceneNode {
        &mut self.scene
    }
    pub fn apply(&mut self, cmd: SceneCmd) -> bool {
        match cmd {
            SceneCmd::Switch(scene) => {
                self.scene = scene;
                true
            }
            SceneCmd::Redraw => true,
            SceneCmd::Continue | SceneCmd::Quit => false,
        }
    }
    pub fn note_graphics_recreated(&mut self) {
        self.graphics_generation = self.graphics_generation.saturating_add(1);
    }
    pub fn cursor_mode(&self) -> CursorMode {
        match &self.scene {
            SceneNode::Canvas(_) => CursorMode::Released,
            SceneNode::Gpu(scene) => scene.cursor_mode(),
        }
    }
}

/// A looping/one-shot video bound to a region. Holds a `FrameSource`, keeps the latest frame in
/// an ARGB scratch `Canvas`, and composites it into a target. Полноэкранные фильмы
/// ([`VideoWidget::new_letterboxed`]) идут 1:1 по центру без пересэмплирования; декорации
/// ([`VideoWidget::new`]) пока растягиваются в прямоугольник (до правки R8).
pub struct VideoWidget {
    source: Box<dyn FrameSource>,
    region: (i32, i32, i32, i32), // x0,y0,x1,y1
    scratch: Canvas,
    /// Режим полноэкранного фильма: кадр 1:1 по центру, остаток — чёрный
    /// ([`VideoWidget::centered`], [ДИЗ `sub_4BD1C0`]).
    letterbox: bool,
}
impl VideoWidget {
    pub fn new(source: Box<dyn FrameSource>, region: (i32, i32, i32, i32)) -> Self {
        Self::build(source, region, false)
    }

    /// Полноэкранный ролик: кадр **1:1 по центру холста, БЕЗ масштабирования**.
    ///
    /// [ДИЗ `sub_4BD1C0`]: оригинал зовёт `BinkCopyToBuffer` с `destx = (surfW − frameW) >> 1`,
    /// `desty = (surfH − frameH) >> 1` — чистое центрирование, ширина/высота кадра не
    /// пересчитываются вовсе. Клип `640×320` (сюжетные `episode1..4`, `add_final`) на экране
    /// `800×600` идёт пиксель-в-пиксель с полями `80/140`; бут-кадры `800×600` закрывают холст
    /// целиком. Остаток холста заливается непрозрачным чёрным.
    ///
    /// Масштабируется только окно/канвас ЦЕЛИКОВО (вписывающий показ `800×600`-холста в окно —
    /// забота хоста, [`crate::window::letterbox`] и `VideoWidget::fit`); внутри канваса кадр
    /// не растягивается никогда. Если кадр всё же больше канваса — центральная обрезка, как у
    /// DDraw-поверхности, в которую Bink копирует кадр ([`VideoWidget::centered`]).
    ///
    /// Прежний UNRESOLVED («масштабировал ли оригинал до ширины экрана») снят этим
    /// доказательством (аудит 2026-09-28 §A10).
    pub fn new_letterboxed(source: Box<dyn FrameSource>, region: (i32, i32, i32, i32)) -> Self {
        Self::build(source, region, true)
    }

    fn build(source: Box<dyn FrameSource>, region: (i32, i32, i32, i32), letterbox: bool) -> Self {
        let (w, h) = (
            (region.2 - region.0).max(1) as u32,
            (region.3 - region.1).max(1) as u32,
        );
        Self {
            source,
            region,
            scratch: Canvas::new(w, h),
            letterbox,
        }
    }

    /// Куда лёг бы кадр `fw × fh` внутри прямоугольника `rw × rh` при ВПИСЫВАНИИ с сохранением
    /// пропорций: `(x, y, w, h)`.
    ///
    /// ⚠️ Это больше НЕ раскладка полноэкранных роликов (те с 2026-09-28 идут 1:1 по центру —
    /// [`VideoWidget::centered`], [ДИЗ `sub_4BD1C0`]). Единственный потребитель — хост,
    /// вписывающий ЦЕЛЫЙ `800×600`-канвас в окно произвольного размера (`kdgame::movie_frame_ui`):
    /// окно масштабируется целиком, а что внутри канваса — уже не его дело.
    ///
    /// Целочисленно и без деления на ноль. При `letterbox == false` возвращает весь прямоугольник,
    /// то есть прежнее поведение — растянуть (путь декораций до правки R8).
    #[must_use]
    pub fn fit(letterbox: bool, rw: u32, rh: u32, fw: u32, fh: u32) -> (u32, u32, u32, u32) {
        if !letterbox || fw == 0 || fh == 0 {
            return (0, 0, rw, rh);
        }
        // Ширина, при которой высота ровно `rh`, и наоборот. Берём ту, что влезает.
        let w = (rh as u64 * fw as u64 / fh as u64).min(rw as u64) as u32;
        let h = (rw as u64 * fh as u64 / fw as u64).min(rh as u64) as u32;
        let (w, h) = (w.max(1), h.max(1));
        ((rw - w) / 2, (rh - h) / 2, w, h)
    }

    /// Куда лёг бы кадр `fw × fh` при показе **1:1 без масштабирования** в прямоугольнике
    /// `rw × rh`: `(ox, oy, fw, fh)` — смещение левого верхнего угла кадра и его СОБСТВЕННЫЕ
    /// размеры, неизменённые.
    ///
    /// Формула — оригинал [ДИЗ `sub_4BD1C0`]: `destx = (surfW − frameW) >> 1`,
    /// `desty = (surfH − frameH) >> 1` (арифметический сдвиг, у отрицательных — вниз).
    /// Смещение может быть ОТРИЦАТЕЛЬНЫМ: кадр больше прямоугольника центрально обрезается —
    /// в точности то, что увидел бы владелец DDraw-поверхности `800×600`, в которую Bink
    /// копирует кадр. Вырожденный кадр (`0 × 0`) не рисуется вовсе.
    #[must_use]
    pub fn centered(rw: u32, rh: u32, fw: u32, fh: u32) -> (i32, i32, u32, u32) {
        if fw == 0 || fh == 0 {
            return (0, 0, 0, 0);
        }
        let ox = ((rw as i64 - fw as i64) >> 1) as i32;
        let oy = ((rh as i64 - fh as i64) >> 1) as i32;
        (ox, oy, fw, fh)
    }

    /// Pull the next frame (if due) and lay it into the scratch canvas.
    ///
    /// Полноэкранный фильм кладётся **1:1 по центру** ([`VideoWidget::centered`],
    /// [ДИЗ `sub_4BD1C0`]); декорация — по-прежнему растягивается в прямоугольник (до правки
    /// R8). Пересэмплирования в фильм-пути нет вовсе: при 1:1 каждый экранный пиксель берёт
    /// ровно один пиксель кадра.
    ///
    /// ⭐ TD-V02: отвечает, лёг ли СЕГОНДНЯ новый кадр — диагностический шов «фильм показан,
    /// кадры пошли», на который опирается [`super`]-потребитель `FilmScene::frames_shown`.
    /// Прежние вызовы-выражения от возвращаемого `bool` не меняются.
    pub fn tick(&mut self, dt: Duration) -> bool {
        let (rw, rh) = (self.scratch.w, self.scratch.h);
        let letterbox = self.letterbox;
        let Some((buf, fw, fh)) = self.source.next_rgba(dt) else {
            return false;
        };
        if !letterbox {
            let (ox, oy, dw, dh) = Self::fit(false, rw, rh, fw, fh);
            for y in 0..dh {
                for x in 0..dw {
                    let sx = (x * fw / dw).min(fw - 1);
                    let sy = (y * fh / dh).min(fh - 1);
                    let i = ((sy * fw + sx) * 4) as usize;
                    let (r, g, b, a) = (buf[i], buf[i + 1], buf[i + 2], buf[i + 3]);
                    let argb = (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32;
                    self.scratch.px[((y + oy) * rw + x + ox) as usize] = argb;
                }
            }
            return true;
        }
        let (ox, oy, dw, dh) = Self::centered(rw, rh, fw, fh);
        if dw != rw || dh != rh {
            // Поля — чёрные и НЕПРОЗРАЧНЫЕ: кадр кладётся `blit_opaque`, и прозрачная альфа
            // здесь протащила бы в кадр то, что лежало под роликом.
            self.scratch.px.fill(0xFF00_0000);
        }
        // Обход ПО ПИКСЕЛЯМ ХОЛСТА: смещение может быть отрицательным (кадр больше холста —
        // центральная обрезка), и тогда отсчёт ведётся от источника, а не от кадра.
        for y in 0..rh {
            for x in 0..rw {
                let (sx, sy) = (x as i32 - ox, y as i32 - oy);
                if sx < 0 || sy < 0 || sx >= fw as i32 || sy >= fh as i32 {
                    continue;
                }
                let i = ((sy as u32 * fw + sx as u32) * 4) as usize;
                let (r, g, b, a) = (buf[i], buf[i + 1], buf[i + 2], buf[i + 3]);
                let argb = (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32;
                self.scratch.px[(y * rw + x) as usize] = argb;
            }
        }
        true
    }
    pub fn finished(&self) -> bool {
        self.source.finished()
    }
    /// Blit the current frame into `dst` at the region origin (opaque).
    pub fn composite(&self, dst: &mut Canvas) {
        dst.blit_opaque(&self.scratch, self.region.0, self.region.1);
    }
}

#[cfg(test)]
mod widget_tests {
    use super::*;
    use crate::raster::Canvas;
    // A dummy 2×2 red source that yields one frame forever.
    struct Solid;
    impl FrameSource for Solid {
        fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
            Some((
                &[
                    255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255,
                ],
                2,
                2,
            ))
        }
        fn finished(&self) -> bool {
            false
        }
    }
    /// ⭐ R1, настоящие числа шипнутых роликов, а не выдуманные: `episode1..4` и `add_final` —
    /// `640×320`, холст — `800×600` [ДАН, `ffprobe` по `Video/*.bik`]. Оригинал центрирует кадр
    /// БЕЗ масштабирования [ДИЗ `sub_4BD1C0`: `destx=(surfW−frameW)>>1`]: поля `80/140`,
    /// размер кадра не меняется.
    #[test]
    fn a_fullscreen_film_is_laid_out_one_to_one_centered() {
        // 640×320 в 800×600: смещение (80,140), размер — СВОЙ, 640×320.
        assert_eq!(
            VideoWidget::centered(800, 600, 640, 320),
            (80, 140, 640, 320)
        );
        // Бут-кадр 800×600 закрывает холст целиком -- без полей, без пересчёта.
        assert_eq!(VideoWidget::centered(800, 600, 800, 600), (0, 0, 800, 600));
        // Кадр БОЛЬШЕ холста: отрицательное смещение = центральная обрезка (SAR, как у DDraw).
        assert_eq!(
            VideoWidget::centered(800, 600, 900, 700),
            (-50, -50, 900, 700)
        );
        assert_eq!(
            VideoWidget::centered(4, 4, 6, 4),
            (-1, 0, 6, 4),
            "нечётная разница делится сдвигом вниз, как (surfW−frameW)>>1 в оригинале"
        );
        // Вырожденный источник не рисуется вовсе.
        assert_eq!(VideoWidget::centered(800, 600, 0, 0), (0, 0, 0, 0));
    }

    /// `fit` больше не раскладка роликов (те — 1:1, см. тест выше), а вписывающий показ ЦЕЛОГО
    /// канваса в окно (хост `kdgame::movie_frame_ui`). Числа прежние — сторожат хост-контракт.
    #[test]
    fn fit_still_letterboxes_a_whole_canvas_into_a_window() {
        assert_eq!(
            VideoWidget::fit(true, 800, 600, 640, 320),
            (0, 100, 800, 400)
        );
        assert_eq!(VideoWidget::fit(true, 800, 600, 800, 600), (0, 0, 800, 600));
        assert_eq!(
            VideoWidget::fit(true, 800, 600, 300, 600),
            (250, 0, 300, 600)
        );
        // ⛔ Без флага поведение прежнее -- растянуть. Это путь декораций (до правки R8).
        assert_eq!(
            VideoWidget::fit(false, 800, 600, 640, 320),
            (0, 0, 800, 600)
        );
        assert_eq!(VideoWidget::fit(true, 800, 600, 0, 0), (0, 0, 800, 600));
    }

    /// R1 сквозной: ролик 640×320 на холсте 800×600 идёт пиксель-в-пиксель с полями 80/140 —
    /// ни один пиксель кадра не пересчитан, поля чёрные и непрозрачные.
    #[test]
    fn a_two_to_one_film_plays_pixel_per_pixel_with_80_140_bars() {
        struct Film640x320 {
            px: Vec<u8>,
        }
        impl FrameSource for Film640x320 {
            fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
                Some((&self.px, 640, 320))
            }
            fn finished(&self) -> bool {
                false
            }
        }
        let film = Film640x320 {
            px: [255, 0, 0, 255].repeat(640 * 320),
        };
        let mut vw = VideoWidget::new_letterboxed(Box::new(film), (0, 0, 800, 600));
        vw.tick(Duration::from_millis(16));
        let mut c = Canvas::new(800, 600);
        c.fill(0xFF00_00FF); // синяя «подложка»: поля обязаны её перекрыть
        vw.composite(&mut c);
        assert_eq!(c.get(0, 0), 0xFF00_0000, "угол -- поле, чёрное");
        assert_eq!(c.get(79, 140), 0xFF00_0000, "левое поле шириной 80");
        assert_eq!(c.get(80, 140), 0xFFFF_0000, "первый пиксель кадра");
        assert_eq!(c.get(719, 459), 0xFFFF_0000, "последний пиксель кадра");
        assert_eq!(c.get(720, 140), 0xFF00_0000, "правое поле шириной 80");
        assert_eq!(c.get(400, 139), 0xFF00_0000, "верхнее поле высотой 140");
        assert_eq!(c.get(400, 460), 0xFF00_0000, "нижнее поле: 140+320=460");
    }

    /// R1, кадр больше холста: центральная обрезка, поля не остаются (кадр покрыл всё).
    #[test]
    fn an_oversized_film_is_center_cropped_without_bars() {
        // 6×4, у которого крайние столбцы -- синий и зелёный: обрезка обязана съесть их оба.
        struct Big {
            px: Vec<u8>,
        }
        impl FrameSource for Big {
            fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
                Some((&self.px, 6, 4))
            }
            fn finished(&self) -> bool {
                false
            }
        }
        let mut px = [255, 0, 0, 255].repeat(6 * 4);
        for y in 0..4 {
            px[(y * 6) * 4..(y * 6) * 4 + 4].copy_from_slice(&[0, 0, 255, 255]);
            px[(y * 6 + 5) * 4..(y * 6 + 5) * 4 + 4].copy_from_slice(&[0, 255, 0, 255]);
        }
        let big = Big { px };
        let mut vw = VideoWidget::new_letterboxed(Box::new(big), (0, 0, 4, 4));
        vw.tick(Duration::from_millis(16));
        let mut c = Canvas::new(4, 4);
        vw.composite(&mut c);
        assert!(
            c.px.iter().all(|&p| p == 0xFFFF_0000),
            "холст целиком -- красный кадр"
        );
    }

    /// Поля обязаны быть ЧЁРНЫМИ и непрозрачными: кадр кладётся `blit_opaque`, и прозрачная
    /// альфа протащила бы в кадр то, что лежало под роликом.
    #[test]
    fn the_letterbox_bars_are_opaque_black_not_leftover_pixels() {
        // Источник 2×1 в прямоугольник 4×4 -> кадр 1:1 в (1,1), всё вокруг -- поле.
        struct Wide;
        impl FrameSource for Wide {
            fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
                Some((&[255, 0, 0, 255, 255, 0, 0, 255], 2, 1))
            }
            fn finished(&self) -> bool {
                false
            }
        }
        let mut vw = VideoWidget::new_letterboxed(Box::new(Wide), (0, 0, 4, 4));
        vw.tick(Duration::from_millis(16));
        let mut c = Canvas::new(4, 4);
        vw.composite(&mut c);
        assert_eq!(VideoWidget::centered(4, 4, 2, 1), (1, 1, 2, 1));
        assert_eq!(c.px[0], 0xFF00_0000, "верхнее поле обязано быть чёрным");
        assert_eq!(
            c.px[5], 0xFFFF_0000,
            "первый пиксель кадра (1,1) -- красный"
        );
        assert_eq!(
            c.px[6], 0xFFFF_0000,
            "второй пиксель кадра (2,1) -- красный"
        );
        assert_eq!(c.px[7], 0xFF00_0000, "правое поле обязано быть чёрным");
        assert_eq!(c.px[12], 0xFF00_0000, "нижнее поле обязано быть чёрным");
    }

    #[test]
    fn composites_scaled_frame_into_canvas() {
        let mut vw = VideoWidget::new(Box::new(Solid), (10, 10, 14, 14)); // 4×4 region
        vw.tick(Duration::from_millis(16));
        let mut c = Canvas::new(20, 20);
        vw.composite(&mut c);
        // centre of the region is red (0xFFFF0000 ARGB)
        assert_eq!(c.get(12, 12) & 0x00FFFFFF, 0x00FF0000);
        assert_eq!(c.get(12, 12) >> 24, 0xFF);
    }
}
