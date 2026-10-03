//! Четыре глагола наград и отношений фракций — `exp`, `give`, `money`, `alignment`.
//! Все МГНОВЕННЫЕ: делают всё за один `update`, в котором [`super::act::LeafAct`] пишет их в
//! журнал.
//!
//! # Откуда зовётся
//!
//! [`super::act::LeafAct::update`], на первом `update` листа сразу после записи
//! [`ActEvent`](super::act::ActEvent) — в кадр, где мгновенные акты оригинала делают
//! работу (их `update` кончается `done = 1`). [`perform`] разбирает четыре глагола и игнорирует остальные.
//!
//! # Чего здесь НЕТ намеренно
//!
//! `inc`/`dec`/`add`/`reset`/`pulse`, `addrec`/`eraserec`/`add_news` и `qsend`: адресат — реестр,
//! журнал квестов и пул новостей, а не уровень;
//! их продолжает применять [`PolRuntime::apply_new_effects`](super::runtime::PolRuntime) по журналу
//! актов. Переносить сюда «для симметрии» запрещено.

use super::act::ActCtx;
use super::ast::{ActVerbKind, Arg};
use crate::logic::alignment::Relation;

/// Выполнить эффект листового глагола в мире, если он наш.
/// Чужие глаголы и вызовы, которых парсер породить не мог (`give` без имени, `alignment` с
/// неизвестным третьим словом),
/// молча игнорируются — как у оригинала: `PoL::GiveItemsAct` пишет строку в лог и возвращается.
pub fn perform(verb: ActVerbKind, args: &[Arg], ctx: &mut ActCtx<'_>) {
    match verb {
        ActVerbKind::Exp => perform_exp(args, ctx),
        ActVerbKind::Give => perform_give(args, ctx),
        ActVerbKind::Money => perform_money(args, ctx),
        ActVerbKind::Alignment => perform_alignment(args, ctx),
        // ≙ `PoL::PrintAct 630110`: непустая строка → лента (`56E350`); ведущий `$` снимается,
        // остаток разрешается через `sub_6300E0`.
        ActVerbKind::Print => perform_print(args, ctx),
        _ => {}
    }
}

/// `print(...)` — ≙ `PoL::PrintAct`: всё тело — `sub_56E350(text)` для непустой строки.
/// Префикс `$` — собственный шаг акта (`sub_6300E0`): ключ ищет локализованную фразу,
/// ключ без строки не печатает ничего.
fn perform_print(args: &[Arg], ctx: &mut ActCtx<'_>) {
    let Some(text) = args.first().and_then(|arg| match arg {
        Arg::Str(text) => Some(text.as_str()),
        _ => None,
    }) else {
        return;
    };
    let line = match text.strip_prefix('$') {
        Some(key) => ctx.world().str_res(key),
        None => text.to_owned(),
    };
    if !line.is_empty() {
        ctx.world().post_feed_line(&line);
    }
}

/// `exp(N)` — ≙ `PoL::GiveExpAct` `0x630B40`: `sub_526A20(total, 4)` плюс счётчик статистики.
/// Сначала считается отряд (первый цикл `sub_526A20` обходит реестр сущностей
/// с видом `256` / фильтром `4`), [`split_experience`] делит `N`, каждый боец получает долю.
fn perform_exp(args: &[Arg], ctx: &mut ActCtx<'_>) {
    let total = int_arg(args.first());
    let squad = ctx.world().squad_size();
    let per_member = split_experience(total, squad);
    ctx.world().grant_experience(&per_member);
    // Вторая половина `GiveExpAct::Do` (`[ДИЗ 0x630B40]`): сырое `N` в открытый отчёт
    // (`sub_6244B0`) поверх раздачи по отряду; пустой список молчит, как у оригинала
    // (`dword_7115C4`).
    ctx.report_experience(total);
}

/// Как `sub_526A20` делит `total` на `squad` бойцов по порядку.
///
/// `[ДИЗ]` `0x526A9F`..`0x526B18`; форма арифметики и есть всё поведение:
///
/// ```text
/// 0x526a9f  test esi, esi          ; esi = how many fighters
/// 0x526aa1  je   0x526ab9          ; none at all -> per = 1, and the loop below runs zero times
/// 0x526aa3  mov  eax, ebx          ; ebx = the script's N
/// 0x526aa5  cdq
/// 0x526aa6  idiv esi               ; eax = N / n  (SIGNED, truncated toward zero), edx = N % n
/// 0x526aa8  mov  esi, eax          ; per
/// 0x526ab1  mov  [ebp+8], edx      ; rem
/// 0x526ab4  cmove esi, eax(=1)     ; per == 0 -> per = 1
/// ...
/// 0x526b10  cmp  ebx, [ebp+8]      ; i vs rem
/// 0x526b13  setl al                ; SIGNED less-than
/// 0x526b16  add  eax, esi          ; per + (i < rem)
/// 0x526b18  push eax               ; the ONE value handed to sub_514190
/// ```
///
/// ⚠️ Hex-Rays печатает последний вызов как `sub_514190(sheet, detector, per, per + (i < rem))` —
/// четыре аргумента, два значения опыта. По `[ДИЗ]` в теле цикла один `push`:
/// значение одно, с бонусом остатка. Порт отдаёт по одному числу на бойца.
///
/// ⚠️ **Родной баг знака воспроизведён, не исправлен.** `per == 0 -> per = 1` писали для награды,
/// которой не хватает на всех, но он срабатывает и по знаку: любое `N` с `|N| < n` даёт `per == 0`,
/// так что `exp(-5)` на шестерых даёт каждому **+1**, а `exp(5)` раздаёт одиннадцать очков вместо
/// пяти. Штрафы кампании (`exp(-50)`, `exp(-100)`, `exp(-500)`) далеки от дыры.
///
/// ⚠️ Следствие того же знакового сравнения: при `N < 0` остаток `idiv` ОТРИЦАТЕЛЕН, `i < rem`
/// ложно для всех `i`, остаток не раздаётся: `exp(-50)` на троих забирает 48, не 50.
/// У награды остаток положителен и раздаётся до последнего очка. Пустой отряд даёт пустой вектор
/// (`per = 1` и обход пустого).
#[must_use]
pub fn split_experience(total: i32, squad: usize) -> Vec<i32> {
    // Отряд, не влезающий в знаковый 32-битный счёт, невозможен (у оригинала `int`); ответ «никого»
    // — собственная охрана порта.
    let Ok(count) = i32::try_from(squad) else {
        return Vec::new();
    };
    if count == 0 {
        return Vec::new();
    }
    let remainder = total % count;
    let mut per = total / count;
    if per == 0 {
        per = 1;
    }
    (0..count)
        .map(|index| per + i32::from(index < remainder))
        .collect()
}

/// `give(item[, whom])` — ≙ `PoL::GiveItemsAct` `0x6331D0`: два строковых поля, `+12` — что дать,
/// `+24` — кому (может быть пусто).
///
/// Оригинал разрешает цель в три шага: явное имя (`sub_5C6A50(+24)`), текущий собеседник
/// (`sub_6349C0()`), игрок (`sub_5C6B40()`).
/// **У порта собеседника нет**, средний шаг отсутствует, и пустой второй аргумент = игрок. Во всех
/// вызовах `.act` второй аргумент пуст, кроме `give(mutant_key,player)` (191 вызов), так что потери
/// нет.
///
/// Имя передаётся как есть: `sub_5C6E70` разрешает его `sub_537C60` по базе предметов и отдаёт
/// описание `sub_53C890`; ⚠️ разрешает ли та же функция имена НАБОРОВ из `Scripts/item_sets.txt` —
/// НЕ УСТАНОВЛЕНО, не гадаем. Разрешение имени и помещение вещи в инвентарь — половина шва на стороне мира.
fn perform_give(args: &[Arg], ctx: &mut ActCtx<'_>) {
    let Some(item) = args.first().and_then(Arg::as_ident) else {
        return;
    };
    let to = args.get(1).and_then(Arg::as_ident);
    ctx.world().give(item, to);
    // Хвост слотов `ThingsGiver` (`[ДИЗ 0x632A50` и девяти соседей`]`): +1 в счётчик снаряжения
    // отчёта (`sub_624500`) на каждый give; печатается словом «снаряжение», без числа.
    ctx.report_equipment();
}

/// `money(N)` — ≙ `PoL::GiveMoneyAct` `0x631A90`: `sub_52C360(n)` прибавляет `n` к общему кошельку
/// через запись каталога `"money"`, `sub_624520(n)` двигает счётчик статистики.
/// ⚠️ В 19 ЖИВЫХ `.act` вызовов 0, но слово встречается 19 раз во всём каталоге (`money(-50)`,
/// `money(10)`, `money(2000)`, …) — файл, ставший живым, получит работающий глагол.
fn perform_money(args: &[Arg], ctx: &mut ActCtx<'_>) {
    let amount = int_arg(args.first());
    ctx.world().give_money(amount);
    // Вторая половина `GiveMoneyAct::Do` (`[ДИЗ 0x631A90]`): сумма в открытый отчёт (`sub_624520`),
    // частью строки «%i денег» на закрытии.
    ctx.report_money(amount);
}

/// `alignment(a, b, relation)` — ≙ `PoL::AlignmentAct` `0x631CD0`: берёт менеджер фракций
/// (`sub_576080`) и зовёт писателя `sub_577D30` ДВАЖДЫ — `(A,B,rel)` и `(B,A,rel)`.
/// Отношение симметрично, поэтому `alignment(police,player,neutral)` и
/// `alignment(player,syndicate,neutral)` равны по эффекту; симметрия — в
/// [`Alignment::set_relation`](crate::logic::alignment::Alignment), чтобы будущий писатель получил её даром.
fn perform_alignment(args: &[Arg], ctx: &mut ActCtx<'_>) {
    let (Some(a), Some(b), Some(word)) = (
        args.first().and_then(Arg::as_ident),
        args.get(1).and_then(Arg::as_ident),
        args.get(2).and_then(Arg::as_ident),
    ) else {
        return;
    };
    let Some(relation) = relation_from_keyword(word) else {
        return;
    };
    ctx.world().set_alignment(a, b, relation);
}

/// Третий аргумент `alignment(...)` так, как его разбирает конструктор оригинала.
///
/// `[ДИЗ]` `0x631AB0` — `PoL::AlignmentAct::AlignmentAct` сохраняет vftable и сравнивает третью
/// строку с девятью литералами, по три на отношение:
///
/// | words | field `+12` | here |
/// |---|---|---|
/// | `friends`, `friend`, `friendly` | `2` | [`Relation::Friend`] |
/// | `enemy`, `enemies`, `hostile` | `1` | [`Relation::Enemy`] |
/// | `neutral`, `neutrals`, `neutrally` | `0` | [`Relation::Neutral`] |
///
/// Сравнение `char_traits::compare` по точной длине: с учётом регистра, без префиксов. Кампания
/// использует четыре из девяти: `enemy` (112), `neutral` (53), `friends` (19), `friend` (10).
///
/// ⚠️ **Десятое слово в оригинале не определено**: конструктор не инициализирует `+12` до цепочки,
/// и неизвестное слово оставляет мусор из кучи. UB не портируется:
/// здесь `None`, [`perform_alignment`] ничего не делает (решение порта; в данных не встречается).
#[must_use]
pub fn relation_from_keyword(word: &str) -> Option<Relation> {
    match word {
        "friends" | "friend" | "friendly" => Some(Relation::Friend),
        "enemy" | "enemies" | "hostile" => Some(Relation::Enemy),
        "neutral" | "neutrals" | "neutrally" => Some(Relation::Neutral),
        _ => None,
    }
}

/// Один `INTTYPE`-аргумент как `int` оригинала (`parse::ACT_VERBS`); насыщение и `0` — для вручную
/// собранных [`Arg`], не для `.act`.
fn int_arg(arg: Option<&Arg>) -> i32 {
    let value = arg.and_then(Arg::as_int).unwrap_or(0);
    i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Эталонная таблица арифметики `sub_526A20`.
    ///
    /// ⚠️ Две из четырёх строк отчёта рекона неверны, и это видно без бинарника: `(1500, 7) →
    /// [215,215,215,215,214,214,214]` в сумме **1502** (`1500 = 7·214 + 2`, добавку получают ДВОЕ);
    /// `(-50, 6) → [1,1,1,1,1,1]` заявляет дыру знака, но `-50 / 6 = -8 ≠ 0`, ветка `per = 1` не
    /// срабатывает (дыре нужно `|N| < n`).
    /// Формула `[ДИЗ]`-подтверждена на `0x526A9F`; здесь исправленные значения, а настоящая дыра
    /// знака — в отдельном тесте.
    #[test]
    fn experience_is_split_the_way_the_original_splits_it() {
        assert_eq!(split_experience(1500, 4), vec![375, 375, 375, 375]);
        assert_eq!(
            split_experience(1500, 7),
            vec![215, 215, 214, 214, 214, 214, 214]
        );
        assert_eq!(split_experience(100, 6), vec![17, 17, 17, 17, 16, 16]);
        assert_eq!(split_experience(-50, 6), vec![-8, -8, -8, -8, -8, -8]);
    }

    /// НАГРАДА раздаётся до последнего очка, ШТРАФ теряет остаток.
    ///
    /// `[ДИЗ]` `0x526B13 setl al` — ЗНАКОВОЕ сравнение с остатком, знак которого `idiv` берёт от
    /// делимого. При `N > 0` первые `rem` бойцов берут по лишнему очку и сумма = `N`;
    /// при `N < 0` остаток отрицателен, `i < rem` ложно для всех, остаток испаряется (`exp(-50)` на
    /// троих = 48). Обе половины — оригинала.
    #[test]
    fn a_reward_is_exact_and_a_penalty_loses_its_remainder() {
        for squad in 1..=8usize {
            let count = i32::try_from(squad).unwrap();
            for total in [1500, 100, 3000, 14500, 1, 7] {
                let shares = split_experience(total, squad);
                assert_eq!(shares.len(), squad);
                if total / count != 0 {
                    assert_eq!(
                        shares.iter().sum::<i32>(),
                        total,
                        "exp({total}) over {squad} fighters"
                    );
                }
            }
            for total in [-50, -100, -500, -14500] {
                let shares = split_experience(total, squad);
                assert_eq!(shares.len(), squad);
                if total / count != 0 {
                    assert_eq!(
                        shares.iter().sum::<i32>(),
                        total - total % count,
                        "exp({total}) over {squad} fighters loses the remainder"
                    );
                }
            }
        }
    }

    /// Родной баг знака воспроизведён: штраф меньше отряда становится наградой, а награда меньше
    /// отряда более чем удваивается.
    #[test]
    fn a_penalty_smaller_than_the_squad_turns_into_a_reward() {
        assert_eq!(split_experience(-5, 6), vec![1, 1, 1, 1, 1, 1]);
        assert_eq!(split_experience(-1, 2), vec![1, 1]);
        assert_eq!(split_experience(5, 6), vec![2, 2, 2, 2, 2, 1]);
    }

    /// Пустой отряд не получает ничего (цикл по реестру оригинала не выполняется).
    #[test]
    fn nobody_in_the_squad_gets_nothing() {
        assert!(split_experience(1500, 0).is_empty());
        assert!(split_experience(-1500, 0).is_empty());
    }

    /// Отряд из одного получает всё, и штрафы тоже.
    #[test]
    fn a_squad_of_one_gets_the_whole_sum() {
        assert_eq!(split_experience(1500, 1), vec![1500]);
        assert_eq!(split_experience(-500, 1), vec![-500]);
    }

    #[test]
    fn every_keyword_of_the_original_maps_to_its_code() {
        for word in ["friends", "friend", "friendly"] {
            assert_eq!(relation_from_keyword(word), Some(Relation::Friend));
            assert_eq!(relation_from_keyword(word).unwrap().code(), 2);
        }
        for word in ["enemy", "enemies", "hostile"] {
            assert_eq!(relation_from_keyword(word), Some(Relation::Enemy));
            assert_eq!(relation_from_keyword(word).unwrap().code(), 1);
        }
        for word in ["neutral", "neutrals", "neutrally"] {
            assert_eq!(relation_from_keyword(word), Some(Relation::Neutral));
            assert_eq!(relation_from_keyword(word).unwrap().code(), 0);
        }
        assert_eq!(relation_from_keyword("Enemy"), None, "compare is exact");
        assert_eq!(relation_from_keyword("enem"), None);
        assert_eq!(relation_from_keyword(""), None);
    }
}
