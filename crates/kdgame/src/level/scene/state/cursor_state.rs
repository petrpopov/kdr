use crate::level::scene::*;

/// Курсор: выбранное под ним, признак пересчёта, буферы выбора, таблица и менеджер курсоров.
pub(in crate::level::scene) struct CursorState {
    /// Переиспользуемый буфер кандидатов-тел для [`GameScene::update_cursor_pick`] (без выделения на каждое движение мыши).
    pub(in crate::level::scene) body_scratch: Vec<BodyCandidate>,
    /// Переиспользуемый буфер кандидатов вида 4 для [`GameScene::update_cursor_pick`].
    /// Индекс — позиция записи в [`GameScene::level_objects`]; обратно в имя — [`GameScene::object_name_by_index`].
    pub(in crate::level::scene) object_scratch: Vec<crate::logic::pick::ObjectCandidate>,
    /// Результат единого трейса курсора (`crate::logic::pick::pick_ray`), производное от позы камеры, [`InputState::cursor_screen`], [`InputState::frame_size`], [`GameScene::bodies`].
    /// `None` до первого обновления или без [`GameScene::grid`]; обновление — по [`GameScene::cursor_pick_dirty`].
    pub(in crate::level::scene) pick: Option<Pick>,
    /// `true`, когда [`GameScene::cursor_pick`] устарел: сменились поза камеры, курсор или размер кадра.
    /// Ставится на каждом таком событии; сбрасывает единственное место [`GameScene::refresh_cursor_pick_if_dirty`]
    /// (раз за `render` и ещё раз в начале [`GameScene::handle_tactical_click`] — на случай клика в одной пачке с движением).
    /// Обновления только по `CursorPosition` не хватало: камера под неподвижным курсором оставляла выбор на старом гексе,
    /// а безусловный трейс каждый кадр дорог.
    pub(in crate::level::scene) pick_dirty: bool,
    /// `Scripts/Interface/Cursors.txt` как его держит `MenuMgr::ic_MouseCursor` (`0x478430`): двенадцать строк, порядок строки = индекс картинки. Читается в [`load_interface`].
    /// Пустая таблица — не ошибка: [`GameScene::cursor_mode`] оставляет системный курсор видимым.
    pub(in crate::level::scene) table: crate::logic::cursors::CursorTable,
    /// Менеджер курсора ЭТОГО кадра: `sub_570DA0` (`GameForm::updateCursor`) пересчитывает его каждый кадр до отрисовки картинки.
    /// Цепочка `sub_56ED30` живёт в кадровом `sub_570DA0`, а `mgr->onClick` (слот 1) зовётся ПОСЛЕ неё и только при ЛКМ — иначе картинка отставала бы на клик.
    /// Старт — [`CursorManager::Null`] (`onClick` = `nullsub_1`): клик до первого кадра ничего не делает.
    pub(in crate::level::scene) manager: CursorManager,
}
