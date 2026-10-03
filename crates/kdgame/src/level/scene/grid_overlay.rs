//! Слои оверлея сетки: путь, волна, метки, якорный оверлей, маршрут под курсором.

use crate::level::scene::*;

impl GameScene {
    /// Гекс, от которого строятся слои `front`/`path` [`Self::grid_overlay_layers`]: гекс [`Self::selected`], когда что-то выбрано («оверлей от выделенного»), иначе [`Self::squad_anchor_hex`] — сессия без выбора сохраняет прежний предпросмотр.
    #[must_use]
    pub(in crate::level::scene) fn overlay_anchor_hex(&self) -> Option<usize> {
        self.selected_hex().or_else(|| self.squad_anchor_hex())
    }

    /// [`PopulationPlacement::movement`] ЯКОРЯ оверлея — `None`, когда якоря нет вовсе ИЛИ у стоящего на нём тела снимка не было (нет `unit_inv.txt`, либо якорь `tech.txt`/торговец). Читает [`Self::cursor_route_cost`].
    /// Быстрый путь: если [`Self::anchored_overlay`] уже закэширован для ЭТОГО якоря, [`AnchoredOverlay::anchor_movement`] берётся прямо с него — без выделений (поле объясняет, зачем: свежее выделение [`Self::occupancy_by_hex`] на каждый `cursor_route_cost` — то двойное выделение, которого [`Self::grid_overlay_layers`] избегает для `front`).
    /// Медленный путь: разовый [`Self::occupancy_by_hex`], когда свежего кэша ещё нет (зов до первого [`Self::grid_overlay_layers`] для этого якоря — тесты и вызывающий, которому нужна лишь статистика якоря).
    #[must_use]
    pub(in crate::level::scene) fn overlay_anchor_movement(
        &self,
    ) -> Option<&crate::logic::movepoints::CharacterMovement> {
        let index = self.overlay_anchor_index()?;
        self.try_body(index)
            .and_then(|placement| placement.movement.as_ref())
    }

    /// Какое тело держит гекс якоря оверлея — единый поиск для [`Self::overlay_anchor_movement`] и читателей живых ОД ниже, с тем же делением быстрый путь по кэшу / [`Self::occupancy_by_hex`].
    #[must_use]
    pub(in crate::level::scene) fn overlay_anchor_index(&self) -> Option<usize> {
        let hex = self.overlay_anchor_hex()?;
        if let Some(anchored) = self.anchored_overlay.as_ref() {
            if anchored.anchor == hex {
                return anchored.anchor_index;
            }
        }
        let occupancy = self.occupancy_by_hex();
        let index = occupancy.get(hex).copied().flatten()?;
        usize::try_from(index).ok()
    }

    /// ЖИВОЙ баланс ОД якоря ([`PopulationPlacement::current_mp`]) — по нему цену считает каждый потребитель ОД сцены, а не по снимку начала хода.
    #[must_use]
    pub(in crate::level::scene) fn overlay_anchor_current_mp(&self) -> Option<i32> {
        self.try_body(self.overlay_anchor_index()?)
            .and_then(|placement| placement.current_mp)
    }

    /// Лимит хода В ГЕКСАХ того, кто стоит на якоре оверлея: `sub_581A90` `MP / mp_per_hex` по ЖИВОМУ балансу ([`crate::logic::movepoints::hex_budget`], он же даёт `0` перегруженному).
    /// Проверка боя — ПЕРВАЯ, до всего про якорь: короткое замыкание `sub_530530` (`sub_5C3800() || cost <= budget + 1`, дизассемблер `0x530550`): вне боя доступны все достижимые гексы — какое бы тело ни было якорем и мог ли порт посчитать настоящий лимит.
    /// Раньше снимок движения спрашивался первым, и вне боя тело со снимком получало `u32::MAX`, а машина/торговец без него — 6-гексовый отладочный фолбэк: два правила там, где у оригинала одно. [`GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES`] — фолбэк «настоящее число недоступно», достижим только в бою.
    #[must_use]
    pub(in crate::level::scene) fn overlay_anchor_budget_hexes(&self) -> u32 {
        if !self.combat_mode {
            return u32::MAX;
        }
        let Some(movement) = self.overlay_anchor_movement() else {
            return GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES;
        };
        movepoints::hex_budget(
            self.overlay_anchor_current_mp().unwrap_or(0),
            movement.mp_per_hex,
            movement.overloaded,
        )
    }

    /// Гекс [`Self::selected`] или `None`, когда ничего не выбрано (или номер тела освободился — `disappear` его освобождает, поэтому это остаётся поиском, а не предположением).
    #[must_use]
    pub(in crate::level::scene) fn selected_hex(&self) -> Option<usize> {
        self.selected
            .and_then(|index| self.try_body(index))
            .map(|placement| placement.hex)
    }

    /// Гекс, который сообщает [`Self::cursor_pick`], или `None`, когда курсор не над гексом (над телом, над ничем, [`Self::tactical_cursor`] выключен с устаревшим/пустым пиком, пик ещё не считался): гекс и сущность взаимоисключающи ([`crate::logic::pick::Pick::hex`]) — `None` и при наведении на реальное тело.
    /// Читает то, что [`Self::cursor_pick`] держит СЕЙЧАС, а не выводит из состояния [`Self::tactical_cursor`]: [`Self::debug_set_cursor_hex`] пишет [`Self::cursor_pick`] напрямую, минуя экранную проекцию [`Self::update_cursor_pick`], поэтому может вернуть `Some` и при `tactical_cursor == false` — на этом стоит хук `cursor=HEX` в `examples/shoot.rs` (предпросмотр маршрута без окна, мыши и тактического режима).
    #[must_use]
    pub(in crate::level::scene) fn cursor_target_hex(&self) -> Option<usize> {
        self.cursor_pick.as_ref().and_then(Pick::hex)
    }

    /// Четыре слоя тактического оверлея гексов для текущей сетки/отряда/выбора/курсора. `&mut self`: ведёт [`Self::anchored_overlay`] (кэш, [`AnchoredOverlay`]); по-прежнему зовётся без [`Self::render`]/`KeyG` (`examples/shoot.rs` с флагом `grid` нужен `mut`-биндинг).
    /// Тихо возвращает на любой случай «показать нечего» (нет сетки; сетка, где никто из команды отряда не расставлен) — их уже один раз сообщила загрузка (`no population: ...`), повтор на каждый вызов засорял бы stderr.
    /// * `path` — МАРШРУТ ИДУЩЕГО ТЕЛА ([`Self::moving_route_hexes`]), слой `PathShowDrv` и никого другого. Зажигается, когда приказ строит активность ([ДИЗ] `0x5C01F8` заполняет, `0x5C0208` включает, оба в `PathShowDrv::ctor` `0x5C0190`), теряет гекс на каждом шаге ([ДИЗ] слот 2 `0x5C0300`: `0x5C032D` перезаполняет укороченный вектор, `0x5C033D` включает снова)
    ///   и гаснет с концом ходьбы ([ДИЗ] dtor `0x5C0271`, слот 1 `0x5C0379`). ⛔ Раньше порт рисовал здесь маршрут до гекса под КУРСОРОМ, чего движок не делает вовсе (`recon-path-preview.md`: класс строится из одного места, `sub_5AD870` под `test bl,0x10`, фабрика всегда кончается `MoveActivity::ctor`, обработчика движения мыши в цепочке нет).
    ///   Предпросмотр по наведению остался отладочной опцией порта [`Self::path_preview`], по умолчанию ВЫКЛЮЧЕН: с ней — маршрут до [`Self::cursor_target_hex`] в зоне досягаемости, иначе до ДАЛЬНЕЙШЕГО достижимого гекса сетки (ничьи — к наименьшему индексу; так всегда показывал флаг `grid` `examples/shoot.rs` без курсора), идущая ходьба побеждает;
    /// * `front`/`joint` — [`AnchoredOverlay::front`]/[`AnchoredOverlay::joint`] как есть (цепочка `sub_5C1E80` → `sub_55C270` → `sub_55D3B0` → `sub_55A080` — в доке [`AnchoredOverlay`], там же почему кэш по якорю);
    /// * `land` — всегда пуст: зоны высадки/транспорта вне охвата.
    /// Оба волновых запроса получают [`Self::occupancy_by_hex`] как `occupant`, а не `|_| None`: поставленное тело блокирует флуд, `front`/`path` обходят занятые гексы.
    ///
    /// # Когда `front` перестраивается — и почему НЕ пока тело идёт
    ///
    /// Подсветка дальности — слой `1` отрисовщика оверлея оригинала (`sub_5478C0(1, …)`), и этот слой публикуют ровно две функции:
    /// * `sub_527060(entity)` — флудит от `entity` (`sub_55C270(…, 0, 3)`) и публикует слой `1` заново (`push 1` в `0x5270ee`, прочитано по байтам: Hex-Rays приписывает его `sub_546870`, не берущему аргументов — артефакт в доке [`crate::logic::path::PassField::border`]). Вызывающие — `sub_572720`/`sub_572760` (выбор) и `sub_5731D0`/`sub_573240`/`sub_5732F0` (`Switch2Run`/`Switch2Sit`/`Switch2Stand`, переоценивающие гекс);
    /// * `sub_5C1E80` — зовётся из ОДНОГО места, `sub_5C27D0`, и только на ветке, которая только что отцепила ЗАВЕРШЁННУЮ активность и нашла список активностей пустым (`if (**this == *this) sub_5C1E80();`).
    /// Оригинал перестраивает подсветку при выборе, смене походки/стойки и когда очередь активностей ОПУСТЕЛА — по концу ходьбы, от гекса, где тело оказалось; не на каждый вошедший гекс. Во время ходьбы видимо сжимается слой `0`, линия ПУТИ, у которой `PathShowDrv` (`sub_5C0300`) снимает точку на шаг.
    /// Порт так же: кэш ключуется гексом якоря, три события выше сбрасывают его явно (`Self::try_select` через смену якоря, `Self::set_gait`, `Self::advance_active_movement` по прибытии) плюс одно без аналога — смена [`Self::refresh_combat_mode`] (вне боя дальность порта неограничена). `tests/logic_movement.rs` `the_move_range_zone_is_not_rebuilt_while_the_body_is_still_walking` закрепляет «не на каждый гекс» на реальной карте и падает, если кэш считать вечно устаревшим.
    /// Уровень доказательств: «ровно две функции публикуют слой `1`» ИЗМЕРЕНО, не выведено: слот — первый стековый аргумент `sub_5478C0`, все шесть мест вызова в образе дизассемблированы (`push <slot>` перед `call sub_546870`, чей результат становится `ecx`):
    /// ```text
    /// sub_5C0190  slot 0 (path)     sub_527060  slot 1 (FRONT)
    /// sub_5C0300  slot 0 (path)     sub_5C1E80  slot 1 (FRONT)
    /// sub_526E50  slot 2 (joint)    sub_526FB0  slot 3 (land)
    /// ```
    /// Это же подтверждает, что `PathShowDrv` (`sub_5C0300`) трогает слой `0` и никогда `1`, и независимо подтверждает нумерацию `SLOT_PATH`/`SLOT_FRONT`/`SLOT_JOINT`/`SLOT_LAND` в `grid_pass`. Остальное названное здесь — КТО зовёт `sub_527060`, ветка опустевшей очереди `sub_5C27D0`, что `PathShowDrv` снимает за шаг — только Hex-Rays.
    #[must_use]
    pub fn grid_overlay_layers(&mut self) -> GridOverlayLayers {
        let Some(grid) = self.grid.as_ref() else {
            return GridOverlayLayers::default();
        };
        // ⛔ `path` и `front` — функции курсора и выбора ИГРОКА, а во время хода компьютера текущая форма не игровая, а `HMForm`: `HMForm::on_enter` (`sub_5502B0`) открывает экран `8` тем же открывателем, что отбирает ввод камеры (`sub_522510(0)`), и механизм этих слоёв выключается у источника.
        // Следствие видел живой прогон: когда мир стал просвечивать сквозь наблюдаемый ход врага, предпросмотр маршрута игрока всё ещё гонялся за мышью поверх него.
        // ⚠️ `joint` с ними НЕ гейтится — измерено: слой 2 включается на входе в уровень (`sub_50E610`/`sub_50EC10`) и ни одно из десяти мест вызова `sub_547BB0` его не выключает, зоны выхода горят и на ходу компьютера.
        if self.forms.current() != crate::logic::hidden_movement_screen::Form::Game {
            return GridOverlayLayers {
                joint: Self::joint_hexes(grid),
                ..GridOverlayLayers::default()
            };
        }
        // Слой `PathShowDrv`, построенный ДО гейта якоря намеренно: у оригинала серый маршрут принадлежит АКТИВНОСТИ, а не выбору ([ДИЗ] `recon-path-preview.md` §3 — от выбора зависят только `front` (`sub_527060`/`sub_52C620`) и `land` (`sub_526FB0`/`sub_52C600`)).
        // Тело, идущее дальше со сброшенным выбором, сохраняет маршрут зажжённым, как там, а не теряет его из-за раннего возврата.
        let walking_path: Vec<[f32; 3]> = self
            .moving_route_hexes()
            .into_iter()
            .filter_map(|index| grid.hexes.get(index).map(|hex| hex.center))
            .collect();
        // У ВЫДЕЛЕННОГО СИДЯЩЕГО нет диапазона ходьбы — его «фронт» это круг клеток высадки вокруг НОСИТЕЛЯ ([`crate::logic::carrier::drop_cells`], тот же список, что выбирает клетку клика [`Self::alight_at_cursor`]): «вокруг машины с выделенным персонажем должен быть круг активных точек, куда он может высадиться» (просьба владельца).
        // Волна от собственной клетки сидящего не строится вовсе: его клетка — точка посадки, давно не его. Поведение оригинала для этого случая не разведано — ОТСТУПЛЕНИЕ.
        if let Some(selected) = self
            .selected
            .filter(|&index| self.carrier_of(index).is_some())
        {
            let Some(carrier) = self.carrier_of(selected) else {
                return GridOverlayLayers::default();
            };
            let Some(placement) = self.try_body(carrier) else {
                return GridOverlayLayers::default();
            };
            let occupied: Vec<bool> = self
                .occupancy_by_hex()
                .iter()
                .map(Option::is_some)
                .collect();
            let landing =
                carrier::drop_cells(grid, &occupied, placement.hex, placement.footprint_rings)
                    .into_iter()
                    .filter_map(|index| grid.hexes.get(index).map(|hex| hex.center))
                    .collect();
            // ≙ `sub_585D60` [ПСК 0x585D60]: фронт-слой (зелёную зону) оригинал рисует ТОЛЬКО в бою — `v3 = sub_5C3800(); if (v3 == 0 && слой включён) рисовать`. Это СЛОТ на отрисовке, не на содержимом, поэтому круг высадки гейтится тем же условием: вне боя слой погашен ЦЕЛИКОМ, какого бы содержимого ни нёс.
            let front = if self.marks_wave_front && self.combat_mode {
                landing
            } else {
                Vec::new()
            };
            return GridOverlayLayers {
                path: if self.marks_path {
                    walking_path
                } else {
                    Vec::new()
                },
                front,
                joint: Self::joint_hexes(grid),
                land: Vec::new(),
            };
        }
        let Some(sealed) = self.sealed_grid.as_ref() else {
            return GridOverlayLayers::default();
        };
        let Some(anchor_hex) = self.overlay_anchor_hex() else {
            return GridOverlayLayers {
                // Тот же гейт `sub_522910` index-0, что у полного пути ниже.
                path: if self.marks_path {
                    walking_path
                } else {
                    Vec::new()
                },
                joint: Self::joint_hexes(grid),
                ..GridOverlayLayers::default()
            };
        };

        // Кэш устарел, когда якорь СДВИНУЛСЯ, и иначе только когда его явно сбросили — полный набор событий, на которых оригинал перестраивает подсветку, и какие `self.anchored_overlay = None` их воспроизводят, в доке метода. Намеренно НЕ ключуется живым лимитом: так было, и это гоняло весь флуд `PassField::compute` на каждый пройденный гекс
        // ПЛЮС рисовало каждый флуд от УСТАРЕВШЕГО гекса тела (`placement.hex` пишется лишь по прибытии). Замер на `radar`, одна ходьба в 643 тика с вызовом метода на тик: 87.2 мс при ключе по лимиту против 15.1 мс при ключе по одному якорю.
        let stale = match self.anchored_overlay.as_ref() {
            None => true,
            Some(cached) => cached.anchor != anchor_hex,
        };
        if stale {
            let occupancy = self.occupancy_by_hex();
            let field = PassField::compute(sealed, anchor_hex, occupant_lookup(&occupancy));
            // Какое тело занимает гекс якоря — решается ОДИН раз здесь (переиспользуя `occupancy`, уже построенный для `occupant_lookup`) и кэшируется в `AnchoredOverlay`: настоящий лимит `MP / mp_per_hex` ниже И быстрый путь `Self::overlay_anchor_movement` читают одно разрешение, промах кэша платит одно выделение `occupancy_by_hex`, не два-три (`AnchoredOverlay::anchor_index`).
            let anchor_index = occupancy
                .get(anchor_hex)
                .copied()
                .flatten()
                .and_then(|index| usize::try_from(index).ok())
                // `R4a1`: границей номера была длина списка, а у списка с дырами её нет — спрашивается наличие записи.
                .filter(|&number| self.try_body(number).is_some());
            self.anchored_overlay = Some(AnchoredOverlay {
                anchor: anchor_hex,
                field,
                front: Vec::new(),
                joint: Vec::new(),
                anchor_index,
            });
            // Читается ПОСЛЕ того, как запись кэша с индексом на месте, чтобы ответил быстрый путь.
            let budget_hexes = self.overlay_anchor_budget_hexes();
            let front = self
                .anchored_overlay
                .as_ref()
                .map(|anchored| {
                    anchored
                        .field
                        .border(sealed, budget_hexes, occupant_lookup(&occupancy))
                })
                .unwrap_or_default()
                .into_iter()
                .map(|index| grid.hexes[index].center)
                .collect();
            let joint = Self::joint_hexes(grid);
            if let Some(anchored) = self.anchored_overlay.as_mut() {
                anchored.front = front;
                anchored.joint = joint;
            }
        }
        // Без `unwrap` по построению: ветка выше только что поставила значение, если его не было или оно устарело, — здесь всегда `Some`.
        let Some(anchored) = self.anchored_overlay.as_ref() else {
            debug_assert!(false, "anchored_overlay must be Some right after being set");
            return GridOverlayLayers::default();
        };

        // Идущая ходьба владеет слоем 0 целиком; собственный предпросмотр порта по наведению заполняет его, лишь когда нечего показывать и опция просит ([`Self::path_preview`]).
        let path: Vec<[f32; 3]> = if !walking_path.is_empty() || !self.path_preview {
            walking_path
        } else {
            let cursor_target = self
                .cursor_target_hex()
                .filter(|&hex| anchored.field.distance(hex).is_some());
            let target = cursor_target.or_else(|| {
                // Обходится, только если курсор на вопрос ещё не ответил: раньше за это платили безусловно.
                (0..grid.hexes.len())
                    .filter_map(|index| {
                        anchored
                            .field
                            .distance(index)
                            .map(|distance| (distance, index))
                    })
                    .max_by_key(|&(distance, index)| (distance, Reverse(index)))
                    .map(|(_, index)| index)
            });
            target
                .and_then(|target| anchored.field.path_to(sealed, target))
                .unwrap_or_default()
                .into_iter()
                .map(|index| grid.hexes[index].center)
                .collect()
        };

        // ≙ `sub_522910` индексы 0 и 1: единственные два слоя, которые конфиг может заглушить; `joint` (2) и `land` (3) форсируются включёнными до чтения конфига.
        // ≙ `sub_585D60` [ПСК 0x585D60]: фронт-слой (зелёная зона досягаемости) оригинал рисует ТОЛЬКО в бою — четвёртая, последняя отрисовка стоит за `v3 = sub_5C3800(); if (v3 == 0 && *(this+2028) != 0)`, то есть «в бою И слой включён». `sub_5C3800() != 0` = ВНЕ боя (`cmp byte [ecx+0x10], al; sete al`, [`Self::combat_mode`]);
        // прежний «порт рисует front всегда» расходился с оригиналом именно здесь (флаг считали непрочитанным, он прочитан). Гейт на содержимом, не в пассе: [`GridPass`] остаётся чистым растеризатором, вызывающий просто не отдаёт ему гексы — тот же шов, которым `sub_547BB0` гасит слой у оригинала.
        GridOverlayLayers {
            path: if self.marks_path { path } else { Vec::new() },
            front: if self.marks_wave_front && self.combat_mode {
                anchored.front.clone()
            } else {
                Vec::new()
            },
            joint: anchored.joint.clone(),
            land: Vec::new(),
        }
    }

    /// ЦЕНА ОД (или нехватка) маршрута, который сейчас предпросматривает слой `path` [`Self::grid_overlay_layers`] — `logic::movepoints::route_cost`, по снимку [`Self::overlay_anchor_movement`] (`mp_per_hex`/`turn_start_mp`/`overloaded`) и числу шагов ЗАКЭШИРОВАННОГО [`PassField`] до [`Self::cursor_target_hex`] (то же поле, по которому `path` спускается, не пересчитывается).
    /// `current_mp` — ЖИВОЙ баланс якоря ([`PopulationPlacement::current_mp`]), не снимок начала хода: красная НЕХВАТКА (`sub_572470`, отрицательное число) должна расти по мере трат тела, иначе недоступный уже маршрут ценился бы доступным.
    /// `None`: нет якоря оверлея, у тела якоря нет снимка движения ([`Self::overlay_anchor_movement`]), [`Self::grid_overlay_layers`] для этого якоря ещё не звался (нет [`Self::anchored_overlay`], откуда взять шаги), либо курсор над гексом, до которого поле не достаёт. Учёт ОД — [`Self::combat_mode`]: вне боя `sub_572470` показывает полную цену и нехватку не считает.
    #[must_use]
    pub fn cursor_route_cost(&self) -> Option<i32> {
        let current_mp = self.overlay_anchor_current_mp().unwrap_or(0);
        let movement = self.overlay_anchor_movement()?;
        let anchored = self.anchored_overlay.as_ref()?;
        let target = self
            .cursor_target_hex()
            .filter(|&hex| anchored.field.distance(hex).is_some())?;
        let hexes = anchored.field.distance(target)?;
        Some(movepoints::route_cost(
            hexes,
            movement.mp_per_hex,
            current_mp,
            self.combat_mode,
            movement.overloaded,
        ))
    }
}

/// Ключ кэша [`GameScene::grid_overlay`]: пересчёт [`GameScene::grid_overlay_layers`] (волна по всей сетке) нужен, лишь когда реально меняется один из входов, а не на каждый вызов render при видимом оверлее. Именованная структура с запасом на рост, а не голый `Option<usize>`.
/// Поля `limit` по-прежнему нет, хотя ОД стали живым балансом: лимит — живое число, которое один якорь НЕ определяет, но ключ по нему оказался неверным исправлением: флуд `O(grid)`, пересчёт на каждое тиканье баланса стоил 87.2 мс против 15.1 мс на `radar`.
/// Поэтому каждый производитель смены лимита сбрасывает кэш ЯВНО — [`GameScene::invalidate_move_range`] из [`GameScene::set_gait`]/[`GameScene::set_stance`] и парные строки на границах ходьбы/поворота; поле `limit` здесь вернуло бы эту цену, а не починило устаревание. Инвариант: «каждая запись баланса или цены гекса сопровождается явным сбросом» — `tests/logic_stance.rs::crouching_shrinks_the_highlighted_move_range`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) struct GridOverlayKey {
    /// [`GameScene::overlay_anchor_hex`] на момент последнего расчёта [`GameScene::grid_overlay`] — выбранное тело, если есть, иначе [`GameScene::squad_anchor_hex`].
    pub(in crate::level::scene) anchor: Option<usize>,
    /// [`GameScene::cursor_target_hex`] на тот момент — гекс, К которому идёт предпросмотр порта ([`GameScene::path_preview`]); `None`, когда курсор не над гексом (тело, ничто, `Self::tactical_cursor` выключен): предпросмотр откатывается к форме «дальнейший достижимый гекс».
    /// В ключе и при выключенном предпросмотре (по умолчанию): сравнение одного `Option<usize>` за кадр дёшево, а ключ, меняющий форму с отладочной опцией, — условное кэширование, прячущее устаревание.
    pub(in crate::level::scene) cursor: Option<usize>,
    /// Идущее тело и сколько гексов его маршрута уже пройдено — `(index, hexes_traveled)`, `None`, когда никто не идёт. Это заставляет слой 0 СЖИМАТЬСЯ на экране: оригинал перезаполняет его раз на шаг (слот 2, [ДИЗ] `0x5C032D`/`0x5C033D`), а ключ без поля посчитал бы маршрут один раз у приказа и серые гексы под телом горели бы до конца ходьбы.
    pub(in crate::level::scene) walk: Option<(usize, u32)>,
}

/// Часть работы [`GameScene::grid_overlay_layers`], зависящая ТОЛЬКО от [`GameScene::overlay_anchor_hex`] (и сетки/занятости), кэшируемая отдельно от `path`: наведение на НОВЫЙ гекс меняет лишь `path`, а без разделения каждое движение мыши пересчитывало `CrossingPoints::from_grid` (полный проход по сетке),
/// [`GameScene::occupancy_by_hex`] (выделение размером с сетку), весь флуд [`PassField::compute`] и проход [`PassField::border`] — несколько полных проходов в секунду при простом перетаскивании мыши по уровню. [`GameScene::anchored_overlay`] держит последний построенный; перестраивает его только промах кэша (сменился якорь).
/// `path` дёшев (`PassField::path_to`: `O(длина маршрута)`, спуск по УЖЕ заполненному полю) и пересчитывается на каждый вызов прямо с `self.field`.
pub(in crate::level::scene) struct AnchoredOverlay {
    /// [`GameScene::overlay_anchor_hex`], для которого построено: расхождение — сигнал инвалидации этого кэша, как [`GridOverlayKey::anchor`], но БЕЗ `cursor` (ради которого разделение и делалось: не инвалидировать эту половину).
    pub(in crate::level::scene) anchor: usize,
    /// Законченный флуд — хранится, а не только выходы `front`/`path`, чтобы [`PassField::path_to`] спускался по нему заново на каждый вызов без [`PassField::compute`].
    pub(in crate::level::scene) field: PassField,
    pub(in crate::level::scene) front: Vec<[f32; 3]>,
    /// Все гексы точек перехода уровня — только из сетки, пересчитываются вместе с `front`, а не получают свой ключ: на загруженном уровне [`CrossingPoints::from_grid`] не меняется; ключ по [`Self::anchor`] ничего не стоит (инвалидируется не чаще `front`) и избавляет от ТРЕТЬЕЙ формы кэша ради такой дешёвой величины.
    pub(in crate::level::scene) joint: Vec<[f32; 3]>,
    /// Какое тело занимает [`Self::anchor`], разрешённое ОДИН раз вместе с `front`/`joint` (переиспользуя тот же `occupancy`, что ветка промаха уже построила для `occupant_lookup`), чтобы [`GameScene::overlay_anchor_movement`] — а значит [`GameScene::cursor_route_cost`], горячий путь покадрового HUD — не платил свежим выделением [`GameScene::occupancy_by_hex`] размером с сетку на каждый вызов.
    /// Хранится ИНДЕКС, а не клон снимка `movement`: ОД — живой баланс ([`PopulationPlacement::current_mp`]), клон на момент наполнения кэша был бы тем самым устаревшим снимком; чтение через индекс — один проверяемый индекс `Vec`, с телом не расходится.
    pub(in crate::level::scene) anchor_index: Option<usize>,
}

/// Фиксированный ЗАПАСНОЙ лимит хода отладочных слоёв `front_grid`/`path_grid`, в гексах — только когда настоящего [`crate::logic::movepoints::CharacterMovement`] нет (`Self::overlay_anchor_movement`: нет `unit_inv.txt` или якорь не тело `people.txt`); при наличии снимка движения якоря берётся настоящий `MP / mp_per_hex` ([`crate::logic::movepoints::hex_budget`], [`GameScene::grid_overlay_layers`]).
/// Выбран, чтобы `front_grid` был виден на типичном уровне и не накрывал всю карту, когда настоящего числа нет — не замеренное значение.
pub(in crate::level::scene) const GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES: u32 = 6;
