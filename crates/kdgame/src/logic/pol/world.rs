//! Шов между актом и уровнем, на который он действует. Трейт объявлен ЦЕЛИКОМ, чтобы дальнейшие
//! модули (награды, сущности, кампания, проводка в `GameScene`) его не перекраивали.
//!
//! # Почему акты ходят в мир напрямую, а не через журнал актов
//!
//! Журнал годится для МГНОВЕННЫХ глаголов: `open`/`close` — акты с ДЛИТЕЛЬНОСТЬЮ, которую в кадр
//! старта выдаёт сама дверь. `{ПСК}` `PoL::DoorAct::start` `0x62FFA0` берёт `t = sub_4367F0(obj,
//! …)` и хранит `remaining = t − now`; отсутствующая дверь даёт `0.0`, акт кончается на первом
//! `update`. Обход журнала постфактум не вернёт это число в акт; оригинал зовёт мир из тела акта,
//! порт отдаёт телу акта мир.
//!
//! ⛔ Не переехали глаголы счётчиков (`inc`/`dec`/`add`/`reset`/`pulse`), журнала
//! (`addrec`/`eraserec`/`add_news`) и `qsend`: адресат — реестр и журнал квестов, а не уровень
//! (`PolRuntime::apply_new_effects`). ⚠️ **Метода для `die` нет**: класс — вероятно
//! `PoL::ShootDieAct`, не разбирался, в кампании 0 раз; метод был бы выдумкой формы (запрет 2).

use crate::logic::alignment::Relation;
use crate::logic::movepoints::{Gait, Stance};

/// Что сделал мир на просьбу `add_hero` спросить игрока ([`ScriptWorld::recruit_ask`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecruitAsk {
    /// Окно «Взять %s в команду?» открыто: акт ждёт ответа, очередь стоит.
    Asked,
    /// Спрашивать незачем, вступление сразу (`{ДИЗ}` `sub_5C62E0` `0x5C644A mov al,[eax+0x6c]` →
    /// `je 0x5C646A` → `call sub_5C6780`: байт `+108` нулевой у бойца с `cannot_dismiss`), либо
    /// кандидат не прошёл проверки `0x5C634E`–`0x5C6383` (тогда вступление само откажет и вопроса
    /// не было). `hero(X)` поднимается, только если вступление состоялось.
    JoinNow,
    /// Спросить не на чем (мир без экрана: тест-двойник, `NoWorld`, кампания вне уровня):
    /// вступление считается состоявшимся, как у `force_add_hero`.
    NoWindow,
}

/// Куда отправлена скриптовая ходьба — две формы языка.
/// `{ПСК}` `PoL::MovePersonAct` держит обе в одном объекте: `+24`/`+28` — координаты, `+36` — имя
/// зоны, `+50` — флаг, какой из двух верить `start`; порт делает флаг дискриминантом.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveTarget<'a> {
    /// `walk(who, x, y)` / `run` / `crawl` — пара координат; `start` сверяет её с размером сетки
    /// (`0 <= x < width`, `0 <= y < height`) до всего прочего.
    Cell { x: i32, y: i32 },
    /// `walkz(who, zone)` / `runz` / `crawlz` — ИМЯ помеченной клетки сетки, разрешается
    /// `sub_633720` ([`crate::logic::grid::Grid::named_cell`]); неизвестное имя молча кончает акт.
    Zone(&'a str),
    /// `kdr_runto(who, target)` (глагол порта) — клетка тела `target`, а если его нет — клетка
    /// места его смерти ([`super::death_place`]).
    Body(&'a str),
}

/// Какая из трёх походок — индекс, который `PoL::MovePersonAct` держит в `+32` и использует как `3
/// * gait` в таблице параметров движения. **Таблица прочитана из образа** (`{ДАН}` по VA
/// `0x70AAD8`, 36 байт, три строки по три dword). `start` (`0x633810`) применяет каждый столбец
///   своим сеттером:
///
/// | `3 * gait` column | setter | writes | `walk` (0) | `run` (1) | `crawl` (2) |
/// |---|---|---|---|---|---|
/// | `dword_70AAD8` | `sub_545FC0` | `GraphHuman+48`, the tactical stance | `2` | `2` | **`1`** |
/// | `dword_70AADC` | `sub_545F70` | `GraphHuman+44`, the gait | `2` | **`1`** | `2` |
/// | `dword_70AAE0` | `sub_5460C0` | `GraphHuman+52`, the standing sub-mode | `2` | `2` | `2` |
///
/// Читатели `+48` проверяют строго `== 1` ([`Stance`]), `+44` — `== 1` для «бежит»: строки значат
/// ходьба стоя, БЕГ стоя, ходьба ПРИСЕВ. Третий столбец совпадает со значением конструктора
/// `GraphHuman` (`sub_545720`). ⚠️ `sub_545F70` применяет вето бега (`sub_514A70`), как кнопка
/// походки игрока: `run(...)` для тела, которому бегать нельзя, ходит.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveGait {
    /// Строка 0 — стойка `2`, походка `2`.
    Walk,
    /// Строка 1 — стойка `2`, походка `1`.
    Run,
    /// Строка 2 — стойка **`1`** (присед), походка `2`. `{ДАН}` в кампании 0 вхождений.
    Crawl,
}

impl MoveGait {
    /// Строка таблицы как два типа позы порта.
    #[must_use]
    pub const fn parameters(self) -> (Gait, Stance) {
        match self {
            MoveGait::Walk => (Gait::Walk, Stance::SimpleStand),
            MoveGait::Run => (Gait::Run, Stance::SimpleStand),
            MoveGait::Crawl => (Gait::Walk, Stance::Crouch),
        }
    }
}

/// Что [`ScriptWorld::script_move`] возвращает, когда ходьба действительно началась: `+64` акта
/// (`MoveActivity`) и `+52/+56/+60` (три перезаписанных параметра) одним значением. Параметры живут
/// в АКТЕ, а не в мире, как у оригинала: `start` (`0x633810`) читает `+44`/`+48`/`+52` ходока в
/// поля акта до записи строки походки, `update` (`0x633AB0`) возвращает их, когда активность
/// встала. Нестартовавшей ходьбе возвращать нечего — потому `Option`, а не флаг.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptMove {
    /// Какое тело идёт ≙ `+68` акта (`HumanEntity*`); у порта тело — НОМЕР СУЩНОСТИ (индекс слота
    /// `crate::logic::registry::Registry`, он же ключ `crate::level::scene::GameScene::body`).
    pub body: usize,
    /// КАКАЯ ИМЕННО прогулка — замена указателя `act+68`. `{ДИЗ 0x633A11..0x633A19}` оригинал
    /// кладёт в `act+68` указатель на ходока и подписывает `EntityObserver` на его код 6; `[ДИЗ
    /// 0x6336A0..0x6336DE]` слот 1 наблюдателя обнуляет поле, а `{ПСК 0x633AB0}` `update`
    /// возвращает походку только при `*(this+68) != 0` ⇒ погибший ходок походку не возвращает. У
    /// порта тело адресуется НОМЕРОМ СЛОТА, а номер переиспользуется `{ДИЗ 0x516EB7..0x516ECC}`,
    /// поэтому сравнивать надо прогулку, а не номер. Номерок выдаёт `GameScene::script_apply_gait`,
    /// держит `GameScene::script_move_tickets`.
    pub ticket: u64,
    /// ≙ `+60` акта — походка тела до перезаписи.
    pub saved_gait: Gait,
    /// ≙ `+52` акта — прежняя тактическая стойка.
    pub saved_stance: Stance,
}

/// Всё, чего может касаться акт в мире ≙ глобалы, через которые акты оригинала достигают уровня:
/// реестр сущностей (`sub_5C6A50`), спавнер (`dword_70FD74`), менеджер фракций (`sub_576080`),
/// состав (`sub_5CA090`), менеджер экранов (`dword_70D3F4`). [`NoWorld`] — то, что игра передаёт,
/// где мира нет.
pub trait ScriptWorld {
    /// ≙ слот 12 спавнера `sub_54B490` плюс правило `SpawnOnlyWithSysId`; возвращает, сколько тел поставлено.
    fn spawn_by_sys_id(&mut self, sys_id: &str) -> usize;

    /// ≙ `PoL::DisappearAct` `0x633460`: снять с уровня ВСЕ тела с этим `sys_id`.
    fn disappear(&mut self, sys_id: &str) -> usize;

    /// ≙ `PoL::DestructAct` `0x630D10`: 10000.0 урона объекту с этим именем.
    fn destruct(&mut self, name: &str);

    /// ≙ `PoL::DoorAct::start` `0x62FFA0`; возвращает, сколько секунд дверь будет двигаться; нет
    /// двери ⇒ `0.0`, акт кончается на первом `update`.
    fn door(&mut self, name: &str, open: bool) -> f32;

    /// Сколько бойцов в отряде — делитель `exp(N)` (≙ счёт сущностей вида 256 / фильтра 4).
    fn squad_size(&self) -> usize;

    /// Выдать по приращению каждому бойцу по порядку ≙ `sub_526A20` + `sub_514190`.
    fn grant_experience(&mut self, per_member: &[i32]);

    /// ≙ `PoL::GiveItemsAct` `0x6331D0`; `to = None` ⇒ игрок.
    fn give(&mut self, item: &str, to: Option<&str>);

    /// ≙ `PoL::GiveMoneyAct` `0x631A90` (в данных 0 вызовов, но глагол есть).
    fn give_money(&mut self, amount: i32);

    /// ≙ `sub_577D30`, зовётся ДВАЖДЫ — отношение симметрично.
    fn set_alignment(&mut self, a: &str, b: &str, relation: Relation);

    /// ≙ `sub_5C9640`/`sub_5CA730` над составом `sub_5CA090()`; `force_` и только `force_`.
    fn roster_set(&mut self, sys_id: &str, allowed: bool);

    /// ≙ `sub_5C62E0` — вступление в отряд ЧЕРЕЗ проверку состава.
    fn squad_add(&mut self, sys_id: &str) -> bool;

    /// ≙ `sub_5C71A0` — выход из отряда.
    fn squad_remove(&mut self, sys_id: &str) -> bool;

    /// Вторая половина `enable_level`/`disable_level`: пересчитать битовую маску активных зон
    /// выхода ТЕКУЩЕЙ карты ≙ `sub_534040(dword_70FC4C, …)` внутри `sub_549CF0`.
    fn refresh_exit_mask(&mut self);

    /// ≙ `sub_523B10` — попросить менеджер экранов о смене уровня (сам уровень не грузит).
    fn request_level(&mut self, destination: &str);

    /// ≙ `sub_46AF10` — имя фильма без пути и расширения.
    fn play_movie(&mut self, name: &str);

    /// ≙ вложенный цикл воспроизведения `sub_46BCE0`: `true`, пока фильм, поднятый
    /// [`Self::play_movie`], на экране. `MovieAct` (`0x630350`) тратит этот цикл ВНУТРИ start — акт
    /// не получает `update`, уровень стоит, пока фильм не кончится или не пропущен; порт
    /// растягивает тот же простой по кадрам, и вопрос держит акт (и очередь за ним). Умолчание
    /// `false` — «уже кончился» — ответ оригинала для мира с синхронным проигрывателем.
    fn movie_playing(&self) -> bool {
        false
    }

    /// ≙ `WinGameAct` / `LooseGameAct`: поднять флаг «игра окончена».
    fn end_game(&mut self, win: bool);

    // Камера: три метода, а не один, потому что ПОРЯДОК, в котором `camfocus` их пробует, —
    // оригинала и живёт в теле акта ([`super::act_cam`], `PoL::CameraFocusAct::start` `0x633E20`);
    // единый поиск на стороне мира спрятал бы порядок, а он решает, к какой из двух вещей с одним
    // именем летит камера. ⚠️ ВТОРОГО шага `camfocus` здесь нет намеренно: он читает глобальный
    // реестр мест смерти ([`super::death_place`]), до которого оригинал идёт через синглтон
    // (`sub_5C6A10` → `sub_5CF9E0()`), а не через уровень.

    /// ≙ `sub_5C6A50(name)` → `sub_5164E0` → `sub_546990(e)`: где тело с этим `sys_id` стоит
    /// СЕЙЧАС, либо ничего.
    /// Первый из трёх шагов `camfocus` и единственный у `camfollow`.
    fn entity_position(&self, sys_id: &str) -> Option<[f32; 3]>;

    /// ≙ `sub_4315D0(objects, name)` → поля записи объекта `+372/+376/+380`: где стоит объект
    /// уровня с этим именем из редактора.
    /// Третий шаг `camfocus` — на нём работают `camfocus(door_entrance02)` и
    /// `camfocus(super_door_a)`.
    fn object_position(&self, name: &str) -> Option<[f32; 3]>;

    /// ≙ `sub_494300(cameraman, point, seconds)` — `Cameraman::MoveTo`, примитив, которым кончаются
    /// оба камерных глагола. `seconds` — ВРЕМЯ конечного ключа на треке камеры: `0.5f` у
    /// `camfocus`, `0.2f` у `camfollow`. ⚠️ Точка — СЫРАЯ позиция цели: подъём на метр
    /// ([`crate::logic::camera_take::EntityTake::FOCUS_HEIGHT`]) принадлежит `EntityFocus::visit`
    /// (`sub_530660`), другому вызывающему того же примитива; здесь метр целился бы выше предмета
    /// съёмки.
    fn camera_move_to(&mut self, point: [f32; 3], seconds: f32);

    /// ≙ `PoL::CamSplineAct::start` `sub_631F90` после поиска: пролёт уровня `name` (≙ слот `+88`
    /// уровня — карта камер `sub_41E3F0`, ключ в нижнем регистре) отдать оператору (`sub_494740`).
    /// `hold == 0` — оба трека целиком; иначе трек из двух ключей НАЧАЛЬНОЙ позы пролёта на `0` и
    /// `hold` (стоять `hold` секунд). Ответ — длина того, что поставлено (более позднее из последних
    /// времён двух треков), `None` — пролёта с таким именем у уровня нет (камера не трогается).
    fn camera_spline(&mut self, _name: &str, _hold: f32) -> Option<f32> {
        None
    }

    /// Слот 72 уровня kdgame (`sub_41E3E0`: `mov al, [0x70c048]`) — рисуются ли все этажи (крыши),
    /// тот же байт, что переключает `Home`. Читает `PoL::CamSplineAct::start` (`sub_631F90`).
    fn all_floors_shown(&self) -> bool {
        false
    }

    /// Слот 76 уровня kdgame (`sub_420A40`: `mov [0x70c048], al`): показать все этажи или только
    /// нижний. `PoL::CamSplineAct` ставит `1` на время пролёта и возвращает прежнее на конце.
    fn show_all_floors(&mut self, _all: bool) {}

    /// `kdr_face(who, target)` (глагол порта): все тела `who` повернуть к телу `target` — поворот
    /// `sub_5AF800` в сценах `game.exe` (E2 scene2). Ответ — сколько тел повернулось.
    fn script_face(&mut self, _who: &str, _target: &str) -> usize {
        0
    }

    /// `kdr_vanish(who, heroes|traders)` (глагол порта): снять тела `who` с уровня, как
    /// [`Self::disappear`], и внести имя в список убитых героев (`trader == false`) или торговцев
    /// — расстановка его больше не ставит ни на одной карте до конца партии
    /// (`DoNotSpawnKilledEntityRule`). `{ДИЗ}` сцены `game.exe` 1.8 убирают тела так:
    /// `sub_5B03E0` (E1 scene7, Мору и Томас: `0x5B048F`/`0x5B049C` — список героев `0x6CDE0C`)
    /// и `sub_5B0B80` (E2 scene2, Том: `0x5B0C2F` — список торговцев). Ответ — сколько тел снято.
    fn script_vanish(&mut self, who: &str, _trader: bool) -> usize {
        self.disappear(who)
    }

    /// `kdr_place(who, x, y)` (глагол порта): тела `who` по очереди на свободные клетки
    /// `(x + i / 5, y + i % 5)`, `i` от 0 до 39 общий на всех — размещение `sub_5AEC30` сцены
    /// `Episode3::Scene2` `game.exe`. Ответ — сколько тел поставлено.
    fn script_place(&mut self, _who: &str, _x: i32, _y: i32) -> usize {
        0
    }

    /// `kdr_surround(who, target)` (глагол порта): тела `who` (до шести) идут шагом к шести
    /// клеткам вокруг тела `target` (`Episode2::Scene2` `game.exe`, `sub_5B83A0`); недоступная
    /// клетка пропускается. Ответ — прогулки, которые начались.
    fn script_surround(&mut self, _who: &str, _target: &str) -> Vec<ScriptMove> {
        Vec::new()
    }

    /// ≙ `PoL::MovePersonAct::start` (`0x633810`), все семь шагов:
    ///
    /// 1. найти тело по `sys_id` (`sub_5C6A50`, обход сущностей уровня, сравнивающий
    ///    `entity->info->sysId`, не имя);
    /// 2. для [`MoveTarget::Zone`] разрешить имя в координаты (`sub_633720`);
    /// 3. проверить `0 <= x < width` и `0 <= y < height`;
    /// 4. если тело уже там — сдаться;
    /// 5. построить путь (`sub_55C2E0`) — **пустой путь тоже сдача, молча и без ошибки**;
    /// 6. перезаписать три параметра движения ходока по строке `3 * gait` ([`MoveGait`]), сохранив
    ///    прежние;
    /// 7. создать активность движения (`sub_5AD870(entity, path, 0x80020)`).
    ///
    /// `None` — любая из этих сдач, акт кончается на первом `update` (`if (activity == 0) done =
    /// 1`). `Some` несёт сохранённое шагом 6 для [`Self::script_move_finish`]. **Скриптовая ходьба
    /// не тратит очков движения и ничем не ограничена**: в слове `0x80020` нет ни `UpdateMPDrv`
    /// (`0x1`), ни `MPLimitDrv` (`0x4`), ни `StepLimitDrv` (`0x8`)
    /// ([`crate::logic::activity::MASK_MOVE_SCRIPT`] и три соседних — `test bl, N` за каждым):
    /// тело, у которого ничего не осталось, идёт до конца.
    fn script_move(
        &mut self,
        sys_id: &str,
        target: MoveTarget<'_>,
        gait: MoveGait,
    ) -> Option<ScriptMove>;

    /// Вопрос, которым открывается `PoL::MovePersonAct::update` (`0x633AB0`): `activity->isRunning()`.
    /// `true` — акт остаётся, `false` — этот кадр последний.
    /// ⚠️ **Таймаута нет**: у оригинала его нет, и акт, чья ходьба не кончается, держит очередь
    /// вечно — свойство данных, не баг для охраны.
    fn script_move_running(&self, body: usize) -> bool;

    /// Остаток `PoL::MovePersonAct::update` (`0x633AB0`) после остановки активности: вернуть три
    /// сохранённых параметра движения (`sub_545F70`/`sub_545FC0`/`sub_5460C0` со своими
    /// `+52/+56/+60` акта) и отпустить активность.
    /// Зовётся ровно один раз на реально начатую ходьбу, в кадр, когда `script_move_running`
    /// впервые отвечает `false`.
    fn script_move_finish(&mut self, handle: ScriptMove);

    /// ≙ `sub_630F10`: создать НАСТОЯЩУЮ активность выстрела `shooter → target` (с полётом, уроном,
    /// расходом патронов).
    /// `false` — пара тел или оружие не нашлись: акт кончается молча, как `MovePersonAct`
    /// («activity == 0 → done = 1»).
    fn script_shoot(&mut self, _shooter: &str, _target: &str) -> bool {
        false
    }

    /// ≙ «активность ещё идёт» из `sub_631170`: летят ли ещё пули этого стрелка.
    fn script_shot_running(&self, _shooter: &str) -> bool {
        false
    }

    /// kill-режим ≙ `sub_518BC0(цель, виновник)` из `sub_631170`: БЕЗУСЛОВНАЯ гибель цели по
    /// системному имени, с полным запасом здоровья и настоящими последствиями (лента,
    /// on_kill/on_dead, вещи, анимация).
    /// `perpetrator` — `None` у `die(X)`, имя стрелка у `kill(A,B)`.
    fn script_kill_by(&mut self, _target: &str, _perpetrator: Option<&str>) {}

    /// ≙ ворота `sub_6341B0` (`0x6341B0`): может ли сцена начаться в этот кадр?
    /// Оригинал спрашивает менеджер виджетов о ребёнке `"LoadingScreen"` (`off_6F27E0`, из образа
    /// `0x687384`) и отвечает «да», когда его нет или он невидим:
    /// сцена, объявленная на `on start`, ЖДЁТ конца загрузки уровня, а не играет под ней. См.
    /// [`crate::logic::script_scene::ScriptSceneMode::gate_open`].
    fn scene_gate_open(&self) -> bool;

    /// ≙ `SceneLock::SceneLock` (`sub_634B80`, `0x634B80`): `dword_711688++`; режим входит только
    /// на переходе `0 -> 1` ([`crate::logic::script_scene::ScriptSceneMode`]).
    fn enter_scene_mode(&mut self);

    /// ≙ `SceneLock::~SceneLock` (`sub_634BB0`, `0x634BB0`): `--dword_711688`; режим выходит только
    /// на переходе `1 -> 0`.
    fn leave_scene_mode(&mut self);

    // Произнесённая реплика: три метода, а не один, потому что показ и уборка у оригинала стоят по
    // обе стороны вызова, который не возвращается: `sub_550FB0` глушит звук, наводит камеру,
    // открывает окно (`sub_45D720`) и лишь после конца вложенного игрового цикла `0x4AEB40`
    // возвращает громкость. У порта цикла нет: две половины — два вызова, вопрос между ними —
    // третий.

    /// ≙ `PoL::SayAct::update` (`0x62FCD0`) вплоть до `sub_550FB0` (`0x550FB0`) — всё до
    /// блокирующего вызова:
    ///
    /// 1. найти сущность по `sys_name` (`sub_5C6A50`, обход сущностей уровня);
    /// 2. **имя никому не принадлежит ⇒ ничего не показывается**, акт готов в этом же `update` —
    ///    молчаливая ветка оригинала;
    /// 3. разрешить фразу в `locale.txt` (`sub_5CFA30`), что не падает: отсутствующий ключ даёт
    ///    текст `No such phrase: <key>` и ПОКАЗЫВАЕТСЯ;
    /// 4. спрятать HUD, вдвое убавить громкость, послать камеру к говорящему за
    ///    [`crate::logic::say::CAMERA_SECONDS`], запустить `.wav`;
    /// 5. открыть `DialogScreen` с записью ([`crate::logic::say::SayRecord`]).
    ///
    /// `true` — окно реально открылось, акт должен ждать игрока.
    fn say_show(&mut self, who: &str, phrase_key: &str) -> bool;

    /// ≙ условие цикла `sub_4AF750` — байт `DialogScreen+92`, поднимаемый кликом по `back`
    /// (`sub_45E870`) или любой из четырёх клавиш [`crate::logic::say::CLOSING_KEYS`]
    /// (`sub_45F6F0`).
    /// `true` = игрок окно ещё не закрыл, акт держит всю очередь.
    fn say_window_open(&self) -> bool;

    /// ≙ хвост `sub_45D720` плюс хвост `sub_550FB0`: вернуть громкость и всё, что убрал показ.
    /// Зовётся ровно раз на показанную реплику, в кадр, когда окно впервые найдено закрытым.
    fn say_finish(&mut self);

    /// ≙ окно `gqs_add_hero` «Взять %s в команду?» внутри `sub_5C62E0`:
    ///
    /// ```text
    /// msg = format(str_res["gqs_add_hero"], имя);
    /// if ( v2->info[108] == 0 || noAsk || sub_5C71E0(msg) )   // <- вопрос
    ///     sub_5C6780(v2, 4);                                  // <- вступление
    /// ```
    ///
    /// [`RecruitAsk::Asked`] — окно открылось, акт обязан ЖДАТЬ, заморозив очередь (`sub_5C71E0`
    /// не возвращается, пока игрок не ответил, как `sub_45D720` у реплики).
    /// [`RecruitAsk::JoinNow`] — спрашивать незачем: кандидат не прошёл проверки (вопроса у
    /// оригинала нет, `sub_5C62E0` возвращает 0 до окна) или его нельзя уволить (`+108 == 0`,
    /// `cannot_dismiss`: `add_hero(player)` стартового акта ВЗ). [`RecruitAsk::NoWindow`] — мир
    /// без экрана; умолчание намеренно: спросить умеет только уровень.
    fn recruit_ask(&mut self, sys_id: &str) -> RecruitAsk {
        let _ = sys_id;
        RecruitAsk::NoWindow
    }

    /// Ответ игрока на окно вербовки: `None` — думает (окно висит, очередь стоит); `Some(true)` —
    /// «Да»; `Some(false)` — «Нет», вступления нет вовсе.
    /// Зовётся раз в кадр, пока акт ждёт;
    /// кадр ответа — возврат из `sub_5C71E0`, окно к этому моменту убрано.
    fn recruit_answer(&mut self) -> Option<bool> {
        Some(true)
    }

    // Выдача «принеси предмет»: мировая половина тракта `bring(item, who)`
    // (`sub_629260`/`sub_629330`) — скан хранилищ, вопрос, изъятие. Четыре метода, а не один, как у
    // `say` три: вопрос у оригинала МОДАЛЬНЫЙ (`sub_550A90` крутит свой цикл), порт отвечает по
    // кадрам, форма — `recruit_ask`/`recruit_answer` буквально.

    /// ≙ скан семи разрядов хранения (`sub_628D50` → `sub_628E90`, фильтр стороны `[акт+4] = 4`):
    /// несёт ли сторона игрока ПРЕДМЕТ НАБОРА. Имя в `bring(item, who)` — имя набора
    /// `Scripts/Logic/item_sets.txt` (все 28 живых `task : bring(...)`); разрешение имени и
    /// семантика проверок — [`crate::logic::bring`]; сравнение имён точное
    /// (`char_traits::compare`), без регистра. `false` — имени в файле нет (`sub_537C60` промах:
    /// вопроса нет вовсе) или отряд не несёт/недоплачивает.
    fn squad_carries(&self, item: &str) -> bool {
        let _ = item;
        false
    }

    /// ≙ `ThingsTaker` (`sub_628DF0` → `sub_628FA0`): исполнить набор БЕЗУСЛОВНО по порядку строки
    /// — вещевой токен изымает ОДИН экземпляр из хранилищ игрока (первое совпадение, слот
    /// освобождается, предмет уничтожается),
    /// `money(N)` вычитает сумму из кошелька отряда (изъятие частичное). `false` — изымать нечего:
    /// оригинал завершает задачу и тогда, потому `false` ничего не гейтит, только лог.
    fn take_from_squad(&mut self, item: &str) -> bool {
        let _ = item;
        false
    }

    /// ≙ `sub_550A90(sub_5230E0("qqs_want_give_item"))` внутри `sub_629330`: модальный вопрос «Вы
    /// желаете отдать предметы?» (`{ДАН} str_res.txt:195`).
    /// `true` — вопрос поднят, выдача ждёт [`Self::bring_answer`]; `false` — спросить не на чем
    /// (нет `QuestionBox.txt`), выдача снимается как при «нет»: предмет не исчезает без ответа
    /// игрока.
    fn bring_ask(&mut self, item: &str, who: &str) -> bool {
        let _ = (item, who);
        false
    }

    /// Ответ игрока: `None` — думает; `Some(true)` — «да», изъять и завершить; `Some(false)` —
    /// «нет», выдача снимается.
    /// Зовётся раз в кадр, пока выдача на стадии вопроса.
    fn bring_answer(&mut self) -> Option<bool> {
        Some(false)
    }

    // Репортёр наград и лента: два метода вместо одного (как у камеры три): составление строки
    // (`sub_624080` спрашивает `sub_5230E0` по четырём ключам) отделено от показа (`sub_56E350`).
    // Порт составляет строку в акте-репортёре ([`super::report::compose_quest_reward_line`], тот же
    // порядок и запятые), а мир даёт только ключи и ленту.

    /// ≙ `sub_5230E0`: текст строки по ключу `str_res.txt`; нет ключа — ПУСТАЯ строка (общее
    /// поведение промаха).
    fn str_res(&self, _key: &str) -> String {
        String::new()
    }

    /// ≙ `PoL::AddRankAct` `0x630C60`: тело по имени (`sub_5C6A50`), его слот 5 (`+0x14`, человек)
    /// и повышение звания `sub_514510` ([`crate::logic::ranks`]). Тела нет или это не человек —
    /// ничего. Возвращает новое звание, если оно изменилось.
    fn add_rank(&mut self, _name: &str) -> Option<i32> {
        None
    }

    /// ≙ `sub_56E350(строка, 0)`: одна строка в ленту справа (MessageWindow).
    /// Зовёт репортёр наград в кадр завершения хук-акта квеста — синхронно с тиком, как dispose
    /// записи оригинала (`0x624440` → `0x624080` → `0x56E350`);
    /// потому это метод мира, а не опрос вроде `gf_journal_updated`.
    fn post_feed_line(&mut self, _line: &str) {}

    /// YOLO «Квесты без разговоров» (`port.yolo.quiet_quests`, [`super::act::QuietTalkAct`]): включена ли функция. Мир без уровня — нет.
    fn quiet_quest_talks(&self) -> bool {
        false
    }

    /// Идёт ли катсцена `sscene(...)` (режим [`Self::enter_scene_mode`]). Мир без уровня — нет.
    fn scene_mode_active(&self) -> bool {
        false
    }

    /// Имя тела с этим `sys_name`, как его показывает игра (`people.txt`/`tech.txt`); `None` — тела нет или имени нет.
    fn display_name_of(&self, _sys_name: &str) -> Option<String> {
        None
    }
}

/// Мир, которого нет: кампания тикает и вне уровня, и в каждом юнит-тесте.
/// Все методы ничего не делают; `spawn_by_sys_id`/`disappear` отвечают `0`, `door` — `0.0` (как
/// оригинал для ненайденной двери),
/// два поиска за `camfocus` — `None` (оригинальное «не найдено», ветка, кончающая акт на первом `update`).
#[derive(Debug, Clone, Copy, Default)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub struct NoWorld;

impl ScriptWorld for NoWorld {
    fn spawn_by_sys_id(&mut self, _sys_id: &str) -> usize {
        0
    }

    fn disappear(&mut self, _sys_id: &str) -> usize {
        0
    }

    fn destruct(&mut self, _name: &str) {}

    fn door(&mut self, _name: &str, _open: bool) -> f32 {
        0.0
    }

    fn squad_size(&self) -> usize {
        0
    }

    fn grant_experience(&mut self, _per_member: &[i32]) {}

    fn give(&mut self, _item: &str, _to: Option<&str>) {}

    fn give_money(&mut self, _amount: i32) {}

    fn set_alignment(&mut self, _a: &str, _b: &str, _relation: Relation) {}

    fn roster_set(&mut self, _sys_id: &str, _allowed: bool) {}

    fn squad_add(&mut self, _sys_id: &str) -> bool {
        false
    }

    fn squad_remove(&mut self, _sys_id: &str) -> bool {
        false
    }

    fn refresh_exit_mask(&mut self) {}

    fn request_level(&mut self, _destination: &str) {}

    fn play_movie(&mut self, _name: &str) {}

    fn end_game(&mut self, _win: bool) {}

    /// Никого нигде нет: `camfocus` падает на следующий шаг, `camfollow` не наводится вовсе — как у
    /// оригинала вне уровня.
    fn entity_position(&self, _sys_id: &str) -> Option<[f32; 3]> {
        None
    }

    fn object_position(&self, _name: &str) -> Option<[f32; 3]> {
        None
    }

    /// Вне уровня камеры нет, `MoveTo` на пустом — ничто.
    fn camera_move_to(&mut self, _point: [f32; 3], _seconds: f32) {}
    /// Искать некого, ходить некому — ответ оригинала для `sys_id`, который никто не несёт; акт
    /// кончается на первом `update`.
    fn script_move(
        &mut self,
        _sys_id: &str,
        _target: MoveTarget<'_>,
        _gait: MoveGait,
    ) -> Option<ScriptMove> {
        None
    }

    fn script_move_running(&self, _body: usize) -> bool {
        false
    }

    fn script_move_finish(&mut self, _handle: ScriptMove) {}
    /// Открыто: в мире, которого нет, нет и `LoadingScreen` — ответ оригинала при промахе поиска.
    fn scene_gate_open(&self) -> bool {
        true
    }

    fn enter_scene_mode(&mut self) {}

    fn leave_scene_mode(&mut self) {}

    /// Никого нет — говорить некому: `sub_5C6A50` не находит сущность, окно не открывается, акт
    /// кончается на первом `update` (как у оригинала вне уровня).
    fn say_show(&mut self, _who: &str, _phrase_key: &str) -> bool {
        false
    }

    fn say_window_open(&self) -> bool {
        false
    }

    fn say_finish(&mut self) {}

    /// Экрана нет — спросить не на чем, вступление идёт без вопроса (это же сохраняет поведение
    /// тестов `add_hero` до появления окна).
    fn recruit_ask(&mut self, _sys_id: &str) -> RecruitAsk {
        RecruitAsk::NoWindow
    }

    fn recruit_answer(&mut self) -> Option<bool> {
        Some(true)
    }

    /// Никто ничего не несёт — вопрос не должен подняться: выдача снимается как при «нет».
    fn squad_carries(&self, _item: &str) -> bool {
        false
    }

    fn take_from_squad(&mut self, _item: &str) -> bool {
        false
    }

    /// Спросить не на чем — выдача снимается, предмет без ответа игрока не исчезает.
    fn bring_ask(&mut self, _item: &str, _who: &str) -> bool {
        false
    }

    fn bring_answer(&mut self) -> Option<bool> {
        Some(false)
    }
}
