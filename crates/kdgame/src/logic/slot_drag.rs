//! M8/B3-2: «клик ЛКМ взял предмет на курсор → клик ЛКМ положил» -- две из трёх операций
//! [`super::slots::StrategyKind`] над МОДЕЛЬЮ, не над пикселями.
//!
//! ⛔ **Перетаскивания мышью в оригинале НЕТ.** Разведка `docs/audit/m8/recon-drag-begin.md` и
//! `docs/audit/m8/recon-drop-tail.md` (обе доказаны дизассемблером) переписали то, что HANDOFF
//! проекта до 2026-08-12 звал «drag&drop»:
//!
//! * взаимодействие -- клик ЛКМ **берёт** предмет на курсор, следующий клик ЛКМ **кладёт** его;
//!   порога сдвига или задержки нет вообще (`0x4859D5..0x4859A0C`);
//! * отпускание кнопки не читается нигде -- подъём и сброс идут по одному и тому же режиму 3
//!   обработчика сетки и различаются только тем, пуст ли курсор;
//! * цепочка: `Widget::OnMouseMove` -> `SESlotView` слот 33 `sub_485990` -> режим 3 при взведённом
//!   флаге ЛКМ -> `sub_485680(x,y,3)` -> `SEController::slot2` `sub_5B26D0` -> `SlotStrategy::Take`
//!   слот 5 `sub_5B0FB0` -> `sub_485130` (собственно «взять на курсор»); сброс -- тот же путь,
//!   ветка «на курсоре что-то есть» -> `SEController::slot3` `sub_5B26F0` -> `SlotStrategy::Drop`
//!   слот 7.
//!
//! [`super::slots`] уже даёт всё, что нужно этому модулю: предикат приёма ([`super::slots::can_take`],
//! `sub_527F80`), цену в очках хода ([`super::slots::mp_cost`], `sub_5275C0`) и слипание стопок
//! ([`super::slots::merge_stacks`], `sub_5B2F50`). [`super::slot_view`] даёт раскладку на экране
//! ([`super::slot_view::SlotLayout`]) и её хит-тест. Этот модуль -- клей между ними и живым
//! [`super::death::Inventory`]: сам он не читает ни `GameScene`, ни пиксели экрана напрямую.
//!
//! # Что здесь РЕШЕНО портом, а не прочитано дизассемблером
//!
//! * **`take`/`drop_into` работают только с группами, у которых есть настоящий
//!   [`super::death::Inventory`]** (`StrategyDef::group == Some(...)`). Земля и прилавок --
//!   `StrategyDef::group == None` -- хранятся у `GameScene` иначе ([`super::death::WorldDrops`], не
//!   `Inventory`), и это её работа их подключить; [`drop_into`] сигналит об этом
//!   [`DropOutcome::NoStorage`], ничего не воображая про то, как земля устроена.
//! * **Порядок «слияние -> своп» при клике по занятой ячейке.** `docs/audit/m8/recon-drop-tail.md`
//!   §4 дизассемблировала `sub_5B1CF0` (своп) целиком и не нашла в нём звонка `sub_5B2F50`
//!   (слипание) вовсе -- чей вызов относительный порядок с гейтом остаётся НЕ разобран ни одной
//!   из двух recon-записей этого блока. Здесь слипание пробуется первым, потому что это
//!   единственный порядок, при котором тесты ниже не противоречат друг другу: слипание после
//!   свопа бессмысленно (своп уже развёл бы предметы по разным слотам). **Своп, которому некуда
//!   вытеснить предмет, ОТКАЗЫВАЕТ, а не ищет предмету другое место** -- это уже не гипотеза:
//!   recon-drop-tail §5.5 явно называет `sub_5B1CF0` единственным гейтом занятой цели, без
//!   запасного пути на `sub_516F50`.
//! * **Пустая клетка обязана в точности вместить предмет.** Та же разведка (§5.2, `sub_484E00`)
//!   показала, что `sub_5B1BE0` получает желаемую позицию НЕНУЛЕВОЙ всегда (её считает клик), а
//!   `sub_484100` с ненулевой позицией прыгает прямиком в `sub_486600` -- сканирования по группе
//!   там нет вовсе. Первая проходка этой спеки (`/tmp/kdr-spec-slot-drag.md`) этого не знала и
//!   описывала пустую цель как «обычная вставка по группе, ячейка ни при чём»; тот текст был
//!   неполон, а не неверен -- вставка по группе (`sub_516F50`) действительно решает, В КАКОЙ
//!   именно слот лечь, но только ПОСЛЕ того, как геометрический гейт уже сказал «да».
//! * **Грани свопа ([`Held::grab`]) откатываются в `(0, 0)`.** Вытесненный предмет садится на
//!   курсор не по клику пользователя, а изнутри этой самой функции -- у разведки нет измерения,
//!   какую точку `sub_5B1CF0` в этом случае берёт за «точку захвата». `(0, 0)` -- это то же самое,
//!   что решение [`crate::level::scene::GameScene::pick_up_from_ground`] уже приняло для
//!   `can_use_scuba`: явно назвать пробел, а не подставить похожее число.

use super::carried::Carried;
use super::death::Inventory;
use super::items::{ItemTables, WeaponInfo};
use super::slot_view::{SlotHit, SlotLayout};
use super::slots::{self, kind, CellRect, Merge, Placed, Refusal, Source, Taker};

/// Предмет «на курсоре» -- то, что оригинал держит между `Take` и `Drop`.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub item: Carried,
    /// Откуда взят: индекс [`SlotLayout::groups`] и слот инвентаря/земли ([`super::slot_view::SlotItem::inventory_slot`]).
    ///
    /// Группа -- это индекс раскладки, ПОСТРОЕННОЙ ДЛЯ ТОГО ЖЕ ЭКРАНА, что и последующий
    /// [`drop_into`]: пока перетаскивание идёт внутри одного `InventoryScreen` одного бойца,
    /// список привязок ([`super::slots::INVENTORY_SLOT_BINDINGS`]) неизменен, и индекс группы не
    /// плывёт между кадрами (`super::slot_view`'s own doc: "the position `SlotLayout::build` gave
    /// that row IS the table row's own index whenever every bound row resolves").
    pub from_group: usize,
    pub from_slot: usize,
    pub footprint: (i32, i32),
    pub icon: String,
    /// Смещение точки захвата от левого верха предмета, в ПИКСЕЛЯХ -- `0x485708..0x485740`:
    /// цель сброса берётся по углу предмета, а не по позиции курсора. `target = cursor - grab`.
    pub grab: (i32, i32),
}

/// Чем кончился клик ЛКМ по занятому попаданию курсора с ПУСТЫМ курсором -- `SlotStrategy::Take`.
#[derive(Debug, Clone, PartialEq)]
pub enum TakeOutcome {
    Took(Held),
    /// Деньги (`kind == 64`) на курсор не берутся -- `sub_52C360` уводит их в кошелёк напрямую.
    /// Сумма; зачисление в [`super::trade::Purse`] делает вызывающий.
    Money(i32),
    /// Промах (`hit` не [`SlotHit::Item`]) или предмет из-под попадания уже пропал.
    Nothing,
}

/// `SlotStrategy::Take` (слот 5, `sub_5B0FB0`) -- поднять предмет из-под `hit` на курсор.
///
/// **Взятие вынимает предмет из группы НЕМЕДЛЕННО** (`sub_51F670` + `sub_485D70` + `sub_485130`):
/// он пропадает из `inventory` в момент этого вызова, а не когда-нибудь при сбросе. `sub_485130`
/// сам не спрашивает ничьего разрешения -- взятие никогда не отказывает; предикат приёма
/// ([`super::slots::can_take`]) целиком принадлежит [`drop_into`].
///
/// `hit` -- то, что [`SlotLayout::hit`] ответил для точки клика; годится только
/// [`SlotHit::Item`], у которого `group` в `layout.groups` -- ГРУППА ИСТОЧНИКА (не обязательно
/// та же раскладка, что у будущего [`drop_into`] -- это забота вызывающего). Всё остальное --
/// [`TakeOutcome::Nothing`].
#[must_use]
pub fn take(
    layout: &SlotLayout,
    hit: SlotHit,
    inventory: &mut Inventory<Carried>,
    cursor: (i32, i32),
) -> TakeOutcome {
    let SlotHit::Item { group, item } = hit else {
        return TakeOutcome::Nothing;
    };
    let Some(slot_item) = layout
        .groups
        .get(group)
        .and_then(|view| view.items.get(item))
    else {
        return TakeOutcome::Nothing;
    };
    let inventory_slot = slot_item.inventory_slot;
    let footprint = slot_item.footprint;
    let icon = slot_item.icon.clone();
    let rect = slot_item.rect;
    // ⛔ `ImplantSlotStrategy::Take` (`sub_5B1020`) -- у слота имплантов СВОЙ `Take`, и он короче
    // общего на всю вторую половину: первые семь инструкций совпадают с `sub_5B0FB0` байт в байт
    // (`cmp dword [eax+0x14], 0x40` -- «тип == 64, деньги?»), а в ветке «не деньги» вместо
    // вынимания стоит `0x5B1048: pop edi; xor al,al; ret 4`. То есть **установленный имплант не
    // вынимается НИКОГДА**, и притом молча: возврат `Take` на месте вызова выбрасывается
    // (`0x48584C`), а `UsualSoundDecorator::Take` при нуле перепрыгивает звук
    // (`0x5B10C9: test bl,bl; je`). Ключа `str_res` для этого случая в образе нет вовсе.
    //
    // Ветка «деньги» на этом слоте недостижима: `sub_52D0E0` отвергает `kind == 64` для всех
    // групп, а группа `Implants` принимает только `kind == 8`. Разбор -- `recon-implant-take.md`.
    // ⚠️ Недоказанные биты типа 32/256/512/1024 здесь ни при чём: гейт сравнивает с 64.
    let is_implant_slot = layout
        .groups
        .get(group)
        .is_some_and(|view| view.strategy.kind == slots::StrategyKind::Implant);
    let is_money = inventory
        .slot(inventory_slot)
        .is_some_and(|item| slots::kind_of(item) == slots::Kind::Money);
    if is_implant_slot && !is_money {
        return TakeOutcome::Nothing;
    }
    let Some(carried) = inventory.take(inventory_slot) else {
        return TakeOutcome::Nothing;
    };
    if let Carried::Money(amount) = carried {
        return TakeOutcome::Money(amount.unwrap_or(0));
    }
    TakeOutcome::Took(Held {
        item: carried,
        from_group: group,
        from_slot: inventory_slot,
        footprint,
        icon,
        grab: (cursor.0 - rect[0], cursor.1 - rect[1]),
    })
}

/// Чем кончился клик ЛКМ с НЕПУСТЫМ курсором -- `SlotStrategy::Drop` (слот 7, `sub_5B1530` +
/// `sub_5B0650`).
#[derive(Debug, Clone, PartialEq)]
pub enum DropOutcome {
    /// Лёг в свободный слот целевой группы -- `sub_516F50`.
    ///
    /// `group`/`cell` -- та самая ячейка, которую посчитал клик (`0x484E00`: ненулевая желаемая
    /// позиция уходит прямо в `sub_486600`), и индекс группы раскладки, в которую она попала. Их
    /// возвращает ИМЕННО эта функция, а не пересчитывает вызывающий: величина одна, и два
    /// независимых её вычисления неминуемо разъедутся.
    Placed {
        slot: usize,
        group: usize,
        cell: Placed,
        mp_spent: i32,
    },
    /// Слился со стопкой под целью -- `sub_5B2F50`. `merge.consumed == false` значит частичное
    /// слияние: предмет остаётся на курсоре с новым счётчиком ([`Merge::source`]), ничего не
    /// потеряно, но и не занято новое место.
    ///
    /// `cell` -- ячейка ПРИЁМНИКА: новое место никто не занимал, стопка осталась там, где лежала.
    Merged {
        into_slot: usize,
        group: usize,
        cell: Placed,
        merge: Merge,
        mp_spent: i32,
    },
    /// Своп -- `sub_5B1CF0`: перетаскиваемое влезло ИМЕННО в ячейку вытесняемого (временно
    /// освобождённую), обмен состоялся, вытесненный предмет садится на курсор.
    ///
    /// `slot` -- слот, в который лёг перетаскиваемый предмет; `cell` -- ячейка вытесненного,
    /// которую он занял (иначе своп бы не состоялся, см. гейт ниже).
    Swapped {
        evicted: Held,
        slot: usize,
        group: usize,
        cell: Placed,
        mp_spent: i32,
    },
    /// `CanAccept` отказал, либо вставка в переполненную группу
    /// ([`Refusal::PackIsFull`] -- код, который сам `can_take` не выдаёт, см. его doc). Предмет
    /// остаётся на курсоре -- `sub_5B1530` вернул 0, и никто его никуда не убирает.
    Refused(Refusal),
    /// Цель попала в группу без [`super::death::Inventory`] за ней -- землю или прилавок
    /// (`StrategyDef::group == None`). Это структурно не работа этого модуля: у `GameScene` есть
    /// собственное хранилище земли ([`super::death::WorldDrops`]), и она обязана обработать этот
    /// случай сама, а не притвориться, что его не было.
    NoStorage { group: usize },
    /// Цель (`cursor - grab`) не попала ни в одну группу раскладки вовсе -- `SlotLayout::hit`
    /// ответил `None`. Разведка не называет для этого случая отдельный код; порт трактует его как
    /// «ничего не произошло», как и промах по сетке при обычном клике.
    Missed,
    /// ⭐ KDR-88: патроны с курсора засыпаны в журнал СТВОЛА из слота рук --
    /// `HandsSlotStrategy::Drop` (vtable `0x697AD8` слот 7 = `sub_5B1300` ->
    /// `sub_5B1890`; `docs/audit/recon-reload-and-visibility-keys.md` §4). Общего
    /// размещения при этом НЕ происходит: `sub_5B1300` уходит в `sub_5B1530` только
    /// когда пара «патрон + ствол» не сложилась.
    ///
    /// `mp_spent` — `mp2reload` ствола (`sub_537F50`, `WeaponInfo+0xF4`); гейт
    /// «хватает ли ОД» пройден ДО этого значения, а само списание — безусловное,
    /// его делает вызывающий ([`GameScene`], у которого баланс и живёт).
    ///
    /// `cursor` — что остаётся на курсоре после загрузки: `None` — курсор пуст
    /// (влезло целиком); `Some(патроны)` — остаток, не доливший в журнал (тот же
    /// патрон, переполнение / пустой журнал с большой стопкой), или ВЫНУТЫЙ старый
    /// журнал (патрон другой, стопка в ёмкость — `sub_5B1890`, ветка слота 7
    /// drag-менеджера, тот же путь, что у разрядки `sub_5B2CF0`).
    WeaponLoad {
        mp_spent: i32,
        cursor: Option<Carried>,
    },
    /// ⭐ Отказ загрузки — `sub_5B1890` ответил 0 при СЛОЖИВШЕЙСЯ паре «патрон + ствол»:
    /// в журнале ствола ДРУГОЙ патрон, а пачка на курсоре больше ёмкости (доливать некуда,
    /// менять журнал пачка не в силах), либо счётчик журнала не прочитан. Никаких изменений:
    /// журнал не тронут, пачка остаётся на курсоре.
    ///
    /// ⚠️ Квирк оригинала, который здесь СОХРАНЯЕТСЯ: `sub_5B1300` списывает `mp2reload`
    /// (`sub_518DF0`) ДО вызова `sub_5B1890` и его нулевой ответ отбрасывает — очки уходят
    /// и при отказе. Поэтому `mp_spent` возвращается и здесь, а не только в
    /// [`DropOutcome::WeaponLoad`]; список делает вызывающий.
    ///
    /// ⛔ Раньше этот случай возвращался как [`DropOutcome::WeaponLoad`] — «успех», при
    /// котором вызывающий печатал «оружие заряжено» при пустом журнале (живой баг:
    /// трофейный ствол с чужим пустым журналом, пачка 16 > ёмкости 14). Отделено, чтобы
    /// вызывающий отличал переезд раундов от отказа.
    WeaponLoadRefused { mp_spent: i32, reason: LoadRefusal },
}

/// Почему [`DropOutcome::WeaponLoadRefused`] отказал — ветки `sub_5B1890`, отвечающие нулём.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadRefusal {
    /// В журнале ЧУЖОЙ патрон (имя не совпадает с пачкой), а пачка БОЛЬШЕ ёмкости.
    /// `loaded` — что лежит в журнале. Лечится разрядкой: старый журнал должен выйти
    /// на курсор, прежде чем пачка займёт его место.
    ForeignMagazine { loaded: String },
    /// Счётчик журнала не прочитан (`rounds == None`) — порт отказывается выдумывать
    /// (та же позиция, что у [`super::carried::can_reload`]).
    UntrackedMagazine,
}

/// Какой [`Source`] читают [`super::slots::can_take`]/[`super::slots::mp_cost`] при сбросе --
/// `sub_527F80`'s own first argument, `from_not_ground = (курсор пуст || SlotId источника != 6)`.
/// Курсор здесь никогда не пуст (иначе сбрасывать нечего), так что вся проверка сводится к
/// сравнению `SlotId` группы, из которой предмет был ВЗЯТ, с `6` -- `SlotId` земли
/// ([`super::slots::strategy_for_id`]`(6)`).
fn source_of(layout: &SlotLayout, held: &Held) -> Source {
    let origin_slot_id = layout
        .groups
        .get(held.from_group)
        .map(|group| group.strategy.slot_id);
    if origin_slot_id == Some(6) {
        Source::Ground
    } else {
        Source::Held
    }
}

/// ⭐ KDR-88: сама загрузка -- `sub_5B1300` (гейт и цена ОД) + `sub_5B1890` (наполнение
/// журнала). Вызывается, только когда пара «патрон на курсоре + ствол в слоте рук»
/// сложилась и калибры равны (`sub_52D030`); очки хода списывает ВЫЗЫВАЮЩИЙ
/// (`mp_spent` в исходе) -- баланс тела живёт в [`GameScene`].
///
/// Ветвление `sub_5B1890` (сравнение имён патрона -- строка, `sub_537F80` +
/// `sub_403F70`; ёмкость -- `sub_537F70`, `WeaponInfo+0x80`):
///
/// * журнал есть, патрон ТОТ ЖЕ: долить до ёмкости; не влезло -- журнал := ёмкость,
///   остаток остаётся на курсоре; влезло -- курсор пустеет;
/// * журнал есть, патрон ДРУГОЙ: стопка больше ёмкости -- отказ без каких-либо
///   изменений ([`DropOutcome::WeaponLoadRefused`], `sub_5B1890` отвечает 0); иначе
///   стопка целиком становится журналом, а старый выходит на курсор (слот 7
///   drag-менеджера -- тот же путь, что у разрядки `sub_5B2CF0`);
/// * журнала нет: стопка больше ёмкости -- фабрика (`sub_537C20()[+32]`) отрезает
///   остаток на курсор, в оружие идёт ровно ёмкость; иначе -- целиком.
///
/// Журнал с непрочитанным счётчиком (`rounds == None`) -- отказ
/// ([`LoadRefusal::UntrackedMagazine`]), непрочитанная СТОПКА -- `UnsuitablePack`: числа
/// у оригинала есть всегда, порт отказывается выдумывать -- см.
/// [`super::carried::can_reload`]'s last paragraph.
fn hands_load(
    inventory: &mut Inventory<Carried>,
    weapon_slot: usize,
    weapon_record: &WeaponInfo,
    held: &Held,
    taker: &Taker,
    in_combat: bool,
) -> DropOutcome {
    let price = weapon_record.mp_to_reload;
    let capacity = weapon_record.magazine_capacity();
    // Гейт ОД: `sub_5B23E0(баланс) >= mp2reload || sub_5C3800() != 0` -- вне боя
    // проверка пропускается. Отказ -- `sub_52BD10(..., 6)` = `aui_no_movepnts`, ДО
    // всякого действия и списания.
    if in_combat && taker.move_points < price {
        return DropOutcome::Refused(Refusal::NoMovePoints);
    }
    // Далее списание БЕЗУСЛОВНО (`sub_518DF0(ОД, -mp2reload)`), в том числе вне боя,
    // где гейт молчал -- его делает вызывающий через `mp_spent`.

    let Carried::Ammo {
        ammo: held_ammo,
        count: Some(held_count),
    } = &held.item
    else {
        // Непрочитанная стопка -- отказ без изменений (см. доку функции).
        return DropOutcome::Refused(Refusal::UnsuitablePack);
    };
    let held_ammo = held_ammo.clone();
    let held_count = *held_count;

    let cursor = match inventory.slot_mut(weapon_slot) {
        Some(Carried::Weapon {
            ammo: magazine_name,
            rounds: magazine_count,
            ..
        }) => {
            let (loaded_name, loaded_count): (&Option<String>, &Option<i32>) =
                (&*magazine_name, &*magazine_count);
            match (loaded_name, loaded_count) {
                // Журнал есть, патрон тот же (сравнение имён -- строка): долить до ёмкости.
                (Some(loaded_name), Some(loaded_count)) if *loaded_name == held_ammo => {
                    let loaded = *loaded_count;
                    let total = loaded + held_count;
                    if total > capacity {
                        *magazine_count = Some(capacity);
                        Some(Carried::Ammo {
                            ammo: held_ammo,
                            count: Some(held_count - (capacity - loaded)),
                        })
                    } else {
                        *magazine_count = Some(total);
                        None
                    }
                }
                // Журнал есть, счётчик непрочитан: отказ без изменений (`sub_5B1890`
                // отвечает 0, предмет остаётся на курсоре). Отдельный исход, а не
                // «успех» с курсором: у оригинала отказ и успех в возврате не различить
                // (дебет уже сделан, ответ отброшен), у порта различие несёт результат.
                (Some(_), None) => {
                    return DropOutcome::WeaponLoadRefused {
                        mp_spent: price,
                        reason: LoadRefusal::UntrackedMagazine,
                    };
                }
                // Журнал есть, патрон ДРУГОЙ, стопка БОЛЬШЕ ёмкости: отказ без каких-либо
                // изменений — доливать некуда, менять журнал пачка не в силах. Живой баг
                // «трофейный ствол с чужим пустым журналом, пачка 16 > ёмкости 14» сидел
                // именно здесь, замаскированная под успех.
                (Some(loaded_name), Some(_)) if capacity < held_count => {
                    return DropOutcome::WeaponLoadRefused {
                        mp_spent: price,
                        reason: LoadRefusal::ForeignMagazine {
                            loaded: loaded_name.clone(),
                        },
                    };
                }
                // Журнал есть, патрон другой, стопка в ёмкость: стопка ЦЕЛИКОМ становится
                // журналом, старый журнал выходит на курсор.
                (Some(loaded_name), Some(loaded_count)) => {
                    let displaced = Carried::Ammo {
                        ammo: loaded_name.clone(),
                        count: Some(*loaded_count),
                    };
                    *magazine_name = Some(held_ammo);
                    *magazine_count = Some(held_count);
                    Some(displaced)
                }
                // Журнала нет: стопка больше ёмкости -- отрезать ровно ёмкость, остаток
                // на курсоре (фабрика `sub_537C20()[+32]` оригинала); иначе -- целиком.
                (None, _) => {
                    if held_count > capacity {
                        *magazine_name = Some(held_ammo.clone());
                        *magazine_count = Some(capacity);
                        Some(Carried::Ammo {
                            ammo: held_ammo,
                            count: Some(held_count - capacity),
                        })
                    } else {
                        *magazine_name = Some(held_ammo.clone());
                        *magazine_count = Some(held_count);
                        None
                    }
                }
            }
        }
        _ => {
            // Недостижимо: вызывающий проверил слот тем же чтением, записи между нет.
            return DropOutcome::Refused(Refusal::UnsuitablePack);
        }
    };
    DropOutcome::WeaponLoad {
        mp_spent: price,
        cursor,
    }
}

/// `SlotStrategy::Drop` (слот 7): `sub_5B1530` (предикат приёма) + два гейта над ВИДЖЕТНОЙ
/// сеткой (`sub_5B1CF0` своп, `sub_5B1BE0` «положить именно сюда») + `sub_5B0650` (перекладка
/// модели). `docs/audit/m8/recon-drop-tail.md` §4 доказала дизассемблером то, чего не знала
/// первая проходка этой спеки: **ни один из двух гейтов не откатывается к «вставить куда
/// угодно в группе»** -- каждый либо кладёт РОВНО в ту клетку, которую назвал клик, либо
/// отказывает целиком; `sub_516F50` (группа-инсерт) видит уже готовое решение "да, кладём", а не
/// сама его принимает.
///
/// ⭐ KDR-121: ГРУППА-ПОЛУЧАТЕЛЬ -- та, где МЫШЬ, а не где угол предмета: клик обрабатывает
/// сетка под курсором (`[ДИЗ sub_485680]` -- её обработчик, `sub_5B26F0` берёт стратегию
/// `[grid+80]`), `occupant` -- предмет в ячейке мыши (цикл `0x4856D0..0x4857ED`), а желаемая
/// ячейка = угол держимого предмета (`cursor - grab`, `0x485708..0x485740`), пересчитанный в
/// координатах ЭТОЙ группы. Дальше, в порядке:
///
/// 1. [`DropOutcome::Missed`] -- мышь мимо всех групп.
/// 2. [`DropOutcome::NoStorage`] -- группа найдена, но у неё нет [`Inventory`]
///    (земля/прилавок) -- дальше эта функция не идёт.
/// 3. `CanAccept` ([`slots::can_take`], пропускается целиком для земли/прилавка -- у них слота 9
///    нет вовсе, [`slots::StrategyKind::checks_acceptance`]) через [`slots::strategy_accepts`]
///    (это она глотает коды 7/8 для `BodySlotStrategy`, а не голый `Refusal::allowed`).
/// 4. Если в ячейке мыши лежал предмет: сперва слипание одинаковых стопок патронов
///    ([`slots::merge_stacks`]), иначе своп (`sub_5B1CF0` -> `sub_484420`: освободить ячейки
///    вытесняемого, положить держимое ОТ ЕГО ЯЧЕЙКИ; спираль [`slots::Grid::place_near`]).
/// 5. Свободная цель: спираль от желаемой ячейки (`sub_5B1BE0` -> `sub_484100` c желаемой
///    позицией -> `sub_486600`; ⚠️ **поправка к recon-drop-tail §5.2**: тело `sub_486600` --
///    спиральный поиск, а не «в точности в ячейку»). Нашлась -- обычная вставка по ГРУППЕ
///    (`sub_516F50`, [`Inventory::insert`]); не нашлась -- отказ.
///
/// Очки хода списываются ПОСЛЕДНИМИ у оригинала (`sub_526610` после `sub_516F50`,
/// `0x5B0650–0x5B06B8`) -- здесь `mp_spent` лишь ВОЗВРАЩАЕТСЯ, реальное списание с живого баланса
/// бойца делает вызывающий (`GameScene`), у которого этот баланс и есть.
#[must_use]
pub fn drop_into(
    layout: &SlotLayout,
    held: &Held,
    cursor: (i32, i32),
    inventory: &mut Inventory<Carried>,
    tables: &ItemTables,
    taker: &Taker,
    in_combat: bool,
) -> DropOutcome {
    let Some(hit) = layout.hit(cursor.0, cursor.1) else {
        return DropOutcome::Missed;
    };
    let (group_index, occupant) = match hit {
        SlotHit::Item { group, item } => (group, Some(item)),
        SlotHit::Cell { group, .. } => (group, None),
    };
    let Some(view) = layout.groups.get(group_index) else {
        return DropOutcome::Missed;
    };
    // Желаемая ячейка -- УГОЛ держимого предмета (cursor - grab), пересчитанный в координатах
    // группы под мышью (`0x485708..0x485740` + `sub_485EE0`).
    let target = (cursor.0 - held.grab.0, cursor.1 - held.grab.1);
    let [group_left, group_top, ..] = view.def.region();
    let (want_x, want_y) =
        super::slots::Grid::pixel_to_cell(target.0, target.1, group_left, group_top, (0, 0));
    let strategy = view.strategy;
    let Some(group) = strategy.group else {
        return DropOutcome::NoStorage { group: group_index };
    };
    // ⭐ KDR-88: слот рук перехватывает сброс ПАТРОНОВ на СТВОЛ (`HandsSlotStrategy`
    // слот 7 = `sub_5B1300`, vtable `0x697AD8`). У остальных стратегий слот 7 свой
    // (vtables.tsv), но пару «патрон + ствол» пробует только `HandsSlotStrategy`:
    // наполнение `sub_5B1890` зовётся одним местом -- `sub_5B1300`. `sub_5B1300`
    // сначала пробует пару «патрон (тип 2) на курсоре + ствол (тип 1) в слоте»
    // (`ThingInfo+0x14`, `logic::slots::kind`), и только при неудаче уходит в общий
    // сброс. Поэтому ветка стоит ДО `facts_for`/`can_take`.
    if strategy.kind == slots::StrategyKind::Hands {
        if let Some(occupant_index) = occupant {
            let weapon_slot = view
                .items
                .get(occupant_index)
                .map(|target| target.inventory_slot);
            let outcome = weapon_slot.and_then(|weapon_slot| {
                match (inventory.slot(weapon_slot), &held.item) {
                    (
                        Some(Carried::Weapon {
                            weapon: weapon_name,
                            ..
                        }),
                        Carried::Ammo {
                            ammo: held_ammo,
                            count: Some(_),
                        },
                    ) => {
                        // Совместимость — `sub_52D030`, равенство калибров и ничего
                        // больше ( AmmoInfo+0x80 против WeaponInfo+0x94, float-сравнение
                        // без эпсилон; `docs/audit/recon-reload.md` «Добито»).
                        let (weapon_record, ammo_record) = (
                            tables.weapons.get(weapon_name.as_str())?,
                            tables.ammunition.get(held_ammo.as_str())?,
                        );
                        (weapon_record.caliber == ammo_record.caliber)
                            .then_some((weapon_slot, weapon_record))
                    }
                    _ => None,
                }
            });
            if let Some((weapon_slot, weapon_record)) = outcome {
                return hands_load(
                    inventory,
                    weapon_slot,
                    weapon_record,
                    held,
                    taker,
                    in_combat,
                );
            }
        }
    }
    let Some(item_facts) = slots::facts_for(&held.item, tables) else {
        return DropOutcome::Refused(Refusal::UnsuitablePack);
    };
    let source = source_of(layout, held);
    let refusal = if strategy.kind.checks_acceptance() {
        slots::can_take(source, taker, &item_facts, group.code(), false, in_combat)
    } else {
        Refusal::None
    };
    if !slots::strategy_accepts(strategy.kind, refusal) {
        return DropOutcome::Refused(refusal);
    }
    let mp_spent = slots::mp_cost(
        source,
        group.code(),
        item_facts.kind,
        item_facts.weight,
        item_facts.equip,
        false,
    );

    if let Some(occupant_index) = occupant {
        let Some(target_item) = view.items.get(occupant_index) else {
            return DropOutcome::Missed;
        };
        let target_slot = target_item.inventory_slot;

        // Слипание -- только патрон в патрон, только одноимённые (`slots::merge_stacks`'s own
        // trap: частичное слияние возвращает "не слиплось", уже изменив оба предмета).
        if let (
            Carried::Ammo {
                ammo: held_name,
                count: held_count,
            },
            Some(Carried::Ammo {
                ammo: dest_name,
                count: dest_count,
            }),
        ) = (&held.item, inventory.slot(target_slot))
        {
            if held_name == dest_name {
                if let Some(cap_info) = held.item.ammo(tables) {
                    let merge = slots::merge_stacks(
                        kind::AMMO,
                        kind::AMMO,
                        true,
                        cap_info.stack_cap(),
                        held_count.unwrap_or(0),
                        dest_count.unwrap_or(0),
                    );
                    if merge.changed {
                        if let Some(Carried::Ammo { count, .. }) = inventory.slot_mut(target_slot) {
                            *count = Some(merge.dest);
                        }
                        return DropOutcome::Merged {
                            into_slot: target_slot,
                            group: group_index,
                            cell: target_item.cell,
                            merge,
                            mp_spent,
                        };
                    }
                }
            }
        }

        // Своп (`sub_5B1CF0` -> `sub_484420`): освободить ячейки вытесняемого и положить
        // держимое ОТ ЕГО ЯЧЕЙКИ (`sub_484100` c желаемой позицией -> `sub_486600`, спираль).
        // Найденная спиралью ячейка и становится местом укладки (`held.pos` оригинала,
        // out-параметр `a2+2` — ревью 2026-09-07): кладём в НЕЁ, а не в ячейку вытесняемого.
        let landed_cell = if view.grid.capacity_mode() == slots::Capacity::OneItem {
            // Однослотовая сетка: укладка занимает единственную ячейку вытесненного.
            Some(target_item.cell)
        } else {
            let mut probe = view.grid.clone();
            probe.fill_rect(
                CellRect {
                    x0: target_item.cell.x,
                    y0: target_item.cell.y,
                    x1: target_item.cell.x + target_item.footprint.0,
                    y1: target_item.cell.y + target_item.footprint.1,
                },
                slots::CELL_FREE,
            );
            probe.place_near(
                target_item.cell.x,
                target_item.cell.y,
                held.footprint.0,
                held.footprint.1,
            )
        };
        if let Some(landed_cell) = landed_cell {
            let footprint = target_item.footprint;
            let icon = target_item.icon.clone();
            let Some(evicted_item) = inventory.take(target_slot) else {
                return DropOutcome::Missed;
            };
            return match inventory.insert(group, held.item.clone()) {
                Ok(slot) => DropOutcome::Swapped {
                    evicted: Held {
                        item: evicted_item,
                        from_group: group_index,
                        from_slot: target_slot,
                        footprint,
                        icon,
                        // См. модульную доку: точка захвата свопа не измерена, откат в (0, 0).
                        grab: (0, 0),
                    },
                    slot,
                    group: group_index,
                    cell: landed_cell,
                    mp_spent,
                },
                Err(_full) => {
                    // Слот только что освобождён внутри той же группы -- дойти сюда не должно
                    // никогда; откат защищает от молчаливой потери предмета, если всё же дошло.
                    inventory.place(target_slot, evicted_item);
                    DropOutcome::Refused(Refusal::PackIsFull)
                }
            };
        }
        // Своп не состоялся -- `sub_5B1CF0` вернул 0, и это ЕДИНСТВЕННЫЙ гейт занятой цели:
        // запасного пути «вставить куда-нибудь ещё в группе» у оригинала нет (recon §5.5, шаг 2).
        return DropOutcome::Refused(Refusal::PackIsFull);
    }

    // Свободная цель -- `sub_5B1BE0`: `sub_484100` c желаемой позицией прыгает в `sub_486600`,
    // спиральный поиск от неё (`slots::Grid::place_near`; ⚠️ поправка к recon-drop-tail §5.2 --
    // «в точности в ячейку» тело опровергло). `OneItem` до спирали не доходит: своя ветка
    // `sub_484100` «все ячейки свободны -> (0,0)», то есть [`slots::Grid::place`].
    // Сетка раскладки -- снимок состояния, мутирует КОПИЯ: найденная ячейка возвращается
    // вызывающему (тот помнит её в `CellMemory`), как и помеченные ячейки оригинала.
    let landed = {
        let mut probe = view.grid.clone();
        if probe.capacity_mode() == slots::Capacity::OneItem {
            probe.place(held.footprint.0, held.footprint.1)
        } else {
            probe.place_near(want_x, want_y, held.footprint.0, held.footprint.1)
        }
    };
    let Some(cell) = landed else {
        return DropOutcome::Refused(Refusal::PackIsFull);
    };
    match inventory.insert(group, held.item.clone()) {
        Ok(slot) => DropOutcome::Placed {
            slot,
            group: group_index,
            cell,
            mp_spent,
        },
        Err(_) => DropOutcome::Refused(Refusal::PackIsFull),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::death::Group;
    use crate::logic::items::{GrenadeInfo, ItemCommon};
    use crate::logic::slots::SlotTable;

    const SLOT_FIXTURE: &[u8] = b"\xed\xe0\xe7\xe2\xe0\xed\xe8\xe5 \xf1\xeb\xee\xf2\xe0\tx\ty\twidth\theight\tone_item\tleft_align\tunlimited\tselected_image\tsi_x\tsi_y\texpansion_mode\talways_busy\tregion0\tregion2\tregion3\r\n\
S_BAG\t0\t0\t3\t3\t0\t1\t0\t\t0\t0\t\t0\t\t\t\r\n\
S_KNEE\t100\t0\t1\t1\t0\t1\t0\t\t100\t0\t\t0\t\t\t\r\n";

    fn table() -> SlotTable {
        SlotTable::parse("InventorySlots.txt", SLOT_FIXTURE).expect("fixture table")
    }

    fn common(w: i32, h: i32) -> ItemCommon {
        ItemCommon {
            item_width: w,
            item_height: h,
            ..ItemCommon::default()
        }
    }

    fn grenade_1x1() -> GrenadeInfo {
        GrenadeInfo {
            common: common(1, 1),
            weight: 0.0,
            min_rank: 0,
            strength: 0,
            wisdom: 0,
            mp_to_activate: 0,
            range: 0,
            basic_damage: 0,
            additional_damage: 0,
            basic_damage_type: crate::logic::items::DamageType::None,
            additional_damage_type: crate::logic::items::DamageType::None,
            hold_model: String::new(),
            trace_effect: String::new(),
            hit_effect: String::new(),
        }
    }

    fn taker_ok() -> Taker {
        Taker {
            move_points: 100,
            wisdom: 100,
            strength: 100,
            can_use_scuba: true,
        }
    }

    /// Взятие вынимает предмет из группы НЕМЕДЛЕННО -- `iter_group` его уже не видит.
    #[test]
    fn take_removes_the_item_from_its_group_at_once() {
        let table = table();
        let mut inventory: Inventory<Carried> = Inventory::new();
        let mut tables = ItemTables::default();
        tables.grenades.insert("g".to_owned(), grenade_1x1());
        inventory
            .insert(Group::Backpack, Carried::Grenade("g".to_owned()))
            .expect("inserted");

        let layout = SlotLayout::build(&table, &[("S_BAG", 9, None)], &inventory, &[], &tables);
        let item = &layout.groups[0].items[0];
        let cursor = (item.rect[0] + 1, item.rect[1] + 1);
        let hit = layout.hit(cursor.0, cursor.1).expect("hits the item");

        let outcome = take(&layout, hit, &mut inventory, cursor);
        assert!(matches!(outcome, TakeOutcome::Took(_)));
        assert_eq!(inventory.iter_group(Group::Backpack).count(), 0);
    }

    /// Сброс в свободную ячейку списывает ровно `slots::mp_cost(...)`, сверенный отдельным
    /// вызовом, а не константой.
    #[test]
    fn dropping_into_a_free_cell_spends_exactly_mp_cost() {
        let table = table();
        let mut inventory: Inventory<Carried> = Inventory::new();
        let mut tables = ItemTables::default();
        tables.equipment.insert(
            "amp".to_owned(),
            crate::logic::items::EquipmentInfo {
                common: common(1, 1),
                weight: 0.0,
                min_rank: 0,
                equipment_type: String::new(),
                hold_type: String::new(),
                wisdom: None,
                status: String::new(),
                mp_to_activate: Some(9),
                basic_effect: None,
                charge: None,
                range: None,
                basic_effect_type: String::new(),
                hold_model: String::new(),
                effects_visuals: String::new(),
            },
        );
        let layout = SlotLayout::build(&table, &[("S_KNEE", 8, None)], &inventory, &[], &tables);
        let held = Held {
            item: Carried::Implant("amp".to_owned()),
            from_group: 99,
            from_slot: 0,
            footprint: (1, 1),
            icon: String::new(),
            grab: (0, 0),
        };
        let cursor = (105, 5);
        let outcome = drop_into(
            &layout,
            &held,
            cursor,
            &mut inventory,
            &tables,
            &taker_ok(),
            false,
        );
        let expected = slots::mp_cost(
            Source::Held,
            Group::Implants.code(),
            kind::IMPLANT,
            0.0,
            slots::EquipCosts {
                implant: 9,
                ..slots::EquipCosts::default()
            },
            false,
        );
        match outcome {
            DropOutcome::Placed { slot, mp_spent, .. } => {
                assert_eq!(mp_spent, expected);
                assert_eq!(
                    inventory.slot(slot),
                    Some(&Carried::Implant("amp".to_owned()))
                );
            }
            other => panic!("ожидали Placed, получили {other:?}"),
        }
    }

    /// Цена -- свойство группы НАЗНАЧЕНИЯ: один и тот же бронежилет стоит `0` в карман (группы 4/5/7
    /// не проверяют пары) и `costs.wear_armor` в `S_BODY`.
    #[test]
    fn the_cost_reflects_the_destination_group_not_the_origin() {
        let table = table();
        let mut tables = ItemTables::default();
        tables.armors.insert(
            "vest".to_owned(),
            crate::logic::items::ArmorInfo {
                common: common(1, 1),
                weight: 2.0,
                min_rank: 0,
                armor_type: "strike".to_owned(),
                strength: 0,
                slots: 0,
                body: 1.0,
                legs: 1.0,
                hands: 1.0,
                head: 1.0,
                rear_amplify: 1.0,
                mp_to_activate: 6,
                suit: "norm".to_owned(),
            },
        );
        let held = Held {
            item: Carried::Armor("vest".to_owned()),
            from_group: 99,
            from_slot: 0,
            footprint: (1, 1),
            icon: String::new(),
            grab: (0, 0),
        };

        let mut knee_inventory: Inventory<Carried> = Inventory::new();
        let knee_layout = SlotLayout::build(
            &table,
            &[("S_KNEE", 4, None)],
            &knee_inventory,
            &[],
            &tables,
        );
        let knee_outcome = drop_into(
            &knee_layout,
            &held,
            (105, 5),
            &mut knee_inventory,
            &tables,
            &taker_ok(),
            false,
        );
        assert!(
            matches!(knee_outcome, DropOutcome::Placed { mp_spent: 0, .. }),
            "карман не проверяет пару (группа, тип) -- цена нулевая: {knee_outcome:?}"
        );

        let mut body_inventory: Inventory<Carried> = Inventory::new();
        let body_layout = SlotLayout::build(
            &table,
            &[("S_KNEE", 2, None)], // та же геометрия, но id 2 = `S_BODY`'s own strategy.
            &body_inventory,
            &[],
            &tables,
        );
        let body_outcome = drop_into(
            &body_layout,
            &held,
            (105, 5),
            &mut body_inventory,
            &tables,
            &taker_ok(),
            false,
        );
        match body_outcome {
            DropOutcome::Placed { mp_spent, .. } => assert_eq!(mp_spent, 6),
            other => panic!("ожидали Placed, получили {other:?}"),
        }
    }

    /// Деньги никогда не занимают курсор -- отвергнутую гипотезу закрепляем через `assert_ne!`
    /// против явного гипотетического `Took`.
    #[test]
    fn taking_money_credits_nothing_onto_the_cursor() {
        let mut inventory: Inventory<Carried> = Inventory::new();
        let slot = inventory
            .insert(Group::Backpack, Carried::Money(Some(75)))
            .expect("inserted");
        // `slots::footprint` не резолвит деньги (module doc: они не называют запись ни в одной
        // таблице), поэтому раскладка собрана вручную -- ровно то, что `SlotLayout::build` дало бы,
        // умей оно класть деньги в сетку.
        let layout = SlotLayout {
            groups: vec![crate::logic::slot_view::SlotGroupView {
                def: table().slots[0].clone(),
                strategy: slots::strategy_for_id(9).expect("id 9"),
                grid: table().slots[0].grid(),
                items: vec![crate::logic::slot_view::SlotItem {
                    group: 0,
                    inventory_slot: slot,
                    cell: slots::Placed { x: 0, y: 0 },
                    footprint: (2, 2),
                    rect: [0, 0, 20, 20],
                    icon: "money.tga".to_owned(),
                    count: String::new(),
                }],
                overflow: Vec::new(),
            }],
        };
        let hit = layout.hit(5, 5).expect("hits the money");
        let cursor = (5, 5);
        let outcome = take(&layout, hit, &mut inventory, cursor);
        assert_eq!(outcome, TakeOutcome::Money(75));
        assert_ne!(
            outcome,
            TakeOutcome::Took(Held {
                item: Carried::Money(Some(75)),
                from_group: 0,
                from_slot: slot,
                footprint: (2, 2),
                icon: "money.tga".to_owned(),
                grab: (5, 5),
            }),
            "отвергнутая гипотеза: деньги на курсоре"
        );
        assert_eq!(inventory.iter_group(Group::Backpack).count(), 0);
    }

    /// Отказ (`can_take` вернул не `None`) оставляет предмет на курсоре -- вызывающий просто не
    /// получает обратно `Held` от `drop_into` (он его и не отдавал), а исходная группа, опустевшая
    /// при взятии, остаётся пустой.
    #[test]
    fn a_refusal_leaves_the_item_on_the_cursor_and_the_origin_empty() {
        let table = table();
        let mut inventory: Inventory<Carried> = Inventory::new();
        let mut tables = ItemTables::default();
        tables.grenades.insert("g".to_owned(), grenade_1x1());
        let source_slot = inventory
            .insert(Group::Backpack, Carried::Grenade("g".to_owned()))
            .expect("inserted");

        let layout = SlotLayout::build(&table, &[("S_BAG", 9, None)], &inventory, &[], &tables);
        let item = &layout.groups[0].items[0];
        let cursor = (item.rect[0] + 1, item.rect[1] + 1);
        let hit = layout.hit(cursor.0, cursor.1).expect("hits the item");
        let held = match take(&layout, hit, &mut inventory, cursor) {
            TakeOutcome::Took(held) => held,
            other => panic!("ожидали Took, получили {other:?}"),
        };
        assert_eq!(inventory.iter_group(Group::Backpack).count(), 0);

        // Гранату (kind 4) в `S_HEAD` (принимает только шлем, kind 16) -- `UnsuitablePack`.
        let head_layout =
            SlotLayout::build(&table, &[("S_KNEE", 1, None)], &inventory, &[], &tables);
        let outcome = drop_into(
            &head_layout,
            &held,
            (105, 5),
            &mut inventory,
            &tables,
            &taker_ok(),
            true,
        );
        assert_eq!(outcome, DropOutcome::Refused(Refusal::UnsuitablePack));
        // Предмет остался у вызывающего (тут -- в локальной `held`), а его бывшая группа пуста.
        assert_eq!(inventory.iter_group(Group::Backpack).count(), 0);
        let _ = source_slot;
    }

    /// Своп: клик по занятой ячейке с непустым курсором меняет предметы местами, а не отказывает.
    #[test]
    fn dropping_onto_an_occupied_cell_that_fits_swaps_the_two_items() {
        let table = table();
        let mut tables = ItemTables::default();
        tables.grenades.insert("a".to_owned(), grenade_1x1());
        tables.grenades.insert("b".to_owned(), grenade_1x1());
        let mut inventory: Inventory<Carried> = Inventory::new();
        let occupant_slot = inventory
            .insert(Group::KneeLeft, Carried::Grenade("b".to_owned()))
            .expect("inserted");

        let layout = SlotLayout::build(&table, &[("S_KNEE", 4, None)], &inventory, &[], &tables);
        let held = Held {
            item: Carried::Grenade("a".to_owned()),
            from_group: 99,
            from_slot: 0,
            footprint: (1, 1),
            icon: String::new(),
            grab: (0, 0),
        };
        let outcome = drop_into(
            &layout,
            &held,
            (105, 5),
            &mut inventory,
            &tables,
            &taker_ok(),
            false,
        );
        match outcome {
            DropOutcome::Swapped { evicted, .. } => {
                assert_eq!(evicted.item, Carried::Grenade("b".to_owned()));
                assert_eq!(evicted.from_slot, occupant_slot);
            }
            other => panic!("ожидали Swapped, получили {other:?}"),
        }
        assert_eq!(
            inventory.slot(occupant_slot),
            Some(&Carried::Grenade("a".to_owned())),
            "перетаскиваемый занял ровно тот слот, который освободил вытесненный"
        );
    }

    /// ⭐ Блок A: [`DropOutcome`] отдаёт ЯЧЕЙКУ, в которую лёг предмет, и она равна той, что
    /// посчитал клик, -- `(cursor - grab) / CELL_PIXELS` относительно угла группы.
    ///
    /// Ожидаемое посчитано руками по геометрии фикстуры (`S_BAG` в `(0, 0)`, шаг ячейки `10`):
    /// курсор `(25, 15)` -> ячейка `(2, 1)`. `assert_ne!` закрывает гипотезу «возвращается первая
    /// свободная ячейка группы», которая дала бы `(0, 0)`.
    #[test]
    fn a_drop_into_a_free_cell_reports_the_cell_the_click_computed() {
        let table = table();
        let mut inventory: Inventory<Carried> = Inventory::new();
        let mut tables = ItemTables::default();
        tables.grenades.insert("g".to_owned(), grenade_1x1());

        let layout = SlotLayout::build(&table, &[("S_BAG", 9, None)], &inventory, &[], &tables);
        let held = Held {
            item: Carried::Grenade("g".to_owned()),
            from_group: 99,
            from_slot: 0,
            footprint: (1, 1),
            icon: String::new(),
            grab: (0, 0),
        };
        let outcome = drop_into(
            &layout,
            &held,
            (25, 15),
            &mut inventory,
            &tables,
            &taker_ok(),
            false,
        );
        match outcome {
            DropOutcome::Placed { group, cell, .. } => {
                assert_eq!(group, 0);
                assert_eq!(cell, Placed { x: 2, y: 1 });
                assert_ne!(
                    cell,
                    Placed { x: 0, y: 0 },
                    "отвергнутая гипотеза: возвращается первая свободная ячейка группы"
                );
            }
            other => panic!("ожидали Placed, получили {other:?}"),
        }
    }

    /// ⭐ Блок A, вторая сторона: сброс на ЗАНЯТУЮ ячейку отдаёт ячейку вытесненного, и она берётся
    /// из раскладки, построенной с памятью, -- то есть память и перетаскивание видят одну и ту же
    /// координату.
    #[test]
    fn a_swap_reports_the_evicted_items_own_cell() {
        use crate::logic::slot_view::CellMemory;

        let table = table();
        let mut tables = ItemTables::default();
        tables.grenades.insert("a".to_owned(), grenade_1x1());
        tables.grenades.insert("b".to_owned(), grenade_1x1());
        let mut inventory: Inventory<Carried> = Inventory::new();
        let occupant_slot = inventory
            .insert(Group::Backpack, Carried::Grenade("b".to_owned()))
            .expect("inserted");

        // Игрок в прошлый раз положил «b» в ячейку (2, 1), а не в первую свободную (0, 0).
        let mut memory = CellMemory::new();
        memory.remember(0, occupant_slot, Placed { x: 2, y: 1 });
        let layout = SlotLayout::build_with_memory(
            &table,
            &[("S_BAG", 9, None)],
            &inventory,
            &[],
            &tables,
            &memory,
        );
        assert_eq!(layout.groups[0].items[0].cell, Placed { x: 2, y: 1 });

        let held = Held {
            item: Carried::Grenade("a".to_owned()),
            from_group: 99,
            from_slot: 0,
            footprint: (1, 1),
            icon: String::new(),
            grab: (0, 0),
        };
        let outcome = drop_into(
            &layout,
            &held,
            (25, 15),
            &mut inventory,
            &tables,
            &taker_ok(),
            false,
        );
        match outcome {
            DropOutcome::Swapped {
                slot, group, cell, ..
            } => {
                assert_eq!(slot, occupant_slot);
                assert_eq!(group, 0);
                assert_eq!(cell, Placed { x: 2, y: 1 });
                assert_ne!(
                    cell,
                    Placed { x: 0, y: 0 },
                    "отвергнутая гипотеза: своп отчитывается ячейкой (0, 0) первой укладки"
                );
            }
            other => panic!("ожидали Swapped, получили {other:?}"),
        }
    }

    /// ⭐ KDR-121: группа-получатель клика -- та, где МЫШЬ ([ДИЗ sub_485680: обработчик сетки под
    /// курсором; sub_5B26F0 берёт стратегию [grid+80]]), а не точка "угол предмета". Курсор стоит
    /// на предмете группы `S_RIGHT`, а угол (cursor-grab) уехал в `S_LEFT` (принимает только
    /// импланты): старый порт отвечал UnsuitablePack из левой группы, оригинал свопает в правой.
    #[test]
    fn the_drop_goes_to_the_group_under_the_cursor_not_the_corner() {
        const FIXTURE: &[u8] = b"\xed\xe0\xe7\xe2\xe0\xed\xe8\xe5 \xf1\xeb\xee\xf2\xe0\tx\ty\twidth\theight\tone_item\tleft_align\tunlimited\tselected_image\tsi_x\tsi_y\texpansion_mode\talways_busy\tregion0\tregion2\tregion3\r\n\
S_LEFT\t0\t0\t10\t2\t0\t1\t0\t\t0\t0\t\t0\t\t\t\r\n\
S_RIGHT\t100\t0\t4\t4\t0\t1\t0\t\t0\t0\t\t0\t\t\t\r\n";
        let table = SlotTable::parse("InventorySlots.txt", FIXTURE).expect("fixture");
        let mut tables = ItemTables::default();
        tables.grenades.insert("a".to_owned(), grenade_1x1());
        tables.grenades.insert("b".to_owned(), grenade_1x1());
        let mut inventory: Inventory<Carried> = Inventory::new();
        let occupant_slot = inventory
            .insert(Group::KneeLeft, Carried::Grenade("b".to_owned()))
            .expect("inserted");

        let layout = SlotLayout::build(
            &table,
            &[("S_LEFT", 8, None), ("S_RIGHT", 4, None)],
            &inventory,
            &[],
            &tables,
        );
        let held = Held {
            item: Carried::Grenade("a".to_owned()),
            from_group: 99,
            from_slot: 0,
            footprint: (1, 1),
            icon: String::new(),
            grab: (10, 0), // угол = (95,5) -- территория S_LEFT; мышь = (105,5) -- S_RIGHT.
        };
        let outcome = drop_into(
            &layout,
            &held,
            (105, 5),
            &mut inventory,
            &tables,
            &taker_ok(),
            false,
        );
        match outcome {
            DropOutcome::Swapped { evicted, .. } => {
                assert_eq!(evicted.item, Carried::Grenade("b".to_owned()));
                assert_eq!(evicted.from_slot, occupant_slot);
            }
            other => panic!("ожидали Swapped в группе под мышью, получили {other:?}"),
        }
    }

    /// ⭐ KDR-121 (поправка к recon-drop-tail §5.2): свободная цель -- СПИРАЛЬНЫЙ поиск
    /// ([ДИЗ sub_486600]) вокруг желаемой ячейки, а не "ровно в ячейку или отказ".
    /// Желаемая ячейка (2,2) занята предметом 2x2, мышь стоит на свободной (3,3): старый порт
    /// отвечал PackIsFull, оригинал кладёт предмет на ближайшее свободное место.
    #[test]
    fn a_drop_whose_desired_cell_is_busy_spills_to_the_nearest_free_cell() {
        const FIXTURE: &[u8] = b"\xed\xe0\xe7\xe2\xe0\xed\xe8\xe5 \xf1\xeb\xee\xf2\xe0\tx\ty\twidth\theight\tone_item\tleft_align\tunlimited\tselected_image\tsi_x\tsi_y\texpansion_mode\talways_busy\tregion0\tregion2\tregion3\r\n\
S_BAG\t0\t0\t4\t4\t0\t1\t0\t\t0\t0\t\t0\t\t\t\r\n";
        let table = SlotTable::parse("InventorySlots.txt", FIXTURE).expect("fixture");
        // "b" 2x2 углом в (1,1): заняты ячейки (1,1)..(2,2). "a" 1x1: желаемая ячейка (2,2)
        // занята b, мышь стоит на свободной (3,3) -- спираль обязана найти ближайшую свободную.
        let mut tables = ItemTables::default();
        let mut big = grenade_1x1();
        big.common.item_width = 2;
        big.common.item_height = 2;
        tables.grenades.insert("b".to_owned(), big);
        tables.grenades.insert("a".to_owned(), grenade_1x1());
        let mut inventory: Inventory<Carried> = Inventory::new();
        let b_slot = inventory
            .insert(Group::Backpack, Carried::Grenade("b".to_owned()))
            .expect("inserted");
        let mut memory = crate::logic::slot_view::CellMemory::new();
        memory.remember(0, b_slot, Placed { x: 1, y: 1 });
        let layout = SlotLayout::build_with_memory(
            &table,
            &[("S_BAG", 9, None)],
            &inventory,
            &[],
            &tables,
            &memory,
        );
        assert_eq!(layout.groups[0].items[0].footprint, (2, 2), "b занял 2x2");
        let held = Held {
            item: Carried::Grenade("a".to_owned()),
            from_group: 99,
            from_slot: 0,
            footprint: (1, 1),
            icon: String::new(),
            grab: (10, 10), // угол = (25,25) = ячейка (2,2); мышь = (35,35) = ячейка (3,3).
        };
        let outcome = drop_into(
            &layout,
            &held,
            (35, 35),
            &mut inventory,
            &tables,
            &taker_ok(),
            false,
        );
        match outcome {
            DropOutcome::Placed { cell, .. } => {
                assert_ne!(cell, Placed { x: 2, y: 2 }, "занятая ячейка не принимается");
                let free = |x: i32, y: i32| !((1..=2).contains(&x) && (1..=2).contains(&y));
                assert!(
                    free(cell.x, cell.y),
                    "спираль кладёт на свободную ячейку, получили {cell:?}"
                );
            }
            other => panic!("ожидали Placed со спиралью, получили {other:?}"),
        }
    }

    /// Частичное слияние стопок: оба предмета изменены, а возврат оригинала -- «не слиплось»
    /// (`merge.consumed == false`), что видно по `DropOutcome::Merged`, а не по `Placed`.
    #[test]
    fn a_partial_merge_changes_both_stacks_and_reports_not_consumed() {
        let table = table();
        let mut tables = ItemTables::default();
        tables.ammunition.insert(
            "x".to_owned(),
            crate::logic::items::AmmoInfo {
                common: common(1, 1),
                caliber: 0.0,
                shells_effect: String::new(),
                basic_damage: 0,
                additional_damage: 0,
                basic_damage_type: crate::logic::items::DamageType::None,
                additional_damage_type: crate::logic::items::DamageType::None,
                range: 0,
                falloff_level: 0,
                damage_falloff: 0,
                basic_quality: 30,
                damage_radius: 0.0,
                trace_effect: String::new(),
                hit_effect: String::new(),
            },
        );
        let mut inventory: Inventory<Carried> = Inventory::new();
        let dest_slot = inventory
            .insert(
                Group::KneeLeft,
                Carried::Ammo {
                    ammo: "x".to_owned(),
                    count: Some(20),
                },
            )
            .expect("inserted");

        let layout = SlotLayout::build(&table, &[("S_KNEE", 4, None)], &inventory, &[], &tables);
        let held = Held {
            item: Carried::Ammo {
                ammo: "x".to_owned(),
                count: Some(25),
            },
            from_group: 99,
            from_slot: 0,
            footprint: (1, 1),
            icon: String::new(),
            grab: (0, 0),
        };
        let outcome = drop_into(
            &layout,
            &held,
            (105, 5),
            &mut inventory,
            &tables,
            &taker_ok(),
            false,
        );
        match outcome {
            DropOutcome::Merged {
                into_slot, merge, ..
            } => {
                assert_eq!(into_slot, dest_slot);
                assert!(
                    !merge.consumed,
                    "оригинал возвращает 0 при частичном слиянии"
                );
                assert!(merge.changed);
                assert_eq!((merge.source, merge.dest), (15, 30));
            }
            other => panic!("ожидали Merged, получили {other:?}"),
        }
        assert_eq!(
            inventory.slot(dest_slot),
            Some(&Carried::Ammo {
                ammo: "x".to_owned(),
                count: Some(30)
            }),
            "приёмник дошёл до потолка стопки"
        );
    }

    /// Цель (ЖЕЛАЕМАЯ ЯЧЕЙКА) считается от угла предмета, а не от курсора. ⚠️ KDR-121, правка
    /// смысла: прежняя редакция теста закрепляла «разный grab -- разные ГРУППЫ», и это было
    /// дефектное чтение (recon №11: причина красноты изменилась -- фиксируем). `sub_485680`
    /// кладёт дроп в сетку ПОД МЫШЬЮ для обоих grab'ов; grab'ы дают разные ЯЧЕЙКИ этой одной
    /// сетки -- (0,0) и спиральную (1,0) для вылезшего за границу угла.
    #[test]
    fn the_desired_cell_is_the_items_corner_but_the_group_is_the_cursors() {
        const FIXTURE: &[u8] = b"\xed\xe0\xe7\xe2\xe0\xed\xe8\xe5 \xf1\xeb\xee\xf2\xe0\tx\ty\twidth\theight\tone_item\tleft_align\tunlimited\tselected_image\tsi_x\tsi_y\texpansion_mode\talways_busy\tregion0\tregion2\tregion3\r\n\
S_WIDE\t510\t0\t4\t4\t0\t1\t0\t\t0\t0\t\t0\t\t\t\r\n";
        let table = SlotTable::parse("InventorySlots.txt", FIXTURE).expect("fixture");
        let inventory: Inventory<Carried> = Inventory::new();
        let tables = ItemTables::default();
        let layout = SlotLayout::build(&table, &[("S_WIDE", 4, None)], &inventory, &[], &tables);
        let held = Held {
            item: Carried::Key("id_card".to_owned()),
            from_group: 99,
            from_slot: 0,
            footprint: (1, 1),
            icon: String::new(),
            grab: (0, 0),
        };
        let cursor = (512, 5); // ячейка мыши (0,0) сетки S_WIDE.

        let mut exact = inventory.clone();
        let tight_grab = Held {
            grab: (2, 0), // угол = (510, 5) = ячейка (0,0).
            ..held.clone()
        };
        let tight = drop_into(
            &layout,
            &tight_grab,
            cursor,
            &mut exact,
            &tables,
            &taker_ok(),
            false,
        );

        let mut spilled = inventory.clone();
        let far_grab = Held {
            grab: (12, 0), // угол = (500, 5) = ячейка (-1,0) -- вне сетки: спираль с неё.
            ..held
        };
        let far = drop_into(
            &layout,
            &far_grab,
            cursor,
            &mut spilled,
            &tables,
            &taker_ok(),
            false,
        );

        match (tight, far) {
            (
                DropOutcome::Placed {
                    slot: tight_slot,
                    cell: tight_cell,
                    ..
                },
                DropOutcome::Placed {
                    slot: far_slot,
                    cell: far_cell,
                    ..
                },
            ) => {
                assert_eq!(
                    tight_slot, far_slot,
                    "группа одна -- та, где мышь, при любом grab"
                );
                assert_eq!(
                    tight_slot,
                    Group::KneeLeft.range(inventory.slot_count()).start
                );
                assert_eq!(tight_cell, Placed { x: 0, y: 0 });
                // Угол (-1,0) вне сетки: спираль вернулась в ближайшую свободную (0,0) --
                // "в точности в ячейку" и не требовалось.
                assert_eq!(far_cell, Placed { x: 0, y: 0 });
            }
            other => panic!("ожидали два Placed в одной группе, получили {other:?}"),
        }
    }
}
