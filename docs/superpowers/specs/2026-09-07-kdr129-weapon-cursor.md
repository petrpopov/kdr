# KDR-129 + KDR-130: оружейный класс приезжающего бойца и боевой курсор над врагом

Две задачи одного дня, обе — доведение уже воспроизведённого механизма оригинала до живых
данных. Разведка — в `recon/annotations/kdgame-kdr129.jsonl`; слова владельца от 2026-09-07:

> [баг19] «часть оружия рисуется в неправильной позе: Джоб бегает с дробовиком как с
> пистолетом в одной руке, а по-моему должен держать в двух руках как винтовку».
> [баг20] «курсор на врагах не рисуется по умолчанию как для выстрела — рисуется обычный, и
> для стрельбы всё это время приходилось нажимать Ctrl. В оригинале кстати можно поговорить
> с врагом — какой-то другой кнопкой меняется курсор стрельбы на обычный».

---

## 1. KDR-129: оружейный класс следует за активным предметом (sub_548020 целиком)

### Откуда зовётся

* Загрузка: `level::scene::load_population` — цикл разовых тел, шаг «`sub_548020`: колонка
  матрицы видов И проп в руке» (сейчас — `hold::held_item` над `PlacedCharacter.items`).
* Живая игра: `level::scene::GameScene::active_prop_kind` / `take_held_kind_changes` (каждый
  кадр) и новый шов `GameScene::reread_weapon_class`, который зовут все писатели инвентаря
  (`click_inventory_slot`, `click_trade_slot`, `cycle_fast_access`, `toggle_fast_access`,
  `pick_up_from_ground`).

### Как в оригинале

`[ПСК sub_548020]`, `[ДИЗ 0x548089..0x548105]` (замечание уже разобрано в доке
`active_prop_kind`, здесь только суть): на каждую перестройку вида тела движок делает ОДИН
запрос активного предмета — `sub_516A10(инвентарь, 0x305)` — и им же кормит ОБЕ половины:
`sub_449850` = «Person::set weapon class + model name». Пустой ответ → ветка пустых рук
(маска `0x01` = `Freehands`). Слот 3 (колонки таблицы расстановки) `sub_548020` не читает
вовсе: колонки существуют только до первого перекладывания.

### Что в порту

Модель (проп) уже следует живому инвентарю — `active_prop_kind` ≙ `sub_516A10`, дифф
`take_held_kind_changes` ≙ врата `0x548089`. Класс же резолвится **один раз при загрузке**
из `PlacedCharacter.items` — колонок таблицы расстановки — и живёт в
`PopulationPlacement::weapon_class` + `Body::stance_pools`. Для бойца, вступившего в отряд
кнопкой «взять» (`scene::squad_add`), `SquadMember::items` пуст («новый боец приезжает без
предметов», известная запись `KNOWN_DIVERGENCES`), `squad::land` копирует пустоту — но
запись тела (⭐ R8) везёт живой инвентарь, и `carried_from_registry` кладёт его в
`placement.inventory`. Дальше цикл рисования берёт модель из живого инвентаря, а класс
оставался `Freehands`: Джоб с «Бруклином» в руке играет безоружную стойку.

`[ДАН]` `Scripts/Spawn/china_town.txt`, строка `job`: `hands = -`, `backpack =
brooklin_normal`; `Scripts/Logic/weapons.txt`, строка `brooklin`: `hold_type = rifle`.
Лог владельца `td.log` (финальная freezone): `classes[Freehands=25 Pistol=13 Rifle=1]` —
Джоб посчитан в `Freehands`, «Rifle=1» — только `lor` со своего ряда таблицы.

### Что делается

1. **Загрузка.** В цикле разовых тел `hold::held_item(&item_sets, &item_tables, &placed)`
   заменяется на разрешение того же `hold::HeldItem` из **живого инвентаря** размещения:
   активный слот по правилу `sub_516A10` (`Self::active_item_slot_of(entry, ANY)`,
   существующий помощник), фильтр рук `carried::fits_in_hands`, тот же
   `hold::resolve_as` — новый ассоциированный помощник `Self::active_held_item`. Порядок
   внутри цикла не меняется (подмена `-give` правит инвентарь ДО вычисления класса —
   обе половины `sub_548020` видят подмену, как и было обещано в доке `-give`). Для тел
   «из таблицы» ответ совпадает со старым: инвентарь собирается из тех же колонок
   (`loadout::equip`), предмет лежит в группе рук.
2. **Живая игра.** Новый `GameScene::reread_weapon_class(index)` ≙ повтор
   `sub_548020`-класса после смены инвентаря: класс из `active_held_item`; если класс не
   сменился — выход (дёшево). Сменился — переразрешение трёх блоков пулов
   (`resolve_idle_pools` по снимку пути `species/*.txt` — новое поле
   `PopulationPlacement::animations`), запись `weapon_class`/`run_clips_by_stance`,
   перевет `can_run` (`can_run_in`), погашение бега тем же `movepoints::set_gait`,
   переприценка гекса (`mp_per_hex`), запись `Body::stance_pools` и пуш текущего блока в
   `pending_stance_pools` (те же пять шагов, что у `set_stance`), сброс кеша подсветки
   хода. Проп подхватывает существующий кадровой дифф. Вызов ставится после:
   `click_inventory_slot`, `click_trade_slot` (выделенное тело), `cycle_fast_access`
   (когда курсор сдвинулся), `toggle_fast_access`, `pick_up_from_ground`.
3. **Кеш клипов.** `PopulationAssembly` отдаёт свой `ClipCaches` сцене (поле
   `GameScene::clip_caches`; скриптовая расстановка продлевает его же) — переразрешение
   при смене класса не перечитывает разобранное при загрузке.
4. Док-ложь `load_population` «Weapon class is always Freehands (TODO(M5))» переписывается
   на правду; дока `active_prop_kind` «класс НЕ трогается (UNRESOLVED-4)» заменяется
   ссылкой на `reread_weapon_class`.

### Тесты

* Красный (сцена, файл `scene.rs`): china_town → вербовка Джоба (`squad_add`, ростер
  через существующий шов) → `arrive_at_named_level("h_house")` → у приехавшего Джоба
  `weapon_class == Some(Rifle)` и проп разрешён. Сейчас: `Some(Freehands)`, проп `None`.
* Перезаякоренный KDR-19 (`tests/logic_hold.rs`): уровень `freezone` (ряд `lor`,
  `brooklin_normal`, фаза `0.1.2.3` — садится при загрузке), вид `scripts/species/newarmy.txt`
  (ячейки `Stay` `Freehands`/`Rifle` различны), `hold::resolve_hands(.., "brooklin_normal")`
  → `Rifle`, `hold_model == "Brooklin"`. Старая привязка (`h_house`) была ложной:
  все стрелки там (`specops_*`, пустая фаза) сажаются только скриптом, при загрузке уровня
  rifle-тела не садятся вовсе — тест не мог позеленеть ни при каком классе.

---

## 2. KDR-130: боевой курсор над врагом без Ctrl; разговор с врагом — Alt

### Откуда зовётся

`level::scene::GameScene::cursor_target` — единственный поставщик
`EntityTarget::hostile` для `cursor_manager::visit_human`/`visit_vehicle`; потребитель —
`refresh_cursor_manager` (каждый кадр) и `handle_tactical_click`.

### Как в оригинале

`[ПСК sub_573360]` порядок визитора человека: seated → Ctrl (Attack/ Treatment) → G → Alt
→ H → классификация цели: «сам» → hostile (`sub_5767A0(sub_576080(sel, e))` — **отношение
пары**, не сторона) → **7 Attack безо всякого Ctrl** → носитель → `4*(side==4)+1`.
Картинку рисует деструктор снимка (`sub_55F580`): kind 10 → строка 3 `Cursors.txt`,
`canattackcursor.tga`; имя цели пишет `sub_56F360` (`CursorManager::writes_target_name`).

**Отдельной клавиши «курсор стрельбы ↔ обычный» в оригинале НЕТ** — `[ДИЗ sub_56A420]`
(полный разбор клавиатуры кадра — в `recon/annotations/kdgame-kdr129.jsonl`): липкие биты
`GameForm+0x28` включаются только HUD-кнопками (`sub_56B5D0` XOR бита 8 «оружие в руках»,
`sub_56B7B0` — бита 1, `sub_56B700` — бита 4), а `Esc` (байт `byte_70DB89`) гасит
включённый режим или снимает выделение. Разговор с врагом — **зажать Alt** (adviser слот
1, `sub_56DCE0`): модификаторы проверяются ДО классификации, поэтому над враждебным телом
курсор становится разговорным (`UseCursorMgr`, `CT_CANUSE`).

### Что в порту

Цепочка, модификаторы (в т.ч. Alt в `held_keys`) и картинки уже воспроизведены и
проводятся; предикат пары уже воспроизведён (`Self::hostile_between`, ⭐ R7 — тот же
`sub_5767A0`). Мёртва одна ступень: `cursor_target` подставляет
`hostile = (side == TargetSide::Enemy)`, а `squad::side_of` отвечает `Player`/`Other`
и никогда `Enemy` — ветка `visit_human`'s hostile не срабатывала ни разу, и владелец
стрелял через Ctrl.

### Что делается

`cursor_target` читает `hostile` из `Self::hostile_between(выделенный, тело под
курсором)` (выделенного нет → `false`, как в оригинале: без выделения визитор не
выполняется вовсе). `side` и `TargetSide::Enemy` не трогаются — они кормят другие ветки
(`Select`, хвост `4*(side==4)+1`), и их ответ на живых данных уже совпадает. «Разговор с
врагом» после этого не требует кода: Alt+ЛКМ над врагом выбирает `UseCursorMgr`, чей клик
(`start_use_approach_at_cursor` → разговорный подход, KDR-87) уже проводён. Для проверки
заводится шов `debug_set_cursor_body` (приколоть `Pick::Body`, зеркало
`debug_set_cursor_hex` с тем же контрактом сброса `cursor_pick_dirty`).

### Тесты

Красный (сцена): `freezone`, выделен боец игрока, `debug_set_relation("player",
"syndicate", Enemy)` (то же, что делает скрипт карты — лог: «3 script-set faction
relation(s) replayed»), тело под курсором — враждебное (`debug_hostile_between`):
`debug_cursor_over_pick` → `CursorManager::Attack` + `CursorKind::CanAttack`; при
`held_keys.alt = true` → `CursorManager::Use` (разговор). Сейчас первая половина даёт
`Use`/`CanUse` — красная.

> Ревью 2026-09-07: в реализации `reread_weapon_class` вызывается из ЕДИНОГО места — кадровый дифф `take_held_kind_changes` (`scene.rs`, `[ВЫВОД ПОРТА]`), что шире любого списка писателей инвентаря; задержка — кадр, как у оригинала. В кадр смены класса проп уходит сразу, а stance-пулы — следующим кадром (порядок пушей `take_character_pushes` до `take_held_kind_changes`) — теоретически заметно, отмечено здесь.
