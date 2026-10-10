# Настройки порта (`system.cfg`): все ключи

Файл порта: `<каталог игры>/kdr_config/system.cfg` (общий для игры и `kdr-options`). Документ создаёт `options::catalog::render_markdown` (`cargo run -p options_ui -- --keys-md`); тест `catalog_doc_is_in_sync` следит, чтобы он не разошёлся с каталогом.

«Читает оригинал» — функции `kdgame.exe`, где стоит строка ключа (`R` — читатели, `W` — писатели экрана настроек). «Порт» — применяет ли ключ наш код. «Options.exe» — умолчание старого `Options.exe`, если оно другое.

| Ключ | Тип | Диапазон | Умолчание | Options.exe | Группа | Читает оригинал | Порт |
|---|---|---|---|---|---|---|---|
| `game.animaquality` | float | 0…1 | 1 | = | Видео | R: sub_441F00, sub_4423B0; читатель поля: sub_44AF50 | применяется: Разброс метки времени обновления тела: dt поворота на месте = кадр − (r−0.5)/(62·q). Анимация и ходьба идут по истинному времени. |
| `game.anispeed` | float | 0.5…5 | 1.5 | 3 | Игровой процесс | R: sub_441F00, sub_4423B0, sub_47FED0; W: sub_409D70 | применяется |
| `game.camera_speed` | float | 0.5…5 | 1.5 | 1 | Камера | R: sub_402CF0, sub_47FED0; W: sub_409DD0 | применяется |
| `game.dynamic_lights` | bool | 0/1 | 1 | = | Игровой процесс | R: sub_41EF70, sub_47FFE0, sub_414F30; W: sub_409E70 | применяется: Настоящих ламп у оригинала нет (SetLight не вызывается): «динамический свет» — декали dynlight/flash_dynlight (смешивание one one) с временем жизни. Флаг пишется в уровень (sub_41EF70, поле +2268); читает его покадровое обновление декалей sub_414F30: у dmark и blood включает перекраску вершин и спад по SwitchTime; у splash линейный спад идёт всегда. Порт читает флаг при создании декали (particles/factory.rs). Проекции декалей на геометрию (sub_424360) у порта нет — это отдельная задача. |
| `game.environment` | bool | 0/1 | 1 | = | Игровой процесс | R: sub_4133C0, sub_47FFE0; W: sub_409F70 | применяется |
| `game.helper` | bool | 0/1 | 1 | = | Игровой процесс | R: sub_509150; W: sub_4D4000, sub_5AB340 | применяется: Помощник вернул ключу жизнь (доремастер, `game.exe`): sub_509150 читает его перед каждым показом, sub_4D4000 пишет 1 при новой игре. В `kdgame.exe` 1.64 ключ только регистрируется. Помечено расхождение с 1.64. |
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
| `port.debug.enabled` | bool | 0/1 | 0 | — | Диагностика | — | применяется: Ключ порта: у оригинала отладочных клавиш нет. |
| `port.loading.blur_background` | bool | 0/1 | 0 | — | Видео | — | применяется: Ключ порта: у оригинала экрана 800×600 в окне нет. |
| `port.loading.native_size` | bool | 0/1 | 1 | — | Видео | — | применяется: Ключ порта: у оригинала экрана 800×600 в окне нет. |
| `port.log.enabled` | bool | 0/1 | 1 | — | Диагностика | — | применяется: Ключ порта: у оригинала лога в файл нет. |
| `port.menu.blur_background` | bool | 0/1 | 1 | — | Видео | — | применяется: Ключ порта: у оригинала полей нет (экран 800×600). |
| `port.menu.blur_brightness` | int | 20…100 | 60 | — | Видео | — | применяется: Ключ порта: у оригинала полей нет. |
| `port.menu.native_size` | bool | 0/1 | 0 | — | Видео | — | применяется: Ключ порта: у оригинала окно всегда 800×600 и меню 1:1. |
| `port.sound.hover_fallback` | bool | 0/1 | 0 | — | Звук | — | применяется: Ключ порта: у оригинала в окне настроек наведение молчит (слот button_sound_selected пуст). |
| `port.ui.scale` | int | 0…5 | 0 | — | Интерфейс | — | применяется: Ключ порта: у оригинала фиксированный интерфейс 640×480. Режимы: авто, ×1…×4, как в ОС. |
| `port.window.height` | int | 600…4320 | 1200 | — | Видео | — | применяется: Ключ порта: у оригинала размера окна нет, рендер закреплён на 800×600. Заменяет system.video.height (1024×768, которое никто не читал). |
| `port.window.maximized` | bool | 0/1 | 0 | — | Видео | — | применяется: Ключ порта. |
| `port.window.mode` | int | 0…2 | 0 | — | Видео | — | применяется: Ключ порта: заменяет system.video.windowed (значение переносится при первом чтении). |
| `port.window.remember_size` | bool | 0/1 | 1 | — | Видео | — | применяется: Ключ порта. |
| `port.window.width` | int | 800…7680 | 1600 | — | Видео | — | применяется: Ключ порта: заменяет system.video.width. |
| `port.yolo.enabled` | bool | 0/1 | 0 | — | YOLO | — | применяется: Ключ порта: у оригинала таких затей нет. Проверка в коде — kdgame::core::yolo::enabled(). |
| `system.input.sensitivity` | float | 0.5…6.5 | 1.7 | = | Управление | R: sub_47FED0, sub_480BD0, sub_4AE070; W: sub_40A090 | применяется |
| `system.sound.themes` | bool | 0/1 | 1 | — | Звук | — | применяется: Порт читает ключ (level_music); у оригинала чтение не найдено перекрёстными ссылками. |
| `system.video.effectsquality` | float | 0…1 | 1 | = | Видео | R: sub_47FFE0; W: sub_409EC0 | применяется |
| `system.video.gamma` | float | 0.5…3 | 0.8 | 1 | Видео | R: sub_47FFE0, sub_480740, sub_4AE070; W: sub_409FC0 | применяется |
| `system.video.lightmaps` | bool | 0/1 | 1 | = | Видео | R: sub_41EF70, sub_420670, sub_4B2E00 | применяется |
| `system.video.reflection` | bool | 0/1 | 1 | = | Видео | R: sub_4B2E00 | применяется: Оригинал кладёт флаг при создании материалов (sub_4B2E00), перебор проходов (sub_4B4CA0) пропускает tcGen reflection; порт отбрасывает такие проходы при сборке уровня. Действует со следующей загрузки уровня. |
| `system.video.shadowquality` | int | 0…6 | 6 | = | Видео | R: sub_43DE80, sub_43E140, sub_451270, sub_4516E0, sub_47FFE0; W: sub_40A230 | применяется: 0 — NullShadow (без теней), 1 — SimpleShadow (sub_451D30): пятно simpleshadow.tga по габариту меша в базисе света (sub_451F10), 2…6 — ComplexShadow: силуэт со стороной 1 << качество (4…64). Порт строит пятно тем же четырёхугольником, что силуэт; проекции на неровности геометрии (vt[17]) нет. |
| `system.video.shadowrate` | float | 0…1 | 0.1 | — | Видео | R: sub_43CE20, sub_43CF30 | применяется: На экране настроек оригинала ползунка нет. |

## Параметры запуска порта (не ключи `system.cfg`)

У оригинала флаги командной строки мертвы (`sub_43D2D0`), эти добавлены портом; `kdr-options` хранит выбор в `kdr_config/launcher.cfg` и передаёт при «Запуск игры». Прочие флаги (`-level`, `-load`, `-config`, `-pose`, `-entry`, `-phase`, `-give`, `-rngseed`, `-seedanger`, `-scenario`, `-headless`, `-debugport`, `-fs`/`-windowed`) — только для разработчиков, см. `crates/kdgame/src/core/cli.rs`; `-fs`/`-windowed` перекрывают `port.window.mode` на один запуск.

| Флаг | Название | Происхождение |
|---|---|---|
| `-nointro` | Пропускать заставки при запуске | порт |
| `-nofilms` | Пропускать ролики в игре | порт |
| `-console` | Консоль отладки | порт |
| `-path-preview` | Предпросмотр пути под курсором | порт |
| `-freelook` | Свободный осмотр мышью | порт |
| `-sandbox` | Песочница (вне боя на весь уровень) | порт |
| `-possess-any` | Управлять любым телом | порт |
| `-autoturn` | Автоматически завершать ход игрока | порт |
| `-debugport 7777` | Отладочный порт 7777 | порт |
| `-notriggers` | Без сюжета (пустая кампания) | порт |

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

