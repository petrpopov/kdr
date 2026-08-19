//! ⭐ Where each named body DIED — `PoL::TaskDatabase`'s fourth hash map, at `+0x3C`.
//!
//! # What this closes
//!
//! `docs/audit/recon-script-04-acts.md` §5 item 7 called this map "именованные точки камеры" and
//! recorded «источник данных не найден»: `camfocus(X)` resolves its target three ways, and the
//! second way (`sub_5C6A10` → `sub_5CF450`) reads a `name → three floats` map that no recon pass
//! could find a writer for. It was looked for as a data FILE (and `sscene_obj.txt` was ruled out).
//!
//! It is not a file. **It is the registry of death places, and the only thing that ever writes it
//! is the death emitter.** PROVED BY DISASSEMBLER, both ends of the same field:
//!
//! ```asm
//! ; the reader -- PoL::CameraFocusAct::start's second resolution step, sub_5CF450
//! 0x5cf456  83c13c        add ecx, 0x3c                  ; the map at TaskDatabase + 0x3C
//! 0x5cf459  e852bfffff    call 0x5cb3b0                  ; hash-find by the act's argument
//! 0x5cf46a  8b4210        mov eax, dword ptr [edx + 0x10] ; node+16/+20/+24 = the three floats
//!
//! ; the writer -- sub_5D0020, the death emitter, the SAME field
//! 0x5d00e9  e8a268f7ff    call 0x546990                  ; the victim's position
//! 0x5d00f4  e897d1ffff    call 0x5cd290                  ; pair{victim sys_id, position}
//! 0x5d0143  8d4b3c        lea ecx, [ebx + 0x3c]          ; the map at TaskDatabase + 0x3C
//! 0x5d0146  e885f7ffff    call 0x5cf8d0                  ; insert it
//! ```
//!
//! `[ПСК]` fills in the shape around those instructions: the node is 28 bytes
//! (`sub_5CEBE0`: `allocate(28)` = `next` + a 12-byte `basic_string` key + three floats), the key
//! is the record's third string — the VICTIM's `sys_id`, the same key both `on_kill` and `on_dead`
//! are raised under (`docs/audit/recon-script-08-death-and-turn-signals.md` §1) — and the position
//! is `sub_546990` of the victim's entity.
//!
//! ⇒ **`camfocus(motty)` after `motty` is dead flies the camera to the spot he fell on.** That is
//! what the second resolution step is FOR: the first step asks the entity registry, which no longer
//! has him.
//!
//! # Two details of the original that are easy to lose
//!
//! * **First death under a name wins.** `sub_5CF8D0` is an insert-if-absent: when the bucket chain
//!   already holds the key it returns that node and writes `0` into the pair's `bool`, leaving the
//!   stored floats alone. Two bodies sharing a `sys_id` therefore leave the EARLIER place behind.
//! * **A death with no victim name records nothing** — the insert sits inside
//!   `if (!record.victim.empty())` (`[ПСК]` `sub_5D0020`).
//!
//! # Why a thread-local of its own, and not a field of `PolRuntime`
//!
//! In the original this map and the signal bus are one object (`dword_711344`). In this port they
//! cannot be: [`super::runtime::with`] holds its `RefCell` borrowed for the whole tick, and the
//! reader is [`crate::level::scene::GameScene`] — reached from INSIDE that tick, because
//! `camfocus` runs there. A second borrow of the same cell is a panic, so the map lives beside the
//! runtime rather than inside it. Same arrangement, and for the same reason, as
//! [`crate::logic::campaign`].
//!
//! ⚠️ **Nothing ever clears it, and that is the original's behaviour, not an oversight**: the
//! singleton lives for the whole run, so a point recorded on one map is still answerable on the
//! next one. [`reset`] exists for "new game" and for tests.

use std::cell::RefCell;
use std::collections::HashMap;

/// The map itself — `sys_id` → where that body died, in world coordinates.
///
/// ≙ `PoL::TaskDatabase + 0x3C`, a `hash_map<string, vector3>` with 100 buckets
/// (`sub_5CDE30`: `sub_5CD360(this + 60, 100, …)`).
#[derive(Debug, Clone, Default)]
pub struct DeathPlaces {
    by_sys_id: HashMap<String, [f32; 3]>,
}

impl DeathPlaces {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// ≙ `sub_5CF8D0(db + 0x3C, out, pair{sys_id, position})` — remember where `sys_id` fell.
    ///
    /// Insert-if-absent, exactly as the original's own hash insert is: the first death under a name
    /// is the one that stays. An empty name records nothing, which is the `if (!victim.empty())`
    /// the emitter opens with.
    ///
    /// Answers whether this call is the one that wrote — the `bool` half of the original's
    /// `pair<iterator, bool>`.
    pub fn record(&mut self, sys_id: &str, position: [f32; 3]) -> bool {
        if sys_id.is_empty() || !position.iter().all(|value| value.is_finite()) {
            return false;
        }
        let vacant = !self.by_sys_id.contains_key(sys_id);
        self.by_sys_id.entry(sys_id.to_owned()).or_insert(position);
        vacant
    }

    /// ≙ `sub_5CF450(db + 0x3C, name, out)` — the three floats at node `+16/+20/+24`, or nothing.
    #[must_use]
    pub fn of(&self, sys_id: &str) -> Option<[f32; 3]> {
        self.by_sys_id.get(sys_id).copied()
    }

    /// How many names the registry holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.by_sys_id.len()
    }

    /// Has nobody died yet?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_sys_id.is_empty()
    }
}

thread_local! {
    /// ≙ the `+0x3C` field of the `dword_711344` singleton. Per THREAD for the two reasons
    /// [`super::runtime`] gives: the game runs its logic on one thread, and `cargo test` then hands
    /// every test a clean registry with no ordering between tests.
    static PLACES: RefCell<DeathPlaces> = RefCell::new(DeathPlaces::new());
}

/// Remember where `sys_id` died. Called by [`super::runtime::PolRuntime::body_died`], i.e. from the
/// same emitter that raises `on_kill`/`on_dead` — which is where the original writes it too.
pub fn record(sys_id: &str, position: [f32; 3]) -> bool {
    PLACES.with(|cell| cell.borrow_mut().record(sys_id, position))
}

/// Where `sys_id` died, if it did. The second of `camfocus`'s three resolution steps.
#[must_use]
pub fn of(sys_id: &str) -> Option<[f32; 3]> {
    PLACES.with(|cell| cell.borrow().of(sys_id))
}

/// Read the whole registry — a diagnostic seam, and what a test asserts on.
pub fn peek<R>(body: impl FnOnce(&DeathPlaces) -> R) -> R {
    PLACES.with(|cell| body(&cell.borrow()))
}

/// Forget every death place — a new game, and what a test starts from.
pub fn reset() {
    PLACES.with(|cell| *cell.borrow_mut() = DeathPlaces::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first death under a name is the one that stays — `sub_5CF8D0` is an insert-if-absent,
    /// and a second body sharing the `sys_id` must not move the point.
    #[test]
    fn the_first_death_under_a_name_wins() {
        let mut places = DeathPlaces::new();
        assert!(places.record("motty", [1.0, 2.0, 3.0]));
        assert!(!places.record("motty", [90.0, 90.0, 90.0]));
        assert_eq!(places.of("motty"), Some([1.0, 2.0, 3.0]));
        assert_eq!(places.len(), 1);
    }

    /// A death with no victim name writes nothing: the original's insert sits inside
    /// `if (!record.victim.empty())`.
    #[test]
    fn a_nameless_death_records_nothing() {
        let mut places = DeathPlaces::new();
        assert!(!places.record("", [1.0, 2.0, 3.0]));
        assert!(places.is_empty());
    }

    /// A body whose position went non-finite must not poison the camera with a NaN destination.
    /// The original has no such guard; this port would otherwise hand `Camera::focus_on` a NaN and
    /// lose the view entirely.
    #[test]
    fn a_non_finite_position_is_refused() {
        let mut places = DeathPlaces::new();
        assert!(!places.record("lor", [f32::NAN, 0.0, 0.0]));
        assert_eq!(places.of("lor"), None);
    }

    #[test]
    fn a_name_that_never_died_has_no_place() {
        let places = DeathPlaces::new();
        assert_eq!(places.of("bartolomiu"), None);
    }
}
