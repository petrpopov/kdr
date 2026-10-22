# Справка по KDRPort

Что делает каждая настройка, какие у неё значения, когда правка подействует и с чем она связана. Страницы собраны из каталога настроек порта, поэтому не расходятся с игрой. Технические подробности по всем ключам — [`docs/options-keys.md`](../options-keys.md).

## Как устроены настройки

- Настройки игры (`system.*`, `game.*`) — в файле `kdrport_config/system.cfg` рядом с игрой, у каждой игры свои. Настройки порта (`port.*`), клавиши (`keys.cfg`) и флаги запуска (`launcher.cfg`) — одни на все игры, в папке настроек KDRPort (файл `port.cfg`). Меняются в окне `kdrport-options`, часть — во внутриигровом окне настроек; консоль игры (`set <ключ> <значение>`) — только в режиме разработчика.
- Правку, сделанную при запущенной игре, игра подхватывает сама. Когда подействует каждый ключ, сказано в его разделе.
- Ключи `port.*` добавил порт, остальные есть и в оригинале.
- Клавиши лежат в отдельном файле и описаны на странице «Управление».

## Настройки по группам

### [Видео](video.md)

Окно, картинка, тени и освещение.

- [`port.window.mode`](video.md#portwindowmode) — Режим окна
- [`port.window.width`](video.md#portwindowwidth) — Ширина
- [`port.window.height`](video.md#portwindowheight) — Высота
- [`system.video.gamma`](video.md#systemvideogamma) — Гамма
- [`system.video.lightmaps`](video.md#systemvideolightmaps) — Карты освещения
- [`system.video.shadowquality`](video.md#systemvideoshadowquality) — Качество теней
- [`system.video.effectsquality`](video.md#systemvideoeffectsquality) — Качество эффектов
- [`game.animaquality`](video.md#gameanimaquality) — Качество анимации
- [`port.window.maximized`](video.md#portwindowmaximized) — Открывать окно развёрнутым
- [`port.window.remember_size`](video.md#portwindowremember_size) — Запоминать размер окна
- [`system.video.reflection`](video.md#systemvideoreflection) — Отражения
- [`system.video.shadowrate`](video.md#systemvideoshadowrate) — Период обновления теней, с

### [Звук](sound.md)

Громкости и музыка.

- [`game.sound.musicvol`](sound.md#gamesoundmusicvol) — Громкость музыки
- [`game.sound.effectsvol`](sound.md#gamesoundeffectsvol) — Громкость эффектов
- [`game.sound.ambientvol`](sound.md#gamesoundambientvol) — Громкость окружения
- [`game.sound.voicesvol`](sound.md#gamesoundvoicesvol) — Громкость голосов
- [`system.sound.themes`](sound.md#systemsoundthemes) — Музыкальные темы

### [Управление](input.md)

Мышь и клавиши; список клавиш ниже.

- [`system.input.sensitivity`](input.md#systeminputsensitivity) — Чувствительность мыши

### [Игровой процесс](gameplay.md)

Скорость, сложность и следы на карте.

- [`game.type`](gameplay.md#gametype) — Сложность игры
- [`game.anispeed`](gameplay.md#gameanispeed) — Скорость анимации
- [`game.environment`](gameplay.md#gameenvironment) — Фон на локациях
- [`game.helper`](gameplay.md#gamehelper) — Подсказки помощника
- [`game.dynamic_lights`](gameplay.md#gamedynamic_lights) — Динамическое освещение
- [`game.marks_on_walls`](gameplay.md#gamemarks_on_walls) — Следы на стенах

### [Камера](camera.md)

За кем следит камера и как быстро едет.

- [`game.camera_speed`](camera.md#gamecamera_speed) — Скорость камеры
- [`game.hidden_movement.enemy_related.move`](camera.md#gamehidden_movementenemy_relatedmove) — Следить за движением: враги
- [`game.hidden_movement.enemy_related.shoot`](camera.md#gamehidden_movementenemy_relatedshoot) — Следить за стрельбой: враги
- [`game.hidden_movement.friend_related.move`](camera.md#gamehidden_movementfriend_relatedmove) — Следить за движением: союзники
- [`game.hidden_movement.friend_related.shoot`](camera.md#gamehidden_movementfriend_relatedshoot) — Следить за стрельбой: союзники
- [`game.hidden_movement.neutral_related.move`](camera.md#gamehidden_movementneutral_relatedmove) — Следить за движением: нейтральные
- [`game.hidden_movement.neutral_related.shoot`](camera.md#gamehidden_movementneutral_relatedshoot) — Следить за стрельбой: нейтральные
- [`game.hidden_movement.civilian_humans_traders.move`](camera.md#gamehidden_movementcivilian_humans_tradersmove) — Следить за движением: гражданские и торговцы
- [`game.hidden_movement.civilian_humans_traders.shoot`](camera.md#gamehidden_movementcivilian_humans_tradersshoot) — Следить за стрельбой: гражданские и торговцы
- [`game.hidden_movement.civilian_vehicles.move`](camera.md#gamehidden_movementcivilian_vehiclesmove) — Следить за движением: гражданская техника
- [`game.hidden_movement.civilian_vehicles.shoot`](camera.md#gamehidden_movementcivilian_vehiclesshoot) — Следить за стрельбой: гражданская техника

### [Интерфейс](interface.md)

Подсветки на карте и размер интерфейса.

- [`game.mark_path`](interface.md#gamemark_path) — Показывать путь перемещения
- [`game.mark_wave_front`](interface.md#gamemark_wave_front) — Показывать доступную область перемещений
- [`port.ui.scale`](interface.md#portuiscale) — Масштаб интерфейса в уровне

### [YOLO](yolo.md)

Всё, что порт добавил от себя: вид меню и загрузки, звук, журнал, консоль и «затеи». Затеи работают только при включённом `port.yolo.enabled`.

- [`port.console.enabled`](yolo.md#portconsoleenabled) — Консоль на тильде
- [`port.debug.enabled`](yolo.md#portdebugenabled) — Режим разработчика
- [`port.loading.blur_background`](yolo.md#portloadingblur_background) — Размытый фон экрана загрузки
- [`port.loading.native_size`](yolo.md#portloadingnative_size) — Экран загрузки в родном размере
- [`port.log.enabled`](yolo.md#portlogenabled) — Записывать лог запуска
- [`port.menu.blur_background`](yolo.md#portmenublur_background) — Размытый фон меню
- [`port.menu.blur_brightness`](yolo.md#portmenublur_brightness) — Яркость размытого фона
- [`port.menu.native_size`](yolo.md#portmenunative_size) — Главное меню в родном размере
- [`port.sound.hover_fallback`](yolo.md#portsoundhover_fallback) — Звук при наведении на кнопки
- [`port.yolo.auto_sort`](yolo.md#portyoloauto_sort) — Автосортировка рюкзака
- [`port.yolo.autosave_level`](yolo.md#portyoloautosave_level) — Автосейв при смене карты
- [`port.yolo.autosave_level_name`](yolo.md#portyoloautosave_level_name) — Имя автосейва смены карты
- [`port.yolo.autosave_turn`](yolo.md#portyoloautosave_turn) — Автосейв перед концом хода
- [`port.yolo.autosave_turn_name`](yolo.md#portyoloautosave_turn_name) — Имя автосейва хода
- [`port.yolo.big_squad`](yolo.md#portyolobig_squad) — Отряд больше шести
- [`port.yolo.board_trams`](yolo.md#portyoloboard_trams) — Садиться в трамвай
- [`port.yolo.buy_to_backpack`](yolo.md#portyolobuy_to_backpack) — Покупка сразу в рюкзак
- [`port.yolo.carry_robots`](yolo.md#portyolocarry_robots) — Взломанные роботы едут с отрядом
- [`port.yolo.carry_transport`](yolo.md#portyolocarry_transport) — Машина едет с отрядом
- [`port.yolo.close_open_doors`](yolo.md#portyoloclose_open_doors) — Закрывать открытые двери щелчком
- [`port.yolo.concurrent_orders`](yolo.md#portyoloconcurrent_orders) — Приказы нескольким бойцам
- [`port.yolo.debug_port`](yolo.md#portyolodebug_port) — Отладочный порт
- [`port.yolo.disarmed_driver`](yolo.md#portyolodisarmed_driver) — Безоружная техника высаживает водителя
- [`port.yolo.door_speed`](yolo.md#portyolodoor_speed) — Скорость дверей, %
- [`port.yolo.enabled`](yolo.md#portyoloenabled) — YOLO mode
- [`port.yolo.fps_counter`](yolo.md#portyolofps_counter) — Счётчик кадров
- [`port.yolo.game_stats`](yolo.md#portyologame_stats) — Статистика игры
- [`port.yolo.hide_ai_brawl`](yolo.md#portyolohide_ai_brawl) — Не показывать бой ИИ с ИИ
- [`port.yolo.implant_extraction`](yolo.md#portyoloimplant_extraction) — Извлечение имплантов с последствиями
- [`port.yolo.keep_vehicles`](yolo.md#portyolokeep_vehicles) — Сохранять машину
- [`port.yolo.map_banner`](yolo.md#portyolomap_banner) — Надпись «Карта загружена»
- [`port.yolo.map_banner_seconds`](yolo.md#portyolomap_banner_seconds) — Время надписи, с
- [`port.yolo.modern_explosions`](yolo.md#portyolomodern_explosions) — Современные взрывы
- [`port.yolo.music_no_heavy`](yolo.md#portyolomusic_no_heavy) — Не включать тяжёлую тему боя
- [`port.yolo.music_peace_only`](yolo.md#portyolomusic_peace_only) — Всегда мирная музыка
- [`port.yolo.object_labels`](yolo.md#portyoloobject_labels) — Подписи объектов по Tab
- [`port.yolo.pathfinding`](yolo.md#portyolopathfinding) — Поиск пути
- [`port.yolo.peace_hide_move_cost`](yolo.md#portyolopeace_hide_move_cost) — Без цены хода вне боя
- [`port.yolo.push_ally`](yolo.md#portyolopush_ally) — Подвинуть союзника
- [`port.yolo.run_accuracy_penalty`](yolo.md#portyolorun_accuracy_penalty) — Штраф точности за бег, %
- [`port.yolo.script_doors_no_wait`](yolo.md#portyoloscript_doors_no_wait) — Не ждать скриптовых дверей
- [`port.yolo.sort_hotkey`](yolo.md#portyolosort_hotkey) — Сортировка инвентаря клавишей
- [`port.yolo.squad_group`](yolo.md#portyolosquad_group) — Выделение отряда группой
- [`port.yolo.stray_kills_no_grudge`](yolo.md#portyolostray_kills_no_grudge) — Случайные жертвы не ссорят с фракцией
- [`port.yolo.undo_move`](yolo.md#portyoloundo_move) — Отмена хода
- [`port.yolo.voice_command_chance`](yolo.md#portyolovoice_command_chance) — Реплики при команде, % от обычного
- [`port.yolo.voice_lazy_npc_chance`](yolo.md#portyolovoice_lazy_npc_chance) — Болтовня от безделья у NPC, % от обычного
- [`port.yolo.voice_lazy_player_chance`](yolo.md#portyolovoice_lazy_player_chance) — Болтовня от безделья у отряда, % от обычного
- [`port.yolo.voice_miss_chance`](yolo.md#portyolovoice_miss_chance) — Реплика после промахов, % от обычного
- [`port.yolo.voice_one_at_a_time`](yolo.md#portyolovoice_one_at_a_time) — Одна фоновая фраза за раз

### [Служебное и устаревшее](legacy.md)

Служебные ключи: обычно их не правят руками.

- [`game.mod`](legacy.md#gamemod) — Модификация
- [`game.movies`](legacy.md#gamemovies) — Просмотренные ролики (маска)
- [`port.overlay.fps_shown`](legacy.md#portoverlayfps_shown) — Счётчик кадров показан
- [`port.overlay.stats_shown`](legacy.md#portoverlaystats_shown) — Статистика игры показана

## Флаги запуска

[Флаги запуска](launch-flags.md): флаги командной строки игры и галки окна запуска.

## Параметры порта

- Файл `kdrport_tuning.toml` в папке настроек KDRPort (рядом с `port.cfg`) — числа самого порта, которых нет в данных игры: камера и обзор мышью, двойной щелчок, страховки хода компьютера, лимиты осколков и обломков, консоль, счётчик кадров. Константы оригинала и правила игры в нём не настраиваются.
- Файла нет — всё по умолчанию; сам он не создаётся. Команда консоли `tuning dump` записывает шаблон со всеми параметрами, справкой, умолчанием и диапазоном; если файл уже есть, рядом появляется `kdrport_tuning.default.toml` с умолчаниями.
- Формат TOML: раздел `[camera]`, строка `wheel_zoom_step = 3.0`. Перекрытие для одной игры — раздел `[game.<игра>.<раздел>]`, игра: `kdr` (ремастер), `vz` («Власть Закона»), `pc18` (доремастер).
- Файл читается при запуске и при каждой загрузке уровня; `tuning reload` в консоли перечитывает сразу, `tuning` показывает отличия от умолчаний (они же пишутся строкой в лог). Неизвестный ключ и значение вне диапазона дают предупреждение в лог и не применяются.
