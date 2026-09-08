//! M12 (P1-14): `BusNode` -- `bus(<имя>)`, six states and a jump table at `0x59A744`.
//!
//! Fifteen placements in the shipped data, more than any other civilian class: `china_train1` =
//! `bus(train01)` nine times and `china_train2` = `bus(train02)` six, spread over `china_town`,
//! `gigamarket` and `police_dept`.
//!
//! # The dispatcher (`sub_59A660`) and its INVERTED convention
//!
//! ```asm
//! 0x0059a6c0  mov eax, [esi + 4]
//! 0x0059a6c3  cmp eax, 5
//! 0x0059a6c6  ja  <default>
//! 0x0059a6cc  jmp dword ptr [eax*4 + 0x59a744]
//! ```
//!
//! and the six dwords read out of the image are `0x59A71B, 0x59A6F5, 0x59A6E2, 0x59A6CF, 0x59A72E,
//! 0x59A708` -- the handlers below in state order.
//!
//! ⚠️ **A handler that returns `0` RE-DISPATCHES here**, which is the opposite of the bot classes'
//! convention (`if (sub_598F90(a1) == 0) continue;`). Getting it backwards would turn every
//! transition into an ended turn.
//!
//! Two gates and no more: the activity slot `+28`, and `sub_5C3800`. **`BusNode` does NOT call
//! `sub_5AD060`** -- the panic gate every human peaceful node opens with is absent from both
//! vehicle classes, which is expected (a bus has no morale) but was checked against the caller list
//! rather than assumed.
//!
//! # The route interface, and the reason this node cannot yet drive anywhere
//!
//! Everything the node knows about where to go comes through three vtable slots of the object in
//! `+24`, a `SimpleBusRoute` built by the civilian factory (`sub_5526E0`) out of the name inside
//! `bus(...)`:
//!
//! | slot | call site shape | meaning |
//! |---|---|---|
//! | 3 (`+12`) | `(cell) -> int` | classify a cell: `0` plain, `1` parking, `2` stop, `3` terminus |
//! | 4 (`+16`) | `(1, &out)` | the cell the bus drives onto the map at |
//! | 5 (`+20`) | `(cell, &outPath)` | the next leg of the route from here |
//!
//! ⚠️ **A NAMED ROUTE RESOLVES TO NOTHING IN 1.64 EITHER -- so a standing bus is FAITHFUL, not a
//! gap.** The 2026-08-09 recon pass read the lazy lookup end to end and it terminates in a stub.
//! Every link verified in the image by the lead agent, not just by the reporting one:
//!
//! ```asm
//! 0x00403f60  mov eax, dword ptr [0x70bcdc]   ; sub_403F60 -- the IWorld global
//! 0x00403f65  ret
//! 0x00408f30  mov eax, dword ptr [ecx + 0x26c] ; slot 32 -> *(this+620) == PoLGameLevel
//! 0x00408f36  ret
//! 0x0041e330  xor eax, eax                     ; slot 100(name) -- THE ROUTE LOOKUP ITSELF
//! 0x0041e332  ret 4
//! ```
//!
//! `0x41E330` is the whole method: it returns null for every name, and it is the same address the
//! base `GameLevel` leaves `_purecall`. The callers do not check it (`0x522ed0 mov edx, [eax+0xc]`
//! dereferences the result immediately), so by the letter of the code stock 1.64 faults on a bus's
//! first turn. Not verified by running the original, and both outcomes are informative: either it
//! is a native 1.64 crash, or `BusNode` never ticks for a reason above the dispatcher.
//!
//! Confirmed independently by the shipped data: `train01` occurs four times in the whole game
//! (`ai.txt` plus a `RegionName` in two `.grid`s), `gigamarket` has three buses on that route and no
//! such region at all, and `police_dept` has two lone markers. There is no route table anywhere.
//!
//! ⇒ [`BusWorld`]'s three route seams answer "no route", the machine below runs correctly over an
//! empty route -- classify the cell as plain, mark, hand the turn back, find no leg next turn -- and
//! **that is what the original does too.** Synthesizing a path out of `.grid` regions was considered
//! and REJECTED: it would be invention, and the port would then move buses the original cannot.
//! `SimpleBusRoute` (`sub_5220D0`, 16 bytes: vtable + `std::string`, no coordinates) stays unported
//! on purpose.
//!
//! # ⚠️ No authorial safety net
//!
//! `crates/kdgame/recon/AI-STATE-LOG-STRINGS.md` has **zero** lines for this class. Every
//! transition below was read off pseudocode with selective disassembler confirmation of the jump
//! table, the activity type and the `sub_510C20(5)` draw, and there is nothing else to check it
//! against.

use super::ai_node::{Ticked, MAX_STEPS_PER_FRAME};

/// The activity type the bus builds its drive with -- `sub_5AD870(bus, &path, 0x42)`.
///
/// PROVED BY DISASSEMBLER: `0x598c5e push 0x42`, immediately before `call 0x5ad870` in
/// `sub_598B80`. **Not** the bots' `0x47` ([`super::ai_bot::ACTIVITY_BOT`]) -- two different
/// numbers built by the same function for two different classes.
pub const ACTIVITY_BUS: u32 = 0x42;

/// How many turns a bus may wait at a terminus: `sub_510C20(5)`, so `0..=4`.
///
/// PROVED BY DISASSEMBLER: `0x599004 push 5` inside `sub_598F90`'s terminus branch, then
/// `call 0x510c20` and the result written straight into `+8`.
pub const TERMINUS_WAIT_DRAW: u32 = 5;

/// What the route says about a cell -- slot 3's four answers.
///
/// The two that matter are read off `sub_598F90`'s own comparisons (`== 2` and `== 3`); `1` is read
/// off `sub_598B80`'s (`!= 1`). `0` is everything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteCell {
    /// `0` -- an ordinary cell of the route.
    Plain,
    /// `1` -- a cell the bus may stand on. The only kind that can make it wait a turn.
    Parking,
    /// `2` -- a stop: the passengers get off here.
    Stop,
    /// `3` -- the terminus: the bus leaves the map and comes back later.
    Terminus,
}

impl RouteCell {
    /// Slot 3's raw integer, as the two call sites compare it.
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Parking,
            2 => Self::Stop,
            3 => Self::Terminus,
            _ => Self::Plain,
        }
    }
}

/// The six states of `BusNode`, in jump-table order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusState {
    /// `0` `sub_598F90` -- classify the cell under the bus and go where it says.
    Classify,
    /// `1` `sub_599AB0` -- `sub_515A60(data, 1)`: mark the bus, then hand the turn over.
    Mark,
    /// `2` `sub_598770` -- put every passenger down on a free cell around the bus; the tail
    /// writes state `4` (`[ДИЗ 0x598963]`), so the turn ends and the route is NOT marked.
    DropPassengers,
    /// `3` `sub_598B80` -- drive the next leg.
    Drive,
    /// `4` -- inline in the dispatcher (`0x59a72e`: `fld1; mov [edi], 1; mov [esi+4], 3`): end the
    /// turn and come back in [`BusState::Drive`].
    EndTurn,
    /// `5` `sub_5991B0` -- count the terminus wait down, then drive back onto the map.
    Waiting,
}

/// What one tick of the bus asked the world to do, for the caller to report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusAct {
    /// A `MoveActivity` of type [`ACTIVITY_BUS`] was queued over the leg the route handed out.
    Drive,
    /// The passengers were put down -- state `2`.
    DropPassengers,
    /// The bus drove back onto the map at the route's entry cell -- state `5`.
    Enter,
}

/// The seams `BusNode` needs from a running level, bound to ONE bus.
///
/// The first three are the route object's vtable slots; see the module doc for why they answer
/// "nothing" in this port today.
pub trait BusWorld {
    /// `sub_510C20(n)`.
    fn roll_int(&mut self, n: u32) -> u32;

    /// `sub_546900(sub_5164E0(...))` -- the cell the bus stands on.
    fn here(&self) -> Option<usize>;

    /// Route slot 3 -- classify a cell.
    fn cell_kind(&self, cell: usize) -> RouteCell {
        let _ = cell;
        RouteCell::Plain
    }

    /// Route slot 4 -- `(1, &out)`, the cell the bus enters the map on.
    fn entry_cell(&mut self) -> Option<usize> {
        None
    }

    /// Route slot 5 -- `(cell, &outPath)`, the next leg from here.
    fn next_leg(&mut self, from: usize) -> Option<Vec<usize>> {
        let _ = from;
        None
    }

    /// `sub_5977D0` -- "is everything standing on the road ahead one of MY passengers?".
    ///
    /// The engine walks the leg (`sub_55C340` -> `sub_55A910` -> `sub_55D670`/`sub_55D640`) and
    /// demands `sub_59C750(x) == myId` of every entity it meets.
    fn lane_clear(&mut self) -> bool {
        false
    }

    /// `sub_515A60(data, 1)` -- state `1`'s single act on the bus itself.
    fn mark(&mut self);

    /// `sub_597C10` -- take the bus off the map (terminus reached).
    fn take_off_map(&mut self);

    /// State `2` in full: free cells under the bus's footprint (`sub_55C0D0`), every entity whose
    /// carrier is this bus detached (`sub_515920`) and placed on a uniformly drawn free cell.
    ///
    /// ⚠️ **The engine throws `CasusImprovisus` when it runs out of free cells** (string
    /// `0x6954D0`) -- a hard failure, not a soft refusal. This port's seam returns `false` instead,
    /// which is a deliberate softening recorded in `oracle/KNOWN_DIVERGENCES.md`: crashing a level
    /// because a passenger has nowhere to stand is a fidelity nobody asked for.
    fn drop_passengers(&mut self) -> bool {
        false
    }

    /// State `5`'s tail: `sub_547930` to place the bus, `sub_554FE0`/`sub_555150` to put it back in
    /// the manager's lists, `sub_55CD10` onto the grid.
    fn put_on_map(&mut self, cell: usize) -> bool {
        let _ = cell;
        false
    }

    /// `sub_5AD870(bus, &path, 0x42)`.
    fn drive(&mut self, path: &[usize]) -> bool {
        let _ = path;
        false
    }
}

/// M12 (P1-14): one `BusNode` -- `sub_59A660` and the five handlers it dispatches to.
///
/// Fields are the engine's: `+4` state, `+8` the terminus wait counter, `+20` the bus's entity id
/// (the caller's business here), `+24` the route object (the world's), `+28` the activity slot
/// (the caller's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BusNode {
    /// `+4`.
    state: BusState,
    /// `+8` -- turns still owed at the terminus.
    wait: i32,
    /// What the last tick queued, for the caller's report. Not a field of the original.
    last_act: Option<BusAct>,
}

impl Default for BusNode {
    fn default() -> Self {
        Self::new()
    }
}

impl BusNode {
    /// A bus parked in [`BusState::Classify`], which is what state `0` means: "look at where I am
    /// standing and decide".
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: BusState::Classify,
            wait: 0,
            last_act: None,
        }
    }

    #[must_use]
    pub fn state(&self) -> BusState {
        self.state
    }

    #[must_use]
    pub fn wait(&self) -> i32 {
        self.wait
    }

    #[must_use]
    pub fn last_act(&self) -> Option<BusAct> {
        self.last_act
    }

    /// `case 0` -- `sub_598F90`. Always re-dispatches (`return 0`).
    ///
    /// Note the fall-through the engine has and a paraphrase loses: a terminus is taken off the map
    /// AND the wait counter is drawn, and then execution falls into the same `state = 1` the plain
    /// case reaches. Only a STOP returns early.
    fn tick_classify(&mut self, world: &mut dyn BusWorld) -> bool {
        let kind = world
            .here()
            .map_or(RouteCell::Plain, |c| world.cell_kind(c));
        match kind {
            RouteCell::Stop => {
                self.state = BusState::DropPassengers;
                return true;
            }
            RouteCell::Terminus => {
                world.take_off_map();
                // `sub_510C20(5)` -- nought to four turns off the map.
                self.wait = i32::try_from(world.roll_int(TERMINUS_WAIT_DRAW)).unwrap_or(0);
            }
            RouteCell::Plain | RouteCell::Parking => {}
        }
        self.state = BusState::Mark;
        true
    }

    /// `case 3` -- `sub_598B80`, the only state that moves the bus along its route.
    ///
    /// Returns `true` (re-dispatch) unless a drive was queued: the engine's own `return 1` on the
    /// drive path is what makes the dispatcher leave the loop with `0.0`.
    fn tick_drive(&mut self, world: &mut dyn BusWorld) -> bool {
        let Some(here) = world.here() else {
            self.state = BusState::EndTurn;
            return true;
        };
        let kind = world.cell_kind(here);
        if kind == RouteCell::Terminus {
            self.state = BusState::Waiting;
            return true;
        }
        // "not a parking cell, OR the road ahead holds nothing but my own passengers".
        if kind == RouteCell::Parking && !world.lane_clear() {
            self.state = BusState::EndTurn;
            return true;
        }
        let Some(leg) = world.next_leg(here) else {
            // ⚠️ A PORT DECISION. The engine asks slot 5 for a leg and hands whatever comes back to
            // `sub_5AD870` without looking; with no route object at all there is nothing to hand
            // over, so the bus stands the turn out instead. Recorded in `KNOWN_DIVERGENCES.md`.
            self.state = BusState::EndTurn;
            return true;
        };
        if world.drive(&leg) {
            self.last_act = Some(BusAct::Drive);
            self.state = BusState::Classify;
            return false;
        }
        self.state = BusState::EndTurn;
        true
    }

    /// `case 5` -- `sub_5991B0`: wait the terminus out, then drive back on.
    fn tick_waiting(&mut self, world: &mut dyn BusWorld) -> bool {
        if self.wait != 0 {
            self.wait -= 1;
            self.state = BusState::EndTurn;
            return true;
        }
        let Some(entry) = world.entry_cell() else {
            self.state = BusState::EndTurn;
            return true;
        };
        // The same occupancy question state `3` asks, on the entry cell: occupied, stand another
        // turn.
        if world.put_on_map(entry) {
            self.last_act = Some(BusAct::Enter);
            self.state = BusState::Drive;
        } else {
            self.state = BusState::EndTurn;
        }
        true
    }

    /// One frame -- `sub_59A660`.
    ///
    /// `action_busy` is `+28`, the activity slot: non-zero and the switch is not entered at all.
    /// `in_combat` is the `sub_5C3800` gate, with this port's committed polarity. There is no
    /// panic gate: see the module doc.
    pub fn tick(&mut self, world: &mut dyn BusWorld, action_busy: bool, in_combat: bool) -> Ticked {
        self.last_act = None;
        if action_busy {
            return Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps: 0,
            };
        }
        if !in_combat {
            return Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps: 0,
            };
        }

        let mut steps: u32 = 0;
        let mut spent = false;
        loop {
            if steps >= MAX_STEPS_PER_FRAME {
                // The port's own bound; the engine's `default:` arm re-dispatches for ever on any
                // state above `5`, and no state above `5` is reachable from here.
                break;
            }
            steps += 1;
            let again = match self.state {
                BusState::Classify => self.tick_classify(world),
                BusState::Mark => {
                    world.mark();
                    self.state = BusState::EndTurn;
                    true
                }
                BusState::DropPassengers => {
                    if world.drop_passengers() {
                        self.last_act = Some(BusAct::DropPassengers);
                    }
                    // `sub_598770`'s tail writes `4`, not `1`: `[ДИЗ 0x598963: mov dword ptr
                    // [edi + 4], 4]`, then `xor al,al; ret` -- the dispatcher re-enters, the
                    // EndTurn arm writes `3`, and the turn ends WITHOUT marking the route
                    // (KDR-38: the port used to fall into `Mark` here, marking it in the same
                    // tick the passengers land).
                    self.state = BusState::EndTurn;
                    true
                }
                BusState::Drive => self.tick_drive(world),
                BusState::EndTurn => {
                    // `0x59a72e`: `fld1; mov [edi], 1; mov [esi + 4], 3`.
                    self.state = BusState::Drive;
                    spent = true;
                    break;
                }
                BusState::Waiting => self.tick_waiting(world),
            };
            if !again {
                break;
            }
        }

        Ticked {
            fraction: if spent { 1.0 } else { 0.0 },
            turn_spent: spent,
            steps,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bench {
        here: Option<usize>,
        kinds: Vec<(usize, RouteCell)>,
        entry: Option<usize>,
        leg: Option<Vec<usize>>,
        lane_clear: bool,
        drive_ok: bool,
        place_ok: bool,
        drop_ok: bool,
        rolls: Vec<u32>,
        marks: u32,
        taken_off: u32,
        driven: Vec<Vec<usize>>,
    }

    impl Bench {
        fn new() -> Self {
            Self {
                here: Some(5),
                kinds: Vec::new(),
                entry: None,
                leg: None,
                lane_clear: true,
                drive_ok: true,
                place_ok: true,
                drop_ok: true,
                rolls: Vec::new(),
                marks: 0,
                taken_off: 0,
                driven: Vec::new(),
            }
        }
        fn kind(mut self, cell: usize, kind: RouteCell) -> Self {
            self.kinds.push((cell, kind));
            self
        }
    }

    impl BusWorld for Bench {
        fn roll_int(&mut self, n: u32) -> u32 {
            if self.rolls.is_empty() {
                return 0;
            }
            self.rolls.remove(0) % n.max(1)
        }
        fn here(&self) -> Option<usize> {
            self.here
        }
        fn cell_kind(&self, cell: usize) -> RouteCell {
            self.kinds
                .iter()
                .find(|(c, _)| *c == cell)
                .map_or(RouteCell::Plain, |(_, k)| *k)
        }
        fn entry_cell(&mut self) -> Option<usize> {
            self.entry
        }
        fn next_leg(&mut self, _from: usize) -> Option<Vec<usize>> {
            self.leg.clone()
        }
        fn lane_clear(&mut self) -> bool {
            self.lane_clear
        }
        fn mark(&mut self) {
            self.marks += 1;
        }
        fn take_off_map(&mut self) {
            self.taken_off += 1;
        }
        fn drop_passengers(&mut self) -> bool {
            self.drop_ok
        }
        /// `sub_547930` PUTS THE BUS SOMEWHERE, so the bench moves it. Without that the machine
        /// re-reads the terminus it just left and bounces between states `3` and `5` -- which is
        /// what the engine would do too, and is why the placement has to be modelled and not
        /// stubbed.
        fn put_on_map(&mut self, cell: usize) -> bool {
            if self.place_ok {
                self.here = Some(cell);
            }
            self.place_ok
        }
        fn drive(&mut self, path: &[usize]) -> bool {
            if self.drive_ok {
                self.driven.push(path.to_vec());
            }
            self.drive_ok
        }
    }

    #[test]
    fn a_busy_activity_slot_stops_the_machine_dead() {
        let mut node = BusNode::new();
        let mut world = Bench::new();
        let ticked = node.tick(&mut world, true, true);
        assert_eq!(ticked.steps, 0);
        assert_eq!(world.marks, 0);
    }

    #[test]
    fn out_of_combat_the_turn_is_declared_spent() {
        let mut node = BusNode::new();
        let mut world = Bench::new();
        let ticked = node.tick(&mut world, false, false);
        assert!(ticked.turn_spent);
        assert_eq!(ticked.steps, 0);
    }

    #[test]
    fn a_plain_cell_marks_the_bus_and_ends_the_turn_in_drive() {
        let mut node = BusNode::new();
        let mut world = Bench::new();
        let ticked = node.tick(&mut world, false, true);
        assert_eq!(world.marks, 1);
        assert!(ticked.turn_spent);
        assert_eq!(node.state(), BusState::Drive, "state 4 writes 3");
    }

    #[test]
    fn a_stop_puts_the_passengers_down_and_ends_the_turn_without_marking() {
        let mut node = BusNode::new();
        let mut world = Bench::new().kind(5, RouteCell::Stop);
        let ticked = node.tick(&mut world, false, true);
        assert_eq!(node.last_act(), Some(BusAct::DropPassengers));
        assert_eq!(
            world.marks, 0,
            "state 4 does not reach state 1 in this tick"
        );
        assert!(ticked.turn_spent);
        assert_eq!(node.state(), BusState::Drive, "state 4 writes 3");
    }

    #[test]
    fn a_terminus_takes_the_bus_off_the_map_and_draws_a_wait() {
        let mut node = BusNode::new();
        let mut world = Bench::new().kind(5, RouteCell::Terminus);
        world.rolls = vec![3];
        let _ = node.tick(&mut world, false, true);
        assert_eq!(world.taken_off, 1);
        assert_eq!(node.wait(), 3, "`sub_510C20(5)` -> 0..=4");
        assert_eq!(
            world.marks, 1,
            "the terminus branch FALLS THROUGH to state 1"
        );
    }

    #[test]
    fn the_wait_draw_can_be_zero() {
        let mut node = BusNode::new();
        let mut world = Bench::new().kind(5, RouteCell::Terminus);
        world.rolls = vec![0];
        let _ = node.tick(&mut world, false, true);
        assert_eq!(node.wait(), 0, "`sub_510C20(5)` includes zero");
    }

    #[test]
    fn driving_queues_the_leg_and_leaves_the_loop() {
        let mut node = BusNode::new();
        let mut world = Bench::new();
        world.leg = Some(vec![6, 7, 8]);
        // Get to the drive state the way the machine does.
        let _ = node.tick(&mut world, false, true);
        assert_eq!(node.state(), BusState::Drive);
        let ticked = node.tick(&mut world, false, true);
        assert_eq!(world.driven, vec![vec![6, 7, 8]]);
        assert_eq!(node.last_act(), Some(BusAct::Drive));
        assert!(!ticked.turn_spent, "an activity is playing, fraction 0");
        assert_eq!(node.state(), BusState::Classify, "back round to state 0");
    }

    #[test]
    fn a_parking_cell_with_a_blocked_lane_costs_the_bus_a_turn() {
        let mut node = BusNode::new();
        let mut world = Bench::new().kind(5, RouteCell::Parking);
        world.leg = Some(vec![6]);
        world.lane_clear = false;
        let _ = node.tick(&mut world, false, true);
        assert_eq!(node.state(), BusState::Drive);
        let ticked = node.tick(&mut world, false, true);
        assert!(ticked.turn_spent);
        assert!(world.driven.is_empty(), "it stood still");
    }

    #[test]
    fn a_parking_cell_with_a_clear_lane_drives_anyway() {
        let mut node = BusNode::new();
        let mut world = Bench::new().kind(5, RouteCell::Parking);
        world.leg = Some(vec![6]);
        world.lane_clear = true;
        let _ = node.tick(&mut world, false, true);
        let _ = node.tick(&mut world, false, true);
        assert_eq!(world.driven, vec![vec![6]]);
    }

    #[test]
    fn reaching_the_terminus_from_the_drive_state_goes_to_waiting() {
        let mut node = BusNode::new();
        let mut world = Bench::new();
        // Turn one: classify a plain cell, end in Drive.
        let _ = node.tick(&mut world, false, true);
        // The route now says the bus is on the terminus.
        world.kinds.push((5, RouteCell::Terminus));
        world.entry = Some(9);
        let ticked = node.tick(&mut world, false, true);
        // Wait is zero, so it drives straight back on and ends the turn.
        assert_eq!(node.last_act(), Some(BusAct::Enter));
        assert!(ticked.turn_spent);
    }

    #[test]
    fn the_terminus_wait_counts_down_one_turn_at_a_time() {
        let mut node = BusNode::new();
        let mut world = Bench::new().kind(5, RouteCell::Terminus);
        world.rolls = vec![2];
        world.entry = Some(9);
        // Turn one: classify the terminus, draw 2, mark, end.
        let _ = node.tick(&mut world, false, true);
        assert_eq!(node.wait(), 2);
        // Turn two: Drive sees the terminus, goes to Waiting, which spends a turn.
        let _ = node.tick(&mut world, false, true);
        assert_eq!(node.wait(), 1);
        assert_eq!(node.last_act(), None, "it is off the map, not driving");
        let _ = node.tick(&mut world, false, true);
        assert_eq!(node.wait(), 0);
        // Now it re-enters.
        let _ = node.tick(&mut world, false, true);
        assert_eq!(node.last_act(), Some(BusAct::Enter));
    }

    #[test]
    fn an_occupied_entry_cell_costs_another_turn() {
        let mut node = BusNode::new();
        let mut world = Bench::new().kind(5, RouteCell::Terminus);
        world.entry = Some(9);
        world.place_ok = false;
        let _ = node.tick(&mut world, false, true);
        let ticked = node.tick(&mut world, false, true);
        assert!(ticked.turn_spent);
        assert_eq!(node.last_act(), None);
    }

    /// The whole point of the caveat this module was written under: with the seams answering
    /// "no route", the machine must still turn over and must still hand its turn back every time.
    /// A bus that held its turn open would hang the civilian side.
    #[test]
    fn with_no_route_at_all_the_bus_still_ends_every_turn() {
        struct NoRoute;
        impl BusWorld for NoRoute {
            fn roll_int(&mut self, _n: u32) -> u32 {
                0
            }
            fn here(&self) -> Option<usize> {
                Some(1)
            }
            fn mark(&mut self) {}
            fn take_off_map(&mut self) {}
        }
        let mut node = BusNode::new();
        let mut world = NoRoute;
        for turn in 0..10 {
            let ticked = node.tick(&mut world, false, true);
            assert!(ticked.turn_spent, "turn {turn} must end");
            assert!(ticked.steps < MAX_STEPS_PER_FRAME, "and must not spin");
            assert_eq!(node.last_act(), None, "and must not move");
        }
    }

    #[test]
    fn the_measured_constants_are_the_measured_values() {
        assert_eq!(ACTIVITY_BUS, 0x42);
        assert_ne!(ACTIVITY_BUS, super::super::ai_bot::ACTIVITY_BOT);
        assert_eq!(TERMINUS_WAIT_DRAW, 5);
        assert_eq!(RouteCell::from_code(0), RouteCell::Plain);
        assert_eq!(RouteCell::from_code(1), RouteCell::Parking);
        assert_eq!(RouteCell::from_code(2), RouteCell::Stop);
        assert_eq!(RouteCell::from_code(3), RouteCell::Terminus);
        assert_eq!(RouteCell::from_code(99), RouteCell::Plain);
    }
}
