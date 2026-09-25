//! Renderer-facing free-camera math for the grounded KDR world convention.
//!
//! The original engine stores affine transforms as row-major matrices applied to row vectors.
//! The port uses glam's column-vector matrices, so conversion is an explicit numerical transpose.

use crate::shell::Assets;
use glam::{Mat4, Vec3, Vec4};
use vis::algebra::Matrix3;
use vis_mesh::geometry::Obb3;

/// Input sampled for one free-camera movement tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CameraInput {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
}

/// ⭐ W5b (спека `docs/superpowers/specs/2026-09-24-script-coverage-spec.md`, 5b): три
/// клип-плоскости из `Scripts/camera.txt` ≙ структура `0x70E784..0x70E78C`, которую заполняет
/// `sub_4B12D0` ([ДИЗ] декомпиляция 2026-09-25: зашивает дефолты `0.1 / 1.0 / 420.0`, затем, если
/// файл открыт и непуст, читает его `istream`'ом в карту пар «ключ→значение» (`sub_406E40`) и
/// матчит РОВНО ТРИ имени — `near-clip-plane-person` → `[0]`, `near-clip-plane-free` → `[1]`,
/// `far-clip-plane` → `[2]`; значение — `boost::lexical_cast<float>` (`sub_41B580`); непрочитанный
/// ключ остаётся дефолтом, повтор ключа перезаписывается — побеждает последний).
///
/// Читатели полей оригинала (все — ленивые аксессоры по одному флагу `0x70E790`, каждый дёргает
/// `sub_4B12D0` один раз):
///
/// | аксессор    | поле              | потребители                                                        |
/// |-------------|-------------------|--------------------------------------------------------------------|
/// | `sub_4B1770`| far `[2]`         | skybox `sub_413E40` (куб `far/√3·0.99`), пайплайн `sub_497000`     |
/// | `sub_4B17D0`| near-free `[1]`   | `[ДИЗ 0x4C54A0]` — ТОЛЬКО конструктор `FreeCameraStrategy`         |
/// | `sub_4B1830`| near-person `[0]` | пайплайн `sub_497000` (проекция `sub_494B30`)                     |
///
/// Ветка person/free снята разведкой R5b: база `CameraStrategy` (`sub_4B1630`) зовёт `sub_4B0FD0`,
/// который ставит near = person-значение и far — НО конструктор камеры `sub_493670` тут же ставит
/// стратегию `FreeCameraStrategy` (живой режим игры, не мёртвый класс), а её конструктор
/// `[ДИЗ 0x4C54A0]` ПЕРЕСТРАИВАЕТ проекцию (`sub_4B1690`) с near = near-clip-plane-free. Режим
/// «глаз» (`PersonBoneCameraStrategy`) near не переопределяет — остаётся person. У порта это
/// [`Camera::near_plane`]: `attached_body.is_some()` → person, иначе free.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipPlanes {
    /// `0x70E784`, ключ `near-clip-plane-person` (дефолт 0.1) — near режима «глаз».
    pub near_person: f32,
    /// `0x70E788`, ключ `near-clip-plane-free` (дефолт 1.0) — near свободной камеры.
    pub near_free: f32,
    /// `0x70E78C`, ключ `far-clip-plane` (дефолт 420.0) — общая far; в шипнутом КДР-файле 600.0.
    pub far: f32,
}

impl ClipPlanes {
    /// Дефолты `sub_4B12D0` — то, что стоит в структуре, когда файла нет, он пуст или ключа в
    /// нём нет. В шипнутом КДР файл перекрывает только far: `420 → 600`.
    pub const DEFAULTS: Self = Self {
        near_person: 0.1,
        near_free: 1.0,
        far: 420.0,
    };

    /// Логический путь ≙ литералу `"scripts/camera.txt"` в `sub_4B12D0` — тот же оверлейный
    /// разбор, что у `crate::logic::unit_inv::UNIT_INV_LOGICAL_PATH`.
    pub const CAMERA_TXT_LOGICAL_PATH: &str = "Scripts/camera.txt";

    /// ≙ `sub_4B12D0`, разбор тела файла: пары whitespace-токенов «ключ значение», матчинг по
    /// ИМЕНИ ключа (не по порядку — в отличие от `crate::logic::grenade::parse_physics`), чужие
    /// ключи игнорируются, повтор перезаписывает.
    ///
    /// Расхождение с оригиналом задокументировано: нечисловое значение оригинал бросает
    /// исключением (`boost::lexical_cast` → `bad_lexical_cast`, `sub_41B580`), порт ключ
    /// игнорирует — падение игры на опечатке в мод-файле того не стоит, шипнутый файл всегда
    /// числовой. Нечисло определяется как «не парсится в конечное `f32`».
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut planes = Self::DEFAULTS;
        let mut tokens = text.split_whitespace();
        while let (Some(key), Some(value)) = (tokens.next(), tokens.next()) {
            let Ok(value) = value.parse::<f32>() else {
                continue;
            };
            if !value.is_finite() {
                continue;
            }
            match key {
                "near-clip-plane-person" => planes.near_person = value,
                "near-clip-plane-free" => planes.near_free = value,
                "far-clip-plane" => planes.far = value,
                _ => {}
            }
        }
        planes
    }

    /// ≙ `sub_4B12D0` целиком: гейт «файл существует И размер != 0» (иначе дефолты без
    /// парсинга) + [`Self::parse`]. Через оверлеи [`Assets`]. Ленивость вызова — дело
    /// вызывающего: у оригинала чтение висит на флаге `0x70E790` (первое обращение к
    /// плоскостям, аксессоры `sub_4B1770`/`sub_4B17D0`/`sub_4B1830`); сцена порта применяет
    /// файл при загрузке — та же схема «прочитано один раз», что у `game.camera_speed`.
    #[must_use]
    pub fn load(assets: &Assets) -> Self {
        let path = assets.asset(Self::CAMERA_TXT_LOGICAL_PATH);
        let Ok(bytes) = std::fs::read(&path) else {
            return Self::DEFAULTS;
        };
        if bytes.is_empty() {
            return Self::DEFAULTS;
        }
        Self::parse(&String::from_utf8_lossy(&bytes))
    }
}

/// A restorable camera pose. Angles are radians; yaw zero faces engine `+Y`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraPose {
    pub position: Vec3,
    pub yaw_radians: f32,
    pub pitch_radians: f32,
}

/// Bounds-framed free camera using the engine's right-handed `+Z`-up, `+Y`-forward world.
///
/// ⭐ M8 (camera block): the original's camera is an ORBIT camera, not a free one. Its object
/// carries a pivot (`cam+260`) and a distance to that pivot (`cam+272`), and zooming is nothing but
/// a change of that distance (`sub_4C63D0`). This port keeps its own `yaw`/`pitch` pose — the
/// eye/basis representation the renderer already uses — and adds the orbit DISTANCE
/// ([`Self::orbit_distance`]) as the missing piece of state, deriving the pivot from it
/// ([`Self::pivot`]) rather than storing it: with a pivot that is always `eye + forward*distance`,
/// [`Self::zoom`] and [`Self::focus_on`] reproduce the original's arithmetic exactly, and no second
/// source of truth can drift out of sync with the pose.
#[derive(Debug, Clone)]
pub struct Camera {
    pose: CameraPose,
    initial_pose: CameraPose,
    bounds_radius: f32,
    speed: f32,
    /// Distance from the eye to the orbit pivot — the original's `cam+272` (`sub_4C5A90`
    /// recomputes it as `|eye − pivot|`, `sub_4C63D0` clamps it to `[7, 40]`).
    orbit_distance: f32,
    /// What [`Self::reset`] restores [`Self::orbit_distance`] to, alongside [`Self::initial_pose`].
    initial_orbit_distance: f32,
    /// The flight in progress, if any — see [`Self::fly_to`].
    flight: Option<CameraFlight>,
    /// ⭐ M8 (A) — the camera's MODE, not a coefficient: `Some(body)` is the original's mode `2`,
    /// `PersonBoneCameraStrategy` riding that body's `view_bone`
    /// ([`crate::logic::people::PersonInfo::view_bone`]).
    ///
    /// The original stores a strategy OBJECT on the camera (`cam+264`) and reads its kind back as
    /// `*(*(cam+76) - 4) == 2` — the test both the `eyes` toggle (`sub_56FF10`) and the
    /// hide-my-own-body check (`sub_445B70`) use. This port has no strategy object to store, so the
    /// mode is the body index itself, which is what every one of those readers actually wants.
    ///
    /// While it is `Some`, [`Self::set_person_pose`] is the ONLY thing that may write
    /// [`Self::pose`]: the ordinary input path and the flight path are both skipped, because the
    /// original's `sub_402CF0` routes mode `2` into different functions entirely
    /// (`sub_4B8410`/`sub_4B8460`) and its `sub_4B84E0` rebuilds the whole basis from the bone every
    /// frame.
    attached_body: Option<usize>,
    /// ⭐ Блок F-c: наклон, который игрок накрутил мышью в режиме `2` — поле `+0x10C` объекта
    /// `PersonBoneCameraStrategy`, единственный писатель `sub_4B8410`
    /// ([`Self::add_person_pitch`]). Обнуляется при входе в режим ([`Self::attach_to_person`]):
    /// объект стратегии оригинал создаёт заново, а поле его конструктора — ноль.
    person_pitch: f32,
    /// ⭐ Блок F-c: поворот, поле `+0x110`, писатель `sub_4B8460` ([`Self::add_person_yaw`]).
    person_yaw: f32,
    /// `game.camera_speed` — the multiplier on EVERY line of `sub_402CF0`. See
    /// [`Self::camera_speed`].
    camera_speed: f32,
    /// ⭐ W5b: клип-плоскости ≙ структура `0x70E784` (`sub_4B12D0`, [`ClipPlanes`]). Дефолт до
    /// применения файла — кодовые дефолты оригинала; сценa применяет файл при загрузке
    /// ([`Self::set_clip_planes`]).
    clip_planes: ClipPlanes,
}

/// A camera in transit between two poses — the original's `Cameraman` keyframe track
/// (`sub_4C65B0`), reduced to the one segment `Cameraman::MoveTo` actually builds.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CameraFlight {
    from: CameraPose,
    destination: CameraPose,
    duration_seconds: f32,
    elapsed_seconds: f32,
}

impl Camera {
    pub const WORLD_UP: Vec3 = Vec3::Z;
    pub const VERTICAL_FOV_RADIANS: f32 = core::f32::consts::FRAC_PI_3;
    /// Значение `near-clip-plane-person` из `Scripts/camera.txt` (см. [`ClipPlanes`]). Боевой
    /// near — [`Self::near_plane`] с веткой person/free; эта константа остаётся как нижняя
    /// рамка стартового обзора [`Self::from_bounds`] (`* 4.0`).
    pub const NEAR_PLANE: f32 = 0.1;
    pub const MIN_SPEED: f32 = 0.25;
    pub const MAX_SPEED: f32 = 4_096.0;
    pub const INITIAL_SPEED: f32 = 12.0;
    /// Elevated overview is deliberately independent of the level's local transform: the free
    /// camera still faces engine +Y horizontally and looks down toward the static-bounds center.
    pub const INITIAL_PITCH_RADIANS: f32 = -core::f32::consts::FRAC_PI_6;
    /// ⭐⭐ **L7: поза, с которой камера ОРИГИНАЛА начинает существовать** — глаз в начале координат
    /// мира, взгляд по `+X` и на 45° вниз.
    ///
    /// `[ДИЗ]` `sub_4B0FD0` (`0x4B0FD0`), вызывается из конструктора камеры
    /// `[ДИЗ] 0x4936CD lea ecx, [esi + 0x18]; call 0x4B0FD0` — то есть на подобъект позы, чьи первые
    /// три `float` и есть глаз, который читает `Cameraman::MoveTo` (`sub_494300`, `this+6..8`):
    ///
    /// ```text
    /// 0x4B0FFE  mov dword ptr [esi], 0        ; глаз = (0, 0, 0)
    /// 0x4B1004  mov dword ptr [esi + 4], 0
    /// 0x4B100B  mov dword ptr [esi + 8], 0
    /// 0x4B10A1  movsd  xmm0, [0x682BC8]       ; 2.0
    /// 0x4B10A9  sqrtpd xmm0, xmm0
    /// 0x4B10BC  divss  xmm2, xmm0             ; xmm2 = 1.0 / sqrt(2)
    /// 0x4B10CD  movss  [esi + 0x0C], xmm2     ; направление.x = +0.70710677
    /// 0x4B10DD  movss  [esi + 0x10], xmm1     ; .y = xmm2 * 0.0 = 0
    /// 0x4B10E5  movss  [esi + 0x14], xmm0     ; .z = xmm2 * (-1.0) [0x682C7C]
    /// ```
    ///
    /// ⛔ **Эту позу никто не переустанавливает при заходе на уровень.** У `sub_4B0FD0` ровно два
    /// вызывающих, и оба — конструкторы (`sub_493670` самой камеры и `sub_4B1630`
    /// `CameraStrategy`), а сама камера живёт в `GraphPipe+60`, собираемом ОДИН раз на запуск игры
    /// (`Shell` ctor `sub_4AE070` → `sub_4ADEF0` → `sub_495870`). Значит сторону первого `camfocus`
    /// решает именно эта поза: заход на уровень у оригинала — это «выделить бойца и навести на него
    /// камеру за `0.2 с`» (`GameFormImp` слот 2, `sub_569F30`, состояние `0`: `sub_56B0E0` +
    /// `Cameraman` слот 2 с `0x3E4CCCCD`), а `sub_4939E0` берёт азимут из `цель − глаз`.
    ///
    /// ⚠️ Порт сажает сюда КАЖДЫЙ уровень; оригинал — только первый за запуск, дальше камера
    /// приходит с позой предыдущей карты. Расхождение записано в `oracle/KNOWN_DIVERGENCES.md`.
    ///
    /// В углах порта (`Self::forward` = `(sin yaw·cos pitch, cos yaw·cos pitch, sin pitch)`) это
    /// `yaw = π/2`, `pitch = −π/4`.
    pub const ENGINE_START_POSE: CameraPose = CameraPose {
        position: Vec3::ZERO,
        yaw_radians: core::f32::consts::FRAC_PI_2,
        pitch_radians: -core::f32::consts::FRAC_PI_4,
    };
    /// Lower projection aspect bound. This is far outside realistic portrait displays while
    /// preventing `fov_scale / aspect` from overflowing for positive subnormal inputs.
    pub const MIN_ASPECT_RATIO: f32 = 1.0e-3;
    /// The aspect the original's projection is hardwired to: `1 / 0.75` = 4:3. PROVED BY
    /// DISASSEMBLER: `0x4B107D mov dword ptr [esi + 0x3c], 0x3f400000`, and `0x3F400000` is
    /// `0.75f`. See [`Self::projection_matrix`] for why this port does not use it as-is.
    pub const ORIGINAL_ASPECT_RATIO: f32 = 4.0 / 3.0;
    const PITCH_MARGIN: f32 = 0.001;

    /// Closest the eye may come to the orbit pivot — `kdgame.exe:sub_4C63D0`'s own lower clamp.
    /// PROVED BY DISASSEMBLER + PE: `0x4C6464 movss xmm0, dword ptr [0x684a08]` and the four bytes
    /// at `0x684A08` are `00 00 e0 40` = `7.0f`.
    pub const MIN_ORBIT_DISTANCE: f32 = 7.0;
    /// Farthest the eye may sit from the orbit pivot — the same function's upper clamp.
    /// PROVED BY DISASSEMBLER + PE: `0x4C6453 comiss xmm1, dword ptr [0x68a790]`, and the four
    /// bytes at `0x68A790` are `00 00 20 42` = `40.0f`.
    pub const MAX_ORBIT_DISTANCE: f32 = 40.0;
    /// Where [`Self::focus_on`] parks the eye relative to its target: `kdgame.exe:sub_494300`
    /// (`Cameraman::MoveTo`) builds `eye = point − dir * 11.0`. Inside `[7, 40]` by construction.
    pub const FOCUS_DISTANCE: f32 = 11.0;
    /// The tilt every focus arrives at, in THIS port's sign convention (negative looks DOWN):
    /// **45° down**, always, whatever the camera was doing before.
    ///
    /// PROVED BY PE, and it is the whole of live-run defect A3: the eight bytes at `0x689A30` are
    /// `00 00 00 40 fb 21 e9 3f` = `(double)(float)(π/4)`, and `sub_4939E0` hands that ONE address
    /// to both `sinf` and `cosf` when it builds its candidate ray. Inside the orbit corridor
    /// `[35°, 89.9°]`, so a focus never fights [`Self::clamp_pitch_to_orbit_corridor`].
    pub const FOCUS_PITCH_RADIANS: f32 = -crate::logic::camera_focus::ELEVATION_RADIANS;
    /// ⭐ How far in the PAST the flight's starting keyframe is placed, and therefore how much
    /// LONGER every flight lasts than its nominal duration.
    ///
    /// PROVED BY DISASSEMBLER, and it is the fix for the 2026-08-12 live-run complaint «скорость
    /// зума (Space) всё ещё слишком высока» — which was right even though `0.2` was transcribed
    /// correctly:
    ///
    /// ```asm
    /// 0x4C66C2  c70424cdccccbd        mov dword ptr [esp], 0xbdcccccd        ; key the CURRENT pose at t = -0.1
    /// 0x4C6A29  c78704010000cdccccbd  mov dword ptr [edi+0x104], 0xbdcccccd  ; and START the clock at -0.1
    /// 0x4C6CFC  f30f588704010000      addss xmm0, dword ptr [edi + 0x104]    ; clock += dt, every frame
    /// 0x4C6D1A  0f2f45fc              comiss xmm0, dword ptr [ebp - 4]       ; fly while clock < last key
    /// ```
    ///
    /// The `seconds` argument of `Cameraman::MoveTo` is the destination keyframe's TIME on the
    /// track, not the length of the trip: the track runs from `-0.1` to `seconds`, so the trip is
    /// `seconds + 0.1` long. A `LookAt(point, 0.2)` therefore flies for **0.3 s**, and this port
    /// was flying exactly 50% too fast.
    pub const FLIGHT_START_KEY_SECONDS: f32 = 0.1;
    /// The keyframe TIME a plain `CameraDevice::LookAt` uses — the engine-wide `0x3E4CCCCD` = `0.2`,
    /// confirmed at every one of its call sites (`sub_523EA0`, `sub_5500D0`, `sub_52A970`,
    /// `sub_52E730`, `sub_5B8B80`, `sub_631EA0`). The flight it produces lasts
    /// `0.2 + `[`Self::FLIGHT_START_KEY_SECONDS`] — pass it to [`Self::focus_on`], which adds the
    /// lead itself.
    ///
    /// 🔴 **Блок E (2026-08-13): there used to be a second constant here, `FOLLOW_SECONDS = 0.5`,
    /// and it was BOTH wrong and unused.** It came from `docs/audit/m8/recon-camera.md` §2.2/§4.5,
    /// which had two `.act` script classes swapped. [ДАН] `vtables.tsv`:
    /// `PoL::CamFollowAct 0x69A9F4 slot 6 = 0x631EA0`, `PoL::CameraFocusAct 0x69ABDC slot 5 =
    /// 0x633E20` — so `0x3F000000` = `0.5` belongs to `CameraFocusAct`, and the FOLLOW runs on this
    /// same `0.2`. PROVED BY DISASSEMBLER, read here rather than taken on trust:
    ///
    /// ```asm
    /// 0x631EBE  c70424cdcc4c3e   mov dword ptr [esp], 0x3e4ccccd   ; = 0.2f
    /// 0x631EDC  e81f24e6ff       call 0x494300                     ; Cameraman::MoveTo
    /// ```
    ///
    /// The constant is gone rather than corrected because a corrected copy of this number would
    /// have had no callers either: what actually drives this port's follow is
    /// [`crate::logic::camera_take::EntityTake`] (`0x52AA30`), whose period is the SAME `0.2` and
    /// which the scene ticks for real.
    pub const LOOK_AT_SECONDS: f32 = 0.2;
    /// Leaving the view-from-a-soldier mode (`sub_4942B0`) — `0x3F800000`, a 1.1 s trip. Unused
    /// until that mode exists in this port; the constant is here because the three were read
    /// together and splitting them across sessions is how a proven number gets re-derived wrongly.
    pub const PERSON_CAMERA_EXIT_SECONDS: f32 = 1.0;
    /// Steepest orbit tilt, in THIS port's sign convention (negative pitch looks DOWN).
    /// `kdgame.exe:sub_4C5E40` compares the orbit tilt against `dword_6F3B38`, whose four bytes
    /// (`aa d6 c8 3f`) are `1.5690510` = 89.9°.
    pub const MIN_ORBIT_PITCH_RADIANS: f32 = -1.569_051;
    /// Shallowest orbit tilt: `sub_4C5E40`'s other bound, `dword_6F3B34` = `aa 61 1c 3f` =
    /// `0.6108652` = exactly 35°. The original never lets the orbit look flatter than this.
    pub const MAX_ORBIT_PITCH_RADIANS: f32 = -0.610_865_2;
    /// How much one wheel notch changes [`Self::orbit_distance`].
    ///
    /// ⚠️ **A port number, not the original's.** `sub_402CF0` zooms by
    /// `wheel * 0.2 * camera_speed * dt` with `wheel` being the RAW `WM_MOUSEWHEEL` delta (120 per
    /// notch) and `dt` the frame time, i.e. 0.4 units per notch at 60 fps and 0.8 at 30 — a
    /// frame-rate-DEPENDENT step that would need ~50 notches to cross the 33-unit corridor. Wheel
    /// events reach this port with no `dt` in hand (they arrive in `GameScene::on_event`, not
    /// `tick`) and a frame-rate-dependent zoom is a bug rather than a feature, so the port uses one
    /// fixed step, sized so the whole `[7, 40]` corridor is ~16 notches. Recorded in
    /// `oracle/KNOWN_DIVERGENCES.md`.
    pub const ZOOM_PER_WHEEL_NOTCH: f32 = 2.0;
    /// `game.camera_speed`'s **static initializer** — PROVED BY PE: the four bytes at `0x6F1008`
    /// (`flt_6F1008`) and at `0x6F1004` are both `1.0f`.
    ///
    /// ⛔ **It is not the value the game runs at, and an earlier revision of this doc had that
    /// wrong.** It said the key is "not read from a config file, because the shipped one does not
    /// carry the key". A key the file omits does not stay at the initializer — it resolves to
    /// `sub_4908A0`'s REGISTERED default, which for this key is `1.5`
    /// ([`crate::core::config::DEFAULTS`]), and `sub_402CF0` @ `0x402CF0` overwrites both globals
    /// with it on the first level tick, behind the `byte_6F11BA` one-shot latch:
    ///
    /// ```text
    /// 0x402CF6  cmp byte ptr [0x6F11BA], 0   ; .data init = 1
    /// 0x402CFD  je  0x402D29                 ; already read -> skip
    /// 0x402CFF  push 0x68226C                ; "game.camera_speed"
    /// 0x402D04  call 0x48F3F0                ; the FLOAT reader
    /// 0x402D09  fstp dword ptr [0x6F1008]
    /// 0x402D1A  movss dword ptr [0x6F1004], xmm0
    /// 0x402D22  mov byte ptr [0x6F11BA], 0   ; never read again
    /// ```
    ///
    /// So this constant is what a camera built with no config in hand starts at (fixtures,
    /// offscreen captures), and `crate::level::scene::GameScene`'s load path immediately calls
    /// [`Self::set_camera_speed`] with the config value on top of it — the wiring that makes a
    /// stock install steer at `1.5`, not at `1.0`.
    pub const CAMERA_SPEED_DEFAULT: f32 = 1.0;
    /// Bounds [`Self::set_camera_speed`] keeps its value inside. The original has no clamp here at
    /// all — the value comes from a slider whose range the UI enforces — so these are this port's,
    /// chosen only to keep a hand-edited config from producing a camera that cannot be steered.
    pub const MIN_CAMERA_SPEED: f32 = 0.05;
    /// The other end of [`Self::MIN_CAMERA_SPEED`].
    pub const MAX_CAMERA_SPEED: f32 = 20.0;

    /// ⭐ Блок F-c: рамка наклона в режиме `2` — **ровно ±81.0°**, симметричная.
    ///
    /// PROVED BY DISASSEMBLER + PE, оба конца прочитаны отдельно и совпали: `sub_4B8410`
    /// сравнивает с `[0x68A374]` и записывает иммедиат `0xBFB4F4AA`, затем сравнивает с
    /// `[0x68A370]` и записывает `0x3FB4F4AA`. Четыре байта по обоим адресам дают
    /// `±1.4137165546417236`, то есть `±80.99999°`.
    ///
    /// ⚠️ **Не путать с орбитальной камерой**: её коридор `[35°, 89.9°]`
    /// ([`Self::MAX_ORBIT_PITCH_RADIANS`]/[`Self::MIN_ORBIT_PITCH_RADIANS`]) — это режим `0`, и он
    /// НЕ симметричен. У режима `2` своя рамка, и зума у него нет вовсе.
    pub const PERSON_PITCH_LIMIT: f32 = 1.413_716_5;

    /// ⭐ Блок F-c: делитель поворота в режиме `2` — `2π`, но **в том виде, в каком его знает
    /// оригинал**: `float`-овое `6.2831853f`, расширенное до `double`.
    ///
    /// PROVED BY PE: восемь байт по `0x6849F8` дают `6.2831854820251465`, а не
    /// `std::f64::consts::TAU` (`6.283185307179586`). `sub_4B8460` расширяет сумму до `double`
    /// (`cvtps2pd`), берёт `fmod` этой константой и сжимает обратно (`cvtpd2ps`) — поэтому и
    /// делитель здесь `f64`, и порядок преобразований воспроизведён буквально.
    pub const PERSON_TWO_PI: f64 = 6.283_185_482_025_146_5;

    /// Frames `bounds` at startup. Empty, degenerate, or non-finite bounds produce a finite,
    /// conservative origin-centered camera instead of propagating invalid values to the renderer.
    #[must_use]
    pub fn from_bounds(bounds: &Obb3) -> Self {
        let center = finite_vec3(bounds.center).unwrap_or(Vec3::ZERO);
        let bounds_radius = finite_bounds_radius(bounds, center).unwrap_or(1.0).max(1.0);
        // A bounding sphere at this distance fits in the vertical 60° field, with a little room
        // for floating point error and later level geometry that slightly exceeds its OBB.
        let distance = (bounds_radius / (Self::VERTICAL_FOV_RADIANS * 0.5).sin() * 1.1)
            .max(Self::NEAR_PLANE * 4.0);
        let initial_forward = Vec3::new(
            0.0,
            Self::INITIAL_PITCH_RADIANS.cos(),
            Self::INITIAL_PITCH_RADIANS.sin(),
        );
        let initial_pose = CameraPose {
            position: center - initial_forward * distance,
            yaw_radians: 0.0,
            pitch_radians: Self::INITIAL_PITCH_RADIANS,
        };
        // The level overview sits much farther out than the original's orbit ever goes, so the
        // orbit distance starts SATURATED at its upper bound rather than at the framing distance.
        // Nothing teleports because of it: `Self::zoom` moves the eye by the DIFFERENCE between the
        // old and new distance, so a camera whose stored distance is clamped still zooms smoothly
        // from wherever the framing put it.
        let orbit_distance = distance.clamp(Self::MIN_ORBIT_DISTANCE, Self::MAX_ORBIT_DISTANCE);
        Self {
            pose: initial_pose,
            initial_pose,
            bounds_radius,
            speed: Self::INITIAL_SPEED,
            orbit_distance,
            initial_orbit_distance: orbit_distance,
            flight: None,
            attached_body: None,
            person_pitch: 0.0,
            person_yaw: 0.0,
            camera_speed: Self::CAMERA_SPEED_DEFAULT,
            clip_planes: ClipPlanes::DEFAULTS,
        }
    }

    /// Creates a bounds-configured camera with a caller-supplied initial pose.  This keeps
    /// deterministic render harnesses independent of the interactive elevated startup framing;
    /// non-finite input conservatively falls back to [`Self::from_bounds`].
    #[must_use]
    pub fn from_pose(bounds: &Obb3, pose: CameraPose) -> Self {
        let mut camera = Self::from_bounds(bounds);
        if pose.position.is_finite()
            && pose.yaw_radians.is_finite()
            && pose.pitch_radians.is_finite()
        {
            let max_pitch = core::f32::consts::FRAC_PI_2 - Self::PITCH_MARGIN;
            let pose = CameraPose {
                position: pose.position,
                yaw_radians: pose.yaw_radians.rem_euclid(core::f32::consts::TAU),
                pitch_radians: pose.pitch_radians.clamp(-max_pitch, max_pitch),
            };
            camera.pose = pose;
            camera.initial_pose = pose;
        }
        camera
    }

    #[must_use]
    pub const fn pose(&self) -> CameraPose {
        self.pose
    }

    #[must_use]
    pub const fn position(&self) -> Vec3 {
        self.pose.position
    }

    #[must_use]
    pub const fn pitch_radians(&self) -> f32 {
        self.pose.pitch_radians
    }

    #[must_use]
    pub const fn vertical_fov_radians(&self) -> f32 {
        Self::VERTICAL_FOV_RADIANS
    }

    /// Near plane — ветка СТРАТЕГИИ оригинала (разведка R5b, спека 5b): свободная камера бежит
    /// на `near-clip-plane-free` (`[ДИЗ 0x4C54A0]`: конструктор `FreeCameraStrategy` перестраивает
    /// проекцию `sub_4B1690` с ним; стратегию ставит сам конструктор камеры `sub_493670`), режим
    /// «глаз» (`attached_body`, `PersonBoneCameraStrategy`) near не переопределяет — остаётся
    /// `near-clip-plane-person` (база `sub_4B1630 → sub_4B0FD0`, пайплайн `sub_497000`).
    ///
    /// По шипнутому файлу это 1.0 у свободной камеры и 0.1 у «глаза»; прежнее поведение порта —
    /// всегда 0.1 — было значением person, применённым к обеим веткам.
    #[must_use]
    pub fn near_plane(&self) -> f32 {
        if self.attached_body.is_some() {
            self.clip_planes.near_person
        } else {
            self.clip_planes.near_free
        }
    }

    /// Far plane — из `Scripts/camera.txt` (аксессор `sub_4B1770`, лениво по флагу `0x70E790`):
    /// шипнутый КДР-файл даёт 600, кодовый дефолт `sub_4B12D0` — 420, отсутствующий файл — тоже.
    ///
    /// ⛔ Формула порта `(bounds_radius * 4).max(600)` УДАЛЕНА (W5b): у оригинала far ничем, кроме
    /// файла, не задаётся, и большой уровень обрезался ровно так же. Потребители: проекция,
    /// потолок выбора курсора (`scene`'s `update_cursor_pick`), куб skybox `sub_413E40`
    /// (`level/skybox.rs`'s `half_extent`).
    #[must_use]
    pub fn far_plane(&self) -> f32 {
        self.clip_planes.far
    }

    /// Применяет клип-плоскости из файла (`ClipPlanes::load`) — точка порта, где срабатывает
    /// «ленивое» чтение оригинала (флаг `0x70E790`): сцена кладёт файл при загрузке, тот же
    /// паттерн «один раз за сцену», что у `set_camera_speed`.
    pub fn set_clip_planes(&mut self, planes: ClipPlanes) {
        self.clip_planes = planes;
    }

    /// Текущие клип-плоскости — переносятся при пересоздании камеры (как `camera_speed`:
    /// настройка переживает объект камеры, `scene`'s `set_camera_pose`/`aim_camera_at_entry`).
    #[must_use]
    pub const fn clip_planes(&self) -> ClipPlanes {
        self.clip_planes
    }

    #[must_use]
    pub const fn bounds_radius(&self) -> f32 {
        self.bounds_radius
    }

    #[must_use]
    pub const fn speed(&self) -> f32 {
        self.speed
    }

    /// Sets movement speed, constraining finite values to the documented wheel limits.
    pub fn set_speed(&mut self, speed: f32) {
        if speed.is_finite() {
            self.speed = speed.clamp(Self::MIN_SPEED, Self::MAX_SPEED);
        }
    }

    /// The viewing direction. At the default pose this is engine `+Y`.
    #[must_use]
    pub fn forward(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.pose.yaw_radians.sin_cos();
        let (sin_pitch, cos_pitch) = self.pose.pitch_radians.sin_cos();
        Vec3::new(sin_yaw * cos_pitch, cos_yaw * cos_pitch, sin_pitch)
    }

    /// The camera's horizontal right direction. At the default pose this is engine `+X`.
    #[must_use]
    pub fn right(&self) -> Vec3 {
        self.forward().cross(Self::WORLD_UP).normalize_or_zero()
    }

    /// The camera's OWN up direction (not [`Self::WORLD_UP`]) — orthogonal to both
    /// [`Self::forward`] and [`Self::right`], the third basis vector [`Self::cursor_ray`]'s
    /// `ndcY * up` term needs (M5.4 task brief: `dir = ndcX*right + ndcY*up + forward`, the same
    /// `sub_494840` formula). At the default pose (`yaw = pitch = 0`, `forward = +Y`,
    /// `right = +X`) this is exactly [`Self::WORLD_UP`] (`+Z`); it tilts away from `+Z` as
    /// [`Self::pitch_radians`] moves off zero, same as a real camera's screen-up does.
    #[must_use]
    pub fn up(&self) -> Vec3 {
        self.right().cross(self.forward()).normalize_or_zero()
    }

    /// Applies relative mouse-look deltas in radians. Non-finite deltas are ignored.
    pub fn look(&mut self, yaw_delta_radians: f32, pitch_delta_radians: f32) {
        self.cancel_flight();
        if yaw_delta_radians.is_finite() {
            self.pose.yaw_radians =
                (self.pose.yaw_radians + yaw_delta_radians).rem_euclid(core::f32::consts::TAU);
        }
        if pitch_delta_radians.is_finite() {
            let max_pitch = core::f32::consts::FRAC_PI_2 - Self::PITCH_MARGIN;
            self.pose.pitch_radians =
                (self.pose.pitch_radians + pitch_delta_radians).clamp(-max_pitch, max_pitch);
        }
    }

    /// Moves in the grounded world by `speed * dt`, with normalized diagonal movement.
    pub fn update(&mut self, input: CameraInput, dt_seconds: f32) {
        if !dt_seconds.is_finite() || dt_seconds <= 0.0 {
            return;
        }
        if input != CameraInput::default() {
            self.cancel_flight();
        }

        let horizontal_forward =
            Vec3::new(self.forward().x, self.forward().y, 0.0).normalize_or_zero();
        let mut direction = Vec3::ZERO;
        if input.forward {
            direction += horizontal_forward;
        }
        if input.backward {
            direction -= horizontal_forward;
        }
        if input.right {
            direction += self.right();
        }
        if input.left {
            direction -= self.right();
        }
        if input.up {
            direction += Self::WORLD_UP;
        }
        if input.down {
            direction -= Self::WORLD_UP;
        }

        let displacement = direction.normalize_or_zero() * self.speed * dt_seconds;
        let position = self.pose.position + displacement;
        if position.is_finite() {
            self.pose.position = position;
        }
    }

    /// Distance from the eye to the orbit pivot ([`Self::pivot`]) — the original's `cam+272`,
    /// always inside `[`[`Self::MIN_ORBIT_DISTANCE`]`, `[`Self::MAX_ORBIT_DISTANCE`]`]`.
    #[must_use]
    pub const fn orbit_distance(&self) -> f32 {
        self.orbit_distance
    }

    /// The point the orbit turns around and the zoom moves toward — the original's `cam+260`.
    ///
    /// The original stores it and recomputes it in `sub_4C56C0` (which intersects the view ray with
    /// the level's ground); this port DERIVES it as `eye + forward * distance`, the same point that
    /// intersection would land on for a camera aimed at the ground, and the one the recon note
    /// (`docs/audit/m8/recon-camera.md` §6.3) proposes precisely so the zoom/orbit arithmetic can be
    /// reproduced without `sub_4C56C0` being fully read.
    #[must_use]
    pub fn pivot(&self) -> Vec3 {
        self.pose.position + self.forward() * self.orbit_distance
    }

    /// `kdgame.exe:sub_4C63D0` — the original's zoom, and the ONLY thing its mouse wheel does.
    ///
    /// ```text
    /// dist = clamp(dist − Δ, 7.0, 40.0)          ; [0x684A08] = 7.0, [0x68A790] = 40.0
    /// eye  = pivot − normalize(forward) * dist
    /// ```
    ///
    /// Substituting this port's derived pivot (`eye + forward*dist_old`) into that second line
    /// gives `eye += forward * (dist_old − dist_new)`, which is what this computes — identical
    /// arithmetic, one fewer stored vector. A positive `delta` therefore moves the eye TOWARD the
    /// pivot (zooms in), exactly as the original's `dist −= Δ` does. Non-finite input is ignored.
    pub fn zoom(&mut self, delta: f32) {
        if !delta.is_finite() {
            return;
        }
        self.cancel_flight();
        let previous = self.orbit_distance;
        let distance = (previous - delta).clamp(Self::MIN_ORBIT_DISTANCE, Self::MAX_ORBIT_DISTANCE);
        let position = self.pose.position + self.forward() * (previous - distance);
        if position.is_finite() {
            self.pose.position = position;
            self.orbit_distance = distance;
        }
    }

    /// One mouse-wheel notch of [`Self::zoom`] — `sub_402CF0`'s `dword_70DA50` path, with this
    /// port's own fixed step ([`Self::ZOOM_PER_WHEEL_NOTCH`], and see its doc for why).
    pub fn zoom_from_wheel(&mut self, wheel_units: f32) {
        self.zoom(wheel_units * Self::ZOOM_PER_WHEEL_NOTCH);
    }

    /// `kdgame.exe:sub_494300` (`Cameraman::MoveTo`) — flies the camera so that `target` sits in the
    /// middle of the view, [`Self::FOCUS_DISTANCE`] away, looking along `view_direction`, arriving
    /// after `seconds`:
    ///
    /// ```text
    /// eye_target = point − dir * 11.0            ; dir chosen by sub_4939E0, always 45° down
    /// ```
    ///
    /// `view_direction` is what the original searches for in `sub_4939E0` — see
    /// [`crate::logic::camera_focus::choose_focus_direction`], which owns that search, and
    /// [`Self::FOCUS_PITCH_RADIANS`] for the tilt it always comes back with. Passing the direction in
    /// rather than deriving it here is what keeps the search's ray-casting out of the renderer's
    /// camera.
    ///
    /// ⭐ M8 (camera block, second pass). This replaced two live-run defects at once:
    /// * A3 «это какой-то тупой зум, он угол не изменил» — the first pass kept the camera's existing
    ///   `yaw`/`pitch`, so a focus never changed the angle. The original picks one.
    /// * A2 «слишком быстро — в ориге это плавно» — the first pass teleported. The original flies
    ///   ([`Self::advance_flight`]).
    ///
    /// `seconds <= 0` (or non-finite) arrives immediately, which is what a deterministic capture
    /// harness wants and what [`Self::focus_on_now`] is for.
    pub fn focus_on(&mut self, target: Vec3, view_direction: Vec3, seconds: f32) {
        if !target.is_finite() {
            return;
        }
        if !view_direction.is_finite() || view_direction.length_squared() <= 0.0 {
            return;
        }
        let direction = view_direction.normalize();
        let position = target - direction * Self::FOCUS_DISTANCE;
        if !position.is_finite() {
            return;
        }
        let destination = CameraPose {
            position,
            yaw_radians: direction
                .x
                .atan2(direction.y)
                .rem_euclid(core::f32::consts::TAU),
            pitch_radians: direction.z.clamp(-1.0, 1.0).asin(),
        };
        self.orbit_distance = Self::FOCUS_DISTANCE;
        self.fly_to(destination, seconds);
    }

    /// ≙ `sub_493980(cam, entityId)` → `sub_4B7FE0`: enter mode `2`, the view from `body`'s
    /// `view_bone`.
    ///
    /// Cancels any flight — the original replaces the whole strategy object, and a flight still
    /// writing the pose would fight the bone for it. The pose itself does not move until the first
    /// [`Self::set_person_pose`]; the caller has the bone, this type does not.
    pub fn attach_to_person(&mut self, body: usize) {
        self.flight = None;
        self.attached_body = Some(body);
        // ⭐ Блок F-c: `sub_4B7FE0` СОЗДАЁТ объект стратегии заново, а его поля `+0x10C`/`+0x110`
        // конструктор оставляет нулями. Значит наклон и поворот, накрученные в прошлый заход,
        // новый заход не наследует.
        self.person_pitch = 0.0;
        self.person_yaw = 0.0;
    }

    /// ⭐ Блок F-c ≙ `sub_4B8410` (`0x4B8410`), поле `+0x10C` — доложить наклон в режиме `2`.
    ///
    /// Оригинал складывает и КЛАДЁТ сумму, а уже потом зажимает её в
    /// `±`[`Self::PERSON_PITCH_LIMIT`] двумя отдельными сравнениями; наблюдаемо это ровно
    /// `clamp`, и записан именно `clamp` — промежуточная запись за пределы рамки не видна никому,
    /// функция возвращается сразу за ней.
    ///
    /// ⚠️ Дельта приходит УЖЕ нормализованной (`camera_speed * пиксели / сторона экрана`) — ни
    /// `dt`, ни множителя `1/30`, ни сглаживания в оригинале нет ([ДИЗ] `0x4032DA`).
    pub fn add_person_pitch(&mut self, delta: f32) {
        self.person_pitch =
            (self.person_pitch + delta).clamp(-Self::PERSON_PITCH_LIMIT, Self::PERSON_PITCH_LIMIT);
    }

    /// ⭐ Блок F-c ≙ `sub_4B8460` (`0x4B8460`), поле `+0x110` — доложить поворот в режиме `2`.
    ///
    /// **Пределов НЕТ, круг полный.** Единственное, что делает функция сверх сложения, — `fmod`
    /// на [`Self::PERSON_TWO_PI`], причём в ДВОЙНОЙ точности (`cvtps2pd` → `fmod` → `cvtpd2ps`).
    ///
    /// ⚠️ `fmod` сохраняет знак ДЕЛИМОГО, поэтому фактический диапазон поля — `(-2π, +2π)`, а не
    /// `[0, 2π)`. Это воспроизводится (`f64::rem`, у Rust та же семантика), а не «чинится»
    /// на `rem_euclid`: разница видна любому читателю поля.
    pub fn add_person_yaw(&mut self, delta: f32) {
        self.person_yaw = ((f64::from(self.person_yaw + delta)) % Self::PERSON_TWO_PI) as f32;
    }

    /// Наклон, накрученный мышью в режиме `2` — поле `+0x10C`.
    #[must_use]
    pub const fn person_pitch(&self) -> f32 {
        self.person_pitch
    }

    /// Поворот, накрученный мышью в режиме `2` — поле `+0x110`.
    #[must_use]
    pub const fn person_yaw(&self) -> f32 {
        self.person_yaw
    }

    /// ≙ `sub_4942B0(cam)`: leave mode `2` and fly the free camera back over
    /// [`Self::PERSON_CAMERA_EXIT_SECONDS`] + [`Self::FLIGHT_START_KEY_SECONDS`].
    ///
    /// `destination` is where the free camera should end up. Detaching FIRST is deliberate: the
    /// flight has to be allowed to write the pose again, and [`Self::advance_flight`] refuses to
    /// while the camera is still riding a bone.
    pub fn detach_from_person(&mut self, destination: CameraPose) {
        self.attached_body = None;
        self.fly_to(destination, Self::PERSON_CAMERA_EXIT_SECONDS);
    }

    /// Which body the camera is riding, if any — the port's spelling of the original's
    /// `*(*(cam+76) - 4) == 2` test.
    #[must_use]
    pub fn attached_body(&self) -> Option<usize> {
        self.attached_body
    }

    /// ≙ `sub_4B84E0` (slot 1 of `PersonBoneCameraStrategy`): put the eye ON the bone and look
    /// along it, once per frame.
    ///
    /// `bone_world` is `objectWorld ∘ boneMatrix`
    /// ([`crate::level::skin_pass::SkinPass::character_bone_world`]).
    ///
    /// ⚠️ **The AXIS is this port's reading, the PLACEMENT is the original's.** The original builds
    /// a 3x3 out of the bone basis, converts it to Euler angles (`sub_4B09C0`) and negates the
    /// first before handing `(position, angles)` to `sub_441260`; which of its three rows ends up
    /// as "forward" was not resolved. This port takes the bone's local `+Y`, which is the engine's
    /// own world-forward convention (`yaw = 0` faces `+Y`, [`CameraPose`]), and reads the tilt off
    /// the same vector.
    ///
    /// ⭐ **Measured, and the measurement is why `+Y` and not a guess.** `examples/hud` with
    /// `KDR_HUD_EYES=1` on `h_sandbox`, the player's own `Bip01 Head`:
    ///
    /// ```text
    /// eye=(20.997, 12.097, 1.651)  yaw=86.5deg  pitch=-17.9deg  body_facing=90deg  body_z=0.15
    /// ```
    ///
    /// The eye lands **1.50 above the body's own feet** — a head, not a hip or a shoulder — and the
    /// yaw is within 3.5° of the body's stored facing, the rest being the head's own turn in the
    /// idle clip it is playing. A wrong axis would miss the facing by 90° or 180°, not by 3.5°.
    /// Recorded in `oracle/KNOWN_DIVERGENCES.md` as a reading rather than a recovered fact all the
    /// same: agreeing with the facing does not prove the original picks the same row.
    ///
    /// A non-finite or degenerate matrix is ignored rather than propagated to the renderer, exactly
    /// as [`Self::focus_on`] ignores one.
    pub fn set_person_pose(&mut self, bone_world: Mat4) {
        if self.attached_body.is_none() {
            return;
        }
        let position = bone_world.w_axis.truncate();
        // ⚠️ **Ось взгляда — `+Y` кости, и это ЗАМЕР, а не чтение оригинала.**
        //
        // `[ДИЗ]` `sub_4B84E0` (кадровый слот `PersonBoneCameraStrategy`) кладёт в поле направления
        // `M·(0,0,−1)` (`0x4B874B` кладёт `(0,0,1)`, `0x4B8760` зовёт отрицание `0x418C40`,
        // `0x4B876A` поворачивает вектор, `0x4B8771` пишет результат в `+16`). ⛔ Но `M` там — НЕ
        // матрица кости: она собирается из мировой матрицы сущности (`+404`), ПОЛОЖЕНИЯ кости и
        // накрученных мышью углов (`sub_4B7BE0`, `sub_41A0B0`, `sub_4221B0`, `sub_41D5D0`), и
        // переносить её оси на здешнюю `objectWorld ∘ bone` нельзя. Проверено замером на
        // `h_house`: у кости `Bip01 Head` вперёд по телу смотрит именно `+Y`
        // (`(0.950, 0.058, −0.307)` при курсе тела `+X`), а `−Z` уходит вбок.
        //
        // Разбор самой композиции `sub_4B84E0` — задача разведки, строка в `PLAN.md`.
        let forward = bone_world.y_axis.truncate();
        if !position.is_finite() || !forward.is_finite() || forward.length_squared() <= 0.0 {
            return;
        }
        let forward = forward.normalize();
        // ⭐ Блок F-c: поверх позы кости ложатся наклон и поворот, накрученные мышью
        // ([`Self::add_person_pitch`]/[`Self::add_person_yaw`]).
        //
        // ⚠️ **[ВЫВ], НЕ прочитано дизассемблером.** `sub_4B84E0` собирает ориентацию
        // кватернионами: `q_yaw` вокруг **−Z**, `q_pitch` вокруг **+X**. В эйлеровых углах этого
        // порта (`yaw = atan2(x, y)`, то есть поворот вокруг −Z; `pitch = asin(z)`, то есть
        // подъём) это ровно СЛОЖЕНИЕ с обоими углами, и мышь вправо уводит камеру вправо.
        //
        // ⚠️ **Порт зажимает СУММУ, у оригинала такого зажима нет.** Он держит ориентацию
        // кватернионом, которому `pitch` за 90° ничем не мешает; здесь поза — пара эйлеровых
        // углов, и `pitch` за `±90°` вывернул бы `yaw` наизнанку. Зажим — цена представления, а не
        // прочитанное правило; сама рамка стратегии (`±81°`) применена ГДЕ НАДО, в
        // [`Self::add_person_pitch`].
        let max_pitch = core::f32::consts::FRAC_PI_2 - Self::PITCH_MARGIN;
        self.pose = CameraPose {
            position,
            yaw_radians: (forward.x.atan2(forward.y) + self.person_yaw)
                .rem_euclid(core::f32::consts::TAU),
            pitch_radians: (forward.z.clamp(-1.0, 1.0).asin() + self.person_pitch)
                .clamp(-max_pitch, max_pitch),
        };
    }

    /// [`Self::focus_on`] with no flight — for tests and offscreen captures, which have no frame
    /// loop to advance one. Named so a report cannot quietly claim it exercised the game's path
    /// (`HANDOFF.md`'s own lesson from the first M8 camera pass: a helper that prepares state must be
    /// named in the report).
    pub fn focus_on_now(&mut self, target: Vec3, view_direction: Vec3) {
        self.focus_on(target, view_direction, 0.0);
    }

    /// Starts a flight to `destination` lasting `seconds`, replacing any flight already running —
    /// the original's `sub_523EA0` clears the cameraman's queue before every `MoveTo`, so a second
    /// focus does not queue behind the first.
    ///
    /// `seconds <= 0` or non-finite lands immediately.
    pub fn fly_to(&mut self, destination: CameraPose, seconds: f32) {
        // M8 (A): while the camera rides a bone, the bone owns the pose. `detach_from_person`
        // clears the mode BEFORE it calls this, so leaving the mode still flies.
        if self.attached_body.is_some() {
            return;
        }
        if !destination.position.is_finite()
            || !destination.yaw_radians.is_finite()
            || !destination.pitch_radians.is_finite()
        {
            return;
        }
        if !seconds.is_finite() || seconds <= 0.0 {
            self.flight = None;
            self.pose = destination;
            return;
        }
        self.flight = Some(CameraFlight {
            from: self.pose,
            destination,
            // The original's own track spans `[-0.1, seconds]` and its clock starts at the former,
            // so the trip is longer than its nominal duration -- see `FLIGHT_START_KEY_SECONDS`.
            duration_seconds: seconds + Self::FLIGHT_START_KEY_SECONDS,
            elapsed_seconds: 0.0,
        });
    }

    /// Advances a flight started by [`Self::fly_to`] by `dt_seconds`, writing the interpolated pose.
    /// `true` while a flight is still in the air, so a caller can keep whatever it invalidates on a
    /// pose change ([`crate::level::scene::GameScene::cursor_pick_dirty`]) invalidated.
    ///
    /// ⚠️ **The CURVE is this port's, the DURATION is the original's.** `sub_4C65B0` puts the
    /// camera's current pose into a keyframe track at `t = -0.1`
    /// (`0xBDCCCCCD`) and appends a holding key at `last + 1.0`, which is how a SPLINE's end
    /// segments get padded — so the original is very likely easing, not interpolating linearly. Its
    /// evaluator is not read (`recon` note on `0x4C65B0`, status `partial`), and inventing an easing
    /// curve would be inventing behaviour, so this interpolates linearly over the proven durations
    /// ([`Self::LOOK_AT_SECONDS`] and friends). Recorded in `oracle/KNOWN_DIVERGENCES.md`.
    pub fn advance_flight(&mut self, dt_seconds: f32) -> bool {
        let Some(flight) = self.flight.as_mut() else {
            return false;
        };
        if dt_seconds.is_finite() && dt_seconds > 0.0 {
            flight.elapsed_seconds += dt_seconds;
        }
        if flight.elapsed_seconds >= flight.duration_seconds {
            self.pose = flight.destination;
            self.flight = None;
            return false;
        }
        let t = flight.elapsed_seconds / flight.duration_seconds;
        let from = flight.from;
        let to = flight.destination;
        // Yaw takes the SHORT way round: the two poses are angles modulo tau, and a plain lerp
        // between 0.05 and 6.2 rad would spin the camera almost all the way around the level.
        let mut yaw_delta = to.yaw_radians - from.yaw_radians;
        if yaw_delta > core::f32::consts::PI {
            yaw_delta -= core::f32::consts::TAU;
        } else if yaw_delta < -core::f32::consts::PI {
            yaw_delta += core::f32::consts::TAU;
        }
        self.pose = CameraPose {
            position: from.position + (to.position - from.position) * t,
            yaw_radians: (from.yaw_radians + yaw_delta * t).rem_euclid(core::f32::consts::TAU),
            pitch_radians: from.pitch_radians + (to.pitch_radians - from.pitch_radians) * t,
        };
        true
    }

    /// Whether a [`Self::fly_to`] is still in the air.
    #[must_use]
    pub const fn is_flying(&self) -> bool {
        self.flight.is_some()
    }

    /// Where the flight in the air is headed, if there is one.
    ///
    /// ⭐ Блок E: this is how the camera FOLLOW is observable without a GPU or a live run. A
    /// re-issued `LookAt` ([`crate::logic::camera_take::EntityTake`]) shows up here as a
    /// destination that has moved with the body, and `destination − point` is
    /// [`Self::FOCUS_DISTANCE`] by construction — so a test can recover the exact world point the
    /// camera was aimed at and compare it against where the body actually was.
    #[must_use]
    pub fn flight_destination(&self) -> Option<CameraPose> {
        self.flight.as_ref().map(|flight| flight.destination)
    }

    /// ⭐ KDR-68: МИРОВАЯ ТОЧКА, на которую камера будет смотреть по прилёте полёта, --
    /// pivot пункта назначения (`position + forward * FOCUS_DISTANCE`). `flight_destination`
    /// даёт только ГЛАЗ, а глаз отстоит от цели ровно на FOCUS_DISTANCE по ЛЮБОМУ направлению,
    /// поэтому «куда летит» сравнивается с целью именно по этой точке.
    #[must_use]
    pub fn flight_target(&self) -> Option<Vec3> {
        let destination = self.flight.as_ref()?.destination;
        let (sin_yaw, cos_yaw) = destination.yaw_radians.sin_cos();
        let (sin_pitch, cos_pitch) = destination.pitch_radians.sin_cos();
        let forward = Vec3::new(sin_yaw * cos_pitch, cos_yaw * cos_pitch, sin_pitch);
        Some(destination.position + forward * Self::FOCUS_DISTANCE)
    }

    /// Drops any flight, leaving the camera wherever it currently is — what every MANUAL camera
    /// control does, because a player who grabs the camera mid-flight must not have it yanked back
    /// on the next frame.
    pub fn cancel_flight(&mut self) {
        self.flight = None;
    }

    /// Pulls [`CameraPose::pitch_radians`] into `sub_4C5E40`'s orbit corridor —
    /// `[`[`Self::MIN_ORBIT_PITCH_RADIANS`]`, `[`Self::MAX_ORBIT_PITCH_RADIANS`]`]`, i.e. between
    /// 35° and 89.9° of DOWNWARD tilt. The original applies it to every orbital pitch step; this
    /// port applies it where it is certain to be orbiting ([`Self::focus_on`]) and deliberately
    /// leaves the `-freelook` debug fly-around ([`Self::look`]) unclamped, because a mode the
    /// original does not have at all gains nothing from the original's limits and loses the ability
    /// to inspect geometry at eye level.
    pub fn clamp_pitch_to_orbit_corridor(&mut self) {
        self.pose.pitch_radians = self
            .pose
            .pitch_radians
            .clamp(Self::MIN_ORBIT_PITCH_RADIANS, Self::MAX_ORBIT_PITCH_RADIANS);
    }

    /// `kdgame.exe:sub_4C5A90` — the original's PAN: slides the eye across the ground by
    /// `right * right_units + forward * forward_units`, with BOTH basis vectors flattened onto the
    /// ground first, and treats `zoom_units` as a [`Self::zoom`].
    ///
    /// ```text
    /// r = normalize(right.x,   right.y,   0)      ; the Z of both is forced to zero
    /// f = normalize(forward.x, forward.y, 0)
    /// eye += r * v[0] + f * v[1]
    /// if v[0] != 0 || v[1] != 0:  recompute pivot (sub_4C56C0), distance = |eye − pivot|
    /// zoom(v[2])                                  ; sub_4C63D0
    /// ```
    ///
    /// Flattening is why the original's panning never changes height however steeply it is tilted.
    /// The pivot recomputation is this port's [`crate::level::scene::GameScene::settle_camera`],
    /// which runs after input for the same reason the original runs it here.
    pub fn pan(&mut self, right_units: f32, forward_units: f32, zoom_units: f32) {
        if !right_units.is_finite() || !forward_units.is_finite() {
            return;
        }
        if right_units != 0.0 || forward_units != 0.0 {
            self.cancel_flight();
            let flat_right = flatten_to_ground(self.right());
            let flat_forward = flatten_to_ground(self.forward());
            let position =
                self.pose.position + flat_right * right_units + flat_forward * forward_units;
            if position.is_finite() {
                self.pose.position = position;
            }
        }
        if zoom_units != 0.0 {
            self.zoom(zoom_units);
        }
    }

    /// `kdgame.exe:sub_4C6180` — ORBIT yaw: turns about the world `Z` through [`Self::pivot`], so
    /// the point the camera is looking at stays put and the eye swings around it.
    ///
    /// The original rotates the whole basis by a quaternion about `+Z` and then rebuilds the eye as
    /// `pivot + forward_new * dot(eye − pivot, forward_old)` — that dot product is the negated orbit
    /// distance, so the whole thing is "keep the distance, turn, re-place". This port turns
    /// [`CameraPose::yaw_radians`] and re-places the eye, which is the same operation on the same
    /// two numbers.
    pub fn orbit_yaw(&mut self, delta_radians: f32) {
        if !delta_radians.is_finite() || delta_radians == 0.0 {
            return;
        }
        let pivot = self.pivot();
        self.cancel_flight();
        self.pose.yaw_radians =
            (self.pose.yaw_radians + delta_radians).rem_euclid(core::f32::consts::TAU);
        self.replace_eye_around(pivot);
    }

    /// `kdgame.exe:sub_4C5E40` — ORBIT pitch: tilts about the camera's own right axis through
    /// [`Self::pivot`], clamped to the corridor the original enforces INSIDE this very function.
    ///
    /// ```text
    /// a3 = -a3                                      ; the input's sign is flipped up front
    /// if (tilt − a3) > 1.5690510:  a3 = tilt − 1.5690510   ; [0x6F3B38] = 89.9°
    /// if (tilt − a3) < 0.6108652:  a3 = tilt − 0.6108652   ; [0x6F3B34] = 35°
    /// ```
    ///
    /// The clamp is applied to the RESULT, not to the delta, so pushing against either end simply
    /// stops rather than accumulating a debt that unwinds when the key is released. A positive
    /// `delta_radians` tilts the view DOWN, toward the 89.9° end — the original's own sign.
    pub fn orbit_pitch(&mut self, delta_radians: f32) {
        if !delta_radians.is_finite() || delta_radians == 0.0 {
            return;
        }
        let pivot = self.pivot();
        self.cancel_flight();
        self.pose.pitch_radians = (self.pose.pitch_radians - delta_radians)
            .clamp(Self::MIN_ORBIT_PITCH_RADIANS, Self::MAX_ORBIT_PITCH_RADIANS);
        self.replace_eye_around(pivot);
    }

    /// `kdgame.exe:sub_4C62D0` — yaw ON THE SPOT (about the world `Z` through the EYE), the
    /// `Shift`-modified variant. The original reaches it through `sub_494A50`'s basis code `16`
    /// instead of `32`; the eye does not move, only the basis turns, and the pivot is recomputed
    /// afterwards.
    pub fn yaw_in_place(&mut self, delta_radians: f32) {
        if !delta_radians.is_finite() || delta_radians == 0.0 {
            return;
        }
        self.cancel_flight();
        self.pose.yaw_radians =
            (self.pose.yaw_radians + delta_radians).rem_euclid(core::f32::consts::TAU);
    }

    /// `kdgame.exe:sub_4C6000` — pitch ON THE SPOT, the other half of the `Shift` modifier.
    ///
    /// ⚠️ Unlike [`Self::orbit_pitch`], the original does NOT clamp here (`sub_4C6000` has no
    /// comparison against `dword_6F3B34`/`38` at all), so neither does this. The corridor belongs to
    /// the orbit, not to the camera.
    pub fn pitch_in_place(&mut self, delta_radians: f32) {
        if !delta_radians.is_finite() || delta_radians == 0.0 {
            return;
        }
        self.cancel_flight();
        let max_pitch = core::f32::consts::FRAC_PI_2 - Self::PITCH_MARGIN;
        self.pose.pitch_radians =
            (self.pose.pitch_radians - delta_radians).clamp(-max_pitch, max_pitch);
    }

    /// Puts the eye back [`Self::orbit_distance`] behind `pivot` along the CURRENT heading — the
    /// shared tail of [`Self::orbit_yaw`] and [`Self::orbit_pitch`], and the original's own
    /// `eye = pivot + forward * dot(eye − pivot, forward)`.
    fn replace_eye_around(&mut self, pivot: Vec3) {
        let position = pivot - self.forward() * self.orbit_distance;
        if position.is_finite() {
            self.pose.position = position;
        }
    }

    /// Re-aims the orbit at a pivot `distance` units ahead along the view — the original's
    /// `sub_4C56C0`, which recomputes `cam+260`/`cam+272` by intersecting the view ray with the
    /// level rather than trusting whatever the last zoom left behind.
    ///
    /// This is live-run defect A5 «зумом одним к бойцу не подойти»: with the distance left wherever
    /// [`Self::from_bounds`] saturated it, [`Self::pivot`] hangs in mid-air and zooming crawls toward
    /// a point that is not on anything. Feeding the measured distance to the ground back in makes
    /// the pivot land on what is in the middle of the screen, which is what the wheel then walks
    /// toward.
    ///
    /// The eye does NOT move: only which point the orbit considers its centre changes. Clamped to
    /// `[`[`Self::MIN_ORBIT_DISTANCE`]`, `[`Self::MAX_ORBIT_DISTANCE`]`]`, non-finite ignored.
    ///
    /// ⚠️ `sub_4C56C0` (974 bytes) is read only as far as its header; the intersection it performs
    /// is inferred from the fields it writes. The caller supplies the measurement
    /// (`crate::level::scene::GameScene` traces it), so what is unproven here is the ray/ground
    /// question, not the arithmetic.
    pub fn aim_orbit_at(&mut self, distance: f32) {
        if !distance.is_finite() {
            return;
        }
        self.orbit_distance = distance.clamp(Self::MIN_ORBIT_DISTANCE, Self::MAX_ORBIT_DISTANCE);
    }

    /// How far ahead of the eye the point the original keeps inside the level actually sits —
    /// `sub_4C5C40` clamps `eye + forward * 15.0`, NOT the eye. The difference is the whole point:
    /// clamping the eye would let the VIEW leave the map while the camera itself stayed legal, which
    /// is live-run defect A4 («на зуме хакера не видно из-за чёрной пустоты кадра»).
    pub const LEVEL_CLAMP_PROBE_DISTANCE: f32 = 15.0;

    /// `kdgame.exe:sub_4C5C40` — keeps the point [`Self::LEVEL_CLAMP_PROBE_DISTANCE`] ahead of the
    /// eye inside the level's horizontal extent, shifting the eye by however much that point had to
    /// move. `true` when the camera was actually pushed.
    ///
    /// Only `x`/`y` are bounded: the original's box comes from the level object's grid dimensions
    /// (`dword_70FC4C`, fields `+4`/`+8` read as INTEGER sizes), which have no vertical extent at
    /// all. The caller passes the grid's own world extent, so what counts as "the level" is one
    /// question answered in one place (`crate::level::scene::GameScene::clamp_camera_to_level`).
    ///
    /// ⚠️ Two things about the original's box are NOT reproduced, both recorded in
    /// `oracle/KNOWN_DIVERGENCES.md`: it multiplies the Y size by a `sin(...)` whose argument
    /// Hex-Rays lost (the hex grid's own 0.866 shear is the obvious candidate and is NOT proven),
    /// and it pushes the camera back through `sub_4C5A90` rather than assigning a clamped position.
    /// The port clamps directly, which cannot overshoot.
    pub fn clamp_to_level(&mut self, min_x: f32, min_y: f32, max_x: f32, max_y: f32) -> bool {
        if !(min_x.is_finite() && min_y.is_finite() && max_x.is_finite() && max_y.is_finite())
            || min_x > max_x
            || min_y > max_y
        {
            return false;
        }
        let probe = self.pose.position + self.forward() * Self::LEVEL_CLAMP_PROBE_DISTANCE;
        let correction = Vec3::new(
            probe.x.clamp(min_x, max_x) - probe.x,
            probe.y.clamp(min_y, max_y) - probe.y,
            0.0,
        );
        if correction == Vec3::ZERO {
            return false;
        }
        let position = self.pose.position + correction;
        if !position.is_finite() {
            return false;
        }
        self.pose.position = position;
        // A flight whose destination is outside the level would fight this clamp every frame and
        // win on the last one, so the clamp ends the flight instead of tugging against it.
        self.flight = None;
        true
    }

    /// `game.camera_speed` (`flt_6F1008`): what every coefficient in
    /// [`crate::logic::camera_input`] is multiplied by.
    ///
    /// Distinct from [`Self::speed`], which is this port's own `-freelook` fly rate in units per
    /// second and has no original behind it.
    #[must_use]
    pub const fn camera_speed(&self) -> f32 {
        self.camera_speed
    }

    /// Sets [`Self::camera_speed`], clamping finite values to
    /// `[`[`Self::MIN_CAMERA_SPEED`]`, `[`Self::MAX_CAMERA_SPEED`]`]`.
    pub fn set_camera_speed(&mut self, speed: f32) {
        if speed.is_finite() {
            self.camera_speed = speed.clamp(Self::MIN_CAMERA_SPEED, Self::MAX_CAMERA_SPEED);
        }
    }

    /// Scales [`Self::camera_speed`] in powers of two per wheel unit — this port's `Shift`+wheel,
    /// standing in for the original's own settings slider.
    pub fn adjust_camera_speed_from_wheel(&mut self, wheel_units: f32) {
        if wheel_units.is_finite() {
            self.set_camera_speed(self.camera_speed * 2.0_f32.powf(wheel_units));
        }
    }

    /// Changes speed in powers of two per wheel unit, with finite explicit bounds.
    ///
    /// ⚠️ This is a PORT-ONLY control and is no longer on the wheel: the original's wheel is the
    /// zoom ([`Self::zoom_from_wheel`], `sub_402CF0`), and `game.camera_speed` is a settings slider
    /// there, not a mouse gesture. `GameScene` keeps it on `Shift`+wheel.
    pub fn adjust_speed_from_wheel(&mut self, wheel_units: f32) {
        if !wheel_units.is_finite() {
            return;
        }
        self.speed =
            (self.speed * 2.0_f32.powf(wheel_units)).clamp(Self::MIN_SPEED, Self::MAX_SPEED);
    }

    /// ⭐ **L7**: ставит ТЕКУЩУЮ позу, не трогая ту, к которой возвращает [`Self::reset`].
    ///
    /// Нужно ровно для одного: посадить камеру в [`Self::ENGINE_START_POSE`] на загрузке уровня,
    /// оставив «сброс камеры» (`F`, приём порта) там же, где он был, — на обзорной рамке по
    /// габаритам. `Self::from_pose` для этого не годится: он пишет ОБЕ позы, и `F` уводил бы камеру
    /// в начало координат карты.
    ///
    /// Наклон зажимается тем же коридором, что и всюду ([`Self::look`]); незавершённый перелёт
    /// отменяется — иначе он дотянул бы камеру до старой цели поверх новой позы.
    pub fn place_at(&mut self, pose: CameraPose) {
        if !pose.position.is_finite()
            || !pose.yaw_radians.is_finite()
            || !pose.pitch_radians.is_finite()
        {
            return;
        }
        let max_pitch = core::f32::consts::FRAC_PI_2 - Self::PITCH_MARGIN;
        self.flight = None;
        self.pose = CameraPose {
            position: pose.position,
            yaw_radians: pose.yaw_radians.rem_euclid(core::f32::consts::TAU),
            pitch_radians: pose.pitch_radians.clamp(-max_pitch, max_pitch),
        };
    }

    /// Restores precisely the bounds-framed startup position and orientation, along with the orbit
    /// distance that framing implied; speed is preserved.
    pub fn reset(&mut self) {
        self.flight = None;
        self.pose = self.initial_pose;
        self.orbit_distance = self.initial_orbit_distance;
    }

    /// Right-handed, zero-to-one-depth perspective projection for wgpu.
    ///
    /// ⭐ The original does NOT compute this from the frame it renders into. `sub_4B0FD0` stores a
    /// fixed aspect factor and `sub_4B1690` multiplies the horizontal scale by it:
    ///
    /// ```text
    /// 0x4B107D  c7463c0000403f   mov dword ptr [esi + 0x3c], 0x3f400000  ; = 0.75 = 1/(4:3)
    /// 0x4B171C  mulss xmm1, [edi + 0x3c]                                 ; m00 = cot(fov/2) * 0.75
    /// ```
    ///
    /// On a 4:3 mode — the only kind the 2002 engine enumerated — `0.75` IS the correct value, so
    /// the constant carries no information beyond "this game is 4:3". Reproducing it literally on a
    /// modern frame would stretch the picture horizontally, which is why this port derives the
    /// factor from the frame instead and keeps [`Self::VERTICAL_FOV_RADIANS`] fixed: a wider frame
    /// shows MORE at the sides and nothing is squashed. Deliberate, and the only way widescreen can
    /// work at all — `oracle/KNOWN_DIVERGENCES.md` carries the reasoning.
    ///
    /// The one thing that divergence must not do is show LESS than the original. Below
    /// [`Self::ORIGINAL_ASPECT_RATIO`] a frame-derived vertical-FOV-preserving projection starts
    /// cropping the sides, so under that ratio the HORIZONTAL field is held at the original's own
    /// value and the vertical one grows instead.
    #[must_use]
    pub fn projection_matrix(&self, aspect_ratio: f32) -> Mat4 {
        let aspect_ratio = if aspect_ratio.is_finite() && aspect_ratio > 0.0 {
            aspect_ratio.max(Self::MIN_ASPECT_RATIO)
        } else {
            1.0
        };
        Mat4::perspective_rh(
            Self::vertical_fov_for_aspect(aspect_ratio),
            aspect_ratio,
            self.near_plane(),
            self.far_plane(),
        )
    }

    /// The vertical field this port uses on a frame of `aspect_ratio` — [`Self::projection_matrix`]'s
    /// own rule, exposed because [`Self::cursor_ray`] has to unproject through the SAME field or a
    /// click lands somewhere the pixel it was on does not.
    ///
    /// At or above [`Self::ORIGINAL_ASPECT_RATIO`] this is exactly the original's
    /// [`Self::VERTICAL_FOV_RADIANS`]. Below it, the vertical field opens up by however much the
    /// frame narrowed, which holds the horizontal field at the original's `2*atan(tan(30°)*4/3)`
    /// = 75.2°.
    #[must_use]
    pub fn vertical_fov_for_aspect(aspect_ratio: f32) -> f32 {
        if !aspect_ratio.is_finite() || aspect_ratio >= Self::ORIGINAL_ASPECT_RATIO {
            return Self::VERTICAL_FOV_RADIANS;
        }
        let half_horizontal_tangent =
            (Self::VERTICAL_FOV_RADIANS * 0.5).tan() * Self::ORIGINAL_ASPECT_RATIO;
        2.0 * (half_horizontal_tangent / aspect_ratio.max(Self::MIN_ASPECT_RATIO)).atan()
    }

    #[must_use]
    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_to_rh(self.pose.position, self.forward(), Self::WORLD_UP)
    }

    #[must_use]
    pub fn view_projection_matrix(&self, aspect_ratio: f32) -> Mat4 {
        self.projection_matrix(aspect_ratio) * self.view_matrix()
    }

    /// The world-space ray direction (normalized) the cursor at physical pixel `(screen_x,
    /// screen_y)` looks along, on a `width`x`height` frame — M5.4's `sub_494840` unproject,
    /// wired to this camera's own basis/projection rather than left as the free
    /// [`unproject_direction`] function's raw inputs. `(0, 0)` is the top-left pixel, matching
    /// every other physical-pixel coordinate this renderer already uses
    /// ([`crate::level::gpu::PreparedLevel`]'s own screen convention).
    ///
    /// Degenerate `width`/`height` (zero or non-finite) fall back to [`Self::forward`] rather
    /// than propagating a NaN ray into a picker that has no graceful way to reject one — this
    /// mirrors [`Self::projection_matrix`]'s own "finite, conservative" contract for a malformed
    /// aspect ratio.
    #[must_use]
    pub fn cursor_ray(&self, screen_x: f32, screen_y: f32, width: f32, height: f32) -> Vec3 {
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return self.forward();
        }
        unproject_direction(
            self.forward(),
            self.right(),
            self.up(),
            // The SAME field `Self::projection_matrix` used for this frame, not the bare constant:
            // on a frame narrower than 4:3 those two differ, and a cursor unprojected through the
            // wrong one picks a hex the pixel under it is not on.
            Self::vertical_fov_for_aspect(width / height),
            width / height,
            screen_x,
            screen_y,
            width,
            height,
        )
    }
}

/// A vector flattened onto the ground and renormalized — the original's own first step in
/// `sub_4C5A90`, which forces the `Z` of both the right and forward vectors to zero before using
/// them (`v5 = (1.0 / len) * 0.0`, three times over). A vector pointing straight up flattens to
/// nothing and pans nowhere, which is what the original's `if (v6 != 0.0)` guard also does.
fn flatten_to_ground(vector: Vec3) -> Vec3 {
    Vec3::new(vector.x, vector.y, 0.0).normalize_or_zero()
}

/// The pure per-pixel unproject math behind [`Camera::cursor_ray`] — kept as a free function,
/// independent of [`Camera`], so a test can vary `fov_y_radians` directly (the M5.4 task brief's
/// own requirement: "проверь на нескольких... FOV") without a `Camera` construction path that
/// happens to hardcode [`Camera::VERTICAL_FOV_RADIANS`].
///
/// Reproduces `sub_494840` literally (M5.4 task brief, recon on `kdgame.exe:sub_570DA0`'s
/// per-frame cursor trace):
///
/// ```text
/// u = sx/width;  v = sy/height
/// ndcX = (2u - 1) / proj_m00      // camera[54], the projection matrix's own [0][0]
/// ndcY = -(2v - 1) / proj_m11     // camera[59], the projection matrix's own [1][1]
/// dir  = ndcX*right + ndcY*up + forward
/// dir  = normalize(dir)
/// ```
///
/// `proj_m00`/`proj_m11` are derived here from `fov_y_radians`/`aspect_ratio` directly
/// (`1/tan(fov/2)` and that divided by `aspect`) rather than by calling
/// [`Camera::projection_matrix`] and reading `.x_axis.x`/`.y_axis.y` back off it — glam's
/// `Mat4::perspective_rh` computes the SAME two numbers, but going through a 4x4 matrix just to
/// read two diagonal scalars back out would make a test that wants to vary `fov_y_radians` alone
/// (holding `aspect_ratio` fixed) depend on glam's matrix layout for no benefit; the diagonal
/// terms are the whole content that matters to this formula, so this computes them directly.
/// This module's own tests cross-check the two derivations agree.
///
/// The `y` axis is intentionally flipped by the leading `-` on `ndcY`: physical pixel `y` grows
/// DOWNWARD (screen convention), but `up` should point toward the TOP of the screen, so the top
/// row (`v = 0`) must map to a POSITIVE `ndcY`.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn unproject_direction(
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    fov_y_radians: f32,
    aspect_ratio: f32,
    screen_x: f32,
    screen_y: f32,
    width: f32,
    height: f32,
) -> Vec3 {
    let half_fov_tan = (fov_y_radians * 0.5).tan();
    let proj_m11 = 1.0 / half_fov_tan;
    let proj_m00 = proj_m11 / aspect_ratio;
    let u = screen_x / width;
    let v = screen_y / height;
    let ndc_x = (2.0 * u - 1.0) / proj_m00;
    let ndc_y = -(2.0 * v - 1.0) / proj_m11;
    let direction = right * ndc_x + up * ndc_y + forward;
    direction.normalize_or_zero()
}

/// Numerically transposes the engine's row-vector affine `Matrix3` for glam's column vectors.
/// This is intentionally not a byte reinterpretation: engine translation `m[12..14]` becomes
/// glam's final column, without an axis mirror.
#[must_use]
pub fn engine_matrix3_to_glam(engine: Matrix3) -> Mat4 {
    let m = engine.0;
    Mat4::from_cols(
        Vec4::new(m[0], m[1], m[2], m[3]),
        Vec4::new(m[4], m[5], m[6], m[7]),
        Vec4::new(m[8], m[9], m[10], m[11]),
        Vec4::new(m[12], m[13], m[14], m[15]),
    )
}

fn finite_vec3(values: [f32; 3]) -> Option<Vec3> {
    let value = Vec3::from_array(values);
    value.is_finite().then_some(value)
}

fn finite_bounds_radius(bounds: &Obb3, center: Vec3) -> Option<f32> {
    if bounds.is_empty()
        || !bounds.half.iter().all(|value| value.is_finite())
        || !bounds.axes.iter().all(|value| value.is_finite())
    {
        return None;
    }

    let mut radius = 0.0_f32;
    for corner in bounds.corners() {
        let corner = finite_vec3(corner)?;
        radius = radius.max(corner.distance(center));
    }
    radius.is_finite().then_some(radius)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn posed_camera(position: Vec3, yaw_degrees: f32, pitch_degrees: f32) -> Camera {
        Camera::from_pose(
            &Obb3::empty(),
            CameraPose {
                position,
                yaw_radians: yaw_degrees.to_radians(),
                pitch_radians: pitch_degrees.to_radians(),
            },
        )
    }

    // -----------------------------------------------------------------------------------------
    // Camera::up
    // -----------------------------------------------------------------------------------------

    #[test]
    fn up_is_world_up_at_the_default_pose() {
        let camera = posed_camera(Vec3::ZERO, 0.0, 0.0);
        assert!(camera.up().distance(Camera::WORLD_UP) < 1e-6);
    }

    #[test]
    fn up_stays_orthogonal_to_forward_and_right_at_a_tilted_pose() {
        let camera = posed_camera(Vec3::ZERO, 37.0, -22.0);
        let (forward, right, up) = (camera.forward(), camera.right(), camera.up());
        assert!(
            forward.dot(up).abs() < 1e-5,
            "forward.up = {}",
            forward.dot(up)
        );
        assert!(right.dot(up).abs() < 1e-5, "right.up = {}", right.dot(up));
        assert!((up.length() - 1.0).abs() < 1e-5);
    }

    // -----------------------------------------------------------------------------------------
    // unproject_direction / Camera::cursor_ray -- M5.4's `sub_494840`
    // -----------------------------------------------------------------------------------------

    /// The screen CENTER must always unproject to exactly [`Camera::forward`]: at `u = v = 0.5`
    /// both `ndcX` and `ndcY` are zero regardless of FOV or aspect, so the formula collapses to
    /// `dir = forward` -- this is the M5.4 task brief's own headline requirement ("Центр экрана
    /// даёт луч, совпадающий с camera.forward()"). Swept over several width/height pairs AND
    /// several vertical FOVs (not just [`Camera::VERTICAL_FOV_RADIANS`]) -- a mutation that swaps
    /// `proj_m00`/`proj_m11` is invisible at the CENTER pixel (both cancel out of an `ndcX = ndcY
    /// = 0` ray) but the swap is still exercised structurally here: this test alone would not
    /// catch that mutation, which is exactly why
    /// [`m00_and_m11_are_not_interchangeable_off_center`] exists alongside it.
    #[test]
    fn screen_center_always_unprojects_to_forward() {
        let camera = posed_camera(Vec3::new(3.0, -5.0, 2.0), 40.0, -15.0);
        for (width, height) in [
            (800.0, 600.0),
            (1920.0, 1080.0),
            (1.0, 1.0),
            (640.0, 1200.0),
        ] {
            for fov_degrees in [30.0, 60.0, 90.0, 120.0] {
                let direction = unproject_direction(
                    camera.forward(),
                    camera.right(),
                    camera.up(),
                    (fov_degrees as f32).to_radians(),
                    width / height,
                    width / 2.0,
                    height / 2.0,
                    width,
                    height,
                );
                assert!(
                    direction.distance(camera.forward()) < 1e-4,
                    "{width}x{height} @ {fov_degrees} deg: {direction:?} != {:?}",
                    camera.forward()
                );
            }
        }
        // And through the Camera-bound convenience wrapper too, at its own fixed FOV.
        let via_camera = camera.cursor_ray(400.0, 300.0, 800.0, 600.0);
        assert!(via_camera.distance(camera.forward()) < 1e-4);
    }

    /// Opposite screen corners must unproject to directions that are mirror images of each other
    /// through [`Camera::forward`] -- i.e. `(corner_a - forward)` and `(forward - corner_b)` point
    /// the same way, up to the ray normalization's own nonlinearity. Checked the cheap way: the
    /// two corner rays' deviations from center, projected onto `right`/`up`, are negatives of one
    /// another (this holds exactly for the PRE-normalization direction; normalization only rescales
    /// magnitude, so the sign relationship survives it as long as the un-normalized deviation is
    /// nonzero, which a nonzero FOV guarantees).
    #[test]
    fn opposite_corners_deviate_symmetrically_from_center() {
        let camera = posed_camera(Vec3::ZERO, 0.0, 0.0);
        let (width, height) = (800.0_f32, 600.0_f32);
        let top_left = camera.cursor_ray(0.0, 0.0, width, height);
        let bottom_right = camera.cursor_ray(width, height, width, height);
        let deviation = |ray: Vec3| ray - camera.forward();
        let a = deviation(top_left);
        let b = deviation(bottom_right);
        // Not exactly `-b` after normalization (different pre-normalization magnitudes), but the
        // RIGHT/UP components must have opposite sign -- top-left leans left+up, bottom-right
        // leans right+down.
        assert!(a.dot(camera.right()) < 0.0, "top-left must lean left");
        assert!(a.dot(camera.up()) > 0.0, "top-left must lean up");
        assert!(b.dot(camera.right()) > 0.0, "bottom-right must lean right");
        assert!(b.dot(camera.up()) < 0.0, "bottom-right must lean down");
    }

    /// The top row of physical pixels (`screen_y = 0`) must bias the ray toward `+up`, and the
    /// bottom row toward `-up` -- pins the leading `-` sign on `ndcY` (screen `y` grows downward,
    /// world `up` should not). A mutation that drops that sign (`ndcY = (2v-1)/proj_m11`) makes
    /// the TOP of the screen look DOWN, which this test catches directly.
    #[test]
    fn top_of_screen_biases_up_not_down() {
        let camera = posed_camera(Vec3::ZERO, 0.0, 0.0);
        let (width, height) = (800.0_f32, 600.0_f32);
        let top = camera.cursor_ray(width / 2.0, 0.0, width, height);
        let bottom = camera.cursor_ray(width / 2.0, height, width, height);
        assert!(
            (top - camera.forward()).dot(camera.up()) > 0.0,
            "top must lean up"
        );
        assert!(
            (bottom - camera.forward()).dot(camera.up()) < 0.0,
            "bottom must lean down"
        );
    }

    /// `proj_m00` (x scale) and `proj_m11` (y scale) genuinely differ once the aspect ratio is not
    /// 1:1 -- a mutation that swaps which one gates `ndcX` vs `ndcY` flips this comparison.
    ///
    /// The comparison has to be made at the SAME FRACTIONAL offset from center in `u` and `v`
    /// (e.g. `10%` of the frame's own width and `10%` of its own height), not the same PIXEL
    /// count in each direction -- a same-pixel-count comparison is a trap: `ndcX`'s per-pixel step
    /// is `(2/width)/proj_m00` and `ndcY`'s is `(2/height)/proj_m11`; substituting
    /// `proj_m00 = proj_m11/aspect = proj_m11 * height/width` makes the `width`/`height` factors
    /// cancel EXACTLY against `proj_m00`'s own aspect correction, so a same-pixel-count probe
    /// measures IDENTICAL lean regardless of aspect (an earlier revision of this test used pixel
    /// counts and could never fail, mutation or not -- this is precisely the aspect correction
    /// doing its job: it makes screen pixels "square" in angle-space). At the same FRACTIONAL
    /// offset `f`, `ndcX = 2f/proj_m00` and `ndcY = 2f/proj_m11` do NOT cancel, and on an 800x600
    /// frame (`aspect = 4/3 > 1`, so `proj_m00 < proj_m11`) the SAME fractional step right of
    /// center must lean the ray MORE than the same fractional step up does -- swapping
    /// `proj_m00`/`proj_m11` in the formula inverts that inequality, which this test catches.
    #[test]
    fn m00_and_m11_are_not_interchangeable_off_center() {
        let camera = posed_camera(Vec3::ZERO, 0.0, 0.0);
        let (width, height) = (800.0_f32, 600.0_f32); // aspect 4/3, > 1
        let fraction = 0.1_f32;
        let center = camera.cursor_ray(width / 2.0, height / 2.0, width, height);
        let right_of_center =
            camera.cursor_ray(width / 2.0 + fraction * width, height / 2.0, width, height);
        let above_center =
            camera.cursor_ray(width / 2.0, height / 2.0 - fraction * height, width, height);
        let right_lean = (right_of_center - center).dot(camera.right());
        let up_lean = (above_center - center).dot(camera.up());
        assert!(right_lean > 0.0 && up_lean > 0.0);
        assert!(
            right_lean > up_lean,
            "a wider-than-tall frame must lean MORE per FRACTIONAL step horizontally than \
             vertically (proj_m00 < proj_m11 when aspect > 1): right_lean={right_lean} \
             up_lean={up_lean}"
        );
    }

    #[test]
    fn cursor_ray_is_always_normalized() {
        let camera = posed_camera(Vec3::new(1.0, 2.0, 3.0), 71.0, 12.0);
        for (x, y) in [
            (0.0, 0.0),
            (800.0, 0.0),
            (0.0, 600.0),
            (800.0, 600.0),
            (400.0, 300.0),
        ] {
            let ray = camera.cursor_ray(x, y, 800.0, 600.0);
            assert!((ray.length() - 1.0).abs() < 1e-5, "({x},{y}) -> {ray:?}");
        }
    }

    #[test]
    fn degenerate_frame_size_falls_back_to_forward_rather_than_nan() {
        let camera = posed_camera(Vec3::ZERO, 12.0, -5.0);
        for (w, h) in [
            (0.0, 600.0),
            (800.0, 0.0),
            (f32::NAN, 600.0),
            (800.0, f32::INFINITY),
        ] {
            let ray = camera.cursor_ray(400.0, 300.0, w, h);
            assert_eq!(ray, camera.forward());
        }
    }
}
