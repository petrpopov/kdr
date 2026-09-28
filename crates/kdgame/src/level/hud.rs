//! ⭐ `GameScreen` as a living object: the HUD's widget pointers, its live-data setters, its click
//! dispatcher and the four nested panels it owns.
//!
//! [`crate::logic::interface`] turns `Scripts/interface/GameScreen.txt` into a [`Screen`] and stops
//! there — it parses and hit-tests and never changes a widget. This module is the constructor
//! `sub_461C70` and everything the running game calls on what it built.
//!
//! # The original, function by function
//!
//! | RVA | what | here |
//! |---|---|---|
//! | `0x461C70` | `GameScreen::GameScreen` — finds every widget by name, builds the six monitors, the message window and the vehicle monitor | [`Hud::new`] |
//! | `0x466550` | `setBodyState(int[5])` — four body parts plus a three-bit status mask | [`Hud::set_body_state`] |
//! | `0x571B50` | what FILLS that array, off the selected body's per-zone wound counters | [`body_state`] |
//! | `0x466610` | `setToggle(k, on)` — `hot[k]` visible ⇒ `base[k]->SetState(on)` | [`Hud::set_toggle`] |
//! | `0x4649D0` | `getToggle(k)` — `base[k]`'s current picture index | [`Hud::toggle`] |
//! | `0x464830` | `setButtonEnabled(k, on)` — `base[k]->SetState(on ? 0 : 2)`, `hot[k]->SetEnabled(on)` | [`Hud::set_button_enabled`] |
//! | `0x4647E0` | the same for the three REPEATABLE buttons at `+276/+280/+284` | [`Hud::set_repeat_enabled`] |
//! | `0x571D00` | the whole "a body got selected" refresh | [`Hud::sync`] |
//! | `0x56BEC0` / `0x567990` | the whole "nothing is selected" reset | [`Hud::sync`] |
//! | `0x466820` / `0x4666F0` | a monitor's `movepoints` / `health` text | [`Hud::set_monitor`] |
//! | `0x4669B0` | the whole per-monitor refresh | [`Hud::set_monitor`] |
//! | `0x466B30` | `weapon_icon` + `ammo_desc` | [`Hud::set_weapon`] |
//! | `0x4668F0` | the three per-mode shot prices and their colour | [`Hud::set_shot_costs`] |
//! | `0x4657B0` | `onStaticEvent` — which widget was clicked and what it means | [`Hud::on_static_event`] |
//! | `0x56DEE0` / `0x56DE20` | button index → action | [`HudAction`] |
//!
//! # ⭐ Two corrections to `docs/audit/m8/recon-screens.md`, both disassembled
//!
//! 1. **`sub_466610` calls `SetState` on `base[k]`, not on `hot[k]`.** §2.3 of the recon report
//!    reads it as `if (hot[k]->isVisible()) hot[k]->setState(state)`. The bytes at `0x46661A` and
//!    `0x46662F` are `mov ecx,[esi+edi*8+0xa8]` for the VISIBILITY test and
//!    `mov ecx,[esi+edi*8+0xa4]` for the `SetState` — `0xa8` is `hot[k]`, `0xa4` is `base[k]`. It
//!    matters: six of the fourteen `hot` widgets carry `static_states = 0` and could never show a
//!    picture at all, so the recon reading would have made half the HUD's toggles dead.
//! 2. **There is a second, separate setter — `sub_464830` — and it is the ENABLE half.** It writes
//!    `base[k]->SetState(enabled ? 0 : 2)` and `hot[k]->SetEnabled(enabled)` (`0x464837..0x46485E`).
//!    So each button has three looks and the shipped columns line up with them exactly:
//!    `static_image0` empty (enabled, off — the engraved icon in `metal.tga` shows through),
//!    `static_image1` the lit picture (`run.tga`), `static_image2` the grey one (`run_gray.tga`).
//!
//! # The body-part states are wound counters, and the thresholds are disassembled
//!
//! `sub_571B50` reads `sub_515D60(person, zone) = *(person + 23 + zone)` — the same five-dword
//! block [`crate::logic::treatment::StatPenalties`] already models (`pool+23..+27`) — and maps it
//! with `cmp 1 / cmp 5 / cmp 0xf` (`0x571BC8`, `0x571BD6`, `0x571BE6`):
//!
//! ```text
//! n <= 1  -> 1        6 <= n <= 15 -> 3
//! 2 <= n <= 5 -> 2    n > 15       -> 4
//! ```
//!
//! ⚠️ **State 4 does not exist.** `static_states` is `4` and `static_image0..3` are the only
//! columns, so `Static::SetState(4)` fails its own bounds check and the widget keeps whatever it
//! was showing. That is the original's behaviour, reproduced, not a gap here.
//!
//! The zone order is `1 head, 2 body, 3 hands, 4 legs` — the same codes
//! [`crate::logic::hit_zone::zone_code`] already carries — and the mask bits come from
//! `sub_516DF0(person, damage_type)` with `2 -> bit 1 shock`, `4 -> bit 0 electric`,
//! `6 -> bit 2 flame`, which are exactly [`crate::logic::items::DamageType`]'s own codes.

use super::ui::{Rect, UiBuilder};
use crate::logic::interface::{Body, Link, Screen, Widget};
use crate::logic::screens::{set_static_state, set_visible};

/// The 14 `(base, hot)` pairs `sub_461C70` stores at `this+164+8k` / `this+168+8k`, in the order
/// the index `k = (offset - 168) / 8` gives them. Half of them name the SAME widget twice: only
/// `run`/`sit`/`special`/`use`/`endturn`/`menu` are authored as two rows (a picture and a
/// transparent hit layer over it).
pub const BUTTONS: [(&str, &str); 14] = [
    ("run", "run_hot"),
    ("sit", "sit_hot"),
    ("special", "special_hot"),
    ("use", "use_hot"),
    ("eyes", "eyes"),
    ("roof", "roof"),
    ("journal", "journal"),
    ("endturn", "endturn_hot"),
    ("menu", "menu_hot"),
    ("visibility", "visibility"),
    ("autoshot", "autoshot"),
    ("snapshot", "snapshot"),
    ("aimshot", "aimshot"),
    ("backpack", "backpack"),
];

/// ⭐ B3: the index `sub_56B350` passes to `sub_466610(gameScreen, 8, 1)` when the in-game menu
/// opens, and `GameForm::on_enter` (`sub_56F9F0`) passes with `0` when it closes.
///
/// ⚠️ Recon marked the pairing "index 8 ↔ the `menu`/`menu_hot` rows" as **[ВЫВ]** — it read the
/// arithmetic (`[gs + 8*idx + 0xA4]`) but not the constructor's fill order
/// (`docs/audit/recon-ingame-menu.md` §7.1). This port does not have to guess: [`BUTTONS`] is
/// recovered from that same constructor's offsets, and its slot 8 IS `("menu", "menu_hot")`. So
/// the inference and the port's own table agree, and this constant is the one place that says so.
pub const MENU_BUTTON: usize = 8;

/// The three widgets `sub_4657B0` treats as REPEATABLE — a press lights them, a release acts, and
/// the pointer leaving puts them back. `sub_461C70` keeps them at `this+276/+280/+284`, which is
/// why `sub_4647E0`'s index arithmetic is `+ 4 * j` rather than the pairs' `+ 8 * k`.
pub const REPEATS: [&str; 3] = ["reload", "up_arrow", "down_arrow"];

/// The three shot-price texts, in `sub_4668F0`'s own field order (`this+288/+292/+296`).
pub const SHOT_COST_WIDGETS: [&str; 3] = ["aimshot_mp", "snapshot_mp", "autoshot_mp"];

/// `sub_55E4B0`'s two colours for a shot price: green when the body can pay for the shot (or is
/// out of combat, where nothing is billed at all), red when it cannot.
///
/// Both are decimal literals in the original, `65280` and `16711680`, in the same `0x00RRGGBB`
/// encoding the `text_color` column uses.
pub const COST_AFFORDABLE: u32 = 65280;
/// See [`COST_AFFORDABLE`].
pub const COST_TOO_DEAR: u32 = 16_711_680;

/// ⭐ Что монитор бойца пишет в `movepoints`/`maxmovepoints`, **пока боя нет**.
///
/// [ДИЗ] `PersonMonitor::update` (`sub_4682A0`), развилка `0x468323..0x468355`:
///
/// ```text
/// 0x468323  test byte [edi], 0x10      ; грязный бит movepoints
/// 0x468328  cmp  byte [ebp-0xd], 0     ; кеш «НЕ в бою» (результат sub_5C3800)
/// 0x46832c  je   0x468335              ; В БОЮ  -> itoa(число)
/// 0x46832e  push 0x686014              ; ВНЕ БОЯ -> эта строка
/// 0x468349  mov  ecx, [ebx+0x5c]       ; виджет movepoints
/// 0x46834e  call [eax+0xa4]            ; setText
/// ```
///
/// Тот же код для `maxmovepoints` — бит `0x80`, виджет `[ebx+0x64]`.
/// [ДАН] байты по `0x686014` = `2d 2d 00`, то есть литерал `"--"` (следом в образе лежит
/// `"heartbeat"`, так что чтение попало в нужное место).
///
/// ⛔ **Здоровье этой развилки не знает вовсе.** Ветки `test byte [edi],1` (`health`) и
/// `test byte [edi],0x40` (`maxhealth`) режим не проверяют: HP остаётся числом всегда.
///
/// ⭐ Независимое подтверждение, что режим влияет ровно на эти два поля: [ДИЗ] `sub_467AF0`
/// (`0x467B40..0x467B71`) опрашивает `sub_5C3800` каждый кадр, сравнивает с кешем `byte [0x70d29e]`
/// и при СМЕНЕ ставит каждому монитору `or dword [ecx+0xc], 0x90` — маска `0x90` это ровно биты
/// `movepoints` (`0x10`) и `maxmovepoints` (`0x80`). Подписки на событие у интерфейса нет.
pub const MP_MASKED: &str = "--";

/// Where `sub_466B30` builds the weapon icon's path from: `off_6F2E38[0]` in `.data`, read out of
/// the image as the literal `"pictures/interface/inventory/"`, plus the item's own `+64` string and
/// `".tga"`.
///
/// ⛔ M8/B3-1: **that `+64` string is the `item_shader` column, not `item_model`.** An earlier
/// revision of this doc said `item_model`, on the strength of one example (`amc4`, whose
/// `item_model` — `weapons/maca` — happens to resolve while its `item_shader` — `weapons/amcmk4`
/// — happened not to, against the STOCK `datavz` overlay this doc was checked against at the
/// time). A whole-corpus measurement against the actual KDR overlay, which shadows `datavz` and
/// ships its own `Pictures/Interface/Inventory/{WEAPONS,ammunition,ARMORS,equipment}/`, settles
/// it the other way: of 182 shipped items, `item_shader` resolves for 181 of them and
/// `item_model` for only 45. The one shader that does NOT resolve is `armors::base`
/// (`inventory.base`) — see `crates/kdgame/src/logic/slot_view.rs`'s [`icon_path`]-sourced doc and
/// `crates/kdgame/tests/logic_slot_view.rs`'s corpus test for the numbers pinned down.
///
/// [`icon_path`]: crate::logic::slot_view::icon_path
pub const ICON_PREFIX: &str = "pictures/interface/inventory/";

/// ≙ `Widget+80`, the event code `Dialog::OnChildEvent` leaves on a widget before handing it to the
/// screen — the values `sub_4657B0` switches on.
///
/// ⚠️ **The numbers are the original's; their NAMES are inferred.** Recon looked for the write and
/// did not find it (`docs/audit/m8/recon-screens.md` §11.2), so what each code means is read off
/// the shape of `sub_4657B0`'s own branches: `2` puts a repeatable button into its pressed picture,
/// `3` clears it and RUNS the action, `4` lights it on approach, `10` puts it back. `5` appears
/// only in the `weapon_icon` arm, beside `2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetEvent {
    /// The left button went down over the widget.
    Press = 2,
    /// It came back up — this is the one that acts.
    Click = 3,
    /// The pointer arrived.
    Enter = 4,
    /// The second press kind, used by `weapon_icon` alone.
    AltPress = 5,
    /// The pointer left.
    Leave = 10,
}

/// ≙ `GameScreenController::onButton` (`sub_56DEE0`) and `onRepeat` (`sub_56DE20`), plus the three
/// arms `sub_4657B0` resolves by NAME rather than by index.
///
/// One enum for all three because they are one dispatch from the caller's side: a click landed on
/// the HUD and this is what the game must do about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HudAction {
    /// `k = 0`, `sub_56B490`/`sub_56B580` — run ⇄ stand.
    ToggleRun,
    /// `k = 1`, `sub_56B4E0`/`sub_56B580` — crouch ⇄ stand.
    ToggleCrouch,
    /// `k = 2`, `sub_56B700` — the sticky HACK bit, `GameForm+0x28 ^= 4`.
    ToggleHack,
    /// `k = 3`, `sub_56B7B0` — the sticky USE bit.
    ToggleUse,
    /// `k = 4`, `sub_56FF10`.
    ToggleEyes,
    /// `k = 5`, `sub_570080` — the same code the `Home` key runs.
    ToggleRoof,
    /// `k = 6`, `sub_56B2B0`.
    OpenJournal,
    /// `k = 7`, `*(controller+12) = 6` — the session state "the turn is over".
    EndTurn,
    /// `k = 8`, `sub_56B350`.
    OpenMenu,
    /// `k = 9`, `sub_56B670` — переключает липкий бит конусов обзора (`GameForm+40` бит 2).
    ///
    /// ⭐ KDR-95: этот бит — из КОНУСНОЙ подсистемы (белые контуры, `sub_547CC0(0, …)`), а
    /// не из слоёв тактических меток; порт моделирует бит полем, конусов пока нет —
    /// ничего не рисует (`GameScene::visibility_zones_sticky`'s doc).
    ToggleVisibility,
    /// `k = 10`, `sub_56B440`.
    SelectAutoshot,
    /// `k = 11`, `sub_56B530`.
    SelectSnapshot,
    /// `k = 12`, `sub_56B3F0`.
    SelectAimshot,
    /// `k = 13`, `sub_56B780` — ⚠️ **this button does NOT open the inventory.**
    ///
    /// [ВЫВ, F5] `sub_56B780` runs the same chain the `B` key runs
    /// (`docs/audit/recon-keyboard-bindings.md` §3.2): `sub_538050` (body → its storage),
    /// `sub_516C40` (getter of the storage's `+72`), `sub_51FC00(!value)` (setter + notification
    /// `0x1F`).
    ///
    /// ⚠️ **The two halves of that sentence carry different evidence.** That the `B` BRANCH runs
    /// exactly those calls and opens no screen is §3.1, disassembled [ДИЗ]. That `sub_56B780` —
    /// the button — is the same chain sits in §3.2, which is headed "Подтверждения из HUD [ВЫВ]",
    /// i.e. Hex-Rays pseudocode. The recon's own words there are "байт-в-байт", but the tag on the
    /// block is [ВЫВ], and this port does not promote it.
    ///
    /// What the flag DOES is pick where the body's ACTIVE item comes from — `sub_516A10`: `!= 1`
    /// reads slot `3` (the hands), `== 1` reads the cursor of
    /// `StrategyDetail::UsualFastAccessStrategy`, which walks group `8` (every slot but `0`).
    /// [ВЫВ] again — §3.2.
    ///
    /// ⛔ **The HUD has no inventory button at all.** `I` (DIK `0x17`, `sub_56B270` →
    /// `sub_550850`) is the one and only way into `InventoryScreen`.
    ToggleFastAccess,
    /// `j = 0`, `sub_56DE20(0)` → `sub_566AD0`.
    Reload,
    /// `j = 2` — [`REPEATS`]`[2]`, `down_arrow` — `sub_56EFF0(hero, 1)`: the PREVIOUS
    /// quick-access item. The `[` key is the same call.
    ///
    /// [ВЫВ, F5] `sub_56DE20` runs this arm only while the same `+72` flag reads `1`
    /// ([`HudAction::ToggleFastAccess`]), so with the hands as the item source both arrows are
    /// dead — which is why [`Hud::sync`] enables the two widgets off that flag and nothing else.
    /// The gate on the two KEYS is `docs/audit/recon-keyboard-bindings.md` §2.2 [ДИЗ]; the gate on
    /// the two WIDGETS is §3.2, and that whole section is Hex-Rays pseudocode [ВЫВ].
    PreviousItem,
    /// `j = 1` — [`REPEATS`]`[1]`, `up_arrow` — `sub_56EFF0(hero, 0)`: the NEXT quick-access item,
    /// under the same gate as [`HudAction::PreviousItem`]. The `]` key is the same call.
    NextItem,
    /// `weapon_icon`, `sub_56E1A0` — the description screen for the item in hand.
    DescribeWeapon,
    /// `message_up` (the UPPER zone of the right-hand column), then `message_control->SetState(2)`
    /// — `sub_4657B0` inline-`sub_464BA0`: the pane's extent target walks one half-step towards
    /// FULLY DRAWN. The same call serves `Num +` (`sub_56A420`, DIK `0x4E`).
    ExpandMessages,
    /// `message_down` (the LOWER zone), then `message_control->SetState(1)` — inline
    /// `sub_4647A0`: one half-step towards SUNK. The same call serves `Num −` (DIK `0x4A`).
    CollapseMessages,
    /// `message_scroll_up` on the pane's own left-hand column, then
    /// `message_scroll->SetState(2)` — `sub_465BD0` scrolls the textbox ONE line up (slot `+220`,
    /// step `1`; code `4` repeats it under a resting cursor).
    ScrollMessagesUp,
    /// `message_scroll_down`, then `message_scroll->SetState(1)` — one line down, the same way.
    ScrollMessagesDown,
    /// A person monitor was clicked: `sub_56E140(idx, mode)` with mode `1`.
    SelectSquadMember(usize),
    /// ⭐ Правка аудита §D п.22: ОТПУСКАНИЕ ПКМ над панелью бойца — `sub_4654D0` даёт код `2`
    /// (`dword_70DA64` = отпускание ПКМ), а `sub_56E0A0` case 2 открывает `sub_550850` —
    /// ИНВЕНТАРЬ ЭТОГО бойца, тот же экран, что клавиша `I` у выделенного. У `vehiclemonitor`
    /// (`sub_56E140`) случая 2 нет — там ПКМ ничего не делает, и этот экшен для него не
    /// рождается.
    OpenInventoryOf(usize),
}

/// Everything the running game has to say about the HUD in one frame — the inputs of
/// `sub_571B50` + `sub_571D00` + `sub_466B30` + `sub_4668F0` + `sub_4669B0` gathered into one
/// value, so this module needs to know nothing about [`crate::level::scene::GameScene`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HudState {
    /// `GameForm+0x30` — the selected body, or `None`, which is the whole `sub_56BEC0` reset path.
    pub selected: Option<SelectedBody>,
    /// One row per person monitor, at most [`MONITORS`] of them.
    pub monitors: Vec<MonitorRow>,
    /// `sub_5C3800` INVERTED, i.e. this port's [`crate::level::scene::GameScene::combat_mode`]:
    /// `true` while a hostile body is visible. Out of combat every shot price shows affordable,
    /// because out of combat nothing is billed (`sub_55E4B0`'s `|| v14 != 0`).
    pub in_combat: bool,
    /// The `roof` toggle, `sub_570080`'s own flag.
    pub roofs_hidden: bool,
    /// The `visibility` toggle, `sub_56B670`'s.
    pub visibility_shown: bool,
    /// The lines the message window shows, oldest first.
    pub messages: Vec<String>,
    /// ⭐ W5c: строки панелей `VehicleMonitor` — ЧЛЕНСТВО списком-состоянием
    /// `HackVehicleMgr` (событийный ростер сцены), а значения — живые, как у
    /// [`Self::monitors`]. Порядок = порядок добавления (порядок взлома).
    pub vehicles: Vec<VehicleRow>,
    /// ⭐ п.15: показания глобального тактового счётчика ≙ `dword_70D960` — топливо мигания
    /// `levelup` ([ПСК sub_467800]: переворот фазы, когда `dword_70D960 − штамп > 0.5`).
    /// Порт подаёт сюда [`crate::level::scene::GameScene::clock_seconds`] — свою модель того
    /// же аккумулятора (M2.6).
    pub clock_seconds: f32,
    /// ⭐ TD-L04 (2026-09-23): how far the pane is drawn out, in PIXELS of visible height —
    /// the three rest points of `GameScreen::MessageWindow`'s extent target (`0` sunk, `132`
    /// the half-step `sub_56E350` raises a sunk pane to, `265` the whole sheet). The pane's
    /// sheet is drawn clipped to this height and UNDER `GameScreen`'s own rows, so the
    /// right-hand `message_control` column and `metal2` stay on top of its edge.
    pub message_extent_px: i32,
}

/// The selected body, as the three refreshers read it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SelectedBody {
    /// `sub_515D60(person, 1..4)` — the wound counter of head, body, hands, legs IN THAT ORDER,
    /// which is the zone-code order, not the widget order.
    pub wounds: [i32; 4],
    /// `sub_516DF0`'s three answers, already packed: bit 0 electric, bit 1 shock, bit 2 flame.
    pub effects: u32,
    /// `*(graph+44) == 1`.
    pub running: bool,
    /// `*(graph+48) == 1`.
    pub crouching: bool,
    /// `sub_514A70` — `canRun`.
    pub can_run: bool,
    /// `sub_514AF0` — `canCrouch`.
    pub can_crouch: bool,
    /// `GameForm+0x28 & 1`.
    pub sticky_use: bool,
    /// `GameForm+0x28 & 4`.
    pub sticky_hack: bool,
    /// `sub_516C40` — the storage's `+72`, i.e. WHERE this body's active item comes from:
    /// `false` the hands (slot `3`), `true` the quick-access cursor over group `8`.
    ///
    /// [ВЫВ, F5] `GameFormDetail::QuickSlotSelector` (`sub_572D00`) reads exactly this and does two
    /// things with it: widget `13` shows PRESSED while the flag is non-zero, and the two arrow
    /// widgets (`1`/`2`) are enabled only while it is `1`. Both are reproduced in [`Hud::sync`].
    ///
    /// Named `backpack_open` until F5, which was wrong twice over: it opens nothing, and the
    /// backpack is not the group it selects.
    pub fast_access: bool,
    /// `sub_537FC0(item)` for the ACTIVE item: the `item_shader` stem [`ICON_PREFIX`] is joined
    /// to (see [`ICON_PREFIX`]'s own doc for why it is that column, not `item_model`). `None`
    /// with no active item, which is `sub_466B30(this, nullptr)` — icon hidden, `ammo_desc`
    /// blanked.
    ///
    /// ⭐ 2026-08-14: the ACTIVE item, i.e. `sub_516A10(storage, 0x7FF)` as
    /// `GameFormDetail::WeaponSelector` (`sub_5736C0`) asks it — not the item in the hands. While
    /// the quick-access flag is down the two are the same thing.
    pub weapon_icon: Option<String>,
    /// What `ammo_desc` says. Only the weapon arm of `WeaponSelector` has a cartridge to name.
    pub ammo_text: String,
    /// The price of one shot in each mode, `[aimed, snap, auto]` — `None` only in the burst slot of
    /// a weapon the autoshot BUTTON refuses (`qty_in_auto_shot <= 1`, ≙
    /// [`crate::logic::shot::burst_available`]): the price itself answers for any weapon
    /// ([`crate::logic::shot::mp_cost`]), the gate lives on the button.
    pub shot_costs: [Option<i32>; 3],
    /// Whether the ACTIVE item is a weapon — `WeaponSelector`'s `class == 1` arm (`sub_56F860`),
    /// the only one of the four that touches the three fire-mode buttons.
    ///
    /// ⛔ Not the same question as `weapon_icon.is_some()`, which this file asked until
    /// 2026-08-14: a grenade or a medikit under the quick-access cursor HAS an icon and must still
    /// leave `aimshot`/`snapshot`/`autoshot` grey.
    pub active_is_weapon: bool,
    /// Which of the three is selected, as an index into [`SHOT_COST_WIDGETS`].
    pub fire_mode: usize,
    /// The live balance every price is compared against.
    pub current_mp: i32,
    /// `sub_566AD0` — whether the `reload` button does anything.
    pub can_reload: bool,
}

/// One person monitor's contents — `sub_4669B0`'s record, minus the fields this port has nothing to
/// fill (the six-segment bar at `+8`/`+12` and the portrait state at `+28`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MonitorRow {
    /// This scene's own body index, so a click can name the body it selected.
    pub body: usize,
    pub health: i32,
    pub max_health: i32,
    pub movepoints: i32,
    pub max_movepoints: i32,
    /// Drawn with the `icon` static on its selected picture.
    pub selected: bool,
    /// `sys_name` of this fighter — used to build the portrait path.
    pub sys_name: String,
    /// Which of the three portrait variants to show.
    pub portrait: PortraitState,
    /// ⭐ KDR-144 ≙ бит 0 слова статуса записи (`sub_4682A0` развилки `0x468323..0x468355`):
    /// боец сидит в носителе — панель зажигает виджет `invehicle`
    /// (`pictures/interface/GameScreen/invehicle.tga`), и КЛИК по панели выделяет сидящего
    /// (единственный способ: с сетки он снят).
    pub in_vehicle: bool,
    /// ⭐ п.15 аудита (docs/archive/audit/2026-09-28-port-vs-original-audit.md §A9) ≙ бит 2
    /// слова статуса: у бойца есть нерозданные очки уровня — панель зажигает `levelup` и
    /// МИГАЕТ им (мигание — штамп `this+88` против `dword_70D960`, [ПСК sub_467800]).
    pub levelup: bool,
    /// ≙ бит 3 слова статуса: боец в панике — панель зажигает `inpanic`.
    pub in_panic: bool,
    /// ≙ бит 1 слова статуса: боец сейчас в движении — панель зажигает `inmovement`.
    pub in_movement: bool,
}

/// `sub_461C70` builds exactly six (`"vm0".."vm5"`, `this+88 .. this+135`, stride 8).
pub const MONITORS: usize = 6;

/// ⭐ п.15: период переворота фазы мигания `levelup` — [ПСК sub_467800]:
/// `if (*(float*)&dword_70D960 − штамп) > 0.5 → toggle`. Порт подаёт вместо счётчика кадров
/// свою модель того же аккумулятора — `clock_seconds` в секундах, так что полпериода = 0.5 с.
pub const LEVELUP_BLINK_PERIOD: f32 = 0.5;

/// ⭐ W5c: одна строка `VehicleMonitor` — содержимое, которое порт кладёт в панель пула
/// `vm0..vm5` для робота из списка взлома. Виджеты листа (`health`, `movepoints`, `icon`)
/// названы в `Scripts/interface/VehicleMonitor.txt`; писатель их текстов в оригинале не
/// снят ([ВЫВ], см. [`VEHICLE_MONITORS`]), порт заполняет живыми значениями тела — тем же
/// способом, каким `PersonMonitor::update` (`sub_4682A0`) кормит левые панели.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VehicleRow {
    /// Номер тела (`GameScene::entities`), оно же — ключ клика по строке.
    pub body: usize,
    /// Текст `health`: текущий пул живого тела (`sub_4666F0` пишет `itoa` живого пула).
    pub health: i32,
    /// Текст `movepoints`: живой баланс ОД (`sub_466820`); вне боя маскируется, как у
    /// монитора бойца ([`MP_MASKED`]) — [ВЫВ]: тексты vm-панели оригинал маскирует или
    /// нет, не снято; выбрана ветка монитора как родственная.
    pub movepoints: i32,
    /// Состояние `icon`-статика: два состояния, 1 = `car_push.tga`. ⚠️ Это «выделено
    /// сейчас» (как кадр 22×15 значка — `IconExtended::SetState` `sub_466690`: флаг →
    /// `sub_4BC060(1)`), НЕ «взломано»: не-взломанных в списке нет по построению.
    pub selected: bool,
}

/// ⭐ W5c: сколько панелей `VehicleMonitor` строит `sub_461C70` — тот же ctor строит их
/// циклом `sprintf("vm%d", i)` из ШЕСТИ (`lea esi, [edi+58h]`, `new(0x6C)` на итерацию,
/// ctor `sub_4637F0`, раскладка — литерал `off_6F20FC` → `"VehicleMonitor"`,
/// [ДИЗ 0x461E06..0x461E4F]). Каждая несёт 6 мест `place0..5` (2×3 внутри панели,
/// `sub_4637F0`), тексты `health`/`movepoints` и `icon`-статик с ДВУМЯ состояниями
/// (`static_states 2`; картинка состояния 1 — `car_push.tga`, состояния 0 — пустая:
/// фон панели `car.tga` виден сам по себе).
///
/// ⚠️ Утверждение отчёта `recon-vehicle-monitor.md` «экземпляр панели создаётся на каждого
/// робота» (там оно [ВЫВ]) опровергнуто: xref `sub_4637F0` — ЕДИНСТВЕННЫЙ и принадлежит
/// ctor'у `GameScreen`. Пул строится всегда, панели рождаются скрытыми (`byte+12 = 0` в
/// `sub_4637F0`), а список взломанных роботов ведёт `HackVehicleMgr` (`GameScreen+152`)
/// своими 22×15 значками (`sub_56C750` → `sub_463120` → `sub_462E50`). Кто занимает панели
/// пула и пишет их тексты — по всему образу НЕ НАЙДЕНО (строчные xrefs `health`/
/// `movepoints` других писателей в тракте `GameScreen` не имеют). Порт занимает панель №n
/// роботом №n списка взлома — [ВЫВ], и это же даёт кликабельную строку панели.
pub const VEHICLE_MONITORS: usize = 6;

/// Which of the three portrait variants a person monitor shows.
///
/// The codes are the values of field `a2[1]` of the monitor record in `sub_4682A0`.  The suffixes
/// are read from the image at pointers `off_6F2100` (`_gray`) and `off_6F2104` (`_dead`).
///
/// ⭐ Раунд 9: селектор кода `0` ПРОЧИТАН — это «жив, но не выделен». [ДИЗ] развилка `0x4683FB`;
/// состояние пишет `Icon::setPortrait` (`0x4668C0`) по событию `0x0B` от `ActiveContext::SetActive`
/// (`0x51F950`), которое поднимают `Selector` (`sub_572F80`) и `Deselector` (`sub_571F50`).
/// Разбор — `docs/audit/recon-portrait-desaturation.md`. Прежняя редакция этой строки утверждала,
/// что «селектор кода 0 в оригинале не прочитан», и из-за неё порт не производил `Gray` ни разу.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PortraitState {
    Gray = 0,
    #[default]
    Normal = 1,
    Dead = 2,
}

/// The gap between two stacked monitors — `i * (region.bottom - region.top + 2)` in `sub_461C70`.
const MONITOR_GAP: i32 = 2;

/// A hit somewhere on the HUD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HudHit {
    /// A widget of `GameScreen` itself.
    Widget(String),
    /// The i-th person monitor.
    Monitor(usize),
    /// ⭐ W5c: i-я панель `VehicleMonitor` — строка взломанного робота №i списка
    /// (`hack_vehicle_roster`); клик/двойной клик идут по словарю значка техники
    /// (`sub_465730`: код 2 → выделить, код 8 → камера).
    VehicleMonitor(usize),
    /// Anywhere on the message window.
    MessageWindow,
}

/// ⭐ `GameScreen` and the panels it owns.
///
/// The four `.txt` files are separate screens in the original too — `sub_461C70` news a
/// `MessageWindow` (`0x74` bytes), six `PersonIconMgr::Monitor` (`0x6C`) and one `VehicleMonitor`
/// (`0x48`), and every one of them is a `Dialog` with its own 43 slots.
pub struct Hud {
    /// `Scripts/interface/GameScreen.txt`.
    pub screen: Screen,
    /// Six copies of `PersonMonitor.txt`, stacked down the left edge.
    pub monitors: Vec<Screen>,
    /// ⭐ W5c: шесть копий `VehicleMonitor.txt` — пул `vm0..vm5` [ДИЗ 0x461E06..0x461E4F],
    /// занятые первыми [`VEHICLE_MONITORS`] роботами событийного списка взлома
    /// (`HackVehicleMgr`, см. [`HudState::vehicles`]). Пустой вектор — лист не читается,
    /// панелей нет (и клика по ним тоже).
    pub vehicle_monitors: Vec<Screen>,
    /// `MessageWindow.txt`. Visible only while it has something to say — the original's own
    /// `message_control` arrow appears with it. The sheet SLIDES: the drawer's current height
    /// ([`Self::message_extent_px`]) shifts the sheet DOWN, so its top part stays glued to the
    /// BOTTOM of the screen and grows upwards — the original's own `sub_467620` behaviour.
    pub message_window: Screen,
    /// The pane's `message_box`, drawn WITHOUT the slide and pinned to the box's bottom.
    ///
    /// ⭐ TD-L04 (2026-09-23, live-run fix): the original re-regions the textbox every
    /// animation frame (`sub_467620`'s `vtable+204` call) instead of sliding it with the sheet —
    /// its lines stay at the bottom of the visible pane while the background rides down. A
    /// second one-widget sheet is this port's shape for that: the pane's own `message_box` is
    /// hidden on its sheet and this clone, its vertical align flipped to `bottom` (the
    /// textbox's own scroll-to-end, `sub_464590` code `3`), is drawn unshifted under the same
    /// clip.
    pub message_text: Screen,
    /// How many of [`Self::monitors`] carry a body this frame.
    live_monitors: usize,
    /// ⭐ W5c: сколько панелей [`Self::vehicle_monitors`] заняты строками взлома.
    live_vehicle_monitors: usize,
    /// Whether the message window is up.
    message_visible: bool,
    /// ⭐ TD-L04 (2026-09-23): how far the pane is drawn out — `HudState::message_extent_px`,
    /// the visible height of the pane's sheet.
    message_extent_px: i32,
    /// The device size [`Self::layout`] last saw, which is what places the panels.
    size: (i32, i32),
    /// ⭐ п.15: флаг мигающей лампы `levelup` n-й панели — ≙ байт `PersonMonitor+84`
    /// ([ПСК sub_4682A0]: ставится битом 2 слова статуса, гасится битом же).
    levelup_lamp: [bool; MONITORS],
    /// ⭐ п.15: текущая фаза мигания (видима ли лампа) — ≙ видимость виджета, которую
    /// переворачивает тик монитора.
    levelup_phase: [bool; MONITORS],
    /// ⭐ п.15: штамп последнего переворота — ≙ `PersonMonitor+88`, против глобального
    /// `dword_70D960` ([ПСК sub_467800]: переворот, когда прошло больше `0.5`).
    levelup_stamp: [f32; MONITORS],
}

/// The pane's whole sheet is `230,215,630,480` — `265` px tall in the shipped 640×480 logic.
/// Hidden under half of that is the drawer's clamp (`f21` fully drawn / `f22` sunk) and its
/// half-step; this port restates them as pixels for the slide and the clip.
pub const MESSAGE_SHEET_HEIGHT: i32 = 265;

/// Build the logical asset path for a person-monitor portrait.
///
/// Path template: `"pictures/interface/portraits/" + sys_name + suffix + ".tga"`.
/// An empty `sys_name` yields an empty string — nothing to load.
#[must_use]
pub fn portrait_path(sys_name: &str, state: PortraitState) -> String {
    if sys_name.is_empty() {
        return String::new();
    }
    let suffix = match state {
        PortraitState::Gray => "_gray",
        PortraitState::Normal => "",
        PortraitState::Dead => "_dead",
    };
    format!("pictures/interface/portraits/{sys_name}{suffix}.tga")
}

/// ⭐ 2026-08-20: портрет ЛИСТА ПЕРСОНАЖА — большой, не монитора.
///
/// [ДИЗ] `sub_46E0B0` (`0x46E0B0`) строит путь как `off_6F25F8 + sys_name + off_6F25FC` и отдаёт
/// его виджету `hero_portrait` (`0x46E1C3 push dword ptr [0x6f25fc]`). Указатели в образе:
/// `[0x6F25F8] -> 0x685060 "Pictures/Interface/Portraits/"`, `[0x6F25FC] -> 0x6864B4 "_big.tga"`.
/// [ДАН] Подтверждено поставкой: 37 файлов `*_big.tga` по 64.9 КБ против 4.8 КБ у мониторных.
///
/// ⛔ Это НЕ [`portrait_path`] с четвёртым состоянием: у монитора три состояния одного размера, а
/// `_big` — другой размер и другой потребитель (`InventoryScreen`), и смешивать их в одном
/// перечислении значило бы предложить монитору состояние, которого у него нет.
#[must_use]
pub fn hero_portrait_path(sys_name: &str) -> String {
    if sys_name.is_empty() {
        return String::new();
    }
    format!("pictures/interface/portraits/{sys_name}_big.tga")
}

impl Hud {
    /// ≙ `GameScreen::GameScreen` (`sub_461C70`, `0x461C70`): take the parsed sheets and wire the
    /// panels the constructor news.
    ///
    /// The original also creates ten anonymous overlay widgets (cursors, the drag layer) and the
    /// two icon managers; none of them is a `.txt` row and none is reached by anything this port
    /// runs yet, so they are absent rather than stubbed.
    #[must_use]
    pub fn new(
        screen: Screen,
        monitor: &Screen,
        mut message_window: Screen,
        vehicle_monitor: Option<&Screen>,
    ) -> Hud {
        // The pane's own `message_box` never draws with the sheet — the textbox is re-regioned
        // every frame in the original, so it stays put while the background slides. Hide it on
        // the sheet and build the one-widget overlay it is drawn through instead.
        let mut message_text = message_window.clone();
        message_text.widgets.clear();
        // The overlay draws TEXT ONLY — the backdrop stays with the sliding sheet, and a
        // second copy of it here would paint over the slide.
        message_text.image = None;
        if let Some(widget) = message_window.widget_mut("message_box") {
            let mut overlay = widget.clone();
            if let Body::TextBox(text_box) = &mut overlay.body {
                // `sub_464590` pins the textbox's scroll to its end on every post — the
                // bottom-anchored layout is what that looks like for fewer lines than fit.
                text_box.style.align = crate::logic::interface::Align::parse("left|bottom");
            }
            message_text.widgets.push(overlay);
            widget.visible = false;
        }
        Hud {
            screen,
            monitors: (0..MONITORS).map(|_| monitor.clone()).collect(),
            // ⭐ W5c: пул `vm0..vm5` — шесть копий `VehicleMonitor.txt`. Лист — right_top
            // (`485,0,639,66`), панели рисуются столбиком вниз от правого верхнего угла.
            vehicle_monitors: vehicle_monitor
                .map(|sheet| (0..VEHICLE_MONITORS).map(|_| sheet.clone()).collect())
                .unwrap_or_default(),
            message_window,
            message_text,
            live_monitors: 0,
            live_vehicle_monitors: 0,
            message_visible: false,
            message_extent_px: 0,
            levelup_lamp: [false; MONITORS],
            levelup_phase: [false; MONITORS],
            levelup_stamp: [0.0; MONITORS],
            size: (
                crate::logic::interface::BASE_WIDTH,
                crate::logic::interface::BASE_HEIGHT,
            ),
        }
    }

    /// ⭐ ≙ `Dialog::ApplyAnchors` (slot 40, `sub_45CC10`) on `GameScreen`, plus the placement of
    /// the three nested panels: everything that depends on the CURRENT video mode and nothing else.
    ///
    /// Call it before [`Self::hit_test`] or [`Self::draw`]; the applier underneath is incremental
    /// (its first instruction is "if the delta is zero, return"), so calling it every frame is
    /// free and a resize can never be missed.
    pub fn layout(&mut self, width: i32, height: i32) {
        crate::logic::screens::apply_anchors(&mut self.screen, width, height);
        self.size = (width, height);
    }

    /// Where the i-th monitor's top-left sits, relative to the panel's own sheet — `sub_461C70`'s
    /// `i * (region.h + 2)`.
    #[must_use]
    pub fn monitor_offset(&self, index: usize) -> (i32, i32) {
        let height = self
            .monitors
            .first()
            .map_or(0, |monitor| monitor.sheet.height());
        (0, index as i32 * (height + MONITOR_GAP))
    }

    /// ⭐ Блок G: абсолютный `rect.top` первой СВОБОДНОЙ панели стопки мониторов — единственное,
    /// что `sub_468060` (`0x468060`) берёт у HUD, чтобы узнать, докуда вверх может расти колонка
    /// иконок врагов ([`crate::level::enemy_icons::EnemyGrid`]).
    ///
    /// Массив `GameScreen+0x58` — шесть пар `{Widget*, bool used}` с шагом 8, и скан ищет первую,
    /// у которой флаг снят. В порте «занято» = [`Self::live_monitors`], поэтому первая свободная
    /// — панель с этим номером; когда заняты все шесть, отдаётся позиция сразу за последней (на
    /// шипнутых данных это `348`, и зажим `0x15e` = 350 её накрывает).
    #[must_use]
    pub fn free_panel_top(&self) -> i32 {
        let (width, height) = self.size;
        let link = self.monitors.first().map_or(Link::LeftTop, Hud::panel_link);
        let (_, py) = Hud::panel_offset(link, width, height);
        let (_, sy) = self.monitor_offset(self.live_monitors.min(MONITORS));
        let top = self
            .monitors
            .first()
            .map_or(0, |monitor| monitor.sheet.bounds().1);
        py + sy + top
    }

    /// ⭐ Блок G: абсолютный правый край панели мониторов — от него `sub_4681A0` (`0x4681A0`)
    /// отмеряет `+50` до начала ряда иконок взламываемой техники
    /// ([`crate::level::enemy_icons::HackGrid`]).
    #[must_use]
    pub fn monitor_panel_right(&self) -> i32 {
        let (width, height) = self.size;
        let Some(monitor) = self.monitors.first() else {
            return 0;
        };
        let (px, _) = Hud::panel_offset(Hud::panel_link(monitor), width, height);
        px + monitor.sheet.bounds().2
    }

    /// Where a nested panel lands at this window size.
    ///
    /// The panel is placed by the same five corner rules `Dialog::ApplyAnchors` (`sub_45CC10`)
    /// applies to a widget, read off the `link` its own rows carry — `PersonMonitor.txt` is
    /// `left_top` throughout, `MessageWindow.txt` `right_bottom`, `VehicleMonitor.txt`
    /// `right_top`.
    ///
    /// ⭐ **L1 (2026-08-19) закрыл это как факт — раньше здесь стояло «ЭТО ЧТЕНИЕ ПОРТА».**
    /// `[ДИЗ]` `sub_461C70` регистрирует каждую панель одним вызовом `sub_45CDC0(this, панель,
    /// код)` — `WeaponIcon` `2`, `MessageWindow` `4`, шесть `VehicleMonitor` `3`, — а слот 40
    /// (`sub_45CC10`) зовётся ТОЛЬКО на листе-хозяине: четыре прямых вызывающих во всём образе —
    /// `sub_461C70` и конструкторы трёх меню оболочки. То есть вложенный лист двигается ЦЕЛИКОМ по
    /// одной метке, ровно как здесь, и его собственные строки не переякориваются никогда.
    /// Разбор — `docs/audit/recon-l1-l2b-dialog-window-and-voice.md` §1.
    /// Метку `center` того же механизма реализует
    /// [`crate::logic::screens::center_child_screen`].
    #[must_use]
    fn panel_offset(link: Link, width: i32, height: i32) -> (i32, i32) {
        let (dx, dy) = (
            width - crate::logic::interface::BASE_WIDTH,
            height - crate::logic::interface::BASE_HEIGHT,
        );
        match link {
            Link::None | Link::LeftTop => (0, 0),
            Link::LeftBottom => (0, dy),
            Link::RightTop => (dx, 0),
            Link::RightBottom => (dx, dy),
            Link::Center => (dx / 2, dy / 2),
        }
    }

    /// The anchor every row of a panel agrees on, or [`Link::LeftTop`] when they do not.
    #[must_use]
    fn panel_link(screen: &Screen) -> Link {
        let mut link = Link::LeftTop;
        for widget in &screen.widgets {
            if widget.link != Link::None {
                link = widget.link;
                break;
            }
        }
        link
    }

    /// ≙ `Static::SetState` on a widget of `GameScreen`, by name — the shape every one of the
    /// original's setters takes (`sub_48A730(this, "head")` then `sub_4BC060(state)`).
    fn set_state(&mut self, name: &str, state: usize) {
        if let Some(widget) = self.screen.widget_mut(name) {
            set_static_state(widget, state);
        }
    }

    /// The same `SetState`, on a widget of the message pane's own `MessageWindow` sheet —
    /// `sub_465BD0` lights the pane's own left-hand `message_scroll` column through
    /// `sub_48A730(this, "message_scroll")` + `sub_4BC060(state)` on the pane, not on
    /// `GameScreen`.
    fn set_message_state(&mut self, name: &str, state: usize) {
        if let Some(widget) = self.message_window.widget_mut(name) {
            set_static_state(widget, state);
        }
    }

    /// ≙ `GameScreen::setBodyState` (`sub_466550`, `0x466550`): four body parts, then the status
    /// mask unpacked one bit at a time.
    ///
    /// `state[0..4]` are head, body, hands, legs; `state[4]` is the mask (`& 1` electric, `& 2`
    /// shock, `& 4` flame). A state past the widget's picture count is refused by
    /// [`crate::logic::screens::set_static_state`], which is what makes the counter's own state `4`
    /// a no-op — see the module doc.
    pub fn set_body_state(&mut self, state: [i32; 5]) {
        for (name, value) in ["head", "body", "hands", "legs"].into_iter().zip(state) {
            self.set_state(name, value.max(0) as usize);
        }
        let mask = state[4];
        self.set_state("electric", usize::from(mask & 1 != 0));
        self.set_state("shock", usize::from(mask & 2 != 0));
        self.set_state("flame", usize::from(mask & 4 != 0));
    }

    /// ≙ `GameScreen::setToggle` (`sub_466610`, `0x466610`): `hot[k]` visible ⇒
    /// `base[k]->SetState(on)`.
    ///
    /// See the module doc for why the SetState goes to `base[k]` — this is one of the two
    /// corrections to the recon report, and both receivers are disassembled.
    pub fn set_toggle(&mut self, button: usize, on: bool) {
        let Some(&(base, hot)) = BUTTONS.get(button) else {
            return;
        };
        if !self.screen.widget(hot).is_some_and(|widget| widget.visible) {
            return;
        }
        self.set_state(base, usize::from(on));
    }

    /// ≙ `GameScreen::getToggle` (`sub_4649D0`, `0x4649D0`): `base[k]`'s current picture index,
    /// straight out of the `Static`'s `+76`.
    #[must_use]
    pub fn toggle(&self, button: usize) -> usize {
        let Some(&(base, _)) = BUTTONS.get(button) else {
            return 0;
        };
        match self.screen.widget(base).map(|widget| &widget.body) {
            Some(Body::Static(art)) => art.state,
            _ => 0,
        }
    }

    /// ≙ `sub_464830` (`0x464830`): `base[k]->SetState(on ? 0 : 2)` and `hot[k]->SetEnabled(on)`.
    ///
    /// State `0` is the EMPTY column of the shipped data, which is deliberate: an enabled but
    /// inactive button shows the icon engraved into `metal.tga` and nothing of its own.
    pub fn set_button_enabled(&mut self, button: usize, on: bool) {
        let Some(&(base, hot)) = BUTTONS.get(button) else {
            return;
        };
        self.set_state(base, if on { 0 } else { 2 });
        if let Some(widget) = self.screen.widget_mut(hot) {
            widget.enabled = on;
        }
    }

    /// ≙ `sub_4647E0` (`0x4647E0`): the same two writes for one of the three repeatable buttons,
    /// which the constructor keeps in their own `+276 + 4j` block rather than in the pairs.
    pub fn set_repeat_enabled(&mut self, repeat: usize, on: bool) {
        let Some(&name) = REPEATS.get(repeat) else {
            return;
        };
        self.set_state(name, if on { 0 } else { 2 });
        if let Some(widget) = self.screen.widget_mut(name) {
            widget.enabled = on;
        }
    }

    /// ≙ `GameScreen::setWeapon` (`sub_466B30`, `0x466B30`).
    ///
    /// With an item in hand the icon's picture is `"pictures/interface/inventory/" + stem + ".tga"`
    /// and the widget's region shrinks to the picture's own size, CENTRED in the authored box
    /// (`v24 = x + (right - w - x) / 2`, then `sub_4BA8C0`). With `nullptr` — empty hands — the icon
    /// is hidden and `ammo_desc` is set to `byte_6820FC`, the engine's shared empty string.
    ///
    /// The centring needs the picture's size, which only the draw side knows, so it is done there
    /// ([`Self::draw`]); what this records is the picture and the text.
    pub fn set_weapon(&mut self, stem: Option<&str>, ammo: &str) {
        let picture = stem.map(|stem| format!("{ICON_PREFIX}{stem}.tga"));
        if let Some(widget) = self.screen.widget_mut("weapon_icon") {
            set_visible(widget, picture.is_some());
            widget.image = picture;
        }
        if let Some(widget) = self.screen.widget_mut("ammo_desc") {
            if let Body::Text(style) = &mut widget.body {
                style.text = ammo.to_owned();
            }
        }
    }

    /// ≙ `sub_4668F0` (`0x4668F0`): the three per-mode prices, each with the colour `sub_55E4B0`
    /// picked for it.
    pub fn set_shot_costs(&mut self, costs: [(String, u32); 3]) {
        for (name, (text, color)) in SHOT_COST_WIDGETS.into_iter().zip(costs) {
            if let Some(widget) = self.screen.widget_mut(name) {
                if let Body::Text(style) = &mut widget.body {
                    style.text = text;
                    style.color = color;
                }
            }
        }
    }

    /// ≙ `sub_4669B0` (`0x4669B0`) + `sub_466820` + `sub_4666F0`: one person monitor's visibility,
    /// its two number pairs and its portrait state.
    ///
    /// The old `set_static_state(widget, usize::from(row.selected))` on `icon` was a guaranteed
    /// no-op: `icon` has zero pictures in `PersonMonitor.txt`, and "selected" is drawn elsewhere.
    ///
    /// ⭐ `in_combat` — тот самый кеш `byte [ebp-0xd]` из `sub_4682A0`: вне боя ОБА поля очков
    /// действия показывают [`MP_MASKED`], а не число. Здоровье режима не знает (см. [`MP_MASKED`]).
    /// Параметр, а не поле [`MonitorRow`], потому что в оригинале режим тоже не свойство строки: он
    /// опрашивается один раз на весь проход обновления.
    /// ⭐ п.15: `clock` — показания `dword_70D960` для мигания `levelup`.
    pub fn set_monitor(
        &mut self,
        index: usize,
        row: Option<&MonitorRow>,
        in_combat: bool,
        clock: f32,
    ) {
        let Some(monitor) = self.monitors.get_mut(index) else {
            return;
        };
        let Some(row) = row else {
            // `sub_4669B0` drives visibility off `*(record+4)`; with no body there is no record.
            for widget in &mut monitor.widgets {
                set_visible(widget, false);
            }
            return;
        };
        for widget in &mut monitor.widgets {
            set_visible(widget, true);
        }
        // ⛔ Здоровье — БЕЗУСЛОВНО число: ветки `health`/`maxhealth` в `sub_4682A0` про режим боя
        // не спрашивают вовсе.
        let health = [("health", row.health), ("maxhealth", row.max_health)];
        // ...а очки действия вне боя маскируются обе — см. [`MP_MASKED`].
        let movement = [
            ("movepoints", row.movepoints),
            ("maxmovepoints", row.max_movepoints),
        ];
        for (name, value) in health {
            if let Some(widget) = monitor.widget_mut(name) {
                if let Body::Text(style) = &mut widget.body {
                    // `itoa(value, buf, 10)` -- base ten, no padding, minus sign and all.
                    style.text = value.to_string();
                }
            }
        }
        for (name, value) in movement {
            if let Some(widget) = monitor.widget_mut(name) {
                if let Body::Text(style) = &mut widget.body {
                    style.text = if in_combat {
                        value.to_string()
                    } else {
                        MP_MASKED.to_owned()
                    };
                }
            }
        }
        // Bit 1 of the record mask in `sub_4682A0`: the original places a ready picture through
        // slot 19 of the widget; `icon` in `PersonMonitor.txt` has `static_states = 0`, so there
        // is exactly one picture and no state cycling.
        if let Some(widget) = monitor.widget_mut("icon") {
            let path = portrait_path(&row.sys_name, row.portrait);
            if let Body::Static(art) = &mut widget.body {
                // ⚠️ No portrait clears the PICTURE, it does not hide the widget. `sub_4682A0`
                // never touches `icon`'s visibility, and hiding it here cost the monitor its click
                // area: `icon`'s `16,11,50,45` is most of a `0,0,108,56` panel, and
                // `Screen::hit_test` only answers for a visible widget -- so a portrait-less
                // monitor stopped being selectable at all.
                //
                // Compare-and-store, so this stays what [`Self::sync`]'s doc promises it is: a
                // once-a-frame call that allocates nothing when nothing changed.
                if art.images.first().map(String::as_str) != Some(path.as_str()) {
                    art.images = if path.is_empty() {
                        Vec::new()
                    } else {
                        vec![path]
                    };
                }
                art.state = 0;
            }
        }
        // The overlays this port has nothing to drive stay down rather than showing at random.
        // ⭐ KDR-144: `invehicle` — исключение: сидящий в носителе боец зажигает его
        // (`sub_4682A0`, бит 0 статуса; разведка
        // `docs/audit/2026-09-09-kdr144-vehicle-selection-visual.md` §4).
        // ⭐ п.15 (§A9): биты 1/2/3 слова статуса — `inmovement`/`levelup`/`inpanic`
        // ([ПСК sub_4682A0]: `visible(бит)`, а у `levelup` ещё флаг панели `+84` и штамп
        // `+88 = dword_70D960`; [ПСК sub_467800]: тик монитора переворачивает видимость, когда
        // `dword_70D960 − штамп > 0.5`). `heartbeat` остаётся погашен — его драйвера
        // (пульсирующая пульс-кнопка) у порта нет.
        for name in ["heartbeat", "heartbeatmask"] {
            if let Some(widget) = monitor.widget_mut(name) {
                set_visible(widget, false);
            }
        }
        if let Some(widget) = monitor.widget_mut("inmovement") {
            set_visible(widget, row.in_movement);
        }
        if let Some(widget) = monitor.widget_mut("inpanic") {
            set_visible(widget, row.in_panic);
        }
        if let Some(widget) = monitor.widget_mut("levelup") {
            if row.levelup {
                if !self.levelup_lamp[index] {
                    // ≙ sub_4682A0: бит пришёл — зажечь и поставить штамп.
                    self.levelup_lamp[index] = true;
                    self.levelup_phase[index] = true;
                    self.levelup_stamp[index] = clock;
                } else if clock - self.levelup_stamp[index] > LEVELUP_BLINK_PERIOD {
                    // ≙ sub_467800: полпериода прошло — перевернуть фазу, переставить штамп.
                    self.levelup_phase[index] = !self.levelup_phase[index];
                    self.levelup_stamp[index] = clock;
                }
                set_visible(widget, self.levelup_phase[index]);
            } else {
                self.levelup_lamp[index] = false;
                set_visible(widget, false);
            }
        }
        if let Some(widget) = monitor.widget_mut("invehicle") {
            set_visible(widget, row.in_vehicle);
        }
    }

    /// ⭐ W5c: одна панель пула `vm0..vm5` против одной строки списка взлома. Видна ТЕ,
    /// у которой есть строка ([`HudState::vehicles`]); занятость панелей — как у
    /// [`Self::monitors`]: «занято» = `live_vehicle_monitors`.
    ///
    /// Тексты — живые значения тела; MP вне боя маскируется веткой монитора ([`MP_MASKED`]).
    /// `icon` — `SetState(selected)`: состояние 1 зажигает `car_push.tga` — тот же признак
    /// «выделено сейчас», что кадр 22×15 значка (`IconExtended::SetState` `sub_466690`).
    pub fn set_vehicle_monitor(&mut self, index: usize, row: Option<&VehicleRow>, in_combat: bool) {
        let Some(panel) = self.vehicle_monitors.get_mut(index) else {
            return;
        };
        let Some(row) = row else {
            for widget in &mut panel.widgets {
                set_visible(widget, false);
            }
            return;
        };
        for widget in &mut panel.widgets {
            set_visible(widget, true);
        }
        for (name, value) in [("health", row.health), ("movepoints", row.movepoints)] {
            if let Some(widget) = panel.widget_mut(name) {
                if let Body::Text(style) = &mut widget.body {
                    style.text = if name == "movepoints" && !in_combat {
                        MP_MASKED.to_owned()
                    } else {
                        value.to_string()
                    };
                }
            }
        }
        if let Some(widget) = panel.widget_mut("icon") {
            set_static_state(widget, usize::from(row.selected));
        }
    }

    /// Где верхний левый угол n-й панели `VehicleMonitor` относительно её листа:
    /// столбик вниз от правого верхнего угла с тем же зазором `+2`, каким `sub_463640`
    /// складывает стопку `pm0..pm5` (`i * (region.h + 2)`). Раскладка НЕскольких vm-панелей
    /// в оригинале не снята ([ВЫВ]: все шесть создаются на одном якоре `right_top` и
    /// чем рассованы — не найдено); выбран родственный узор той же ctor-эпохи.
    fn vehicle_monitor_offset(&self, index: usize) -> (i32, i32) {
        let height = self
            .vehicle_monitors
            .first()
            .map_or(0, |panel| panel.sheet.height());
        (0, index as i32 * (height + MONITOR_GAP))
    }

    /// ⭐ The whole HUD against one frame of game state — `sub_571B50` + `sub_571D00` +
    /// `sub_466B30` + `sub_4668F0` on the selected path, `sub_56BEC0` + `sub_567990` on the empty
    /// one.
    ///
    /// Cheap enough to call every frame: every write underneath is a compare-and-store.
    pub fn sync(&mut self, state: &HudState) {
        self.live_monitors = state.monitors.len().min(MONITORS);
        for index in 0..MONITORS {
            self.set_monitor(
                index,
                state.monitors.get(index),
                state.in_combat,
                state.clock_seconds,
            );
        }
        // ⭐ W5c: панели `vm0..vm5` — первыми строками списка взлома.
        self.live_vehicle_monitors = state.vehicles.len().min(VEHICLE_MONITORS);
        for index in 0..VEHICLE_MONITORS {
            self.set_vehicle_monitor(index, state.vehicles.get(index), state.in_combat);
        }
        // ⭐ TD-L04: the pane is up while it has lines AND is drawn out at all — the original's
        // sunk pane is off screen (its sheet rides below the window edge, `sub_467620`).
        self.message_visible = !state.messages.is_empty() && state.message_extent_px > 0;
        self.message_extent_px = state.message_extent_px;
        self.set_messages(&state.messages);

        // `sub_570080`/`sub_56B670` keep their own flags and are refreshed whatever is selected.
        self.set_toggle(5, state.roofs_hidden);
        self.set_toggle(9, state.visibility_shown);

        let Some(body) = state.selected.as_ref() else {
            // ≙ `sub_56BEC0`: every toggle off, the four action buttons disabled, the body cleared.
            for button in [0, 1, 3, 8, 5, 7] {
                self.set_toggle(button, false);
            }
            for button in [3, 2, 1, 0, 12, 11, 10, 13] {
                self.set_button_enabled(button, false);
            }
            // ≙ `sub_567990`: the three repeatables off, no weapon, no prices.
            for repeat in 0..REPEATS.len() {
                self.set_repeat_enabled(repeat, false);
            }
            self.set_weapon(None, "");
            self.set_shot_costs([
                (String::new(), COST_AFFORDABLE),
                (String::new(), COST_AFFORDABLE),
                (String::new(), COST_AFFORDABLE),
            ]);
            self.set_body_state([0; 5]);
            return;
        };

        // ≙ `sub_571B50`.
        self.set_body_state(body_state(body.wounds, body.effects));
        // ≙ `sub_571D00`, in its own order — which is load-bearing and counter-intuitive.
        //
        // ⚠️ The four enables run BEFORE the four toggles, and a toggle writes state `0` or `1`
        // over whatever the enable put there. So on the SELECT path the grey `_gray` picture of a
        // `run`/`sit` the body cannot use is immediately overwritten and never shows. That is the
        // original's own ordering (`0x571D00`: `sub_464830` ×4, then `sub_466610` ×4), and
        // `sub_56BEC0` proves it is not a misreading — the DESELECT path runs the two in the
        // opposite order, toggles first and enables last, and there the grey is what stays up.
        self.set_button_enabled(3, true);
        self.set_button_enabled(2, true);
        self.set_button_enabled(1, body.can_crouch);
        self.set_button_enabled(0, body.can_run);
        self.set_toggle(1, body.crouching);
        self.set_toggle(0, body.running);
        self.set_toggle(3, body.sticky_use);
        self.set_toggle(2, body.sticky_hack);
        self.set_button_enabled(13, true);
        self.set_toggle(13, body.fast_access);
        // The three fire-mode buttons are enabled exactly while there is a weapon that HAS the
        // mode. Enable and toggle are applied one button at a time and in that order, because the
        // toggle overwrites the enable's own picture (see the note on `sub_571D00`'s order below):
        // a mode the weapon cannot fire must be left on the grey `_p` picture the enable put
        // there, which is what `sub_567990` produces for an unarmed body.
        // 2026-08-14: the gate is "the active item is a WEAPON" (`sub_56F860`'s own arm), not "the
        // icon shows something" -- the icon shows a grenade just as readily.
        for (index, button) in [12, 11, 10].into_iter().enumerate() {
            let available = body.active_is_weapon && body.shot_costs[index].is_some();
            self.set_button_enabled(button, available);
            if available {
                self.set_toggle(button, body.fire_mode == index);
            }
        }
        self.set_repeat_enabled(0, body.can_reload);
        // F5: the two arrows follow `sub_572D00`'s own gate — the storage's `+72` read as `== 1`,
        // NOT "is the body armed", which is what this port asserted before F5 and no recon backs.
        // `sub_56DE20` refuses both arms under the same test, so an enabled-but-dead arrow was the
        // only thing the old reading could produce.
        self.set_repeat_enabled(1, body.fast_access);
        self.set_repeat_enabled(2, body.fast_access);
        self.set_weapon(body.weapon_icon.as_deref(), &body.ammo_text);
        self.set_shot_costs(shot_cost_texts(
            body.shot_costs,
            body.current_mp,
            state.in_combat,
        ));
    }

    /// The message window's `message_box`, newest lines last — ≙ what `sub_56E350` accumulates in
    /// the original's own `textbox`. Written into the UNSLID overlay sheet ([`Self::message_text`]),
    /// which pins the lines to the box's bottom.
    fn set_messages(&mut self, lines: &[String]) {
        if let Some(widget) = self.message_text.widget_mut("message_box") {
            if let Body::TextBox(text_box) = &mut widget.body {
                text_box.style.text = lines.join("\n");
            }
        }
        // `message_control` is the extent column beside the pane; it belongs to `GameScreen`,
        // not to the window, and `sub_4657B0` is the only thing that lights it.
        if lines.is_empty() {
            self.set_state("message_control", 0);
        }
    }

    /// ≙ `GameScreen::onStaticEvent`, slot 42 (`sub_4657B0`, `0x4657B0`): what a click on a named
    /// widget means.
    ///
    /// The three blocks are the original's, in its order — the fourteen pairs by INDEX first, then
    /// the three repeatables (which also repaint themselves), then the three arms resolved by name.
    /// Anything else answers `None`, which is the function falling off its end.
    /// ≙ `sub_4BB100`'s `child.visible && child.enabled` gate: may this widget take the mouse and
    /// therefore raise an event at all?
    #[must_use]
    pub fn accepts_input(&self, name: &str) -> bool {
        self.screen
            .widget(name)
            .is_some_and(|widget| widget.visible && widget.enabled)
    }

    /// [`Self::on_static_event`] behind that gate — what a caller holding a [`HudHit::Widget`]
    /// wants.
    pub fn act(&mut self, name: &str, event: WidgetEvent) -> Option<HudAction> {
        if !self.accepts_input(name) {
            return None;
        }
        self.on_static_event(name, event)
    }

    pub fn on_static_event(&mut self, name: &str, event: WidgetEvent) -> Option<HudAction> {
        if let Some(button) = BUTTONS
            .iter()
            .position(|&(_, hot)| hot == name)
            .or_else(|| BUTTONS.iter().position(|&(base, _)| base == name))
        {
            if event == WidgetEvent::Press {
                return button_action(button);
            }
            return None;
        }
        if let Some(repeat) = REPEATS.iter().position(|&repeat| repeat == name) {
            match event {
                WidgetEvent::Press => self.set_state(name, 1),
                WidgetEvent::Click => {
                    self.set_state(name, 0);
                    return repeat_action(repeat);
                }
                WidgetEvent::Enter => self.set_state(name, 1),
                WidgetEvent::Leave => self.set_state(name, 0),
                WidgetEvent::AltPress => {}
            }
            return None;
        }
        match (name, event) {
            // The RIGHT-hand column (`GameScreen.txt`): the extent. `sub_4657B0` inlines
            // `sub_464BA0` (upper zone: one half-step towards fully drawn) / `sub_4647A0`
            // (lower zone: one half-step towards sunk) and lights the column's own picture.
            ("message_up", WidgetEvent::Press) => {
                self.set_state("message_control", 2);
                Some(HudAction::ExpandMessages)
            }
            ("message_down", WidgetEvent::Press) => {
                self.set_state("message_control", 1);
                Some(HudAction::CollapseMessages)
            }
            ("message_up" | "message_down", WidgetEvent::Click | WidgetEvent::Leave) => {
                self.set_state("message_control", 0);
                None
            }
            // The pane's OWN left-hand column (`MessageWindow.txt`): one-line text scroll,
            // `sub_465BD0` — textbox slot `+220` with step `1`, the pane's `message_scroll`
            // column lit through `sub_4BC060(2)`/`(1)`.
            ("message_scroll_up", WidgetEvent::Press | WidgetEvent::Enter) => {
                self.set_message_state("message_scroll", 2);
                Some(HudAction::ScrollMessagesUp)
            }
            ("message_scroll_down", WidgetEvent::Press | WidgetEvent::Enter) => {
                self.set_message_state("message_scroll", 1);
                Some(HudAction::ScrollMessagesDown)
            }
            (
                "message_scroll_up" | "message_scroll_down",
                WidgetEvent::Click | WidgetEvent::Leave,
            ) => {
                self.set_message_state("message_scroll", 0);
                None
            }
            ("weapon_icon", WidgetEvent::Press | WidgetEvent::AltPress) => {
                Some(HudAction::DescribeWeapon)
            }
            _ => None,
        }
    }

    /// ⭐ Whether a device point lands on the interface at all, and on what.
    ///
    /// This is the answer `GameScene::handle_tactical_click` has been passing a literal `false` for
    /// since M5: a click the HUD swallows must never also move a body. The order is the original's
    /// z-order — the panels are children created AFTER the table's rows, so they lie on top and are
    /// tested first.
    #[must_use]
    pub fn hit_test(&self, x: i32, y: i32) -> Option<HudHit> {
        let (width, height) = self.size;
        // ⭐ TD-L04: `GameScreen`'s own rows are asked FIRST. The pane's sheet is `230..630`
        // wide and the right-hand `message_control` column starts at `x=614`, so the column
        // OVERLAPS the pane's right edge — and in the original it is the column that wins: the
        // pane is a nested `Dialog` drawn under its parent's rows, and the mouse focus walks the
        // same order (the note on [`Self::draw`] has the picture). metal2 and `journal` sit on
        // that edge for the same reason.
        // ⚠️ `Widget::HitTest` (slot 8, `sub_4BAA50`) tests VISIBLE only — `enabled` is
        // `sub_4BB100`'s business, one level up, where it decides who may take the mouse FOCUS.
        // The two questions are genuinely different: this one has to answer yes for the opaque
        // `metal` frame (a `widget` row, born disabled — a click on the panel must not walk the
        // body behind it), while [`Self::act`] refuses that same widget.
        if let Some(widget) = self.screen.hit_test(x, y) {
            return Some(HudHit::Widget(widget.name.clone()));
        }
        if self.message_visible {
            let (mx, my) = Hud::panel_offset(Hud::panel_link(&self.message_window), width, height);
            // The sheet is drawn SHIFTED (the drawer's current height, see [`Self::draw`]) —
            // the arrows ride with it, so the hit test asks at the shifted place. The sheet
            // itself answers even where no visible widget does (its `message_box` never
            // draws): a panel swallows the click either way.
            let shift = MESSAGE_SHEET_HEIGHT - self.message_extent_px;
            let (local_x, local_y) = (x - mx, y - my - shift);
            if self.message_window.sheet.contains(local_x, local_y) {
                if let Some(widget) = self
                    .message_window
                    .hit_test(local_x, local_y)
                    .filter(|widget| widget.enabled)
                {
                    if matches!(
                        widget.name.as_str(),
                        "message_scroll_up" | "message_scroll_down"
                    ) {
                        return Some(HudHit::Widget(widget.name.clone()));
                    }
                }
                return Some(HudHit::MessageWindow);
            }
        }
        for index in 0..self.live_monitors {
            let Some(monitor) = self.monitors.get(index) else {
                continue;
            };
            let (px, py) = Hud::panel_offset(Hud::panel_link(monitor), width, height);
            let (sx, sy) = self.monitor_offset(index);
            if monitor.hit_test(x - px - sx, y - py - sy).is_some() {
                return Some(HudHit::Monitor(index));
            }
        }
        // ⭐ W5c: строки `VehicleMonitor` — поверх всего остального (панели пула — дети,
        // созданные ПОСЛЕ мониторов: тот же z-порядок, что у левой стопки).
        for index in 0..self.live_vehicle_monitors {
            let Some(panel) = self.vehicle_monitors.get(index) else {
                continue;
            };
            let (px, py) = Hud::panel_offset(Hud::panel_link(panel), width, height);
            let (sx, sy) = self.vehicle_monitor_offset(index);
            if panel.hit_test(x - px - sx, y - py - sy).is_some() {
                return Some(HudHit::VehicleMonitor(index));
            }
        }
        None
    }

    /// Everything the HUD draws this frame, in the original's order.
    ///
    /// ⭐ TD-L04 (2026-09-23): the pane's own sheet goes FIRST — under `GameScreen`'s rows. The
    /// shipped sheets overlap on purpose: the pane is `230..630` wide while `metal2` starts at
    /// `592` and the `message_control` column at `614`, and the ORIGINAL shows the column and the
    /// metal on top of the pane's edge (the live-run screenshot of 2026-09-23 has both plainly
    /// visible). This port drew the pane last, which is what put its sheet over the buttons.
    ///
    /// ⭐ Live-run fix (same day): the pane is glued to the BOTTOM of the screen and grows
    /// UPWARDS — the sheet is drawn shifted DOWN by `height − extent`, so its top edge (the
    /// terminal's header) rides at `215 + shift` and everything below the visible strip is the
    /// sheet's own upper part, never a hole above the screen's bottom edge. The textbox does
    /// NOT slide: the original re-regions it every frame (`sub_467620`), which here is the
    /// unshifted [`Self::message_text`] overlay under the same clip, its lines pinned to the
    /// box's bottom (the textbox's own scroll-to-end). The extent itself animates at
    /// `144.96 px/s` in the scene (`sub_467620`'s own `this+100`); this draw is one frame of
    /// that flight.
    pub fn draw(&self, builder: &mut UiBuilder<'_>, clip: Rect) {
        let (width, height) = self.size;
        if self.message_visible {
            let (mx, my) = Hud::panel_offset(Hud::panel_link(&self.message_window), width, height);
            let (_, sheet_top, _, sheet_bottom) = self.message_window.sheet.bounds();
            // The drawer's current shift: fully drawn leaves the sheet at home, every lesser
            // extent rides it down so the visible strip still ends at the screen's bottom.
            let shift = MESSAGE_SHEET_HEIGHT - self.message_extent_px;
            let strip = [
                clip[0],
                (sheet_top + my + shift).max(clip[1]),
                clip[2],
                (sheet_bottom + my).min(clip[3]),
            ];
            builder.screen_at(&self.message_window, mx, my + shift, strip);
            builder.screen_at(&self.message_text, mx, my, strip);
        }
        builder.screen(&self.screen, clip);
        // `weapon_icon` is a `static` with NO state pictures at all (`static_states` is blank on
        // the shipped row): `sub_466B30` gives it its picture through `SetImage`, slot 19, and
        // centres it. Nothing in the table-driven walk covers that case, so it is drawn here —
        // safely last, because the four rows that follow it in the file (`ammo_desc` and the three
        // price texts) sit above and below its box and never overlap it.
        if let Some(icon) = self.screen.widget("weapon_icon") {
            if let (true, Some(picture)) = (icon.visible, icon.image.as_deref()) {
                let (left, top, right, bottom) = icon.region.bounds();
                builder.picture_centered(picture, [left, top, right, bottom], clip);
            }
        }
        for index in 0..self.live_monitors {
            let Some(monitor) = self.monitors.get(index) else {
                continue;
            };
            let (px, py) = Hud::panel_offset(Hud::panel_link(monitor), width, height);
            let (sx, sy) = self.monitor_offset(index);
            builder.screen_at(monitor, px + sx, py + sy, clip);
        }
        // ⭐ W5c: панели `vm0..vm5` — последними, поверх строк `GameScreen` (вложенные
        // диалоги рисуются после листа-хозяина; левая стопка выше — тот же порядок).
        for index in 0..self.live_vehicle_monitors {
            let Some(panel) = self.vehicle_monitors.get(index) else {
                continue;
            };
            let (px, py) = Hud::panel_offset(Hud::panel_link(panel), width, height);
            let (sx, sy) = self.vehicle_monitor_offset(index);
            builder.screen_at(panel, px + sx, py + sy, clip);
        }
    }

    /// Every picture and face the HUD and its panels name, for the loader.
    #[must_use]
    pub fn assets(&self) -> super::ui::ScreenAssets {
        let mut assets = super::ui::screen_assets(&self.screen);
        let panels = std::iter::once(&self.message_window)
            .chain(self.monitors.first())
            .chain(self.vehicle_monitors.first());
        for screen in panels {
            let more = super::ui::screen_assets(screen);
            assets.pictures.extend(more.pictures);
            assets.fonts.extend(more.fonts);
        }
        assets
    }

    /// The widget under a point, for a tooltip — `tip` is already the resolved string by then
    /// ([`crate::logic::interface::Screen::resolve_tips`]).
    #[must_use]
    pub fn tip_at(&self, x: i32, y: i32) -> Option<&str> {
        let widget: &Widget = self.screen.hit_test(x, y)?;
        widget.tip.as_deref().filter(|tip| !tip.is_empty())
    }
}

/// ≙ `sub_571B50` (`0x571B50`): the five-int array `setBodyState` takes, built from the selected
/// body's per-zone wound counters and its three status effects.
///
/// The thresholds are disassembled (`cmp ecx,1` / `cmp ecx,5` / `cmp ecx,0xf` with `setg`), see the
/// module doc. The argument order here is the ZONE order `head, body, hands, legs`, which is what
/// `sub_515D60`'s codes give; the array `setBodyState` reads happens to be the same order.
#[must_use]
pub fn body_state(wounds: [i32; 4], effects: u32) -> [i32; 5] {
    let step = |count: i32| {
        if count <= 1 {
            1
        } else if count <= 5 {
            2
        } else {
            3 + i32::from(count > 15)
        }
    };
    [
        step(wounds[0]),
        step(wounds[1]),
        step(wounds[2]),
        step(wounds[3]),
        effects as i32,
    ]
}

/// ≙ `sub_55E4B0` (`0x55E4B0`): a shot price's text and its colour.
///
/// Green when the body can pay OR combat is off — `v9 = v7 >= v4 || v14 != 0`, where `v14` is
/// `sub_5C3800`, which answers `true` when NOT in combat. Red otherwise. A mode the weapon does not
/// have shows nothing at all.
#[must_use]
pub fn shot_cost_texts(
    costs: [Option<i32>; 3],
    current_mp: i32,
    in_combat: bool,
) -> [(String, u32); 3] {
    costs.map(|cost| match cost {
        None => (String::new(), COST_AFFORDABLE),
        Some(price) => {
            let affordable = current_mp >= price || !in_combat;
            (
                price.to_string(),
                if affordable {
                    COST_AFFORDABLE
                } else {
                    COST_TOO_DEAR
                },
            )
        }
    })
}

/// ≙ `printf`'s `%0.3d` for one integer: минимум три цифры, добитые нулями слева.
///
/// ⚠️ Флаг `0` при заданной ТОЧНОСТИ в C игнорируется, поэтому `%0.3d` ≡ `%.3d` — «не меньше трёх
/// цифр», и знак минуса в эти три цифры не входит (`-5` → `-005`, а не `-05`). Отрицательные очки
/// действия порту неоткуда взять, но повторяется именно printf, а не `{:03}`, чтобы правка формата
/// не поехала молча.
#[must_use]
fn printf_0_3d(value: i32) -> String {
    let sign = if value < 0 { "-" } else { "" };
    format!("{sign}{:03}", value.unsigned_abs())
}

/// ⭐ Что ЭКРАН ГЕРОЯ (`InventoryScreen.txt`) пишет в текстовый виджет `move`.
///
/// [ДИЗ] `sub_46D580` (`0x46D580`) — обновление листа персонажа. Развилка ровно по `sub_5C3800`
/// (та же функция «боя НЕТ», что и у монитора), и формат в двух ветках РАЗНЫЙ:
///
/// ```text
/// вне боя:  sub_46C4E0("---/%0.3d")   << max            -> findWidget("move")->setText(...)
/// в бою:    sub_46C4E0("%0.3d/%0.3d") << current << max -> findWidget("move")->setText(...)
/// ```
///
/// ⚠️ **Расхождение с монитором — настоящее, а не недосмотр.** Монитор вне боя прячет ОБА числа
/// ([`MP_MASKED`]), экран героя — только ТЕКУЩИЕ: максимум остаётся видимым, `---/050`. Причёсывать
/// эти два места до одного поведения нельзя.
///
/// [ДАН] Шипнутая строка `move` в `Scripts/interface/InventoryScreen.txt` несёт `text_text` =
/// `000/000` — авторский плейсхолдер той же ширины, что и подтверждает три знакоместа.
#[must_use]
pub fn hero_move_text(current_mp: i32, max_mp: i32, in_combat: bool) -> String {
    if in_combat {
        format!("{}/{}", printf_0_3d(current_mp), printf_0_3d(max_mp))
    } else {
        format!("---/{}", printf_0_3d(max_mp))
    }
}

/// ≙ `GameScreenController::onButton`'s switch (`sub_56DEE0`, `0x56DEE0`).
#[must_use]
pub fn button_action(button: usize) -> Option<HudAction> {
    Some(match button {
        0 => HudAction::ToggleRun,
        1 => HudAction::ToggleCrouch,
        2 => HudAction::ToggleHack,
        3 => HudAction::ToggleUse,
        4 => HudAction::ToggleEyes,
        5 => HudAction::ToggleRoof,
        6 => HudAction::OpenJournal,
        7 => HudAction::EndTurn,
        8 => HudAction::OpenMenu,
        9 => HudAction::ToggleVisibility,
        10 => HudAction::SelectAutoshot,
        11 => HudAction::SelectSnapshot,
        12 => HudAction::SelectAimshot,
        13 => HudAction::ToggleFastAccess,
        _ => return None,
    })
}

/// ≙ `GameScreenController::onRepeat` (`sub_56DE20`, `0x56DE20`): `0` reload, `1`/`2` the
/// QUICK-ACCESS cursor (F5 — not "the item in hand"; the hands are what the flag switches AWAY
/// from, see [`HudAction::ToggleFastAccess`]).
///
/// ⚠️ **`1` is NEXT and `2` is PREVIOUS, and the two recon passes disagree about it.**
///
/// * `docs/audit/recon-keyboard-bindings.md` quotes the case→argument mapping out of `sub_56DE20`
///   itself — §3.2: "case 1 → `sub_56EFF0(e,0)`, case 2 → `sub_56EFF0(e,1)`" — and §2.2 pairs the
///   keys with the same arguments and the opposite widget numbers ("`[` … `sub_56EFF0(e,1)`; дубль
///   виджета 2", "`]` … `sub_56EFF0(e,0)`; дубль виджета 1"). Two independent statements, one
///   answer: `1 = next`, `2 = previous`.
/// * `docs/audit/m8/recon-screens.md` §5.3 instead writes "`[` … (= HUD `up_arrow`)" — i.e.
///   `1 = previous` — but shows NO case→argument evidence for it, and reads like the natural
///   assumption that the up arrow means "back".
///
/// This port follows the first, because it is the only one of the two that quotes the mapping it
/// asserts. Both are [ВЫВ] (Hex-Rays), so this is a reading, not a measurement, and the losing
/// side is written down here rather than deleted. [`REPEATS`]' own order is not in doubt:
/// `recon-screens.md` line 250 has the constructor's fields as `276=reload`, `280=up_arrow`,
/// `284=down_arrow`.
#[must_use]
pub fn repeat_action(repeat: usize) -> Option<HudAction> {
    Some(match repeat {
        0 => HudAction::Reload,
        1 => HudAction::NextItem,
        2 => HudAction::PreviousItem,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME_SCREEN: &str = "name\ttype\tregion\tlink\timage\tstatic_states\tstatic_image0\t\
static_image1\tstatic_image2\tstatic_image3\ttext_font\ttext_color\ttext_text\ttext_align\r\n\
\t\t0,0,640,480\t\t\t\t\t\t\t\t\t\t\r\n\
metal\twidget\t0,320,360,480\tleft_bottom\tmetal.tga\t\t\t\t\t\t\t\t\t\r\n\
run\tstatic\t43,319,70,348\tleft_bottom\t\t3\t\trun.tga\trun_gray.tga\t\t\t\t\t\r\n\
run_hot\tstatic\t43,319,70,348\tleft_bottom\t\t0\t\t\t\t\t\t\t\t\r\n\
sit\tstatic\t72,318,99,347\tleft_bottom\t\t3\t\tsit.tga\tsit_gray.tga\t\t\t\t\t\r\n\
sit_hot\tstatic\t72,318,99,347\tleft_bottom\t\t0\t\t\t\t\t\t\t\t\r\n\
special\tstatic\t126,346,153,375\tleft_bottom\t\t3\t\tsp.tga\tsp_g.tga\t\t\t\t\t\r\n\
special_hot\tstatic\t126,346,153,375\tleft_bottom\t\t0\t\t\t\t\t\t\t\t\r\n\
use\tstatic\t102,327,129,356\tleft_bottom\t\t3\t\tuse.tga\tuse_g.tga\t\t\t\t\t\r\n\
use_hot\tstatic\t102,327,129,356\tleft_bottom\t\t0\t\t\t\t\t\t\t\t\r\n\
eyes\tstatic\t125,441,147,463\tleft_bottom\t\t3\t\teyes.tga\t\t\t\t\t\t\r\n\
roof\tstatic\t124,417,146,439\tleft_bottom\t\t3\t\troof.tga\t\t\t\t\t\t\r\n\
journal\tstatic\t594,456,638,475\tright_bottom\t\t3\t\tsign.tga\t\t\t\t\t\t\r\n\
endturn\tstatic\t1,431,42,478\tleft_bottom\t\t3\t\tend.tga\t\t\t\t\t\t\r\n\
endturn_hot\tstatic\t1,431,42,478\tleft_bottom\t\t0\t\t\t\t\t\t\t\t\r\n\
menu\tstatic\t1,330,23,388\tleft_bottom\t\t3\t\tmenu.tga\t\t\t\t\t\t\r\n\
menu_hot\tstatic\t1,330,23,388\tleft_bottom\t\t0\t\t\t\t\t\t\t\t\r\n\
visibility\tstatic\t119,394,141,416\tleft_bottom\t\t3\t\tvis.tga\t\t\t\t\t\t\r\n\
autoshot\tstatic\t253,436,285,464\tleft_bottom\t\t3\t\tauto_s.tga\tauto_p.tga\t\t\t\t\t\r\n\
snapshot\tstatic\t213,437,246,465\tleft_bottom\t\t3\t\tsnap_s.tga\tsnap_p.tga\t\t\t\t\t\r\n\
aimshot\tstatic\t175,437,208,465\tleft_bottom\t\t3\t\taim_s.tga\taim_p.tga\t\t\t\t\t\r\n\
backpack\tstatic\t309,425,352,468\tleft_bottom\t\t3\t\tbp_s.tga\tbp_p.tga\t\t\t\t\t\r\n\
reload\tstatic\t154,424,169,464\tleft_bottom\t\t3\treload_s.tga\treload_n.tga\treload_p.tga\t\t\t\t\t\r\n\
up_arrow\tstatic\t333,375,346,395\tleft_bottom\t\t3\tup_s.tga\tup_p.tga\tup_p.tga\t\t\t\t\t\r\n\
down_arrow\tstatic\t333,398,346,418\tleft_bottom\t\t3\tdn_s.tga\tdn_p.tga\tdn_p.tga\t\t\t\t\t\r\n\
message_control\tstatic\t614,385,633,438\tright_bottom\t\t3\t\tmd.tga\tmu.tga\t\t\t\t\t\r\n\
message_up\tstatic\t614,385,633,410\tright_bottom\t\t0\t\t\t\t\t\t\t\t\r\n\
message_down\tstatic\t614,411,633,438\tright_bottom\t\t0\t\t\t\t\t\t\t\t\r\n\
head\tstatic\t46,376,96,461\tleft_bottom\t\t4\t\th2.tga\th1.tga\th.tga\t\t\t\t\r\n\
body\tstatic\t46,376,96,461\tleft_bottom\t\t4\t\tb2.tga\tb1.tga\tb.tga\t\t\t\t\r\n\
hands\tstatic\t46,376,96,461\tleft_bottom\t\t4\t\tn2.tga\tn1.tga\tn.tga\t\t\t\t\r\n\
legs\tstatic\t46,376,96,461\tleft_bottom\t\t4\t\tl2.tga\tl1.tga\tl.tga\t\t\t\t\r\n\
electric\tstatic\t36,391,48,415\tleft_bottom\t\t2\t\telectric.tga\t\t\t\t\t\t\r\n\
shock\tstatic\t86,427,100,445\tleft_bottom\t\t2\t\tshock.tga\t\t\t\t\t\t\r\n\
flame\tstatic\t38,424,50,447\tleft_bottom\t\t2\t\tfire.tga\t\t\t\t\t\t\r\n\
weapon_icon\tstatic\t163,375,328,420\tleft_bottom\t\t\t\t\t\t\t\t\t\t\r\n\
ammo_desc\ttext\t167,359,326,370\tleft_bottom\t\t\t\t\t\t\tmila_s\t65280\t\thcenter|vcenter\r\n\
aimshot_mp\ttext\t180,420,205,431\tleft_bottom\t\t\t\t\t\t\toskar\t65280\t\thcenter|vcenter\r\n\
snapshot_mp\ttext\t219,420,244,431\tleft_bottom\t\t\t\t\t\t\toskar\t65280\t\thcenter|vcenter\r\n\
autoshot_mp\ttext\t258,420,283,431\tleft_bottom\t\t\t\t\t\t\toskar\t65280\t\thcenter|vcenter\r\n";

    const MONITOR: &str = "name\ttype\tregion\tlink\timage\tstatic_states\tstatic_image0\t\
static_image1\ttext_font\ttext_color\ttext_text\ttext_align\r\n\
\t\t0,0,108,56\t\tmonitor.tga\t\t\t\t\t\t\t\r\n\
icon\tstatic\t16,11,50,45\tleft_top\t\t0\t\t\t\t\t\t\r\n\
invehicle\twidget\t37,38,54,47\tleft_top\tpictures/interface/GameScreen/invehicle.tga\t\t\t\t\t\t\t\r\n\
inmovement\twidget\t41,38,52,47\tleft_top\tpictures/interface/GameScreen/inmovement.tga\t\t\t\t\t\t\t\r\n\
inpanic\twidget\t36,12,50,26\tleft_top\tpictures/interface/GameScreen/inpanic.tga\t\t\t\t\t\t\t\r\n\
levelup\twidget\t0,0,20,26\tleft_top\tpictures/interface/GameScreen/levelup.tga\t\t\t\t\t\t\t\r\n\
health\ttext\t50,30,78,42\tleft_top\t\t\t\t\toskar\t16746632\t100\tright|vcenter\r\n\
maxhealth\ttext\t83,30,107,42\tleft_top\t\t\t\t\toskar\t16746632\t100\tleft|vcenter\r\n\
movepoints\ttext\t50,12,78,24\tleft_top\t\t\t\t\toskar\t65280\t0\tright|vcenter\r\n\
maxmovepoints\ttext\t83,12,107,24\tleft_top\t\t\t\t\toskar\t65280\t0\tleft|vcenter\r\n";

    /// ⭐ п.15: строка монитора с произвольными битами ламп.
    fn lamp_row(levelup: bool, in_panic: bool, in_movement: bool) -> MonitorRow {
        MonitorRow {
            body: 0,
            health: 10,
            max_health: 10,
            movepoints: 10,
            max_movepoints: 10,
            selected: false,
            sys_name: String::new(),
            portrait: PortraitState::Normal,
            in_vehicle: false,
            levelup,
            in_panic,
            in_movement,
        }
    }

    /// Видимость виджета панели №0 по имени (лампы — `widget`/`static`, не текст).
    fn lamp_visible(hud: &Hud, name: &str) -> Option<bool> {
        hud.monitors
            .first()
            .and_then(|screen| screen.widget(name))
            .map(|widget| widget.visible)
    }

    /// ⭐ п.15 (§A9) ≙ [ПСК sub_4682A0]: биты 1/2/3 слова статуса зажигают `inmovement`/
    /// `levelup`/`inpanic`; нулевые биты гасят. `levelup` проверяется отдельным миганием.
    #[test]
    fn the_panic_and_movement_lamps_follow_their_status_bits() {
        let mut hud = hud();
        hud.set_monitor(0, Some(&lamp_row(false, true, true)), true, 0.0);
        assert_eq!(
            lamp_visible(&hud, "inpanic"),
            Some(true),
            "бит паники горит"
        );
        assert_eq!(
            lamp_visible(&hud, "inmovement"),
            Some(true),
            "бит движения горит"
        );
        assert_eq!(
            lamp_visible(&hud, "invehicle"),
            Some(false),
            "сидящего в носителе нет — лампа погашена"
        );

        hud.set_monitor(0, Some(&lamp_row(false, false, false)), true, 1.0);
        assert_eq!(
            lamp_visible(&hud, "inpanic"),
            Some(false),
            "паника кончилась — лампа погашена"
        );
        assert_eq!(
            lamp_visible(&hud, "inmovement"),
            Some(false),
            "тело стоит — лампа погашена"
        );
    }

    /// ⭐ п.15 ≙ [ПСК sub_4682A0 + sub_467800]: лампа `levelup` загорается в момент бита,
    /// ставит штамп и МИГАЕТ с полупериодом 0.5 по глобальному `dword_70D960` (порт подаёт
    /// `clock_seconds`); снятый бит гасит лампу.
    #[test]
    fn the_levelup_lamp_lights_and_blinks_on_the_half_period_stamp() {
        let mut hud = hud();
        let row = lamp_row(true, false, false);

        // t=0: бит пришёл — лампа ГОРИТ, штамп поставлен.
        hud.set_monitor(0, Some(&row), true, 0.0);
        assert_eq!(lamp_visible(&hud, "levelup"), Some(true), "зажглась");

        // t=0.4: полпериода не прошло — всё ещё горит (штамп жив).
        hud.set_monitor(0, Some(&row), true, 0.4);
        assert_eq!(
            lamp_visible(&hud, "levelup"),
            Some(true),
            "внутри полупериода"
        );

        // t=0.6: 0.5 прошло — фаза перевернулась, лампа ПОГАШЕНА.
        hud.set_monitor(0, Some(&row), true, 0.6);
        assert_eq!(
            lamp_visible(&hud, "levelup"),
            Some(false),
            "первый переворот"
        );

        // t=1.2: ещё 0.5 (с запасом на f32-округление) — снова горит.
        hud.set_monitor(0, Some(&row), true, 1.2);
        assert_eq!(
            lamp_visible(&hud, "levelup"),
            Some(true),
            "второй переворот"
        );

        // Бит снят — лампа погашена, сколько ни тикай.
        hud.set_monitor(0, Some(&lamp_row(false, false, false)), true, 2.0);
        assert_eq!(
            lamp_visible(&hud, "levelup"),
            Some(false),
            "бит ушёл — погасла"
        );
    }

    const MESSAGE: &str = "name\ttype\tregion\tlink\timage\tstatic_states\tstatic_image0\t\
static_image1\tstatic_image2\tstatic_image3\tstatic_sound_click\ttextbox_font\ttextbox_color\t\
textbox_text\ttextbox_align\r\n\
\t\t230,215,630,480\t\tmessage.tga\t\t\t\t\t\t\t\t\t\t\r\n\
message_scroll\tstatic\t246,270,261,315\tright_bottom\t\t3\t\t\tmsd.tga\tmsu.tga\t\t\t\t\t\r\n\
message_scroll_down\tstatic\t246,293,261,315\tright_bottom\t\t0\t\t\t\t\t\t\t\t\t\r\n\
message_scroll_up\tstatic\t246,270,261,292\tright_bottom\t\t0\t\t\t\t\t\t\t\t\t\r\n\
message_box\ttextbox\t270,240,595,470\tright_bottom\t\t\t\t\t\t\t\tsmallest\t16746632\t\tleft|top\r\n";

    /// ⭐ W5c: шипнутая раскладка `VehicleMonitor.txt` — фон `car.tga` 154×66 `right_top`,
    /// тексты `health`/`movepoints` шрифтом `msg_s`, `icon`-статик с двумя состояниями
    /// (картинка состояния 1 — `car_push.tga`).
    const VEHICLE_MONITOR: &str = "name\ttype\tregion\tlink\timage\tstatic_states\tstatic_image0\t\
static_image1\ttext_font\ttext_color\ttext_text\ttext_align\r\n\
\t\t485,0,639,66\tright_top\tcar.tga\t\t\t\t\t\t\t\r\n\
health\ttext\t611,18,637,30\tright_top\t\t\t\t\tmsg_s\t16666600\t100\thcenter|vcenter\r\n\
movepoints\ttext\t611,37,637,49\tright_top\t\t\t\t\tmsg_s\t16666600\t0\thcenter|vcenter\r\n\
icon\tstatic\t524,17,595,51\tright_top\t\t2\t\tcar_push.tga\t\t\t\t\r\n";

    fn hud() -> Hud {
        let screen = Screen::parse("GameScreen.txt", GAME_SCREEN.as_bytes()).expect("hud");
        let monitor = Screen::parse("PersonMonitor.txt", MONITOR.as_bytes()).expect("monitor");
        let message = Screen::parse("MessageWindow.txt", MESSAGE.as_bytes()).expect("message");
        Hud::new(screen, &monitor, message, None)
    }

    /// HUD с панелью техники: лист [`Self::VEHICLE_MONITOR`] подан, как его подаёт сцена.
    fn hud_with_vehicles() -> Hud {
        let screen = Screen::parse("GameScreen.txt", GAME_SCREEN.as_bytes()).expect("hud");
        let monitor = Screen::parse("PersonMonitor.txt", MONITOR.as_bytes()).expect("monitor");
        let message = Screen::parse("MessageWindow.txt", MESSAGE.as_bytes()).expect("message");
        let vehicle =
            Screen::parse("VehicleMonitor.txt", VEHICLE_MONITOR.as_bytes()).expect("vehicle");
        Hud::new(screen, &monitor, message, Some(&vehicle))
    }

    fn state_of(index: &Hud, name: &str) -> usize {
        match index.screen.widget(name).map(|widget| &widget.body) {
            Some(Body::Static(art)) => art.state,
            _ => usize::MAX,
        }
    }

    fn message_state_of(index: &Hud, name: &str) -> usize {
        match index.message_window.widget(name).map(|widget| &widget.body) {
            Some(Body::Static(art)) => art.state,
            _ => usize::MAX,
        }
    }

    fn text_of(screen: &Screen, name: &str) -> String {
        match screen.widget(name).map(|widget| &widget.body) {
            Some(Body::Text(style)) => style.text.clone(),
            Some(Body::TextBox(text_box)) => text_box.style.text.clone(),
            _ => String::new(),
        }
    }

    #[test]
    fn the_fourteen_pairs_are_the_originals_own_index_order() {
        // `k = (offset - 168) / 8`, and both halves of a pair exist on the shipped sheet.
        assert_eq!(BUTTONS.len(), 14);
        assert_eq!(BUTTONS[0], ("run", "run_hot"));
        assert_eq!(BUTTONS[7], ("endturn", "endturn_hot"));
        assert_eq!(BUTTONS[13], ("backpack", "backpack"));
        for (index, (base, hot)) in BUTTONS.into_iter().enumerate() {
            assert!(button_action(index).is_some());
            assert!(!base.is_empty() && !hot.is_empty());
        }
        assert_eq!(button_action(14), None);
        assert_eq!(repeat_action(3), None);
    }

    #[test]
    fn a_wound_counter_becomes_one_of_the_four_thresholds() {
        // Disassembled boundaries: 1, 5, 15.
        assert_eq!(body_state([0, 1, 2, 5], 0)[0..4], [1, 1, 2, 2]);
        assert_eq!(body_state([6, 15, 16, 99], 0)[0..4], [3, 3, 4, 4]);
        // The mask travels through untouched.
        assert_eq!(body_state([0; 4], 0b101)[4], 0b101);
    }

    #[test]
    fn the_body_state_lands_on_the_four_silhouettes_and_the_three_lamps() {
        let mut hud = hud();
        hud.set_body_state([1, 2, 3, 3, 0b101]);
        assert_eq!(state_of(&hud, "head"), 1);
        assert_eq!(state_of(&hud, "body"), 2);
        assert_eq!(state_of(&hud, "hands"), 3);
        assert_eq!(state_of(&hud, "legs"), 3);
        assert_eq!(state_of(&hud, "electric"), 1, "bit 0");
        assert_eq!(state_of(&hud, "shock"), 0, "bit 1 is clear");
        assert_eq!(state_of(&hud, "flame"), 1, "bit 2");
    }

    #[test]
    fn state_four_is_refused_and_the_widget_keeps_what_it_had() {
        // `static_states = 4` means indices 0..3; the counter's own top step is 4 and has nowhere
        // to go. The original's `Static::SetState` bounds check is what makes this a no-op.
        let mut hud = hud();
        hud.set_body_state([3, 3, 3, 3, 0]);
        hud.set_body_state([4, 4, 4, 4, 0]);
        assert_eq!(state_of(&hud, "head"), 3);
    }

    #[test]
    fn a_toggle_writes_the_base_widget_and_not_the_hot_one() {
        // The correction in the module doc, pinned: `run_hot` has zero pictures, so a port that
        // wrote the state there would light nothing at all.
        let mut hud = hud();
        hud.set_toggle(0, true);
        assert_eq!(state_of(&hud, "run"), 1);
        assert_eq!(state_of(&hud, "run_hot"), 0);
        assert_eq!(hud.toggle(0), 1);
        hud.set_toggle(0, false);
        assert_eq!(hud.toggle(0), 0);
    }

    #[test]
    fn an_invisible_hot_layer_stops_the_toggle_entirely() {
        let mut hud = hud();
        set_visible(hud.screen.widget_mut("run_hot").expect("run_hot"), false);
        hud.set_toggle(0, true);
        assert_eq!(state_of(&hud, "run"), 0, "`sub_466610` checks hot[k] first");
    }

    #[test]
    fn enabling_a_button_picks_state_zero_and_disabling_picks_state_two() {
        let mut hud = hud();
        hud.set_button_enabled(0, false);
        assert_eq!(state_of(&hud, "run"), 2, "run_gray");
        assert!(!hud.screen.widget("run_hot").expect("hot").enabled);
        hud.set_button_enabled(0, true);
        assert_eq!(state_of(&hud, "run"), 0, "the engraved icon shows through");
        assert!(hud.screen.widget("run_hot").expect("hot").enabled);
    }

    #[test]
    fn every_button_index_maps_to_its_own_action() {
        let actions: Vec<HudAction> = (0..14).filter_map(button_action).collect();
        assert_eq!(actions.len(), 14);
        assert_eq!(actions[7], HudAction::EndTurn);
        assert_eq!(actions[2], HudAction::ToggleHack);
        assert_eq!(actions[5], HudAction::ToggleRoof);
        assert_eq!(repeat_action(0), Some(HudAction::Reload));
    }

    /// ⭐ F5 review fix 1: WHICH arrow goes which way, pinned by widget NAME rather than by index,
    /// so the mutation "swap repeats 1 and 2" cannot survive.
    ///
    /// `sub_56DE20`'s case `1` passes `sub_56EFF0(hero, 0)` = next, and `REPEATS[1]` is the
    /// constructor's `this+280` = `up_arrow` (`recon-screens.md` line 250). So the UP arrow is
    /// NEXT. Counter-intuitive, and written down in [`repeat_action`]'s own doc together with the
    /// recon pass that says the opposite.
    #[test]
    fn the_up_arrow_is_next_and_the_down_arrow_is_previous() {
        assert_eq!(REPEATS[1], "up_arrow");
        assert_eq!(REPEATS[2], "down_arrow");
        assert_eq!(repeat_action(1), Some(HudAction::NextItem));
        assert_eq!(repeat_action(2), Some(HudAction::PreviousItem));
        // ...and through the real name lookup a click walks, which is the path the game uses.
        let mut hud = hud();
        assert_eq!(
            hud.on_static_event("up_arrow", WidgetEvent::Click),
            Some(HudAction::NextItem),
            "`up_arrow` is `this+280` = case 1 = `sub_56EFF0(hero, 0)` = next"
        );
        assert_eq!(
            hud.on_static_event("down_arrow", WidgetEvent::Click),
            Some(HudAction::PreviousItem)
        );
        assert_ne!(
            hud.on_static_event("up_arrow", WidgetEvent::Click),
            Some(HudAction::PreviousItem),
            "the pre-review port had the two arrows the other way round"
        );
    }

    #[test]
    fn a_repeatable_button_lights_on_press_and_acts_on_release() {
        let mut hud = hud();
        assert_eq!(hud.on_static_event("reload", WidgetEvent::Press), None);
        assert_eq!(state_of(&hud, "reload"), 1);
        assert_eq!(
            hud.on_static_event("reload", WidgetEvent::Click),
            Some(HudAction::Reload)
        );
        assert_eq!(state_of(&hud, "reload"), 0);
        // Hover lights it, leaving puts it back -- and neither does anything.
        assert_eq!(hud.on_static_event("reload", WidgetEvent::Enter), None);
        assert_eq!(state_of(&hud, "reload"), 1);
        assert_eq!(hud.on_static_event("reload", WidgetEvent::Leave), None);
        assert_eq!(state_of(&hud, "reload"), 0);
    }

    #[test]
    fn the_right_column_walks_the_extent_and_the_pane_arrows_scroll_a_line() {
        let mut hud = hud();
        // `sub_4657B0`: the upper zone of the right-hand column inlines `sub_464BA0` — one
        // half-step towards FULLY DRAWN — and lights the column's own picture (state 2 →
        // `message_up.tga`).
        assert_eq!(
            hud.on_static_event("message_up", WidgetEvent::Press),
            Some(HudAction::ExpandMessages)
        );
        assert_eq!(state_of(&hud, "message_control"), 2);
        assert_eq!(hud.on_static_event("message_up", WidgetEvent::Leave), None);
        assert_eq!(state_of(&hud, "message_control"), 0);
        // The lower zone inlines `sub_4647A0` — one half-step towards SUNK.
        assert_eq!(
            hud.on_static_event("message_down", WidgetEvent::Press),
            Some(HudAction::CollapseMessages)
        );
        assert_eq!(state_of(&hud, "message_control"), 1);
        assert_eq!(
            hud.on_static_event("message_down", WidgetEvent::Click),
            None,
            "the release only drops the light"
        );
        assert_eq!(state_of(&hud, "message_control"), 0);
    }

    #[test]
    fn the_panes_own_arrows_scroll_one_line_and_light_their_column() {
        let mut hud = hud();
        // `sub_465BD0`: Press on the pane's own left-hand arrows scrolls the textbox ONE line
        // (`+220`, step 1) and lights `message_scroll` — state 2 for the up arrow
        // (`message_scroll_up.tga`), state 1 for the down one.
        assert_eq!(
            hud.on_static_event("message_scroll_up", WidgetEvent::Press),
            Some(HudAction::ScrollMessagesUp)
        );
        assert_eq!(message_state_of(&hud, "message_scroll"), 2);
        assert_eq!(
            hud.on_static_event("message_scroll_up", WidgetEvent::Leave),
            None
        );
        assert_eq!(message_state_of(&hud, "message_scroll"), 0);
        assert_eq!(
            hud.on_static_event("message_scroll_down", WidgetEvent::Press),
            Some(HudAction::ScrollMessagesDown)
        );
        assert_eq!(message_state_of(&hud, "message_scroll"), 1);
        assert_eq!(
            hud.on_static_event("message_scroll_down", WidgetEvent::Click),
            None
        );
        assert_eq!(message_state_of(&hud, "message_scroll"), 0);
    }

    #[test]
    fn the_textbox_does_not_ride_the_sheet() {
        let mut hud = hud();
        // Half-drawn keeps the pane up with something to say.
        hud.sync(&HudState {
            messages: vec!["строка".to_owned()],
            message_extent_px: 132,
            ..HudState::default()
        });
        assert!(hud.message_visible);
        // The sheet's own `message_box` never draws — the textbox is re-regioned in the
        // original (`sub_467620`) — and the overlay that replaces it pins the lines to the
        // box's bottom (the textbox's own scroll-to-end). The slide itself (the arrows riding
        // with the sheet) is proven against the SHIPPED sheets in `interface_corpus`.
        assert!(
            !hud.message_window
                .widget("message_box")
                .expect("message_box")
                .visible
        );
        match &hud
            .message_text
            .widget("message_box")
            .expect("overlay")
            .body
        {
            Body::TextBox(text_box) => {
                assert_eq!(
                    text_box.style.align.vertical(),
                    crate::model::text::VAlign::Bottom
                );
                assert_eq!(text_box.style.text, "строка");
            }
            other => panic!("overlay is not a textbox: {other:?}"),
        }
    }

    #[test]
    fn the_weapon_icon_carries_the_inventory_prefix_and_hides_with_empty_hands() {
        let mut hud = hud();
        hud.set_weapon(Some("weapons/maca"), "стандартные");
        let icon = hud.screen.widget("weapon_icon").expect("icon");
        assert!(icon.visible);
        assert_eq!(
            icon.image.as_deref(),
            Some("pictures/interface/inventory/weapons/maca.tga")
        );
        assert_eq!(text_of(&hud.screen, "ammo_desc"), "стандартные");
        hud.set_weapon(None, "");
        assert!(!hud.screen.widget("weapon_icon").expect("icon").visible);
        assert_eq!(text_of(&hud.screen, "ammo_desc"), "");
    }

    #[test]
    fn a_price_the_body_cannot_pay_turns_red_but_only_in_combat() {
        let costs = shot_cost_texts([Some(12), Some(6), None], 8, true);
        assert_eq!(costs[0], ("12".to_owned(), COST_TOO_DEAR));
        assert_eq!(costs[1], ("6".to_owned(), COST_AFFORDABLE));
        assert_eq!(costs[2], (String::new(), COST_AFFORDABLE));
        // Out of combat nothing is billed at all, so everything is green.
        let peace = shot_cost_texts([Some(12), Some(6), None], 0, false);
        assert_eq!(peace[0].1, COST_AFFORDABLE);
    }

    #[test]
    fn a_selected_body_lights_the_whole_panel() {
        let mut hud = hud();
        let state = HudState {
            selected: Some(SelectedBody {
                wounds: [0, 0, 0, 0],
                effects: 0,
                running: true,
                crouching: false,
                can_run: true,
                can_crouch: false,
                sticky_use: false,
                sticky_hack: true,
                fast_access: false,
                weapon_icon: Some("weapons/maca".to_owned()),
                ammo_text: "9x19".to_owned(),
                shot_costs: [Some(10), Some(5), None],
                active_is_weapon: true,
                fire_mode: 0,
                current_mp: 40,
                can_reload: true,
            }),
            monitors: vec![MonitorRow {
                body: 3,
                health: 42,
                max_health: 60,
                movepoints: 17,
                max_movepoints: 50,
                selected: true,
                sys_name: String::new(),
                portrait: PortraitState::Normal,
                in_vehicle: false,
                levelup: false,
                in_panic: false,
                in_movement: false,
            }],
            in_combat: true,
            roofs_hidden: true,
            visibility_shown: false,
            messages: vec!["дверь заперта".to_owned()],
            message_extent_px: 265,
            clock_seconds: 0.0,
            vehicles: Vec::new(),
        };
        hud.sync(&state);
        assert_eq!(state_of(&hud, "run"), 1, "running");
        assert_eq!(state_of(&hud, "special"), 1, "hack armed");
        assert_eq!(
            state_of(&hud, "sit"),
            0,
            "the enable greyed it and `sub_571D00`'s later toggle wrote over that -- see `sync`"
        );
        assert!(
            !hud.screen.widget("sit_hot").expect("sit_hot").enabled,
            "...but the hot layer really is off, so the button cannot be pressed"
        );
        assert_eq!(state_of(&hud, "roof"), 1);
        assert_eq!(state_of(&hud, "aimshot"), 1, "the selected mode");
        assert_eq!(state_of(&hud, "autoshot"), 2, "no burst on this weapon");
        assert_eq!(text_of(&hud.screen, "aimshot_mp"), "10");
        assert_eq!(text_of(&hud.screen, "autoshot_mp"), "");
        assert_eq!(text_of(&hud.screen, "ammo_desc"), "9x19");
        assert_eq!(text_of(&hud.monitors[0], "movepoints"), "17");
        assert_eq!(text_of(&hud.monitors[0], "maxhealth"), "60");
        assert_eq!(text_of(&hud.message_text, "message_box"), "дверь заперта");
        assert_eq!(hud.live_monitors, 1);
    }

    /// ⭐ ≙ `PersonMonitor::update` (`sub_4682A0`, развилка `0x468323..0x468355`): вне боя ОБА поля
    /// очков действия монитора показывают литерал `"--"`, а в бою — числа.
    ///
    /// Идёт настоящим путём HUD — через [`Hud::sync`] с живым [`HudState`], а не вызовом
    /// форматтера: именно так эти два виджета заполняет игра.
    #[test]
    fn out_of_combat_the_monitor_masks_both_movepoint_fields() {
        let row = MonitorRow {
            body: 3,
            health: 42,
            max_health: 60,
            movepoints: 17,
            max_movepoints: 50,
            selected: true,
            sys_name: String::new(),
            portrait: PortraitState::Normal,
            in_vehicle: false,
            levelup: false,
            in_panic: false,
            in_movement: false,
        };
        let state = |in_combat: bool| HudState {
            monitors: vec![row.clone()],
            in_combat,
            ..HudState::default()
        };

        let mut hud = hud();
        hud.sync(&state(true));
        assert_eq!(
            text_of(&hud.monitors[0], "movepoints"),
            "17",
            "в бою — число"
        );
        assert_eq!(text_of(&hud.monitors[0], "maxmovepoints"), "50");

        hud.sync(&state(false));
        assert_eq!(
            text_of(&hud.monitors[0], "movepoints"),
            "--",
            "байты по 0x686014 = 2d 2d 00"
        );
        assert_eq!(
            text_of(&hud.monitors[0], "maxmovepoints"),
            "--",
            "маскируются ОБА: биты 0x10 и 0x80, и `sub_467AF0` пачкает ровно эту пару (0x90)"
        );

        // ...и обратно, чтобы не выжил мутант «маску поставили один раз навсегда».
        hud.sync(&state(true));
        assert_eq!(text_of(&hud.monitors[0], "movepoints"), "17");
        assert_eq!(text_of(&hud.monitors[0], "maxmovepoints"), "50");
    }

    /// ⛔ Сторож: ветки `health` (`test byte [edi],1`) и `maxhealth` (`test byte [edi],0x40`) в
    /// `sub_4682A0` режим боя НЕ проверяют вовсе — здоровье остаётся числом в ОБОИХ режимах.
    ///
    /// Тест существует ровно затем, чтобы следующая правка не «причесала» HP заодно с ОД.
    #[test]
    fn the_health_pair_stays_numeric_in_both_modes() {
        let row = MonitorRow {
            body: 0,
            health: 42,
            max_health: 60,
            movepoints: 17,
            max_movepoints: 50,
            selected: false,
            sys_name: String::new(),
            portrait: PortraitState::Normal,
            in_vehicle: false,
            levelup: false,
            in_panic: false,
            in_movement: false,
        };
        let mut hud = hud();
        for in_combat in [true, false] {
            hud.sync(&HudState {
                monitors: vec![row.clone()],
                in_combat,
                ..HudState::default()
            });
            assert_eq!(
                text_of(&hud.monitors[0], "health"),
                "42",
                "in_combat = {in_combat}"
            );
            assert_eq!(
                text_of(&hud.monitors[0], "maxhealth"),
                "60",
                "in_combat = {in_combat}"
            );
        }
    }

    /// ⭐ ≙ блок `move` в `sub_46D580`: экран героя маскирует только ТЕКУЩИЕ очки, максимум
    /// остаётся, и оба числа идут через `%0.3d` — три цифры с ведущими нулями.
    ///
    /// ⚠️ Расхождение с монитором (там маскируются оба) — настоящее и воспроизводится как есть.
    #[test]
    fn the_hero_screen_masks_only_the_current_movepoints_and_pads_to_three_digits() {
        assert_eq!(hero_move_text(17, 50, false), "---/050");
        assert_eq!(hero_move_text(17, 50, true), "017/050");
        // Сторож против `%d` вместо `%0.3d`: трёхзначное число не должно обрасти нулями...
        assert_eq!(hero_move_text(120, 999, true), "120/999");
        // ...а четырёхзначное — обрезаться.
        assert_eq!(hero_move_text(0, 1234, true), "000/1234");
        // Флаг `0` при заданной точности игнорируется, минус в три цифры не входит.
        assert_eq!(hero_move_text(-5, 50, true), "-005/050");
    }

    /// F5 ≙ `GameFormDetail::QuickSlotSelector` (`sub_572D00`): ONE flag drives widget `13`'s
    /// pressed picture and the two arrows' enable, and it is not "is the body armed".
    ///
    /// Both sides are asserted, because the mutant that survives a one-sided test is the constant.
    #[test]
    fn the_quick_slot_flag_drives_button_13_and_both_arrows() {
        let armed_body = |fast_access: bool| SelectedBody {
            wounds: [0, 0, 0, 0],
            effects: 0,
            running: false,
            crouching: false,
            can_run: true,
            can_crouch: true,
            sticky_use: false,
            sticky_hack: false,
            fast_access,
            // Armed on BOTH sides on purpose: if the arrows still followed the weapon, the two
            // halves of this test could not disagree at all.
            weapon_icon: Some("weapons/maca".to_owned()),
            ammo_text: "9x19".to_owned(),
            shot_costs: [Some(10), Some(5), None],
            active_is_weapon: true,
            fire_mode: 0,
            current_mp: 40,
            can_reload: false,
        };
        let arrows_enabled = |hud: &Hud| {
            (
                hud.screen.widget("up_arrow").expect("up_arrow").enabled,
                hud.screen.widget("down_arrow").expect("down_arrow").enabled,
            )
        };

        let mut hud = hud();
        hud.sync(&HudState {
            selected: Some(armed_body(false)),
            ..HudState::default()
        });
        assert_eq!(
            state_of(&hud, "backpack"),
            0,
            "the flag is down: not pressed"
        );
        assert_eq!(arrows_enabled(&hud), (false, false));
        assert_eq!(state_of(&hud, "up_arrow"), 2, "disabled -> grey");
        assert_eq!(state_of(&hud, "down_arrow"), 2);

        hud.sync(&HudState {
            selected: Some(armed_body(true)),
            ..HudState::default()
        });
        assert_eq!(state_of(&hud, "backpack"), 1, "the flag is up: pressed");
        assert_eq!(arrows_enabled(&hud), (true, true));
        assert_eq!(state_of(&hud, "up_arrow"), 0);
        assert_eq!(state_of(&hud, "down_arrow"), 0);
    }

    /// ⭐ 2026-08-14 ≙ `WeaponSelector`'s class branch: the three fire-mode buttons belong to the
    /// WEAPON arm (`sub_56F860`) alone, so an active item that is not a weapon leaves them grey
    /// **even though it has an icon of its own**.
    ///
    /// The prices are left `Some` on the non-weapon side on purpose: that is the mutant this test
    /// exists for. A gate written as `weapon_icon.is_some() && shot_costs[i].is_some()` — which is
    /// what this file had until 2026-08-14 — lights all three here.
    #[test]
    fn the_fire_mode_buttons_follow_the_active_items_class_not_its_icon() {
        let body = |active_is_weapon: bool| SelectedBody {
            wounds: [0, 0, 0, 0],
            effects: 0,
            running: false,
            crouching: false,
            can_run: true,
            can_crouch: true,
            sticky_use: false,
            sticky_hack: false,
            fast_access: true,
            // An icon on BOTH sides: a grenade under the quick-access cursor really is drawn.
            weapon_icon: Some("things/granate".to_owned()),
            ammo_text: String::new(),
            shot_costs: [Some(10), Some(5), Some(7)],
            active_is_weapon,
            fire_mode: 0,
            current_mp: 40,
            can_reload: false,
        };
        let enabled = |hud: &Hud, name: &str| hud.screen.widget(name).expect(name).enabled;

        let mut hud = hud();
        hud.sync(&HudState {
            selected: Some(body(true)),
            ..HudState::default()
        });
        for name in ["aimshot", "snapshot", "autoshot"] {
            assert!(enabled(&hud, name), "a weapon prices and enables {name}");
        }

        hud.sync(&HudState {
            selected: Some(body(false)),
            ..HudState::default()
        });
        for name in ["aimshot", "snapshot", "autoshot"] {
            assert!(
                !enabled(&hud, name),
                "{name} must be grey while the active item is not a weapon"
            );
        }
        assert_eq!(state_of(&hud, "aimshot"), 2, "disabled -> grey");
        assert!(
            hud.screen.widget("weapon_icon").expect("icon").visible,
            "...and the item is still SHOWN -- the icon is not what the buttons follow"
        );
    }

    /// F5: widget `13` is the fast-access toggle, and nothing on the panel opens the inventory.
    #[test]
    fn button_13_is_the_fast_access_toggle_and_no_button_opens_the_inventory() {
        assert_eq!(button_action(13), Some(HudAction::ToggleFastAccess));
        for button in 0..BUTTONS.len() {
            let action = button_action(button);
            assert!(action.is_some(), "every shipped button resolves ({button})");
        }
        assert_eq!(button_action(BUTTONS.len()), None);
    }

    #[test]
    fn no_selection_is_the_reset_path_and_greys_everything() {
        let mut hud = hud();
        hud.set_toggle(0, true);
        hud.sync(&HudState::default());
        assert_eq!(state_of(&hud, "run"), 2, "disabled -> grey");
        assert_eq!(state_of(&hud, "head"), 0, "hidden");
        assert_eq!(text_of(&hud.screen, "ammo_desc"), "");
        assert!(!hud.screen.widget("weapon_icon").expect("icon").visible);
        assert_eq!(hud.live_monitors, 0);
    }

    #[test]
    fn a_click_on_the_hud_is_reported_and_a_click_on_the_world_is_not() {
        let mut hud = hud();
        hud.sync(&HudState {
            monitors: vec![MonitorRow {
                sys_name: "Anna".into(),
                ..MonitorRow::default()
            }],
            messages: vec!["x".to_owned()],
            ..HudState::default()
        });
        // At 640x480 nothing moves. `run_hot` covers 43,319..70,348 and lies over `run`.
        assert_eq!(
            hud.hit_test(50, 330),
            Some(HudHit::Widget("run_hot".to_owned()))
        );
        // The monitor is a panel of its own, on top of everything.
        assert_eq!(hud.hit_test(30, 25), Some(HudHit::Monitor(0)));
        // The middle of the map is not the interface.
        assert_eq!(hud.hit_test(400, 100), None);
        // `metal` is a `widget` row, born disabled: the click still lands ON the interface (the
        // frame is opaque) but the widget may not act on it.
        assert_eq!(
            hud.hit_test(200, 470),
            Some(HudHit::Widget("metal".to_owned()))
        );
        assert!(!hud.accepts_input("metal"));
        // ...and with nothing selected the action buttons are off too, so a stray click on one
        // does nothing at all.
        assert!(!hud.accepts_input("run_hot"));
        assert_eq!(hud.act("run_hot", WidgetEvent::Press), None);
    }

    #[test]
    fn the_panels_follow_their_own_anchors_when_the_window_grows() {
        let hud = hud();
        // `PersonMonitor.txt` is `left_top` throughout: the stack never moves.
        assert_eq!(
            Hud::panel_offset(Hud::panel_link(&hud.monitors[0]), 1280, 720),
            (0, 0)
        );
        // ...and the second monitor sits one panel height plus two pixels below the first.
        assert_eq!(hud.monitor_offset(1), (0, 58));
        // `MessageWindow.txt` is `right_bottom`.
        assert_eq!(
            Hud::panel_offset(Hud::panel_link(&hud.message_window), 1280, 720),
            (640, 240)
        );
    }

    #[test]
    fn portrait_path_matches_the_three_shipped_suffixes() {
        assert_eq!(
            portrait_path("Anna", PortraitState::Normal),
            "pictures/interface/portraits/Anna.tga"
        );
        assert_eq!(
            portrait_path("Anna", PortraitState::Gray),
            "pictures/interface/portraits/Anna_gray.tga"
        );
        assert_eq!(
            portrait_path("Anna", PortraitState::Dead),
            "pictures/interface/portraits/Anna_dead.tga"
        );
        assert_eq!(portrait_path("", PortraitState::Normal), "");
        // Codes must stay the same as the original's.
        assert_eq!(PortraitState::Gray as i32, 0);
        assert_eq!(PortraitState::Normal as i32, 1);
        assert_eq!(PortraitState::Dead as i32, 2);
    }

    #[test]
    fn a_monitor_takes_the_portrait_of_the_body_it_shows() {
        let mut hud = hud();
        let row = MonitorRow {
            body: 0,
            health: 50,
            max_health: 50,
            movepoints: 10,
            max_movepoints: 10,
            selected: false,
            sys_name: "Anna".into(),
            portrait: PortraitState::Normal,
            in_vehicle: false,
            levelup: false,
            in_panic: false,
            in_movement: false,
        };
        hud.set_monitor(0, Some(&row), true, 0.0);
        let icon = hud.monitors[0].widget("icon").expect("icon");
        match &icon.body {
            Body::Static(art) => {
                assert_eq!(art.images, vec!["pictures/interface/portraits/Anna.tga"]);
                assert_eq!(art.state, 0);
            }
            other => panic!("expected Body::Static, got {other:?}"),
        }

        // With Dead state the path changes.
        let row_dead = MonitorRow {
            portrait: PortraitState::Dead,
            ..row
        };
        hud.set_monitor(0, Some(&row_dead), true, 0.0);
        let icon = hud.monitors[0].widget("icon").expect("icon");
        match &icon.body {
            Body::Static(art) => {
                assert_eq!(
                    art.images,
                    vec!["pictures/interface/portraits/Anna_dead.tga"]
                );
                assert_eq!(art.state, 0);
            }
            other => panic!("expected Body::Static, got {other:?}"),
        }
    }

    /// ⭐ A monitor with no portrait must lose the PICTURE and keep the WIDGET.
    ///
    /// The first version of this hid the widget, and the shipped-geometry test caught it:
    /// `icon`'s `16,11,50,45` is most of a `0,0,108,56` panel and `Screen::hit_test` skips an
    /// invisible widget, so a portrait-less monitor could not be clicked at all. The original never
    /// touches `icon`'s visibility either.
    #[test]
    fn a_monitor_without_a_sys_name_clears_its_portrait_but_keeps_the_widget() {
        let mut hud = hud();
        let row = MonitorRow {
            body: 0,
            health: 50,
            max_health: 50,
            movepoints: 10,
            max_movepoints: 10,
            selected: false,
            sys_name: String::new(),
            portrait: PortraitState::Normal,
            in_vehicle: false,
            levelup: false,
            in_panic: false,
            in_movement: false,
        };
        hud.set_monitor(0, Some(&row), true, 0.0);
        let icon = hud.monitors[0].widget("icon").expect("icon");
        assert!(icon.visible, "an empty sys_name must NOT hide the icon");
        match &icon.body {
            Body::Static(art) => assert!(art.images.is_empty(), "{:?}", art.images),
            other => panic!("expected Body::Static, got {other:?}"),
        }
        // ...and it still answers a click, which is the whole reason the widget stays.
        assert!(hud.monitors[0].hit_test(30, 25).is_some());

        // Going from a portrait BACK to none clears it, rather than leaving the last one up.
        let row_ok = MonitorRow {
            sys_name: "Anna".into(),
            ..row.clone()
        };
        hud.set_monitor(0, Some(&row_ok), true, 0.0);
        match &hud.monitors[0].widget("icon").expect("icon").body {
            Body::Static(art) => {
                assert_eq!(art.images, vec!["pictures/interface/portraits/Anna.tga"]);
            }
            other => panic!("expected Body::Static, got {other:?}"),
        }
        hud.set_monitor(0, Some(&row), true, 0.0);
        match &hud.monitors[0].widget("icon").expect("icon").body {
            Body::Static(art) => assert!(art.images.is_empty(), "{:?}", art.images),
            other => panic!("expected Body::Static, got {other:?}"),
        }
    }
}
