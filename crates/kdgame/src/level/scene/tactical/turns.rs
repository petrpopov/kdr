//! Тактика: кольцо ходов, ход стороны, повороты, обход.

use crate::level::scene::*;

/// Заметки одного тела за шаги 2-7 начала хода: (смерть, мораль, периодический урон, возврат точности, лечение).
type BodyTurnNotes = (
    bool,
    Option<(i32, i32)>,
    Option<(i32, i32)>,
    Option<i32>,
    Option<(i32, [f32; 3], crate::logic::health::Health)>,
    Option<GroundBurn>,
);

/// Ожог шага 6 начала хода: огонь клетки под телом (`cell+0x2C`), до и после.
struct GroundBurn {
    hex: usize,
    amount: f32,
    points: i32,
    health_before: i32,
    health_after: crate::logic::health::Health,
}

impl GameScene {
    /// `sub_50DBC0` — очки хода ВСЕМ записям, вторым шагом загрузки. `{ДИЗ 0x50DBC9..0x50DC0C}`:
    /// ```text
    /// 0x50dbc9  push 0x3b0000 / push 0xff / push 0x700   ; все виды, все стороны, где угодно
    /// 0x50dc05  push dword ptr [edx]                     ; ОДИН аргумент -- сама запись
    /// 0x50dc07  call 0x527570
    /// 0x50dc0c  add esp, 4                               ; ⇒ cdecl, ровно один аргумент
    /// ```
    /// ⚠️ Псевдокод печатает у `sub_527570` два аргумента (`sub_527570(*v3, v1[0])`), а он ОДИН —
    /// `add esp, 4`. Внутри на стеке собирается `AIUtilsDetail::EntityTurnCalcer` и зовётся слот
    /// `4`; для человека это присваивание `sub_51FCC0`, как на начале хода ([`turn::mp_restore`]):
    /// «у всех полные очки ДО первого хода». ⚠️ На поставочных данных шаг ничего не меняет (замер):
    /// раздача уже была при расстановке — `{ДИЗ 0x54CFC8..0x54CFD7}` в `sub_54C000`: `call
    /// 0x5165F0` (полный запас), `call 0x51FCC0` (в живой баланс). Порт то же (`current_mp` из
    /// `movement.turn_start_mp` при расстановке);
    /// `loading_a_level_hands_a_full_turns_worth_to_every_body_not_just_the_first_side` зелена и
    /// без вызова (мутацией). Узел перенесён, потому что он есть у оригинала; ненаблюдаемость
    /// названа вслух — когда между расстановкой и концом загрузки появится трата очков (скриптовый
    /// акт первой сцены), проверка поймает разницу.
    pub(in crate::level::scene) fn refill_every_bodys_move_points(&mut self) {
        let bodies: Vec<(usize, Option<i32>)> = self
            .world
            .entities
            .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
            .map(|(number, entry)| {
                (
                    number,
                    entry
                        .payload()
                        .placement()
                        .movement
                        .as_ref()
                        .map(|movement| movement.turn_start_mp),
                )
            })
            .collect();
        for (number, mp) in turn::mp_restore(bodies) {
            if let Some(placement) = self.try_body_mut(number) {
                placement.current_mp = Some(mp);
            }
        }
    }

    pub(in crate::level::scene) fn pump_turn_ring(&mut self) {
        // `-autoturn`: сразу вернуть ход игрока, как нажатие `N`. Спрашивается КАЖДЫЙ кадр, а не по `Started`: первый ход игрока начинается при загрузке, до того как `load_debug` ставит флаг (иначе прогон вечно сидел бы на ходу игрока). Только отладка, `Self::autoturn`.
        if self.turn.autoturn && self.current_turn_side() == Some(turn::Side::Player) {
            self.turn.ring.end_turn_current();
        }
        self.refresh_combat_mode();
        // YOLO «приказы нескольким бойцам»: конец хода, нажатый посреди ходьб.
        self.pump_deferred_end_turn();
        // Состояние 4 формы игрока (`sub_569F30`): перед передачей хода довести недошедших.
        self.pump_catch_up();
        // Насос форм `sub_54F6E0` — хвост `HumanPlayer::tick` (`sub_557090`), а человек стоит в кольце РАНЬШЕ текущего компьютерного места ({ДИЗ 0x5571B0..0x5571DD}: «не твой ход» всем, затем текущему): занавес применяет флаг, принесённый кадром РАНЬШЕ, до решений ИИ этого кадра.
        // `FormMgr::pump` — раз-в-кадр тик форм; его единственный вызывающий — `HumanPlayer::tick`.
        self.ui
            .forms
            .pump(self.world.clock_seconds, &mut self.ui.screens);
        // Кольцо вынимается из сцены на кадр: сторона компьютера думает С сценой (`SidePlayer::tick` берёт `&mut dyn AiWorld`, мир — `GameScene`). Драйвер `turn_ring` не трогает, подмена невидима — цена borrow checker за устройство оригинала (дерево достаёт мир через глобалы).
        let mut ring = std::mem::take(&mut self.turn.ring);
        let out_of_combat = !self.world.combat.current;
        let events = ring.frame(self, out_of_combat);
        self.turn.ring = ring;
        for event in events {
            match event {
                TurnEvent::Started { side } => match turn::Side::from_code(side) {
                    Some(started) => {
                        // Телеметрия headless-прогона: ход ПЕРЕШЁЛ к стороне.
                        self.note_trace("turn_start", None, None, format!("side={started:?}"));
                        // `HiddenMovementConfigurator` (`sub_5104A0`) висит ровно на этом событии: маска ставится, когда начинается ход стороны; ход игрока ставит пустую.
                        self.turn.set_camera_mask_for(started);
                        // Тем же событием оригинал вешает занавес:
                        // `ComputerPlayer`/`EnemyPlayer`/`CivilianPlayer` получают `{side, 0}` на
                        // слоте 1 второй vtable (`sub_5574D0`) и для своей стороны зовут
                        // `FormMgr::enter_hm` (`sub_550550`); возврат хода игроку —
                        // `sub_556CA0`/`sub_557090` → `FormMgr::enter_game` (`sub_550490`). У порта
                        // один слушатель, диспетчеризация по коду стороны. Ветка игрока убрана:
                        // `sub_550490` зовётся не по событию, а КОГДА КОНЧИЛСЯ обход хода (`[ДИЗ
                        // 0x5570F1..0x5570FA]` в `sub_557090`, и в `sub_556CA0` для «отряда нет
                        // вовсе»); обе двери порта ведут в [`Self::visit_player_turn_walk`],
                        // занавес поднимается там же (на поставочных данных тот же кадр: реакций
                        // паники нет, обход в один тик, [`TurnState::player_walk`]).
                        if started != turn::Side::Player {
                            self.ui.forms.enter_hm(side, &mut self.ui.screens);
                        }
                        self.turn.last_progress_logged = -1.0;
                        // Событие `{4, 0}` (начало хода игрока) слышит и `RiskAreaImp` (`sub_5302E0`): каждому клину горящей земли слот 4 (`--count < 0`). Подписки порядок неизвестен; тик ДО обхода тел: клин, доживший до этого начала хода, жжёт его (короче, не длиннее).
                        if started == turn::Side::Player {
                            self.audio.effects.risk_site_tick();
                        }
                        self.begin_side_turn(started);
                        // `on_start_turn`: ходом считается только ход ИГРОКА — фильтр оригинала: скриптовый наблюдатель `sub_556210` отбрасывает все стороны кроме 4 до рождения сигнала (`{ДИЗ}` `0x5563ca cmp dword ptr [eax], 4`, `crate::logic::pol::runtime::PolRuntime::start_turn`).
                        // ПОСЛЕ `begin_side_turn`: скрипт, читающий мир, видит ход уже начатым.
                        if started == turn::Side::Player {
                            // `HumanPlayer` слот 1 (`sub_557510`, событие `{своя сторона, 0}`): `sub_52C460` (камеры) и `sub_52C4C0` (щиты) снимают счётчик на каждом начале хода игрока.
                            self.tick_shields();
                            crate::logic::pol::runtime::with(&self.level.assets, |campaign| {
                                campaign.start_turn();
                            });
                            // ≙ событие `{2, 4, 0}` драйвера кольца (`sub_557150` вещает перед баннером `game_new_turn`): наблюдатель музыки `sub_5102B0`: hold--, hold <= 0 → peak = 0, и тут же взводит пересчёт опасности.
                            self.audio.music.on_player_turn_start();
                            let (peak, hold) = self.audio.music.danger_state();
                            eprintln!(
                                "kdrport music: старт хода игрока -- пик={peak}, hold={hold}, опасность видимых={}",
                                self.effective_seen_danger()
                            );
                        }
                    }
                    None => eprintln!(
                        "kdrport level {}: turn began for unregistered side code {side} -- no bodies \
                         restored",
                        self.level.name
                    ),
                },
                TurnEvent::Ended { side } => {
                    // Телеметрия headless-прогона: ход У стороны ЗАКОНЧИЛСЯ.
                    self.note_trace("turn_end", None, None, format!("side_code={side}"));
                    // ПОХОДОВЫЙ тик менеджера эффектов: слот 6 (`0x4D71D0`) каждому живому эффекту; жизнь развёрнутого снаряжения — в ХОДАХ, кадровый тик её не тронет.
                    // Счётчики горящей земли (`sub_52E7A0`, поле `+8`) здесь НЕ снимаются: их слот 4 зовёт `sub_5302E0` только на событие `{4, 0}` — см. `TurnEvent::Started` для игрока.
                    self.audio.effects.turn_tick();
                    eprintln!(
                        "kdrport level {}: turn ended for side code {side} (combat_mode={}, \
                         {} effect(s) live)",
                        self.level.name,
                        self.world.combat.current,
                        self.audio.effects.len(),
                    );
                    // `on_end_turn` — зеркало `on_start_turn` под тем же гейтом: скриптовый наблюдатель `sub_556210` берёт сообщение `2` и отвергает всё, кроме стороны 4 (`{ДИЗ}` `0x5563ca cmp dword ptr [eax], 4`), затем фазу `1` ведёт в `sub_5C2150` → вид 5 (`{ДИЗ}` `0x5563e1`/`0x5563ea`).
                    // Ни один поставочный `.act` не подписан; подключено всё равно (`crate::logic::pol::runtime::PolRuntime::end_turn`).
                    if turn::Side::from_code(side) == Some(turn::Side::Player) {
                        // ≙ `PlayerTeamSpectator` событие `{4, 1}` (`sub_585A10`): ход игрока кончился — флаг тумана пересчитывается у ВСЕХ тел сразу (`sub_555620(vis, 4)`), а не к концу первого кадра хода ИИ: иначе тела, увиденные за ход игрока, первым кадром ИИ считались бы нарисованными, и камера наводилась бы на невидимых.
                        self.observe_squad_sight();
                        // ≙ событие `{2, 4, 1}` (`sub_5102B0`: конец хода игрока) — закрывает окно пересчёта опасности музыки.
                        self.audio.music.on_player_turn_end();
                        crate::logic::pol::runtime::with(&self.level.assets, |campaign| {
                            campaign.end_turn();
                        });
                    }
                }
                TurnEvent::Message(message) => {
                    // {ДИЗ 0x557261..0x557295} `sub_5230E0` (строка `str_res` по ключу) → `sub_56E350` (лента событий): скобки лежат в самой строке данных. Драйвер шлёт баннер только на настоящей смене стороны (ветка «игрок вне боя» его не шлёт); пустая сторона баннера не лишает.
                    // `on_start_turn` по-прежнему висит на `TurnEvent::Started` (`crate::logic::pol::runtime::PolRuntime::start_turn`).
                    let line = self.level.strings.get(message).to_owned();
                    self.post_message(line);
                }
            }
        }
        // Вторая половина проводки занавеса: полоса и трёхсекундное переутверждение. `FormMgr::set_progress` (`sub_5511D0`) зовёт `ComputerPlayer::tick` (`sub_557040`) с `done / total` по дереву поведения —
        // это и возвращает [`crate::logic::turn_ring::SidePlayer::progress`]. `FormMgr::pump` (`sub_54F6E0`) — раз-в-кадр тик форм, у оригинала от обновления приложения, здесь от того же покадрового вызова.
        if let Some(progress) = self.turn.ring.current_progress() {
            self.ui.forms.set_progress(progress);
        }
        // ≙ `HumanPlayer::tick` (`sub_557090`, слот 2 таблицы `0x693164`), которого `sub_557150` дёргает КАЖДЫЙ кадр у каждого места кольца. Между ходами игрока пятёрка на конце ([`TurnState::player_walk`]), тик ничего не делает — как у оригинала (выход на вершине цикла).
        // Прямо перед [`UiRoot::forms`]`.pump`; основание только порядковое: `{ДИЗ 0x557138..0x557142}` `sub_54F6E0` — хвост того же `sub_557090`, за выходом из цикла. Что она делает, разведка не читала ([`Self::advance_player_turn_walk`]);
        // отождествление с насосом форм пришло из вехи `M8` и на месте вызова не держится.
        self.advance_player_turn_walk();
        self.turn.log_progress(&self.level.name);
    }

    /// ИИ-тело идёт по маршруту. Мгновенность решает не маска камеры, а мувер `sub_4507D0` ({ДИЗ 0x450841..0x450872}): тело не нарисовано (не замечено отрядом) ИЛИ мир не рисуется (занавес поднят) — весь остаток пути проходится за кадр, гекс за гексом, с полным набором проверок на каждом ([`Self::advance_active_movement`]); нарисованное тело под опущенным занавесом идёт в реальном времени.
    /// Маска решает лишь, строится ли объект слежения (`sub_52AB50`); показывает ли он, решает его кадр по видимости ({ДИЗ 0x52AA30}, [`Self::advance_camera_take`]). Прежняя запись «мгновенный путь — выдумка» ошибалась: выдумкой была фраза про «не строится фокус», а `sub_450130` в мувере — настоящий (17 читателей `byte_70BC94`, `docs/spec-ai-turn-fog.md`).
    pub(in crate::level::scene) fn start_ai_move(&mut self, body: usize, path: &[usize]) -> bool {
        // ⛔ `MASK_MOVE`, а не `MASK_MOVE_PLAYER` — видно на экране: у `0x3A7` нет `0x10`, ходьба ИИ не строит `PathShowDrv` и не рисует серый маршрут. Все слова ИИ, что читала разведка (`0x3A7`/`0x227`/`0x27`/`0x47`/`0x42`), этого бита не имеют ({ДИЗ}).
        self.start_move_along(body, path, activity::MASK_MOVE)
    }

    /// Ставит `RotateActivity` — повернуть `body` на месте к `target`. `thinkAttack` делает это вместо выстрела, пока тело не нацелено (`sub_59CEB0`: `sub_5B81F0(&v53, this+60, 0x87)` в `else` проверки `AIM_EPSILON`) — поэтому ИИ-тело у оригинала видимо поворачивается перед выстрелом.
    /// `false`, когда поворачивать не к чему (нет тела или оба на одном месте — курс не вывести): вызывающий считает ход невозможным, а не ставит активность, которая не кончится.
    pub(in crate::level::scene) fn start_ai_turn(&mut self, body: usize, target: usize) -> bool {
        let Some(wanted) = self.facing_from_body_to(body, target) else {
            return false;
        };
        self.queue_rotation_with_target(body, wanted, activity::MASK_ROTATE_AIM, Some(target))
    }

    /// `sub_5AE170` целиком: оценить поворот через [`movepoints::turn_cost`] (`sub_527830`), затем построить `RotateActivity` вокруг цены (`sub_5ADFC0` → `sub_5BC980`).
    /// Порядок оригинала: цена — СНИМОК против текущего курса, до единого кадра поворота; активность списывает снимок ([`ActiveRotation::bill`]), а не переоценивает остаток каждый тик (та же форма «цена один раз», что у `UpdateMPDrv` для ходьбы, [`crate::logic::movement::MovingBody`]).
    /// `mask` — слово флагов, которое `think*` передаёт в `sub_5AE170`; читается только бит `0`: платится ли поворот вообще ([`ActiveRotation::billing_enabled`]). `false`, если тела нет.
    pub(in crate::level::scene) fn queue_rotation(
        &mut self,
        body: usize,
        target_facing: f32,
        mask: u32,
    ) -> bool {
        self.queue_rotation_with_target(body, target_facing, mask, None)
    }

    pub(in crate::level::scene) fn queue_rotation_with_target(
        &mut self,
        body: usize,
        target_facing: f32,
        mask: u32,
        attack_target: Option<usize>,
    ) -> bool {
        let Some(placement) = self.try_body(body) else {
            return false;
        };
        let billing_mark = placement.facing_degrees.to_radians();
        // `sub_527830` в точке вызова `sub_5AE170`: без `unit_inv.txt` порога нет, цены нет — бесплатный поворот, а не выдуманный.
        let (mp_reserve, billing_threshold) = match self.level.unit_inv {
            Some(unit_inv) => (
                i32::try_from(movepoints::turn_cost(
                    billing_mark,
                    target_facing,
                    &unit_inv,
                ))
                .unwrap_or(i32::MAX),
                unit_inv.turn_threshold_radians(),
            ),
            None => (0, 0.0),
        };
        // YOLO «не показывать бой ИИ с ИИ»: поворот ИИ, в бою которого отряд не участвует, — сразу и без камеры ([`Self::ai_brawl_hidden_walk`]; выключено — `false`).
        let brawl_hidden = match attack_target {
            Some(target) => self.ai_brawl_hidden_aim_turn(body, target),
            None => self.ai_brawl_hidden_walk(body),
        };
        let camera_follows = !brawl_hidden && self.shows_rotate_of(body);
        // Старт `RotateActivity`: код `43` с грузом `0` стирает ячейку тела в таблице недошедших.
        self.note_activity_started(body);
        if camera_follows {
            self.build_camera_take(body, body);
        }
        if brawl_hidden {
            self.note_ai_brawl_hidden(body, attack_target, "turn");
        } else {
            // Слот 4: обёртка `DamageTake` по биту маски `0x80` ({ДИЗ 0x52ACE6}).
            self.build_damage_take(body);
        }
        self.turn.active_rotation = Some(ActiveRotation {
            index: body,
            target_facing,
            camera_follows,
            mp_reserve,
            billing_mark,
            billing_threshold,
            billing_enabled: mask & 1 != 0,
            brawl_hidden,
        });
        true
    }

    /// Курс, который имело бы `from`, глядя на `to`; `None`, если тела нет или они на одном месте. `thinkAttack` считает через `atan2` и кладёт в `+60` узла; здесь — [`crate::logic::facing::facing_from_heading`], единственная конверсия мирового курса в хранимую конвенцию.
    #[must_use]
    pub(in crate::level::scene) fn facing_from_body_to(
        &self,
        from: usize,
        to: usize,
    ) -> Option<f32> {
        let a = self.try_body(from)?.position;
        let b = self.try_body(to)?.position;
        let delta = glam::Vec2::new(b[0] - a[0], b[1] - a[1]);
        if delta.length_squared() <= f32::EPSILON {
            return None;
        }
        Some(facing::facing_from_heading(delta))
    }

    /// Достаточно ли `body` повёрнут на `target`, чтобы СТРЕЛЯТЬ.
    /// ⛔ Это слот 23 `RealEntity` ([`crate::logic::activity::is_shot_aligned`], **3 градуса, скалярное произведение**), а не шестиградусный гейт `thinkAttack`: разные проверки с одним именем в словаре порта — подмена пряталась за именем.
    /// Тело без выводимого курса к цели считается нацеленным (вырожденная пара не вешает ход). Слот 23 один для человека и машины (`[inherited from RealEntity]` в `Person` и `Vehicle`), дрон целится по тому же правилу.
    #[must_use]
    pub(in crate::level::scene) fn is_aimed_at(&self, body: usize, target: usize) -> bool {
        let Some(wanted) = self.facing_from_body_to(body, target) else {
            return true;
        };
        let Some(placement) = self.try_body(body) else {
            return true;
        };
        activity::is_shot_aligned(placement.facing_degrees.to_radians(), wanted)
    }

    /// Один отрезок обзорного разворота — `RotateActivity` `thinkLookRound` (`sub_59E110`, маска
    /// `0x187`). Три отрезка и углы — из образа:
    ///
    /// | отрезок | целевой курс | константа |
    /// |---|---|---|
    /// | `0` | текущий курс + 2pi/3 | `0x69609C` = `2.0943952` |
    /// | `1` | ЗАПОМНЕННЫЙ курс + 4pi/3 | `4.1887903` |
    /// | `2` | сам запомненный курс | — |
    ///
    /// Исходный курс снимается на отрезке `0` и хранится в [`TurnState::sweep_origin`] до конца: отрезки
    /// `1` и `2` меряются от того, где тело НАЧАЛО, не от живого (иначе круг). `false`, если тела
    /// нет.
    pub(in crate::level::scene) fn start_sweep_leg(&mut self, body: usize, leg: u32) -> bool {
        let current = self
            .try_body(body)
            .map(|placement| placement.facing_degrees.to_radians());
        let Some(target_facing) = self.turn.sweep_leg_target(body, leg, current) else {
            return false;
        };
        self.queue_rotation(body, target_facing, activity::MASK_ROTATE_SWEEP)
    }

    /// Один кадр [`TurnState::active_rotation`] — тик `RotateActivity` (`sub_5BCBC0`, vtable `0x697F50` слот 1). Поворот идёт тем же [`crate::logic::movement::step_turn`], что у отрезка поворота на месте при ходьбе, ИИ-тело поворачивается с той же скоростью;
    /// по завершении активность снимается, узел свободен на следующем кадре.
    /// Поворот ПЛАТИТСЯ здесь: цена ([`movepoints::turn_cost`]) и активность не были знакомы (функция без вызывающих вне тестов) — тот самый дефект «написано, доказано, не подключено».
    /// Обе половины биллинга `sub_5BCBC0` в [`ActiveRotation::bill`]: по очку за пересечение порога во время взмаха (звено `UpdateMPDrv`, `sub_5BF9F0`) и непотраченный остаток резерва на тике завершения (`sub_5BCB50` с отрицательным аргументом).
    /// Списание — через [`movepoints::spend_mp`] (единственный шов: зажим нулём и гейт `sub_5C3800` «учёт ОД выключен»). Итог завершённого поворота ровно [`movepoints::turn_cost`], зажим не даёт платить больше, чем есть.
    pub(in crate::level::scene) fn advance_active_rotation(&mut self, dt: f32) {
        let Some(rotation) = self.turn.active_rotation.as_ref() else {
            return;
        };
        let index = rotation.index;
        let target_facing = rotation.target_facing;
        let camera_follows = rotation.camera_follows;
        let brawl_hidden = rotation.brawl_hidden;
        let Some(placement) = self.try_body(index) else {
            // Тело покинуло уровень посреди поворота: активности нечего вести.
            self.turn.active_rotation = None;
            return;
        };
        let current = placement.facing_degrees.to_radians();
        // {ДИЗ 0x4492B9..0x4492DA} `sub_4492B0`: у ненарисованного тела и под занавесом курс ставится сразу, конец = `now`.
        let (next, reached) = self.turn_step_as(index, current, target_facing, dt, brawl_hidden);
        // ⛔ Через шов, не руками ([`Self::set_body_facing`]): голое присваивание оставило дрона стрелять боком на целую веху.
        self.set_body_facing(index, next);
        // `sub_5BCBC0` читает курс тела обратно из сущности и платит по нему: платится угол, которого тело РЕАЛЬНО достигло на этом тике, не цель.
        let spent = self
            .turn
            .active_rotation
            .as_mut()
            .map_or(0, |rotation| rotation.bill(next, reached));
        if spent > 0 {
            let combat_mode = self.world.combat.current;
            if let Some(current_mp) = self
                .try_body_mut(index)
                .and_then(|placement| placement.current_mp.as_mut())
            {
                *current_mp = movepoints::spend_mp(*current_mp, spent, combat_mode);
            }
            // Меньший бюджет — меньше досягаемая зона: кэш оверлея дальности построен по балансу до поворота, как после `Self::set_stance`.
            self.invalidate_move_range();
        }
        if reached {
            let (name, left) = self.try_body(index).map_or(("?", None), |placement| {
                (placement.sys_name.as_str(), placement.current_mp)
            });
            eprintln!(
                "kdrport level {}: TURNED body #{index} {name:?} {:.1} -> {:.1} deg (camera={}, \
                 {spent} MP on this last tick, {left:?} MP left)",
                self.level.name,
                current.to_degrees(),
                next.to_degrees(),
                if camera_follows { "follows" } else { "hidden" },
            );
            self.turn.active_rotation = None;
        }
    }

    /// Ведётся [`TurnEvent::Started`]: восстанавливает очки хода каждому телу стороны, чей ход
    /// начался ([`turn::mp_restore`] — шаг 1 `sub_530710`), и гонит остальной обработчик начала
    /// хода (turn26: 2a мораль `fibre*10`, 2b периодический урон `person+0xC4` с досрочным выходом
    /// через смерть, 4 коррекция МП `person+0xE8` через [`crate::logic::movepoints::spend_mp`],
    /// повторная проверка пустого пула; разбор — `recon/annotations/kdgame-turn26.jsonl`).
    /// Восстановление — ПРИСВАИВАНИЕ в [`PopulationPlacement::current_mp`](crate::logic::placement::PopulationPlacement::current_mp): `sub_51FCC0` пишет
    /// `max(0, sub_5165F0(person))`; боевого гейта у раздачи нет (`0x51FCC0`): ОД выдаются и вне
    /// боя. У `sub_5573C0` ДВА прохода: `{ДИЗ 0x55743E..0x55744B}` второй — только при стороне `4`,
    /// тройка `(0x200, 0xFF, 0x3B0000)` — ОДНА ТЕХНИКА любой стороны, пополняет очки САМОЙ машине
    /// при ненулевой вместимости прототипа (`VehicleInfo.capacity`). ⚠️ Версия «машинам с ЧУЖИМ
    /// экипажем» — ошибка разведки: vft\[7\] техники возвращает её же (`sub_514BB0: mov eax, ecx;
    /// ret`), `прототип+0x5C` — вместимость. Реализация — в теле [`Self::begin_side_turn`]; пул
    /// техники — [`PopulationPlacement::current_mp`](crate::logic::placement::PopulationPlacement::current_mp) + [`PopulationPlacement::movement`](crate::logic::placement::PopulationPlacement::movement).
    pub(in crate::level::scene) fn begin_side_turn(&mut self, started: turn::Side) {
        let (restored, restored_total) = self.restore_side_mp(started);
        // Консоль `ap on`: запас хода отряда держится и в новом ходу (порт-онли, у оригинала нет).
        if started == turn::Side::Player && self.debug.ap_cheat {
            self.debug_cheat_squad_mp(CHEAT_MP);
        }
        if started == turn::Side::Player {
            self.refill_player_vehicles();
        }
        self.per_body_turn_steps(started);
        self.announce_turn_start(started, restored.len(), restored_total);
        if started == turn::Side::Player {
            self.open_player_turn_walk();
        }
    }

    /// Проход №1 начала хода: присваивает очки хода телам стороны, возвращает пары и сумму.
    fn restore_side_mp(&mut self, started: turn::Side) -> (Vec<(usize, i32)>, i64) {
        let restored = {
            // Проход №1: обход тройкой `(0x700, сторона, 0x3B0000)`. `{ДИЗ 0x5573E1..0x5573EF}`
            // внутри `sub_5573C0`:
            // ```text
            // 0x5573e1  push 0x3b0000        ; где -- не сужать
            // 0x5573e6  push [ebp-0x48]      ; чей -- СТОРОНА ЭТОГО ИГРОКА, поле *(this-4)
            // 0x5573e9  push 0x700           ; вид -- все три, техника в том числе
            // 0x5573ef  call 0x5205f0
            // ```
            // Сторона — поле объекта стороны (`[ДИЗ 0x5573E6: push [ebp-0x48]]`); `{ДИЗ 0x55743E}`
            // ниже сравнивает с четвёркой (`cmp dword ptr [eax-4], 4`) для решения о втором
            // проходе. Развилка сложена: все стороны ходят МАСКОЙ, страховки по здоровью у
            // `sub_5573C0` нет ни одной инструкцией. ⛔ Проверки `!is_gone()` нет (снятое условие; у
            // самого `sub_5573C0` фильтра нет): между шагом итератора и `call 0x527570` (`[ДИЗ
            // 0x5573EF..]`) не читается ни здоровья, ни чего-либо ещё. ⚠️ Снятие держится не на
            // «мёртвых в реестре не бывает»: смерть снимает запись ТОЛЬКО при согласии стратегии
            // гибели (`{ДИЗ 0x518C28}`, [`Self::retire_dead_body`]), а `FeralCarDeathStrategy`
            // отвечает `0` (`{ДИЗ 0x582164: xor al,al}`): такая сущность остаётся в реестре, обход
            // её выдаёт и пополняет — перенос, не дыра (`a_dead_body_is_out_of_the_game`); снятые
            // `disappear` или смертью с согласившейся стратегией не доходят — записи нет
            // (`sub_51F590`).
            let bodies = self
                .world
                .entities
                .walk(registry::ANY_KIND, started.code(), registry::ANY_PLACE)
                .map(|(number, entry)| {
                    (
                        number,
                        entry
                            .payload()
                            .placement()
                            .movement
                            .as_ref()
                            .map(|movement| movement.turn_start_mp),
                    )
                });
            turn::mp_restore(bodies)
        };
        let restored_total: i64 = restored.iter().map(|&(_, mp)| i64::from(mp)).sum();
        // `sub_51FCC0`: ПРИСВАИВАНИЕ в живой баланс — оставшееся у тела перезаписывается, не прибавляется.
        for &(index, mp) in &restored {
            if let Some(placement) = self.try_body_mut(index) {
                placement.current_mp = Some(mp);
            }
        }
        (restored, restored_total)
    }

    /// Проход №2 начала хода игрока: пополняет очки самой технике с ненулевой вместимостью.
    fn refill_player_vehicles(&mut self) {
        // Проход №2 — `{ДИЗ 0x55743E..0x557451}`: только сторона игрока, тройка `(0x200, 0xFF,
        // 0x3B0000)` — ОДНА ТЕХНИКА любой стороны:
        // ```text
        // 0x55743e  cmp  dword ptr [eax-4], 4    ; это сторона игрока?
        // 0x557442  jne  выход
        // 0x557444  push 0x3b0000 / push 0xff / push 0x200
        // 0x55744b  call 0x5205f0
        // ```
        // Тело цикла (`{ДИЗ 0x557484..0x5574B0}`): «экипаж» (vft[7]) техники — сама машина
        // (`sub_514BB0: mov eax, ecx; ret`), сторона её слова не 4, `прототип+0x5C`
        // (`VehicleInfo.capacity`, `sub_4714E0`) ненулевой → `sub_527570` пополняет очки САМОЙ
        // МАШИНЕ из колонки `movepoints` (`VehicleInfo+0x54`), SET-формой `sub_51FD00`. Пул —
        // [`PopulationPlacement::current_mp`] + [`PopulationPlacement::movement`]
        // (`vehicle_movement`, `turn_start_mp` = `movepoints`); вместимость —
        // [`PopulationPlacement::carrier_capacity`]. ОТСТУПЛЕНИЕ: бит-гард `0x100000` («не трогать
        // очки хода», `sub_51FD00`) не заведён — писателя нет.
        let vehicles: Vec<usize> = self
            .world
            .entities
            .walk(
                registry::KIND_VEHICLE,
                registry::ANY_TEAM,
                registry::ANY_PLACE,
            )
            .map(|(number, _)| number)
            .collect();
        for number in vehicles {
            let foreign = self
                .world
                .entities
                .entry(number)
                .is_some_and(|entry| entry.word().team() != registry::TEAM_PLAYER_SQUAD);
            if !foreign {
                continue;
            }
            let Some(payload) = self.world.entities.payload(number) else {
                continue;
            };
            if payload.placement().carrier_capacity == 0 {
                continue;
            }
            let refill = payload
                .placement()
                .movement
                .as_ref()
                .map(|movement| movement.turn_start_mp);
            if let (Some(mp), Some(placement)) = (refill, self.try_body_mut(number)) {
                placement.current_mp = Some(mp);
            }
        }
    }

    /// Шаги 2-7 обработчика начала хода для каждого тела стороны, чей ход начался, в порядке обхода.
    fn per_body_turn_steps(&mut self, started: turn::Side) {
        // turn26: шаги 2-6 `sub_530710` — тот же обход, в его порядке, по телу на итерацию. Оригинал делает все шаги ОДНОГО тела подряд (`sub_527570` зовёт `sub_530710` на каждое тело); здесь шаг 1 пачкой выше, шаги 2-6 пачкой здесь:
        // ни один шаг не читает чужое тело, разница наблюдаема только внутри тела, а там порядок буквальный.
        let in_combat = self.world.combat.current;
        let walked: Vec<usize> = self
            .world
            .entities
            .walk(registry::ANY_KIND, started.code(), registry::ANY_PLACE)
            .map(|(number, _)| number)
            .collect();
        for index in walked {
            // ШАГ 6 читает клетку под телом ДО займа placement: сидящему в машине (`sub_515EE0 != 0`, {ДИЗ 0x530710}) ветка опасности пропускается.
            let seated = self
                .world
                .entities
                .payload(index)
                .is_some_and(|payload| payload.carrier().is_some());
            let ground_fire = if seated {
                None
            } else {
                self.try_body(index).and_then(|placement| {
                    self.audio
                        .effects
                        .fire_amount_at(placement.hex)
                        .map(|amount| (placement.hex, amount))
                })
            };
            let Some(notes) = self.body_turn_start_steps(index, in_combat, ground_fire) else {
                continue;
            };
            self.report_body_turn_notes(index, notes);
        }
    }

    /// Шаги 2-7 одного тела (под займом placement); `None` — входной сторож: шагов нет.
    fn body_turn_start_steps(
        &mut self,
        index: usize,
        in_combat: bool,
        ground_fire: Option<(usize, f32)>,
    ) -> Option<BodyTurnNotes> {
        // ВХОДНОЙ СТОРОЖ `{ДИЗ 0x530733..0x530741}`: пула нет или HP уже 0 — тихий возврат из обработчика тела (je 0x530991, обычный эпилог) БЕЗ смерти: убитое до своего хода тело шагов не получает, но и не «умирает повторно».
        // Режим «бога» ([`Self::god_floor`]) читается ДО займа placement: огонь и периодический урон защищённого не убивают.
        let god = self.god_protects(index);
        let floor = |health: &mut crate::logic::health::Health| {
            if god && health.current < 1 {
                health.current = 1;
            }
        };
        // Потолок восстановления точности за ход (шаг 2) — до займа placement.
        let accuracy_per_turn = self.level.unit_inv_extra().accuracy_per_turn;
        let placement = self.try_body_mut(index)?;
        let mut health = placement.health?;
        if health.is_dead() {
            return None;
        }
        // YOLO «извлечение имплантов»: начало хода владельца снимает обездвиживание и двигает штраф вынутого импланта на шаг ([`PopulationPlacement::advance_implant_fades`]). Без записей — ничего (оригинал полей не знает).
        if placement.implant_shock || !placement.implant_fades.is_empty() {
            placement.advance_implant_fades();
        }
        let mut morale_note = None;
        let mut burn_note = None;
        let mut acc_recover: Option<i32> = None;
        let mut regen_note: Option<(i32, [f32; 3], crate::logic::health::Health)> = None;
        let mut ground_burn: Option<GroundBurn> = None;
        let mut died = false;
        // ШАГ 2a `{ДИЗ 0x530765..0x5307b3}`: мораль ниже потолка — прибавить `(int)(fibre * 10.0f)` (`sub_514480` = `Experience::apply_morale_delta`, зажим `0..=morale_max` и сообщение 0xE; боевого гейта у неё нет и здесь нет).
        if let Some(exp) = placement.experience.as_mut() {
            if exp.morale < exp.morale_max {
                let gain = (placement.fibre * 10.0) as i32;
                exp.apply_morale_delta(gain);
                morale_note = Some((gain, exp.morale));
            }
        }
        // ШАГ 2b `{ДИЗ 0x5307b8..0x530835}`: периодический урон `person+0xC4` с минусом в `sub_5142C0` (единственный писатель HP), штраф-слоты `sub_526B50`, запись {amount, тип 6 = flame}.
        // ⚠️ В `sub_526B50` оригинал подаёт НОМИНАЛЬНУЮ величину `+0xC4` (`[0x530809: mov esi,[ebp-0x20]` — до клампа HP), а не срезанную дельту; `apply` — сигнатура `sub_526B50`, знак оригинальный (урон положительный).
        // Пропорциональная половина rescale (`sub_526BE0`) не переносится: каналы точности `пул+0x28/+0x34` порт не ведёт.
        if placement.periodic_damage != 0 {
            health.apply_delta(-placement.periodic_damage);
            floor(&mut health);
            placement
                .stat_penalties
                .apply(placement.periodic_damage, health.current == health.max);
            placement.health = Some(health);
            died = health.is_dead();
            burn_note = Some((placement.periodic_damage, health.current));
        }
        if !died {
            // ШАГ 2 §2.2 `{ПСК sub_530710}`: точность получает `H[65] + min(config_recovery, H[68])` через тот же писатель `sub_518C80`, что снимал штраф; долг H[68] уменьшается на восстановленную часть (правило сдвига `sub_51FED0`: «прежний долг минус recovery», остаток переходит).
            // Переносится ДОЛГОВАЯ половина — `H[68]`, одно число ([`PopulationPlacement::run_accuracy_debt`]: «вернуть каналу» = уменьшить долг). `H[65]` — голова очереди электрического урона (`sub_514350`): [`PopulationPlacement::recover_electric`], тот же писатель `sub_518C80` с тем же боевым сторожем.
            // Лимит — `accuracy_per_turn` из `unit_inv.txt` (`{ДИЗ 0x530836 mov eax, [0x703EF4]}`, образ 20; [`crate::logic::unit_inv::UnitInvExtra::accuracy_per_turn`]). Позиция шага оригинальная: после периодического урона и до расхода MP (шаг 4); смерть на шаге 1 шаг 2 не получает.
            if in_combat {
                placement.recover_electric();
            }
            if placement.run_accuracy_debt > 0 {
                let recover = accuracy_per_turn.min(placement.run_accuracy_debt);
                placement.run_accuracy_debt -= recover;
                acc_recover = Some(recover);
            }
            // ШАГ 3 `{ДИЗ 0x530836..0x53087c}` — стоячие модификаторы точности — НЕ переносится: каналы `пул+0x28`/`пул+0x34` не моделируются, писателей полей-источников снимков (+0xD0/+0xDC/+0xF4) разведка не нашла (UNRESOLVED, `0x530710`).
            // ШАГ 4 `{ДИЗ 0x530881..0x530897}`: `person+0xE8` с минусом в `sub_518DF0` — ТОТ ЖЕ пул+0x0C, что заливал шаг 1, тот же шов `spend_mp` (боевой гейт и зажим нулём внутри). Сдвиг `sub_51FED0` — ниже, только для колец шока и электричества; рассылка `sub_5299B0` на начале хода не переносится.
            if let Some(mp) = placement.current_mp {
                placement.current_mp = Some(crate::logic::movepoints::spend_mp(
                    mp,
                    placement.mp_correction,
                    in_combat,
                ));
            }
            // `sub_51FED0` безусловно, после чтения очередей: кольца шока и электричества сдвигаются на слот.
            placement.shift_stun_queues();
            // ШАГ 6 `{ДИЗ 0x530710}`: тело на клетке с `cell+0x2C != 0` (сайт `RiskSiteImp`, писатель — `sub_52E7A0`: `[клетка+44] = сайт` для трёх клеток клина) получает через слот 2 синглтона `sub_584B60` (`sub_584A50`, маска `15`) удар типа 6 = flame величиной `RiskSiteImp+4` (`sub_516700`).
            // БЕЗ счётчика шагов и БЕЗ `% 5` (он только у `PassDrv`, шаг ходьбы): стоящий в огне горит на КАЖДОМ начале своего хода, пока клин жив. Поле не сгорает от применения, поэтому на следующем ходу — снова.
            if let Some((hex, amount)) = ground_fire {
                if let crate::logic::damage::DamageOutcome::Health(points) =
                    crate::logic::damage::route(
                        amount,
                        crate::logic::items::DamageType::Flame,
                        placement.resistances,
                    )
                {
                    let before = health.current;
                    health.apply_delta(-points);
                    floor(&mut health);
                    placement
                        .stat_penalties
                        .after_health_change(health.current - before, health);
                    placement.health = Some(health);
                    ground_burn = Some(GroundBurn {
                        hex,
                        amount,
                        points,
                        health_before: before,
                        health_after: health,
                    });
                }
            }
            // ШАГ 6, проверка пустого пула `{ДИЗ 0x530905..0x53091b}`: HP == 0 → тот же трамплин смерти (после ожога он достижим).
            died = placement.health.is_some_and(|h| h.is_dead());
            // ШАГ 7 ≙ КОНЕЦ `sub_530710` `{ДИЗ 0x530933..0x53098D}` (контракт §1.2): регенерация — накопленный бонус `A[19]` подаётся единственному писателю HP `sub_5142C0` ([`Health::apply_delta`], кламп 0..=max), фактическая дельта (`actual`) решает про сообщение/эффект/пересчёт ранений.
            // Не расход аптечки и не rescale `sub_526BE0` — источник накопленный; живой писатель канала — установка health-импланта ([`Self::apply_implant_writer`], type 2). Доза не сгорает.
            if !died && placement.regeneration != 0 {
                let before = health.current;
                health.apply_delta(placement.regeneration);
                let actual = health.current - before;
                if actual != 0 {
                    // Заметка наружу: сообщение/эффект/раны требуют `&self` ([`Self::announce_healing`], [`StatPenalties`]); порядок оригинала `sub_529C10` → `sub_526BE0` → `sub_526B50(-actual)` — после займа placement.
                    placement.health = Some(health);
                    regen_note = Some((actual, placement.position, health));
                }
            }
        }
        Some((
            died,
            morale_note,
            burn_note,
            acc_recover,
            regen_note,
            ground_burn,
        ))
    }

    /// Хвосты шагов 2-7: телеметрия, сообщения лечения, смерть тела.
    fn report_body_turn_notes(&mut self, index: usize, notes: BodyTurnNotes) {
        let (died, morale_note, burn_note, acc_recover, regen_note, ground_burn) = notes;
        if let Some((gain, morale)) = morale_note {
            self.note_trace(
                "morale",
                None,
                Some(index),
                format!("delta={gain} morale={morale}"),
            );
        }
        if let Some((amount, hp)) = burn_note {
            self.note_trace(
                "turn_burn",
                None,
                Some(index),
                format!("periodic={amount} hp={hp}"),
            );
        }
        // Хвост шага 2 — телеметрия. Клампы/событие 0xF писателя `sub_518C80` недостижимы ([`PopulationPlacement::effective_accuracy`]).
        if let Some(recover) = acc_recover {
            let debt = self.body(index).run_accuracy_debt;
            self.note_trace(
                "turn_accuracy_recover",
                None,
                Some(index),
                format!("recover={recover} debt={debt}"),
            );
        }
        // Хвост шага 6: раны в живые каналы (`sub_526BE0` рядом с `sub_526B50`) и телеметрия ожога.
        if let Some(burn) = ground_burn {
            // Удар идёт через `EntityDamagerImp` с флагами `0xF` (`push 0xf` у `0x5308FC`): бит 4 — строка ленты `aiu_entity_damaged` ({ДИЗ} `sub_584D60` → `sub_5299B0`), как у пули и взрыва.
            if burn.points > 0 {
                self.announce_damage_pairs(
                    index,
                    &[(burn.points, crate::logic::items::DamageType::Flame)],
                );
            }
            self.wound_channels_after_health_change(
                index,
                burn.health_after.current - burn.health_before,
                burn.health_after,
            );
            // Бит `8` флагов `0xF`: событие `5` шины с нулевым атакующим ([`Self::note_civilian_hit_without_attacker`]).
            self.note_civilian_hit_without_attacker(index);
            self.note_trace(
                "turn_ground_fire",
                None,
                Some(index),
                format!(
                    "hex={} fire={} damage={} hp={}",
                    burn.hex, burn.amount, burn.points, burn.health_after.current
                ),
            );
            eprintln!(
                "kdrport level {}: body #{index} stands in ground fire at hex {} -- start of turn, {} flame damage, hp {} -> {}{}",
                self.level.name,
                burn.hex,
                burn.points,
                burn.health_before,
                burn.health_after.current,
                if died { ", DEAD" } else { "" },
            );
        }
        // Хвост шага 7 — порядок буквальный по §1.2: `sub_529C10` (сообщение+эффект) → `sub_526BE0` (rescale каналов, порт их ведёт, [`Self::wound_channels_after_health_change`]) →
        // `sub_526B50(H, -actual)` (раны, знак оригинала: лечение с минусом, [`StatPenalties::after_health_change`] разворачивает).
        if let Some((actual, at, health)) = regen_note {
            self.announce_healing(index, at, actual);
            if let Some(placement) = self.try_body_mut(index) {
                placement.stat_penalties.after_health_change(actual, health);
            }
            // Лечение возвращает каналы той же долей (`sub_526BE0`, +Δ).
            self.wound_channels_after_health_change(index, actual, health);
            self.note_trace(
                "turn_regen",
                None,
                Some(index),
                format!("healed={actual} hp={}", health.current),
            );
        }
        if died {
            // `{ДИЗ 0x530917..0x53091b}` `sub_518BC0(тело, 0)` — «die(X)» без убийцы: досрочный return из обработчика тела (ret 4, не break), шаги 4-6 и LABEL_19 тела пропускаются; остальные тела обход продолжает.
            self.retire_dead_body(index, false, None);
        }
    }

    /// Сброс кэша оверлея и баннер начала хода.
    fn announce_turn_start(&mut self, started: turn::Side, refilled: usize, restored_total: i64) {
        // Пополненный якорь делает кэш оверлея дальности устаревшим (построен по балансу до пополнения), не двигая гекс: кэш сбрасывается руками ([`Self::grid_overlay_layers`], «when `front` is rebuilt»).
        self.overlay.invalidate();
        // ЖИВЫХ: строка не должна заявлять 21 врага там, где несколько уже мертвы.
        let side_body_count = self
            .bodies()
            .filter(|(_, placement)| {
                turn::side_of_team(&placement.team) == Some(started) && !placement.is_gone()
            })
            .count();
        // Один громкий баннер на ход: иначе лог живого прогона — сотни строк ходьбы без границ между ходами.
        self.turn.counter += 1;
        eprintln!(
            "\n================ TURN {:>3}  |  {started:?}  |  {side_body_count} bodies, \
             {} refilled ({restored_total} MP)  |  combat_mode={} ================",
            self.turn.counter, refilled, self.world.combat.current,
        );
    }

    /// Вторая половина `sub_557510`: пятёрка итератора кладётся в поле, делается ПЕРВЫЙ шаг
    /// (`sub_556CA0`); `{ДИЗ 0x557555..0x55758E}`, порядок буквальный:
    /// ```text
    /// 0x557555  push 0x3b0000      ; где -- не сужать
    /// 0x55755a  push [edi-4]       ; чей -- МОЯ команда, поле объекта +4
    /// 0x55755d  push 0x700         ; вид -- все три
    /// 0x55756d  call 0x5205f0      ; begin
    /// 0x557576  lea  ecx,[edi+4]   ; ...и пятёрка КОПИРУЕТСЯ В ПОЛЯ ОБЪЕКТА
    /// 0x55758e  call 0x556ca0      ; первый шаг
    /// ```
    /// После пересчёта очков: первым `sub_557510` зовёт базовую `sub_5573C0` (`{ДИЗ 0x557524}`) =
    /// [`Self::begin_side_turn`]. ⚠️ Маска «чей» `0x04` как у [`Self::player_squad_people`]
    /// (`объект+4` у `HumanPlayer` — команда игрока); вид `0x700`, не `0x100`: обход хода берёт и
    /// технику отряда.
    pub(in crate::level::scene) fn open_player_turn_walk(&mut self) {
        self.turn.begin_player_walk(&self.world.entities);
        // `sub_556CA0` — тело ОДНОГО шага, то же, что в цикле кадра, без продвижения курсора: `sub_5205F0` уже поставил его на первую подходящую запись.
        self.visit_player_turn_walk();
    }

    /// ≙ `sub_557090`, тик кадра `HumanPlayer` (слот 2 таблицы `0x693164`); `[ДИЗ
    /// 0x557090..0x55714C]` — цикл с вершиной `0x5570A0`:
    /// ```text
    /// вершина:
    ///   если (пятёрка == конец)   -> выход          ; 0x5570BE
    ///   если (sub_5AD010() != 0)  -> выход          ; 0x5570C7 -- реакция ещё играет
    ///   sub_513AF0(&пятёрка)                        ; 0x5570CC -- ОДИН шаг
    ///   если (пятёрка == конец) { sub_550490(...,1); jmp вершина }   ; 0x5570FF
    ///   иначе                    { тело шага;        jmp вершина }   ; 0x557133
    /// ```
    /// ⛔ Оба хвоста возвращаются на вершину: «одна запись за кадр» — неверное чтение
    /// ([`TurnState::player_walk`]); «занято» спрашивается ДО шага, конец — дважды. ⚠️ Хвост
    /// `sub_54F6E0` — разведка установила одно: он хвост `sub_557090` (`{ДИЗ 0x557138..0x557142}`
    /// `sub_54F6E0(sub_54F5D0(), аргумент_тика)`), чем является — не прочитано; насос форм (веха
    /// `M8`, {ДИЗ} «занят `+4` — гоняем его, иначе `current->tick(out)`») — [`UiRoot::forms`]`.pump`,
    /// строкой в [`Self::pump_turn_ring`].
    pub(in crate::level::scene) fn advance_player_turn_walk(&mut self) {
        loop {
            if self.turn.player_walk.is_end() {
                return;
            }
            // `sub_5AD010` — и вопрос, и отцепление: без играющей реакции она отписывается от тела и обнуляет своё поле ([`panic::PanicPlayer::busy`]).
            if self.turn.panic_player.busy(false) {
                return;
            }
            self.turn.player_walk.step(&self.world.entities);
            self.visit_player_turn_walk();
        }
    }

    /// Тело одного шага обхода хода — общее у `sub_556CA0` и цикла `sub_557090`: `{ПСК 0x556CA0}`,
    /// 116 байт; та же четвёрка в `sub_557090` (`{ДИЗ 0x5570F1..0x55712E}`):
    /// ```text
    /// если (пятёрка == конец)  ->  sub_550490(FormMgr, 1)            ; «ход отдан игроку»
    /// иначе                    ->  sub_5AD060(*текущая);             ; тело -- объекту паники
    ///                              если sub_5ACFE0(): sub_550B40(FormMgr, слот5(текущая));
    ///                              sub_5AD010();
    /// ```
    /// Гейта «своё ли тело» нет: обход масками `(0x700, моя команда, 0x3B0000)` выдаёт уже своих.
    /// (решение владельца) ЕДИНСТВЕННАЯ дверь паники: `sub_550B40` строит по ключам `aiu_*_panic`
    /// строку «%s в панике/шоке/ярости» в ленту (`sub_492000` + `dword_70D7B8`), экрана не
    /// поднимает (`PanicScreen.txt` в КДР нет, только в стоке `datavz`); вторая дверь порта (оценка
    /// «по попаданию», «Блок F-b») снята — оригинал оценивает панику только в начале хода. ⚠️
    /// [`Self::open_screen`] при незагруженном экране печатает строку, возможно каждый ход; на
    /// поставке недостижимо (`PanicScreen` грузится, проверено на `h_house`), у модификации без
    /// файла строка пойдёт потоком.
    pub(in crate::level::scene) fn visit_player_turn_walk(&mut self) {
        let Some(number) = self.turn.player_walk.slot() else {
            // `sub_550490(FormMgr, 1)` — обход кончился, занавес поднят, ход у игрока.
            self.ui.forms.enter_game(&mut self.ui.screens);
            // (решение владельца) Ход вернулся игроку: камера летит к бойцу, выбранному до сдачи хода; без выбора остаётся там, где её оставил ход ИИ.
            // Только ВОЗВРАТ хода (счётчик > 1): первый ход начинается при загрузке, там камеру ставят вход на уровень, сейв и сценарий.
            if self.turn.counter > 1 {
                if let Some(position) = self.focus_subject_position() {
                    self.center_camera_on_body(position);
                }
            }
            return;
        };
        // `sub_556CA0` целиком: `sub_5AD060` (оценка селектора + assign), при поведении — `sub_550B40` (СТРОКА В ЛЕНТУ, не экран), затем `sub_5AD010`. Оценка и строка — в [`Self::refresh_panic`]; `None` (нет морали/таблицы/тела) читается как `Normal`, как у `AiSide::panic_gate`.
        let state = AiWorld::refresh_panic(self, number).unwrap_or(panic::PanicState::Normal);
        self.turn.panic_player.assign(number, state);
        // `sub_5AD010()` последней строкой шага — то самое отцепление.
        self.turn.panic_player.busy(false);
    }

    /// Сторона, чей сейчас ход (`TurnState::ring`): для проверок порядка хода без [`Self::on_event`]. `None` до sentinel-кадра драйвера и для кода стороны, которого нет в [`turn::Side`].
    #[must_use]
    pub fn current_turn_side(&self) -> Option<turn::Side> {
        self.turn.current_side()
    }
}

/// Тело, поворачивающее НА МЕСТЕ — `RotateActivity` порта (vtable `0x697F50`, тик `sub_5BCBC0`). `thinkAttack` ставит её ВМЕСТО выстрела, пока тело не повернуто на цель ([`crate::logic::activity::is_turned_onto`], порог `AIM_EPSILON` = 6 градусов),
/// `thinkLookRound` — по одной на отрезок трёхшагового разворота. Отдельна от [`ActiveMovement`]: [`crate::logic::movement::MovingBody::start`] по построению отвергает пустой маршрут, и у оригинала это два разных класса.
pub(in crate::level::scene) struct ActiveRotation {
    /// Индекс в [`GameScene::bodies`].
    pub(in crate::level::scene) index: usize,
    /// Куда поворачивает тело, в хранимой конвенции курса ([`crate::logic::facing`]).
    pub(in crate::level::scene) target_facing: f32,
    /// Как [`ActiveMovement::camera_follows`] — ответ `sub_52AB50` для этой активности.
    pub(in crate::level::scene) camera_follows: bool,
    /// `sub_5BC980` `+0x2C`: очки хода, которые поворот ещё должен заплатить — снимок [`crate::logic::movepoints::turn_cost`] (`sub_527830`) при построении; [`Self::bill`] расходует по ходу взмаха.
    /// РЕЗЕРВ, не накопитель: оригинал платит по очку за пересечение порога и сбрасывает остаток в момент завершения, сумма поворота всегда равна снимку.
    pub(in crate::level::scene) mp_reserve: i32,
    /// `sub_5BC980` `+0x1C`: курс, при котором последнее очко оплачено. Оригинал оставляет `0` в конструкторе и пишет живой курс на ПЕРВОМ тике; порт пишет то же на шаг раньше (между ними тело повернуть нечем), дельта первого тика нулевая.
    pub(in crate::level::scene) billing_mark: f32,
    /// `sub_5BC980` `+0x24`: на сколько тело должно провернуться мимо [`Self::billing_mark`], чтобы задолжать очко. Оригинал снимает сюда `dword_703F64`, порт — [`crate::logic::unit_inv::UnitInv::turn_threshold_radians`] (значение, которым поставочный `unit_inv.txt` перезаписывает глобал).
    /// `0.0` без `unit_inv.txt`: порога нет, [`Self::mp_reserve`] тоже `0`.
    pub(in crate::level::scene) billing_threshold: f32,
    /// `sub_5BC980` `+0x30`, ИНВЕРТИРОВАНО: оригинал хранит `((flags & 1) == 0)` («биллинг выключен»), здесь «биллинг включён» — поле читается как код, который его проверяет.
    /// Бит `0` маски `thinkAttack`/`thinkLookRound` строит звено `UpdateMPDrv`, берущее очко, и гейтит сброс в конце. Обе маски порта ([`crate::logic::activity::MASK_ROTATE_AIM`], [`crate::logic::activity::MASK_ROTATE_SWEEP`]) несут его — платятся и поворот на цель, и каждый отрезок обзора;
    /// поле нужно, потому что бит — аргумент вызова, а не свойство класса.
    pub(in crate::level::scene) billing_enabled: bool,
    /// YOLO «не показывать бой ИИ с ИИ»: поворот проходит сразу, как у ненарисованного тела ([`GameScene::ai_brawl_hidden_walk`]). Выключено — всегда `false`.
    pub(in crate::level::scene) brawl_hidden: bool,
}

impl ActiveRotation {
    /// `sub_5BCBC0`, шаги 5 и 7: сколько очков этот тик снимает с тела. Два отдельных списания, которые складываются:
    /// * шаг 5 — `|cur - +0x1C| > +0x24 && +0x2C > 0` платит ровно ОДНО очко и переметивает: игрок видит, как очки утекают по ходу взмаха;
    /// * шаг 7 — на тике завершения `sub_5BCB50(unit, -(+0x2C))` платит остаток резерва. Минус вводил в заблуждение (прочитали как возврат): `sub_5BCB50` ПРИБАВЛЯЕТ аргумент, отрицательный — это списание.
    ///   Инвариант тестов: завершённый поворот стоит ровно начальное [`Self::mp_reserve`] = [`crate::logic::movepoints::turn_cost`], крупны тики или мелки; тик, перемахнувший несколько порогов, лишнего даром не получает — остаток собирает шаг 7.
    ///   Сравнение — простой `fabs` оригинала без свёртки по кратчайшей дуге (`sub_527830` сворачивает, это нет): поворот через шов `0`/`2pi` читает одну огромную дельту и платит очко раньше; ИТОГ не меняется (резерв ограничивает шаг 5, шаг 7 доплачивает). Свёртка была бы выдумкой.
    pub(in crate::level::scene) fn bill(&mut self, heading: f32, reached: bool) -> i32 {
        if !self.billing_enabled || self.billing_threshold <= 0.0 {
            return 0;
        }
        let mut spent = 0;
        if self.mp_reserve > 0 && (heading - self.billing_mark).abs() > self.billing_threshold {
            self.mp_reserve -= 1;
            self.billing_mark = heading;
            spent += 1;
        }
        if reached {
            spent += self.mp_reserve;
            self.mp_reserve = 0;
        }
        spent
    }
}
