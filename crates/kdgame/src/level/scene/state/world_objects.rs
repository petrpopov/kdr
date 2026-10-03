use crate::level::scene::*;

/// Объекты мира: двери, лифты, анимируемые детали, размещения объектов, выпавшие вещи и трупы.
pub(in crate::level::scene) struct WorldObjects {
    /// Двери уровня и гексы каждой ([`crate::logic::doors`]); все стартуют закрытыми, как в `sub_436100`.
    pub(in crate::level::scene) doors: doors::Doors,
    /// Клетки лифтов ([`crate::logic::doors::LiftCells`]) — третий реестр загрузчика, параллельный дверному; живые фазы — [`Self::lifts`].
    pub(in crate::level::scene) lift_cells: doors::LiftCells,
    /// Живые фазы лифтов: та же арифметика, что у дверей ([`crate::logic::doors::Door`]), но рёбра пишет правило ВЫСОТ ([`crate::logic::doors::write_lift_edges`]).
    /// Читает [`GameScene::use_lift`], визуальную половину двигает [`GameScene::door_part_pushes`].
    pub(in crate::level::scene) lifts: BTreeMap<String, doors::Door>,
    /// Пассажиры едущего лифта: тела, стоявшие на клетках платформы в момент юза.
    /// Их Z каждый кадр следует за фазой платформы ([`GameScene::carry_lift_riders`]). У оригинала переносит сама высота клетки
    /// (`sub_437A10` меняет высоты клеток платформы); порт хранит мировую позицию тела, поэтому дельту ведёт отдельная запись на время движения.
    pub(in crate::level::scene) lift_riders: Vec<LiftRide>,
    /// Детали уровня с непустой дорожкой ключей — визуальная половина дверей (логическая — [`Self::doors`]).
    /// [`GameScene::door_part_pushes`] выбирает дорожку на `фаза × длительность` и кладёт матрицу в рендер ([`GpuScene::set_draw_model_override`]) ≙ `DynObject+2380`, который оригинал пишет `sub_4282E0`.
    pub(in crate::level::scene) anim_parts: Box<[AnimatedPart]>,
    /// Свойства поведения размещений `.mllev`; открывающейся двери нужны её слоты `sounds=` ([`crate::logic::objects::LevelObject::sounds`]).
    pub(in crate::level::scene) level: objects::LevelObjects,
    /// Индексы дроу каждого размещения объектов (`индекс в document.object_placements` → дроу), для ВСЕХ размещений ([`StaticAssembly::object_draws`]).
    /// Скрыть разрушенный объект — опустошить геометрию его дроу в [`GameScene::prepared`] ([`Debris`], [`GameScene::gpu`]).
    pub(in crate::level::scene) object_draws: BTreeMap<usize, Vec<usize>>,
    /// Всё, что выронили мёртвые на уровне — мировой реестр `sub_53DD60` ([`crate::logic::death::WorldDrops`]), разбросанный по гексам падения.
    /// Отдельный реестр, а не предметы в инвентаре трупа: номер сущности — id тела везде, из [`GameScene::bodies`] ничего не удаляется, а добыча должна покинуть тело;
    /// оригинал хранит так же (запись и модель рождаются одним жестом, `[ДИЗ 0x53DD60]`). Модели лежащих предметов строит [`GameScene::scattered_item_frame`].
    pub(in crate::level::scene) drops: crate::logic::death::WorldDrops<carried::Carried>,
    /// Дом трупа: всё, что осталось от погибшего тела после того, как его запись снята из общего списка.
    /// `[ДИЗ 0x518C5B..0x518C63]` смерть НЕ снимает узел показа (у `sub_50B960` и `sub_5C6960` здесь `sub_546430`, у смерти его нет), а `sub_51F590` сразу уничтожает сущность:
    /// труп у оригинала есть только на стороне отрисовки. Доказательства и выбор «список, а не таблица по номеру» — [`crate::logic::death::Corpse`]; состав показа — [`CorpseDisplay`].
    /// Заполняет [`GameScene::retire_dead_body`], сдвигает [`GameScene::undraw_bodies`], читают сборщики пересборки ([`GameScene::all_body_transforms`] и соседи).
    pub(in crate::level::scene) corpses: crate::logic::death::Corpses<CorpseDisplay>,
}
