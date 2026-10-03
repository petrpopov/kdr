//! Тактика: враждебность, тревога, смена отношений.

use crate::level::scene::*;

impl GameScene {
    /// `sub_576A80` — враждебно ли размещение ФРАКЦИИ ИГРОКА: вопрос, из которого строится боевой режим (направление поиска settled дизассемблером, `docs/audit/recon-combat-mode-k1-k3.md` §2.2). Оригинал читает его из `EnemyDetector` (синглтон `sub_576080`), карты отношений которого грузятся из `Scripts/Logic/alignment.txt` (`sub_576C80`, строка `0x694270`) — той же таблицы, что разбирает [`crate::logic::alignment`]. На языке порта:
    /// * тело [`turn::Side::Player`] никогда не враждебно (первая строка оригинала `if (side(entity) == 4) return false`);
    /// * всё, что не [`turn::Side::Enemy`] и не [`turn::Side::Civilian`], тоже не враждебно: техника (`team none`) и торговцы (пустой `team`) фракции не несут, оригинал отправляет их в персональную карту обид (`EnemyDetector+0x44`), на свежем уровне пустую;
    /// * остальные враждебны ровно тогда, когда их `subteam` входит в список `enemies` строки `player` — `enemies[id["player"]].contains(id[subteam])`, [ДИЗ] `0x576BA0..0x576BE5`. Поиск ОДНОСТОРОННИЙ и не симметризуется ([`crate::logic::alignment::Alignment::is_enemy`]).
    /// Заменяет `turn::side_of_team(team) == Enemy` — выдумку порта, расходившуюся с оригиналом на 101 из 3983 шипнутых размещений (каждое `enemy`-тело с фракцией `syndicate`, `new_order`, `rich_guard`, `trade_coalition`, `bar_guard`, `pub_security` или `none`; на `command`, `factory` и `suburbia` старое правило включало боевой режим там, где оригинал не включил бы). Замеренная таблица — `oracle/gold/combat_hostile_placements.tsv`.
    /// Мёртвый — ничей враг. ⚠️ По какому полю ОРИГИНАЛ отбрасывает труп, не доказано: `entity+8 & 0x100000` похоже на бит смерти, но маска обхода (`0x3B0000`) его не отфильтровывает, исключение может жить в отсутствующем указателе «мозга» (UNRESOLVED); эффект тот же.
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
        // Вторая половина вопроса `sub_576130`: рантайм-контейнер `this+68` (`sub_575330`) — «убитый член его фракции → вся фракция враг». Статическая таблица не тронута (пару пишет только скриптовый акт), поэтому читатель спрашивает ОБА места.
        let subteam = placement.subteam.as_str();
        self.alignment.is_enemy(alignment::PLAYER_FACTION, subteam)
            || crate::logic::campaign::peek(|campaign| {
                campaign
                    .enemy_detector()
                    .is_enemy_name_to_subteam(alignment::PLAYER_FACTION, subteam)
            })
            .unwrap_or(false)
    }

    /// `sub_5767A0` — враждебны ли ДВОЕ, а не «враждебен ли игроку» ([`Self::is_hostile_to_player`] — тот же вопрос с зашитой стороной `4`). `[ПСК 0x5767A0]`: ключ каждой стороны выбирается по её младшему байту (`sub_516670`), одинаково для обеих:
    /// * сторона `4` — литеральная строка `"player"` (`0x5767A0` строит её на стеке по разу на аргумент);
    /// * сторона `2` — имя подкоманды; подкоманды нет — сразу `false` (ветка стоит прямо в разборе аргумента);
    /// * сторона `8` — имя подкоманды, а при её отсутствии сущность уходит в персональную карту обид (`EnemyDetector+0x44`);
    /// * прочее (техника `team none`, торговцы) ключа не получает.
    /// Из четырёх карт отношений `EnemyDetector` (фракция↔фракция `this+10`, фракция↔сущность `this+17`, сущность↔фракция `this+20`, сущность↔сущность `this+23`) порт держит одну — первую (`alignment.txt`, [`crate::logic::alignment`]); персональные обиды на свежей карте пусты (то же основание у [`Self::is_hostile_to_player`]), а вызов идёт СРАЗУ ПОСЛЕ расстановки, где обидам взяться неоткуда. Направление одностороннее, как у [`crate::logic::alignment::Alignment::is_enemy`].
    #[must_use]
    pub(in crate::level::scene) fn hostile_between(&self, subject: usize, other: usize) -> bool {
        hostile_between_in(&self.entities, &self.alignment, subject, other)
    }

    /// Тот же вопрос БЕЗ портового гейта «жив» — для слушателей СМЕРТИ: `sub_5832E0` спрашивает враждебность жертвы в момент оповещения `3`, когда её ОЗ уже ноль, и у `sub_5767A0` это ответа не меняет.
    #[must_use]
    pub(in crate::level::scene) fn hostile_between_alive_or_dead(
        &self,
        subject: usize,
        other: usize,
    ) -> bool {
        hostile_factions_in(&self.entities, &self.alignment, subject, other)
    }

    /// `sub_510000` + `sub_528D60` — боевая стойка последним шагом загрузки. `[ДИЗ 0x510009..0x51004C]`: обход `(0x100, 6, 0x3B0000)` — только люди и только стороны `2` и `4` (маска `6` побитовая), у каждого слот `5` («привести к человеку»), затем `sub_528D60(человек, 0)`; ноль — «никого из наблюдателей не исключать». `sub_528D60` (`[ДИЗ 0x528D60..0x528E63]`):
    /// 1. `people.txt::type == civilian` (прототип `+0x1A8 == 3`; нумерация с парсера `0x5134B0`: `none 0`, `hero 1`, `enemy 2`, `civilian 3`, `antihero 4`, `questholder 5`) — подрежим `2` сразу, видимость не спрашивается;
    /// 2. иначе обход СВОЕЙ СТРОКИ карты видимости с фильтром «значение `1`» — всех, кого этот человек видит; для каждого `sub_5767A0` «враждебны ли» ([`Self::hostile_between`]); первое совпадение даёт подрежим `1` и обрывает обход;
    /// 3. обход исчерпан — подрежим `2`.
    /// Направление обхода в спеке `2026-08-24-registry-missing-subsystems.md` §1.9 («видит ли эту сущность хоть кто-то») перевёрнуто: `контекст+0x24` — строка, `контекст+0x20` — столбец, значение клетки считает объект-строка про объект-столбец (`[ДИЗ 0x554F60]`), а обход фиксирует строку.
    /// ОТСТУПЛЕНИЕ: карта видимости `dword_70FE60` — КЭШ, порт его не заводит: её клетки считают `sub_5800B0`/`sub_5801B0`, которые порт уже перенёс ([`crate::logic::vision`]), вопрос задаётся живьём через [`Self::sees_any_matching`]. У оригинала стойка считается по снимку карты на момент вызова, у порта — по состоянию мира.
    /// Присед не трогается: он живёт в `GraphHuman+48`, подрежим в `+52` ([`PopulationPlacement::alert`]), присевшему подрежим пишут так же.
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

    /// Общий обход подкоманды — три обхода оригинала `(0x700, 0x0A, 0x3B0000)`: `sub_577A20` (`[ДИЗ 0x577A4B]`), `sub_5B4AC0` (`[ДИЗ 0x5B4ACC]`) и `sub_5B5E50` (`[ДИЗ 0x5B5FDB..0x5B5FF2]`, все три перепроверены). Три несущих свойства:
    /// 1. маска вида не сужается (`0x700`), сторона — `0x0A` ПОБИТОВО;
    /// 2. сторона перепроверяется байтом — «ровно `2` или ровно `8`» (`sub_516670`; у `sub_5B5E50` — `[ДИЗ 0x5B6084: cmp eax, 8]` и `[ДИЗ 0x5B6090: cmp eax, 2]`): маска пропускает и комбинированные байты (`2|8`), точное равенство нет. Байт читается из СЛОВА записи — того, к которому применена маска: носитель, принявший сторону пассажира при посадке (`board_carrier`), под обход попадает, хотя строка [`PopulationPlacement::team`] прежняя;
    /// 3. пустая подкоманда = объекта нет: запись без `CommonAIContext` (`ctx == 0`) пропускается до сравнения; у порта это пустая [`PopulationPlacement::subteam`]. Она не совпадает НИ С КАКИМ именем, включая пустое: имя контекста пустым не бывает (контекст создаётся только для непустой колонки `subteam`).
    /// Мёртвых сверх маски обход не фильтрует, как у оригинала: третья маска `0x3B0000` бит смерти не содержит.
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

    /// `sub_5B4AC0` — «кого видит подкоманда с именем `name`»: номера целей, по числу которых оригинал отвечает «непусто» (`a2[1] != 0`); здесь само множество по возрастанию номера (у оригинала `sub_576700` вставляет в `std::set`). Фильтр — сторона ровно `2`/`8` + имя ([`Self::subteam_walk`]); для каждой сущности группы берётся то, что ОНА видит, и каждая цель проходит `sub_5767A0` «враждебна наблюдателю» ([`Self::hostile_between`], наблюдатель — субъект).
    /// ОТСТУПЛЕНИЕ: «кого видит» у оригинала читается из матрицы видимости `dword_70FE60`, у порта — живой запрос ([`Self::visible_targets`]); та же статья, что у [`Self::recompute_alert_stances`].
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

    /// `sub_577A20` — «отношение ИГРОКА к подкоманде изменилось». У оригинала хвост `sub_577D30` (писателя отношений): `if (a2 == "player") sub_577A20(this + 4, a3)` — рассылка только когда одна из сторон акта `alignment` — игрок. Акт зовёт писателя ДВАЖДЫ (`(A,B)` и `(B,A)`, [`Alignment::set_relation`]), поэтому проверяются ОБА имени на `"player"`, рассылка уходит группе ВТОРОГО имени.
    /// Тело `sub_577A20` делает две вещи, переносится вторая: (1) обход слушателей менеджера отношений («пересчитай сущность N», слот `0` приёмника) — слушателей у порта нет, `EnemyDetector` не перенесён; (2) оповещение `0x23` каждой сущности группы — `[ДИЗ 0x577B45: push 0x23; push 0; call 0x518ba0]` ([`EntityEvent::FACTION_LABEL_REPAINT`]), здесь штатная рассылка по шине сущности ([`Self::dispatch_entity_event`]).
    /// ⚠️ Видимого эффекта у порта событие не даёт: подписчика на `0x23` нет, цвет подписи считается каждый кадр по живым данным. Смысл — живая точка входа: событие доходит до тех записей, до которых доходило у оригинала, и будущий подписчик (`GraphEntity`, `case 35`) ляжет на готовую рассылку.
    pub(in crate::level::scene) fn notify_player_relation_changed(&mut self, name: &str) {
        for number in self.subteam_walk(name) {
            self.dispatch_entity_event(number, EntityEvent::FACTION_LABEL_REPAINT, EventArg::None);
        }
    }

    /// Слушатель строк `GameLogicDetail::PrintForceRelationChange` (`sub_510CB0`, vtable `0x68FBE4`, единственный слот): строка ленты при смене отношения фракций. Вызывается из [`Self::set_alignment`] по разу на КАЖДОЕ одностороннее направление, где отношение реально изменилось (гейт [ДИЗ 0x577DFD], которым писатель оборачивает рассылку); `(target, subject)` — груз `{target@+0, subject@+12, rel@+24}` писателя `sub_577D30` ([ДИЗ 0x577840]). Контракт снят с бинаря:
    /// 1. молчание игрока: сырой target сравнивается с литералом `"player"` ([ПСК 0x510CB0, `char_traits::compare`], ДО печати) — направление `(player, …)` строки не даёт, поэтому акт `alignment(A,B,rel)` с игроком печатает один раз, пара без игрока — дважды;
    /// 2. слово по коду ([ДАН str_res.txt:181-183]): `0 -> lgc_neutrals` («%s - %s - нейтральное отношение»), `1 -> lgc_enemies` («…враги»), `2 -> lgc_friends` («…союзники»); ветка «unknown_relation» ([ПСК 0x510CB0]) недостижима — `Relation` ровно из трёх вариантов;
    /// 3. display-имена: оба raw-имени резолвятся в колонку `name` таблицы ([ДИЗ 0x510d8c..0x510d93: `sub_576080` + `sub_576100`, карта `manager+0x68`]), здесь [`alignment::Alignment::get`]; фолбэк на сырой ключ недостижим — направление с незнакомым именем гейт писателя не пропускает;
    /// 4. сборка и показ: шаблон через `sub_5230E0` ([ДИЗ 0x510da6]), аргументы — display-target, затем display-subject ([ДИЗ 0x510db0..0x510dc8, порядок push]), печать `sub_492000` ([0x510dd3]) → лента `sub_56E350` ([0x510ddf]); здесь [`crate::logic::str_res::format2`] + [`Self::post_message`].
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

    /// Записать подрежим одному телу и, если оно стоит, привести стойку в согласие: `[ДИЗ 0x5460C0]`: `mov [ecx+0x34], eax`, следом `sub_545FC0(this, [ecx+0x30])` — стойка переустанавливается ПРЕЖНИМ значением, а меняет её подрежим. `[ДИЗ 0x546024..0x546032]` (`cmp [edi+0x34], 2; setne al; inc eax`): подрежим `1` даёт позу `2` ([`movepoints::Stance::GuardStand`]), `2` — позу `1` ([`movepoints::Stance::SimpleStand`]); у присевшего (`+0x30 == 1`) ветка стойки другая, поза не пересобирается.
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
        // Слепок загрузки (`PreparedLevel::characters`) собран РАНЬШЕ этого пересчёта и держит стоячий блок клипов, поэтому смена стойки уходит рендеру разовым пушем, как у `Self::set_stance` (`sub_449800`). Пересборку уровня пуш не переживает, её переустанавливает `Self::all_body_stance_pools` по ЖИВОЙ стойке тела.
        if let Some(pools) = self.body_pools(index) {
            let pools = pools.for_stance(stance).clone();
            self.pending_stance_pools.push((index, pools));
        }
    }
}

/// «Враждебен ли `other` субъекту» по `alignment.txt` — свободная половина [`GameScene::hostile_between`], чтобы выстрельные свободные функции ниже звали её с кусками сцены, пока тела заимствованы.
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
    // Гарда порта «давить врагов»: мёртвое тело никому не враг. У `sub_5767A0` проверки нет — она нужна порту для ходоков; слушателям СМЕРТИ (`sub_5832E0` спрашивает враждебность УМИРАЮЩЕЙ жертвы в момент оповещения `3`, ОЗ уже ноль) служит [`hostile_factions_in`] без гейта.
    if subject_body.is_gone() || other_body.is_gone() {
        return false;
    }
    hostile_factions_in(entities, alignment, subject, other)
}

/// Ядро парного вопроса `sub_5767A0` БЕЗ гейта «жив» — фракции и таблица отношений, как у оригинала: оповещение `3` шины игры уходит при нулевых ОЗ жертвы, и «враг ли она мне» от этого не меняется.
pub(in crate::level::scene) fn hostile_factions_in(
    entities: &registry::Registry<Body>,
    alignment: &alignment::Alignment,
    subject: usize,
    other: usize,
) -> bool {
    // «Давить врагов»: сторона из СЛОВА записи (`sub_516670`), не из строки расстановки. Носитель принимает сторону севшего СЛОВОМ (`sub_515A30`/`sub_518F80`), строка остаётся «none», и машина со словом «игрок» не считалась враждебной никому. Четвёртый читатель того же второго хозяина (после `try_select`, `cursor_target`, `hidden_movement_candidate`).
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
    // Вторая половина парного запроса `sub_5767A0` — рантайм-контейнеры `EnemyDetector` (`sub_575330`, `this+68`/`this+80`): «убитый член фракции → вся фракция враг». Кампания thread-local, сцене не нужна, поэтому свободная функция читает её напрямую; без кампании (юнит-стенд) ответа нет — как прежде.
    crate::logic::campaign::peek(|campaign| {
        campaign
            .enemy_detector()
            .is_enemy_pair(&subject_key, &other_key)
    })
    .unwrap_or(false)
}
