# KDR-112: убийство члена группировки и отношение к игроку

> ⚠️ **UPD 2026-09-23: главный вывод этой спеки ПЕРЕСМОТРЕН.** Механизм «убил члена
> фракции → фракция враждебна» в движке **ЕСТЬ** — слот 1 `EnemyDetector` `sub_575330`
> (подписан на код 3 шины менеджера), просто он пишет через `sub_577900 → sub_577840`,
> а не через писатель актов `sub_577D30`, по графу которого его здесь искали. Сторона
> жертвы резолвится в **имя фракции** (слот 3 контекста подкоманды), а не в имя героя:
> «убийство Лора оставляет syndicate neutral» было артефактом резолва `Named(sys_name)`.
> Действующая модель — `docs/audit/recon-faction-relations-model.md`; тесты ниже в п.1
> плана («ровно ОДНО изменение, syndicate остаётся neutral») перезаписаны
> (`tests/logic_alignment_runtime.rs`).

Дата: 2026-09-07. Ветка `wt/rel15`.

## Откуда зовётся

**Оригинал — кто пишет отношения** (`[ДИЗ]`, граф прямых вызовов из idalib-базы
`~/.cache/kdr-recon/kdgame`, заметки в `recon/annotations/kdgame-kdr112.jsonl`):

```
callers(sub_577B90, «враг»)   = { sub_577D30 }   # ревью 2026-09-07: a4==1 = lgc_enemies, контейнер this+40
callers(sub_577C60, «друг»)   = { sub_577D30 }   # a4==2 = lgc_friends, this+52
callers(sub_575D70, «снять»)  = { sub_577D30 }
callers(sub_577D30, писатель) = { sub_631CD0 }
```

`sub_631CD0` — это `PoL::AlignmentAct::Do`: скриптовый акт
`alignment(a, b, rel)` (`mgr = sub_576080()`; `sub_577D30(mgr,A,B,rel)` и
`sub_577D30(mgr,B,A,rel)`). Оговорка о COMDAT-folding не применяется — это настоящие
контейнерные функции, а не слитые `return N`.

⇒ **Механизма «убил члена фракции → фракция враждебна» в движке 1.64 НЕТ.** Отношение
меняет ровно один писатель, и зовёт его только скриптовый акт. Все три приёмника
оповещения `3` шины менеджера (`sub_5106A0`→`sub_50F7F0` — мораль+опыт;
`sub_579DF0` — счётчики респавна; кампания-квестсервер) в контейнеры отношений не пишут.
Пересчёт после смены отношения (`sub_577A20`, зовут `sub_577D30` и `sub_575330`) тоже
ничего не пишет — это рассылка `0x23` и обход слушателей `EnemyDetector`; вопрос
враждебности (`sub_5767A0`/`sub_576A80`) ходит по контейнерам заново каждый раз.

**Оригинал — как кампания реагирует на убийства** (`[ДАН]`,
`Scripts/acts/*`, cp1251; ⚠️ ugrep молча пропускает эти файлы как бинарные — grep
только с `-a` или питоном):

| триггер | где | реакция |
|---|---|---|
| `kill_lor = on_kill(lor)` | `_syndicate.act:4` | `alignment(bar_guard,player,enemy)` |
| `kill_deny = on_kill(deny)` | `_syndicate.act:3` | `alignment(syndicate,player,enemy)` **и** `alignment(bar_guard,player,enemy)` |
| `kill_bask = on_kill(bask)` | `_trade_co.act:15` | `alignment(trade_coalition,player,enemy)` |
| `kill_lil = on_kill(lil)` | `_trade_co.act:16` | `exp(-50)` + `alignment(pub_security,player,enemy)` |
| `kill_moru = on_kill(moru)` | `_samlee.act:12` | `exp(-500)` + `alignment(samlee,player,enemy)` |
| `dead_motty = on_dead(motty)` | `__sys.act:165` | `phase(1)` + samlee, mercenaries enemy |
| `dead_stream = on_dead(stream)` | `__sys.act:166` | `phase(2)` + `alignment(bar_guard,player,enemy)` + реплика |
| `dead_rg = on_dead(rg)` | `__sys.act:352` | `phase(3)` + police, crusader enemy |
| `syndicate_under_attack` | `lower.act:86` | `on_kill(soldier_a\|b\|igor\|alexander\|mikey)` → syndicate enemy (сюжет мутантов) |

То есть реакция — **поимённая**, не по фракции. Смерть Лора делает врагами
`bar_guard` (охрана бара: живут на `redhot` — `gill` метка `bg_f`, два `bodyguard`
`bg_a`), **не синдикат**, хотя сам lor в `people.txt` и стоит с `force = syndicate`.
Момент «убийца — сторона игрока» даёт сам `on_kill`: `[ДИЗ 0x5d019c]`
`cmp eax, 4 / jne` — сигнал kind 0 уходит только при стороне убийцы 4, ключ обеих
эмиссий — sys_id ЖЕРТВЫ (`docs/audit/recon-script-08-death-and-turn-signals.md` §2.2).

**«Злость» и отношения — разные вещи** (`[ДАН]` `_rejoining.act:24`):
`reset_all_angry = nturns = 0 : reset(job_angry) & …` — одиннадцать счётчиков настроения
героев (ушёл из отряда → `inc(X_angry)`, вернулся при `X_angry > 1` → `remove_hero`).
Ни один `*_angry` не читается и не пишется вопросом враждебности. При phase 2 оригинал
ведёт себя так же: `reset_all_angry` гасит только героев, таблицу отношений не трогает.

## Почему наблюдение владельца — поведение оригинала

Хронология его прогона (`kdr/td.log`, одна партия):

* 3721–3748: игрок стреляет Лора на freezone (фаза 0); `3744 trigger kill_lor fired`;
  `3749 alignment(bar_guard,player,Enemy)` — **цепочка сработала**.
* 4942–4946: убит stream на `command`; `dead_stream` → `phase(2)` +
  `alignment(bar_guard,player,Enemy)` — сработал второй поимённый триггер.
* 5068+: повторный заход freezone — уже **фаза 2**. Лор в ростере ЖИВ (строка 5124):
  счётчик респавна сверяет поколение записи с текущей фазой (`[ДИЗ 0x57910F]`,
  `cmp eax,[ecx+0x18]`; перенос — KDR-44, `kills.rs`) — смена фазы 0→2 обесценила
  счётчик, строка lor (фазы `0.1.2.3`) спавнится заново. Это поведение оригинала.
  Убить его на фазе 2 повторно ничего не даст и в оригинале: `strigger` стреляет один
  раз на партию (`Trigger+29`, сброс только «Новой игрой» —
  `docs/audit/recon-revisit-phase-and-one-shot-triggers.md` В3).
* Freezone остался мирным: `player` не числит `syndicate` врагом
  (`alignment.txt`), а `bar_guard`'ов на freezone нет вовсе — в оригинале на тех же
  данных было бы то же самое.

Видимый владельцу эффект от смерти Лора есть, но на другой карте: вход на `redhot` с
живыми bar_guard'ами под `alignment(bar_guard,player,enemy)` включит боевой режим
(`combat_mode_at_load` считает то же самое, что `sub_5C38F0`).

## План проводки

Нового кода проводки задача не требует — вся цепочка уже стоит и перенесена задачами
KDR-9/C1/C4/N-серии:

```
выстрел → retire_dead_body → оповещение 3 шины менеджера
  → campaign_hears_a_death (гейт стороны 4: [ДИЗ 0x5d019c])
  → pol::runtime::body_died → Kill("lor") → strigger kill_lor (один раз на партию)
  → акт alignment(bar_guard,player,enemy) → ScriptWorld::set_alignment
      → живая таблица сцены (враждебность читает её каждый пересчёт)
      + Campaign::push_alignment (переживает уровень)
      + notify_player_relation_changed (0x23, [ДИЗ 0x577B45])
  → следующий вход на уровень: replay_alignment_overrides → resync_combat_mode_silently
```

Что делает эта задача:

1. **Тесты-закрепление на настоящих событиях** (`src/level/scene.rs`, corpus-гейт):
   убийство Лора на настоящем freezone штатной дверью смерти —
   * ровно ОДНО изменение отношения: `bar_guard ↔ player` enemy; `syndicate` остаётся
     neutral — **красно** для наивной реализации «фракция жертвы становится врагом»;
   * тот же выстрел чужой стороной (и без убийцы) — ноль изменений (гейт
     `on_kill`, `[ДИЗ 0x5d019c]`);
   * повторный вход на freezone: `bar_guard` враг, freezone вне боя, `syndicate`
     neutral — точное наблюдение владельца, закреплённое как верное;
   * `debug_pump_campaign` дренирует очередь актов, как живой кадр.
2. **Шов чтения** `GameScene::debug_relation(a,b)` — парный к существующему
   `debug_set_relation`, нужен проверке (решение порта: тестовый шов, как рядышком
   стоящие `debug_*`).
3. **Дока** — этот файл, заметки `recon/annotations/kdgame-kdr112.jsonl`, строка в
   `docs/pending-eyes.md` с рецептом, дающим владельцу ВИДИМЫЙ эффект: убить Лора (или
   stream) → зайти в бар на `redhot` — охрана враждебна, боевой режим.

## Чего здесь НЕТ и почему

* Правила «убил члена фракции → она враждебна» — в движке его нет (`[ДИЗ]`, граф
  вызовов писателя выше); заводить его значило бы выдумать устройство (запрет 1).
* Реакции на фазу 2 с повторным выстрелом в Лора — `strigger` одноразовый, у оригинала
  так же (`Trigger+29`).
* Механизма «убил при свидетелях» для отношений нет ни в движке (никто из слушателей
  смерти не пишет контейнеры), ни в данных (ни один триггер не спрашивает свидетелей).
