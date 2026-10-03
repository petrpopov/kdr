//! Тактика: враждебность, тревога, смена отношений.

use crate::level::scene::*;

impl GameScene {
    /// `sub_576A80` -- **is this placement an enemy of the PLAYER'S FACTION**, the one question
    /// combat mode is built out of. Reported by `docs/audit/recon-combat-mode-k1-k3.md` §2.2,
    /// where the direction of the lookup is settled by the disassembler.
    ///
    /// The original reads it off `EnemyDetector` (singleton `sub_576080`), whose relation maps are
    /// loaded from `Scripts/Logic/alignment.txt` (`sub_576C80`, string `0x694270`) -- the very
    /// table [`crate::logic::alignment`] already parses. In terms this port has:
    ///
    /// * a body of [`turn::Side::Player`] is never hostile -- the original's first line is
    ///   `if (side(entity) == 4) return false`;
    /// * everything that is neither [`turn::Side::Enemy`] nor [`turn::Side::Civilian`] is not
    ///   hostile either: vehicles (`team none`) and traders (empty `team`) carry no faction at
    ///   all, and the original sends them into its per-ENTITY grudge map (`EnemyDetector+0x44`),
    ///   which is empty on a fresh level;
    /// * the rest are hostile exactly when their `subteam` is in the `player` row's own `enemies`
    ///   list -- `enemies[id["player"]].contains(id[subteam])`, [ДИЗ] `0x576BA0..0x576BE5`. The
    ///   lookup is ONE-WAY and is NOT symmetrised ([`crate::logic::alignment::Alignment::is_enemy`]
    ///   already gets this right).
    ///
    /// ⛔ **This replaces `turn::side_of_team(team) == Enemy`**, which was this port's own
    /// invention and disagrees with the original on **101 of the 3983 shipped placements** --
    /// every `enemy`-team body whose faction is `syndicate`, `new_order`, `rich_guard`,
    /// `trade_coalition`, `bar_guard`, `pub_security` or `none`. On `command`, `factory` and
    /// `suburbia` the old rule turned combat mode on where the original never would. The measured
    /// table is `oracle/gold/combat_hostile_placements.tsv`.
    ///
    /// A dead body is nobody's enemy. ⚠️ **Which field the ORIGINAL drops a corpse by is not
    /// proved** -- `entity+8 & 0x100000` looks like the death bit, but the walk's own mask
    /// (`0x3B0000`) does not filter it out, so the exclusion may live in the missing "brain"
    /// pointer instead (recon §4.1, UNRESOLVED). The effect is the same either way.
    #[must_use]
    pub(in crate::level::scene) fn is_hostile_to_player(&self, index: usize) -> bool {
        let Some(placement) = self.try_body(index) else {
            return false;
        };
        match turn::side_of_team(&placement.team) {
            Some(turn::Side::Enemy | turn::Side::Civilian) => {}
            _ => return false,
        }
        if placement.is_gone() {
            return false;
        }
        // Фракции-движок: вторая половина вопроса `sub_576130` — рантайм-контейнер
        // `this+68` (`sub_575330`): «убитый член его фракции → вся фракция враг». Статическая
        // таблица при этом НЕ тронута (пару пишет только скриптовый акт), поэтому читатель
        // спрашивает ОБА места.
        let subteam = placement.subteam.as_str();
        self.alignment.is_enemy(alignment::PLAYER_FACTION, subteam)
            || crate::logic::campaign::peek(|campaign| {
                campaign
                    .enemy_detector()
                    .is_enemy_name_to_subteam(alignment::PLAYER_FACTION, subteam)
            })
            .unwrap_or(false)
    }

    /// **`R7`: `sub_5767A0` — враждебны ли ДВОЕ**, а не «враждебен ли игроку»
    /// ([`Self::is_hostile_to_player`] — тот же вопрос с зашитой стороной `4`).
    ///
    /// `[ПСК 0x5767A0]` ключ каждой из двух сторон выбирается по её младшему байту
    /// (`sub_516670`), одинаково для обеих:
    ///
    /// * сторона `4` — литеральная строка `"player"` (`0x5767A0` строит её на стеке дважды, по
    ///   разу на аргумент);
    /// * сторона `2` — имя подкоманды; **подкоманды нет — сразу `false`**, ветка `return false`
    ///   стоит прямо в разборе аргумента;
    /// * сторона `8` — имя подкоманды, а при её отсутствии сущность уходит в персональную карту
    ///   обид (`EnemyDetector+0x44`);
    /// * всё прочее (техника с `team none`, торговцы) ключа не получает вовсе.
    ///
    /// ⛔ **Три из четырёх карт отношений порт не держит, и это названо, а не спрятано.** У
    /// `EnemyDetector` их четыре: фракция↔фракция (`this+10`), фракция↔сущность (`this+17`),
    /// сущность↔фракция (`this+20`), сущность↔сущность (`this+23`). Порт разбирает только первую
    /// (`alignment.txt`, [`crate::logic::alignment`]), а персональные обиды на свежей карте пусты
    /// — ровно то же основание уже записано у [`Self::is_hostile_to_player`]. Здесь вызов идёт
    /// СРАЗУ ПОСЛЕ расстановки, где обидам взяться неоткуда.
    ///
    /// Направление одностороннее и не симметризуется — так же, как у
    /// [`crate::logic::alignment::Alignment::is_enemy`].
    #[must_use]
    pub(in crate::level::scene) fn hostile_between(&self, subject: usize, other: usize) -> bool {
        hostile_between_in(&self.entities, &self.alignment, subject, other)
    }

    /// п.31 аудита (§A8): тот же вопрос БЕЗ портового гейта «жив» — для слушателей
    /// СМЕРТИ: `sub_5832E0` спрашивает враждебность жертвы в момент оповещения `3`, когда
    /// её ОЗ уже ноль, и у `sub_5767A0` это ответа не меняет.
    #[must_use]
    pub(in crate::level::scene) fn hostile_between_alive_or_dead(
        &self,
        subject: usize,
        other: usize,
    ) -> bool {
        hostile_factions_in(&self.entities, &self.alignment, subject, other)
    }

    /// **`R7`: `sub_510000` + `sub_528D60` — боевая стойка последним шагом загрузки.**
    ///
    /// `[ДИЗ 0x510009..0x51004C]` обход `(0x100, 6, 0x3B0000)`: **только люди** и **только стороны
    /// `2` и `4`** (маска `6` побитовая — «обе действующие»), у каждого слот `5` («привести к
    /// человеку»), затем `sub_528D60(человек, 0)`; ноль второго аргумента значит «никого из
    /// наблюдателей не исключать».
    ///
    /// `sub_528D60` (`[ДИЗ 0x528D60..0x528E63]`) решает так:
    ///
    /// 1. `people.txt::type == civilian` (прототип `+0x1A8 == 3`, нумерация снята с парсера
    ///    `0x5134B0`: `none 0`, `hero 1`, `enemy 2`, `civilian 3`, `antihero 4`, `questholder 5`)
    ///    — подрежим `2` сразу, никакой видимости не спрашивая;
    /// 2. иначе обход СВОЕЙ СТРОКИ карты видимости с фильтром «значение `1`», то есть всех,
    ///    **кого этот человек видит**; для каждого — `sub_5767A0`, «враждебны ли»
    ///    ([`Self::hostile_between`]); первое совпадение даёт подрежим `1` и обрывает обход;
    /// 3. обход исчерпан — подрежим `2`.
    ///
    /// ⛔ **Направление обхода перевёрнуто в спеке** `2026-08-24-registry-missing-subsystems.md`
    /// §1.9 («видит ли эту сущность хоть кто-то»). Ключи таблицы: `контекст+0x24` — строка,
    /// `контекст+0x20` — столбец, значение клетки считает объект-строка про объект-столбец
    /// (`[ДИЗ 0x554F60]`), а обход фиксирует строку. Разбор —
    ///
    /// ⚠️ **Карта видимости `dword_70FE60` — это КЭШ, и порт его не заводит.** Её клетки считают
    /// `sub_5800B0`/`sub_5801B0`, которые порт уже перенёс ([`crate::logic::vision`]), поэтому
    /// здесь тот же вопрос задаётся живьём через [`Self::sees_any_matching`]. Наблюдаемая разница
    /// одна: у оригинала стойка считается по снимку карты на момент вызова, у порта — по
    /// состоянию мира. Записано в `oracle/KNOWN_DIVERGENCES.md`.
    ///
    /// Присед не трогается: у движка присед живёт в `GraphHuman+48`, а подрежим в `+52`
    /// ([`PopulationPlacement::alert`]), и присевшему подрежим пишут точно так же.
    pub(in crate::level::scene) fn recompute_alert_stances(&mut self) {
        let watchers: Vec<usize> = self
            .entities
            .walk(
                registry::KIND_PEOPLE,
                u32::from(registry::TEAM_ENEMY | registry::TEAM_PLAYER_SQUAD),
                registry::ANY_PLACE,
            )
            .map(|(number, _)| number)
            .collect();
        for number in watchers {
            let civilian = self.try_body(number).is_some_and(|placement| {
                placement.role == Some(crate::logic::people::PersonRole::Civilian)
            });
            let alert = !civilian
                && self.sees_any_matching(number, |other| self.hostile_between(number, other));
            self.set_alert(number, alert);
        }
    }

    /// **(N3): общий обход подкоманды** — то, что у оригинала делают три обхода
    /// `(0x700, 0x0A, 0x3B0000)`: `sub_577A20` (`[ДИЗ 0x577A4B]`), `sub_5B4AC0`
    /// (`[ДИЗ 0x5B4ACC]`) и `sub_5B5E50` (`[ДИЗ 0x5B5FDB..0x5B5FF2]` — все три перепроверены).
    ///
    /// Три несущих свойства, каждое — от инструкции:
    ///
    /// 1. **маска вида не сужается** (`0x700` = «не сужать»), сторона — `0x0A` ПОБИТОВО;
    /// 2. **сторона перепроверяется байтом** — «ровно `2` или ровно `8`» (`sub_516670`, у
    ///    `sub_5B5E50` это `[ДИЗ 0x5B6084: cmp eax, 8]` и `[ДИЗ 0x5B6090: cmp eax, 2]`): маска
    ///    пропускает и комбинированные байты (`2|8`), точное равенство — нет. Байт читается из
    ///    СЛОВА записи — того же, к которому применена маска: носитель, принявший сторону
    ///    пассажира при посадке (`board_carrier`), под обход попадает, хотя строка
    ///    [`PopulationPlacement::team`] у него прежняя;
    /// 3. **пустая подкоманда = объекта нет** — у оригинала запись без `CommonAIContext`
    ///    (`ctx == 0`) пропускается до всякого сравнения; в порту это пустая строка
    ///    [`PopulationPlacement::subteam`]. Пустая запись не совпадает НИ С КАКИМ именем, включая
    ///    пустое: у оригинала имя контекста пустым не бывает никогда (контекст создаётся только
    ///    для непустой колонки `subteam`).
    ///
    /// Мёртвых сверх маски обход НЕ фильтрует — как у оригинала: третья маска `0x3B0000` бит
    /// смерти не содержит, и ни один из трёх обходов дополнительной проверки не делает.
    #[must_use]
    pub(in crate::level::scene) fn subteam_walk(&self, name: &str) -> Vec<usize> {
        self.entities
            .walk(
                registry::ANY_KIND,
                u32::from(registry::TEAM_ENEMY | registry::TEAM_CIVILIAN),
                registry::ANY_PLACE,
            )
            .filter(|(_, entry)| {
                matches!(
                    entry.word().team(),
                    registry::TEAM_ENEMY | registry::TEAM_CIVILIAN
                )
            })
            .filter(|(_, entry)| {
                let subteam = &entry.payload().placement().subteam;
                !subteam.is_empty() && subteam == name
            })
            .map(|(number, _)| number)
            .collect()
    }

    /// **(N3): `sub_5B4AC0` — «кого видит подкоманда с именем `name`»**: номера целей,
    /// по числу которых оригинал отвечает «непусто» (`a2[1] != 0`); здесь — само множество,
    /// по возрастанию номера, как у оригинала лежит в упорядоченном множестве (`sub_576700`
    /// вставляет в `std::set`).
    ///
    /// Фильтр — сторона ровно `2`/`8` + имя подкоманды ([`Self::subteam_walk`]); для каждой
    /// сущности группы берётся то, что ОНА видит, и каждая цель проходит `sub_5767A0`
    /// «враждебна наблюдателю» — [`Self::hostile_between`] с тем же направлением
    /// (наблюдатель — субъект).
    ///
    /// ⚠️ «Кого видит» у оригинала читается из матрицы видимости `dword_70FE60`, у порта —
    /// живой запрос ([`Self::visible_targets`]); расхождение уже записано в
    /// `oracle/KNOWN_DIVERGENCES.md` (та же статья, что у [`Self::recompute_alert_stances`]).
    #[must_use]
    pub(in crate::level::scene) fn group_visible_hostiles(&self, name: &str) -> Vec<usize> {
        let mut spotted: Vec<usize> = Vec::new();
        for member in self.subteam_walk(name) {
            let Some(targets) =
                self.visible_targets(member, |other| self.hostile_between(member, other))
            else {
                continue;
            };
            spotted.extend(targets);
        }
        spotted.sort_unstable();
        spotted.dedup();
        spotted
    }

    /// **(N3): `sub_577A20` — «отношение ИГРОКА к подкоманде изменилось».**
    ///
    /// У оригинала это хвост `sub_577D30` (писателя отношений): `if (a2 == "player")
    /// sub_577A20(this + 4, a3)` — рассылка идёт только когда одна из двух сторон акта
    /// `alignment` — игрок. Акт зовёт писателя ДВАЖДЫ (`(A,B)` и `(B,A)`,
    /// [`Alignment::set_relation`]), поэтому здесь проверяются ОБА имени на `"player"`, и
    /// рассылка уходит группе ВТОРОГО имени.
    ///
    /// Тело `sub_577A20` делает две вещи, и переносится только вторая:
    ///
    /// 1. ⛔ **обход слушателей менеджера отношений** («пересчитай сущность номер N», слот `0`
    ///    приёмника) — у порта слушателей нет: `EnemyDetector` не перенесён, и пересчитывать
    ///    нечего;
    /// 2. ✅ **оповещение `0x23` каждой сущности группы** —
    ///    `[ДИЗ 0x577B45: push 0x23; push 0; call 0x518ba0]`
    ///    ([`EntityEvent::FACTION_LABEL_REPAINT`]), здесь — штатная рассылка по шине
    ///    сущности ([`Self::dispatch_entity_event`]).
    ///
    /// ⚠️ **Честно: видимого эффекта у порта это событие не даёт** — подписчика на `0x23` нет,
    /// а цвет подписи считается каждым кадром по живым данным. Смысл переноса — живая точка
    /// входа: событие доходит ровно до тех записей, до которых доходило у оригинала, и будущий
    /// подписчик (`GraphEntity`, `case 35`) ляжет на готовую рассылку.
    pub(in crate::level::scene) fn notify_player_relation_changed(&mut self, name: &str) {
        for number in self.subteam_walk(name) {
            self.dispatch_entity_event(number, EntityEvent::FACTION_LABEL_REPAINT, EventArg::None);
        }
    }

    /// Слушатель строк `GameLogicDetail::PrintForceRelationChange` (`sub_510CB0`, vtable
    /// `0x68FBE4`, единственный слот) — то, чего владельцу не хватало: строка ленты при смене
    /// отношения фракций. Вызывается из [`Self::set_alignment`] по одному разу на КАЖДОЕ
    /// одностороннее направление, где отношение реально изменилось (тот же гейт
    /// [ДИЗ 0x577DFD], каким писатель оборачивает свою рассылку); `(target, subject)` —
    /// груз `{target@+0, subject@+12, rel@+24}` писателя `sub_577D30` ([ДИЗ 0x577840]).
    ///
    /// Контракт слушателя, снятый с бинаря (idalib 2026-09-22):
    ///
    /// 1. **Молчание игрока**: сырой target сравнивается с литералом `"player"`
    ///    ([ПСК 0x510CB0, `char_traits::compare`], ДО всякой печати) — направление
    ///    `(player, …)` строки не даёт, потому акт `alignment(A,B,rel)` с игроком печатает
    ///    один раз, а пара без игрока — дважды.
    /// 2. **Слово по коду** ([ДАН str_res.txt:181-183]): `0 -> lgc_neutrals`
    ///    («%s - %s - нейтральное отношение»), `1 -> lgc_enemies` («…враги»),
    ///    `2 -> lgc_friends` («…союзники»); ветка «unknown_relation» для прочих кодов
    ///    ([ПСК 0x510CB0]) в порту недостижима — `Relation` ровно из трёх вариантов.
    /// 3. **Display-имена**: оба raw-имени резолвятся в колонку `name` таблицы
    ///    ([ДИЗ 0x510d8c..0x510d93: `sub_576080` + `sub_576100`, карта `manager+0x68`]);
    ///    здесь это [`alignment::Alignment::get`]. Фолбэк на сырой ключ недостижим:
    ///    направление с незнакомым именем не проходит гейт писателя и сюда не доходит.
    /// 4. **Сборка и показ**: шаблон через `sub_5230E0` ([ДИЗ 0x510da6]), аргументы —
    ///    display-target, затем display-subject ([ДИЗ 0x510db0..0x510dc8, порядок push]),
    ///    печать `sub_492000` ([0x510dd3]) → лента `sub_56E350` ([0x510ddf]); здесь
    ///    [`crate::logic::str_res::format2`] + [`Self::post_message`].
    pub(in crate::level::scene) fn print_relation_change(
        &mut self,
        target: &str,
        subject: &str,
        relation: alignment::Relation,
    ) {
        if target == alignment::PLAYER_FACTION {
            return;
        }
        let word = match relation {
            alignment::Relation::Neutral => "lgc_neutrals",
            alignment::Relation::Enemy => "lgc_enemies",
            alignment::Relation::Friend => "lgc_friends",
        };
        let target_name = self
            .alignment
            .get(target)
            .map(|faction| faction.name.as_str())
            .unwrap_or(target);
        let subject_name = self
            .alignment
            .get(subject)
            .map(|faction| faction.name.as_str())
            .unwrap_or(subject);
        let template = self.strings.get(word);
        let line = crate::logic::str_res::format2(template, target_name, subject_name);
        self.post_message(line);
    }

    /// Записать подрежим одному телу и, если оно стоит, привести стойку в согласие с ним —
    /// `[ДИЗ 0x5460C0]`: `mov [ecx+0x34], eax`, следом `sub_545FC0(this, [ecx+0x30])`, то есть
    /// стойка переустанавливается ПРЕЖНИМ значением, а меняет её именно подрежим.
    ///
    /// `[ДИЗ 0x546024..0x546032]` — та самая переустановка: `cmp [edi+0x34], 2; setne al; inc eax`.
    /// Подрежим `1` даёт позу `2` ([`movepoints::Stance::GuardStand`]), `2` — позу `1`
    /// ([`movepoints::Stance::SimpleStand`]); у присевшего (`+0x30 == 1`) ветка стойки другая, и
    /// поза не пересобирается вовсе.
    pub(in crate::level::scene) fn set_alert(&mut self, index: usize, alert: bool) {
        let Some(placement) = self.try_body_mut(index) else {
            return;
        };
        placement.alert = alert;
        if placement.stance.is_crouching() {
            return;
        }
        let stance = if alert {
            movepoints::Stance::GuardStand
        } else {
            movepoints::Stance::SimpleStand
        };
        if placement.stance == stance {
            return;
        }
        placement.stance = stance;
        // ⛔ Слепок загрузки (`PreparedLevel::characters`) собран РАНЬШЕ этого пересчёта и держит
        // стоячий блок клипов, поэтому смена стойки обязана уйти рендеру разовым пушем — тем же,
        // каким её отправляет `Self::set_stance` (`sub_449800`). Пересборку уровня пуш не
        // переживает, но её переустанавливает `Self::all_body_stance_pools`, которая читает
        // ЖИВУЮ стойку тела (инвариант 1 `HANDOFF.md`).
        if let Some(pools) = self.body_pools(index) {
            let pools = pools.for_stance(stance).clone();
            self.pending_stance_pools.push((index, pools));
        }
    }
}

/// «враждебен ли `other` субъекту» по `alignment.txt` — свободная половина
/// [`GameScene::hostile_between`], чтобы выстрельные свободные функции ниже могли звать её с
/// кусками сцены, пока тела заимствованы.
pub(in crate::level::scene) fn hostile_between_in(
    entities: &registry::Registry<Body>,
    alignment: &alignment::Alignment,
    subject: usize,
    other: usize,
) -> bool {
    let (Some(subject_body), Some(other_body)) = (
        GameScene::body_of(entities, subject),
        GameScene::body_of(entities, other),
    ) else {
        return false;
    };
    // Порт-гарда KDR-144 «давить врагов»: мёртвое тело никому не враг. У `sub_5767A0`
    // этой проверки НЕТ — она нужна порту для ходоков; слушателям СМЕРТИ (п.31 аудита,
    // `sub_5832E0` спрашивает враждебность УМИРАЮЩЕЙ жертвы в момент оповещения `3`,
    // когда ОЗ уже ноль) служит [`hostile_factions_in`] без гейта.
    if subject_body.is_gone() || other_body.is_gone() {
        return false;
    }
    hostile_factions_in(entities, alignment, subject, other)
}

/// **п.31 аудита (§A8)**: ядро парного вопроса `sub_5767A0` БЕЗ гейта «жив» — фракции
/// и таблица отношений, как у оригинала: оповещение `3` шины игры уходит, когда жертва
/// уже при нулевых ОЗ, и «враг ли она мне» от этого не меняется.
pub(in crate::level::scene) fn hostile_factions_in(
    entities: &registry::Registry<Body>,
    alignment: &alignment::Alignment,
    subject: usize,
    other: usize,
) -> bool {
    // «давить врагов»: сторона — из СЛОВА записи (`sub_516670`), не из строки
    // расстановки. Носитель принимает сторону севшего СЛОВОМ (`sub_515A30`/`sub_518F80`), строка
    // остаётся «none» — и машина со словом «игрок» не считалась враждебной никому. Четвёртый
    // читатель того же второго хозяина (после `try_select`, `cursor_target`,
    // `hidden_movement_candidate`).
    let key = |number: usize| -> Option<String> {
        let entry = entities.entry(number)?;
        let placement = entry.payload().placement();
        match entry.word().team() {
            registry::TEAM_PLAYER_SQUAD => Some(alignment::PLAYER_FACTION.to_owned()),
            registry::TEAM_ENEMY | registry::TEAM_CIVILIAN => {
                (!placement.subteam.is_empty()).then(|| placement.subteam.clone())
            }
            _ => None,
        }
    };
    let (Some(subject_key), Some(other_key)) = (key(subject), key(other)) else {
        return false;
    };
    if alignment.is_enemy(&subject_key, &other_key) {
        return true;
    }
    // Фракции-движок: вторая половина парного запроса `sub_5767A0` — рантайм-контейнеры
    // `EnemyDetector` (`sub_575330`, `this+68`/`this+80`): «убитый член фракции → вся
    // фракция враг». Кампания — thread-local, сцене для ответа не нужна, поэтому свободная
    // функция читает её напрямую; без кампании (юнит-стенд) ответа нет — ровно прежний ответ.
    crate::logic::campaign::peek(|campaign| {
        campaign
            .enemy_detector()
            .is_enemy_pair(&subject_key, &other_key)
    })
    .unwrap_or(false)
}
