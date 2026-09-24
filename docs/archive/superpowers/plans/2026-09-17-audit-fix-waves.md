# Исправление расхождений порта по аудитам — волны 1–3 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Устранить подтверждённые аудитом расхождения порта с оригиналом волнами 1–3: красные пробы аудита становятся зелёными постоянными тестами (волна 1), состояние кампании переживает переходы и new game (волна 2), квестовая машина POL получает изоляцию bring, kill/die/shoot, pre_success, EliminateTask и Print (волна 3).

**Architecture:** Каждая задача — изолированный дефект с уже снятым контрактом оригинала (адреса в аудитах) и готовым failing-тестом (проба). Цикл: перенос пробы в постоянный тест → красный прогон → реализация по контракту → зелёный прогон → точечные тесты семейства → ревью → коммит. Порядок внутри волны задаётся зависимостями (T3→T4; T12 после T4).

**Tech Stack:** Rust workspace (`crates/kdgame`), интеграционные тесты на реальных ресурсах `/Volumes/T7/Games/ParadiseCrackedRemaster` (или `KDR_GAME_DIR`), codebase-memory для навигации, `tools/pe_disasm.py` + кэш `~/.cache/kdr-recon/kdgame` для сверки инструкций.

**Spec:** `docs/superpowers/specs/2026-09-17-audit-fix-program.md` (реестр дефектов, волны 4–6 там же). Нормативные контракты: `docs/audit/2026-09-11-recon-contracts.md`, `docs/audit/2026-09-12-top-down-parity.md`.

## Global Constraints

- Ответы и коммит-сообщения — на русском; в коммите — ID дефекта (TD-*/D*/P#) + контракт.
- Тесты — только точечные: `cargo test -p kdgame --test <файл> -- --test-threads=1 --nocapture`. Полный `cargo test --workspace` НЕ запускать. После каждой волны: `cargo check --tests -p kdgame` + clippy по затронутым crates. Мутационные прогоны запрещены.
- Пробы аудита (`docs/audit/probes/*.rs`) не редактировать; в `tests/` переносится копия с сохранением происхождения в док-комментарии («снято с <адрес>; не запись запуска оригинала»).
- Перед правкой перепроверить якорь на актуальном коде (имя функции — идентификатор, строки могли уехать; параллельные сессии работают в том же дереве). Перед `git add` проверять `git status` на незнакомые файлы — чужие не коммитить.
- Контракт оригинала переносится дословно: порядок операций, побочные эффекты, RNG, границы. Числа с пометкой `[ПСК]` в спорных местах сверять инструкциями (`tools/pe_disasm.py`, кэш `~/.cache/kdr-recon/kdgame`).
- Не добавлять поведение, которого нет в оригинале; не «улучшать» баланс/ИИ/цены.
- Заголовки тестов-проб сохраняют диагностический смысл: падение = дефект, подъём = только через исправление продакшн-кода (не ослаблением assertion).
- Коммит после каждой задачи; сообщения в стиле репо: `KDR-147 волна N: <суть> (контракт <адрес> …)`.

---

## Волна 1 — красные пробы становятся зелёными

### Task 1: TD-V01 — политика пропуска роликов Space/Esc

**Files:**
- Create: `crates/kdgame/tests/parity_film_skip.rs` (копия двух тестов пробы `docs/audit/probes/2026-09-12-top-down.rs`)
- Modify: `crates/kdgame/src/shell/scenes.rs` — `FilmScene::on_event` (~строка 134 по `dbab17b`)
- Проверить и при необходимости поправить тесты `scenes.rs`, которые закрепляют старую политику «любая клавиша»

**Interfaces:**
- Consumes: `FilmScene { queue, current, next }`, `UiEvent::Key { code, state, repeat }`, `SceneCmd::{Continue, Redraw, Switch}`.
- Produces: контракт `on_event`: `Space`(нажатие, не repeat) → следующий клип (`advance()`); `Escape` → конец всей очереди → немедленный `Switch` на следующий экран; любая другая клавиша/отпускание/repeat → `Continue`. `MouseDown` остаётся `advance()` (политика мыши у оригинала этим циклом не доказана — не менять, отметить комментарием).

- [ ] **Step 1: перенести пробу в постоянный тест**

```rust
//! TD-V01: пропуск роликов. Снято с 46C2CC (Space) / 46C2D5 (Esc); не запись запуска оригинала.
use kdgame::shell::{scenes::{FilmClip, FilmScene}, Assets};
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{FrameSource, Scene, SceneCmd, SceneCtx, SceneNode, UiElementState, UiEvent};
use std::{path::PathBuf, rc::Rc, time::Duration};
use winit::keyboard::KeyCode;

struct Still;
impl FrameSource for Still {
    fn next_rgba(&mut self, _: Duration) -> Option<(&[u8], u32, u32)> { Some((&[0,0,0,255],1,1)) }
    fn finished(&self) -> bool { false }
}
struct Target;
impl Scene for Target {
    fn render(&mut self, _: &mut SceneCtx) -> skin_ui::raster::Canvas { skin_ui::raster::Canvas::new(800,600) }
    fn as_any(&self) -> &dyn std::any::Any { self }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any { self }
}
fn films() -> FilmScene {
    FilmScene::from_clips((0..3).map(|_| FilmClip {video:Box::new(Still),audio:None}).collect(), SceneNode::Canvas(Box::new(Target)))
}
fn key(code: KeyCode) -> UiEvent { UiEvent::Key {code,state:UiElementState::Pressed,repeat:false} }
fn ctx() -> (SilentPlayer, TextRenderer) { (SilentPlayer, TextRenderer::from_bytes(BUNDLED_FONT)) }
// + тесты escape_skips_the_entire_playlist_not_one_clip и an_unrelated_key_does_not_skip_a_film
// из пробы docs/audit/probes/2026-09-12-top-down.rs, дословно.
// + третий тест: space_press_advances_exactly_one_clip — после Space количество оставшихся
// клипов уменьшилось на 1, сцена ещё НЕ Switch; и repeat-нажатие Space ничего не меняет.
```

(Точный текст трёх тестов — в пробе; третий тест написать по образцу первых двух:
`UiEvent::Key{code:Space,state:Pressed,repeat:true}` → `SceneCmd::Continue`.)

- [ ] **Step 2: красный прогон**

Run: `cargo test -p kdgame --test parity_film_skip -- --test-threads=1 --nocapture`
Expected: FAIL — Esc сейчас пропускает один клип (Redraw), буква A тоже.

- [ ] **Step 3: реализация контракта 46C2CC/46C2D5**

В `FilmScene::on_event` заменить безусловный match на:

```rust
match event {
    UiEvent::Key { code: KeyCode::Space, state: UiElementState::Pressed, repeat: false }
    | UiEvent::MouseDown => self.advance(),          // 46C2CC: Space — следующий клип
    UiEvent::Key { code: KeyCode::Escape, state: UiElementState::Pressed, repeat: false } => {
        // 46C2D5: Esc — конец всей очереди, сразу на следующий экран.
        self.queue.clear();
        self.advance()
    }
    _ => SceneCmd::Continue,                          // прочие клавиши/отпускания/repeat — мимо
}
```

(Если внутренности `advance()` не позволяют чистого «конец очереди» — опустошить `queue` и
вызвать `advance()`; сверить, что аудио текущего клипа останавливается, как при обычном
переходе — `self.audio = None` уже в `advance`.)

- [ ] **Step 4: зелёный прогон + семейство**

Run: `cargo test -p kdgame --test parity_film_skip -- --test-threads=1 --nocapture` → PASS.
Run: `cargo test -p kdgame --lib scenes:: -- --test-threads=1` → PASS (поправить лишь тесты,
закреплявшие «любая клавиша», на новый контракт).

- [ ] **Step 5: Commit** — `KDR-147 волна 1: TD-V01 пропуск роликов — Space следующий клип, Esc вся очередь, прочие клавиши мимо (46C2CC/46C2D5)`

### Task 2: TD-M01 — подтверждение выхода из главного меню

**Files:**
- Create: `crates/kdgame/tests/parity_menu_exit.rs` (тест пробы + тест согласия)
- Modify: `crates/kdgame/src/shell/scenes.rs` — обработка кнопки `exit` в `MenuScene` (искать `MenuAction::Exit` / hotspot `exit`; тест ~строка 1246 `exit must quit` закрепляет дефект)
- Возможно Modify: `crates/kdgame/src/shell/question_box.rs` (если экранам меню нужен публичный вход к вопросу)

**Interfaces:**
- Consumes: существующий `shell/question_box.rs` (QuestionBox уже реализован в порте); локализация `mm_quit` (str_res оригинала; в порту — как соседние локализованные строки меню).
- Produces: клик `exit` → показ вопроса `mm_quit`; ответ «нет»/закрытие → возврат в то же меню (тот же экран, выбор не сброшен); ответ «да» → `SceneCmd::Quit`. До ответа процесс не завершается.

- [ ] **Step 1: постоянный тест** — из пробы `main_menu_exit_first_asks_for_confirmation` дословно (клик exit НЕ даёт `SceneCmd::Quit`) + новый `exit_confirmed_then_quits`: согласие с вопросом → `SceneCmd::Quit`; отказ → сцена продолжает отвечать на ввод (можно снова кликнуть exit).

- [ ] **Step 2: красный прогон** — `cargo test -p kdgame --test parity_menu_exit -- --test-threads=1 --nocapture` → FAIL (сейчас exit = немедленный Quit).

- [ ] **Step 3: реализация 4799F0→47A9C0** — в обработчике exit вместо прямого завершения открыть QuestionBox с текстом `mm_quit` поверх меню (перевести MenuScene в состояние «вопрос открыт»: ввод идёт в вопрос, меню неактивно); «да» → Quit, «нет»/Esc → закрыть вопрос. Использовать существующий вопрос-бокс шелла; НЕ изобретать новый диалог. Отказ не должен пересоздавать MenuScene (тот же объект).

- [ ] **Step 4: зелёный + семейство** — `cargo test -p kdgame --test parity_menu_exit` PASS; `cargo test -p kdgame --lib scenes:: -- --test-threads=1` — обновить тест «exit must quit» на новый контракт (сначала вопрос, потом при согласии quit).

- [ ] **Step 5: Commit** — `KDR-147 волна 1: TD-M01 выход из меню через вопрос mm_quit, завершение только при согласии (4799F0/47A9C0)`

### Task 3: TD-Q07 — модель задач kill(X)/dead(X)

**Files:**
- Create: `crates/kdgame/tests/parity_death_tasks.rs` (три теста пробы `docs/audit/probes/2026-09-13-death-tasks.rs` дословно)
- Modify: `crates/kdgame/src/logic/pol/task.rs` — `TaskKind::KillFaction` (~153), маппинг `TaskVerbKind::Kill` (~817–819), подписки/состояние
- Modify: затронутые тесты `tests/logic_pol_quest.rs` и doc-комментарии с устаревшим выводом «kill(X) = фракция»

**Interfaces:**
- Consumes: `SignalKind::{Kill, Dead}` с именованными получателями; `QuestState::{Started, TaskDone, ReadyToFail}`; `Registry::signal`.
- Produces: `TaskKind::Kill { victim: String, require_kill_by_holder: bool }` (или два вида kill/dead — по консистентности парсера): kill(X) — Completed по сигналу Kill(X), Failed (ReadyToFail) по Dead(X), если ещё не Completed; dead(X) — Completed по любому Dead(X), сигнал Kill(X) игнорирует. Внутреннее состояние фиксируется ДАЖЕ если задача disabled; enabled ограничивает только публикацию. Успешный kill не превращается в failed от следующего dead (порядок 0→1).
- Контракт: `6279B0` (флаг +28: kill=0, dead=1), `627D40` (kill-сигнал → Completed), `627CD0` (dead-сигнал → у kill: Failed если не Completed; у dead: Completed).

- [ ] **Step 1: тест-проба дословно** (3 теста: kill completes on named kill; kill fails on dead without kill; dead waits for dead signal).

- [ ] **Step 2: красный прогон** — `cargo test -p kdgame --test parity_death_tasks -- --test-threads=1 --nocapture` → FAIL (сейчас: dead на Kill → TaskDone вместо Started; kill на Kill → Started вместо TaskDone; kill на Dead → Started вместо ReadyToFail — по журналу пробы от 13.09).

- [ ] **Step 3: реализация** — заменить инертный `KillFaction` на подписки по контракту; проверить, что `task_mark_completed`-эквивалент для этого вида задач не отбрасывает факт при disabled (общий TalkTask-контракт не переносится автоматически). Имя жертвы — ключ TaskDatabase, НЕ фракция; убрать неверные комментарии «kill(X) names a faction». Сверить, что парсер `kill(X)`/`dead(X)` в условиях задач (`task:`) идёт в новый вид.

- [ ] **Step 4: зелёный + семейство** — `cargo test -p kdgame --test parity_death_tasks` PASS; `cargo test -p kdgame --test logic_pol_quest -- --test-threads=1` — обновить тесты под новый контракт (в них могло закрепляться старое поведение).

- [ ] **Step 5: Commit** — `KDR-147 волна 1: TD-Q07 kill(X)/dead(X) — именованная жертва, раздельные подписки сигналов, факт и при disabled (6279B0/627D40/627CD0)`

### Task 4: TD-Q05a — фабрика task-условий completed/notcompleted

**Files:**
- Create: `crates/kdgame/tests/parity_task_conditions.rs`
- Modify: `crates/kdgame/src/logic/pol/cond.rs` (~238–261 `cond_derive` → `None` для `CondKind::Task`), `registry.rs` (~1282 построение `CondKind::Task`), при необходимости `task.rs` (построение объекта задачи из выражения условия)

**Interfaces:**
- Consumes: T3 (объекты kill/dead-задач существуют и хранят состояние); парсер уже даёт `CondKind::Task { pred, task }`.
- Produces: `cond_derive(CondKind::Task)` возвращает `Some(bool)` сравнением состояния задачи с предикатом (completed → TaskDone/ReadyToFail-семантика published-state; notcompleted → отрицание). Задачи-выражения в условиях строятся при сборке реестра, живут пока жив реестр, реагируют на те же сигналы (через T3), повторная деривация пересчитывает условие. initial derive при первом вычислении — не вечный false.
- Контракт: `62D5D0` (держит Task, подписка +12 через `625610`, сравнение published-state +20 с кодом предиката), `62D840` (callback: повторное сравнение + уведомление родителей).

- [ ] **Step 1: тесты** — (а) проба `notcompleted_task_condition_accepts_an_unfinished_task` дословно; (б) новый `completed_condition_fires_when_task_completes`: `trigger t2 = on_talk(npc) & completed(dead(victim)) : inc(n);` — до Dead ложно, после `signal(Dead,"victim")` — истинно и триггер срабатывает; (в) `notcompleted_condition_turns_false_after_completion` — after Dead условие отпускает.

- [ ] **Step 2: красный прогон** — `cargo test -p kdgame --test parity_task_conditions -- --test-threads=1 --nocapture` → FAIL (все три: условие вечно false/None).

- [ ] **Step 3: реализация** — при `RegistryBuilder::build` для каждого `CondKind::Task { pred, task }` строить задачу-выражение (kill/dead/task/eliminate — eliminate пока в минимальном виде «построен и живёт», полный автомат — T12); `cond_derive` сравнивает её состояние; изменение состояния задачи инвалидирует условия (тот же канал, что у `Signal`-условий). Убрать комментарий «Eliminate стоит живой кампании НИЧЕГО» — он опровергнут аудитом (15 живых употреблений в условиях).

- [ ] **Step 4: зелёный + семейство** — `parity_task_conditions` PASS; `cargo test -p kdgame --test logic_pol_quest -- --test-threads=1` и `logic_pol_wiring` — PASS.

- [ ] **Step 5: Commit** — `KDR-147 волна 1: TD-Q05a completed/notcompleted от состояния задач — фабрика task-выражений в условиях (62D5D0/62D840)`

### Task 5: TD-J01 — оси навигации журнала: up/down = темы, left/right = записи

**Files:**
- Modify: `crates/kdgame/tests/logic_journal_screen.rs` — добавить тест осей
- Modify: `crates/kdgame/src/level/scene.rs` — стрелки в `handle_screen_widget` (~12834–12849) и неверный комментарий KDR-82 над ними; исправить закрепляющие ошибку тесты в `scene.rs` (~58394+)
- Проверить ту же ошибку в database-листе (`database_navigate` идёт теми же строками)

**Interfaces:**
- Consumes: `journal_navigate(theme_step, entry_step)` / `database_navigate(...)`; наблюдаемая `journal_text(&scene, "JournalSheet", "theme_number")` (хелвер теста уже существует в `logic_journal_screen.rs`).
- Produces: контракт `46ECB0`/`58E9A0`: `up`(код 0) → следующая тема; `down`(1) → предыдущая тема; `left`(2) → предыдущая запись; `right`(3) → следующая запись. Клик по стрелке — тем же путём, что у production (`debug_screen_click` по `debug_screen_widget_rect`).

- [ ] **Step 1: тест** — в `logic_journal_screen.rs` по образцу существующих: открыть журнал (J), запомнить `theme_number`; нажать `up` → тема изменилась вперёд; `down` → назад; нажатия `left`/`right` тему НЕ меняют (меняют запись). Аналогично одна проверка для database-вкладки.

- [ ] **Step 2: красный прогон** — `cargo test -p kdgame --test logic_journal_screen -- --test-threads=1 --nocapture` → FAIL (сейчас up/down двигают записи).

- [ ] **Step 3: реализация** — в `handle_screen_widget` поменять раскладку аргументов на `"up" => navigate(1,0)`, `"down" => navigate(-1,0)`, `"left" => navigate(0,-1)`, `"right" => navigate(0,1)` (порядок аргументов сверить по сигнатуре — первый = темы). Комментарий переписать: контракт по числовым кодам `46ECB0` (записи `46EE79/46EEBB/46EEFD/46EF47`, диспетчер `4714F0` передаёт индекс кнопки), прежний `[ВЫВ]` KDR-82 опровергнут аудитом TD-J01.

- [ ] **Step 4: зелёный + семейство** — `logic_journal_screen` PASS; тесты `scene.rs` c прежними осями — обновить на контракт (это исправление неверного закрепления, оговорить в коммите).

- [ ] **Step 5: Commit** — `KDR-147 волна 1: TD-J01 стрелки журнала по числовым кодам: up/down — темы, left/right — записи (46ECB0/58E9A0)`

**— конец волны 1: ревью сабагентом (соответствие контрактам, нет выдуманных правил), прогон всех 5 тест-файлов волны координатором, `cargo check --tests -p kdgame`, clippy, обновление спеки (статусы), отчёт владельцу. —**

---

## Волна 2 — состояние кампании

### Task 6: D16/P1 — кошелёк кампании переживает переход карты

**Files:**
- Create: `crates/kdgame/tests/parity_campaign_state.rs` (пробы money+handbook из `docs/audit/probes/2026-09-10-followup.rs`)
- Modify: `crates/kdgame/src/level/scene.rs` — `Incoming` (~3713), создание сцены (~5183 `Purse::new()`), места чтения/записи кошелька
- Modify: оба `arrive_*` маршрута перехода — передать кошелёк в `Incoming`

**Interfaces:**
- Consumes: `Incoming { squad, landing_point, camera_pose, rng, maps }` — паттерн уже established (rng/maps так же стали кампанным состоянием).
- Produces: `Incoming.purse: Option<...>` (или перенос поля в CampaignState по консистентности с rng); сцена при входе берёт привезённое значение, `Purse::new()`=100 — только первый запуск без Incoming. Возврат/дублирование при ошибке загрузки назначения исключены (переход неудачен → исходная сцена не тронута).
- Контракт: `52BAD0` ленивый синглтон; сброс только new game (`50E530(0)`, это T8) — обычный переход НЕ сбрасывает.

- [ ] **Step 1: тест-проба** — `money_survives_actual_scene_transition` дословно из followup-пробы (before=1234, реальный переход h_house→china_town через `ScriptWorld::request_level` + tick).
- [ ] **Step 2: красный прогон** — FAIL: after=100.
- [ ] **Step 2a: тест-дубль** — `two_transitions_keep_the_wallet` — china_town → назад (h_house): сумма та же; покупка на промежуточной карте учитывается.
- [ ] **Step 3: реализация** — по паттерну `rng`/`maps`: при переходе упаковать `self.purse` в `Incoming`, при создании следующей сцены распаковать. Проверить оба маршрута (`arrive_through_exit`, `arrive_at_named_level`).
- [ ] **Step 4: зелёный + семейство** — `parity_campaign_state` PASS (money-часть); `cargo test -p kdgame --test logic_trade -- --test-threads=1` PASS (кошелёк участвует в торговле).
- [ ] **Step 5: Commit** — `KDR-147 волна 2: D16 кошелёк — состояние кампании, переезжает через Incoming (52BAD0)`

### Task 7: D17/P1 — справочник знаний переживает переход карты

**Files:**
- Modify: `crates/kdgame/tests/parity_campaign_state.rs` (+проба handbook)
- Modify: `crates/kdgame/src/level/scene.rs` — `handbook: Handbook::new()` на входе; `Incoming`

**Interfaces:** как T6: handbook едет в `Incoming`; повторная выдача уже выданного набора после перехода не добавляет записей. Контракт: архивы — синглтоны + часть сохранения `50EC10`; сброс — только new game (T8), НЕ переход; НЕ переносить знания повторной выдачей исходных наборов.

- [ ] **Step 1: проба** `handbook_survives_actual_scene_transition` дословно.
- [ ] **Step 2: красный** — FAIL: duplicated_after_adds_new=true.
- [ ] **Step 3: реализация** — Handbook в Incoming по образцу T6; сверить `add_info`/признаки прочитанности.
- [ ] **Step 4: зелёный + семейство** — `parity_campaign_state` PASS целиком; `logic_journal_screen` PASS (справочник показывается вкладкой database).
- [ ] **Step 5: Commit** — `KDR-147 волна 2: D17 справочник знаний переезжает через Incoming, повторная выдача не дублирует (50EC10)`

### Task 8: TD-M04 — «новая игра» сбрасывает сценарное состояние

**Files:**
- Create: `crates/kdgame/tests/parity_new_game_reset.rs`
- Modify: `crates/kdgame/src/logic/pol/runtime.rs` (`PolRuntime::init` одноразовый; `runtime::reset`) и/или `shell/scenes.rs` (`MenuScene::act(new)`)
- Modify: `level/scene.rs` — только если сброс требует входа на первой карте

**Interfaces:**
- Produces: `runtime::new_campaign()` (или расширение `reset`): сброс ЖИВЫХ состояний разобранных объектов — счётчики, квесты, одноразовые триггеры, addrec-записи дневника, TaskDatabase, новости; кошелёк/отношения/справочник — в сброс (связь `50E530(0)`); файлы НЕ перечитываются заново обязательно — допустимо перепостроить реестр из сохранённых исходников (наблюдаемо эквивалентно: детерминированные данные). `game.helper = 1`-эквивалент, если порт хранит.
- Инвариант: обычный переход карты этот сброс НЕ вызывает (T6/T7 уже закрепляют перенос).
- Контракт: `47A1F0(new) → 5C28F0 → 5C2970 → 5CAC80` (slot6 persistent-объектов) → `5CBCF0` (дневник) → `5D06B0` (TaskDatabase) → `50E530(0)` (кошелёк/отношения).

- [ ] **Step 1: тест** — сценарий: кампания с `counter c=0; strigger once = context(start) : inc(c);` (одноразовый) и квестом; загрузить h_house, прокрутить кадры (триггер сработал, c=1); перейти на china_town и назад — c=1 (переход НЕ сбрасывает — уже гарантия T6-паттерна, но закрепить явно); затем «новая игра» (вызов нового сброс-входа + повторная загрузка стартовой карты) — c снова 0, триггер срабатывает заново, квесты в исходном состоянии, кошелёк/справочник — исходные.
- [ ] **Step 2: красный** — FAIL: после «new» без перезапуска процесса состояние живо (или сброс-входа не существует — тест не компилируется ⇒ сначала завести минимальный вход-заглушку, возвращающий прежнее поведение, чтобы тест именно краснил поведение, а не сборку).
- [ ] **Step 3: реализация** — сброс-вход + вызов из `MenuScene::act(new)` (или из построителя LoadingScene, где порт уже создаёт новую кампанию — найти фактический шов «new»); убедиться, что `-load`/переход карты его не задевают.
- [ ] **Step 4: зелёный + семейство** — `parity_new_game_reset` PASS; `parity_campaign_state` PASS (не сломан перенос); `cargo test -p kdgame --test game_route -- --test-threads=1` PASS.
- [ ] **Step 5: Commit** — `KDR-147 волна 2: TD-M04 новая игра сбрасывает сценарные состояния без перезапуска процесса (5CAC80/5CBCF0/5D06B0/50E530)`

**— конец волны 2: ревью, прогон всех тестов волн 1–2, check/clippy, статусы в спеке, отчёт. —**

---

## Волна 3 — квестовая машина POL

### Task 9: TD-Q01 — изоляция bring-задач

**Files:**
- Create: `crates/kdgame/tests/parity_bring_isolation.rs` (проба `docs/audit/probes/2026-09-13-bring-isolation.rs` дословно, включая хелперы)
- Modify: `crates/kdgame/src/logic/pol/` — `pump_bring_deliveries` / `task_bring_taken` (искать по имени; сейчас завершает ВСЕ задачи с парой item/who)

**Interfaces:**
- Produces: выдача предмета завершает ТОЛЬКО задачу, чей акт поднял вопрос (или чей pre-success ждёт именно её); вторая независимая bring-задача с той же парой остаётся Started. Контракт: `629330` меняет поля только СВОЕГО this.
- [ ] Step 1: проба дословно. Step 2: красный (`cargo test -p kdgame --test parity_bring_isolation -- --test-threads=1 --nocapture`, ожидаемо обе задачи Completed). Step 3: завершение конкретной задачи по её собственному экземпляру (передавать task id через вопрос → ответ). Step 4: зелёный + `logic_pol_bring` PASS. Step 5: Commit — `KDR-147 волна 3: TD-Q01 одна выдача завершает только свой bring-акт (629330)`.

### Task 10: TD-Q06 — сценарные акты kill/die/shoot

**Files:**
- Create: `crates/kdgame/tests/parity_script_death_acts.rs`
- Modify: исполнители актов (`act_world/act_entity/act_campaign` — ветви Kill/Die/Shoot; парсер уже знает глаголы)

**Interfaces:**
- Produces: `ShootDieAct`-эквивалент (`630D40`): start находит стрелка/цель (die — без стрелка), создаёт НАСТОЯЩУЮ активность броска/выстрела; update ждёт её завершения; при kill-флаге по завершении — смерть цели с указанием виновника (обычные последствия: лента, on_kill/on_dead, вещи), shoot-режим только стреляет. Режимы: die=kill1/shoot0 (`621E2D/2F`), kill=1/1 (`6226C4/C6`), shoot=0/1 (`623B04/B6`). Shoot без kill смещает точку прицеливания (`630F10`).
- Тест: кампания `on_talk(npc): kill(npc,victim);` на h_house — после разговора victim гибнет настоящей смертью (health→0, on_dead-сигнал, лента), акт завершается, сцена продолжается; вариант die(gem) — цель без стрелка; вариант shoot — выстрел без смерти.
- [ ] Step 1: тест (по хелперам пробы bring — подход/разговор уже отработаны там). Step 2: красный (акт — пустой тик, тело живо). Step 3: реализация через существующую машину выстрела/броска порта. Step 4: зелёный + `logic_pol_events`/`logic_attack` PASS. Step 5: Commit — `KDR-147 волна 3: TD-Q06 сценарные kill/die/shoot — настоящая активность выстрела и смерть с виновником (630D40/630F10/631170)`.

### Task 11: TD-Q02 — ожидание pre_success своего акта

**Files:**
- Create: `crates/kdgame/tests/parity_pre_success.rs`
- Modify: `drain_pre_success` (порт; сейчас ждёт пустоты всей очереди)

**Interfaces:** завершение pre_success-акта возобновляет обход по жетону КОНКРЕТНОГО акта (`625B20` ждёт isDone своего обёрнутого акта). Тест: `pre_success` с долгим независимым актом позади — выдача не ждёт его; вложенные qsend не ломаются.
- Steps: тест → красный → реализация (жетон завершения вместо «очередь пуста») → зелёный + `logic_pol_sched`/`logic_pol_talk` PASS → Commit `KDR-147 волна 3: TD-Q02 pre_success ждёт только свой акт (625B20)`.

### Task 12: TD-Q05b+TD-F03 — EliminateTask как событийный автомат

**Files:**
- Create: `crates/kdgame/tests/parity_eliminate_task.rs`
- Modify: `logic/pol/task.rs` (+задача-вид Eliminate), `registry.rs`/`cond.rs` (построение из T4), шина TaskDatabase-сигналов

**Interfaces:**
- Produces: EliminateTask (`62C070`): поля группа(+28)/уровень(+40)/список наблюдаемых тел(+60)/режим(+64)/счётчик(+68). Сигналы (словарь TaskDatabase, не entity-bus!): spawn-3 не-игрока подходящей группы на нужном уровне → добавить тело (+две подписки на id), счётчик+1, 0→1 публикует NotCompleted; деструктор-14 → снять запись, счётчик-1; 1→0 → Completed (при enabled); смена уровня 12/11 → enable/disable; смена стороны 9 → перевыгнать. on_dead — НЕ сигнал этому автомату. Начальное «никого не добавляли» ≠ 1→0 — не склеивать.
- Мост TD-F03: спавн-события порта (добавление тела на карту), деструкция (уход/смерть-уничтожение сущности — отдельный сигнал от on_dead!), смена стороны, смена расстановки — доходят до задач. Проверить по таблице TD-F03 (spawn3/flag0, spawn3/flag1, spawn6, manager-event8→14, выход уровня→11).
- Тест: синтетическая кампания: условие `completed(eliminate(group,level))` + две сущности группы на карте; убрать обе (деструкция) → условие истинно; проверить также notcompleted пока жива одна; смену уровня (disable); появление новой сущности группы (счётчик растёт).
- Steps: тест → красный → реализация автомата + моста → зелёный + `parity_task_conditions` (не сломан) + `logic_pol_entity` PASS → Commit `KDR-147 волна 3: TD-Q05b EliminateTask — наблюдаемые тела, счётчик, сигналы спавна/деструкции/уровня (62C070, мост TD-F03)`.

### Task 13: TD-L05 — PrintAct в ленту

**Files:**
- Create: `crates/kdgame/tests/parity_print_act.rs`
- Modify: исполнитель актов (ветвь Print) + лента сообщений

**Interfaces:** `630110`: непустая строка → лента (`56E350`-эквивалент = `post_message` без stderr-пути TD-L01 — stderr-дублирование здесь не трогать, это волна 5); ведущий `$` снимается, остаток разрешается как ключ строки. Тест: `on_talk(npc): print(Привет);` → строка в messages; `print($key)` → локализованный текст; пустой print — ничего.
- Steps: тест → красный → реализация → зелёный → Commit `KDR-147 волна 3: TD-L05 PrintAct пишет в ленту, $-ключ разрешается (630110/6300E0)`.

**— конец волны 3: ревью, полный прогон всех parity_* тестов волн 1–3, check/clippy, статусы спеки, отчёт владельцу со списком видимых побед и сценарием глазной проверки. —**

## Self-Review (выполнен при составлении)

1. **Покрытие спеки:** волна 1 = TD-V01/M01/Q07/Q05a/J01; волна 2 = D16/D17/TD-M04; волна 3 = TD-Q01/Q06/Q02/Q05b+F03/L05 — все пункты реестра волн 1–3 имеют задачи. Волны 4–6 — в спеке, планы режутся при старте каждой.
2. **Плейсхолдеры:** код тестов дан пробами дословно или явными контракт-assertions; шаги реализации — поведенческие контракты с адресами (точный код пишет исполнитель по актуальному дереву — номера строк от `dbab17b` могли уехать, идентификатор — имя функции).
3. **Консистентность типов:** T3 (вид kill/dead) используется T4 (фабрика условий) и T12 (Eliminate поверх того же входа подписок); T6/T7 расширяют один `Incoming` — реализовывать подряд одним паттерном.
