//! «Первая фраза» КДР доремастера 1.8: NPC, впервые замеченный бойцом на ходу, поворачивается к
//! нему и заговаривает сам. Механизм есть только в `game.exe` 1.8; в kdgame (ремастер, 1.64) его
//! нет вовсе: ни класса `FirstPhraseDrv`, ни `FirstPhraseManagerImp` в RTTI, строка
//! `scripts/logic/phrases_` лежит в таблице `.data` (`0x703804`) без единого читателя. Поэтому порт
//! включает его ПО ДАННЫМ — колонкой `first` в `random_phrases.txt`
//! ([`crate::logic::random_phrases::RandomPhrases::has_first_column`]), которую пишет только
//! переводчик 1.8; на ремастере поведение не меняется.
//!
//! # Как это устроено в `game.exe` 1.8
//!
//! **Наблюдатель.** `FirstPhraseDrv` (ctor `sub_4E8150`, vtables `0x655BD8`/`0x655BCC`/`0x655BC0`)
//! — декоратор цепочки активности движения, бит `0x400` слова фабрики `sub_4EEF80` {ДИЗ}. Бит
//! несёт ТОЛЬКО слово приказа игрока `0x8FBB` (три вызова: `sub_5455B0`, `sub_5461A0`,
//! `sub_547F60`); слова ИИ `0x3A7`/`0x227`/`0x47`/`0x42`/`0x27`/`0x20` его не несут. Значит,
//! наблюдатель живёт, пока идёт ходьба по приказу игрока, и смотрит СОБСТВЕННЫМИ глазами ходока
//! (`entity+0x18 → +0x3C`, наблюдатель события 1 «стало видно»):
//!
//! ```text
//! ctor:     для каждого, кого ходок видит СЕЙЧАС → sub_4E84F0(тело)
//! событие 1 (стало видно)                     → sub_4E84F0(тело)
//! sub_4E84F0(тело): если менеджер.slot4(тело) /*ещё не сказана*/
//!                   и менеджер.slot6(тело) /*фраза есть*/ → множество +24 (по номеру тела)
//! слот 2 (можно ли в следующий гекс): множество +24 непусто → НЕТ (ходьба встаёт на гексе)
//! слот 1 (тик; a3 == 0 — активность кончилась): флаг +16 = 1; пока sub_4E85E0 → «жива»
//! sub_4E85E0: множество +24 непусто → каждому RotateActivity(тело → лицом к ходоку, слово 0x82)
//!               в список +32, множество очистить;
//!             иначе тикнуть повороты списка по порядку; первый доигравший →
//!               QuestServer.slot5(ходок, тело) = sub_57EEE0, убрать из списка
//! ```
//!
//! **Разговор.** `sub_57EEE0` — тот же разговор, что по клику (`sub_57EC00`, вид 0), только вид 2:
//! событие 6 подписчикам, обход заданий `sub_579390`, в конце `менеджер.slot5(тело)` (отметить
//! «сказана»). В `sub_579390` виды 0 и 2 различий не имеют (`sub_57AB60`: `v33 = вид == 0 || вид ==
//! 2`; `sub_579C10` для обоих вносит имя в множество «уже говорили» `dword_6CC0E4`). Хвост:
//!
//! ```text
//! первая_встреча = имени нет в dword_6CC0E4       // sub_579EB0, ДО внесения
//! ... задания (sub_57AAE0, sub_57AB60) ...
//! если ни одно задание не отозвалось → npc.slot9(первая_встреча)    // sub_57D9A0
//! sub_57D9A0(1): если менеджер.slot4 (ещё не сказана): slot5 (отметить);
//!                   фраза есть → показать её (slot7 = sub_4FD9F0, колонка 5) иначе slot9(0)
//!                иначе — НИЧЕГО
//! sub_57D9A0(0): обычная болтовня (UsePhraseManagerImp)
//! ```
//!
//! **Хранение.** Множество «сказана» — `FirstPhraseManagerImp+8`, ключ — `sys_name` тела
//! (`entity+12 → +4`, тот же, по которому ищется строка `phrases_N.txt`); кусок сейва
//! `logic_first_phrase` (`sub_55DBF0`). Стирается подписчиком спавнера на событие 1 при смене
//! эпизода (`sub_4FDB30`: байт события = `dword_6CBAB0 != новый эпизод`, `sub_58D610`) {ПСК}.
//! Множество «уже говорили» `dword_6CC0E4` — в куске заданий, стирается перечитыванием таблицы
//! заданий (`sub_579F20` из `sub_579810`/`sub_57A130`); порт стирает его вместе с первым при смене
//! эпизода {ВЫВ}: таблицы заданий 1.8 — по эпизоду (`quests_<N>.txt`).
//!
//! **«Фраза есть»** (`sub_4FD4B0`): строка имени найдена в `phrases_<эпизод+1>.txt` и ячейка
//! колонки 5 не равна `-` {ДИЗ `0x4FD87A..0x4FD8BF`}. Переводчик прочерку ключей не даёт, порт
//! читает «ключей нет» как «фразы нет». ⚠️ Пустая ячейка у `game.exe` — «фраза есть» с пустым
//! текстом (`phrases_3`, `jenny`): поворот и разговор состоялись бы; у порта ключей нет — фразы нет.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Что ответить в конце разговора, если ни одно задание не отозвалось (`sub_57D9A0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TalkLine {
    /// Показать первую фразу (`FirstPhraseManagerImp::slot7`, колонка 5).
    First,
    /// Обычная болтовня (`UsePhraseManagerImp`).
    Chatter,
    /// Ничего: первая встреча, но фраза этого имени уже была сказана.
    Silent,
}

/// Два множества имён: «первая фраза сказана» (`FirstPhraseManagerImp+8`) и «с этим уже говорили»
/// (`dword_6CC0E4`). Живёт в кампании и едет в сейве.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirstPhraseMemory {
    /// `FirstPhraseManagerImp+8`: имена, чья первая фраза сказана (или отмечена сказанной).
    #[serde(default)]
    pub said: BTreeSet<String>,
    /// `dword_6CC0E4`: имена, с которыми уже был разговор вида 0 или 2.
    #[serde(default)]
    pub met: BTreeSet<String>,
}

impl FirstPhraseMemory {
    /// `sub_4E84F0`: ставить ли тело в очередь наблюдателя — фраза есть (`slot6`) и ещё не сказана
    /// (`slot4`, `sub_4FD970`).
    #[must_use]
    pub fn should_approach(&self, sys_name: &str, has_first: bool) -> bool {
        has_first && !self.said.contains(sys_name)
    }

    /// `sub_579EB0` + `sub_579C10` (виды 0 и 2): была ли это первая встреча; имя вносится сразу,
    /// чем бы разговор ни кончился.
    pub fn meet(&mut self, sys_name: &str) -> bool {
        self.met.insert(sys_name.to_owned())
    }

    /// `sub_57D9A0` — ответ NPC, когда задания промолчали.
    pub fn line(&mut self, sys_name: &str, first_meeting: bool, has_first: bool) -> TalkLine {
        if !first_meeting {
            return TalkLine::Chatter;
        }
        if !self.said.insert(sys_name.to_owned()) {
            return TalkLine::Silent;
        }
        if has_first {
            TalkLine::First
        } else {
            TalkLine::Chatter
        }
    }

    /// Хвост `sub_57EEE0` (`менеджер.slot5`): разговор по первой фразе отмечает её сказанной, даже
    /// если вместо неё отозвалось задание.
    pub fn mark_said(&mut self, sys_name: &str) {
        self.said.insert(sys_name.to_owned());
    }

    /// Смена эпизода (`sub_4FDB30`): оба множества пусты.
    pub fn reset(&mut self) {
        self.said.clear();
        self.met.clear();
    }

    /// Пусто ли (для сейва: пустой кусок не пишется).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.said.is_empty() && self.met.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Первая встреча с именем, у которого есть фраза: показ, и второй раз она не звучит.
    #[test]
    fn the_first_phrase_is_said_once_per_name() {
        let mut memory = FirstPhraseMemory::default();
        assert!(memory.should_approach("loris", true));
        let first = memory.meet("loris");
        assert!(first);
        assert_eq!(memory.line("loris", first, true), TalkLine::First);
        assert!(!memory.should_approach("loris", true));
        let again = memory.meet("loris");
        assert!(!again);
        assert_eq!(memory.line("loris", again, true), TalkLine::Chatter);
    }

    /// Без фразы (`-`): наблюдатель тело не берёт, первая встреча отвечает обычной болтовнёй и всё
    /// равно отмечает имя сказанным (`sub_57D9A0`: slot5 до проверки slot6).
    #[test]
    fn a_name_without_a_first_phrase_chatters_and_is_marked() {
        let mut memory = FirstPhraseMemory::default();
        assert!(!memory.should_approach("police", false));
        let first = memory.meet("police");
        assert_eq!(memory.line("police", first, false), TalkLine::Chatter);
        assert!(memory.said.contains("police"));
    }

    /// Задание отозвалось на первой встрече: фраза не показана и не отмечена, наблюдатель её ещё
    /// ждёт; разговор вида 2 потом отмечает её, но показывает уже болтовню (встреча не первая).
    #[test]
    fn a_quest_answer_on_the_first_meeting_keeps_the_phrase_pending() {
        let mut memory = FirstPhraseMemory::default();
        assert!(memory.meet("bartolomiu"));
        assert!(memory.should_approach("bartolomiu", true));
        let first = memory.meet("bartolomiu");
        assert_eq!(memory.line("bartolomiu", first, true), TalkLine::Chatter);
        memory.mark_said("bartolomiu");
        assert!(!memory.should_approach("bartolomiu", true));
    }

    /// Первая встреча после того, как фраза уже сказана (другое тело того же имени не в счёт —
    /// ключ имя): `sub_57D9A0(1)` молчит.
    #[test]
    fn a_first_meeting_after_the_phrase_was_said_is_silent() {
        let mut memory = FirstPhraseMemory::default();
        memory.mark_said("job");
        let first = memory.meet("job");
        assert_eq!(memory.line("job", first, true), TalkLine::Silent);
    }

    #[test]
    fn an_episode_change_forgets_both_sets() {
        let mut memory = FirstPhraseMemory::default();
        memory.meet("tony");
        memory.mark_said("tony");
        memory.reset();
        assert!(memory.is_empty());
        assert!(memory.should_approach("tony", true));
    }
}
