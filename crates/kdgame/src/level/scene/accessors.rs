//! Простые чтения состояния сцены (трассы, камера, фаза, шрифты, формы).

use crate::level::scene::*;

impl GameScene {
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn load_trace(&self) -> &LevelTrace {
        &self.level.load_trace
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn prepared(&self) -> &PreparedLevel {
        &self.world.prepared
    }

    /// Трасса геометрии уровня для игрового процесса (`LevelData::world_trace`) — для вызывающего, которому нужна ТА ЖЕ трасса, что у выбора курсором (на деле — корпусной тест, меряющий, как изменились ответы [`pick::pick_ray_world`]/[`vision::body_visible`] после замены прежних грубых приближений), без повторного [`gameplay_trace_geometry`]. Линия видимости имеет СВОЮ трассу — `LevelData::vision_world_trace`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn world_trace(&self) -> &WorldTrace {
        &self.level.world_trace
    }

    /// Настройки уровня (`LevelData::system_config`): с ними строится следующая карта при переходе, `level(X)` и загрузке сейва.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn level_config(&self) -> &SystemConfig {
        &self.level.system_config
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn camera(&self) -> &Camera {
        &self.rig.camera
    }

    /// Значение `-phase N`, с которым стартовала сцена, если есть. Читателей пока нет; зачем поле существует — в его собственной доке.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn campaign_phase(&self) -> Option<u32> {
        self.level.campaign_phase
    }

    /// Отряд игрока; чем «свежая» загрузка отличается от «прибытия» — в доке поля `squad` у [`GameScene`].
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn squad(&self) -> &Squad {
        &self.world.squad
    }

    /// ≙ синглтон `FontMgr` (`dword_70E848`, `sub_4B9130`): каждый `.mlf`-шрифт, которого просил интерфейс, загружается не более одного раза. Публичный, потому что менеджер — модель порта этого синглтона, а вызывающему вне сцены (захват, тест, слой подсказок) нужен тот же ответ, что и движку виджетов: «дай шрифт, названный этой строкой».
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn fonts(&self) -> &crate::model::font_mgr::FontMgr {
        &self.ui.fonts
    }

    /// Какой внутриигровой экран лежит над HUD — ответ [`crate::logic::screens::Screens`], для той же цели.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn current_screen(&self) -> Option<&'static str> {
        self.ui.screens.current_name()
    }

    /// ≙ `FormMgr` (`sub_54F5D0`) — тесту или захвату, которому нужна занавеска без ожидания хода ИИ.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn forms(&self) -> &crate::logic::hidden_movement_screen::FormMgr {
        &self.ui.forms
    }

    pub(in crate::level::scene) fn gpu_failure(
        &mut self,
        error: GpuError,
        frame: &mut GpuFrame<'_>,
    ) {
        self.world.gpu_error = Some(error.to_string());
        clear_error_frame(frame);
    }
}
