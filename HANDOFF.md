# KDR — состояние

Что делать дальше — `PLAN.md`. Как работаем — `docs/REGLAMENT.md`.
Осознанные отличия порта — `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
Открытые дефекты — `docs/bugs/`. Разборы раундов — `docs/history/`.

**Обновлено 2026-08-18.**

---

## Где порт сейчас

Играбельно: меню, настройки, загрузка уровня, тактический слой, бой, ИИ, инвентарь, торговля,
переход между картами, ролики, титры.

**Скриптовый движок подключён** (веха S, сессия A): игра читает 53 файла `Scripts/acts/`
(312 триггеров, 360 счётчиков, 105 квестов) и исполняет их. На `h_house` срабатывает
`strigger start_game`, при смерти героя — `strigger player_death` → `loosegame`.
**Действия — заглушки**, кроме счётчиковых; настоящие делают сессии C–E.

## Числа последнего замера (2026-08-18, мой прогон)

```
cargo test -p kdgame --lib                    2090 passed, 1 ignored
--test logic_pol_events                       25
--test logic_pol_parse                        14
--test logic_pol_sched                        17
--test logic_pol_wiring                       18
cargo fmt --all --check                       чисто
cargo clippy --workspace --all-targets -D warnings   чисто
python3 tools/check_wiring.py                 exit 0, 78/81, 3 отсрочки
python3 tools/portmap_gen.py                  wired=false 108
```

⚠️ `--lib` гонять в **debug**: `logic::path::tests::path_to_refuses_a_truncated_path_…` висит на
`debug_assert` и падает под `--release` на чистом `main`.

## Запуск

```bash
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
cargo run -p kdr-game --bin kdr --release -- -nointro -nofilms -windowed -level h_house
```

Флаги: `-nointro` `-nofilms` `-windowed` `-level <имя>` `-autoturn` `-path-preview`.

## Ждёт проверки глазами

| что | как смотреть |
|---|---|
| скриптовый движок | терминал: `53 of 53 script(s) parsed` → `entering level h_house` → `trigger start_game fired` → после `TURN 1` → `trigger inc_nturns fired` → поток имён актов первой сцены. Сдать ход → `inc_nturns` снова |
| двойная расстановка | на `h_house` должно быть **7** враждебных тел, не 21. Штурмовой группы не будет — её ставит `spawnz`, он заглушка до сессии C |
| краевая полоса прокрутки | вести мышь к краю окна, скролл должен ловиться легко |
| путь под курсором | серых клеток под мышью быть НЕ должно; маршрут идущего бойца укорачивается и гаснет |

## Отличия порта, заметные сразу

* окно `1600×1200` — цена целого множителя масштаба меню;
* пока уровень открыт и окно в фокусе, системный указатель **заперт в окне**; выйти — `Cmd`+`Tab`;
* гамма `0.8` из `system.cfg` **затемняет** полутона — это поведение оригинала;
* звука у роликов нет.

## Незакоммиченное в рабочем дереве

`Cargo.toml` несёт правку владельца `[profile.dev] debug = "line-tables-only"` от 2026-08-12,
не вошедшую ни в один коммит. Не потерять.
