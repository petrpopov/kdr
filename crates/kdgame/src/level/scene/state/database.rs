use crate::level::scene::*;

/// Справочник: каталог, страница, курсоры, горячая линия.
pub(in crate::level::scene) struct Database {
    /// Последний ключ HotLine: текст меняется только при изменении (хвост `sub_470080` сравнивает с текущим `hot_line` перед SetText).
    pub(in crate::level::scene) hot_line_key: String,
    /// `Scripts/interface/HotLine.txt` — дерево «контекст.виджет → строка». Ключ листа `<колонка>.<имя строки>` (колонка `default` — строка как есть); читается лениво.
    pub(in crate::level::scene) hot_line_table: Option<std::collections::BTreeMap<String, String>>,
    /// Реестр знаний игрока ≙ глобалы `0x70F5C4/C8/CC` ([`crate::logic::handbook`]); его показывает вкладка `database`.
    pub(in crate::level::scene) handbook: crate::logic::handbook::Handbook,
    /// Активная под-вкладка `DatabaseSheet` — индекс в [`crate::logic::handbook::UNITS`] ≙ `sheet+22` (`sub_471FA0`).
    /// При открытии журнала берётся первая непустая (`sub_5913A0`, ветка `a2 == 1`), прежний выбор не хранится.
    pub(in crate::level::scene) page: usize,
    /// Позиция просмотра каждого юнита: `(тема, запись)` ≙ `this+1` внутри юнитов оригинала; переживает закрытие журнала.
    pub(in crate::level::scene) cursor: [(usize, usize); 4],
    /// Таблицы карточек (`people.txt`/`tech.txt`/`forces.txt` + `locale2`) ≙ фабрики `Info`-объектов; грузятся лениво при первом показе вкладки (как [`GameScene::trader_table`]).
    pub(in crate::level::scene) catalog: Option<crate::logic::handbook::HandbookCatalog>,
    /// Счётчик изменений реестра ≙ `dword_710F24`, который `sub_57CBF0` дёргает из `Diary::Add` и `Archive::Add`:
    /// «В журнал добавлена запись» ([`GameScene::poll_journal`]) отвечает и на info-записи.
    pub(in crate::level::scene) stamp: u64,
    /// Снимок [`GameScene::handbook_stamp`] последнего оповещения ≙ `dword_710F20` (`sub_57CC60`).
    pub(in crate::level::scene) seen: u64,
    /// Баннер карточки, посчитанный [`GameScene::sync_in_game_screens`] и кладущийся отрисовкой в `image_place` (как портрет окна реплики: у `widget` картинок в таблице нет).
    pub(in crate::level::scene) banner: Option<String>,
    /// Выбор первой непустой под-вкладки database (`sub_5913A0`, ветка `a2 == 1`) выполнен на этом уровне.
    /// Форма журнала оригинала живёт СЕССИЮ (`unk_70FDB4`), порт — уровнем: флаг гасится на нём.
    pub(in crate::level::scene) activated: bool,
}
