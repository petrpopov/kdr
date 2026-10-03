use crate::level::scene::*;

/// Слои сетки: флаги пометок, предпросмотр пути, кэш слоёв и якорный слой.
pub(in crate::level::scene) struct GridOverlay {
    /// `game.mark_path` (`sub_522910` index 0): маршрут ИДУЩЕГО тела, `path_grid`.
    /// Слой принадлежит одному `PathShowDrv`: включается при создании `MoveActivity` и гаснет вместе с ним.
    /// Дефолт ключа `1` ([ДИЗ] `0x490AC4`: `push 1` / `push 0x6826F8` («game.mark_path») / `call 0x48FC80`).
    pub(in crate::level::scene) marks_path: bool,
    /// `game.mark_wave_front` (index 1): зона досягаемости выбранного тела, `front_grid`.
    /// У `game.mark_exit_zone` и `game.mark_lands` (индексы `2`, `3`) полей нет: `sub_522910` отвечает `1`, не глядя в конфиг.
    pub(in crate::level::scene) marks_wave_front: bool,
    /// ОТЛАДОЧНАЯ ОПЦИЯ ПОРТА, выключена (`-path-preview`, [`GameScene::set_path_preview`]): маршрут до гекса под КУРСОРОМ в `path_grid`.
    /// Оригинал так не делает: слой 0 наполняется из двух мест ([ДИЗ] `0x5C01F8`, `0x5C032D`) и включается/гасится из четырёх
    /// ([ДИЗ] `0x5C0208`, `0x5C0271`, `0x5C033D`, `0x5C0379`), все внутри `PathShowDrv`; обработчика движения мыши в цепочке нет.
    /// Оставлено по решению владельца как полезное при отладке путей. Не ключ [`crate::core::config::SystemConfig`]:
    /// там ровно 56 ключей, что пишет `sub_4908A0`.
    pub(in crate::level::scene) path_preview: bool,
    /// Четыре слоя оверлея, кэш по [`GridOverlayKey`]: без изменений не пересчитывается волна и не перезаливается GPU.
    pub(in crate::level::scene) cache: Option<(GridOverlayKey, GridOverlayLayers)>,
    /// `true`, пока [`GameScene::render`] не отправил текущее содержимое оверлея в [`GpuLevel::set_grid_overlay`].
    /// Явный сигнал «есть новое» на границе сцена ↔ GPU вместо безусловной отправки каждый кадр.
    pub(in crate::level::scene) dirty: bool,
    /// Часть работы [`GameScene::grid_overlay_layers`], зависящая только от якоря ([`AnchoredOverlay`]); `None` до первого вызова или без [`GameScene::overlay_anchor_hex`].
    pub(in crate::level::scene) anchored: Option<AnchoredOverlay>,
}

impl GridOverlay {
    /// Кэш слоёв устарел: сбросить якорный слой и потребовать пересборку (пара `anchored = None; dirty = true`).
    pub(in crate::level::scene) fn invalidate(&mut self) {
        self.anchored = None;
        self.dirty = true;
    }
}
