//! Объекты уровня: типизированный вид строк свойств размещения `.mllev`. Все 3420 размещений
//! корпуса несут `Name`, `name`, `floor`, `object`, `box_size`, `solidobject`, `shadow` и `sounds`;
//! интересные добавляют поведение. Читатель оригинала — `DynObjectOldData::ReadVars` (`0x42B440`,
//! двойник `sub_429E20`), его список ключей и моделирует [`LevelObject`]:
//! * `use` — делает объект используемым И называет подпись: ключ в `Scripts/Logic/str_res.txt`
//!   (`uo_maindoor` → «Основной вход»); 544 размещения на 31 карте;
//! * `usekey` — предмет `key(<name>)`, который открывает; `usewisdom` — навык, нужный чтобы
//!   взломать;
//! * `storage` / `database` — содержимое контейнера и терминала, строки параметров
//!   ([`crate::logic::params`]), НЕ скрипты предметов;
//! * `crushtype` (или `crashtype` — движок принимает оба написания) и `hitpoints` — разрушаемость;
//! * `sounds` — пять слотов через `;`;
//! * `animated`, `ghost`, `transparent`, `curstate`, `station` — флаги; последние два движок
//!   читает, но в картах их нет. Ключи, которых движок не ищет, игнорируются и здесь, включая
//!   опечатки данных `storagg`, `hitponts`, `hitpoint`, `hiypoints`, `tranparent`, `usg`, `uss`:
//!   порт получил бы контейнеры и очки прочности, которых у оригинала нет.

use crate::data::level::document::{LevelDocument, ObjectPlacement};
use crate::logic::params::{DatabaseSpec, StorageSpec};
use std::collections::BTreeSet;
use vis::algebra::Matrix3;

/// Число слотов звука в свойстве `sounds=`.
pub const SOUND_SLOTS: usize = 5;

/// Дверные типы `use` корпуса — значения `str_res.txt`, которые редактор ставит на ПРОХОД (двери и
/// ворота), а не на мебель: 15 видов, 351 размещение.
/// Вторая, «бессловесная» рука предиката (меш/имя содержит `door`) покрывает декоративные двери
/// вовсе без `use` (`command` `door01`/`doorlast` — меш `comdoor1`; `suburbia` `Door_08` — меш
/// `sh1door_2`), так что список один их не держит.
pub const DOOR_USE_LABELS: &[&str] = &[
    "uo_autodoor",
    "uo_autogate",
    "uo_backdoor",
    "uo_centralgate",
    "uo_closegate",
    "uo_door",
    "uo_energydoor",
    "uo_enter",
    "uo_lockdoor",
    "uo_maindoor",
    "uo_metaldoor",
    "uo_olddoor",
    "uo_secretdoor",
    "uo_warehousedoor",
    "uo_wooddoor",
];

/// `0x42BDD0`: `mov dword ptr [ebx + 0xb0], 0x96` — `usewisdom`, который оба двойника `ReadVars`
/// навязывают объекту с `usekey` без своего порога.
/// Выше любой `wisdom` из `people.txt`, поэтому такой объект открывается только ключом.
pub const KEY_ONLY_WISDOM: i32 = 150;

/// Из чего сделан объект — для эффектов разрушения и звуков.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrushType {
    Wood,
    Metal,
    Glass,
    Stone,
    Blast,
    /// `no` — неразрушаем.
    None,
    /// Написание, которого нет в корпусе: сохраняется, а не молча сводится к `None`.
    Unknown,
}

impl CrushType {
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "wood" => CrushType::Wood,
            "metal" => CrushType::Metal,
            "glass" => CrushType::Glass,
            "stone" => CrushType::Stone,
            "blast" => CrushType::Blast,
            "no" => CrushType::None,
            _ => CrushType::Unknown,
        }
    }
}

/// Одно размещённое объект с разрешённым поведением.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelObject {
    /// `Name` — имя из редактора, в нижнем регистре, чтобы сравниваться с
    /// `ManObjName`/`HeightObjName` блока `.grid` (оригинал при чтении тоже опускает регистр).
    pub name: String,
    /// `name` — the mesh instance name (`Mesh_DynamicObj43_hhb1door_1shad_1`).
    pub mesh_name: String,
    /// `floor` — этаж, к которому принадлежит объект.
    pub floor: Option<u32>,
    /// `use` — ключ подписи в `str_res.txt`; `Some` — объект вообще используем.
    pub use_label: Option<String>,
    /// `usekey` — the key item that opens it.
    pub use_key: Option<String>,
    /// `usewisdom` — порог навыка для взлома: `0`, если ни ключ, ни `storage` не задают его **и
    /// объект не называет ключ**; `150`, если ключ назван без порога
    /// ([`LevelObject::from_placement`]). Собственный `wisdom(N)` у `storage=` пишется в то же
    /// поле, поэтому порог контейнера обычно оттуда.
    pub use_wisdom: i32,
    /// `storage` — container contents and capacity.
    pub storage: Option<StorageSpec>,
    /// `database` — terminal contents.
    pub database: Option<DatabaseSpec>,
    /// `hitpoints`.
    pub hitpoints: Option<i32>,
    /// `crushtype`/`crashtype`.
    pub crush_type: CrushType,
    /// `sounds` split on `;`, trimmed; short lists leave the remaining slots empty.
    pub sounds: [String; SOUND_SLOTS],
    /// `animated=auto`.
    pub animated: bool,
    /// `ghost=yes` — walk-through.
    pub ghost: bool,
    /// `transparent=yes`.
    pub transparent: bool,
    /// `box_size=vector3(x,y,z)` as authored by the editor.
    pub box_size: Option<[f32; 3]>,
    /// Мировая матрица размещения — потребителю не нужно возвращаться к документу.
    pub world: Matrix3,
}

impl LevelObject {
    /// Собрать по свойствам одного размещения.
    ///
    /// # `usewisdom` — не просто то, что задал автор карты
    ///
    /// Хвост обоих двойников `ReadVars` (`sub_42B440` на `0x42BDC7`, `sub_429E20` там же) поднимает
    /// порог для всего, что называет ключ:
    ///
    /// ```text
    /// cmp dword ptr [ebx + 0xb0], 0     ; +176 = usewisdom
    /// jne skip
    /// mov dword ptr [ebx + 0xb0], 0x96  ; = 150
    /// ```
    ///
    /// т.е. `if (!usekey.empty() && usewisdom == 0) usewisdom = 150;` (по байтам, не по Hex-Rays).
    /// Умолчание поля `0` пишет конструктор записи (`sub_429750`: `*(this + 176) = 0`). Важно:
    /// `150` выше любой `wisdom` персонажа (в `people.txt` максимум заметно ниже `100`), запертый
    /// ключом объект не взломать, а `0` пустил бы любого (ветка мудрости `sub_566F50` работает и
    /// без ключа, `0` проходит для любого тела). Без правила
    /// [`crate::logic::doors::use_permission`] холостая на 40 из 46 замков.
    #[must_use]
    pub fn from_placement(placement: &ObjectPlacement) -> Self {
        // {ДИЗ} `ReadVars` (`sub_42B440`, kdgame и polmis одинаково) переводит в нижний регистр и
        // ключ, и значение каждой строки свойств ДО сравнений: `0x42B7D5` и `0x42B844` — циклы
        // `call tolower` по строкам `[ebp-0x1cc]` (ключ) и `[ebp-0x1d8]` (значение). {ДАН} карты ВЗ
        // пишут ключи с заглавной (`pd_5floor` `armory_door`: `Use=uo_autodoor`, `HitPoints=80`),
        // карты КДР — строчными; без перевода регистра двери ВЗ не открывались.
        // `Name`/`name` читаются точно (ниже): это два разных ключа архива; имя — `Name`, без него `name` ([`ObjectPlacement::name`]).
        let lowered: Vec<(String, String)> = placement
            .properties
            .iter()
            .map(|(key, value)| (key.to_ascii_lowercase(), value.to_ascii_lowercase()))
            .collect();
        let property = |key: &str| {
            lowered
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.trim())
        };
        let flag = |key: &str, truth: &str| property(key).is_some_and(|value| value == truth);

        let mut sounds: [String; SOUND_SLOTS] = Default::default();
        if let Some(value) = property("sounds") {
            for (slot, part) in sounds.iter_mut().zip(value.split(';')) {
                *slot = part.trim().to_owned();
            }
        }

        let use_key = property("usekey").map(str::to_owned);
        // `.parse().ok().unwrap_or(0)` повторяет `istringstream >> int`: единственный шипнутый
        // `usewisdom no` (размещение `redhot`) оставляет поле на сконструированном `0` и там, и
        // здесь.
        let authored_wisdom = property("usewisdom")
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        // `wisdom(N)` у `storage=` пишется в то же поле, что и `usewisdom`: `sub_42ADC0` кладёт его
        // в `[edi+0xb0]` (`0x42AE80`) — то же смещение, что у ветки `usewisdom` в `ReadVars`, чей
        // хвост (`0x42BDC7`) затем поднимает до [`KEY_ONLY_WISDOM`] для объектов с ключом. Так
        // задан порог у каждого сейфа/банкомата; объекта с обоими ключами в корпусе нет (замер),
        // поэтому «ключ побеждает» точно. То же для `database=`: `sub_42A790` пишет в тот же
        // `+0xb0`; терминалы корпуса порогуют им (`EmergencyBox_01`: `database wisdom(50),
        // items(database_01), experience(50)`).
        let storage = property("storage").map(StorageSpec::parse);
        let database = property("database").map(DatabaseSpec::parse);
        let threshold = if authored_wisdom != 0 {
            authored_wisdom
        } else if let Some(database) = database.as_ref().filter(|spec| spec.wisdom != 0) {
            database.wisdom
        } else {
            storage.as_ref().map_or(0, |storage| storage.wisdom)
        };
        let locked_by_key = use_key.as_deref().is_some_and(|key| !key.is_empty());

        LevelObject {
            name: placement
                .name()
                .map(str::trim)
                .unwrap_or_default()
                .to_ascii_lowercase(),
            mesh_name: placement
                .property("name")
                .map(str::trim)
                .unwrap_or_default()
                .to_owned(),
            floor: property("floor").and_then(|value| value.parse().ok()),
            use_label: property("use")
                .map(str::to_owned)
                .or_else(|| bureau_caption(database.is_some(), storage.is_some())),
            use_wisdom: if threshold == 0 && locked_by_key {
                KEY_ONLY_WISDOM
            } else {
                threshold
            },
            use_key,
            storage,
            database,
            hitpoints: property("hitpoints").and_then(|value| value.parse().ok()),
            // `crashtype` — не опечатка, которую порт терпит: `DynObjectOldData::ReadVars`
            // проверяет оба написания в одном `if`, для движка это один ключ.
            crush_type: property("crushtype")
                .or_else(|| property("crashtype"))
                .map_or(CrushType::None, CrushType::parse),
            sounds,
            animated: flag("animated", "auto"),
            ghost: flag("ghost", "yes"),
            transparent: flag("transparent", "yes"),
            box_size: property("box_size").and_then(parse_vector3),
            world: placement.world,
        }
    }

    /// Подпись бюро (`gf_console`/`gf_store`) — запасная ветка `sub_567540`, когда `sub_436BC0` (`use && IsClosed`) отказал, а имя числится в бюро (`sub_578040`) {ДИЗ sub_567540}.
    #[must_use]
    pub fn bureau_caption(&self) -> Option<String> {
        bureau_caption(self.database.is_some(), self.storage.is_some())
    }

    /// Ключ подписи из СВОЕЙ строки `use` (бит `+32 & 4`), без подстановки бюро: [`Self::use_label`] без `use` несёт подпись бюро, и различить их можно только так.
    #[must_use]
    pub fn own_use_label(&self) -> Option<&str> {
        let bureau = self.bureau_caption();
        self.use_label
            .as_deref()
            .filter(|label| Some(*label) != bureau.as_deref())
    }

    /// Может ли игрок вообще взаимодействовать: есть `use` либо объект числится в бюро (`database`/`storage`, [`bureau_caption`]).
    #[must_use]
    pub fn is_usable(&self) -> bool {
        self.use_label.is_some()
    }

    /// Размещение — ДВЕРЬ (или ворота), а не мебель. Критерий двух рук (измерены по корпусу):
    /// * `use` — дверной тип из [`DOOR_USE_LABELS`] (`h_house` `edoor`: `uo_maindoor`);
    /// * меш (`name Mesh_…`) или имя содержит «door» — декоративные двери без `use` (`command`
    ///   `door01`/`doorlast`; `suburbia` `Door_08`).
    ///   Потребитель — [`Self::is_usable`]-ветка «окно, а не створка» ([`LevelObjects::opens_as_furniture`]).
    #[must_use]
    pub fn is_door(&self) -> bool {
        self.use_label
            .as_deref()
            .is_some_and(|label| DOOR_USE_LABELS.contains(&label))
            || self.name.contains("door")
            || self.mesh_name.to_ascii_lowercase().contains("door")
    }

    /// Есть ли в нём предметы.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn is_container(&self) -> bool {
        self.storage
            .as_ref()
            .is_some_and(|storage| !storage.items.is_empty())
    }

    /// Есть ли у вещи свойство `storage` вообще, пусть и с пустым `items()` (баки и шкафы `h_house`: `storage()` без набора). Такая вещь — контейнер для `BoxVisitor` (`sub_5729A0`): окно открывается над пустой полкой.
    #[must_use]
    pub fn has_storage(&self) -> bool {
        self.storage.is_some()
    }

    /// Можно ли разрушить. Бит «разрушаемо взрывом» (бит 2 флагов части, `+80`) здесь НЕ читается:
    /// в данные уровня он приходит из флага `0x100` (`desc+72 & 0x100`), а у дверей тот же бит
    /// выглядит как «a blast may not break this» `+401`. Смысл флага: `desc+72 & 0x100` =
    /// «**hitpoints заданы и ≠ 10000**» — маркер «у части есть настоящая прочность», а не отдельное
    /// разрешение на взрыв. 10000 — «неразрушаемо» (заводское), и предикат порта `hitpoints > 0` с
    /// порогом фазы 1 ([`crate::logic::explosion::Blast::breaks_body`]) уже исключает взрывное разрушение
    /// записи с 10000: урон корпуса ни одной гранаты до них не достаёт, а фаза 2 (скрипт/пуля) по
    /// этому биту не ветвится. Поведение совпадает без парсинга флага.
    #[must_use]
    pub fn is_destructible(&self) -> bool {
        !matches!(self.crush_type, CrushType::None | CrushType::Unknown)
            && self.hitpoints.is_some_and(|points| points > 0)
    }

    /// Ось-выровненный габарит размещения — углы `low..high` из редакторского `box_size` (ПОЛНЫЙ
    /// размер) и переноса мировой матрицы (`world.0[12..15]`, как у [`Self::usable_on_hex`](crate::logic::world::objects::LevelObjects::usable_on_hex)).
    /// `None` — у записи нет `box_size`: разрушаемое размещение его всегда несёт (замер: `h_house`
    /// 89/89, `china_town` 85/85), поэтому без него разрушение геометрии не даёт. Компоненты
    /// берутся по модулю: в корпусе есть нулевые и отрицательные (`Window_36` `china_town`:
    /// `vector3(0, 2.00778, 1.3817)`; `burdock`: x = −2.27) — размер без знака, и половинки обязаны
    /// давать `low <= high` на любой оси.
    #[must_use]
    pub fn box_aabb(&self) -> Option<([f32; 3], [f32; 3])> {
        let size = self.box_size?;
        let centre = [self.world.0[12], self.world.0[13], self.world.0[14]];
        let low_high = |axis: usize| {
            let half = size[axis].abs() / 2.0;
            (centre[axis] - half, centre[axis] + half)
        };
        let (lx, hx) = low_high(0);
        let (ly, hy) = low_high(1);
        let (lz, hz) = low_high(2);
        Some(([lx, ly, lz], [hx, hy, hz]))
    }

    /// Центр [`Self::box_aabb`] без пары углов — то, чем оригинал ({ДИЗ} `sub_4A0790`, фабрика
    /// визуала разрушения) кормит эффекты и что `GameScene::destroy_object` возвращает вызывающим.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn box_centre(&self) -> Option<[f32; 3]> {
        self.box_size
            .map(|_| [self.world.0[12], self.world.0[13], self.world.0[14]])
    }
}

/// Подпись объекта без `use`, который оригинал всё равно считает используемым: `sub_5225B0` обходит все объекты уровня и по флагам `0x10` (`database`) / `0x8` (`storage`) заводит записи бюро (`BureauBoxSpawner`), а `sub_567540` при провале проверки `use` (`sub_436BC0`) ищет имя в бюро (`sub_578040`) и для консоли/ящика отвечает «можно» с подписью `gf_console`/`gf_store`.
/// {ПСК sub_567540, sub_5225B0, sub_42B440}: `use` для кликабельности не обязателен — терминал `cityhall` `WorkPlace_01` несёт только `database`.
fn bureau_caption(has_database: bool, has_storage: bool) -> Option<String> {
    if has_database {
        Some("gf_console".to_owned())
    } else if has_storage {
        Some("gf_store".to_owned())
    } else {
        None
    }
}

/// Все объекты одного уровня, индексированные так, как их адресует тактическая сетка.
#[derive(Debug, Clone, Default)]
pub struct LevelObjects {
    objects: Vec<LevelObject>,
    /// Имена, уже разрушенные в этой сцене — порт-локальный эквивалент байта `+400` оригинала
    /// (`StaticObj`/`DynObject`), который `Entity::ForceOpen`/разрушение ({ДИЗ} `sub_4368E0`)
    /// взводит и проверяет: `byte(base+400) == 0` — единственный гейт повторного срабатывания. Ключ
    /// — имя (в нижнем регистре, как [`LevelObject::name`]): реестр дверей и поиск «первой записи»
    /// у оригинала идут по имени, одно разрушение — на имя навсегда.
    destroyed: BTreeSet<String>,
}

impl LevelObjects {
    #[must_use]
    pub fn from_document(document: &LevelDocument) -> Self {
        LevelObjects {
            objects: document
                .object_placements
                .iter()
                .map(LevelObject::from_placement)
                .collect(),
            destroyed: BTreeSet::new(),
        }
    }

    /// Объекты с общим именем редактора, в порядке размещения.
    /// Множественный поиск, потому что имена ПОВТОРЯЮТСЯ: `h_house` ставит две разные двери
    /// `edoor`, и блок `.grid` с `edoor` относится к той, что покрывает его гексы.
    pub fn by_name<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a LevelObject> + 'a {
        self.objects
            .iter()
            .filter(move |object| object.name.eq_ignore_ascii_case(name))
    }

    /// Имя используемого объекта, РАЗМЕЩЕНИЕ которого стоит на гексе `(x, y)`, — замена пикингу
    /// луча по мешу, которым оригинал находит объекты, не упомянутые в реестре проходимости `.grid`
    /// (банкомат `BMachine` на `china_town`). Реестр (`DoorCells`) остаётся первым источником: у
    /// зарегистрированных объектов гексы заперты, и волна подводит игрока к ним. Первое размещение
    /// с `use` на гексе побеждает — как «первая запись» у [`Self::by_name`].
    #[must_use]
    pub fn usable_on_hex(&self, x: i32, y: i32) -> Option<String> {
        self.objects
            .iter()
            .filter(|object| object.use_label.is_some())
            .find(|object| {
                let (gx, gy) =
                    crate::logic::hex::world_to_hex_coords(object.world.0[12], object.world.0[13]);
                gx == x && gy == y
            })
            .map(|object| object.name.clone())
    }

    pub fn iter(&self) -> impl Iterator<Item = &LevelObject> {
        self.objects.iter()
    }

    /// Набор и опыт хранилища объекта: `(имя набора, опыт)`. Не потребляет: «один раз» держит полка
    /// ([`crate::logic::container_shelves`], ключ `<карта>:<имя>`, как менеджер `sub_5C5270`), а
    /// запись `.mllev` остаётся неизменной, чтобы объект и после вскрытия оставался контейнером.
    /// Пустой набор отдаёт пустое имя. `None` — у объекта с этим именем нет `storage`. Первая запись имени побеждает — как у чтения
    /// `use`/`usewisdom` в сцене.
    #[must_use]
    pub fn container_payload(&self, name: &str) -> Option<(String, i32)> {
        let storage = self
            .objects
            .iter()
            .find(|object| object.name.eq_ignore_ascii_case(name) && object.has_storage())?
            .storage
            .as_ref()?;
        Some((storage.items.clone(), storage.experience))
    }

    /// Объект открывается окном, а не створкой: контейнер (`storage`) либо мебель с `use`, не
    /// дверь ([`LevelObject::is_door`]). Клик по такому объекту НЕ переворачивает проходимость
    /// ({ВЫВ}: двигать створку у реестра `sub_532750` умеют только двери; мебель с флагом
    /// динамики в `.grid` — след шкафа, а не проём) и не крутит OPEN/SHUT.
    #[must_use]
    pub fn opens_as_furniture(&self, name: &str) -> bool {
        self.by_name(name)
            .any(|object| object.has_storage() || (object.use_label.is_some() && !object.is_door()))
    }

    /// База данных терминала: `(имя набора, опыт)`, спека НЕ потребляется — «уже читали» держит множество использованных имён (`sub_57A7F0`, переживает уход с уровня через `levels.dat`), а не самоопустошение записи.
    /// Первая запись имени побеждает, как у [`Self::container_payload`].
    #[must_use]
    pub fn database_payload(&self, name: &str) -> Option<(String, i32)> {
        let database = self
            .objects
            .iter()
            .find(|object| {
                object.name.eq_ignore_ascii_case(name)
                    && object
                        .database
                        .as_ref()
                        .is_some_and(|database| !database.items.is_empty())
            })?
            .database
            .as_ref()?;
        Some((database.items.clone(), database.experience))
    }

    /// ≙ `byte(base+400) != 0` оригинала: разрушен ли объект с этим именем.
    /// Оригинал держит сущности по имени (`sub_42D340` ищет «первую запись»), поэтому состояние
    /// ИМЕННОЕ, а не поразмещенческое.
    #[must_use]
    pub fn is_destroyed(&self, name: &str) -> bool {
        self.destroyed.contains(&name.to_ascii_lowercase())
    }

    /// ≙ взведение `+400` (`sub_4368E0` пишет на выходе): отметить имя разрушенным.
    /// `true` — впервые, `false` — уже стоял: повтор ничего не делает, как гейт `byte(base+400) ==
    /// 0` оригинала.
    pub fn mark_destroyed(&mut self, name: &str) -> bool {
        self.destroyed.insert(name.to_ascii_lowercase())
    }

    /// ≙ фильтр фазы 2 `sub_430BD0`: найти запись имени, ещё НЕ разрушенную (`+400 == 0`) и
    /// разрушаемую (`+401 != 0` — бит `0x80` данных уровня; у порта его даёт
    /// [`LevelObject::is_destructible`]), и разрушить, взведя флаг. Возврат — ИНДЕКС записи (≡
    /// индексу в `LevelDocument::object_placements`); `None` — имени нет, не разрушаемо или уже
    /// разрушено. Побеждает первая destructible-запись, как у
    /// [`Self::by_name`]/[`Self::take_container`]. Индекс, а не ссылка: сцена прячет меш и играет
    /// эффекты ПО ЗАПИСИ, как `sub_4368E0` прячет ви-узел именно найденной сущности — дубликат того
    /// же имени (`edoor`×2 на `h_house`, `light03`×2 на `china_town`) остаётся стоять.
    pub fn smash(&mut self, name: &str) -> Option<usize> {
        if self.is_destroyed(name) {
            return None;
        }
        let index = self.objects.iter().position(|object| {
            object.name.eq_ignore_ascii_case(name) && object.is_destructible()
        })?;
        self.mark_destroyed(name);
        Some(index)
    }

    /// Скриптовая ветка `destruct(X)` (сцена спасения Томаса): радиус-0 дескриптор
    /// `PoL::DestructAct` (`0x630D10` → `ExpMan` слот 6). Кэш декомпиляции
    /// (`$KDR_RECON_DIR/kdgame/code/00430BD0_sub_430BD0.c`): ветка `*(float *)(a3 + 24) <= 0.0`
    /// снимает с цели ВСЁ сравнение с прочностью (площадной скан, дистанция, «сила ниже урона»); в
    /// общем хвосте фазы 2 остаются гейты `+236` (меш на месте), `+400 == 0` (цел), `+401 != 0`. ⛔
    /// Порт не спрашивает у script-ветки прочность: байт `+401` у порта даёт
    /// [`LevelObject::is_destructible`], а запись без `hitpoints`/`crushtype` его не проходит.
    /// Живая цель — именно такая: `depot01a` на `freezone` (решётчатая дверь `usekey=picklock`, ни
    /// `crushtype`, ни `hitpoints`), а `destruct(depot01a)` в `moru_win_act` (`__sys.act:131`) —
    /// единственный способ выпустить Томаса. Кампания обязана работать на своих данных, поэтому
    /// script-разрушение читает только одноразовость `+400` (строгая `+401` для дверей разведкой не
    /// закрывается: откажи она `depot01a` у оригинала, сцена сломалась бы). Взрыв и пуля идут
    /// прежним [`Self::smash`]. Возврат — ИНДЕКС записи, `None` — имени нет или уже разрушено.
    pub fn smash_unconditionally(&mut self, name: &str) -> Option<usize> {
        if self.is_destroyed(name) {
            return None;
        }
        let index = self
            .objects
            .iter()
            .position(|object| object.name.eq_ignore_ascii_case(name))?;
        self.mark_destroyed(name);
        Some(index)
    }

    /// Запись по индексу [`Self::smash`] (поэлементная сборка из placements).
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&LevelObject> {
        self.objects.get(index)
    }
}

/// `vector3(x,y,z)` → `[x, y, z]`.
fn parse_vector3(value: &str) -> Option<[f32; 3]> {
    let inner = value.trim().strip_prefix("vector3(")?.strip_suffix(')')?;
    let mut parts = inner.split(',');
    let mut vector = [0.0f32; 3];
    for slot in &mut vector {
        *slot = parts.next()?.trim().parse().ok()?;
    }
    parts.next().is_none().then_some(vector)
}

/// Логический путь, как его пишет образ (`sub_55E0E0`: `"scripts/pol/sscene_obj.txt"`).
pub const SSCENE_OBJ_PATH: &str = "scripts/pol/sscene_obj.txt";

/// `scripts/pol/sscene_obj.txt` — белый список «скриптовый use-объект уровня»: читатель
/// конструктора `GameFormDetail::ObjectUseManager` (`sub_55E0E0`, ленивый синглтон `0x710C80` через
/// `sub_569380`). Ctor парсит файл общим читателем таблиц (`sub_406E40`) и по колонкам
/// `level`/`object` раскладывает ячейки в пары `+76..+91`. Читатель `sub_56CD00` (его зовёт слот
/// исполнения use `sub_567E20`) отвечает «да» ТОГДА И ТОЛЬКО ТОГДА, когда `object` равен имени
/// используемого объекта, а `level` — имени ТЕКУЩЕГО уровня (точное сравнение STL-строк). Членство
/// переключает КОД действия use: `sub_5AE860(актёр, объект, 0xC083)` против дверного/ключевого
/// `0x28083`/`0x8083` — «терминальный» use вместо дверного. Все 13 пар — объекты, чьи
/// `on_use`-триггеры запускают катсцены (`sscene`): консоли `pc01`–`pc03` и супер-двери на `aqua`,
/// `console_02` на `m_ship`, `du` на `battlemasters_factory` и т.д. Use-тракт порта читает файл:
/// объект из списка идёт мимо гейта `sub_566F50` и створки, сразу в `on_use` (анимации актёра 0xC083
/// у порта нет); так дверь `beyker_door` с `usewisdom=10000` на `pd_5floor` запускает сцену Бейкера.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptUseObjects {
    pairs: Vec<(String, String)>,
}

impl ScriptUseObjects {
    /// Разобрать двухколоночный файл: первая запись — заголовок (`level`/`object`), каждая
    /// следующая — пара (level, object). Пустая ячейка отбрасывает пару: у оригинала её вид
    /// остаётся сконструированным по умолчанию и не совпадает.
    ///
    /// # Errors
    /// Всё, что отвергает [`crate::data::table::split_records`].
    pub fn parse(
        name: &str,
        bytes: &[u8],
    ) -> Result<ScriptUseObjects, crate::data::table::TableError> {
        let pairs = crate::data::table::split_records(name, bytes)?
            .into_iter()
            .skip(1)
            .filter_map(|mut fields| {
                if fields.len() < 2 {
                    return None;
                }
                let object = fields.swap_remove(1);
                let level = fields.swap_remove(0);
                (!level.is_empty() && !object.is_empty()).then_some((level, object))
            })
            .collect();
        Ok(ScriptUseObjects { pairs })
    }

    /// `sub_56CD00`: идёт ли use ЭТОГО объекта на ЭТОМ уровне скриптовым путём?
    /// Оба сравнения точные (равенство `std::string`).
    #[must_use]
    pub fn is_scripted_use(&self, level: &str, object: &str) -> bool {
        self.pairs
            .iter()
            .any(|(row_level, row_object)| row_level == level && row_object == object)
    }

    #[must_use]
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.pairs.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placement(properties: &[(&str, &str)]) -> ObjectPlacement {
        ObjectPlacement {
            path: "root/general/floors/floor1/object/Test".to_owned(),
            shared_mesh_index: 0,
            world: Matrix3([
                1.0, 0.0, 0.0, 0.0, //
                0.0, 1.0, 0.0, 0.0, //
                0.0, 0.0, 1.0, 0.0, //
                0.0, 0.0, 0.0, 1.0,
            ]),
            anim: Default::default(),
            properties: properties
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
        }
    }

    #[test]
    fn reads_a_shipped_door() {
        let object = LevelObject::from_placement(&placement(&[
            ("Name", "Door4"),
            ("box_size", "vector3(0.0641863,1.29947,2.04988)"),
            ("crushtype", "metal"),
            ("floor", "1"),
            ("hitpoints", "99"),
            ("use", "uo_maindoor"),
            (
                "sounds",
                "none;doors\\wood_door_03;doors\\wood_door_03;none;none",
            ),
            ("name", "Mesh_DynamicObj1_hhb1door_1shad_1"),
        ]));
        // В нижнем регистре, чтобы совпадать со стороной `.grid` без второй нормализации.
        assert_eq!(object.name, "door4");
        assert_eq!(object.floor, Some(1));
        assert_eq!(object.crush_type, CrushType::Metal);
        assert_eq!(object.hitpoints, Some(99));
        assert_eq!(object.use_label.as_deref(), Some("uo_maindoor"));
        assert_eq!(object.sounds[1], "doors\\wood_door_03");
        assert_eq!(object.sounds[4], "none");
        assert!(object.is_usable() && object.is_destructible());
        assert_eq!(object.box_size, Some([0.064_186_3, 1.299_47, 2.049_88]));
    }

    /// {ДАН} дверь ВЗ `pd_5floor` `armory_door_1` дословно: ключи с заглавной (`Use`, `HitPoints`).
    /// {ДИЗ} `ReadVars` переводит ключ и значение в нижний регистр (`0x42B7D5`/`0x42B844`), так что
    /// это та же дверь, что у КДР со строчными ключами; `Name` и `name` остаются разными ключами.
    #[test]
    fn reads_capitalised_keys_like_readvars_does() {
        let object = LevelObject::from_placement(&placement(&[
            ("HitPoints", "80"),
            ("Name", "armory_door"),
            ("Use", "UO_AutoDoor"),
            ("box_size", "vector3(0.160896,0.660465,2.87545)"),
            ("floor", "1"),
            ("name", "armory_door_1"),
            ("object", "dynamic"),
        ]));
        assert_eq!(object.name, "armory_door");
        assert_eq!(object.mesh_name, "armory_door_1");
        assert_eq!(object.use_label.as_deref(), Some("uo_autodoor"));
        assert_eq!(object.hitpoints, Some(80));
        assert!(object.is_usable());
    }

    /// Размещение — ДВЕРЬ, а не мебель.
    /// Все четыре записи — дословно из корпуса: `edoor` `h_house` (обе руки), `door01` `command`
    /// (меш, без use), `Door_08` `suburbia` (меш, без use); бак и шкаф дверью не отвечают.
    #[test]
    fn is_door_answers_for_the_corpuss_own_doors_and_furniture() {
        let edoor = LevelObject::from_placement(&placement(&[
            ("Name", "edoor"),
            ("use", "uo_maindoor"),
            ("name", "Mesh_DynamicObj43_hhb1door_1shad_1"),
        ]));
        assert!(edoor.is_door(), "use uo_maindoor + дверной меш");
        let door01 = LevelObject::from_placement(&placement(&[
            ("Name", "door01"),
            ("name", "Mesh_DynamicObj9_comdoor1shad_2"),
        ]));
        assert!(
            door01.is_door(),
            "декоративная дверь без use — меш comdoor1"
        );
        let door_08 = LevelObject::from_placement(&placement(&[
            ("Name", "Door_08"),
            ("name", "Mesh_DynamicObj39_sh1door_2shad_1"),
        ]));
        assert!(
            door_08.is_door(),
            "имя в нижнем регистре и меш регистронезависимо"
        );
        let bin = LevelObject::from_placement(&placement(&[
            ("Name", "garbcontainersmall04"),
            ("use", "uo_trash"),
            ("name", "Mesh_DynamicObj26_garbage_container_1shad_1"),
        ]));
        assert!(!bin.is_door(), "мусорный бак — мебель, запечатывается");
        let wardrobe = LevelObject::from_placement(&placement(&[
            ("Name", "htcase08"),
            ("use", "uo_wardrobe"),
            ("name", "Mesh_DynamicObj51_locker_1shad_2"),
        ]));
        assert!(!wardrobe.is_door(), "шкаф — мебель");
        let gate = LevelObject::from_placement(&placement(&[
            ("Name", "grille_02"),
            ("use", "uo_autogate"),
            ("name", "Mesh_DynamicObj70_grille_1shad_1"),
        ]));
        assert!(gate.is_door(), "ворота — тоже проход");
    }

    #[test]
    fn crashtype_is_an_accepted_spelling_not_a_typo() {
        // `sub_42B440` проверяет `crushtype` и `crashtype` одним условием.
        let object = LevelObject::from_placement(&placement(&[("crashtype", "glass")]));
        assert_eq!(object.crush_type, CrushType::Glass);
    }

    #[test]
    fn the_shipped_typos_are_ignored_exactly_as_the_engine_ignores_them() {
        let object = LevelObject::from_placement(&placement(&[
            ("hitponts", "800"),
            ("storagg", "items(army_box_4), weight(100)"),
            ("tranparent", "yes"),
        ]));
        assert_eq!(object.hitpoints, None);
        assert!(object.storage.is_none());
        assert!(!object.transparent);
        assert!(!object.is_container());
    }

    #[test]
    fn a_container_carries_its_set_and_capacity() {
        let object = LevelObject::from_placement(&placement(&[
            ("Name", "chest"),
            ("storage", "items(army_box_2),weight(90)"),
        ]));
        let storage = object.storage.as_ref().expect("storage");
        assert_eq!(storage.items, "army_box_2");
        assert_eq!(storage.weight, 90);
        assert!(object.is_container());
        // Без `use` контейнер всё равно используем: оригинал числит его в бюро ({ПСК sub_567540}).
        assert!(object.is_usable());
        assert_eq!(object.use_label.as_deref(), Some("gf_store"));
    }

    #[test]
    fn a_containers_threshold_comes_from_its_storage_wisdom() {
        // `china_town` `Safe_06` дословно: use=uo_safe, storage=wisdom(20), items(penta2_normal),
        // weight(100), experience(100).
        let object = LevelObject::from_placement(&placement(&[
            ("Name", "Safe_06"),
            ("use", "uo_safe"),
            (
                "storage",
                "wisdom(20), items(penta2_normal), weight(100), experience(100)",
            ),
        ]));
        assert_eq!(object.use_wisdom, 20);
        assert_eq!(object.crush_type, CrushType::None);
    }

    #[test]
    fn an_authored_usewisdom_still_wins_over_storage() {
        // `usewisdom` вместе со `storage` в корпусе нет, но оба писателя пишут одно поле `+0xb0`, и
        // побеждает последний прочитанный; порядок итерации свойств держит «usewisdom позже
        // storage» за автором карты.
        let object = LevelObject::from_placement(&placement(&[
            ("storage", "wisdom(20), items(money7)"),
            ("use", "uo_automat"),
            ("usewisdom", "90"),
        ]));
        assert_eq!(object.use_wisdom, 90);
    }

    #[test]
    fn a_keyed_container_without_threshold_is_still_key_only() {
        // Подъём до 150 стоит в хвосте `ReadVars` ПОСЛЕ разбора `storage`, значит действует и на
        // порог из `storage`.
        let object = LevelObject::from_placement(&placement(&[
            ("Name", "box"),
            ("use", "uo_storagebox"),
            ("usekey", "picklock"),
            ("storage", "wisdom(0), items(army_box_1), weight(30)"),
        ]));
        assert_eq!(object.use_wisdom, KEY_ONLY_WISDOM);
    }

    #[test]
    fn container_payload_does_not_consume_the_storage() {
        let objects = LevelObjects {
            objects: vec![LevelObject::from_placement(&placement(&[
                ("Name", "BMachine"),
                ("use", "uo_old_bank"),
                (
                    "storage",
                    "wisdom(60), items(money1000),weight(0), experience(100)",
                ),
            ]))],
            ..Default::default()
        };
        for _ in 0..2 {
            assert_eq!(
                objects.container_payload("bmachine"),
                Some(("money1000".to_owned(), 100)),
                "запись не потребляется: «один раз» держит полка"
            );
        }
        assert!(objects.opens_as_furniture("bmachine"));
    }

    #[test]
    fn a_locked_object_names_its_key_and_hack_threshold() {
        let object = LevelObject::from_placement(&placement(&[
            ("use", "uo_lockdoor"),
            ("usekey", "old_key"),
            ("usewisdom", "90"),
        ]));
        assert_eq!(object.use_key.as_deref(), Some("old_key"));
        assert_eq!(object.use_wisdom, 90);
    }

    #[test]
    fn an_indestructible_object_is_not_destructible_even_with_hitpoints() {
        let object =
            LevelObject::from_placement(&placement(&[("crushtype", "no"), ("hitpoints", "800")]));
        assert!(!object.is_destructible());
    }

    #[test]
    fn without_name_the_object_is_named_by_lowercase_name() {
        // Ящик ВЗ `plaza`: `Name` нет, только `name` — `sub_42B440` берёт его.
        let object = LevelObject::from_placement(&placement(&[
            (
                "Storage",
                "Wisdom(20),Items(advanced_medikit),Weight(10),Experience=10",
            ),
            ("Use", "uo_box"),
            ("name", "Container_252"),
        ]));
        assert_eq!(object.name, "container_252");
        // `Name` побеждает `name`, как у дверей.
        let door = LevelObject::from_placement(&placement(&[
            ("Name", "door124_125"),
            ("name", "door124"),
        ]));
        assert_eq!(door.name, "door124_125");
    }

    #[test]
    fn objects_with_the_same_name_are_all_reachable() {
        // `h_house` ставит две двери `edoor`.
        let objects = LevelObjects {
            objects: vec![
                LevelObject::from_placement(&placement(&[("Name", "EDoor"), ("floor", "1")])),
                LevelObject::from_placement(&placement(&[("Name", "edoor"), ("floor", "2")])),
            ],
            ..Default::default()
        };
        let floors: Vec<Option<u32>> = objects
            .by_name("edoor")
            .map(|object| object.floor)
            .collect();
        assert_eq!(floors, [Some(1), Some(2)]);
    }

    #[test]
    fn a_malformed_box_size_reads_as_absent() {
        let object = LevelObject::from_placement(&placement(&[("box_size", "vector3(1,2)")]));
        assert_eq!(object.box_size, None);
    }

    /// Разрушение одноразово — гейт `byte(+400)` оригинала.
    #[test]
    fn destruction_is_once_only() {
        let mut objects = LevelObjects {
            objects: vec![LevelObject::from_placement(&placement(&[
                ("Name", "cartonbox_05"),
                ("box_size", "vector3(0.6,1.4,0.95)"),
                ("crushtype", "wood"),
                ("hitpoints", "30"),
            ]))],
            ..Default::default()
        };
        assert!(!objects.is_destroyed("cartonbox_05"));
        assert!(
            objects.smash("cartonbox_05").is_some(),
            "первое разрушение находит запись"
        );
        assert!(
            objects.is_destroyed("CARTONBOX_05"),
            "имя регистронезависимо"
        );
        // Повтор ничего не делает: `+400` уже взведён (`sub_4368E0` отказывает).
        assert!(objects.smash("cartonbox_05").is_none());
        assert!(!objects.mark_destroyed("cartonbox_05"), "флаг уже стоял");
    }

    /// `is_destroyed` отвечает по первой записи имени (как `by_name`), даже когда записей несколько
    /// (`h_house` — две `edoor`).
    #[test]
    fn is_destroyed_follows_the_first_record_of_the_name() {
        let mut objects = LevelObjects {
            objects: vec![
                LevelObject::from_placement(&placement(&[
                    ("Name", "edoor"),
                    ("floor", "1"),
                    ("crushtype", "metal"),
                    ("hitpoints", "40"),
                ])),
                LevelObject::from_placement(&placement(&[("Name", "edoor"), ("floor", "2")])),
            ],
            ..Default::default()
        };
        assert!(!objects.is_destroyed("edoor"));
        objects.mark_destroyed("edoor");
        // Имя, а не запись: обе записи теперь за одним флагом.
        assert!(objects.is_destroyed("edoor"));
        assert!(!objects.is_destroyed("other"));
    }

    /// Неразрушаемая запись (`crushtype no` / без hitpoints) фильтр фазы 2 не проходит, имя остаётся чистым.
    #[test]
    fn an_indestructible_record_is_never_smashed() {
        let mut objects = LevelObjects {
            objects: vec![
                LevelObject::from_placement(&placement(&[
                    ("Name", "wall"),
                    ("crushtype", "no"),
                    ("hitpoints", "800"),
                ])),
                LevelObject::from_placement(&placement(&[("Name", "bare")])),
            ],
            ..Default::default()
        };
        assert!(
            objects.smash("wall").is_none(),
            "crushtype no -- не ломается"
        );
        assert!(
            objects.smash("bare").is_none(),
            "без hitpoints -- не ломается"
        );
        assert!(!objects.is_destroyed("wall"));
        assert!(!objects.is_destroyed("bare"));
    }

    /// Порог терминала читается из `database wisdom(N)` (тот же байт `+0xb0`, что у `storage`),
    /// `database_payload` спеку не потребляет.
    #[test]
    fn a_terminals_threshold_comes_from_its_database_and_is_not_consumed() {
        // `freezone` `EmergencyBox_01` дословно.
        let objects = LevelObjects {
            objects: vec![LevelObject::from_placement(&placement(&[
                ("Name", "EmergencyBox_01"),
                ("use", "uo_console"),
                ("database", "wisdom(50), items(database_01), experience(50)"),
                ("hitpoints", "30"),
                ("crushtype", "metal"),
            ]))],
            ..Default::default()
        };
        let object = &objects.objects[0];
        assert_eq!(object.use_wisdom, 50, "порог — wisdom(N) database-спеки");
        for _ in 0..2 {
            assert_eq!(
                objects.database_payload("emergencybox_01"),
                Some(("database_01".to_owned(), 50)),
                "спека не потребляется: «один раз» держит множество использованных"
            );
        }
    }

    /// Габарит из `box_size` + переноса матрицы: полный размер пополам вокруг переноса, знак
    /// компонент не влияет (`burdock` на `china_town` несёт отрицательный x).
    #[test]
    fn the_box_aabb_halves_the_authored_size_around_the_placement_translation() {
        let mut object = LevelObject::from_placement(&placement(&[
            ("Name", "box"),
            ("box_size", "vector3(2, -4, 1)"),
        ]));
        let (low, high) = object.box_aabb().expect("box_size есть");
        assert_eq!(low, [-1.0, -2.0, -0.5]);
        assert_eq!(high, [1.0, 2.0, 0.5]);
        assert_eq!(object.box_centre(), Some([0.0, 0.0, 0.0]));
        // Без `box_size` геометрии нет — и центра нет.
        object.box_size = None;
        assert_eq!(object.box_aabb(), None);
        assert_eq!(object.box_centre(), None);
    }

    // sscene_obj.txt — белый список «скриптовый use-объект уровня»

    /// Строки читаются парами (level, object), заголовок пропускается; совпадение ТОЧНОЕ по обеим
    /// колонкам, как у сравнения строк `sub_56CD00`.
    #[test]
    fn sscene_obj_pairs_match_exactly_on_both_columns() {
        let bytes = crate::data::table::encode_cp1251(
            "level\tobject\r\naqua\tpc01\r\nm_ship\tconsole_02\r\n",
        );
        let objects = ScriptUseObjects::parse("sscene_obj.txt", &bytes).expect("parse");
        assert_eq!(objects.len(), 2);
        assert!(objects.is_scripted_use("aqua", "pc01"));
        assert!(objects.is_scripted_use("m_ship", "console_02"));
        // Чужой уровень при том же объекте — НЕТ.
        assert!(!objects.is_scripted_use("m_ship", "pc01"));
        // Чужой объект при том же уровне — НЕТ.
        assert!(!objects.is_scripted_use("aqua", "console_02"));
        // Заголовок — не пара.
        assert!(!objects.is_scripted_use("level", "object"));
    }

    /// Корпус-проверка шипнутого файла: 13 пар, среди них ровно те связки, чьи `on_use`-триггеры
    /// запускают катсцены (`aqua` pc01–pc03 и супер-двери, `m_ship` console_02,
    /// `battlemasters_factory` du).
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_shipped_sscene_obj_carries_the_cutscene_use_pairs() {
        let game_dir = crate::test_support::paths::game_dir();
        let Some(bytes) =
            crate::data::Assets::new(game_dir).read_bytes("scripts/pol/sscene_obj.txt")
        else {
            panic!("scripts/pol/sscene_obj.txt нет в VFS -- корпус-гейт sscene_obj пропущен");
        };
        let objects = ScriptUseObjects::parse("sscene_obj.txt", &bytes).expect("шипнутый файл");
        assert_eq!(objects.len(), 13, "13 пар уровень→объект, как в спеке");
        for (level, object) in [
            ("aqua", "pc01"),
            ("aqua", "pc02"),
            ("aqua", "pc03"),
            ("aqua", "super_door_d"),
            ("aqua", "super_door_e"),
            ("aqua", "main_console"),
            ("m_ship", "console_02"),
            ("battlemasters_factory", "du"),
            ("pd_5floor", "video_console"),
            ("delichi_2", "central_terminal"),
            ("delichi_l1", "console_04"),
            ("suburb_1", "inner_door_17"),
        ] {
            assert!(
                objects.is_scripted_use(level, object),
                "шип несёт пару {level}->{object}"
            );
        }
        assert!(!objects.is_scripted_use("aqua", "du"));
    }
}
