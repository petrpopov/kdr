//! `Scripts/pol/unit_inv.txt` — таблица констант движения/хода/точности/гранат, которую
//! `sub_531020` читает зашитой цепочкой `if (name == "...") ... else if (...)`. **Не** одна из 18
//! таблиц `Scripts/Logic/*.txt` ([`crate::data::tables::LOGIC_TABLES`]): другой каталог (`Scripts/pol/`),
//! другая форма (три колонки БЕЗ заголовка: `name<TAB>value<TAB>comment`) и свой загрузчик —
//! поэтому свой читатель, а не [`crate::data::table::Table`].
//!
//! # Охват: все 58 ключей читателя
//!
//! `{ДИЗ 0x531020..0x53239F}`: цепочка читателя знает 58 ключей. В поставляемом файле 39 непустых
//! строк (`tests/logic_movepoints.rs`) четырёх подсистем: движение (первые 11 ключей), точность
//! стрельбы (`accuracy_*`, 15), метание гранат (`grenade_*` и `explosion_damage_base`, 8) и пределы
//! прокачки (5 ключей `*_max`, читает `sub_5899B0`), плюс флаги `blood` (гейт декали смерти
//! `hit_blood_spot` у `sub_546CC0`) и `all_visible_when_moves_unlimited`. Ещё 17 ключей
//! (`*_hit_prb`, `*_mps_factor`, `react_prb_factor`, `money`, …) в поставках не встречаются и живут
//! на значениях образа — [`UnitInvExtra`]. [`UnitInv`] типизирует все 58.
//!
//! # `accuracy_*`/`grenade_*`/`explosion_damage_base`: сырые, доказано дизассемблированием
//!
//! В отличие от `turn_angle_for_1mp`, ни у одного из 21 ключа боевой математики поверх 11 ключей
//! движения в загрузчике (`sub_531020`, `0x531020`–`0x53239F`) нет преобразования. `python3
//! tools/pe_disasm.py $KDR_RECON_DIR/kdgame/bin/kdgame.exe 0x531020 0x532400` дизассемблирует
//! ВСЮ функцию, и поиск `mulss|divss|addss|subss|cvtsi2ss|cvttss2si` даёт ОДНО попадание —
//! умножение `turn_angle_for_1mp` на `0x5313bd`. Остальные float-записи (19 ключей `f32`) — голый
//! `call sub_41B580` (`stringstream >> float`) и `fstp`/`movss` в `dword_...`; `grenade_max_bounce`
//! (единственный `i32` из 21) — `sub_4060B0` (`stringstream >> int`) и `mov`, как
//! `mps_for_pose_change`/`movepoints_for_use`. Это решает тип четырёх ключей, ВЫГЛЯДЯЩИХ целыми
//! (`accuracy_fall_factor` = `1`, `grenade_throw_factor1` = `7`, `grenade_throw_factor3`/`4` =
//! `10`, `grenade_accuracy_factor` = `90`, `explosion_damage_base` = `70`): оригинал гонит их через
//! FLOAT-парсер и хранит `f32`, и порт тоже.
//!
//! # Неизвестный ключ: диагностика, не молчание и не ошибка
//!
//! Загрузчик оригинала — цепочка `if (name == "dexterity_max") ... else if (...)`: подошедшая ни к
//! одной ветке строка нигде не пишется, без лога. Этот читатель не роняет загрузку для строки,
//! которой оригинал не знает (опечатка в оверлее данных), но не выбрасывает её молча: нераспознанное имя попадает в [`UnitInvLoad::unrecognized`] по
//! конвенции крейта «диагностировать, а не терять» ([`crate::logic::inventory::Instantiated::unresolved`],
//! [`crate::logic::spawn_runtime::SpawnProblem`]). Нужная строка, ОТСУТСТВУЮЩАЯ в файле, — жёсткий отказ:
//! глобалы, которые пишет загрузчик оригинала, лежат в `.data` с начальными значениями (умолчание
//! = байты образа). Порт восстановил их не для всех ключей: где умолчание снято с образа (потолки
//! прокачки, `damage_fall_off_factor`, а также ключи, которых нет у «Власти Закона» — семь
//! `grenade_*`, `movepoints_for_use`, `explosion_damage_base`, `blood`, см.
//! [`GRENADE_MAX_BOUNCE_DEFAULT`]), берётся оно; для остальных [`UnitInvError::MissingKey`], а не
//! выдуманный `0.0`/`None`.
//!
//! # `turn_angle_for_1mp` хранится в единице файла; деление пополам — дело `movepoints`
//!
//! Сырое значение (`90.0`) хранится как есть в [`UnitInv::turn_angle_for_1mp`]; превращение в порог
//! в РАДИАНАХ на очко хода ([`UnitInv::turn_threshold_radians`]) — дело этой структуры
//! (дизассемблированная константа `π/360` — свойство колонки ЭТОГО файла, а не формулы стоимости
//! поворота); доказательство и тесты — в доке [`crate::logic::movepoints::turn_cost`].

use mll_core::text::decode_cp1251;
use std::error::Error;
use std::fmt;
use std::path::PathBuf;

use crate::data::Assets;

/// Логический путь читаемого файла: `Scripts/pol/`, НЕ `Scripts/Logic/` (модульный док).
pub const UNIT_INV_LOGICAL_PATH: &str = "Scripts/pol/unit_inv.txt";

/// Встроенное значение [`UnitInv::damage_fall_off_factor`]: поставляемый файл строки не несёт и не
/// переопределяет.
/// ДОКАЗАНО ДАННЫМИ из образа: VA `0x703F0C` = `00 00 20 41` = `10.0f`. (Сосед `0x703F3C`,
/// `grenade_distance_factor`, в образе `00 00 00 40` = `2.0f` и ПЕРЕОПРЕДЕЛЯЕТСЯ файлом (`3.3`) —
/// умолчание не повод перестать читать файл.)
pub const DAMAGE_FALL_OFF_FACTOR_DEFAULT: f32 = 10.0;

/// Встроенное значение [`UnitInv::movepoints_for_shipment`]: строки `movepoints_for_shipment` в
/// файле нет, а глобал `dword_703F4C` оригинала лежит в ИНИЦИАЛИЗИРОВАННОЙ `.data`, не в BSS:
/// `{ДАН}` байты образа по VA `0x703F4C` = `08 00 00 00`. Единственный писатель — лоадер
/// `sub_531020` по ключу (`0x532128`); прочие обращения (`sub_562B30`, `sub_564520`, `sub_5AD740`,
/// `sub_5AE1B0`) только читают. На поставляемых данных оригинал работает с ВОСЕМЬЮ МП.
/// (Прежний ноль с пометкой «BSS» был ошибкой порта: посадка выходила бесплатной.)
pub const MOVEPOINTS_FOR_SHIPMENT_DEFAULT: i32 = 8;

/// Встроенное значение [`UnitInv::movepoints_for_landing`]: та же история
/// ([`MOVEPOINTS_FOR_SHIPMENT_DEFAULT`]), глобал `dword_703F50`, байты образа `08 00 00 00`.
pub const MOVEPOINTS_FOR_LANDING_DEFAULT: i32 = 8;

/// Умолчания образа для ключей, которых нет в `Scripts/pol/unit_inv.txt` «Власти Закона» (у неё 28
/// строк, у КДР 39; нет семи `grenade_*`, `movepoints_for_use`, `explosion_damage_base`, `blood`,
/// `all_visible_when_moves_unlimited`). Глобал, в который `sub_531020` пишет ключ, лежит в `.data`
/// с начальным значением — его оригинал и использует, когда строки нет. Значения сняты байтами
/// образа `kdgame.exe` (`.data` VA `0x6F1000`, сырой размер `0x1AE00`), адреса — из ветки ключа в
/// `sub_531020`: `grenade_max_bounce` → `dword_70FC40` (за сырым концом `.data`, ноль),
/// `grenade_throw_factor1..4` → `0x703F28..34` = `7.0`, `0.07`, `10.0`, `10.0`,
/// `grenade_accuracy_factor` → `0x703F38` = `100.0`, `grenade_distance_factor` → `0x703F3C` =
/// `2.0`, `movepoints_for_use` → `0x703F48` = `3`, `explosion_damage_base` → `0x703F54` = `70.0`,
/// `blood` → `byte_70FC49` (за сырым концом, ноль: без строки крови нет).
pub const GRENADE_MAX_BOUNCE_DEFAULT: i32 = 0;
/// См. [`GRENADE_MAX_BOUNCE_DEFAULT`]: `dword_703F28`.
pub const GRENADE_THROW_FACTOR1_DEFAULT: f32 = 7.0;
/// См. [`GRENADE_MAX_BOUNCE_DEFAULT`]: `dword_703F2C`.
pub const GRENADE_THROW_FACTOR2_DEFAULT: f32 = 0.07;
/// См. [`GRENADE_MAX_BOUNCE_DEFAULT`]: `dword_703F30`.
pub const GRENADE_THROW_FACTOR3_DEFAULT: f32 = 10.0;
/// См. [`GRENADE_MAX_BOUNCE_DEFAULT`]: `dword_703F34`.
pub const GRENADE_THROW_FACTOR4_DEFAULT: f32 = 10.0;
/// См. [`GRENADE_MAX_BOUNCE_DEFAULT`]: `dword_703F38`.
pub const GRENADE_ACCURACY_FACTOR_DEFAULT: f32 = 100.0;
/// См. [`GRENADE_MAX_BOUNCE_DEFAULT`]: `dword_703F3C`.
pub const GRENADE_DISTANCE_FACTOR_DEFAULT: f32 = 2.0;
/// См. [`GRENADE_MAX_BOUNCE_DEFAULT`]: `dword_703F48`.
pub const MOVEPOINTS_FOR_USE_DEFAULT: i32 = 3;
/// См. [`GRENADE_MAX_BOUNCE_DEFAULT`]: `dword_703F54`.
pub const EXPLOSION_DAMAGE_BASE_DEFAULT: f32 = 70.0;
/// См. [`GRENADE_MAX_BOUNCE_DEFAULT`]: `byte_70FC49`.
pub const BLOOD_DEFAULT: f32 = 0.0;

/// Запасное значение [`UnitInv::dexterity_max`]: байты образа `dword_703E90` (файл КДР переопределяет).
pub const DEXTERITY_MAX_DEFAULT: i32 = 100;

/// Запасное значение [`UnitInv::strength_dexterity_max`]: байты образа `dword_703E94` (файл КДР переопределяет).
pub const STRENGTH_DEXTERITY_MAX_DEFAULT: i32 = 180;

/// Запасное значение [`UnitInv::strength_wisdom_max`]: байты образа `dword_703E98` (файл КДР переопределяет).
pub const STRENGTH_WISDOM_MAX_DEFAULT: i32 = 200;

/// Запасное значение [`UnitInv::strength_accuracy_max`]: байты образа `dword_703E9C` (файл КДР переопределяет).
pub const STRENGTH_ACCURACY_MAX_DEFAULT: i32 = 160;

/// Запасное значение [`UnitInv::accuracy_drive_max`]: байты образа `dword_703EA0` (файл КДР переопределяет).
pub const ACCURACY_DRIVE_MAX_DEFAULT: i32 = 200;

/// 38 из 39 строк `Scripts/pol/unit_inv.txt` (почему 33 и правила для неизвестных/отсутствующих
/// ключей — модульный док).
/// Имена полей совпадают с колонкой `name` дословно (`hex_cost_factor1`, а не переименование),
/// чтобы сверять структуру с файлом без перевода.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitInv {
    pub hex_cost_factor1: f32,
    pub hex_cost_factor2: f32,
    pub hex_cost_factor3: f32,
    pub hex_cost_run_factor: f32,
    pub hex_cost_crouch_factor: f32,
    /// Сырое значение в единице файла — ЕЩЁ НЕ порог в радианах на очко, который потребляет
    /// [`crate::logic::movepoints::turn_cost`] ([`Self::turn_threshold_radians`]).
    pub turn_angle_for_1mp: f32,
    pub mps_for_pose_change: i32,
    pub max_weight_factor: f32,
    pub mps_for_turn_strength_factor: f32,
    pub mps_for_turn_weight_factor: f32,
    pub movepoints_for_use: i32,

    /// Цена посадки в технику — глобал `dword_703F4C`, писатель — лоадер `sub_531020` по ключу
    /// `"movepoints_for_shipment"` (`{ДИЗ 0x532128: mov dword_703F4C, eax}`; соседи
    /// `movepoints_for_use`/`_landing`/`_swap`). **Единственный ключ пары, которого в файле НЕТ**
    /// (в 39 строках КДР нет ни его, ни `_landing`/`_swap`) — поэтому фолбэк, а не
    /// [`UnitInvError::MissingKey`]: глобал в `.data` и до записи равен восьми, то есть **посадка на
    /// данных стоит 8 МП** ([`MOVEPOINTS_FOR_SHIPMENT_DEFAULT`]).
    pub movepoints_for_shipment: i32,
    /// Цена высадки из техники — глобал `dword_703F50`, тот же лоадер (`sub_5AD740` кладёт его в
    /// `UpdateMPDrv` активности выхода `0x34`).
    /// В файле ключа нет — восемь из образа ([`MOVEPOINTS_FOR_LANDING_DEFAULT`]).
    pub movepoints_for_landing: i32,

    // Константы точности стрельбы. Формулу группы пишет колонка комментария файла
    // (`Scripts/pol/unit_inv.txt`, строка 16): `accuracy = ACF * (AUF * unit_accuracy - AAF *
    // fall_off * (dist*ADF)^ADP) * (AWV - weapon_accuracy/AWF)`. Все поля сырые (парсер
    // `sub_41B580`, `movss`, без арифметики) — полный поиск в модульном доке.
    pub accuracy_common_factor: f32,
    pub accuracy_unit_factor: f32,
    pub accuracy_ammo_factor: f32,
    pub accuracy_distance_factor: f32,
    pub accuracy_distance_power: f32,
    pub accuracy_weapon_value: f32,
    pub accuracy_weapon_factor: f32,
    /// `accuracy = accuracy + accuracy * accuracy_sit_factor` (комментарий файла): бонус точности сидя.
    pub accuracy_sit_factor: f32,
    /// `accuracy = accuracy / snapshot_accuracy_factor` (комментарий файла): делитель, не
    /// множитель; поле хранится сырым, делит вызывающий формулу.
    pub snapshot_accuracy_factor: f32,
    /// `accuracy = accuracy / autoshot_accuracy_factor` (комментарий файла), как
    /// [`Self::snapshot_accuracy_factor`].
    pub autoshot_accuracy_factor: f32,
    /// `accuracy = accuracy - accuracy_fall_factor * dist` (комментарий файла).
    /// В файле значение `1` без точки, но загрузчик оригинала гонит его через FLOAT-парсер и хранит
    /// `f32` (модульный док).
    pub accuracy_fall_factor: f32,
    pub accuracy_min_scatter: f32,
    pub accuracy_max_scatter: f32,
    /// `damage = basic_damage - dist * damage_falloff / damage_fall_off_factor` — делитель
    /// `sub_527130` (`0x00527142 divss xmm1, dword ptr [0x703F0C]`), читается
    /// `logic::ai_node::HexComparator::assault_prefers`. **Единственный ключ структуры, которого
    /// файл не несёт**, и потому единственный с умолчанием вместо [`UnitInvError::MissingKey`]. Имя
    /// — литерал `sub_531020` для `dword_703F0C`; встроенное значение образа остаётся и
    /// ВОССТАНОВЛЕНО: байты по VA `0x703F0C` `00 00 20 41` = `10.0f`
    /// ([`DAMAGE_FALL_OFF_FACTOR_DEFAULT`]), из образа, а не из Hex-Rays.
    pub damage_fall_off_factor: f32,

    // Константы метания гранат: `grenade_throw_factor1..4` питают формулу комментария файла (строка
    // 28): `r = (GTF1 - GTF2*(dexterity-GTF3))*dist/GTF4`. Как у точности, все поля сырые (включая
    // четыре, выглядящих целыми) — тот же полный поиск, модульный док.
    /// Целое И в файле (`1`), И в хранилище оригинала — ЕДИНСТВЕННЫЙ ключ группы, читаемый
    /// `sub_4060B0` (`stringstream >> int`, голый `mov`), а не float-парсером, как остальные (кроме
    /// целых полей движения выше).
    pub grenade_max_bounce: i32,
    /// В файле `7` без точки, но загрузчик оригинала парсит как `f32` (модульный док).
    pub grenade_throw_factor1: f32,
    pub grenade_throw_factor2: f32,
    /// В файле `10` без точки, но загрузчик оригинала парсит как `f32` (модульный док).
    pub grenade_throw_factor3: f32,
    /// В файле `10` без точки, но загрузчик оригинала парсит как `f32` (модульный док).
    pub grenade_throw_factor4: f32,
    /// `accuracy = grenade_accuracy_factor / dist` (комментарий файла).
    /// В файле `90` без точки, но загрузчик парсит как `f32` (модульный док).
    pub grenade_accuracy_factor: f32,
    /// `max_throw_distance = strength / grenade_distance_factor` (комментарий файла).
    pub grenade_distance_factor: f32,

    /// Базовый урон взрыва.
    /// В файле `70` без точки, но загрузчик парсит как `f32` (модульный док). (`sub_531020` читает
    /// ещё соседний ключ `explosion_damage_factor` на `0x70FC44`, строки для которого файл не
    /// несёт: он вне структуры, а [`UnitInvLoad::unrecognized`] перечисляет только имена, реально
    /// ВИДЕННЫЕ в файле.)
    pub explosion_damage_base: f32,
    /// Кровь (`sub_546CC0`): гейт декали смерти `hit_blood_spot` — с ненулевым флагом обе
    /// человеческие стратегии гибели кладут под телом большое пятно крови
    /// (`crate::level::scene::GameScene::lay_corpse`). Файл несёт `1` (строка 38 из 39); тип как у
    /// остальных ключей группы (`sub_41B580`, прецедент `accuracy_fall_factor`).
    pub blood: f32,

    // Потолки прокачки листа персонажа (`sub_5899B0`), `sub_531020` пишет их в `0x703E90..A0`; строгое `<`.
    /// Ключ `dexterity_max`; нет в файле — значение образа.
    pub dexterity_max: i32,
    /// Ключ `strength+dexterity_max`; нет в файле — значение образа.
    pub strength_dexterity_max: i32,
    /// Ключ `strength+wisdom_max`; нет в файле — значение образа.
    pub strength_wisdom_max: i32,
    /// Ключ `strength+accuracy_max`; нет в файле — значение образа.
    pub strength_accuracy_max: i32,
    /// Ключ `accuracy+drive_max`; нет в файле — значение образа.
    pub accuracy_drive_max: i32,

    /// Остальные 17 ключей читателя `sub_531020` ([`UnitInvExtra`]): у каждого есть умолчание
    /// образа, отсутствие строки не ошибка.
    pub extra: UnitInvExtra,
}

/// 17 ключей `sub_531020`, которые порт прежде держал константами по месту использования.
///
/// `{ДИЗ 0x531020..0x53239F}`: у каждого ключа своя ветка цепочки `if (name == "...")`, парсер
/// `sub_4060B0` (`>> int`) или `sub_41B580` (`>> float`) и одна запись в глобал. Строки нет — глобал
/// остаётся с начальным значением `.data` (или нулём `.bss`), оригинал ничего не пишет и не жалуется:
/// поэтому у всех полей умолчание [`Self::IMAGE`], снятое байтами образа по адресу записи. Флаги
/// (`all_visible_when_moves_unlimited`, `money`) — `>> int` и `setne` в байт.
///
/// В поставках ни одного из этих ключей нет, кроме `all_visible_when_moves_unlimited` (`1` у
/// ремастера и «Власти Закона»; у доремастера файла `unit_inv.txt` нет вовсе).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitInvExtra {
    /// Потолок восстановления точности за ход. `{ДИЗ 0x531AD3..0x531ADB}` → `dword_703EF4`
    /// (`.data` 20); читают `sub_530710` (`0x530836`, шаг 2 начала хода) и `sub_51FED0` (`0x51FEE1`).
    pub accuracy_per_turn: i32,
    /// `{ДИЗ 0x531B11..0x531B19}` → `dword_703EF8` (`.data` 20). Читателей в `.text` нет.
    pub dexterity_per_turn: i32,
    /// Доля попаданий в голову. `{ДИЗ 0x531B5F}` → `dword_703EFC` (`.data` 0.1); читает `sub_584AF0`
    /// (`0x584AFC`).
    pub head_hit_prb: f32,
    /// Доля попаданий в руки. `{ДИЗ 0x531BA8}` → `dword_703F00` (`.data` 0.2); `sub_584AF0`
    /// (`0x584B0C`).
    pub hands_hit_prb: f32,
    /// Доля попаданий в ноги. `{ДИЗ 0x531BF1}` → `dword_703F04` (`.data` 0.3); `sub_584AF0`
    /// (`0x584B35`).
    pub legs_hit_prb: f32,
    /// `{ДИЗ 0x531C3A}` → `dword_703F08` (`.data` 0.5). Читателей нет: тело — остаток после трёх зон.
    pub body_hit_prb: f32,
    /// Множитель штрафа морали за гибель своего. `{ДИЗ 0x531CC4}` → `dword_703F10` (`.data` 40);
    /// `sub_5274C0` (`0x5274FD`: `neg`, `cvtdq2ps`).
    pub friendly_death_morale_factor: i32,
    /// `{ДИЗ 0x531D02}` → `dword_703F14` (`.data` 10). Читателей нет.
    pub morale_increase_factor: i32,
    /// Делитель шанса ответного выстрела. `{ДИЗ 0x531D48}` → `dword_703F18` (`.data` 25.0);
    /// `sub_528110` (`0x52830F divss`).
    pub react_prb_factor: f32,
    /// Очков хода за килограмм поднятого с земли. `{ДИЗ 0x531D91}` → `dword_703F1C` (`.data` 1.0);
    /// `sub_5275C0` (`0x52762D`), `sub_5278D0` (`0x5278E8`).
    pub pick_up_mps_per_kg: f32,
    /// Делитель цены снапа. `{ДИЗ 0x531DDA}` → `dword_703F20` (`.data` 2.5); `sub_537EF0`
    /// (`0x537F0B divss`), `sub_53AFE0` (`0x53B933`).
    pub snapshot_mps_factor: f32,
    /// Делитель цены очереди. `{ДИЗ 0x531E23}` → `dword_703F24` (`.data` 1.5); `sub_537EF0`
    /// (`0x537F27`), `sub_53AFE0` (`0x53B972`).
    pub autoshot_mps_factor: f32,
    /// Множитель правила разрыва тела. `{ДИЗ 0x5321F5}` → `dword_70FC44` (`.bss`, 0); `sub_584D60`
    /// (`0x584E7F mulss`).
    pub explosion_damage_factor: f32,
    /// Цена обмена местами. `{ДИЗ 0x532236}` → `dword_703F58` (`.data` 8); `sub_52E470`,
    /// `sub_564D90` (`0x56555C`). Обмена местами в порте нет — поле пока не читается.
    pub movepoints_for_swap: i32,
    /// `{ДИЗ 0x532276 setne}` → `byte_70FC48` (`.bss`, 0); читает только `sub_554D50` — слот 6
    /// `VisMapDetails::UnlimitedMovesSpectator` (vtable `0x693098`). Этого класса в порте нет —
    /// поле пока не читается.
    pub all_visible_when_moves_unlimited: bool,
    /// Счёт денег включён. `{ДИЗ 0x5322B8 setne}` → `byte_703F5C` (`.data` 1); `sub_52BCE0`,
    /// `sub_52C360`, `sub_52F9E0` ([`crate::logic::trade::Purse`]).
    pub money: bool,
    /// Стартовые деньги отряда. `{ДИЗ 0x5322F5}` → `dword_703F60` (`.data` 100); `sub_52BAD0`,
    /// `sub_52C360`, `sub_52F6B0`.
    pub start_money: i32,
}

impl UnitInvExtra {
    /// Начальные значения глобалов образа `kdgame.exe` по адресам записи (доки полей): то, с чем
    /// оригинал играет, когда строки в файле нет.
    pub const IMAGE: UnitInvExtra = UnitInvExtra {
        accuracy_per_turn: 20,
        dexterity_per_turn: 20,
        head_hit_prb: 0.1,
        hands_hit_prb: 0.2,
        legs_hit_prb: 0.3,
        body_hit_prb: 0.5,
        friendly_death_morale_factor: 40,
        morale_increase_factor: 10,
        react_prb_factor: 25.0,
        pick_up_mps_per_kg: 1.0,
        snapshot_mps_factor: 2.5,
        autoshot_mps_factor: 1.5,
        explosion_damage_factor: 0.0,
        movepoints_for_swap: 8,
        all_visible_when_moves_unlimited: false,
        money: true,
        start_money: 100,
    };
}

impl Default for UnitInvExtra {
    fn default() -> Self {
        UnitInvExtra::IMAGE
    }
}

impl UnitInv {
    /// `turn_angle_for_1mp * (π/360)` — константа, которую дизассемблер реально находит
    /// (`0x3C0EFA35`, встречается в бинаре ровно раз; `π/180` — ноль раз).
    /// Она ДЕЛИТ угол файла пополам: на `90.0` ответ `π/4` (45°), а не `π/2` (90°). Формулу и
    /// тесты, закрепляющие деление против путаницы с `π/180`, — в доке
    /// [`crate::logic::movepoints::turn_cost`].
    #[must_use]
    pub fn turn_threshold_radians(&self) -> f32 {
        self.turn_angle_for_1mp * (std::f32::consts::PI / 360.0)
    }
}

/// Что возвращает [`load`]: типизированные поля плюс каждое имя строки, которое читатель видел,
/// но не типизирует — диагностика, не молчаливая потеря и не ошибка (модульный док).
#[derive(Debug, Clone, PartialEq)]
pub struct UnitInvLoad {
    pub inv: UnitInv,
    /// Имена строк вне полей [`UnitInv`], в порядке файла. Читатель знает все 58 ключей
    /// `sub_531020`, поэтому на поставляемых файлах список пуст (корпусная проверка
    /// `tests/logic_movepoints.rs`); непустой — имя, которого не знает и оригинал.
    pub unrecognized: Vec<String>,
}

/// Почему [`load`] не смог выдать [`UnitInvLoad`].
#[derive(Debug, Clone, PartialEq)]
pub enum UnitInvError {
    Read {
        path: PathBuf,
        error: String,
    },
    /// Непустая строка не делится минимум на `name<TAB>value`.
    MalformedLine {
        line: usize,
        text: String,
    },
    /// Один из 32 обязательных ключей [`UnitInv`] вовсе не встретился в файле — жёсткая ошибка, а
    /// не выдуманное умолчание (модульный док).
    MissingKey {
        key: &'static str,
    },
    NotANumber {
        key: &'static str,
        value: String,
    },
}

impl fmt::Display for UnitInvError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UnitInvError::Read { path, error } => {
                write!(formatter, "cannot read {}: {error}", path.display())
            }
            UnitInvError::MalformedLine { line, text } => {
                write!(
                    formatter,
                    "unit_inv.txt line {line}: malformed row {text:?}"
                )
            }
            UnitInvError::MissingKey { key } => {
                write!(formatter, "unit_inv.txt: missing required key {key:?}")
            }
            UnitInvError::NotANumber { key, value } => {
                write!(
                    formatter,
                    "unit_inv.txt: key {key:?} is not a number: {value:?}"
                )
            }
        }
    }
}

impl Error for UnitInvError {}

/// Прочитать и разобрать [`UNIT_INV_LOGICAL_PATH`] через оверлеи ресурсов — как
/// [`crate::data::tables::load_logic_table`] для `Scripts/Logic/`: то же разрешение оверлеев, своя форма
/// файла.
pub fn load(assets: &Assets) -> Result<UnitInvLoad, UnitInvError> {
    let path = assets.asset(UNIT_INV_LOGICAL_PATH);
    let bytes = std::fs::read(&path).map_err(|error| UnitInvError::Read {
        path: path.clone(),
        error: error.to_string(),
    })?;
    build(&parse_rows(&bytes)?)
}

/// Делит декодированный файл на пары `(name, value)` в порядке файла, пропуская пустые строки (в
/// том числе хвостовую).
/// Колонка комментария читается (строка без значения всё равно ловится), но не хранится.
fn parse_rows(bytes: &[u8]) -> Result<Vec<(String, String)>, UnitInvError> {
    let text = decode_cp1251(bytes);
    let mut rows = Vec::new();
    // Файл целиком в CRLF (замер), но одиночный LF терпится — как `logic::table` для файла,
    // сохранённого в unix-стиле вручную.
    for (offset, raw_line) in text.split('\n').enumerate() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.trim().is_empty() {
            continue;
        }
        let mut fields = line.splitn(3, '\t');
        // `splitn` над непустой строкой всегда даёт хотя бы один элемент.
        let name = fields.next().expect("non-empty line yields a first field");
        let Some(value) = fields.next() else {
            return Err(UnitInvError::MalformedLine {
                line: offset + 1,
                text: line.to_owned(),
            });
        };
        rows.push((name.trim().to_owned(), value.trim().to_owned()));
    }
    Ok(rows)
}

/// Сырые значения таблицы: каждое поле `None`, пока ключ не встретился.
#[derive(Default)]
struct RawUnitInv {
    hex_cost_factor1: Option<f32>,
    hex_cost_factor2: Option<f32>,
    hex_cost_factor3: Option<f32>,
    hex_cost_run_factor: Option<f32>,
    hex_cost_crouch_factor: Option<f32>,
    turn_angle_for_1mp: Option<f32>,
    mps_for_pose_change: Option<i32>,
    max_weight_factor: Option<f32>,
    mps_for_turn_strength_factor: Option<f32>,
    mps_for_turn_weight_factor: Option<f32>,
    movepoints_for_use: Option<i32>,
    movepoints_for_shipment: Option<i32>,
    movepoints_for_landing: Option<i32>,
    accuracy_common_factor: Option<f32>,
    accuracy_unit_factor: Option<f32>,
    accuracy_ammo_factor: Option<f32>,
    accuracy_distance_factor: Option<f32>,
    accuracy_distance_power: Option<f32>,
    accuracy_weapon_value: Option<f32>,
    accuracy_weapon_factor: Option<f32>,
    accuracy_sit_factor: Option<f32>,
    snapshot_accuracy_factor: Option<f32>,
    autoshot_accuracy_factor: Option<f32>,
    accuracy_fall_factor: Option<f32>,
    accuracy_min_scatter: Option<f32>,
    accuracy_max_scatter: Option<f32>,
    grenade_max_bounce: Option<i32>,
    grenade_throw_factor1: Option<f32>,
    grenade_throw_factor2: Option<f32>,
    grenade_throw_factor3: Option<f32>,
    grenade_throw_factor4: Option<f32>,
    grenade_accuracy_factor: Option<f32>,
    grenade_distance_factor: Option<f32>,
    explosion_damage_base: Option<f32>,
    damage_fall_off_factor: Option<f32>,
    blood: Option<f32>,
    dexterity_max: Option<i32>,
    strength_dexterity_max: Option<i32>,
    strength_wisdom_max: Option<i32>,
    strength_accuracy_max: Option<i32>,
    accuracy_drive_max: Option<i32>,
    accuracy_per_turn: Option<i32>,
    dexterity_per_turn: Option<i32>,
    head_hit_prb: Option<f32>,
    hands_hit_prb: Option<f32>,
    legs_hit_prb: Option<f32>,
    body_hit_prb: Option<f32>,
    friendly_death_morale_factor: Option<i32>,
    morale_increase_factor: Option<i32>,
    react_prb_factor: Option<f32>,
    pick_up_mps_per_kg: Option<f32>,
    snapshot_mps_factor: Option<f32>,
    autoshot_mps_factor: Option<f32>,
    explosion_damage_factor: Option<f32>,
    movepoints_for_swap: Option<i32>,
    all_visible_when_moves_unlimited: Option<bool>,
    money: Option<bool>,
    start_money: Option<i32>,
}

/// Типизирует вывод [`parse_rows`] в [`UnitInvLoad`]; вынесено из [`load`], чтобы тест проверял
/// сопоставление полей и ошибки без диска.
fn build(rows: &[(String, String)]) -> Result<UnitInvLoad, UnitInvError> {
    let (raw, unrecognized) = scan_rows(rows)?;
    let inv = raw.into_inv()?;
    Ok(UnitInvLoad { inv, unrecognized })
}

/// Раскладывает строки таблицы по полям; нераспознанные ключи возвращает списком.
fn scan_rows(rows: &[(String, String)]) -> Result<(RawUnitInv, Vec<String>), UnitInvError> {
    let mut raw = RawUnitInv::default();
    let mut unrecognized = Vec::new();

    for (name, value) in rows {
        // `number`/`integer` берут `&'static str` ключа для сообщения об ошибке, поэтому каждая
        // ветка называет свой литерал, а не заимствованное `name` (оно живёт лишь пока живы `rows`)
        // — заодно это исчерпывающий список «один литерал на известный ключ», который `match` и так
        // требует.
        match name.as_str() {
            "hex_cost_factor1" => raw.hex_cost_factor1 = Some(number("hex_cost_factor1", value)?),
            "hex_cost_factor2" => raw.hex_cost_factor2 = Some(number("hex_cost_factor2", value)?),
            "hex_cost_factor3" => raw.hex_cost_factor3 = Some(number("hex_cost_factor3", value)?),
            "hex_cost_run_factor" => {
                raw.hex_cost_run_factor = Some(number("hex_cost_run_factor", value)?);
            }
            "hex_cost_crouch_factor" => {
                raw.hex_cost_crouch_factor = Some(number("hex_cost_crouch_factor", value)?);
            }
            "turn_angle_for_1mp" => {
                raw.turn_angle_for_1mp = Some(number("turn_angle_for_1mp", value)?)
            }
            "mps_for_pose_change" => {
                raw.mps_for_pose_change = Some(integer("mps_for_pose_change", value)?);
            }
            "max_weight_factor" => {
                raw.max_weight_factor = Some(number("max_weight_factor", value)?)
            }
            "mps_for_turn_strength_factor" => {
                raw.mps_for_turn_strength_factor =
                    Some(number("mps_for_turn_strength_factor", value)?);
            }
            "mps_for_turn_weight_factor" => {
                raw.mps_for_turn_weight_factor = Some(number("mps_for_turn_weight_factor", value)?);
            }
            "movepoints_for_use" => {
                raw.movepoints_for_use = Some(integer("movepoints_for_use", value)?)
            }
            "movepoints_for_shipment" => {
                raw.movepoints_for_shipment = Some(integer("movepoints_for_shipment", value)?);
            }
            "movepoints_for_landing" => {
                raw.movepoints_for_landing = Some(integer("movepoints_for_landing", value)?);
            }
            "accuracy_common_factor" => {
                raw.accuracy_common_factor = Some(number("accuracy_common_factor", value)?);
            }
            "accuracy_unit_factor" => {
                raw.accuracy_unit_factor = Some(number("accuracy_unit_factor", value)?);
            }
            "accuracy_ammo_factor" => {
                raw.accuracy_ammo_factor = Some(number("accuracy_ammo_factor", value)?);
            }
            "accuracy_distance_factor" => {
                raw.accuracy_distance_factor = Some(number("accuracy_distance_factor", value)?);
            }
            "accuracy_distance_power" => {
                raw.accuracy_distance_power = Some(number("accuracy_distance_power", value)?);
            }
            "accuracy_weapon_value" => {
                raw.accuracy_weapon_value = Some(number("accuracy_weapon_value", value)?);
            }
            "accuracy_weapon_factor" => {
                raw.accuracy_weapon_factor = Some(number("accuracy_weapon_factor", value)?);
            }
            "accuracy_sit_factor" => {
                raw.accuracy_sit_factor = Some(number("accuracy_sit_factor", value)?);
            }
            "snapshot_accuracy_factor" => {
                raw.snapshot_accuracy_factor = Some(number("snapshot_accuracy_factor", value)?);
            }
            "autoshot_accuracy_factor" => {
                raw.autoshot_accuracy_factor = Some(number("autoshot_accuracy_factor", value)?);
            }
            "accuracy_fall_factor" => {
                raw.accuracy_fall_factor = Some(number("accuracy_fall_factor", value)?);
            }
            "accuracy_min_scatter" => {
                raw.accuracy_min_scatter = Some(number("accuracy_min_scatter", value)?);
            }
            "accuracy_max_scatter" => {
                raw.accuracy_max_scatter = Some(number("accuracy_max_scatter", value)?);
            }
            "grenade_max_bounce" => {
                raw.grenade_max_bounce = Some(integer("grenade_max_bounce", value)?);
            }
            "grenade_throw_factor1" => {
                raw.grenade_throw_factor1 = Some(number("grenade_throw_factor1", value)?);
            }
            "grenade_throw_factor2" => {
                raw.grenade_throw_factor2 = Some(number("grenade_throw_factor2", value)?);
            }
            "grenade_throw_factor3" => {
                raw.grenade_throw_factor3 = Some(number("grenade_throw_factor3", value)?);
            }
            "grenade_throw_factor4" => {
                raw.grenade_throw_factor4 = Some(number("grenade_throw_factor4", value)?);
            }
            "grenade_accuracy_factor" => {
                raw.grenade_accuracy_factor = Some(number("grenade_accuracy_factor", value)?);
            }
            "grenade_distance_factor" => {
                raw.grenade_distance_factor = Some(number("grenade_distance_factor", value)?);
            }
            "explosion_damage_base" => {
                raw.explosion_damage_base = Some(number("explosion_damage_base", value)?);
            }
            // Распознан, чтобы оверлей данных МОГ его переопределить; в шипнутом файле его нет,
            // поэтому это единственный ключ с восстановленным умолчанием образа, а не `MissingKey`.
            "damage_fall_off_factor" => {
                raw.damage_fall_off_factor = Some(number("damage_fall_off_factor", value)?);
            }
            // Кровь: гейт декали смерти (`sub_546CC0`); шипнутая строка `blood 1`.
            "blood" => raw.blood = Some(number("blood", value)?),
            "dexterity_max" => raw.dexterity_max = Some(integer("dexterity_max", value)?),
            "strength+dexterity_max" => {
                raw.strength_dexterity_max = Some(integer("strength+dexterity_max", value)?)
            }
            "strength+wisdom_max" => {
                raw.strength_wisdom_max = Some(integer("strength+wisdom_max", value)?)
            }
            "strength+accuracy_max" => {
                raw.strength_accuracy_max = Some(integer("strength+accuracy_max", value)?)
            }
            "accuracy+drive_max" => {
                raw.accuracy_drive_max = Some(integer("accuracy+drive_max", value)?)
            }
            "accuracy_per_turn" => {
                raw.accuracy_per_turn = Some(integer("accuracy_per_turn", value)?);
            }
            "dexterity_per_turn" => {
                raw.dexterity_per_turn = Some(integer("dexterity_per_turn", value)?);
            }
            "head_hit_prb" => raw.head_hit_prb = Some(number("head_hit_prb", value)?),
            "hands_hit_prb" => raw.hands_hit_prb = Some(number("hands_hit_prb", value)?),
            "legs_hit_prb" => raw.legs_hit_prb = Some(number("legs_hit_prb", value)?),
            "body_hit_prb" => raw.body_hit_prb = Some(number("body_hit_prb", value)?),
            "friendly_death_morale_factor" => {
                raw.friendly_death_morale_factor =
                    Some(integer("friendly_death_morale_factor", value)?);
            }
            "morale_increase_factor" => {
                raw.morale_increase_factor = Some(integer("morale_increase_factor", value)?);
            }
            "react_prb_factor" => {
                raw.react_prb_factor = Some(number("react_prb_factor", value)?);
            }
            "pick_up_mps_per_kg" => {
                raw.pick_up_mps_per_kg = Some(number("pick_up_mps_per_kg", value)?);
            }
            "snapshot_mps_factor" => {
                raw.snapshot_mps_factor = Some(number("snapshot_mps_factor", value)?);
            }
            "autoshot_mps_factor" => {
                raw.autoshot_mps_factor = Some(number("autoshot_mps_factor", value)?);
            }
            "explosion_damage_factor" => {
                raw.explosion_damage_factor = Some(number("explosion_damage_factor", value)?);
            }
            "movepoints_for_swap" => {
                raw.movepoints_for_swap = Some(integer("movepoints_for_swap", value)?);
            }
            // Флаги: `>> int`, затем `setne` в байт (`{ДИЗ 0x532276}`, `{ДИЗ 0x5322B8}`).
            "all_visible_when_moves_unlimited" => {
                raw.all_visible_when_moves_unlimited =
                    Some(integer("all_visible_when_moves_unlimited", value)? != 0);
            }
            "money" => raw.money = Some(integer("money", value)? != 0),
            "start_money" => raw.start_money = Some(integer("start_money", value)?),
            _ => unrecognized.push(name.clone()),
        }
    }
    Ok((raw, unrecognized))
}

impl RawUnitInv {
    /// Требует обязательные ключи и подставляет умолчания образа для необязательных.
    fn into_inv(self) -> Result<UnitInv, UnitInvError> {
        let raw = self;
        let inv = UnitInv {
            hex_cost_factor1: require(raw.hex_cost_factor1, "hex_cost_factor1")?,
            hex_cost_factor2: require(raw.hex_cost_factor2, "hex_cost_factor2")?,
            hex_cost_factor3: require(raw.hex_cost_factor3, "hex_cost_factor3")?,
            hex_cost_run_factor: require(raw.hex_cost_run_factor, "hex_cost_run_factor")?,
            hex_cost_crouch_factor: require(raw.hex_cost_crouch_factor, "hex_cost_crouch_factor")?,
            turn_angle_for_1mp: require(raw.turn_angle_for_1mp, "turn_angle_for_1mp")?,
            mps_for_pose_change: require(raw.mps_for_pose_change, "mps_for_pose_change")?,
            max_weight_factor: require(raw.max_weight_factor, "max_weight_factor")?,
            mps_for_turn_strength_factor: require(
                raw.mps_for_turn_strength_factor,
                "mps_for_turn_strength_factor",
            )?,
            mps_for_turn_weight_factor: require(
                raw.mps_for_turn_weight_factor,
                "mps_for_turn_weight_factor",
            )?,
            movepoints_for_use: raw.movepoints_for_use.unwrap_or(MOVEPOINTS_FOR_USE_DEFAULT),
            // Распознаны, чтобы оверлей данных МОГ их переопределить; в шипнутом файле их нет, поэтому
            // откат на нули BSS оригинала (доки полей), а не `MissingKey`.
            movepoints_for_shipment: raw
                .movepoints_for_shipment
                .unwrap_or(MOVEPOINTS_FOR_SHIPMENT_DEFAULT),
            movepoints_for_landing: raw
                .movepoints_for_landing
                .unwrap_or(MOVEPOINTS_FOR_LANDING_DEFAULT),
            accuracy_common_factor: require(raw.accuracy_common_factor, "accuracy_common_factor")?,
            accuracy_unit_factor: require(raw.accuracy_unit_factor, "accuracy_unit_factor")?,
            accuracy_ammo_factor: require(raw.accuracy_ammo_factor, "accuracy_ammo_factor")?,
            accuracy_distance_factor: require(
                raw.accuracy_distance_factor,
                "accuracy_distance_factor",
            )?,
            accuracy_distance_power: require(
                raw.accuracy_distance_power,
                "accuracy_distance_power",
            )?,
            accuracy_weapon_value: require(raw.accuracy_weapon_value, "accuracy_weapon_value")?,
            accuracy_weapon_factor: require(raw.accuracy_weapon_factor, "accuracy_weapon_factor")?,
            accuracy_sit_factor: require(raw.accuracy_sit_factor, "accuracy_sit_factor")?,
            snapshot_accuracy_factor: require(
                raw.snapshot_accuracy_factor,
                "snapshot_accuracy_factor",
            )?,
            autoshot_accuracy_factor: require(
                raw.autoshot_accuracy_factor,
                "autoshot_accuracy_factor",
            )?,
            accuracy_fall_factor: require(raw.accuracy_fall_factor, "accuracy_fall_factor")?,
            accuracy_min_scatter: require(raw.accuracy_min_scatter, "accuracy_min_scatter")?,
            accuracy_max_scatter: require(raw.accuracy_max_scatter, "accuracy_max_scatter")?,
            grenade_max_bounce: raw.grenade_max_bounce.unwrap_or(GRENADE_MAX_BOUNCE_DEFAULT),
            grenade_throw_factor1: raw
                .grenade_throw_factor1
                .unwrap_or(GRENADE_THROW_FACTOR1_DEFAULT),
            grenade_throw_factor2: raw
                .grenade_throw_factor2
                .unwrap_or(GRENADE_THROW_FACTOR2_DEFAULT),
            grenade_throw_factor3: raw
                .grenade_throw_factor3
                .unwrap_or(GRENADE_THROW_FACTOR3_DEFAULT),
            grenade_throw_factor4: raw
                .grenade_throw_factor4
                .unwrap_or(GRENADE_THROW_FACTOR4_DEFAULT),
            grenade_accuracy_factor: raw
                .grenade_accuracy_factor
                .unwrap_or(GRENADE_ACCURACY_FACTOR_DEFAULT),
            grenade_distance_factor: raw
                .grenade_distance_factor
                .unwrap_or(GRENADE_DISTANCE_FACTOR_DEFAULT),
            explosion_damage_base: raw
                .explosion_damage_base
                .unwrap_or(EXPLOSION_DAMAGE_BASE_DEFAULT),
            damage_fall_off_factor: raw
                .damage_fall_off_factor
                .unwrap_or(DAMAGE_FALL_OFF_FACTOR_DEFAULT),
            blood: raw.blood.unwrap_or(BLOOD_DEFAULT),
            dexterity_max: raw.dexterity_max.unwrap_or(DEXTERITY_MAX_DEFAULT),
            strength_dexterity_max: raw
                .strength_dexterity_max
                .unwrap_or(STRENGTH_DEXTERITY_MAX_DEFAULT),
            strength_wisdom_max: raw
                .strength_wisdom_max
                .unwrap_or(STRENGTH_WISDOM_MAX_DEFAULT),
            strength_accuracy_max: raw
                .strength_accuracy_max
                .unwrap_or(STRENGTH_ACCURACY_MAX_DEFAULT),
            accuracy_drive_max: raw.accuracy_drive_max.unwrap_or(ACCURACY_DRIVE_MAX_DEFAULT),
            extra: raw.extra(),
        };
        Ok(inv)
    }
}

impl RawUnitInv {
    /// [`UnitInvExtra`]: каждое поле — строка файла или значение образа ([`UnitInvExtra::IMAGE`]).
    fn extra(&self) -> UnitInvExtra {
        let image = UnitInvExtra::IMAGE;
        UnitInvExtra {
            accuracy_per_turn: self.accuracy_per_turn.unwrap_or(image.accuracy_per_turn),
            dexterity_per_turn: self.dexterity_per_turn.unwrap_or(image.dexterity_per_turn),
            head_hit_prb: self.head_hit_prb.unwrap_or(image.head_hit_prb),
            hands_hit_prb: self.hands_hit_prb.unwrap_or(image.hands_hit_prb),
            legs_hit_prb: self.legs_hit_prb.unwrap_or(image.legs_hit_prb),
            body_hit_prb: self.body_hit_prb.unwrap_or(image.body_hit_prb),
            friendly_death_morale_factor: self
                .friendly_death_morale_factor
                .unwrap_or(image.friendly_death_morale_factor),
            morale_increase_factor: self
                .morale_increase_factor
                .unwrap_or(image.morale_increase_factor),
            react_prb_factor: self.react_prb_factor.unwrap_or(image.react_prb_factor),
            pick_up_mps_per_kg: self.pick_up_mps_per_kg.unwrap_or(image.pick_up_mps_per_kg),
            snapshot_mps_factor: self
                .snapshot_mps_factor
                .unwrap_or(image.snapshot_mps_factor),
            autoshot_mps_factor: self
                .autoshot_mps_factor
                .unwrap_or(image.autoshot_mps_factor),
            explosion_damage_factor: self
                .explosion_damage_factor
                .unwrap_or(image.explosion_damage_factor),
            movepoints_for_swap: self
                .movepoints_for_swap
                .unwrap_or(image.movepoints_for_swap),
            all_visible_when_moves_unlimited: self
                .all_visible_when_moves_unlimited
                .unwrap_or(image.all_visible_when_moves_unlimited),
            money: self.money.unwrap_or(image.money),
            start_money: self.start_money.unwrap_or(image.start_money),
        }
    }
}

fn require<T>(value: Option<T>, key: &'static str) -> Result<T, UnitInvError> {
    value.ok_or(UnitInvError::MissingKey { key })
}

fn number(key: &'static str, value: &str) -> Result<f32, UnitInvError> {
    value.parse().map_err(|_| UnitInvError::NotANumber {
        key,
        value: value.to_owned(),
    })
}

fn integer(key: &'static str, value: &str) -> Result<i32, UnitInvError> {
    value.parse().map_err(|_| UnitInvError::NotANumber {
        key,
        value: value.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 39 непустых строк поставляемого файла в порядке и со значениями файла (замер по
    /// `Scripts/pol/unit_inv.txt`) плюс хвостовая пустая строка — синтетическая фикстура (тесту не
    /// нужен диск) с теми же байтами `name\tvalue`; заодно запись полной формы 39 строк.
    const FIXTURE: &str = "\
dexterity_max\t100\tcomment\r\n\
strength+dexterity_max\t190\tcomment\r\n\
strength+wisdom_max\t220\tcomment\r\n\
strength+accuracy_max\t190\tcomment\r\n\
accuracy+drive_max\t250\tcomment\r\n\
turn_angle_for_1mp\t90.0\tcomment\r\n\
mps_for_pose_change\t7\tcomment\r\n\
hex_cost_factor1\t10.0\r\n\
hex_cost_factor2\t1.2\tcomment\r\n\
hex_cost_factor3\t100.0\r\n\
hex_cost_run_factor\t1.31\tcomment\r\n\
hex_cost_crouch_factor\t2.0\tcomment\r\n\
max_weight_factor\t2.5\tcomment\r\n\
mps_for_turn_strength_factor\t1.5\tcomment\r\n\
mps_for_turn_weight_factor\t1.1\r\n\
accuracy_distance_factor\t1.0\tcomment\r\n\
accuracy_common_factor\t1.0\r\n\
accuracy_unit_factor\t1.2\r\n\
accuracy_ammo_factor\t1.0\r\n\
accuracy_distance_power\t1.1\r\n\
accuracy_weapon_value\t1.01\r\n\
accuracy_weapon_factor\t100.0\r\n\
accuracy_sit_factor\t0.25\tcomment\r\n\
snapshot_accuracy_factor\t2.0\tcomment\r\n\
autoshot_accuracy_factor\t2.5\tcomment\r\n\
accuracy_fall_factor\t1\tcomment\r\n\
grenade_max_bounce\t1\tcomment\r\n\
grenade_throw_factor1\t7\tcomment\r\n\
grenade_throw_factor2\t0.07\r\n\
grenade_throw_factor3\t10\r\n\
grenade_throw_factor4\t10\r\n\
grenade_accuracy_factor\t90\tcomment\r\n\
grenade_distance_factor\t3.3\tcomment\r\n\
accuracy_min_scatter\t0.3\r\n\
accuracy_max_scatter\t0.6\r\n\
movepoints_for_use\t3\r\n\
explosion_damage_base\t70\r\n\
blood\t1\r\n\
all_visible_when_moves_unlimited\t1\r\n\
\r\n";

    fn fixture_load() -> UnitInvLoad {
        build(&parse_rows(FIXTURE.as_bytes()).expect("parse")).expect("build")
    }

    #[test]
    fn all_eleven_movement_keys_read_the_documented_values() {
        let load = fixture_load();
        assert_eq!(load.inv.hex_cost_factor1, 10.0);
        assert_eq!(load.inv.hex_cost_factor2, 1.2);
        assert_eq!(load.inv.hex_cost_factor3, 100.0);
        assert_eq!(load.inv.hex_cost_run_factor, 1.31);
        assert_eq!(load.inv.hex_cost_crouch_factor, 2.0);
        assert_eq!(load.inv.turn_angle_for_1mp, 90.0);
        assert_eq!(load.inv.mps_for_pose_change, 7);
        assert_eq!(load.inv.max_weight_factor, 2.5);
        assert_eq!(load.inv.mps_for_turn_strength_factor, 1.5);
        assert_eq!(load.inv.mps_for_turn_weight_factor, 1.1);
        assert_eq!(load.inv.movepoints_for_use, 3);
    }

    /// 21 ключ точности/гранат/взрыва, доказанные сырыми (без преобразования) полным
    /// дизассемблированием (модульный док).
    /// `grenade_max_bounce` — единственный `i32`; остальные `f32`, включая четыре без десятичной
    /// точки в файле.
    #[test]
    fn all_twenty_one_combat_math_keys_read_the_documented_values() {
        let load = fixture_load();
        assert_eq!(load.inv.accuracy_common_factor, 1.0);
        assert_eq!(load.inv.accuracy_unit_factor, 1.2);
        assert_eq!(load.inv.accuracy_ammo_factor, 1.0);
        assert_eq!(load.inv.accuracy_distance_factor, 1.0);
        assert_eq!(load.inv.accuracy_distance_power, 1.1);
        assert_eq!(load.inv.accuracy_weapon_value, 1.01);
        assert_eq!(load.inv.accuracy_weapon_factor, 100.0);
        assert_eq!(load.inv.accuracy_sit_factor, 0.25);
        assert_eq!(load.inv.snapshot_accuracy_factor, 2.0);
        assert_eq!(load.inv.autoshot_accuracy_factor, 2.5);
        assert_eq!(load.inv.accuracy_fall_factor, 1.0);
        assert_eq!(load.inv.accuracy_min_scatter, 0.3);
        assert_eq!(load.inv.accuracy_max_scatter, 0.6);
        assert_eq!(load.inv.grenade_max_bounce, 1);
        assert_eq!(load.inv.grenade_throw_factor1, 7.0);
        assert_eq!(load.inv.grenade_throw_factor2, 0.07);
        assert_eq!(load.inv.grenade_throw_factor3, 10.0);
        assert_eq!(load.inv.grenade_throw_factor4, 10.0);
        assert_eq!(load.inv.grenade_accuracy_factor, 90.0);
        assert_eq!(load.inv.grenade_distance_factor, 3.3);
        assert_eq!(load.inv.explosion_damage_base, 70.0);
    }

    /// Единственный ключ с восстановленным умолчанием образа: его нет в 39 строках, и загрузка
    /// реального файла обязана дать `10.0`, а не упасть.
    #[test]
    fn damage_fall_off_factor_defaults_to_the_images_own_ten() {
        let load = fixture_load();
        assert_eq!(load.inv.damage_fall_off_factor, 10.0);
        assert_eq!(
            load.inv.damage_fall_off_factor,
            DAMAGE_FALL_OFF_FACTOR_DEFAULT
        );
        // ...а оверлей данных, несущий строку, побеждает умолчание.
        let mut rows = parse_rows(FIXTURE.as_bytes()).expect("parse");
        rows.push(("damage_fall_off_factor".to_owned(), "4.5".to_owned()));
        assert_eq!(build(&rows).expect("build").inv.damage_fall_off_factor, 4.5);
    }

    #[test]
    fn turn_threshold_radians_halves_ninety_degrees_to_pi_over_four() {
        let load = fixture_load();
        let threshold = load.inv.turn_threshold_radians();
        assert!(
            (threshold - std::f32::consts::FRAC_PI_4).abs() < 1e-6,
            "90.0 * (pi/360) must be pi/4 (45 degrees), got {threshold}"
        );
        // Путаница, которую тест ловит: `π/180` дал бы `π/2` (90°).
        assert!(
            (threshold - std::f32::consts::FRAC_PI_2).abs() > 1e-3,
            "threshold must NOT equal pi/180's result (pi/2)"
        );
    }

    // цены посадки/высадки (`dword_703F4C`/`dword_703F50`)

    /// ⛔ КРАСНЕЕТ на реализации, где отсутствие ключа — `MissingKey`: лоадер на поставляемых данных
    /// глобалы цен посадки/высадки не пишет — игра работает со значениями образа.
    #[test]
    fn the_trait_ceilings_read_the_file_and_fall_back_to_the_image() {
        let load = fixture_load();
        let inv = load.inv;
        assert_eq!(
            [
                inv.dexterity_max,
                inv.strength_dexterity_max,
                inv.strength_wisdom_max,
                inv.strength_accuracy_max,
                inv.accuracy_drive_max
            ],
            [100, 190, 220, 190, 250]
        );
        let rows: Vec<_> = parse_rows(FIXTURE.as_bytes())
            .expect("parse")
            .into_iter()
            .filter(|(name, _)| !name.ends_with("_max"))
            .collect();
        let inv = build(&rows).expect("build").inv;
        assert_eq!(inv.strength_dexterity_max, STRENGTH_DEXTERITY_MAX_DEFAULT);
        assert_eq!(inv.accuracy_drive_max, 200);
    }

    #[test]
    fn the_shipment_and_landing_prices_default_to_the_image_eight_when_the_rows_are_absent() {
        // Фикстура — точная копия шипнутого файла: обоих ключей в нём нет.
        let load = fixture_load();
        assert_eq!(
            load.inv.movepoints_for_shipment,
            MOVEPOINTS_FOR_SHIPMENT_DEFAULT
        );
        assert_eq!(
            load.inv.movepoints_for_landing,
            MOVEPOINTS_FOR_LANDING_DEFAULT
        );
        // Байты `.data` по `0x703F4C`/`0x703F50` — `08 00 00 00`: посадка и высадка стоят 8 МП.
        assert_eq!(load.inv.movepoints_for_shipment, 8);
        assert_eq!(load.inv.movepoints_for_landing, 8);
    }

    /// ⛔ КРАСНЕЕТ на реализации, где ключ не читается вовсе (диагностика «ключа нет в данных КДР»
    /// должна разрешаться ОВЕРЛЕЕМ данных, а не игнором в коде): строка файла обязана доехать до
    /// поля.
    #[test]
    fn the_shipment_and_landing_rows_are_read_when_an_overlay_ships_them() {
        let mut rows = parse_rows(FIXTURE.as_bytes()).expect("parse");
        rows.push(("movepoints_for_shipment".to_owned(), "5".to_owned()));
        rows.push(("movepoints_for_landing".to_owned(), "4".to_owned()));
        let load = build(&rows).expect("build");
        assert_eq!(load.inv.movepoints_for_shipment, 5);
        assert_eq!(load.inv.movepoints_for_landing, 4);
    }

    #[test]
    fn a_row_unknown_to_the_original_is_diagnosed_not_dropped_silently() {
        let load = fixture_load();
        assert!(load.unrecognized.is_empty(), "{:?}", load.unrecognized);
        let mut rows = parse_rows(FIXTURE.as_bytes()).expect("parse");
        rows.push(("bogus_key".to_owned(), "1".to_owned()));
        assert_eq!(build(&rows).expect("build").unrecognized, ["bogus_key"]);
    }

    /// Значения образа по адресам записи `sub_531020` (байты `.data`; `.bss` — ноль). Поставляемый
    /// файл несёт из 17 ключей только `all_visible_when_moves_unlimited 1`.
    #[test]
    fn the_seventeen_extra_keys_fall_back_to_the_image_bytes() {
        let image = UnitInvExtra::IMAGE;
        // 0x703EF4/F8 = 14 00 00 00; 0x703EFC/F00/F04/F08 = CDCCCC3D/CDCC4C3E/9A99993E/0000003F.
        assert_eq!(
            (image.accuracy_per_turn, image.dexterity_per_turn),
            (20, 20)
        );
        assert_eq!(f32::from_bits(0x3DCC_CCCD), image.head_hit_prb);
        assert_eq!(f32::from_bits(0x3E4C_CCCD), image.hands_hit_prb);
        assert_eq!(f32::from_bits(0x3E99_999A), image.legs_hit_prb);
        assert_eq!(f32::from_bits(0x3F00_0000), image.body_hit_prb);
        // 0x703F10/14 = 28/0A; 0x703F18/1C/20/24 = 0000C841/0000803F/00002040/0000C03F.
        assert_eq!(image.friendly_death_morale_factor, 40);
        assert_eq!(image.morale_increase_factor, 10);
        assert_eq!(f32::from_bits(0x41C8_0000), image.react_prb_factor);
        assert_eq!(f32::from_bits(0x3F80_0000), image.pick_up_mps_per_kg);
        assert_eq!(f32::from_bits(0x4020_0000), image.snapshot_mps_factor);
        assert_eq!(f32::from_bits(0x3FC0_0000), image.autoshot_mps_factor);
        // 0x70FC44/48 — за сырым концом `.data`: ноль. 0x703F58/5C/60 = 08/01/64.
        assert_eq!(image.explosion_damage_factor, 0.0);
        assert!(!image.all_visible_when_moves_unlimited);
        assert_eq!(image.movepoints_for_swap, 8);
        assert!(image.money);
        assert_eq!(image.start_money, 100);

        let extra = fixture_load().inv.extra;
        assert_eq!(
            extra,
            UnitInvExtra {
                all_visible_when_moves_unlimited: true,
                ..image
            }
        );
    }

    /// ⛔ Краснеет, если хоть один из 17 ключей снова станет константой: каждое поле обязано взять
    /// значение строки файла, отличное от образа.
    #[test]
    fn every_extra_key_is_read_from_the_file() {
        let mut rows = parse_rows(FIXTURE.as_bytes()).expect("parse");
        for (key, value) in [
            ("accuracy_per_turn", "7"),
            ("dexterity_per_turn", "9"),
            ("head_hit_prb", "0.25"),
            ("hands_hit_prb", "0.15"),
            ("legs_hit_prb", "0.05"),
            ("body_hit_prb", "0.55"),
            ("friendly_death_morale_factor", "12"),
            ("morale_increase_factor", "3"),
            ("react_prb_factor", "50.5"),
            ("pick_up_mps_per_kg", "0.5"),
            ("snapshot_mps_factor", "4.0"),
            ("autoshot_mps_factor", "3.0"),
            ("explosion_damage_factor", "0.75"),
            ("movepoints_for_swap", "11"),
            ("all_visible_when_moves_unlimited", "0"),
            ("money", "0"),
            ("start_money", "777"),
        ] {
            rows.push((key.to_owned(), value.to_owned()));
        }
        let load = build(&rows).expect("build");
        assert!(load.unrecognized.is_empty());
        assert_eq!(
            load.inv.extra,
            UnitInvExtra {
                accuracy_per_turn: 7,
                dexterity_per_turn: 9,
                head_hit_prb: 0.25,
                hands_hit_prb: 0.15,
                legs_hit_prb: 0.05,
                body_hit_prb: 0.55,
                friendly_death_morale_factor: 12,
                morale_increase_factor: 3,
                react_prb_factor: 50.5,
                pick_up_mps_per_kg: 0.5,
                snapshot_mps_factor: 4.0,
                autoshot_mps_factor: 3.0,
                explosion_damage_factor: 0.75,
                movepoints_for_swap: 11,
                all_visible_when_moves_unlimited: false,
                money: false,
                start_money: 777,
            }
        );
    }

    /// Флаги — `>> int` и `setne` (`{ДИЗ 0x532276}`, `{ДИЗ 0x5322B8}`): любое ненулевое целое — да.
    #[test]
    fn the_flags_are_any_nonzero_integer() {
        let mut rows = parse_rows(FIXTURE.as_bytes()).expect("parse");
        rows.push(("money".to_owned(), "5".to_owned()));
        assert!(build(&rows).expect("build").inv.extra.money);
    }

    /// Кровь: ключ `blood` ТИПИЗОВАН (гейт декали смерти `sub_546CC0`), шипнутое `1` доезжает до
    /// поля; оверлей может его перекрыть.
    #[test]
    fn the_blood_flag_reads_the_shipped_one_and_takes_an_overlay() {
        let load = fixture_load();
        assert_eq!(load.inv.blood, 1.0);
        let mut rows = parse_rows(FIXTURE.as_bytes()).expect("parse");
        rows.push(("blood".to_owned(), "0".to_owned()));
        assert_eq!(build(&rows).expect("build").inv.blood, 0.0);
    }

    /// `Scripts/pol/unit_inv.txt` «Власти Закона»: нет `grenade_*`, `movepoints_for_use`,
    /// `explosion_damage_base`, `blood` — берутся байты образа, а не отказ всей таблицы.
    #[test]
    fn keys_absent_in_power_of_law_fall_back_to_the_image_defaults() {
        let absent = [
            "grenade_max_bounce",
            "grenade_throw_factor1",
            "grenade_throw_factor2",
            "grenade_throw_factor3",
            "grenade_throw_factor4",
            "grenade_accuracy_factor",
            "grenade_distance_factor",
            "movepoints_for_use",
            "explosion_damage_base",
            "blood",
            "all_visible_when_moves_unlimited",
        ];
        let rows: Vec<_> = parse_rows(FIXTURE.as_bytes())
            .expect("parse")
            .into_iter()
            .filter(|(name, _)| !absent.contains(&name.as_str()))
            .collect();
        let inv = build(&rows).expect("без этих ключей таблица читается").inv;
        assert_eq!(inv.grenade_max_bounce, 0);
        assert_eq!(inv.grenade_throw_factor1, 7.0);
        assert_eq!(inv.grenade_throw_factor2, 0.07);
        assert_eq!(inv.grenade_throw_factor3, 10.0);
        assert_eq!(inv.grenade_throw_factor4, 10.0);
        assert_eq!(inv.grenade_accuracy_factor, 100.0);
        assert_eq!(inv.grenade_distance_factor, 2.0);
        assert_eq!(inv.movepoints_for_use, 3);
        assert_eq!(inv.explosion_damage_base, 70.0);
        assert_eq!(inv.blood, 0.0);
    }

    #[test]
    fn a_missing_required_key_is_a_hard_error() {
        let rows = parse_rows(b"hex_cost_factor1\t10.0\r\n").expect("parse");
        let error = build(&rows).unwrap_err();
        assert_eq!(
            error,
            UnitInvError::MissingKey {
                key: "hex_cost_factor2"
            }
        );
    }

    #[test]
    fn a_line_with_no_value_column_is_malformed() {
        let error = parse_rows(b"hex_cost_factor1\r\n").unwrap_err();
        assert_eq!(
            error,
            UnitInvError::MalformedLine {
                line: 1,
                text: "hex_cost_factor1".to_owned()
            }
        );
    }

    #[test]
    fn a_non_numeric_value_is_reported_by_key_and_value() {
        let rows = vec![("hex_cost_factor1".to_owned(), "not_a_number".to_owned())];
        let error = build(&rows).unwrap_err();
        assert_eq!(
            error,
            UnitInvError::NotANumber {
                key: "hex_cost_factor1",
                value: "not_a_number".to_owned()
            }
        );
    }

    #[test]
    fn blank_lines_including_a_trailing_one_are_not_rows() {
        let rows = parse_rows(FIXTURE.as_bytes()).expect("parse");
        // 39 строк данных в фикстуре (полное число строк поставляемого файла); хвостовая пустая
        // строка ничего не вносит.
        assert_eq!(rows.len(), 39);
    }
}
