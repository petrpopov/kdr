//! `Scripts/species/*.txt` — автомат анимации: какой клип `.SKEL` играет персонаж для стойки,
//! класса оружия и действия. Без таблицы ~2400 клипов ни с чем не связаны (гном с винтовкой,
//! идущий, играет `dwarf_rf_st_lazy_01`, не `dwarf_f_st_lazy_01`).
//!
//! # Три формы корпуса
//!
//! 37 файлов `Scripts/species/` двух оверлеев (`kdr_scripts`, `datavz`):
//!
//! * 34 двуногих (`dwarf.txt`, `human.txt`, `dancer1.txt`, ...) — автомат, [`Species::parse`];
//! * 2 файла техники (`vehicle.txt`, 55 строк; `small_rat.txt`, 1) — строка на технику/робота,
//!   колонки — действия (без класса оружия: у башни одна пушка); синтаксис ячеек со списком клипов
//!   тот же, [`VehicleAnim::from_table`] берёт [`crate::logic::table::Table`] как есть. К
//!   `tech.txt` присоединяется только `vehicle.txt` (загрузчик оригинала открывает один путь, ни
//!   одна строка `tech.txt` не называет `small_rat`;
//!   `crate::logic::people::VEHICLE_SPECIES_FILES`);
//! * 1 файл звуковой схемы (`sounds.txt`) — сетка персонаж × категория звука со ссылками на ЗВУК
//!   (`"2d: hacker/rs_01, hacker/rs_02 =600"`), не клипы; укладывается в
//!   [`crate::logic::table::Table`] (114 колонок): вызывающий читает `Table::parse`. Корпусный гейт
//!   (`tests/model_species.rs`) разбирает все 37, но существование `.SKEL` не проверяет.
//!
//! # Почему двуногой форме нужен свой читатель
//!
//! [`crate::logic::table::Table`] предполагает ОДНУ запись-заголовок, а `push_record` падает
//! (`TooManyFields`) на записи шире заголовка. Двуногий файл ломает оба допущения: ЧЕТЫРЕ
//! заголовка, по блоку стойки (`Simple Stand:` / `Guard Stand:` / `Sit:` / `Suit:`), каждый
//! переименовывает те же 8 колонок классов оружия; в четырёх файлах (`homeless.txt`,
//! `art_master.txt`, `big_rat.txt`, `mortimer.txt`) строки `Suit:` шире титульной, лишние поля
//! пусты (набивка шаблона): читатель терпит хвостовые пустые. Диалект тот же, что у
//! `logic/table.rs` (CRLF, CP1251, кавычка — синтаксис на первом символе поля, `""` внутри — одна
//! кавычка, пустая запись — разделитель секций); токенайзер `logic::table` приватный, правила
//! набивки расходятся: [`split_records`] дублирует диалект (`logic/table.rs` вне объёма). Ветка
//! кавычек на корпусе инертна (ни в одном из 34 файлов нет `"`), оставлена ради верности диалекту.
//!
//! # Раскладка двуногого файла (замер)
//!
//! ```text
//! record 0: "Animations for dwarf."                      <- description, field 0 only
//! record 1: "" "Simple Stand" "Guard Stand" "Sit" "Suit Stand" ...   <- decorative, ignored
//! record 2: "" "X" "X" "X" "X" ...                                  <- decorative, ignored
//! record 3: "Simple Stand:" "Freehands" "Pistol" ... "Cannon" ["Special:" <clip-or-"-">]
//! record 4: "Lazy"  <8 clip-list cells>  ["fear" <clip-or-"-">]
//! record 5..18: 14 more actions, same 8 columns
//! record 19: "Guard Stand:" ...                          <- same 8 classes, no extra columns
//! record 20..34: 15 actions
//! record 35: "Sit:" ...
//! record 51: "Suit:" ...
//! (trailing all-blank records: file padding, dropped as separators)
//! ```
//!
//! Все 34 файла: ровно 4 блока стойки в этом порядке по 15 действий (`tests/model_species.rs`):
//! верна ПОЗИЦИОННАЯ индексация, не по имени. 14-е действие — `AimShoot` в `Simple Stand:` и
//! `ShootAim` в остальных (один слот); в `destroyer.txt` блок `Sit:` называет колонку 6 `` ` ``
//! вместо `Special` (опечатка данных: поиск по имени потерял бы её); в `homeless.txt` блок `Suit:`
//! называет 7-ю строку `Shoot` вместо `Shoot Recoil` (столкновение с настоящей `Shoot`).
//! [`Species`] не сопоставляет строку/колонку по подписи; [`Action`], [`WeaponClass`], [`Stance`] —
//! перечисления с фиксированными позициями, порядок И ЕСТЬ схема (несовпадение подписей без
//! дизассемблера загрузчика не выявить; политика — воспроизводить странности).
//!
//! # Две дополнительные колонки
//!
//! Только `Simple Stand:` несёт ещё две колонки за 8 классами (поля 9 и 10), используют их две
//! записи из 16:
//!
//! * ЗАГОЛОВОК (`Simple Stand:`): поле 9 — метка `Special:` (31 из 34; пусто у
//!   `art_master.txt`/`big_rat.txt`/`mortimer.txt`), поле 10 — клип или `-`: «особый покой»
//!   (куренье, танец, ...) → [`Species::special_clip`];
//! * строка `Lazy`: поле 9 — `fear` (24 из 34), поле 10 — клип или `-`: реакция страха →
//!   [`Species::fear_clip`]; с `Lazy`/`Freehands` делит строку лишь раскладкой, к стойке `Lazy`
//!   страх не относится.
//!
//! Метки нестрогие (пусто допустимо), иное — громкая ошибка; на корпусе не бывало.

use mll_core::text::decode_cp1251;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;

use crate::logic::table::Table;

/// Четыре позы, по которым ключуется автомат, в порядке блоков каждого шипнутого файла; `Stance::ALL[i]` — блок с заголовком [`STANCE_LABELS`]`[i]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stance {
    SimpleStand,
    GuardStand,
    Sit,
    Suit,
}

impl Stance {
    pub const ALL: [Stance; 4] = [
        Stance::SimpleStand,
        Stance::GuardStand,
        Stance::Sit,
        Stance::Suit,
    ];
}

/// Мост к [`crate::logic::movepoints::Stance`] — ОТДЕЛЬНОМУ, более узкому перечислению (три варианта) для единственного бита, который читает формула [`crate::logic::movepoints::mp_per_hex`]: пригнуто ли тело. Не объединены: этот тип — ключ АНИМАЦИОННОГО автомата (блок выбора клипа на вариант, включая `Suit`, у которого в формуле присядки/бега `unit_inv.txt` пары нет), и `logic::movepoints` не должен зависеть от системы видов/клипов; да и не может — `model` уже зависит от `logic` (этот файл импортирует `crate::logic::table::Table`), обратная зависимость дала бы цикл; поэтому преобразования здесь.
///
/// Без потерь в обе стороны: `SimpleStand`<->`SimpleStand`, `GuardStand`<->`GuardStand`, `Sit`<->`Crouch`; `Suit` (акваланг) эквивалента в стоимости движения не имеет и считается как стоя — формула `mp_per_hex` читает только бит присядки. Обратное направление `Suit` не порождает.
impl From<Stance> for crate::logic::movepoints::Stance {
    fn from(stance: Stance) -> Self {
        match stance {
            Stance::SimpleStand => Self::SimpleStand,
            Stance::GuardStand => Self::GuardStand,
            Stance::Sit => Self::Crouch,
            Stance::Suit => Self::SimpleStand,
        }
    }
}

/// Обратное к [`From<Stance> for crate::logic::movepoints::Stance`] (почему типы раздельны — там).
impl From<crate::logic::movepoints::Stance> for Stance {
    fn from(stance: crate::logic::movepoints::Stance) -> Self {
        use crate::logic::movepoints::Stance as MovementStance;
        match stance {
            MovementStance::SimpleStand => Self::SimpleStand,
            MovementStance::GuardStand => Self::GuardStand,
            MovementStance::Crouch => Self::Sit,
        }
    }
}

#[cfg(test)]
mod stance_bridge_tests {
    use super::Stance;
    use crate::logic::movepoints::Stance as MovementStance;

    #[test]
    fn simple_and_guard_stand_round_trip_both_ways() {
        for stance in [Stance::SimpleStand, Stance::GuardStand] {
            let bridged: MovementStance = stance.into();
            let back: Stance = bridged.into();
            assert_eq!(back, stance);
        }
    }

    #[test]
    fn sit_maps_to_crouch_and_back() {
        let bridged: MovementStance = Stance::Sit.into();
        assert_eq!(bridged, MovementStance::Crouch);
        let back: Stance = bridged.into();
        assert_eq!(back, Stance::Sit);
    }

    #[test]
    fn suit_is_billed_as_standing_since_movepoints_has_no_scuba_concept() {
        let bridged: MovementStance = Stance::Suit.into();
        assert_eq!(bridged, MovementStance::SimpleStand);
    }
}

/// Буквальный текст заголовка блока для каждой [`Stance`] в порядке [`Stance::ALL`]; нужен только чтобы найти четыре блока при разборе.
const STANCE_LABELS: [&str; 4] = ["Simple Stand:", "Guard Stand:", "Sit:", "Suit:"];

/// 8 классов оружия — колонки блока стойки в шипнутом порядке; читаются позиционно (колонка `1 + index`), не по тексту заголовка (пример с обратной кавычкой в `destroyer.txt`, модуль). `Ord` следует [`WeaponClass::ALL`] (шипнутый порядок колонок), так что `BTreeMap` по классу обходит блок слева направо, а не по алфавиту. Serde — колонка `hold_type` едет в сейве внутри `PopulationPlacement::weapon_class` (проект §2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WeaponClass {
    Freehands,
    Pistol,
    Rifle,
    Autocannon,
    Rocket,
    Special,
    Grenade,
    Cannon,
}

impl WeaponClass {
    pub const ALL: [WeaponClass; 8] = [
        WeaponClass::Freehands,
        WeaponClass::Pistol,
        WeaponClass::Rifle,
        WeaponClass::Autocannon,
        WeaponClass::Rocket,
        WeaponClass::Special,
        WeaponClass::Grenade,
        WeaponClass::Cannon,
    ];

    /// Какую колонку блока стойки выбирает `hold_type` предмета (колонка есть у
    /// `weapons.txt`/`grenades.txt`/`equipment.txt`).
    ///
    /// Колонка — НОМЕР БИТА маски, не значение enum строки; три шага оригинала:
    ///
    /// 1. `sub_535B70` — строка в enum: `none=0 rifle=1 pistol=2 cannon=3 autocannon=4 rocket=5
    ///   special=6 grenade=7 freehands=8`;
    /// 2. `sub_547A50` — `switch` по enum, передаёт `sub_449850` однобитную МАСКУ;
    /// 3. `sub_449850` — `_BitScanForward(mask)`, номер бита в `this+85`.
    ///
    /// Номер бита индексирует [`WeaponClass::ALL`] (порядок колонок блоков `species/*.txt`);
    /// `cannon` — enum 3, но маска `0x80`, колонка 7 (последняя).
    ///
    /// | `hold_type` | enum (`0x535B70`) | mask (`0x547A50`) | bit = column |
    /// |-------------|-------------------|-------------------|--------------|
    /// | `freehands` | 8                 | `0x01`            | 0 `Freehands`|
    /// | `pistol`    | 2                 | `0x02`            | 1 `Pistol`   |
    /// | `rifle`     | 1                 | `0x04`            | 2 `Rifle`    |
    /// | `autocannon`| 4                 | `0x08`            | 3 `Autocannon`|
    /// | `rocket`    | 5                 | `0x10`            | 4 `Rocket`   |
    /// | `special`   | 6                 | `0x20`            | 5 `Special`  |
    /// | `grenade`   | 7                 | `0x40`            | 6 `Grenade`  |
    /// | `cannon`    | 3                 | `0x80`            | 7 `Cannon`   |
    ///
    /// `None` — класс НЕ меняется, не «Freehands»: у `switch` `sub_547A50` нет `case 0`, ячейка
    /// `none`/пустая (и неизвестное `sub_535B70` написание, оно даёт `0`) до `sub_449850` не
    /// доходит. Начало свежего тела решает вызывающий ([`crate::logic::hold::weapon_class_of`]:
    /// `Freehands`, `sub_548020` даёт пустым рукам `0x01`).
    #[must_use]
    pub fn from_hold_type(hold_type: &str) -> Option<WeaponClass> {
        // `switch` `sub_547A50` записан как передаваемая маска, а не индекс колонки: шаг «номер бита, не enum» виден в коде.
        let mask: u8 = match hold_type.trim().to_ascii_lowercase().as_str() {
            "freehands" => 0x01,
            "pistol" => 0x02,
            "rifle" => 0x04,
            "autocannon" => 0x08,
            "rocket" => 0x10,
            "special" => 0x20,
            "grenade" => 0x40,
            "cannon" => 0x80,
            // `none`, пусто (`items.rs` нормализует `-` в пустую строку) и любое неизвестное `sub_535B70` написание дают enum 0 — вызова `sub_449850` нет.
            _ => return None,
        };
        // `_BitScanForward` у `sub_449850`.
        WeaponClass::ALL
            .get(mask.trailing_zeros() as usize)
            .copied()
    }
}

/// 15 действий, которые перечисляет каждый блок стойки как строки, в шипнутом порядке; читаются позиционно (индекс строки в блоке), не по подписи (`AimShoot`/`ShootAim`, `Shoot`/`Shoot Recoil` у `homeless.txt`, модуль). `Reload` — шипнутая подпись `reload` в нижнем регистре, в отличие от соседей (данные, не нормализуется), тоже по позиции — регистр сопоставлять не приходится.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    Lazy,
    Stay,
    Hurt,
    Walk,
    Turn,
    Shoot,
    ShootRecoil,
    Death,
    Run,
    Fall,
    Use,
    Knockout,
    Reload,
    AimShoot,
    AimShootRecoil,
}

impl Action {
    pub const ALL: [Action; 15] = [
        Action::Lazy,
        Action::Stay,
        Action::Hurt,
        Action::Walk,
        Action::Turn,
        Action::Shoot,
        Action::ShootRecoil,
        Action::Death,
        Action::Run,
        Action::Fall,
        Action::Use,
        Action::Knockout,
        Action::Reload,
        Action::AimShoot,
        Action::AimShootRecoil,
    ];
}

const CLASS_COUNT: usize = WeaponClass::ALL.len();
const ACTION_COUNT: usize = Action::ALL.len();

/// Разобранный двуногий `species/*.txt`: матрица стойка × класс оружия × действие → клип плюс два клипа вида (модуль).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Species {
    name: String,
    /// Запись 0, поле 0 как есть (`"Animations for dwarf."`).
    description: String,
    /// Заголовок `Simple Stand:`, поле 10 — «особый покой» вида; пусто при `-` или без колонки (`art_master.txt`/`big_rat.txt`/`mortimer.txt`).
    special_clip: Vec<String>,
    /// Строка `Lazy`, поле 10 — клип реакции страха; пусто по тем же правилам.
    fear_clip: Vec<String>,
    /// Плоские ячейки `[Stance][WeaponClass][Action]`; индекс — [`cell_index`].
    cells: Vec<Vec<String>>,
}

/// Почему `species/*.txt` не разобрался.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeciesError {
    pub species: String,
    pub kind: SpeciesErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpeciesErrorKind {
    Empty,
    /// Кавычка поля не закрылась до конца файла.
    UnterminatedQuote,
    /// Найдено не ровно 4 заголовка блоков стойки.
    WrongStanceBlockCount {
        found: usize,
    },
    /// Блок стойки не в порядке `Simple Stand:` / `Guard Stand:` / `Sit:` / `Suit:`.
    StanceOutOfOrder {
        expected: &'static str,
        found: String,
    },
    /// У блока стойки не ровно 15 строк действий.
    WrongActionCount {
        stance: &'static str,
        found: usize,
    },
    /// Колонка меток `Special:`/`fear` несла не ожидаемую метку и не пусто.
    UnexpectedLabel {
        row: &'static str,
        found: String,
    },
}

impl fmt::Display for SpeciesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: ", self.species)?;
        match &self.kind {
            SpeciesErrorKind::Empty => write!(formatter, "no records"),
            SpeciesErrorKind::UnterminatedQuote => write!(formatter, "unterminated quoted field"),
            SpeciesErrorKind::WrongStanceBlockCount { found } => {
                write!(formatter, "expected 4 stance blocks, found {found}")
            }
            SpeciesErrorKind::StanceOutOfOrder { expected, found } => write!(
                formatter,
                "expected stance block {expected:?} next, found {found:?}"
            ),
            SpeciesErrorKind::WrongActionCount { stance, found } => write!(
                formatter,
                "stance block {stance:?} has {found} action rows, expected {ACTION_COUNT}"
            ),
            SpeciesErrorKind::UnexpectedLabel { row, found } => {
                write!(formatter, "{row} marker column held {found:?}")
            }
        }
    }
}

impl Error for SpeciesError {}

fn cell_index(stance: Stance, class: WeaponClass, action: Action) -> usize {
    (stance as usize * CLASS_COUNT + class as usize) * ACTION_COUNT + action as usize
}

impl Species {
    /// Разбирает двуногий `species/*.txt`; `name` — идентичность вызывающего (имя файла, `"dwarf"`), только для сообщений об ошибках.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Self, SpeciesError> {
        let text = decode_cp1251(bytes);
        let records = split_records(name, &text)?;
        let Some(first) = records.first() else {
            return Err(SpeciesError {
                species: name.to_owned(),
                kind: SpeciesErrorKind::Empty,
            });
        };
        let description = first.first().cloned().unwrap_or_default();

        let block_starts: Vec<usize> = records
            .iter()
            .enumerate()
            .filter(|(_, fields)| {
                fields
                    .first()
                    .is_some_and(|field| STANCE_LABELS.contains(&field.as_str()))
            })
            .map(|(index, _)| index)
            .collect();
        if block_starts.len() != 4 {
            return Err(SpeciesError {
                species: name.to_owned(),
                kind: SpeciesErrorKind::WrongStanceBlockCount {
                    found: block_starts.len(),
                },
            });
        }
        for (block_index, &start) in block_starts.iter().enumerate() {
            let found = records[start][0].as_str();
            if found != STANCE_LABELS[block_index] {
                return Err(SpeciesError {
                    species: name.to_owned(),
                    kind: SpeciesErrorKind::StanceOutOfOrder {
                        expected: STANCE_LABELS[block_index],
                        found: found.to_owned(),
                    },
                });
            }
        }

        let mut cells = vec![Vec::new(); Stance::ALL.len() * CLASS_COUNT * ACTION_COUNT];
        let mut special_clip = Vec::new();
        let mut fear_clip = Vec::new();

        for (block_index, &start) in block_starts.iter().enumerate() {
            let stance = Stance::ALL[block_index];
            let header = &records[start];
            let end = block_starts
                .get(block_index + 1)
                .copied()
                .unwrap_or(records.len());
            let rows: Vec<&Vec<String>> = records[start + 1..end]
                .iter()
                .filter(|fields| !fields.iter().all(|field| field.trim().is_empty()))
                .collect();
            if rows.len() != ACTION_COUNT {
                return Err(SpeciesError {
                    species: name.to_owned(),
                    kind: SpeciesErrorKind::WrongActionCount {
                        stance: STANCE_LABELS[block_index],
                        found: rows.len(),
                    },
                });
            }

            for (action_index, row) in rows.iter().enumerate() {
                for (class_index, &class) in WeaponClass::ALL.iter().enumerate() {
                    let raw = row.get(1 + class_index).map_or("", String::as_str);
                    cells[cell_index(stance, class, Action::ALL[action_index])] = parse_cell(raw);
                }
            }

            if block_index == 0 {
                let header_label = header.get(9).map_or("", |field| field.trim());
                if !header_label.is_empty() && header_label != "Special:" {
                    return Err(SpeciesError {
                        species: name.to_owned(),
                        kind: SpeciesErrorKind::UnexpectedLabel {
                            row: "Simple Stand: header",
                            found: header_label.to_owned(),
                        },
                    });
                }
                special_clip = parse_cell(header.get(10).map_or("", String::as_str));

                let lazy_row = rows[0];
                let lazy_label = lazy_row.get(9).map_or("", |field| field.trim());
                if !lazy_label.is_empty() && lazy_label != "fear" {
                    return Err(SpeciesError {
                        species: name.to_owned(),
                        kind: SpeciesErrorKind::UnexpectedLabel {
                            row: "Lazy",
                            found: lazy_label.to_owned(),
                        },
                    });
                }
                fear_clip = parse_cell(lazy_row.get(10).map_or("", String::as_str));
            }
        }

        Ok(Species {
            name: name.to_owned(),
            description,
            special_clip,
            fear_clip,
            cells,
        })
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn description(&self) -> &str {
        &self.description
    }

    #[must_use]
    pub fn special_clip(&self) -> &[String] {
        &self.special_clip
    }

    #[must_use]
    pub fn fear_clip(&self) -> &[String] {
        &self.fear_clip
    }

    /// Список клипов, из которого движок выбирает для стойки/класса/действия, в порядке файла; пусто, если ячейка `-`.
    #[must_use]
    pub fn clips(&self, stance: Stance, class: WeaponClass, action: Action) -> &[String] {
        &self.cells[cell_index(stance, class, action)]
    }

    /// Все клипы, на которые ссылается файл (матрица и две доп. колонки) — для сверки с шипнутым корпусом `.SKEL`; дубли не убираются.
    pub fn clip_references(&self) -> impl Iterator<Item = &str> {
        self.cells
            .iter()
            .chain(std::iter::once(&self.special_clip))
            .chain(std::iter::once(&self.fear_clip))
            .flat_map(|clips| clips.iter().map(String::as_str))
    }
}

/// Строка `vehicle.txt`/`small_rat.txt`: набор анимаций техники или робота. Измерения класса оружия нет (у техники одна пушка, не восемь), поэтому плоско действие → список клипов, в отличие от [`Species`]. Имена колонок — точный шипнутый текст с регистром, ищутся по имени через [`Table`], а не по позиции: у этой таблицы ровно один заголовок на файл, и `Table` ей подходит без правок.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VehicleAnim {
    pub name: String,
    pub skin: String,
    pub lazy: Vec<String>,
    pub stay: Vec<String>,
    pub hurt: Vec<String>,
    pub walk: Vec<String>,
    pub turn: Vec<String>,
    pub shoot: Vec<String>,
    pub shoot_recoil: Vec<String>,
    /// Текст смещения вида `"x;y;z;"`, здесь не разбирается — вне объёма модуля (проводка клипов).
    pub barrel_one: String,
    pub bone_one: String,
    pub barrel_two: String,
    pub bone_two: String,
    pub shot_sound: String,
    pub move_sound: String,
    pub damage_sound: String,
    pub explode_sound: String,
    pub engine_sound: String,
}

impl VehicleAnim {
    /// Строит все строки уже разобранного `vehicle.txt`/`small_rat.txt` (`Table::parse` читает оба напрямую, модуль).
    #[must_use]
    pub fn from_table(table: &Table) -> Vec<VehicleAnim> {
        table
            .rows()
            .map(|row| VehicleAnim {
                name: row.get("vehicle name").unwrap_or_default().to_owned(),
                skin: row.get("Skin").unwrap_or_default().to_owned(),
                lazy: parse_cell(row.get("Lazy").unwrap_or_default()),
                stay: parse_cell(row.get("Stay").unwrap_or_default()),
                hurt: parse_cell(row.get("Hurt").unwrap_or_default()),
                walk: parse_cell(row.get("Walk").unwrap_or_default()),
                turn: parse_cell(row.get("Turn").unwrap_or_default()),
                shoot: parse_cell(row.get("Shoot").unwrap_or_default()),
                shoot_recoil: parse_cell(row.get("Shoot Recoil").unwrap_or_default()),
                barrel_one: row.get("Barrel one").unwrap_or_default().to_owned(),
                bone_one: row.get("Bone one").unwrap_or_default().to_owned(),
                barrel_two: row.get("Barrel two").unwrap_or_default().to_owned(),
                bone_two: row.get("Bone two").unwrap_or_default().to_owned(),
                shot_sound: row.get("shot_sound").unwrap_or_default().to_owned(),
                move_sound: row.get("move_sound").unwrap_or_default().to_owned(),
                damage_sound: row.get("damage_sound").unwrap_or_default().to_owned(),
                explode_sound: row.get("explode_sound").unwrap_or_default().to_owned(),
                engine_sound: row.get("engine_sound").unwrap_or_default().to_owned(),
            })
            .collect()
    }

    /// Все клипы строки по 7 колонкам действий (дубли остаются, контракт как у [`Species::clip_references`]).
    pub fn clip_references(&self) -> impl Iterator<Item = &str> {
        [
            &self.lazy,
            &self.stay,
            &self.hurt,
            &self.walk,
            &self.turn,
            &self.shoot,
            &self.shoot_recoil,
        ]
        .into_iter()
        .flat_map(|clips| clips.iter().map(String::as_str))
    }
}

/// Набор разделителей, которым инициализированы ОБА токенайзера клип-ячеек оригинала, байт в байт: запятая, ПРОБЕЛ, ТОЧКА, точка с запятой и табуляция (`sub_446FC0` @ `0x446FC0` для двуногой матрицы, `sub_447200` @ `0x447200` для строк техники — оба строят одну строку `", .;\t"` в своём лениво инициализируемом `_STL::basic_string`-глобале, `unk_70C44C` и `unk_70C474`, и обходят ячейку `find_first_of`/`find_first_not_of`). Доказано дизассемблером: порт резал только по `,` и слил `drinker_lazy_03.drinker_lazy_04` из `bardrinker.txt` в одно неразрешимое имя ([`parse_cell`]).
const CLIP_CELL_DELIMITERS: [char; 5] = [',', ' ', '.', ';', '\t'];

/// Режет клип-ячейку на имена как два токенайзера оригинала (`sub_446FC0` / `sub_447200`, тела
/// идентичны с точностью до глобала префикса пути):
///
/// * по любому из [`CLIP_CELL_DELIMITERS`], серии схлопываются (`find_first_not_of`);
/// * пустой кусок и кусок с ПЕРВЫМ байтом `-` (`0x2D`) отбрасываются (`token[0] != 45`: `-` и
///   `-что-угодно`);
/// * остальное — имя клипа.
///
/// Остановка после 9 УСПЕШНО ЗАГРУЖЕННЫХ клипов (`while (… && v4 < 9)`, `v4` растёт при ненулевом
/// хендле) здесь жить не может (функция не грузит): `crate::level::scene::resolve_clip_pool`
/// (`MAX_CLIPS_PER_CELL`). Пробелы отдельно не обрезаются (пробел — разделитель); имя может быть
/// путём (`"dwarf/rl_st_lazy_01"` = `Animations/Anims/characters/dwarf/rl_st_lazy_01.SKEL`): `/` не
/// разделитель, разрешение при проверке `.SKEL` — за вызывающим (`tests/model_species.rs`). На
/// корпусе (37 файлов, 16 388 двуногих + 392 техники) иначе токенизируются ЧЕТЫРЕ ячейки: `Lazy` у
/// `bardrinker.txt` под `Freehands`/`Pistol` в `Simple Stand:` и `Guard Stand:` (`.` вместо `,`
/// склеивала `drinker_lazy_03` и `drinker_lazy_04`); токенов с `-` в начале и ячеек до 9 клипов нет
/// (макс. 8 двуногих, 6 техники): два правила инертны, оставлены ради верности. («Гниль данных»
/// отозвана: дефект порта.)
fn parse_cell(raw: &str) -> Vec<String> {
    raw.split(CLIP_CELL_DELIMITERS)
        .filter(|clip| !clip.is_empty() && !clip.starts_with('-'))
        .map(str::to_owned)
        .collect()
}

/// Токенизирует декодированный CP1251 текст в записи с CRLF из полей через табуляцию. Диалект `logic::table::split_records` (кавычка — синтаксис только на первом символе поля, `""` внутри — одна литеральная кавычка, голый LF тоже кончает запись) — продублирован, а не разделён (модуль). В отличие от неё максимальную ширину записи против заголовка не проверяет: у двуногой формы единого заголовка нет (запись `homeless.txt` шире титульной строки).
fn split_records(name: &str, text: &str) -> Result<Vec<Vec<String>>, SpeciesError> {
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut at_field_start = true;
    let mut characters = text.chars().peekable();

    while let Some(character) = characters.next() {
        if quoted {
            if character == '"' {
                if characters.peek() == Some(&'"') {
                    characters.next();
                    field.push('"');
                } else {
                    quoted = false;
                }
            } else {
                field.push(character);
            }
            continue;
        }
        match character {
            '"' if at_field_start => quoted = true,
            '\t' => {
                fields.push(std::mem::take(&mut field));
                at_field_start = true;
            }
            '\r' | '\n' => {
                if character == '\r' && characters.peek() == Some(&'\n') {
                    characters.next();
                }
                fields.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut fields));
                at_field_start = true;
            }
            _ => {
                field.push(character);
                at_field_start = false;
            }
        }
    }
    if quoted {
        return Err(SpeciesError {
            species: name.to_owned(),
            kind: SpeciesErrorKind::UnterminatedQuote,
        });
    }
    if !field.is_empty() || !fields.is_empty() {
        fields.push(field);
        records.push(fields);
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Строит полностью заполненный валидный двуногий файл: 4 блока стойки, 8 классов, 15 действий, по предсказуемому клипу на ячейку (`"{stance}_{class}_{action}"`), плюс special/fear на `Simple Stand:`; `edit` правит сырую сетку записей до сериализации — тест портит ровно одну ячейку/метку.
    fn sample(edit: impl FnOnce(&mut Vec<Vec<String>>)) -> Vec<u8> {
        const CLASS_NAMES: [&str; CLASS_COUNT] = [
            "Freehands",
            "Pistol",
            "Rifle",
            "Autocannon",
            "Rocket",
            "Special",
            "Grenade",
            "Cannon",
        ];
        // 14-е действие в первом блоке названо иначе, чем в трёх остальных — шипнутая странность (модуль), воспроизведена, чтобы тесты по умолчанию её задевали.
        let action_names = |block_index: usize| -> [&'static str; ACTION_COUNT] {
            [
                "Lazy",
                "Stay",
                "Hurt",
                "Walk",
                "Turn",
                "Shoot",
                "Shoot Recoil",
                "Death",
                "Run",
                "Fall",
                "Use",
                "Knockout",
                "reload",
                if block_index == 0 {
                    "AimShoot"
                } else {
                    "ShootAim"
                },
                "AimShoot Recoil",
            ]
        };

        let stance_keys = ["simple", "guard", "sit", "suit"];
        let mut grid: Vec<Vec<String>> = Vec::new();
        grid.push(vec!["Animations for sample.".to_owned()]);
        grid.push(vec![String::new()]);
        grid.push(vec![String::new()]);
        for (block_index, &label) in STANCE_LABELS.iter().enumerate() {
            let mut header = vec![label.to_owned()];
            header.extend(CLASS_NAMES.iter().map(|name| (*name).to_owned()));
            if block_index == 0 {
                header.push("Special:".to_owned());
                header.push("special_clip".to_owned());
            }
            grid.push(header);
            for (action_index, action_label) in action_names(block_index).iter().enumerate() {
                let mut row = vec![(*action_label).to_owned()];
                for class_key in [
                    "freehands",
                    "pistol",
                    "rifle",
                    "autocannon",
                    "rocket",
                    "special",
                    "grenade",
                    "cannon",
                ] {
                    row.push(expected_cell(
                        stance_keys[block_index],
                        class_key,
                        action_names(block_index)[action_index],
                    ));
                }
                if block_index == 0 && action_index == 0 {
                    row.push("fear".to_owned());
                    row.push("fear_clip".to_owned());
                }
                grid.push(row);
            }
        }
        edit(&mut grid);

        let mut text = String::new();
        for record in &grid {
            text.push_str(&record.join("\t"));
            text.push_str("\r\n");
        }
        text.into_bytes()
    }

    /// Имя клипа ячейки фикстуры. Пробелы в ПОДПИСИ действия (`"Shoot Recoil"`) схлопываются в `_`: пробел — настоящий разделитель токенайзера оригинала ([`CLIP_CELL_DELIMITERS`]), имя с ним было бы двумя клипами; ни одно шипнутое имя клипа пробела не содержит (все 37 файлов).
    fn expected_cell(stance_key: &str, class_key: &str, action_label: &str) -> String {
        format!(
            "{stance_key}_{class_key}_{}",
            action_label.to_ascii_lowercase().replace(' ', "_")
        )
    }

    #[test]
    fn reads_description_and_a_worked_cell_from_every_stance() {
        let species = Species::parse("sample", &sample(|_| {})).expect("parse");
        assert_eq!(species.description(), "Animations for sample.");
        assert_eq!(
            species.clips(Stance::SimpleStand, WeaponClass::Rifle, Action::Walk),
            [expected_cell("simple", "rifle", "Walk")]
        );
        assert_eq!(
            species.clips(Stance::Suit, WeaponClass::Cannon, Action::AimShootRecoil),
            [expected_cell("suit", "cannon", "AimShoot Recoil")]
        );
    }

    #[test]
    fn a_dash_cell_reads_as_no_clips() {
        let bytes = sample(|grid| {
            // Заголовок `Simple Stand:` — запись 3, строка `Lazy` — запись 4, колонка `Freehands` — поле 1.
            grid[4][1] = "-".to_owned();
        });
        let species = Species::parse("sample", &bytes).expect("parse");
        assert!(species
            .clips(Stance::SimpleStand, WeaponClass::Freehands, Action::Lazy)
            .is_empty());
    }

    #[test]
    fn a_multi_clip_cell_splits_on_comma_and_trims() {
        let bytes = sample(|grid| {
            grid[4][1] = "a, b ,c".to_owned();
        });
        let species = Species::parse("sample", &bytes).expect("parse");
        assert_eq!(
            species.clips(Stance::SimpleStand, WeaponClass::Freehands, Action::Lazy),
            ["a", "b", "c"]
        );
    }

    /// Оригинал режет клип-ячейку по ВСЕМУ `", .;\t"`, не только по запятой (`sub_446FC0`/`sub_447200`, [`CLIP_CELL_DELIMITERS`]). Важна `.`: `bardrinker.txt` пишет точку между двумя клипами, и разрезание по запятой делает из них одно имя, не разрешающееся никуда.
    #[test]
    fn a_cell_splits_on_every_delimiter_the_original_uses_not_just_the_comma() {
        assert_eq!(
            parse_cell(
                "drinker_lazy_01,drinker_lazy_02,drinker_lazy_03.drinker_lazy_04,drinker_lazy_05"
            ),
            [
                "drinker_lazy_01",
                "drinker_lazy_02",
                "drinker_lazy_03",
                "drinker_lazy_04",
                "drinker_lazy_05"
            ],
            "a shipped `.` between two names must cut, not merge them"
        );
        assert_eq!(parse_cell("a b"), ["a", "b"], "space is a delimiter");
        assert_eq!(parse_cell("a;b"), ["a", "b"], "semicolon is a delimiter");
        assert_eq!(parse_cell("a\tb"), ["a", "b"], "tab is a delimiter");
        assert_eq!(
            parse_cell("a, ,;.b"),
            ["a", "b"],
            "a run of delimiters collapses (`find_first_not_of`), it does not yield empty clips"
        );
        assert_eq!(
            parse_cell("dwarf/rl_st_lazy_01"),
            ["dwarf/rl_st_lazy_01"],
            "`/` is NOT a delimiter: a path-shaped clip name stays whole"
        );
    }

    /// `sub_446FC0`/`sub_447200` пропускают токен с ПЕРВЫМ байтом `-` (`token[0] != 45`), шире прежнего «токен ровно `-`». Шипнутые ячейки разницы не задевают (0 токенов с `-` в 37 файлах): страж верности, не починка.
    #[test]
    fn a_clip_token_starting_with_a_dash_is_skipped_whole() {
        assert!(parse_cell("-").is_empty());
        assert_eq!(parse_cell("a,-b,c"), ["a", "c"]);
        assert_eq!(parse_cell("-only").len(), 0);
    }

    #[test]
    fn special_and_fear_clips_read_from_their_own_rows() {
        let species = Species::parse("sample", &sample(|_| {})).expect("parse");
        assert_eq!(species.special_clip(), ["special_clip"]);
        assert_eq!(species.fear_clip(), ["fear_clip"]);
    }

    #[test]
    fn special_and_fear_columns_are_optional() {
        // У `art_master.txt`/`big_rat.txt`/`mortimer.txt` нет обеих колонок.
        let bytes = sample(|grid| {
            grid[3].truncate(9); // drop "Special:" + its value from the header
            grid[4].truncate(9); // drop "fear" + its value from the Lazy row
        });
        let species = Species::parse("sample", &bytes).expect("parse");
        assert!(species.special_clip().is_empty());
        assert!(species.fear_clip().is_empty());
    }

    #[test]
    fn a_weapon_class_header_typo_does_not_affect_positional_reading() {
        // В блоке `Sit:` `destroyer.txt` колонка 6 названа "`" вместо "Special" — воспроизведено.
        let bytes = sample(|grid| {
            let sit_header = 3 + 16 * 2; // 3 header rows + two 16-row blocks (Simple, Guard) before Sit:
            grid[sit_header][6] = "`".to_owned();
        });
        let species = Species::parse("sample", &bytes).expect("parse");
        assert_eq!(
            species.clips(Stance::Sit, WeaponClass::Special, Action::Shoot),
            [expected_cell("sit", "special", "Shoot")]
        );
    }

    #[test]
    fn a_duplicated_action_row_label_does_not_affect_positional_reading() {
        // В блоке `Suit:` `homeless.txt` 7-я строка названа "Shoot" вместо "Shoot Recoil", сталкиваясь с настоящей "Shoot" 6-й — воспроизведено.
        let bytes = sample(|grid| {
            let suit_header = 3 + 16 * 3; // three 16-row blocks (Simple, Guard, Sit) before Suit:
            let shoot_recoil_row = suit_header + 7; // header + 6 rows (Lazy..Shoot) lands on row 7
            grid[shoot_recoil_row][0] = "Shoot".to_owned();
        });
        let species = Species::parse("sample", &bytes).expect("parse");
        assert_eq!(
            species.clips(Stance::Suit, WeaponClass::Freehands, Action::ShootRecoil),
            [expected_cell("suit", "freehands", "Shoot Recoil")]
        );
    }

    #[test]
    fn an_unexpected_special_label_is_an_error() {
        let bytes = sample(|grid| {
            grid[3][9] = "Not Special:".to_owned();
        });
        let error = Species::parse("sample", &bytes).unwrap_err();
        assert_eq!(
            error.kind,
            SpeciesErrorKind::UnexpectedLabel {
                row: "Simple Stand: header",
                found: "Not Special:".to_owned(),
            }
        );
    }

    #[test]
    fn an_unexpected_fear_label_is_an_error() {
        let bytes = sample(|grid| {
            grid[4][9] = "not_fear".to_owned();
        });
        let error = Species::parse("sample", &bytes).unwrap_err();
        assert_eq!(
            error.kind,
            SpeciesErrorKind::UnexpectedLabel {
                row: "Lazy",
                found: "not_fear".to_owned(),
            }
        );
    }

    #[test]
    fn a_missing_stance_block_is_an_error() {
        let bytes = sample(|grid| {
            grid[35][0] = "Sat:".to_owned(); // corrupt the literal "Sit:" header text
        });
        let error = Species::parse("sample", &bytes).unwrap_err();
        assert_eq!(
            error.kind,
            SpeciesErrorKind::WrongStanceBlockCount { found: 3 }
        );
    }

    #[test]
    fn a_stance_block_out_of_order_is_an_error() {
        // Меняются только две подписи заголовков (не строки): `block_starts` по-прежнему находит ровно 4 блока по порядку файла, но первый читается как "Guard Stand:" вместо "Simple Stand:".
        let bytes = sample(|grid| {
            grid[3][0] = "Guard Stand:".to_owned();
            grid[19][0] = "Simple Stand:".to_owned();
        });
        let error = Species::parse("sample", &bytes).unwrap_err();
        assert_eq!(
            error.kind,
            SpeciesErrorKind::StanceOutOfOrder {
                expected: "Simple Stand:",
                found: "Guard Stand:".to_owned(),
            }
        );
    }

    #[test]
    fn a_short_stance_block_is_an_error() {
        let bytes = sample(|grid| {
            // Убрать последнюю строку действия `Simple Stand:` (запись 18): остаётся 14.
            grid.remove(18);
        });
        let error = Species::parse("sample", &bytes).unwrap_err();
        assert_eq!(
            error.kind,
            SpeciesErrorKind::WrongActionCount {
                stance: "Simple Stand:",
                found: 14,
            }
        );
    }

    #[test]
    fn clip_references_covers_the_matrix_and_the_two_extra_columns() {
        let species = Species::parse("sample", &sample(|_| {})).expect("parse");
        let references: Vec<&str> = species.clip_references().collect();
        // 4 стойки * 8 классов * 15 действий основных ячеек + special_clip + fear_clip, по одному клипу.
        assert_eq!(references.len(), 4 * CLASS_COUNT * ACTION_COUNT + 2);
        assert!(references.contains(&"special_clip"));
        assert!(references.contains(&"fear_clip"));
    }

    #[test]
    fn an_empty_file_is_an_error() {
        let error = Species::parse("empty", b"").unwrap_err();
        assert_eq!(error.kind, SpeciesErrorKind::Empty);
    }

    #[test]
    fn an_unterminated_quote_is_an_error() {
        let error = Species::parse("sample", b"a\r\n\"open").unwrap_err();
        assert_eq!(error.kind, SpeciesErrorKind::UnterminatedQuote);
    }

    #[test]
    fn a_doubled_quote_is_one_literal_quote() {
        // В шипнутых species-файлах кавычек нет (замер), но диалект общий с logic::table, поэтому проверяется здесь.
        let bytes = sample(|grid| {
            grid[4][1] = "\"a\"\"b\"".to_owned();
        });
        let species = Species::parse("sample", &bytes).expect("parse");
        assert_eq!(
            species.clips(Stance::SimpleStand, WeaponClass::Freehands, Action::Lazy),
            ["a\"b"]
        );
    }

    #[test]
    fn vehicle_rows_read_flat_action_columns_by_name() {
        let text = "vehicle name\tSkin\tLazy\tStay\tHurt\tWalk\tTurn\tShoot\tShoot Recoil\t\
                     Barrel one\tBone one\tBarrel two\tBone two\tshot_sound\tmove_sound\t\
                     damage_sound\texplode_sound\tengine_sound\r\n\
                     adverbot\tadverbot\tadverbot_lazy\tadverbot_stay\tadverbot_hurt_01,adverbot_hurt_02\t\
                     adverbot_walk\t-\tadverbot_shoot\t-\t\"0.1;0.1;0.1;\"\tBone02\t\"0.1;0.1;0.1;\"\t\
                     Bone02\t\t\t\t\t\r\n";
        let table = Table::parse("vehicle.txt", text.as_bytes()).expect("parse table");
        let vehicles = VehicleAnim::from_table(&table);
        assert_eq!(vehicles.len(), 1);
        let adverbot = &vehicles[0];
        assert_eq!(adverbot.name, "adverbot");
        assert_eq!(adverbot.lazy, ["adverbot_lazy"]);
        assert_eq!(adverbot.hurt, ["adverbot_hurt_01", "adverbot_hurt_02"]);
        assert!(adverbot.turn.is_empty());
        assert_eq!(adverbot.shoot, ["adverbot_shoot"]);
        assert!(adverbot.shoot_recoil.is_empty());
        assert_eq!(adverbot.barrel_one, "0.1;0.1;0.1;");
        assert_eq!(adverbot.bone_one, "Bone02");
        let references: Vec<&str> = adverbot.clip_references().collect();
        assert_eq!(
            references,
            [
                "adverbot_lazy",
                "adverbot_stay",
                "adverbot_hurt_01",
                "adverbot_hurt_02",
                "adverbot_walk",
                "adverbot_shoot"
            ]
        );
    }
}
