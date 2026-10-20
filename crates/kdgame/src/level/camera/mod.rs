//! Математика свободной/орбитальной камеры для мира КДР.
//!
//! Оригинал хранит аффинные преобразования построчными матрицами для векторов-строк; порт — столбцовые
//! матрицы `glam`, поэтому конверсия — явное транспонирование.

use crate::data::Assets;
use glam::{Mat4, Vec3, Vec4};
use vis::algebra::Matrix3;
use vis_mesh::geometry::Obb3;

#[cfg(test)]
mod tests;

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

/// Три клип-плоскости из `Scripts/camera.txt` ≙ структура `0x70E784..0x70E78C`, которую заполняет
/// `sub_4B12D0` ({ДИЗ}): дефолты `0.1 / 1.0 / 420.0`, затем РОВНО три ключа
/// (`near-clip-plane-person` → `[0]`, `near-clip-plane-free` → `[1]`, `far-clip-plane` → `[2]`):
/// пары в карту (`sub_406E40`), значение `boost::lexical_cast<float>` (`sub_41B580`), повтор ключа
/// — побеждает последний. Читают ленивые аксессоры по флагу `0x70E790` (каждый дёргает `sub_4B12D0`
/// один раз):
///
/// | аксессор    | поле              | потребители                                                        |
/// |-------------|-------------------|--------------------------------------------------------------------|
/// | `sub_4B1770`| far `[2]`         | skybox `sub_413E40` (куб `far/√3·0.99`), пайплайн `sub_497000`     |
/// | `sub_4B17D0`| near-free `[1]`   | `{ДИЗ 0x4C54A0}` — ТОЛЬКО конструктор `FreeCameraStrategy`         |
/// | `sub_4B1830`| near-person `[0]` | пайплайн `sub_497000` (проекция `sub_494B30`)                     |
///
/// `sub_493670` ставит `FreeCameraStrategy` (живой режим), её ctor `{ДИЗ 0x4C54A0}` перестраивает
/// проекцию (`sub_4B1690`) с near-free; режим «глаз» (`PersonBoneCameraStrategy`) near не трогает
/// (база `sub_4B1630` → `sub_4B0FD0`): person. У порта [`Camera::near_plane`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipPlanes {
    /// `0x70E784`, ключ `near-clip-plane-person` (дефолт 0.1) — near режима «глаз».
    pub near_person: f32,
    /// `0x70E788`, ключ `near-clip-plane-free` (дефолт 1.0) — near свободной камеры.
    pub near_free: f32,
    /// `0x70E78C`, ключ `far-clip-plane` (дефолт 420.0) — общая far; в КДР-файле 600.0.
    pub far: f32,
}

impl ClipPlanes {
    /// Дефолты `sub_4B12D0` (файла нет, пуст или без ключа). В КДР файл перекрывает только far: 420 → 600.
    pub const DEFAULTS: Self = Self {
        near_person: 0.1,
        near_free: 1.0,
        far: 420.0,
    };

    /// Логический путь ≙ литералу `"scripts/camera.txt"` в `sub_4B12D0`.
    pub const CAMERA_TXT_LOGICAL_PATH: &str = "Scripts/camera.txt";

    /// ≙ `sub_4B12D0`, разбор тела файла: пары токенов «ключ значение», матч по ИМЕНИ ключа, чужие
    /// ключи игнорируются, повтор перезаписывает.
    ///
    /// ОТСТУПЛЕНИЕ: нечисловое значение оригинал бросает исключением (`bad_lexical_cast`, `sub_41B580`),
    /// порт ключ игнорирует — падать на опечатке в мод-файле не стоит.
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

    /// ≙ `sub_4B12D0` целиком: файл существует и размер != 0, иначе дефолты; затем [`Self::parse`].
    /// У оригинала чтение ленивое (флаг `0x70E790`, аксессоры `sub_4B1770`/`sub_4B17D0`/`sub_4B1830`);
    /// порт применяет файл при загрузке сцены.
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

/// Камера со свободным полётом в мире `+Z`-вверх, `+Y`-вперёд, нацеленная на габариты уровня.
///
/// Камера оригинала ОРБИТАЛЬНАЯ: точка вращения (`cam+260`) и расстояние (`cam+272`), зум — смена
/// расстояния (`sub_4C63D0`). Порт хранит `yaw`/`pitch` плюс [`Self::orbit_distance`]; pivot всегда
/// `eye + forward*distance` и выводится ([`Self::pivot`]): второго источника истины нет.
#[derive(Debug, Clone)]
pub struct Camera {
    pose: CameraPose,
    initial_pose: CameraPose,
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    bounds_radius: f32,
    speed: f32,
    /// Расстояние глаза до точки вращения: `cam+272` (`sub_4C5A90` пересчитывает как `|eye − pivot|`,
    /// `sub_4C63D0` зажимает в `[7, 40]`).
    orbit_distance: f32,
    /// Что [`Self::reset`] возвращает в [`Self::orbit_distance`].
    initial_orbit_distance: f32,
    /// Текущий перелёт, если есть ([`Self::fly_to`]).
    flight: Option<CameraFlight>,
    /// Текущий пролёт по ключам `.cameras`, если есть ([`Self::play_spline`]).
    spline: Option<CameraSpline>,
    /// РЕЖИМ камеры: `Some(body)` — режим `2`, `PersonBoneCameraStrategy` на `view_bone` тела.
    /// Оригинал хранит объект стратегии (`cam+264`) и сверяет вид `*(*(cam+76) - 4) == 2`
    /// (`sub_56FF10`, `sub_445B70`); у порта режим — индекс тела. Пока `Some`, позу пишет ТОЛЬКО
    /// [`Self::set_person_pose`]: ввод и перелёт пропускаются (`sub_402CF0` уводит режим `2` в
    /// `sub_4B8410`/`sub_4B8460`, `sub_4B84E0` каждый кадр пересобирает базис из кости).
    attached_body: Option<usize>,
    /// Наклон от мыши в режиме `2` — поле `+0x10C` `PersonBoneCameraStrategy`, писатель `sub_4B8410`
    /// ([`Self::add_person_pitch`]). Обнуляется при входе в режим: объект стратегии создаётся заново.
    person_pitch: f32,
    /// Поворот в режиме `2`, поле `+0x110`, писатель `sub_4B8460` ([`Self::add_person_yaw`]).
    person_yaw: f32,
    /// `game.camera_speed` — множитель на каждой строке `sub_402CF0` ([`Self::camera_speed`]).
    camera_speed: f32,
    /// Клип-плоскости ≙ структура `0x70E784` (`sub_4B12D0`, [`ClipPlanes`]); до применения файла —
    /// дефолты оригинала, сцена применяет файл при загрузке ([`Self::set_clip_planes`]).
    clip_planes: ClipPlanes,
}

/// Камера в пролёте между двумя позами — трек `Cameraman` (`sub_4C65B0`), сведённый к одному
/// отрезку, который строит `Cameraman::MoveTo`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CameraFlight {
    from: CameraPose,
    destination: CameraPose,
    duration_seconds: f32,
    elapsed_seconds: f32,
}

/// Пролёт по ключам `.cameras` ≙ трек `Cameraman`, который ставит `sub_4C65B0` (зовёт его
/// `PoL::CamSplineAct` через `sub_494740`): ключи файла как есть, впереди ключ ТЕКУЩЕЙ позы на
/// `t = −0.1`, позади ключ «выровненной» конечной позы на `последний + 0.05`; часы с `−0.1`.
#[derive(Debug, Clone, PartialEq)]
struct CameraSpline {
    keys: crate::data::level::keyanim::KeyTracks,
    clock: f32,
    end: f32,
}

impl Camera {
    pub const WORLD_UP: Vec3 = Vec3::Z;
    pub const VERTICAL_FOV_RADIANS: f32 = core::f32::consts::FRAC_PI_3;
    /// `near-clip-plane-person` из `Scripts/camera.txt` ([`ClipPlanes`]); боевой near — [`Self::near_plane`].
    /// Здесь остаётся нижней рамкой стартового обзора [`Self::from_bounds`] (`* 4.0`).
    pub const NEAR_PLANE: f32 = 0.1;
    /// Умолчание `camera.freelook_speed_min` ([`crate::core::tuning`]); в игре — `tuning()`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const MIN_SPEED: f32 = crate::core::tuning::Tuning::DEFAULT
        .camera
        .freelook_speed_min;
    /// Умолчание `camera.freelook_speed_max` ([`crate::core::tuning`]).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const MAX_SPEED: f32 = crate::core::tuning::Tuning::DEFAULT
        .camera
        .freelook_speed_max;
    /// Умолчание `camera.freelook_speed_initial` ([`crate::core::tuning`]).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const INITIAL_SPEED: f32 = crate::core::tuning::Tuning::DEFAULT
        .camera
        .freelook_speed_initial;
    /// Обзор сверху намеренно не зависит от локального преобразования уровня: камера смотрит по `+Y`
    /// горизонтально и вниз на центр статических габаритов.
    pub const INITIAL_PITCH_RADIANS: f32 = -core::f32::consts::FRAC_PI_6;
    /// Поза, с которой камера ОРИГИНАЛА начинает существовать: глаз в начале координат, взгляд по
    /// `+X` и на 45° вниз.
    ///
    /// `{ДИЗ}` `sub_4B0FD0` (`0x4B0FD0`) из конструктора камеры `{ДИЗ} 0x4936CD lea ecx, [esi +
    /// 0x18]; call 0x4B0FD0` на подобъект позы (первые три `float` — глаз для `Cameraman::MoveTo`,
    /// `sub_494300`, `this+6..8`):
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
    /// У `sub_4B0FD0` два вызывающих (`sub_493670` камеры, `sub_4B1630` `CameraStrategy`); камера
    /// живёт в `GraphPipe+60`, собираемом ОДИН раз на запуск (`Shell` ctor `sub_4AE070` →
    /// `sub_4ADEF0` → `sub_495870`): сторону первого `camfocus` решает эта поза (заход = «выделить
    /// бойца и навести за `0.2 с`»: `GameFormImp` слот 2, `sub_569F30`, состояние `0`: `sub_56B0E0`
    /// и `Cameraman` слот 2 с `0x3E4CCCCD`; `sub_4939E0` берёт азимут из `цель − глаз`).
    /// ОТСТУПЛЕНИЕ: порт сажает сюда КАЖДЫЙ уровень, оригинал — только первый за запуск. Углы
    /// порта: `yaw = π/2`, `pitch = −π/4`.
    pub const ENGINE_START_POSE: CameraPose = CameraPose {
        position: Vec3::ZERO,
        yaw_radians: core::f32::consts::FRAC_PI_2,
        pitch_radians: -core::f32::consts::FRAC_PI_4,
    };
    /// Нижняя граница аспекта проекции: не даёт `fov_scale / aspect` переполниться на субнормальных входах.
    pub const MIN_ASPECT_RATIO: f32 = 1.0e-3;
    /// Аспект, к которому жёстко привязана проекция оригинала: `1 / 0.75` = 4:3 (`0x4B107D mov dword ptr
    /// [esi + 0x3c], 0x3f400000`, `0x3F400000` = `0.75f`). Порт его как есть не использует — см.
    /// [`Self::projection_matrix`].
    pub const ORIGINAL_ASPECT_RATIO: f32 = 4.0 / 3.0;
    const PITCH_MARGIN: f32 = 0.001;

    /// Ближний предел орбиты — нижний зажим `sub_4C63D0`: `0x4C6464 movss xmm0, dword ptr [0x684a08]`,
    /// байты `0x684A08` = `00 00 e0 40` = `7.0f`.
    pub const MIN_ORBIT_DISTANCE: f32 = 7.0;
    /// Дальний предел орбиты — верхний зажим той же функции: `0x4C6453 comiss xmm1, dword ptr
    /// [0x68a790]`, байты `0x68A790` = `00 00 20 42` = `40.0f`.
    pub const MAX_ORBIT_DISTANCE: f32 = 40.0;
    /// Куда [`Self::focus_on`] ставит глаз относительно цели: `sub_494300` (`Cameraman::MoveTo`) строит
    /// `eye = point − dir * 11.0`; внутри `[7, 40]`.
    pub const FOCUS_DISTANCE: f32 = 11.0;
    /// Наклон, с которым приходит любой фокус, в знаках порта (минус = вниз): всегда 45° вниз.
    /// Восемь байт `0x689A30` = `00 00 00 40 fb 21 e9 3f` = `(double)(float)(π/4)`; `sub_4939E0` отдаёт
    /// этот ОДИН адрес и в `sinf`, и в `cosf`. Внутри коридора `[35°, 89.9°]`
    /// ([`Self::clamp_pitch_to_orbit_corridor`]).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub const FOCUS_PITCH_RADIANS: f32 = -crate::logic::camera_focus::ELEVATION_RADIANS;
    /// Насколько в ПРОШЛОМ стоит стартовый ключ перелёта (каждый перелёт длиннее номинала).
    ///
    /// `seconds` в `Cameraman::MoveTo` — ВРЕМЯ конечного ключа, не длина пути: трек от `-0.1` до
    /// `seconds`, путь = `seconds + 0.1`; `LookAt(point, 0.2)` летит **0.3 с**.
    ///
    /// ```asm
    /// 0x4C66C2  c70424cdccccbd        mov dword ptr [esp], 0xbdcccccd        ; key the CURRENT pose at t = -0.1
    /// 0x4C6A29  c78704010000cdccccbd  mov dword ptr [edi+0x104], 0xbdcccccd  ; and START the clock at -0.1
    /// 0x4C6CFC  f30f588704010000      addss xmm0, dword ptr [edi + 0x104]    ; clock += dt, every frame
    /// 0x4C6D1A  0f2f45fc              comiss xmm0, dword ptr [ebp - 4]       ; fly while clock < last key
    /// ```
    pub const FLIGHT_START_KEY_SECONDS: f32 = 0.1;
    /// Время ключа обычного `CameraDevice::LookAt` — общее для движка `0x3E4CCCCD` = `0.2`
    /// (`sub_523EA0`, `sub_5500D0`, `sub_52A970`, `sub_52E730`, `sub_5B8B80`, `sub_631EA0`).
    /// Перелёт `0.2 + `[`Self::FLIGHT_START_KEY_SECONDS`]; в [`Self::focus_on`] передавать это (он
    /// сам добавляет запас).
    ///
    /// Слежение (`PoL::CamFollowAct 0x69A9F4` слот 6 = `0x631EA0`) — тот же `0.2`; `0.5`
    /// (`0x3F000000`) — у `PoL::CameraFocusAct 0x69ABDC` слот 5 = `0x633E20` {ДАН} `vtables.tsv`.
    /// Порт ведёт слежение через [`crate::logic::camera_take::EntityTake`] (`0x52AA30`) с периодом
    /// `0.2`.
    ///
    /// ```asm
    /// 0x631EBE  c70424cdcc4c3e   mov dword ptr [esp], 0x3e4ccccd   ; = 0.2f
    /// 0x631EDC  e81f24e6ff       call 0x494300                     ; Cameraman::MoveTo
    /// ```
    pub const LOOK_AT_SECONDS: f32 = 0.2;
    /// Выход из вида «из глаз бойца» (`sub_4942B0`) — `0x3F800000`, путь 1.1 с. Пока не используется:
    /// режима выхода в порту нет, константа лежит рядом с остальными двумя.
    pub const PERSON_CAMERA_EXIT_SECONDS: f32 = 1.0;
    /// Самый крутой наклон орбиты в знаках порта (минус = вниз): `sub_4C5E40` сравнивает с
    /// `dword_6F3B38` (`aa d6 c8 3f`) = `1.5690510` = 89.9°.
    pub const MIN_ORBIT_PITCH_RADIANS: f32 = -1.569_051;
    /// Самый пологий наклон орбиты: другая граница `sub_4C5E40`, `dword_6F3B34` = `aa 61 1c 3f` =
    /// `0.6108652` = 35°.
    pub const MAX_ORBIT_PITCH_RADIANS: f32 = -0.610_865_2;
    /// Шаг одной «зарубки» колеса для [`Self::orbit_distance`] по умолчанию: параметр порта
    /// `camera.wheel_zoom_step` ([`crate::core::tuning`], там же источник); в игре — `tuning()`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const ZOOM_PER_WHEEL_NOTCH: f32 =
        crate::core::tuning::Tuning::DEFAULT.camera.wheel_zoom_step;
    /// Статический инициализатор `game.camera_speed`: `0x6F1008` (`flt_6F1008`) и `0x6F1004`, оба
    /// `1.0f`.
    ///
    /// Игра работает не на нём: отсутствующий ключ берёт дефолт `sub_4908A0` = `1.5`
    /// ([`crate::core::config::DEFAULTS`]), а `sub_402CF0` @ `0x402CF0` на первом тике уровня
    /// перезаписывает оба глобала под защёлкой `byte_6F11BA`:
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
    /// Эта константа — старт без конфига (фикстуры, оффскрин); `GameScene` сразу ставит значение
    /// конфига ([`Self::set_camera_speed`]).
    pub const CAMERA_SPEED_DEFAULT: f32 = 1.0;
    /// Границы [`Self::set_camera_speed`] по умолчанию: параметры порта `camera.camera_speed_min`/`max`
    /// ([`crate::core::tuning`]; у оригинала зажима нет); в игре — `tuning()`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const MIN_CAMERA_SPEED: f32 = crate::core::tuning::Tuning::DEFAULT.camera.camera_speed_min;
    /// Верхняя граница [`Self::MIN_CAMERA_SPEED`].
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const MAX_CAMERA_SPEED: f32 = crate::core::tuning::Tuning::DEFAULT.camera.camera_speed_max;

    /// Рамка наклона в режиме `2` — ровно ±81.0°, симметричная: `sub_4B8410` сравнивает с
    /// `[0x68A374]` и пишет иммедиат `0xBFB4F4AA`, затем с `[0x68A370]` и `0x3FB4F4AA`; байты по
    /// адресам — `±1.4137165546417236`. Не орбитальный коридор `[35°, 89.9°]`
    /// ([`Self::MAX_ORBIT_PITCH_RADIANS`]/[`Self::MIN_ORBIT_PITCH_RADIANS`]) режима `0`: он
    /// несимметричен, у режима `2` зума нет.
    pub const PERSON_PITCH_LIMIT: f32 = 1.413_716_5;

    /// Делитель поворота в режиме `2` — `2π` в виде оригинала: `float` `6.2831853f`, расширенный до
    /// `double`. Восемь байт `0x6849F8` дают `6.2831854820251465`, а не `TAU`: `sub_4B8460` расширяет
    /// сумму (`cvtps2pd`), берёт `fmod` и сжимает (`cvtpd2ps`) — порядок преобразований повторён буквально.
    pub const PERSON_TWO_PI: f64 = std::f32::consts::TAU as f64;

    /// Наводит камеру на `bounds`; пустые, вырожденные и нефинитные габариты дают конечную камеру в начале координат.
    #[must_use]
    pub fn from_bounds(bounds: &Obb3) -> Self {
        let center = finite_vec3(bounds.center).unwrap_or(Vec3::ZERO);
        let bounds_radius = finite_bounds_radius(bounds, center).unwrap_or(1.0).max(1.0);
        // Сфера габаритов на этом расстоянии влезает в вертикальные 60° с небольшим запасом.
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
        // Обзор уровня дальше любой орбиты оригинала, поэтому `orbit_distance` стартует насыщенным у верхней
        // границы; рывка нет: `Self::zoom` двигает глаз на РАЗНИЦУ расстояний.
        let orbit_distance = distance.clamp(Self::MIN_ORBIT_DISTANCE, Self::MAX_ORBIT_DISTANCE);
        Self {
            pose: initial_pose,
            initial_pose,
            bounds_radius,
            speed: crate::core::tuning::tuning().camera.freelook_speed_initial,
            orbit_distance,
            initial_orbit_distance: orbit_distance,
            flight: None,
            spline: None,
            attached_body: None,
            person_pitch: 0.0,
            person_yaw: 0.0,
            camera_speed: Self::CAMERA_SPEED_DEFAULT,
            clip_planes: ClipPlanes::DEFAULTS,
        }
    }

    /// Камера с габаритами и заданной стартовой позой (детерминированные рендер-стенды); нефинитный вход — [`Self::from_bounds`].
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
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const fn pitch_radians(&self) -> f32 {
        self.pose.pitch_radians
    }

    /// Near-плоскость — ветка стратегии оригинала: свободная камера идёт на `near-clip-plane-free`
    /// (`{ДИЗ 0x4C54A0}`: конструктор `FreeCameraStrategy` перестраивает проекцию `sub_4B1690`; стратегию
    /// ставит конструктор камеры `sub_493670`), режим «глаз» (`attached_body`) — на `near-clip-plane-person`
    /// (база `sub_4B1630 → sub_4B0FD0`, пайплайн `sub_497000`). По файлу КДР: 1.0 у свободной, 0.1 у «глаза».
    #[must_use]
    pub fn near_plane(&self) -> f32 {
        if self.attached_body.is_some() {
            self.clip_planes.near_person
        } else {
            self.clip_planes.near_free
        }
    }

    /// Far-плоскость из `Scripts/camera.txt` (`sub_4B1770`, лениво по флагу `0x70E790`): в КДР 600,
    /// дефолт `sub_4B12D0` и отсутствующий файл — 420. Оригинал не масштабирует far по уровню.
    /// Потребители: проекция, потолок выбора курсора, куб skybox `sub_413E40`.
    #[must_use]
    pub fn far_plane(&self) -> f32 {
        self.clip_planes.far
    }

    /// Применяет клип-плоскости из файла (`ClipPlanes::load`) при загрузке сцены; чтение оригинала ленивое (`0x70E790`).
    pub fn set_clip_planes(&mut self, planes: ClipPlanes) {
        self.clip_planes = planes;
    }

    /// Текущие клип-плоскости; переживают пересоздание камеры (как `camera_speed`).
    #[must_use]
    pub const fn clip_planes(&self) -> ClipPlanes {
        self.clip_planes
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const fn bounds_radius(&self) -> f32 {
        self.bounds_radius
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const fn speed(&self) -> f32 {
        self.speed
    }

    /// Скорость движения; конечные значения зажимаются в границы.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn set_speed(&mut self, speed: f32) {
        if speed.is_finite() {
            let camera = &crate::core::tuning::tuning().camera;
            self.speed = speed.clamp(camera.freelook_speed_min, camera.freelook_speed_max);
        }
    }

    #[must_use]
    pub fn forward(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.pose.yaw_radians.sin_cos();
        let (sin_pitch, cos_pitch) = self.pose.pitch_radians.sin_cos();
        Vec3::new(sin_yaw * cos_pitch, cos_yaw * cos_pitch, sin_pitch)
    }

    #[must_use]
    pub fn right(&self) -> Vec3 {
        self.forward().cross(Self::WORLD_UP).normalize_or_zero()
    }

    /// Собственный «верх» камеры (не [`Self::WORLD_UP`]), ортогональный [`Self::forward`] и
    /// [`Self::right`]; нужен [`Self::cursor_ray`] (`dir = ndcX*right + ndcY*up + forward`, `sub_494840`).
    #[must_use]
    pub fn up(&self) -> Vec3 {
        self.right().cross(self.forward()).normalize_or_zero()
    }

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

    /// Расстояние глаза до [`Self::pivot`] (`cam+272`), всегда в `[MIN_ORBIT_DISTANCE, MAX_ORBIT_DISTANCE]`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const fn orbit_distance(&self) -> f32 {
        self.orbit_distance
    }

    /// Точка, вокруг которой идут орбита и зум (`cam+260`). Оригинал хранит её и пересчитывает в
    /// `sub_4C56C0` (пересечение луча взгляда с землёй; не прочитана целиком, `sub_4C56C0`); порт ВЫВОДИТ как `eye + forward * distance`.
    #[must_use]
    pub fn pivot(&self) -> Vec3 {
        self.pose.position + self.forward() * self.orbit_distance
    }

    /// Зум оригинала (`sub_4C63D0`) — единственное, что делает колесо.
    ///
    /// ```text
    /// dist = clamp(dist − Δ, 7.0, 40.0)          ; [0x684A08] = 7.0, [0x68A790] = 40.0
    /// eye  = pivot − normalize(forward) * dist
    /// ```
    ///
    /// С выводимой точкой это `eye += forward * (dist_old − dist_new)`; положительная `delta`
    /// приближает; нефинитный вход игнорируется.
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

    /// Одна зарубка колеса для [`Self::zoom`] (`dword_70DA50` в `sub_402CF0`) с фиксированным шагом порта
    /// ([`Self::ZOOM_PER_WHEEL_NOTCH`]).
    pub fn zoom_from_wheel(&mut self, wheel_units: f32) {
        self.zoom(wheel_units * crate::core::tuning::tuning().camera.wheel_zoom_step);
    }

    /// `sub_494300` (`Cameraman::MoveTo`): `target` в центре кадра на [`Self::FOCUS_DISTANCE`],
    /// взгляд вдоль `view_direction`, прибытие через `seconds`:
    ///
    /// ```text
    /// eye_target = point − dir * 11.0            ; dir chosen by sub_4939E0, always 45° down
    /// ```
    ///
    /// Направление выбирает `sub_4939E0` ([`crate::logic::camera_focus::choose_focus_direction`]):
    /// трассировка вне камеры. `seconds <= 0` (или нефинитное) — мгновенно
    /// ([`Self::focus_on_now`]).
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

    /// ≙ `sub_493980(cam, entityId)` → `sub_4B7FE0`: вход в режим `2`, вид из `view_bone` тела `body`.
    /// Отменяет перелёт (оригинал заменяет объект стратегии); поза не двигается до первого [`Self::set_person_pose`].
    pub fn attach_to_person(&mut self, body: usize) {
        self.flight = None;
        self.attached_body = Some(body);
        // `sub_4B7FE0` создаёт объект стратегии заново, поля `+0x10C`/`+0x110` — нули: прошлый заход не наследуется.
        self.person_pitch = 0.0;
        self.person_yaw = 0.0;
    }

    /// ≙ `sub_4B8410` (`0x4B8410`), поле `+0x10C`: добавить наклон в режиме `2`.
    /// Оригинал кладёт сумму и потом зажимает в `±`[`Self::PERSON_PITCH_LIMIT`]; наблюдаемо это `clamp`.
    /// Дельта приходит уже нормализованной (`camera_speed * пиксели / сторона экрана`), без `dt` и
    /// сглаживания ({ДИЗ} `0x4032DA`).
    pub fn add_person_pitch(&mut self, delta: f32) {
        self.person_pitch =
            (self.person_pitch + delta).clamp(-Self::PERSON_PITCH_LIMIT, Self::PERSON_PITCH_LIMIT);
    }

    /// ≙ `sub_4B8460` (`0x4B8460`), поле `+0x110`: добавить поворот в режиме `2`. Пределов нет, только
    /// `fmod` на [`Self::PERSON_TWO_PI`] в двойной точности (`cvtps2pd` → `fmod` → `cvtpd2ps`).
    /// `fmod` сохраняет знак делимого, поэтому диапазон `(-2π, +2π)`; воспроизведено (`f64::rem`), не `rem_euclid`.
    pub fn add_person_yaw(&mut self, delta: f32) {
        self.person_yaw = ((f64::from(self.person_yaw + delta)) % Self::PERSON_TWO_PI) as f32;
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const fn person_pitch(&self) -> f32 {
        self.person_pitch
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const fn person_yaw(&self) -> f32 {
        self.person_yaw
    }

    /// ≙ `sub_4942B0(cam)`: выйти из режима `2` и вернуть свободную камеру за
    /// [`Self::PERSON_CAMERA_EXIT_SECONDS`] + [`Self::FLIGHT_START_KEY_SECONDS`] в `destination`.
    /// Режим снимается ПЕРВЫМ: [`Self::advance_flight`] не пишет позу, пока камера на кости.
    pub fn detach_from_person(&mut self, destination: CameraPose) {
        self.attached_body = None;
        self.fly_to(destination, Self::PERSON_CAMERA_EXIT_SECONDS);
    }

    #[must_use]
    pub fn attached_body(&self) -> Option<usize> {
        self.attached_body
    }

    /// ≙ `sub_4B84E0` (кадровый слот `PersonBoneCameraStrategy`): глаз на кость, взгляд вдоль неё;
    /// `bone_world` = `objectWorld ∘ boneMatrix`
    /// ([`crate::level::skin_pass::SkinPass::character_bone_world`]).
    ///
    /// ОТСТУПЛЕНИЕ: ось — чтение порта, положение — оригинала: оригинал строит 3x3 из базиса кости,
    /// переводит в углы (`sub_4B09C0`) и отдаёт `sub_441260`; какая строка «вперёд», не выяснено;
    /// порт берёт локальный `+Y` кости, наклон с того же вектора. Замер (`examples/hud`,
    /// `KDR_HUD_EYES=1`, `h_sandbox`, `Bip01 Head` игрока):
    ///
    /// ```text
    /// eye=(20.997, 12.097, 1.651)  yaw=86.5deg  pitch=-17.9deg  body_facing=90deg  body_z=0.15
    /// ```
    ///
    /// Глаз на 1.50 над ногами, курс в пределах 3.5° от курса тела (неверная ось промахнулась бы на
    /// 90°/180°): чтение, не факт. Вырожденная матрица игнорируется (как в [`Self::focus_on`]).
    pub fn set_person_pose(&mut self, bone_world: Mat4) {
        if self.attached_body.is_none() {
            return;
        }
        let position = bone_world.w_axis.truncate();
        // Ось взгляда — `+Y` кости: ЗАМЕР, не чтение оригинала (`sub_4B84E0`). `{ДИЗ}` `sub_4B84E0`
        // кладёт в направление `M·(0,0,−1)` (`0x4B874B` кладёт `(0,0,1)`, `0x4B8760` зовёт
        // отрицание `0x418C40`, `0x4B876A` поворачивает, `0x4B8771` пишет в `+16`), но `M` не
        // матрица кости: она из мировой матрицы сущности (`+404`), положения кости и углов мыши
        // (`sub_4B7BE0`, `sub_41A0B0`, `sub_4221B0`, `sub_41D5D0`). На `h_house` у `Bip01 Head`
        // вперёд `+Y` (`(0.950, 0.058, −0.307)` при курсе тела `+X`).
        let forward = bone_world.y_axis.truncate();
        if !position.is_finite() || !forward.is_finite() || forward.length_squared() <= 0.0 {
            return;
        }
        let forward = forward.normalize();
        // Поверх позы кости — наклон и поворот мыши
        // ([`Self::add_person_pitch`]/[`Self::add_person_yaw`]). {ВЫВ}, не прочитано: `sub_4B84E0`
        // собирает кватернионами `q_yaw` вокруг −Z и `q_pitch` вокруг +X. ОТСТУПЛЕНИЕ: порт
        // зажимает СУММУ (кватернион оригинала `pitch` за 90° не мешает, пара эйлеровых углов
        // вывернула бы `yaw`); рамка `±81°` — в [`Self::add_person_pitch`].
        let max_pitch = core::f32::consts::FRAC_PI_2 - Self::PITCH_MARGIN;
        self.pose = CameraPose {
            position,
            yaw_radians: (forward.x.atan2(forward.y) + self.person_yaw)
                .rem_euclid(core::f32::consts::TAU),
            pitch_radians: (forward.z.clamp(-1.0, 1.0).asin() + self.person_pitch)
                .clamp(-max_pitch, max_pitch),
        };
    }

    /// [`Self::focus_on`] без перелёта — для тестов и оффскрин-захватов, где нет цикла кадров.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn focus_on_now(&mut self, target: Vec3, view_direction: Vec3) {
        self.focus_on(target, view_direction, 0.0);
    }

    /// Запускает перелёт в `destination` за `seconds`, заменяя текущий (`sub_523EA0` чистит очередь
    /// `Cameraman` перед каждым `MoveTo`). `seconds <= 0` или нефинитное — мгновенно.
    pub fn fly_to(&mut self, destination: CameraPose, seconds: f32) {
        // Пока камера на кости, позой владеет кость; `detach_from_person` снимает режим ДО вызова.
        if self.attached_body.is_some() {
            return;
        }
        if !destination.position.is_finite()
            || !destination.yaw_radians.is_finite()
            || !destination.pitch_radians.is_finite()
        {
            return;
        }
        // Новый `MoveTo` чистит очередь оператора — и пролёт по ключам тоже (`sub_523EA0`).
        self.spline = None;
        if !seconds.is_finite() || seconds <= 0.0 {
            self.flight = None;
            self.pose = destination;
            return;
        }
        self.flight = Some(CameraFlight {
            from: self.pose,
            destination,
            // Трек оригинала `[-0.1, seconds]` с часами от нижнего конца: путь длиннее номинала (`FLIGHT_START_KEY_SECONDS`).
            duration_seconds: seconds + Self::FLIGHT_START_KEY_SECONDS,
            elapsed_seconds: 0.0,
        });
    }

    /// ≙ `sub_4C65B0` (`Cameraman`, трек по ключам; вызывающий — `PoL::CamSplineAct::start`
    /// `sub_631F90` через `sub_494740`, который чистит очередь оператора): камера летит по `keys`.
    ///
    /// `{ПСК sub_4C65B0}` трек оператора = копия обоих треков `keys` + ключ ТЕКУЩЕЙ позы на `−0.1`
    /// (`0xBDCCCCCD`, `sub_441260`) + ключ на `max(последние) + 0.05` с местом и взглядом на
    /// `последний + 1.0`, взгляд ВЫРОВНЕН (базис «вправо = взгляд × верх мира», без крена); часы
    /// с `−0.1`, полёт, пока часы меньше последнего ключа. У порта крена нет вовсе, поэтому
    /// выравнивание — то же направление. Пустые треки — ничего.
    pub fn play_spline(&mut self, keys: &crate::data::level::keyanim::KeyTracks) {
        use crate::data::level::keyanim::{AngleKey, TransKey};
        if self.attached_body.is_some() || keys.is_empty() {
            return;
        }
        let mut track = keys.clone();
        let last = track.duration();
        let start = TransKey {
            t: -Self::FLIGHT_START_KEY_SECONDS,
            pos: self.pose.position.to_array(),
        };
        let start_rot = AngleKey {
            t: -Self::FLIGHT_START_KEY_SECONDS,
            rot: spline_rotation_of(self.forward()),
        };
        let end_t = last + 0.05;
        let end_pos = track.sample_translation(last + 1.0);
        let end_rot = track.sample_rotation(last + 1.0);
        let end_forward = crate::data::level::cameras::forward_of([
            -end_rot[0],
            end_rot[1],
            end_rot[2],
            end_rot[3],
        ]);
        track.trans.insert(0, start);
        track.angles.insert(0, start_rot);
        track.trans.push(TransKey {
            t: end_t,
            pos: end_pos,
        });
        track.angles.push(AngleKey {
            t: end_t,
            rot: spline_rotation_of(Vec3::from_array(end_forward)),
        });
        self.flight = None;
        self.spline = Some(CameraSpline {
            keys: track,
            clock: -Self::FLIGHT_START_KEY_SECONDS,
            end: end_t,
        });
    }

    /// Идёт ли пролёт по ключам ([`Self::play_spline`]).
    #[must_use]
    pub fn is_playing_spline(&self) -> bool {
        self.spline.is_some()
    }

    /// Кадр пролёта по ключам: часы `+= dt`, поза = выборка треков (`sub_440100`/`sub_440010`),
    /// взгляд — [`crate::data::level::cameras::forward_of`] от кватерниона с `w = −w`. На последнем
    /// ключе пролёт кончается в конечной позе. `true`, пока идёт.
    pub fn advance_spline(&mut self, dt_seconds: f32) -> bool {
        let Some(spline) = self.spline.as_mut() else {
            return false;
        };
        if dt_seconds.is_finite() && dt_seconds > 0.0 {
            spline.clock += dt_seconds;
        }
        let time = spline.clock.min(spline.end);
        let position = Vec3::from_array(spline.keys.sample_translation(time));
        let [w, x, y, z] = spline.keys.sample_rotation(time);
        let forward = Vec3::from_array(crate::data::level::cameras::forward_of([-w, x, y, z]));
        let done = spline.clock >= spline.end;
        if done {
            self.spline = None;
        }
        if position.is_finite() && forward.is_finite() && forward.length_squared() > 0.0 {
            let forward = forward.normalize();
            self.pose = CameraPose {
                position,
                yaw_radians: forward
                    .x
                    .atan2(forward.y)
                    .rem_euclid(core::f32::consts::TAU),
                pitch_radians: forward.z.clamp(-1.0, 1.0).asin(),
            };
        }
        !done
    }

    /// Продвигает перелёт [`Self::fly_to`] на `dt_seconds`, пишет позу; `true`, пока идёт
    /// (`crate::level::scene::GameScene::cursor_pick_dirty`).
    ///
    /// ОТСТУПЛЕНИЕ: кривая порта, длительность оригинала: `sub_4C65B0` кладёт текущую позу в трек
    /// на `t = -0.1` (`0xBDCCCCCD`) и удерживающий ключ на `last + 1.0` (паддинг сплайна),
    /// оригинал, вероятно, сглаживает; вычислитель не прочитан (`0x4C65B0`, partial), поэтому
    /// линейно по длительностям ([`Self::LOOK_AT_SECONDS`]).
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
        // Рыскание идёт КОРОТКИМ путём: позы — углы по модулю tau, обычный lerp между 0.05 и 6.2 рад раскрутил бы камеру почти по кругу.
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

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const fn is_flying(&self) -> bool {
        self.flight.is_some()
    }

    /// Куда летит текущий перелёт, если он есть. Через это слежение камеры видно без GPU: повторный
    /// `LookAt` ([`crate::logic::camera_take::EntityTake`]) даёт цель, ушедшую за телом, а `destination − point`
    /// равно [`Self::FOCUS_DISTANCE`] — тест восстанавливает точку прицеливания.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn flight_destination(&self) -> Option<CameraPose> {
        self.flight.as_ref().map(|flight| flight.destination)
    }

    /// МИРОВАЯ ТОЧКА, на которую камера будет смотреть по прилёте (`position + forward * FOCUS_DISTANCE`):
    /// `flight_destination` даёт только глаз, а он отстоит от цели на FOCUS_DISTANCE в ЛЮБОМ направлении.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn flight_target(&self) -> Option<Vec3> {
        let destination = self.flight.as_ref()?.destination;
        let (sin_yaw, cos_yaw) = destination.yaw_radians.sin_cos();
        let (sin_pitch, cos_pitch) = destination.pitch_radians.sin_cos();
        let forward = Vec3::new(sin_yaw * cos_pitch, cos_yaw * cos_pitch, sin_pitch);
        Some(destination.position + forward * Self::FOCUS_DISTANCE)
    }

    /// Сбрасывает перелёт, оставляя камеру где она есть: так делает каждое РУЧНОЕ управление.
    pub fn cancel_flight(&mut self) {
        self.flight = None;
        self.spline = None;
    }

    /// Зажимает [`CameraPose::pitch_radians`] в орбитальный коридор `sub_4C5E40` (35°..89.9° вниз). Оригинал
    /// применяет его на каждом шаге орбиты; порт — там, где точно орбита ([`Self::focus_on`]), а отладочный
    /// `-freelook` ([`Self::look`]) не зажимает: режима нет в оригинале, а осмотр геометрии с уровня глаз нужен.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn clamp_pitch_to_orbit_corridor(&mut self) {
        self.pose.pitch_radians = self
            .pose
            .pitch_radians
            .clamp(Self::MIN_ORBIT_PITCH_RADIANS, Self::MAX_ORBIT_PITCH_RADIANS);
    }

    /// `sub_4C5A90` — ПАНОРАМА оригинала: скользит глазом по земле на `right * right_units +
    /// forward * forward_units` (оба вектора сплющены на землю), `zoom_units` как [`Self::zoom`].
    ///
    /// ```text
    /// r = normalize(right.x,   right.y,   0)      ; the Z of both is forced to zero
    /// f = normalize(forward.x, forward.y, 0)
    /// eye += r * v[0] + f * v[1]
    /// if v[0] != 0 || v[1] != 0:  recompute pivot (sub_4C56C0), distance = |eye − pivot|
    /// zoom(v[2])                                  ; sub_4C63D0
    /// ```
    ///
    /// Сплющивание — причина, почему панорама не меняет высоту при любом наклоне. Pivot у порта —
    /// `crate::level::scene::GameScene::settle_camera` после ввода.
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

    /// ≙ `sub_4C6180`: орбитальный поворот вокруг мировой `Z` через [`Self::pivot`] — точка взгляда
    /// стоит, глаз обходит её. Оригинал вращает базис кватернионом и пересобирает глаз как
    /// `pivot + forward_new * dot(eye − pivot, forward_old)` (то есть «сохранить расстояние, повернуть»);
    /// порт крутит [`CameraPose::yaw_radians`] и переставляет глаз.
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

    /// ≙ `sub_4C5E40`: орбитальный наклон вокруг правой оси через [`Self::pivot`], коридор
    /// зажимается внутри функции.
    ///
    /// ```text
    /// a3 = -a3                                      ; the input's sign is flipped up front
    /// if (tilt − a3) > 1.5690510:  a3 = tilt − 1.5690510   ; [0x6F3B38] = 89.9°
    /// if (tilt − a3) < 0.6108652:  a3 = tilt − 0.6108652   ; [0x6F3B34] = 35°
    /// ```
    ///
    /// Зажим — к РЕЗУЛЬТАТУ, не к дельте (упор останавливает, долг не копится). Положительная
    /// `delta_radians` наклоняет вид ВНИЗ (знак оригинала).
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

    /// ≙ `sub_4C62D0`: поворот НА МЕСТЕ вокруг мировой `Z` через глаз (вариант с `Shift`; базисный код
    /// `16` вместо `32` в `sub_494A50`). Глаз стоит, pivot пересчитывается.
    pub fn yaw_in_place(&mut self, delta_radians: f32) {
        if !delta_radians.is_finite() || delta_radians == 0.0 {
            return;
        }
        self.cancel_flight();
        self.pose.yaw_radians =
            (self.pose.yaw_radians + delta_radians).rem_euclid(core::f32::consts::TAU);
    }

    /// ≙ `sub_4C6000`: наклон НА МЕСТЕ (вторая половина `Shift`). В отличие от [`Self::orbit_pitch`] не
    /// зажимается: в `sub_4C6000` нет сравнения с `dword_6F3B34`/`38`, коридор принадлежит орбите.
    pub fn pitch_in_place(&mut self, delta_radians: f32) {
        if !delta_radians.is_finite() || delta_radians == 0.0 {
            return;
        }
        self.cancel_flight();
        let max_pitch = core::f32::consts::FRAC_PI_2 - Self::PITCH_MARGIN;
        self.pose.pitch_radians =
            (self.pose.pitch_radians - delta_radians).clamp(-max_pitch, max_pitch);
    }

    /// Возвращает глаз на [`Self::orbit_distance`] позади `pivot` по текущему курсу — общий хвост
    /// [`Self::orbit_yaw`] и [`Self::orbit_pitch`] (`eye = pivot + forward * dot(eye − pivot, forward)`).
    fn replace_eye_around(&mut self, pivot: Vec3) {
        let position = pivot - self.forward() * self.orbit_distance;
        if position.is_finite() {
            self.pose.position = position;
        }
    }

    /// Направляет орбиту на pivot в `distance` впереди по взгляду: `sub_4C56C0` пересчитывает
    /// `cam+260`/`cam+272` пересечением луча с уровнем; без этого после [`Self::from_bounds`] pivot
    /// висит в воздухе, зум ползёт к точке без соответствия. Глаз НЕ двигается, меняется центр
    /// орбиты; `[MIN_ORBIT_DISTANCE, MAX_ORBIT_DISTANCE]`, нефинитное игнорируется. Гипотеза:
    /// `sub_4C56C0` (974 байта) прочитана до заголовка, пересечение выведено из записываемых полей;
    /// замер даёт `crate::level::scene::GameScene`.
    pub fn aim_orbit_at(&mut self, distance: f32) {
        if !distance.is_finite() {
            return;
        }
        self.orbit_distance = distance.clamp(Self::MIN_ORBIT_DISTANCE, Self::MAX_ORBIT_DISTANCE);
    }

    /// Насколько впереди глаза лежит точка, которую оригинал держит внутри уровня: `sub_4C5C40` зажимает
    /// `eye + forward * 15.0`, НЕ глаз — иначе вид мог бы выйти за карту при легальной камере.
    pub const LEVEL_CLAMP_PROBE_DISTANCE: f32 = 15.0;

    /// ≙ `sub_4C5C40`: держит точку [`Self::LEVEL_CLAMP_PROBE_DISTANCE`] впереди глаза внутри
    /// горизонтальных границ уровня, сдвигая глаз на то же смещение; `true`, если сдвинули. Только
    /// `x`/`y`: коробка оригинала (`dword_70FC4C`, `+4`/`+8` как ЦЕЛЫЕ) вертикали не имеет; границы
    /// даёт `crate::level::scene::GameScene::clamp_camera_to_level`. ОТСТУПЛЕНИЕ: оригинал умножает
    /// размер Y на `sin(...)` с потерянным Hex-Rays аргументом (кандидат — сдвиг сетки 0.866, не
    /// доказан) и возвращает камеру через `sub_4C5A90`; порт зажимает напрямую.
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
        // Перелёт к цели вне уровня каждый кадр боролся бы с зажимом, поэтому зажим его завершает.
        self.flight = None;
        true
    }

    /// `game.camera_speed` (`flt_6F1008`): множитель всех коэффициентов [`crate::logic::camera_input`].
    /// Не [`Self::speed`] — тот скорость `-freelook` порта, без оригинала за спиной.
    #[must_use]
    pub const fn camera_speed(&self) -> f32 {
        self.camera_speed
    }

    /// Ставит [`Self::camera_speed`], конечные значения зажимает в `[MIN_CAMERA_SPEED, MAX_CAMERA_SPEED]`.
    pub fn set_camera_speed(&mut self, speed: f32) {
        if speed.is_finite() {
            let camera = &crate::core::tuning::tuning().camera;
            self.camera_speed = speed.clamp(camera.camera_speed_min, camera.camera_speed_max);
        }
    }

    /// Масштабирует [`Self::camera_speed`] степенями двойки на единицу колеса (`Shift`+колесо порта вместо ползунка настроек).
    pub fn adjust_camera_speed_from_wheel(&mut self, wheel_units: f32) {
        if wheel_units.is_finite() {
            self.set_camera_speed(self.camera_speed * 2.0_f32.powf(wheel_units));
        }
    }

    /// Меняет скорость степенями двойки на единицу колеса. Только порт: колесо оригинала — зум
    /// ([`Self::zoom_from_wheel`], `sub_402CF0`), `game.camera_speed` — ползунок настроек.
    pub fn adjust_speed_from_wheel(&mut self, wheel_units: f32) {
        if !wheel_units.is_finite() {
            return;
        }
        let camera = &crate::core::tuning::tuning().camera;
        self.speed = (self.speed * 2.0_f32.powf(wheel_units))
            .clamp(camera.freelook_speed_min, camera.freelook_speed_max);
    }

    /// Ставит ТЕКУЩУЮ позу, не трогая ту, к которой возвращает [`Self::reset`]: нужна, чтобы посадить
    /// камеру в [`Self::ENGINE_START_POSE`] на загрузке, оставив «сброс камеры» (`F`) на обзорной рамке
    /// (`Self::from_pose` пишет обе позы). Наклон зажимается как в [`Self::look`], перелёт отменяется.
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

    /// Возвращает стартовую позу и орбитальное расстояние обзорной рамки; скорость сохраняется.
    pub fn reset(&mut self) {
        self.flight = None;
        self.pose = self.initial_pose;
        self.orbit_distance = self.initial_orbit_distance;
    }

    /// Перспективная проекция для wgpu (правосторонняя, глубина 0..1).
    ///
    /// Оригинал считает аспект не от кадра: `sub_4B0FD0` хранит фиксированный множитель,
    /// `sub_4B1690` умножает на него горизонтальный масштаб:
    ///
    /// ```text
    /// 0x4B107D  c7463c0000403f   mov dword ptr [esi + 0x3c], 0x3f400000  ; = 0.75 = 1/(4:3)
    /// 0x4B171C  mulss xmm1, [edi + 0x3c]                                 ; m00 = cot(fov/2) * 0.75
    /// ```
    ///
    /// ОТСТУПЛЕНИЕ: `0.75` верно только для 4:3; буквально на современном кадре картинка
    /// растянулась бы, поэтому порт берёт множитель из кадра при фиксированном
    /// [`Self::VERTICAL_FOV_RADIANS`]: широкий кадр показывает БОЛЬШЕ по бокам, но МЕНЬШЕ оригинала
    /// нельзя: уже [`Self::ORIGINAL_ASPECT_RATIO`] горизонтальное поле держится на значении
    /// оригинала, вертикальное растёт.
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

    /// Вертикальное поле порта для кадра с `aspect_ratio` — правило [`Self::projection_matrix`]; нужно
    /// [`Self::cursor_ray`], иначе клик падёт не туда, где пиксель. От [`Self::ORIGINAL_ASPECT_RATIO`] и
    /// шире — [`Self::VERTICAL_FOV_RADIANS`]; уже — вертикальное поле растёт, горизонталь держится на
    /// `2*atan(tan(30°)*4/3)` = 75.2°.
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

    /// Не лежит ли ящик `low..high` ЦЕЛИКОМ вне пирамиды видимости кадра с `aspect_ratio`: `sub_4AF970` (флаг тела `+0x248`, пишет `sub_44AF50`) — шесть плоскостей, ящик отброшен, если его самая дальняя по нормали вершина лежит за какой-нибудь из них (`return 1`); касание и пересечение — «в кадре» (`0`/`2`) {ДИЗ 0x4AF970}.
    /// Плоскости берутся из матрицы вида-проекции порта (лево/право/низ/верх/ближняя/дальняя), а не из пирамиды оригинала `+0x15C` мира: та пересчитывается в DLL `vis`, её поле зрения и запас порт воспроизвести не может {ВЫВ}.
    #[must_use]
    pub fn box_outside_view(&self, aspect_ratio: f32, low: Vec3, high: Vec3) -> bool {
        let clip = self.view_projection_matrix(aspect_ratio);
        let (x, y, z, w) = (clip.row(0), clip.row(1), clip.row(2), clip.row(3));
        // Глубина wgpu: `0 <= z <= w`.
        let planes = [w + x, w - x, w + y, w - y, z, w - z];
        planes.iter().any(|plane| {
            let farthest = Vec3::new(
                if plane.x >= 0.0 { high.x } else { low.x },
                if plane.y >= 0.0 { high.y } else { low.y },
                if plane.z >= 0.0 { high.z } else { low.z },
            );
            plane.truncate().dot(farthest) + plane.w < 0.0
        })
    }

    /// Нормализованное направление луча под курсором в физических пикселях `(screen_x, screen_y)` на
    /// кадре `width`x`height` — `sub_494840` на базисе и проекции этой камеры; `(0, 0)` — верхний левый.
    /// Вырожденные `width`/`height` дают [`Self::forward`], а не NaN.
    #[must_use]
    pub fn cursor_ray(&self, screen_x: f32, screen_y: f32, width: f32, height: f32) -> Vec3 {
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return self.forward();
        }
        unproject_direction(
            self.forward(),
            self.right(),
            self.up(),
            // То же поле, что у [`Self::projection_matrix`] для этого кадра: уже 4:3 оно отличается от константы,
            // и клик через неверное попал бы не в тот гекс.
            Self::vertical_fov_for_aspect(width / height),
            width / height,
            screen_x,
            screen_y,
            width,
            height,
        )
    }
}

/// Вектор, сплющенный на землю и нормализованный: первый шаг `sub_4C5A90` (обнуляет `Z` у right и
/// forward). Вертикальный вектор вырождается в ноль и никуда не панорамирует (как `if (v6 != 0.0)`).
fn flatten_to_ground(vector: Vec3) -> Vec3 {
    Vec3::new(vector.x, vector.y, 0.0).normalize_or_zero()
}

/// Чистая математика unproject за [`Camera::cursor_ray`], отдельно, чтобы тест менял
/// `fov_y_radians` независимо. Повторяет `sub_494840` (покадровая трассировка курсора
/// `sub_570DA0`):
///
/// ```text
/// u = sx/width;  v = sy/height
/// ndcX = (2u - 1) / proj_m00      // camera[54], the projection matrix's own [0][0]
/// ndcY = -(2v - 1) / proj_m11     // camera[59], the projection matrix's own [1][1]
/// dir  = ndcX*right + ndcY*up + forward
/// dir  = normalize(dir)
/// ```
///
/// `proj_m00`/`proj_m11` считаются из `fov_y_radians`/`aspect_ratio` (`1/tan(fov/2)` и то же,
/// делённое на аспект), не читаются из матрицы (тесты сверяют оба вывода). Знак `-` у `ndcY`:
/// пиксельный `y` растёт вниз, верхняя строка (`v = 0`) даёт положительный `ndcY`.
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

/// Транспонирует построчную аффинную `Matrix3` движка в столбцовый вид `glam`: не побайтовое
/// переинтерпретирование; перенос `m[12..14]` становится последним столбцом, без зеркала осей.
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

/// Кватернион трека `(w, x, y, z)` для взгляда `forward` без крена — обратное
/// [`crate::data::level::cameras::forward_of`] с `w = −w`: базис камеры (столбцы «вправо, вверх,
/// −вперёд», «вправо = вперёд × верх мира») → кватернион (`sub_4B09C0`) → `w = −w`
/// (`{ПСК sub_4C65B0}`).
fn spline_rotation_of(forward: Vec3) -> [f32; 4] {
    let forward = forward.normalize_or_zero();
    let mut right = forward.cross(Camera::WORLD_UP).normalize_or_zero();
    if right == Vec3::ZERO {
        right = Vec3::X;
    }
    let up = right.cross(forward).normalize_or_zero();
    let q = glam::Quat::from_mat3(&glam::Mat3::from_cols(right, up, -forward));
    [-q.w, q.x, q.y, q.z]
}
