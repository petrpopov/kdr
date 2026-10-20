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
    /// Таблицы карточек (`people.txt`/`tech.txt`/`forces.txt` + `locale2`) ≙ фабрики `Info`-объектов; грузятся лениво при первом показе вкладки (как [`TradeUi::trader_table`]).
    pub(in crate::level::scene) catalog: Option<crate::logic::handbook::HandbookCatalog>,
    /// Счётчик изменений реестра ≙ `dword_710F24`, который `sub_57CBF0` дёргает из `Diary::Add` и `Archive::Add`:
    /// «В журнал добавлена запись» ([`GameScene::poll_journal`]) отвечает и на info-записи.
    pub(in crate::level::scene) stamp: u64,
    /// Снимок [`Database::stamp`] последнего оповещения ≙ `dword_710F20` (`sub_57CC60`).
    pub(in crate::level::scene) seen: u64,
    /// Баннер карточки, посчитанный [`GameScene::sync_in_game_screens`] и кладущийся отрисовкой в `image_place` (как портрет окна реплики: у `widget` картинок в таблице нет).
    pub(in crate::level::scene) banner: Option<String>,
    /// Выбор первой непустой под-вкладки database (`sub_5913A0`, ветка `a2 == 1`) выполнен на этом уровне.
    /// Форма журнала оригинала живёт СЕССИЮ (`unk_70FDB4`), порт — уровнем: флаг гасится на нём.
    pub(in crate::level::scene) activated: bool,
}

impl Database {
    /// Таблица [`HOT_LINE_TABLE`] лениво, через [`crate::logic::hotline`] (колонка `default` — строка как есть). Пустые ячейки узлов не создают — как отсутствующие ветки дерева `sub_470080`.
    pub(in crate::level::scene) fn ensure_hot_line(&mut self, level: &LevelData) {
        if self.hot_line_table.is_some() {
            return;
        }
        // Модуль [`crate::logic::hotline`] парсит тот же файл той же грамматикой; сцена держит плоские ключи `<колонка>.<строка>`, как их ищет `hot_line_lookup`.
        let mut map = std::collections::BTreeMap::new();
        match crate::logic::hotline::HotLine::load(&level.assets) {
            Ok(hotline) => {
                for control in hotline.controls() {
                    for context in hotline.contexts() {
                        if let Some(text) = hotline.exact(control, context) {
                            let key = if context == crate::logic::hotline::DEFAULT_CONTEXT {
                                (*control).to_owned()
                            } else {
                                format!("{context}.{control}")
                            };
                            map.insert(key, text.to_owned());
                        }
                    }
                }
            }
            Err(crate::data::tables::LogicError::Read { path, .. }) => {
                eprintln!(
                    "kdrport interface: no {} ({}), журнал остаётся без подсказок",
                    HOT_LINE_TABLE,
                    path.display()
                );
            }
            Err(error) => {
                eprintln!(
                    "kdrport interface: {} не парсится ({error}), журнал без подсказок",
                    HOT_LINE_TABLE
                );
            }
        }
        self.hot_line_table = Some(map);
    }

    /// Ключи-кандидаты виджета под курсором — реконструкция `sub_471D80` (виджет/лист) + `470610` (контекст) по непустым ячейкам шипнутой таблицы: подсказка там, где её дают данные.
    /// * виджеты JournalScreen (вкладки, стрелки, `power`, `*_update`): `<контекст>.<имя>` (`news.up`, `journal.up`, `navigation.localmap.name`); контекст меняют активный лист (`active_sheet`) и режим карты `navigation_mode` (`sub_470610`);
    /// * виджеты листа: `<ИмяЛиста>.<имя>` (`NewsSheet.channel`, `DatabaseSheet.outfit` — колонка `default`);
    /// * карточка database: `<database.<юнит>>.DatabaseSheet.<имя>` — колонки `database.outfit/tech/forces/people`.
    pub(in crate::level::scene) fn hot_line_candidates(
        &self,
        active_sheet: Option<&str>,
        navigation_mode: usize,
        widget: &str,
        sheet: Option<&str>,
    ) -> Vec<String> {
        let context = match active_sheet {
            Some("NewsSheet") => "news",
            Some("DatabaseSheet") => "database",
            Some("JournalSheet") => "journal",
            Some("NavigationSheet") => match navigation_mode {
                0 => "navigation.localmap",
                1 => "navigation.citymap",
                _ => "navigation",
            },
            _ => "",
        };
        let mut candidates = Vec::new();
        if !context.is_empty() {
            candidates.push(format!("{context}.{widget}"));
        }
        if let Some(sheet) = sheet {
            // Карточка database — с активным юнитом в контексте.
            if sheet == "DatabaseSheet" {
                let unit = crate::logic::handbook::UNITS
                    .get(self.page)
                    .map(|unit| unit.widget)
                    .unwrap_or("");
                candidates.push(format!("database.{unit}.DatabaseSheet.{widget}"));
            }
            candidates.push(format!("{sheet}.{widget}"));
        }
        candidates.push(widget.to_owned());
        candidates
    }

    /// Поиск по дереву ключей — `sub_470080`: точный ключ, затем спуск по контексту (кандидаты от частного к общему), промах — пустая строка.
    pub(in crate::level::scene) fn hot_line_lookup(&self, candidates: &[String]) -> String {
        let Some(table) = self.hot_line_table.as_ref() else {
            return String::new();
        };
        for key in candidates {
            if let Some(text) = table.get(key) {
                return text.clone();
            }
        }
        String::new()
    }

    /// Таблицы для карточек — лениво, один раз, при показе экрана, не при загрузке уровня (оригинал строит `Info`-объекты фабриками из тех же таблиц по первому спросу; как [`TradeUi::trader_table`]).
    pub(in crate::level::scene) fn ensure_catalog(&mut self, level: &LevelData) {
        if self.catalog.is_some() {
            return;
        }
        match crate::logic::handbook::HandbookCatalog::load(&level.assets) {
            Ok(catalog) => self.catalog = Some(catalog),
            Err(error) => eprintln!(
                "kdrport level {}: справочники карточек не читаются: {error}",
                level.name
            ),
        }
    }

    /// Вид вкладки database для юнита `page`: темы с записями (`unit_view`) — ОДИН список для рисования, навигации и гашения «непрочитано», чтобы не разошлись. Каталога нет — `None`: навигация мертва, виджеты пусты.
    pub(in crate::level::scene) fn view(
        &self,
        page: usize,
        level: &LevelData,
    ) -> Option<crate::logic::handbook::UnitView> {
        let catalog = self.catalog.as_ref()?;
        let unit = &crate::logic::handbook::UNITS.get(page)?;
        Some(crate::logic::handbook::unit_view(
            unit,
            &self.handbook,
            catalog,
            &level.item_tables,
            &level.strings,
        ))
    }

    /// Пуст ли ЮНИТ — по его собственному фильтру итератора (слот 2 юнита, `begin(fm=0) == end`), не по всему архиву: архив сущностей с техникой пуст для юнита `people` (фильтр 0x100) — аннотация 0x596090 в kdgame-journal.jsonl.
    pub(in crate::level::scene) fn unit_is_empty(&self, page: usize) -> bool {
        crate::logic::handbook::UNITS.get(page).is_none_or(|unit| {
            self.handbook
                .archive(unit.side)
                .iter(unit.filter, 0)
                .next()
                .is_none()
        })
    }

    /// ≙ `sub_5913A0`, ветка активации (`a2 == 1`): активным юнитом назначается первая НЕПУСТАЯ под-вкладка (прежний выбор не хранится), её текущая запись показывается, а показ гасит «непрочитано» (`sub_590DB0` и три брата).
    pub(in crate::level::scene) fn activate_first_nonempty(&mut self, level: &LevelData) {
        self.page = (0..crate::logic::handbook::UNITS.len())
            .find(|page| !self.unit_is_empty(*page))
            .unwrap_or(0);
        self.mark_current_read(level);
    }

    /// ≙ `sub_5913A0` с `a2 == 1` из клика по строчке `database_update`: активным становится ПЕРВЫЙ непустой юнит с непрочитанной записью (`slot2 == 0 && slot3 != 0`), в нём курсор встаёт на первую непрочитанную запись (`sub_594870`: темы по порядку, записи в теме по порядку) и показ гасит её бит. Непрочитанного нет — прежний выбор (`LABEL_26`).
    pub(in crate::level::scene) fn activate_unread(&mut self, level: &LevelData) {
        self.ensure_catalog(level);
        let unread_page = (0..crate::logic::handbook::UNITS.len()).find(|page| {
            let unit = &crate::logic::handbook::UNITS[*page];
            !self.unit_is_empty(*page)
                && self
                    .handbook
                    .archive(unit.side)
                    .iter(unit.filter, crate::logic::handbook::UNREAD)
                    .next()
                    .is_some()
        });
        let Some(page) = unread_page else {
            self.refresh_page(level);
            return;
        };
        self.page = page;
        if let Some(view) = self.view(page, level) {
            let first_unread = view
                .topics
                .iter()
                .enumerate()
                .find_map(|(topic, (_, records))| {
                    records
                        .iter()
                        .position(|node| node.flags & crate::logic::handbook::UNREAD != 0)
                        .map(|record| (topic, record))
                });
            if let Some(cursor) = first_unread {
                self.cursor[page] = cursor;
            }
        }
        self.mark_current_read(level);
    }

    /// ≙ `sub_5913A0`, ветка `a2 == 0` (повторный показ без перезапуска выбора): активный юнит опустел — сдвиг к первому непустому (`LABEL_26`); затем показ текущей записи.
    pub(in crate::level::scene) fn refresh_page(&mut self, level: &LevelData) {
        if self.unit_is_empty(self.page) {
            if let Some(first) =
                (0..crate::logic::handbook::UNITS.len()).find(|page| !self.unit_is_empty(*page))
            {
                self.page = first;
            }
        }
        self.mark_current_read(level);
    }

    /// Гасит бит 0 у записи на экране СЕЙЧАС; зовётся из активации, навигации и смены под-вкладки — там же, где оригинал зовёт `select`.
    pub(in crate::level::scene) fn mark_current_read(&mut self, level: &LevelData) {
        // Каталог нужен раскладке тем; при активации журнала он может быть ещё не прочитан.
        self.ensure_catalog(level);
        let Some(view) = self.view(self.page, level) else {
            return;
        };
        let unit = &crate::logic::handbook::UNITS[self.page];
        let Some((_, records)) = view.topics.get(self.cursor[self.page].0) else {
            return;
        };
        if let Some(node) = records.get(self.cursor[self.page].1) {
            self.handbook
                .mark_read(unit.side, node.type_mask, &node.sys_name);
        }
    }

    /// Стрелки листа database: `topic`/`record` — сдвиги (-1/0/+1). Смена темы сбрасывает запись на первую; границы зациклены в группе, как у дневника (`sub_58CD00`/`sub_58CD80` переставляют итератор на противоположный конец). Затем показывается новая запись — с гашением.
    pub(in crate::level::scene) fn navigate(
        &mut self,
        topic: isize,
        record: isize,
        level: &LevelData,
    ) {
        let Some(view) = self.view(self.page, level) else {
            return;
        };
        let page = self.page;
        let (topic_pos, record_pos) = self.cursor[page];
        let topic_count = view.topics.len();
        if topic_count == 0 {
            return;
        }
        if topic != 0 {
            let next = ((topic_pos as isize) + topic).rem_euclid(topic_count as isize) as usize;
            if next != topic_pos {
                self.cursor[page] = (next, 0);
            }
        }
        if record != 0 {
            let record_count = view.topics[self.cursor[page].0].1.len();
            if record_count > 0 {
                let next =
                    ((record_pos as isize) + record).rem_euclid(record_count as isize) as usize;
                self.cursor[page].1 = next;
            }
        }
        self.mark_current_read(level);
    }

    /// Клик по кнопке под-вкладки (`outfit`/`tech`/`forces`/`people`): пустой юнит кнопкой не является (`sub_470E40` его погасил), непустой становится активным и показывает свою текущую запись.
    pub(in crate::level::scene) fn switch(&mut self, widget: &str, level: &LevelData) {
        let Some(page) = crate::logic::handbook::UNITS
            .iter()
            .position(|unit| unit.widget == widget)
        else {
            return;
        };
        if self.unit_is_empty(page) {
            return;
        }
        self.page = page;
        self.mark_current_read(level);
    }

    /// Карточка текущей записи активного юнита — содержимое по виджетам (`sub_472150`): имя, описание, статы (`left`/`right`), баннер. Пустая тема — `None` (виджеты гасятся, `sub_472150(sheet, nullptr, ...)`).
    pub(in crate::level::scene) fn current_card(&self, level: &LevelData) -> Option<DatabaseCard> {
        let catalog = self.catalog.as_ref()?;
        let page = self.page;
        let unit = &crate::logic::handbook::UNITS[page];
        let view = self.view(page, level)?;
        let (_, records) = view.topics.get(self.cursor[page].0)?;
        let node = records.get(self.cursor[page].1)?;
        Some(DatabaseCard {
            name: catalog.display_name(unit.side, &node.sys_name, &level.item_tables),
            description: catalog.description(unit.side, &node.sys_name, &level.item_tables),
            stats: Self::card_rows(catalog, unit.side, node, level),
            banner: format!(
                "{}{}.tga",
                unit.banner_dir,
                crate::logic::handbook::HandbookCatalog::picture_stem(
                    unit.side,
                    &node.sys_name,
                    &level.item_tables
                )
            ),
        })
    }

    /// Колонки карточки «подпись — значение», подписи уже из `str_res`.
    /// Вещи: `{ДИЗ}` `sub_591F40` зовёт слот 1 класса прототипа (`0x591FC0 mov eax,[esi]` … `0x591FC5 call [eax+4]`, аргумент — пара строк `[ebp-0x38]`/`[ebp-0x2C]`, которые потом идут в `left`/`right`), тот же слот, что у окна описания предмета (`sub_54F8F0`), — потому колонки собирает [`crate::logic::item_card::item_card`]; прототип — по классу записи ([`crate::logic::carried::Carried::from_class`] ≙ `sub_536820`). Люди и техника — [`crate::logic::handbook::HandbookCatalog::stat_rows`].
    fn card_rows(
        catalog: &crate::logic::handbook::HandbookCatalog,
        side: crate::logic::handbook::Side,
        node: &crate::logic::handbook::Node,
        level: &LevelData,
    ) -> Vec<(String, String)> {
        if side == crate::logic::handbook::Side::Things {
            return crate::logic::carried::Carried::from_class(
                node.type_mask as i32,
                &node.sys_name,
                &level.item_tables,
            )
            .and_then(|item| {
                crate::logic::item_card::item_card(
                    &item,
                    &level.item_tables,
                    &level.strings,
                    &level.unit_inv_extra(),
                )
            })
            .map(|card| card.rows)
            .unwrap_or_default();
        }
        catalog
            .stat_rows(side, &node.sys_name)
            .into_iter()
            .map(|(key, value)| (level.strings.get(key).to_owned(), value))
            .collect()
    }

    /// Состояние четырёх кнопок под-вкладок: погашена (2) у пустого архива, зажата (1) у активной, норма (0) у остальных — `sub_470E40` + `sub_471260`.
    pub(in crate::level::scene) fn tab_states(&self) -> [usize; 4] {
        let mut states = [0usize; 4];
        for (index, state) in states.iter_mut().enumerate() {
            if self.unit_is_empty(index) {
                *state = 2;
            }
        }
        states[self.page] = if states[self.page] == 2 { 2 } else { 1 };
        states
    }

    /// Лист `DatabaseSheet`: кнопки под-вкладок и карточка.
    pub(in crate::level::scene) fn fill_sheet(
        screen: &mut crate::logic::interface::Screen,
        card: Option<&DatabaseCard>,
        tab_states: [usize; 4],
    ) {
        // Виджеты пустого архива: name/text пустые, баннера нет (`sub_472150(sheet, nullptr, ...)` + `sub_472440(sheet, byte_6820FC)`). `section` остаётся пустым: ключ `database.<вкладка>` в поставочных данных НЕ резолвится ни в одной таблице (recon-database-sheet.md §3.5) — повторяем промах str_res (пустая строка), текст не выдумываем.
        for (index, unit) in crate::logic::handbook::UNITS.iter().enumerate() {
            if let Some(button) = screen.widget_mut(unit.widget) {
                button.enabled = tab_states[index] != 2;
                crate::logic::screens::set_static_state(button, tab_states[index]);
            }
        }
        let empty = DatabaseCard {
            name: String::new(),
            description: String::new(),
            stats: Vec::new(),
            banner: String::new(),
        };
        let card = card.unwrap_or(&empty);
        set_widget_text(screen, "name", card.name.clone());
        set_widget_text(screen, "text", card.description.clone());
        // Двухколоночная карточка: подписи выровнены вправо (left), значения влево (right), обе колонки многострочные; подписи — ключи str_res, промах = пустая строка (sub_5230E0).
        let labels: Vec<&str> = card.stats.iter().map(|(label, _)| label.as_str()).collect();
        let values: Vec<&str> = card.stats.iter().map(|(_, value)| value.as_str()).collect();
        set_widget_text(screen, "left", labels.join("\n"));
        set_widget_text(screen, "right", values.join("\n"));
        set_widget_text(screen, "section", String::new());
    }
}
