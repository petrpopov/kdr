use crate::level::scene::*;

/// Камера: сама камера, трасса просвета, текущий кадр съёмки, свободный взгляд и тактический курсор.
pub(in crate::level::scene) struct CameraRig {
    /// Отдельный, более широкий трейс для замера просвета камеры (маска трейсера `4`: пропускает только крышу).
    /// Не делится с [`GameScene::world_trace`] — маски курсора (`103`) и halo (`23`) режут ещё по четыре бита флагов.
    pub(in crate::level::scene) trace: WorldTrace,
    pub(in crate::level::scene) camera: Camera,
    /// Клавиша `T`: тактический курсор (выбор свободным видимым указателем) против режима осмотра (свободная камера мышью).
    /// Стартует `true`: оригинал не умеет крутить камеру мышью, поэтому свободная камера — отладочный шов,
    /// включается флагом `-freelook` ([`crate::core::cli::LaunchOptions::free_look`]); без него `T` ничего не делает.
    pub(in crate::level::scene) tactical_cursor: bool,
    /// `-freelook`: может ли мышь вообще захватывать камеру. По умолчанию нет (в оригинале режима нет).
    pub(in crate::level::scene) free_look_enabled: bool,
    /// Поза свободной камеры на момент входа в режим `eyes`: выход возвращает туда, где игрок был.
    /// Оригинал держит её в уничтожаемом объекте-стратегии (`sub_4942B0`); `None`, пока камера не едет на кости.
    pub(in crate::level::scene) person_return: Option<crate::level::camera::CameraPose>,
    /// Горизонтальный размах уровня `[min_x, min_y, max_x, max_y]` из центров гексов [`GameScene::grid`], для [`crate::level::camera::Camera::clamp_to_level`].
    /// Оригинал берёт целочисленные размеры сетки (`sub_4C5C40`, `dword_70FC4C+4`/`+8`). `None` до первого запроса и без сетки.
    pub(in crate::level::scene) grid_world_extent: Option<[f32; 4]>,
    /// ≙ таймер слота 3 `CameramanImp` из `AIUtilsDetail::EntityTake` (`sub_52AB50`): каждые 0.2 с заново выдаёт `LookAt` камеры, пока идёт наблюдаемая активность
    /// ([`crate::logic::camera_take::EntityTake`], тик [`GameScene::advance_camera_take`]). `Some` от постройки активности ([`GameScene::look_at_shown_activity`]) до её конца.
    pub(in crate::level::scene) take: Option<EntityTake>,
}
