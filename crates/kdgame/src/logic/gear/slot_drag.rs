//! «Клик ЛКМ взял предмет на курсор → клик ЛКМ положил» — две из трёх операций
//! [`crate::logic::slots::StrategyKind`] над МОДЕЛЬЮ, не над пикселями.
//!
//! ⛔ **Перетаскивания мышью в оригинале НЕТ** (дизассемблером доказано):
//! * клик ЛКМ **берёт** предмет на курсор, следующий клик **кладёт**; порога сдвига или задержки
//!   нет (`0x4859D5..0x4859A0C`);
//! * отпускание кнопки не читается нигде — подъём и сброс идут по одному режиму 3 обработчика сетки
//!   и различаются только тем, пуст ли курсор;
//! * цепочка: `Widget::OnMouseMove` -> `SESlotView` слот 33 `sub_485990` -> режим 3 при взведённом
//!   флаге ЛКМ -> `sub_485680(x,y,3)` -> `SEController::slot2` `sub_5B26D0` -> `SlotStrategy::Take`
//!   слот 5 `sub_5B0FB0` -> `sub_485130` («взять на курсор»); сброс — тот же путь, ветка «на
//!   курсоре что-то есть» -> `SEController::slot3` `sub_5B26F0` -> `SlotStrategy::Drop` слот 7.
//!
//! Нужное даёт [`crate::logic::slots`] (предикат приёма [`crate::logic::slots::can_take`] `sub_527F80`, цена
//! [`crate::logic::slots::mp_cost`] `sub_5275C0`, слипание [`crate::logic::slots::merge_stacks`] `sub_5B2F50`) и
//! [`crate::logic::slot_view`] (раскладка [`crate::logic::slot_view::SlotLayout`], хит-тест). Модуль — клей с
//! [`crate::logic::death::Inventory`]: ни `GameScene`, ни пиксели он не читает.
//!
//! # Что РЕШЕНО портом, а не прочитано
//! * **`take`/`drop_into` работают только с группами, у которых есть настоящий
//!   [`crate::logic::death::Inventory`]** (`StrategyDef::group == Some(...)`). Земля и прилавок (`group ==
//!   None`) хранятся у `GameScene` иначе ([`crate::logic::death::WorldDrops`]); [`drop_into`] сообщает
//!   [`DropOutcome::NoStorage`].
//! * **Порядок «слияние → своп» при клике по занятой ячейке.** Разведка drop-tail §4
//!   дизассемблировала `sub_5B1CF0` (своп) целиком и звонка `sub_5B2F50` (слипание) в нём не нашла
//!   — порядок с гейтом не разобран. Слипание пробуется первым: иначе тесты противоречат друг другу
//!   (после свопа слипание бессмысленно). **Своп, которому некуда вытеснить предмет, ОТКАЗЫВАЕТ, а
//!   не ищет другое место** — recon-drop-tail §5.5: `sub_5B1CF0` — единственный гейт занятой цели,
//!   без запасного пути на `sub_516F50`.
//! * **Пустая клетка** (§5.2, `sub_484E00`): `sub_5B1BE0` получает желаемую позицию НЕНУЛЕВОЙ (её
//!   считает клик), а `sub_484100` с ненулевой позицией прыгает в `sub_486600`, без скана по
//!   группе. Вставка по группе (`sub_516F50`) решает, В КАКОЙ слот лечь, но только ПОСЛЕ
//!   геометрического «да».
//! * **Захват свопа ([`Held::grab`]) откатывается в `(0, 0)`**: вытесненный предмет садится на
//!   курсор изнутри функции, и «точку захвата» `sub_5B1CF0` никто не измерял. `(0, 0)` — названный
//!   пробел, а не подставленное похожее число.

use crate::logic::carried::Carried;
use crate::logic::death::Group;
use crate::logic::death::Inventory;
use crate::logic::items::{ItemTables, WeaponInfo};
use crate::logic::slot_view::{SlotGroupView, SlotHit, SlotLayout};
use crate::logic::slots::{self, kind, CellRect, Merge, Placed, Refusal, Source, Taker};

/// Предмет «на курсоре» — то, что оригинал держит между `Take` и `Drop`.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub item: Carried,
    /// Откуда взят: индекс [`SlotLayout::groups`] и слот инвентаря/земли
    /// ([`crate::logic::slot_view::SlotItem::inventory_slot`]). Группа — индекс раскладки, ПОСТРОЕННОЙ ДЛЯ
    /// ТОГО ЖЕ ЭКРАНА, что и [`drop_into`]: пока перетаскивание идёт внутри одного
    /// `InventoryScreen` одного бойца, список привязок ([`crate::logic::slots::INVENTORY_SLOT_BINDINGS`])
    /// неизменен и индекс не плывёт (позиция строки при `SlotLayout::build` равна индексу строки
    /// таблицы, пока привязка разрешается).
    pub from_group: usize,
    pub from_slot: usize,
    pub footprint: (i32, i32),
    pub icon: String,
    /// Смещение точки захвата от левого верха предмета, в ПИКСЕЛЯХ (`0x485708..0x485740`): цель
    /// сброса берётся по углу предмета, а не по курсору, `target = cursor - grab`.
    pub grab: (i32, i32),
}

/// Чем кончился клик ЛКМ по занятому попаданию с ПУСТЫМ курсором — `SlotStrategy::Take`.
#[derive(Debug, Clone, PartialEq)]
pub enum TakeOutcome {
    Took(Held),
    /// Деньги (`kind == 64`) на курсор не берутся — `sub_52C360` уводит их в кошелёк.
    /// Сумма; зачисление в [`crate::logic::trade::Purse`] делает вызывающий.
    Money(i32),
    /// Промах (`hit` не [`SlotHit::Item`]) или предмет из-под попадания уже пропал.
    Nothing,
}

/// `SlotStrategy::Take` (слот 5, `sub_5B0FB0`) — поднять предмет из-под `hit` на курсор. **Взятие
/// вынимает предмет из группы НЕМЕДЛЕННО** (`sub_51F670` + `sub_485D70` + `sub_485130`): из
/// `inventory` он пропадает в момент вызова, а не при сбросе. `sub_485130` разрешения не спрашивает
/// — взятие не отказывает; предикат приёма ([`crate::logic::slots::can_take`]) целиком у [`drop_into`].
/// `hit` — ответ [`SlotLayout::hit`]; годится только [`SlotHit::Item`], чья `group` — ГРУППА
/// ИСТОЧНИКА (раскладка может отличаться от раскладки будущего [`drop_into`] — забота вызывающего);
/// остальное — [`TakeOutcome::Nothing`].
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
    // ⛔ `ImplantSlotStrategy::Take` (`sub_5B1020`): у слота имплантов СВОЙ `Take`, короче общего:
    // первые семь инструкций совпадают с `sub_5B0FB0` (`cmp dword [eax+0x14], 0x40` — «деньги?»), а
    // в ветке «не деньги» вместо вынимания `0x5B1048: pop edi; xor al,al; ret 4`. **Установленный
    // имплант не вынимается НИКОГДА**, и молча: возврат `Take` на месте вызова выбрасывается
    // (`0x48584C`), а `UsualSoundDecorator::Take` при нуле пропускает звук (`0x5B10C9: test bl,bl;
    // je`); ключа `str_res` для случая в образе нет. Ветка «деньги» недостижима: `sub_52D0E0`
    // отвергает `kind == 64` для всех групп, а `Implants` принимает только `kind == 8`
    // (`recon-implant-take.md`). ⚠️ Недоказанные биты типа 32/256/512/1024 ни при чём: гейт
    // сравнивает с 64.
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

/// Чем кончился клик ЛКМ с НЕПУСТЫМ курсором — `SlotStrategy::Drop` (слот 7, `sub_5B1530` + `sub_5B0650`).
#[derive(Debug, Clone, PartialEq)]
pub enum DropOutcome {
    /// Лёг в свободный слот целевой группы — `sub_516F50`.
    /// `group`/`cell` — ячейка, которую посчитал клик (`0x484E00`: ненулевая желаемая позиция идёт
    /// прямо в `sub_486600`), и индекс группы, куда она попала. Их возвращает ИМЕННО эта функция, а
    /// не пересчитывает вызывающий: два независимых вычисления одной величины неминуемо разъедутся.
    Placed {
        slot: usize,
        group: usize,
        cell: Placed,
        mp_spent: i32,
    },
    /// Слился со стопкой под целью — `sub_5B2F50`.
    /// `merge.consumed == false` — частичное слияние: предмет остаётся на курсоре с новым счётчиком
    /// ([`Merge::source`]). `cell` — ячейка ПРИЁМНИКА: новое место никто не занимал.
    Merged {
        into_slot: usize,
        group: usize,
        cell: Placed,
        merge: Merge,
        mp_spent: i32,
    },
    /// Своп — `sub_5B1CF0`: перетаскиваемое влезло ИМЕННО в ячейку вытесняемого (временно
    /// освобождённую), вытесненный садится на курсор.
    /// `slot` — слот, куда лёг перетаскиваемый; `cell` — ячейка вытесненного, которую он занял.
    Swapped {
        evicted: Held,
        slot: usize,
        group: usize,
        cell: Placed,
        mp_spent: i32,
    },
    /// `CanAccept` отказал, либо вставка в переполненную группу ([`Refusal::PackIsFull`] — код,
    /// которого сам `can_take` не выдаёт).
    /// Предмет остаётся на курсоре: `sub_5B1530` вернул 0.
    Refused(Refusal),
    /// Цель попала в группу без [`crate::logic::death::Inventory`] (земля или прилавок, `group == None`).
    /// Это не работа модуля: у `GameScene` своё хранилище земли ([`crate::logic::death::WorldDrops`]), и
    /// обработать случай надо там.
    NoStorage { group: usize },
    /// Цель (`cursor - grab`) не попала ни в одну группу — `SlotLayout::hit` дал `None`.
    /// Отдельного кода у разведки нет; порт трактует как «ничего не произошло», как промах по сетке
    /// при обычном клике.
    Missed,
    /// Патроны с курсора засыпаны в журнал СТВОЛА из слота рук — `HandsSlotStrategy::Drop` (vtable
    /// `0x697AD8` слот 7 = `sub_5B1300` -> `sub_5B1890`). Общего размещения нет: `sub_5B1300`
    /// уходит в `sub_5B1530` только когда пара «патрон + ствол» не сложилась. `mp_spent` —
    /// `mp2reload` ствола (`sub_537F50`, `WeaponInfo+0xF4`); гейт «хватает ли ОД» пройден ДО этого,
    /// а списание безусловное и делает вызывающий ([`GameScene`](crate::level::scene::GameScene), у которого баланс). `cursor` —
    /// что осталось на курсоре: `None` — влезло целиком; `Some(патроны)` — остаток (тот же патрон,
    /// переполнение / пустой журнал с большой стопкой) или ВЫНУТЫЙ старый журнал (патрон другой,
    /// стопка в ёмкость — `sub_5B1890`, ветка слота 7 drag-менеджера, как у разрядки `sub_5B2CF0`).
    WeaponLoad {
        mp_spent: i32,
        cursor: Option<Carried>,
    },
    /// Отказ загрузки — `sub_5B1890` ответил 0 при СЛОЖИВШЕЙСЯ паре: в журнале ДРУГОЙ патрон, а
    /// пачка больше ёмкости (доливать некуда, менять журнал нечем), либо счётчик журнала не
    /// прочитан. Журнал не тронут, пачка на курсоре. ⚠️ Квирк оригинала СОХРАНЁН: `sub_5B1300`
    /// списывает `mp2reload` (`sub_518DF0`) ДО `sub_5B1890` и нулевой ответ отбрасывает — очки
    /// уходят и при отказе, поэтому `mp_spent` возвращается и здесь; список делает вызывающий. ⛔
    /// Отделено от [`DropOutcome::WeaponLoad`]: иначе вызывающий печатал «оружие заряжено» при
    /// пустом журнале (живой баг: трофейный ствол с чужим пустым журналом, пачка 16 > ёмкости 14).
    WeaponLoadRefused { mp_spent: i32, reason: LoadRefusal },
}

/// Почему [`DropOutcome::WeaponLoadRefused`] отказал — ветки `sub_5B1890`, отвечающие нулём.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadRefusal {
    /// В журнале ЧУЖОЙ патрон (имя не совпадает), а пачка БОЛЬШЕ ёмкости; `loaded` — что в журнале.
    /// Лечится разрядкой: старый журнал выходит на курсор прежде, чем пачка займёт место.
    ForeignMagazine { loaded: String },
    /// Счётчик журнала не прочитан (`rounds == None`) — порт отказывается выдумывать (как
    /// [`crate::logic::carried::can_reload`]).
    UntrackedMagazine,
}

/// Какой [`Source`] читают [`crate::logic::slots::can_take`]/[`crate::logic::slots::mp_cost`] при сбросе — первый
/// аргумент `sub_527F80`: `from_not_ground = (курсор пуст || SlotId источника != 6)`. Курсор здесь
/// не пуст, так что проверка — сравнение `SlotId` группы, из которой предмет ВЗЯТ, с `6` (`SlotId`
/// земли, [`crate::logic::slots::strategy_for_id`]`(6)`).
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

/// Сама загрузка — `sub_5B1300` (гейт и цена ОД) + `sub_5B1890` (наполнение журнала). Зовётся,
/// когда пара «патрон на курсоре + ствол в руках» сложилась и калибры равны (`sub_52D030`); очки
/// списывает ВЫЗЫВАЮЩИЙ (`mp_spent`), баланс — в [`GameScene`](crate::level::scene::GameScene). Ветвление `sub_5B1890` (имена
/// патрона — строки, `sub_537F80` + `sub_403F70`; ёмкость — `sub_537F70`, `WeaponInfo+0x80`):
/// * журнал есть, патрон ТОТ ЖЕ: долить до ёмкости; не влезло — журнал := ёмкость, остаток на
///   курсоре; влезло — курсор пуст;
/// * журнал есть, патрон ДРУГОЙ: стопка больше ёмкости — отказ без изменений
///   ([`DropOutcome::WeaponLoadRefused`], `sub_5B1890` отвечает 0); иначе стопка целиком становится
///   журналом, а старый выходит на курсор (слот 7 drag-менеджера, как у разрядки `sub_5B2CF0`);
/// * журнала нет: стопка больше ёмкости — фабрика (`sub_537C20()[+32]`) отрезает остаток на курсор,
///   в оружие ровно ёмкость; иначе целиком. Журнал с непрочитанным счётчиком — отказ
///   ([`LoadRefusal::UntrackedMagazine`]), непрочитанная СТОПКА — `UnsuitablePack`: числа у
///   оригинала есть всегда, порт не выдумывает ([`crate::logic::carried::can_reload`]).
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
    // Гейт ОД: `sub_5B23E0(баланс) >= mp2reload || sub_5C3800() != 0` — вне боя проверка
    // пропускается. Отказ — `sub_52BD10(..., 6)` = `aui_no_movepnts`, ДО любого действия и
    // списания.
    if in_combat && taker.move_points < price {
        return DropOutcome::Refused(Refusal::NoMovePoints);
    }
    // Далее списание БЕЗУСЛОВНО (`sub_518DF0(ОД, -mp2reload)`), и вне боя тоже — его делает
    // вызывающий через `mp_spent`.

    let Carried::Ammo {
        ammo: held_ammo,
        count: Some(held_count),
    } = &held.item
    else {
        // Непрочитанная стопка — отказ без изменений.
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
                // Журнал есть, патрон тот же (имена — строки): долить до ёмкости.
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
                // Журнал есть, счётчик не прочитан: отказ без изменений (`sub_5B1890` отвечает 0,
                // предмет на курсоре). Отдельный исход, а не «успех» с курсором: у оригинала отказ
                // и успех в возврате не различить (дебет сделан, ответ отброшен), у порта различие
                // несёт результат.
                (Some(_), None) => {
                    return DropOutcome::WeaponLoadRefused {
                        mp_spent: price,
                        reason: LoadRefusal::UntrackedMagazine,
                    };
                }
                // Журнал есть, патрон ДРУГОЙ, стопка БОЛЬШЕ ёмкости: отказ без изменений — доливать
                // некуда, менять журнал нечем. Живой баг «трофейный ствол с чужим пустым журналом,
                // пачка 16 > ёмкости 14» сидел здесь, замаскированный под успех.
                (Some(loaded_name), Some(_)) if capacity < held_count => {
                    return DropOutcome::WeaponLoadRefused {
                        mp_spent: price,
                        reason: LoadRefusal::ForeignMagazine {
                            loaded: loaded_name.clone(),
                        },
                    };
                }
                // Журнал есть, патрон другой, стопка в ёмкость: стопка ЦЕЛИКОМ становится журналом,
                // старый выходит на курсор.
                (Some(loaded_name), Some(loaded_count)) => {
                    let displaced = Carried::Ammo {
                        ammo: loaded_name.clone(),
                        count: Some(*loaded_count),
                    };
                    *magazine_name = Some(held_ammo);
                    *magazine_count = Some(held_count);
                    Some(displaced)
                }
                // Журнала нет: больше ёмкости — отрезать ровно ёмкость, остаток на курсоре (фабрика
                // `sub_537C20()[+32]`); иначе целиком.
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

/// `SlotStrategy::Drop` (слот 7): `sub_5B1530` (предикат приёма) + два гейта над ВИДЖЕТНОЙ сеткой
/// (`sub_5B1CF0` своп, `sub_5B1BE0` «положить именно сюда») + `sub_5B0650` (перекладка модели).
/// Дизассемблер (recon-drop-tail §4): ни один гейт не откатывается к «вставить куда угодно в
/// группе» — либо кладёт в клетку клика, либо отказывает; `sub_516F50` (вставка по группе) видит
/// готовое «да». ГРУППА-ПОЛУЧАТЕЛЬ — та, где МЫШЬ, а не угол предмета: клик обрабатывает сетка под
/// курсором (`{ДИЗ sub_485680}`, `sub_5B26F0` берёт стратегию `[grid+80]`), `occupant` — предмет в
/// ячейке мыши (цикл `0x4856D0..0x4857ED`), желаемая ячейка = угол держимого (`cursor - grab`,
/// `0x485708..0x485740`) в координатах ЭТОЙ группы. По порядку:
/// 1. [`DropOutcome::Missed`] — мышь мимо всех групп.
/// 2. [`DropOutcome::NoStorage`] — у группы нет [`Inventory`] (земля/прилавок).
/// 3. `CanAccept` ([`slots::can_take`]; для земли/прилавка пропускается — слота 9 нет,
///    [`slots::StrategyKind::checks_acceptance`]) через [`slots::strategy_accepts`] (глотает коды
///    7/8 для `BodySlotStrategy`, а не голый `Refusal::allowed`).
/// 4. В ячейке мыши предмет: сперва слипание одинаковых стопок патронов ([`slots::merge_stacks`]),
///    иначе своп (`sub_5B1CF0` -> `sub_484420`: освободить ячейки вытесняемого, положить держимое
///    ОТ ЕГО ЯЧЕЙКИ; спираль [`slots::Grid::place_near`]).
/// 5. Свободная цель: спираль от желаемой ячейки (`sub_5B1BE0` -> `sub_484100` -> `sub_486600`; ⚠️
///    поправка к recon-drop-tail §5.2: тело `sub_486600` — спиральный поиск, а не «в точности в
///    ячейку»). Нашлась — вставка по ГРУППЕ (`sub_516F50`, [`Inventory::insert`]); нет — отказ.
///    Очки у оригинала списываются ПОСЛЕДНИМИ (`sub_526610` после `sub_516F50`,
///    `0x5B0650–0x5B06B8`); здесь `mp_spent` лишь ВОЗВРАЩАЕТСЯ, списывает вызывающий (`GameScene`).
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
    // Желаемая ячейка — УГОЛ держимого (cursor - grab) в координатах группы под мышью
    // (`0x485708..0x485740` + `sub_485EE0`).
    let target = (cursor.0 - held.grab.0, cursor.1 - held.grab.1);
    let [group_left, group_top, ..] = view.def.region();
    let (want_x, want_y) =
        crate::logic::slots::Grid::pixel_to_cell(target.0, target.1, group_left, group_top, (0, 0));
    let strategy = view.strategy;
    let Some(group) = strategy.group else {
        return DropOutcome::NoStorage { group: group_index };
    };
    // Слот рук перехватывает сброс ПАТРОНОВ на СТВОЛ: пару «патрон + ствол» пробует только `HandsSlotStrategy` (подробности в `try_hands_ammo_load`).
    if strategy.kind == slots::StrategyKind::Hands {
        if let Some(outcome) =
            try_hands_ammo_load(view, occupant, inventory, held, tables, taker, in_combat)
        {
            return outcome;
        }
    }
    let mp_spent = match acceptance(layout, held, group_index, tables, taker, in_combat) {
        Ok(mp_spent) => mp_spent,
        Err(refusal) => return DropOutcome::Refused(refusal),
    };

    if let Some(occupant_index) = occupant {
        return drop_onto_occupant(
            view,
            occupant_index,
            group,
            group_index,
            held,
            inventory,
            tables,
            mp_spent,
        );
    }
    drop_onto_free_cell(
        view,
        group,
        group_index,
        (want_x, want_y),
        held,
        inventory,
        mp_spent,
    )
}

/// `CanAccept` группы `group_index` для держимого (шаг 3 [`drop_into`]) и цена сброса в ОД: `Ok(цена)` — группа примет предмет, если найдётся место; `Err` — отказ своим кодом. Группе без хранилища (земля, прилавок) отвечает отказом [`Refusal::UnsuitablePack`]: туда сбрасывает не этот модуль.
pub fn acceptance(
    layout: &SlotLayout,
    held: &Held,
    group_index: usize,
    tables: &ItemTables,
    taker: &Taker,
    in_combat: bool,
) -> Result<i32, Refusal> {
    let Some(strategy) = layout.groups.get(group_index).map(|view| view.strategy) else {
        return Err(Refusal::UnsuitablePack);
    };
    let Some(group) = strategy.group else {
        return Err(Refusal::UnsuitablePack);
    };
    let Some(item_facts) = slots::facts_for(&held.item, tables) else {
        return Err(Refusal::UnsuitablePack);
    };
    let source = source_of(layout, held);
    let refusal = if strategy.kind.checks_acceptance() {
        slots::can_take(source, taker, &item_facts, group.code(), false, in_combat)
    } else {
        Refusal::None
    };
    if !slots::strategy_accepts(strategy.kind, refusal) {
        return Err(refusal);
    }
    Ok(slots::mp_cost(
        source,
        group.code(),
        item_facts.kind,
        item_facts.weight,
        item_facts.equip,
        false,
        taker.pick_up_mps_per_kg,
    ))
}

/// Сброс патронов на ствол в слоте рук (`HandsSlotStrategy`): `Some` — сброс разрешён этой веткой, `None` — идти общим путём.
#[allow(clippy::too_many_arguments)]
fn try_hands_ammo_load(
    view: &SlotGroupView,
    occupant: Option<usize>,
    inventory: &mut Inventory<Carried>,
    held: &Held,
    tables: &ItemTables,
    taker: &Taker,
    in_combat: bool,
) -> Option<DropOutcome> {
    // Слот рук перехватывает сброс ПАТРОНОВ на СТВОЛ (`HandsSlotStrategy` слот 7 = `sub_5B1300`,
    // vtable `0x697AD8`). У остальных стратегий слот 7 свой (vtables.tsv), но пару «патрон + ствол»
    // пробует только `HandsSlotStrategy`: наполнение `sub_5B1890` зовёт одно место — `sub_5B1300`.
    // Он сперва пробует пару «патрон (тип 2) на курсоре + ствол (тип 1) в слоте» (`ThingInfo+0x14`,
    // `logic::slots::kind`) и только при неудаче уходит в общий сброс, поэтому ветка стоит ДО
    // `facts_for`/`can_take`.
    let occupant_index = occupant?;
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
                // Совместимость — `sub_52D030`: равенство калибров и ничего больше
                // (`AmmoInfo+0x80` против `WeaponInfo+0x94`, float без эпсилона).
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
        return Some(hands_load(
            inventory,
            weapon_slot,
            weapon_record,
            held,
            taker,
            in_combat,
        ));
    }
    None
}

/// Сброс на занятую ячейку: слипание стопок патронов или своп.
#[allow(clippy::too_many_arguments)]
fn drop_onto_occupant(
    view: &SlotGroupView,
    occupant_index: usize,
    group: Group,
    group_index: usize,
    held: &Held,
    inventory: &mut Inventory<Carried>,
    tables: &ItemTables,
    mp_spent: i32,
) -> DropOutcome {
    let Some(target_item) = view.items.get(occupant_index) else {
        return DropOutcome::Missed;
    };
    let target_slot = target_item.inventory_slot;

    // Слипание — только патрон в патрон, только одноимённые (ловушка `slots::merge_stacks`:
    // частичное слияние возвращает «не слиплось», уже изменив оба предмета).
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

    // Своп (`sub_5B1CF0` -> `sub_484420`): освободить ячейки вытесняемого и положить держимое
    // ОТ ЕГО ЯЧЕЙКИ (`sub_484100` с желаемой позицией -> `sub_486600`, спираль). Найденная
    // спиралью ячейка и есть место укладки (`held.pos` оригинала, out-параметр `a2+2`): кладём
    // в НЕЁ, а не в ячейку вытесняемого.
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
                    // Точка захвата свопа не измерена, откат в `(0, 0)` (модульный док).
                    grab: (0, 0),
                },
                slot,
                group: group_index,
                cell: landed_cell,
                mp_spent,
            },
            Err(_full) => {
                // Слот только что освобождён в той же группе — сюда дойти не должно; откат
                // защищает от молчаливой потери предмета.
                inventory.place(target_slot, evicted_item);
                DropOutcome::Refused(Refusal::PackIsFull)
            }
        };
    }
    // Своп не состоялся: `sub_5B1CF0` вернул 0 — это ЕДИНСТВЕННЫЙ гейт занятой цели, запасного
    // пути «вставить куда-нибудь ещё» у оригинала нет (recon §5.5, шаг 2).
    DropOutcome::Refused(Refusal::PackIsFull)
}

/// Сброс на свободную цель: спираль от желаемой ячейки.
#[allow(clippy::too_many_arguments)]
fn drop_onto_free_cell(
    view: &SlotGroupView,
    group: Group,
    group_index: usize,
    want: (i32, i32),
    held: &Held,
    inventory: &mut Inventory<Carried>,
    mp_spent: i32,
) -> DropOutcome {
    let (want_x, want_y) = want;
    // Свободная цель — `sub_5B1BE0`: `sub_484100` с желаемой позицией прыгает в `sub_486600`,
    // спиральный поиск (`slots::Grid::place_near`; ⚠️ поправка к recon-drop-tail §5.2: «в точности
    // в ячейку» тело опровергло). `OneItem` до спирали не доходит: своя ветка `sub_484100` «все
    // ячейки свободны -> (0,0)», т.е. [`slots::Grid::place`]. Сетка раскладки — снимок, мутирует
    // КОПИЯ; найденная ячейка возвращается вызывающему (он помнит её в `CellMemory`), как
    // помеченные ячейки оригинала.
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
            pick_up_mps_per_kg: crate::logic::unit_inv::UnitInvExtra::IMAGE.pick_up_mps_per_kg,
        }
    }

    /// Взятие вынимает предмет из группы НЕМЕДЛЕННО — `iter_group` его уже не видит.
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

    /// Цена — свойство группы НАЗНАЧЕНИЯ: один бронежилет стоит `0` в карман (группы 4/5/7 не
    /// проверяют пары) и `costs.wear_armor` в `S_BODY`.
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

    /// Деньги никогда не занимают курсор; отвергнутая гипотеза закреплена `assert_ne!` против
    /// гипотетического `Took`.
    #[test]
    fn taking_money_credits_nothing_onto_the_cursor() {
        let mut inventory: Inventory<Carried> = Inventory::new();
        let slot = inventory
            .insert(Group::Backpack, Carried::Money(Some(75)))
            .expect("inserted");
        // `slots::footprint` деньги не резолвит (они не называют запись ни в одной таблице),
        // поэтому раскладка собрана вручную — то, что дал бы `SlotLayout::build`, умей он класть
        // деньги в сетку.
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
                scroll: 0,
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

    /// Отказ (`can_take` вернул не `None`) оставляет предмет на курсоре: вызывающий просто не
    /// получает `Held` от `drop_into`, а исходная группа, опустевшая при взятии, остаётся пустой.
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

        // Граната (kind 4) в `S_HEAD` (принимает только шлем, kind 16) — `UnsuitablePack`.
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
        // Предмет остался у вызывающего (здесь в локальной `held`), его бывшая группа пуста.
        assert_eq!(inventory.iter_group(Group::Backpack).count(), 0);
        let _ = source_slot;
    }

    /// Блок A: [`DropOutcome`] отдаёт ЯЧЕЙКУ укладки, равную посчитанной кликом — `(cursor - grab)
    /// / CELL_PIXELS` от угла группы.
    /// Ожидание посчитано руками (`S_BAG` в `(0, 0)`, шаг `10`): курсор `(25, 15)` → `(2, 1)`;
    /// `assert_ne!` отвергает «первая свободная ячейка» (дала бы `(0, 0)`).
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

    /// Блок A, вторая сторона: сброс на ЗАНЯТУЮ ячейку отдаёт ячейку вытесненного из раскладки,
    /// построенной с памятью, — память и перетаскивание видят одну координату.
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

    /// Группа-получатель клика — та, где МЫШЬ ({ДИЗ sub_485680: обработчик сетки под курсором;
    /// sub_5B26F0 берёт стратегию [grid+80]}), а не угол предмета.
    /// Курсор на предмете `S_RIGHT`, угол (cursor-grab) уехал в `S_LEFT` (только импланты): старый
    /// порт отвечал UnsuitablePack из левой группы, оригинал свопает в правой.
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

    /// Поправка к recon-drop-tail §5.2 ({ДИЗ sub_486600}): свободная цель — СПИРАЛЬНЫЙ поиск вокруг
    /// желаемой ячейки, а не «ровно в ячейку или отказ».
    /// Желаемая (2,2) занята предметом 2x2, мышь на свободной (3,3): старый порт отвечал
    /// PackIsFull, оригинал кладёт на ближайшее свободное.
    #[test]
    fn a_drop_whose_desired_cell_is_busy_spills_to_the_nearest_free_cell() {
        const FIXTURE: &[u8] = b"\xed\xe0\xe7\xe2\xe0\xed\xe8\xe5 \xf1\xeb\xee\xf2\xe0\tx\ty\twidth\theight\tone_item\tleft_align\tunlimited\tselected_image\tsi_x\tsi_y\texpansion_mode\talways_busy\tregion0\tregion2\tregion3\r\n\
S_BAG\t0\t0\t4\t4\t0\t1\t0\t\t0\t0\t\t0\t\t\t\r\n";
        let table = SlotTable::parse("InventorySlots.txt", FIXTURE).expect("fixture");
        // «b» 2x2 углом в (1,1): заняты (1,1)..(2,2). «a» 1x1: желаемая (2,2) занята b, мышь на
        // свободной (3,3) — спираль обязана найти ближайшую свободную.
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

    /// Цель (ЖЕЛАЕМАЯ ЯЧЕЙКА) считается от угла предмета, а не от курсора.
    /// `sub_485680` кладёт дроп в сетку ПОД МЫШЬЮ при любом grab. Мышь стоит в ячейке `(2,0)`:
    /// с угла в ячейке `(1,0)` предмет ложится в `(1,0)`, а угол, вылезший за левый край сетки,
    /// уходит спиралью в ближайшую свободную `(0,0)` той же сетки.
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
        let cursor = (535, 5); // ячейка мыши (2,0) сетки S_WIDE.

        let mut exact = inventory.clone();
        let tight_grab = Held {
            grab: (12, 0), // угол = (523, 5) = ячейка (1,0).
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
            grab: (37, 0), // угол = (498, 5) = ячейка (-1,0) -- вне сетки: спираль с неё.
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
                assert_eq!(tight_cell, Placed { x: 1, y: 0 }, "ячейка угла предмета");
                assert_ne!(
                    tight_cell,
                    Placed { x: 2, y: 0 },
                    "ячейка под мышью -- не цель укладки"
                );
                // Угол (-1,0) вне сетки: спираль вернулась в ближайшую свободную (0,0).
                assert_eq!(far_cell, Placed { x: 0, y: 0 });
            }
            other => panic!("ожидали два Placed в одной группе, получили {other:?}"),
        }
    }
}
