# Аудит KDR-25 / KDR-33 — входной ключ фабрики стратегий смерти sub_5806C0 и стратегия FeralCarDeathStrategy

**Дата:** 2026-09-08
**Метод:** чистая разведка бинарника (idalib, IDA Pro 9.4, копия `/tmp/kdgame_copy.exe`), без правок кода порта.
**Вопрос:** какому входному значению фабрика `sub_5806C0` отвечает `FeralCarDeathStrategy` (vtable `0x694858`) и доходит ли этот ключ до шипнутых данных (`Scripts/Spawn/*.txt`, `Scripts/Logic/*.txt`)?

---

## 1. Ответ кратко

1. **Ключ фабрики — целое число, а не слово.** `sub_5806C0` — чистый switch по `int a1`:
   `0→Human, 1→Trader, 2→Vehicle, 3→FeralCar`. Случай 3 записывает vtable `FeralCarDeathStrategy`
   инструкцией `[ДИЗ 0x580722]` (vtable `0x694858`).
2. **Единственный вызов с константой 3** — конструктор ноды поведения `FeralCarNode`
   (`sub_596E20`), инструкция `[ДИЗ 0x596f2a]`, и только при ненулевом аргументе a2
   (`if (*(this+3) != 0)`, декомпил sub_596E20).
3. **Нода `FeralCarNode` создаётся парсером поведений `sub_5526E0` по ключевому слову
   `car`** (сравнение токена: литерал `'car'` @`0x692e64`, ссылки `[ДИЗ 0x55294a]`,
   `[ДИЗ 0x552950] call sub_4048D0` (нечувствительное к регистру сравнение строк);
   вызов ctor `[ДИЗ 0x5529a6]`).
4. **До секций расстановки People/Vehicles/Traders ключ НЕ доходит.** Три EntityBuilder-метода
   (vtable `EntityBuilder` @`0x68fb20`: слот 1 = `sub_514E90` → `sub_5806C0(0)` Human,
   слот 2 = `sub_5156A0` → `(1)` Trader, слот 3 = `sub_5157D0` → `(2)` Vehicle) передают только
   константы 0/1/2. Значение 3 из них недостижимо.
5. **В шипнутых данных КДР слово-ключ `car` НЕ встречается ни разу** — ни в
   `Scripts/Spawn/*.txt`, ни в `Scripts/Logic/*.txt`, ни где-либо ещё в `Data_unpacked/`
   (и в стоке `datavz/Scripts` тоже). Следовательно, в поставке игры стратегия
   `FeralCarDeathStrategy` **недостижима из данных** (мёртвый код оставшийся от движка ВЗ:ПИ).

---

## 2. Развилка фабрики sub_5806C0 (VA, base 0x400000)

Декомпил `sub_5806C0` (0x5806c0..0x58072e):

| case | аргумент | стратегия (RTTI-имя) | vtable | инструкция записи vtable |
|---|---|---|---|---|
| 0 | 0 | `StrategyDetail::HumanDeathStrategy` | `0x694764` | `[ДИЗ 0x5806e0]` |
| 1 | 1 | `StrategyDetail::TraderDeathStrategy` | `0x694808` | `[ДИЗ 0x5806f6]` |
| 2 | 2 | `StrategyDetail::VehicleDeathStrategy` | `0x6947AC` | `[ДИЗ 0x58070c]` |
| 3 | 3 | `StrategyDetail::FeralCarDeathStrategy` | `0x694858` | `[ДИЗ 0x580722]` |
| default | — | `nullptr` | — | — |

Имена стратегий — из RTTI (`.?AVFeralCarDeathStrategy@StrategyDetail@@` @`0x707574` и т.д.),
Hex-Rays проставил их сам.

Вызывающие `sub_5806C0` (все 4, xref из):

- `sub_514E90`, вызов @`0x514f08` — аргумент `0` (Human); метод vtable `EntityBuilder` @`0x68fb24`.
- `sub_5156A0`, вызов @`0x5156fb` — аргумент `1` (Trader); vtable @`0x68fb28`.
- `sub_5157D0`, вызов @`0x515869` — аргумент `2` (Vehicle); vtable @`0x68fb2c`.
- `sub_596E20` (FeralCarNode ctor), вызов @`0x596f2a` — аргумент `3` (FeralCar).

Vtable `EntityBuilder` @`0x68fb20` (дамп dwords): слот 0 `sub_50D410`, слот 1 `sub_514E90`,
слот 2 `sub_5156A0`, слот 3 `sub_5157D0`, далее `sub_54BF60`, `sub_51FDF0`, … Сама vtable
передаётся как `&EntityBuilder::vftable` в `GameLogicDetail::UsualLogicFrame`
(`sub_50C4C0`, `[ДИЗ 0x50c695]`-область: `v53 = &EntityBuilder::vftable;` — регистрация в
Spawner вызовом `(*dword_70FD74 + 44)(…, &v53, &v58)` @`0x50cb28`-область).

Примечание: у каждой стратегии есть и вторая запись vtable — прямые конструкторы:
`sub_580AE0` (Human @`0x580aee`), `sub_580DA0` (Trader @`0x580dae`), `sub_580EC0`
(Vehicle @`0x580ece`), `sub_580AC0` (FeralCar @`0x580ace`). `sub_580AC0` регистрируется в
реестре именованных фабрик: `sub_67CCF0` = `sub_50BD50(sub_580AC0, "FeralCarDeathStrategy")`
(сайт регистрации @`0x681f70`).

---

## 3. Цепочка до FeralCarDeathStrategy (полная, с адресами)

```
Scripts/Spawn/<level>.txt  (ai-таблица: label / type / subteam)
   │  колонка type, синтаксис keyword(param):  bus(train01), randomNPC(8), a_bot, …
   ▼
Таблица обработчиков узлов AST @0x692dd4 ──► sub_553D20 (xref @0x553d66; условие sub_516670(node)==8,
   │                                          sub_516670 = чтение байта-типа узла [this+8])
   ▼
sub_5526E0 — фабрика AI-нод по строке типа
   │  пара (type-строка, subteam-строка) — sub_554120 (поиск имени в реестре AINode,
   │  RTTI boost::checked_deleter<AINode>; не найдено → mll::debug::exception/CasusImprovisus)
   │  токенизатор keyword(param) — sub_553650 (разделители: isspace, '('=0x28, ')'=0x29, ','=0x2c)
   ├─ "bus"        ([ДИЗ 0x552835] литерал 0x692e58) → sub_596BD0 @0x5528f2 (BusNode, маршрут SimpleBusRoute sub_5220D0)
   ├─ "car"        ([ДИЗ 0x55294a] литерал 0x692e64; [ДИЗ 0x552950] stricmp) → sub_596E20 @0x5529a6
   ├─ "a_bot"      ([ДИЗ 0x5529f1]) → sub_596B70
   ├─ "t_bot"      ([ДИЗ 0x552a82]) → sub_5972F0
   ├─ "r_bot"      ([ДИЗ 0x552b13]) → sub_597290
   ├─ "fixednpc"   ([ДИЗ 0x552bd8], повторно [ДИЗ 0x552ddf]) → sub_5971E0
   ├─ "setednpc"   ([ДИЗ 0x552c7d]) → sub_596CA0
   ├─ "randomnpc"  ([ДИЗ 0x552d0a]) → sub_596CA0(c atoi(параметр))
   ├─ "indifferent"([ДИЗ 0x552e70]) → sub_597200
   └─ "alarmist"   ([ДИЗ 0x552f01]) → sub_59C610
   ▼ (ветка "car")
FeralCarNode::ctor sub_596E20(this, a2, a3)
   │  *(this+3)=a2; if (*(this+3) != 0):                    ← при a2==0 стратегий не создаётся
   │     sub_580650(1) …; sub_5806C0(3)  [ДИЗ 0x596f2a]
   ▼
StrategyDetail::FeralCarDeathStrategy (vtable 0x694858)
   слот 3 = sub_582050: лог-строка 'FeralCarDeathStrategy: ' @0x694868 (ref @0x5820a1),
   [ДИЗ 0x582164] xor al,al — «запись остаётся в реестре» (согласуется с KDR-25)
```

Дополнительно: `sub_67C610` = `sub_50BD50(sub_553570, "FeralCarNode")` (сайт @`0x681ef4`) —
регистрация дефолтной фабрики ноды по имени `"FeralCarNode"` (строка @`0x692e30`).
Обёртка `sub_553570` = `new(0x1C) + sub_596E20(0, 0)` — при нулях стратегия смерти НЕ создаётся.
Реестр `sub_50BD50` — глобальный map «имя → фабрика», всего 78 вызовов-регистраций.

---

## 4. Проверка шипнутых данных

Распакованные данные: `/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/`
(КДР: `kdr_scripts/`; сток ВЗ:ПИ: `datavz/`).

### 4.1. Где живёт колонка с ключами

`Scripts/Spawn/*.txt` (33 файла, по файлу на уровень) содержат ai-таблицы с колонками
`label / type / subteam`. Пример (`Spawn/ai.txt`, заголовок и характерные строки):

```
label	type	subteam
...
c	randomNPC(0)	none
a_bot	a_bot	none
t_bot	t_bot	none
r_bot	r_bot	none
china_train1	bus(train01)	none      ← ai.txt:52
china_train2	bus(train02)	none      ← ai.txt:53
```

### 4.2. Все уникальные значения колонки type по Spawn/*.txt

```
243× 0.1.2.3, 96× phase, 58× 0.1, 49× 2.3, 49× 0.1.2, 33× 3, 30× 0, 28× 0.3, 21× 1,
18× 1.2.3, 17× 0.2.3, 16× 4, 15× 2, 13× 0.1.2.4.5, 12× fixed, 11× patrol, 11× assault,
… (фазы/флаги расстановочных таблиц) …
5× patroltech, 4× fixedtech, 4× assaulttech,
1× t_bot, 1× r_bot, 1× a_bot, 1× none, 1× indifferent, 1× alarmist,
9× randomNPC(0|2|4|8|12|14|20|40|100),
2× bus(train01), bus(train02)
```

(числовые значения `0.1.2.3` и `phase` — из расстановочных таблиц тех же файлов,
не из ai-таблиц).

### 4.3. Результат по ключу `car`

- `grep -rn -w car kdr_scripts/Scripts/` — совпадений **0** (только случайные
  `car.wav`, `car.tga`, `carfailed` в `interface/Noise.txt`, `interface/VehicleMonitor.txt`,
  `species/sounds.txt` — не ключи).
- `grep -rn "car("` по `kdr_scripts/Scripts/` и по `datavz/Scripts/` — совпадений **0**.
- В стоковых данных ВЗ:ПИ (`datavz/Scripts/Spawn/`) слова `car` как ключа тоже **нет**.

### 4.4. Что из семейства FeralCar в данных есть

- Ключ `bus(train01)` / `bus(train02)` — `Spawn/ai.txt:52-53` (`china_train1/2`).
  Но `bus` создаёт **другую** ноду (`sub_596BD0`, BusNode), НЕ FeralCarNode.
- `bus` встречается ещё в 3 строках расстановочных таблиц как значение другой колонки:
  `Spawn/bar.txt:12` (`police_driver 2 bus 1 p_a …`), `Spawn/bar.txt:38`
  (`armored_vechicle 2 bus 1 …`), `Spawn/redhot.txt:54` (`car_01 0.1.2 bus 1 …`) —
  это транспортная колонка спавна, к парсеру sub_5526E0 отношения не имеет.

**Итог: ключевое слово `car` в поставке КДР (и стока 1.64) не встречается —
`FeralCarDeathStrategy` из данных недостижима.**

---

## 5. Выводы для порта (KDR-25 / KDR-33)

1. Сопоставление порта `People→Human(0), Vehicles→Vehicle(2), Traders→Trader(1)`
   подтверждается: это ровно константы трёх EntityBuilder-методов vtable @`0x68fb20`
   (`sub_514E90`/`sub_5157D0`/`sub_5156A0`).
2. Четвёртая стратегия `FeralCarDeathStrategy` — не «четвёртая секция расстановки», а
   принадлежность отдельного AI-узла **`car`** из ai-таблиц `Scripts/Spawn/<level>.txt`.
   В колонке `death_strategy_for` порта ей соответствует ключ `"car"` (при желании
   поддержать: строка типа `car(...)` → узел с FeralCar-семантикой).
3. Поскольку в шипнутых данных ключ `car` отсутствует, порт **корректен и без неё**:
   ни одна сущность поставки не может получить эту стратегию смерти. Достаточно
   задокументировать (этот файл) и, при парсинге ai-таблиц, игнорировать/логировать
   неизвестный ключ `car` как недостижимый в ванилле.
4. Семантика слота 3 (`sub_582050`, `[ДИЗ 0x582164] xor al,al`) — «запись сущности
   остаётся в реестре»: согласуется с тем, что FeralCarNode живёт вне стандартного
   респавна (свой цикл в ctor sub_596E20).

## 6. Оговорки (что не установлено)

- Точный ANTLR-контекст: sub_553D20 выбирается из таблицы обработчиков @`0x692dd4` по типу
  узла 8; источник AST (парсер спавн-файла vs акт-файл) в этом аудите не доведён до
  грамматики. Соответствие «колонка type ai-таблиц ↔ набор ключей sub_5526E0» —
  1:1 по вхождению ключей (`randomNPC(N)`, `a_bot/t_bot/r_bot`, `indifferent`,
  `alarmist`, `bus(trainXX)` встречаются в данных только в Spawn/*.txt), т.е. сильное,
  но косвенное.
- Смысл трёх предикатов в sub_5526E0 (виртуальные вызовы `+28/+24/+20` по объекту контекста)
  не разобран; они переключают доступные подмножества ключей (bus/car/bots | fixednpc |
  setednpc/randomnpc/…).
- Значение параметра ноды `car(...)` (передаётся в ctor как a2 через `sub_522150` —
  создание `SimpleCheckPoints`) определяет, создастся ли вообще стратегия (`a2 != 0`);
  точный формат чекпойнт-параметра не вскрывался (в данных ключа `car` всё равно нет).

*Инструменты: idalib (IDA 9.4) по копии `/tmp/kdgame_copy.exe`; скрипты разведки
`/tmp/kdr_recon_5806c0*.py` (pass1–pass6). Репозиторий не менялся, кроме этого отчёта.*
