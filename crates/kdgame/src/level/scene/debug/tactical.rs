//! Отладочные доступы: тактика, видимость, ходы, оверлей сетки.

use crate::level::scene::*;

impl GameScene {
    /// Выбирает [`Self::body`]`(index)` как тактический клик — тонкая обёртка над `Self::try_select` (тот же гейт, что зовёт `Self::handle_tactical_click`) для теста/съёмки без мышиных событий. `false` — индекса нет или гейт отказал.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_select(&mut self, index: usize) -> bool {
        self.try_select(index)
    }

    /// Положить гранату в АКТИВНУЮ РУКУ тела — шов `sandbox arm` харнесса (в игре то же делает перенос из рюкзака в слот Hands). Слот — первый из группы Hands ([`crate::logic::death::Group::Hands`]), как в приёмочном тесте броска. `false` — тела нет или слот занят.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_arm_grenade(&mut self, index: usize, grenade: &str) -> bool {
        let Some(body) = self.try_body_mut(index) else {
            return false;
        };
        let hands = crate::logic::death::Group::Hands
            .range(body.inventory.slot_count())
            .start;
        body.inventory
            .place(
                hands,
                crate::logic::carried::Carried::Grenade(grenade.to_owned()),
            )
            .is_some()
    }

    /// Положить заряженное оружие в АКТИВНУЮ РУКУ тела (гранатомёт с патроном нужного цвета хвоста). Слот рук перезаписывается; `false` — тела нет.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_arm_weapon(&mut self, index: usize, weapon: &str, ammo: &str) -> bool {
        let Some(body) = self.try_body_mut(index) else {
            return false;
        };
        let hands = crate::logic::death::Group::Hands
            .range(body.inventory.slot_count())
            .start;
        let placed = body
            .inventory
            .place(
                hands,
                crate::logic::carried::Carried::Weapon {
                    weapon: weapon.to_owned(),
                    ammo: Some(ammo.to_owned()),
                    rounds: Some(5),
                },
            )
            .is_some();
        body.current_mp = Some(500);
        placed
    }

    /// Положить АПТЕЧКУ в АКТИВНУЮ РУКУ тела — зеркало [`Self::debug_arm_grenade`]. Развилка курсора `10 Treatment : 7 Attack` читает `sub_516A10(info, 32)` — предмет класса 32 В РУКЕ ([`carried::holds_treatment_item`]), без шва Treatment-курсор тестом не достижим. Слот рук ПЕРЕЗАПИСЫВАЕТСЯ (как перенос из рюкзака). `false` — тела нет.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_arm_medikit(
        &mut self,
        index: usize,
        equipment: &str,
        charge: Option<i32>,
    ) -> bool {
        let Some(body) = self.try_body_mut(index) else {
            return false;
        };
        let hands = crate::logic::death::Group::Hands
            .range(body.inventory.slot_count())
            .start;
        // `place` ВОЗВРАЩАЕТ вытесненное: успех — «в слоте теперь аптечка», а не «шов что-то вернул» (пустой слот отвечал бы None и на успехе).
        body.inventory.place(
            hands,
            crate::logic::carried::Carried::Medikit {
                equipment: equipment.to_owned(),
                charge,
            },
        );
        body.inventory.slot(hands).is_some()
    }

    /// Положить АПТЕЧКУ в первый пустой слот инвентаря — «пациент с аптечкой» для второй строки подсказки курсора; читает её тот же [`carried::medikit_slot`] (обход [`crate::logic::death::Group::Everything`]), что `Self::use_medikit`. `false` — тела нет, инвентарь полон.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_give_medikit(&mut self, index: usize, equipment: &str) -> bool {
        let Some(body) = self.try_body_mut(index) else {
            return false;
        };
        // `insert` ищет первый ПУСТОЙ слот группы (и дорастает рюкзак): успех проверять `Result`, а не `place` (тот в пустой слот вернёт None).
        body.inventory
            .insert(
                crate::logic::death::Group::Everything,
                crate::logic::carried::Carried::Medikit {
                    equipment: equipment.to_owned(),
                    charge: None,
                },
            )
            .is_ok()
    }

    /// Поставить камеру над гексом (мгновенно) — шов `sandbox camera_to` харнесса; тот же `camera_move_to`, каким иконка отряда приносит камеру к телу. `false` — гекса нет в сетке.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_camera_to(&mut self, hex: usize) -> bool {
        let Some(center) = self
            .debug_grid()
            .and_then(|grid| grid.hexes.get(hex))
            .map(|cell| cell.center)
        else {
            return false;
        };
        self.center_camera_on_over(center, 0.0);
        true
    }

    /// [`Self::debug_select`] по ГЕКСУ: выбирает тело с НАИМЕНЬШИМ номером на `hex` (`Self::squad_anchor_hex`). `false` — на гексе никого или гейт отказал.
    /// ⚠️ «первое» — по номеру, а не по порядку расстановки: [`Self::bodies`] обходит реестр (адреса шага — у `Self::body_by_sys_name`, повторять нельзя: шов игра не зовёт, и цитата завела бы в реестре соответствий запись без вызывающего). После `disappear` + `spawnz` порядки расходятся; записано в
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_select_by_hex(&mut self, hex: usize) -> bool {
        let Some(number) = self
            .bodies()
            .find(|(_, placement)| placement.hex == hex)
            .map(|(number, _)| number)
        else {
            return false;
        };
        self.debug_select(number)
    }

    /// Шов камеры: фокус клавиши `Space` (`Self::center_camera_on_body` → [`Camera::focus_on`], `sub_494300`) на `World::selected` без события ввода. `false` — ничего не выбрано или у выбранного нет placement.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_focus_camera_on_selected(&mut self) -> bool {
        let Some(position) = self
            .world
            .selected
            .and_then(|index| self.try_body(index))
            .map(|placement| placement.position)
        else {
            return false;
        };
        // 0 секунд: съёмка рисует следующим же оператором, полёт в 0.2 с сфотографировал бы камеру в точке СТАРТА.
        self.center_camera_on_body_over(position, 0.0);
        self.settle_camera();
        true
    }

    /// Шов камеры: что поиск фокуса РЕАЛЬНО измерил — шестнадцать пар `(азимут°, просвет)`, оценённые `Self::focus_direction_for` для `position`; `None` — кандидат ничем не перекрыт.
    /// Поиск — единственная часть камеры, чей результат не прочесть со скриншота: кадр со стеной одинаково согласуется с «поиск выбрал закрытую сторону» и с «закрыты все стороны»; числа это разделяют.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_focus_clearances(&self, position: [f32; 3]) -> Vec<(f32, Option<f32>)> {
        let target = glam::Vec3::from_array(position);
        let base = camera_focus::base_azimuth_radians(self.rig.camera.position(), target);
        (0..camera_focus::CANDIDATE_COUNT)
            .map(|k| {
                let candidate = camera_focus::candidate_direction(base, k);
                let clearance = self.focus_clearance(target, candidate);
                (candidate.y.atan2(candidate.x).to_degrees(), clearance)
            })
            .collect()
    }

    /// Вернуть камеру в позу, с которой начинается ВХОД на уровень ([`Camera::ENGINE_START_POSE`]), чтобы измерение спрашивало, что поиск решил ПРИ ВХОДЕ, а не оттуда, куда камеру увёл фокус входа. Иначе каждая таблица просветов после `load` — другой вопрос: шестнадцать кандидатов раскладываются от `atan2(target − eye)`, а глаз уже сдвинулся.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_place_camera_at_engine_start(&mut self) {
        self.rig.camera.place_at(Camera::ENGINE_START_POSE);
        self.cursor.pick_dirty = true;
    }

    /// Шов цикла крыш клавиши `Home` (`Self::toggle_roofs`, `sub_570080`): съёмка изнутри здания иначе смотрит сквозь крышу, автоскрытие крыш оригинала порт сознательно не воспроизвёл.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_toggle_roofs(&mut self) {
        self.toggle_roofs();
    }

    /// Шов камеры: `wheel_units` щелчков зума колеса ([`Camera::zoom_from_wheel`], `sub_4C63D0`), положительные — приближение.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_zoom_camera(&mut self, wheel_units: f32) {
        self.rig.camera.zoom_from_wheel(wheel_units);
        self.cursor.pick_dirty = true;
    }

    /// Шов камеры: кнопка `eyes` (`Self::toggle_person_camera`) — тот же путь, что виджет HUD; чтобы отчёт не утверждал про кнопку, толкнув только камеру.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_toggle_person_camera(&mut self) {
        self.toggle_person_camera();
    }

    /// Какое тело везёт камеру — `*(*(cam+76) - 4) == 2` порта.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_person_camera_body(&self) -> Option<usize> {
        self.rig.camera.attached_body()
    }

    /// Разобранный `.grid` уровня (`Self::grid`), только чтение — для корпусного теста с СЫРЫМ содержимым файла (центры гексов, блоки свойств, `hexes.len()`). `None` без сетки или при провале разбора.
    /// ⚠️ Не та таблица, по которой сцена маршрутизирует: проходимость — [`Self::debug_sealed_grid`]; `SealedGrid::seal(debug_grid().clone())` молча теряет послезагрузочный проход и отвечает на ДРУГОЙ вопрос (числа h_house — в доке того метода).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_grid(&self) -> Option<&Grid> {
        self.world.grid.as_ref()
    }

    /// Реестр разрушаемых объектов для `dump objects` харнесса: `(имя, материал, прочность, гекс размещения, разрушен?)` — калибровка сценариев взрыва без угадывания по данным карты.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_destructibles(&self) -> Vec<(String, String, i32, usize, bool)> {
        self.objects
            .level
            .iter()
            .filter(|object| object.is_destructible())
            .map(|object| {
                let (gx, gy) =
                    crate::logic::hex::world_to_hex_coords(object.world.0[12], object.world.0[13]);
                let hex = self
                    .world
                    .grid
                    .as_ref()
                    .and_then(|grid| {
                        grid.index(usize::try_from(gx).ok()?, usize::try_from(gy).ok()?)
                    })
                    .unwrap_or(usize::MAX);
                (
                    object.name.clone(),
                    format!("{:?}", object.crush_type),
                    object.hitpoints.unwrap_or(0),
                    hex,
                    self.objects.level.is_destroyed(&object.name),
                )
            })
            .collect()
    }

    /// Та самая таблица, по которой идёт поиск пути сцены (`Self::sealed_grid`), только чтение — на ней корпусный тест строит [`crate::logic::path::PassField`], чтобы совпасть с `Self::start_move_to_cursor`.
    /// `SealedGrid::seal(scene.debug_grid().clone())` — НЕ та же сетка: путь загрузки — разбор → [`SealedGrid::seal`] → [`crate::logic::doors::Doors::seal_all`] (хвост `sub_436100`), и только третий шаг закрывает двери уровня.
    /// На `h_house` тело на гексе `2567` достаёт **2168** гексов без третьего шага и **46** с ним: единственный гекс проёма `door05` — 2084 из разницы (тело в комнате с единственным выходом через эту дверь). Тест с целью из пере-запечатанной сетки целится сквозь закрытую дверь, и сцена правильно отказывает.
    /// `None` ровно когда [`Self::debug_grid`].
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_sealed_grid(&self) -> Option<&SealedGrid> {
        self.world.sealed_grid.as_ref()
    }

    /// Шов: курсор пойман ЛУЧОМ в именованный объект (`Pick::Named`, kind 4) — для двери это попадание в створку. `false` — размещения с таким именем нет.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_cursor_named(&mut self, name: &str) -> bool {
        let Some(index) = self
            .objects
            .level
            .iter()
            .position(|object| object.name.eq_ignore_ascii_case(name))
        else {
            return false;
        };
        let point = self.objects.level.get(index).map_or([0.0; 3], |object| {
            [object.world.0[12], object.world.0[13], object.world.0[14]]
        });
        self.cursor.pick_dirty = false;
        self.cursor.pick = Some(Pick::Named {
            id: index as u32,
            point,
            distance: 0.0,
        });
        true
    }

    /// Закрепляет `CursorState::pick` на гексе, минуя экранную проекцию `Self::update_cursor_pick` — для детерминированного оверлея `path`/`front` без окна, позиции курсора и размера кадра. `None` снимает закрепление (как «навели на ничто»).
    /// Заодно сбрасывает `CursorState::pick_dirty` (на свежей сцене `true`): иначе первый потребитель `Self::refresh_cursor_pick_if_dirty` (`Self::handle_tactical_click`, `Self::use_object_at_cursor`) выбросил бы закреплённое и вывел `None` из сцены без позиции курсора и размера кадра — шов молча ничего не делал бы для тех, кому нужнее всего.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_cursor_hex(&mut self, hex: Option<usize>) {
        self.cursor.pick_dirty = false;
        self.cursor.pick = hex.and_then(|hex| {
            let grid = self.world.grid.as_ref()?;
            let point = grid.hexes.get(hex)?.center;
            Some(Pick::Hex {
                hex,
                point,
                distance: 0.0,
            })
        });
    }

    /// Закрепляет `CursorState::pick` на ТЕЛЕ — зеркало [`Self::debug_set_cursor_hex`] для `Pick::Body`: проверка ЦЕПОЧКИ курсора (какой менеджер, какая картинка) над известным телом без окна и камеры. `None` снимает. Тот же контракт со сбросом `CursorState::pick_dirty`; потребляет та же кадровая цепочка `Self::refresh_cursor_manager`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_cursor_body(&mut self, index: Option<usize>) {
        self.cursor.pick_dirty = false;
        self.cursor.pick = index.and_then(|index| {
            let placement = self.try_body(index)?;
            Some(Pick::Body {
                id: index as u32,
                point: placement.position,
                distance: 0.0,
            })
        });
    }

    /// Шов: прогнать кадровую цепочку курсора по ТЕКУЩЕМУ пику и ответить, какой менеджер она выбрала и какую картинку он рисует. Цепочка, а не её копия: зовётся `Self::refresh_cursor_manager` с отображением на кадровый цикл курсора оригинала; пересобранное тестом решение ничего не доказало бы про игру.
    /// Парный с [`Self::debug_set_cursor_hex`]: закрепить гекс — спросить, чем станет курсор. ⚠️ Адресов `sub_` у шва нет нарочно: отображение принадлежит `Self::refresh_cursor_manager`, повтор завёл бы второй элемент реестра соответствий для одной функции оригинала, чей единственный вызывающий — тест.
    /// `width`/`height` — размер кадра для гейта «указатель над HUD»; тест без окна передаёт воображаемый.
    pub fn debug_cursor_over_pick(
        &mut self,
        width: i32,
        height: i32,
    ) -> (CursorManager, Option<crate::logic::cursors::CursorKind>) {
        let manager = self.refresh_cursor_manager(width, height);
        (manager, manager.accepted_kind())
    }

    /// Шов: все четыре строки подсказки курсора — тот же `Self::cursor_hint_lines`, что кадр кладёт в `Self::interface_overlay` через `Self::cursor_hint_quads`. Пара к [`Self::debug_cursor_over_pick`]: наведение — [`Self::debug_set_cursor_body`], проверка — этим.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_cursor_hint_lines(
        &mut self,
    ) -> [Option<(String, u32)>; crate::logic::cursors::HINT_LINES] {
        self.cursor_hint_lines()
    }

    /// Шов: какой вид курсора рисует этот кадр — тот же `Self::cursor_kind`, что кладёт картинку в кадр (`Self::cursor_quad`), после кадровой цепочки `Self::refresh_cursor_manager` при кадре `width × height`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_drawn_cursor_kind(
        &mut self,
        width: i32,
        height: i32,
    ) -> crate::logic::cursors::CursorKind {
        self.refresh_cursor_manager(width, height);
        self.cursor_kind()
    }

    /// Шов: шрифт подсказки курсора (`Cursors.txt`, правило движка — `cursors::FontRow`). Пустой — строки подсказки не рисуются вовсе.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_cursor_font(&self) -> &str {
        self.cursor.table.font()
    }

    /// Шов: открыть именованный объект ТЕМ ЖЕ путём, что `open(X)` скрипта — `ScriptWorld::door` → [`crate::logic::doors::Doors::toggle`], которым кончается и клик. Отвечает, открыт ли объект. Шов, а не `Doors::toggle` на клоне сетки: тест, правящий свою копию, ничего не доказал бы про дверь, у которой СЦЕНА рисует курсор.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_open_object(&mut self, name: &str) -> bool {
        crate::logic::pol::world::ScriptWorld::door(self, name, true);
        self.objects
            .doors
            .get(&name.to_ascii_lowercase())
            .is_some_and(|door| door.open)
    }

    /// Шов: состояние двери — `(открыта, едет)`. «Едет» — предикат занятости `UseActivity::Update` оригинала (занят, пока дедлайн строго больше игрового времени; в момент дедлайна уже `false`; адрес и разбор — `recon-door-animation`, §3). Сам `UseActivity` не воспроизведён — шов занимает только предикат.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_door_state(&self, name: &str) -> Option<(bool, bool)> {
        let open = self
            .objects
            .doors
            .get(&name.to_ascii_lowercase())
            .map(|door| door.open)?;
        Some((
            open,
            self.objects.doors.moving(name, self.world.clock_seconds),
        ))
    }

    /// Шов: ВИДИМАЯ половина двери — `(фаза, [x, y, z])`: `фаза` — чем движется дорожка ([`crate::logic::doors::Doors::phase`]), тройка — интерполированная трансляция СТВОРКИ на `фаза × длительность` ([`crate::data::level::keyanim::KeyTracks::sample_translation`]).
    /// Ключи абсолютны: матрица записи перезаписывается выборкой при сборке, поэтому тройка — мировая позиция детали, до toggle равна позиции размещения. ⚠️ Адресов `sub_` нет нарочно: адресация принадлежит [`crate::data::level::keyanim`] и аудиту (тот же образец, что у [`Self::debug_cursor_over_pick`]).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_door_part(&self, name: &str) -> Option<(f32, [f32; 3])> {
        let key = name.to_ascii_lowercase();
        let phase = self.objects.doors.phase(&key, self.world.clock_seconds)?;
        let part = self
            .objects
            .anim_parts
            .iter()
            .find(|part| part.name == key)?;
        let time = phase * part.tracks.duration();
        Some((phase, part.tracks.sample_translation(time)))
    }

    /// Шов: состояние ЛИФТА — `(верхнее положение, едет)`; положение — байт `ElevatorProperty::Toggle` (`open`), «едет» — предикат окна движения.
    #[doc(hidden)]
    #[must_use]
    #[cfg(test)]
    pub fn debug_lift_state(&self, name: &str) -> Option<(bool, bool)> {
        let lift = self.objects.lifts.get(&name.to_ascii_lowercase())?;
        Some((lift.open, self.world.clock_seconds < lift.moving_until))
    }

    /// Шов: клетки платформы лифта ([`doors::LiftGroup::platform`]).
    #[doc(hidden)]
    #[must_use]
    #[cfg(test)]
    pub fn debug_lift_platform_cells(&self, name: &str) -> Vec<(usize, usize)> {
        self.objects
            .lift_cells
            .group(name)
            .map(|group| group.platform.clone())
            .unwrap_or_default()
    }

    /// Шов: шесть хранимых стоимостей рёбер клетки ЗАПЕЧАТАННОЙ сетки — то, что переписывает [`doors::write_lift_edges`].
    #[doc(hidden)]
    #[must_use]
    #[cfg(test)]
    pub fn debug_sealed_edge_costs(&self, x: usize, y: usize) -> Option<[i32; 6]> {
        let sealed = self.world.sealed_grid.as_ref()?;
        let index = sealed.index(x, y)?;
        Some(sealed.hexes[index].costs)
    }

    /// Шов: гекс размещения лифта — откуда подход берёт соседей ([`Self::object_use_goal`]).
    #[doc(hidden)]
    #[must_use]
    #[cfg(test)]
    pub fn debug_lift_placement_hex(&self, name: &str) -> Option<usize> {
        self.object_hex(name)
    }

    /// Шов: соседи клетки запечатанной сетки (до шести, `None` пропущены) — для посадки актёра на клетку подхода.
    #[doc(hidden)]
    #[must_use]
    #[cfg(test)]
    pub fn debug_sealed_neighbours(&self, hex: usize) -> Vec<usize> {
        let Some(sealed) = self.world.sealed_grid.as_ref() else {
            return Vec::new();
        };
        let Some((x, y)) = sealed.coords(hex) else {
            return Vec::new();
        };
        (0..6)
            .filter_map(|dir| crate::logic::hex::neighbour(x, y, dir))
            .filter_map(|(nx, ny)| sealed.index(nx, ny))
            .collect()
    }

    /// Шов: клетки полосы корпуса — [`Self::hull_strip_hexes`].
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_hull_strip(&self, walker: usize, from: usize, dir: usize) -> Vec<usize> {
        self.hull_strip_hexes(walker, from, dir)
    }

    /// Сколько ШАГОВ считает [`Self::cursor_route_cost`] — `distance` того же поля до той же клетки под курсором. ⚠️ Отладочный шов ПОРТА: брать число из длины слоя `path` — ошибка: слой 0 принадлежит ИДУЩЕМУ телу, а не курсору ([`Self::grid_overlay_layers`], секция `path`),
    /// и сразу после ходьбы там пройденный маршрут, а не маршрут до курсора — на этом стояла красная проверка `the_move_range_and_the_cursor_price_both_read_the_live_balance`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_cursor_route_hexes(&self) -> Option<u32> {
        let anchored = self.overlay.anchored.as_ref()?;
        let target = self
            .cursor_target_hex()
            .filter(|&hex| anchored.field.distance(hex).is_some())?;
        anchored.field.distance(target)
    }

    /// Шов: временные прибавки leveluper'а как есть — до и после применения; массив всегда из восьми int'ов (`None`-состояний у оригинала нет).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_levelup_temps(&self) -> [i32; crate::logic::levelup::TRAIT_COUNT] {
        self.inventory.leveluper_temps
    }

    /// Шов: настоящее начисление опыта телу — `Experience::give` (`sub_514190`) с порогами сцены и `levelup_rise` тела, как зовёт `Self::grant_experience` из раздачи за убийство; подъём уровня платит очки — вход leveluper'а.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_give_experience(&mut self, number: usize, delta: i32) {
        let thresholds = self.level.level_thresholds.clone();
        let Some(placement) = self.try_body_mut(number) else {
            panic!("тела {number} нет на карте");
        };
        let rise = placement.levelup_rise;
        let Some(experience) = placement.experience.as_mut() else {
            panic!("у тела {number} нет опыта (не человек)");
        };
        let raised = experience.give(&thresholds, delta, rise);
        self.play_levelup_if_raised(number, raised);
    }

    /// Шов: открытая очередь реакции — `(ходок, очередь в порядке множества)`; `None` — реакции нет. Пустой очереди в живом поле не бывает (снимается в тот же кадр), поэтому пара и есть «реакция не доиграла».
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_walk_reaction(&self) -> Option<(usize, Vec<usize>)> {
        self.movement
            .reaction
            .as_ref()
            .map(|rx| (rx.walker, rx.queue.iter().copied().collect()))
    }

    /// Шов: что запись тела `index` считает играющим движением — пара к [`Self::debug_drawn_stance_pools`] со стороны ЛОГИКИ.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_body_playing(&self, index: usize) -> Option<PlayingAction> {
        self.world.entities.payload(index)?.playing
    }

    /// Шов: запускает ходьбу от `World::selected` к `Self::cursor_target_hex`, как настоящий клик `CursorManager::Move` (`Self::start_move_to_cursor`, публичный шов): реальный путь, не его копия.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_start_move(&mut self) {
        self.start_move_to_cursor();
    }

    /// Шов: маршрут идущего СЕЙЧАС тела — [`Self::moving_route_hexes`]; тест, ставящий тело «на пути ходока», читает построенный сценой маршрут (с настоящей занятостью), а не предсказывает его.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_active_route(&self) -> Vec<usize> {
        self.moving_route_hexes()
    }

    /// Шов: кадр значков врагов/техники, как рисует рендерер ([`Self::icon_frame`]) без гейтов экрана/занавеса/конца игры пути рендера; маркер замеченного врага — вражеская колонка этого кадра.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_icon_frame(
        &self,
        width: i32,
        height: i32,
    ) -> crate::level::enemy_icons::IconFrame {
        self.icon_frame(width, height)
    }

    /// Шов: один проход кадрового наблюдателя списка значков и памяти «уже видели» (`Self::observe_squad_sight`) без полного [`GpuScene::tick`] (ему нужен wgpu-контекст [`SceneCtx`]); тесту нужно вычитание/возврат списка-состояния между мутациями мира.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_observe_squad_sight(&mut self) {
        self.observe_squad_sight();
    }

    /// Шов: прячет ли туман тело (`Self::fog_hides_body`) — значок врага у оригинала горит только у нарисованного тела.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_fog_hides_body(&self, index: usize) -> bool {
        self.fog_hides_body(index)
    }

    /// Шов: створка двери сменилась ([`Sighting::cells_stale`]) — как после настоящего вскрытия, без самой двери.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_mark_door_changed(&mut self) {
        self.sighting.cells_stale = true;
    }

    /// Шов: пометить тело «отряд уже видел» (память тумана [`Sighting::ever_seen`]) БЕЗ прохода зрения — для тестов механики, ортогональной туману (маски курсора, посадка, подписи), на врагах вне зоны видимости отряда. Живая игра пишет эту память только событием зрения ([`Self::observe_squad_sight`]); никакой другой гейт шов не обходит.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_mark_ever_seen(&mut self, number: usize) {
        self.sighting.ever_seen.insert(number);
        self.sighting.drawn_marks.insert(number);
    }

    /// Шов: продвигает `Self::active_movement` на `dt` секунд без полного [`GpuScene::tick`] (камера/часы анимации) — `Self::advance_active_movement`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_advance_movement(&mut self, dt: Duration) {
        self.advance_active_movement(dt.as_secs_f32());
    }

    /// Шов: один кадр СКРИПТОВОЙ очереди без полного [`GpuScene::tick`] — `Self::pump_campaign`, парный к [`Self::debug_advance_movement`]. Нужен гейту очереди актов: тест, двигающий тело одним `debug_advance_movement`, живёт с вечно непустой очередью, и торговля у него не откроется (в живой игре очередь пустеет за несколько кадров).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_pump_campaign(&mut self, dt: Duration) {
        self.pump_campaign(dt.as_secs_f32());
        self.settle_unowned_line();
    }

    /// Шов: закрыть окно реплики — тот же `Self::close_say_window`, что зовут кнопка `back` и четыре клавиши. Настоящий путь сторожит `tests/logic_pol_say.rs`; шов — для тестов ДРУГИХ подсистем, которым реплика мешает доиграть сцену.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_dismiss_line(&mut self) -> bool {
        self.close_say_window()
    }

    /// Шов теста/захвата для `Self::reload_body`: сегодня до него доходит родная клавиша оригинала `E` (менеджер ввода читает DIK 0x12); шов остался для тестов, которые гоняют действие без клавиатуры.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_reload_body(&mut self, index: usize) -> Option<crate::logic::carried::Reload> {
        self.reload_body(index)
    }

    /// Шов теста/захвата для [`Self::unload_selected_weapon`]: харнесс и юнит-тесты гоняют действие кнопки без попадания по живому виджету (настоящий путь через виджет — `click ui unload` сценария харнесса).
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_unload_weapon(&mut self, index: usize) -> Option<WeaponUnload> {
        let had_selection = self.world.selected;
        self.world.selected = Some(index);
        let out = self.unload_selected_weapon();
        self.world.selected = had_selection;
        out
    }

    /// M8 блок 3 test/capture seam: `KeyZ` на выбранном бойце (`Self::pick_up_from_ground`).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_pick_up_from_ground(&mut self, index: usize) -> PickUp {
        self.pick_up_from_ground(index)
    }

    /// Шов теста/захвата: `KeyH` на выбранном теле (`Self::use_medikit`).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_use_medikit(
        &mut self,
        index: usize,
    ) -> Option<crate::logic::treatment::Treatment> {
        self.use_medikit(index)
    }

    /// Шов теста/захвата: что [`Self::set_stance`] поставил в очередь рендеру и [`Self::render`] ещё не передал [`GpuLevel::set_character_stance_pools_override`] — `(номер сущности, пять пулов клипов этой стойки)`. Нужен, чтобы headless-тест без GPU проверил: присевшему телу выданы СОБСТВЕННЫЕ пулы его блока `Sit` (замером корневого движения пула `walk` против [`PopulationPlacement::crouch_walk_speed`](crate::logic::placement::PopulationPlacement::crouch_walk_speed)).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_pending_stance_pools(&self) -> &[(usize, StancePools)] {
        &self.outbox.stance_pools
    }

    /// Шов headless-прогона: остаток патронов машины ([`Self::machine_ammo_of`]) — полигон мерит ОДИН выстрел, а не запас: без пополнения перед каждым выстрелом конечный `shots` (`repair_bot` — 10) кончался бы посреди матрицы. У тела без счёта (человек, безоружная машина) ничего не делает.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_tech_ammo(&mut self, index: usize, ammo: i32) {
        if self.machine_ammo_of(index).is_some() {
            self.inflight.machine_ammo.insert(index, ammo);
        }
    }

    /// Шов теста: остаток патронов машины ([`Self::machine_ammo_of`]); `None` — тело без счёта.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_machine_ammo(&self, index: usize) -> Option<i32> {
        self.machine_ammo_of(index)
    }

    /// Шов теста/захвата: перезаписать живой баланс очков движения тела `index` ([`PopulationPlacement::current_mp`](crate::logic::placement::PopulationPlacement::current_mp)) — единственное состояние, нужное, чтобы детерминированно дойти до ветки отказа `sub_527F40`, не гоняя тело через полкарты. Для тела, у которого порт МП не ведёт (`current_mp == None`, техника/торговец), ничего не делает: баланс там появиться не должен.
    pub fn debug_set_current_mp(&mut self, index: usize, mp: i32) {
        if let Some(placement) = self.try_body_mut(index) {
            if placement.current_mp.is_some() {
                placement.current_mp = Some(mp);
            }
        }
    }

    /// Шов headless-прогона: мудрость тела (`people.txt::wisdom`, базовая половина
    /// эффективной мудрости) — «sandbox wisdom <имя> <n>». Нужен приёмочному сценарию взлома:
    /// порог роботов `intelligence = 0`, а шанс при преимуществе свыше ста зажимается в 1.0
    /// (разбор формулы — в доке [`crate::logic::hack`]), так что `wisdom = 500` гарантирует
    /// успех броска при закреплённом зерне, не завися от порядка расхода RNG.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_wisdom(&mut self, index: usize, wisdom: i32) -> bool {
        match self.try_body_mut(index) {
            Some(placement) => {
                placement.wisdom = wisdom;
                true
            }
            None => false,
        }
    }

    /// Бюджет хода В ГЕКСАХ у того, на ком якорится оверлей, — ширина подсвеченной зоны (публичный шов `Self::overlay_anchor_budget_hexes`); тест видит, как она расширяется при беге, а не выводит это по числу вершин границы.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_move_budget_hexes(&self) -> u32 {
        self.overlay_anchor_budget_hexes()
    }

    /// Шов теста/захвата: цена гекса, с которой ПОСТРОЕНА идущая сейчас ходьба ([`crate::logic::movement::MovingBody::mp_per_hex`], снимок `sub_5AD870` в `UpdateMPDrv+12`), или `None`, если никто не идёт. Тест отличает снимок от живого [`crate::logic::movepoints::CharacterMovement::mp_per_hex`], который [`Self::set_gait`] может сменить посреди маршрута; без шва «цена — снимок» проверялось бы как `4 == 4` по полю, которое некому было записать.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_active_route_price(&self) -> Option<i32> {
        self.movement
            .active
            .first()
            .map(|active| active.body.mp_per_hex())
    }

    /// Тестовый шов: ещё раз прогнать пересчёт боевых стоек (`Self::recompute_alert_stances`).
    /// Оригинал считает один раз, на загрузке, второго вызывающего нет и выдумывать нельзя; шов
    /// нужен проверке направления (разворот тела).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_recompute_alert_stances(&mut self) {
        self.recompute_alert_stances();
    }

    /// Тестовый шов: отладочная одержимость (`-possess-any`, клавиша `P`) — чтобы проверка
    /// могла выделить тело не из отряда и убедиться, что маска стороны его всё равно не выдаёт.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_possess_any(&mut self, on: bool) {
        self.debug.possess_any = on;
    }

    /// Тестовый шов: кто занимает эту клетку сетки (`Self::occupancy_by_hex`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_occupant_of_hex(&self, hex: usize) -> Option<usize> {
        self.occupancy_by_hex()
            .get(hex)
            .copied()
            .flatten()
            .map(|number| number as usize)
    }

    /// Тестовый шов: собранный уровень рендера — для съёмки, которой нужно спросить позу
    /// костей ([`crate::level::gpu::GpuLevel::character_bone_world`]).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_gpu(&self) -> Option<&crate::level::gpu::GpuLevel> {
        self.world.gpu.as_ref()
    }

    /// Тестовый шов: ПОСТАВИТЬ подрежим руками — для снимка «как было бы без пересчёта» (игра так не делает: считает `Self::recompute_alert_stances`); нужен съёмке кадра, где одно тело показано в обеих стойках.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_alert(&mut self, index: usize, alert: bool) {
        self.set_alert(index, alert);
    }

    /// Тестовый шов: подрежим тела ([`PopulationPlacement::alert`](crate::logic::placement::PopulationPlacement::alert), `GraphHuman+52`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_alert(&self, index: usize) -> Option<bool> {
        self.try_body(index).map(|placement| placement.alert)
    }

    /// Тестовый шов: кого тело видит СЕЙЧАС (`Self::visible_bodies`). Пересчёт стойки спрашивает «кого вижу я», и отличить это от «кто видит меня» можно, собрав обе стороны отношения снаружи. Адреса оригинала не цитируются: стоят у `Self::recompute_alert_stances`, повтор завёл бы запись реестра соответствий без вызывающих.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_visible_bodies(&self, index: usize) -> Vec<usize> {
        self.visible_bodies(index).unwrap_or_default()
    }

    /// Тестовый шов: враждебен ли `subject` к `other` (`Self::hostile_between` — там адреса и разбор).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_hostile_between(&self, subject: usize, other: usize) -> bool {
        self.hostile_between(subject, other)
    }

    /// Шов: ЗАКРЕПЛЯЕТ `CombatMode::current` (вход задаётся явно, как у [`Self::set_clock_seconds`]). Закрепление держится: `Self::refresh_combat_mode` уважает его вместо вопроса к популяции — можно гнать целый цикл хода в выбранном режиме. `None` отдаёт решение обратно.
    pub fn debug_pin_combat_mode(&mut self, in_combat: Option<bool>) {
        self.world.combat.pin = in_combat;
        self.refresh_combat_mode();
    }

    /// Шов: старт хода игрока для плеера музыки — то же событие `{2, 4, 0}` (`sub_5102B0`), что в бою шлёт драйвер кольца: взводит пересчёт и открывает окно хода, вне которого `sub_50E110` не считает (`0x50E141`). Карта без отряда (`sewer`) хода игрока не заводит, проверке канала «сцена → плеер» окно нужно открыть самой.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_start_player_turn_for_music(&mut self) {
        self.audio.music.on_player_turn_start();
    }

    /// Решение плеера музыки СЕЙЧАС + то, чем его кормит сцена («мерь решение, а не ухо»). `None` — музыки нет (выключатель, пустая таблица или карта без набора тем); без звукового устройства шов работает так же (директор решает, запрос до muffle не доходит).
    /// * `file`/`index` — путь и ступень (1..3) текущей темы (≙ `ThemesManager+12/+24`); * `combat_mode` — боевой режим (`sub_5C3800`/`sub_5C38F0`); * `danger_sum` — суммарная опасность видимых отряду врагов (вход `sub_50E110`) с учётом пина `-seedanger N` (`Self::pin_seen_danger`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_theme(&self) -> Option<DebugTheme> {
        let (index, file) = self.audio.music.debug_theme()?;
        Some(DebugTheme {
            index,
            file: file.to_owned(),
            combat_mode: self.world.combat.current,
            danger_sum: self.effective_seen_danger(),
        })
    }

    /// Шов: пишет `CombatMode::current` СЫРЬЁМ — без побочных эффектов `Self::refresh_combat_mode` и без `CombatMode::pin`. Разница громкого и тихого писателей ([`Self::resync_combat_mode_silently`]) видна, только когда флаг реально МЕНЯЕТСЯ,
    /// а любой другой публичный путь к флагу либо закрепляет override (гасит изменение), либо сам громкий писатель (`tests/oracle_combat_mode.rs`).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_force_combat_flag(&mut self, in_combat: bool) {
        self.world.combat.current = in_combat;
    }

    /// Шов: выбрать, ходы КАКИХ категорий СМОТРЯТ на этом уровне (`TurnState::hidden_movement_checkboxes`). Действует со следующей смены хода, как конфигуратор оригинала (висит на событии начала хода).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_hidden_movement(&mut self, checkboxes: u32) {
        self.turn.hidden_movement_checkboxes = checkboxes;
    }

    /// Шов: поставить МАСКУ КАМЕРЫ (`this+4` камермена) немедленно. Настоящий писатель маски — конфигуратор скрытых перемещений — работает только на смене хода (компьютер: слово чекбоксов, база 255; игрок: 0); проверке слота 7 нужна маска чужого хода БЕЗ прокрутки хода,
    /// иначе первым выстрелом оказался бы чей-то из обхода ИИ. Адресов нет нарочно: стоят у конфигуратора и `Self::pump_turn_ring`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_camera_mask(&mut self, mask: hidden_movement::CameraMask) {
        self.turn.camera_mask = mask;
    }

    /// Шов: завести настоящий поворот через `Self::queue_rotation` тем же путём, что ИИ перед выстрелом, — без подбора цели и хода стороны. Как [`Self::debug_fire_between`]: нужна ДЛИННАЯ деятельность на настоящих кадрах, а «сдать ход и ждать, пока сторона ИИ захочет повернуть именно это тело» — к делу не относится и от карты к карте разное.
    /// ⚠️ Адресов нет нарочно: стоят у `Self::queue_rotation`, повтор завёл бы запись реестра соответствий без вызывающих.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_turn_body(&mut self, body: usize, target_facing: f32) -> bool {
        self.queue_rotation(body, target_facing, activity::MASK_ROTATE_AIM)
    }

    /// Шов: КОГО крутит поворот, идущий сейчас.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_turning_body(&self) -> Option<usize> {
        self.turn
            .active_rotation
            .as_ref()
            .map(|rotation| rotation.index)
    }

    /// Шов: кто к кому идёт — оба номера `PendingApproaches::use_`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_pending_use(&self) -> Option<(usize, usize)> {
        self.approaches
            .use_
            .map(|pending| (pending.actor, pending.target))
    }

    /// Шов: поднять занавес для `side` через НАСТОЯЩИЙ `FormMgr::enter_hm` (`sub_550550`) — тот же вызов, что `Self::pump_turn_ring` делает при начале хода компьютера. `2` — враг, `8` — гражданские.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_enter_hidden_movement(&mut self, side: i32) {
        self.ui.forms.enter_hm(side, &mut self.ui.screens);
    }

    /// Шов: `FormMgr::set_progress` (`sub_5511D0`) с долей по выбору вызывающего, а не той, на которой стоит дерево поведения.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_set_hidden_movement_progress(&mut self, fraction: f32) {
        self.ui.forms.set_progress(fraction);
    }

    /// Шов ≙ консольная команда `hm 0` (`sub_46A8C0`, `byte_70D3CA`): оставить мир видимым под полосой. Консоли для собственного вызывающего оригинала у порта нет.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_set_hidden_movement_bar_only(&mut self, bar_only: bool) {
        self.ui.forms.set_bar_only(bar_only);
    }

    /// Шов: ЛКМ в абсолютной точке устройства, предложенный интерфейсу как [`GpuScene::on_event`]. Возвращает, поглощён ли — сам ответ `over_ui`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_interface_click(&mut self, x: i32, y: i32, width: i32, height: i32) -> bool {
        // Шов подаёт ОДИНАРНЫЙ клик: пары считает [`InputState::double_click`] на живом вводе.
        self.screen_click(x, y, width, height, false)
    }

    /// Шов: ДВОЙНОЙ клик по абсолютной точке — тот же `screen_click` с флагом пары, который на живом вводе ставит `InputState::double_click` (`0x70DA78`); для проверки «двойной клик по строке `VehicleMonitor` ведёт камеру».
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_interface_double_click(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> bool {
        self.screen_click(x, y, width, height, true)
    }

    /// Шов: использовать объект под курсором так же, как клавиша `U`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_use_at_cursor(&mut self) -> bool {
        self.use_object_at_cursor()
    }

    /// Шов: ЛКМ по тактическому миру — тот же `Self::handle_tactical_click`, что зовёт настоящий `UiEvent::MouseButton`. Нужен, потому что закрепление курсора ([`Self::debug_set_cursor_hex`]) позиции мыши не создаёт, а настоящий ввод требует окна.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_tactical_click(&mut self) {
        self.handle_tactical_click();
    }

    /// Шов: где ХОДОК сейчас — `(номер тела, позиция сплайна, разворот)`: живая позиция узла показа (`active.body.position()`), а не протухшее поле placement; без неё проверка «труп на месте фактической смерти» не назвала бы точку. `None` — никто не идёт.
    #[doc(hidden)]
    #[cfg(test)]
    pub fn debug_active_walk_position(&self) -> Option<(usize, [f32; 3], f32)> {
        let active = self.movement.active.first()?;
        Some((
            active.index,
            active.body.position().to_array(),
            active.body.facing().to_degrees(),
        ))
    }

    /// Порт-онли шов чтения: что на курсоре drag&drop — имя и счётчик предмета в формате шва земли ([`Self::debug_ground_descriptions`]): разрядка обязана оставить вынутый магазин «под курсором».
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_held_description(&self) -> Option<String> {
        let held = self.inventory.held.as_ref()?;
        Some(match &held.item {
            carried::Carried::Ammo { ammo, count } => match count {
                Some(count) => format!("{ammo} x{count}"),
                None => ammo.clone(),
            },
            other => other.sys_name().unwrap_or("info").to_owned(),
        })
    }

    /// Порт-онли шов чтения: раскладка инвентаря ВЫБРАННОГО тела — та же [`Self::inventory_layout`], что строит каждый кадр; внешним parity-тестам писателя имплантов (`sub_516F50`) — кликом вести предмет из `S_BACKPACK` в `S_IMPLANT` НАСТОЯЩИМ путём [`Self::click_inventory_slot`].
    /// В отличие от приватного чтения сам подгружает `InventorySlots.txt` ([`Self::ensure_inventory_slot_table`] — на живом пути зовёт открытие экрана).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_inventory_layout(&mut self) -> Option<crate::logic::slot_view::SlotLayout> {
        self.ensure_inventory_slot_table();
        self.inventory_layout()
    }

    /// Порт-онли шов ввода: клик по сетке инвентаря — тот же [`Self::click_inventory_slot`], на который [`Self::screen_click`] уводит клик, промахнувшийся по виджетам `InventoryScreen` (`None if name == "InventoryScreen"`). Установка имплантов в parity-тестах идёт настоящей операцией игры, а не подменой состояния.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_click_inventory_slot(&mut self, x: i32, y: i32) {
        self.click_inventory_slot(x, y);
    }

    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_give_set(&mut self, item: &str) -> bool {
        // Шов, не скриптовый `give`: адресат — выбранный боец, иначе `player`/первый боец (как чит).
        let to = self
            .selected()
            .filter(|index| self.experience_recipients().contains(index))
            .or_else(|| self.cheat_target())
            .and_then(|index| Some(self.try_body(index)?.sys_name.clone()));
        self.debug_give_set_to(item, to.as_deref())
    }

    /// Порт-онли шов выдачи: то же, но адресат — тело с этим `sys_name` (на картах без отряда носителем в приёмке бывает местный житель).
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_give_set_to(&mut self, item: &str, to: Option<&str>) -> bool {
        let Some(checks) = crate::logic::bring::resolve_set_checks(&self.level.item_sets, item)
        else {
            eprintln!(
                "kdrport level {}: debug_give_set({item}) -- имени нет в item_sets.txt",
                self.level.name
            );
            return false;
        };
        let target = to.and_then(|name| self.body_by_sys_name(name));
        let mut given_any = false;
        // sandbox-дверь `give_set` ведёт к ТОМУ ЖЕ реестру знаний, что скриптовый `give` ([`Self::give`]): «одна дверь, два входа». info-записи набора (`database_*`) инвентарных вещей не создают, но пишут в архивы; дубль гасит архив, счётчик двигается на настоящем добавлении.
        if let Some(set) = self.level.item_sets.get(item) {
            for spec in &set.script.items {
                if let crate::logic::things::ThingSpec::Info { category, key } = spec {
                    let (side, mask) = crate::logic::handbook::info_slot(*category);
                    if self.database.handbook.add_info(side, key, mask) {
                        self.database.stamp += 1;
                        given_any = true;
                        eprintln!(
                            "kdrport level {}: debug_give_set({item}) -- handbook + {key} ({side:?})",
                            self.level.name
                        );
                    }
                }
            }
        }
        for check in checks {
            match check {
                crate::logic::bring::CarryCheck::Money(amount) => {
                    let before = self.trade.purse.amount();
                    self.trade.purse.set(before.saturating_add(amount));
                    eprintln!(
                        "kdrport level {}: debug_give_set({item}) -- кошелёк {before} -> {}",
                        self.level.name,
                        self.trade.purse.amount()
                    );
                    given_any = true;
                }
                crate::logic::bring::CarryCheck::Thing(thing) => {
                    let Some(index) = target else {
                        eprintln!(
                            "kdrport level {}: debug_give_set({item}) -- тела игрока нет",
                            self.level.name
                        );
                        continue;
                    };
                    let Some(placement) = self.try_body_mut(index) else {
                        continue;
                    };
                    let owner = placement.sys_name.clone();
                    match placement
                        .inventory
                        .insert(crate::logic::death::Group::Backpack, thing)
                    {
                        Ok(slot) => {
                            eprintln!(
                                "kdrport level {}: debug_give_set({item}) -> {owner}, рюкзак, слот {slot}",
                                self.level.name
                            );
                            given_any = true;
                        }
                        Err(_) => eprintln!(
                            "kdrport level {}: debug_give_set({item}) -> {owner}: рюкзак отказал",
                            self.level.name
                        ),
                    }
                }
            }
        }
        given_any
    }
}
