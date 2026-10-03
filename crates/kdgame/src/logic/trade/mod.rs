//! Экономика торговли: что торговец держит, сколько стоит вещь и кому больше нельзя стоять за прилавком.
//! **Экрана торговли здесь нет** — виджеты отдельным блоком; модуль останавливается на арифметике и
//! данных.
//!
//! # Одна формула, на которой висит весь блок
//!
//! ```text
//! price = max( trunc( Thing::GetCost() * K ), 1 )
//! ```
//!
//! `K` — число из одной ячейки `Scripts/Logic/traders.txt` на пересечении «строка = предмет» и
//! «столбец = торговец». Ячейка — `"f1;f2;f3;f4"`:
//!
//! | field | meaning | where it is proved |
//! |---|---|---|
//! | 1 | множитель, по которому ИГРОК ПОКУПАЕТ | `sub_57D490` @`0x57D4C7`: `mulss xmm0,[esi+0x20]` |
//! | 2 | множитель, по которому ИГРОК ПРОДАЁТ | `sub_57D420` @`0x57D457`: `mulss xmm0,[esi+0x1c]` |
//! | 3 | вероятность, что предмет вообще есть | `sub_549F40`: `if (rand01() > f3) -> 0` |
//! | 4 | `min-max` сколько | `count = min + randInt(max - min)`, т.е. `[min, max - 1]` |
//!
//! Предмет, ОТСУТСТВУЮЩИЙ в столбце торговца, не «не продаётся»: покупка идёт по `×1.0` (умножения
//! нет вовсе, `0x57D4D9..0x57D4E8`), продажа — по `×0.7` (`0x57D471 mulss xmm0,[0x684b14]`,
//! `[0x684B14]` в PE — `33 33 33 3f`).
//! Оба закреплены золотыми таблицами, снятыми ИСПОЛНЕНИЕМ этих байтов —
//! `crates/kdgame/oracle/EMULATOR-ORACLE.md`, `crates/kdgame/tests/oracle_m8_trade.rs`.
//! **Каждое округление цепочки — усечение к нулю** (`cvttss2si`), не округление; единственный зажим
//! — `max(p, 1)` в хвостах `sub_57D790`/`sub_57D4F0`.
//!
//! # Чем модуль НЕ является: четыре убеждения проекта, не пережившие рекон
//!
//! * **Цены повреждённого предмета нет.** Множителя износа/состояния нет нигде в `Thing::GetCost ->
//!   ×K -> trunc -> max(1)`; все три `GetCost` процитированы в [`cost`], ни одна не читает
//!   состояние.
//! * **Влияния навыка, харизмы или торга на цену нет.** Единственный гейт, зависящий от персонажа,
//!   — [`rank_allows`], он ЗАПРЕЩАЕТ покупку, а не переоценивает.
//! * **Строки `name`/`description` торговца в `traders.txt` — мёртвые данные.** `sub_57D900`
//!   относит их к категории `0`, которую его `switch` не обрабатывает. Текст игры —
//!   `Scripts/pol/locale2.txt` под `traders.<sys_name>.name` / `.description`
//!   (тот же оверлей, что [`super::items::ItemTables::localize`]).
//! * **Пополнения склада не существует.** Фабрика выполняется ровно раз — из `TraderXlsSpawner`
//!   (`sub_54D270`) при посадке тела торговца; ни таймера, ни «прошёл день», ни второго вызова в
//!   образе — поэтому [`assortment`] зовётся
//!   из [`super::spawn_runtime::populate_into_with_difficulty`] и больше нигде.
//!
//! # Что проведено, а что честно нет
//!
//! В живой игре сегодня работают два места, оба внутри [`super::spawn_runtime::populate_into_with_difficulty`]: [`assortment`] (каждому посаженному
//! торговцу катается склад) и [`DeadTraders::blocks`] (вето спавна).
//! Остальное — [`buy_price`], [`sell_price`], [`buy`], [`sell_all`], [`rank_allows`], [`Purse`] —
//! вызывающих не имеет: единственный вызывающий у оригинала — экран торговли, а экранов у порта
//! нет;
//! долг объявлен в `crates/kdgame/oracle/UNWIRED_WAIVERS.md`. [`DeadTraders`] проведён как `killed`
//! в [`super::spawn_runtime::difficulty_respawner_adjust`]: множество НАСТОЯЩЕЕ, место вызова
//! передаёт пустое
//! (у порта нет персистентности состояния уровня); проводка источника позже — смена АРГУМЕНТА, не логики.

use super::carried::Carried;
use super::items::ItemTables;
use super::locale2::Locale2;
use super::rng::Lehmer;
use super::spawn::{Section, SpawnEntry};
use super::table::{Table, TableError};
use super::tables::{load_logic_table, LogicError};
use crate::shell::Assets;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

/// `cvttss2si`: усечение к нулю и ответ «целое неопределённое» `i32::MIN` для всего, что цель не
/// вмещает (включая NaN).
/// `as` в Rust НАСЫЩАЕТ — другая функция ровно на входах, которые пробуют золотые таблицы блока
/// (`ammo_cost.tsv` делит на `basic_quality`: ноль даёт бесконечность, которая обязана лечь в
/// `0x80000000`, а не `i32::MAX`). Тот же помощник приватно в [`super::hack`].
#[must_use]
fn truncate_to_i32(value: f32) -> i32 {
    if (-2_147_483_648.0..2_147_483_648.0).contains(&value) {
        value as i32
    } else {
        i32::MIN
    }
}

/// Десять категорий предметов столбца торговца — `ThingInfo::kind` (`sub_4FB390`, `*(info + 20)`),
/// под которым `sub_57D330` кладёт разобранную ячейку и по которому `sub_57D490`/`sub_57D420` ищут
/// цену. Числа — оригинала, прямо из `switch` `sub_57D330` (`0x57D330`):
/// ключевое слово секции `sub_57D580` (`5..=14`) отображается в бит. ⚠️ Маски — пространство видов
/// ВЕЩИ; `1024` в [`DeadTraders::blocks`] — другое пространство (вид записи спавна) с тем же
/// числом; смешать — сделать сканер не-спавнимым.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TradeCategory {
    /// `weapons`, `sub_57D580` код 5, маска `1`.
    Weapons,
    /// `ammunition`, код 6, маска `2`.
    Ammunition,
    /// `grenades`, код 7, маска `4`.
    Grenades,
    /// `implant`, код 13, маска `8`.
    Implant,
    /// `armour`, код 8, маска `16`.
    Armour,
    /// `medikit`, код 9, маска `32`.
    Medikit,
    /// `keys`, код 14, маска `128`.
    /// **Ни в одном столбце торговца этой секции нет** — читатель знает, данные не используют.
    Keys,
    /// `camera`, код 11, маска `256`.
    Camera,
    /// `shield`, код 12, маска `512`.
    Shield,
    /// `scanner`, код 10, маска `1024`.
    Scanner,
}

impl TradeCategory {
    /// Бит `sub_57D330` для этой секции (`0x57D330`, `switch` по коду `sub_57D580`).
    #[must_use]
    pub const fn kind_mask(self) -> i32 {
        match self {
            TradeCategory::Weapons => 1,
            TradeCategory::Ammunition => 2,
            TradeCategory::Grenades => 4,
            TradeCategory::Implant => 8,
            TradeCategory::Armour => 16,
            TradeCategory::Medikit => 32,
            TradeCategory::Keys => 128,
            TradeCategory::Camera => 256,
            TradeCategory::Shield => 512,
            TradeCategory::Scanner => 1024,
        }
    }

    /// Имя строки, открывающей секцию в `traders.txt`, как пишет `sub_57D580` (`0x57D580`).
    /// `armour`, не `armor`: таблица торговцев расходится с именем файла таблицы предметов,
    /// «исправление» не нашло бы секцию брони.
    #[must_use]
    pub const fn section_row(self) -> &'static str {
        match self {
            TradeCategory::Weapons => "weapons",
            TradeCategory::Ammunition => "ammunition",
            TradeCategory::Grenades => "grenades",
            TradeCategory::Implant => "implant",
            TradeCategory::Armour => "armour",
            TradeCategory::Medikit => "medikit",
            TradeCategory::Keys => "keys",
            TradeCategory::Camera => "camera",
            TradeCategory::Shield => "shield",
            TradeCategory::Scanner => "scanner",
        }
    }

    /// Какой категории принадлежит рабочий предмет — замена `ThingInfo::kind` (`sub_4FB390`,
    /// `0x4FB390`, `*(info + 20)`), по которому `sub_57D490`/`sub_57D420` ищут цену. Здесь это
    /// вариант [`Carried`], которым предмет построен: он и есть слот фабрики оригинала.
    /// `None` для двух вариантов, которых секция торговли не вмещает: [`Carried::Money`] (деньги —
    /// не товар) и [`Carried::Info`] (запись энциклопедии).
    #[must_use]
    pub const fn of_carried(item: &Carried) -> Option<TradeCategory> {
        match item {
            Carried::Weapon { .. } => Some(TradeCategory::Weapons),
            Carried::Ammo { .. } => Some(TradeCategory::Ammunition),
            Carried::Grenade(_) => Some(TradeCategory::Grenades),
            Carried::Implant(_) => Some(TradeCategory::Implant),
            Carried::Armor(_) => Some(TradeCategory::Armour),
            Carried::Medikit { .. } => Some(TradeCategory::Medikit),
            Carried::Key(_) => Some(TradeCategory::Keys),
            Carried::Camera(_) => Some(TradeCategory::Camera),
            Carried::Shield(_) => Some(TradeCategory::Shield),
            Carried::Scanner(_) => Some(TradeCategory::Scanner),
            Carried::Money(_) | Carried::Info { .. } => None,
        }
    }

    /// **Порядок, в котором `sub_54A260` (`0x54A260`) обходит секции, наполняя торговца.** Не
    /// порядок строк файла и не тематическая группировка: буквальный порядок десяти вызовов
    /// `sub_548730(...)` в `0x54A260`, опознанный по строке секции в каждом предикате
    /// (`sub_54A530` = `ammunition`, `sub_54A580` = `armour`, `sub_54AE20` = `weapons`,
    /// `sub_54A860` = `medikit`, `sub_54A7C0` = `implant`, `sub_54A900` = `shield`, `sub_54A5D0` =
    /// `camera`, `sub_54A8B0` = `scanner`, `sub_54A620` = `grenades`, `sub_54A810` = `keys`).
    /// ⚠️ Отчёт рекона угадывал `weapons, ammunition, grenades, armour, medikit, scanner, camera,
    /// shield, implant, keys`; образ говорит иначе, и порядок несущий: каждая секция тянет жребии
    /// из общего потока [`Lehmer`].
    pub const ASSORTMENT_ORDER: [TradeCategory; 10] = [
        TradeCategory::Ammunition,
        TradeCategory::Armour,
        TradeCategory::Weapons,
        TradeCategory::Medikit,
        TradeCategory::Implant,
        TradeCategory::Shield,
        TradeCategory::Camera,
        TradeCategory::Scanner,
        TradeCategory::Grenades,
        TradeCategory::Keys,
    ];

    /// Открывает ли строка свойства `traders.txt` секцию — `sub_54A670` (`0x54A670`), она и
    /// останавливает по-секционный обход [`assortment`].
    /// Десять имён ровно [`Self::ASSORTMENT_ORDER`] (`sub_54A670` пишет `weapons`/`ammunition`
    /// inline, остальные восемь делегирует).
    #[must_use]
    fn is_section_row(name: &str) -> bool {
        TradeCategory::ASSORTMENT_ORDER
            .iter()
            .any(|category| category.section_row() == name)
    }
}

/// Два множителя одной ячейки `traders.txt` — разбирает `sub_57D830` (`0x57D830`), хранит
/// `sub_57D330` (`0x57D330`) в карте по категориям торговца.
/// Поле 1 — [`Self::buy`], поле 2 — [`Self::sell`], с точки зрения игрока; данные согласны
/// независимо:
/// `traders.toru.description` в `Scripts/pol/locale2.txt` читается «Оружие: Продажа - 1.0 / Покупка - 0.5», а все ячейки оружия `toru` — `"1;0.5;0"`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TradeFactors {
    /// Поле 1: по чему торговец ПРОДАЁТ, т.е. что платит игрок. `sub_57D490` читает `[esi+0x20]`.
    pub buy: f32,
    /// Поле 2: по чему торговец ПОКУПАЕТ, т.е. что получает игрок. `sub_57D420` читает `[esi+0x1c]`.
    pub sell: f32,
}

/// Один столбец торговца `traders.txt` как читает `sub_57D900` (`0x57D900`, `TraderInfoReader`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TraderInfo {
    /// Заголовок столбца — имя, на которое ссылается строка `traders` в `Scripts/Spawn/<level>.txt`.
    pub sys_name: String,
    /// `traders.<sys_name>.name` из `Scripts/pol/locale2.txt`, НЕ строка `name` таблицы:
    /// `sub_57D900` строит ровно этот ключ (`"traders." + sys_name + ".name"`), строку таблицы не
    /// читает. Пусто, если ключа в оверлее нет, без запасного — как у
    /// [`super::items::ItemTables::localize`].
    pub name: String,
    /// `traders.<sys_name>.description`, то же правило.
    pub description: String,
    /// Строка `skin` (`sub_57D580` код 1) — `TraderInfo+56`.
    pub skin: String,
    /// Строка `animations` (код 2) — `TraderInfo+68`.
    pub animations: String,
    /// `TraderInfo+80`: байт, на `0` которого `BuyPrice`/`SellPrice` отказывают.
    /// `sub_57D900` пишет литерал `1` до цикла, понизить его может только строка `trade_for` (код
    /// 16), и только если её ячейка — ровно слово `rank` ([`read_rank_flag`]).
    /// **Ни в одном столбце строки `trade_for` нет**, торгуют все 15 торговцев.
    pub trades: bool,
    /// Все строки свойств столбца в порядке файла как `(имя строки, сырая ячейка)` — форма, по
    /// которой ходят и `sub_57D900`, и `sub_548730`.
    /// Сырые, потому что два обхода читают ОДНУ ячейку по-разному: разбор цены берёт два float
    /// (`sub_57D830`), жребий склада — три float и диапазон (`sub_549F40`).
    pub rows: Vec<(String, String)>,
    /// `TraderInfo+84`: карта цен по категориям, ключ `(`[`TradeCategory::kind_mask`]`, sys_name предмета)`.
    /// Только строки, чья ячейка разобралась в два числа: голая `"0"` записи не даёт вовсе — потому
    /// и значит «нет в наличии», а не «бесплатно».
    factors: BTreeMap<(i32, String), TradeFactors>,
}

impl TraderInfo {
    /// Пара для одного предмета или `None`, когда у столбца торговца нет годной ячейки — промах
    /// карты, на котором ветвятся `sub_57D490` и `sub_57D420`.
    #[must_use]
    pub fn factors(&self, category: TradeCategory, sys_name: &str) -> Option<&TradeFactors> {
        self.factors
            .get(&(category.kind_mask(), sys_name.to_owned()))
    }

    /// Строки одной секции в порядке файла — `sub_548730` (`0x548730`): найти строку, открывающую
    /// секцию, и взять каждую следующую до ПУСТОГО имени строки или следующей секции. Отсутствующая
    /// секция (в данных нет `keys`) ничего не даёт, как у оригинала:
    /// его скан заголовка убегает за конец, и цикл посадки не начинается.
    #[must_use]
    pub fn section(&self, category: TradeCategory) -> &[(String, String)] {
        let Some(header) = self
            .rows
            .iter()
            .position(|(name, _)| name == category.section_row())
        else {
            return &[];
        };
        let body = &self.rows[header + 1..];
        let end = body
            .iter()
            .position(|(name, _)| name.is_empty() || TradeCategory::is_section_row(name))
            .unwrap_or(body.len());
        &body[..end]
    }
}

/// Все столбцы торговцев `Scripts/Logic/traders.txt` по заголовку — набор, из которого
/// `TraderInfoReader` (`sub_57D900`, `0x57D900`) заполняет по одному [`TraderInfo`]. Файл
/// ТРАНСПОНИРОВАН (имена свойств вниз по первому столбцу, торговец — столбец),
/// поэтому читается [`Table::parse_transposed`], куда его уже направляет [`super::tables::TRANSPOSED`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TraderTable {
    pub traders: BTreeMap<String, TraderInfo>,
}

impl TraderTable {
    /// ≙ `sub_57D900` (`0x57D900`) на столбец: прочитать всех торговцев из разобранной
    /// транспонированной таблицы и наложить локализованный текст.
    #[must_use]
    pub fn from_table(table: &Table, locale2: &Locale2) -> TraderTable {
        let mut traders = BTreeMap::new();
        for row in table.rows() {
            let sys_name = row.get("sys_name").unwrap_or_default().trim().to_owned();
            if sys_name.is_empty() {
                continue;
            }
            let mut info = TraderInfo {
                name: locale2.field_owned("traders", &sys_name, "name"),
                description: locale2.field_owned("traders", &sys_name, "description"),
                // `sub_57D900` пишет литерал 1 до цикла свойств; изменить его может только строка
                // `trade_for`, а в данных её нет.
                trades: true,
                sys_name: sys_name.clone(),
                ..TraderInfo::default()
            };
            // `sub_57D900` обходит свойства с индекса 1: индекс 0 — строка `sys_name`, значение
            // которой — заголовок столбца, ключ торговца.
            let mut category: Option<TradeCategory> = None;
            for index in 1..table.columns().len() {
                let property = table.columns()[index].trim();
                let cell = row.field(index).unwrap_or_default().trim();
                info.rows.push((property.to_owned(), cell.to_owned()));
                match section_key(property) {
                    // Код 1 / 2: две ссылки на модели.
                    SectionKey::Skin => info.skin = cell.to_owned(),
                    SectionKey::Animations => info.animations = cell.to_owned(),
                    // Коды 5..=14: дальше строки предметов принадлежат этой категории.
                    SectionKey::Section(next) => category = Some(next),
                    // Код 16: `sub_46E370(cell, "rank")`. В данных недостижимо.
                    SectionKey::TradeFor => info.trades = read_rank_flag(cell),
                    // Код 15: строка предмета. Строки до первого заголовка секции (`name`,
                    // `description`) попадают сюда без категории и отбрасываются: у `switch`
                    // `sub_57D330` нет случая для категории 0 — поэтому строка `name` таблицы
                    // мёртвые данные.
                    SectionKey::Item => {
                        if let (Some(category), Some(factors)) = (category, parse_cell(cell)) {
                            info.factors
                                .insert((category.kind_mask(), property.to_owned()), factors);
                        }
                    }
                    // Коды 3 / 4: `sys_name` и `properties` — `switch` оба игнорирует.
                    SectionKey::Ignored => {}
                }
            }
            traders.insert(sys_name, info);
        }
        TraderTable { traders }
    }

    /// Прочитать `Scripts/Logic/traders.txt` через оверлеи ассетов с `Scripts/pol/locale2.txt`
    /// поверх отображаемого текста — пара, которую читает `sub_57D900`.
    ///
    /// # Errors
    /// То, что отвергает [`load_logic_table`].
    pub fn load(assets: &Assets) -> Result<TraderTable, LogicError> {
        let table = load_logic_table(assets, "traders")?;
        Ok(TraderTable::from_table(
            &table,
            &Locale2::load_or_empty(assets),
        ))
    }

    /// То же по сырым байтам CP1251, для тестов и инструментов.
    ///
    /// # Errors
    /// То, что отвергает [`Table::parse_transposed`].
    pub fn parse(name: &str, bytes: &[u8], locale2: &Locale2) -> Result<TraderTable, TableError> {
        Ok(TraderTable::from_table(
            &Table::parse_transposed(name, bytes)?,
            locale2,
        ))
    }

    #[must_use]
    pub fn get(&self, sys_name: &str) -> Option<&TraderInfo> {
        self.traders.get(sys_name)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.traders.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.traders.is_empty()
    }
}

/// Что `sub_57D580` (`0x57D580`) отвечает про имя строки свойства — в форме, нужной `switch`
/// вызывающего, а не сырым числом.
enum SectionKey {
    /// Код 1.
    Skin,
    /// Код 2.
    Animations,
    /// Коды 5..=14 — десять заголовков секций.
    Section(TradeCategory),
    /// Код 15 — всё прочее, т.е. строка предмета.
    Item,
    /// Код 16 — `trade_for`.
    TradeFor,
    /// Коды 3 (`sys_name`) и 4 (`properties`): у `switch` читателя случая для них нет.
    Ignored,
}

/// ≙ `sub_57D580` (`0x57D580`) — цепочка ТОЧНЫХ сравнений строк в порядке: `skin`, `sys_name`,
/// `animations`, затем `properties`, `weapons`, `ammunition`, `grenades`, `armour`, `medikit`,
/// `scanner`, `camera`, `shield`, `implant`, `keys`,
/// и в конце `trade_for` (результат сравнения прибавляется к 15: попадание 16, промах 15).
fn section_key(name: &str) -> SectionKey {
    match name {
        "skin" => SectionKey::Skin,
        "animations" => SectionKey::Animations,
        "sys_name" | "properties" => SectionKey::Ignored,
        "trade_for" => SectionKey::TradeFor,
        other => match TradeCategory::ASSORTMENT_ORDER
            .iter()
            .find(|category| category.section_row() == other)
        {
            Some(&category) => SectionKey::Section(category),
            None => SectionKey::Item,
        },
    }
}

/// ≙ ветка `trade_for` в `sub_57D900`: `*(this + 80) = sub_46E370(cell, "rank")`.
/// `sub_46E370` (`0x46E370`) — `a != b` (сперва неравенство длин, затем `char_traits::compare`),
/// так что флаг — `cell != "rank"`,
/// а строка `trade_for`, чья ячейка буквально слово `rank`, ВЫКЛЮЧАЕТ торговца. В данных
/// недостижимо: строки `trade_for` нет ни в одном столбце, все 15 торговцев хранят литерал `1`,
/// который `sub_57D900` пишет до цикла.
fn read_rank_flag(cell: &str) -> bool {
    cell != "rank"
}

/// ≙ `sub_57D830` (`0x57D830`): `istringstream(cell) >> buy >> ';' >> sell`, и ЗАПИСЬ СОЗДАЁТСЯ,
/// ТОЛЬКО ЕСЛИ ПОТОК ПОСЛЕ ЭТОГО ещё `good()`.
/// Это и есть смысл голой ячейки `"0"`: поле 1 читается `0`, извлечение `;` упирается в конец ввода
/// и ставит `failbit`,
/// второй float не читается, `good()` ложно, `sub_57D330` не хранит ничего. Ячейка ровно с двумя
/// полями (`"2;0.6"`) отбрасывается по той же причине: чтение последнего числа ставит `eofbit`, и
/// `good()` ложно. В данных двухполевых ячеек нет — важно лишь оверлею.
/// Пара `0.7f`/`1.0f`, которой `sub_57D330` инициализирует слоты (`0x57D33D`/`0x57D344`), МЁРТВА:
/// `sub_57D830` безусловно переписывает оба `-1.0f` до разбора, а при провале разбора запись не
/// пишется вовсе.
fn parse_cell(cell: &str) -> Option<TradeFactors> {
    let mut stream = Stream::new(cell);
    let buy = stream.f32()?;
    stream.separator();
    let sell = stream.f32()?;
    stream.good().then_some(TradeFactors { buy, sell })
}

/// Сколько штук одного предмета у торговца — ≙ `sub_549F40` (`0x549F40`).
///
/// ```text
/// if cell == "0": return 0                       # exact string compare, no RNG drawn
/// stream >> f1 >> ';' >> f2 >> ';' >> f3 >> ';'
/// if rand01() > f3: return 0                     # sub_510BE0, ALWAYS drawn once
/// min = 1; max = 0
/// if stream.good():
///     stream >> min >> '-'
///     if stream.good(): stream >> max
///     if max - min < 0: return min
/// if max - min != 0: return min + randInt(max - min)     # sub_510C20 -> [0, n-1]
/// return min
/// ```
///
/// Три следствия (в каждом правдоподобная переписка расходится):
/// * **Верхняя граница не достигается.** `sub_510C20(n)` строит на стеке `{0, n - 1, n - 1}`:
///   жребий `[0, n - 1]`, счёт `[min, max - 1]`. `"1-2"` всегда значит ровно один.
/// * **Ячейка без диапазона даёт ОДИН**, не ноль: `min` стартует с `1`, `max` с `0`, тест `good()`
///   падает (чтение `f3` в конце ввода поставило `eofbit`), и провал возвращает `min`.
/// * **Жребий вероятности бросается и при нулевой вероятности**: строка `"…;0"` всё равно стоит
///   общему потоку один настоящий бросок. Сравнение СТРОГОЕ (`rand01() > f3`), а `rand01` порта
///   замкнут на `1.0` ([`Lehmer::next_f32`]),
///   так что `f3 == 1` в наличии всегда, а `f3 == 0` — только при точном нуле.
///
/// ОТСТУПЛЕНИЕ: оригинал читает все три float в ОДИН слот стека, поэтому ячейка с неразобравшимся
/// ПЕРВЫМ полем оставляет слот неинициализированным и сравнение читает мусор стека; порт стартует
/// слот с `0.0`.
/// Поведение «значение не меняется при провале извлечения» у двух поздних чтений воспроизведено
/// (ячейка `"2;0.6"` даёт вероятность `0.6`, не ноль) — оно определено и достижимо.
#[must_use]
pub fn stock_count(cell: &str, rng: &mut Lehmer) -> u32 {
    if cell == "0" {
        return 0;
    }
    let mut stream = Stream::new(cell);
    // Один слот, три чтения: провал чтения оставляет прежнее значение.
    let mut probability = 0.0_f32;
    for _ in 0..3 {
        if let Some(value) = stream.f32() {
            probability = value;
        }
        stream.separator();
    }
    if rng.next_f32() > probability {
        return 0;
    }
    let mut min = 1_i32;
    let mut max = 0_i32;
    // `v9` в псевдокоде — место, где небрежная перепись ошибается: на ветке с прочитанным
    // диапазоном это `max - min`, а там, где диапазона НЕТ, — сам `max`, т.е. нетронутый `0`. `max - min` для обеих заставляет ячейку без диапазона просить жребий ниже `-1`,
    // что как беззнаковый диапазон не кончается.
    let span;
    if stream.good() {
        if let Some(value) = stream.i32() {
            min = value;
        }
        stream.separator();
        if stream.good() {
            if let Some(value) = stream.i32() {
                max = value;
            }
        }
        span = max - min;
        if span < 0 {
            return min.max(0) as u32;
        }
    } else {
        span = max;
    }
    if span != 0 {
        // `min` не может быть отрицательным без отрицательного `span`, но приведение защищено:
        // завёрнутый счёт посадил бы миллиарды предметов.
        return (min + rng.next_below(span as u32) as i32).max(0) as u32;
    }
    min.max(0) as u32
}

/// Одна строка склада торговца: имя предмета, секция и сколько выкатил [`stock_count`].
/// Оригинал создаёт `count` ОТДЕЛЬНЫХ `Thing` (внутренний `do/while` `sub_548730`); здесь кратность
/// — число, потому что копии неразличимы:
/// каждая строится из той же строки с одним заполнением по умолчанию (полная пачка патронов, пустое
/// оружие; см. [`assortment`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockEntry {
    pub category: TradeCategory,
    pub sys_name: String,
    pub count: u32,
}

/// Выкатить весь ассортимент торговца ≙ `sub_54A260` (`0x54A260`) поверх `sub_548730` (`0x548730`).
/// Десять секций в порядке [`TradeCategory::ASSORTMENT_ORDER`], каждая по строкам файла, строка
/// тратит [`stock_count`] жребиев из `rng`.
/// Строки с нулём отбрасываются, а не хранятся со счётом `0`: оригинал для них объекта не создаёт.
/// **Какими вещи создаются и почему здесь только имена.** Десять фабрик (`sub_549970`,
/// `sub_549990`, …) строят ПУСТОЙ предмет: патроны со счётом `0`, который `sub_5348D0` потом
/// дозаполняет до `basic_quality` — ПОЛНАЯ пачка,
/// и оружие с пустым именем магазина и нулём патронов, т.е. незаряженное. Патроны торговца стоят
/// полные `basic_cost`, оружие — свои, без начинки. Разрешение имён в [`Carried`] требует
/// [`ItemTables`], которых у пути спавна нет, поэтому это отдельный шаг,
/// как [`super::loadout::equip`] отдельно от размещения. **Пополнения нет никогда** — один вызов, в
/// момент посадки тела.
#[must_use]
pub fn assortment(trader: &TraderInfo, rng: &mut Lehmer) -> Vec<StockEntry> {
    let mut stock = Vec::new();
    for category in TradeCategory::ASSORTMENT_ORDER {
        for (sys_name, cell) in trader.section(category) {
            let count = stock_count(cell, rng);
            if count != 0 {
                stock.push(StockEntry {
                    category,
                    sys_name: sys_name.clone(),
                    count,
                });
            }
        }
    }
    stock
}

/// `Thing::GetCost()` — слот 4 vtable (`+0x10`), все три реализации:
///
/// ```text
/// BaseThing::GetCost    0x537A50   mov eax,[ecx+0x10]; mov eax,[eax+0x18]; ret
///                                  -> info.basic_cost
///
/// AmmoThing::GetCost    0x537A20   count = [ecx+0x18]; cost = [info+0x18]; cap = [info+0x78]
///                                  cvtdq2ps x3; mulss; divss; cvttss2si
///                                  -> trunc(basic_cost * count / basic_quality)
///
/// WeaponThing::GetCost  0x537A60   magazine = [ecx+0x18]
///                                  if magazine == 0: -> basic_cost
///                                  -> basic_cost + magazine->GetCost()   (the same slot, again)
/// ```
///
/// **`basic_cost` в строке `ammunition.txt` — цена ПОЛНОЙ пачки**, неполная стоит свою долю с
/// усечением: один `standart_shell` из пачки в 30 при цене 25 — `trunc(25 * 1 / 30) == 0`, и только
/// `max(p, 1)` в [`buy_price`]/[`sell_price`] поднимает его с нуля.
/// **Заряженное оружие стоит свою цену плюс цену магазина**, рекурсивно через тот же слот.
/// `AmmoThing::GetCost` закреплена бит в бит золотой таблицей `ammo_cost.tsv`; две другие — три и
/// восемь инструкций целочисленной работы без округления.
///
/// Два суждения порта:
/// * [`Carried::Ammo`] без счёта = «как построила фабрика», т.е. полная пачка
///   ([`super::items::AmmoInfo::stack_cap`]) — то, что пишет `sub_5348D0`;
/// * [`Carried::Weapon`] с названным патроном, но без счёта = полный магазин
///   ([`super::items::WeaponInfo::magazine_capacity`]) — зажим `sub_53BCF0` при присоединении
///   магазина. Ни то, ни другое — не восстановленный факт о самом счёте.
///
/// [`Carried::Key`] строки таблицы не имеет вовсе (см. [`Carried::sys_name`]) и отвечает `0`, как и
/// всё, чьего имени таблицы больше не несут: оригинал читал бы через нулевой `ThingInfo`,
/// воспроизводить это не стоит.
#[must_use]
pub fn cost(item: &Carried, tables: &ItemTables) -> i32 {
    match item {
        // `AmmoThing::GetCost`, 0x537A20.
        Carried::Ammo { ammo, count } => {
            let Some(info) = tables.ammunition.get(ammo.as_str()) else {
                return 0;
            };
            ammo_cost(
                info.common.basic_cost,
                count.unwrap_or_else(|| info.stack_cap()),
                info.stack_cap(),
            )
        }
        // `WeaponThing::GetCost`, 0x537A60: ствол плюс то, что в нём.
        Carried::Weapon {
            weapon,
            ammo,
            rounds,
        } => {
            let Some(info) = tables.weapons.get(weapon.as_str()) else {
                return 0;
            };
            let magazine = ammo
                .as_ref()
                .and_then(|name| tables.ammunition.get(name.as_str()))
                .map_or(0, |shell| {
                    ammo_cost(
                        shell.common.basic_cost,
                        rounds.unwrap_or_else(|| info.magazine_capacity()),
                        shell.stack_cap(),
                    )
                });
            info.common.basic_cost + magazine
        }
        // `BaseThing::GetCost`, 0x537A50, для всего прочего.
        _ => item
            .sys_name()
            .and_then(|name| tables.common(name))
            .map_or(0, |common| common.basic_cost),
    }
}

/// Арифметическая половина `AmmoThing::GetCost` (`0x537A20`), вынесенная, чтобы золотая таблица
/// держала её напрямую: три `cvtdq2ps`, один `mulss`, один `divss`, один `cvttss2si`. Все шаги
/// одинарной точности, как у оригинала (в `f64` разошлось бы,
/// как только `basic_cost * count` перевалит 2^24). `basic_quality` нуль даёт деление на ноль,
/// усечение бесконечности — `i32::MIN`, поэтому [`truncate_to_i32`] написана буквально, а не
/// насыщающим приведением Rust.
#[must_use]
pub fn ammo_cost(basic_cost: i32, count: i32, basic_quality: i32) -> i32 {
    let scaled = basic_cost as f32 * count as f32;
    truncate_to_i32(scaled / basic_quality as f32)
}

/// Хвост `sub_57D490` (`0x57D490`) — цена ПОКУПКИ игроком до зажима `max(p, 1)`.
/// Две точки входа, обе закреплены золотой таблицей `trade_buy_factor.tsv`:
///
/// ```text
/// 0x57D4BF  movd xmm0,eax / cvtdq2ps      ; the base price the vtable call returned
/// 0x57D4C7  mulss xmm0,[esi+0x20]         ; field 1 of the cell
/// 0x57D4CE  cvttss2si eax,xmm0            ; hit branch
///
/// 0x57D4D9  movd xmm0,eax / cvtdq2ps      ; miss branch -- there is NO multiply here at all,
/// 0x57D4E2  cvttss2si eax,xmm0            ; which is exactly ×1.0
/// ```
///
/// Ветка промаха — не «умножить на единицу по умолчанию»: инструкции нет. Это круг через `f32` и
/// обратно, НЕ тождественный на больших целых (`2^24 + 1` возвращается как `2^24`). Таких цен в
/// данных нет, таблица всё равно зондирует.
#[must_use]
pub fn buy_factor_apply(base: i32, factor: Option<f32>) -> i32 {
    match factor {
        Some(factor) => truncate_to_i32(base as f32 * factor),
        None => truncate_to_i32(base as f32),
    }
}

/// Хвост `sub_57D420` (`0x57D420`) — цена ПРОДАЖИ игроком до зажима `max(p, 1)`.
///
/// ```text
/// 0x57D44F  movd xmm0,eax / cvtdq2ps
/// 0x57D457  mulss xmm0,[esi+0x1c]         ; field 2 of the cell
/// 0x57D45E  cvttss2si eax,xmm0
///
/// 0x57D469  movd xmm0,eax / cvtdq2ps      ; miss branch
/// 0x57D471  mulss xmm0,[0x684b14]         ; ...and here the multiply IS present: 0.7f
/// 0x57D47B  cvttss2si eax,xmm0
/// ```
///
/// Асимметрия — суть: предмет, которого нет в столбце торговца, ПОКУПАЕТСЯ у игрока за семь десятых
/// цены и ПРОДАЁТСЯ игроку по полной. `[0x684B14]` несёт `33 33 33 3f` в образе, золотая таблица
/// доказывает это ИСПОЛНЕНИЕМ ветки, а не чтением байтов.
#[must_use]
pub fn sell_factor_apply(base: i32, factor: Option<f32>) -> i32 {
    truncate_to_i32(base as f32 * factor.unwrap_or(DEFAULT_SELL_FACTOR))
}

/// `[0x684B14]` — множитель, на который `sub_57D420` падает для предмета вне столбца торговца:
/// битовый шаблон `0x3F333333` = `0.7f`.
/// Сосед `[0x684B18]` — `0.95f` и к торговле не относится.
pub const DEFAULT_SELL_FACTOR: f32 = f32::from_bits(0x3F33_3333);

/// Пол цены, которым кончаются `sub_57D790` (`0x57D790`) и `sub_57D4F0` (`0x57D4F0`): `v5 = &a2; if
/// (v4 <= 1) v5 = &v7; v7 = 1; return *v5` — всё не выше единицы — единица. Пол на КАЖДЫЙ предмет,
/// не на сделку: [`sell_all`] суммирует уже зажатые цены.
pub const MINIMUM_PRICE: i32 = 1;

/// ≙ `sub_57D790` (`0x57D790`): что игрок ПЛАТИТ этому торговцу за одну вещь.
///
/// ```text
/// if !trader.trades: return 0                  # the +80 byte, before anything else
/// factors = trader.factors[thing.kind][thing.sys_name]
/// p = trunc(thing.GetCost() * (factors ? field1 : 1.0))
/// return max(p, 1)
/// ```
///
/// Гейт возвращает голый `0` и НЕ проходит зажим: не торгующий торговец оценивает всё в ничто, а не
/// в единицу.
#[must_use]
pub fn buy_price(trader: &TraderInfo, item: &Carried, tables: &ItemTables) -> i32 {
    if !trader.trades {
        return 0;
    }
    let factor = TradeCategory::of_carried(item)
        .zip(item.sys_name())
        .and_then(|(category, name)| trader.factors(category, name))
        .map(|factors| factors.buy);
    buy_factor_apply(cost(item, tables), factor).max(MINIMUM_PRICE)
}

/// ≙ `sub_57D4F0` (`0x57D4F0`): что этот торговец ПЛАТИТ игроку за одну вещь.
/// Тот же скелет, что [`buy_price`], с полем 2 и запасом `0.7f` вместо поля 1 и без запаса.
#[must_use]
pub fn sell_price(trader: &TraderInfo, item: &Carried, tables: &ItemTables) -> i32 {
    if !trader.trades {
        return 0;
    }
    let factor = TradeCategory::of_carried(item)
        .zip(item.sys_name())
        .and_then(|(category, name)| trader.factors(category, name))
        .map(|factors| factors.sell);
    sell_factor_apply(cost(item, tables), factor).max(MINIMUM_PRICE)
}

/// ≙ `sub_5882C0` (`0x5882C0`): может ли отряд игрока вообще это купить.
/// `thing->GetInfo()->min_rank (ThingInfo+4) <= rank`, `rank` читается у сущности `"player"`
/// (`sub_5166A0`). **Это гейт, а не скидка**: нигде ничто не переоценивает по рангу, навыку или
/// харизме.
/// Когда сущности `player` в мире нет, оригинал сравнивает с `0xFFFF`, т.е. разрешает всё; `None`
/// воспроизводит это, а не принимает ранг за ноль (это запретило бы всё).
#[must_use]
pub fn rank_allows(min_rank: i32, player_rank: Option<i32>) -> bool {
    min_rank <= player_rank.unwrap_or(0xFFFF)
}

/// Деньги отряда — ОДИН глобальный `int` (`dword_70FBAC`), а не кошелёк на тело (поэтому виджет
/// экрана называется `hero_money`, а не `<name>_money`).
///
/// | part | original |
/// |---|---|
/// | getter | `sub_52BCE0` (`0x52BCE0`): `byte_703F5C ? *this : 0x40000000` |
/// | setter | `sub_52F9E0` (`0x52F9E0`): `if (byte_703F5C) *this = value;` else nothing |
/// | singleton | `sub_52BAD0` (`0x52BAD0`) |
/// | start | `dword_703F60` = **100**, read out of the shipped PE |
/// | switch | `byte_703F5C` = **1**, read out of the shipped PE |
///
/// Оба умолчания из `.data` и остаются там: их перезаписали бы строки `money`/`start_money` в
/// `Scripts/pol/unit_inv.txt`, которых в данных нет.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Purse {
    amount: i32,
    /// `byte_703F5C`. Выключен — геттер отвечает [`Purse::DISABLED_AMOUNT`], сеттер ничего не
    /// делает («деньги не считаются»).
    /// В данных ВКЛЮЧЁН.
    enabled: bool,
}

impl Purse {
    /// `dword_703F60`: с чем отряд стартует.
    pub const START: i32 = 100;
    /// `0x40000000` — ответ `sub_52BCE0` при выключенных деньгах: чуть больше миллиарда — так здесь
    /// пишется «можно купить что угодно».
    pub const DISABLED_AMOUNT: i32 = 0x4000_0000;

    /// Кошелёк с умолчаниями данных: [`Self::START`], счёт включён — состояние, которое отдаёт
    /// синглтон `sub_52BAD0` (`0x52BAD0`) после ленивой инициализации из `.data`.
    #[must_use]
    pub fn new() -> Purse {
        Purse {
            amount: Purse::START,
            enabled: true,
        }
    }

    /// То же с заданным переключателем `byte_703F5C` — для оверлея данных с `unit_inv.txt::money`.
    #[must_use]
    pub fn with_switch(amount: i32, enabled: bool) -> Purse {
        Purse { amount, enabled }
    }

    /// ≙ `sub_52BCE0` (`0x52BCE0`).
    #[must_use]
    pub fn amount(&self) -> i32 {
        if self.enabled {
            self.amount
        } else {
            Purse::DISABLED_AMOUNT
        }
    }

    /// ≙ `sub_52F9E0` (`0x52F9E0`) — no-op при выключенном переключателе: так режим «деньги не
    /// считаются» работает без второго пути кода в каждом месте вызова.
    pub fn set(&mut self, value: i32) {
        if self.enabled {
            self.amount = value;
        }
    }

    /// Снять кошелёк в сериализуемый снимок — кусок `logic_money` (`sub_52BAD0`): оба поля,
    /// `amount` «сырым» (без пересчёта [`Self::DISABLED_AMOUNT`]), переключатель рядом.
    #[must_use]
    pub fn saved(&self) -> crate::logic::saves::SavePurse {
        crate::logic::saves::SavePurse {
            amount: self.amount,
            enabled: self.enabled,
        }
    }

    /// Перезаписать кошелёк из сейва — тихая запись обоих полей, как кусок лоада оригинала.
    pub fn apply_saved(&mut self, saved: &crate::logic::saves::SavePurse) {
        self.amount = saved.amount;
        self.enabled = saved.enabled;
    }
}

impl Default for Purse {
    fn default() -> Self {
        Purse::new()
    }
}

/// Почему `sub_5888C0` (`0x5888C0`) отказала в покупке, в порядке её гейтов; вариант несёт
/// строковый ключ, который она шлёт, и звук (`sub_558BF0(26)` = `logic_denied`; играет вызывающий —
/// `GameScene::trade_buy` → [`crate::logic::logic_sounds::CUE_LOGIC_DENIED`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuyRefusal {
    /// Гейт 1: [`rank_allows`] сказал нет. Показывает `no_rank`, играет `sub_558BF0(26)`.
    Rank,
    /// Гейт 2: в кошельке меньше цены. Показывает `no_money`, тот же звук.
    Money,
}

/// ≙ `sub_5888C0` (`0x5888C0`): купить одну вещь.
///
/// ```text
/// if !RankGate(thing):  "no_rank",  sound 26, refuse
/// price = BuyPrice(trader, thing)
/// if Money() < price:   "no_money", sound 26, refuse
/// move the thing to the player
/// SetMoney( Money() - BuyPrice(trader, thing) )      # the price is computed a SECOND time
/// ```
///
/// Двойное вычисление воспроизведено по построению (оба вызова идут через чистую [`buy_price`]);
/// названо, чтобы читатель не принял его за упрощение порта. Перенос вещи — дело вызывающего:
/// функция возвращает цену, потому что ни один модуль `logic/` не владеет обоими инвентарями.
///
/// # Errors
/// [`BuyRefusal`], кошелёк и всё прочее не изменены.
pub fn buy(
    purse: &mut Purse,
    trader: &TraderInfo,
    item: &Carried,
    tables: &ItemTables,
    min_rank: i32,
    player_rank: Option<i32>,
) -> Result<i32, BuyRefusal> {
    if !rank_allows(min_rank, player_rank) {
        return Err(BuyRefusal::Rank);
    }
    let price = buy_price(trader, item, tables);
    if purse.amount() < price {
        return Err(BuyRefusal::Money);
    }
    purse.set(purse.amount() - price);
    Ok(price)
}

/// ≙ `sub_588B00` (`0x588B00`) поверх `sub_5875E0` (`0x5875E0`): продать всё, что лежит в зоне рынка, разом.
/// Итог — `Σ sell_price(item)`: каждый предмет зажат [`MINIMUM_PRICE`] отдельно, СУММА повторно не
/// зажимается
/// (десять никчёмных стоят десять, а не один). `sub_588B00` затем играет `sub_558BF0(22)`
/// (`sell_to_trader`), если зона не пуста, и отдаёт вещи торговцу (звук — вызывающий:
/// `GameScene::trade_sell` → [`crate::logic::logic_sounds::CUE_SELL_TO_TRADER`]).
#[must_use]
pub fn sell_all(
    purse: &mut Purse,
    trader: &TraderInfo,
    items: &[Carried],
    tables: &ItemTables,
) -> i32 {
    let total: i32 = items
        .iter()
        .map(|item| sell_price(trader, item, tables))
        .sum();
    purse.set(purse.amount() + total);
    total
}

/// Радиус `RadiusHeroScroller` — насколько близко к прилавку надо стоять, чтобы попасть в список
/// бойцов экрана торговли.
/// **[ДАН]** образ несёт `dword_710C18 = 1084227584 = 0x40A00000` = ровно `5.0f`, и визитор
/// торговца `sub_572110` (`0x572110`)
/// заполняет скроллер ПОЗИЦИЕЙ ТОРГОВЦА и этим числом ⇒ кнопки `prev_hero`/`next_hero` листают
/// только стоящих внутри шара вокруг прилавка. Записано битами, а не литералом `5.0`, как [`DEFAULT_SELL_FACTOR`]: видно, что это ИМЕННО эти четыре байта образа.
pub const HERO_SCROLLER_RADIUS: f32 = f32::from_bits(0x40A0_0000);

/// Попал ли боец в шар [`HERO_SCROLLER_RADIUS`] вокруг торговца.
/// **Доказано дизассемблером:** центр — позиция торговца, радиус — `dword_710C18` (`sub_572110`,
/// `0x572110`).
/// **Вывод:** тело `RadiusHeroScroller` НЕ прочитано, взято обычное трёхмерное евклидово расстояние
/// с нестрогим сравнением; плоское (`x`/`y`) дало бы другой ответ для бойца этажом выше, какой из
/// двух у оригинала — не установлено.
#[must_use]
pub fn within_hero_radius(trader: [f32; 3], hero: [f32; 3]) -> bool {
    let squared: f32 = (0..3).map(|axis| (trader[axis] - hero[axis]).powi(2)).sum();
    squared <= HERO_SCROLLER_RADIUS * HERO_SCROLLER_RADIUS
}

/// Кнопки `prev_hero`/`next_hero` экрана торговли — шаг по `RadiusHeroScroller`, который
/// `sub_572110` (`0x572110`) завёл позицией торговца и радиусом `dword_710C18`: следующий
/// (предыдущий) боец в списке `heroes`, с заворотом.
/// `heroes` — уже отфильтрованный [`within_hero_radius`] список; порядок задаёт вызывающий.
/// `current` вне списка (или `None`) — «выделен кто-то, кого скроллер не показывает» — возвращается
/// первый элемент, а не `None`: у скроллера всегда есть текущая позиция внутри его списка.
/// `None` только на пустом списке — листать нечего, выделение не трогается. ⚠️ Заворот — то же
/// решение, что для `GameScene::trade_page`, и он **не доказан**: тела скроллера в корпусе нет;
/// клампинг выглядел бы так же на всех списках длиной 1.
#[must_use]
pub fn scroll_hero(heroes: &[usize], current: Option<usize>, forward: bool) -> Option<usize> {
    let len = heroes.len();
    if len == 0 {
        return None;
    }
    let Some(position) = current.and_then(|body| heroes.iter().position(|&hero| hero == body))
    else {
        return heroes.first().copied();
    };
    let next = if forward {
        (position + 1) % len
    } else {
        (position + len - 1) % len
    };
    heroes.get(next).copied()
}

/// Имена торговцев, убитых на какой-либо карте, — `DeadListImp1<IsTraderCondition>`, синглтон
/// `dword_710E94` (`sub_579300`).
/// `std::set<std::string>` по `+12`: `sub_579670` (`0x579670`, слот 2 наблюдателя смерти) вставляет
/// имя погибшей сущности,
/// `sub_578F70` (`0x578F70`, слот 4) отвечает, есть ли имя, `sub_5797F0` (слот 3) сериализует в
/// кусок сейва `level_traders_dead_list`. **Живёт столько же, сколько GameLogic, а не карта** — так
/// «торговцы помнят, что умерли» верно через смену уровня.
/// Что его очищает (`sub_579D50`, колбэк наблюдателя, отправитель не найден), НЕ УСТАНОВЛЕНО и
/// здесь не угадывается.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeadTraders {
    names: BTreeSet<String>,
}

impl DeadTraders {
    /// Вид записи спавна, который `TraderXlsSpawner` (`sub_54D270`, `v57 = 1024`) штампует на
    /// торговце, и маска, с которой `sub_50C4C0` строит `DoNotSpawnKilledEntityRule`.
    /// ⚠️ То же число, что у [`TradeCategory::Scanner`], и совсем другое пространство: здесь вид
    /// сущности/спавна, там `ThingInfo::kind`.
    pub const TRADERS_SPAWN_KIND: i32 = 1024;

    /// Пустой список — никто не умирал: состояние синглтона `sub_579300` (`0x579300`) до
    /// срабатывания любого наблюдателя смерти.
    #[must_use]
    pub fn new() -> DeadTraders {
        DeadTraders::default()
    }

    /// ≙ `sub_579670` (`0x579670`): запомнить, что сущность умерла; вставка уже стоящего имени —
    /// no-op, как `std::set::insert`.
    pub fn record_death(&mut self, name: &str) {
        self.names.insert(name.to_owned());
    }

    /// ≙ `sub_578F70` (`0x578F70`), `Contains` списка.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.names.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// ≙ `GameLogicDetail::DoNotSpawnKilledEntityRule` (`sub_50E6C0`, `0x50E6C0`):
    ///
    /// ```c
    /// return *a2 == *(this + 8)                        // the record's kind == 1024
    ///     && (*(**(this + 4) + 16))(*(this + 4), a2);   // deadList->Contains(entry)
    /// ```
    ///
    /// `true` — «эту запись не сажать вовсе». Проверка kind ограничивает правило секцией `traders`:
    /// та же цепочка несёт копию с маской `256` для героев и отдельное правило для техники.
    #[must_use]
    pub fn blocks(&self, entry: &SpawnEntry) -> bool {
        entry.section == Section::Traders && self.contains(&entry.people)
    }
}

/// Минимальная замена `basic_istringstream`, на котором идут все три разборщика ячеек блока;
/// моделирует два поведения флагов, от которых зависит их поток управления: `good()` (ложно, как
/// только поставлен `eofbit` ИЛИ `failbit`) и «провалившееся извлечение оставляет приёмник
/// нетронутым».
/// Намеренно не общий парсер: `>>` на числе пропускает ведущие пробелы, берёт наибольший числовой
/// префикс и ставит `eofbit`, дойдя до конца ввода, — разница между ячейкой со складским диапазоном
/// и без.
struct Stream<'a> {
    rest: &'a str,
    eof: bool,
    fail: bool,
}

impl<'a> Stream<'a> {
    fn new(text: &'a str) -> Stream<'a> {
        Stream {
            rest: text,
            eof: false,
            fail: false,
        }
    }

    /// `ios_base::good()`: ни `eofbit`, ни `failbit`, ни `badbit`.
    fn good(&self) -> bool {
        !self.eof && !self.fail
    }

    /// `operator>>(char&)` — `_M_formatted_get` в псевдокоде: пропустить пробелы, взять один символ.
    /// Значение не используется ни одним вызывающим блока (это `;` или `-`), важно лишь влияние на
    /// флаги.
    fn separator(&mut self) {
        if !self.good() {
            return;
        }
        self.rest = self.rest.trim_start();
        let mut chars = self.rest.chars();
        match chars.next() {
            // Взятие ПОСЛЕДНЕГО символа `eofbit` не ставит: форматированное извлечение символа
            // ставит его только при попытке читать за концом — проблема следующего извлечения.
            Some(_) => self.rest = chars.as_str(),
            None => {
                self.eof = true;
                self.fail = true;
            }
        }
    }

    /// Наибольший числовой префикс или `None` (с `failbit`), если его нет.
    fn token(&mut self) -> Option<&'a str> {
        if !self.good() {
            return None;
        }
        self.rest = self.rest.trim_start();
        let bytes = self.rest.as_bytes();
        let mut end = 0;
        if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
            end += 1;
        }
        while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b'.') {
            end += 1;
        }
        let (token, rest) = self.rest.split_at(end);
        if token.is_empty() || token == "+" || token == "-" {
            self.fail = true;
            if rest.is_empty() {
                self.eof = true;
            }
            return None;
        }
        self.rest = rest;
        if rest.is_empty() {
            self.eof = true;
        }
        Some(token)
    }

    fn f32(&mut self) -> Option<f32> {
        let token = self.token()?;
        match token.parse::<f32>() {
            Ok(value) => Some(value),
            Err(_) => {
                self.fail = true;
                None
            }
        }
    }

    /// `operator>>(int&)`: целое останавливается на первой не-цифре, `"1.5"` читается как `1` и
    /// оставляет `".5"`; поэтому берётся числовой токен и затем его целый префикс, а не весь токен.
    fn i32(&mut self) -> Option<i32> {
        if !self.good() {
            return None;
        }
        self.rest = self.rest.trim_start();
        let bytes = self.rest.as_bytes();
        let mut end = 0;
        if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
            end += 1;
        }
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        let (token, rest) = self.rest.split_at(end);
        if token.is_empty() || token == "+" || token == "-" {
            self.fail = true;
            if rest.is_empty() {
                self.eof = true;
            }
            return None;
        }
        self.rest = rest;
        if rest.is_empty() {
            self.eof = true;
        }
        match token.parse::<i32>() {
            Ok(value) => Some(value),
            Err(_) => {
                self.fail = true;
                None
            }
        }
    }
}
