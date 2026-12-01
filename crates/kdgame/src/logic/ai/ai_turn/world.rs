//! Трейт `AiWorld`: всё, что сторона ИИ спрашивает у мира и заказывает ему.

use super::*;

/// Сцена, как она нужна ИИ. Реализуется `level::scene::GameScene`; тесты реализуют на таблице чисел, ради чего это и трейт.
pub trait AiWorld {
    /// Снимок мира для строки `STALL` при срабатывании страховки: активности в полёте, очередь актов, окна, занавес. Тестовые миры молчат.
    fn diagnostic_snapshot(&self) -> String {
        String::new()
    }
    /// Гейт `sub_5C3800`: вне боя лист не думает вовсе.
    fn in_combat(&self) -> bool;
    /// Все живые тела стороны в устойчивом порядке.
    fn side_bodies(&self, side_code: i32) -> Vec<usize>;
    /// Мировые вопросы одного тела.
    fn sense(&self, body: usize) -> Sensed;
    /// Все враги, которых тело видит СЕЙЧАС: видимое множество `thinkAttack` (`sub_5B4950` тела; ответ группы `sub_5B4AC0` тоже сюда, потому что `thinkBase` скармливает телу
    /// групповой доклад как цель). Список игнорирования НЕ вычтен: [`AiSide::tick`] делает это по собственному списку узла, как `sub_5B7F10` у движка. По умолчанию пусто, что значит
    /// «единственная цель, названная `sense`, и есть всё»: [`AiSide::tick`] откатывается к этому.
    fn visible_targets(&mut self, _body: usize) -> Vec<usize> {
        Vec::new()
    }
    /// Может ли тело стрелять по этой цели сейчас: пер-цельная половина [`Sensed::aimed_at_target`], спрашивается, когда фокус узла уходит с цели, вокруг которой строился `sense`. По умолчанию `false` (узел не стреляет).
    fn aimed_at(&self, _body: usize, _target: usize) -> bool {
        false
    }
    /// {РЕШ YOLO «Безоружная техника высаживает водителя», `port.yolo.disarmed_driver`} Машина ИИ `body` с пустым боезапасом: мир высаживает из неё водителя (один раз на машину, [`crate::logic::dismount`]) и отвечает `true` — машина, из которой вышел водитель, сдаёт ход, не думая и не пытаясь стрелять.
    /// `false` — галка выключена, у машины есть патроны, водителя нет по данным (робот) или ему некуда встать: ход идёт как у оригинала. По умолчанию `false`.
    fn disarmed_machine_stands_down(&mut self, _body: usize) -> bool {
        false
    }
    /// Машина не достаёт цель: пер-цельная половина [`Sensed::out_of_reach`] (отказ `sub_5283B0` с кодом `4`). По умолчанию `false`: у человека проверки дальности нет.
    fn out_of_reach(&self, _body: usize, _target: usize) -> bool {
        false
    }
    /// Повёрнуто ли тело на цель: пер-цельная половина [`Sensed::turned_onto_target`]. По умолчанию `true`: молчащий мир не держит поворот на угле.
    fn turned_onto(&self, _body: usize, _target: usize) -> bool {
        true
    }
    /// Выстрелить в цель; `false`, если выстрела не было (отклонён сразу).
    fn fire(&mut self, body: usize, target: usize) -> bool;
    /// Выстрел `body` по `target` уже отказан ЛИНИЕЙ ОГНЯ (стена или тело на линии), и тела с тех пор не сдвинулись: у движка — прерывание `1` первой пули очереди. По умолчанию `false`: молчащий мир линию не закрывает.
    fn line_refused(&self, _body: usize, _target: usize) -> bool {
        false
    }
    /// Синхронный отказ фабрики выстрела кончает ход ходячего человека (`sub_5A00D0`/`sub_5A5B10`): урон `sub_527160` доходит до цели или ОД хватает не больше чем на две клетки. `false` — фаза `1`, перевыбор клетки обстрела. По умолчанию `true`.
    fn refused_shot_ends_turn(&self, _body: usize, _target: usize) -> bool {
        true
    }

    /// Гранатная ветка `thinkAttack` штурмовика (`5A5B10:375-381`). Шов меняет РУКИ и отвечает, пора ли бросать: `true` — граната уже в руках и гейт прошёл (`sub_5B7900` &&
    /// (`sub_5B77E0(AssaultWC) == 0` || `sub_5B4310`)), бросок делает следующий [`AiWorld::fire`] (руки с гранатой ≙ активный предмет у ИИ-тела). `false` — гранат нет либо гейт не прошёл
    /// (руки возвращены штурмовому оружию, побочка-хвост `sub_5B77E0`). Спрашивает только штурмовой класс.
    fn arm_grenade(&mut self, _body: usize, _target: usize) -> bool {
        false
    }
    /// Начать идти к цели; `false`, если ни один шаг не начат. Делает ТОЛЬКО `AssaultEnemyNode`: в `FixedEnemyNode::thinkAttack` (`sub_59CEB0`) хода на цель нет нигде ([`AiWorld::reposition`]).
    fn approach(&mut self, body: usize, target: usize) -> bool;

    /// `|F|thinkAttack: выбираем лучшую точку и идем в нее`: выбрать клетку обстрела
    /// (`FixedHexComparator`) и идти.
    ///
    /// `sub_59CEB0`, блок под `*(this+12) == 1`, первый проход хода:
    ///
    /// ```asm
    /// 0x0059d213  call 0x5b5450            ; the body's path entity
    /// 0x0059d21c  call 0x55c270            ; flood its pass field
    /// 0x0059d23c  lea  eax, [edi + 0x4c]   ; the node's CACHED candidate list (built once, r=10)
    /// 0x0059d244  call 0x5b54f0            ; keep the reachable ones (strict = 1)
    /// 0x0059d253  call 0x5b30f0            ; FixedHexComparator(owner, target)
    /// 0x0059d261  call 0x5b48a0            ; best = min_element(candidates, comp)
    /// 0x0059d26b  mov  [edi + 0x40], ecx   ; store the winning cell on the node
    /// 0x0059d278  mov  dword ptr [edi + 0xc], 2
    /// 0x0059d27f  call 0x5b5370            ; the body's own cell
    /// 0x0059d28c  jne  0x59d324            ; differs -> route to it and queue the walk
    /// 0x0059d353  call 0x55c2e0            ; build the route
    /// 0x0059d36a  call 0x5b81b0            ; queue the MoveActivity (0x3a7)
    /// ```
    ///
    /// Если победитель — клетка, где тело уже стоит, `jne` не берётся и исполнение падает в
    /// `switch` прерываний: `false` = «стой и стреляй». `sub_59CEB0` НЕ ведёт фиксированное тело на
    /// цель через [`AiWorld::approach`]. `kind` — вся разница классов листьев
    /// (`AiSide::comparator_for`, [`HexComparatorKind`], [`LeafNode::comparator_kind`]); по
    /// умолчанию `false`, чтобы мир без фиксированных листьев (двойник `turn_ring`) компилировался.
    fn reposition(&mut self, _body: usize, _target: usize, _kind: HexComparatorKind) -> bool {
        false
    }
    /// Начать идти ОТ `from`; `false`, когда бежать некуда.
    fn flee(&mut self, body: usize, from: usize) -> bool;
    /// На каком гексе стоит `body`, чтобы узел отличал «дошел до заданной точки» от «идем в заданную точку»; `None` для тела вне сетки.
    fn body_hex(&self, body: usize) -> Option<usize>;

    /// `thinkPatrol`: «дошел до заданной точки - выбирает новую»: выбрать СЛЕДУЮЩУЮ точку патруля.
    ///
    /// Оригинал (`sub_5A13D0`, прочитан целиком; разведка `0x5A13D0`) строит поле проходимости тела через `sub_55C270` (`PassFieldCalcer` в цепочке `Drv` с `MPLimitDrv`, так что множество ограничено ОЧКАМИ ХОДА) и берёт
    /// РАВНОМЕРНО СЛУЧАЙНЫЙ элемент `sub_5B54A0` -> `sub_510C20`. Компаратора и радиуса нет: `HexComparator` принадлежит `thinkAttack`, а `22.0` — дальность ТРЕВОГИ группы (`sub_596A40`), к патрулю отношения не имеет.
    /// `None` — «мне некуда ходить!!!»: пустое множество кандидатов, оригинал кончает ход там, где тело стоит.
    fn patrol_draw(&mut self, body: usize) -> Option<usize>;

    // Швы `CivilianNode`; по умолчанию пусты (мир без гражданских компилируется), и гражданский тогда читает «бюджета нет» и сразу отдаёт ход.

    /// `sub_510C20(n)`: равномерное целое на `[0, n - 1]` от генератора уровня.
    fn roll_int(&mut self, _n: u32) -> u32 {
        0
    }
    /// `sub_510BE0()`: равномерное вещественное на `[0, 1]`. По умолчанию `1.0`, не `0.0`: каждый гейт здесь `draw <= threshold`, и миру без генератора нельзя отдавать удачный конец каждого броска.
    fn roll_real(&mut self) -> f32 {
        1.0
    }
    /// Слот 3 `CheckPoints`: точка, к которой гражданский идёт сейчас (выбирается, если ещё нет).
    fn civilian_point(&mut self, _body: usize) -> Option<CheckPoint> {
        None
    }
    /// Слот 5 `CheckPoints`: к следующей точке; `CircleCheckPoints::operator++` (`sub_523EF0`) — новая выборка вокруг клетки СПАВНА тела.
    fn civilian_next_point(&mut self, _body: usize) {}
    /// `sub_5AE170(body, facing, 3)`: поворот на собственное направление точки маршрута.
    fn civilian_turn(&mut self, _body: usize, _facing: f32) -> bool {
        false
    }
    /// `sub_5993A0`: `(*(vtbl + 12))(character)` ([`CivilianWorld::range`]).
    fn civilian_range(&self, _body: usize) -> i32 {
        0
    }
    /// `sub_5B23E0(sub_516680(character))` ([`CivilianWorld::wander_budget`]).
    fn civilian_wander_budget(&self, _body: usize) -> i32 {
        0
    }
    /// `sub_597BA0` ([`CivilianWorld::weapon_nearby`]).
    fn civilian_weapon_nearby(&self, _body: usize) -> bool {
        false
    }
    /// `sub_516A10(character, 1)` с непустым стеком.
    fn civilian_loaded_weapon(&self, _body: usize) -> bool {
        false
    }
    /// Только `sub_516A10(character, 1)` ([`CivilianWorld::has_weapon`]).
    fn civilian_has_weapon(&self, _body: usize) -> bool {
        false
    }
    /// Перезарядка `sub_599EA0` из собственного контейнера ([`CivilianWorld::reload`]).
    fn civilian_reload(&mut self, _body: usize) -> bool {
        false
    }
    /// `sub_545F70(entity->graphHuman(), 1 | 2)` ([`CivilianWorld::set_gait`]). Собственный шов `set_gait` мира, не новый механизм: уровень реализует его тем же вызовом, что кнопки позы, и испуганный гражданский оценивается и анимируется как приказанное бежать тело игрока.
    fn civilian_set_gait(&mut self, _body: usize, _gait: Gait) {}
    /// Скан тел `sub_598550`.
    fn civilian_hostile(&self, _body: usize, _factions: u32) -> Option<usize> {
        None
    }
    /// `my position - his position`.
    fn civilian_away_from(&self, _body: usize, _target: usize) -> Option<[f32; 3]> {
        None
    }
    /// Проекция `sub_5993A0`: `range * direction` от собственной клетки тела.
    fn civilian_flee_cell(&self, _body: usize, _away: [f32; 3], _range: i32) -> Option<usize> {
        None
    }
    /// Тот же тест для запасного смещения `(dx, dy)` от текущей клетки.
    fn civilian_cell_offset(&self, _body: usize, _dx: i32, _dy: i32) -> Option<usize> {
        None
    }
    /// `sub_5B59A0`: ближайший объект типа `7`.
    fn civilian_interest_cell(&mut self, _body: usize) -> Option<usize> {
        None
    }
    /// Охота состояния `9` мирного: первый достижимый лежащий ствол В РУКИ (`sub_599EA0`, else-ветка); `false` — оружия в досягаемости нет.
    fn civilian_take_ground_weapon(&mut self, _body: usize) -> bool {
        false
    }
    /// Событие `5` наблюдателя `sub_59AD60`, забранное и погашенное. Движок доставляет его в момент попадания урона; порт паркует на теле и отдаёт в следующем кадре стороны гражданских,
    /// потому что узел живёт на [`AiSide`], а сторона идёт только в свой ход (между двумя моментами гражданский всё равно не может действовать).
    fn take_civilian_hit(&mut self, _body: usize) -> Option<Option<CivilianAttacker>> {
        None
    }

    // Швы классов БОТОВ; по умолчанию пусты (мир без ботов компилируется), и бот тогда не видит никого и никуда не дойдёт, кончая ход на месте.

    /// `sub_5B4CB0(myId, &out, 256)` / `sub_5B4E00(..., zone)` ([`super::ai_bot::BotWorld::visible_targets`](crate::logic::ai::ai_bot::BotWorld::visible_targets), там и почему маска не воспроизведена).
    fn bot_visible_targets(&mut self, _body: usize, _zone: Option<BotZone>) -> Vec<usize> {
        Vec::new()
    }
    /// `sub_55C270(entity, 0, &out, 4)`, пересечённое с зоной, если она есть.
    fn bot_reachable_cells(&mut self, _body: usize, _zone: Option<BotZone>) -> Vec<usize> {
        Vec::new()
    }
    /// `sub_5B5CF0(me, target)`.
    fn bot_can_see(&self, _body: usize, _target: usize) -> bool {
        false
    }
    /// `sub_5B5C70(target, zone)`.
    fn bot_target_in_zone(&self, _body: usize, _target: usize, _zone: BotZone) -> bool {
        false
    }
    /// `sub_55CC20(target)` + `sub_55CAA0(target)`: свободная клетка у цели, записанная волной при столкновении ([`crate::logic::path::PassField`], таблица блокеров); `None` — «к цели нельзя подойти» (`0x6956B0`).
    fn bot_approach_cell(&mut self, _body: usize, _target: usize) -> Option<usize> {
        None
    }
    /// `sub_5B71F0(myId, &(mine + (1, 1, 1)), ...)`: выстрел ремонтного бота в воздух.
    fn bot_repair_shot(&mut self, _body: usize) -> bool {
        false
    }
    /// Домашняя клетка `t_bot`: `this + 32` из `sub_598390`, центр его зоны. Читается из мира, а не с узла: движок берёт её из ПОТОКА СЕЙВА, которого у порта нет; клетка расстановки на момент сборки узла — та же информация.
    fn bot_home_cell(&self, _body: usize) -> Option<usize> {
        None
    }

    /// Слот 3 маршрута.
    fn bus_cell_kind(&self, _body: usize, _cell: usize) -> RouteCell {
        RouteCell::Plain
    }
    /// Слот 4 маршрута.
    fn bus_entry_cell(&mut self, _body: usize) -> Option<usize> {
        None
    }
    /// Слот 5 маршрута.
    fn bus_next_leg(&mut self, _body: usize, _from: usize) -> Option<Vec<usize>> {
        None
    }
    /// `sub_5977D0`.
    fn bus_lane_clear(&mut self, _body: usize) -> bool {
        false
    }
    /// `sub_515A60(data, 1)`.
    fn bus_mark(&mut self, _body: usize) {}
    /// `sub_597C10`.
    fn bus_take_off_map(&mut self, _body: usize) {}
    /// `sub_598770` целиком.
    fn bus_drop_passengers(&mut self, _body: usize) -> bool {
        false
    }
    /// `sub_547930` + `sub_554FE0`/`sub_555150` + `sub_55CD10`.
    fn bus_put_on_map(&mut self, _body: usize, _cell: usize) -> bool {
        false
    }
    /// `sub_5AD870(bus, &path, 0x42)`.
    fn bus_drive(&mut self, _body: usize, _path: &[usize]) -> bool {
        false
    }

    /// `*(byte)(entity->slot5() + 36) = 1`: принудительно перевести селектор паники тела в `shock` без броска. Это первая ветка `panic.txt`, а узел-паникёр — её писатель (`super::ai_civil`).
    fn force_shock(&mut self, _body: usize) {}

    /// Первая половина `sub_5AD060`: оценить селектор паники тела (мораль против `panic.txt`, флаг `+36` потребляется первым) и вернуть состояние, которое паркует синглтон. Зовётся ТОЛЬКО в начале хода узла,
    /// `AiSide::panic_gate` с `assign`. `None` — «нет такого тела / таблицы паники», читается `Normal`.
    fn refresh_panic(&mut self, _body: usize) -> Option<crate::logic::panic::PanicState> {
        None
    }

    /// Вопрос `sub_5AD010`: играет ли ещё реакция паники тела, которую ведёт синглтон. Любой мир порта отвечает `false` ([`super::panic::PanicPlayer`](crate::logic::ai::panic::PanicPlayer): активности паники нет, `Mood` решает три состояния за кадр); шов оставлен для будущей подсистемы.
    fn panic_reaction_playing(&self, _body: usize) -> bool {
        false
    }

    /// `thinkPatrol`: «идем в заданную точку»: маршрут к сохранённой точке и постановка ходьбы. `false` — пустой маршрут оригинала, при нём он сбрасывает сохранённую точку на место тела, а не кончает ход.
    fn patrol_walk(&mut self, body: usize, target: usize) -> bool;

    /// Клетка предмета, нужного узлу (`sub_5B8840(this+64)` в `thinkBase`); `None`, пока мир не кормит дерево клетками предметов ([`AiWorld::civilian_weapon_nearby`]).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    fn kit_site(&mut self, _body: usize) -> Option<usize> {
        None
    }
    /// `sub_5B64B0`: «мы подошли к аптечке - возьмем, если сможем». `false`, если подбора не было; узел в любом случае идёт в `Return2Base`, как и помощник.
    fn take_kit(&mut self, _body: usize, _cell: usize) -> bool {
        false
    }
    /// `sub_5B85B0`: самолечение раненого узла активной аптечкой (`sub_5B5100` ранен? → `sub_5B5B70` запас? → `sub_5B79E0` аптечку в руки → `sub_5B4490(healer, healer)`); не таймер регенерации (`A[19]`, `sub_530710`).
    /// Движок зовёт его в самом верху `thinkBase`/`thinkPatrol`/`thinkWeaponSearch`; здесь те же места, кадра действие не занимает (лечение мгновенно).
    fn self_heal(&mut self, _body: usize) -> bool {
        false
    }
    /// `sub_5B77E0(me, &<класс>WeaponComparator)`: лучший ствол ВСЕГО склада — в руки, магазин дозаряжен ([`crate::logic::ai_inv::equip_best`]). `None` — мир склада не моделирует (тестовые таблицы): вызывающий оставляет [`Sensed::has_usable_weapon`] как есть.
    fn equip_best_weapon(
        &mut self,
        _body: usize,
        _comparator: crate::logic::ai_inv::WeaponComparator,
    ) -> Option<bool> {
        None
    }
    /// `sub_5B7900`: граната — в руки ([`crate::logic::ai_inv::switch_to_grenade`]); `false` — гранат нет. `None` — как у [`Self::equip_best_weapon`].
    /// `target` (`Some`) сужает выбор до гранат, пригодных для этой цели ([`crate::logic::ai_inv::switch_to_applicable_grenade`]); `None` — подбор без цели, прежний `sub_5B7900`.
    fn switch_to_grenade(&mut self, _body: usize, _target: Option<usize>) -> Option<bool> {
        None
    }
    /// `sub_5B6CA0(me, a2, a3)`: бросок режима огня ПЕРЕД выстрелом (`sub_5B71A0` строит выстрел уже в нём). Пороги — класса тела; техника не бросает. `true` — режим сменился, и «прицелен» надо переспросить. По умолчанию мир режимов не держит: `false`.
    fn roll_fire_mode(&mut self, _body: usize) -> bool {
        false
    }
    /// Строит ли `sub_55C2E0` непустой маршрут от тела к клетке `hex` (волна `sub_55C270` от тела; занятую клетку волна не входит). По умолчанию `true`: мир без сетки погоню не обрывает.
    fn hex_reachable(&self, _body: usize, _hex: usize) -> bool {
        true
    }
    /// Смотрит ли тело на клетку `hex` с точностью гейта `thinkPursuit` (6°, `dword_7088D0`). По умолчанию `true`: мир без курсов не держит погоню поворотом.
    fn faces_hex(&self, _body: usize, _hex: usize) -> bool {
        true
    }
    /// `sub_5B81F0(курс, 0x87)`: повернуть тело к клетке `hex`. `last_enemy` передаётся только для показа YOLO и не меняет курс. `false` — поворот не поставлен.
    fn turn_toward_hex(&mut self, _body: usize, _hex: usize, _last_enemy: Option<usize>) -> bool {
        false
    }
    /// Спавн-клетка тела: дом `thinkReturn2Base` (`+44/+48` узла, пишет конструктор класса из клетки старта; у порта `PopulationPlacement::spawn_hex`). `None` — «дома нет», и состояние отвечает «доигран», а не ходит вечно в никуда.
    fn spawn_hex(&self, _body: usize) -> Option<usize> {
        None
    }
    /// `sub_5B59A0(body, &cell)`: «предмет рядом»: клетка ближайшего лежащего предмета классов 1|2|4 (оружие/патроны/граната) БЕЗ ограничения радиуса, тело идёт к нему, пока хватает очков хода. Питает `weapon_site_known`
    /// состояний `WeaponSearch`/`WeaponTake`; `None` — мир не отвечает, и безоружное тело доигрывает ход на месте.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    fn weapon_site(&mut self, _body: usize) -> Option<usize> {
        None
    }
    /// `sub_5B8460(&cell, &comparator)`: хвост `thinkWeaponTake` НА КЛЕТКЕ: подбор в радиусе 1.5 (`sub_5B6320`), граната/экипировка компаратором (`sub_5B7900`/`sub_5B77E0`), догоняющий подбор с земли (`sub_5B67D0`)
    /// и нормализация до ≤2 стволов (`sub_5B4510`). `false` — тело ещё не на клетке; `true` — прибытие, узел идёт в `Return2Base` (у штурмового класса в `thinkFixed`), нашлось ли оружие или нет: тело всегда пишет `*(this+12) = 2` и отвечает 1.
    fn take_weapon_at(&mut self, _body: usize, _cell: usize) -> bool {
        false
    }
    /// Центр `sub_5A5730`: выбрать клетку обстрела: резерв очков хода под выстрел/полный поворот (лестница режимов `sub_5B55B0` {0→2→1}, [`crate::logic::ai_node::walk_candidate_radius`]), диск вокруг СЕБЯ этим радиусом
    /// (`sub_5B47D0`), достижимые (`sub_5B54F0`), лучший компаратором AssaultHex/PatrolHex/... (`sub_5B48A0`). Возвращает ПОБЕДИТЕЛЯ (узел сам пишет его в пару chase-полей `+72/+76`); `None` — резерв исчерпан или диск пуст
    /// («0» оригинала). Ходьба к победителю — на вызывающем (`AiSide::attack_chain`), тем же `sub_5B81B0(0x3A7)`.
    fn firing_cell(&mut self, _body: usize, _target: usize) -> Option<usize> {
        None
    }
    /// Повернуть `body` на месте к `target`: `RotateActivity`, который `thinkAttack` ставит вместо выстрела, когда тест угла не прошёл; `false`, когда поворот не начат.
    fn turn_toward(&mut self, body: usize, target: usize) -> bool;
    /// Повернуть `body` на одно ПЛЕЧО обзора: `RotateActivity` `thinkLookRound` (`sub_59E110`, маска `0x187`).
    ///
    /// `leg` — собственный счётчик узла (`+0x14`); плечи движка: `0` = направление тела плюс `SWEEP_FIRST_LEG` (2pi/3), `1` = ЗАПОМНЕННОЕ начальное направление плюс `SWEEP_SECOND_LEG` (4pi/3), `2` = назад на запомненное.
    /// Начало запоминается на плече `0`: прибавление к живому направлению на каждом плече уплывало бы. `false`, когда поворот не начат: вызывающий читает «этому телу нечего делать в этот ход».
    fn sweep_turn(&mut self, body: usize, leg: u32) -> bool;

    // Три шва, нужных `AssaultEnemyNode`, а `FixedEnemyNode` нет; по умолчанию пусты (мир только с фиксированными листьями, двойник `turn_ring`, компилируется), все три переопределяет `level::scene::GameScene`.

    /// `sub_596A40(group, self, 0, &target, 22.0)`: сообщить каждому СОЮЗНИКУ в радиусе `22.0`, что это тело заметило `target`.
    ///
    /// Радиус доказан дизассемблером: `0x5a67da  movss xmm0, [0x697c3c]`, по `0x697c3c` лежит `00 00 b0 41` = `22.0f`. `sub_596A40` обходит список узлов группы, пропускает вызывающего и зовёт слот vtable `+36` (слот 9, `sub_5A5460` у штурмового узла)
    /// у всех в радиусе, что поднимает [`Sensed::enemy_reported`]. Зовут `thinkFixed`, `thinkLookRound` и `thinkPursuit` в момент печати «я увидел врага!».
    fn alert_allies(&mut self, _body: usize, _target: usize, _range: f32) {}

    /// Хвост `sub_5A5230`/`sub_5A5000`: забрать клетку погони и СНЯТЬ флаг, который её предложил (один выстрел не запускает одну погоню дважды). `which` называет потребляемый флаг: поля раздельные
    /// (`+68` и `+48`) с раздельными клетками (`+60/+64` и `+52/+56`).
    fn take_pursuit_trigger(&mut self, _body: usize, _which: PursuitTrigger) -> Option<usize> {
        None
    }

    /// Собственный гейт `sub_5A44A0`, применённый там, где порт видит состояние узла: движок отказывается ПОДНЯТЬ флаг «в меня стреляли», пока узел в состоянии `2`, `3` или `4` (`0x5a44b7 cmp eax, 2 / 0x5a44bc cmp eax, 4 / jle`).
    /// Порт поднимает флаг на теле при попадании урона (только там он знает геометрию) и снимает здесь в кадрах, где движок его бы не поднял.
    fn forget_being_shot_at(&mut self, _body: usize) {}

    /// Событие 3 шины группового менеджера (`sub_52B9D0`): «тело умерло», payload `{жертва, убийца,
    /// 0}` (`sub_518BC0`).
    ///
    /// Подписаны РОВНО Patrol и Assault (ctor `59F2A0`/`5A35C0`, коды 6 и 3; Fixed только 6):
    /// `59FA50` (Patrol: жертва == цель `+44` или пациент `+56` → снять) и `5A4650` (Assault:
    /// жертва == репортёр доклада `+48` → снять доклад). У порта два вопроса: [`Self::body_gone`]
    /// (узел снимает поле сам) и [`Self::forget_dead_report`] (сцена снимает доклад). ОТСТУПЛЕНИЕ:
    /// опрос в кадре тика вместо пуша по шине; результат тот же.
    fn body_gone(&self, _body: usize, _other: usize) -> bool {
        false
    }
    /// Assault-половина события 3 (`5A4650`): репортёр `+48` умер, его доклад снят (`+48 = 0`, заодно и его клетка); см. [`Self::body_gone`].
    fn forget_dead_report(&mut self, _body: usize) {}

    /// Забрать ОДНО прерывание ходьбы `body` по замеченному: половина `OpponentViewDrv` пер-гексовой цепочки (`sub_5C0F20`: для каждого нового враждебного `sub_5AEB10(5, &enemy)`, код прерывания 5, активность закрывается;
    /// [`crate::logic::activity::Interrupt`]). `Some(enemy)` — замеченный, погашенный, чтобы один не забирал ход дважды; половины РЕАКЦИИ (код 4, `sub_5C0030` -> `sub_5BFE50`) у порта нет, это отдельная подсистема.
    /// По умолчанию `None` для миров, которые ходьбу по замеченному не останавливают.
    fn take_walk_interrupt(&mut self, _body: usize) -> Option<usize> {
        None
    }

    /// ЧЬЁ тело сейчас играет активностью: `MoveActivity`/`RotateActivity`/`ShootActivity` сидят в слоте `+0x10` КОНКРЕТНОГО узла (`sub_5B8750` читает его, а не «какую-то активность мира»). Потребители: завершение курсорного
    /// ребёнка и его догоняющий каскад (`Self::tick`: тело с играющей активностью курсор не отпускает, как у движка) и `Sensed::previous_action_busy` настоящего мира: `owner == Some(body)`
    /// (`crate::level::scene::GameScene::activity_owner`). По умолчанию `None`: миры без активностей (тестовые фейки) ход не держат.
    fn activity_owner(&self) -> Option<usize> {
        None
    }

    /// Забрать ОДНО событие «кончились мувпоинты» тела: код `7`, `5AD6D0(this+8, 7)` (тот же механизм подписки, что у кода `5` в [`Self::take_walk_interrupt`]). ПИСАТЕЛЬ — мир: движение, доигравшее на последнем очке, сообщает
    /// каналом (завершение хода — событие активности, а не вывод из [`Sensed::can_act`]); узлы подписаны и разбирают код в свитче `thinkAttack` (ветка `7`: `phase = 3`, ход сдан на месте). `true` — событие было и ПОГАШЕНО: одно движение, одно событие.
    /// По умолчанию `false` (мир без конечных движений). Вывод «can_act == false ⇒ код 7» снят: хвост `sub_5B8160` и событие 7 различаются (см. [`Inputs`]).
    fn take_move_points_interrupt(&mut self, _body: usize) -> bool {
        false
    }

    /// Хвост `sub_5A2330` НА ТОЧКЕ СБОРА: тройня подбора в радиусе 1.5 (патроны `sub_5B6320`, аптечки `sub_5B64B0`, ствол/граната `sub_5B6640`, каждый с ценой MP) и нормализация до ≤2 стволов (`sub_5B4510`, лишние на землю).
    /// `false` — ничего не подобралось; узел в любом случае идёт в `thinkPatrol`.
    fn take_things_at(&mut self, _body: usize, _cell: usize) -> bool {
        false
    }
    /// `sub_5B4490(healer, patient)` в полном обрамлении ≤1.5-ветки `sub_5A0BB0`: `sub_5B79E0` (аптечку в руки), лечение, `sub_5B7900`/`sub_5B77E0` (вернуться к оружию). `false` — лечение не состоялось.
    fn cure_ally(&mut self, _body: usize, _patient: usize) -> bool {
        false
    }
    /// Планарная дистанция между телами, `sub_5B59FAD0`: «пациент в досягаемости 1.5?». `None` читается «в досягаемости»: молчащий мир завершает машину, а не ходит вечно к пациенту.
    fn bodies_distance(&self, _a: usize, _b: usize) -> Option<f32> {
        None
    }
    /// Курс расстановки тела (`+40` из `sub_5A8910`, у порта [`crate::level::PopulationPlacement::spawn_facing_degrees`](crate::logic::units::placement::PopulationPlacement::spawn_facing_degrees)) в радианах; `None` — «домашнего курса нет», узел доигрывает ход.
    fn spawn_facing(&self, _body: usize) -> Option<f32> {
        None
    }
    /// `sub_5AE170(entity, heading, 0x87)`: доворот на заданный курс (маска AIM `0x87`, биллинг по `sub_527830`); `false` — поворот не состоялся.
    fn turn_to_heading(&mut self, _body: usize, _heading: f32) -> bool {
        false
    }
    /// «Встать»: `sub_5B6D80`, да-ветка `sub_5B60F0` в `Fixed::thinkAttack` после исчерпания ignore-набора. Тело должно сменить стойку на стоячую (`GraphHuman+48` из `1` наружу); `false` — мир не смог (нет тела/таблиц, отказ цены),
    /// и кадр рапортует [`Act::GaveUp`], а не крутится на месте. По умолчанию `false`: мир без смены стойки честно отказывает, и сидячее тело доигрывает ход на месте.
    fn stand_up(&mut self, _body: usize) -> bool {
        false
    }

    /// «Сесть»: `sub_5B6D30`, гейт-обёртка над `sub_545FC0(…, 1)`: действие только если тело ещё НЕ сидит (`GraphHuman+48 != 1`), иначе no-op без цены. Два места вызова у движка, оба в `Fixed::thinkAttack` (`sub_59CEB0`):
    /// сесть перед выстрелом (после пройденной проверки угла, перед `sub_5B6CA0`) и в не-да ветке `sub_5B60F0` («игнор-набор исчерпан, не сидит»), там же `phase = 3`. Отказ мира (`527F40`: MP меньше цены смены стойки) выстрелу не мешает:
    /// возврат у движка игнорируется, так и здесь.
    fn sit_down(&mut self, _body: usize) -> bool {
        false
    }

    /// Осанка штурмовика по ЗДОРОВЬЮ: `sub_5A5B10`, `{ДИЗ 0x5A627F}`: `comiss 0.6` против результата `sub_510BE0` (доля здоровья 0..1), не RNG-ролл. Здоров (`>= 0.6`) → `sub_5B6D80` (встать, если сидит), ранен → `sub_5B6D30` (сесть, если стоит);
    /// в нужной стойке — no-op. Штурмовик делает это на каждом проходе `thinkAttack`, дошедшем до решения «стрелять/бросать»; у порта один вопрос в `attack_chain`, перед гранатной веткой. `false` — мир не смог (нет тела, отказ цены `7 MP`); как у [`Self::sit_down`], отказ решением не мешает.
    fn stance_by_health(&mut self, _body: usize) -> bool {
        false
    }
}
