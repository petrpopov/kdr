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

/// A looping/one-shot video decoration bound to a region. Holds a `FrameSource`, keeps the latest
/// frame in a region-sized ARGB scratch `Canvas` (nearest-scaled), and composites it into a target.
pub struct VideoWidget {
    source: Box<dyn FrameSource>,
    region: (i32, i32, i32, i32), // x0,y0,x1,y1
    scratch: Canvas,
    /// Вписывать кадр с сохранением пропорций (чёрные поля), а не растягивать на весь
    /// прямоугольник. См. [`VideoWidget::new_letterboxed`].
    letterbox: bool,
}
impl VideoWidget {
    pub fn new(source: Box<dyn FrameSource>, region: (i32, i32, i32, i32)) -> Self {
        Self::build(source, region, false)
    }

    /// ⚠️ **РЕШЕНИЕ ПОРТА** (владелец, 2026-08-16): «все ролики должны играться с нативным
    /// соотношением сторон».
    ///
    /// Полноэкранные ролики шипнуты в ДВУХ разных пропорциях [ДАН, `ffprobe` по `Video/*.bik`]:
    /// `intro`, `pub_logo`, `mist_logo` — `800×600` (4:3, ровно холст), а `episode1..4` и
    /// `add_final` — **`640×320`**, то есть 2:1. Растягивание второго набора на `800×600` плющило
    /// картинку по вертикали — это и увидел владелец.
    ///
    /// Кадр вписывается в прямоугольник целиком по большей стороне и центрируется; остаток
    /// заливается чёрным. Для `640×320` в `800×600` это даёт `800×400` и по 100 пикселей поля
    /// сверху и снизу.
    ///
    /// ⚠️ **Чего здесь НЕ доказано:** масштабировал ли оригинал такой ролик до ширины экрана или
    /// показывал его `640×320` пиксель-в-пиксель по центру. Bink рисует своим кодом, и в корпусе
    /// это не снято. Обе версии сохраняют пропорции, то есть требование владельца выполняют;
    /// выбрана вписывающая, потому что она не зависит от разрешения окна. UNRESOLVED.
    ///
    /// ⛔ Декорации меню (`bink1..3`, `logo`, `rain`) сознательно НЕ переведены на этот путь:
    /// их прямоугольники заданы таблицей интерфейса, и менять им раскладку — отдельная задача
    /// с отдельным замером.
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

    /// Куда лёг бы кадр `fw × fh` внутри прямоугольника `rw × rh`: `(x, y, w, h)`.
    ///
    /// Целочисленно и без деления на ноль. При `letterbox == false` возвращает весь прямоугольник,
    /// то есть прежнее поведение — растянуть.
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

    /// Pull the next frame (if due) and nearest-scale it into the region-sized scratch canvas.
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
        let (ox, oy, dw, dh) = Self::fit(letterbox, rw, rh, fw, fh);
        if letterbox && (dw != rw || dh != rh) {
            // Поля — чёрные и НЕПРОЗРАЧНЫЕ: кадр кладётся `blit_opaque`, и прозрачная альфа
            // здесь протащила бы в кадр то, что лежало под роликом.
            self.scratch.px.fill(0xFF00_0000);
        }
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
    /// ⭐ Настоящие числа шипнутых роликов, а не выдуманные: `episode1..4` и `add_final` — это
    /// `640×320`, а холст — `800×600` [ДАН, `ffprobe` по `Video/*.bik`]. Вписанный кадр обязан
    /// стать `800×400` с полями по 100 пикселей сверху и снизу.
    #[test]
    fn a_two_to_one_film_is_letterboxed_into_the_four_to_three_canvas() {
        assert_eq!(
            VideoWidget::fit(true, 800, 600, 640, 320),
            (0, 100, 800, 400)
        );
        // Ролик РОВНО по холсту полей не получает вовсе -- обе стороны границы.
        assert_eq!(VideoWidget::fit(true, 800, 600, 800, 600), (0, 0, 800, 600));
        // Высокий кадр зажимается по высоте, поля уходят по бокам.
        assert_eq!(
            VideoWidget::fit(true, 800, 600, 300, 600),
            (250, 0, 300, 600)
        );
        // ⛔ Без флага поведение прежнее -- растянуть. Это сторожит декорации меню.
        assert_eq!(
            VideoWidget::fit(false, 800, 600, 640, 320),
            (0, 0, 800, 600)
        );
        // Вырожденный источник не делит на ноль.
        assert_eq!(VideoWidget::fit(true, 800, 600, 0, 0), (0, 0, 800, 600));
    }

    /// Поля обязаны быть ЧЁРНЫМИ и непрозрачными: кадр кладётся `blit_opaque`, и прозрачная
    /// альфа протащила бы в кадр то, что лежало под роликом.
    #[test]
    fn the_letterbox_bars_are_opaque_black_not_leftover_pixels() {
        // Источник 2×1 (2:1) в прямоугольник 4×4 -> кадр 4×2, поля по строке сверху и снизу.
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
        assert_eq!(VideoWidget::fit(true, 4, 4, 2, 1), (0, 1, 4, 2));
        assert_eq!(c.px[0], 0xFF00_0000, "верхнее поле обязано быть чёрным");
        assert_eq!(c.px[4], 0xFFFF_0000, "первая строка кадра -- красная");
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
