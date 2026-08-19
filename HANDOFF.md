# KDR — состояние

Что делать дальше — `PLAN.md`. Как работаем — `docs/REGLAMENT.md`.
Осознанные отличия порта — `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
Открытые дефекты — `docs/bugs/`. Разборы раундов — `docs/history/`.

**Обновлено 2026-08-19.**

---

## Где порт сейчас

Играбельно: меню, настройки, загрузка уровня, тактический слой, бой, ИИ, инвентарь, торговля,
переход между картами, ролики, титры.

**Скриптовый движок подключён и МЕНЯЕТ МИР** (веха S, сессии A, B, C). Игра читает 53 файла
`Scripts/acts/` и исполняет их. Работают: триггеры, события, планировщик, автомат квеста,
задачи, `qsend`, журнал заданий и новостей, а с сессии C — все шестнадцать глаголов мира:
опыт и деньги, выдача предметов, отношения фракций, спавн по имени и снятие тела, двери, отряд
с ростером допущенных, запреты уровней, фаза кампании, увоз на другую карту.

Сцены и движение (`walk`/`runz`/камера/`sscene`) — сессия D. Разговоры (`say`, тракт `talk`,
торговец) — сессия E. До E реплики не показываются, поэтому первая сцена играется молча и быстро.

## Числа последнего замера (2026-08-19, мой прогон)

```
cargo test -p kdgame --lib                    2134 passed, 1 ignored
--test logic_pol_wiring     23    --test logic_pol_c4_wiring   5
--test logic_pol_events     25    --test logic_pol_quest      10
--test logic_pol_journal    13    --test logic_pol_parse      14
--test logic_pol_sched      18    --test logic_pol_world      13
--test logic_pol_entity     15    --test logic_pol_campaign   14
--test logic_squad           5    --test logic_transitions     5
cargo fmt --all --check                       чисто
cargo clippy --workspace --all-targets -D warnings   чисто
python3 tools/check_wiring.py                 exit 0
python3 tools/portmap_gen.py                  wired=false 103
```

⚠️ **`--lib` гонять в debug**: `logic::path::tests::path_to_refuses_a_truncated_path_…` висит на
`debug_assert` и падает под `--release` на чистом `main`.

⛔ **Один тест дерева КРАСНЫЙ и это не регрессия сессии C**:
`level_shadows::a_real_characters_shadow_extents_match_independently_recomputed_projection`.
Доказано прогоном на коммите начала сессии `2b658cf` — падал уже там.
`docs/bugs/2026-08-19-shadow-extents-test-red-before-session-c.md`, строка 0 в `PLAN.md`.

## Запуск

```bash
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
cargo run -p kdr-game --bin kdr --release -- -nointro -nofilms -windowed -level h_house
```

Флаги: `-nointro` `-nofilms` `-windowed` `-level <имя>` `-phase <N>` `-autoturn` `-path-preview`.

## Ждёт проверки глазами

| что | как смотреть |
|---|---|
| ⭐ первая сцена меняет карту | `-level h_house`. Первые секунды: семь враждебных фигур (пять контроллеров, два дрона) **пропадают**, вместо них появляются двенадцать — бронемашина, семь спецназовцев, три одиночки. На кадре смены будет однократная заминка (уровень пересобирается). Терминал: `disappear(controller) -- 2 body(ies) taken off the level`, `spawnz(specops) -- 7 body(ies) seated` |
| ⭐ увоз на другую карту | там же, следом: игра **сама** увозит отряд на `china_town`. Терминал: `level change to china_town (arriving from h_house)`. ⚠️ Без реплик и без бега — это сессии D и E |
| запрет уровня из скрипта | `-level gigamarket`, сдать 1–2 хода. Шлюз монорельса закрывает выходы: вопрос «выйти на уровень …» перестаёт появляться. Терминал: `LEVEL FORBIDDEN police_dept` |
| фаза кампании | терминал при заходе: `campaign episode 0 phase 0`; после `phase(N)` в скрипте — `phase = N` |
| ✅ журнал заданий | на `h_house` четыре строки `journal + …` с русским текстом |
| ✅ новость по сюжету | `-level sewer`, убить `motty` → `news + news_06_ug (Канал: UG)` |

## Отличия порта, заметные сразу

* окно `1600×1200` — цена целого множителя масштаба меню;
* пока уровень открыт и окно в фокусе, системный указатель **заперт в окне**; выйти — `Cmd`+`Tab`;
* гамма `0.8` из `system.cfg` **затемняет** полутона — это поведение оригинала;
* звука у роликов нет; ролики кампании шипнуты в формате Bink, порт его не читает вовсе;
* экрана победы и разрушаемых объектов у порта нет — `wingame` и `destruct` пишут строку в лог.

## Незакоммиченное в рабочем дереве

`Cargo.toml` несёт правку владельца `[profile.dev] debug = "line-tables-only"` от 2026-08-12,
не вошедшую ни в один коммит. Не потерять.
