//! M6.3: where a shot's ray STARTS, what mask it carries, and what stands in its way -- the
//! line-of-fire half of the original's `ShotTracer`.
//!
//! # The same tracer as the cursor, with a different mask
//!
//! The original has ONE ray-tracing class and six places that build it (`sub_4993C0`); the tactical
//! cursor and the line of fire are two of them, and they differ ONLY in the mask they pass. The
//! cursor's `103` was already recovered (recon note `0x55D980`, and this crate's own
//! [`super::pick`] is built on it); the shot's is `128`, read directly off its construction site
//! `sub_4993C0(tracer, node, origin, dir, 0, 128)` in `sub_5BDE90` (recon note `0x5BDE90`).
//!
//! Bit for bit the two are near-opposites, which is why [`TracerMask`] exists at all rather than a
//! bare `u32` constant -- the decoding is the interesting part:
//!
//! | bit | meaning (`sub_4993C0` unpacks it into `+96..+101`) | cursor `103` | shot `128` |
//! |---|---|---|---|
//! | `0x01` | count the roof | yes | **no** |
//! | `0x02` | only bodies that are DRAWN in the world | yes | **no** |
//! | `0x04` | do NOT trace sprites | yes | **no** |
//! | `0x20` | skip the body the camera looks out of | yes | **no** |
//!
//! Every one of the shot mask's unpacked booleans is CLEAR: a bullet notices bodies the cursor
//! deliberately ignores, and ignores the roof the cursor deliberately counts.
//!
//! ⭐ **`R6`: две строки этой таблицы были названы НЕВЕРНО, и обе теперь исправлены.**
//! Разбор — `docs/audit/2026-08-25-registry-09-aim-trace.md` §В2.
//!
//! * бит `0x02` ([`TracerMask::only_visible_bodies`]) читался как «только тела с ненулевой
//!   стороной». Это домысел прошлой разведки: сторона живёт в младшем байте слова признаков самой
//!   записи, а байт, который читает трассировщик, лежит на её НАГЛЯДНОМ двойнике и означает
//!   «показана ли фигура в мире». Разные объекты, разные поля;
//! * бит `0x20` ([`TracerMask::skips_camera_body`]) стоял с оговоркой «что проверяет предикат, не
//!   восстановлено». Восстановлено: это «тело, из глаз которого сейчас смотрит камера»
//!   ([`crate::level::scene::GameScene::update_cursor_pick`] — там адреса и инструкции, там же
//!   предикат и применяется).
//!
//! The traversal (`sub_5208F0`) then reads the RAW mask a second time out of `+104` and builds a
//! separate flag word for the level-geometry query's virtual call -- `0x10 -> 1`, `0x40 -> 8`,
//! `0x80 -> 2`. That is a third, independent channel: the shot's `0x80` and the cursor's `0x40` are
//! not among the `+96..+101` booleans at all. [`TracerMask::level_query_flags`] reproduces it,
//! because a future session wiring the real geometry query needs the distinction and it is cheap to
//! carry now, while the evidence is fresh.
//!
//! # Where the ray starts
//!
//! `Person` vtable slot 5 (`sub_444CB0`) resolves the bone named `Bip01 R Hand` and pushes a local
//! point through TWO matrices in order: that bone's own local matrix, then the body's world matrix
//! (`sub_4B6890` is a 4x4 point transform with a `w` divide). [`muzzle_world`] is exactly that
//! chain.
//!
//! That the local point is `weapons.txt`'s own `barrel` column is an INFERENCE, not a traced
//! dataflow -- `sub_444CB0` has zero direct callers (vtable dispatch only), so recon could not walk
//! a value into it. It does line up with the one measurement this project already had from the data
//! side: all 49 shipped weapon skins share the single bone `Bip01 R Hand`, which is precisely the
//! bone this code names.
//!
//! # Where the ray AIMS -- deliberately not decided here
//!
//! [`line_of_fire`] takes the aim point as a PARAMETER. The original derives it from `people.txt`'s
//! `shot_bone`, which is a comma-separated LIST of bones (`Bip01 Spine2,Bip01 Head` on 164 of 166
//! shipped rows) tokenized into the type record at `+220` with its count at `+412`, then resolved to
//! skeleton bone indices once per body at spawn by the `HumanEntity` constructor `sub_511990`. What
//! recon could NOT find is the consumer: nothing was located that turns those resolved indices into
//! a world-space aim point at the moment of the shot (recon note `0x5BDE90`, status `partial`).
//!
//! Inventing one here would repeat a mistake this port already made once and recorded as a
//! divergence -- [`super::vision::sample_points`]'s two-point stand-in is a port invention, not a
//! recovered set. So this module takes the point from its caller and says so, and the day the
//! consumer is found, only the caller changes.

use glam::{Mat4, Vec3};

use super::accuracy::FireMode;
use super::items::WeaponInfo;
use super::pick::{ray_vs_vertical_cylinder, BodyCandidate, BODY_PICK_HEIGHT, BODY_PICK_RADIUS};
use super::world_trace::WorldTrace;

/// What a SNAPSHOT costs, as a divisor of the weapon's `mp_to_shot` -- see [`mp_cost`].
///
/// This is a COMPILED-IN constant, not a data one. `sub_531020` (the `Scripts/pol/unit_inv.txt`
/// loader) has a branch for the key `snapshot_mps_factor`, but the shipped file does not contain it
/// (`grep -ac mps_factor` over the 39-row file returns `0`), so the executable's own initialiser is
/// what the game actually runs on. Read straight out of `.data` at VA `0x703F20`: bytes
/// `00 00 20 40` = `2.5f`.
pub const SNAPSHOT_MP_FACTOR: f32 = 2.5;

/// What an AUTOSHOT costs, as a divisor of `mp_to_shot`. Same provenance as
/// [`SNAPSHOT_MP_FACTOR`]: `.data` at VA `0x703F24`, bytes `00 00 C0 3F` = `1.5f`, and the key
/// `autoshot_mps_factor` is likewise absent from the shipped file.
///
/// Note it is SMALLER than the snapshot's divisor, so a burst costs MORE than a snap shot -- which
/// lines up with the accuracy side, where a burst is also the least accurate of the three
/// ([`super::accuracy`]).
pub const AUTOSHOT_MP_FACTOR: f32 = 1.5;

/// The mask `sub_5BDE90` builds the line-of-fire tracer with -- see the module doc's table.
pub const LINE_OF_FIRE_MASK: u32 = 128;

/// The mask `sub_55D980` builds the CURSOR tracer with, kept here next to its sibling so the two
/// can be compared (and tested) in one place. [`super::pick`] is this port's implementation of that
/// one.
pub const CURSOR_MASK: u32 = 103;

/// One `ShotTracer` construction mask, decoded. `sub_4993C0` unpacks the low bits into the tracer's
/// own `+96..+101` booleans and ALSO keeps the raw value at `+104`, which the traversal reads again
/// for a different purpose ([`Self::level_query_flags`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TracerMask(pub u32);

impl TracerMask {
    /// `+96` (`mask & 1`): whether roof geometry is a candidate at all.
    #[must_use]
    pub const fn counts_roof(self) -> bool {
        self.0 & 0x01 != 0
    }

    /// `+97` (`mask & 2`): оставить в кандидатах только тела, ФИГУРА которых показана в мире.
    ///
    /// ⛔ **Прежнее имя `only_teamed_bodies` и его док («тела с ненулевой стороной») были
    /// выдумкой** — разбор в шапке модуля.
    ///
    /// ⛔ **Подключить этот предикат нечем, и это долг, а не пропуск.**
    ///
    /// ⚠️ **Похожее поле у порта ЕСТЬ, и подключать надо НЕ его.** Это `Body::drawn` (переводчик —
    /// [`crate::level::scene::GameScene::drawn_body`]), и его `None` означает «фигуры в списке
    /// рисуемых нет»: торговец без модели, несобравшийся скин. У оригинала байт значит другое —
    /// «фигуру СПРЯТАЛИ»: пишет его ровно «показать/скрыть», а конструктор по умолчанию ставит
    /// «показана» (адреса — `docs/audit/2026-08-25-registry-09-aim-trace.md` §О3; здесь они
    /// нарочно не повторены, у этой функции вызывающих нет, и цитата завела бы в реестре
    /// соответствий запись без вызывающего). То есть у порта это артефакт сборки, у оригинала —
    /// намеренное действие; совпадают они не всегда, а расходятся молча.
    ///
    /// ⛔ **Замер владельца 2026-08-20 уже закрыл этот путь один раз.** Торговец исключался из
    /// луча наведения ровно по признаку «не рисуется» — и курсор над Сам-Ли не менялся, будто
    /// игра его не видит; исключение сняли (разбор — в теле
    /// [`crate::level::scene::GameScene::update_cursor_pick`]). Подключив бит `0x02` к `drawn`,
    /// это вернут.
    ///
    /// ⇒ функция отвечает про БИТ маски и только про него; ни один вызывающий порта на неё
    /// сегодня не смотрит. Долг и то, чего для него не хватает, — `docs/backlog.md`, «Долги,
    /// оставленные задачей `R6`».
    #[must_use]
    pub const fn only_visible_bodies(self) -> bool {
        self.0 & 0x02 != 0
    }

    /// `+98` (`mask & 4`): note the INVERTED sense, which is the original's own -- the bit being
    /// SET means sprites are NOT traced.
    #[must_use]
    pub const fn skips_sprites(self) -> bool {
        self.0 & 0x04 != 0
    }

    /// `+101` (`mask & 0x20`): выбросить из кандидатов ТЕЛО, ИЗ ГЛАЗ КОТОРОГО СМОТРИТ КАМЕРА.
    ///
    /// ⛔ Прежний док говорил «что проверяет предикат, не восстановлено». Восстановлено; адреса,
    /// инструкции и само применение — у единственного вызывающего,
    /// [`crate::level::scene::GameScene::update_cursor_pick`]. Здесь адрес нарочно не повторён:
    /// цитата у акцессора заводит в реестре соответствий запись без вызывающих
    /// (`HANDOFF.md`, инвариант 4).
    ///
    /// ⚠️ Взведён у курсора (`103`) и СНЯТ у пули (`128`) — то есть пуля бьёт и по тому телу, из
    /// глаз которого смотрят. Это не единообразие ради единообразия, а две разные маски.
    #[must_use]
    pub const fn skips_camera_body(self) -> bool {
        self.0 & 0x20 != 0
    }

    /// The SEPARATE flag word `sub_5208F0` derives from the raw mask for the level-geometry query:
    /// `0x10 -> 1`, `0x40 -> 8`, `0x80 -> 2`. Independent of the booleans above -- see the module
    /// doc.
    ///
    /// One conditional term of the original's own word is NOT reproduced: when `mask & 1` is set it
    /// may additionally OR in `4`, depending on a runtime query (`sub_403F60`) recon did not
    /// resolve. Neither shipped mask this module names reaches that term with a known answer, and
    /// guessing it would put a bit into a flag word on evidence this port does not have.
    #[must_use]
    pub const fn level_query_flags(self) -> u32 {
        let mut flags = 0;
        if self.0 & 0x10 != 0 {
            flags |= 1;
        }
        if self.0 & 0x40 != 0 {
            flags |= 8;
        }
        if self.0 & 0x80 != 0 {
            flags |= 2;
        }
        flags
    }
}

/// The muzzle in world space: `barrel_local` pushed through the weapon bone's LOCAL matrix and then
/// the body's WORLD matrix, in that order -- `sub_444CB0`'s own two `sub_4B6890` calls (module doc).
///
/// Taking both matrices as parameters keeps this module free of any dependency on the skinning/
/// render layer that owns them: `logic` never imports from `level`, and a bone matrix is exactly the
/// kind of value that lives up there.
#[must_use]
pub fn muzzle_world(body_world: Mat4, weapon_bone_local: Mat4, barrel_local: Vec3) -> Vec3 {
    body_world.transform_point3(weapon_bone_local.transform_point3(barrel_local))
}

/// What one shot costs in movement points.
///
/// # `mp_to_shot` is the AIMED price, not a per-mode one
///
/// The column looked wrong at first sight and it is worth recording why it is not. Measured over
/// the shipped tables: `mp_to_shot` runs `10..112`, while a body's whole turn is
/// `1.5*strength - 1.1*weight` and `people.txt`'s median strength is `18` -- about 27 points. On
/// those numbers 44 of the 49 shipped weapons would cost more than an average body's ENTIRE turn,
/// which reads like a units mismatch (a percentage of the pool, say).
///
/// It is not. `mp_to_shot` is the price of the most expensive mode, aimed fire, taken as-is; the
/// two cheaper modes are that same number DIVIDED, by [`SNAPSHOT_MP_FACTOR`] and
/// [`AUTOSHOT_MP_FACTOR`]. A 90-point rifle is 90 aimed, 36 snapped, 60 on burst -- and a snap shot
/// at 36 is on the order of one ordinary turn, which is what a tactical game would want.
///
/// # The price answers for ANY weapon in ANY mode
///
/// ⭐ **У функции цены НЕТ отказа «режим недоступен».** `sub_537EF0` (`0x537EF0`-`0x537F34`,
/// прочитан целиком) делит `mp_to_shot` на `autoshot_mps_factor` для режима `2` БЕЗ всякой
/// проверки `qty_in_auto_shot` — цена очереди честно называется и однозарядному стволу
/// (пуль за спуск при этом всё равно `min(qty_in_auto_shot, loaded)` = 1, [`rounds_per_pull`]).
/// Прежний `None` для `qty_in_auto_shot <= 1` был портовым домыслом с подсказки: у тултипа
/// `sub_53AFE0` для такого ствола в третьей цене стоит литерал `"-"`, и порт прочёл это
/// как «режима нет». Это было неверно — доступность очереди живет ОТДЕЛЬНО, на КНОПКЕ
/// ([`burst_available`], `sub_573180` → `sub_53BBB0`), и живой баг «взял винтовку — shot
/// rejected: ModeUnavailable» сидел именно в этом `None`.
///
/// The field itself is `WeaponInfo+0x90`, a plain `int`: `sub_5401D0` reads it with the integer
/// `operator>>` thunk at `0x68195C` into `[ebx+0x90]`, with no scaling anywhere in the parser.
/// (Hex-Rays drops the destination operand for this column, as it does for six of its neighbours --
/// the sixth time this binary's pseudocode has lost information this port needed.)
///
/// Truncation is toward zero (`cvttss2si`), matching [`super::accuracy::percent_as_int`].
#[must_use]
pub fn mp_cost(weapon: &WeaponInfo, mode: FireMode) -> i32 {
    let aimed = weapon.mp_to_shot;
    match mode {
        FireMode::Aimed => aimed,
        FireMode::Snapshot => (aimed as f32 / SNAPSHOT_MP_FACTOR).trunc() as i32,
        FireMode::Autoshot => (aimed as f32 / AUTOSHOT_MP_FACTOR).trunc() as i32,
    }
}

/// КНОПОЧНЫЙ гейт очереди, `sub_573180` → `sub_53BBB0`: может ли ствол быть ПОСТАВЛЕН в
/// режим очереди — `qty_in_auto_shot > 1`. Это НЕ вопрос цены ([`mp_cost`] отвечает для
/// любого ствола) и НЕ вопрос стрельбы (`rounds_per_pull` у однозарядного в очереди
/// отправляет одну пулю): по разведке, единственное место, где `qty_in_auto_shot > 1`
/// спрашивается, — кнопка Autoshot нижней панели; этим же числом тултип `sub_53AFE0`
/// заменяет цену очереди литералом `"-"`.
#[must_use]
pub const fn burst_available(weapon: &WeaponInfo) -> bool {
    weapon.qty_in_auto_shot > 1
}

/// How many rounds ONE trigger pull takes out of the loaded magazine -- `sub_537FF0`, and the
/// per-shot debit `sub_5BA800` drives with it.
///
/// # The chain, all of it disassembled
///
/// A shooting activity is set up by `ShootManagerDetails::Initializer` (`sub_5BA9C0`), which writes
/// the shot COUNT into its own `+60`; `sub_5B9E60` then copies that field into the shoot manager's
/// `+0x44`. The count itself comes from `sub_537FF0(weaponState, mode)`:
///
/// ```text
/// if (mode == 2) result = weaponInfo[+0x88]; else result = weaponInfo[+0x7C];
/// if (result > magazine[+0x18]) result = magazine[+0x18];   // clamped by what is LOADED
/// ```
///
/// The two weapon columns are pinned by the tooltip `sub_53AFE0`, read instruction by instruction
/// (Hex-Rays drops both destinations, as it does for six of their neighbours):
/// `0x53B802 mov edi,[esi+0x7c]` is the number printed for the aimed AND the snap line, and
/// `0x53B83B mov eax,[esi+0x88]` / `0x53B841 cmp eax,1` is the burst number the tooltip replaces
/// with a literal `"-"` when it is `<= 1`. So `+0x7C` is `qty_in_aim_shot` and `+0x88` is
/// `qty_in_auto_shot`, and mode `2` is the burst.
///
/// Then `sub_5BA800` -- one shot event -- opens with `cmp dword ptr [edi+0x44], 0` / `jne`, i.e. it
/// REFUSES to fire when the counter is at zero, and `0x5BA857 dec dword ptr [edi+0x44]` spends one.
/// Once the bullet is away it builds a `ShootManagerDetails::AmmoDec` visitor on the stack --
/// `0x5BA8C6 mov [ebp-0x6c], 0x697e28` (the vtable) and `0x5BA8D0 mov [ebp-0x68], 1` (the amount) --
/// and hands it to the entity's `accept` slot. `AmmoDec`'s own body (`sub_5BA990`) is
/// `set(count(item) - this->amount)`, so **exactly one round per shot event, on a hit and on a miss
/// alike**: the debit sits after the shot is emitted and before anything about the target is known.
///
/// ⇒ one trigger pull spends `min(qty_for_mode, loaded)` rounds, and the answer never depends on
/// whether the shot connected.
///
/// # `None` means "this port tracks no magazine", not "empty"
///
/// [`super::carried::Carried::Weapon`]'s `rounds` is `None` for a weapon whose spawn spelling never
/// gave it a count ([`super::things::ThingSpec::Weapon`]'s optional third argument). That is the
/// same distinction [`crate::level::scene::PopulationPlacement::health`] draws, and it is why an
/// untracked weapon takes the mode's full count here rather than being refused.
#[must_use]
pub fn rounds_per_pull(weapon: &WeaponInfo, mode: FireMode, loaded: Option<i32>) -> i32 {
    let by_mode = match mode {
        FireMode::Autoshot => weapon.qty_in_auto_shot,
        FireMode::Aimed | FireMode::Snapshot => weapon.qty_in_aim_shot,
    };
    match loaded {
        Some(rounds) => by_mode.min(rounds).max(0),
        None => by_mode,
    }
}

/// `sub_5BA800`'s opening `cmp dword ptr [edi+0x44], 0` -- a magazine with nothing in it fires
/// nothing, whatever the mode's shot count says.
///
/// `None` ([`rounds_per_pull`]'s own doc) is not an empty magazine and does not refuse.
///
/// # An empty magazine is a plain refusal -- there is no automatic reload
///
/// **Доказано декомпилятором**, and it is worth stating because the opposite is what a modern
/// shooter would do. `sub_528330` ("may this body shoot") opens with `if (sub_538050(weapon) != 0)`
/// -- the loaded count -- and its `else` writes error code `1` and returns false. `sub_52F380`, the
/// refusal formatter, maps `1` to the string key `aiu_no_ammo`, which `Scripts/Logic/str_res.txt`
/// spells «Магазин пуст». Neither `sub_528330` nor its caller `sub_5B6E20` reaches
/// `sub_568A90`/`sub_566AD0` at all: **the fire path and the reload path
/// ([`super::carried::reload`]) are not connected in the original**, and a body that runs dry must
/// be told to reload as a separate action. This port does the same, so nothing here calls into
/// `carried`'s reload either.
#[must_use]
pub const fn has_rounds(loaded: Option<i32>) -> bool {
    match loaded {
        Some(rounds) => rounds > 0,
        None => true,
    }
}

/// What, if anything, stands between the muzzle and the aim point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LineOfFire {
    /// Nothing blocks the segment -- `distance` is its full length.
    Clear { distance: f32 },
    /// Another body's pick cylinder is crossed first. `id` is the caller's own
    /// [`BodyCandidate::id`].
    BlockedByBody { id: u32, point: Vec3, distance: f32 },
    /// Static level geometry is crossed first.
    BlockedByGeometry { point: Vec3, distance: f32 },
}

impl LineOfFire {
    /// Whether the shot reaches its aim point.
    #[must_use]
    pub const fn is_clear(&self) -> bool {
        matches!(self, LineOfFire::Clear { .. })
    }
}

/// Traces the segment `muzzle -> aim` and reports the FIRST thing it crosses.
///
/// `bodies` must exclude both the shooter and the intended target: the original's shot mask does
/// not filter bodies by team or by anything else (module doc), so this function cannot tell which
/// of its candidates the caller considers "the target" -- the shooter's own cylinder would
/// otherwise block every shot it fires, and the target's would report itself as its own obstacle.
///
/// `world_trace` is optional and an EMPTY trace is treated as absent, matching
/// [`super::vision::body_visible`]'s own handling: a level whose `general/basis` never loaded is a
/// real case, and answering "clear" from the body candidates alone is better than panicking. Unlike
/// vision, there is no coarse grid fallback here -- a bullet's path is not a hex-to-hex question.
///
/// A degenerate segment (aim == muzzle) is [`LineOfFire::Clear`] with distance `0`; there is nothing
/// between a point and itself.
#[must_use]
pub fn line_of_fire(
    muzzle: Vec3,
    aim: Vec3,
    world_trace: Option<&WorldTrace>,
    bodies: &[BodyCandidate],
) -> LineOfFire {
    let offset = aim - muzzle;
    let distance = offset.length();
    if distance <= f32::EPSILON {
        return LineOfFire::Clear { distance: 0.0 };
    }
    let direction = offset / distance;

    let body_hit = bodies
        .iter()
        .filter_map(|body| {
            ray_vs_vertical_cylinder(
                muzzle,
                direction,
                Vec3::from_array(body.base),
                BODY_PICK_RADIUS,
                BODY_PICK_HEIGHT,
            )
            .filter(|t| *t < distance)
            .map(|t| (body.id, t))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b));

    let geometry_hit = world_trace
        .filter(|trace| !trace.is_empty())
        .and_then(|trace| trace.cast(muzzle.to_array(), direction.to_array(), distance))
        .map(|hit| hit.distance)
        .filter(|t| *t < distance);

    match (body_hit, geometry_hit) {
        (Some((id, body_t)), Some(geometry_t)) if body_t <= geometry_t => {
            LineOfFire::BlockedByBody {
                id,
                point: muzzle + direction * body_t,
                distance: body_t,
            }
        }
        (_, Some(geometry_t)) => LineOfFire::BlockedByGeometry {
            point: muzzle + direction * geometry_t,
            distance: geometry_t,
        },
        (Some((id, body_t)), None) => LineOfFire::BlockedByBody {
            id,
            point: muzzle + direction * body_t,
            distance: body_t,
        },
        (None, None) => LineOfFire::Clear { distance },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two shipped masks, decoded field by field. This is the whole point of having recovered
    /// `128`: it is not "the cursor's mask with a tweak", it is its opposite on every unpacked bit.
    #[test]
    fn the_shot_mask_is_the_cursors_opposite_on_every_unpacked_bit() {
        let cursor = TracerMask(CURSOR_MASK);
        let shot = TracerMask(LINE_OF_FIRE_MASK);

        assert!(cursor.counts_roof());
        assert!(cursor.only_visible_bodies());
        assert!(cursor.skips_sprites());
        assert!(cursor.skips_camera_body());

        assert!(!shot.counts_roof());
        assert!(!shot.only_visible_bodies());
        assert!(!shot.skips_sprites());
        assert!(!shot.skips_camera_body());
    }

    /// The third channel: `0x40` (cursor) and `0x80` (shot) are not among the unpacked booleans and
    /// produce different level-query flags.
    #[test]
    fn the_level_query_flags_are_a_separate_channel() {
        assert_eq!(TracerMask(CURSOR_MASK).level_query_flags(), 8);
        assert_eq!(TracerMask(LINE_OF_FIRE_MASK).level_query_flags(), 2);
        // `0x10` is the only other term this port reproduces, and neither shipped mask sets it.
        assert_eq!(TracerMask(0x10).level_query_flags(), 1);
        assert_eq!(TracerMask(0).level_query_flags(), 0);
    }

    fn body(id: u32, base: [f32; 3]) -> BodyCandidate {
        BodyCandidate { id, base }
    }

    /// A weapon carrying only the two columns [`mp_cost`] reads; everything else is filler.
    fn weapon(mp_to_shot: i32, qty_in_auto_shot: i32) -> WeaponInfo {
        WeaponInfo {
            common: crate::logic::items::ItemCommon {
                sys_name: "test".to_owned(),
                name: "Test".to_owned(),
                basic_cost: 0,
                item_model: String::new(),
                item_shader: String::new(),
                item_width: 0,
                item_height: 0,
                description: String::new(),
            },
            weight: 0.0,
            min_rank: 0,
            hold_type: "rifle".to_owned(),
            strength: 0,
            wisdom: 0,
            caliber: 0.0,
            qty_in_aim_shot: 1,
            qty_in_auto_shot,
            mp_to_shot,
            mp_to_reload: 0,
            basic_damage: 0,
            additional_damage: 0,
            basic_damage_type: crate::logic::items::DamageType::None,
            additional_damage_type: crate::logic::items::DamageType::None,
            range: 0,
            basic_quality: 0,
            basic_accuracy_percent: 0,
            shot_sound: String::new(),
            autoshot_sound: String::new(),
            ammo_load_sound: String::new(),
            hold_model: String::new(),
            flash_effect_name: String::new(),
            barrel: None,
            shell: None,
            max_scatter: 0,
        }
    }

    /// `sub_537FF0`'s branch: the burst reads `qty_in_auto_shot`, and BOTH other modes read
    /// `qty_in_aim_shot` -- the tooltip prints the aim column twice for exactly that reason
    /// (`0x53B802`/`0x53B81D`, one `mov edi,[esi+0x7c]` pushed on both lines).
    ///
    /// The two numbers are deliberately different and neither is `1`, so an implementation that
    /// returned a constant, or that read the auto column for a snap shot, fails here.
    #[test]
    fn the_burst_reads_its_own_column_and_the_other_two_modes_share_the_aim_one() {
        let mut rifle = weapon(90, 7);
        rifle.qty_in_aim_shot = 3;
        assert_eq!(rounds_per_pull(&rifle, FireMode::Aimed, None), 3);
        assert_eq!(rounds_per_pull(&rifle, FireMode::Snapshot, None), 3);
        assert_eq!(rounds_per_pull(&rifle, FireMode::Autoshot, None), 7);
        // The hypothesis this test exists to reject: "a snap shot is one bullet".
        assert_ne!(rounds_per_pull(&rifle, FireMode::Snapshot, None), 1);
    }

    /// The clamp `if (result > magazine[+0x18]) result = magazine[+0x18]`, on both sides of its
    /// boundary: a magazine one round short of the burst gives the burst one round fewer, a
    /// magazine holding exactly the burst gives it whole, and one round more changes nothing.
    #[test]
    fn a_short_magazine_clamps_the_burst_to_what_is_actually_loaded() {
        let rifle = weapon(90, 7);
        assert_eq!(rounds_per_pull(&rifle, FireMode::Autoshot, Some(6)), 6);
        assert_eq!(rounds_per_pull(&rifle, FireMode::Autoshot, Some(7)), 7);
        assert_eq!(rounds_per_pull(&rifle, FireMode::Autoshot, Some(8)), 7);
        assert_eq!(rounds_per_pull(&rifle, FireMode::Autoshot, Some(0)), 0);
    }

    /// An untracked magazine is NOT an empty one: it takes the mode's full count and it fires.
    #[test]
    fn an_untracked_magazine_is_not_an_empty_one() {
        let rifle = weapon(90, 7);
        assert_eq!(rounds_per_pull(&rifle, FireMode::Autoshot, None), 7);
        assert!(has_rounds(None));
        assert!(!has_rounds(Some(0)));
        assert!(has_rounds(Some(1)));
        // A negative count cannot arise from `spend_rounds`, but must not resurrect a spent weapon.
        assert!(!has_rounds(Some(-1)));
        assert_eq!(rounds_per_pull(&rifle, FireMode::Autoshot, Some(-1)), 0);
    }

    /// The three prices of one shipped-looking rifle: aimed is the column verbatim, the other two
    /// are it divided.
    #[test]
    fn aimed_fire_costs_the_column_and_the_other_modes_divide_it() {
        let rifle = weapon(90, 3);
        assert_eq!(mp_cost(&rifle, FireMode::Aimed), 90);
        assert_eq!(mp_cost(&rifle, FireMode::Snapshot), 36);
        assert_eq!(mp_cost(&rifle, FireMode::Autoshot), 60);
    }

    /// A burst costs MORE than a snap shot -- the divisors are not ordered the way the mode names
    /// suggest, and getting them the wrong way round would make the least accurate mode also the
    /// cheapest.
    #[test]
    fn a_burst_costs_more_than_a_snap_shot() {
        let rifle = weapon(90, 3);
        let snap = mp_cost(&rifle, FireMode::Snapshot);
        let burst = mp_cost(&rifle, FireMode::Autoshot);
        assert!(
            burst > snap,
            "burst {burst} must cost more than snap {snap}"
        );
        assert!(mp_cost(&rifle, FireMode::Aimed) > burst);
    }

    /// ⭐ Цена отвечает ЛЮБОМУ стволу и в очереди тоже — `sub_537EF0` не знает проверки
    /// `qty_in_auto_shot`. Прежний `None` здесь закреплял живой баг «ModeUnavailable».
    #[test]
    fn mp_cost_prices_autoshot_even_without_a_burst() {
        let pistol = weapon(20, 1);
        assert_eq!(
            mp_cost(&pistol, FireMode::Autoshot),
            13,
            "trunc(20 / 1.5) — та же цена, что у любого другого ствола"
        );
        // The other two modes are unaffected.
        assert_eq!(mp_cost(&pistol, FireMode::Aimed), 20);
        assert_eq!(mp_cost(&pistol, FireMode::Snapshot), 8);
    }

    /// Кнопочный гейт `sub_573180` → `sub_53BBB0` — ровно `qty_in_auto_shot > 1`.
    /// 21 из 49 шипнутых стволов (те самые `qty_in_auto_shot <= 1`) им отсечены, и это
    /// ЕДИНСТВЕННОЕ место отсечения: цена выше отвечает всем.
    #[test]
    fn burst_available_matches_sub_53bbb0() {
        assert!(!burst_available(&weapon(20, 0)));
        assert!(
            !burst_available(&weapon(20, 1)),
            "однозарядный — не очередь"
        );
        assert!(burst_available(&weapon(20, 2)));
        assert!(burst_available(&weapon(90, 7)));
    }

    /// Truncation toward zero, not rounding: `10 / 2.5` is exact, `17 / 2.5 = 6.8` must floor to 6.
    #[test]
    fn the_divided_price_truncates_rather_than_rounding() {
        assert_eq!(mp_cost(&weapon(10, 1), FireMode::Snapshot), 4);
        assert_eq!(mp_cost(&weapon(17, 1), FireMode::Snapshot), 6);
        assert_eq!(mp_cost(&weapon(112, 4), FireMode::Autoshot), 74);
    }

    /// The two divisors are the executable's own compiled-in values, NOT rows of
    /// `Scripts/pol/unit_inv.txt` -- pinned so an edit that "moves them to the config where they
    /// belong" has to notice the shipped file does not carry them.
    #[test]
    fn the_mode_divisors_are_the_compiled_in_values() {
        assert_eq!(SNAPSHOT_MP_FACTOR, 2.5);
        assert_eq!(AUTOSHOT_MP_FACTOR, 1.5);
    }

    #[test]
    fn an_empty_field_of_fire_is_clear_at_the_full_distance() {
        let shot = line_of_fire(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), None, &[]);
        match shot {
            LineOfFire::Clear { distance } => assert!((distance - 10.0).abs() < 1e-5),
            other => panic!("expected a clear shot, got {other:?}"),
        }
        assert!(shot.is_clear());
    }

    /// A body standing on the line blocks it, and the reported point is on the NEAR side of its
    /// cylinder -- not its centre.
    #[test]
    fn a_body_on_the_line_blocks_the_shot() {
        // Cylinder radius 0.5 around x = 4, so the near wall is at x = 3.5.
        let bodies = [body(7, [4.0, 0.0, -0.5])];
        match line_of_fire(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), None, &bodies) {
            LineOfFire::BlockedByBody { id, distance, .. } => {
                assert_eq!(id, 7);
                assert!(
                    (distance - 3.5).abs() < 1e-3,
                    "expected the near wall at 3.5, got {distance}"
                );
            }
            other => panic!("expected a body block, got {other:?}"),
        }
    }

    /// A body standing BEYOND the aim point is not in the way -- the trace is a segment, not an
    /// infinite ray.
    #[test]
    fn a_body_past_the_aim_point_does_not_block() {
        let bodies = [body(7, [20.0, 0.0, -0.5])];
        assert!(line_of_fire(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), None, &bodies).is_clear());
    }

    /// Two bodies on the line: the NEARER one is reported, not whichever the caller listed first.
    #[test]
    fn the_nearest_of_several_bodies_is_the_one_reported() {
        let bodies = [body(1, [8.0, 0.0, -0.5]), body(2, [3.0, 0.0, -0.5])];
        match line_of_fire(Vec3::ZERO, Vec3::new(12.0, 0.0, 0.0), None, &bodies) {
            LineOfFire::BlockedByBody { id, .. } => assert_eq!(id, 2),
            other => panic!("expected a body block, got {other:?}"),
        }
    }

    /// A body standing off to the side of the line is not in the way either.
    #[test]
    fn a_body_beside_the_line_does_not_block() {
        let bodies = [body(7, [4.0, 3.0, -0.5])];
        assert!(line_of_fire(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), None, &bodies).is_clear());
    }

    /// A shot at one's own position is clear at zero distance rather than dividing by zero.
    #[test]
    fn a_degenerate_segment_is_clear_at_zero_distance() {
        let at = Vec3::new(3.0, 4.0, 5.0);
        assert_eq!(
            line_of_fire(at, at, None, &[]),
            LineOfFire::Clear { distance: 0.0 }
        );
    }

    /// An empty trace is treated as "no geometry available", not as "everything is solid".
    #[test]
    fn an_empty_world_trace_is_treated_as_absent() {
        let empty = WorldTrace::default();
        assert!(empty.is_empty());
        assert!(line_of_fire(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), Some(&empty), &[]).is_clear());
    }

    /// `muzzle_world` composes in the original's own order: the local point goes through the BONE
    /// matrix first, then the body's world matrix. Composing them the other way round gives a
    /// different answer whenever either has a rotation, which is what this pins.
    #[test]
    fn the_muzzle_goes_through_the_bone_matrix_before_the_body_matrix() {
        let body_world = Mat4::from_translation(Vec3::new(100.0, 0.0, 0.0));
        let bone = Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let barrel = Vec3::new(1.0, 0.0, 0.0);

        // Bone first: (1,0,0) rotates to (0,1,0), then translates to (100,1,0).
        let muzzle = muzzle_world(body_world, bone, barrel);
        assert!(
            (muzzle - Vec3::new(100.0, 1.0, 0.0)).length() < 1e-5,
            "got {muzzle}"
        );

        // The wrong order would translate first and then rotate the whole 101 units around Z.
        let reversed = bone.transform_point3(body_world.transform_point3(barrel));
        assert!(
            (muzzle - reversed).length() > 1.0,
            "the two orders must not agree, or this test proves nothing"
        );
    }

    /// A muzzle offset of zero is just the bone's origin in world space -- the case every weapon
    /// whose `barrel` cell is `-` (parsed as `None` by `logic::items`) would degenerate to if a
    /// caller substituted a zero vector.
    #[test]
    fn a_zero_barrel_offset_is_the_bones_own_origin() {
        let body_world = Mat4::from_translation(Vec3::new(5.0, 6.0, 7.0));
        let bone = Mat4::from_translation(Vec3::new(0.0, 0.0, 1.5));
        let muzzle = muzzle_world(body_world, bone, Vec3::ZERO);
        assert!(
            (muzzle - Vec3::new(5.0, 6.0, 8.5)).length() < 1e-5,
            "got {muzzle}"
        );
    }
}
