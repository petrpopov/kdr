# Настройки порта (`system.cfg`): все ключи

Файлы (общие для игры и `kdrport-options`): ключи игры (`system.*`, `game.*`) — `<каталог игры>/kdrport_config/system.cfg`, у каждой игры свои; ключи порта (`port.*`) — `port.cfg` в папке пользователя KDRPort (macOS `~/Library/Application Support/KDRPort/`, Windows `%APPDATA%\KDRPort\`, Linux `~/.config/kdrport/`), одни на все игры. Для `port.*` общий файл главнее файла игры; пока общего файла нет, они читаются из файла игры, а при первом запуске переносятся из `system.cfg` последней выбранной установки (бывшее умолчание 1600×1200 — как «по экрану»), см. `options::port_config`. Документ создаёт `options::catalog::render_markdown` (`cargo run -p options_ui -- --keys-md`); тест `catalog_doc_is_in_sync` следит, чтобы он не разошёлся с каталогом.

«Читает оригинал» — функции `kdgame.exe`, где стоит строка ключа (`R` — читатели, `W` — писатели экрана настроек). «Порт» — применяет ли ключ наш код. «Options.exe» — умолчание старого `Options.exe`, если оно другое.

| Ключ | Тип | Диапазон | Умолчание | Options.exe | Группа | Читает оригинал | Порт |
|---|---|---|---|---|---|---|---|
| `game.animaquality` | float | 0…1 | 1 | = | Видео | R: sub_441F00, sub_4423B0; читатель поля: sub_44AF50 | применяется: Разброс метки времени обновления тела: dt поворота на месте = кадр − (r−0.5)/(62·q). Анимация и ходьба идут по истинному времени. |
| `game.anispeed` | float | 0.5…5 | 1.5 | 3 | Игровой процесс | R: sub_441F00, sub_4423B0, sub_47FED0; W: sub_409D70 | применяется |
| `game.camera_speed` | float | 0.5…5 | 1.5 | 1 | Камера | R: sub_402CF0, sub_47FED0; W: sub_409DD0 | применяется |
| `game.dynamic_lights` | bool | 0/1 | 1 | = | Игровой процесс | R: sub_41EF70, sub_47FFE0, sub_414F30; W: sub_409E70 | применяется: Настоящих ламп у оригинала нет (SetLight не вызывается): «динамический свет» — декали dynlight/flash_dynlight (смешивание one one) с временем жизни. Флаг пишется в уровень (sub_41EF70, поле +2268); читает его покадровое обновление декалей sub_414F30: у dmark и blood включает перекраску вершин и спад по SwitchTime; у splash линейный спад идёт всегда. Порт читает флаг при создании декали (particles/factory.rs). Проекции декалей на геометрию (sub_424360) у порта нет — это отдельная задача. |
| `game.environment` | bool | 0/1 | 1 | = | Игровой процесс | R: sub_4133C0, sub_47FFE0; W: sub_409F70 | применяется |
| `game.helper` | bool | 0/1 | 1 | = | Игровой процесс | R: sub_509150; W: sub_4D4000, sub_5AB340 | применяется: Живой только у доремастера (`game.exe`): sub_509150 читает его перед каждым показом, sub_4D4000 пишет 1 при новой игре. В `kdgame.exe` 1.64 ключ читает лишь мёртвый код помощника (sub_522910(8) из sub_52FA00) и пишет новая игра (sub_47A1F0): менеджера помощников в образе нет (docs/spec-b3a-helper.md). |
| `game.hidden_movement.civilian_humans_traders.move` | bool | 0/1 | 1 | — | Камера | R: sub_47FDB0; W: sub_409E50 | применяется |
| `game.hidden_movement.civilian_humans_traders.shoot` | bool | 0/1 | 1 | — | Камера | R: sub_47FDB0; W: sub_409E30 | применяется |
| `game.hidden_movement.civilian_vehicles.move` | bool | 0/1 | 1 | — | Камера | R: sub_47FDB0; W: sub_40A280 | применяется |
| `game.hidden_movement.civilian_vehicles.shoot` | bool | 0/1 | 1 | — | Камера | R: sub_47FDB0; W: sub_40A260 | применяется |
| `game.hidden_movement.enemy_related.move` | bool | 0/1 | 1 | — | Камера | R: sub_47FDB0, sub_50DC20; W: sub_409F50 | применяется: Камеру хода ИИ строит sub_50DC20 по таблице ключей off_7035F8, где индексы 9 и 10 указывают на ОДИН ключ — этот: он зажигает и бит хода, и бит выстрела врагов. |
| `game.hidden_movement.enemy_related.shoot` | bool | 0/1 | 1 | — | Камера | R: sub_47FDB0; W: sub_409F30 | применяется: Ошибка оригинала, порт её повторяет: таблица ключей off_7035F8 на месте этого ключа повторяет указатель на enemy_related.move, так что ключ читает только вкладка настроек (sub_47FDB0), камера хода ИИ (sub_50DC20) — нет. |
| `game.hidden_movement.friend_related.move` | bool | 0/1 | 1 | — | Камера | R: sub_47FDB0; W: sub_409D10 | применяется |
| `game.hidden_movement.friend_related.shoot` | bool | 0/1 | 1 | — | Камера | R: sub_47FDB0; W: sub_409CF0 | применяется |
| `game.hidden_movement.neutral_related.move` | bool | 0/1 | 1 | — | Камера | R: sub_47FDB0; W: sub_40A140 | применяется |
| `game.hidden_movement.neutral_related.shoot` | bool | 0/1 | 1 | — | Камера | R: sub_47FDB0; W: sub_40A120 | применяется |
| `game.mark_path` | bool | 0/1 | 1 | = | Интерфейс | R: sub_409070; W: sub_40A200 | применяется |
| `game.mark_wave_front` | bool | 0/1 | 1 | = | Интерфейс | R: sub_408EE0; W: sub_40A000 | применяется |
| `game.marks_on_walls` | bool | 0/1 | 1 | = | Игровой процесс | R: sub_41EF70, sub_47FFE0; W: sub_40A040 | применяется: Оригинал кладёт флаг в уровень (sub_41EF70, поле +2269): без него метка не проецируется на геометрию (sub_41DA60). Порт при выключенном флаге не строит декали MarkEffect (следы от пуль, взрывов, кровь). Вывод по коду, живой замер не делался. |
| `game.mod` | строка | текст | «» | = | Устаревшее и служебное | R: sub_477CF0, sub_4AEE60 | применяется |
| `game.movies` | int | ≥ 0 | 0 | — | Устаревшее и служебное | R: sub_40C790, sub_40C880 | применяется: Не для ручной правки. |
| `game.sound.ambientvol` | int | 0…100 | 50 | — | Звук | R: sub_402650, sub_47FCD0, sub_480520; W: sub_409D30 | применяется |
| `game.sound.effectsvol` | int | 0…100 | 50 | — | Звук | R: sub_402650, sub_47FCD0, sub_480660; W: sub_409EF0 | применяется |
| `game.sound.musicvol` | int | 0…100 | 50 | — | Звук | R: sub_402650, sub_47FCD0, sub_480C50; W: sub_40A0E0 | применяется |
| `game.sound.voicesvol` | int | 0…100 | 50 | — | Звук | R: sub_402650, sub_47FCD0; W: sub_40A2A0 | применяется |
| `game.type` | int | 0…3 | 2 | = | Игровой процесс | R: sub_50E530, sub_54AE70 | применяется |
| `port.console.enabled` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала консоли нет. |
| `port.debug.enabled` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала отладочных клавиш нет. |
| `port.loading.blur_background` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала экрана 800×600 в окне нет. |
| `port.loading.native_size` | bool | 0/1 | 1 | — | YOLO | — | применяется: Ключ порта: у оригинала экрана 800×600 в окне нет. |
| `port.log.enabled` | bool | 0/1 | 1 | — | YOLO | — | применяется: Ключ порта: у оригинала лога в файл нет. |
| `port.menu.blur_background` | bool | 0/1 | 1 | — | YOLO | — | применяется: Ключ порта: у оригинала полей нет (экран 800×600). |
| `port.menu.blur_brightness` | int | 20…100 | 60 | — | YOLO | — | применяется: Ключ порта: у оригинала полей нет. |
| `port.menu.native_size` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала окно всегда 800×600 и меню 1:1. |
| `port.overlay.fps_shown` | bool | 0/1 | 0 | — | Устаревшее и служебное | — | применяется: Ключ порта: помнит состояние клавиши fps_overlay между запусками. Действует при port.yolo.fps_counter. |
| `port.overlay.stats_shown` | bool | 0/1 | 0 | — | Устаревшее и служебное | — | применяется: Ключ порта: помнит состояние клавиши stats_overlay между запусками. Действует при port.yolo.game_stats. |
| `port.sound.hover_fallback` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала в окне настроек наведение молчит (слот button_sound_selected пуст). |
| `port.ui.scale` | int | 0…5 | 0 | — | Интерфейс | — | применяется: Ключ порта: у оригинала фиксированный интерфейс 640×480. Режимы: авто, ×1…×4, как в ОС. |
| `port.video.scale3d` | int | 50…100 | 100 | — | Видео | — | применяется: Ключ порта: у оригинала рендер закреплён на 800×600. Мир рисуется в цель уменьшенного размера и растягивается на кадр билинейно; интерфейс, курсор, выбор под курсором и снимки от масштаба не зависят. |
| `port.window.height` | int | 600…4320 | 0 | — | Видео | — | применяется: Ключ порта: у оригинала размера окна нет, рендер закреплён на 800×600. Заменяет system.video.height (1024×768, которое никто не читал). 0 — по экрану (умолчание; прежнее умолчание 1600×1200 переносится как «по экрану»). Хранится в общем файле порта port.cfg. |
| `port.window.maximized` | bool | 0/1 | 0 | — | Видео | — | применяется: Ключ порта. |
| `port.window.mode` | int | 0…2 | 0 | — | Видео | — | применяется: Ключ порта: заменяет system.video.windowed (значение переносится при первом чтении). |
| `port.window.remember_size` | bool | 0/1 | 1 | — | Видео | — | применяется: Ключ порта. |
| `port.window.width` | int | 800…7680 | 0 | — | Видео | — | применяется: Ключ порта: заменяет system.video.width. 0 — по экрану (умолчание). Хранится в общем файле порта port.cfg. |
| `port.yolo.auto_sort` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала раскладка — первое свободное место в порядке слотов (SlotStrategy::Fill sub_5B2190, сброс sub_5B1BE0/sub_486600), не влезло — отказ aiu_pack_is_full; склейка только сбросом пачки на пачку (sub_5B2F50). Порт переписывает порядок слотов рюкзака так, чтобы та же раскладка легла плотно; склейка — по ёмкости пачки. Читает level::scene::ui::backpack_sort (logic::backpack_pack). |
| `port.yolo.autosave_level` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала автосохранения нет. Переход по скрипту (level(X), sub_549ED0) сохраняется на новой карте: к уходу кампания уже переключена, а очередь актов в сейв не пишется. Читает level::scene::ui::autosave. |
| `port.yolo.autosave_level_name` | строка | текст | «Карта DD.MM HH:mm» | — | YOLO | — | применяется: Ключ порта: шаблон подписи (description) автосейва смены карты. Читает logic::saves::autosave_description. |
| `port.yolo.autosave_turn` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала автосохранения нет. F5 по-прежнему пишет в более старую из строк save0/save1 (sub_465200) и может перезаписать автосейв, панель сохранения тоже. Читает level::scene::ui::autosave. |
| `port.yolo.autosave_turn_name` | строка | текст | «Ход DD.MM HH:mm» | — | YOLO | — | применяется: Ключ порта: шаблон подписи (description) автосейва хода. Читает logic::saves::autosave_description. |
| `port.yolo.big_squad` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала предел «5 на категорию» (sub_5C64B0) и красных хексов выхода шесть. |
| `port.yolo.board_trams` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у ремастера скриптовый трамвай city_bus_02 стоит в таблице спавна с team=enemy, spawnz применяет её (sub_54B490 → sub_549BC0, setTeam sub_51FDF0), и курсор посадки (test al,0xD @0x573542) и слот 3 посадки (sub_5804D0) вражескую технику не пускают. У доремастера посадка есть всегда. Читает level::scene::tactical::boarding (boards_as_unowned). |
| `port.yolo.buy_to_backpack` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала кнопка buy после sub_5888C0 кладёт вещь в зону S_TRADE (sub_587A20 -> sub_587500), откуда игрок переносит её сам. Читает level::scene::ui::trade (buy_into_backpack). |
| `port.yolo.carry_robots` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у 1.64 заход на карту сносит роботов (sub_50BA00), у доремастера тоже. Читает level::scene::world::transport (logic::transport_carry). |
| `port.yolo.carry_transport` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у 1.64 заход на карту высаживает экипаж и сносит технику (sub_5107C0); доремастерный game.exe машину с экипажем не сносил (sub_55A360), у доремастера перенос есть и без галки. Читает level::scene::world::transport (logic::transport_carry). |
| `port.yolo.close_open_doors` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала Use-проверка sub_5663A0 над открытой дверью отказывает: sub_567540 -> sub_522080 -> sub_436BC0 (use && IsClosed) ложно, двери нет в бюро sub_578040; курсор остаётся стрелкой, щелчок не доходит до sub_569380. Скрипты open()/close() и ИИ не затронуты. Читает level::scene::input::cursor (open_door_refuses_use). |
| `port.yolo.concurrent_orders` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала ввод заперт, пока играет любая активность (sub_569F30, GameForm+0x10). Читает level::scene::tactical::concurrent_orders. |
| `port.yolo.debug_port` | int | 0…65535 | 0 | — | YOLO | — | применяется: Ключ порта: то же, что флаг -debugport N, но без режима разработчика; флаг командной строки главнее. Слушает только 127.0.0.1. Читает kdgame::core::debug_port::port_from_config. |
| `port.yolo.disarmed_driver` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала машина без патронов каждый ход доворачивает на цель и получает отказ выстрела (sub_5283B0 код 1, sub_5B7360 → фаза 3); водителя в машине ИИ нет. Водитель — рядовой персонаж подкоманды машины по таблицам спавна и ai.txt; роботы (capacity 0) не высаживают. Читает kdgame::logic::dismount. |
| `port.yolo.door_speed` | int | 100…400 | 100 | — | YOLO | — | применяется: Ключ порта: у оригинала створка едет |Δфазы| × длину клипа двери (sub_426BD0), скрипт ждёт её столько же + 0.2 с (PoL::DoorAct 0x62FFA0). Ползунок делит время хода; лифты не трогает. Читает logic::world::doors::door_speed_percent. |
| `port.yolo.enabled` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала таких затей нет. Проверка в коде — kdgame::core::yolo::enabled(). |
| `port.yolo.fps_counter` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала счётчика кадров нет. Клавиша — действие fps_overlay раскладки. |
| `port.yolo.game_stats` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала такого счёта нет. Убийство засчитывается, если убийца на стороне игрока (как опыт за убийство, sub_526770: cmp eax, 4); задание — квест, акты которого пишут журнал (addrec/eraserec). Счёт в сейве порта (kdgame::logic::game_stats). |
| `port.yolo.hide_ai_brawl` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала видимое отряду тело ходит в реальном времени (мувер sub_4507D0, 0x450841..0x450872) |
| `port.yolo.implant_extraction` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала вынутый имплант не отнимает бонус и ничего не стоит. |
| `port.yolo.keep_vehicles` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала машина живёт одну карту, при возврате таблица расстановки ставит её заново. Читает level::scene::world::transport (logic::vehicle_memory). |
| `port.yolo.map_banner` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала имя карты видно только на экране загрузки (ld_loadlevel, LevelName из levels.txt/locale2). Читает level::scene::ui::map_banner. |
| `port.yolo.map_banner_seconds` | int | 1…30 | 4 | — | YOLO | — | применяется: Ключ порта: длительность надписи port.yolo.map_banner вместе с плавным появлением и угасанием. Читает level::scene::ui::map_banner. |
| `port.yolo.modern_explosions` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала каждый спрайт дыма hit_grenade_smoke прибавляет к кадру src·(1−src) (blendfunc inv_dst_color one: движок путает имена, выходит SRCBLEND INVSRCCOLOR — sub_4F94F0, sub_4B2E00), пять спрайтов на взрыв (density*4+1, sub_4D7D00) и четыре взрыва на очередь battlemaster дают почти белое пятно; аддитивные слои (add, src_alpha one) обрезаются по каналам. Порт с галкой копит огонь в буфер Rgba16Float и сжимает яркость с сохранением оттенка, дым — суммой с мягким потолком (одно наложение на облако), спрайты гаснут у геометрии по глубине. Читает level::gpu::modern_fx. |
| `port.yolo.music_no_heavy` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала потолка темы нет (sub_50E110: пороги 50/100). Читает logic::audio::music. |
| `port.yolo.music_peace_only` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала такого нет (sub_50E110). Читает logic::audio::music. |
| `port.yolo.object_labels` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала Tab подписывает только сущности со слотом 21 = sub_443F20 (RealEntity, Person, Vehicle; обход sub_401950); двери и пульты — DynObject без этого слота. «Сюжет» — объект из sscene_obj.txt карты или из on_use(...) кампании. Читает level::scene::ui::object_labels. |
| `port.yolo.pathfinding` | int | 0…2 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала один способ (sub_55A080 + sub_55A720). Проверка в коде — logic::path::PathAlgo::configured(). |
| `port.yolo.peace_hide_move_cost` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала ходовой курсор (MoveCursorMgr::test sub_563700, визитор sub_572470) подписывает цену и вне боя, гейт sub_5C3800 лишь отключает нехватку. Читает level::scene::input::cursor_hints (move_price_line). |
| `port.yolo.push_ally` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала такой возможности нет (его режим «обмен» Swap не подключён и меняет предметы, а не двигает тело). |
| `port.yolo.quiet_quests` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала реплика say всегда открывает окно и ждёт игрока (sub_550FB0). Молчит цепочка, которую завёл щелчок по персонажу, если она про квест (обработчик квеста, addrec/eraserec/qsend, триггер-напоминание) и в ней нет add_hero/force_add_hero; реплики катсцен показываются. kdgame::logic::pol::quiet_talk. |
| `port.yolo.run_accuracy_penalty` | int | 0…300 | 100 | — | YOLO | — | применяется: Ключ порта: множитель штрафа DecAccuracyDrv (sub_5C0720: (клеток-1) × accuracy_fall_factor из unit_inv.txt); восстановление 20 за ход (sub_530710, 0x703EF4) не меняется. Читает logic::accuracy::run_penalty_percent. |
| `port.yolo.script_doors_no_wait` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала PoL::DoorAct (0x62FFA0/0x630040) держит очередь актов на клип двери + 0.2 с, а пока очередь непуста, ввод игрока не читается (sub_510260). Читает level::scene::script_world (door). |
| `port.yolo.skip_cutscenes` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала пропуска катсцены нет — ScriptSceneScreen не обрабатывает клавиши, у ScriptSceneAct нет входа «прервать». Промотка — те же шаги логики по 10 мс, только без показа и чаще (skin_ui::GpuScene::fast_forward), реплики закрываются сами. |
| `port.yolo.sort_hotkey` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала сортировки нет, под открытым экраном клавиши мира мертвы (EmptyInputManager). Читает level::scene::ui::backpack_sort (sort_inventory_hotkey). |
| `port.yolo.squad_group` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала игрок выделяет одно тело (GameForm+0x30), групповая ходьба PoL::MultiMoveActivity (sub_5ADBC0) есть только у скриптов. Читает level::scene::tactical::squad_group. |
| `port.yolo.stray_kills_no_grudge` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала любое убийство персонажем отряда члена фракции ссорит фракцию с игроком (EnemyDetector sub_575330 → sub_577D30), убийцей взрыва считается бросивший или убивший взорвавшуюся машину. С галкой ссору пишет только смерть той цели, в которую целились; сигналы сценария on_kill/on_dead не меняются. Читает level::scene::audio::death_strategies (enemy_detector_hears_a_death). |
| `port.yolo.undo_move` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала отмены хода нет. |
| `port.yolo.voice_command_chance` | int | 0…100 | 100 | — | YOLO | — | применяется: Ключ порта: множитель шанса клетки move command / attack command (sub_445AD0). Действует при YOLO mode. |
| `port.yolo.voice_lazy_npc_chance` | int | 0…100 | 100 | — | YOLO | — | применяется: Ключ порта: множитель шанса клетки lazy (sub_444510/sub_445AD0) для тел не стороны игрока. |
| `port.yolo.voice_lazy_player_chance` | int | 0…100 | 100 | — | YOLO | — | применяется: Ключ порта: множитель шанса клетки lazy (sub_444510/sub_445AD0) для тел стороны игрока. |
| `port.yolo.voice_miss_chance` | int | 0…100 | 100 | — | YOLO | — | применяется: Ключ порта: множитель шанса клетки critical miss (sub_583B20 → sub_445AD0). |
| `port.yolo.voice_one_at_a_time` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала арбитраж только внутри банка одного тела (sub_444510). |
| `system.input.sensitivity` | float | 0.5…6.5 | 1.7 | = | Управление | R: sub_47FED0, sub_480BD0, sub_4AE070; W: sub_40A090 | применяется |
| `system.sound.themes` | bool | 0/1 | 1 | — | Звук | — | применяется: Порт читает ключ (level_music); у оригинала чтение не найдено перекрёстными ссылками. |
| `system.video.effectsquality` | float | 0…1 | 1 | = | Видео | R: sub_47FFE0; W: sub_409EC0 | применяется |
| `system.video.gamma` | float | 0.5…3 | 0.8 | 1 | Видео | R: sub_47FFE0, sub_480740, sub_4AE070; W: sub_409FC0 | применяется |
| `system.video.lightmaps` | bool | 0/1 | 1 | = | Видео | R: sub_41EF70, sub_420670, sub_4B2E00 | применяется |
| `system.video.reflection` | bool | 0/1 | 1 | = | Видео | R: sub_4B2E00 | применяется: Оригинал кладёт флаг при создании материалов (sub_4B2E00), перебор проходов (sub_4B4CA0) пропускает tcGen reflection; порт отбрасывает такие проходы при сборке уровня. Действует со следующей загрузки уровня. |
| `system.video.shadowquality` | int | 0…6 | 6 | = | Видео | R: sub_43DE80, sub_43E140, sub_451270, sub_4516E0, sub_47FFE0; W: sub_40A230 | применяется: 0 — NullShadow (без теней), 1 — SimpleShadow (sub_451D30): пятно simpleshadow.tga по габариту меша в базисе света (sub_451F10), 2…6 — ComplexShadow: силуэт со стороной 1 << качество (4…64). Порт строит пятно тем же четырёхугольником, что силуэт; проекции на неровности геометрии (vt[17]) нет. |
| `system.video.shadowrate` | float | 0…1 | 0.1 | — | Видео | R: sub_43CE20, sub_43CF30 | применяется: На экране настроек оригинала ползунка нет. |

## Параметры запуска порта (не ключи `system.cfg`)

У оригинала флаги командной строки мертвы (`sub_43D2D0`), эти добавлены портом; `kdrport-options` хранит выбор в `launcher.cfg` в папке пользователя KDRPort (рядом с `port.cfg`, один на все игры) и передаёт при «Запуск игры». Прочие флаги (`-level`, `-load`, `-config`, `-pose`, `-entry`, `-phase`, `-give`, `-rngseed`, `-seedanger`, `-scenario`, `-headless`, `-debugport`, `-fs`/`-windowed`) — только для разработчиков, см. `crates/kdgame/src/core/cli.rs`; `-fs`/`-windowed` перекрывают `port.window.mode` на один запуск.

| Флаг | Название | Происхождение |
|---|---|---|
| `-nointro` | Пропускать заставки при запуске | порт |
| `-nofilms` | Пропускать ролики в игре | порт |
| `-console` | Консоль | порт |
| `-path-preview` | Предпросмотр пути под курсором | порт |
| `-freelook` | Свободный осмотр мышью | порт |
| `-sandbox` | Песочница | порт |
| `-possess-any` | Управлять любым телом | порт |
| `-autoturn` | Автоматически завершать ход игрока | порт |
| `-debugport 7777` | Отладочный порт 7777 | порт |
| `-notriggers` | Без сюжета | порт |

## Снятые с поддержки ключи оригинала ({ОТСТ решение владельца})

Устаревшее железо (DirectDraw/Direct3D 7, тройная буферизация, сжатие текстур, звуковой драйвер, сеть) и ключи, которых не читает даже оригинал. Порт их не регистрирует: при чтении игнорирует, при записи не пишет; в `Options` их нет. Файл порта отделён от оригинала, так что стоковому `Options.exe` это не мешает.

- `game.cursor_refreshtime`
- `game.mark_exit_zone`
- `game.mark_lands`
- `game.player`
- `game.show_banner`
- `game.show_fos`
- `system.net.refreshtime`
- `system.sound.type`
- `system.sound.update_freq`
- `system.video.bpp`
- `system.video.device`
- `system.video.driver`
- `system.video.freq`
- `system.video.intel`
- `system.video.mipmap`
- `system.video.texquality`
- `system.video.tl_optimization`
- `system.video.triple`
- `system.video.usecompressing`
- `system.video.width`
- `system.video.height`
- `system.video.windowed`

## Задачи (оригинал применяет, порт пока нет)


## Клавиши (`keys.cfg` в папке пользователя KDRPort, одна раскладка на все игры)

Файл раскладки отдельный от `system.cfg`: строки `port.key.<действие> "Имя Имя"`, имена клавиш — как у `winit::keyboard::KeyCode` (`KeyR`, `Enter`, `NumpadAdd`, …). Пустое значение — действие без клавиши, нет строки — клавиши по умолчанию; незнакомое имя пропускается. Окно `kdrport-options`, вкладка «Управление», переназначает клавиши захватом и предупреждает, если одна клавиша стоит на двух действиях (при споре выигрывает действие, стоящее раньше в таблице). Таблицу пишет `options::keymap::render_markdown`.

Не переназначаются: `Esc` (каскад закрытия окон и выход), модификаторы Shift/Ctrl/Alt/Cmd, клавиши внутри окон (подтверждение вопросов, ввод текста, окно сейвов, закрытие реплики).

| Действие | Название | Раздел | Режим | Откуда | Умолчание | Работает |
|---|---|---|---|---|---|---|
| `port.key.end_turn` | Передать ход | Отряд | нажатие | оригинал | `Enter` `NumpadEnter` | да |
| `port.key.next_squad` | Следующий персонаж | Отряд | нажатие | оригинал | `KeyN` | да |
| `port.key.hero_slot_1` | Персонаж 1 | Отряд | нажатие | оригинал | `Digit1` | да |
| `port.key.hero_slot_2` | Персонаж 2 | Отряд | нажатие | оригинал | `Digit2` | да |
| `port.key.hero_slot_3` | Персонаж 3 | Отряд | нажатие | оригинал | `Digit3` | да |
| `port.key.hero_slot_4` | Персонаж 4 | Отряд | нажатие | оригинал | `Digit4` | да |
| `port.key.hero_slot_5` | Персонаж 5 | Отряд | нажатие | оригинал | `Digit5` | да |
| `port.key.hero_slot_6` | Персонаж 6 | Отряд | нажатие | оригинал | `Digit6` | да |
| `port.key.hero_slot_7` | Персонаж 7 | Отряд | нажатие | оригинал | `Digit7` | да |
| `port.key.hero_slot_8` | Персонаж 8 | Отряд | нажатие | оригинал | `Digit8` | да |
| `port.key.hero_slot_9` | Значки 9 | Отряд | нажатие | оригинал | `Digit9` | да |
| `port.key.hero_slot_10` | Значки 0 | Отряд | нажатие | оригинал | `Digit0` | да |
| `port.key.bring_walker` | Довести персонажа до цели | Отряд | нажатие | оригинал | `KeyC` | да |
| `port.key.run` | Бег / стойка | Управление персонажем | нажатие | оригинал | `KeyR` | да |
| `port.key.crouch` | Сесть / встать | Управление персонажем | нажатие | оригинал | `KeyS` | да |
| `port.key.stand_up` | Встать | Управление персонажем | нажатие | оригинал | `KeyW` | да |
| `port.key.reload` | Перезарядить | Управление персонажем | нажатие | оригинал | `KeyE` | да |
| `port.key.aimshot` | Прицельный выстрел | Управление персонажем | нажатие | оригинал | `Slash` | да |
| `port.key.snapshot` | Выстрел навскидку | Управление персонажем | нажатие | оригинал | `Period` | да |
| `port.key.autoshot` | Очередь | Управление персонажем | нажатие | оригинал | `Comma` | да |
| `port.key.fast_access` | Быстрый доступ к рюкзаку | Управление персонажем | нажатие | оригинал | `KeyB` | да |
| `port.key.prev_item` | Предыдущий предмет быстрого доступа | Управление персонажем | нажатие | оригинал | `BracketLeft` | да |
| `port.key.next_item` | Следующий предмет быстрого доступа | Управление персонажем | нажатие | оригинал | `BracketRight` | да |
| `port.key.hack_mode` | Взлом (удерживать) | Управление персонажем | удержание | оригинал | `KeyH` | да |
| `port.key.swap_modifier` | Обмен (удерживать) | Управление персонажем | удержание | оригинал | `KeyG` | да |
| `port.key.journal` | Журнал | UI | нажатие | оригинал | `KeyJ` | да |
| `port.key.inventory` | Инвентарь | UI | нажатие | оригинал | `KeyI` | да |
| `port.key.menu` | Меню | UI | нажатие | оригинал | `KeyM` | да |
| `port.key.quick_save` | Быстрое сохранение | UI | нажатие | оригинал | `F5` | да |
| `port.key.quick_load` | Быстрая загрузка | UI | нажатие | оригинал | `F9` | да |
| `port.key.helper_hint` | Подсказка «Помощника» | UI | нажатие | оригинал | `F1` | да |
| `port.key.messages_expand` | Лента сообщений: больше | UI | нажатие с автоповтором | оригинал | `NumpadAdd` | да |
| `port.key.messages_collapse` | Лента сообщений: меньше | UI | нажатие с автоповтором | оригинал | `NumpadSubtract` | да |
| `port.key.camera_up` | Камера: вперёд (наклон вверх) | Камера и подписи | удержание | оригинал | `ArrowUp` | да |
| `port.key.camera_down` | Камера: назад (наклон вниз) | Камера и подписи | удержание | оригинал | `ArrowDown` | да |
| `port.key.camera_left` | Камера: влево | Камера и подписи | удержание | оригинал | `ArrowLeft` | да |
| `port.key.camera_right` | Камера: вправо | Камера и подписи | удержание | оригинал | `ArrowRight` | да |
| `port.key.camera_raise` | Камера: выше | Камера и подписи | удержание | оригинал | `PageUp` | да |
| `port.key.camera_lower` | Камера: ниже | Камера и подписи | удержание | оригинал | `PageDown` | да |
| `port.key.center_camera` | Камера к выбранному персонажу | Камера и подписи | нажатие | оригинал | `Space` | да |
| `port.key.person_camera` | Вид из глаз | Камера и подписи | нажатие | оригинал | `KeyY` | да |
| `port.key.roofs` | Крыши | Камера и подписи | нажатие | оригинал | `Home` | да |
| `port.key.show_labels` | Подписи над головами (удерживать) | Камера и подписи | удержание | оригинал | `Tab` | да |
| `port.key.show_zones` | Зоны видимости (удерживать) | Камера и подписи | удержание | оригинал | `KeyL` | да |
| `port.key.reset_camera` | Сбросить камеру | Дополнительно | нажатие с автоповтором | порт | `KeyF` | да |
| `port.key.tactical_cursor` | Свободная камера | Дополнительно | нажатие | порт | `KeyT` | да |
| `port.key.medikit` | Аптечка | Дополнительно | нажатие | порт | `KeyK` | да |
| `port.key.squad_columns_show` | Показать второй столбик персонажей (+) | Дополнительно | нажатие | порт | `Equal` | да |
| `port.key.squad_columns_hide` | Свернуть второй столбик персонажей (−) | Дополнительно | нажатие | порт | `Minus` | да |
| `port.key.undo_move` | Отменить ход | Дополнительно | нажатие | порт | `KeyZ` | да |
| `port.key.select_all` | Выделить весь отряд | Дополнительно | нажатие | порт | `KeyA` | да |
| `port.key.sort_inventory` | Сортировка инвентаря | Дополнительно | нажатие | порт | `KeyS` | да |
| `port.key.fps_overlay` | Счётчик кадров | Дополнительно | нажатие | порт | `KeyU` | да |
| `port.key.stats_overlay` | Статистика игры | Дополнительно | нажатие | порт | `KeyP` | да |
| `port.key.push_aside` | Подвинуть NPC | Дополнительно | удержание | порт | `KeyD` | да |
| `port.key.possess_any` | Управлять любым | Режим разработчика | нажатие | отладка | `KeyP` | да |
| `port.key.god_squad` | Неуязвимость отряда | Режим разработчика | нажатие | отладка | `KeyQ` | да |
| `port.key.cheat_health` | Здоровье отряда 999 | Режим разработчика | нажатие | отладка | `KeyA` | да |
| `port.key.cheat_mp` | Очки действия 999 | Режим разработчика | нажатие | отладка | `KeyO` | да |
| `port.key.hex_inspector` | Инспектор хекса | Режим разработчика | нажатие | отладка | `KeyX` | да |
| `port.key.scene_dump` | Снимок сцены | Режим разработчика | нажатие | отладка | `F11` `Backslash` | да |
| `port.key.console_toggle` | Открыть консоль | Консоль | нажатие | порт | `Backquote` | да |
