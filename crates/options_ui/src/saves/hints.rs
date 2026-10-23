//! Описания ключей сейва для подсказок под полями формы: ключ → описание.
//!
//! Ключ — путь из имён через точку, номера в списках заменены на `[]`
//! (`squad[].placement.strength`). Поиск идёт от самого длинного пути к самому короткому, поэтому
//! общие описания (`Weapon.rounds`) работают в любом месте дерева, а частные (`purse.amount`)
//! можно уточнить. Тексты сверены с `docs/saves-original-format.md`, `crates/kdgame/src/logic/session/saves/mod.rs`
//! и комментариями к полям `PopulationPlacement`.

/// Имена восьми характеристик в порядке списка `levelup` (порядок экрана персонажа: `sub_58AD60`).
pub const TRAIT_NAMES: [&str; 8] = [
    "сила",
    "ловкость",
    "реакция",
    "точность",
    "мудрость",
    "механика",
    "зрение",
    "здоровье",
];

/// Пути списков, у которых у каждой ячейки своё имя.
#[must_use]
pub fn index_label(list_path: &str, index: usize) -> Option<String> {
    let last = list_path.rsplit('.').next().unwrap_or(list_path);
    match last {
        "levelup" => TRAIT_NAMES.get(index).map(|name| (*name).to_owned()),
        "sight" => ["радиус зрения", "угол обзора, градусы"]
            .get(index)
            .map(|name| (*name).to_owned()),
        "exits" => Some(format!("выход {}", index + 1)),
        _ => None,
    }
}

/// Нормализованный путь: JSON-указатель → имена через точку, номера — `[]`.
#[must_use]
pub fn normalize(pointer: &str) -> String {
    let mut out = String::new();
    for token in pointer.split('/').filter(|token| !token.is_empty()) {
        if token.parse::<usize>().is_ok() {
            out.push_str("[]");
        } else {
            if !out.is_empty() {
                out.push('.');
            }
            out.push_str(token);
        }
    }
    out
}

/// Описание ключа по его пути; `None` — описания нет (форма просто не пишет подсказку).
#[must_use]
pub fn describe(pointer: &str) -> Option<&'static str> {
    let path = normalize(pointer);
    // Ячейка списка (`levelup[]`) говорит то же, что список целиком.
    let stripped = Some(path.trim_end_matches("[]")).filter(|short| *short != path);
    let found = [Some(path.as_str()), stripped]
        .into_iter()
        .flatten()
        .find_map(|path| {
            let segments: Vec<&str> = path.split('.').collect();
            (0..segments.len()).find_map(|start| {
                let tail = segments[start..].join(".");
                HINTS
                    .iter()
                    .find(|(key, _)| *key == tail)
                    .map(|(_, text)| *text)
            })
        });
    found
}

/// Таблица описаний. Порядок не важен.
pub const HINTS: &[(&str, &str)] = &[
    // ---- шапка ----
    ("header", "Шапка сейва: что это за файл и когда он записан."),
    ("header.format", "Метка формата. Всегда kdr-save; если изменить, игра не признает файл своим."),
    ("header.format_version", "Версия формата сейва. Эта сборка игры читает только версию 9; другую она отвергнет."),
    ("header.level", "Уровень записи: по нему сейв подписан в списке слотов, и от него зависят память дверей и счётчики карты. Держите в согласии с текущим уровнем кампании."),
    ("header.episode", "Эпизод кампании на момент записи."),
    ("header.phase", "Фаза кампании на момент записи."),
    ("header.unix_time", "Когда записан сейв: секунды с 1 января 1970 (по этому числу панель слотов подписывает дату)."),
    ("header.description", "Имя слота, которое игрок набрал при сохранении (не длиннее 18 знаков)."),
    ("header.origin", "Откуда сейв: записан портом или привезён из .sav оригинала."),
    // ---- кошелёк ----
    ("purse", "Кошелёк отряда."),
    ("purse.amount", "Сколько денег у отряда. Предела в игре нет."),
    ("purse.enabled", "Считаются ли деньги вообще: у кошелька игры есть такой выключатель. Обычно включено."),
    // ---- кампания и локации ----
    ("campaign", "Кампания: где идёт игра, выходы с карты и запрещённые уровни."),
    ("campaign.current_level", "Текущий уровень кампании."),
    ("campaign.episode", "Эпизод кампании."),
    ("campaign.phase", "Фаза кампании: по ней сценарий решает, что происходит на картах."),
    ("campaign.exits", "Восемь выходов с текущего уровня: на какую карту ведёт каждый. none — выхода нет."),
    ("exits[]", "Выход с текущего уровня: имя карты, на которую он ведёт, или none, если выхода нет."),
    ("campaign.blocked", "Запрещённые уровни, в порядке внесения: переход на них закрыт. Уберите имя из списка, чтобы открыть путь."),
    ("campaign.pending_entry", "Уровень, с которого отряд только что пришёл: от него зависит, где отряд появится на карте. Пусто (null) — отряд никуда не переходил."),
    ("campaign.difficulty", "Сложность игры (та же настройка game.type). Пусто (null) — в сейве не записана, остаётся от новой игры."),
    ("campaign.alignment_overrides", "Отношения фракций, которые выставил сценарий: кто кому друг, враг или нейтрален."),
    ("campaign.enemy_detector", "Фракции, ставшие врагами из-за убийства их персонажа."),
    ("levels_visited", "Карты, на которых отряд уже был."),
    ("levels_visited.visited", "Посещённые карты в порядке первого посещения. Добавьте имя карты, чтобы она считалась открытой."),
    ("levels_visited.navigation_dirty", "Есть ли изменения в списке карт, которые игрок ещё не увидел на экране навигации."),
    // ---- отряд и тела ----
    ("squad", "Отряд игрока."),
    ("squad.members", "Персонажи отряда в порядке списка."),
    ("squad[]", "Персонаж отряда. Все его числа лежат в записи тела (placement); здесь они собраны в одном месте."),
    ("squad[].person", "Строка в таблице людей игры, по которой создан персонаж. Только для опознания."),
    ("squad[].body", "Номер тела персонажа в списке тел сейва. Только для опознания."),
    ("squad[].label", "Метка строки расстановки, из которой персонаж появился."),
    ("squad[].items", "Снаряжение по колонкам расстановки; уезжает с отрядом на следующую карту при высадке."),
    ("squad[].gait", "Походка: бег или шаг."),
    ("squad[].stance", "Стойка: обычная, присед или настороженная."),
    ("squad[].slots", "Предметы персонажа по ячейкам. Ячейка 0 не используется; 1 — голова, 2 — тело, 3 — руки, 4–7 — левое колено, 8–11 — правое колено, 12–21 — импланты, с 22 — рюкзак. Пустая ячейка — null."),
    ("placement", "Запись тела на карте: где стоит и все его числа."),
    ("placement.sys_name", "Строка в таблице людей игры, по которой создано тело. Только для опознания."),
    ("placement.display_name", "Имя, которое игра показывает в окнах. Менять нельзя."),
    ("placement.strength", "Сила. От неё и от ловкости зависят носимый вес и очки хода, от силы — дальность броска гранаты. Прокачка за очки уровня записана отдельно (levelup). Предел сейв не проверяет."),
    ("placement.dexterity", "Ловкость (живое значение: раны его снижают, лечение возвращает). Влияет на очки хода и разброс броска гранаты. Чтобы поднять «навсегда», меняйте ещё и «записанную ловкость» ниже."),
    ("placement.reaction", "Реакция. У прокачки предела нет."),
    ("placement.accuracy", "Точность стрельбы (живое значение: раны снижают, лечение возвращает). Чтобы поднять «навсегда», меняйте ещё и «записанную точность» ниже."),
    ("placement.wisdom", "Мудрость (интеллект): сравнивается с требованием дверей и терминалов при взломе."),
    ("placement.mechanics", "Механика (вождение): сравнивается с требованием техники при посадке за руль."),
    ("placement.record_accuracy", "Записанная точность: база, от которой игра пересчитывает живую точность при каждой смене здоровья. Ставьте то же число, что и в живой точности, чтобы правка держалась."),
    ("placement.record_dexterity", "Записанная ловкость: база для пересчёта живой ловкости, как у записанной точности."),
    ("placement.current_mp", "Очки хода, оставшиеся у персонажа сейчас. В начале каждого хода сторона получает их заново, поэтому правка работает до конца текущего хода."),
    ("placement.morale", "Мораль из таблицы людей: единственный вход таблицы паники. Живая мораль персонажа — в блоке опыта."),
    ("placement.sight", "Зрение персонажа."),
    ("placement.health", "Здоровье персонажа."),
    ("health", "Здоровье."),
    ("health.current", "Здоровье сейчас. Не ставьте выше наибольшего здоровья."),
    ("health.max", "Наибольшее здоровье. Прокачка «здоровье» растит именно его."),
    ("placement.experience", "Уровень, опыт и мораль персонажа."),
    ("experience", "Уровень, опыт и мораль."),
    ("experience.level", "Уровень персонажа."),
    ("experience.exp", "Накопленный опыт."),
    ("experience.free_points", "Свободные очки характеристик, которые игрок ещё не потратил на листе персонажа."),
    ("experience.morale", "Мораль сейчас."),
    ("experience.morale_max", "Наибольшая мораль."),
    ("placement.levelup", "Прокачка: сколько очков потрачено в каждую из восьми характеристик (сила, ловкость, реакция, точность, мудрость, механика, зрение, здоровье)."),
    ("levelup", "Прокачка: сколько очков потрачено в каждую из восьми характеристик. Игра прибавляет их к базовым значениям на листе персонажа."),
    ("placement.team", "Сторона, за которую воюет тело."),
    ("placement.position", "Где стоит тело на карте (три координаты)."),
    ("placement.hex", "Номер хекса карты, на которой стоит тело."),
    ("placement.inventory", "Предметы тела."),
    ("placement.inventory.slots", "Ячейки предметов тела подряд; пустая — null. Ячейка 0 не используется; 1 — голова, 2 — тело, 3 — руки, 4–7 — левое колено, 8–11 — правое колено, 12–21 — импланты, с 22 — рюкзак."),
    ("entities", "Все живые тела карты: люди, торговцы, техника."),
    // ---- записи героев ----
    ("hero_records", "Записи героев, ушедших с карты: вещи, импланты, прокачка и опыт. Возвращаясь, герой берёт их."),
    ("hero_records[]", "Запись одного героя."),
    ("hero_records[].name", "Имя героя в таблице людей. Только для опознания."),
    ("hero_records[].health_max", "Наибольшее здоровье героя в записи."),
    ("hero_records[].implants", "Импланты героя в записи."),
    ("hero_records[].items", "Вещи героя в записи: пары «группа, предмет». Группы: Head, Body, Hands, KneeLeft, KneeRight, Backpack."),
    ("hero_roster", "Список допущенных героев: имя и счётчик узла."),
    ("hero_roster_rev", "Ревизия списка допущенных героев: 2 — список верен как есть; нет отметки — сейв ранней сборки, список восстанавливается из состояния скриптов."),
    // ---- предметы ----
    ("Weapon", "Оружие."),
    ("Weapon.weapon", "Название оружия из таблицы weapons."),
    ("Weapon.ammo", "Какой патрон заряжен. Пусто (null) — оружие не заряжено."),
    ("Weapon.rounds", "Сколько патронов в обойме. Пусто (null) — игра обойму не считает."),
    ("Ammo", "Патроны в рюкзаке."),
    ("Ammo.ammo", "Название патрона из таблицы ammunition."),
    ("Ammo.count", "Сколько патронов."),
    ("Armor", "Броня: название из таблицы armors."),
    ("Grenade", "Граната: название из таблицы grenades."),
    ("Medikit", "Аптечка."),
    ("Medikit.equipment", "Название аптечки из таблицы equipment."),
    ("Medikit.charge", "Сколько лечения осталось в аптечке. Пусто (null) — заряд берётся из таблицы."),
    ("Implant", "Имплант: название из таблицы equipment."),
    ("Shield", "Силовой щит: название из таблицы equipment."),
    ("Camera", "Камера: название из таблицы equipment."),
    ("Scanner", "Сканер: название из таблицы equipment."),
    ("Key", "Ключ: его название (например, back_key)."),
    ("Money", "Деньги в виде предмета: сумма."),
    ("Info", "Запись энциклопедии."),
    // ---- остальные куски сейва (для сырого JSON) ----
    ("pol", "Состояние сценария кампании: триггеры, счётчики, задания, очередь действий."),
    ("handbook", "Справочник: силы, вещи и существа, о которых игрок уже узнал."),
    ("kills", "Счётчики убитых и поимённые вето на карте."),
    ("doors", "Память дверей и употреблённого на всех картах."),
    ("camera", "Поза камеры игрока."),
    ("depot", "Открытое окно-хранилище (склад предметов на земле)."),
    ("turn_current", "Чья очередь в кольце ходов."),
    ("rng", "Состояние генераторов случайных чисел: нужно, чтобы следующий ход после загрузки повторился."),
    ("ground", "Предметы, лежащие на земле (дроп с трупов и из рук)."),
    ("hacked_vehicles", "Номера взломанных роботов в порядке взлома."),
    ("door_phases", "Открытые двери: имя набора и отметка «открыта»."),
    ("machine_ammo", "Остаток патронов у машин, которые уже стреляли: номер тела и остаток."),
    ("dismounted_machines", "Машины, из которых без патронов вышел водитель (режим YOLO): номера тел."),
    ("shields", "Стоящие силовые щиты."),
    ("thrown_cameras", "Брошенные камеры."),
    ("ground_fires", "Горящая земля."),
    ("destroyed", "Разрушенное на всех картах: стёкла, ящики, двери."),
    ("spectator", "Кого отряд когда-либо видел и кто нарисован для игрока."),
    ("corpses", "Трупы людей на текущей карте."),
    ("helper", "Состояние «Помощника» (подсказок игры)."),
    ("implant_penalties", "Незавершённые последствия извлечения имплантов (режим YOLO)."),
    ("game_stats", "Статистика игры (режим YOLO): сколько врагов убил отряд и сколько заданий закрыто за всю игру."),
    ("game_stats.kills", "Всего убито отрядом."),
    ("game_stats.by_faction", "Убитые по фракциям: ключ — подкоманда (или сторона, если подкоманды нет)."),
    ("game_stats.by_character", "Убитые по персонажам: ключ — имя строки в таблице людей или техники."),
    ("game_stats.humans", "Убито людей."),
    ("game_stats.robots", "Убито роботов."),
    ("game_stats.vehicles", "Убито техники."),
    ("game_stats.quests_completed", "Выполнено заданий журнала."),
    ("game_stats.quests_failed", "Провалено заданий журнала."),
];

/// Короткие названия полей для подписей формы: путь (как у [`HINTS`]) → название.
pub const TITLES: &[(&str, &str)] = &[
    ("header.level", "Уровень записи"),
    ("header.episode", "Эпизод записи"),
    ("header.phase", "Фаза записи"),
    ("header.format", "Метка формата"),
    ("header.format_version", "Версия формата"),
    ("header.unix_time", "Время записи"),
    ("header.description", "Имя слота"),
    ("campaign.current_level", "Текущий уровень"),
    ("campaign.episode", "Эпизод"),
    ("campaign.phase", "Фаза"),
    ("campaign.exits", "Выходы с уровня"),
    ("campaign.blocked", "Запрещённые уровни"),
    ("campaign.pending_entry", "Пришли с уровня"),
    ("campaign.difficulty", "Сложность"),
    ("levels_visited.visited", "Посещённые карты"),
    (
        "levels_visited.navigation_dirty",
        "Есть непоказанные изменения карт",
    ),
    ("purse.amount", "Деньги"),
    ("purse.enabled", "Деньги считаются"),
    ("squad[].person", "Строка людей"),
    ("squad[].body", "Номер тела"),
    ("hero_records[].name", "Герой"),
    ("hero_records[].health_max", "Наибольшее здоровье"),
    ("hero_records[].implants", "Импланты"),
    ("hero_records[].items", "Вещи"),
    ("placement.display_name", "Имя"),
    ("placement.sys_name", "Строка людей"),
    ("placement.strength", "Сила"),
    ("placement.dexterity", "Ловкость"),
    ("placement.reaction", "Реакция"),
    ("placement.accuracy", "Точность"),
    ("placement.wisdom", "Мудрость"),
    ("placement.mechanics", "Механика"),
    ("placement.record_accuracy", "Записанная точность"),
    ("placement.record_dexterity", "Записанная ловкость"),
    ("placement.current_mp", "Очки хода сейчас"),
    ("placement.morale", "Мораль (по таблице)"),
    ("placement.sight", "Зрение"),
    ("placement.health", "Здоровье"),
    ("placement.experience", "Уровень и опыт"),
    ("placement.levelup", "Прокачка"),
    ("health.current", "Здоровье сейчас"),
    ("health.max", "Наибольшее здоровье"),
    ("experience.level", "Уровень"),
    ("experience.exp", "Опыт"),
    ("experience.free_points", "Свободные очки"),
    ("experience.morale", "Мораль сейчас"),
    ("experience.morale_max", "Наибольшая мораль"),
    ("levelup", "Прокачка"),
    ("hero_records[].experience", "Уровень и опыт"),
    ("Weapon.weapon", "Оружие"),
    ("Weapon.ammo", "Заряженный патрон"),
    ("Weapon.rounds", "Патронов в обойме"),
    ("Ammo.ammo", "Патрон"),
    ("Ammo.count", "Количество"),
    ("Medikit.equipment", "Аптечка"),
    ("Medikit.charge", "Заряд"),
];

/// Короткое название поля по пути; `None` — подписью остаётся имя ключа.
#[must_use]
pub fn title(pointer: &str) -> Option<&'static str> {
    let path = normalize(pointer);
    let segments: Vec<&str> = path.split('.').collect();
    (0..segments.len()).find_map(|start| {
        let tail = segments[start..].join(".");
        TITLES
            .iter()
            .find(|(key, _)| *key == tail)
            .map(|(_, text)| *text)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointers_normalize_to_dotted_paths_with_list_marks() {
        assert_eq!(
            normalize("/squad/0/placement/levelup/3"),
            "squad[].placement.levelup[]"
        );
        assert_eq!(normalize("/purse/amount"), "purse.amount");
    }

    #[test]
    fn lookup_finds_the_longest_path_then_shorter_tails() {
        assert!(describe("/squad/1/placement/strength")
            .unwrap()
            .contains("Сила"));
        assert!(describe("/purse/amount").unwrap().contains("денег"));
        // Общее описание работает глубоко внутри предмета.
        assert!(describe("/squad/0/slots/3/Weapon/rounds")
            .unwrap()
            .contains("обойме"));
        assert!(describe("/nothing/here").is_none());
    }

    /// У ячеек известных списков подпись своя у каждой ячейки; у прочих списков подписи нет.
    #[test]
    fn list_cells_have_their_own_names() {
        for list in ["squad[].placement.levelup", "campaign.exits", "x.sight"] {
            let first = index_label(list, 0).expect(list);
            let second = index_label(list, 1).expect(list);
            assert!(!first.is_empty() && first != second, "{list}");
        }
        assert!(index_label("x.other", 0).is_none());
    }

    #[test]
    fn keys_are_unique() {
        let mut keys: Vec<&str> = HINTS.iter().map(|(key, _)| *key).collect();
        keys.sort_unstable();
        let total = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), total);
    }
}
