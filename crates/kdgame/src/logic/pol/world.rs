//! The seam between an act and the level it acts on — task C0.
//!
//! Contract: `docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`, decisions 1 and 2.
//! The trait is declared WHOLE here, once, in the first task of session C, so that the four tasks
//! that fill it in (C1 rewards, C2 entities, C3 campaign, C4 the wiring into `GameScene`) never have
//! to reshape it and never collide in this file.
//!
//! # Why the acts reach the world directly, and not through the act log
//!
//! Until now every verb was a stub that wrote its call into [`super::act::ActLog`], and
//! [`super::runtime::PolRuntime`] read that log back to move counters and the journal. That works
//! for INSTANT verbs and for nothing else: `open`/`close` are acts with a DURATION, and the duration
//! is handed to them by the door in the frame they start. `[ПСК]` `PoL::DoorAct::start` `0x62FFA0`
//! takes `t = sub_4367F0(obj, …)` and stores `remaining = t − now`; a door that is not there yields
//! `0.0` and the act finishes on its first `update` (`docs/audit/recon-script-04-acts.md` §Q6).
//! A post-hoc walk over the log physically cannot put that number back inside the act. The original
//! calls the world from the act body, so the port hands the act body a world.
//!
//! ⛔ What did NOT move here: the counter verbs (`inc`/`dec`/`add`/`reset`/`pulse`), the journal
//! verbs (`addrec`/`eraserec`/`add_news`) and `qsend`. Their addressee is the registry and the quest
//! log, not the level, and `PolRuntime::apply_new_effects` keeps them (contract §1).
//!
//! ⚠️ **There is no `die` here.** `docs/audit/recon-script-04-acts.md` §Q6 records the class behind
//! the verb as "probably `PoL::ShootDieAct` — **not taken apart**", and the shipped campaign uses it
//! zero times. Declaring a method for it would be inventing a shape (`docs/REGLAMENT.md`,
//! prohibition 2); the verb stays a stub and the debt is a line in `PLAN.md`.

use crate::logic::alignment::Relation;
use crate::logic::movepoints::{Gait, Stance};

/// ⭐ **Task D1.** Where a scripted walk is sent — the two forms the language has for saying it.
///
/// `[ПСК]` `PoL::MovePersonAct` keeps both in the same object: `+24`/`+28` are the coordinates,
/// `+36` the zone name, and `+50` the flag that says which of the two `start` should believe
/// (`docs/audit/recon-script-04-acts.md` §Q5, step 2). The port makes the flag the discriminant
/// instead of carrying three fields and a boolean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveTarget<'a> {
    /// `walk(who, x, y)` / `run` / `crawl` — a pair of grid coordinates, which `start` checks
    /// against the grid's own size (`0 <= x < width`, `0 <= y < height`) before doing anything else.
    Cell { x: i32, y: i32 },
    /// `walkz(who, zone)` / `runz` / `crawlz` — the NAME of a labelled grid cell, resolved by
    /// `sub_633720` ([`crate::logic::grid::Grid::named_cell`]). A name nothing carries finishes the
    /// act on the spot, silently.
    Zone(&'a str),
}

/// ⭐ **Task D1.** Which of the three gaits the verb asks for — the index `PoL::MovePersonAct`
/// keeps in `+32` and uses as `3 * gait` into the movement-parameter table.
///
/// **The table itself has now been read out of the image** (`[ДАН]` bytes at VA `0x70AAD8`, 36 of
/// them, three rows of three dwords; recon `docs/audit/recon-script-04-acts.md` §5 listed it as
/// unread). `start` (`0x633810`) applies each column through a different setter:
///
/// | `3 * gait` column | setter | writes | `walk` (0) | `run` (1) | `crawl` (2) |
/// |---|---|---|---|---|---|
/// | `dword_70AAD8` | `sub_545FC0` | `GraphHuman+48`, the tactical stance | `2` | `2` | **`1`** |
/// | `dword_70AADC` | `sub_545F70` | `GraphHuman+44`, the gait | `2` | **`1`** | `2` |
/// | `dword_70AAE0` | `sub_5460C0` | `GraphHuman+52`, the standing sub-mode | `2` | `2` | `2` |
///
/// Every reader of `+48` in the image tests it strictly `== 1`
/// ([`Stance`]'s own doc), and every reader of `+44` tests `== 1` for "running" — so the rows say,
/// in order: walk standing, RUN standing, walk CROUCHED. The third column never varies and is the
/// value the `GraphHuman` constructor already writes (`sub_545720`), i.e. the port has nothing to
/// reproduce for it.
///
/// ⚠️ `sub_545F70` applies the run VETO (`sub_514A70`) to whatever it is handed, exactly as the
/// player's own gait button does, so `run(...)` on a body that may not run walks instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveGait {
    /// Row 0 — stance `2`, gait `2`.
    Walk,
    /// Row 1 — stance `2`, gait `1`.
    Run,
    /// Row 2 — stance **`1`** (crouched), gait `2`. `[ДАН]` 0 occurrences in the shipped campaign.
    Crawl,
}

impl MoveGait {
    /// The row of the table above, as this port's own two posture types.
    #[must_use]
    pub const fn parameters(self) -> (Gait, Stance) {
        match self {
            MoveGait::Walk => (Gait::Walk, Stance::SimpleStand),
            MoveGait::Run => (Gait::Run, Stance::SimpleStand),
            MoveGait::Crawl => (Gait::Walk, Stance::Crouch),
        }
    }
}

/// ⭐ **Task D1.** What [`ScriptWorld::script_move`] hands back when a walk really began — the act's
/// own `+64` (the `MoveActivity`) and `+52/+56/+60` (the three parameters it overwrote), rolled
/// into one value.
///
/// The saved parameters live in the ACT rather than in the world because that is where the original
/// keeps them: `start` (`0x633810`) reads the mover's `+44`/`+48`/`+52` into the act's own fields
/// before writing the gait row over them, and `update` (`0x633AB0`) puts them back the moment the
/// activity stops. A walk the act never started has nothing to put back, which is why this is
/// wrapped in an `Option` at the call site rather than carrying a "did it run" flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptMove {
    /// Which body is walking. ≙ the act's `+68` (`HumanEntity*`); in this port a body is an index
    /// НОМЕР СУЩНОСТИ этого тела (`R4a1`) — индекс слота
    /// `crate::logic::registry::Registry`, он же ключ `crate::level::scene::GameScene::body`.
    pub body: usize,
    /// ⭐ **`R4e`: КАКАЯ ИМЕННО прогулка — то, чем порт заменяет указатель `act+68`.**
    ///
    /// `[ДИЗ 0x633A11..0x633A19]` оригинал кладёт в `act+68` указатель на ходока и подписывает свой
    /// `EntityObserver` на его код 6; `[ДИЗ 0x6336A0..0x6336DE]` слот 1 наблюдателя это поле
    /// обнуляет, а `[ПСК 0x633AB0]` `update` возвращает походку только при `*(this+68) != 0`.
    /// ⇒ погибший ходок походку никому не возвращает.
    ///
    /// У порта тело адресуется НОМЕРОМ СЛОТА, а номер переиспользуется `[ДИЗ 0x516EB7..0x516ECC]`,
    /// поэтому одного `body` мало: сравнивать надо не номер, а прогулку. Номерок выдаёт
    /// `GameScene::script_apply_gait` и держит `GameScene::script_move_tickets`.
    pub ticket: u64,
    /// ≙ the act's `+60` — the gait the body had before the verb overwrote it.
    pub saved_gait: Gait,
    /// ≙ the act's `+52` — the tactical stance it had.
    pub saved_stance: Stance,
}

/// Everything an act can touch in the world. ≙ the globals through which the original's acts reach
/// the level: the entity registry (`sub_5C6A50`), the spawner (`dword_70FD74`), the faction manager
/// (`sub_576080`), the roster (`sub_5CA090`) and the screen manager (`dword_70D3F4`).
///
/// Every method is a stub in task C0 — nothing calls the trait yet except the acts that C1–C3 will
/// rewrite. [`NoWorld`] is what the game passes until C4 makes `GameScene` implement this.
pub trait ScriptWorld {
    // --- C2: entities -------------------------------------------------------

    /// ≙ spawner slot 12 `sub_54B490` plus the `SpawnOnlyWithSysId` rule.
    /// Returns how many bodies were put on the level.
    fn spawn_by_sys_id(&mut self, sys_id: &str) -> usize;

    /// ≙ `PoL::DisappearAct` `0x633460`: take EVERY body with this `sys_id` off the level.
    fn disappear(&mut self, sys_id: &str) -> usize;

    /// ≙ `PoL::DestructAct` `0x630D10`: 10000.0 damage to the object with this name.
    fn destruct(&mut self, name: &str);

    /// ≙ `PoL::DoorAct::start` `0x62FFA0`. Returns how many seconds the door will take to move;
    /// no such door ⇒ `0.0`, and the act finishes on its first `update`.
    fn door(&mut self, name: &str, open: bool) -> f32;

    // --- C1: rewards and relations ------------------------------------------

    /// How many fighters are in the squad — the divisor of `exp(N)` (≙ counting entities of
    /// kind 256 / filter 4).
    fn squad_size(&self) -> usize;

    /// Hand out one increment per fighter, in squad order. ≙ `sub_526A20` + `sub_514190`.
    fn grant_experience(&mut self, per_member: &[i32]);

    /// ≙ `PoL::GiveItemsAct` `0x6331D0`. `to = None` ⇒ the player.
    fn give(&mut self, item: &str, to: Option<&str>);

    /// ≙ `PoL::GiveMoneyAct` `0x631A90` (0 calls in the shipped data, but the verb exists).
    fn give_money(&mut self, amount: i32);

    /// ≙ `sub_577D30`, called TWICE — the relation is set symmetrically.
    fn set_alignment(&mut self, a: &str, b: &str, relation: Relation);

    // --- C2: the squad ------------------------------------------------------

    /// ≙ `sub_5C9640`/`sub_5CA730` on the roster `sub_5CA090()`. `force_` and only `force_`.
    fn roster_set(&mut self, sys_id: &str, allowed: bool);

    /// ≙ `sub_5C62E0` — joining the squad THROUGH the roster check.
    fn squad_add(&mut self, sys_id: &str) -> bool;

    /// ≙ `sub_5C71A0` — leaving the squad.
    fn squad_remove(&mut self, sys_id: &str) -> bool;

    // --- C3: the campaign ---------------------------------------------------

    /// The second half of `enable_level`/`disable_level`: recompute the bit mask of the CURRENT
    /// map's active exit zones. ≙ `sub_534040(dword_70FC4C, …)` inside `sub_549CF0`.
    fn refresh_exit_mask(&mut self);

    /// ≙ `sub_523B10` — ask the screen manager for a level change. Does not load the level itself.
    fn request_level(&mut self, destination: &str);

    /// ≙ `sub_46AF10` — the movie's name, with no path and no extension.
    fn play_movie(&mut self, name: &str);

    /// ⭐ TD-V02 ≙ the nested playback loop of `sub_46BCE0`: `true` while the film raised by
    /// [`Self::play_movie`] is still on the screen. The original's `MovieAct` (`0x630350`) spends
    /// that loop INSIDE its start call — the act never gets an `update`, and the whole level stands
    /// still, until the film is over or skipped; the port spreads the same stall over frames, and
    /// this question is what holds the act (and the queue behind it) for that time.
    ///
    /// The default is `false` — "already over" — which is the original's own answer for a world
    /// whose player is synchronous: by the time `play_movie` returns, the film has played.
    fn movie_playing(&self) -> bool {
        false
    }

    /// ≙ `WinGameAct` / `LooseGameAct`: raise the "the game is over" flag.
    fn end_game(&mut self, win: bool);

    // --- D2: the camera -----------------------------------------------------
    //
    // Three methods, not one, because the ORDER in which `camfocus` tries them is the original's
    // own and lives in the act body ([`super::act_cam`], `PoL::CameraFocusAct::start` `0x633E20`).
    // A single `look_up_this_name` on the world would hide that order inside the level and make it
    // unobservable — and the order is exactly what decides which of two things sharing a name the
    // camera flies to.
    //
    // ⚠️ The SECOND of `camfocus`'s three steps is deliberately absent here: it reads the global
    // registry of death places ([`super::death_place`]), which the original also reaches through a
    // singleton (`sub_5C6A10` → `sub_5CF9E0()`) rather than through the level.

    /// ≙ `sub_5C6A50(name)` → `sub_5164E0` → `sub_546990(e)`: where the body carrying this `sys_id`
    /// stands RIGHT NOW, or nothing when no body on this level carries it.
    ///
    /// The first of `camfocus`'s three resolution steps, and the only one `camfollow` has.
    fn entity_position(&self, sys_id: &str) -> Option<[f32; 3]>;

    /// ≙ `sub_4315D0(objects, name)` → the object record's `+372/+376/+380`: where the level object
    /// with this editor name sits. The third and last of `camfocus`'s resolution steps — this is
    /// what makes `camfocus(door_entrance02)` and `camfocus(super_door_a)` work.
    fn object_position(&self, name: &str) -> Option<[f32; 3]>;

    /// ≙ `sub_494300(cameraman, point, seconds)` — `Cameraman::MoveTo`, the one primitive both
    /// camera verbs end in. `seconds` is the destination keyframe's TIME on the camera track, which
    /// is what the two acts pass their constants as: `0.5f` for `camfocus`, `0.2f` for `camfollow`.
    ///
    /// ⚠️ The point is the target's RAW position. The one-metre lift of
    /// [`crate::logic::camera_take::EntityTake::FOCUS_HEIGHT`] belongs to `EntityFocus::visit`
    /// (`sub_530660`), a different caller of the same primitive; neither camera verb goes through
    /// it, and adding the metre here would aim every scripted shot above its subject.
    fn camera_move_to(&mut self, point: [f32; 3], seconds: f32);
    // --- D1: scripted movement ----------------------------------------------

    /// ⭐ **Task D1.** ≙ `PoL::MovePersonAct::start` (`0x633810`), all seven of its steps
    /// (`docs/audit/recon-script-04-acts.md` §Q5):
    ///
    /// 1. find the body by `sys_id` (`sub_5C6A50`, a sweep over the level's entities comparing
    ///    `entity->info->sysId`, not a name);
    /// 2. for a [`MoveTarget::Zone`], resolve the name to coordinates (`sub_633720`);
    /// 3. check `0 <= x < width` and `0 <= y < height`;
    /// 4. if the body already stands there, give up;
    /// 5. build the path (`sub_55C2E0`) — **an empty path gives up too, silently and with no
    ///    error of any kind**;
    /// 6. overwrite the mover's three movement parameters from the `3 * gait` row
    ///    ([`MoveGait`]), keeping what was there;
    /// 7. create the move activity (`sub_5AD870(entity, path, 0x80020)`).
    ///
    /// `None` is every one of those give-ups, and the act is then finished by its first `update` —
    /// the original's own `if (activity == 0) done = 1`. `Some` carries what step 6 saved, for
    /// [`Self::script_move_finish`] to put back.
    ///
    /// ⭐ **A scripted walk spends no movement points and is limited by none.** The word
    /// `0x80020` carries neither `UpdateMPDrv` (`0x1`) nor `MPLimitDrv` (`0x4`) nor `StepLimitDrv`
    /// (`0x8`) — see [`crate::logic::activity::MASK_MOVE_SCRIPT`] and its three neighbours for the
    /// `test bl, N` behind each. So a cutscene moves a body that has nothing left, and moves it the
    /// whole way.
    fn script_move(
        &mut self,
        sys_id: &str,
        target: MoveTarget<'_>,
        gait: MoveGait,
    ) -> Option<ScriptMove>;

    /// ⭐ **Task D1.** ≙ the question `PoL::MovePersonAct::update` (`0x633AB0`) opens with:
    /// `activity->isRunning()`. `true` means the act stays; `false` means this frame is its last.
    ///
    /// ⚠️ **There is no timeout.** The original has none, and an act whose walk never ends holds
    /// the whole queue for ever — which is a property of the data, not a bug to guard against here.
    fn script_move_running(&self, body: usize) -> bool;

    /// ⭐ **Task D1.** ≙ the rest of `PoL::MovePersonAct::update` (`0x633AB0`) once the activity has
    /// stopped: put the three saved movement parameters back on the mover
    /// (`sub_545F70`/`sub_545FC0`/`sub_5460C0` with the act's own `+52/+56/+60`) and let the
    /// activity go.
    ///
    /// Called exactly once per walk that really started, in the frame `script_move_running` first
    /// answers `false`.
    fn script_move_finish(&mut self, handle: ScriptMove);

    // --- TD-Q06: сценарный выстрел и смерть (ShootDieAct 630D40) ---------------------------

    /// ⭐ TD-Q06 ≙ `sub_630F10`: создать НАСТОЯЩУЮ активность выстрела `shooter → target`
    /// (со временем полёта, уроном и расходом патронов). `false` — пара тел или оружие
    /// не нашлись и активность не создана: акт завершается молча, как `MovePersonAct`'s
    /// «activity == 0 → done = 1».
    fn script_shoot(&mut self, _shooter: &str, _target: &str) -> bool {
        false
    }

    /// ⭐ TD-Q06 ≙ `sub_631170`'s «активность ещё идёт»: летят ли ещё пули этого стрелка.
    fn script_shot_running(&self, _shooter: &str) -> bool {
        false
    }

    /// ⭐ TD-Q06 kill-режим ≙ `sub_518BC0(цель, виновник)` из `sub_631170`: БЕЗУСЛОВНАЯ
    /// гибель цели по системному имени — с полным запасом здоровья, с настоящими
    /// последствиями (лента, on_kill/on_dead, вещи, анимация). `perpetrator` — `None`
    /// у `die(X)` (смерть без убийцы), имя стрелка у `kill(A,B)`.
    fn script_kill_by(&mut self, _target: &str, _perpetrator: Option<&str>) {}
    // --- D3: the cutscene mode ----------------------------------------------

    /// ≙ the gate `sub_6341B0` (`0x6341B0`): may a scene start on this frame?
    ///
    /// The original asks the widget manager for a child named `"LoadingScreen"` (`off_6F27E0`,
    /// read from the image at `0x687384`) and answers yes when there is none or it is invisible —
    /// so a scene declared on `on start` WAITS OUT the level load instead of playing under it.
    /// See [`crate::logic::script_scene::ScriptSceneMode::gate_open`].
    fn scene_gate_open(&self) -> bool;

    /// ≙ `SceneLock::SceneLock` (`sub_634B80`, `0x634B80`): `dword_711688++`, and the mode is
    /// entered only on the `0 -> 1` transition ([`crate::logic::script_scene::ScriptSceneMode`]).
    fn enter_scene_mode(&mut self);

    /// ≙ `SceneLock::~SceneLock` (`sub_634BB0`, `0x634BB0`): `--dword_711688`, and the mode is left
    /// only on the `1 -> 0` transition.
    fn leave_scene_mode(&mut self);

    // --- E1: the spoken line ------------------------------------------------
    //
    // Three methods, not one, because the original's own show and its cleanup stand on either side
    // of a call that does not return: `sub_550FB0` mutes, aims the camera, opens the window
    // (`sub_45D720`), and only after the nested game loop `0x4AEB40` has ended puts the volume
    // back. The port has no nested loop (contract §1), so the two halves become two calls and the
    // question in between becomes the third.

    /// ⭐ **E1.** ≙ `PoL::SayAct::update` (`0x62FCD0`) down to `sub_550FB0` (`0x550FB0`), i.e.
    /// everything up to the blocking call:
    ///
    /// 1. find the entity by `sys_name` (`sub_5C6A50`, a sweep over the level's entities);
    /// 2. **nobody carries the name ⇒ nothing is shown at all**, and the act is done in this same
    ///    `update` — the original's own silent branch;
    /// 3. resolve the phrase in `locale.txt` (`sub_5CFA30`), which never fails: a missing key comes
    ///    back as the text `No such phrase: <key>` and is SHOWN;
    /// 4. hide the HUD, halve the master volume, fly the camera to the speaker over
    ///    [`crate::logic::say::CAMERA_SECONDS`], start the `.wav`;
    /// 5. open `DialogScreen` with the composed record ([`crate::logic::say::SayRecord`]).
    ///
    /// `true` when a window really opened and the act must now wait for the player.
    fn say_show(&mut self, who: &str, phrase_key: &str) -> bool;

    /// ⭐ **E1.** ≙ the loop condition `sub_4AF750` reads — the byte `DialogScreen+92`, raised by a
    /// click on `back` (`sub_45E870`) or by any of the four keys of
    /// [`crate::logic::say::CLOSING_KEYS`] (`sub_45F6F0`).
    ///
    /// `true` = the player has not closed the window yet, so the act holds the whole queue.
    fn say_window_open(&self) -> bool;

    /// ⭐ **E1.** ≙ the tail of `sub_45D720` plus the tail of `sub_550FB0`: put the master volume
    /// back and restore whatever the show took away. Called exactly once per shown line, in the
    /// frame the window is first found closed.
    fn say_finish(&mut self);

    /// ⭐ **V1b.** ≙ окно `gqs_add_hero` «Взять %s в команду?» внутри `sub_5C62E0`:
    ///
    /// ```text
    /// msg = format(str_res["gqs_add_hero"], имя);
    /// if ( v2->info[108] == 0 || noAsk || sub_5C71E0(msg) )   // <- вопрос
    ///     sub_5C6780(v2, 4);                                  // <- вступление
    /// ```
    ///
    /// `true` — окно действительно открылось, и акт обязан ЖДАТЬ, заморозив очередь: у оригинала
    /// `sub_5C71E0` не возвращается, пока игрок не ответил, ровно как `sub_45D720` у реплики.
    /// `false` — спрашивать нечем или незачем (нет уровня, нет экрана, кандидат не прошёл гейты),
    /// и тогда вызывающий идёт прямо к вступлению, как идёт `force_add_hero`.
    ///
    /// ⚠️ Байт `+108` («спрашивать ли вообще») портом не воспроизводится — что это за поле, не
    /// установлено. Порт спрашивает всегда, когда глагол без `force_`.
    /// ⚠️ Умолчание — «спросить не на чем», и оно намеренно: мир без экрана (любой тест-двойник,
    /// `NoWorld`, кампания вне уровня) обязан вести себя как `force_add_hero`, то есть вступать
    /// молча. Единственный мир, который умеет спрашивать, — сам уровень.
    fn recruit_ask(&mut self, sys_id: &str) -> bool {
        let _ = sys_id;
        false
    }

    /// ⭐ **V1b.** Ответ игрока на открытое окно вербовки: `None` — ещё думает, окно висит и очередь
    /// стоит; `Some(true)` — «Да»; `Some(false)` — «Нет», и тогда вступления не происходит вовсе.
    ///
    /// Зовётся раз в кадр, пока акт ждёт. Кадр, в котором пришёл ответ, — это возврат из
    /// `sub_5C71E0`, и окно к этому моменту уже убрано.
    fn recruit_answer(&mut self) -> Option<bool> {
        Some(true)
    }

    // --- N5: выдача «принеси предмет» ----------------------------------------
    //
    // Мировая половина тракта `bring(item, who)` (`sub_629260`/`sub_629330`): скан хранилищ,
    // вопрос и изъятие. Четыре метода, а не один, по той же причине, по какой `say` — три:
    // вопрос у оригинала МОДАЛЬНЫЙ (`sub_550A90` крутит свой цикл), порт отвечает по кадрам.
    // Форма — `recruit_ask`/`recruit_answer` буквально.

    /// ⭐ **N5/KDR-77.** ≙ скан семи разрядов хранения (`sub_628D50` → `sub_628E90`, фильтр
    /// стороны `[акт+4] = 4`): несёт ли сторона игрока ПРЕДМЕТ НАБОРА. Имя в `bring(item, who)`
    /// — имя набора `Scripts/Logic/item_sets.txt` (все 28 живых `task : bring(...)` — такие
    /// строки); разрешение имени и семантика проверок — [`crate::logic::bring`]. Сравнение имён
    /// у оригинала точное (`char_traits::compare`), без регистров.
    ///
    /// `false` — имени в файле нет (`sub_537C60` промах: вопроса не бывает вовсе) или отряд не
    /// несёт/недоплачивает.
    fn squad_carries(&self, item: &str) -> bool {
        let _ = item;
        false
    }

    /// ⭐ **N5/KDR-77.** ≙ `ThingsTaker` (`sub_628DF0` → `sub_628FA0`): исполнить набор
    /// БЕЗУСЛОВНО по порядку строки — вещевой токен изымает ОДИН экземпляр из хранилищ стороны
    /// игрока (первое совпадение, слот освобождается, предмет уничтожается), `money(N)` вычитает
    /// сумму из кошелька отряда (изъятие частичное). `false` — изымать нечего: оригинал
    /// завершает задачу и тогда, поэтому `false` здесь ничего не гейтит, только лог.
    fn take_from_squad(&mut self, item: &str) -> bool {
        let _ = item;
        false
    }

    /// ⭐ **N5.** ≙ `sub_550A90(sub_5230E0("qqs_want_give_item"))` внутри `sub_629330`: модальный
    /// вопрос «Вы желаете отдать предметы?» (`[ДАН] str_res.txt:195`).
    ///
    /// `true` — вопрос действительно поднят, и выдача ждёт [`Self::bring_answer`]; `false` —
    /// спросить не начем (нет `QuestionBox.txt`), и выдача снимается как при ответе «нет»:
    /// предмет не может исчезнуть без ответа игрока.
    fn bring_ask(&mut self, item: &str, who: &str) -> bool {
        let _ = (item, who);
        false
    }

    /// ⭐ **N5.** Ответ игрока на поднятый вопрос: `None` — ещё думает; `Some(true)` — «да»,
    /// изъять и завершить; `Some(false)` — «нет», выдача снимается. Зовётся раз в кадр, пока
    /// выдача стоит на стадии вопроса.
    fn bring_answer(&mut self) -> Option<bool> {
        Some(false)
    }

    // --- KDR-91: репортёр наград и лента -------------------------------------
    //
    // Два метода вместо одного по той же причине, по которой `camfocus` — три: у оригинала
    // составление строки и показ — два разных чтения глобалов, и составление (`sub_624080`
    // спрашивает `sub_5230E0` по четырём ключам) отделено от показа (`sub_56E350`). Порт
    // составляет строку в акте-репортёре ([`super::report::compose_quest_reward_line`], тот же
    // порядок и те же запятые), а мир даёт только ключи и ленту.

    /// ⭐ **KDR-91.** ≙ `sub_5230E0`: текст строки по имени ключа `str_res.txt`; ключа в
    /// таблице нет — ПУСТАЯ строка (общее поведение промаха, KDR-81 §1).
    fn str_res(&self, _key: &str) -> String {
        String::new()
    }

    /// ⭐ **KDR-91.** ≙ `sub_56E350(строка, 0)`: одна строка в ленту справа (MessageWindow).
    /// Зовётся репортёром наград в кадр завершения хук-акта квеста — синхронно с тиком, как у
    /// оригинала dispose записи (`0x624440` → `0x624080` → `0x56E350`), поэтому это метод мира,
    /// а не опрос вроде `gf_journal_updated`.
    fn post_feed_line(&mut self, _line: &str) {}
}

/// The world that is not there: the campaign ticks outside a level too, and in every unit test.
///
/// Every method does nothing; `spawn_by_sys_id`/`disappear` answer `0`, `door` answers `0.0` — the
/// same answer the original gives for a door it cannot find, so an act handed this world finishes
/// exactly as it does today. The two lookups behind `camfocus` answer `None`, which is the
/// original's "not found" and therefore the branch that ends the act on its first `update`.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoWorld;

impl ScriptWorld for NoWorld {
    fn spawn_by_sys_id(&mut self, _sys_id: &str) -> usize {
        0
    }

    fn disappear(&mut self, _sys_id: &str) -> usize {
        0
    }

    fn destruct(&mut self, _name: &str) {}

    fn door(&mut self, _name: &str, _open: bool) -> f32 {
        0.0
    }

    fn squad_size(&self) -> usize {
        0
    }

    fn grant_experience(&mut self, _per_member: &[i32]) {}

    fn give(&mut self, _item: &str, _to: Option<&str>) {}

    fn give_money(&mut self, _amount: i32) {}

    fn set_alignment(&mut self, _a: &str, _b: &str, _relation: Relation) {}

    fn roster_set(&mut self, _sys_id: &str, _allowed: bool) {}

    fn squad_add(&mut self, _sys_id: &str) -> bool {
        false
    }

    fn squad_remove(&mut self, _sys_id: &str) -> bool {
        false
    }

    fn refresh_exit_mask(&mut self) {}

    fn request_level(&mut self, _destination: &str) {}

    fn play_movie(&mut self, _name: &str) {}

    fn end_game(&mut self, _win: bool) {}

    /// Nobody is anywhere: `camfocus` falls through to its next resolution step and `camfollow`
    /// never aims at all — the same answer the original gives off a level.
    fn entity_position(&self, _sys_id: &str) -> Option<[f32; 3]> {
        None
    }

    fn object_position(&self, _name: &str) -> Option<[f32; 3]> {
        None
    }

    /// There is no camera outside a level, and `MoveTo` on nothing is nothing.
    fn camera_move_to(&mut self, _point: [f32; 3], _seconds: f32) {}
    /// Nobody to find, so nothing walks — the same answer the original gives for a `sys_id` no
    /// entity carries, and the act is done on its first `update`.
    fn script_move(
        &mut self,
        _sys_id: &str,
        _target: MoveTarget<'_>,
        _gait: MoveGait,
    ) -> Option<ScriptMove> {
        None
    }

    fn script_move_running(&self, _body: usize) -> bool {
        false
    }

    fn script_move_finish(&mut self, _handle: ScriptMove) {}
    /// Open, because a world that is not there has no `LoadingScreen` in it — the same answer the
    /// original gives when the lookup misses.
    fn scene_gate_open(&self) -> bool {
        true
    }

    fn enter_scene_mode(&mut self) {}

    fn leave_scene_mode(&mut self) {}

    /// Никого нет — значит, и говорить некому: `sub_5C6A50` не находит сущность, окно не
    /// открывается, акт кончается на своём первом `update`. Ровно то же делает оригинал вне уровня.
    fn say_show(&mut self, _who: &str, _phrase_key: &str) -> bool {
        false
    }

    fn say_window_open(&self) -> bool {
        false
    }

    fn say_finish(&mut self) {}

    /// Экрана нет — спрашивать не на чем, поэтому вступление идёт без вопроса. Это же сохраняет
    /// поведение всех тестов, писавших `add_hero` до появления окна.
    fn recruit_ask(&mut self, _sys_id: &str) -> bool {
        false
    }

    fn recruit_answer(&mut self) -> Option<bool> {
        Some(true)
    }

    // --- N5: у мира, которого нет, предмета тоже нет --------------------------

    /// Никто ничего не несёт — вопрос и не должен подняться: выдача снимается как при «нет».
    fn squad_carries(&self, _item: &str) -> bool {
        false
    }

    fn take_from_squad(&mut self, _item: &str) -> bool {
        false
    }

    /// Спрашивать не на чем — выдача снимается, предмет без ответа игрока не исчезает.
    fn bring_ask(&mut self, _item: &str, _who: &str) -> bool {
        false
    }

    fn bring_answer(&mut self) -> Option<bool> {
        Some(false)
    }
}
