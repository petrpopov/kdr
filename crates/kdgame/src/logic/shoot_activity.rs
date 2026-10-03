//! `ShootActivity` — выстрел, растянутый на КАДРЫ: ради этого тело видимо стреляет.
//! Симптом владельца: «хакера на каком-то ходу застрелили, но непонятно кто, потому что анимации
//! стрельбы нету».
//! Анимация не терялась — её никто не просил: порт решал весь спуск внутри одного вызова
//! `level::scene::GameScene::fire_between`, за один кадр, и не оставалось живого объекта, чтобы
//! водить клипы тела или держать пулю в воздухе.
//!
//! Оригинал делает наоборот. `sub_5AE2E0` — ФАБРИКА: строит `ShootManager` и `ShootActivity` (ctor
//! `sub_5BBA80`, vtable `0x697ED4`) и отдаёт активность телу. Дальше её тикают каждый кадр
//! (`sub_5BBE30`, слот 1), и она сама отвечает, играет ли ещё —
//! контракт [`super::activity::Activity`].
//!
//! # Машина — `sub_5BC260`, визитор пешехода (vtable `0x697EF0` слот 1)
//!
//! Пять живых состояний по таблице байтов. ДОКАЗАНО ДИЗАССЕМБЛЕРОМ `0x5BC287..0x5BC2AF`:
//!
//! ```text
//! 0x5bc289  movss xmm0, [esi+0x58]     ; the deadline
//! 0x5bc28e  comiss xmm0, [0x70d960]    ; ...against the global clock
//! 0x5bc295  ja 0x5bc45d                ; deadline > clock -> do nothing this frame
//! 0x5bc29b  mov eax, [esi+0x6c]        ; the state
//! 0x5bc29e  dec eax
//! 0x5bc29f  cmp eax, 0xc
//! 0x5bc2a2  ja 0x5bc45d                ; outside 1..13 -> out
//! 0x5bc2a8  movzx eax, [eax+0x5bc488]  ; index table: 00 01 05 05 02 05 05 05 05 05 05 03 04
//! 0x5bc2af  jmp [eax*4+0x5bc470]
//! ```
//!
//! ⚠️ Порядок `comiss deadline, clock; ja` значит **«действовать, когда срок прошёл»**, а не
//! зеркальное чтение; проверено по байтам, потому что эта пара инструкций встречается в образе в
//! обе стороны.
//!
//! ```text
//! 5  -> not turned onto the target yet? keep turning. Turned -> state 12 (NO deadline written)
//! 12 -> play anim 12, deadline = its end, state 13
//! 13 -> queue empty (or interrupted)? play anim 1, walk back to the firing cell, state 1
//!       else fire ONE bullet, play anim 13, deadline = its end, state STAYS 13
//! 1  -> back on the remembered cell (within 0.2)? play anim 2, deadline = its end, state 2
//! 2  -> terminal
//! ```
//!
//! # Срок — АБСОЛЮТНОЕ ВРЕМЯ, которое возвращает АНИМАЦИЯ
//!
//! ⚠️ **Hex-Rays здесь солгал — в третий раз для проекта.** Его прототип `void sub_5BC260(int a1,
//! double a2, int **a3)` и запись `*(float *)(a1 + 88) = a2`; никакого `a2` нет. На `0x5BC45A`
//! инструкция `d95e58  fstp dword ptr [esi+0x58]` —
//! срок снимается со **стека FPU**, т.е. это ВОЗВРАТ только что сделанного вызова, и каждый выход —
//! `ret 4` (один аргумент на стеке, `EntityRef`). Вызов всегда `call [edx+0x18]`, слот 6
//! графического дескриптора —
//! `GraphHuman::sub_545F00` -> `GraphEntity::sub_545CF0` -> слот 4 `RealEntity` (`sub_449280` ->
//! `sub_448B40`); `sub_448B40` возвращает собственный `a3` (полученные часы), когда действие
//! реально не меняется, и конец клипа иначе.
//! Значение, сравниваемое с абсолютными часами и равное им, когда ничего не играет, — **абсолютное
//! время конца**, а не длительность.
//!
//! # Урон НЕ применяется в момент выстрела
//!
//! `sub_5BA800` (выстрелить) трассирует, катает, заполняет 92-байтовую запись, спрашивает у слота 3
//! `EffectPlayer` ВРЕМЯ ПРИЛЁТА пули и кладёт запись в список менеджера. `sub_5BA6B0`, качаемая из
//! тика активности каждый кадр, обходит список
//! и зовёт `sub_5BA080` (урон) только для записи, чьё время прилёта часы уже перешли. **Исход
//! фиксируется при спуске; задерживается только его применение.** [`ShootManager::pump`] — этот
//! обход.
//!
//! # Выстрел в ТОЧКУ — `sub_5B71F0`, и чем он оказался
//!
//! У движка одна фабрика выстрела (`sub_5AE2E0`) и четыре вызывающих; различает их ДЕСКРИПТОР ЦЕЛИ
//! и маска. `sub_5B7360` и `sub_5B71F0` — одни и те же 400 байт дважды: те же отказы (`"bad
//! entity"`, `"bad vehicle"`, `"no weapon or ammo"`, `"not safe shoot"`),
//! та же точность `sub_52E700`, тот же хвост. **Вся разница — один `push`:**
//!
//! ```text
//! 0x5b748d  53          push ebx     ; sub_5B7360: EBX = [ebp+0xC], the TARGET's entity id
//! 0x5b748e  call 0x5ad550
//! 0x5b7499  push 0x17087
//!
//! 0x5b72f0  56          push esi     ; sub_5B71F0: ESI = [ebp+8],  the SHOOTER's OWN entity id
//! 0x5b72f1  call 0x5ad550
//! 0x5b72fc  push 0x10085
//! ```
//!
//! ⚠️ **«Выстрел в точку» не целится в точку.** `esi` грузится один раз, `0x5B7217 mov esi, [ebp +
//! 8]`, и это то самое значение, по которому функция разрешает стрелка (`sub_515C40`) и проверяет
//! линию огня (`sub_5B5D60`). Тройка float от вызывающего (`[ebp+0xC]`)
//! доходит ровно до двух вызовов — `sub_5283B0` (достанет ли стрелок?) и `sub_5B5D60(shooter,
//! nullptr, point)` (безопасна ли линия огня?) — и нигде не хранится. Дескриптор `sub_5AD550`
//! называет стрелка, вид `3`, на нём строится весь `ShootManager`.
//! Два независимых подтверждения, что это чтение, а не ошибка трассировки регистра:
//! * маска: в `0x10085` нет битов `0x2000` и `0x4000`, из-за которых `sub_5AE2E0` строит стороны
//!   цели из дескриптора (`sub_5B9460`, `sub_5BAE00`); выстрел по сущности (`0x17087`) и
//!   собственный игрока (`0x1F083`) их ставят. Стороны цели тут строить нечего;
//! * единственный вызывающий: `sub_59B200` — `RepairBotNode::thinkAttack` (по собственным строкам
//!   лога `"|RBOT|thinkAttack:  будем стрелять"` `0x695AC4` и `"|RBOT|thinkAttack:  выстрел
//!   пошел!!!"` `0x695AE8`), и точка, которую он передаёт, — его СОБСТВЕННАЯ позиция плюс `(1, 1,
//!   1)`.
//!
//! ⇒ **ремонтный бот ничего не ремонтирует и ни в кого не стреляет.** Он гонит целый спуск с
//! дескриптором-самим-собой: поворачивается на вырожденный курс (то есть никак), поднимает оружие,
//! играет `Shoot Recoil` на каждый патрон очереди, тратит патроны
//! и пускает записи в воздух, не называющие целевой сущности. Игрок видит робота над машиной,
//! палящего из `hcyber` себе под ноги — так в этой игре выглядит «ремонт», и поэтому цепочка урона
//! порта такого никогда бы не произвела.
//! [`ShootTarget`] — это различие, и единственное, что модуль для точечного выстрела делает иначе:
//! машина, анимации, сроки и счётчик общие.
//!
//! # Чем модуль НЕ является
//!
//! Урона и точности не считает — всё это [`super::attack::resolve_pull`], который сцена зовёт по
//! разу на пулю в момент выдачи [`ShootOrder::FireOne`]. Здесь — ПОРЯДОК событий и кадры, на
//! которых они идут.

use super::activity::{Activity, Kind};
use super::attack::BulletResolved;
use crate::model::species::Action;

/// Карта код анимации -> СТРОКА `species/*.txt`, `sub_545CF0` (`GraphEntity` слот 6).
///
/// **ДОКАЗАНО ДИЗАССЕМБЛЕРОМ, а не декомпилятором.** `0x545D0E..0x545D17` — `cmp eax, 0xf; ja
/// default; jmp [eax*4 + 0x545eb8]`, и каждая ветка пушит в слот 4 `RealEntity` однобитную МАСКУ
/// (`call dword ptr [eax + 0x10]`). Номер бита маски — индекс строки в [`Action::ALL`]
/// (та же индексация `_BitScanForward`, что `crate::model::species::WeaponClass` описывает для колонок):
///
/// | code | arm | mask | bit | row |
/// |---|---|---|---|---|
/// | 0 | `0x545E20` | `0x400` | 10 | `Use` |
/// | 1 | `0x545D39` | `0x8` | 3 | `Walk` |
/// | 2 | `0x545D54` | `0x2` | 1 | `Stay` |
/// | 3 | `0x545D6F` | `0x80` | 7 | `Death` |
/// | 4 | `0x545D8D` | `0x4` | 2 | `Hurt` |
/// | 5 | `0x545D1E` | `0x10` | 4 | `Turn` |
/// | 6 | `0x545DC6` | `0x8000` | 15 | -- (no such row; see below) |
/// | 7 | `0x545DA8` | `0x200` | 9 | `Fall` |
/// | 8 | `0x545DE4` | `0x1000` | 12 | `Reload` |
/// | 9 | `0x545E02` | `0x10000` | 16 | -- (no such row) |
/// | 10, 11 | `0x545EB0` | -- | -- | `fldz`: nothing plays, `0.0` returned |
/// | **12** | `0x545E3E` | `0x20` | 5 | **`Shoot`** |
/// | **13** | `0x545E59` | `0x40` | 6 | **`ShootRecoil`** |
/// | 14 | `0x545E74` | `0x2000` | 13 | `AimShoot` |
/// | 15 | `0x545E8F` | `0x4000` | 14 | `AimShootRecoil` |
///
/// Коды `6` и `9` называют биты за пределами пятнадцати строк [`Action`] порта, `10`/`11` падают в
/// умолчание `fldz`: все четыре отвечают `None`, а не угадываются. Карта — единственное место, где
/// номер состояния `sub_5BC260` становится пулом клипов `species/*.txt`.
#[must_use]
pub const fn anim_action(code: u32) -> Option<Action> {
    match code {
        0 => Some(Action::Use),
        1 => Some(Action::Walk),
        2 => Some(Action::Stay),
        3 => Some(Action::Death),
        4 => Some(Action::Hurt),
        5 => Some(Action::Turn),
        7 => Some(Action::Fall),
        8 => Some(Action::Reload),
        12 => Some(Action::Shoot),
        13 => Some(Action::ShootRecoil),
        14 => Some(Action::AimShoot),
        15 => Some(Action::AimShootRecoil),
        // 6 и 9 — маски 0x8000/0x10000, строк которых у `Action` порта нет; 10 и 11 — умолчание
        // `fldz`. Сообщается «играть нечего», а не выдумывается.
        _ => None,
    }
}

/// Движение №3 — строка `Death`.
/// `[ДИЗ 0x5823B0..0x5823B9]` стратегия гибели человека (`sub_582180`) последним делом перед
/// ответом `1` играет именно его: `push 3` в тот же переводчик кодов, чью таблицу разбирает
/// [`anim_action`]. Зовёт `crate::level::scene::GameScene::lay_corpse`.
pub const ANIM_DEATH: u32 = 3;
/// `push 0xc` на `0x5BC330` — «поднять оружие», строка `Shoot` матрицы вида.
pub const ANIM_READY: u32 = 12;
/// `push 0xd` на `0x5BC40D` — **сам выстрел**, один проход на пулю, строка `Shoot Recoil`.
pub const ANIM_FIRE: u32 = 13;
/// `push 1` на `0x5BC394` — возврат пешком на клетку выстрела (строка `Walk`).
/// ⚠️ Возвращённое время конца выбрасывается (`ddd8 fstp st(0)` сразу после вызова), так что этот
/// вызов срок НЕ двигает.
pub const ANIM_RETURN: u32 = 1;
/// `push 2` на `0x5BC44F` — поза, на которой кончается выстрел (строка `Stay`).
pub const ANIM_SETTLE: u32 = 2;

/// Насколько близко к запомненной клетке выстрела считается «вернулся, откуда стрелял».
/// **Байты, не декомпилятор:** `0x5BC41A` — `c70424cdcc4c3e  mov dword ptr [esp], 0x3e4ccccd` =
/// `0.2f`, третий аргумент
/// `sub_546BE0(sub_546990(entity), this+4, 0.2f)`; `sub_546BE0` сравнивает КВАДРАТ плоского
/// расстояния с квадратом этого числа — радиус в мировых единицах, высота игнорируется.
pub const RETURN_TOLERANCE: f32 = 0.2;

/// Маска `sub_5B7360`: выстрел по СУЩНОСТИ — путь всех боевых классов ИИ. ДОКАЗАНО ДИЗАССЕМБЛЕРОМ:
/// `0x5b7499  6887700100  push 0x17087` — третий аргумент `sub_5AE2E0`, пушится сразу за
/// дескриптором `sub_5AD550`, построенным из `ebx` — entity id ЦЕЛИ.
pub const MASK_SHOOT_ENTITY: u32 = 0x1_7087;

/// Маска `sub_5B71F0`: выстрел в ТОЧКУ (что это на деле значит — док модуля).
/// ДОКАЗАНО ДИЗАССЕМБЛЕРОМ: `0x5b72fc  6885000100  push 0x10085`. От [`MASK_SHOOT_ENTITY`]
/// отличается ровно четырьмя битами, и два из них несущие:
/// `0x2000` строит `sub_5B9460(descriptor, 0)` в `mgr+80`, `0x4000` — `sub_5BAE00(descriptor)` в
/// `mgr+88`: оба читают дескриптор как ЦЕЛЬ, а точечный выстрел не ставит ни одного. Два других
/// второстепенны: `0x1000` выбирает слово флагов менеджера `59` вместо `25`,
/// `0x2` добавляет декоратор `sub_5C0B00` (`UpdateVisMapDrv`, по имени его конструктора), без
/// которого точечный выстрел обходится.
pub const MASK_SHOOT_POINT: u32 = 0x1_0085;

/// На что нацелен спуск — четвёртый аргумент `sub_5AE2E0`, дескриптор цели.
/// Два варианта — два `push` из дока модуля; больше ничто в движке не отличает выстрел по телу от
/// выстрела в точку.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShootTarget {
    /// `sub_5B7360` + [`MASK_SHOOT_ENTITY`]: `sub_5AD550(descriptor, targetEntityId)`.
    /// У порта — индекс размещения.
    Body(usize),
    /// `sub_5B71F0` + [`MASK_SHOOT_POINT`]: `sub_5AD550(descriptor, MY OWN entityId)`.
    /// Точка здесь — та, против которой гнали два гейта (`sub_5283B0`, `sub_5B5D60`), хранится для
    /// лога и линии дула. **Это не точка прицела**:
    /// дескриптор называет стрелка, поэтому состояние `5` поворачивается на самого себя
    /// (вырожденный `atan2` — поворота нет вовсе), а пули не называют целевой сущности.
    Point([f32; 3]),
}

impl ShootTarget {
    /// Тело, которое этот спуск может повредить, или `None` для точечного выстрела — `*(descriptor + 28)` есть `EntityRef` самого стрелка, а не чужой.
    #[must_use]
    pub const fn body(self) -> Option<usize> {
        match self {
            Self::Body(index) => Some(index),
            Self::Point(_) => None,
        }
    }

    /// Какую маску получил `sub_5AE2E0` для этого вида спуска.
    #[must_use]
    pub const fn mask(self) -> u32 {
        match self {
            Self::Body(_) => MASK_SHOOT_ENTITY,
            Self::Point(_) => MASK_SHOOT_POINT,
        }
    }
}

/// Поле состояния, `activity+0x84` — значения, по которым выбирает таблица байтов `0x5BC488`.
/// Числа оригинальные и сохранены как дискриминанты: вся диспетчеризация — `state - 1` индексом в
/// эту таблицу, перенумерация молча дала бы другую машину.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ShootState {
    /// `1` — возврат на клетку, с которой стреляли (`0x5BC413`).
    Returning = 1,
    /// `2` — терминальное (`0x5BC474`); тик сообщает «не играет», когда в воздухе ничего нет.
    Done = 2,
    /// `5` — поворот на цель (`0x5BC2B6`); конструктор стартует здесь.
    Aiming = 5,
    /// `12` — оружие поднимается (`0x5BC321`).
    Ready = 12,
    /// `13` — стрельба, одна пуля за проход (`0x5BC340`).
    Firing = 13,
}

/// Одна пуля в воздухе — 92-байтовая запись, которую `sub_5BA230` кладёт в список менеджера.
/// Хранятся только поля, нужные порту: исход (уже разыгран, `rec+80` и блок урона), в кого, и
/// `rec+76` — время прилёта, с которым `sub_5BA6B0` сравнивает часы.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PendingHit {
    /// `rec+76`: АБСОЛЮТНЫЕ часы, на которых пуля прилетает.
    /// Тест `sub_5BA6B0` — `if (clock <= arrive_at) it is still flying`, поэтому пуля с прилётом,
    /// равным часам кадра выстрела, прилетает в СЛЕДУЮЩЕМ кадре, а не в том же.
    pub arrive_at: f32,
    /// Тело, против которого разрешена пуля, по номеру сущности сцены.
    /// **`None` для точечного выстрела** (`sub_5B71F0`) — форма самой записи, а не удобство порта:
    /// дескриптор `sub_5AD550` называет СТРЕЛКА, и у `switch (*(rec + 80))` в `sub_5BA080` нет
    /// другой сущности, которой отдать исход.
    /// Какой из шести кодов несёт такая запись — НЕ УСТАНОВЛЕНО: порт приземляет пулю и ничего не
    /// применяет, а не выдумывает исход.
    pub target: Option<usize>,
    /// Точка, куда пуля летит, — мировые координаты прилёта.
    /// У выстрела в точку это сама точка прицела (`sub_5BA230` трассирует до неё), у выстрела по
    /// телу — точка прицела тела на момент спуска. Читает только прилёт без цели
    /// ([`crate::level::scene::GameScene::apply_bullet_arrival`]): у оригинала исход трассировки
    /// «4» (именуемый объект) решается мешем объекта, у порта объект ищется габаритом вокруг точки
    /// прилёта — записанное расхождение (объектные меши в `WorldTrace` порта не входят).
    pub point: [f32; 3],
    /// Что уже решил жребий — фиксируется при спуске, применяется здесь.
    pub outcome: BulletResolved,
}

/// `ShootManager` (`sub_5B9990`), сведённый к двум полям, которые машина реально читает.
/// Счётчик пуль живёт здесь, а не на активности — раскладка оригинала (`mgr+68`, заполняется
/// `ShootManagerDetails::Initializer` из `sub_537FF0(weapon, mode)` —
/// [`super::shot::rounds_per_pull`] у порта): так **одна активность обслуживает всю очередь**: N
/// пуль — N проходов состояния 13, а не N активностей.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShootManager {
    /// `mgr+68`. `sub_5BA800` отказывает при нуле и иначе уменьшает; `sub_5BA040` сообщает «очередь
    /// исчерпана» проверкой на ноль.
    pub bullets_left: i32,
    /// `mgr+76`: кто-то снаружи попросил остановить очередь.
    /// `sub_5BA040` обнуляет счётчик, увидев это, — так выстрел обрывают, не разрушая активность.
    pub interrupted: bool,
    /// `mgr+96`: двусвязный список записей в полёте.
    pub in_flight: Vec<PendingHit>,
    /// Счётчик записей, который `sub_5BA230` увеличивает на каждой пуле и чей тест `== 1` (`[ДИЗ
    /// 0x5BA342 cmp [edi+0x38], 1]`) разводит ветви ПЕРВОЙ и последующих пуль очереди. «Устойчивый»
    /// — в отличие от `in_flight.is_empty()`,
    /// которым порт ошибочно мерил «первую»: насос (`pump`) удаляет прилетевшие записи, и после
    /// прилёта первой пули очередь снова выглядела пустой — следующая пуля заново проходила
    /// first-ветку подбора отклонения (повтор случайного подбора направления и расхода RNG).
    /// Сбрасывается при завершении очереди (`Firing` → `Returning` в [`ShootActivity::step`]);
    /// менеджер каждой новой очереди и так свеж по построению.
    pub bullets_fired: u32,
}

impl ShootManager {
    /// `sub_5BA040`: очередь кончилась? Заодно применяет прерывание ровно там, где это делает оригинал.
    fn queue_spent(&mut self) -> bool {
        if self.interrupted {
            self.bullets_left = 0;
        }
        self.bullets_left <= 0
    }

    /// Открытие `cmp dword ptr [edi+0x44], 0` и `dec` в `sub_5BA800`: снять одну пулю со счётчика
    /// или ответить `false`, когда их нет.
    fn take_bullet(&mut self) -> bool {
        if self.bullets_left <= 0 {
            return false;
        }
        self.bullets_left -= 1;
        true
    }

    /// Увеличение счётчика в `sub_5BA230` — порядковый номер записываемой пули, `1` для первой в очереди.
    /// Это тест, которым `[ДИЗ 0x5BA342]` отделяет ветвь первой пули против `1`; он считает ЗАПИСИ,
    /// а не записи, ещё находящиеся в воздухе:
    /// очередь, чья первая пуля уже приземлилась, продолжает счёт, а не начинает заново.
    pub fn take_bullet_ordinal(&mut self) -> u32 {
        self.bullets_fired += 1;
        self.bullets_fired
    }

    /// `sub_5BA6B0`: обойти список в полёте, вернуть всё, что часы догнали, и сообщить, летит ли
    /// ещё что-то. Сравнение оригинальное: `clock <= arrive_at` значит ЕЩЁ ЛЕТИТ, граница
    /// принадлежит пуле, а не урону — запись с прилётом ровно сейчас ждёт ещё кадр. Прилёты выходят
    /// в порядке списка.
    fn pump(&mut self, clock: f32, arrivals: &mut Vec<PendingHit>) -> bool {
        let mut index = 0;
        while index < self.in_flight.len() {
            if clock <= self.in_flight[index].arrive_at {
                index += 1;
                continue;
            }
            arrivals.push(self.in_flight.remove(index));
        }
        !self.in_flight.is_empty()
    }
}

/// Что тик прочитал из мира за этот кадр.
/// Визитор оригинала спрашивает сущность об этих трёх вещах напрямую; у порта объекта-сущности нет,
/// сцена отвечает перед тиком. В структуре, а не аргументами тика — чтобы [`Activity::tick`]
/// оставался одно-методным контрактом движка.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ShootFrame {
    /// `dword_70D960` — монотонные игровые секунды (`GameScene::clock_seconds` порта).
    pub clock: f32,
    /// Секунды с прошлого тика — для поворота в состоянии `5`.
    pub dt: f32,
    /// Курс, на который телу надо встать, чтобы стрелять, или `None`, когда его не вывести (два
    /// тела на одной точке).
    /// `None` считается «уже повернулось», чтобы вырожденная пара не заблокировала машину.
    pub heading_to_target: Option<f32>,
    /// `sub_547630` -> слот 23 `RealEntity` (`sub_446EC0`): уже ли тело повёрнуто на цель достаточно?
    /// ✅ **Порог НЕ «не установлен», и никогда не был полем.** `0x6849E0` = π/60 = **3 градуса**,
    /// литерал `double` в `.rdata`, который Hex-Rays выбросил из вызова `cos` — недостающий операнд
    /// проект и читал как «поле без писателя».
    /// Отвечает [`super::activity::is_shot_aligned`]. Раньше отвечали шестиградусным гейтом ИИ и
    /// разностью углов вместо скалярного произведения — это вносило причуду заворота, которой у
    /// движка тут нет.
    pub turned_onto_target: bool,
    /// `sub_546BE0(current, remembered_cell, 0.2f)`: вернулось ли тело на клетку, с которой стреляло?
    pub at_home: bool,
}

/// Одно решение тика, которое мир обязан выполнить в этот кадр — вызовы `sub_5BC260` через
/// сущность, превращённые в значения, чтобы модулю не нужна была сцена.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShootOrder {
    /// `sub_547870(entity, atan2(...))` состояния `5`: продолжать вести тело к `facing`.
    Turn { facing: f32 },
    /// Слот 6 с этим кодом анимации.
    /// `sets_deadline` — `false` ровно для одного вызова, [`ANIM_RETURN`], чей результат оригинал
    /// выбрасывает `fstp st(0)`.
    Play { code: u32, sets_deadline: bool },
    /// Состояние `13`: `sub_5BA800` — разрешить ОДНУ пулю и пустить в воздух.
    /// Счётчик к выдаче уже уменьшен, как делает `dec` самого `sub_5BA800` до трассы.
    FireOne,
    /// Ветвь исчерпанного состояния `13`: `sub_5475E0(entity, remembered_cell)` — идти назад на
    /// клетку, с которой стреляли.
    GoHome,
}

/// Сама активность: объект `sub_5BBA80` с полями, которые читает машина.
/// Имена полей несут смещения оригинала в доках; раскладка порта.
#[derive(Debug, Clone)]
pub struct ShootActivity {
    /// `+120/124`: `EntityRef` на стрелка (здесь — номер сущности).
    pub shooter: usize,
    /// Четвёртый аргумент `sub_5AE2E0` — дескриптор цели в единственной форме, которая здесь важна:
    /// тело ([`ShootTarget::Body`], `sub_5B7360`) или точка ([`ShootTarget::Point`], `sub_5B71F0`).
    pub target: ShootTarget,
    /// `+132`: состояние. Конструктор ставит `5`.
    state: ShootState,
    /// `+112`: срок в абсолютных секундах часов.
    /// **Конструктор ставит `0`**, так что первый тик действует сразу.
    deadline: f32,
    /// `+108`: бит `1` ставится при входе в состояние 13, бит `2` при отказе от очереди, бит `4`
    /// когда пуля первый раз реально покинула ствол.
    /// Читает что-либо ещё только бит `4`: базовая активность наводит камеру на выстрел только
    /// когда он стоит.
    flags: u32,
    /// `+128`: менеджер — счётчик и список в полёте.
    pub manager: ShootManager,
    frame: ShootFrame,
    orders: Vec<ShootOrder>,
    arrivals: Vec<PendingHit>,
}

/// `+108` бит `1`: состояние 13 вошли хотя бы раз.
pub const FLAG_ENTERED_FIRING: u32 = 1;
/// `+108` бит `2`: очередь кончилась, тело идёт домой.
pub const FLAG_GAVE_UP: u32 = 2;
/// `+108` бит `4`: хотя бы одна пуля реально покинула ствол.
/// Базовая активность (`sub_5BBDF0`) трогает фокус камеры только когда он стоит.
pub const FLAG_FIRED: u32 = 4;

impl ShootActivity {
    /// `sub_5BBA80`: свежая активность в состоянии `5` с нулевым сроком и `rounds` пулями в менеджере.
    /// `rounds` — ответ `sub_537FF0(weapon, mode)` ([`super::shot::rounds_per_pull`] здесь), и это
    /// ЕДИНСТВЕННОЕ, что решает, сколько пуль шлёт очередь.
    #[must_use]
    pub fn new(shooter: usize, target: usize, rounds: i32) -> Self {
        Self::at(shooter, ShootTarget::Body(target), rounds)
    }

    /// `sub_5B71F0` -> `sub_5AE2E0(shooter, accuracy, 0x10085, descriptor)`: та же активность,
    /// нацеленная в точку.
    /// Во всех полях идентична [`Self::new`], потому что конструктор `sub_5BBA80` в обоих путях
    /// один и тот же вызов и читает дескриптор
    /// лишь для `+96..104` (вектор «цель минус стрелок», для этого пути нулевой) и фокуса камеры.
    #[must_use]
    pub fn new_at_point(shooter: usize, point: [f32; 3], rounds: i32) -> Self {
        Self::at(shooter, ShootTarget::Point(point), rounds)
    }

    /// Сам `sub_5BBA80` — общий конструктор обоих путей.
    #[must_use]
    pub fn at(shooter: usize, target: ShootTarget, rounds: i32) -> Self {
        Self {
            shooter,
            target,
            state: ShootState::Aiming,
            // `+112 = 0`: первый тик никогда не гейтится.
            deadline: 0.0,
            flags: 0,
            manager: ShootManager {
                bullets_left: rounds.max(0),
                interrupted: false,
                in_flight: Vec::new(),
                bullets_fired: 0,
            },
            frame: ShootFrame::default(),
            orders: Vec::new(),
            arrivals: Vec::new(),
        }
    }

    /// Каким мир выглядит в этом кадре; сцена зовёт это непосредственно перед [`Activity::tick`].
    pub fn set_frame(&mut self, frame: ShootFrame) {
        self.frame = frame;
    }

    /// `fstp dword ptr [esi+0x58]` на `0x5BC45A`: только что запрошенная анимация кончается в `clock`.
    /// Зовёт сцена после передачи [`ShootOrder::Play`] с `sets_deadline` рендереру, потому что
    /// время конца — ответ АНИМАЦИИ, а клип знает только рендерер.
    pub fn set_deadline(&mut self, clock: f32) {
        self.deadline = clock;
    }

    /// Хвост `sub_5BA230`: разрешённая запись входит в список в полёте.
    pub fn push_bullet(&mut self, hit: PendingHit) {
        self.flags |= FLAG_FIRED;
        self.manager.in_flight.push(hit);
    }

    /// Всё, что решил последний тик, в порядке, в каком оригинал делает вызовы.
    pub fn take_orders(&mut self) -> Vec<ShootOrder> {
        core::mem::take(&mut self.orders)
    }

    /// Каждая пуля, которую приземлил [`ShootManager::pump`] последнего тика.
    pub fn take_arrivals(&mut self) -> Vec<PendingHit> {
        core::mem::take(&mut self.arrivals)
    }

    /// Эффект `sub_5AEB10(activity, 1, 0)`: остановить очередь на следующем проходе состояния 13.
    pub fn interrupt(&mut self) {
        self.manager.interrupted = true;
    }

    #[must_use]
    pub const fn state(&self) -> ShootState {
        self.state
    }

    #[must_use]
    pub const fn deadline(&self) -> f32 {
        self.deadline
    }

    #[must_use]
    pub const fn flags(&self) -> u32 {
        self.flags
    }

    /// `+108 & 4`: стреляли ли реально? От этого зависит фокус камеры.
    #[must_use]
    pub const fn has_fired(&self) -> bool {
        self.flags & FLAG_FIRED != 0
    }

    /// `switch` `sub_5BC260` с гейтом срока перед ним.
    fn step(&mut self) {
        if self.deadline > self.frame.clock {
            // `comiss deadline, clock; ja out` — анимация ещё идёт.
            return;
        }
        match self.state {
            ShootState::Aiming => {
                // Оригинал продолжает звать `sub_547870` (и переписывать срок из его результата),
                // пока слот 23 не ответит «повернулся». Сам переход срока НЕ пишет, поэтому кадр,
                // где тело докрутилось, — кадр, где оружие начинает подниматься.
                if self.frame.turned_onto_target || self.frame.heading_to_target.is_none() {
                    self.state = ShootState::Ready;
                } else if let Some(facing) = self.frame.heading_to_target {
                    self.orders.push(ShootOrder::Turn { facing });
                }
            }
            ShootState::Ready => {
                self.orders.push(ShootOrder::Play {
                    code: ANIM_READY,
                    sets_deadline: true,
                });
                self.state = ShootState::Firing;
            }
            ShootState::Firing => {
                self.flags |= FLAG_ENTERED_FIRING;
                if self.manager.queue_spent() {
                    self.state = ShootState::Returning;
                    // Сброс счётчика записей при завершении очереди — новая очередь начинается с
                    // чистым `[edi+0x38]` (и так по построению: `sub_5AE2E0` строит свежий менеджер
                    // на каждое нажатие).
                    self.manager.bullets_fired = 0;
                    // ⚠️ `sets_deadline: false`: `fstp st(0)` на `0x5BC394` выбрасывает ответ этого
                    // вызова, поэтому состояние 1 проверяет дистанцию уже в следующем кадре, а не
                    // ждёт конца клипа ходьбы.
                    self.orders.push(ShootOrder::Play {
                        code: ANIM_RETURN,
                        sets_deadline: false,
                    });
                    self.orders.push(ShootOrder::GoHome);
                    self.flags |= FLAG_GAVE_UP;
                } else if self.manager.take_bullet() {
                    self.orders.push(ShootOrder::FireOne);
                    self.orders.push(ShootOrder::Play {
                        code: ANIM_FIRE,
                        sets_deadline: true,
                    });
                    // Состояние намеренно ОСТАЁТСЯ `Firing`: следующая пуля — следующий проход.
                }
            }
            ShootState::Returning => {
                if self.frame.at_home {
                    self.orders.push(ShootOrder::Play {
                        code: ANIM_SETTLE,
                        sets_deadline: true,
                    });
                    self.state = ShootState::Done;
                }
            }
            ShootState::Done => {}
        }
    }
}

impl Activity for ShootActivity {
    /// `sub_5BBE30`, слот 1 vtable `0x697ED4`: машина визитора, затем насос пуль, затем ответ.
    /// Хвост оригинала дословно по форме:
    ///
    /// ```text
    /// busy = sub_5BA6B0(manager, ...)             // anything still in the air?
    ///        || (shooter && state != 2)
    /// ```
    ///
    /// ⚠️ **Насос работает и после того, как машина дошла до `Done`**: очередь, чья последняя пуля
    /// ещё летит, держит активность живой — только поэтому урон последней пули очереди вообще
    /// применяется.
    fn tick(&mut self) -> bool {
        self.step();
        let mut arrivals = core::mem::take(&mut self.arrivals);
        let flying = self.manager.pump(self.frame.clock, &mut arrivals);
        self.arrivals = arrivals;
        flying || self.state != ShootState::Done
    }

    fn kind(&self) -> Kind {
        Kind::Shoot
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::damage::HitZone;

    fn frame(clock: f32) -> ShootFrame {
        ShootFrame {
            clock,
            dt: 1.0 / 30.0,
            heading_to_target: Some(1.0),
            turned_onto_target: true,
            at_home: true,
        }
    }

    fn bullet() -> BulletResolved {
        BulletResolved {
            roll: Some(0.5),
            accuracy_percent: 100,
            distance: 1.0,
            hit: true,
            zone: Some(HitZone::Body),
            damage: None,
            reaction: None,
        }
    }

    /// Один тик с данным кадром, возвращает, что он приказал.
    fn tick_with(activity: &mut ShootActivity, frame: ShootFrame) -> (bool, Vec<ShootOrder>) {
        activity.set_frame(frame);
        let busy = activity.tick();
        (busy, activity.take_orders())
    }

    #[test]
    fn shoot_anim_codes_are_the_disassembled_table() {
        // Те две, что машина реально играет.
        assert_eq!(anim_action(12), Some(Action::Shoot));
        assert_eq!(anim_action(13), Some(Action::ShootRecoil));
        // ...и те две, что закрывают активность.
        assert_eq!(anim_action(1), Some(Action::Walk));
        assert_eq!(anim_action(2), Some(Action::Stay));
        // Пара визитора техники (`sub_5BBFA0` берёт 14/15 вместо 12/13).
        assert_eq!(anim_action(14), Some(Action::AimShoot));
        assert_eq!(anim_action(15), Some(Action::AimShootRecoil));
        // Остальное таблицы данных, чтобы опечатка в ветке умирала здесь.
        assert_eq!(anim_action(0), Some(Action::Use));
        assert_eq!(anim_action(3), Some(Action::Death));
        assert_eq!(anim_action(4), Some(Action::Hurt));
        assert_eq!(anim_action(5), Some(Action::Turn));
        assert_eq!(anim_action(7), Some(Action::Fall));
        assert_eq!(anim_action(8), Some(Action::Reload));
        // Маски за пятнадцатью строками и умолчание `fldz` — названы, не угаданы.
        assert_eq!(anim_action(6), None);
        assert_eq!(anim_action(9), None);
        assert_eq!(anim_action(10), None);
        assert_eq!(anim_action(11), None);
        assert_eq!(anim_action(16), None);
    }

    #[test]
    fn shoot_the_constructor_starts_aiming_with_a_zero_deadline() {
        let activity = ShootActivity::new(3, 7, 5);
        assert_eq!(activity.state(), ShootState::Aiming);
        assert_eq!(activity.deadline(), 0.0);
        assert_eq!(activity.manager.bullets_left, 5);
        assert!(!activity.has_fired());
        // Числа — движка, перенумерация — другая машина.
        assert_eq!(ShootState::Returning as i32, 1);
        assert_eq!(ShootState::Done as i32, 2);
        assert_eq!(ShootState::Aiming as i32, 5);
        assert_eq!(ShootState::Ready as i32, 12);
        assert_eq!(ShootState::Firing as i32, 13);
    }

    #[test]
    fn shoot_a_body_that_is_not_turned_keeps_turning_and_does_not_fire() {
        let mut activity = ShootActivity::new(0, 1, 3);
        let mut f = frame(0.0);
        f.turned_onto_target = false;
        let (busy, orders) = tick_with(&mut activity, f);
        assert!(busy);
        assert_eq!(orders, vec![ShootOrder::Turn { facing: 1.0 }]);
        assert_eq!(activity.state(), ShootState::Aiming);
        assert_eq!(activity.manager.bullets_left, 3);
    }

    #[test]
    fn shoot_turning_onto_the_target_costs_no_frame_of_its_own() {
        let mut activity = ShootActivity::new(0, 1, 1);
        // Уже повёрнуто: состояние идёт дальше и НИЧЕГО не приказывается — переход срока не пишет,
        // так что следующий тик свободен поднимать оружие.
        let (busy, orders) = tick_with(&mut activity, frame(0.0));
        assert!(busy);
        assert!(orders.is_empty());
        assert_eq!(activity.state(), ShootState::Ready);
    }

    #[test]
    fn shoot_the_deadline_gates_every_state() {
        let mut activity = ShootActivity::new(0, 1, 1);
        tick_with(&mut activity, frame(0.0));
        // Поднять оружие и дать сцене сообщить односекундный клип.
        let (_, orders) = tick_with(&mut activity, frame(0.0));
        assert_eq!(
            orders,
            vec![ShootOrder::Play {
                code: ANIM_READY,
                sets_deadline: true
            }]
        );
        activity.set_deadline(1.0);
        assert_eq!(activity.state(), ShootState::Firing);

        // Каждый кадр до срока не делает ничего...
        let (busy, orders) = tick_with(&mut activity, frame(0.5));
        assert!(busy);
        assert!(orders.is_empty());
        assert_eq!(activity.manager.bullets_left, 1);
        // ...включая кадр, когда часы РАВНЫ ему: тест — `deadline > clock`.
        let (_, orders) = tick_with(&mut activity, frame(1.0));
        assert_eq!(
            orders,
            vec![
                ShootOrder::FireOne,
                ShootOrder::Play {
                    code: ANIM_FIRE,
                    sets_deadline: true
                }
            ]
        );
    }

    #[test]
    fn shoot_a_burst_is_one_activity_and_one_pass_of_state_13_per_bullet() {
        let mut activity = ShootActivity::new(0, 1, 3);
        // 5 -> 12
        tick_with(&mut activity, frame(0.0));
        // 12: поднять
        tick_with(&mut activity, frame(0.0));
        activity.set_deadline(0.0);

        let mut fired = 0;
        let mut clock = 0.0;
        for _ in 0..3 {
            let (busy, orders) = tick_with(&mut activity, frame(clock));
            assert!(busy);
            assert!(orders.contains(&ShootOrder::FireOne));
            assert_eq!(activity.state(), ShootState::Firing, "state stays 13");
            fired += 1;
            clock += 1.0;
            activity.set_deadline(clock);
        }
        assert_eq!(fired, 3);
        assert_eq!(activity.manager.bullets_left, 0);

        // Четвёртый проход видит исчерпанную очередь: идти домой, срок не пишется.
        let (_, orders) = tick_with(&mut activity, frame(clock));
        assert_eq!(
            orders,
            vec![
                ShootOrder::Play {
                    code: ANIM_RETURN,
                    sets_deadline: false
                },
                ShootOrder::GoHome
            ]
        );
        assert_eq!(activity.state(), ShootState::Returning);
        assert_eq!(activity.flags() & FLAG_GAVE_UP, FLAG_GAVE_UP);
    }

    #[test]
    fn shoot_ends_by_settling_and_then_reports_finished() {
        let mut activity = ShootActivity::new(0, 1, 0);
        tick_with(&mut activity, frame(0.0)); // 5 -> 12
        tick_with(&mut activity, frame(0.0)); // 12: raise
        activity.set_deadline(0.0);
        tick_with(&mut activity, frame(0.0)); // 13: nothing loaded -> home
        let (busy, orders) = tick_with(&mut activity, frame(0.0)); // 1: already home
        assert_eq!(
            orders,
            vec![ShootOrder::Play {
                code: ANIM_SETTLE,
                sets_deadline: true
            }]
        );
        assert_eq!(activity.state(), ShootState::Done);
        // ...и ТОТ ЖЕ кадр уже сообщает «закончено». `sub_5BBE30` считает ответ ПОСЛЕ визитора
        // (`pump(...) || (shooter && state != 2)`), поэтому кадр, дошедший до состояния 2, — кадр,
        // на котором владелец удаляет активность;
        // клип «осесть» продолжает играть в рендерере без чего-либо, что им управляет, — потому его
        // конец и есть последнее, о чём машина вообще спрашивает.
        assert!(
            !busy,
            "reaching state 2 ends the activity in that same frame"
        );
    }

    #[test]
    fn shoot_a_body_not_yet_home_waits_in_state_1() {
        let mut activity = ShootActivity::new(0, 1, 0);
        tick_with(&mut activity, frame(0.0));
        tick_with(&mut activity, frame(0.0));
        activity.set_deadline(0.0);
        tick_with(&mut activity, frame(0.0));
        assert_eq!(activity.state(), ShootState::Returning);

        let mut f = frame(0.1);
        f.at_home = false;
        let (busy, orders) = tick_with(&mut activity, f);
        assert!(busy);
        assert!(orders.is_empty());
        assert_eq!(activity.state(), ShootState::Returning);
    }

    #[test]
    fn shoot_bullets_land_only_once_the_clock_passes_their_arrival() {
        let mut activity = ShootActivity::new(0, 1, 1);
        activity.push_bullet(PendingHit {
            arrive_at: 1.0,
            target: Some(1),
            point: [1.0, 2.0, 3.0],
            outcome: bullet(),
        });
        assert!(activity.has_fired());

        // До прилёта и ровно В него: ещё летит (`clock <= arrive_at`).
        activity.set_frame(frame(0.5));
        activity.tick();
        assert!(activity.take_arrivals().is_empty());
        activity.set_frame(frame(1.0));
        activity.tick();
        assert!(activity.take_arrivals().is_empty());
        // Первый кадр после: приземляется.
        activity.set_frame(frame(1.001));
        activity.tick();
        assert_eq!(activity.take_arrivals().len(), 1);
        assert!(activity.manager.in_flight.is_empty());
    }

    #[test]
    fn shoot_keeps_playing_while_a_bullet_is_in_the_air_after_the_machine_is_done() {
        let mut activity = ShootActivity::new(0, 1, 0);
        // Довести до `Done`.
        for _ in 0..4 {
            activity.set_frame(frame(0.0));
            activity.tick();
            activity.set_deadline(0.0);
        }
        assert_eq!(activity.state(), ShootState::Done);
        // Пуля в воздухе держит активность живой — `pump(...) || state != 2` из `sub_5BBE30`.
        activity.push_bullet(PendingHit {
            arrive_at: 10.0,
            target: Some(1),
            point: [1.0, 2.0, 3.0],
            outcome: bullet(),
        });
        activity.set_frame(frame(1.0));
        assert!(
            activity.tick(),
            "a bullet in flight holds the activity open"
        );
        // Когда приземлилась, ничего не осталось, и активность сообщает «закончено».
        activity.set_frame(frame(11.0));
        assert!(!activity.tick());
        assert_eq!(activity.take_arrivals().len(), 1);
    }

    #[test]
    fn shoot_an_interrupt_cuts_the_burst_at_the_next_pass() {
        let mut activity = ShootActivity::new(0, 1, 5);
        tick_with(&mut activity, frame(0.0));
        tick_with(&mut activity, frame(0.0));
        activity.set_deadline(0.0);
        // Одна пуля вылетает...
        let (_, orders) = tick_with(&mut activity, frame(0.0));
        assert!(orders.contains(&ShootOrder::FireOne));
        assert_eq!(activity.manager.bullets_left, 4);
        activity.set_deadline(0.0);
        // ...затем очередь обрывают: `sub_5BA040` обнуляет счётчик, а не даёт ему дотечь.
        activity.interrupt();
        let (_, orders) = tick_with(&mut activity, frame(0.0));
        assert!(!orders.contains(&ShootOrder::FireOne));
        assert_eq!(activity.manager.bullets_left, 0);
        assert_eq!(activity.state(), ShootState::Returning);
    }

    #[test]
    fn shoot_reports_its_own_class() {
        let activity = ShootActivity::new(0, 1, 1);
        assert_eq!(activity.kind(), Kind::Shoot);
        assert_eq!(activity.kind().class_name(), "ShootActivity");
    }

    #[test]
    fn shoot_the_two_masks_are_the_two_pushed_immediates() {
        // `0x5b7499 push 0x17087` и `0x5b72fc push 0x10085`.
        assert_eq!(MASK_SHOOT_ENTITY, 0x1_7087);
        assert_eq!(MASK_SHOOT_POINT, 0x1_0085);
        // Биты, из-за которых `sub_5AE2E0` строит стороны ЦЕЛИ из дескриптора, точечный выстрел не
        // ставит — второй независимый довод читать `sub_5B71F0` как не имеющий цели вовсе.
        assert_eq!(MASK_SHOOT_ENTITY & 0x2000, 0x2000, "sub_5B9460 -> mgr+80");
        assert_eq!(MASK_SHOOT_ENTITY & 0x4000, 0x4000, "sub_5BAE00 -> mgr+88");
        assert_eq!(MASK_SHOOT_POINT & 0x6000, 0, "a point shot builds neither");
        // ...маски отличаются ЧЕТЫРЬМЯ битами и никакими другими: эти два плюс `0x1000` (слово
        // флагов менеджера `59` вместо `25`) и `0x2` (`sub_5C0B00` — `UpdateVisMapDrv`, по имени
        // его конструктора). Остальное в двух вызовах идентично.
        assert_eq!(
            MASK_SHOOT_ENTITY ^ MASK_SHOOT_POINT,
            0x2 | 0x1000 | 0x2000 | 0x4000
        );
    }

    #[test]
    fn shoot_at_a_point_names_no_body_and_carries_the_point_mask() {
        let activity = ShootActivity::new_at_point(3, [1.0, 2.0, 3.0], 2);
        assert_eq!(activity.target, ShootTarget::Point([1.0, 2.0, 3.0]));
        assert_eq!(activity.target.body(), None, "nothing to damage");
        assert_eq!(activity.target.mask(), MASK_SHOOT_POINT);
        // Конструктор в обоих случаях `sub_5BBA80`: состояние 5, срок 0, очередь заряжена.
        assert_eq!(activity.state(), ShootState::Aiming);
        assert_eq!(activity.deadline(), 0.0);
        assert_eq!(activity.manager.bullets_left, 2);

        let at_body = ShootActivity::new(3, 7, 2);
        assert_eq!(at_body.target, ShootTarget::Body(7));
        assert_eq!(at_body.target.body(), Some(7));
        assert_eq!(at_body.target.mask(), MASK_SHOOT_ENTITY);
    }

    #[test]
    fn shoot_at_a_point_runs_the_same_machine_and_spends_the_same_burst() {
        // Суть `ShootTarget`: больше ничто в спуске не меняется. Три патрона, три прохода состояния
        // 13, затем домой и осесть — тот же сценарий, что
        // `shoot_a_burst_is_one_activity_and_one_pass_of_state_13_per_bullet` гонит на тело.
        let mut activity = ShootActivity::new_at_point(0, [5.0, 5.0, 5.0], 3);
        // ⚠️ `heading_to_target: None` — ВЕРНЫЙ кадр для этого пути, а не заглушка: дескриптор
        // называет стрелка, и `atan2` от «стрелок минус он сам» ответа не имеет.
        let mut f = frame(0.0);
        f.heading_to_target = None;
        f.turned_onto_target = false;
        let (_, orders) = tick_with(&mut activity, f);
        assert!(orders.is_empty(), "turning onto yourself orders no turn");
        assert_eq!(activity.state(), ShootState::Ready);

        tick_with(&mut activity, f);
        activity.set_deadline(0.0);
        for _ in 0..3 {
            let (_, orders) = tick_with(&mut activity, f);
            assert!(orders.contains(&ShootOrder::FireOne));
            activity.set_deadline(0.0);
        }
        assert_eq!(activity.manager.bullets_left, 0);

        // Запись без цели всё равно держит активность открытой и всё равно приземляется.
        activity.push_bullet(PendingHit {
            arrive_at: 0.5,
            target: None,
            point: [5.0, 5.0, 5.0],
            outcome: bullet(),
        });
        assert!(activity.has_fired());
        let mut late = frame(1.0);
        late.heading_to_target = None;
        activity.set_frame(late);
        activity.tick();
        let landed = activity.take_arrivals();
        assert_eq!(landed.len(), 1);
        assert_eq!(landed[0].target, None, "no entity to apply an outcome to");
    }

    #[test]
    fn shoot_the_return_tolerance_is_the_byte_at_0x5bc41a() {
        // `c70424 cdcc4c3e` -> 0x3E4CCCCD
        assert_eq!(RETURN_TOLERANCE.to_bits(), 0x3E4C_CCCD);
    }

    /// Счётчик записей (`[edi+0x38]` в `sub_5BA230`) переживает удаление прилетевших пуль и
    /// чистится при завершении очереди; прежний `in_flight.is_empty()` после прилёта первой пули
    /// снова называл вторую «первой».
    #[test]
    fn shoot_the_bullet_ordinal_survives_arrivals_and_clears_when_the_queue_ends() {
        let mut activity = ShootActivity::new(0, 1, 3);
        assert_eq!(activity.manager.bullets_fired, 0);

        // Три пули очереди: ординалы идут 1, 2, 3 — независимо от того, сколько записей успело
        // прилететь между выстрелами.
        assert_eq!(activity.manager.take_bullet_ordinal(), 1, "первая");
        activity.push_bullet(PendingHit {
            arrive_at: 0.5,
            target: Some(1),
            point: [1.0, 2.0, 3.0],
            outcome: bullet(),
        });
        // Пуля прилетает и ПОКИДАЕТ список — прежний «детектор первой пули» именно тут объявил бы
        // следующую пулю первой.
        activity.set_frame(frame(1.0));
        activity.tick();
        assert_eq!(activity.take_arrivals().len(), 1);
        assert!(activity.manager.in_flight.is_empty());

        assert_eq!(
            activity.manager.take_bullet_ordinal(),
            2,
            "вторая пуля очереди — не «первая»"
        );
        assert_eq!(activity.manager.take_bullet_ordinal(), 3, "и третья — нет");

        // Сброс при завершении очереди: последняя пуля долетает, машина уходит из 13.
        activity.set_frame(frame(2.0));
        activity.tick();
        let mut f = frame(3.0);
        f.turned_onto_target = true;
        for clock in [3.0f32, 4.0, 5.0, 6.0] {
            f.clock = clock;
            activity.set_frame(f);
            activity.tick();
            activity.set_deadline(clock);
        }
        assert_eq!(activity.state(), ShootState::Returning, "очередь иссякла");
        assert_eq!(
            activity.manager.bullets_fired, 0,
            "счётчик чистится вместе с очередью"
        );
    }
}
