use crate::level::scene::*;

/// Данные уровня: ресурсы, настройки, имя, фаза кампании, таблицы предметов, трассы и строки; после загрузки только читаются.
pub(in crate::level::scene) struct LevelData {
    pub(in crate::level::scene) assets: Rc<Assets>,
    /// Настройки, с которыми загружена сцена: переиспользуются при переходе между уровнями и возврате в меню
    /// (оригинал читает реестр настроек один раз за процесс).
    pub(in crate::level::scene) system_config: SystemConfig,
    pub(in crate::level::scene) name: String,
    /// Статическая геометрия уровня как CPU-трейс ([`gameplay_trace_geometry`]), строится один раз при загрузке.
    /// Грани объектов в нём лежат со слепка загрузки и разрушения не знают — линия огня, пуля и граната идут по [`Self::fire_world_trace`] с объектным проходом (`FireTrace`); видимость — отдельный трейс [`Self::vision_world_trace`].
    /// НЕ делить с halo-геометрией [`GpuLevel`]: маски граней различаются.
    pub(in crate::level::scene) world_trace: WorldTrace,
    /// Статичная трасса ЛИНИИ ОГНЯ, ПУЛИ и ГРАНАТЫ: [`Self::world_trace`] без граней объектов ([`fire_trace_geometry`]; {ДАН} на cityhall, h_house, china_town, police_dept, sewer, factory каждое размещение — деталь с дорожкой, в статике его граней нет); объекты добавляет объектный проход `FireTrace` по живой матрице, с маской запроса.
    pub(in crate::level::scene) fire_world_trace: WorldTrace,
    /// Трейс линии видимости ([`vision_trace_geometry`]): правило граней запроса видимости
    /// (`{ДИЗ sub_581CA0}` маска `1`, `{ДИЗ sub_425B50}` — грань блокирует, если в её флагах нет бита 0)
    /// оставляет верхние этажи и прозрачные грани, которые [`Self::world_trace`] отбрасывает.
    pub(in crate::level::scene) vision_world_trace: WorldTrace,
    /// Грани анимируемых деталей (двери) в сыром кадре, по [`WorldTrace`] на дроу; параллельно [`WorldObjects::anim_parts`].
    /// Статичное октодерево оригинала двери не содержит (`{ДИЗ sub_427D40}`): их обходит объектный проход по живой матрице `+595`/`+611`.
    pub(in crate::level::scene) door_vision: Box<[Box<[WorldTrace]>]>,
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) load_trace: LevelTrace,
    /// `-phase N`: выбирает записи `Scripts/Spawn/<level>.txt` с этой фазой; `None` — флаг не задан (фаза 0).
    pub(in crate::level::scene) campaign_phase: Option<u32>,
    /// Почему [`World::grid`] пуст (для отчёта `aim_camera_at_entry`).
    pub(in crate::level::scene) grid_diagnostic: Option<String>,
    /// Константы `Scripts/pol/unit_inv.txt`: смена походки заново оценивает гекс (`sub_583730` = формула `sub_57EA80`),
    /// а `mp_per_hex` нужны их коэффициенты. `None`, когда у всех расстановок `movement` пуст.
    pub(in crate::level::scene) unit_inv: Option<unit_inv::UnitInv>,
    /// Таблицы предметов поставки на весь уровень; носимый предмет называет запись по `sys_name` (`crate::logic::carried`).
    pub(in crate::level::scene) item_tables: ItemTables,
    /// `Scripts/pol/locale2.txt` целиком — для текстов, которые не входят ни в одну типизированную таблицу: описания характеристик (`traits_desc.<имя>.desc`, читатель оригинала `sub_58A6B0`) и подпись патронов техники (`tech.<имя>.ammo_info`). Лениво, один раз на сцену; в сейв не идёт.
    pub(in crate::level::scene) locale2: std::cell::OnceCell<crate::data::locale2::Locale2>,
    /// `tech.txt`, колонка `radius` по `sys_name` машины: радиус взрыва её снаряда ([`GameScene::tech_shell_radius`]). Читается лениво один раз на сцену и в сейв не идёт (запись тела хранит снимки колонок, но её формат закреплён сохранёнными файлами).
    pub(in crate::level::scene) tech_shell_radii:
        std::cell::OnceCell<std::collections::BTreeMap<String, f32>>,
    /// `tech.txt`, колонка `shots` по `sys_name` машины — начальный остаток её патронов ([`GameScene::machine_ammo_of`], {ДИЗ sub_512240}: `VehicleContext[17] = tech[+0x68]`). Лениво, один раз на сцену.
    pub(in crate::level::scene) tech_shots:
        std::cell::OnceCell<std::collections::BTreeMap<String, i32>>,
    /// `people.txt`, колонка `can_use_scuba` по `sys_name` человека ≙ `sub_514BA0` (`[person+0x6E]`): кто может надеть скафандр ([`GameScene::can_use_scuba_of`]). Лениво, один раз на сцену; в сейв не идёт (запись тела закреплена сохранёнными файлами).
    pub(in crate::level::scene) people_scuba:
        std::cell::OnceCell<std::collections::BTreeSet<String>>,
    /// Две кости дула машины (`Bone one`/`Bone two` строки `vehicle.txt`) и вызов гильзы (`shells_effect` строки `tech.txt`) по `sys_name` машины ([`GameScene::vehicle_muzzles`]). Лениво, один раз на сцену; в сейв не идёт (запись тела закреплена сохранёнными файлами).
    pub(in crate::level::scene) vehicle_muzzles: std::cell::OnceCell<
        std::collections::BTreeMap<String, crate::logic::vehicle_muzzle::VehicleMuzzles>,
    >,
    /// `scripts/ranks.txt` ≙ ленивый синглтон `sub_5842D0` ([`crate::logic::ranks::RankTable`]): имена званий для `hero_rank` и предел `add_rank`. Лениво, один раз на сцену; `None` — файла нет (данные доремастера) или он не разобрался.
    pub(in crate::level::scene) ranks: std::cell::OnceCell<Option<crate::logic::ranks::RankTable>>,
    /// Маршруты автобусов карты доремастера ≙ карта `+2180` уровня `game.exe`: имя пути `LVLSPL`
    /// вида 0 → куски в клетках сетки (`sub_4A57D0` растеризует при загрузке,
    /// [`crate::data::level::bsp::Route::cells_by_chunk`]). Читатель у `game.exe` —
    /// `SimpleBusRoute` (`sub_5172C0`) ИИ `bus(<имя>)`; у порта узел есть
    /// ([`crate::logic::ai_bus`]), его швы маршрута сюда ещё не подключены (этап 8 `multi-game.md`).
    /// У `.mllev` пусто.
    pub(in crate::level::scene) bus_routes: BTreeMap<String, Vec<Vec<(i32, i32)>>>,
    /// Пролёты камеры уровня `models/<уровень>.cameras` ≙ карта `+2296` уровня kdgame (читатель
    /// `sub_41E3F0` из загрузки `sub_41EF70`): лениво, один раз на сцену; нет файла — пусто.
    pub(in crate::level::scene) cameras:
        std::cell::OnceCell<crate::data::level::cameras::LevelCameras>,
    /// `Scripts/Logic/item_sets.txt` этого захода, на всю карту. Потребители: хранилище контейнера (`storage items(<набор>)`,
    /// хвост [`GameScene::use_object_at_cursor`]) и имя предмета квеста `bring(...)` — это имя НАБОРА этого файла (все 28 живых `task : bring(...)`);
    /// скан носительства разрешает его при каждом разговоре ([`crate::logic::bring::resolve_set_checks`]).
    pub(in crate::level::scene) item_sets: ItemSets,
    /// Кеш клипов от прохода расстановки (`PopulationAssembly::clip_caches`); читает только [`GameScene::reread_weapon_class`] (переразрешение пулов при смене класса оружия).
    pub(in crate::level::scene) clip_caches: ClipCaches,
    /// Пороги уровней `Scripts/Logic/levelups.txt` ≙ синглтон `sub_52BA60`; читаются при загрузке населения.
    pub(in crate::level::scene) level_thresholds: crate::logic::experience::LevelThresholds,
    /// ≙ аргумент `Person::sub_449850` от `sub_548020`: `hold_model` предмета → индекс в
    /// [`crate::level::gpu::PreparedLevel::character_kinds`], ключ — путь `.SKIN` в нижнем регистре
    /// (как у [`resolve_character_kind`]).
    /// ```text
    /// 0x548098  push 0x305                    ; the ACTIVE item, whatever slot it sits in
    /// 0x54809F  call 0x516a10
    /// 0x548105  call 0x449850                 ; Person:: weapon class + MODEL NAME
    /// ```
    /// {ДИЗ} Проп — функция ПРЕДМЕТА, не слота (запись читается заново при каждой пересборке
    /// частей). Заполняется только при ЗАГРУЗКЕ (таблицы предметов, материалы `units.shader` и виды
    /// не переживают `load_population`; вид нельзя добавить в [`crate::level::gpu::PreparedLevel`]
    /// после сборки): покрывает любую модель, с которой спавнилось тело (и перенесённый предмет),
    /// но не принесённую никем. {ВЫВОД ПОРТА} Нет модели без `hold_model` (броня, патроны, ключи,
    /// деньги) или с неразрешённым `.SKIN`: рука пуста (пустая ветка `sub_548020`).
    pub(in crate::level::scene) prop_kinds: BTreeMap<String, usize>,
    /// Каждый вид, который уже знает уровень, по ключу `.SKIN` (кеш `resolve_character_kind`), номера — индексы [`crate::level::gpu::PreparedLevel::character_kinds`]. Скриптовый `spawnz` начинает с него: та же модель — тот же вид, а не новый на каждый ход (`_bus_turn.act`).
    pub(in crate::level::scene) kind_keys: BTreeMap<String, usize>,
    /// Таблицы заселения скриптового прохода, прочитанные один раз на карту ([`PopulationTablesCache`]).
    pub(in crate::level::scene) population_tables: PopulationTablesCache,
    /// Облики человека по ключу `sys_name` строки `people.txt`: шесть видов по [`crate::logic::people::SuitCode::index`] (`skin`, `Suit1..4`, `Scuba`), `None` — строка пуста или `.SKIN` не разрешился.
    /// {ПСК sub_449430} оригинал держит шесть моделей в `HumanInfo` и при смене брони подменяет одну; порт обязан загрузить их при ЗАГРУЗКЕ: вид нельзя добавить в [`crate::level::gpu::PreparedLevel`] после сборки. Индексы — как у [`Self::prop_kinds`] (со смещением уровня).
    pub(in crate::level::scene) person_skin_kinds: BTreeMap<String, [Option<usize>; 6]>,
    /// `Scripts/Logic/panic.txt`: распределение «мораль → состояние» для каждого броска паники ([`crate::logic::panic`]); пустая таблица — все спокойны.
    pub(in crate::level::scene) panic_table: panic::PanicTable,
    /// `Scripts/Logic/str_res.txt` — текст за каждым ключом движка; пусто при нечитаемой таблице: сообщение для неизвестного ключа пустое, как у `sub_5230E0`.
    pub(in crate::level::scene) strings: crate::data::str_res::StringTable,
}

impl LevelData {
    /// Оверлей `locale2.txt` уровня: читается при первом показе текста, которого нет в типизированных
    /// таблицах. Нет файла — пустой оверлей, каждый поиск промах
    /// ([`crate::data::locale2::Locale2::load_or_empty`]).
    pub(in crate::level::scene) fn locale2(&self) -> &crate::data::locale2::Locale2 {
        self.locale2
            .get_or_init(|| crate::data::locale2::Locale2::load_or_empty(&self.assets))
    }

    /// Ключи `unit_inv.txt` сверх основных ([`unit_inv::UnitInvExtra`]). Файл не прочитан — значения
    /// образа: оригинал на таких данных тоже играет на начальных значениях глобалов (`{ДИЗ sub_531020}`
    /// пишет глобал только по встреченной строке).
    pub(in crate::level::scene) fn unit_inv_extra(&self) -> unit_inv::UnitInvExtra {
        self.unit_inv
            .map_or(unit_inv::UnitInvExtra::IMAGE, |inv| inv.extra)
    }
}
