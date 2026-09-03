# kdr-harness — headless-сценарный прогонщик игры

«Playwright для порта»: та же самая игра (те же сцены, тот же ввод, та же логика),
но **без окна**. Внешние текстовые сценарии гоняются бином без перекомпиляции,
offscreen-рендер делается только по команде `screenshot`.

```bash
# прогон сценария (требует KDR_GAME_DIR с реальными данными):
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
    cargo run -p kdr-harness -- run crates/harness/scenarios/menu_start.kdr
# отчёты: harness/scenarios/out/<имя>/report.json + trace.jsonl; итог -- в stdout по-русски
```

## Как обходит окно

| В живом окне | В прогонщике |
|---|---|
| winit `EventLoop` + `SceneRuntime` | свой цикл: тик 16 мс + [`skin_ui::window::InputRouter`] (тот же транслятор ввода) |
| размер кадра пишет `GameScene::render` | шов `GameScene::debug_set_frame_size` (1280×720) при смене сцены |
| тип сцены после `Switch` невидим | трейт-шов `as_any`/`as_any_mut` (skin_ui::scene) → даункаст `MenuScene`/`GameScene` |
| Present на экран | ничего; PNG только по `screenshot` (Canvas-сцены — CPU, игра — лениво поднятый wgpu) |
| звук muffle, lock-файл экземпляра | `SilentPlayer`; `KDR_NO_INSTANCE_LOCK=1` (ставит хост сам) |

Детерминизм: тик фиксированный (16 мс), часы внутриигровые копятся тиками, зерно —
`-rngseed` из сценария (без него — закреплённое зерно библиотеки, не часы).
Сценарий с `-rngseed` повторяется событие в событие (проверено тестом
`rerun_of_the_vision_pilot_repeats_the_trace`). ⚠️ Внутри одного процесса два прогона
подряд не обязаны совпадать: реестр кампании живёт весь процесс (KDR-6).

## DSL сценариев

Построчные команды; `#`-комментарии; имена с пробелами — в кавычках. `=` — точное
сравнение, `~=`/`~` — подстрока. Умолчательный таймаут ожиданий — 600 тиков (~10 с).

### Запуск и ввод

| Команда | Пример | Что делает |
|---|---|---|
| `launch <флаги>` | `launch -level h_house -rngseed 7 -nointro` | запуск игры; флаги те же, что у `kdgame` (`-level`, `-rngseed`, `-sandbox`, `-possess-any`, `-nointro`, `-nofilms`, …). Первый шаг сценария |
| `click ui <имя>` | `click ui game` | клик по кнопке меню (имя виджета) или по виджету открытого экрана/HUD в игре; клик идёт полным пайплайном (`CursorPosition` → `MouseButton` через InputRouter) |
| `click world <hex>` | `click world 4483` | клик по гексу карты (проекция гекса на экран; провал, если камера смотрит в другое место) |
| `click body <имя> [alt]` | `click body toru alt` | клик по телу (проекция позиции на экран); `alt` держит Alt — курсор «использовать» |
| `click icon <n>` | `click icon 0` | клик по `n`-му значку врага |
| `click screen <x> <y>` | `click screen 547 273` | сырой клик в физические пиксели кадра |
| `press <клавиша>` | `press Escape`, `press Y`, `press 3` | нажать и отпустить (Enter/Tab/Escape/Space/Alt/Ctrl/Shift/Home/F5/F9/стрелки, буквы и цифры) |
| `wheel <n>` | `wheel 3` | колесо на `n` делений |
| `skip_film` | | промотать ролик тем же вводом, что у игрока |

### Ожидания и проверки

| Команда | Пример | Что делает |
|---|---|---|
| `wait <n> ticks` | `wait 300 ticks` | прокрутить `n` тиков логики |
| `wait screen <имя> [timeout <n>]` | `wait screen TradeScreen timeout 300` | тикать, пока сцена/экран не станет `<имя>`: `game`, `menu`, `loading`, `film`, `diagnostic`, форма меню (`MainMenu`, `GameMenu`, …), экран игры (`TradeScreen`, `InventoryScreen`, …) или `none` (plain HUD) |
| `wait until <условие> [timeout <n>]` | `wait until trace has shot_start actor~police distinct>=3 timeout 900` | тикать, пока условие не исполнится |
| `expect <условие>` | `expect bodies where subteam=police target!=none` | проверить немедленно; провал валит прогон |

Условия:

- `screen <имя>` — см. `wait screen`;
- `bodies [where <ф=з> …] <предикат>…` — фильтры по полям `sys_name`/`display_name`/`team`/
  `subteam`/`section` (`subteam=police`, `sys_name~=pol`), предикаты над живыми телами:
  `count>=3` (и все операторы `>= <= > < == !=`), `target!=none` / `target=none` (цель ИИ:
  своя или докормленная группой — тот же ответ, что видит машина тела), `hp>=1`, `alive`;
- `trace has <вид> [within <n> ticks] [actor~<подстрока>] [distinct>=<n>]` — событие в трассе.
  Виды: `shot_start`, `shot_hit`, `shot_done`, `walk_start`, `walk_end`, `turn_start`,
  `turn_end`, `spawn`, `death`, `relation`, `screen`. `actor~X` — актёр с именем X **или из
  подкоманды X**; `distinct>=3` — не меньше трёх разных актёров;
- `hp <имя|side> <оп> <n>` — минимум ОЗ среди живых тел под имя/сторону;
- `camera at <hex>` — камера над гексом;
- `trade` — торговля открыта; `say` — открыто окно реплики;
- `message <подстрока>` — подстрока в последних сообщениях панели (ответы экранов:
  «Не хватает денег!», «куплено за N»);
- `turn <player|enemy|civilian>` — чей ход.

### Sandbox-швы (отладочные, поверх `#[doc(hidden)]`-швов `GameScene`)

| Команда | Что делает |
|---|---|
| `sandbox god <team\\|имя> on\\|off` | тело/команда не умирает от пуль (ОЗ зажимается на 1) |
| `sandbox teleport <имя> <hex>` | телепорт на гекс |
| `sandbox teleport_near <имя> <рядом с кем>` | поставить вплотную (позиция «друг + 1.0») — та же геометрия, которой тесты зрения проверяют видимость |
| `sandbox spawn <sys_name> <hex>` | скриптовый спавн + посадка на гекс |
| `sandbox relation <a> <b> <friend\\|enemy\\|neutral>` | сменить отношение фракций (тот же шов, что скриптовый `alignment`) |
| `sandbox mp <n>` | ОД всем живым телам отряда |
| `sandbox freeze_ai on\\|off` | пин небоевого режима (ИИ не думает) |
| `sandbox select <имя>` | выделить тело |
| `sandbox use_body <имя>` | тестовый шов клика по телу без курсора |
| `sandbox open_trade_with <имя>` | открыть прилавок с конкретным торговцем |
| `sandbox open_trade` | capture-шов `debug_open_screen(Trade)` |
| `sandbox seam_click <x> <y>` | L1-швы `debug_screen_click`/`debug_screen_release` (диагностика) |

### Диагностика и отчёты

| Команда | Что делает |
|---|---|
| `dump bodies` | таблица тел (номер, имена, гекс, команда/подгруппа, ОЗ/ОД, жив, цель ИИ, скорость) в stderr |
| `dump trace tail <n>` | последние `n` событий трассы |
| `dump cursor` | что под курсором: пик, менеджер курсора, размер кадра (диагностика кликов) |
| `dump trade` | партнёр/прилавок/кошелёк + товар текущей вкладки |
| `screenshot <путь>` | offscreen-рендер кадра в PNG (единственный рендер прогона) |

Отчёты всегда: `<out>/<имя>/report.json` (шаги pass/fail, время) и `trace.jsonl`
(вся трасса, по строке на событие). PNG — только по команде `screenshot`.

## Пилотные сценарии

- `scenarios/kdr7_group_vision.kdr` — зрение группы (KDR-7): подкоманда `police`
  видит врага, которого видит один её член; стреляют разные тела подкоманды;
- `scenarios/menu_start.kdr` — меню кликами до старта уровня (включая ролик `episode1`);
- `scenarios/trade_round.kdr` — прилавок doshi, клик «buy» (гейт денег), закрытие;
- `scenarios/films.kdr` — три стартовые заставки, `skip_film`.

## Известные ограничения

- **Подход ходьбой к торговцу в headless не проезжает** (`click body … alt` → подход
  строится, стартует, но мув человека не продвигается; техника и пауки ходят — см.
  пилот зрения). Торговля в пилоте открывается capture-швом, клики по экрану торговли —
  настоящие. Копать: `GameScene::start_use_approach` → `start_move_along` →
  `MovingBody::advance` для `civilian.txt`-спидов.
- **Ролик в меню роликов** (`VideoMenu`) не играется для неперекодированных `.bik` —
  дефект конвейера данных, не прогонщика (см. `MenuScene::play_film`).
- **Скриншоты Canvas-сцен** (меню, ролики) — CPU-холст 800×600, без wgpu; скриншот игры —
  1280×720 через offscreen wgpu.
