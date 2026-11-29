//! Бой: боевой режим, опасность видимых врагов, память «видели», бой в полёте.

use crate::level::scene::*;

/// Боевой режим: живое значение и закрепление (тест или съёмка).
pub(in crate::level::scene) struct CombatMode {
    /// Глобальный флаг `sub_5C3800` — РЕЖИМ БОЯ: «есть ли на уровне тело, враждебное ФРАКЦИИ
    /// игрока»; `sub_5C3D60` пересчитывает `sub_5C38F0()` и при смене входит (`sub_5C39D0`, событие
    /// `0x18`) или выходит (`sub_5C3AE0`, событие `0x17`); `true` = в бою = учёт ОД включён. ⛔
    /// `sub_5C3800` возвращает ПРОТИВОПОЛОЖНОЕ полю (`0x5C3800` = `cmp byte [ecx+0x10], al; sete
    /// al`, «НЕ в бою»; потребитель `0x468328` берёт ветку `"--"` при ненулевом). Видимости в
    /// предикате НЕТ (`GameScene::recompute_combat_mode`, выводится из ПОПУЛЯЦИИ и `alignment.txt`).
    /// Гейтит (`0x5C3800`): списание ОД (`sub_518DF0`), оверлей доступности (`sub_530530`: вне боя
    /// в зоне ВСЕ достижимые гексы), цену/нехватку у курсора (`sub_572470`), передачу хода
    /// (`sub_557150`).
    pub(in crate::level::scene) current: bool,
    /// Закрепление [`World::combat`](crate::level::scene::state::world::World::combat) для тестов и съёмки (`GameScene::debug_pin_combat_mode`); `None` — флаг по популяции.
    pub(in crate::level::scene) pin: Option<bool>,
}

/// Опасность видимых врагов: замер этого кадра и закрепление флагом -seedanger.
pub(in crate::level::scene) struct SeenDanger {
    /// Сумма `danger_points` замеченных отрядом живых врагов (вход `sub_50E110`; считается проходом `GameScene::observe_squad_sight`).
    /// У оригинала сумму считает сам changer по ключам строки spectator'а.
    pub(in crate::level::scene) live: i32,
    /// Закрепление [`SeenDanger::live`] для тестов и съёмки: флаг `-seedanger N` (`GameScene::pin_seen_danger`).
    pub(in crate::level::scene) pin: Option<i32>,
}

impl SeenDanger {
    /// Действующий вход опасности: закрепление или живой замер этого кадра.
    pub(in crate::level::scene) fn effective(&self) -> i32 {
        self.pin.unwrap_or(self.live)
    }
}

/// Память «видели»: враги, значки, взломанная техника, опасность, липкий бит зон видимости.
pub(in crate::level::scene) struct Sighting {
    /// Липкий бит ЗОН ВИДИМОСТИ (белые контуры обзора), НЕ сетка: бит 2 слова `GameForm+40`.
    /// Кнопка панели 9 переключает его ({ДИЗ} `sub_56B670` `0x56B670`: `*(this+10) ^= 2`, `sub_466610(widgets, 9, бит)`);
    /// пролог `sub_56A420` складывает его по ИЛИ с удержанием `L` и каждый кадр пишет `sub_547CC0(0, …)` (`ParadiseWorld+617`).
    /// Читает [`GameScene::visibility_zones_on`], геометрию строит [`GameScene::visibility_cone_contours`] (слот 22 `sub_443FA0`, `purewhite`).
    /// Сетка тактических меток от бита не зависит: ни клавиши, ни выключателя, рисуется всегда {ДИЗ}.
    pub(in crate::level::scene) zones_sticky: bool,
    /// Номера враждебных, которых отряд игрока КОГДА-ЛИБО видел с загрузки сцены («уже видели»). У оригинала та же память — КЛЮЧИ матрицы видимости (`sub_554EF0`): ключ цели вставляется один раз, при ПЕРВОМ замечании (вставка-при-промахе в `sub_554FE0`), а пошаговая чистка ({ДИЗ 0x555740..0x5557AE} — двоичный поиск строки, затем обновление каждой ЯЧЕЙКИ через `sub_5853B0`) ключей не убирает; список значков замеченных строится из ВСЕХ ключей ({ДИЗ `sub_55DD70`}) — «видели хотя бы раз», что бы ни было с видимостью сейчас. Конструктор `ReactionDrv` ({ДИЗ `sub_5BFA80`}) заранее заполняет свой набор «уже известных» строкой матрицы ходока, поэтому «новый» в проверке прерывания ходьбы значит «первое замечание на уровне», а не «нет в снимке этой ходьбы» (дефект n.log: две остановки на одном враге #5, гексы 552 и 1169).
    /// Память на уровне СЦЕНЫ нарочно: оригинал сбрасывает её ровно при загрузке уровня — `sub_555550` (полный сброс матрицы) идёт из `sub_50E610`, вызывающие — путь новой игры `sub_50C4C0` и путь загрузки сейва `sub_50EC10`, а в `logic_*`-кусок матрица не сериализуется; свежая [`GameScene`] (на загрузку, на выход) воспроизводит это без обвязки.
    /// Пишется ТОЛЬКО глазами отряда ([`squad::PLAYER_TEAM`]): оригинал сводит обзор команды в ОДНУ общую строку (наблюдатель команды, `sub_52BB60`: «команда игрока видит то, что видит любой её член»), у ИИ-ходоков строки свои; замечания ИИ этого набора не касаются.
    pub(in crate::level::scene) ever_seen: std::collections::HashSet<usize>,
    /// Тела, которые рендер рисует: флаг маркера «виден команде игрока» (`StrategyDetail::EntityMarker`, слот 6 `sub_581620` → `sub_548450` ставит видимость узла). Флаг ставит первое замечание любым бойцом команды (`sub_5ACC60`), снимает только пересчёт по счётчикам (`sub_5ACED0`) — его делает `PlayerTeamSpectator` (`sub_585A10`) на конце хода игрока (событие `{4,1}` от кольца ходов `sub_557150`); пока ход игрока, увиденное остаётся нарисованным, на чужом ходу — только то, что бойцы видят сейчас. Свои тела (команда 4) рисуются всегда ({ДИЗ sub_585720}: цель команды 4 → ячейка 0, у неё свой путь).
    pub(in crate::level::scene) drawn_marks: std::collections::HashSet<usize>,
    /// Враждебные, замеченные кадровым наблюдением ПОСЛЕ смены двери и ещё не опрошенные воротами ходьбы. Ячейки строки матрицы у оригинала обновляются событиями шага (код 5), а не открытием двери: слепок `ReactionDrv` (`sub_5BFA80`, строка ходока с ячейкой `1`) следующей ходьбы ещё не содержит врага за створкой, и первый шаг флипает ячейку → реакция {ВЫВ}. Из слепка известных такие враги вычитаются.
    pub(in crate::level::scene) fresh_sightings: std::collections::HashSet<usize>,
    /// Створка двери сменилась, а ворота ходьбы ещё не обновляли ячейки: новые «замеченные» кадра пишутся в [`Sighting::fresh_sightings`].
    pub(in crate::level::scene) cells_stale: bool,
    /// Список значков ЗАМЕЧЕННЫХ врагов как ПОРЯДОК — порт связного списка формы игры `GameScreen+148` ({ДИЗ} конструктор `sub_55DD70` восстанавливает его из всех ключей матрицы видимости; `sub_464BE0` ДОБАВЛЯЕТ значок и пишет `"%d", len+1` его номером на экране; `sub_466260` снимает узел и перекладывает сетку; `sub_4646D0` очищает). Порядок — порядок замечаний, на нём держится Ctrl+цифра («к N-му ЗАМЕЧЕННОМУ», `sub_56B830`).
    /// Значок горит, пока ячейка строки `PlayerTeamSpectator` равна 1 — «нарисован И ход игрока» ([`GameScene::squad_icon_cell`], {ДИЗ sub_585720}): обрыв обзора на ходу игрока значок не снимает (тело тоже остаётся нарисованным), конец хода игрока гасит все значки, начало зажигает заново; смерть и потеря враждебности снимают сразу.
    /// Ведут [`GameScene::memorize_sighted`] (добавление в момент замечания) и [`GameScene::observe_squad_sight`] (добавление и снятие по ячейке).
    pub(in crate::level::scene) enemy_icon_roster: Vec<usize>,
    /// ≙ список `GameScreen::HackVehicleMgr` (`GameScreen+152`): взломанные роботы, добавленные СОБЫТИЕМ смены команды.
    /// Эмиттер — [`GameScene::recruit_into_player_squad`] (порт `sub_5287F0(тело, 4)`: событие 3 рождается там {ДИЗ 0x528AC9});
    /// условия — `sub_570D30`: `AsVehicle() != NULL` (слот 7), `vehicle_size == robot` (`sub_517300`), команда РОВНО `player` (`cmp eax,4`).
    /// Удаление у оригинала — события сущности 1/6 (`sub_570CE0` → `sub_56E8A0` → `sub_4662C0`); у порта гашение `is_gone` в
    /// [`GameScene::observe_squad_sight`] (точная семантика 1/6 не снималась — {ВЫВ}). Список — СОСТОЯНИЕ, едет в сейв ([`GameScene::snapshot`], ≙ `sub_56D630`).
    pub(in crate::level::scene) hack_vehicle_roster: Vec<usize>,
    /// Опасность видимых врагов: замер этого кадра и закрепление флагом -seedanger.
    pub(in crate::level::scene) seen_danger: SeenDanger,
    /// Отсортированный НАБОР замеченных живых врагов прошлого кадра (ключи матрицы с ячейкой `1`): изменение ≙ оповещение spectator'а `sub_510340`, взводящее пересчёт опасности для [`AudioOut::music`].
    pub(in crate::level::scene) squad_hostiles: Vec<usize>,
}

/// Бой в полёте: идущий выстрел, броски, физика гранаты, ожидающие прилёты и последние отладочные замеры.
pub(in crate::level::scene) struct CombatInFlight {
    /// Единственное тело, которое СТРЕЛЯЕТ: `ShootActivity` (`sub_5BBA80`, vtable `0x697ED4`, тик `sub_5BBE30`), строится [`GameScene::fire_between`] как `sub_5AE2E0`.
    /// Рядом с движением и поворотом, потому что у оригинала это один и тот же объект в слоте узла `+0x10`, тикаемый раз за кадр.
    pub(in crate::level::scene) shot: Option<ActiveShot>,
    /// Летящие гранаты — `GrenadeThrowManager`+`ThrowActivity` (`sub_5AE600`), тик [`GameScene::advance_active_throw`]; вектор, потому что активности живут на телах.
    pub(in crate::level::scene) throws: Vec<ActiveThrow>,
    /// Поставленные силовые экраны — `logic_shield_pool` (`sub_52BC60`): их ловит пуля ([`GameScene::shield_catching`]), ход игрока снимает счётчик ([`GameScene::tick_shields`]).
    pub(in crate::level::scene) shields: crate::logic::shield::ShieldPool<effects::EffectHandle>,
    /// Брошенные камеры — `logic_camera_pool` (`sub_52B800`): видят чужие тела в радиусе, ход игрока снимает счётчик ([`GameScene::tick_shields`]).
    pub(in crate::level::scene) cameras: crate::logic::shield::CameraPool<effects::EffectHandle>,
    /// Пули, пойманные щитом и ещё не прилетевшие: точка на стенке и блок урона пули. Прилёт без цели с такой точкой играет `hit_shield` и бьёт блоком в этой точке, а не ломает стекло ([`GameScene::shield_hit_arrived`]).
    pub(in crate::level::scene) shield_arrivals: Vec<([f32; 3], Option<explosion::Blast>)>,
    /// ≙ флаг `dword_70BE18` + `sub_40D840`: константы физики гранаты из `Scripts/grenade.txt` читаются при ПЕРВОМ полёте; [`None`] — ещё не читали ([`Self::grenade_physics`]).
    pub(in crate::level::scene) grenade_physics: Option<crate::logic::grenade::GrenadePhysics>,
    /// Тестовый шов: точка ПОСЛЕДНЕЙ детонации ([`GameScene::detonate_grenade`]); двери рвутся по 3D-дистанции, нужна точка настоящего взрыва.
    pub(in crate::level::scene) last_blast: Option<[f32; 3]>,
    /// Тестовый шов: сколько раз подбор отклонения промаха (`sub_5BDF90`) бросал жребий направления: по одному разу на каждую промахнувшуюся пулю очереди.
    pub(in crate::level::scene) scatter_picks: usize,
    /// Тестовый шов: дистанция, от которой `release_grenade` посчитал радиус разброса последнего броска (`sub_5BC750`: от позиции бросающего, не от глаз).
    pub(in crate::level::scene) last_throw_distance: Option<f32>,
    /// Тестовый шов: полилиния последней детонации.
    pub(in crate::level::scene) last_flight: Option<crate::logic::grenade::Flight>,
    /// Чья стрелковая активность обрабатывает ПРИЛЁТЫ ПУЛЬ прямо сейчас: `advance_active_shot` вынимает `active_shot` из поля на время кадра, а слушателю смерти (`sub_5832E0`, проверка `sub_633800(entity+48)` «стреляю») нужно знать, что выстрел ещё ЖИВ — убийство пулей происходит именно в этом окне.
    pub(in crate::level::scene) arrivals_live: Option<usize>,
    /// {РЕШ YOLO «Случайные жертвы не ссорят с фракцией»} Кого целил удар, который сейчас убивает: `Some(Some(тело))` — прилёты пуль и снарядов по телу, граната, брошенная в тело; `Some(None)` — удар ни в кого (выстрел или бросок в точку, взрыв погибшей техники); `None` — смерть не от удара (давка, кровотечение, скрипт). Погибший, не совпавший с целью, — случайная жертва ([`GameScene::accidental_victim`]). Ставится и снимается вокруг доставки урона, вложенные взрывы восстанавливают прежнее значение.
    pub(in crate::level::scene) strike_aim: Option<Option<usize>>,
    /// Показ текущего скрытого действия отключён, даже если камера оставила мир открытым.
    pub(in crate::level::scene) brawl_presentation_hidden: bool,
    /// Тестовый шов: что последнему выстрелу сказали про спину цели ([`attack::Target::from_rear`]); `None` до первого выстрела.
    /// Нужен, чтобы отличить вычисленный флаг от зашитой константы: пишет [`GameScene::fire_between`] на каждом выстреле (включая промах — флаг считается до броска).
    pub(in crate::level::scene) last_shot_from_rear: Option<bool>,
    /// Пары «стрелок — цель», которым первая пуля очереди отказала по линии стрельбы (стена). Запись живёт, пока оба тела стоят там же, где стояли: сдвинулся любой — линия новая и спрашивается заново ([`LineRefusal::still_holds`]).
    /// Нужна ИИ: у оригинала узел при `нет линии огня` кладёт цель в список игнорирования; без памяти порт стрелял бы в ту же стену снова и снова, не тратя ничего.
    pub(in crate::level::scene) line_refusals: Vec<LineRefusal>,
    /// Остаток патронов машин, которые уже стреляли: номер тела → остаток (`VehicleContext+0x44` оригинала). Нет записи — остаток начальный, колонка `shots` строки `tech.txt` ([`GameScene::machine_ammo_of`]).
    /// В сейв идёт отдельным куском `SaveData::machine_ammo` (у оригинала ячейка пишется, `sub_518A20`); старый файл без куска даёт начальный остаток.
    pub(in crate::level::scene) machine_ammo: std::collections::BTreeMap<usize, i32>,
    /// {РЕШ YOLO «Безоружная техника высаживает водителя»} Машины, из которых водитель уже вышел: второй раз не выходит, машина сдаёт ход ([`GameScene::disarmed_machine_stands_down`]). В сейв — кусок `SaveData::dismounted_machines`.
    pub(in crate::level::scene) dismounted: std::collections::BTreeSet<usize>,
    /// Машины без водителя по данным ([`crate::logic::dismount::NoDriver`]): ответ записан в журнал один раз, дальше ход как у оригинала. В сейв не идёт: ответ данных тот же после загрузки.
    pub(in crate::level::scene) no_driver: std::collections::BTreeSet<usize>,
    /// Флаг двух костей дула машины (`Vehicle+0x3E0`, [`crate::logic::vehicle_muzzle`]): номер тела → какая кость ответит следующей. Живёт на модели всю её жизнь на карте; нет записи — первая кость.
    /// В сейв не идёт: модель машины строится заново при загрузке карты {ВЫВ}. `RefCell` — пуля зовёт слот 5 посреди заимствования тел (`trace_first_bullet`), как у оригинала, где флаг живёт на модели, а не в записи выстрела.
    pub(in crate::level::scene) muzzle_cycles: std::cell::RefCell<
        std::collections::BTreeMap<usize, crate::logic::vehicle_muzzle::MuzzleCycle>,
    >,
    /// Тестовый шов: треугольники позы тела для трассы пули, заданные руками (безоконный прогон позы не знает): номер тела → мировые треугольники ([`GameScene::bullet_body`]).
    pub(in crate::level::scene) posed_mesh_seam:
        std::collections::BTreeMap<usize, std::sync::Arc<[[glam::Vec3; 3]]>>,
}

/// Отказ линии стрельбы на первой пуле очереди ([`CombatInFlight::line_refusals`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::level::scene) struct LineRefusal {
    pub(in crate::level::scene) shooter: usize,
    pub(in crate::level::scene) target: usize,
    pub(in crate::level::scene) shooter_at: [f32; 3],
    pub(in crate::level::scene) target_at: [f32; 3],
}

impl CombatInFlight {
    /// СТРЕЛОК. Цель записи очереди остаётся номером нарочно (док двери [`GameScene::forget_body_number`]).
    pub(in crate::level::scene) fn forget(&mut self, number: usize) {
        // Освобождённый номер получит новое тело: память о водителе прежней машины ему не принадлежит.
        self.dismounted.remove(&number);
        self.no_driver.remove(&number);
        if self
            .shot
            .as_ref()
            .is_some_and(|shot| shot.activity.shooter == number)
        {
            self.shot = None;
        }
    }
}

impl LineRefusal {
    /// Отказ ещё действует, пока оба тела стоят там же: сдвинулся любой — линия другая.
    pub(in crate::level::scene) fn still_holds(
        &self,
        shooter_at: [f32; 3],
        target_at: [f32; 3],
    ) -> bool {
        self.shooter_at == shooter_at && self.target_at == target_at
    }
}
