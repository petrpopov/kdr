# Инвентаризация подсистем `kdgame.exe`

Составлено **2026-07-31** по 864 классам, восстановленным из MSVC RTTI (7496 слотов vtable), плюс
строки бинарника. Имена демангленные — это фактически оглавление движка.

Зачем: план вех (`docs/roadmap.md`) должен опираться на то, что в игре ЕСТЬ, а не на догадки.

⚠️ Все 40 заметок в `recon/annotations/kdgame.jsonl` — **про рендер**. По геймплейным подсистемам
знаний в корпусе ноль: каждая веха стартует с чистого листа.

## 1. Сущности и объекты на карте (~90 классов, большой)

**Ядро:** `IEntity` · `BaseEntity` · `RealEntity` · `HumanEntity` · `VehicleEntity` ·
`TraderEntity` · `DestructObject` · `DynObject` · `Static` · `EntityBuilder` · `EntityContext` ·
`EntityInfo` · `EntityValidator` · `EntityVisitor`

**Свойства объектов:** `ObjectProperty` · `DoorProperty` · `ElevatorProperty` · `TrainProperty` ·
`UsableProperty` · `DestructibleProperty`; замки — `KeyThing`/`KeyInfo`.

**Предметы:** `BaseThing` · `ThingFactory` · `ThingInfo` · `WeaponThing` · `AmmoThing` ·
`ArmorThing` · `GrenadeThing` · `MedikitThing` · `ImplantThing` · `ShieldThing` · `ScannerThing` ·
`MoneyThing` · `ScatteredItem` · `CommodityItem` (у каждого парный `*Info`).

**Контейнеры:** `StoreBox` · `PoL::StoreBox2` · `BoxSpawner` · `AbstractBin` · `GroundBin` ·
`UsualGround` · `StoreBoxGround2` · `Depot::Iterator`.

**Спавн:** `Spawner` · `Spawner::Rule` · `SpawnDetail::UsualSpawner` · `ItemSetParser::Acceptor` ·
`RespawnerDeadList` · `DeadListImp1<IsHeroCondition|IsTraderCondition>` · `VehicleDeadList`.

## 2. Персонажи (~60, большой)

`HumanEntity` · `HumanContext` · `HumanInfo` · `Person` · `Skin` · `Bone` · `Tree<Bone>` ·
`KeyAnimation` · `AnimaLibrary` · `GraphHuman` · `GraphEntity` · `GraphVehicle` · `GraphMgr` ·
`GraphPipe`

**Прокачка:** `LevelupManager` · `StandartLeveluper` · `PoL::GiveExpAct` · `PoL::AddRankAct`.

**Инвентарь — отдельный движок слотов:** `SlotsEngine` · `SESlot` · `SESlotView` · `SEItem` ·
`SEItemView` · `SEController` · `SlotStrategy` · `SlotDecorator` · `SlotEnv` · `SEMigrationMgr` +
`DragDropManager` с восемью стратегиями (`Body/Ground/Hands/Human/Implant/Market SlotStrategy`).

## 3. Тактика: сетка, путь, ходы, видимость (~60, большой, ключевой)

`HexGrid` · `Grid` · `PathUtilsDetail::PathCalcer` · `PathUtilsDetail::PassFieldCalcer` ·
`EntityTraceOperator<CollectHexes|IsEmpty|Link|MarkRoute|Unlink|UnmarkRoute>` · `Walkers` ·
`AccessibilityCalcer` · `PassDrv` · `PathShowDrv`

**Драйверы очков хода:** `MPLimitDrv` · `UpdateMPDrv` · `StepLimitDrv` · `DecAccuracyDrv` ·
`StanceChangeDrv` · `OpponentViewDrv` · `ReactionDrv` · `UpdateVisMapDrv` · `DecoratorDrv`.

**Ходы:** строки `on_start_turn`/`on_end_turn`, `game_new_turn`/`game_new_enemy_turn`/
`game_new_neutral_turn`; коэффициенты `hex_cost_factor1..3`, `hex_cost_run_factor`,
`hex_cost_crouch_factor`, `turn_angle_for_1mp`, `mps_for_turn_strength_factor`,
`accuracy_per_turn`, `dexterity_per_turn`.

**Видимость:** `Spectator` · `SpectatorObserver` · `VisMapDetails::*` · `EnemyDetector` ·
`EnemyDetectionObserver` · `VFocus` · `VRegion` · `EntityFocus`.

**Активности:** `Activity` · `MoveActivity` · `RotateActivity` · `ShootActivity` ·
`ThrowActivity` · `UseActivity` · `LandingActivity` · `ShipmentActivity` · `ActionManager` ·
`PoL::MultiMoveActivity` · `PoL::ParMoveActivity`.

⭐ **Проходимость предвычислена:** 31 файл `.grid` в `kdr_maps/Models/`, не рантайм-генерация.

## 4. Бой (~50, средне-большой)

`EntityShootManager` · `ShootManagerDetails::{AmmoDec, Initializer, SingleShotEffectPlayer,
UsualEffectPlayer}` · `ShootNotifier` · `ShotTracer` · `ShellTracer` · `GrenadeTracer` ·
`TracerLineModel` · `TracerParabolaModel`

**Урон:** `Damager` · `EntityDamager` · `EntityDamagerImpDetails::*` · `LogicDamageStrategy` ·
`AIUtilsDetail::DamageTake`.
**Броски:** `ThrowManager` · `GrenadeThrowManager` · `ThingThrowManager` ·
`CameraShieldThrowManager`.
**Взрывы и смерть:** `ExplosionManager` · `DirectExplosion` · `ModelDestructEffect` ·
`GlassDestruct` · `StrategyDetail::{HumanDeathStrategy, VehicleDeathStrategy, TraderDeathStrategy,
FeralCarDeathStrategy}`.
**Выбор цели и оружия:** `EnemyComparator` · `HexComparator` · `AssaultWeaponComparator` ·
`FixedWeaponComparator` · `PatrolWeaponComparator`.

Строки: `no line of fire`, `head_shot`, `*_hit_prb`.

## 5. ИИ (~55, большой)

**Дерево узлов поведения:** `AINode` · `AIEnemyNode` · `CommonEnemyNode` · `AssaultEnemyNode` ·
`AssaultTechEnemyNode` · `FixedEnemyNode` · `FixedTechEnemyNode` · `PatrolEnemyNode` ·
`PatrolTechEnemyNode` · `FixedNPCNode` · `CivilianNode` · `IndifferentNode` · `AlarmistNode` ·
`SubteamNode` · `BusNode` · `FeralCarNode` · `AdvertisingBotNode` · `TradingBotNode` ·
`RepairBotNode`

**Контексты:** `AIContext` · `CommonAIContext` · `EnemyAIContext` · `CivilianAIContext` ·
`ActiveContext` · `TraderContext` · `VehicleContext`.
**Игроки (кто ходит):** `BasePlayer` · `HumanPlayer` · `ComputerPlayer` · `CivilianPlayer` ·
`EnemyPlayer` · `CommonPlayer` · `PlayerTeamSpectator`.
**Реакции и риск:** `EntityReactionCalcer` · `EntityTurnCalcer` · `FirstEnemyHelper` ·
`RiskArea`/`RiskSite`.
**Маршруты:** `CheckPoints` · `SimpleCheckPoints` · `CircleCheckPoints` · `BusRoute`.
**Фракции:** `Relation` · `RelationsObserver` · `CivilRoot` · `EnemyRoot` · `PoL::AlignmentAct`.

## 6. Квесты и сценарий (~110, самый большой логический кусок)

Отдельный встроенный движок в namespace `PoL::` (Power of Law).

**Акты — глаголы скриптового языка:** `ActTemplate` · `ComplexAct` · `SequentialAct` ·
`ParallelAct` · `WaitAct` · `PulseAct` · `PrintAct` · `SayAct` · `SpawnAct` · `DisappearAct` ·
`DestructAct` · `DoorAct` · `MovePersonAct` · `GiveItemsAct` · `GiveMoneyAct` · `GiveExpAct` ·
`AddRankAct` · `AddNewsAct` · `AddToCounterAct` · `ResetCounterAct` · `JournalAct` ·
`QuestReportAct` · `QuestContextAct` · `SendQuestMessageAct` · `ChangeLevelAct` ·
`EnableLevelAct` · `PhaseAct` · `AlignmentAct` · `ShootDieAct` · `MovieAct` · `ScriptSceneAct` ·
`CameraFocusAct` · `CamFollowAct` · `CamSplineAct` · `WinGameAct` · `LooseGameAct` · `HeroAct`

**Условия:** `Condition` · `AndCondition` · `OrCondition` · `CompareCondition` · `AliveCondition` ·
`HeroCondition` · `QuestCondition` · `TaskCondition` · `ContextCondition` · `EpisodeCondition`.
**Задачи:** `Quest` · `QuestRef` · `Task` · `TaskList` · `TaskDatabase::Connection` · `KillTask` ·
`BringTask` · `TalkTask` · `EliminateTask` · `Counter` · `Trigger` + сигналы `BringSignal`/
`LeaveLevelSignal`/`OnSmbUseSignal`/`OnTaskDbSignal`.
**Парсеры (ANTLR 2.7):** `ActScriptLexer` · `ActScriptParser` · `ActTreeParser` · `ANTLRParser` ·
`DLGLexerBase` · `DLGPakStream` · `FastToken`/`FixedToken<16..96>` · `ThingScriptParser::Acceptor`.
**Диалоги:** `DialogScreen` · `RuntimeDialog` · `Dialog` · `BaseDialog`.
**Катсцены:** `ScriptSceneScreen` · `ScriptSceneHelper` · `CutInRelay` · `SSceneMgr`.

⚠️ **`.seng` — это звуковые скрипты, а не диалоги.** Реплики живут в `.act` как
`say(actor, phrase_id)`, тексты и WAV — в `Scripts/pol/locale.txt`.

⚠️ **Квестовый сервер крутится в отдельном потоке:** `PoL::WorkingThread` + `PoL::Worker` +
`TaskDatabase::Connection` + `boost::function`-коннекты + `InitQuestServer`. Решить, воспроизводить
или осознанно упростить, надо ДО начала работ по этой группе.

## 7. Интерфейс (~180 классов, самый большой по числу классов)

**Виджет-фреймворк:** `Widget` · `WidgetFactory` · `WidgetView` · `WidgetImage` · `WidgetFocus` ·
`WidgetKeyboardFocus` · `WidgetMouseFocus` · `WidgetSoundMgr` · `Button` · `Edit` · `MultiEdit` ·
`TextBox` · `Text` · `FormattedText` · `AbstractScroller` · `AbstractProgressBar` · `QuestionBox` ·
`Banner` · `Screens` · `ModalLoop` · `Font`/`Font2D`/`FastFont`/`GFont`/`FontMgr`

**Экраны:** `GameScreen` (+`EnemyIconMgr`, `PersonIconMgr`, `HackVehicleMgr`, `VehicleMonitor`,
`MessageWindow`) · `InventoryScreen` · `TradeScreen` · `JournalScreen` · `HeroInfoScreen` ·
`DescriptionScreen` · `DialogScreen` · `HelperScreen` · `LoadingScreen` · `PanicScreen` ·
`HiddenMovementScreen` · `ScriptSceneScreen` · `OptionsScreen{Audio,Camera,System,Video,SaveLoad,
TipOfTheDay}` · `MainMenu` · `GameMenu` · `CreditsMenu` · `MenuMgr`

**13 менеджеров курсора:** `Attack/Hack/Landing/Menu/Move/Rotate/Select/Shipment/Swap/Treatment/
Use/Null/Debug CursorMgr` + `CursorSelector`/`CursorAdviser`.

**Менеджеры ввода на игровом экране:** `EntityMoveManager` · `EntityRotateManager` ·
`EntityShootManager` · `EntityUseManager` · `EntityHackManager` · `ObjectUseManager` ·
`TreatmentManager` · `SwapManager` · `HumanLandingManager` · `HumanShipmentManager`.

**Журнал (5 вкладок):** `JF_DiarySheet` · `JF_HandbookSheet` · `JF_NavigationSheet` ·
`JF_NewsSheet` + `JournalDetail::CommonUnit<...>` для четырёх категорий справочника.

## 8. Сохранение и загрузка (~12, маленький по числу классов, но сквозной)

`SaveStrategy` · `LoadStrategy` · `SavSlot` · `SavSlotBase` · `SavSlotStr` ·
`OptionsScreen::SaveLoad` · `SaveLoadBar` · `load_helper` · `UnloadingDecorator` ·
`PoL::Persistent`.

Строки: `saves\`, `saves\levels.dat`, `.sav`, `os_quicksave`, `mm_gamesaved`,
`Wrong save version`.

⚠️ `PoL::Persistent` означает, что сериализуется КАЖДАЯ сущность и КАЖДЫЙ квест — цена размазана по
всем остальным группам, а не сосредоточена здесь.

## 9. Кампания и глобальный уровень (~30, средний)

`GameLevel` · `PoLGameLevel` · `LevelAPI` · `LevelFile` · `LogicAPI` · `ParadiseWorld` · `IWorld` ·
`GameLogicDetail::{UsualLevelData, UsualLevelEnter, LogicFrame, InitQuestServer,
UsualGameObserver, SpawnProgressBar, EntityLoadProgressBar}` · `NavigationSheet` (глобальная карта).

## 10. Прочее (~70, частично портировано)

* **Видео:** `BinkMgr` · `BinkPlayer` · `BinkSurface` · `SafetyBinkPlayer`.
* **Звук и музыка:** `SndPlayer` · `ActiveSound` · `FixedSound` · `SoundObject` ·
  `Muffle::SndServices` · `ThemesManager` · `MusicChanger` · `EnemyMusicChanger` ·
  `StrategyDetail::{HumanSoundStrategy, ShootSndPlayer, VisSndPlayer}`. `muffle` портирован,
  **логика воспроизведения — нет**.
* **Отладка:** `Console` · `CLConsole` · `ConsoleForm` · `CodeProfiler` · `CLog` ·
  `Shell::FPSometer`; флаг `-console`.
* **Ввод:** `CDirectInput` · `CKeyboard` · `CMouse` · `InputManager`.
* **Изображения:** `Jpeg` · `Targa` · `Bitmap` · `DXImage` · `D3DTexture` · `SurfaceMgr` —
  **портировано**.

## Подсистемы, которые легко упустить

Каждая — самостоятельный кусок работы, ни одна не сводится к «частному случаю» соседней.

**Транспорт.** `Vehicle` · `VehicleEntity` · `VehicleContext` · `GraphVehicle` ·
`VehicleMoveStrategy` · `VehicleMarker` · `UsualCrewStrategy` · `BusCrewStrategy` ·
`LandingActivity`/`HumanLandingManager` (посадка) · `ShipmentActivity` (перевозка) ·
`VehicleMonitor` · `FeralCarNode`. Параметр `mechanics` = вождение. Есть автобусы с маршрутами и
монорельс (`TrainProperty`, `_airbus.act`, `_monorail.act`).

**Взлом.** `EntityHackManager` · `HackCursorMgr` · `GameScreen::HackVehicleMgr`. Героиня — хакер;
взлом роботов и запертых дверей.

**Торговля.** `TradeScreen` · `ShopFormImp` · `TraderEntity` · `TraderContext` · `CommodityItem` ·
`CommoditySheet` · `MarketSlotStrategy` · `MoneyThing` · `PoL::GiveMoneyAct`. Торговцы помнят
смерть между уровнями (`DeadListImp1<IsTraderCondition>`).

**Кинематографическая камера.** `CameraDevice` · `Cameraman` · `Camerawork` · `CameraStrategy` ·
`FreeCameraStrategy` · `SplineCameraStrategy` · `PersonBoneCameraStrategy` + акты
`CameraFocusAct`/`CamFollowAct`/`CamSplineAct`. Сплайновые пролёты в катсценах.

**Паника и мораль.** `PanicBehaviour` · `UsualPanicBehaviour` · `BerserkBehaviour` ·
`ShockBehaviour` · `PanicScreen` + `Logic/panic.txt` и параметр `morale`. Персонаж временно
**выходит из-под контроля игрока** — отдельный игровой цикл, не подраздел ИИ.

**Новости и дневник.** `NewsPool` · `NewsSheet` · `NewsInfoPoolImp` · `PoL::AddNewsAct` ·
`DiaryManagerImp` · `JF_DiarySheet`; в `.act` — `addrec()`/`eraserec()`.

**Энциклопедия.** `JournalDetail::CommonUnit<InfoHandbook, InfoArchive, ...>` для четырёх категорий
(люди / техника / снаряжение / фракции) · `DatabaseSheet` · `HandbookAcceptor` · `Banner`. Записи
открываются по ходу сюжета.

**Скрытное перемещение.** `HiddenMovementScreen` · `HMForm` · `HiddenMovementConfigurator`.

**Лечение.** `TreatmentManager` · `TreatmentCursorMgr` · `MedikitThing`. По `traits_desc.txt`
dexterity/reaction/accuracy падают при ранении и восстанавливаются ТОЛЬКО лечением — это не
регенерация HP.

**Импланты.** `ImplantThing` · `ImplantSlotStrategy`; у каждого NPC в спавн-таблице своя колонка
`implants`.

**Быстрые слоты и стойки.** `QuickSlotSelector` · `WeaponSelector` · `ReloadButtonSelector` ·
`Switch2{Run,Sit,Stand,Aimshot,Autoshot,Snapshot}` — шесть режимов как отдельные объекты.

**Обучение и подсказки.** `HelperScreen` · `Logic/helper.txt` · `AIUtilsDetail::{Helper,
MenuHelper, NewEventHelper, NewHeroHelper, LevelLoadHelper}` · `TipOfTheDay`.

**Тени.** `Shadows::{BaseShadow, SimpleShadow, ComplexShadow, NullShadow}`. Рецепт уже разобран
(заметки `0x43CF30`, `0x451990`), в порт не заведён — быстрая победа.

**Правила респавна и сложность.** `DifficultyRespawnerRule` · `DoNotSpawnKilledEntityRule` ·
`DoNotSpawnKilledVehiclesRule` · `DoNotSpawnTeammateRule` · `RespawnerDeadList`.

**Маркеры и выделение.** `Mark` · `Marker` · `EntityMarker` · `HumanMarker` · `VehicleMarker` ·
`SelectionEffect` · `EnemyIcons` · `RobotIcons` · `WeaponIcon`.

**Экранные атмосферные эффекты.** `interface/noise.txt`, `interface/thunder.txt`,
`LightningEffect` — помехи и молнии как элементы интерфейса.

## Мультиплеера НЕТ

В старом наборе `datavz/Interface/` лежат `MultiplayerMenu.txt`, `NetListbox.txt`, `ChatMenu.txt`,
но `kdgame.exe` **не импортирует ни `ws2_32`, ни `dplay`**. Порт мультиплеер не делает.

## Объём по группам

| Группа | Классов | Размер |
|---|---|---|
| Интерфейс, виджеты, экраны | ~180 | огромный, но механический |
| PoL: квесты, акты, ANTLR | ~110 | огромный, самый сложный |
| Сущности, предметы, спавн | ~90 | большой |
| Медиа (звук, видео, шрифты, текстуры) | ~70 | средний, наполовину портирован |
| Тактика: сетка, путь, ходы, видимость | ~60 | большой, ключевой |
| Персонаж: инвентарь, статы, прокачка | ~60 | большой |
| ИИ | ~55 | большой |
| Бой | ~50 | средне-большой |
| Boost/STL/ANTLR-инфраструктура | ~50 | не портируется, заменяется идиомами Rust |
| Кампания, уровни, фазы | ~30 | средний |
| Транспорт | ~20 | средний |
| Камера | ~15 | средний |
| Save/Load | ~12 | маленький, но сквозной |

## Что осталось невыясненным

* **Формат `.sav` и `saves\levels.dat`** — известны только имена и строка `Wrong save version`.
* **Формат `.skel`/`.skin` версии kdgame** (2461 + 614 файлов) — `vis_mesh` грузит только MASCEV04.
* **Как `.act` превращается в объекты `PoL::*Act`** — цепочка
  `ActScriptLexer → ActScriptParser → ActTreeParser` известна по именам, грамматика — нет.
* **`ThemesManager`** — как выбирается музыкальная тема.
* **Нерасшифрованные классы:** `Lagoon`, `CasusImprovisus`, `Walkers`, `VFocus`, `ShaderOutput`,
  `MlRefCounted`, `UpsizingSpot`/`WaveSpot`, `SEMigrationMgr` (гипотеза — перенос инвентаря между
  уровнями), колонки `fibre`/`force` в `people.txt`.
