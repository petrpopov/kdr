//! Отладочные доступы: мир, звук, читы, ИИ, скрипты.

use crate::level::scene::*;

impl GameScene {
    /// Test seam: что у схемы звучит ПРЯМО СЕЙЧАС по слоту арбитража
    /// `sub_444510` (`(образец, приоритет)`), либо `None` — банк свободен. Так проверяется
    /// перебивание без слуха и без микшера: на безголовой машине реплика «доигрывает мгновенно»,
    /// и слот живёт до ближайшего насоса кадра.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_voice_current(&self, scheme: &str) -> Option<(&str, i32)> {
        self.sound.voice_current(scheme)
    }

    /// `R5.6` тестовый шов: на каком слоте стоит пятёрка обхода хода ПРЯМО СЕЙЧАС
    /// ([`Self::player_turn_walk`]), либо `None` — обход исчерпан.
    ///
    /// Шов, а не поле наружу: сам курсор — значение, и отдай его целиком, вызывающий мог бы
    /// шагать им по чужому реестру.
    #[must_use]
    pub fn debug_player_turn_walk(&self) -> Option<usize> {
        self.player_turn_walk.slot()
    }

    /// test/capture seam: the message pane's current contents, oldest first.
    #[must_use]
    pub fn debug_messages(&self) -> &[String] {
        &self.messages
    }

    /// Тестовый шов: пустая утопленная лента с прижатым скроллом — стартовое состояние для
    /// проверок окна/размера/скролла, каким его видит только что построенный уровень (загрузочные
    /// события сюжета могли уже что-то напечатать и поднять ленту).
    #[doc(hidden)]
    pub fn debug_clear_messages(&mut self) {
        self.messages.clear();
        self.message_scroll = 0;
        self.message_extent = MessageExtent::Hidden;
        self.message_extent_anim = 0.0;
    }

    /// Тестовый шов: окно ленты, какое рисует HUD — те же строки, что
    /// [`Self::hud_state`].messages, без сборки полного состояния.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_message_window(&self) -> &[String] {
        self.message_window()
    }

    /// Тестовый шов: текущая ступень выдвижения ленты (`sub_463200`/`sub_56E350`).
    #[doc(hidden)]
    #[must_use]
    pub fn debug_message_extent(&self) -> &'static str {
        match self.message_extent {
            MessageExtent::Hidden => "hidden",
            MessageExtent::Half => "half",
            MessageExtent::Open => "open",
        }
    }

    /// Тестовый шов: текущая ВИДИМАЯ высота ленты в пикселях — кадр полёта `sub_467620`.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_message_extent_px(&self) -> i32 {
        self.message_extent_anim.round() as i32
    }

    /// `R5f` test seam: кому ушла последняя рассылка реплик отряда
    /// ([`Self::teammate_broadcast`]).
    #[doc(hidden)]
    #[must_use]
    pub fn debug_teammate_broadcast(&self) -> &[usize] {
        &self.teammate_broadcast
    }

    /// Test seam: живое состояние опыта тела `(уровень, опыт, очки, мораль)`.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_body_experience(
        &self,
        number: usize,
    ) -> Option<crate::logic::experience::Experience> {
        self.try_body(number)
            .and_then(|placement| placement.experience)
    }

    /// Test seam: снимок реестра знаний — `(архив, sys_name, маска)` всех трёх
    /// архивов в порядке узлов (`nodes[0]` — свежайшая). Потребитель database-тракта
    /// ([`Self::apply_object_use`]) и сценарии, дающие `give(database_XX)`.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_handbook_records(&self) -> Vec<(String, String, u32)> {
        use crate::logic::handbook::Side;
        let mut records = Vec::new();
        for (side_name, side) in [
            ("forces", Side::Forces),
            ("things", Side::Things),
            ("entities", Side::Entities),
        ] {
            for node in self.handbook.archive(side).nodes() {
                records.push((side_name.to_owned(), node.sys_name.clone(), node.type_mask));
            }
        }
        records
    }

    /// Test seam: номера живых тел карты — выбрать существующего жителя
    /// (freezone/redhot не имеют строк спавна без фазы, `debug_spawn_at` там молчит).
    #[doc(hidden)]
    #[must_use]
    pub fn debug_body_numbers(&self) -> Vec<usize> {
        self.body_numbers().collect()
    }

    /// Test seam: позиция тела (мир).
    #[doc(hidden)]
    #[must_use]
    pub fn debug_body_position(&self, number: usize) -> Option<[f32; 3]> {
        self.try_body(number).map(|placement| placement.position)
    }

    /// Test seam: `(имя, low, high)` всех kind-4 кандидатов пика — use-объекты
    /// с их AABB, тем же сбором, что в [`Self::update_cursor_pick`].
    #[doc(hidden)]
    #[must_use]
    pub fn debug_use_objects_with_aabb(&self) -> Vec<(String, [f32; 3], [f32; 3])> {
        self.level_objects
            .iter()
            .enumerate()
            .filter(|(_, object)| object.is_usable())
            .filter_map(|(index, object)| {
                let low_high = object.box_aabb()?;
                Some((format!("{}#{}", object.name, index), low_high.0, low_high.1))
            })
            .collect()
    }

    /// Test seam: sys_name тела — адресат `debug_give_set_to` по номеру.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_body_sys_name(&self, number: usize) -> Option<String> {
        self.try_body(number)
            .map(|placement| placement.sys_name.clone())
    }

    /// Test seam: клетки имени в реестре проходимости — тем же вопросом,
    /// которым живёт подход к объекту ([`Self::object_use_goal`]).
    #[doc(hidden)]
    #[must_use]
    pub fn debug_door_cells(&self, name: &str) -> Option<Vec<(usize, usize)>> {
        let cells = self.doors.cells().cells(name);
        (!cells.is_empty()).then(|| cells.to_vec())
    }

    /// Test seam: имя в реестре проходимости на гексе (`Doors::object_on_cell`).
    #[doc(hidden)]
    #[must_use]
    pub fn debug_object_on_cell(&self, x: usize, y: usize) -> Option<String> {
        self.doors.object_on_cell(x, y).map(str::to_owned)
    }

    /// п.12-хвост (а) test seam: имена всех дверей реестра — зонд ищет дверь со сменой
    /// видимости через проём.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_door_names(&self) -> Vec<String> {
        self.doors.cells().names().map(str::to_owned).collect()
    }

    /// п.12-хвост (а) test seam: вскрыть дверь взрывным путём `ForceOpen`
    /// (`doors::Doors::force_open` ≙ `sub_4368E0`) — тот же тракт, каким destruct открывает
    /// `depot01a`: рёбра пишутся открытыми, створка выбывает из зрения (`forced`), фаза
    /// остаётся. Возвращает `false`, если имени нет или дверь уже вскрыта.
    #[doc(hidden)]
    pub fn debug_force_door_open(&mut self, name: &str) -> bool {
        let Some(grid) = self.sealed_grid.as_mut() else {
            return false;
        };
        self.doors.force_open(name, grid.door_edges_mut())
    }

    /// Test seam: слоты инвентаря тела, несущие `key(<имя>)` — проверка,
    /// что `give(troy_key)` сел в рюкзак ключом и что вскрытие его потратило.
    #[doc(hidden)]
    #[must_use]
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

    /// `N1f` test seam: сколько стратегий гибели уже отработало, когда кампании сказали о смерти.
    ///
    /// `Some(n)` меньше [`Self::debug_death_strategies_run`] ⇒ оповещение ушло ДО стратегии этой
    /// смерти, как у оригинала. Равенство ⇒ оповещение переехало ЗА неё. Адреса — в доке
    /// [`Self::campaign_hears_a_death`]; здесь их нет нарочно, шов не переносит ничего.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_death_notice_after_strategies(&self) -> Option<usize> {
        self.death_notice_after_strategies
    }

    /// `N1f` test seam: сколько раз за жизнь сцены отработала стратегия гибели.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_death_strategies_run(&self) -> usize {
        self.death_strategies_run
    }

    /// `N1` test seam: забрать накопленные рассылки обеих шин по порядку, старейшая первой,
    /// опустошив журнал.
    ///
    /// Рассылка попадает сюда и тогда, когда подписчиков не нашлось: у порта коды `5` и `6` пока
    /// не слушает никто, и без этой записи их порядок был бы ненаблюдаем, а «оповещения нет вовсе»
    /// не отличалось бы от «оповещение ушло в пустоту».
    ///
    /// ⛔ `N1f`: журнал именно ЗАБИРАЕТСЯ, а не читается на месте.
    /// Нужен потому, что журнал — КОЛЬЦО на [`BUS_LOG_DEPTH`] записей: проверка, которая крутит
    /// два десятка кадров и потом читает журнал целиком, зависит от того, сколько рассылок успело
    /// пройти за эти кадры. Всякая будущая рассылка в тике вытеснила бы искомую запись, и такая
    /// проверка покраснела бы по причине, к её предмету отношения не имеющей. Забирая журнал
    /// каждый кадр, проверка от глубины кольца не зависит вовсе.
    #[doc(hidden)]
    pub fn debug_drain_bus_log(&mut self) -> Vec<BusDispatch> {
        self.bus_log.drain(..).collect()
    }

    /// Забрать накопленные события трассы по порядку, старейшее первым, опустошив журнал —
    /// по образцу [`Self::debug_drain_bus_log`]. Прогонщик дренит журнал КАЖДЫЙ шаг сценария,
    /// поэтому от [`TRACE_DEPTH`] не зависит.
    #[doc(hidden)]
    pub fn debug_drain_trace(&mut self) -> Vec<TraceEvent> {
        self.trace.drain(..).collect()
    }

    /// Снимок мира для headless-прогона: тела, камера, ход, экран. Публичного `&self`-шва
    /// иначе нет: [`Self::bodies`] и [`Self::camera`] дают сырьё, но словарь «тело → цель ИИ»
    /// и гекс под камерой собираются только здесь.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_snapshot(&self) -> WorldSnapshot {
        let bodies = self
            .body_numbers()
            .filter_map(|number| {
                let placement = self.try_body(number)?;
                let (hp, max_hp) = match placement.health {
                    Some(health) => (Some(health.current), Some(health.max)),
                    None => (None, None),
                };
                // Цель ИИ в снимке — ТОТ ЖЕ ответ, что видит машина тела: своя цель,
                // а при пустой своей — доклад группы ([`Self::sense`]'s `target`). Живое
                // зрение ([`Self::ai_target_for`]) одно дало бы «далёкий боец без цели»,
                // хотя группа его целью накормила.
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
        let camera = self.camera.position();
        WorldSnapshot {
            bodies,
            camera_position: camera.into(),
            camera_pivot: self.camera.pivot().into(),
            camera_flight_target: self.camera.flight_target().map(|target| target.to_array()),
            camera_hex: self
                .grid
                .as_ref()
                .and_then(|grid| grid.world_to_hex(camera[0], camera[1])),
            camera_pivot_hex: {
                let pivot = self.camera.pivot();
                self.grid
                    .as_ref()
                    .and_then(|grid| grid.world_to_hex(pivot.x, pivot.y))
            },
            turn_side: self.current_turn_side().map(|side| match side {
                turn::Side::Player => "player",
                turn::Side::Enemy => "enemy",
                turn::Side::Civilian => "civilian",
            }),
            screen: self.current_screen(),
            selected: self.selected,
            tick: self.trace_tick,
            seconds: self.clock_seconds,
        }
    }

    /// Шов headless-прогона: задать размер кадра БЕЗ настоящей отрисовки. В живом окне
    /// [`Self::frame_size`] пишет только [`Self::render`], а клику вне окна нечего
    /// анпроецировать; прогонщик поднимает размер тем же правилом, что и рендер —
    /// «изменилось ⇒ [`Self::cursor_pick_dirty`]». Масштаб интерфейса не трогает (то есть
    /// дефолт `1`): см. [`Self::debug_set_frame_size_scaled`].
    #[doc(hidden)]
    pub fn debug_set_frame_size(&mut self, width: u32, height: u32) {
        self.debug_set_frame_size_scaled(width, height, 1);
    }

    /// HiDPI-вариант того же шва: размер ФИЗИЧЕСКОГО кадра плюс ЦЕЛЫЙ масштаб интерфейса
    /// ([`Self::ui_scale`]) — тот же вход, что у живого кадра ([`GpuFrame::scale_factor`] →
    /// [`skin_ui::scene::GpuFrame::whole_ui_scale`], но цельным числом, чтобы тест задавал
    /// ровно то, что проверяет). Всё, что читает [`Self::ui_canvas`], видит физику ÷ масштаб.
    #[doc(hidden)]
    pub fn debug_set_frame_size_scaled(&mut self, width: u32, height: u32, ui_scale: u32) {
        let size = (width, height);
        if size != self.frame_size {
            self.frame_size = size;
            self.cursor_pick_dirty = true;
        }
        // Тот же инвариант смены множителя, что у [`Self::set_ui_scale`], без его
        // входа-дроби: тест задаёт целое.
        if self.ui_scale != ui_scale.max(1) {
            self.ui_scale = ui_scale.max(1);
            self.cursor_pick_dirty = true;
        }
    }

    /// Режим «бога» headless-прогона: тела команды `team` (или одно тело `number`, если
    /// он назван) перестают умирать от пуль — ОЗ зажимается на `1`. В оригинале такого
    /// режима нет; это отладочный шов порта в том же ряду, что `-sandbox` и `-possess-any`.
    /// Пишется только сюда, читается в [`Self::apply_bullet_arrival`].
    #[doc(hidden)]
    pub fn debug_god_mode(&mut self, team: Option<&str>, number: Option<usize>, on: bool) {
        match (team, number) {
            (Some(team), _) => {
                if on {
                    self.god_teams.insert(team.to_owned());
                } else {
                    self.god_teams.remove(team);
                }
            }
            (None, Some(number)) => {
                if on {
                    self.god_bodies.insert(number);
                } else {
                    self.god_bodies.remove(&number);
                }
            }
            (None, None) => {}
        }
    }

    /// чит-клавиша `Q`: тумблер неуязвимости ВСЕЙ команды игрока. Тот же
    /// [`Self::god_teams`], что у `sandbox god player on|off`, — одна дверь, два входа;
    /// возвращает НОВОЕ состояние для отладочного вывода.
    ///
    /// Читается множество только в [`Self::apply_bullet_arrival`] (зажим урона на 1 ОЗ),
    /// поэтому выключенное состояние обычного пути не меняет вовсе.
    #[doc(hidden)]
    pub fn debug_god_squad_toggle(&mut self) -> bool {
        let on = !self.god_teams.contains(squad::PLAYER_TEAM);
        self.debug_god_mode(Some(squad::PLAYER_TEAM), None, on);
        on
    }

    /// чит-клавиша `A`: живым бойцам отряда (`team == player`, не `is_gone`,
    /// есть пул здоровья, не мёртв) записать `current = current_cheat` ПОВЕРХ родного
    /// клампа `0..=max` — 999 «запасом сверху». Максимум не трогается; штрафы
    /// характеристик синхронизируются тем же вызовом, каким их двигает аптечка
    /// (`treatment::treat`), — инвариант «штраф переезжает с каждым изменением здоровья».
    /// Возвращает, скольких бойцов задело.
    ///
    /// ⚠️ Обход клампа живёт ТОЛЬКО здесь: обычный путь (`Health::apply_delta`,
    /// [`Self::debug_set_body_health`]) не тронут, и ЛЮБОЕ следующее изменение здоровья
    /// зажмёт пул обратно в `0..=max` — первое же попадание снимает запас до родного
    /// максимума. Спека — `docs/superpowers/specs/2026-09-04-kdr75-window-cheats.md` §4.2.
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
            // 05.09, по живому логу владельца: первая же пуля зажимала запас
            // 999 обратно до родного максимума (`HIT … hp 999 -> 20`) — потолок
            // поднимается вместе с запасом, иначе чит не виден. Родной максимум
            // возвращается перезагрузкой карты (данные) — для чит-режима приемлемо.
            let after = crate::logic::health::Health {
                current: current_cheat,
                max: before.max.max(current_cheat),
            };
            let Some(body) = self.try_body_mut(number) else {
                continue;
            };
            body.stat_penalties
                .after_health_change(current_cheat - before.current, after);
            body.health = Some(after);
            // п.24 аудита: полное здоровье — каналы ровно записи (`sub_526BE0`).
            self.wound_channels_after_health_change(number, current_cheat - before.current, after);
            touched += 1;
        }
        touched
    }

    /// чит-клавиша `O`: живым бойцам отряда С БАЛАНСОМ ОД записать
    /// `current_mp = mp_cheat` — та же дверь, что `sandbox mp`
    /// ([`Self::debug_set_current_mp`]), плюс сброс кеша оверлея бюджета тем же приёмом,
    /// каким его сбрасывает [`Self::begin_side_turn`]. Возвращает, скольких бойцов задело.
    ///
    /// Значение живёт до конца хода: [`Self::begin_side_turn`] переписывает баланс
    /// присваиванием из родного снимка (`turn::mp_restore`), чит его не трогает.
    #[doc(hidden)]
    pub fn debug_cheat_squad_mp(&mut self, mp_cheat: i32) -> usize {
        let targets: Vec<usize> = self
            .body_numbers()
            .filter(|&number| {
                self.try_body(number).is_some_and(|body| {
                    body.team == squad::PLAYER_TEAM && !body.is_gone() && body.current_mp.is_some()
                })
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
            // Кольцо хода рисуется по кешу, построенному против прежнего баланса, — гасим
            // так же, как начало хода, иначе 999 не увидит даже сам владелец.
            self.anchored_overlay = None;
            self.grid_overlay_dirty = true;
        }
        touched
    }

    /// чит-клавиша `D`: тестовый шов пути `cheats.txt`
    /// ([`Self::cheat_give_items`]). `None` возвращает поведение живой игры — файл в
    /// рабочем каталоге процесса; у окна писателя нет, шов нужен проверкам с временным
    /// файлом, чтобы не писать в каталог запуска.
    #[doc(hidden)]
    pub fn debug_set_cheats_path(&mut self, path: Option<std::path::PathBuf>) {
        self.cheats_path = path;
    }

    /// Шов headless-прогона: телепортировать тело на гекс — позиция из центра гекса той
    /// же сетки, [`PopulationPlacement::hex`] перезаписывается вместе с ней. Оверлеи, живущие
    /// на старом месте тела, сбрасываются тем же способом, каким их сбрасывает конец ходьбы.
    /// Содержимое гекса не проверяется: это sandbox-шов, а не игра.
    #[doc(hidden)]
    pub fn debug_teleport_body(&mut self, number: usize, hex: usize) -> bool {
        let Some(center) = self.grid.as_ref().and_then(|grid| grid.hexes.get(hex)) else {
            return false;
        };
        let center = center.center;
        let Some(placement) = self.try_body_mut(number) else {
            return false;
        };
        placement.hex = hex;
        placement.position = center;
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
        self.cursor_pick_dirty = true;
        true
    }

    /// Шов headless-прогона: заспавнить тело `sys_id` и посадить его на `hex` — тот же
    /// [`Self::script_spawn`], что зовёт скриптовый `spawnz`, плюс телепорт выше. `0` —
    /// имя не разродилось телом (диагностику уже напечатал [`Self::script_spawn`]).
    ///
    /// Возвращаемый номер — номер НОВОГО тела в реестре сцены. Прежде шов возвращал
    /// значение [`Self::script_spawn`] НАРУЖУ — а тот отвечает, СКОЛЬКО тел посажено, — и
    /// телепортировал тело #1 к чужому `hex`: на china_town шов двигал патрульный дрон вместо
    /// свежего штурмовика. Номер нового тела здесь честно вычисляется разностью реестра до/после.
    #[doc(hidden)]
    pub fn debug_spawn_at(&mut self, sys_id: &str, hex: usize) -> usize {
        let before: std::collections::BTreeSet<usize> = self.body_numbers().collect();
        let placed = self.script_spawn(sys_id);
        if placed == 0 {
            return 0;
        }
        let Some(number) = self.body_numbers().find(|number| !before.contains(number)) else {
            eprintln!(
                "kdr level {}: spawnz({sys_id}) seated {placed} body(ies) but the registry grew \
                 by none -- nothing to teleport",
                self.level_name
            );
            return 0;
        };
        self.debug_teleport_body(number, hex);
        number
    }

    /// Шов headless-прогона: поставить тело ВПЛОТНУЮ к другому — позиция `друг + 1.0`
    /// по X, та же геометрия «в упор, внутри внутреннего радиуса обзора», которой тесты
    /// зрения ([`Self::sees_any_matching`]) проверяют видимость без надежды на конус
    /// и стены соседнего гекса. [`PopulationPlacement::hex`] НЕ трогается — вопрос
    /// видимости отвечает по [`PopulationPlacement::position`].
    #[doc(hidden)]
    pub fn debug_teleport_body_beside(&mut self, number: usize, other: usize) -> bool {
        let Some(here) = self.try_body(other).map(|placement| placement.position) else {
            return false;
        };
        let Some(placement) = self.try_body_mut(number) else {
            return false;
        };
        placement.position = [here[0] + 1.0, here[1], here[2]];
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
        self.cursor_pick_dirty = true;
        true
    }

    /// Шов headless-прогона: сменить отношение двух фракций — тот же [`Self::set_alignment`],
    /// что зовёт скриптовый `alignment`, с его событиями и рассылками.
    #[doc(hidden)]
    pub fn debug_set_relation(&mut self, a: &str, b: &str, relation: alignment::Relation) {
        crate::logic::pol::world::ScriptWorld::set_alignment(self, a, b, relation);
    }

    /// Шов headless-прогона: прочитать отношение `a` к `b` из ЖИВОЙ таблицы уровня. Парный к
    /// [`Self::debug_set_relation`]: без него проверка видит только писателя, но не то, что
    /// пережило перечитывание `alignment.txt` на входе в уровень
    /// ([`Self::replay_alignment_overrides`]). Самого вопроса оригинала «враждебны ли» этот шов
    /// не переносит — боевая стойка и враждебность читают таблицу через
    /// [`Self::is_hostile_to_player`] и [`Self::hostile_between`], там же их разбор.
    ///
    /// Фракции-движок: читатель РАНТАЙМ-контейнеров (`EnemyDetector`, `sub_575330`) —
    /// с 2026-09-23 вражда «убил члена фракции» живёт в СТАТИЧЕСКОЙ таблице (имя↔имя,
    /// `docs/audit/recon-faction-relations-model.md`), а контейнеры остаются для
    /// без-контекстных сущностей и сейв-кусочка `logic_enemy_detector`: нейтральная
    /// статика всё равно должна спросить их, как парный запрос `sub_5767A0` оригинала.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_relation(&self, a: &str, b: &str) -> alignment::Relation {
        let static_relation = self.alignment.relation(a, b);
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

    /// Шов headless-прогона: заморозить ИИ — тот же пин небоевого режима, что ставит
    /// `-sandbox` ([`Self::debug_pin_combat_mode`]): без боевого режима кольцо ходов держит
    /// ход за игроком и компьютерные стороны не думают. `false` возвращает решение зрению.
    #[doc(hidden)]
    pub fn debug_freeze_ai(&mut self, on: bool) {
        self.debug_pin_combat_mode(if on { Some(false) } else { None });
    }

    /// Шов headless-прогона: обзор торговли — `(торговец, товаров на прилавке, монет у
    /// выбранного бойца)`. `None` — торговля не открыта. Дешёвый способ сценарию проверить,
    /// что клик «buy» правда списал монеты.
    #[doc(hidden)]
    pub fn debug_trade_overview(&self) -> Option<(usize, usize, i32)> {
        Some((
            self.trade_partner()?,
            self.trade_counter.len(),
            self.purse.amount(),
        ))
    }

    /// Шов headless-прогона: сколько товаров у ТЕКУЩЕЙ вкладки списка покупки
    /// ([`Self::trade_tab_stock`]) и какой из них выбран. `(0, None)` — вкладка пуста.
    #[doc(hidden)]
    pub fn debug_trade_tab_stock(&self) -> (usize, Option<usize>) {
        let stock = self.trade_tab_stock().len();
        let selected = (self.screen_page < TRADE_TABS.len()).then_some(self.trade_selected);
        (stock, selected)
    }

    /// Шов headless-прогона: открыть торговлю с КОНКРЕТНЫМ телом — тот же
    /// [`Self::open_trade_with`], что зовёт визитор торговца. Диагностика сценариев:
    /// у торговца без товара прилавок откроется пустым.
    #[doc(hidden)]
    pub fn debug_open_trade_with(&mut self, trader: usize) {
        self.open_trade_with(trader);
    }

    /// **порт-онли шов чтения.** Раскладка торговли — та же
    /// [`Self::trade_layout`], которую строит каждый кадр; зеркально
    /// [`Self::debug_inventory_layout`]: parity-тестам D22 нужно кликом вести
    /// предмет из `S_BACKPACK` на `S_TRADE` НАСТОЯЩИМ путём [`Self::click_trade_slot`].
    #[doc(hidden)]
    #[must_use]
    pub fn debug_trade_layout(&mut self) -> Option<crate::logic::slot_view::SlotLayout> {
        self.ensure_trade_slot_table();
        self.trade_layout()
    }

    /// **порт-онли шов ввода.** Клик по сетке торговли — тот же
    /// [`Self::click_trade_slot`], на который маршрут [`Self::screen_click`] уводит клик,
    /// промахнувшийся по виджетам `TradeScreen` (`None if name == "TradeScreen"`).
    #[doc(hidden)]
    pub fn debug_click_trade_slot(&mut self, x: i32, y: i32) {
        self.click_trade_slot(x, y);
    }

    /// **порт-онли шов чтения.** Что лежит на ПРИЛАВКЕ — по одному
    /// [`carried_description`] на лот (D22: лоты — настоящие экземпляры).
    #[doc(hidden)]
    #[must_use]
    pub fn debug_trade_counter_descriptions(&self) -> Vec<String> {
        self.trade_counter
            .iter()
            .map(|lot| carried_description(&lot.item))
            .collect()
    }

    /// **порт-онли шов чтения.** Полка торговца `trader`
    /// ([`Body::stock`], с этой волны — экземпляры): по одному [`carried_description`] на
    /// предмет. D22 проверяет ею, что проданное У торговца, а непроданное — нет. Номер
    /// тела — ЯВНО: шов обязан работать и после закрытия торговли, когда партнёр уже забыт
    /// (`587CC0(None)`).
    #[doc(hidden)]
    #[must_use]
    pub fn debug_trader_stock_descriptions(&self, trader: usize) -> Vec<String> {
        let Some(stock) = self.body_stock(trader) else {
            return Vec::new();
        };
        stock.iter().map(carried_description).collect()
    }

    /// **порт-онли шов чтения.** Какой товар списка покупки выделен
    /// сейчас — `sys_name` НАСТОЯЩЕГО экземпляра полки ([`Self::trade_selected_item`]).
    #[doc(hidden)]
    #[must_use]
    pub fn debug_trade_selected_description(&self) -> Option<String> {
        let item = self.trade_selected_item()?;
        Some(item.sys_name().unwrap_or("info").to_owned())
    }

    /// **порт-онли шов записи.** Кошелёк отряда — то же
    /// [`crate::logic::trade::Purse::set`], каким пишет игра; нужен parity-тесту D22,
    /// чтобы пережить гейт «денег не хватает» выкупа. Зеркально
    /// [`Self::debug_set_current_mp`].
    #[doc(hidden)]
    pub fn debug_set_money(&mut self, amount: i32) {
        self.purse.set(amount);
    }

    /// Шов headless-прогона: строка открытого окна реплики ([`Self::say_line`]) — «диалог
    /// открылся» для сценариев.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_say_line(&self) -> Option<&str> {
        self.say_line()
    }

    /// Шов headless-прогона: видим ли виджет открытого экрана (диагностика кликов:
    /// hit_test невидимые виджеты не находит).
    #[doc(hidden)]
    pub fn debug_screen_widget_visible(&self, screen: &str, widget: &str) -> Option<bool> {
        self.in_game_screens
            .get(screen)?
            .widget(widget)
            .map(|found| found.visible)
    }

    /// Шов headless-прогона: что видит пик под курсором после пересчёта менеджера при
    /// кадре `width × height` — строкой «body N» / «hex N» / «nothing». Диагностика клика:
    /// сценарий с кликом мимо видит ЧТО именно было под курсором.
    #[doc(hidden)]
    pub fn debug_cursor_pick_note(&mut self, width: i32, height: i32) -> String {
        let (manager, kind) = self.debug_cursor_over_pick(width, height);
        let pick = match &self.cursor_pick {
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
            "{pick}; manager={manager:?} kind={kind:?} locked={} turn={} cursor={:?} frame={:?} \
             armed={:?}",
            self.player_input_locked(),
            self.player_side_has_the_turn(),
            self.cursor_screen,
            self.frame_size,
            self.armed_screen_button,
        )
    }

    /// `N1f` test seam: счётчик вложенности рассылки на шине тела (`сущность+0x1C`).
    ///
    /// Вне рассылки он обязан быть `0`. Взведённый счётчик у живого тела значит, что рассылка
    /// началась и не кончилась, — а тогда уборка занулённых узлов не сработает больше никогда
    /// ([`crate::logic::observers::ObserverBus::finish_dispatch`]).
    #[doc(hidden)]
    #[must_use]
    pub fn debug_entity_bus_depth(&self, number: usize) -> Option<i32> {
        self.entities.payload(number).map(|body| body.bus.depth())
    }

    /// `N1` test seam: коды, на которые подписан наблюдатель на шине тела.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_entity_bus_codes(&self, number: usize, observer: ObserverId) -> Vec<u16> {
        self.entities.payload(number).map_or_else(Vec::new, |body| {
            body.bus
                .codes_of(observer)
                .into_iter()
                .map(EntityEvent::raw)
                .collect()
        })
    }

    /// ⛔ **`N2` seam ВМЕСТО живой двери: у порта нет активности перевозки.**
    ///
    /// Само поведение и его адреса — в доке [`Self::board_carrier`]; чем именно порт не располагает
    /// (активностью перевозки, у которой не найдено конструктора и не установлено, кто пишет её
    /// срок), разобрано в
    /// `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`, раздел «Носитель и пассажиры», и в
    /// `docs/backlog.md`, долги `N2`. **Адреса здесь нарочно не повторены**: цитата в шве заводит в
    /// реестре соответствий запись без вызывающих (`HANDOFF.md`, инвариант 4), а у самой посадки
    /// вызывающий — вот этот шов, и её запись честная.
    ///
    /// ⇒ посадка отдаётся сюда тем же приёмом и по той же причине, что [`Self::debug_kill_body`]
    /// стоит вместо скриптового «убить сущность по системному имени». Вопрос вынесен координатору.
    #[doc(hidden)]
    pub fn debug_board_carrier(&mut self, carrier: usize, passenger: usize) -> bool {
        self.board_carrier(carrier, passenger)
    }

    /// Test seam: провести КЛИК посадки над ТЕКУЩИМ пиком — [`Self::board_at_cursor`]
    /// целиком, включая гейты цены/дальности/места. Нужен потому, что живой клик проходит через
    /// селектор курсора, чей `hostile`-вопрос может увести менеджер от `Shipment` на враждебной
    /// цели, а эти проверки — про гейты, а не про селектор. Баланс очков хода тест ставит
    /// существующим швом [`Self::debug_set_current_mp`].
    #[doc(hidden)]
    pub fn debug_board_at_cursor(&mut self) {
        self.refresh_cursor_pick_if_dirty();
        self.board_at_cursor()
    }

    /// `N2` test seam: высадить всех — см. док [`Self::drop_all_passengers`], там же адреса.
    ///
    /// Живой вызывающий у той функции есть ([`AiWorld::bus_drop_passengers`]), но недостижим без
    /// маршрута; здесь та же функция без автобуса. Адрес не повторён — см. док соседнего шва.
    #[doc(hidden)]
    pub fn debug_drop_all_passengers(&mut self, carrier: usize) -> bool {
        self.drop_all_passengers(carrier)
    }

    /// `N2` test seam: сколько бойцов отряда игрока сидит в носителе ≙ `узел сцены+0x38`.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_player_aboard(&self, number: usize) -> u32 {
        self.entities
            .payload(number)
            .map_or(0, |body| body.player_aboard)
    }

    /// `N2` test seam: [`Self::carrier_of`].
    #[doc(hidden)]
    #[must_use]
    pub fn debug_body_carrier(&self, number: usize) -> Option<usize> {
        self.carrier_of(number)
    }

    /// `N2` test seam: [`Self::crew_count_of`].
    #[doc(hidden)]
    #[must_use]
    pub fn debug_crew_count(&self, number: usize) -> u32 {
        self.crew_count_of(number)
    }

    /// `N2` test seam: [`Self::driver_of`].
    #[doc(hidden)]
    #[must_use]
    pub fn debug_driver_of(&self, number: usize) -> Option<usize> {
        self.driver_of(number)
    }

    /// Test seam: the death path with a chosen killer — [`Self::retire_dead_body`] without a
    /// bullet or a grenade to carry it.
    ///
    /// The two live callers are the shot pipeline and the blast pipeline, and both need a loaded
    /// weapon, a target in range and a roll that goes the right way before a body dies at all. An
    /// integration test that wants to measure WHOSE kill it was needs neither: it needs real
    /// placements with their real `team` strings, which is what this hands the real function.
    pub fn debug_kill_body(&mut self, index: usize, killer: Option<usize>) {
        self.retire_dead_body(index, false, killer);
    }

    /// п.31 аудита (§A8) test seam: то же, но «разорвало на части» — ветка A
    /// `sub_5832E0` (бит сущности `0x200000`, ставит повреждатель `sub_584D60` при уроне
    /// выше порога) проверяется без подбора оружия с таким уроном.
    #[doc(hidden)]
    pub fn debug_kill_body_torn_apart(&mut self, index: usize, killer: Option<usize>) {
        self.retire_dead_body(index, true, killer);
    }

    /// п.31 аудита (§A8) test seam: событие-взрыв `sub_5BAF80` (`1`) — тот же вызов,
    /// которым пуля ([`Self::apply_bullet_arrival`]) и детонация
    /// ([`Self::detonate_grenade`]) кормят `ShootSndPlayer`. Плазменного боеприпаса на
    /// стоковых картах в руках у отряда нет, а строка «saw termoplasma exlosion» обязана
    /// быть проверяемой.
    #[doc(hidden)]
    pub fn debug_explosion_voice(
        &mut self,
        shooter: usize,
        hit_target: Option<usize>,
        effect: &str,
    ) {
        self.shoot_snd_player_explosion(shooter, hit_target, effect);
    }

    /// `R4c` test seam: подменить телу стратегию гибели
    /// ([`crate::logic::death::DeathStrategy`]).
    ///
    /// ⛔ **Игровой двери сюда нет, и это названо в доке самой стратегии, а не спрятано здесь.**
    /// Единственная стратегия, которая отказывается отдавать слот, у оригинала ставится ПОДМЕНОЙ
    /// на живой сущности, по ключевым словам поведения из данных уровня, — а какому ключевому
    /// слову она соответствует, разведкой не установлено. Выбрать писателя значило бы решить за
    /// разведку. Пока писателя нет, проверить перенос механизма можно только отсюда: без этого шва
    /// ветка «стратегия отказала» была бы недостижима, и обе мутации — «всегда удалять» и
    /// «никогда не удалять» — прошли бы зелёными на настоящей карте.
    ///
    /// Тела с номером `number` может не быть — тогда подменять нечего.
    #[doc(hidden)]
    pub fn debug_set_death_strategy(
        &mut self,
        number: usize,
        strategy: crate::logic::death::DeathStrategy,
    ) {
        if let Some(body) = self.entities.payload_mut(number) {
            body.death_strategy = strategy;
        }
    }

    /// `R4d` test/capture seam: ровно тот список пушей места, который получит СЛЕДУЮЩАЯ
    /// пересборка уровня ([`Self::all_body_transforms`]), в номерах РИСУЕМЫХ тел.
    ///
    /// ⛔ Существует потому, что дом трупа проверялся до сих пор мимо отбора:
    /// [`Self::debug_corpse_display`] и [`Self::debug_corpse_numbers`] читают дом напрямую, а из
    /// пушей труп выпадал молча ([`Self::orphaned_corpses`], разбор дефекта). Спрашивать надо то,
    /// что уедет в рендер.
    #[must_use]
    pub fn debug_rebuild_transforms(&self) -> Vec<(usize, [f32; 3], f32)> {
        self.all_body_transforms()
    }

    /// `R4b`: сколько трупов лежит на карте, и под какими номерами они лежали при жизни —
    /// шов для проверок, потому что у дома трупа своего видимого следствия пока нет.
    #[must_use]
    pub fn debug_corpse_numbers(&self) -> Vec<usize> {
        self.corpses
            .iter()
            .map(crate::logic::death::Corpse::was_number)
            .collect()
    }

    /// `R4b` шов проверок: показ трупа, лёгшего под номером `number`, — [`CorpseFacts`].
    ///
    /// Отдаётся шестёркой, а не самим [`CorpseDisplay`]: тип приватный (в нём лежат клипы уровня),
    /// а проверке нужно ровно то, что дом обязан нести. Несколько трупов под одним номером —
    /// законно ([`crate::logic::death::Corpses`]), выдаются в порядке гибели.
    #[must_use]
    pub fn debug_corpse_display(&self, number: usize) -> Vec<CorpseFacts> {
        self.corpses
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

    /// M11-fix test/capture seam: the level's registry of dropped loot
    /// ([`Self::world_drops`]).
    #[must_use]
    pub fn debug_world_drops(&self) -> &crate::logic::death::WorldDrops<carried::Carried> {
        &self.world_drops
    }

    /// test/capture seam: положить предмет на пол в ТОЧКУ `position` — номер
    /// записи реестра. Тот же [`crate::logic::death::WorldDrops::add`], что зовут
    /// смерть и дроп с рук (адрес склада процитирован на самом типе). Для проверок
    /// радиуса полки, где важно расстояние до сантиметров: естественные пути (смерть,
    /// дроп с рук) рассыпают вокруг центра гекса и не достают до границы радиуса 2.0.
    #[doc(hidden)]
    pub fn debug_add_world_drop(&mut self, item: carried::Carried, position: [f32; 3]) -> usize {
        self.world_drops.add(item, position)
    }

    /// test/capture seam: описание КАЖДОГО предмета на полу — для условия
    /// `ground <подстрока> count>=<n>` харнесса. Описание — то же имя, которым предмет
    /// называет себя в голове: `money(1000)`, `key(picklock)`, либо `sys_name` записи
    /// таблиц (`penta2_normal`, …), `info` для записок.
    #[must_use]
    pub fn debug_ground_descriptions(&self) -> Vec<String> {
        self.world_drops
            .iter()
            .map(|(_, ground)| carried_description(&ground.item))
            .collect()
    }

    /// test/capture seam: закрепить курсор над ТРУПОМ, лежащим под прежним
    /// номером `number` — зеркало [`Self::debug_set_cursor_body`] для `Pick::Body` по
    /// трупу: `(id = was_number, точка = позиция показа)` из дома трупов. Пиннинг
    /// заменяет луч камеры, которого у теста нет; настоящий луч по трупу гоняет
    /// харнесс-сценарий (`click world <гекс смерти>`). `None` — трупов под номером нет.
    #[doc(hidden)]
    pub fn debug_set_cursor_corpse(&mut self, number: usize) -> Option<[f32; 3]> {
        let point = self.corpses.of_number(number).last()?.display().position;
        self.cursor_pick_dirty = false;
        self.cursor_pick = Some(Pick::Body {
            id: number as u32,
            point,
            distance: 0.0,
        });
        Some(point)
    }

    /// test/capture seam: поднести предмет В РЮКЗАК живого тела — порт-онли
    /// выдача для проверок лута, тот же [`crate::logic::death::Inventory::insert`],
    /// каким `[ПСК sub_516F50]` кладёт вещи скрипты. Прецедент —
    /// [`Self::debug_give_set_to`]; деньги жертвы иначе в склад не положить
    /// (наборы `item_sets.txt` деньги ведут в кошелёк отряда, а не в слот).
    /// `false` — тела нет или рюкзак полон.
    #[doc(hidden)]
    pub fn debug_put_in_backpack(&mut self, number: usize, item: carried::Carried) -> bool {
        let Some(placement) = self.try_body_mut(number) else {
            return false;
        };
        placement
            .inventory
            .insert(crate::logic::death::Group::Backpack, item)
            .is_ok()
    }

    /// test/capture seam: описания предметов на ПОЛКЕ ТРУПА — те же имена,
    /// что у [`Self::debug_ground_descriptions`], для проверок и условия харнесса.
    /// Пусто без открытого окна: полку показывает только [`Self::corpse_shelf`], как у
    /// оригинала — `UsualGround` окна живёт, пока открыта его форма (`sub_550E90`).
    #[must_use]
    pub fn debug_corpse_shelf_items(&self) -> Vec<String> {
        let Some(shelf) = &self.corpse_shelf else {
            return Vec::new();
        };
        self.world_drops
            .iter()
            .filter(|(_, ground)| Self::within_ground_shelf_radius(shelf.center, ground.position))
            .map(|(_, ground)| carried_description(&ground.item))
            .collect()
    }

    /// test/capture seam: отложенный подход к трупу — `(боец, клетка трупа)`,
    /// по образцу [`Self::debug_pending_object_use`]. `None`, пока подход не идёт.
    #[must_use]
    pub fn debug_pending_corpse_use(&self) -> Option<(usize, usize)> {
        self.pending_corpse_use
            .as_ref()
            .map(|pending| (pending.actor, pending.goal_hex))
    }

    /// test/capture seam: описания предметов НА ПОЛКЕ активного окна-хранилища
    /// (`StoreBoxGround2`) — те же имена, что у [`Self::debug_ground_descriptions`], для
    /// условия `box <подстрока> count<N>` харнесса. Пусто без активного окна: полку
    /// показывает только [`Self::storebox_open`] (остаток без окна виден повторным
    /// вскрытием, как у оригинала -- синглтон `StoreBoxGround2` читает открыватель).
    #[must_use]
    pub fn debug_storebox_items(&self) -> Vec<String> {
        if !self.storebox_open {
            return Vec::new();
        }
        self.storebox.as_ref().map_or(Vec::new(), |state| {
            state.items.iter().map(carried_description).collect()
        })
    }

    /// test/capture seam: ключи КАЖДОЙ картинки НАРИСОВАННОГО кадра интерфейса —
    /// тот слой, который игрок и видит. Состояние (`world_drops`, [`Self::storebox`]) и видимость
    /// расходились на банкомате china_town: предмет лежит в хранилище, а на полке окна не
    /// нарисован (нет табличного футпринта — [`crate::logic::slots::footprint`] отвечал `None`,
    /// и [`crate::logic::slot_view::SlotLayout`] уводил предмет в overflow). Состояние при этом
    /// оставалось зелёным в [`Self::debug_storebox_items`] — ровно слепая зона, из-за которой
    /// дефект дошёл до владельца. Шов строит кадр тем же [`Self::interface_overlay`], что и
    /// [`GpuScene::render`], поэтому условие харнесса `picture` мерит ИМЕННО отрисованный слой.
    #[must_use]
    pub fn debug_interface_picture_keys(&mut self) -> Vec<String> {
        let (width, height) = self.ui_canvas_of_frame();
        let frame = self.interface_overlay(width.max(1), height.max(1));
        // По одному ключу на КАЖДУЮ нарисованную картинку, без дедупликации: шесть
        // одинаковых патронов на полке и есть шесть нарисованных картинок -- условие
        // харнесса `picture` считает именно их.
        frame
            .quads
            .iter()
            .filter_map(|quad| frame.textures.get(quad.texture).map(|t| t.key.clone()))
            .collect()
    }

    /// test/capture seam: отложенное вскрытие объекта — (боец, имя, клетка
    /// цели), по образцу [`Self::debug_pending_hack`]. `None`, пока подход не идёт.
    #[must_use]
    pub fn debug_pending_object_use(&self) -> Option<(usize, String, usize)> {
        self.pending_object_use
            .as_ref()
            .map(|pending| (pending.actor, pending.name.clone(), pending.goal_hex))
    }

    /// test/capture seam: подъём ПЕРВОГО предмета полки в рюкзак бойца —
    /// [`Self::take_from_box`], тот же вход, которым харнесс-сценарий «забирает».
    pub fn debug_take_from_box(&mut self, index: usize) -> bool {
        self.take_from_box(index)
    }

    /// test/capture seam: использовать ОБЪЕКТ карты по имени — тот же
    /// [`Self::use_object_at_cursor`], но курсор ставится на гекс размещения объекта
    /// (замена пикинга меша, та же, что у `U`). Актёр — выделенный. `false` — объекта с
    /// таким именем нет или гейт отказал.
    pub fn debug_use_object(&mut self, name: &str) -> bool {
        let Some(hex) = self.object_hex(name) else {
            eprintln!(
                "kdr level {}: object {name:?} not found on this level",
                self.level_name
            );
            return false;
        };
        self.debug_set_cursor_hex(Some(hex));
        self.use_object_at_cursor()
    }

    /// test/capture seam: развернуть тело ЛИЦОМ К ЦЕЛИ — тот же вопрос
    /// [`Self::facing_from_body_to`], которым доворот (`Self::start_ai_turn`) и проверка
    /// угла выстрела мерят «смотрит ли он уже на него». Хорнесс-хореография: спавн-генератор
    /// ставит направление жребием, а живой проверке стрельбы нужен детерминированный
    /// «уже смотрит на цель» без многоходового доворота.
    #[doc(hidden)]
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

    /// test/capture seam: ПОЛНЫЙ клик-тракт над объектом карты по имени — курсор
    /// на гекс размещения (та же замена пикинга меша, что у [`Self::debug_use_object`]),
    /// затем кадровая цепочка выбора менеджера ([`Self::refresh_cursor_manager`]) и сам
    /// тактический клик ([`Self::handle_tactical_click`]). Этим отличается от
    /// [`Self::debug_use_object`], который ведёт сразу в `use_object_at_cursor`: здесь
    /// проверяется И вход — над контейнером без модификаторов кадровая цепочка обязана
    /// выбрать `CursorManager::Use`, над банкоматом в hack-режиме — `Hack` с
    /// отказом. Камеры и луча нет; в окне тот же клик делает ЛКМ по объекту.
    ///
    /// `false` — объекта с таким именем на уровне нет. Результат клика сцена печатает в
    /// лог и в панель сообщений; харнесс проверяет его `expect`-ами.
    pub fn debug_click_object(&mut self, name: &str) -> bool {
        let Some(hex) = self.object_hex(name) else {
            eprintln!(
                "kdr level {}: object {name:?} not found on this level",
                self.level_name
            );
            return false;
        };
        self.debug_set_cursor_hex(Some(hex));
        let (width, height) = self.ui_canvas_i32();
        self.refresh_cursor_manager(width, height);
        eprintln!(
            "kdr level {}: click object {name:?} at hex {hex} -- cursor manager {:?}",
            self.level_name, self.cursor_manager
        );
        self.handle_tactical_click();
        true
    }

    /// test/capture hook: ends the current side's turn the same way `Enter` would -- the request
    /// goes to the seated player, and ONE frame of the driver is pumped, which is exactly what the
    /// next [`GpuScene::tick`] would have done. Mirrors [`Self::debug_start_move`]'s existing "drive
    /// the real path, not a re-implementation of it" convention.
    ///
    /// A caller that wants to reach a particular side still has to call this repeatedly: a computer
    /// side plays out in its own frame (`turn_ring::ComputerPlayer`), so one call moves the turn on
    /// by one side, not to the player's own next turn.
    /// ⚠️ Deliberately the RING's half only: it does not run [`Self::request_end_turn`]'s exit
    /// check, so a capture harness cannot have the map swapped out from under it by parking the
    /// squad on a crossing patch. A test that wants the exit has to press `Enter`
    /// (`ending_the_turn_on_a_crossing_hex_asks_to_leave_instead_of_passing_the_turn`).
    pub fn debug_end_turn(&mut self) {
        self.turn_ring.end_turn_current();
        self.pump_turn_ring();
    }

    /// `R4a2b` test seam: номера тел, за которыми компьютерные стороны держат листья дерева
    /// поведения — [`turn_ring::TurnRing::bodies_with_ai_nodes`].
    ///
    /// Наружу это иначе не видно ничем: дерево живёт внутри сиденья кольца, а именно
    /// унаследованный новым жильцом слота лист и есть дефект, который чинит `R4a2b`.
    #[must_use]
    pub fn debug_bodies_with_ai_nodes(&self) -> Vec<usize> {
        self.turn_ring.bodies_with_ai_nodes()
    }

    /// **порт-онли.** Сколько предметов набора `item` несёт сторона игрока — шов
    /// приёмки bring-тракта: у ключей и денег `sys_name` нет
    /// ([`crate::logic::carried::Carried::sys_name`]), поэтому «сосчитать по имени» нельзя, а
    /// сценариям и тестам надо видеть и ключ, и деньги набора.
    #[doc(hidden)]
    pub fn debug_set_carried_count(&self, item: &str) -> usize {
        let Some(checks) = crate::logic::bring::resolve_set_checks(&self.item_sets, item) else {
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

    /// **порт-онли.** Кошелёк отряда (`dword_70FBAC`, [`crate::logic::trade::Purse`])
    /// — что показывает виджет `money`. Деньги набора bring живут здесь же, поэтому приёмке
    /// нужно видеть счётчик напрямую.
    #[doc(hidden)]
    pub fn debug_money(&self) -> i32 {
        self.purse.amount()
    }

    /// **порт-онли шов чтения.** Счётчик магазина АКТИВНОГО ствола тела — тот
    /// предмет, который перезаряжает `E` ([`Self::reload_body`], геттер активного предмета
    /// с маской класса оружия) и который дегает `AmmoDec`. `None` — тела нет или активный
    /// предмет не ствол; ствол без магазина и с пустым магазином оба читаются `0`: у
    /// оригинала это одно состояние «в стволе нет патронов» (сухой выстрел отвечает
    /// `aiu_no_ammo` на `count == 0`, отчёт KDR-88 §2), а вынутый магазин — предмет на
    /// курсоре. Адреса оригинала — в отчёте разведки и спеке KDR-88.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_rounds(&self, index: usize) -> Option<i32> {
        let placement = self.try_body(index)?;
        let (slot, _rounds) = Self::active_weapon_slot_of(placement, &self.item_tables)?;
        match placement.inventory.slot(slot) {
            Some(carried::Carried::Weapon { ammo, rounds, .. }) => match (ammo, rounds) {
                // Ствол с журналом — счётчик журнала; ствол без магазина — «0 патронов».
                (Some(_), count) => *count,
                (None, _) => Some(0),
            },
            _ => None,
        }
    }

    /// **порт-онли шов записи.** Выставить счётчик магазина активного ствола —
    /// воспроизвести «кончились патроны» (n.log:745-752) и любое промежуточное значение.
    /// [`carried::set_rounds`] ≙ оригинальному `AmmoDec` (адрес — отчёт KDR-88 §4):
    /// меняется ТОЛЬКО счётчик, сама
    /// «обойма — предмет» жива; ствол без магазина шов не наполняет — на шипнутых данных
    /// стволы спавнятся заряженными (`weapon (amc4, standart_shell, 5)`), а «придумать
    /// калибр» шов не вправе.
    #[doc(hidden)]
    pub fn debug_set_rounds(&mut self, index: usize, count: i32) -> bool {
        let Some(placement) = self.try_body_mut(index) else {
            return false;
        };
        let Some(slot) = Self::active_item_slot_of(placement, carried::class::WEAPON) else {
            return false;
        };
        carried::set_rounds(&mut placement.inventory, slot, count)
    }

    /// **Порт-онли шов чтения (KDR-89 → KDR-95).** «Видна ли сетка» — по устройству
    /// оригинала ответ ВСЕГДА «да»: у слоёв тактических меток нет ни клавиши, ни
    /// глобального выключателя — все 10 мест записи флагов слоёв не из ввода, а `joint`
    /// горит с загрузки карты ([ДИЗ] `docs/audit/recon-tactical-markers.md` §3, §6).
    /// Шов оставлен
    /// сценарию харнесса (`expect grid`). Честно о его силе: за швом больше НЕТ состояния,
    /// поэтому, пока его никто не вернул, проверка упасть не может — «L сетку не меняет»
    /// держится отсутствием ветки ввода, а не этим швом. Смысл шва — единственная
    /// назначенная точка чтения видимости сетки: возврат состояния-выключателя (как было
    /// в KDR-89) вновь делает сценарий осмысленным — на базе d12ab62 он красный через
    /// этот же шов (`expect grid on` при старте «off»). Липкий бит конусной подсистемы
    /// (кнопка 9) — [`Self::visibility_zones_sticky`].
    #[doc(hidden)]
    #[must_use]
    pub fn debug_grid_overlay_visible(&self) -> bool {
        let _ = self; // слои неотключаемы — ответ не зависит от состояния сцены
        true
    }

    /// п.4 аудита 28.09, диагностика «в верхнем городе нет ни зелёных ни красных
    /// хексов»: сколько гексов несёт КАЖДЫЙ тактический слой этого кадра —
    /// `(path, front, joint, land)`. Это те же числа, что рисует
    /// [`super::grid_pass::GridPass::stats`] (счёт слоёв до GPU: пасс ест эти списки
    /// гек-центров как есть), только без устройства — снятие головой, без кадра.
    ///
    /// ⚠️ Снимок ИЗМЕНЯЕТ сцену (`grid_overlay_layers` строит/инвалидирует кэш
    /// якоря), поэтому шов на `&mut self` — как `GridPass::update`, только в логике.
    #[doc(hidden)]
    pub fn debug_grid_layer_counts(&mut self) -> [usize; 4] {
        let layers = self.grid_overlay_layers();
        [
            layers.path.len(),
            layers.front.len(),
            layers.joint.len(),
            layers.land.len(),
        ]
    }

    /// п.4 аудита 28.09: GPU-сторона тех же счётчиков — что `GpuLevel` ЗАЛИЛ и
    /// рисует последним кадром ([`GpuLevel::grid_stats`], сам `GridPass::stats`).
    /// `None` — кадра ещё не было (gpu не поднят) или материалы меток не разрешились;
    /// `[0;4]` после кадра — пасс есть, но слои пусты. Пара «логический счёт ≠
    /// GPU-счёт» отделяет баг заполнения от бага проводки/рендера.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_gpu_grid_stats(&self) -> Option<[usize; 4]> {
        self.gpu.as_ref().map(|gpu| gpu.grid_stats())
    }
}
