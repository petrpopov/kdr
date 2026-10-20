//! Отладочные доступы: мир, звук, читы, ИИ, скрипты.

use crate::level::scene::*;

impl GameScene {
    /// Тестовый шов: что у тела звучит СЕЙЧАС по слоту арбитража `sub_444510` (`(образец, приоритет)`), `None` — банк свободен. Проверка перебивания без слуха и микшера (на безголовой машине реплика «доигрывает мгновенно», слот живёт до ближайшего насоса кадра).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_voice_current(&self, body: usize) -> Option<(&str, i32)> {
        self.audio.sound.voice_current(body)
    }

    /// Тестовый шов: слот, на котором стоит пятёрка обхода хода (`TurnState::player_walk`); `None` — обход исчерпан. Шов, не поле: курсор — значение, отданный целиком, он шагал бы по чужому реестру.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_player_turn_walk(&self) -> Option<usize> {
        self.turn.player_walk.slot()
    }

    /// Тестовый шов: текущее содержимое ленты сообщений, старейшее первым.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_messages(&self) -> &[String] {
        &self.messages.lines
    }

    /// Тестовый шов: пустая утопленная лента с прижатым скроллом — стартовое состояние только что построенного уровня (загрузочные события сюжета могли уже что-то напечатать и поднять ленту).
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_clear_messages(&mut self) {
        self.messages.lines.clear();
        self.messages.scroll = 0;
        self.messages.extent = MessageExtent::Hidden;
        self.messages.extent_anim = 0.0;
    }

    /// Тестовый шов: окно ленты, как его рисует HUD — те же строки, что [`Self::hud_state`].messages, без сборки полного состояния.
    #[doc(hidden)]
    #[must_use]
    #[cfg(test)]
    pub fn debug_message_window(&self) -> &[String] {
        self.message_window()
    }

    /// Тестовый шов: текущая ступень выдвижения ленты (`sub_463200`/`sub_56E350`).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_message_extent(&self) -> &'static str {
        match self.messages.extent {
            MessageExtent::Hidden => "hidden",
            MessageExtent::Half => "half",
            MessageExtent::Open => "open",
        }
    }

    /// Тестовый шов: текущая ВИДИМАЯ высота ленты, px — кадр полёта `sub_467620`.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_message_extent_px(&self) -> i32 {
        self.messages.extent_anim.round() as i32
    }

    /// Тестовый шов: кому ушла последняя рассылка реплик отряда ([`EventBus::teammate_broadcast`]).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_teammate_broadcast(&self) -> &[usize] {
        &self.bus.teammate_broadcast
    }

    /// Тестовый шов: живое состояние опыта тела `(уровень, опыт, очки, мораль)`.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_body_experience(
        &self,
        number: usize,
    ) -> Option<crate::logic::experience::Experience> {
        self.try_body(number)
            .and_then(|placement| placement.experience)
    }

    /// Тестовый шов: снимок реестра знаний — `(архив, sys_name, маска)` трёх архивов в порядке узлов (`nodes[0]` свежайшая); для database-тракта ([`Self::apply_object_use`]) и сценариев `give(database_XX)`.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_handbook_records(&self) -> Vec<(String, String, u32)> {
        use crate::logic::handbook::Side;
        let mut records = Vec::new();
        for (side_name, side) in [
            ("forces", Side::Forces),
            ("things", Side::Things),
            ("entities", Side::Entities),
        ] {
            for node in self.database.handbook.archive(side).nodes() {
                records.push((side_name.to_owned(), node.sys_name.clone(), node.type_mask));
            }
        }
        records
    }

    /// Тестовый шов: номера живых тел карты — выбрать существующего жителя (у freezone/redhot нет строк спавна без фазы, `debug_spawn_at` там молчит).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_body_numbers(&self) -> Vec<usize> {
        self.body_numbers().collect()
    }

    /// Тестовый шов: sys_name тела — адресат `debug_give_set_to` по номеру.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_body_sys_name(&self, number: usize) -> Option<String> {
        self.try_body(number)
            .map(|placement| placement.sys_name.clone())
    }

    /// Тестовый шов: имя тела так, как его называет лента событий (отображаемое, а не код расстановки).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_body_shown_name(&self, number: usize) -> String {
        self.shown_body_name(number)
    }

    /// Тестовый шов: клетки имени в реестре проходимости — тот же вопрос, которым живёт подход к объекту ([`Self::object_use_goal`]).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_door_cells(&self, name: &str) -> Option<Vec<(usize, usize)>> {
        let cells = self.objects.doors.cells().cells(name);
        (!cells.is_empty()).then(|| cells.to_vec())
    }

    /// Тестовый шов: имена всех дверей реестра — зонд ищет дверь со сменой видимости через проём.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_door_names(&self) -> Vec<String> {
        self.objects
            .doors
            .cells()
            .names()
            .map(str::to_owned)
            .collect()
    }

    /// Тестовый шов: вскрыть дверь взрывным путём `ForceOpen` (`doors::Doors::force_open` ≙ `sub_4368E0`) — тракт, которым destruct открывает `depot01a`: рёбра открыты, створка выбывает из зрения (`forced`), фаза остаётся. `false` — нет имени или уже вскрыта.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_force_door_open(&mut self, name: &str) -> bool {
        let Some(grid) = self.world.sealed_grid.as_mut() else {
            return false;
        };
        self.objects.doors.force_open(name, grid.door_edges_mut())
    }

    /// Тестовый шов: слоты инвентаря тела с `key(<имя>)` — что `give(troy_key)` сел в рюкзак ключом и вскрытие его потратило.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_carried_keys(&self, number: usize) -> Vec<(usize, String)> {
        self.try_body(number)
            .map(|placement| {
                placement
                    .inventory
                    .iter_items()
                    .filter_map(|(slot, item)| match item {
                        carried::Carried::Key(key) => Some((slot, key.clone())),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// `N1f` тестовый шов: сколько стратегий гибели отработало, когда кампании сказали о смерти. `Some(n)` меньше [`Self::debug_death_strategies_run`] ⇒ оповещение ушло ДО стратегии этой смерти, как у оригинала; равенство ⇒ ЗА неё.
    /// Адреса — в доке [`Self::campaign_hears_a_death`]; здесь нет нарочно, шов ничего не переносит.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_death_notice_after_strategies(&self) -> Option<usize> {
        self.bus.death_notice_after_strategies
    }

    /// `N1f` тестовый шов: сколько раз за жизнь сцены отработала стратегия гибели.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_death_strategies_run(&self) -> usize {
        self.bus.death_strategies_run
    }

    /// `N1` тестовый шов: забрать накопленные рассылки обеих шин по порядку (старейшая первой), опустошив журнал. Рассылка попадает сюда и без подписчиков: коды `5` и `6` у порта пока никто не слушает, без записи порядок был бы ненаблюдаем, а «нет оповещения» не отличалось бы от «ушло в пустоту».
    /// ⛔ `N1f`: журнал ЗАБИРАЕТСЯ, а не читается на месте: он — КОЛЬЦО на [`BUS_LOG_DEPTH`] записей, и проверка, которая крутит два десятка кадров и читает журнал целиком, зависела бы от числа рассылок за них (любая будущая рассылка в тике вытеснила бы искомую).
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_drain_bus_log(&mut self) -> Vec<BusDispatch> {
        self.bus.log.drain(..).collect()
    }

    /// Забрать накопленные события трассы по порядку (старейшее первым), опустошив журнал, как [`Self::debug_drain_bus_log`]; прогонщик дренит его КАЖДЫЙ шаг сценария, от [`TRACE_DEPTH`] не зависит.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_drain_trace(&mut self) -> Vec<TraceEvent> {
        self.bus.trace.drain(..).collect()
    }

    /// Снимок мира для headless-прогона: тела, камера, ход, экран. Иного публичного `&self`-шва нет: [`Self::bodies`] и [`CameraRig::camera`] дают сырьё, словарь «тело → цель ИИ» и гекс под камерой собираются только здесь.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_snapshot(&self) -> WorldSnapshot {
        let bodies = self
            .body_numbers()
            .filter_map(|number| {
                let placement = self.try_body(number)?;
                let (hp, max_hp) = match placement.health {
                    Some(health) => (Some(health.current), Some(health.max)),
                    None => (None, None),
                };
                // Цель ИИ в снимке — тот же ответ, что видит машина тела: своя цель, при пустой своей — доклад группы ([`Self::sense`], `target`); живое зрение ([`Self::ai_target_for`]) одно дало бы «далёкий боец без цели», хотя группа его целью накормила.
                let own = self.ai_target_for(number);
                let target = match own {
                    Some(target) => Some(target),
                    None if !placement.subteam.is_empty() => self
                        .group_visible_hostiles(&placement.subteam)
                        .into_iter()
                        .next(),
                    None => None,
                };
                Some(BodySnapshot {
                    number,
                    sys_name: placement.sys_name.clone(),
                    display_name: placement.display_name.clone(),
                    hex: placement.hex,
                    position: placement.position,
                    team: placement.team.clone(),
                    subteam: placement.subteam.clone(),
                    hp,
                    max_hp,
                    mp: placement.current_mp,
                    is_gone: placement.is_gone(),
                    target,
                    section: format!("{:?}", placement.section),
                    walk_speed: placement.walk_speed,
                })
            })
            .collect();
        let camera = self.rig.camera.position();
        WorldSnapshot {
            bodies,
            camera_position: camera.into(),
            camera_pivot: self.rig.camera.pivot().into(),
            camera_flight_target: self
                .rig
                .camera
                .flight_target()
                .map(|target| target.to_array()),
            camera_hex: self
                .world
                .grid
                .as_ref()
                .and_then(|grid| grid.world_to_hex(camera[0], camera[1])),
            camera_pivot_hex: {
                let pivot = self.rig.camera.pivot();
                self.world
                    .grid
                    .as_ref()
                    .and_then(|grid| grid.world_to_hex(pivot.x, pivot.y))
            },
            turn_side: self.current_turn_side().map(|side| match side {
                turn::Side::Player => "player",
                turn::Side::Enemy => "enemy",
                turn::Side::Civilian => "civilian",
            }),
            screen: self.current_screen(),
            selected: self.world.selected,
            tick: self.bus.trace_tick,
            seconds: self.world.clock_seconds,
        }
    }

    /// Шов headless-прогона: размер кадра БЕЗ настоящей отрисовки. В живом окне [`InputState::frame_size`] пишет только [`Self::render`], а клику вне окна нечего анпроецировать; размер поднимается по тому же правилу — «изменилось ⇒ [`CursorState::pick_dirty`]». Масштаб интерфейса не трогает (`1`), см. [`Self::debug_set_frame_size_scaled`].
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_frame_size(&mut self, width: u32, height: u32) {
        self.debug_set_frame_size_scaled(width, height, 1);
    }

    /// Шов: ЦЕЛЫЙ масштаб интерфейса, на котором сейчас раскладка и курсор ([`InputState::ui_scale`]; итог режима [`crate::logic::ui_scale`], не голый масштаб ОС).
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    #[must_use]
    pub fn debug_ui_scale(&self) -> u32 {
        self.input.ui_scale
    }

    /// HiDPI-вариант шва: размер ФИЗИЧЕСКОГО кадра плюс ЦЕЛЫЙ масштаб интерфейса ([`InputState::ui_scale`]) — вход живого кадра ([`GpuFrame::scale_factor`] → [`skin_ui::scene::GpuFrame::whole_ui_scale`]), но целым, чтобы тест задавал ровно проверяемое. [`Self::ui_canvas`] видит физику ÷ масштаб.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_frame_size_scaled(&mut self, width: u32, height: u32, ui_scale: u32) {
        let size = (width, height);
        if size != self.input.frame_size {
            self.input.frame_size = size;
            self.cursor.pick_dirty = true;
        }
        // Тот же инвариант смены множителя, что у [`Self::set_ui_scale`], без входа-дроби: тест задаёт целое.
        if self.input.ui_scale != ui_scale.max(1) {
            self.input.ui_scale = ui_scale.max(1);
            self.cursor.pick_dirty = true;
        }
    }

    /// Режим «бога»: тела команды `team` (или одно тело `number`) не умирают ни от чего — ОЗ зажимается на `1` на каждом писателе урона ([`Self::god_floor`]); при защите `player` — и техника под управлением отряда. У оригинала режима нет; отладочный шов порта в ряду `-sandbox` и `-possess-any`.
    #[doc(hidden)]
    pub fn debug_god_mode(&mut self, team: Option<&str>, number: Option<usize>, on: bool) {
        match (team, number) {
            (Some(team), _) => {
                if on {
                    self.debug.god_teams.insert(team.to_owned());
                } else {
                    self.debug.god_teams.remove(team);
                }
            }
            (None, Some(number)) => {
                if on {
                    self.debug.god_bodies.insert(number);
                } else {
                    self.debug.god_bodies.remove(&number);
                }
            }
            (None, None) => {}
        }
    }

    /// Чит-клавиша `Q`: тумблер неуязвимости ВСЕЙ команды игрока — тот же [`DebugFlags::god_teams`], что у `sandbox god player on|off`; возвращает НОВОЕ состояние. Множество читает [`Self::god_protects`] (зажим любого урона на 1 ОЗ), выключенное состояние обычный путь не меняет.
    #[doc(hidden)]
    pub fn debug_god_squad_toggle(&mut self) -> bool {
        let on = !self.debug.god_teams.contains(squad::PLAYER_TEAM);
        self.debug_god_mode(Some(squad::PLAYER_TEAM), None, on);
        on
    }

    /// Чит-клавиша `A`: живым бойцам отряда (`team == player`, не `is_gone`, есть пул, не мёртв) записать `current = current_cheat` ПОВЕРХ клампа `0..=max` — 999 «запасом сверху». Максимум не трогается; штрафы характеристик синхронизируются тем же вызовом, что у аптечки (`treatment::treat`): «штраф переезжает с каждым изменением здоровья». Возвращает, скольких задело.
    /// ⚠️ Обход клампа ТОЛЬКО здесь: обычный путь (`Health::apply_delta`, [`Self::debug_set_body_health`]) не тронут, и любое следующее изменение здоровья зажмёт пул обратно в `0..=max` — первое же попадание снимает запас до родного максимума.
    #[doc(hidden)]
    pub fn debug_cheat_squad_health(&mut self, current_cheat: i32) -> usize {
        let targets: Vec<usize> = self
            .body_numbers()
            .filter(|&number| {
                self.try_body(number).is_some_and(|body| {
                    body.team == squad::PLAYER_TEAM
                        && !body.is_gone()
                        && body.health.is_some_and(|health| !health.is_dead())
                })
            })
            .collect();
        let mut touched = 0;
        for number in targets {
            let Some(before) = self.try_body(number).and_then(|body| body.health) else {
                continue;
            };
            // Первая же пуля зажимала запас 999 обратно до родного максимума (`HIT … hp 999 -> 20`): потолок поднимается вместе с запасом, иначе чит не виден. Родной максимум возвращается перезагрузкой карты (данные) — для чит-режима приемлемо.
            let after = crate::logic::health::Health {
                current: current_cheat,
                max: before.max.max(current_cheat),
            };
            // Родной максимум запоминается ОДИН раз: повторный `life on` не должен принять 999 за стандарт ([`Self::debug_restore_squad_health`]).
            self.debug
                .native_health_max
                .entry(number)
                .or_insert(before.max);
            let Some(body) = self.try_body_mut(number) else {
                continue;
            };
            body.stat_penalties
                .after_health_change(current_cheat - before.current, after);
            body.health = Some(after);
            // Полное здоровье — каналы ровно записи (`sub_526BE0`).
            self.wound_channels_after_health_change(number, current_cheat - before.current, after);
            touched += 1;
        }
        touched
    }

    /// Консоль `life off`: вернуть живым бойцам, которым [`Self::debug_cheat_squad_health`] поднимал запас, СТАНДАРТНЫЙ максимум; текущее здоровье зажимается в него. Тот же путь записи, что у чита: штрафы характеристик и каналы ран двигаются вместе с изменением здоровья. Возвращает, скольких задело.
    #[doc(hidden)]
    pub fn debug_restore_squad_health(&mut self) -> usize {
        let native = std::mem::take(&mut self.debug.native_health_max);
        let mut touched = 0;
        for (number, max) in native {
            let Some(before) = self.try_body(number).and_then(|body| body.health) else {
                continue;
            };
            if self.is_gone(number) {
                continue;
            }
            let after = crate::logic::health::Health {
                current: before.current.min(max).max(1),
                max,
            };
            let delta = after.current - before.current;
            let Some(body) = self.try_body_mut(number) else {
                continue;
            };
            body.stat_penalties.after_health_change(delta, after);
            body.health = Some(after);
            self.wound_channels_after_health_change(number, delta, after);
            touched += 1;
        }
        touched
    }

    /// Чит-клавиша `O`: живым бойцам отряда и технике под его управлением ([`Self::under_squad_control`]: машина с экипажем отряда, взломанный робот) С БАЛАНСОМ ОД записать `current_mp = mp_cheat` — та же дверь, что `sandbox mp` ([`Self::debug_set_current_mp`]), плюс сброс кеша оверлея бюджета, как у [`Self::begin_side_turn`]. Возвращает, скольких задело.
    /// Живёт до конца хода: [`Self::begin_side_turn`] переписывает баланс присваиванием из родного снимка (`turn::mp_restore`).
    #[doc(hidden)]
    pub fn debug_cheat_squad_mp(&mut self, mp_cheat: i32) -> usize {
        let targets: Vec<usize> = self
            .body_numbers()
            .filter(|&number| {
                self.under_squad_control(number)
                    && self
                        .try_body(number)
                        .is_some_and(|body| !body.is_gone() && body.current_mp.is_some())
            })
            .collect();
        let mut touched = 0;
        for number in targets {
            if self
                .try_body(number)
                .is_some_and(|body| body.current_mp.is_some())
            {
                self.debug_set_current_mp(number, mp_cheat);
                touched += 1;
            }
        }
        if touched > 0 {
            // Кольцо хода рисуется по кешу против прежнего баланса — гасим, как начало хода, иначе 999 не увидит и сам владелец.
            self.overlay.invalidate();
        }
        touched
    }

    /// Шов headless-прогона: телепортировать тело на гекс — позиция из центра гекса той же сетки, [`PopulationPlacement::hex`] перезаписывается вместе с ней; оверлеи на старом месте сбрасываются как концом ходьбы. Содержимое гекса не проверяется: sandbox-шов, не игра.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_teleport_body(&mut self, number: usize, hex: usize) -> bool {
        let Some(center) = self
            .world
            .grid
            .as_ref()
            .and_then(|grid| grid.hexes.get(hex))
        else {
            return false;
        };
        let center = center.center;
        let Some(placement) = self.try_body_mut(number) else {
            return false;
        };
        placement.hex = hex;
        placement.position = center;
        self.overlay.invalidate();
        self.cursor.pick_dirty = true;
        true
    }

    /// Шов: поставить тело в точку вместе с НАРИСОВАННОЙ фигурой — тот же разовый пуш трансформа, что у поворота ([`Self::set_body_facing`]): кость дула и ящик позы считаются по фигуре, и одной записи в расстановку им мало. Гекс не трогается.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_place_body(&mut self, number: usize, position: [f32; 3]) -> bool {
        let Some(placement) = self.try_body_mut(number) else {
            return false;
        };
        placement.position = position;
        let facing = placement.facing_degrees.to_radians();
        self.set_body_facing(number, facing);
        self.overlay.invalidate();
        self.cursor.pick_dirty = true;
        true
    }

    /// Шов headless-прогона: заспавнить тело `sys_id` и посадить на `hex` — тот же [`Self::script_spawn`], что зовёт скриптовый `spawnz`, плюс телепорт. `0` — имя не разродилось телом (диагностику печатает [`Self::script_spawn`]).
    /// Возвращается номер НОВОГО тела (разность реестра до/после): раньше возвращалось значение [`Self::script_spawn`] (СКОЛЬКО посажено) и телепортировалось тело #1 к чужому `hex` — на china_town шов двигал патрульный дрон вместо свежего штурмовика.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_spawn_at(&mut self, sys_id: &str, hex: usize) -> usize {
        let before: std::collections::BTreeSet<usize> = self.body_numbers().collect();
        let placed = self.script_spawn(sys_id);
        self.flush_script_eliminate_events();
        if placed == 0 {
            return 0;
        }
        let Some(number) = self.body_numbers().find(|number| !before.contains(number)) else {
            eprintln!(
                "kdrport level {}: spawnz({sys_id}) seated {placed} body(ies) but the registry grew \
                 by none -- nothing to teleport",
                self.level.name
            );
            return 0;
        };
        self.debug_teleport_body(number, hex);
        number
    }

    /// Шов полигона (`tests/arena`): посадить тело по СИНТЕТИЧЕСКОЙ строке спавна — та же скриптовая расстановка, что у `spawnz` ([`Self::script_spawn_with_rows`]: таблицы людей/техники, предметы ячеек, облик, регистрация), но строка дописана к таблице карты только на этот проход; затем телепорт на `hex`. Нужен, чтобы ставить ЛЮБОГО стрелка из `people.txt`/`tech.txt` на одну и ту же площадку, а не искать карту, где он есть. Зона строки — первый регион сетки (клетку выбирает жребий, телепорт её перезаписывает). `0` — не посажен.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_spawn_row(
        &mut self,
        mut row: crate::logic::spawn::SpawnEntry,
        hex: usize,
    ) -> usize {
        if row.zone.is_empty() {
            let Some(zone) = self.world.grid.as_ref().and_then(|grid| {
                grid.properties
                    .iter()
                    .find(|property| !property.region_name.is_empty())
                    .map(|property| property.region_name.clone())
            }) else {
                return 0;
            };
            row.zone = zone;
        }
        let sys_id = row.people.clone();
        let before: std::collections::BTreeSet<usize> = self.body_numbers().collect();
        if self.script_spawn_with_rows(&sys_id, std::slice::from_ref(&row)) == 0 {
            return 0;
        }
        let Some(number) = self.body_numbers().find(|number| !before.contains(number)) else {
            return 0;
        };
        self.debug_teleport_body(number, hex);
        number
    }

    /// Шов полигона: снять тело с карты тем же путём, что скриптовый `disappear` (фигура, запись реестра, экипаж), но по номеру, а не по имени.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_disappear_body(&mut self, number: usize) {
        self.disappear_numbers(&[number]);
    }

    /// Шов headless-прогона: поставить тело ВПЛОТНУЮ к другому — `друг + 1.0` по X, геометрия «в упор, внутри внутреннего радиуса обзора», которой тесты зрения ([`Self::sees_any_matching`]) проверяют видимость без надежды на конус и стены соседнего гекса. [`PopulationPlacement::hex`] НЕ трогается: видимость отвечает по [`PopulationPlacement::position`].
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_teleport_body_beside(&mut self, number: usize, other: usize) -> bool {
        let Some(here) = self.try_body(other).map(|placement| placement.position) else {
            return false;
        };
        let Some(placement) = self.try_body_mut(number) else {
            return false;
        };
        placement.position = [here[0] + 1.0, here[1], here[2]];
        self.overlay.invalidate();
        self.cursor.pick_dirty = true;
        true
    }

    /// Шов headless-прогона: сменить отношение двух фракций — тот же [`Self::set_alignment`], что зовёт скриптовый `alignment`, с событиями и рассылками.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_relation(&mut self, a: &str, b: &str, relation: alignment::Relation) {
        crate::logic::pol::world::ScriptWorld::set_alignment(self, a, b, relation);
    }

    /// Шов headless-прогона: прочитать отношение `a` к `b` из ЖИВОЙ таблицы уровня; парный к [`Self::debug_set_relation`]: без него проверка видит писателя, но не то, что пережило перечитывание `alignment.txt` на входе ([`Self::replay_alignment_overrides`]).
    /// Вопроса «враждебны ли» оригинала шов не переносит: боевая стойка и враждебность читают таблицу через [`Self::is_hostile_to_player`] и [`Self::hostile_between`].
    /// Фракции-движок: читатель РАНТАЙМ-контейнеров (`EnemyDetector`, `sub_575330`) — вражда «убил члена фракции» живёт в СТАТИЧЕСКОЙ таблице (имя↔имя), контейнеры остаются для без-контекстных сущностей и сейв-кусочка `logic_enemy_detector`: нейтральная статика всё равно спрашивает их, как парный запрос `sub_5767A0` оригинала.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_relation(&self, a: &str, b: &str) -> alignment::Relation {
        let static_relation = self.world.alignment.relation(a, b);
        if static_relation != alignment::Relation::Neutral {
            return static_relation;
        }
        let runtime_enemy =
            crate::logic::campaign::peek(|campaign| campaign.enemy_detector().is_enemy_pair(a, b))
                .unwrap_or(false);
        if runtime_enemy {
            alignment::Relation::Enemy
        } else {
            static_relation
        }
    }

    /// Шов headless-прогона: заморозить ИИ — тот же пин небоевого режима, что `-sandbox` ([`Self::debug_pin_combat_mode`]): без боевого режима кольцо держит ход за игроком, компьютерные стороны не думают. `false` возвращает решение зрению.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_freeze_ai(&mut self, on: bool) {
        self.debug_pin_combat_mode(if on { Some(false) } else { None });
    }

    /// Шов headless-прогона: обзор торговли — `(торговец, товаров на прилавке, монет у выбранного бойца)`; `None` — торговля не открыта. Дешёвый способ сценарию проверить, что клик «buy» списал монеты.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_trade_overview(&self) -> Option<(usize, usize, i32)> {
        Some((
            self.trade_partner()?,
            self.trade.counter.len(),
            self.trade.purse.amount(),
        ))
    }

    /// Шов headless-прогона: сколько товаров у ТЕКУЩЕЙ вкладки списка покупки ([`Self::trade_tab_stock`]) и какой выбран; `(0, None)` — вкладка пуста.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_trade_tab_stock(&self) -> (usize, Option<usize>) {
        let stock = self.trade_tab_stock().len();
        let selected = (self.ui.screen_page < TRADE_TABS.len()).then_some(self.trade.selected);
        (stock, selected)
    }

    /// Шов headless-прогона: открыть торговлю с КОНКРЕТНЫМ телом — тот же [`Self::open_trade_with`], что зовёт визитор торговца; у торговца без товара прилавок откроется пустым.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_open_trade_with(&mut self, trader: usize) {
        self.open_trade_with(trader);
    }

    /// Порт-онли шов чтения: раскладка торговли — та же [`Self::trade_layout`], что строит каждый кадр; зеркально [`Self::debug_inventory_layout`] (parity-тестам D22 нужно вести предмет из `S_BACKPACK` на `S_TRADE` НАСТОЯЩИМ путём [`Self::click_trade_slot`]).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_trade_layout(&mut self) -> Option<crate::logic::slot_view::SlotLayout> {
        self.ensure_trade_slot_table();
        self.trade_layout()
    }

    /// Порт-онли шов ввода: клик по сетке торговли — тот же [`Self::click_trade_slot`], на который [`Self::screen_click`] уводит клик, промахнувшийся по виджетам `TradeScreen` (`None if name == "TradeScreen"`).
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_click_trade_slot(&mut self, x: i32, y: i32) {
        self.click_trade_slot(x, y);
    }

    /// Порт-онли шов чтения: что на ПРИЛАВКЕ — по [`carried_description`] на лот (D22: лоты — настоящие экземпляры).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_trade_counter_descriptions(&self) -> Vec<String> {
        self.trade
            .counter
            .iter()
            .map(|lot| carried_description(&lot.item))
            .collect()
    }

    /// Порт-онли шов чтения: полка торговца `trader` ([`Body::stock`] — экземпляры), по [`carried_description`] на предмет; D22 проверяет, что проданное У торговца, а непроданное нет. Номер тела явный: шов работает и после закрытия торговли, когда партнёр забыт (`587CC0(None)`).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_trader_stock_descriptions(&self, trader: usize) -> Vec<String> {
        let Some(stock) = self.body_stock(trader) else {
            return Vec::new();
        };
        stock.iter().map(carried_description).collect()
    }

    /// Порт-онли шов чтения: какой товар списка покупки выделен — `sys_name` НАСТОЯЩЕГО экземпляра полки ([`Self::trade_selected_item`]).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_trade_selected_description(&self) -> Option<String> {
        let item = self.trade_selected_item()?;
        Some(item.sys_name().unwrap_or("info").to_owned())
    }

    /// Порт-онли шов записи: кошелёк отряда — то же [`crate::logic::trade::Purse::set`], каким пишет игра; parity-тесту D22 нужен для гейта «денег не хватает» выкупа. Зеркально [`Self::debug_set_current_mp`].
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_money(&mut self, amount: i32) {
        self.trade.purse.set(amount);
    }

    /// Шов headless-прогона: строка открытого окна реплики ([`Self::say_line`]) — «диалог открылся» для сценариев.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_say_line(&self) -> Option<&str> {
        self.say_line()
    }

    /// Шов headless-прогона: видим ли виджет открытого экрана (hit_test невидимые виджеты не находит) — диагностика кликов.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_screen_widget_visible(&self, screen: &str, widget: &str) -> Option<bool> {
        self.ui
            .in_game_screens
            .get(screen)?
            .widget(widget)
            .map(|found| found.visible)
    }

    /// Шов: пик под курсором после пересчёта кадра `width × height` — тот же [`Self::debug_cursor_over_pick`], но с точкой попадания (по ней тест меряет, как далеко от оси тела курсор его ещё ловит).
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_cursor_pick(&mut self, width: i32, height: i32) -> Option<pick::Pick> {
        let _ = self.debug_cursor_over_pick(width, height);
        self.cursor.pick
    }

    /// Шов headless-прогона: что видит пик под курсором после пересчёта менеджера при
    /// кадре `width × height` — строкой «body N» / «hex N» / «nothing». Диагностика клика:
    /// сценарий с кликом мимо видит ЧТО именно было под курсором.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_cursor_pick_note(&mut self, width: i32, height: i32) -> String {
        let (manager, kind) = self.debug_cursor_over_pick(width, height);
        let pick = match &self.cursor.pick {
            Some(pick::Pick::Body { id, .. }) => format!("body {id}"),
            // Kind 4 — индекс размещения, разворачивается в имя.
            Some(pick @ pick::Pick::Named { id, .. }) => {
                let name = self
                    .object_name_by_index(*id as usize)
                    .unwrap_or_else(|| "?".to_owned());
                format!("object {id} ({name}) point={:?}", pick.point())
            }
            Some(pick @ pick::Pick::Hex { hex, .. }) => {
                format!("hex {hex} point={:?}", pick.point())
            }
            Some(pick::Pick::Miss { .. }) | None => "nothing".to_owned(),
        };
        format!(
            "{pick}; manager={manager:?} kind={kind:?} drawn={:?} locked={} turn={} cursor={:?} \
             frame={:?} armed={:?}",
            self.cursor_kind(),
            self.player_input_locked(),
            self.player_side_has_the_turn(),
            self.input.cursor_screen,
            self.input.frame_size,
            self.ui.armed_screen_button,
        )
    }

    /// `N1f` test seam: счётчик вложенности рассылки на шине тела (`сущность+0x1C`).
    ///
    /// Вне рассылки он обязан быть `0`. Взведённый счётчик у живого тела значит, что рассылка
    /// началась и не кончилась, — а тогда уборка занулённых узлов не сработает больше никогда
    /// ([`crate::logic::observers::ObserverBus::finish_dispatch`]).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_entity_bus_depth(&self, number: usize) -> Option<i32> {
        self.world
            .entities
            .payload(number)
            .map(|body| body.bus.depth())
    }

    /// `N1` test seam: коды, на которые подписан наблюдатель на шине тела.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_entity_bus_codes(&self, number: usize, observer: ObserverId) -> Vec<u16> {
        self.world
            .entities
            .payload(number)
            .map_or_else(Vec::new, |body| {
                body.bus
                    .codes_of(observer)
                    .into_iter()
                    .map(EntityEvent::raw)
                    .collect()
            })
    }

    /// ⛔ Шов ВМЕСТО живой двери: у порта нет активности перевозки. Поведение и его адреса — в доке [`Self::board_carrier`]; чем порт не располагает (конструктор активности перевозки не найден, не установлено, кто пишет её срок) — отступление.
    /// **Адреса здесь нарочно не повторены**: цитата в шве заводит в реестре соответствий запись без вызывающих, а у самой посадки вызывающий — этот шов, и её запись честная.
    ///
    /// ⇒ посадка отдаётся сюда тем же приёмом и по той же причине, что [`Self::debug_kill_body`]
    /// стоит вместо скриптового «убить сущность по системному имени». Вопрос вынесен координатору.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_board_carrier(&mut self, carrier: usize, passenger: usize) -> bool {
        self.board_carrier(carrier, passenger)
    }

    /// Test seam: провести КЛИК посадки над ТЕКУЩИМ пиком — [`Self::board_at_cursor`]
    /// целиком, включая гейты цены/дальности/места. Нужен потому, что живой клик проходит через
    /// селектор курсора, чей `hostile`-вопрос может увести менеджер от `Shipment` на враждебной
    /// цели, а эти проверки — про гейты, а не про селектор. Баланс очков хода тест ставит
    /// существующим швом [`Self::debug_set_current_mp`].
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_board_at_cursor(&mut self) {
        self.refresh_cursor_pick_if_dirty();
        self.board_at_cursor()
    }

    /// `N2` test seam: высадить всех — см. док [`Self::drop_all_passengers`], там же адреса.
    ///
    /// Живой вызывающий у той функции есть ([`AiWorld::bus_drop_passengers`]), но недостижим без
    /// маршрута; здесь та же функция без автобуса. Адрес не повторён — см. док соседнего шва.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_drop_all_passengers(&mut self, carrier: usize) -> bool {
        self.drop_all_passengers(carrier)
    }

    /// `N2` test seam: сколько бойцов отряда игрока сидит в носителе ≙ `узел сцены+0x38`.
    #[doc(hidden)]
    #[must_use]
    #[cfg(test)]
    pub fn debug_player_aboard(&self, number: usize) -> u32 {
        self.world
            .entities
            .payload(number)
            .map_or(0, |body| body.player_aboard)
    }

    /// `N2` test seam: [`Self::carrier_of`].
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_body_carrier(&self, number: usize) -> Option<usize> {
        self.carrier_of(number)
    }

    /// `N2` test seam: [`Self::crew_count_of`].
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_crew_count(&self, number: usize) -> u32 {
        self.crew_count_of(number)
    }

    /// `N2` тестовый шов: [`Self::driver_of`].
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_driver_of(&self, number: usize) -> Option<usize> {
        self.driver_of(number)
    }

    /// Тестовый шов: путь смерти с выбранным убийцей — `Self::retire_dead_body` без пули и гранаты. Живые вызывающие (выстрел, взрыв) требуют заряженного оружия, цели в дальности и удачного броска; тесту «ЧЬЁ это убийство» нужны лишь настоящие размещения с их `team`.
    pub fn debug_kill_body(&mut self, index: usize, killer: Option<usize>) {
        self.retire_dead_body(index, false, killer);
    }

    /// Тестовый шов: то же, но «разорвало на части» — ветка A `sub_5832E0` (бит сущности `0x200000`, ставит повреждатель `sub_584D60` при уроне выше порога) без подбора оружия с таким уроном.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_kill_body_torn_apart(&mut self, index: usize, killer: Option<usize>) {
        self.retire_dead_body(index, true, killer);
    }

    /// Тестовый шов: событие-взрыв `sub_5BAF80` (`1`) — тот же вызов, которым пуля ([`Self::apply_bullet_arrival`]) и детонация ([`Self::detonate_grenade`]) кормят `ShootSndPlayer`. Плазменного боеприпаса в руках отряда на стоковых картах нет, а строка «saw termoplasma exlosion» должна проверяться.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_explosion_voice(
        &mut self,
        shooter: usize,
        hit_target: Option<usize>,
        effect: &str,
    ) {
        self.shoot_snd_player_explosion(shooter, hit_target, effect);
    }

    /// Тестовый шов: подменить телу стратегию гибели ([`crate::logic::death::DeathStrategy`]).
    /// ⛔ Игровой двери нет — это названо в доке стратегии: единственная стратегия, отказывающаяся отдавать слот, ставится у оригинала ПОДМЕНОЙ на живой сущности по ключевым словам поведения из данных уровня, а какому слову она соответствует, разведкой не установлено; выбрать писателя значило бы решить за разведку.
    /// Без шва ветка «стратегия отказала» недостижима, и мутации «всегда удалять» и «никогда не удалять» прошли бы зелёными на настоящей карте. Тела `number` может не быть — тогда подменять нечего.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_death_strategy(
        &mut self,
        number: usize,
        strategy: crate::logic::death::DeathStrategy,
    ) {
        if let Some(body) = self.world.entities.payload_mut(number) {
            body.death_strategy = strategy;
        }
    }

    /// Тестовый шов: тот список пушей места, который получит СЛЕДУЮЩАЯ пересборка (`Self::all_body_transforms`), в номерах РИСУЕМЫХ тел. Нужен, потому что дом трупа проверялся мимо отбора: [`Self::debug_corpse_display`] и [`Self::debug_corpse_numbers`] читают дом напрямую, а из пушей труп выпадал молча (`Self::orphaned_corpses`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_rebuild_transforms(&self) -> Vec<(usize, [f32; 3], f32)> {
        self.all_body_transforms()
    }

    /// Сколько трупов на карте и под какими номерами они лежали при жизни — у дома трупа пока нет своего видимого следствия.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_corpse_numbers(&self) -> Vec<usize> {
        self.objects
            .corpses
            .iter()
            .map(crate::logic::death::Corpse::was_number)
            .collect()
    }

    /// Шов проверок: габарит ПОЗИРОВАННОГО меша трупа под номером `number` в мире — тот самый ящик, по которому курсор ловит труп ([`crate::logic::pick::BodyCandidate::posed`]). `None` — трупа нет, он не нарисован или GPU-стороны нет (тогда выбор откатывается на запасной цилиндр).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_corpse_posed_aabb(&self, number: usize) -> Option<([f32; 3], [f32; 3])> {
        let drawn = self
            .objects
            .corpses
            .of_number(number)
            .last()?
            .display()
            .drawn?;
        self.world.gpu.as_ref()?.character_world_aabb(drawn)
    }

    /// Шов проверок: показ трупа под номером `number` — [`CorpseFacts`]. Отдаётся шестёркой, а не `CorpseDisplay` (тип приватный, в нём клипы уровня). Несколько трупов под одним номером законны ([`crate::logic::death::Corpses`]), выдаются в порядке гибели.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_corpse_display(&self, number: usize) -> Vec<CorpseFacts> {
        self.objects
            .corpses
            .of_number(number)
            .map(|corpse| {
                let display = corpse.display();
                (
                    display.drawn,
                    display.position,
                    display.facing_degrees,
                    display.stance_pools.is_some(),
                    display.death_clip,
                    display.held_kind,
                )
            })
            .collect()
    }

    /// Тестовый шов: реестр выпавшей добычи уровня (`WorldObjects::drops`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_world_drops(&self) -> &crate::logic::death::WorldDrops<carried::Carried> {
        &self.objects.drops
    }

    /// Тестовый шов: положить предмет на пол в ТОЧКУ `position` — номер записи реестра; тот же [`crate::logic::death::WorldDrops::add`], что зовут смерть и дроп с рук. Для проверок радиуса полки с точностью до сантиметров: естественные пути рассыпают вокруг центра гекса и до границы радиуса 2.0 не достают.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_add_world_drop(&mut self, item: carried::Carried, position: [f32; 3]) -> usize {
        self.objects.drops.add(item, position)
    }

    /// Тестовый шов: описание КАЖДОГО предмета на полу — для условия `ground <подстрока> count>=<n>` харнесса; имя то же, каким предмет называет себя в голове: `money(1000)`, `key(picklock)`, либо `sys_name` таблиц (`penta2_normal`, …), `info` для записок.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_ground_descriptions(&self) -> Vec<String> {
        self.objects
            .drops
            .iter()
            .map(|(_, ground)| carried_description(&ground.item))
            .collect()
    }

    /// Тестовый шов: закрепить курсор над ТРУПОМ под прежним номером `number` — зеркало [`Self::debug_set_cursor_body`] для `Pick::Body`: `(id = was_number, точка = позиция показа)` из дома трупов. Пиннинг заменяет луч камеры (настоящий луч по трупу гоняет харнесс, `click world <гекс смерти>`). `None` — трупов под номером нет.
    #[doc(hidden)]
    #[cfg(test)]
    pub fn debug_set_cursor_corpse(&mut self, number: usize) -> Option<[f32; 3]> {
        let point = self
            .objects
            .corpses
            .of_number(number)
            .last()?
            .display()
            .position;
        self.cursor.pick_dirty = false;
        self.cursor.pick = Some(Pick::Body {
            id: number as u32,
            point,
            distance: 0.0,
        });
        Some(point)
    }

    /// Тестовый шов: поднести предмет В РЮКЗАК живого тела — порт-онли выдача для проверок лута, тот же [`crate::logic::death::Inventory::insert`], каким `{ПСК sub_516F50}` кладёт вещи скрипты ([`Self::debug_give_set_to`]); деньги жертвы иначе в склад не положить (наборы `item_sets.txt` ведут деньги в кошелёк отряда). `false` — тела нет или рюкзак полон.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_put_in_backpack(&mut self, number: usize, item: carried::Carried) -> bool {
        let Some(placement) = self.try_body_mut(number) else {
            return false;
        };
        placement
            .inventory
            .insert(crate::logic::death::Group::Backpack, item)
            .is_ok()
    }

    /// Тестовый шов: описания предметов на ПОЛКЕ ТРУПА — те же имена, что у [`Self::debug_ground_descriptions`]. Пусто без открытого окна: полку показывает только `InventoryUi::corpse_shelf`, как у оригинала — `UsualGround` живёт, пока открыта форма (`sub_550E90`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_corpse_shelf_items(&self) -> Vec<String> {
        let Some(shelf) = &self.inventory.corpse_shelf else {
            return Vec::new();
        };
        self.objects
            .drops
            .iter()
            .filter(|(_, ground)| {
                InventoryUi::within_ground_shelf_radius(shelf.center, ground.position)
            })
            .map(|(_, ground)| carried_description(&ground.item))
            .collect()
    }

    /// Тестовый шов: отложенный подход к трупу — `(боец, клетка трупа)`, как [`Self::debug_pending_object_use`]; `None`, пока не идёт.
    #[must_use]
    #[cfg(test)]
    pub fn debug_pending_corpse_use(&self) -> Option<(usize, usize)> {
        self.approaches
            .corpse
            .as_ref()
            .map(|pending| (pending.actor, pending.goal_hex))
    }

    /// Тестовый шов: описания предметов НА ПОЛКЕ активного окна-хранилища (`StoreBoxGround2`) — те же имена, что у [`Self::debug_ground_descriptions`], для условия `box <подстрока> count<N>`. Пусто без активного окна: полку показывает только `InventoryUi::storebox_open` (остаток без окна виден повторным вскрытием; синглтон `StoreBoxGround2` читает открыватель).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_storebox_items(&self) -> Vec<String> {
        if !self.inventory.storebox_open {
            return Vec::new();
        }
        self.inventory
            .storebox
            .as_ref()
            .map_or(Vec::new(), |state| {
                state.items.iter().map(carried_description).collect()
            })
    }

    /// Тестовый шов: ключи КАЖДОЙ картинки НАРИСОВАННОГО кадра интерфейса — слоя, который игрок видит. Состояние (`world_drops`, `InventoryUi::storebox`) и видимость расходились на банкомате china_town: предмет в хранилище, а на полке не нарисован
    /// (нет табличного футпринта — [`crate::logic::slots::footprint`] отвечал `None`, [`crate::logic::slot_view::SlotLayout`] уводил предмет в overflow), при зелёном [`Self::debug_storebox_items`]. Кадр строит тот же `Self::interface_overlay`, что [`GpuScene::render`]: условие харнесса `picture` мерит ИМЕННО отрисованное.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_interface_picture_keys(&mut self) -> Vec<String> {
        let (width, height) = self.ui_canvas_of_frame();
        let frame = self.interface_overlay(width.max(1), height.max(1));
        // По ключу на КАЖДУЮ нарисованную картинку, без дедупликации: шесть одинаковых патронов на полке — шесть картинок (их считает условие `picture`).
        frame
            .quads
            .iter()
            .filter_map(|quad| frame.textures.get(quad.texture).map(|t| t.key.clone()))
            .collect()
    }

    /// Тестовый шов: отложенное вскрытие объекта — (боец, имя, клетка цели), как [`Self::debug_pending_hack`]; `None`, пока не идёт.
    #[must_use]
    #[cfg(test)]
    pub fn debug_pending_object_use(&self) -> Option<(usize, String, usize)> {
        self.approaches
            .object
            .as_ref()
            .map(|pending| (pending.actor, pending.name.clone(), pending.goal_hex))
    }

    /// Тестовый шов: подъём ПЕРВОГО предмета полки в рюкзак бойца — `Self::take_from_box`, вход харнесс-сценария «забирает».
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_take_from_box(&mut self, index: usize) -> bool {
        self.take_from_box(index)
    }

    /// Тестовый шов: использовать ОБЪЕКТ карты по имени — тот же `Self::use_object_at_cursor`, курсор на гекс размещения (замена пикинга меша, как у `U`). Актёр — выделенный. `false` — нет объекта или гейт отказал.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_use_object(&mut self, name: &str) -> bool {
        let Some(hex) = self.object_hex(name) else {
            eprintln!(
                "kdrport level {}: object {name:?} not found on this level",
                self.level.name
            );
            return false;
        };
        self.debug_set_cursor_hex(Some(hex));
        self.use_object_at_cursor()
    }

    /// Тестовый шов: развернуть тело ЛИЦОМ К ЦЕЛИ — тот же [`Self::facing_from_body_to`], которым доворот (`Self::start_ai_turn`) и проверка угла выстрела мерят «смотрит ли уже». Спавн ставит направление жребием, а проверке стрельбы нужно детерминированное «уже смотрит» без многоходового доворота.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_face_toward(&mut self, actor: usize, target: usize) -> bool {
        let Some(wanted) = self.facing_from_body_to(actor, target) else {
            return false;
        };
        let Some(placement) = self.try_body_mut(actor) else {
            return false;
        };
        placement.facing_degrees = wanted.to_degrees();
        true
    }

    /// Тестовый шов: ПОЛНЫЙ клик-тракт над объектом карты по имени — курсор на гекс размещения (замена пикинга меша, как у [`Self::debug_use_object`]), кадровая цепочка выбора менеджера (`Self::refresh_cursor_manager`) и тактический клик (`Self::handle_tactical_click`).
    /// Отличие от [`Self::debug_use_object`] (ведёт сразу в `use_object_at_cursor`): проверяется И вход — над контейнером без модификаторов цепочка выбирает `CursorManager::Use`, над банкоматом в hack-режиме — `Hack` с отказом. Камеры и луча нет; в окне это ЛКМ по объекту.
    /// `false` — объекта с таким именем нет. Результат клика печатается в лог и панель сообщений; харнесс проверяет `expect`-ами.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_click_object(&mut self, name: &str) -> bool {
        let Some(hex) = self.object_hex(name) else {
            eprintln!(
                "kdrport level {}: object {name:?} not found on this level",
                self.level.name
            );
            return false;
        };
        self.debug_set_cursor_hex(Some(hex));
        let (width, height) = self.ui_canvas_i32();
        self.refresh_cursor_manager(width, height);
        eprintln!(
            "kdrport level {}: click object {name:?} at hex {hex} -- cursor manager {:?}",
            self.level.name, self.cursor.manager
        );
        self.handle_tactical_click();
        true
    }

    /// Шов полигона: ЛКМ по ТЕЛУ — курсор на тело, кадровая цепочка выбора менеджера (`Self::refresh_cursor_manager`), затем тот же `Self::handle_tactical_click`, что у настоящей мыши. Возвращает менеджер, который выбрала цепочка (`Attack` над врагом с оружием в руках).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_click_body(&mut self, target: usize) -> String {
        self.debug_set_cursor_body(Some(target));
        let (width, height) = self.ui_canvas_i32();
        self.refresh_cursor_manager(width, height);
        let manager = format!("{:?}", self.cursor.manager);
        self.handle_tactical_click();
        manager
    }

    /// Тестовый шов: кончает ход текущей стороны, как `Enter` — запрос идёт посаженному игроку и прокачивается ОДИН кадр драйвера, ровно как следующий [`GpuScene::tick`]; идёт реальным путём, не его копией ([`Self::debug_start_move`]).
    /// Чтобы добраться до нужной стороны, зовут многократно: сторона компьютера отыгрывается своим кадром (`turn_ring::ComputerPlayer`), один вызов двигает ход на сторону, а не до следующего хода игрока.
    /// ⚠️ Только половина КОЛЬЦА: проверку выхода `Self::request_end_turn` не гоняет — парковка отряда на стыке не заменит карту под съёмкой. Выход — клавишей `Enter` (`ending_the_turn_on_a_crossing_hex_asks_to_leave_instead_of_passing_the_turn`).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_end_turn(&mut self) {
        self.turn.ring.end_turn_current();
        self.pump_turn_ring();
    }

    /// Тестовый шов: номера тел, за которыми компьютерные стороны держат листья дерева поведения — [`turn_ring::TurnRing::bodies_with_ai_nodes`]. Иначе не видно: дерево внутри сиденья кольца, а унаследованный новым жильцом слота лист и есть этот дефект.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_bodies_with_ai_nodes(&self) -> Vec<usize> {
        self.turn.ring.bodies_with_ai_nodes()
    }

    /// Порт-онли: сколько предметов набора `item` несёт сторона игрока — шов приёмки bring-тракта: у ключей и денег `sys_name` нет ([`crate::logic::carried::Carried::sys_name`]), «сосчитать по имени» нельзя, а видеть нужно и ключ, и деньги набора.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_carried_count(&self, item: &str) -> usize {
        let Some(checks) = crate::logic::bring::resolve_set_checks(&self.level.item_sets, item)
        else {
            return 0;
        };
        let carried = |wanted: &crate::logic::carried::Carried| -> bool {
            self.body_numbers()
                .filter_map(|number| self.try_body(number))
                .filter(|body| squad::side_of(&body.team) == TargetSide::Player)
                .any(|body| {
                    body.inventory
                        .iter_items_outside(crate::logic::death::Group::Implants)
                        .any(|(_, thing)| crate::logic::bring::carried_matches(thing, wanted))
                })
        };
        checks
            .iter()
            .filter(|check| match check {
                crate::logic::bring::CarryCheck::Money(_) => false,
                crate::logic::bring::CarryCheck::Thing(wanted) => carried(wanted),
            })
            .count()
    }

    /// YOLO «статистика игры»: величина счёта партии по имени ([`crate::logic::game_stats::GameStats::value`]).
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_game_stat(&self, name: &str) -> Option<u32> {
        crate::logic::game_stats::with(|stats| stats.value(name))
    }

    /// Строки блока «кадры и статистика» справа (пусто — блок не показан).
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_stats_overlay_lines(&self) -> Vec<String> {
        self.stats_overlay_lines()
    }

    /// Порт-онли: кошелёк отряда (`dword_70FBAC`, [`crate::logic::trade::Purse`]) — что показывает виджет `money`; деньги набора bring живут тут же.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_money(&self) -> i32 {
        self.trade.purse.amount()
    }

    /// Порт-онли шов чтения: счётчик магазина АКТИВНОГО ствола — предмета, который перезаряжает `E` ([`Self::reload_body`]) и который дегает `AmmoDec`. `None` — тела нет или активный предмет не ствол; ствол без магазина и с пустым оба `0`:
    /// у оригинала это одно состояние «в стволе нет патронов» (сухой выстрел отвечает `aiu_no_ammo` на `count == 0`), вынутый магазин — предмет на курсоре.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_rounds(&self, index: usize) -> Option<i32> {
        let placement = self.try_body(index)?;
        let (slot, _rounds) = Self::active_weapon_slot_of(placement, &self.level.item_tables)?;
        match placement.inventory.slot(slot) {
            Some(carried::Carried::Weapon { ammo, rounds, .. }) => match (ammo, rounds) {
                // Ствол с журналом — счётчик журнала; ствол без магазина — «0 патронов».
                (Some(_), count) => *count,
                (None, _) => Some(0),
            },
            _ => None,
        }
    }

    /// Порт-онли шов записи: выставить счётчик магазина активного ствола — воспроизвести «кончились патроны» (n.log:745-752) и промежуточные значения. [`carried::set_rounds`] ≙ оригинальному `AmmoDec`: меняется ТОЛЬКО счётчик, «обойма — предмет» жива;
    /// ствол без магазина шов не наполняет: на поставке стволы спавнятся заряженными (`weapon (amc4, standart_shell, 5)`), «придумать калибр» шов не вправе.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_rounds(&mut self, index: usize, count: i32) -> bool {
        let Some(placement) = self.try_body_mut(index) else {
            return false;
        };
        let Some(slot) = Self::active_item_slot_of(placement, carried::class::WEAPON) else {
            return false;
        };
        carried::set_rounds(&mut placement.inventory, slot, count)
    }

    /// Порт-онли шов чтения: «видна ли сетка» — по устройству оригинала ВСЕГДА «да»: у слоёв тактических меток нет ни клавиши, ни глобального выключателя — все 10 мест записи флагов слоёв не из ввода, а `joint` горит с загрузки карты ({ДИЗ}).
    /// Оставлен сценарию харнесса (`expect grid`). За швом больше НЕТ состояния, пока его никто не вернул, упасть он не может: «L сетку не меняет» держится отсутствием ветки ввода. Смысл — единственная точка чтения видимости сетки: возврат выключателя вновь делает сценарий осмысленным.
    /// Липкий бит конусной подсистемы (кнопка 9) — [`Sighting::zones_sticky`].
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_grid_overlay_visible(&self) -> bool {
        let _ = self; // слои неотключаемы — ответ не зависит от состояния сцены
        true
    }

    /// Диагностика «в верхнем городе нет ни зелёных ни красных хексов»: сколько гексов несёт КАЖДЫЙ тактический слой этого кадра — `(path, front, joint, land)`; те же числа, что рисует [`super::grid_pass::GridPass::stats`] (счёт до GPU), но без устройства.
    /// ⚠️ Снимок ИЗМЕНЯЕТ сцену (`grid_overlay_layers` строит/инвалидирует кэш якоря), поэтому шов на `&mut self`.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_grid_layer_counts(&mut self) -> [usize; 4] {
        let layers = self.grid_overlay_layers();
        [
            layers.path.len(),
            layers.front.len(),
            layers.joint.len(),
            layers.land.len(),
        ]
    }

    /// GPU-сторона тех же счётчиков — что `GpuLevel` ЗАЛИЛ и рисует последним кадром ([`GpuLevel::grid_stats`], `GridPass::stats`). `None` — кадра не было (gpu не поднят) или материалы меток не разрешились; `[0;4]` после кадра — пасс есть, слои пусты.
    /// Пара «логический счёт ≠ GPU-счёт» отделяет баг заполнения от бага проводки/рендера.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_gpu_grid_stats(&self) -> Option<[usize; 4]> {
        self.world.gpu.as_ref().map(|gpu| gpu.grid_stats())
    }
}
