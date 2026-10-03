//! Состояние HUD: выбранное тело, строки мониторов, портреты, тексты стоимости и ходов.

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

/// Что монитор бойца пишет в `movepoints`/`maxmovepoints`, **пока боя нет**.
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
/// Независимое подтверждение, что режим влияет ровно на эти два поля: [ДИЗ] `sub_467AF0`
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
    /// W5c: строки панелей `VehicleMonitor` — ЧЛЕНСТВО списком-состоянием
    /// `HackVehicleMgr` (событийный ростер сцены), а значения — живые, как у
    /// [`Self::monitors`]. Порядок = порядок добавления (порядок взлома).
    pub vehicles: Vec<VehicleRow>,
    /// п.15: показания глобального тактового счётчика ≙ `dword_70D960` — топливо мигания
    /// `levelup` ([ПСК sub_467800]: переворот фазы, когда `dword_70D960 − штамп > 0.5`).
    /// Порт подаёт сюда [`crate::level::scene::GameScene::clock_seconds`] — свою модель того
    /// же аккумулятора.
    pub clock_seconds: f32,
    /// How far the pane is drawn out, in PIXELS of visible height —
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
    /// The ACTIVE item, i.e. `sub_516A10(storage, 0x7FF)` as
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
    /// A grenade or a medikit under the quick-access cursor HAS an icon and must still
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
    /// ≙ бит 0 слова статуса записи (`sub_4682A0` развилки `0x468323..0x468355`):
    /// боец сидит в носителе — панель зажигает виджет `invehicle`
    /// (`pictures/interface/GameScreen/invehicle.tga`), и КЛИК по панели выделяет сидящего
    /// (единственный способ: с сетки он снят).
    pub in_vehicle: bool,
    /// п.15 аудита (docs/archive/audit/2026-09-28-port-vs-original-audit.md §A9) ≙ бит 2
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

/// п.15: период переворота фазы мигания `levelup` — [ПСК sub_467800]:
/// `if (*(float*)&dword_70D960 − штамп) > 0.5 → toggle`. Порт подаёт вместо счётчика кадров
/// свою модель того же аккумулятора — `clock_seconds` в секундах, так что полпериода = 0.5 с.
pub const LEVELUP_BLINK_PERIOD: f32 = 0.5;

/// W5c: одна строка `VehicleMonitor` — содержимое, которое порт кладёт в панель пула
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

/// W5c: сколько панелей `VehicleMonitor` строит `sub_461C70` — тот же ctor строит их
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
/// Селектор кода `0` ПРОЧИТАН — это «жив, но не выделен». [ДИЗ] развилка `0x4683FB`;
/// состояние пишет `Icon::setPortrait` (`0x4668C0`) по событию `0x0B` от `ActiveContext::SetActive`
/// (`0x51F950`), которое поднимают `Selector` (`sub_572F80`) и `Deselector` (`sub_571F50`).
/// Прежняя редакция этой строки утверждала,
/// что «селектор кода 0 в оригинале не прочитан», и из-за неё порт не производил `Gray` ни разу.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PortraitState {
    Gray = 0,
    #[default]
    Normal = 1,
    Dead = 2,
}

/// The gap between two stacked monitors — `i * (region.bottom - region.top + 2)` in `sub_461C70`.
pub(super) const MONITOR_GAP: i32 = 2;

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

/// Портрет ЛИСТА ПЕРСОНАЖА — большой, не монитора.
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
pub(super) fn printf_0_3d(value: i32) -> String {
    let sign = if value < 0 { "-" } else { "" };
    format!("{sign}{:03}", value.unsigned_abs())
}

/// Что ЭКРАН ГЕРОЯ (`InventoryScreen.txt`) пишет в текстовый виджет `move`.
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
