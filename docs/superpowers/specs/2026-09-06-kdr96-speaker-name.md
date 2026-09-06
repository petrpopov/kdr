# KDR-96 — пустое имя спикера в диалоге (« : текст»)

Дата: 2026-09-06. Владелец: «у некоторых персонажей не отображается имя в диалоге — текст
идёт просто " : тут дальше текст персонажа" — например у Сам Ли и Тролля».

## Симптом в живом логе порта (nn.log, untracked, только чтение)

| реплика | строка лога | имя в строке реплики |
|---|---|---|
| `say(samlee,samlee___0_start)` | nn.log:509 | **пусто** («-- : У меня сейчас…») |
| `say(toru,trade_toru_1_start)` | nn.log:601 | **пусто** («-- : Я смотрю…») |
| specops_1/2/3, player, bartolomiu, job, troll, controller_w | nn.log:227–641 | есть («Спецназ:», «Хакер:», «Троль:», …) |

У `troll` имя в текущей сборке ЕСТЬ (`people.troll.name` = «Троль» в locale2), пустые —
`samlee` и `toru`. Полный список задетых спикеров шире двух из лога: это все тела секции
`Traders`, говорящие в актах, — doshi, samlee, toru, toshi, tom, mila, chris, mary, rob
(9 из 15 колонок `traders.txt`; luize, terry, dorby, olby, barry, ed в `.act` не говорят).

## Откуда зовётся (путь показа)

`Scripts/acts/*.act` `say(<кто>,<фраза>)` → `PoL::SayAct::update` (`sub_62FCD0`) → реестр
`sub_5C6A50(sys_name)` → **`sub_550FB0`** — единственная «покажи реплику»: собирает строку
и звёт `sub_45D720` (DialogScreen). Порт: `GameScene::show_say_window` (scene.rs), шов
`debug_say_line`, харнесс-условие `say`.

## Устройство оригинала

- `[ДИЗ]` `0x550FFD…0x55102A` (sub_550FB0): `call 0x5b23e0` (entry+12 → запись) →
  `call 0x52b5b0` (запись+16 → имя) → `call 0x4020d0` (<< имя) → `push 0x692bcc` (`": "`) →
  `call 0x4020d0` (<< текст фразы). Строка = `запись+16 + ": " + текст`, для ВСЕХ видов
  записей одинаково.
- `[ДИЗ]` `0x52b5b0`: `return this + 16`; `0x52b5b0` читает поле +16 записи вида.
  Иерархия `[RTTI]`: `EntityInfo` (vtable 0x690074; строки на +4 sys_name, +16 имя, +28
  описание) → `HumanInfo`, `TraderInfo`; `tech.txt` грузится тем же писателем +16.
- `[ДИЗ]` `0x519625…0x51962e` (загрузчик people.txt sub_5193A0): `call 0x5c31a0`
  (locale2::get «people.»+sys+«.name») → `lea ecx,[ebx+0x10]` → `operator=`
  (импорт stlport 0x681778) — **HumanInfo+16 = locale2**.
- `[ДИЗ]` `0x57da97…0x57daaa` (загрузчик traders.txt sub_57D900): `call 0x5c31a0`
  (locale2::get «traders.»+sys+«.name») → `lea ecx,[esi+0x10]` → `operator=` —
  **TraderInfo+16 = locale2**; следом «traders.»+sys+«.description» → `[esi+0x1c]` (+28).
- `[ДАН]` `Scripts/pol/locale2.txt`: `traders.samlee.name` = «Сам Ли»,
  `traders.toru.name` = «Тору», `people.troll.name` = «Троль»; ключей
  `people.samlee.name`/`tech.samlee.name` и `people.toru.name` нет вовсе — имя торговца
  живёт ТОЛЬКО под префиксом `traders.`.
- `[ВЫВ]` У оригинала реплика любого спикера начинается с его имени; для торговца это
  `locale2["traders.<sys>.name"]`. Пустое имя (+16) у оригинала — только для строк без
  ключа в locale2 (шипнутые: `people.speaker`, `people.tom_1`, две строки `tech.txt`).

## Дефект порта

`load_population` (scene.rs, сняток `PopulationPlacement::display_name`) ищет имя только в
`people` и `tech`; тела секции `Traders` получают пустую строку, и `SayRecord::compose`
даёт « : текст». `TraderTable` имя уже несёт (`TraderInfo::name` ≙ sub_57D900) — сборщик
placement его не спрашивает. Тот же пропуск у соседнего поля `description` (+28).

## Правка

В обеих цепочках (display_name, description) после `people`/`tech` добавляется поиск в
`people.traders` (`TraderInfo::name`/`::description`). Пересечений имён торговцев с
`people.txt`/`tech.txt` нет (проверено по 166+59 шипнутым строкам), так что для тел
людей/техники результат не меняется. Оба пути расстановки (карта и `spawnz`) идут через
один `load_population` — чинятся одной правкой.

## Приёмка

Харнесс-сценарий `crates/harness/scenarios/kdr96_speaker_names.kdr`: разговоры на
china_town; условие `say` расширяется до `say line~<префикс>` — строка реплики начинается
с имени. Красный до правки (`Сам Ли`/`Тору` нет в строке), зелёный после; `troll`
(«Троль: …») закрепляется как регрессионная страховка.

## Проверка глазами (владелец)

`KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster cargo run -p kdr-harness -- run
crates/harness/scenarios/kdr96_speaker_names.kdr` либо в игре: диалог с Сам Ли (прилавок,
china_town) — окно начинается с «Сам Ли: », с Тору — «Тору: », с Тролля — «Троль: ».
