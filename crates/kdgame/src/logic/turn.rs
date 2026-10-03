//! Чей ход и что происходит в момент начала хода стороны: `sub_557150` (передача хода, «костыль»,
//! **только псевдокод Hex-Rays**, коды фракций подтверждены строками отладочного менеджера) и
//! `sub_530710` (обработчик начала хода). `sub_557150` не пройден дизассемблером по инструкциям:
//! чтение — максимально буквальное воспроизведение псевдокода, тот же уровень доказательности, что
//! у потока в [`super::path`]. **`sub_530710` пройден дизассемблером целиком** (заметка `0x530710`)
//! — его раздел ниже на уровне дизассемблера.
//!
//! # Три стороны в фиксированном порядке (`sub_557150`)
//!
//! Вход на уровень регистрирует РОВНО три стороны в 7-слотовый контейнер (`{ current: u32; slots:
//! [BasePlayer*; 7] }`): [`Side::Player`] (код фракции `4`), [`Side::Enemy`] (`2`),
//! [`Side::Civilian`] (`8`); [`REGISTERED_SIDES`] — этот список, [`TurnManager::new`] заполняет
//! слоты `0`/`1`/`2` и оставляет `3..7` пустыми. `current == 7` (вне диапазона) — часовой
//! контейнера «ход ещё не начинался»; [`TurnManager::current_side`] отвечает для него `None`, а не
//! восьмым вариантом [`Side`].
//! Покадровый «костыль» (пересказ псевдокода `sub_557150`):
//!
//! ```text
//! if current == 7: current = 0; fire {slot[0].side, phase 0}; return
//! for i != current: slot[i]->Update(NULL)          -- inactive sides still tick, once each
//! slot[current]->Update(&finished)
//! if finished:
//!     fire {slot[current].side, phase 1}            -- "this side's turn just ENDED"
//!     current = next non-empty slot, circularly, mod 7
//!     dispatch by the side that is now current: 2 -> game_new_enemy_turn
//!                                                4 -> game_new_turn
//!                                                8 -> game_new_neutral_turn
//!     fire {slot[current].side, phase 0}            -- "this side's turn just BEGAN"
//! ```
//!
//! [`TurnManager::advance_turn`] — единственный вход порта для ОБЕИХ веток: «каждая сторона тикает
//! каждый кадр и сообщает о завершении» у порта нет (ИИ нет), поэтому пара
//! `Update(NULL)`/`Update(&finished)` не зовётся; вызывающий (`level::scene::GameScene`, нажатие
//! «конец хода») просит передать ход, и функция играет подходящую ветку (самозапуск от часового или
//! передача следующему заполненному слоту). Рассылка скриптов `game_new_*_turn` не воспроизводится
//! — скриптовой VM у порта нет.
//! Так как заполнены только слоты `0..3`, «следующий непустой по модулю 7» проходит мимо `3..7`
//! обратно в `0`: Player (0) → Enemy (1) → Civilian (2) → Player (0, четыре пустых пропущены).
//! [`TurnManager::next_filled_slot`] идёт по массиву обобщённо (любое число пустых), как у
//! контейнера, а не зашивает «пропустить ровно четыре».
//!
//! # Вне боя (`sub_5C3800`)
//!
//! ВНЕ БОЯ при ТЕКУЩЕЙ стороне [`Side::Player`] ход при попытке передачи не передаётся вовсе —
//! ветка `sub_557150`. [`TurnManager::advance_turn`] берёт это параметром `mp_accounting_enabled:
//! bool` (`false` = вне боя = флаг `sub_5C3800` ВЗВЕДЁН; та же инвертированная конвенция, что у
//! [`super::movepoints::route_cost`]/[`super::movepoints::spend_mp`] и `global` в
//! [`super::path::PassField::accessible`]) и возвращает `None`, не сдвигая `current`.
//! **Что за флаг** (заметка `0x5C3800`, статус `partial`): `sub_5C3800` возвращает `*(dword_7112EC + 16) == 0`, а этот байт — флаг боевого режима: `1` ровно пока игрок ВИДИТ враждебное тело.
//! `sub_5C3D60`/`sub_5C3A80` (второй подписан на событие видимости) пересчитывают `sub_5C38F0()` и
//! при смене входят в бой (`sub_5C39D0`, заодно пополняет очки каждого тела) или выходят
//! (`sub_5C3AE0`). `crate::level::scene::GameScene` выводит его вживую из зрения порта
//! (`crate::logic::vision`; см. док поля `combat_mode`).
//! **Доказательность: только Hex-Rays.** Ни одна из четырёх функций не пройдена по инструкциям, а
//! «враждебно И видно» — вывод про `sub_576A80` по контексту, не восстановленная сигнатура.
//!
//! # Начало хода (`sub_530710`) — реализованы шаги 1, 2, 3 и 5 из шести
//!
//! Уровень дизассемблера (заметка `0x530710`, пройдено с точными адресами в
//! `recon/annotations/kdgame-turn26.jsonl`; индексы полей — подтверждённые байтовые смещения, а не
//! десятичные номера Hex-Rays). Обработчик обходит каждое тело стороны, чей ход начался, и по телу
//! по порядку:
//! 1. **восстановить очки хода** — `sub_51FCC0`: `stats[+12] = max(0, turn_start_mp)`,
//!    ПРИСВАИВАНИЕ: остаток прошлого хода НЕ переносится. Шаг — [`mp_restore`]; вызывающий
//!    (`level::scene::GameScene::begin_side_turn`) кладёт результат в живой баланс тела
//!    (`PopulationPlacement::current_mp`).
//! 2. **мораль** — `[0x530765..0x5307b3]` пока `pool[+0x24] < statblock[+8]`, добавить `(int)(fibre * 10.0f)` через `sub_514480` — писатель морали, уже известный
//!    (`Experience::apply_morale_delta`): сторож читает тот же `pool[+0x24]`, что пишет писатель, а
//!    `fibre` — `[identity+0x70]` (`sub_537F90`) из блока тождества `*(entity+0xC)` (`sub_5B23E0`).
//!    Прежняя догадка «не регенерация HP» подтверждена, и это не урон: периодический урон —
//!    СЛЕДУЮЩИЙ шаг. Порт — `GameScene::begin_side_turn`.
//! 3. **периодический урон** — `[0x5307B8..0x530835]`: ненулевой `person[+0xC4]`
//!    (`PopulationPlacement::periodic_damage`; в таблице типов урона `6` = огонь, заметка
//!    `0x52FB70`) инвертируется и применяется через `sub_5142C0` — тот же единственный писатель
//!    живого HP, что отражает [`super::health::Health`] (заметка `0x5142C0`), затем половина штрафа
//!    от ран пары пересчёта (`sub_526B50`, [`super::treatment::StatPenalties`]), и строится запись
//!    `{amount, type 6}` для рассылки ниже. При пустом пуле HP обработчик РАННЕ выходит через
//!    `sub_518BC0` (гибель, убийца `0`, заметка `0x518BC0`) — буквальный `ret 4`, пропуская все
//!    шаги ДЛЯ ЭТОГО ТЕЛА; обход идёт дальше. Порт: `begin_side_turn` применяет
//!    [`super::health::Health::apply_delta`] + `StatPenalties::apply` (с номиналом до зажима,
//!    `sub_526B50`) и зовёт `retire_dead_body(index, false, None)`. Пропорциональная половина
//!    пересчёта (`sub_526BE0`) НЕ переносима: она питает каналы точности `pool[+0x28]/[+0x34]`,
//!    которых у порта нет.
//! 4. обновить постоянные модификаторы — **не реализовано и не переносимо без выдумки данных**:
//!    писатели (`sub_518C80`/`sub_518CE0`) питают каналы точности `pool[+0x28]` (сообщение 0xF) и
//!    `pool[+0x34]` (0x16) с потолком `accuracy_per_turn` (`dword_703EF4`, ключ `unit_inv.txt`) —
//!    каналы, которых у порта нет, от снимков полей `person[+0xD0]/[+0xDC]/[+0xF4]`, чьи писатели
//!    НЕ РАЗРЕШЕНЫ (строка UNRESOLVED заметки `0x530710`).
//! 5. **поправка очков хода** — `[0x530881..0x530897]`: ненулевой `person[+0xE8]`
//!    (`PopulationPlacement::mp_correction`) инвертируется и применяется через `sub_518DF0` — то же
//!    `pool[+0x0C]`, что присвоил шаг 1, той же функцией, что [`super::movepoints::spend_mp`]
//!    использует для поклеточного списания (боевой сторож и зажим нуля включены). Безусловно затем
//!    `sub_51FED0` сдвигает пятиканальное кольцо истории хода, а `sub_5299B0` рассылает событие
//!    вида `aiu_entity_damaged` — оба НЕ портированы: единственные их потребители внутри
//!    обработчика — непереносимые каналы шага 4. Порт делает поправку в `begin_side_turn` через
//!    [`super::movepoints::spend_mp`]. `person[+0xE8]` НЕ пишет НИКТО (у порта и, насколько видно,
//!    у оригинала), поэтому механизм спит на 0; расхождение «выдаёт лишние очки хода» закрыто
//!    структурно, будущий писатель встанет без правки проводки.
//! 6. при сброшенном `sub_515EE0` (флаг `+0x118`): объект-опасность на клетке тела (`cell+44`)
//!    срабатывает через слот 2 vtable синглтона `sub_584B60` (`sub_584A50`, маска `15`), затем
//!    вторая проверка пустого пула. Проверка смерти воспроизведена (`begin_side_turn`);
//!    срабатывание опасности НЕТ — это МЁРТВЫЙ КОД игры: машинный скан всего `.text` (заметка
//!    `0x5B54F0`) не нашёл ПИСАТЕЛЯ `cell+44`, поле всегда NULL и ветка не сработает, а в сетке
//!    порта поля опасности нет. Заметки `0x584A50`/`0x584B60` описывают сам путь урона (величина =
//!    float `source->vtable[1]`, тип 6 огонь).
//! Второй проход, только для стороны ИГРОКА, обходит тела ДРУГИХ сторон по внутреннему предикату,
//! который разведка не разрешила (догадка: подконтрольные игроку дроны/техника) — **не реализован
//! намеренно**: угаданный предикат рисковал бы пополнить очки телам, которых оригинал на ходу
//! игрока не трогает, и тихо завысил бы воспроизведённое. Хвост `LABEL_19` обработчика (вызов
//! `sub_5142C0` с дельтой `*(*pool[+0x4C])`, смысл не разрешён) тоже не портирован.
//!
//! # `team` → [`Side`]: выведено из данных, а не восстановлено
//!
//! Три строки [`side_of_team`] (`"player"`, `"enemy"`, `"civilian"`) измерены ПРЯМО по колонке
//! `team` корпуса `Scripts/Spawn/*.txt` (четыре написания `enemy`/`civilian`/`player`/`none`, плюс
//! пусто у строк [`super::spawn::Section::Traders`]). Ни одна заметка разведки не связывает СТРОКУ
//! `team` с КОДОМ стороны; `"player"` привязан к [`Side::Player`] лишь через установленный факт
//! [`super::squad::PLAYER_TEAM`] (кодировка фракций `sub_549160`). Замер корпуса (725 строк, секции
//! `people`+`vehicles`): `enemy` 437, `civilian` 231, `none` 35 (ВСЕ в `Section::Vehicles`),
//! `player` 7, пусто 15 (ВСЕ [`super::spawn::Section::Traders`]). Для `"none"` и пусто
//! [`side_of_team`] отвечает `None`: присоединиться им не к чему, и ничто в разведке не говорит,
//! что `tech.txt`-тело без команды (турель, обесточенные ворота) надо сваливать в
//! [`Side::Civilian`] лишь потому, что оно «не явно враждебно». Найдётся настоящее соответствие —
//! менять только эту функцию.

use super::squad::PLAYER_TEAM;

/// Число слотов контейнера порядка ходов `sub_557150` (модульный док); [`TurnManager::new`]
/// заполняет только `0..3`.
pub const SIDE_SLOTS: usize = 7;

/// Зарегистрированная сторона и её код фракции (литералы `sub_557150`, подтверждены строками
/// отладочного менеджера ходов).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Player,
    Enemy,
    Civilian,
}

impl Side {
    /// Код фракции, под которым `sub_557150` регистрирует сторону.
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Side::Player => 4,
            Side::Enemy => 2,
            Side::Civilian => 8,
        }
    }

    /// Обратное к [`Self::code`]: `None` для кода, которого не называет `switch` оригинала (его
    /// `default:` не шлёт сообщения хода — [`super::turn_ring`]).
    /// Знаковый, как `side_code` у [`super::turn_ring::SidePlayer`].
    #[must_use]
    pub const fn from_code(code: i32) -> Option<Side> {
        match code {
            4 => Some(Side::Player),
            2 => Some(Side::Enemy),
            8 => Some(Side::Civilian),
            _ => None,
        }
    }
}

/// Порядок регистрации `sub_557150` при входе на уровень.
pub const REGISTERED_SIDES: [Side; 3] = [Side::Player, Side::Enemy, Side::Civilian];

/// Колонка `team` из `Scripts/Spawn/*.txt` → [`Side`]; что установлено и что нет — раздел «выведено
/// из данных» модульного дока.
#[must_use]
pub fn side_of_team(team: &str) -> Option<Side> {
    match team {
        PLAYER_TEAM => Some(Side::Player),
        "enemy" => Some(Side::Enemy),
        "civilian" => Some(Side::Civilian),
        _ => None,
    }
}

/// Контейнер `sub_557150` `{ current: u32; slots: [BasePlayer*; 7] }`; единственный
/// [`Self::advance_turn`] играет обе ветки «костыля» (модульный док).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnManager {
    slots: [Option<Side>; SIDE_SLOTS],
    /// `None` — часовой `current == 7` («ход не начинался»).
    /// `Some(n)` — всегда допустимый индекс `slots` с `Some`.
    current: Option<usize>,
}

impl Default for TurnManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TurnManager {
    /// Заполняет слоты `0..3` из [`REGISTERED_SIDES`], `3..7` оставляет пустыми и стартует с
    /// часового ([`Self::current_side`]).
    #[must_use]
    pub fn new() -> Self {
        let mut slots = [None; SIDE_SLOTS];
        for (slot, side) in slots.iter_mut().zip(REGISTERED_SIDES) {
            *slot = Some(side);
        }
        TurnManager {
            slots,
            current: None,
        }
    }

    /// Сторона, чей сейчас ход; `None` до первого [`Self::advance_turn`] (часовой `current == 7`).
    #[must_use]
    pub fn current_side(&self) -> Option<Side> {
        self.current.and_then(|slot| self.slots[slot])
    }

    /// Передаёт ход: от часового самозапуск в слот `0` ([`Side::Player`]); иначе передача
    /// следующему заполненному слоту по кругу, КРОМЕ случая `mp_accounting_enabled == false` при
    /// ТЕКУЩЕЙ [`Side::Player`] (особый случай `sub_5C3800`): ход не передаётся, `None`,
    /// [`Self::current_side`] не двигается. Иначе `Some(side)` — сторона, чей ход начался.
    pub fn advance_turn(&mut self, mp_accounting_enabled: bool) -> Option<Side> {
        match self.current {
            None => {
                self.current = Some(0);
            }
            Some(slot) => {
                if !mp_accounting_enabled && self.slots[slot] == Some(Side::Player) {
                    // Ветка `sub_557150`. Что ставит и снимает флаг — установлено (боевой режим,
                    // «игрок видит враждебное тело», пересчёт `sub_5C3D60`/`sub_5C3A80`); цепочка и
                    // уровень доказательности — раздел «Вне боя» модульного дока.
                    // Условие — флаг `sub_5C3800` (вне боя).
                    return None;
                }
                self.current = Some(self.next_filled_slot(slot));
            }
        }
        self.current_side()
    }

    /// Следующий заполненный слот после `from` по кругу mod [`SIDE_SLOTS`]; не зашит на «пропустить
    /// ровно четыре».
    fn next_filled_slot(&self, from: usize) -> usize {
        for step in 1..=SIDE_SLOTS {
            let candidate = (from + step) % SIDE_SLOTS;
            if self.slots[candidate].is_some() {
                return candidate;
            }
        }
        // Недостижимо на настоящем `TurnManager` (`REGISTERED_SIDES` всегда заполняет слот);
        // безопасный запасной путь вместо паники для гипотетического пустого.
        from
    }
}

/// Пересчёт очков хода по телам, которые вызывающий отобрал САМ — **маской обхода реестра**; отбора
/// по строке команды у модуля нет.
///
/// # Вызывающий ПРИСВАИВАЕТ значение, а не прибавляет (`sub_51FCC0`)
///
/// ```text
/// sub_51FCC0(stats, value):  v5 = 0; if (value > 0) v5 = value;
///                            *(this + 3) = v5;          // именно СТОРА, не сложение
///                            sub_50F660(..., 0xA, 0);   // событие «очки хода изменились»
/// ```
///
/// Остаток прошлого хода не переносится: тело, закончившее ход с `2` очками, начинает следующий
/// ровно с `turn_start_mp`. Зажим `max(0, …)` стоит и здесь, и на снятии снимка
/// ([`super::movepoints::turn_start_mp`]) — дёшево, и держит договор функции при любом вызывающем.
/// **Боевого сторожа у пополнения нет**, в отличие от списания ([`super::movepoints::spend_mp`] со
/// сторожем `sub_5C3800`): заметка `0x51FCC0` фиксирует отсутствие прямо.
/// `turn_start_mp == None` — у тела нет снимка движения ([`super::movepoints::character_movement`]:
/// техника, торговцы, неудачная загрузка `unit_inv.txt`); такое тело пропускается.
/// `[ДИЗ 0x5573E1..0x5573EF]` первый проход `sub_5573C0` берёт тройку `(0x700, сторона игрока,
/// 0x3B0000)` и зовёт `sub_527570(e)` каждой выданной записи; второго отбора в цикле нет — «кого
/// пополнять» решает МАСКА, а функции остаются клампинг `max(0, ...)` из `sub_51FCC0` и пропуск
/// тела без снимка. Отбор и клампинг разведены намеренно: вызывающие отбирают по-разному
/// ([`level::scene::GameScene::begin_side_turn`] маской стороны,
/// `GameScene::restore_mp_on_combat_flip` маской), а присваивать обязаны одинаково.
/// ⛔ Второго имени у функции нет: рядом стояла `combat_flip_mp_restore` с той же сигнатурой и телом
/// `mp_restore(bodies)` — две публичные двери, различимые только по имени. Разбор `sub_5C39D0`
/// (пополнение на смене боевого режима) переехал в док её единственного вызывающего
/// `GameScene::restore_mp_on_combat_flip`, где лежит и отбор.
#[must_use]
pub fn mp_restore<I>(bodies: I) -> Vec<(usize, i32)>
where
    I: IntoIterator<Item = (usize, Option<i32>)>,
{
    bodies
        .into_iter()
        .filter_map(|(index, turn_start_mp)| turn_start_mp.map(|mp| (index, mp.max(0))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Side / side_of_team

    /// ≙ `sub_557150`.
    #[test]
    fn side_codes_match_the_originals_own_literals() {
        assert_eq!(Side::Player.code(), 4);
        assert_eq!(Side::Enemy.code(), 2);
        assert_eq!(Side::Civilian.code(), 8);
    }

    #[test]
    fn side_of_team_maps_the_three_shipped_aligned_strings() {
        assert_eq!(side_of_team("player"), Some(Side::Player));
        assert_eq!(side_of_team("enemy"), Some(Side::Enemy));
        assert_eq!(side_of_team("civilian"), Some(Side::Civilian));
    }

    #[test]
    fn side_of_team_none_and_empty_and_traders_do_not_map_to_a_registered_side() {
        // `"none"` (35 строк `Section::Vehicles`) и `""` (15 строк `Section::Traders`) — настоящие
        // значения `team` без зарегистрированной стороны (замеры в модульном доке).
        assert_eq!(side_of_team("none"), None);
        assert_eq!(side_of_team(""), None);
        assert_eq!(
            side_of_team("specops"),
            None,
            "not a shipped team spelling at all"
        );
    }

    // TurnManager — порядок, часовой, обход пустых слотов по кругу

    #[test]
    fn a_fresh_manager_reports_no_turn_has_begun_yet() {
        assert_eq!(TurnManager::new().current_side(), None);
    }

    #[test]
    fn the_turn_order_is_player_then_enemy_then_civilian_then_player_again() {
        let mut turn = TurnManager::new();
        assert_eq!(turn.advance_turn(true), Some(Side::Player));
        assert_eq!(turn.advance_turn(true), Some(Side::Enemy));
        assert_eq!(turn.advance_turn(true), Some(Side::Civilian));
        assert_eq!(
            turn.advance_turn(true),
            Some(Side::Player),
            "the cycle must wrap back to Player, skipping the four unused slots"
        );
    }

    #[test]
    fn advancing_does_not_change_current_side_until_the_call_returns() {
        let mut turn = TurnManager::new();
        turn.advance_turn(true); // Player
        turn.advance_turn(true); // Enemy
        assert_eq!(turn.current_side(), Some(Side::Enemy));
    }

    #[test]
    fn mp_accounting_disabled_freezes_only_the_players_own_turn() {
        let mut turn = TurnManager::new();
        turn.advance_turn(true); // Player
        assert_eq!(
            turn.advance_turn(false),
            None,
            "sub_5C3800 set (out of combat) must stop the PLAYER's own turn from passing"
        );
        assert_eq!(
            turn.current_side(),
            Some(Side::Player),
            "the turn must not have actually moved"
        );
    }

    #[test]
    fn mp_accounting_disabled_does_not_freeze_non_player_sides() {
        let mut turn = TurnManager::new();
        turn.advance_turn(true); // Player
        turn.advance_turn(true); // Enemy
        assert_eq!(
            turn.advance_turn(false),
            Some(Side::Civilian),
            "the sub_5C3800 special case only names the PLAYER side, module doc"
        );
    }

    // `mp_restore` на смене боевого режима — `sub_5C39D0`, вызывающий `GameScene::restore_mp_on_combat_flip`

    #[test]
    fn a_combat_flip_refills_every_side_not_just_the_one_whose_turn_it_is() {
        // `sub_5205F0(..., 1792, 255, ...)`: сторона `255` — «любая», поэтому враг и гражданский
        // пополняются тем же проходом, что и игрок, в отличие от хода одной стороны (`sub_5573C0`,
        // маска — код стороны).
        let bodies = vec![
            (0usize, Some(59)),
            (1, Some(40)),
            (2, Some(31)),
            (3, Some(12)),
        ];
        assert_eq!(mp_restore(bodies), vec![(0, 59), (1, 40), (2, 31), (3, 12)]);
    }

    #[test]
    fn a_body_with_no_movement_snapshot_gets_no_balance_out_of_a_combat_flip() {
        // У техники и торговца снимка нет: `sub_51FCC0` достижима только через
        // `sub_516680(person)`, а телу без пула характеристик присваивать нечего.
        let bodies = vec![(0usize, None), (1, Some(59)), (2, None)];
        assert_eq!(mp_restore(bodies), vec![(1, 59)]);
    }

    #[test]
    fn the_combat_flip_refill_is_an_assignment_clamped_at_zero_not_an_addition() {
        // `sub_51FCC0` кладёт `max(0, sub_5165F0(person))` напрямую — тот же зажим, что и на снятии
        // снимка, по той же причине.
        let bodies = vec![(0usize, Some(-30))];
        assert_eq!(mp_restore(bodies), vec![(0, 0)]);
    }
}
