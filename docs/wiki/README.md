# Справка по KDRPort

Первый запуск, что делает каждая настройка, флаги запуска и HD-ресурсы.

## Начало

### [Первый запуск](getting-started.md)

Где порт ищет игру, установщик без Windows, несколько игр, где лежат настройки и сейвы.

### [Частые вопросы](faq.md)

Игра не находится, нет звука или роликов, чёрный экран, как вернуть всё как в оригинале.

## Настройки

Что делает каждая настройка и какие у неё значения. Где они хранятся:

- `system.*`, `game.*` – файл `kdrport_config/system.cfg` рядом с игрой, у каждой игры свой.
- `port.*`, клавиши и флаги запуска – папка настроек KDRPort (`port.cfg`, `keys.cfg`, `launcher.cfg`), одна на все игры.

### [Видео](video.md)

Окно, картинка, тени и освещение.

- [`port.window.mode`](video.md#portwindowmode) – Режим окна
- [`port.window.width`](video.md#portwindowwidth) – Ширина
- [`port.window.height`](video.md#portwindowheight) – Высота
- [`port.window.maximized`](video.md#portwindowmaximized) – Открывать окно развёрнутым
- [`port.window.remember_size`](video.md#portwindowremember_size) – Запоминать размер окна настроек
- [`port.video.scale3d`](video.md#portvideoscale3d) – Масштаб 3D
- [`system.video.gamma`](video.md#systemvideogamma) – Гамма
- [`system.video.lightmaps`](video.md#systemvideolightmaps) – Карты освещения
- [`system.video.reflection`](video.md#systemvideoreflection) – Отражения
- [`system.video.shadowquality`](video.md#systemvideoshadowquality) – Качество теней
- [`system.video.shadowrate`](video.md#systemvideoshadowrate) – Период обновления теней, с
- [`system.video.effectsquality`](video.md#systemvideoeffectsquality) – Качество эффектов
- [`game.animaquality`](video.md#gameanimaquality) – Качество анимации
- [`game.dynamic_lights`](video.md#gamedynamic_lights) – Динамическое освещение
- [`game.marks_on_walls`](video.md#gamemarks_on_walls) – Следы на стенах
- [`game.environment`](video.md#gameenvironment) – Фон на локациях
- [`port.yolo.modern_explosions`](video.md#portyolomodern_explosions) – Современные взрывы
- [`port.yolo.modern_glass`](video.md#portyolomodern_glass) – Современное стекло

### [Звук](sound.md)

Громкости, музыка и реплики.

- [`game.sound.musicvol`](sound.md#gamesoundmusicvol) – Громкость музыки
- [`game.sound.effectsvol`](sound.md#gamesoundeffectsvol) – Громкость эффектов
- [`game.sound.ambientvol`](sound.md#gamesoundambientvol) – Громкость окружения
- [`game.sound.voicesvol`](sound.md#gamesoundvoicesvol) – Громкость голосов
- [`system.sound.themes`](sound.md#systemsoundthemes) – Музыкальные темы
- [`port.yolo.music_peace_only`](sound.md#portyolomusic_peace_only) – Всегда мирная музыка
- [`port.yolo.music_no_heavy`](sound.md#portyolomusic_no_heavy) – Не включать тяжёлую тему боя
- [`port.yolo.voice_command_chance`](sound.md#portyolovoice_command_chance) – Реплики при команде, % от обычного
- [`port.yolo.voice_miss_chance`](sound.md#portyolovoice_miss_chance) – Реплика после промахов, % от обычного
- [`port.yolo.voice_lazy_player_chance`](sound.md#portyolovoice_lazy_player_chance) – Болтовня от безделья у отряда, % от обычного
- [`port.yolo.voice_lazy_npc_chance`](sound.md#portyolovoice_lazy_npc_chance) – Болтовня от безделья у NPC, % от обычного
- [`port.yolo.voice_one_at_a_time`](sound.md#portyolovoice_one_at_a_time) – Одна фоновая фраза за раз
- [`port.sound.hover_fallback`](sound.md#portsoundhover_fallback) – Звук при наведении на кнопки

### [Управление](input.md)

Мышь и клавиши; список клавиш ниже.

- [`system.input.sensitivity`](input.md#systeminputsensitivity) – Чувствительность мыши

### [Игровой процесс](gameplay.md)

Сложность, скорость, автосейвы и удобства.

- [`game.type`](gameplay.md#gametype) – Сложность игры
- [`game.anispeed`](gameplay.md#gameanispeed) – Скорость анимации
- [`game.helper`](gameplay.md#gamehelper) – Подсказки помощника
- [`port.yolo.autosave_turn`](gameplay.md#portyoloautosave_turn) – Автосейв перед концом хода
- [`port.yolo.autosave_turn_name`](gameplay.md#portyoloautosave_turn_name) – Имя автосейва хода
- [`port.yolo.autosave_level`](gameplay.md#portyoloautosave_level) – Автосейв при смене карты
- [`port.yolo.autosave_level_name`](gameplay.md#portyoloautosave_level_name) – Имя автосейва смены карты
- [`port.yolo.skip_cutscenes`](gameplay.md#portyoloskip_cutscenes) – Промотка катсцен
- [`port.yolo.sort_hotkey`](gameplay.md#portyolosort_hotkey) – Сортировка инвентаря клавишей

### [Камера](camera.md)

За кем следит камера и как быстро едет.

- [`game.camera_speed`](camera.md#gamecamera_speed) – Скорость камеры
- [`game.hidden_movement.enemy_related.move`](camera.md#gamehidden_movementenemy_relatedmove) – Следить за движением: враги
- [`game.hidden_movement.friend_related.move`](camera.md#gamehidden_movementfriend_relatedmove) – Следить за движением: союзники
- [`game.hidden_movement.neutral_related.move`](camera.md#gamehidden_movementneutral_relatedmove) – Следить за движением: нейтральные
- [`game.hidden_movement.civilian_humans_traders.move`](camera.md#gamehidden_movementcivilian_humans_tradersmove) – Следить за движением: гражданские и торговцы
- [`game.hidden_movement.civilian_vehicles.move`](camera.md#gamehidden_movementcivilian_vehiclesmove) – Следить за движением: гражданская техника
- [`game.hidden_movement.enemy_related.shoot`](camera.md#gamehidden_movementenemy_relatedshoot) – Следить за стрельбой: враги
- [`game.hidden_movement.friend_related.shoot`](camera.md#gamehidden_movementfriend_relatedshoot) – Следить за стрельбой: союзники
- [`game.hidden_movement.neutral_related.shoot`](camera.md#gamehidden_movementneutral_relatedshoot) – Следить за стрельбой: нейтральные
- [`game.hidden_movement.civilian_humans_traders.shoot`](camera.md#gamehidden_movementcivilian_humans_tradersshoot) – Следить за стрельбой: гражданские и торговцы
- [`game.hidden_movement.civilian_vehicles.shoot`](camera.md#gamehidden_movementcivilian_vehiclesshoot) – Следить за стрельбой: гражданская техника

### [Интерфейс](interface.md)

Подсветки и надписи на карте, размер интерфейса, вид меню и загрузки.

- [`game.mark_path`](interface.md#gamemark_path) – Показывать путь перемещения
- [`game.mark_wave_front`](interface.md#gamemark_wave_front) – Показывать доступную область перемещений
- [`port.ui.scale`](interface.md#portuiscale) – Масштаб интерфейса в уровне
- [`port.hd_art`](interface.md#porthd_art) – HD-картинки и ролики
- [`port.yolo.peace_hide_move_cost`](interface.md#portyolopeace_hide_move_cost) – Без цены хода вне боя
- [`port.yolo.map_banner`](interface.md#portyolomap_banner) – Надпись «Карта загружена»
- [`port.yolo.map_banner_seconds`](interface.md#portyolomap_banner_seconds) – Время надписи, с
- [`port.yolo.fps_counter`](interface.md#portyolofps_counter) – Счётчик кадров
- [`port.yolo.game_stats`](interface.md#portyologame_stats) – Статистика игры
- [`port.menu.blur_background`](interface.md#portmenublur_background) – Размытый фон меню
- [`port.menu.blur_brightness`](interface.md#portmenublur_brightness) – Яркость размытого фона
- [`port.menu.native_size`](interface.md#portmenunative_size) – Главное меню в родном размере
- [`port.loading.blur_background`](interface.md#portloadingblur_background) – Размытый фон экрана загрузки
- [`port.loading.native_size`](interface.md#portloadingnative_size) – Экран загрузки в родном размере

### [YOLO](yolo.md)

Опции порта, которые меняют механику и игровой процесс. Работают только при включённом `port.yolo.enabled`.

- [`port.yolo.enabled`](yolo.md#portyoloenabled) – Режим YOLO
- [`port.yolo.big_squad`](yolo.md#portyolobig_squad) – Отряд больше шести
- [`port.yolo.squad_group`](yolo.md#portyolosquad_group) – Выделение отряда группой
- [`port.yolo.concurrent_orders`](yolo.md#portyoloconcurrent_orders) – Приказы нескольким персонажам
- [`port.yolo.undo_move`](yolo.md#portyoloundo_move) – Отмена хода
- [`port.yolo.push_ally`](yolo.md#portyolopush_ally) – Подвинуть союзника
- [`port.yolo.run_accuracy_penalty`](yolo.md#portyolorun_accuracy_penalty) – Штраф точности за бег, %
- [`port.yolo.implant_extraction`](yolo.md#portyoloimplant_extraction) – Извлечение имплантов с последствиями
- [`port.yolo.disarmed_driver`](yolo.md#portyolodisarmed_driver) – Безоружная техника высаживает водителя
- [`port.yolo.stray_kills_no_grudge`](yolo.md#portyolostray_kills_no_grudge) – Случайные жертвы не ссорят с фракцией
- [`port.yolo.hide_ai_brawl`](yolo.md#portyolohide_ai_brawl) – Не показывать бой ИИ с ИИ
- [`port.yolo.pathfinding`](yolo.md#portyolopathfinding) – Алгоритм поиска пути
- [`port.yolo.close_open_doors`](yolo.md#portyoloclose_open_doors) – Закрывать открытые двери
- [`port.yolo.open_doors_on_way`](yolo.md#portyoloopen_doors_on_way) – Открывать двери по пути
- [`port.yolo.script_doors_no_wait`](yolo.md#portyoloscript_doors_no_wait) – Не ждать скриптовых дверей
- [`port.yolo.door_speed`](yolo.md#portyolodoor_speed) – Скорость дверей, %
- [`port.yolo.board_trams`](yolo.md#portyoloboard_trams) – Возможность ездить в трамвае
- [`port.yolo.carry_transport`](yolo.md#portyolocarry_transport) – Машина едет с отрядом
- [`port.yolo.carry_robots`](yolo.md#portyolocarry_robots) – Взломанные роботы едут с отрядом
- [`port.yolo.keep_vehicles`](yolo.md#portyolokeep_vehicles) – Сохранять машину
- [`port.yolo.auto_sort`](yolo.md#portyoloauto_sort) – Автосортировка рюкзака
- [`port.yolo.buy_to_backpack`](yolo.md#portyolobuy_to_backpack) – Покупка сразу в рюкзак
- [`port.yolo.object_labels`](yolo.md#portyoloobject_labels) – Подписи объектов по Tab
- [`port.yolo.quiet_quests`](yolo.md#portyoloquiet_quests) – Квесты без разговоров

### [Отладка](debug.md)

Режим разработчика, журнал, консоль и отладочный порт.

- [`port.debug.enabled`](debug.md#portdebugenabled) – Режим разработчика
- [`port.log.enabled`](debug.md#portlogenabled) – Лог запуска
- [`port.console.enabled`](debug.md#portconsoleenabled) – Консоль
- [`port.yolo.debug_port`](debug.md#portyolodebug_port) – Отладочный порт

### [Флаги запуска](launch-flags.md)

Флаги командной строки игры и галки окна запуска.

## HD-ресурсы

### [HD-ресурсы](hd-resources.md)

Интерфейс в 4× и ролики в 2×: загрузка во вкладке «HD-ресурсы» окна настроек.

## Файл параметров

`kdrport_tuning.toml` в папке настроек KDRPort: камера, двойной щелчок, лимиты осколков и прочие числа. Файла нет – всё по умолчанию. Команда консоли `tuning dump` записывает шаблон со всеми параметрами, `tuning reload` перечитывает файл.
