//! Где на загрузочной полосе стоит каждая фаза: `Scripts/loadprogress.txt` + `Scripts/progress.txt`.
//!
//! Это ЯДРО прогресса и ничего больше: чистая арифметика и два читателя данных. Сам экран
//! (фон, заливка, текст) — `shell::loading_screen`, проводка эмиссий по шагам загрузчика —
//! `level::scene`. Разбор оригинала: `docs/audit/recon-level-load-phases.md` (первая половина),
//! `docs/audit/recon-logic-load-progress.md` (вторая), спека `docs/superpowers/specs/
//! 2026-08-15-loading-screen.md`.
//!
//! # Три вещи, которые здесь легко переврать
//!
//! 1. **Числа в `loadprogress.txt` — ГРАНИЦЫ ДИАПАЗОНОВ, а не позиции полосы.**
//!    `[ДИЗ 0x46B7E3]` `AbstractProgressBar::setStep`:
//!    ```text
//!    movss xmm1,[ecx+4] ; subss xmm1,[ecx] ; mulss xmm1,[ebp+8] ; addss xmm1,[ecx]
//!    позиция = from + f * (to - from)
//!    ```
//!    Ни зажима в `[0, 1]`, ни округления, ни порога в функции НЕТ (`0x46B7E3..0x46B7F5` —
//!    пять инструкций, и это всё). Отсюда [`LoadProgressRanges::position`] тоже не зажимает.
//! 2. **Пары ПЕРЕКРЫВАЮТСЯ.** `sub_41C210` пишет каждое прочитанное число ДВАЖДЫ: как `to`
//!    предыдущей пары и как `from` следующей (`[ДИЗ 0x41C391/0x41C396]` и шесть таких же плит).
//!    Девять ключей → шестнадцать `float` → восемь пар.
//! 3. **Фаза эффектов берёт ЧУЖОЙ диапазон** — см. [`LoadStage::range_index`].
//!
//! # Что проверено ИСПОЛНЕНИЕМ байтов оригинала
//!
//! `tools/gen_gold_load_progress.py` (Unicorn, `crates/kdgame/oracle/EMULATOR-ORACLE.md`) гоняет
//! настоящие плиты `kdgame.exe`, дифф — `crates/kdgame/tests/oracle_load_progress.rs`:
//! раскладка двойной записи, какой глобал читает каждая фаза, сама формула позиции, пиксельный
//! приёмник `sub_475090` и шаг спавн-бара. Здесь ничего не сверяется с нашим ЧТЕНИЕМ.

use crate::logic::table::{split_records, TableError};
use crate::shell::Assets;
use std::error::Error;
use std::fmt;

/// Логический путь таблицы диапазонов, как его пишет образ (`[ДАН] 0x683104`).
pub const LOADPROGRESS_PATH: &str = "Scripts/loadprogress.txt";

/// Логический путь прямоугольника полосы.
pub const PROGRESS_PATH: &str = "Scripts/progress.txt";

/// Девять ключей `loadprogress.txt`, в том порядке, в каком их спрашивает `sub_41C210`.
///
/// Литералы прочитаны прямо из образа: `0x683120`, `0x683128`, `0x683134`, `0x68313C`,
/// `0x683140`, `0x68314C`, `0x683154`, `0x68315C`, `0x683164`. ⭐ Заодно снят UNRESOLVED-4
/// разбора: `off_68313C` — это `"obj"`, а не что-то ненайденное.
pub const LOADPROGRESS_KEYS: [&str; 9] = [
    "start", "geometry", "pass", "obj", "lightmap", "effects", "sounds", "cache", "end",
];

/// Восемь фаз первой половины загрузки, в порядке вызова `sub_41EF70`.
///
/// Имя варианта — по смыслу шага, ключ `str_res` — по [`LoadStage::str_res_key`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LoadStage {
    /// `ld_loadlevel` — шейдеры (`effects.shader`, `units.shader`, набор карты).
    Level,
    /// `ld_loadlevelgeom` — разбор `.mllev` и постройка `general/basis`.
    Geometry,
    /// `ld_loadlevelpass` — `models/<карта>.grid`, проходимость.
    Pass,
    /// `ld_loadlevelobj` — расстановка объектов из `.mllev`.
    Objects,
    /// `ld_loadlevellght` — лайтмапы. ⚠️ У оригинала фаза УСЛОВНАЯ: весь блок под
    /// `if (sub_48F550("system.video.lightmaps"))`, и при выключенных лайтмапах не эмитится
    /// вовсе (`docs/audit/recon-level-load-phases.md` §2, фаза E).
    Lightmap,
    /// `ld_loadleveleff` — эффекты. ⛔ Диапазон чужой, см. [`LoadStage::range_index`].
    Effects,
    /// `ld_loadlevelsound` — звуковые схемы уровня.
    Sounds,
    /// `ld_loadlevelend` — «кэширование...», последний шаг первой половины.
    Cache,
}

impl LoadStage {
    /// Все восемь, в порядке вызова.
    pub const ALL: [LoadStage; 8] = [
        LoadStage::Level,
        LoadStage::Geometry,
        LoadStage::Pass,
        LoadStage::Objects,
        LoadStage::Lightmap,
        LoadStage::Effects,
        LoadStage::Sounds,
        LoadStage::Cache,
    ];

    /// Ключ `Scripts/Logic/str_res.txt`, который фаза резолвит через `sub_5230E0`.
    ///
    /// Формат — обычный `sprintf` с ОДНИМ `%s` (`sub_40F1D0`, IAT `[0x6811E8]`), подстановка —
    /// `LevelName` карты. У `ld_loadlevel` строка это голый `%s`, то есть на первой фазе в
    /// статусе стоит просто заголовок уровня без суффикса `[ДАН]`.
    #[must_use]
    pub fn str_res_key(self) -> &'static str {
        match self {
            LoadStage::Level => "ld_loadlevel",
            LoadStage::Geometry => "ld_loadlevelgeom",
            LoadStage::Pass => "ld_loadlevelpass",
            LoadStage::Objects => "ld_loadlevelobj",
            LoadStage::Lightmap => "ld_loadlevellght",
            LoadStage::Effects => "ld_loadleveleff",
            LoadStage::Sounds => "ld_loadlevelsound",
            LoadStage::Cache => "ld_loadlevelend",
        }
    }

    /// Номер пары `(from, to)`, которую фаза ставит вызовом `sub_40F1A0`.
    ///
    /// ⛔ **`Effects` берёт пару 7 — диапазон фазы `Cache` `(0.4, 0.5)`, а не свою пару 5
    /// `(0.37, 0.385)`. Это SHIPPED-БАГ оригинала, и чинить его нельзя.**
    /// `[ДИЗ 0x41FB3F: movss xmm0, dword ptr [0x70C0E0]]` — а пара 5 живёт по `0x70C0D0`, и на
    /// неё в теле `sub_41EF70` (`0x41EF70..0x41FEC8`) нет НИ ОДНОЙ ссылки: отрицательный
    /// результат зафиксирован разбором, второй раз его искать не надо.
    ///
    /// Следствие, которое обязано быть видно глазами: полоса дважды едет НАЗАД —
    /// `… 0.27 → 0.37 → эффекты 0.4→0.5 → звуки 0.385→0.4 → кэш 0.4→0.5`.
    /// Порт, у которого она растёт монотонно, разошёлся с оригиналом.
    #[must_use]
    pub fn range_index(self) -> usize {
        match self {
            LoadStage::Level => 0,
            LoadStage::Geometry => 1,
            LoadStage::Pass => 2,
            LoadStage::Objects => 3,
            LoadStage::Lightmap => 4,
            // ⛔ shipped-баг: 7 вместо 5. `[ДИЗ 0x41FB3F]`, чинить нельзя.
            LoadStage::Effects => 7,
            LoadStage::Sounds => 6,
            LoadStage::Cache => 7,
        }
    }

    /// Адрес плиты `sub_41EF70`, которая ставит диапазон этой фазы — для отчётов и тестов.
    ///
    /// Плита всегда одна и та же пятёрка: `movss xmm0,[пара+4]` / `sub esp,8` /
    /// `movss [esp+4],xmm0` / `movss xmm0,[пара]` / `movss [esp],xmm0` / `call sub_40F1A0`.
    #[must_use]
    pub fn range_slab_va(self) -> u32 {
        match self {
            LoadStage::Level => 0x0041_F17B,
            LoadStage::Geometry => 0x0041_F39C,
            LoadStage::Pass => 0x0041_F640,
            LoadStage::Objects => 0x0041_F861,
            LoadStage::Lightmap => 0x0041_F94E,
            LoadStage::Effects => 0x0041_FB2E,
            LoadStage::Sounds => 0x0041_FBFA,
            LoadStage::Cache => 0x0041_FCC6,
        }
    }
}

/// Шестнадцать `float` из `Scripts/loadprogress.txt` — ровно тот глобал `qword_70C0A8`,
/// который строит `sub_41C210` (`0x41C210`).
///
/// Хранится ИМЕННО плоским массивом из 16 чисел, а не восемью независимыми парами: пары
/// перекрываются, и раскладка «одно число в двух слотах» — это и есть форма оригинала.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoadProgressRanges {
    table: [f32; 16],
}

impl LoadProgressRanges {
    /// Разобрать содержимое файла: девять записей `ключ<TAB>число`, заголовка нет.
    ///
    /// **Отсутствующий ключ — ошибка.** ⚠️ UNRESOLVED-1 разбора: что оригинал подставляет при
    /// промахе, не доказано. `sub_421E90` (`0x421E90`) при `итератор == end` берёт узел-заглушку
    /// `this + 0x34` и гонит его через `sub_41B580` (строка → float); ни содержимое `+0x34`, ни
    /// поведение `sub_41B580` на пустой строке не разобраны, а гипотеза «пустая строка → 0.0» не
    /// подтверждена. Практического риска нет: все девять ключей в поставке есть `[ДАН]`, поэтому
    /// порт требует ключ и падает громко вместо того, чтобы выдумать константу.
    ///
    /// # Errors
    /// [`LoadProgressError`] на битой грамматике, недостающем ключе и нечисловом значении.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<LoadProgressRanges, LoadProgressError> {
        let records = split_records(name, bytes)?;
        let mut table = [0.0_f32; 16];
        for (index, key) in LOADPROGRESS_KEYS.iter().enumerate() {
            let value = records
                .iter()
                .find(|fields| fields.first().map(|first| first.trim()) == Some(*key))
                .and_then(|fields| fields.get(1))
                .ok_or(LoadProgressError::MissingKey { key })?;
            let value: f32 = value
                .trim()
                .parse()
                .map_err(|_| LoadProgressError::NotANumber {
                    key: (*key).to_owned(),
                    value: value.clone(),
                })?;
            // ⭐ Двойная запись: `to` предыдущей пары и `from` следующей — один и тот же слот
            // читается двумя фазами. `[ДИЗ 0x41C391/0x41C396]` и шесть таких же плит; крайние
            // `start` (`fstp [ebx]`, `0x41C33F`) и `end` (`fstp [ebx+0x3C]`, `0x41C5E7`)
            // пишутся по разу.
            if index > 0 {
                table[2 * index - 1] = value;
            }
            if index < 8 {
                table[2 * index] = value;
            }
        }
        Ok(LoadProgressRanges { table })
    }

    /// Прочитать файл через слой ассетов.
    ///
    /// # Errors
    /// [`LoadProgressError::Read`] когда файла нет, остальное — как у [`LoadProgressRanges::parse`].
    pub fn load(assets: &Assets) -> Result<LoadProgressRanges, LoadProgressError> {
        let path = assets.asset(LOADPROGRESS_PATH);
        let bytes = std::fs::read(&path).map_err(|error| LoadProgressError::Read {
            path: path.display().to_string(),
            error: error.to_string(),
        })?;
        LoadProgressRanges::parse("loadprogress.txt", &bytes)
    }

    /// Шестнадцать чисел глобала, в раскладке оригинала.
    #[must_use]
    pub fn table(&self) -> &[f32; 16] {
        &self.table
    }

    /// Пара `(from, to)` по номеру, `0..8`.
    ///
    /// # Panics
    /// При `index >= 8` — номер пары приходит только из [`LoadStage::range_index`].
    #[must_use]
    pub fn pair(&self, index: usize) -> (f32, f32) {
        assert!(index < 8, "пар всего восемь, спрошена {index}");
        (self.table[2 * index], self.table[2 * index + 1])
    }

    /// Диапазон фазы — ВКЛЮЧАЯ shipped-баг [`LoadStage::range_index`].
    #[must_use]
    pub fn range(&self, stage: LoadStage) -> (f32, f32) {
        self.pair(stage.range_index())
    }

    /// ≙ `AbstractProgressBar::setStep` (`sub_46B7C0`, тело `0x46B7E3..0x46B7F5`):
    /// `позиция = from + f * (to - from)`.
    ///
    /// ⛔ **Без зажима в `[0, 1]`, без округления, без порога** — их нет и в оригинале. Из-за
    /// этого позиция достижимо бывает отрицательной, и [`fill_width`] обязан это переживать.
    #[must_use]
    pub fn position(&self, stage: LoadStage, f: f32) -> f32 {
        let (from, to) = self.range(stage);
        position_in(from, to, f)
    }
}

/// Голая формула `sub_46B7C0` над уже заданной парой — для второй половины, где пара приходит
/// не из файла, а константой в коде.
///
/// Порядок операций повторён буквально: `(to - from)`, потом `* f`, потом `+ from`. Все три —
/// одинарной точности, как `subss`/`mulss`/`addss` оригинала.
#[must_use]
pub fn position_in(from: f32, to: f32, f: f32) -> f32 {
    (to - from) * f + from
}

/// Прямоугольник полосы из `Scripts/progress.txt`: `left top right bottom`, разделитель — пробел.
///
/// Шипнутый файл — `114 391 714 408` `[ДАН]`, то есть 600×17 пикселей в нижней трети холста
/// 800×600. ⭐ Рамку вокруг полосы рисовать НЕ надо: она вшита в саму картинку фона
/// `loading_0X.tga`; код оригинала кладёт только заливку и текст поверх неё.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgressRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl ProgressRect {
    /// Умолчание, зашитое в код оригинала, — `235 440 615 457`.
    ///
    /// ⚠️ В игре оно НЕ работает: шипнутый `progress.txt` его перекрывает. Держится здесь
    /// затем, чтобы порт без файла вёл себя как оригинал без файла, а не падал.
    pub const DEFAULT: ProgressRect = ProgressRect {
        left: 235,
        top: 440,
        right: 615,
        bottom: 457,
    };

    /// Разобрать одну строку из четырёх целых.
    ///
    /// # Errors
    /// [`LoadProgressError::RectFields`] и [`LoadProgressError::RectNotANumber`].
    pub fn parse(bytes: &[u8]) -> Result<ProgressRect, LoadProgressError> {
        let text = mll_core::text::decode_cp1251(bytes);
        let fields: Vec<&str> = text.split_whitespace().collect();
        let [left, top, right, bottom] = fields[..] else {
            return Err(LoadProgressError::RectFields {
                fields: fields.len(),
            });
        };
        let number = |value: &str| {
            value
                .parse::<i32>()
                .map_err(|_| LoadProgressError::RectNotANumber {
                    value: value.to_owned(),
                })
        };
        Ok(ProgressRect {
            left: number(left)?,
            top: number(top)?,
            right: number(right)?,
            bottom: number(bottom)?,
        })
    }

    /// Прочитать файл; при его отсутствии — [`ProgressRect::DEFAULT`], как у оригинала.
    ///
    /// Битый файл — это ОШИБКА, а не тихое умолчание: «данные испорчены» и «данных нет» —
    /// разные события, и второе прятать первым нельзя.
    ///
    /// # Errors
    /// [`LoadProgressError::RectFields`] / [`LoadProgressError::RectNotANumber`].
    pub fn load(assets: &Assets) -> Result<ProgressRect, LoadProgressError> {
        let path = assets.asset(PROGRESS_PATH);
        match std::fs::read(&path) {
            Ok(bytes) => ProgressRect::parse(&bytes),
            Err(_) => Ok(ProgressRect::DEFAULT),
        }
    }

    /// `right - left` — ровно то, что `sub_474730` кладёт в поле `+0x5C` экрана
    /// (`[ДИЗ 0x4746EC: mov eax,[ecx+0x18]; sub eax,[ecx+0x10]; mov [ebx+0x5C],eax]`).
    #[must_use]
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    /// `bottom - top`.
    #[must_use]
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

/// ≙ арифметика приёмника полосы `sub_475090` (`0x4750FD..0x475116`):
/// `правый_край = cvttss2si((float)ширина * доля + (float)left)`.
///
/// ⚠️ **Имя из спеки раунда, но возвращает НЕ ширину, а АБСОЛЮТНУЮ X-координату правого края**
/// заливки — тот самый `[0x70D3D4]`, который оригинал кладёт третьим аргументом
/// `Widget::setRegion` (`sub_4BA8C0`). При доле `0.0` ответ равен `left`, при `1.0` — `right`.
///
/// Три вещи, которые дизассемблер решает, а пересказ нет:
/// * умножение идёт ДО прибавления `left` (`mulss` на `0x475109`, `addss` на `0x475112`);
/// * весь путь ОДИНАРНОЙ точности — `cvtdq2ps` над обоими целыми, `mulss`/`addss`, ни одного
///   `cvtss2sd`; золотая таблица держит строки, где `f64` дал бы другой пиксель;
/// * усечение ровно одно и оно К НУЛЮ (`cvttss2si`), а не «вниз»: доля здесь бывает
///   отрицательной, потому что [`LoadProgressRanges::position`] не зажимает.
#[must_use]
pub fn fill_width(rect: ProgressRect, value: f32) -> i32 {
    truncate_to_i32(rect.width() as f32 * value + rect.left as f32)
}

/// `cvttss2si`: усечь к нулю, а на всём, что в `i32` не влезает (и на `NaN`), ответить
/// «целочисленной неопределённостью» `i32::MIN`.
///
/// Rust'овский `as` вместо этого НАСЫЩАЕТ — другая функция ровно на тех входах, которые
/// золотая таблица и проверяет.
#[must_use]
fn truncate_to_i32(value: f32) -> i32 {
    if (-2_147_483_648.0..2_147_483_648.0).contains(&value) {
        value as i32
    } else {
        i32::MIN
    }
}

// -- вторая половина: 0.5 → 1.0, ТОЛЬКО путь свежего уровня ------------------------------------

/// Диапазон всей логической половины: `sub_54F320(0.5f, 1.0f)`.
///
/// Константа в КОДЕ, а не в `loadprogress.txt` — ключей второй половины в файле нет `[ДАН]`.
/// `[ДИЗ 0x50C595: mov [esp+4], 0x3F800000; 0x50C59D: mov [esp], 0x3F000000]`.
pub const LOGIC_RANGE: (f32, f32) = (0.5, 1.0);

/// Локальная доля бара `0..1` → абсолютная позиция полосы.
///
/// Это тот же `sub_46B7C0` на диапазоне [`LOGIC_RANGE`]: `ProgressBarImp` (`sub_54F320`) — объект
/// РОВНО из четырёх байт, одна vftable без состояния, фасад над глобальным виджетом, поэтому
/// пересчёта «где-то ещё» не существует. ⭐ Разбор оставлял это `[ВЫВ]` (UNRESOLVED-3 спеки);
/// золотая таблица `load_progress_position.tsv` закрывает вопрос ИСПОЛНЕНИЕМ.
#[must_use]
pub fn logic_position(local: f32) -> f32 {
    position_in(LOGIC_RANGE.0, LOGIC_RANGE.1, local)
}

/// Шаги свежего входа на уровень — `sub_50C4C0` (`GameLogicDetail::UsualLogicFrame::ctor`).
///
/// ⛔ **Путь загрузки сейва (`sub_50EC10`, `EntityLoadProgressBar`, шесть ключей `lgc_load_*`)
/// здесь НЕ заводится намеренно**: сохранений в порте нет, и перенос дал бы ровно тот мёртвый
/// код, за который проект платил аудитом 2026-08-08. Два пути никогда не работают вместе —
/// один запуск = один бар (`docs/audit/recon-logic-load-progress.md` §7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LogicStage {
    /// `0x50C5CE`: локально `0.00`, текста нет (`std::string` по умолчанию — пустая).
    Begin,
    /// `0x50C649`: локально `0.10`, текста нет. Игроки инициализированы.
    PlayersReady,
    /// `0x50C676/81`: `SpawnProgressBar` построен на `[0.1, 0.9]` и сразу шлёт этот ключ.
    PrepareSpawn,
    /// Событие 3 спавнера: одно существо расставлено. Доля — из [`SpawnBar`].
    EntitySpawned,
    /// `0x50C84B`: локально `0.91`, спавн завершён.
    InitEntities,
    /// `0x50C8B6`: локально `1.00`, текста нет.
    Done,
}

impl LogicStage {
    /// Все шесть, в порядке исполнения.
    pub const ALL: [LogicStage; 6] = [
        LogicStage::Begin,
        LogicStage::PlayersReady,
        LogicStage::PrepareSpawn,
        LogicStage::EntitySpawned,
        LogicStage::InitEntities,
        LogicStage::Done,
    ];

    /// Ключ `str_res`, если шаг вообще шлёт текст.
    ///
    /// ⛔ **У `lgc_entity_spawned` в `str_res.txt` НЕТ `%s`** — `sub_492000` (`vsprintf`) молча
    /// отбрасывает переданное имя существа.
    /// ⇒ во время всей расстановки текст СТАТИЧЕН: «Расстановка персонажей и техники.».
    /// Порт, который начнёт печатать имена, разойдётся с оригиналом.
    ///
    /// ## Сверка 2026-08-22 (задача `U9`): противоречие с деревом закрыто, правы ОБА артефакта
    ///
    /// `docs/audit/recon-level-load-tree.md` писал «полоса показывает ИМЯ каждого созданного
    /// существа». Это верно про КОД и неверно про ЭКРАН, и вот почему:
    ///
    /// * `[ДИЗ 0x510619…0x51062D]` имя действительно СОБИРАЕТСЯ и передаётся: `call 0x5B23E0`
    ///   → `call 0x52B5B0` → `c_str` кладётся на стек, следом `c_str` строки из `sub_5230E0`
    ///   (резолв ключа), следом приёмник, и всё это уходит в `call 0x492000` (`vsprintf`).
    ///   То есть аргумент-имя у оригинала есть — дерево прочитало инструкции правильно.
    /// * `[ДАН]` но формат, который туда приходит, — значение ключа `lgc_entity_spawned`
    ///   (строка ключа лежит по `0x68FCC4`), а в `str_res.txt` оно записано без единого `%`:
    ///   `Расстановка персонажей и техники.` Проверено своим чтением файлов обеих поставок:
    ///   КДР — `Data_unpacked/kdr_scripts/Scripts/Logic/str_res.txt:185`;
    ///   сток 1.64 — `Scripts/Logic/str_res.txt:185` внутри `Data/Scripts.pak`.
    ///   Строки БАЙТ В БАЙТ одинаковые.
    /// * `[ВЫВ]` `vsprintf` без спецификатора лишний аргумент просто не читает ⇒ на экране
    ///   всю расстановку висит один и тот же текст. **Победила формулировка этого файла**;
    ///   формулировка дерева «полоса показывает имя» вычеркнута там же 2026-08-22 и заменена
    ///   на «имя передаётся, но не печатается».
    #[must_use]
    pub fn str_res_key(self) -> Option<&'static str> {
        match self {
            LogicStage::Begin | LogicStage::PlayersReady | LogicStage::Done => None,
            LogicStage::PrepareSpawn => Some("lgc_prepare_spawn"),
            LogicStage::EntitySpawned => Some("lgc_entity_spawned"),
            LogicStage::InitEntities => Some("lgc_init_entities"),
        }
    }

    /// Локальная доля шага, `None` у шага с переменной долей ([`LogicStage::EntitySpawned`]).
    #[must_use]
    pub fn local(self) -> Option<f32> {
        match self {
            LogicStage::Begin => Some(0.0),
            LogicStage::PlayersReady | LogicStage::PrepareSpawn => Some(0.1),
            LogicStage::EntitySpawned => None,
            LogicStage::InitEntities => Some(0.91),
            LogicStage::Done => Some(1.0),
        }
    }

    /// Абсолютная позиция полосы, если доля шага постоянна.
    #[must_use]
    pub fn position(self) -> Option<f32> {
        self.local().map(logic_position)
    }
}

/// ≙ `GameLogicDetail::SpawnProgressBar` (ctor `sub_50C1D0`, обработчик `sub_510530`).
///
/// Три поля оригинала один в один: `+4` end, `+8` current, `+0xC` step. Владельца (`+0x10`)
/// порт не держит — у него бар не объект, а вызов коллбэка.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpawnBar {
    end: f32,
    current: f32,
    step: f32,
}

impl SpawnBar {
    /// Локальный диапазон бара: `[0.1, 0.9]`, то есть `0.55 → 0.95` по всей полосе.
    /// `[ДИЗ 0x50C676: mov [esp+4], 0x3F666666; 0x50C681: mov [esp], 0x3DCCCCCD]`.
    pub const RANGE: (f32, f32) = (0.1, 0.9);

    /// ≙ ctor: `current = start`, `end = end`, `step = 0`.
    #[must_use]
    pub fn new(start: f32, end: f32) -> SpawnBar {
        SpawnBar {
            end,
            current: start,
            step: 0.0,
        }
    }

    /// Бар на шипнутом диапазоне [`SpawnBar::RANGE`].
    #[must_use]
    pub fn shipped() -> SpawnBar {
        SpawnBar::new(SpawnBar::RANGE.0, SpawnBar::RANGE.1)
    }

    /// ≙ событие **4** «сколько всего» (`[ДИЗ 0x510568..0x51059C]`):
    /// `step = (end - current) / (float)total`.
    ///
    /// `total` у оригинала — `count(0x700) + payload[2] + payload[1] + payload[0]`, сложение
    /// ЗНАКОВОЕ 32-битное с заворотом (`add eax, …` трижды), и только потом `cvtdq2ps`. Саму
    /// сумму считает [`spawn_bar_total`] — по живому реестру, как у оригинала; сюда она приходит
    /// уже посчитанной, и эта функция остаётся чистой арифметикой, которую пиннит золотая
    /// таблица `spawn_bar_step.tsv`.
    pub fn set_total(&mut self, total: i32) {
        self.step = (self.end - self.current) / total as f32;
    }

    /// ≙ событие **3** «одно существо расставлено» (`[ДИЗ 0x5105D3..0x5105E4]`):
    /// `current = step + current`, и показывается НОВОЕ `current`.
    ///
    /// Порядок слагаемых оставлен буквальным (`movss xmm0,[esi+0xC]` — ШАГ — потом
    /// `addss xmm0,[esi+8]`), поэтому `+=` здесь запрещён вручную: сложение `f32`
    /// коммутативно и переписывание ничего бы не сломало, но выписанная инструкция перестала бы
    /// сходиться со строкой кода.
    #[allow(clippy::assign_op_pattern)]
    pub fn spawned(&mut self) -> f32 {
        self.current = self.step + self.current;
        self.current
    }

    /// Текущая локальная доля.
    #[must_use]
    pub fn current(&self) -> f32 {
        self.current
    }

    /// Шаг на одно существо.
    #[must_use]
    pub fn step(&self) -> f32 {
        self.step
    }
}

/// ⭐ U7: знаменатель события **4** «сколько всего» — «сколько уже живёт + сколько ещё
/// создадут». ≙ `[ДИЗ sub_510530 @ 0x510568..0x5105A0]`:
///
/// ```text
/// push 0x700 / call 0x50dd10      -- «сколько уже живёт»: проход реестра
/// add eax, [ecx+8] / +[ecx+4] / +[ecx]
/// cvtdq2ps xmm0, eax ; divss      -- сумма ЗНАКОВАЯ, сложение машинное (с заворотом)
/// ```
///
/// `living` — счёт РЕЕСТРА проходом `(0x700, 0xFF, 0x3B0000)`
/// ([`crate::logic::registry`]: `walk(ANY_KIND, ANY_TEAM, ANY_PLACE).count()`); снимает его
/// загрузчик уровня ДО сноса захода — emit 4 на `0x54E25B` стоит раньше emit 1
/// (`UsualLevelEnter`, `0x54E274`). `payload` — три счётчика события: «сколько ещё создадут»
/// по таблице расстановки, сумма колонки `quantity` строк секции, прошедших фазовый фильтр
/// ([ДИЗ sub_548490]: people/traders/vehicles, БЕЗ масштабирования сложностью и БЕЗ учёта
/// свободных клеток).
#[must_use]
pub fn spawn_bar_total(living: i32, payload: [i32; 3]) -> i32 {
    living
        .wrapping_add(payload[0])
        .wrapping_add(payload[1])
        .wrapping_add(payload[2])
}

/// Почему прогресс загрузки не прочитался.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadProgressError {
    /// Файла нет или он не читается.
    Read { path: String, error: String },
    /// Грамматика TSV сломана.
    Table(TableError),
    /// В `loadprogress.txt` нет обязательного ключа — см. [`LoadProgressRanges::parse`].
    MissingKey { key: &'static str },
    /// Значение ключа — не число.
    NotANumber { key: String, value: String },
    /// В `progress.txt` не четыре поля.
    RectFields { fields: usize },
    /// Поле `progress.txt` — не целое.
    RectNotANumber { value: String },
}

impl fmt::Display for LoadProgressError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadProgressError::Read { path, error } => {
                write!(formatter, "cannot read {path}: {error}")
            }
            LoadProgressError::Table(error) => write!(formatter, "{error}"),
            LoadProgressError::MissingKey { key } => {
                write!(formatter, "{LOADPROGRESS_PATH}: no {key:?} record")
            }
            LoadProgressError::NotANumber { key, value } => {
                write!(
                    formatter,
                    "{LOADPROGRESS_PATH}: {key:?} is not a number: {value:?}"
                )
            }
            LoadProgressError::RectFields { fields } => write!(
                formatter,
                "{PROGRESS_PATH}: {fields} fields, expected 4 (left top right bottom)"
            ),
            LoadProgressError::RectNotANumber { value } => {
                write!(formatter, "{PROGRESS_PATH}: not an integer: {value:?}")
            }
        }
    }
}

impl Error for LoadProgressError {}

impl From<TableError> for LoadProgressError {
    fn from(error: TableError) -> Self {
        LoadProgressError::Table(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::trace::LEVEL_LOAD_STAGES;

    /// Шипнутый файл, байт в байт (`Scripts/loadprogress.txt`, CP1251, CRLF).
    const SHIPPED: &[u8] = b"start\t0.0\r\ngeometry\t0.1\r\npass\t0.2\r\nobj\t0.22\r\n\
lightmap\t0.27\r\neffects\t0.37\r\nsounds\t0.385\r\ncache\t0.4\r\nend\t0.5\r\n";

    fn shipped() -> LoadProgressRanges {
        LoadProgressRanges::parse("loadprogress.txt", SHIPPED).expect("parse")
    }

    #[test]
    fn nine_keys_become_sixteen_floats_because_the_pairs_overlap() {
        let ranges = shipped();
        assert_eq!(
            *ranges.table(),
            [
                0.0, 0.1, 0.1, 0.2, 0.2, 0.22, 0.22, 0.27, 0.27, 0.37, 0.37, 0.385, 0.385, 0.4,
                0.4, 0.5
            ]
        );
        // Каждое ВНУТРЕННЕЕ число стоит в двух слотах: `to` одной пары и `from` следующей.
        for index in 0..7 {
            assert_eq!(
                ranges.pair(index).1,
                ranges.pair(index + 1).0,
                "пары {index} и {} обязаны делить число",
                index + 1
            );
        }
    }

    #[test]
    fn the_shipped_pairs_are_the_eight_the_original_holds() {
        let ranges = shipped();
        assert_eq!(ranges.pair(0), (0.0, 0.1));
        assert_eq!(ranges.pair(1), (0.1, 0.2));
        assert_eq!(ranges.pair(2), (0.2, 0.22));
        assert_eq!(ranges.pair(3), (0.22, 0.27));
        assert_eq!(ranges.pair(4), (0.27, 0.37));
        assert_eq!(ranges.pair(5), (0.37, 0.385));
        assert_eq!(ranges.pair(6), (0.385, 0.4));
        assert_eq!(ranges.pair(7), (0.4, 0.5));
    }

    /// ⛔ Тот самый shipped-баг. Тест держит его СПЕЦИАЛЬНО: «починка» ради монотонности
    /// уронит именно эту строку.
    #[test]
    fn the_effects_phase_borrows_the_cache_range_and_that_is_the_original() {
        let ranges = shipped();
        assert_eq!(ranges.range(LoadStage::Effects), (0.4, 0.5));
        assert_eq!(
            ranges.range(LoadStage::Effects),
            ranges.range(LoadStage::Cache),
            "0x41FB3F читает 0x70C0E0 -- пару КЭША"
        );
        assert_ne!(
            ranges.range(LoadStage::Effects),
            ranges.pair(5),
            "своя пара (0.37, 0.385) не используется нигде"
        );
    }

    #[test]
    fn the_fifth_pair_is_dead_data_no_stage_points_at_it() {
        let used: Vec<usize> = LoadStage::ALL.iter().map(|s| s.range_index()).collect();
        assert!(
            !used.contains(&5),
            "пара 5 не должна использоваться ни одной фазой"
        );
        assert_eq!(used, [0, 1, 2, 3, 4, 7, 6, 7]);
    }

    /// Полоса едет назад — это оригинал, а не дефект порта.
    ///
    /// Точный счёт, чтобы его нельзя было пересказать неверно: ОДИН строгий откат
    /// (`0.5 → 0.385`, после эффектов) и участок `0.4 → 0.5`, проезжаемый ДВАЖДЫ (эффекты и
    /// кэш). Разговорное «два отката» — про эти две аномалии вместе.
    #[test]
    fn the_bar_runs_backwards_over_the_first_half() {
        let ranges = shipped();
        let trail: Vec<f32> = LoadStage::ALL
            .iter()
            .flat_map(|stage| [ranges.position(*stage, 0.0), ranges.position(*stage, 1.0)])
            .collect();
        assert_eq!(
            trail,
            [
                0.0, 0.1, 0.1, 0.2, 0.2, 0.22, 0.22, 0.27, 0.27, 0.37, 0.4, 0.5, 0.385, 0.4, 0.4,
                0.5
            ]
        );
        let backwards: Vec<(f32, f32)> = trail
            .windows(2)
            .filter(|pair| pair[1] < pair[0])
            .map(|pair| (pair[0], pair[1]))
            .collect();
        assert_eq!(backwards, [(0.5, 0.385)], "строгий откат ровно один");
        let travelled = LoadStage::ALL
            .iter()
            .filter(|stage| ranges.range(**stage) == (0.4, 0.5))
            .count();
        assert_eq!(travelled, 2, "участок 0.4 -> 0.5 проезжается дважды");
    }

    #[test]
    fn the_position_is_the_range_lerp_and_it_is_not_clamped() {
        let ranges = shipped();
        assert_eq!(ranges.position(LoadStage::Geometry, 0.5), 0.15);
        // ⛔ ни снизу, ни сверху: аргумент за пределами [0,1] выносит полосу за диапазон.
        assert_eq!(ranges.position(LoadStage::Level, -0.1), -0.010000001);
        assert_eq!(ranges.position(LoadStage::Level, 1.1), 0.11000001);
        assert_eq!(ranges.position(LoadStage::Level, 10.0), 1.0);
    }

    #[test]
    fn a_missing_key_is_an_error_not_a_guessed_default() {
        let broken = b"start\t0.0\r\ngeometry\t0.1\r\n";
        assert_eq!(
            LoadProgressRanges::parse("loadprogress.txt", broken),
            Err(LoadProgressError::MissingKey { key: "pass" })
        );
    }

    #[test]
    fn a_non_numeric_value_is_an_error() {
        let broken = b"start\tnope\r\n";
        assert!(matches!(
            LoadProgressRanges::parse("loadprogress.txt", broken),
            Err(LoadProgressError::NotANumber { .. })
        ));
    }

    #[test]
    fn the_stage_keys_are_the_ones_the_trace_already_names() {
        let keys: Vec<&str> = LoadStage::ALL.iter().map(|s| s.str_res_key()).collect();
        assert_eq!(keys, LEVEL_LOAD_STAGES);
    }

    #[test]
    fn the_shipped_rect_is_six_hundred_by_seventeen() {
        let rect = ProgressRect::parse(b"114 391 714 408\r\n").expect("parse");
        assert_eq!(
            rect,
            ProgressRect {
                left: 114,
                top: 391,
                right: 714,
                bottom: 408
            }
        );
        assert_eq!((rect.width(), rect.height()), (600, 17));
    }

    #[test]
    fn the_code_default_is_the_one_the_data_overrides() {
        assert_eq!(ProgressRect::DEFAULT.width(), 380);
        assert_ne!(
            ProgressRect::DEFAULT,
            ProgressRect::parse(b"114 391 714 408").expect("parse"),
            "умолчание кода и шипнутые данные -- разные прямоугольники"
        );
    }

    #[test]
    fn a_rect_with_the_wrong_field_count_is_an_error() {
        assert_eq!(
            ProgressRect::parse(b"114 391 714"),
            Err(LoadProgressError::RectFields { fields: 3 })
        );
    }

    #[test]
    fn the_fill_spans_the_whole_rect_at_zero_and_one() {
        let rect = ProgressRect::parse(b"114 391 714 408").expect("parse");
        assert_eq!(fill_width(rect, 0.0), rect.left);
        assert_eq!(fill_width(rect, 1.0), rect.right);
        assert_eq!(fill_width(rect, 0.5), 414);
    }

    /// ⭐ Достижимо ИМЕННО потому, что зажима нет: `position` умеет вернуть меньше нуля, и
    /// усечение обязано идти К НУЛЮ, а не вниз.
    #[test]
    fn a_negative_fill_truncates_toward_zero_not_downward() {
        let rect = ProgressRect {
            left: 0,
            top: 0,
            right: 600,
            bottom: 17,
        };
        // -60.006 -> -60 при усечении к нулю и -61 при округлении вниз.
        assert_eq!(fill_width(rect, -0.10001), -60);
        assert_eq!(fill_width(rect, -0.0001), 0);
        // И то же самое с ненулевым левым краем: 114 - 60.006 = 53.994 -> 53.
        let shipped = ProgressRect::parse(b"114 391 714 408").expect("parse");
        assert_eq!(fill_width(shipped, -0.10001), 53);
        // Положительная сторона усекается туда же -- вниз, потому что число положительное.
        assert_eq!(fill_width(shipped, 0.10001), 174);
    }

    #[test]
    fn an_unrepresentable_fill_answers_the_integer_indefinite() {
        let rect = ProgressRect {
            left: 0,
            top: 0,
            right: 600,
            bottom: 17,
        };
        assert_eq!(fill_width(rect, 1.0e9), i32::MIN);
        assert_eq!(fill_width(rect, f32::NAN), i32::MIN);
    }

    #[test]
    fn the_logic_half_maps_local_zero_to_one_onto_half_to_one() {
        assert_eq!(logic_position(0.0), 0.5);
        assert_eq!(logic_position(1.0), 1.0);
        assert_eq!(logic_position(0.1), 0.55);
        assert_eq!(logic_position(0.9), 0.95);
        // `0.91` не даёт ровно `0.955` в одинарной точности -- и оригинал считает так же.
        assert_eq!(logic_position(0.91), 0.95500004);
    }

    #[test]
    fn the_fresh_level_path_has_no_save_game_keys() {
        let keys: Vec<&str> = LogicStage::ALL
            .iter()
            .filter_map(|stage| stage.str_res_key())
            .collect();
        assert_eq!(
            keys,
            [
                "lgc_prepare_spawn",
                "lgc_entity_spawned",
                "lgc_init_entities"
            ]
        );
        // ⛔ Ключи пути сейва не заводятся вовсе -- сохранений в порте нет.
        assert!(!keys.iter().any(|key| key.starts_with("lgc_load_")));
    }

    #[test]
    fn the_spawn_bar_walks_its_range_in_equal_steps() {
        let mut bar = SpawnBar::shipped();
        assert_eq!(bar.current(), 0.1);
        bar.set_total(4);
        assert_eq!(bar.step(), 0.19999999);
        // Накопление, а не пересчёт: ошибка одинарной точности КОПИТСЯ, и у оригинала тоже —
        // `current += step` четыре раза не даёт ровно `0.9`.
        assert_eq!(logic_position(bar.spawned()), 0.65);
        assert_eq!(logic_position(bar.spawned()), 0.75);
        assert_eq!(logic_position(bar.spawned()), 0.84999996);
        assert_eq!(logic_position(bar.spawned()), 0.9499999);
    }

    #[test]
    fn a_spawn_of_nothing_divides_by_zero_exactly_like_the_original() {
        // `divss` на нуле даёт бесконечность, а не панику: у оригинала здесь нет ни одной
        // проверки, и порт обязан вести себя так же.
        let mut bar = SpawnBar::shipped();
        bar.set_total(0);
        assert!(bar.step().is_infinite());
    }

    /// ⭐ U7: знаменатель события 4 считается по РЕЕСТРУ, а не приходит готовой суммой.
    /// [ДИЗ sub_510530/sub_50DD10]: `N = payload[0]+payload[1]+payload[2] + счёт(0x700)`,
    /// счёт — проход реестра `(0x700, 0xFF, 0x3B0000)`, сложение машинное (с заворотом).
    #[test]
    fn the_spawn_bar_total_counts_the_living_registry_plus_the_payload() {
        use crate::logic::registry::{self, EntityWord, Registry, ANY_KIND, ANY_PLACE, ANY_TEAM};

        let mut registry = Registry::new();
        // Два живых человека (враг и «созданная»), техника и торговец — вся группа 0x700.
        registry.seed_for_tests(
            1,
            EntityWord::created(registry::KIND_PEOPLE).with_team(registry::TEAM_ENEMY),
            0usize,
        );
        registry.seed_for_tests(2, EntityWord::created(registry::KIND_PEOPLE), 0usize);
        registry.seed_for_tests(3, EntityWord::created(registry::KIND_VEHICLE), 0usize);
        registry.seed_for_tests(4, EntityWord::created(registry::KIND_TRADER), 0usize);
        // Запись ВНЕ группы вида (в слове нет ни одного бита 0x700) счёту не поддаётся —
        // обход режет её пределом вида, [ДИЗ 0x513B0D: test eax,0x700].
        registry.seed_for_tests(5, EntityWord::from_raw(0x0001_0001), 0usize);
        // «Сколько уже живёт» — тем же проходом, каким его снимает загрузчик
        // ([ДИЗ sub_50DD10]: sub_5205F0(0x700, 0xFF, 0x3B0000) и подсчёт).
        let living = registry.walk(ANY_KIND, ANY_TEAM, ANY_PLACE).count() as i32;
        // payload события 4 — «сколько ещё создадут» по таблице расстановки.
        let payload = [7, 3, 5];
        let total = spawn_bar_total(living, payload);
        assert_eq!(total, 4 + 7 + 3 + 5);

        // И шаг по этому знаменателю — тот же, что даёт сырая арифметика SpawnBar.
        let mut bar = SpawnBar::shipped();
        bar.set_total(total);
        let mut raw = SpawnBar::shipped();
        raw.set_total(4 + 7 + 3 + 5);
        assert_eq!(bar.step().to_bits(), raw.step().to_bits());
    }

    /// Переполнение суммы — машинное: `add eax, …` трижды заворачивает, `cvtdq2ps` знаковое,
    /// и отрицательный знаменатель даёт отрицательный шаг (сетка золотой таблицы это пиннит
    /// через `set_total`; здесь пиннится сам счётчик суммы).
    #[test]
    fn the_spawn_bar_total_wraps_like_the_machine_adds() {
        let total = spawn_bar_total(0, [i32::MAX, 1, 0]);
        assert_eq!(total, i32::MIN);
        let mut bar = SpawnBar::shipped();
        bar.set_total(total);
        assert!(
            bar.step() < 0.0,
            "отрицательный знаменатель даёт отрицательный шаг"
        );
    }
}
