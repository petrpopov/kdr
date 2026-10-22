//! Вход: вид курсора, подсказки под ним и затуманенные персонажи.

use crate::level::scene::*;

/// Отказ курсора атаки по предмету в руке — разбор и адреса в [`GameScene::attack_item_refusal`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::level::scene) enum AttackItemRefusal {
    /// В руке не оружие и не метательное (аптечка, сканер, имплант...): `gf_not_for_attack`, `%s` = имя предмета (`sub_537F60` = `info+40`).
    NotForAttack(String),
    /// Активного предмета нет вовсе: `gf_no_weap`.
    NoWeapon,
}

impl GameScene {
    /// Отказ `AttackCursorMgr::test` (`sub_561730`) по предмету в руке: две нижние ветки посетителя человека `sub_571250` (слот 3 таблицы `0x69412C`).
    ///
    /// ```text
    /// sub_571250
    ///   sub_516A10(info, 1)     оружие       -> sub_528330 ... sub_56F360, код 10 (принял)
    ///   sub_516A10(info, 0x304) метательное  -> sub_528670 ... sub_56F360, код 10 (принял)
    ///   sub_516A10(info, 0x7FF) что угодно   -> код 11, красная gf_not_for_attack(имя предмета)
    ///   ничего                               -> код 11, красная gf_no_weap
    /// ```
    ///
    /// Флаг «принял» (`[visitor+0x20]` = `[mgr+0x24]`) обе ветки отказа не ставят: `sub_561730` возвращает 0, `sub_570DA0` обнуляет менеджер кадра, и клик (`sub_568EB0`: приказ, код `0x2A`, выстрел) НЕ вызывается.
    ///
    /// Две нижние ветки `sub_571250` для ВЫДЕЛЕННОГО человека ([`AttackItemRefusal`]); `None` — в руке оружие или метательное (решают верхние ветки, у порта [`Self::price_shot`] и бросок), выделенного нет или он не человек (посетитель техники `sub_571990` не прочитан).
    #[must_use]
    pub(in crate::level::scene) fn attack_item_refusal(&self) -> Option<AttackItemRefusal> {
        let selection = self.cursor_selection()?;
        if !selection.is_human {
            return None;
        }
        let placement = self.try_body(self.world.selected?)?;
        // `0x571289 push 1` / `0x571443 push 0x304`: оружие и метательное — не отказ этой ступени.
        if Self::active_item_slot_of(placement, carried::class::WEAPON).is_some()
            || Self::active_item_slot_of(placement, carried::class::THROWN).is_some()
        {
            return None;
        }
        // `0x571623 push 0x7ff`: любой другой предмет в руке.
        Some(
            match Self::active_item_slot_of(placement, carried::class::ANY)
                .and_then(|slot| placement.inventory.slot(slot))
            {
                Some(item) => AttackItemRefusal::NotForAttack(self.item_label(item)),
                None => AttackItemRefusal::NoWeapon,
            },
        )
    }

    /// Красная строка отказа [`AttackItemRefusal`] — первая из четырёх (`sub_571250`: строка отказа идёт первым аргументом слота 6 устройства, цвет `0xFF0000`).
    #[must_use]
    fn attack_item_refusal_line(&self, refusal: &AttackItemRefusal) -> String {
        match refusal {
            AttackItemRefusal::NotForAttack(item) => self
                .level
                .strings
                .get("gf_not_for_attack")
                .replacen("%s", item, 1),
            AttackItemRefusal::NoWeapon => self.level.strings.get("gf_no_weap").to_owned(),
        }
    }

    /// ≙ `0x56ED43`, `device->widget(0)` — есть ли ПОД КУРСОРОМ виджет интерфейса. Порядок как у [`Self::screen_click`] (открытый экран забирает весь кадр, иначе спрашиваем HUD), но БЕЗ действия: `screen_click` нажимает виджет, этот предикат только смотрит; разъехаться они не могут — обе половины спрашивают один `Hud::hit_test`. Нужен, потому что первый аргумент [`cursor_manager::select_manager`] у оригинала — НАВЕДЕНИЕ, а не «клик проглочен»: `sub_56ED30` спрашивает виджет каждый кадр, задолго до любой кнопки мыши (порт подавал ответ `screen_click`, потому что цепочка считалась только на клике).
    pub(in crate::level::scene) fn cursor_over_ui(&mut self, width: i32, height: i32) -> bool {
        if self.ui.screens.current_name().is_some() {
            return true;
        }
        let Some((x, y)) = self.input.cursor_screen.map(|(x, y)| (x as i32, y as i32)) else {
            return false;
        };
        // Якоря применяются до попадания точки в регион — та же оговорка, что у `Self::handle_hud_click`: кадра могло ещё не быть ни одного.
        if let Some(hud) = self.ui.hud.as_mut() {
            hud.layout(width.max(1), height.max(1));
        }
        if self
            .ui
            .hud
            .as_ref()
            .and_then(|hud| hud.hit_test(x, y))
            .is_some()
        {
            return true;
        }
        // Значки врагов и техники — ТОЖЕ интерфейс («клик по цифре не выделяет, а активный боец бежит в тот гекс, который под цифрой»): раскладку значков знает [`Self::icon_frame`], а не [`UiRoot::hud`], поэтому курсор над значком считался курсором над картой, выбирался ходовой менеджер, и клик уходил приказом идти. У оригинала такого раскола нет: значки — обычные дети `GameScreen` (`GameScreen::EnemyIconMgr::EnemyIconAsWidget`, 39 слотов виджета), и `Widget::HitTest` (слот 8) находит их наравне с кнопками.
        let icons = self.icon_frame(width.max(1), height.max(1));
        crate::level::enemy_icons::hit(&icons, crate::level::enemy_icons::ICON_SIZE, x, y).is_some()
    }

    /// Форма игрока стоит под внутриигровым меню (или под окном конца игры — тот же диалог в режиме 2).
    ///
    /// {ДИЗ} `M`, `Esc` и кнопка 8 HUD приходят в `sub_56B350`, и его ПЕРВЫЙ вызов —
    /// `push 0 ×5; call sub_47B760` (`0x56B373..0x56B37D`): курсор игры переводится в состояние `0`
    /// (`CT_NORMAL`, стрелка) с четырьмя пустыми строками подсказки. Затем `sub_550AC0` ставит
    /// `OptionsDlg` текущей формой `FormMgr`, и пока он стоит, `GameFormImp`/`UsualInputManager`
    /// (`sub_56A420` → `sub_570DA0`, единственный, кто выбирает менеджер курсора и пишет его вид и
    /// подсказки) не вызывается вовсе. `Screens::show(7)` (`sub_4816D0`, `case 7`) флаг рисования
    /// курсора `sub_47B860` не трогает, в отличие от `case 0/8/9`: курсор рисуется, но это стрелка.
    /// Итог, который повторяет порт: пока меню поднято — стрелка, без подсказок, без цели под курсором
    /// (пик пуст, значит нет и подсветки гекса/маршрута).
    ///
    /// Так же стоит форма под каждым МОДАЛЬНЫМ окном уровня — все они вложенные циклы, и каждый
    /// перед циклом сам переводит курсор в стрелку без подсказок:
    /// * «Помощник» 1.8 — `{ПСК game.exe sub_4BA970}` `sub_4D5F30(0, 0, 0, 0)` перед циклом
    ///   `sub_48C4B0` (у `game.exe` это `sub_47B760` `kdgame`: состояние `0`, три пустые строки);
    /// * окно реплики — `{ПСК sub_45D720}` `sub_47B760(0, 0, 0, 0, 0)` (показ `DialogScreen`);
    /// * вопросы да/нет (выход на уровень, найм, «отдать предметы?», увольнение, удаление
    ///   импланта) — `sub_550A90` → `sub_46B260` → `sub_47A9C0` → `{ПСК sub_4764D0}`
    ///   `sub_47B760(0, 0, 0, 0, 0)`;
    /// * окно конца игры — тот же диалог меню (режим 2).
    ///
    /// Замечание владельца на 1.8: окно Помощника поверх бойца, а курсор «активный», как при
    /// наведении на бойца — порт спрашивал мир под окном. Ввод (клики, клавиши) эти окна и раньше
    /// глотали сами (`Self::pump_modals`), протекал только вид курсора, подсказка и цель под ним.
    #[must_use]
    pub(in crate::level::scene) fn game_form_under_modal(&self) -> bool {
        self.shell.options.is_some()
            || self.shell.game_ended.is_some()
            || self.helper_ui.window.is_some()
            || self.say.window.is_some()
            || self.questions.any_open()
    }

    /// ≙ `GameForm::updateCursor` (`0x570DA0`) — цепочка `sub_56ED30` КАЖДЫЙ КАДР:
    ///
    /// ```text
    /// sub_570DA0
    ///   ├─ sub_55D980        трассировка мыши -> CursorDeviceImp
    ///   ├─ sub_56ED30        selector -> idx
    ///   ├─ mgr->test(dev)    slot 2
    ///   ├─ ~CursorDeviceImp  sub_55F580 -> отрисовка картинки
    ///   └─ mgr->onClick()    slot 1, ТОЛЬКО при ЛКМ
    /// ```
    ///
    /// Выбор менеджера кадровый, клик — его потребитель (порт делал наоборот: весь `sub_570DA0` жил
    /// в обработчике нажатия, картинку курсора рисовать было нечем, [`CursorState::manager`]). ⚠️
    /// `mgr->test` (слот 2) портирован кусками: селектор `sub_56ED30` здесь, вид — [`Self::cursor_kind`];
    /// из отказов `test`, гасящих клик, перенесён только отказ атаки по предмету в руке
    /// ([`Self::attack_item_refusal`]).
    pub(in crate::level::scene) fn refresh_cursor_manager(
        &mut self,
        width: i32,
        height: i32,
    ) -> CursorManager {
        self.refresh_cursor_pick_if_dirty();
        // Подсказка «перегруз» и цена хода — по живому весу выбранного бойца, как у приказа идти ([`Self::start_move_along`] пересчитывает перед планом): выложенная из рюкзака вещь снимает перегруз под курсором сразу, а не после первого шага.
        if let Some(selected) = self.world.selected {
            self.refresh_movement_of(selected);
        }
        let over_ui = self.cursor_over_ui(width, height);
        let manager = cursor_manager::select_manager(
            over_ui,
            self.cursor_selection(),
            cursor_manager::adviser(self.input.held_keys, self.sticky_modes()),
            self.cursor_target(),
        );
        // YOLO «группа отряда»: при группе — свой выбор менеджера (выбрать / идти / ничего).
        let manager = self.group_cursor_manager(manager);
        self.cursor.manager = manager;
        manager
    }

    /// ≙ `~CursorDeviceImp` (`0x55F580`) читает `device+0x54`: какой ВИД курсора показывать в этом кадре.
    /// Из отказных картинок перенесена ОДНА — «нельзя» ходового менеджера над ЗАПЕЧАТАННОЙ клеткой: `{ПСК sub_563700}` первым делом пишет в снимок код `9` (`CT_CANNOTMOVE`) с пустыми подсказками, и только ветки приёма перекрывают его кодом `8`, то есть «нельзя» для ходового курсора — ЗНАЧЕНИЕ ПО УМОЛЧАНИЮ, а не реакция на конкретный отказ. Порт повторяет ровно эту грань: все шесть рёбер клетки под курсором запечатаны (стоимость ≥ [`hex::MOVE_BLOCK_THRESHOLD`]) — [`CursorManager::refused_kind`]; иначе [`CursorManager::written_kind`]. ОТСТУПЛЕНИЕ: прочие отказы (`gf_out_of_rng` и соседи — дальность/подход/MP) не перенесены: их условия корпусом не пинингованы, а рисовать «нельзя» там, где оригинал писал бы «можно», хуже, чем молчать. `None` у `accepted_kind` — «разведка не прочитала писателя»; остаётся [`CursorKind::Normal`], значение конструктора снимка (`0x55F5C3`).
    /// Вывод, не дизассемблер: пока идёт активность ([`Self::player_input_locked`]), `sub_570DA0` не выполняется, а `GameForm::runManager` (`sub_56AE20`) начинал её с `sub_47B760(0, nullptr, …)` — сброса в `CT_NORMAL` без подсказок. Что рисует на её протяжении слот 1 `ActivityInputManager` (`sub_569E80`, «picks a CURSOR SHAPE and nothing else»), не прочитано, поэтому порт держит стрелку.
    #[must_use]
    pub(in crate::level::scene) fn cursor_kind(&self) -> CursorKind {
        // {ОТСТ добавка порта}: открытая консоль глотает щелчки мира — над ней стрелка, над ссылкой её вывода «можно использовать».
        if self.console_open() {
            return if self.console_link_under_cursor().is_some() {
                CursorKind::CanUse
            } else {
                CursorKind::Normal
            };
        }
        // YOLO «приказы нескольким бойцам»: курсор спрашивает ту же проверку, что щелчок под ним ([`Self::cursor_input_locked`]; выключено — [`Self::player_input_locked`]).
        if self.cursor_input_locked() || self.game_form_under_modal() {
            return CursorKind::Normal;
        }
        // YOLO «подвинуть» (E5): зажатая клавиша перекрывает цепочку курсора.
        if let Some(kind) = self.push_cursor_kind() {
            return kind;
        }
        // Ходовой курсор над клеткой без единого проходимого ребра — «нельзя» (запечатанный контейнер/стена/рамка карты; `sub_563700` пишет код 9 до веток приёма).
        if matches!(
            self.cursor.manager,
            cursor_manager::CursorManager::Move | cursor_manager::CursorManager::Rotate
        ) {
            let sealed = self
                .cursor_target_hex()
                .zip(self.world.grid.as_ref())
                .is_some_and(|(hex, grid)| {
                    grid.hexes.get(hex).is_some_and(|cell| {
                        cell.costs
                            .iter()
                            .all(|&cost| cost >= hex::MOVE_BLOCK_THRESHOLD)
                    })
                });
            if sealed {
                return self.cursor.manager.refused_kind();
            }
        }
        // `sub_571250`: в руке не оружие (аптечка и т.п.) или пусто — код 11 `CT_CANNOTATTACK`.
        if self.cursor.manager == CursorManager::Attack && self.attack_item_refusal().is_some() {
            return self.cursor.manager.refused_kind();
        }
        // `sub_5663A0` над створкой открытой двери отказывает, не записав вида ([`Self::open_door_refuses_use`]): остаётся стрелка конструктора снимка.
        if self.cursor.manager == CursorManager::Use && self.cursor_over_refused_open_door() {
            return CursorKind::Normal;
        }
        self.cursor
            .manager
            .written_kind(self.cursor_target())
            .unwrap_or(CursorKind::Normal)
    }

    /// ≙ `sub_47AB80`: путь картинки курсора и прямоугольник, куда её положить ([`crate::level::cursor_draw::cursor_blit`] поверх [`CursorState::table`]). `None`, когда рисовать нечего: мышь ещё не приходила, `Cursors.txt` не прочитан или картинка целиком за краем экрана.
    #[must_use]
    pub(in crate::level::scene) fn cursor_quad(
        &self,
        width: i32,
        height: i32,
    ) -> Option<(String, crate::level::ui::Rect)> {
        let (x, y) = self.input.cursor_screen?;
        let picture = self.cursor.table.for_kind(self.cursor_kind())?;
        crate::level::cursor_draw::cursor_blit(picture, (x as i32, y as i32), (width, height))
    }

    /// Имя цели под курсором — первая из четырёх строк подсказки. {ДИЗ} Семь `test` из тринадцати
    /// кладут первой строкой `sub_52B5B0(sub_5B23E0(цель))` и красят зелёным `0x00FF00`
    /// ([`crate::logic::cursors::HINT_TEXT`]); кто — [`CursorManager::writes_target_name`] (замер
    /// владельца: «имя рисуется для любого персонажа, с которым можно хоть как-то
    /// взаимодействовать»). Пустое имя не рисуется: `sub_55F580` подменяет его `nullptr`,
    /// `sub_47AF90` гасит виджет (`*(this+8) = a3 != nullptr`); пустых имён на поставленных данных
    /// четыре ([`PopulationPlacement::display_name`](crate::logic::placement::PopulationPlacement::display_name)).
    /// Остальные строки — теми же проверками, что гейтят клик (тракт `56EE90 → 55F580 → 47B760 →
    /// 47AB80`, ЧЕТЫРЕ независимые строки/цвета): [`CursorManager::Treatment`] — цена лечения «с
    /// подходом» (`(клеток волны − 1) × mp_per_hex + цена действия`, форма из `0x5625DD`) по
    /// [`Self::treatment_verdict`], как у [`Self::use_medikit`]; отказ «в бою МП меньше цены» —
    /// красная `aiu_no_mps_for_treat`. [`CursorManager::Attack`] — цена режима (`shot::mp_cost`),
    /// вероятность %, дистанция из [`Self::price_shot`] (тот же `attack::resolve_pull(…, 0
    /// выстрелов, …)`, что гейтит [`Self::fire_between`]); отказы: пустой магазин — `aiu_no_ammo`
    /// (код `1` из `sub_528330`), короткие МП — `gf_no_mps`; линия огня и недоступный режим строки
    /// НЕ получают (в образе не восстановлена; «no line of fire» — голос `event_voice`).
    /// [`CursorManager::Hack`] — шанс %, цена «с подходом» (`0x5625DD`; раскладка с таблицы строк
    /// `sub_562040`: «имя / шанс% / цена / —»), вердикт [`crate::logic::hack::test`] над
    /// [`Self::hack_attempt`]; отказ — красная строка его `str_res`-ключа. Остальные
    /// ([`CursorManager::Select`]/`Use`/`Swap`/`Shipment`) — только имя (пустая строка =
    /// «виджет погашен»).
    /// ⚠️ Гейт «менеджер ПРИНЯЛ» смоделирован только для `Select`
    /// ([`CursorManager::written_kind`]) и для отказа `Attack` по предмету в руке
    /// ([`Self::attack_item_refusal`]: одна красная строка вместо имени); Treatment/Attack/Hack
    /// выбираются модификатором ДО классификации цели. Порядок атаки — `sub_56F360`: вероятность, цена режима, дистанция (голые целые). ОТСТУПЛЕНИЕ: формат чисел у лечения и взлома не прочитан (там голый номер и `NN%` — выбор порта).
    #[must_use]
    pub(in crate::level::scene) fn cursor_hint_lines(
        &mut self,
    ) -> [Option<(String, u32)>; crate::logic::cursors::HINT_LINES] {
        use crate::logic::cursors::{HINT_REFUSAL, HINT_TEXT};
        let mut lines: [Option<(String, u32)>; crate::logic::cursors::HINT_LINES] =
            Default::default();
        if self.cursor_input_locked() || self.game_form_under_modal() {
            return lines;
        }
        // YOLO «подвинуть» (E5): подпись режима вместо подписей цепочки.
        if let Some(push_lines) = self.push_cursor_lines() {
            return push_lines;
        }
        // Ходовой курсор над ГЕКСОМ: цена пути, а не имя цели.
        if self.cursor.manager == CursorManager::Move {
            lines[0] = self.move_price_line();
            return lines;
        }
        // `sub_571250`, ветки отказа по предмету: одна красная строка вместо имени цели.
        if self.cursor.manager == CursorManager::Attack {
            if let Some(refusal) = self.attack_item_refusal() {
                lines[0] = Some((self.attack_item_refusal_line(&refusal), HINT_REFUSAL));
                return lines;
            }
        }
        if !self.cursor.manager.writes_target_name() {
            return lines;
        }
        if self
            .cursor
            .manager
            .written_kind(self.cursor_target())
            .is_none()
        {
            return lines;
        }
        // Объект карты под Use-курсором: подпись пишет `sub_567540` (ветка `sub_5663A0` для не-сущности) {ДИЗ}. Над открытой дверью строки нет и с галкой «закрывать щелчком» (`sub_436BC0` требует `IsClosed()`).
        if self.cursor.manager == CursorManager::Use {
            if let Some(name) = self.cursor_object_name() {
                if let Some(label) = self.object_hint_label(&name) {
                    lines[0] = Some((label, HINT_TEXT));
                }
                return lines;
            }
        }
        let Some(Pick::Body { id, .. }) = self.cursor.pick else {
            return lines;
        };
        let Some(placement) = self.try_body(id as usize) else {
            return lines;
        };
        if placement.display_name.is_empty() {
            return lines;
        }
        let target = id as usize;
        lines[0] = Some((placement.display_name.clone(), HINT_TEXT));
        // Факты активного менеджера — ТЕМИ ЖЕ предикатами, что гейтят клик.
        match self.cursor.manager {
            CursorManager::Treatment => {
                // Активная аптечка — у ЛЕКАРЯ (выделенного тела, `516A10` его хранилища); у пациента под курсором проверяется только HP. Самолечение — healer == target, тот же путь.
                let healer = self.world.selected.unwrap_or(target);
                match self.treatment_verdict(healer) {
                    TreatmentVerdict::Dose { price, .. } => {
                        // «Цена с подходом»: форма `0x5625DD` — волна от актёра до пациента.
                        let price = self.world.selected.map_or(price, |actor| {
                            self.action_price_with_approach(actor, target, price)
                        });
                        lines[1] = Some((price.to_string(), HINT_TEXT));
                    }
                    TreatmentVerdict::OutOfMovePoints => {
                        lines[1] = Some((
                            self.level.strings.get("aiu_no_mps_for_treat").to_owned(),
                            HINT_REFUSAL,
                        ));
                    }
                    TreatmentVerdict::NoMedikit => {}
                }
            }
            CursorManager::Attack => {
                let Some(shooter) = self.world.selected else {
                    return lines;
                };
                match self.price_shot(shooter, target) {
                    Ok(probe) => {
                        // {ПСК sub_56F360} строки 2/3/4 слота 6 = (a2 = вероятность, a3 = цена режима, расстояние `sub_527160`) — подписи «шансы»/«О.Х.» запечены в `CanAttackCursor.tga` у строк 1 и 2; числа печатаются голыми целыми (`operator<<(int)` в `sub_55F240`), без «%».
                        lines[1] = Some((probe.accuracy_percent.to_string(), HINT_TEXT));
                        lines[2] = Some((probe.mp_cost.to_string(), HINT_TEXT));
                        lines[3] = Some((format!("{:.0}", probe.distance), HINT_TEXT));
                    }
                    Err(ShotProbeRefusal::NoAmmo) => {
                        lines[1] = Some((
                            self.level.strings.get("aiu_no_ammo").to_owned(),
                            HINT_REFUSAL,
                        ));
                    }
                    Err(ShotProbeRefusal::OutOfRange) => {
                        lines[1] = Some((
                            self.level.strings.get("aiu_out_of_rng").to_owned(),
                            HINT_REFUSAL,
                        ));
                    }
                    Err(ShotProbeRefusal::NoMovePoints) => {
                        lines[1] =
                            Some((self.level.strings.get("gf_no_mps").to_owned(), HINT_REFUSAL));
                    }
                    // Строки отказа в образе нет ни для одной из этих причин (см. док выше).
                    Err(ShotProbeRefusal::NothingToDo) => {}
                }
            }
            CursorManager::Hack => {
                let attempt = self.hack_attempt(self.world.selected, Some(target));
                match crate::logic::hack::test(&attempt) {
                    Ok(chance) => {
                        // Обратная дорога `success_chance` к целым процентам — без второй копии формулы: chance = percent * 0.01f (или ровно 1.0).
                        let percent = (chance / crate::logic::hack::PERCENT).round() as i32;
                        lines[1] = Some((format!("{percent}%"), HINT_TEXT));
                        if let Some(actor) = self.world.selected {
                            let cost =
                                self.action_price_with_approach(actor, target, hack::MP_COST);
                            lines[2] = Some((cost.to_string(), HINT_TEXT));
                        }
                    }
                    Err(refusal) => {
                        lines[1] = Some((
                            self.level.strings.get(refusal.str_res_key()).to_owned(),
                            HINT_REFUSAL,
                        ));
                    }
                }
            }
            // Числовых строк этих менеджеров порт не читал: только имя.
            _ => {}
        }
        lines
    }

    /// Имя объекта карты под курсором — тот же разбор пика, что у [`Self::cursor_target`] (луч kind 4 либо гекс с объектом реестра).
    #[must_use]
    pub(in crate::level::scene) fn cursor_object_name(&self) -> Option<String> {
        match self.cursor.pick {
            Some(Pick::Named { id, .. }) => self
                .object_name_by_index(id as usize)
                .and_then(|name| self.usable_named_object(&name)),
            Some(Pick::Hex { hex, .. }) => self.usable_object_on_hex(hex),
            _ => None,
        }
    }

    /// Подпись курсора над объектом — `sub_567540` {ДИЗ}: `sub_522080` берёт подпись `use` (`str_res`, `sub_5230E0`), только если `sub_436BC0` = «есть `use`, есть свойство двери, `IsClosed()`» ([`crate::logic::doors::Doors::is_closed`]). Иначе — запись бюро (`sub_578040`): консоль `gf_console`, ящик `gf_store`. Ни того ни другого — строки нет. Поэтому над ОТКРЫТОЙ дверью подписи нет, а над открытым сейфом вместо «Сейф» — «ящик» бюро.
    #[must_use]
    pub(in crate::level::scene) fn object_hint_label(&self, name: &str) -> Option<String> {
        let object = self.objects.level.by_name(name).next()?;
        let closed_with_use = object.own_use_label().filter(|label| {
            self.objects.doors.is_usable(name, Some(label)) && self.objects.doors.is_closed(name)
        });
        let key = match closed_with_use {
            Some(label) => label.to_owned(),
            None => object.bureau_caption()?,
        };
        Some(self.level.strings.get(&key).to_owned())
    }

    /// Единственная строка ходового курсора ≙ `MoveCursorMgr::test` (`sub_563700`) + визитор `sub_572470`: цена маршрута до гекса под курсором. {ДИЗ 0x572636..0x572690} цена = число прыжков волны проходимости до гекса × очков за гекс (целое `imul`); повороты и смена стойки в неё не входят. В бою и при цене больше остатка очков число ЗАМЕНЯЕТСЯ на `остаток − цена` (отрицательное, красное: это нехватка, а не цена); вне боя гейт `sub_5C3800` оставляет цену целиком. Цвет: `> 0` зелёный, иначе красный (`0x563700`, `v34`). Перегруз (вес больше лимита) — красная `gf_weight_overload` вместо числа. Гекс не достигнут волной (`dist == -1`), собственный гекс (цена 0) и нет выделенного — строки нет (`test` возвращает 0, курсор «нельзя»). ОТСТУПЛЕНИЕ: «нет выделенного» оригинал подписывает красной `gf_no_ent`, `gf_out_of_lvl` — вне уровня; порт не рисует ни ту, ни другую (первая недостижима: без выделенного менеджер не `Move`).
    #[must_use]
    fn move_price_line(&self) -> Option<(String, u32)> {
        use crate::logic::cursors::{HINT_REFUSAL, HINT_TEXT};
        // {ВЫВ решение порта} YOLO «вне боя без цены хода»: у оригинала строка есть и вне боя.
        if !self.combat_mode() && yolo_on(crate::core::config::YOLO_PEACE_HIDE_MOVE_COST_KEY) {
            return None;
        }
        let actor = self.world.selected?;
        let target = self.cursor_target_hex()?;
        let placement = self.try_body(actor)?;
        // Техника (нет снимка шагов): цену берёт `sub_5726B0` из своего пула, он не прочитан.
        let movement = placement.movement.as_ref()?;
        if movement.overloaded {
            return Some((
                self.level.strings.get("gf_weight_overload").to_owned(),
                HINT_REFUSAL,
            ));
        }
        let sealed = self.world.sealed_grid.as_ref()?;
        let mut occupancy = self.walker_occupancy(actor, placement);
        // YOLO «приказы нескольким бойцам»: цена — по тому же пути, что построит приказ ([`Self::reserve_concurrent_routes`]).
        self.reserve_concurrent_routes(actor, &[], &mut occupancy);
        let field = PassField::compute(sealed, placement.hex, occupant_lookup(&occupancy));
        let hexes = i64::from(field.distance(target)?);
        let mut price = hexes * i64::from(movement.mp_per_hex);
        if price == 0 {
            return None;
        }
        let balance = i64::from(placement.current_mp.unwrap_or(0));
        if self.world.combat.current && price > balance {
            price = balance - price;
        }
        let colour = if price > 0 { HINT_TEXT } else { HINT_REFUSAL };
        Some((price.to_string(), colour))
    }

    /// «Цена с подходом» — форма, снятая с курсора взлома (`0x5625DD`: `cost_shown = (dword_70FFD0[3*id] − 1) * mp_per_cell + цена действия`). Волна — [`Self::blocker_toward`], та же, что у подхода взлома; целая (стояние вплотную, `cost == 1`) и недостижимая волна дают голую цену действия: подсказка не гейт и числом недостижимости врать не должна.
    #[must_use]
    pub(in crate::level::scene) fn action_price_with_approach(
        &self,
        actor: usize,
        target: usize,
        price: i32,
    ) -> i32 {
        let Some(actor_body) = self.try_body(actor) else {
            return price;
        };
        let per_hex = actor_body
            .movement
            .as_ref()
            .map_or(0, |movement| movement.mp_per_hex);
        let cells = self
            .try_body(target)
            .and_then(|_| self.blocker_toward(actor_body.hex, target))
            .map_or(1, |blocker| i32::try_from(blocker.cost.max(1)).unwrap_or(1));
        (cells - 1) * per_hex + price
    }

    /// Те же строки, расставленные по кадру — `(текст, цвет, x, y)`. Смещения — из строки `Cursors.txt` ТОЙ картинки, что сейчас на курсоре ([`crate::level::cursor_draw::hint_line_positions`]), шрифт общий на весь файл ([`crate::logic::cursors::CursorTable::font`], в поставке `mila_s`).
    #[must_use]
    pub(in crate::level::scene) fn cursor_hint_quads(&mut self) -> Vec<(String, u32, i32, i32)> {
        let Some((x, y)) = self.input.cursor_screen else {
            return Vec::new();
        };
        let Some(picture) = self.cursor.table.for_kind(self.cursor_kind()) else {
            return Vec::new();
        };
        let positions =
            crate::level::cursor_draw::hint_line_positions(picture, (x as i32, y as i32));
        self.cursor_hint_lines()
            .into_iter()
            .zip(positions)
            .filter_map(|(line, (x, y))| line.map(|(text, colour)| (text, colour, x, y)))
            .collect()
    }
}
