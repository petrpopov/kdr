//! Вход: вид курсора, подсказки под ним и затуманенные персонажи.

use crate::level::scene::*;

impl GameScene {
    /// Блок B ≙ `0x56ED43`, `device->widget(0)` — есть ли ПОД КУРСОРОМ виджет интерфейса.
    ///
    /// Порядок ровно тот же, что у [`Self::screen_click`] (открытый экран забирает весь кадр,
    /// иначе спрашиваем HUD), но БЕЗ действия: `screen_click` нажимает виджет, а этот предикат
    /// только смотрит. Разъехаться они не могут — обе половины спрашивают один и тот же
    /// `Hud::hit_test`.
    ///
    /// Нужен потому, что первый аргумент [`cursor_manager::select_manager`] в оригинале —
    /// НАВЕДЕНИЕ, а не «клик проглочен»: `sub_56ED30` спрашивает виджет каждый кадр, задолго до
    /// любой кнопки мыши. До 2026-08-13 порт подавал туда ответ `screen_click`, потому что
    /// цепочка считалась только на клике.
    pub(in crate::level::scene) fn cursor_over_ui(&mut self, width: i32, height: i32) -> bool {
        if self.screens.current_name().is_some() {
            return true;
        }
        let Some((x, y)) = self.cursor_screen.map(|(x, y)| (x as i32, y as i32)) else {
            return false;
        };
        // Якоря должны быть применены до попадания точки в регион -- та же оговорка, что у
        // `Self::handle_hud_click`: кадра могло ещё не быть ни одного.
        if let Some(hud) = self.hud.as_mut() {
            hud.layout(width.max(1), height.max(1));
        }
        if self
            .hud
            .as_ref()
            .and_then(|hud| hud.hit_test(x, y))
            .is_some()
        {
            return true;
        }
        // ⛔ **Значки врагов и техники — ТОЖЕ интерфейс, и до 2026-08-29 их здесь не было.**
        // Замер владельца на живой игре: «клик по цифре не выделяет, а активный боец бежит в тот
        // гекс, который под цифрой». Причина ровно тут: раскладку значков знает
        // [`Self::icon_frame`], а не [`Self::hud`], поэтому курсор над значком считался курсором
        // над картой, менеджер выбирался ходовой, и клик уходил приказом идти.
        //
        // У оригинала такого раскола нет по устройству: значки — обычные дети `GameScreen`
        // (`GameScreen::EnemyIconMgr::EnemyIconAsWidget`, 39 слотов виджета), и `Widget::HitTest`
        // (слот 8) находит их наравне с кнопками.
        let icons = self.icon_frame(width.max(1), height.max(1));
        crate::level::enemy_icons::hit(&icons, crate::level::enemy_icons::ICON_SIZE, x, y).is_some()
    }

    /// Блок B ≙ `GameForm::updateCursor` (`0x570DA0`) — цепочка `sub_56ED30` КАЖДЫЙ КАДР.
    ///
    /// Разведка выписывает тракт целиком:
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
    /// То есть выбор менеджера — кадровый, а клик — его потребитель, а не наоборот. Порт до
    /// 2026-08-13 делал обратное (весь `sub_570DA0` жил внутри обработчика нажатия), и потому
    /// картинку курсора рисовать было нечем. [`Self::cursor_manager`]'s own doc.
    ///
    /// ⚠️ `mgr->test` (слот 2) НЕ портирован ни для одного из тринадцати менеджеров: порт
    /// воспроизводит СЕЛЕКТОР `sub_56ED30`, а не тела менеджеров. См. [`Self::cursor_kind`].
    pub(in crate::level::scene) fn refresh_cursor_manager(
        &mut self,
        width: i32,
        height: i32,
    ) -> CursorManager {
        self.refresh_cursor_pick_if_dirty();
        let over_ui = self.cursor_over_ui(width, height);
        let manager = cursor_manager::select_manager(
            over_ui,
            self.cursor_selection(),
            cursor_manager::adviser(self.held_keys, self.sticky_modes()),
            self.cursor_target(),
        );
        self.cursor_manager = manager;
        manager
    }

    /// Блок B ≙ `~CursorDeviceImp` (`0x55F580`) читает `device+0x54`: какой ВИД курсора
    /// показывать этот кадр.
    ///
    /// ⛔ **Из отказных картинок перенесена ОДНА — «нельзя» ходового менеджера над ЗАПЕЧАТАННОЙ
    /// клеткой** (п.13-хвост аудита, 28.09): `[ПСК sub_563700]` первым же делом пишет в снимок
    /// код `9` (`CT_CANNOTMOVE`) с пустыми подсказками, и только ветки приёма перекрывают его
    /// кодом `8` — то есть «нельзя» для ходового курсора — ЗНАЧЕНИЕ ПО УМОЛЧАНИЮ, а не реакция
    /// на конкретный отказ. Порт повторяет ровно эту грань: все шесть рёбер клетки под
    /// курсором запечатаны (стоимость ≥ [`hex::MOVE_BLOCK_THRESHOLD`]) —
    /// [`CursorManager::refused_kind`]; иначе [`CursorManager::written_kind`]. Прочие отказы
    /// (`gf_out_of_rng` и соседи — дальность/подход/MP) по-прежнему НЕ перенесены: их условия
    /// корпусом не пинингованы, и рисовать «нельзя» там, где оригинал писал бы «можно»,
    /// хуже, чем молчать. Расхождение сужено в `oracle/KNOWN_DIVERGENCES.md`.
    ///
    /// `None` у `accepted_kind` — это «разведка не прочитала писателя»; тогда остаётся
    /// [`CursorKind::Normal`], собственное значение конструктора снимка (`0x55F5C3`).
    ///
    /// **Вывод, не дизассемблер:** пока идёт активность ([`Self::player_input_locked`]),
    /// `sub_570DA0` не выполняется вовсе, а `GameForm::runManager` (`sub_56AE20`) начинал её с
    /// `sub_47B760(0, nullptr, …)` — сброса в `CT_NORMAL` без подсказок. Что рисует на её
    /// протяжении `ActivityInputManager`'s слот 1 (`sub_569E80`, «picks a CURSOR SHAPE and nothing
    /// else»), НЕ прочитано, поэтому порт держит стрелку.
    #[must_use]
    pub(in crate::level::scene) fn cursor_kind(&self) -> CursorKind {
        if self.player_input_locked() {
            return CursorKind::Normal;
        }
        // п.13-хвост: ходовой курсор над клеткой без единого проходимого ребра — «нельзя»
        // (запечатанный контейнер/стена/рамка карты; `sub_563700` пишет код 9 до веток приёма).
        if matches!(
            self.cursor_manager,
            cursor_manager::CursorManager::Move | cursor_manager::CursorManager::Rotate
        ) {
            let sealed = self
                .cursor_target_hex()
                .zip(self.grid.as_ref())
                .is_some_and(|(hex, grid)| {
                    grid.hexes.get(hex).is_some_and(|cell| {
                        cell.costs
                            .iter()
                            .all(|&cost| cost >= hex::MOVE_BLOCK_THRESHOLD)
                    })
                });
            if sealed {
                return self.cursor_manager.refused_kind();
            }
        }
        self.cursor_manager
            .written_kind(self.cursor_target())
            .unwrap_or(CursorKind::Normal)
    }

    /// Блок B ≙ `sub_47AB80`: путь картинки курсора и прямоугольник, куда её положить, —
    /// [`crate::level::cursor_draw::cursor_blit`] поверх [`Self::cursor_table`].
    ///
    /// `None`, когда рисовать нечего: мышь ещё ни разу не пришла, `Cursors.txt` не прочитан, или
    /// картинка целиком за краем экрана.
    #[must_use]
    pub(in crate::level::scene) fn cursor_quad(
        &self,
        width: i32,
        height: i32,
    ) -> Option<(String, crate::level::ui::Rect)> {
        let (x, y) = self.cursor_screen?;
        let picture = self.cursor_table.for_kind(self.cursor_kind())?;
        crate::level::cursor_draw::cursor_blit(picture, (x as i32, y as i32), (width, height))
    }

    /// **Имя цели под курсором** — первая из четырёх строк подсказки снимка.
    ///
    /// `[ДИЗ]` Семь `test` из тринадцати кладут первой строкой `sub_52B5B0(sub_5B23E0(цель))` —
    /// отображаемое имя, — и все семь красят её зелёным `0x00FF00`
    /// ([`crate::logic::cursors::HINT_TEXT`]). Кто именно и где это прочитано —
    /// [`CursorManager::writes_target_name`]. Это и есть замер владельца «имя рисуется для любого
    /// персонажа, с которым можно хоть как-то повзаимодействовать».
    ///
    /// Пустое имя не рисуется вовсе: `sub_55F580` подменяет пустую строку на `nullptr`, и
    /// `sub_47AF90` гасит виджет (`*(this+8) = a3 != nullptr`). В шипнутых данных пустых
    /// отображаемых имён четыре ([`PopulationPlacement::display_name`]).
    ///
    /// **Остальные строки больше не пустые.** Оригинальный тракт
    /// `56EE90 → 55F580 → 47B760 → 47AB80`
    /// несёт ЧЕТЫРЕ независимых строки/цвета, и теперь порт заполняет их теми же проверками,
    /// которыми гейтится клик — НЕ вторыми копиями решения:
    ///
    /// * [`CursorManager::Treatment`] — вторая строка: цена лечения «с подходом» (форма цены —
    ///   курсорная форма взлома `0x5625DD`: `(клеток волны − 1) × mp_per_hex + цена действия`),
    ///   читается вердиктом [`Self::treatment_verdict`] — тем же, что гейтит [`Self::use_medikit`].
    ///   Отказ «в бою МП меньше цены» — красная строка `aiu_no_mps_for_treat`.
    /// * [`CursorManager::Attack`] — вторая строка: цена режима (`shot::mp_cost`), третья:
    ///   вероятность в процентах, четвёртая: дистанция — всё из [`Self::price_shot`], того же
    ///   `attack::resolve_pull(…, 0 выстрелов, …)`, которым гейтится [`Self::fire_between`].
    ///   Отказы: пустой магазин — красная `aiu_no_ammo` (код `1` из `sub_528330`), короткие МП —
    ///   красная `gf_no_mps` (тот же предикат МП, что гейт 5 взлома). Линия огня и недоступный
    ///   режим строки НЕ получают: строка отказа для них в образе не восстановлена — «no line of
    ///   fire» это реплика-голос (`event_voice`), а не строка подсказки; молчание честнее выдумки.
    /// * [`CursorManager::Hack`] — вторая строка: шанс в процентах, третья: цена «с подходом»
    ///   (`0x5625DD`), — раскладка снята с таблицы строк `sub_562040`
    ///   (`docs/audit/m8/recon-hack.md` §3.2: «имя цели / шанс% / цена / —»). Вердикт —
    ///   [`crate::logic::hack::test`] над [`Self::hack_attempt`], тот же вызов, что перед броском;
    ///   отказ — красная строка его `str_res`-ключа.
    /// * [`CursorManager::Select`]/[`Use`]/[`Swap`]/[`Shipment`]/остальные — только имя; их
    ///   числовые строки это порт ещё не читал, и пустая строка здесь — то же «виджет погашен»,
    ///   что и у оригинала, когда менеджер не написал ничего.
    ///
    /// ⚠️ Гейт «менеджер ПРИНЯЛ» у порта смоделирован только для `Select`
    /// ([`CursorManager::written_kind`]); Treatment/Attack/Hack выбираются модификатором ДО
    /// классификации цели, поэтому их факты (и отказы) показываются ровно там, где оригинал
    /// писал бы красную причину, — закрытие расхождения «отказ не смоделирован» из
    ///
    /// ⚠️ Формат чисел (голый номер, `NN%`, целая дистанция) — выбор порта: собственное
    /// форматирование строк `test`'ов в образе не восстановлено; переносимы ЧИСЛА и их
    /// предикаты, а не литеральный текст.
    #[must_use]
    pub(in crate::level::scene) fn cursor_hint_lines(
        &mut self,
    ) -> [Option<(String, u32)>; crate::logic::cursors::HINT_LINES] {
        use crate::logic::cursors::{HINT_REFUSAL, HINT_TEXT};
        let mut lines: [Option<(String, u32)>; crate::logic::cursors::HINT_LINES] =
            Default::default();
        if self.player_input_locked() || !self.cursor_manager.writes_target_name() {
            return lines;
        }
        if self
            .cursor_manager
            .written_kind(self.cursor_target())
            .is_none()
        {
            return lines;
        }
        let Some(Pick::Body { id, .. }) = self.cursor_pick else {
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
        match self.cursor_manager {
            CursorManager::Treatment => {
                // Аудит §4: активная аптечка — у ЛЕКАРЯ (выделенного тела, 516A10
                // его хранилища); у пациента под курсором проверяется только HP.
                // Самолечение — healer == target, тот же путь.
                let healer = self.selected.unwrap_or(target);
                match self.treatment_verdict(healer) {
                    TreatmentVerdict::Dose { price, .. } => {
                        // «Цена с подходом»: форма `0x5625DD` — волна от актёра до пациента.
                        let price = self.selected.map_or(price, |actor| {
                            self.action_price_with_approach(actor, target, price)
                        });
                        lines[1] = Some((price.to_string(), HINT_TEXT));
                    }
                    TreatmentVerdict::OutOfMovePoints => {
                        lines[1] = Some((
                            self.strings.get("aiu_no_mps_for_treat").to_owned(),
                            HINT_REFUSAL,
                        ));
                    }
                    TreatmentVerdict::NoMedikit => {}
                }
            }
            CursorManager::Attack => {
                let Some(shooter) = self.selected else {
                    return lines;
                };
                match self.price_shot(shooter, target) {
                    Ok(probe) => {
                        lines[1] = Some((probe.mp_cost.to_string(), HINT_TEXT));
                        lines[2] = Some((format!("{}%", probe.accuracy_percent), HINT_TEXT));
                        lines[3] = Some((format!("{:.0}", probe.distance), HINT_TEXT));
                    }
                    Err(ShotProbeRefusal::NoAmmo) => {
                        lines[1] = Some((self.strings.get("aiu_no_ammo").to_owned(), HINT_REFUSAL));
                    }
                    Err(ShotProbeRefusal::NoMovePoints) => {
                        lines[1] = Some((self.strings.get("gf_no_mps").to_owned(), HINT_REFUSAL));
                    }
                    // Строки отказа в образе нет ни для одной из этих причин (см. док выше).
                    Err(ShotProbeRefusal::NothingToDo) => {}
                }
            }
            CursorManager::Hack => {
                let attempt = self.hack_attempt(self.selected, Some(target));
                match crate::logic::hack::test(&attempt) {
                    Ok(chance) => {
                        // Обратная дорога `success_chance`'а к целым процентам — без второй
                        // копии формулы: chance = percent * 0.01f (или ровно 1.0).
                        let percent = (chance / crate::logic::hack::PERCENT).round() as i32;
                        lines[1] = Some((format!("{percent}%"), HINT_TEXT));
                        if let Some(actor) = self.selected {
                            let cost =
                                self.action_price_with_approach(actor, target, hack::MP_COST);
                            lines[2] = Some((cost.to_string(), HINT_TEXT));
                        }
                    }
                    Err(refusal) => {
                        lines[1] = Some((
                            self.strings.get(refusal.str_res_key()).to_owned(),
                            HINT_REFUSAL,
                        ));
                    }
                }
            }
            // Эти менеджеры имён своих числовых строк порт ещё не читал: только имя.
            _ => {}
        }
        lines
    }

    /// «цена с подходом» — форма, снятая с курсора взлома
    /// (`0x5625DD`: `cost_shown = (dword_70FFD0[3*id] − 1) * mp_per_cell + цена действия`,
    /// `docs/audit/m8/recon-hack.md` §3.5). Волна — [`Self::blocker_toward`], та же, что у
    /// подхода взлома; целая (стоение вплотную, `cost == 1`) и недостижимая волна дают голую
    /// цену действия — подсказка не гейт, врать числом недостижимости она не должна.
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

    /// Те же строки, уже расставленные по кадру — `(текст, цвет, x, y)`.
    ///
    /// Смещения берутся из строки `Cursors.txt` ТОЙ картинки, что сейчас на курсоре
    /// ([`crate::level::cursor_draw::hint_line_positions`]), шрифт — общий на весь файл
    /// ([`crate::logic::cursors::CursorTable::font`], в поставке `mila_s`).
    #[must_use]
    pub(in crate::level::scene) fn cursor_hint_quads(&mut self) -> Vec<(String, u32, i32, i32)> {
        let Some((x, y)) = self.cursor_screen else {
            return Vec::new();
        };
        let Some(picture) = self.cursor_table.for_kind(self.cursor_kind()) else {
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
