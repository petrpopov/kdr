//! ⭐ **Задача `R3`: общий список сущностей заполняет НАСТОЯЩАЯ игра, а не тест.**
//!
//! `docs/REGLAMENT.md` §6, дефект №1 — «написано, доказано, не вызывается». Ядро реестра доказано
//! исполнением байтов (`tests/oracle_registry.rs`), и ровно поэтому здесь **ни один тест не зовёт
//! ни `add`, ни `erase`**: каждый грузит НАСТОЯЩУЮ карту из файлов игры, крутит НАСТОЯЩИЕ кадры
//! [`GameScene::tick`] — тот же вызов, что делает оконный цикл, — и потом смотрит, что стало с
//! реестром.
//!
//! Карта — `h_house`, и это не произвол: её вступительная сцена (`__sys.act:44` →
//! `first_scene_act`) начинается с пяти `disappear` и пяти `spawnz`, то есть за три секунды
//! игрового времени сама снимает с карты семь тел и ставит двенадцать. Другого места, где порт
//! удаляет и добавляет записи реестра по ходу игры, сегодня нет.
//!
//! Каждый тест молча пропускается, когда файлы игры не подключены, — как и всякий тест этого
//! пакета, читающий поставку.

use kdgame::level::scene::{Body, BusKind, GameScene};
use kdgame::logic::campaign;
use kdgame::logic::death::DeathStrategy;
use kdgame::logic::hidden_movement_screen::Form;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::registry::{
    Registry, ANY_KIND, ANY_PLACE, ANY_TEAM, KIND_PEOPLE, KIND_TRADER, KIND_VEHICLE, PLACE_ON_MAP,
    SLOTS, TEAM_CIVILIAN, TEAM_CREATED, TEAM_ENEMY, TEAM_PLAYER_SQUAD,
};
use kdgame::logic::spawn::Section;
use kdgame::logic::squad::PLAYER_TEAM;
use kdgame::logic::vision::PERSON_INNER_RADIUS;
use kdgame::model::species::Action;
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use winit::keyboard::KeyCode;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &Path) -> bool {
    let there = base
        .join("Data_unpacked/kdr_scripts/Scripts/acts/__sys.act")
        .is_file();
    assert!(
        there || std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR указывает на {base:?}, а там нет Scripts/acts"
    );
    there
}

/// Настоящая `h_house` с чистой кампанией — так же, как её строит `logic_pol_c4_wiring.rs`.
fn h_house() -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    runtime::reset();
    campaign::reset();
    let assets = Rc::new(Assets::new(base));
    GameScene::load(assets, "h_house").ok()
}

/// Настоящая карта по имени, с чистой кампанией — [`h_house`] для любого уровня.
fn map(level: &str) -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    runtime::reset();
    campaign::reset();
    let assets = Rc::new(Assets::new(base));
    GameScene::load(assets, level).ok()
}

/// Настоящие кадры уровня: [`GpuScene::tick`], тот же вызов, что делает оконный цикл.
fn run_frames(scene: &mut GameScene, frames: usize) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    for _ in 0..frames {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(Duration::from_millis(50), &mut ctx);
    }
}

/// Кампания ровно из тех объявлений, которые нужны одному тесту, — шипнутые файлы не читаются.
/// Тот же приём, что в `logic_pol_c4_wiring.rs`.
fn install_campaign(source: &str) {
    runtime::install(PolRuntime::from_sources(vec![(
        "r4a1b.act".to_owned(),
        source.as_bytes().to_vec(),
    )]));
}

/// Настоящая карта с уже поставленной кампанией — `install_campaign` обязан отработать ДО загрузки:
/// объявление уровня читается на входе в него.
fn level_with_campaign(level: &str, source: &str) -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    runtime::reset();
    campaign::reset();
    install_campaign(source);
    let assets = Rc::new(Assets::new(base));
    GameScene::load(assets, level).ok()
}

/// Ответить «да» окну вербовки «Взять %s в команду?» — НАЖАТИЕМ КЛАВИШИ, тем же скан-кодом, что
/// читает `QuestionBox::on_event` (слот 37, `sub_477370`). Без ответа очередь актов стоит вечно.
fn run_frames_answering(scene: &mut GameScene, frames: usize) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    for _ in 0..frames {
        run_frames(scene, 1);
        if scene.debug_recruit_question().is_some() {
            let mut ctx = SceneCtx {
                sound: &sound,
                text: &text,
                present: None,
            };
            scene.on_event(
                UiEvent::Key {
                    code: KeyCode::KeyY,
                    state: UiElementState::Pressed,
                    repeat: false,
                },
                &mut ctx,
            );
        }
    }
}

/// Кадры с закрытием реплик — [`GameScene::debug_dismiss_line`], тот же путь, которым окно
/// закрывают клавиша `Esc`/`Enter`/`Пробел` и кнопка. Нужен там, где тест ждёт, пока очередь
/// актов ДОИГРАЕТ: гейт хода KDR-71 ≙ `sub_510260` держит кольцо спящим, пока она непуста, а
/// реплика в headless сама не кончается — без звукового устройства конец фразы не наступает, и
/// окно стояло бы вечно (E1: «этот шов существует для тестов других подсистем, которым реплика
/// просто мешает доиграть сцену»).
fn run_frames_dismissing(scene: &mut GameScene, frames: usize) {
    for _ in 0..frames {
        if scene.debug_say_line().is_some() {
            scene.debug_dismiss_line();
        }
        run_frames(scene, 1);
    }
}

/// Слоты, которые выдаёт УЗКАЯ маска стороны `0x04` — та самая, которую вносят `R5`–`R9`.
fn player_squad_slots(registry: &Registry<Body>) -> Vec<usize> {
    registry
        .walk(ANY_KIND, u32::from(TEAM_PLAYER_SQUAD), ANY_PLACE)
        .map(|(slot, _)| slot)
        .collect()
}

/// ⭐ `R5b`: слоты стороны CIVILIAN (`0x08`) — с раздачей байта их на карте много и без
/// увольнений, поэтому увольнение сверяется приращением этого списка.
fn civilian_slots(registry: &Registry<Body>) -> Vec<usize> {
    registry
        .walk(ANY_KIND, u32::from(TEAM_CIVILIAN), ANY_PLACE)
        .map(|(slot, _)| slot)
        .collect()
}

/// ⭐ **`R4a2`: сверять два хранилища больше нечего — за каждым занятым слотом СТОИТ тело.**
///
/// До этой задачи здесь стоял перебор всех номеров через [`GameScene::try_body`] — единственный
/// способ спросить второе хранилище, минуя реестр. Второго хранилища не осталось: тело ЕСТЬ
/// нагрузка записи, и «тело вне реестра» перестало быть выразимым по типу. Что ещё имеет смысл
/// проверять — это обратную половину: занятый слот обязан отдавать тело, и пустой обязан не
/// отдавать ничего. Держит она то, что дверь к телу и обход реестра — одна и та же дырчатая
/// раскладка, а не две.
///
/// Проверяются ВСЕ [`SLOTS`] номеров, включая слот `0`, которого добавление не занимает никогда,
/// и хвост за последним телом.
fn every_occupied_slot_has_a_body(scene: &GameScene) -> Vec<usize> {
    let mut occupied = Vec::new();
    for number in 0..SLOTS {
        let slot_taken = scene.entities().is_occupied(number);
        assert_eq!(
            slot_taken,
            scene.try_body(number).is_some(),
            "слот {number}: реестр говорит «занят = {slot_taken}», а дверь к телу отвечает иначе"
        );
        if slot_taken {
            occupied.push(number);
        }
    }
    occupied
}

/// Всё, что лежит в реестре, обходом по всем живым: `(номер слота, слово)`.
///
/// ⭐ `R4a1`: нагрузки у записи больше нет. До этой задачи она несла индекс тела в списке
/// расстановки — второе имя того же тела; теперь номер слота И ЕСТЬ номер тела
/// (`GameScene::body`), и дублировать его было бы вторым источником правды.
fn contents(registry: &Registry<Body>) -> Vec<(usize, u32)> {
    registry
        .walk(ANY_KIND, ANY_TEAM, ANY_PLACE)
        .map(|(slot, entry)| (slot, entry.word().raw()))
        .collect()
}

/// Вид, с которым тело секции обязано лежать в реестре.
fn kind_of(section: Section) -> u32 {
    match section {
        Section::People => KIND_PEOPLE,
        Section::Vehicles => KIND_VEHICLE,
        Section::Traders => KIND_TRADER,
    }
}

/// ⭐ Загрузка карты кладёт в реестр КАЖДОЕ поставленное тело, по записи на тело, и номер слота
/// есть номер этого тела.
///
/// Ни один вызов реестра здесь не делается руками: карта просто загружена.
#[test]
fn loading_a_level_registers_every_body_it_seated() {
    let Some(scene) = h_house() else {
        return;
    };
    let entries = contents(scene.entities());
    let bodies = entries.len();
    assert!(bodies > 0, "h_house обязана поставить тела");

    // Номера слотов — подряд с ЕДИНИЦЫ: слот 0 добавление не занимает никогда.
    let slots: Vec<usize> = entries.iter().map(|(slot, _)| *slot).collect();
    assert_eq!(slots, (1..=bodies).collect::<Vec<_>>());

    // ⭐ `R4a2`: за каждым занятым слотом стоит тело, а тела вне реестра не бывает по типу.
    assert_eq!(
        slots,
        every_occupied_slot_has_a_body(&scene),
        "обход выдал не те слоты, что заняты в массиве"
    );

    // Слово вида: вид по секции тела, «на карте» у всех, а младший байт — СТОРОНА.
    //
    // ⭐ `R5b`: сторона приходит ИЗ ДАННЫХ — из колонки `team` таблицы расстановки
    // (`player=4`, `enemy=2`, `civilian=8`, `none`/пусто=1), а торговцам подаётся литеральная `8`
    // (`[ДИЗ 0x54DAE1: push 8]`). Ожидание здесь выписано ТАБЛИЦЕЙ, а не вызовом
    // `spawn_runtime::team_byte_for`: иначе проверка сравнивала бы функцию саму с собой.
    //
    // ⭐ `0x04` получает СТАРТОВЫЙ отряд, а не только приехавший: у оригинала байт переписывает
    // приём в отряд (`sub_5C6780` → `sub_5287F0`, разбор с адресами — у самой регистрации в
    // `scene.rs`), а у порта момент приёма на своей карте — `Squad::form`. Строка `player` в
    // колонке даёт ту же четвёрку, так что оба писателя сходятся.
    let mut squad_bodies = 0;
    let mut by_side: std::collections::BTreeMap<u8, usize> = std::collections::BTreeMap::new();
    for (slot, word) in &entries {
        let placement = scene.body(*slot);
        assert_eq!(
            word & 0x700,
            kind_of(placement.section),
            "слот {slot}: вид записи не отвечает секции тела"
        );
        let expected = match (placement.section, placement.team.as_str()) {
            (Section::Traders, _) => TEAM_CIVILIAN,
            (_, "player") => TEAM_PLAYER_SQUAD,
            (_, "enemy") => TEAM_ENEMY,
            (_, "civilian") => TEAM_CIVILIAN,
            _ => TEAM_CREATED,
        };
        if placement.section == Section::People && placement.team == PLAYER_TEAM {
            squad_bodies += 1;
        }
        assert_eq!(
            (*word & 0xFF) as u8,
            expected,
            "слот {slot}: тело (секция {:?}, команда {:?}) получило не тот младший байт",
            placement.section,
            placement.team
        );
        *by_side.entry((*word & 0xFF) as u8).or_default() += 1;
        assert_eq!(word & 0x3B_0000, 0x1_0000, "слот {slot}: «сама на карте»");
    }
    // ⛔ **Проверка выше была бы вакуумной на одной стороне.** `h_house` обязана нести и `2`, и
    // `4`: без второго младшего байта мутация «всем ставим 1» и мутация «всем, кроме отряда,
    // ставим 2» прошли бы зелёными.
    assert!(
        by_side.get(&TEAM_ENEMY).copied().unwrap_or(0) > 0,
        "на `h_house` обязаны быть тела стороны ENEMY: {by_side:?}"
    );
    assert!(
        by_side.get(&TEAM_PLAYER_SQUAD).copied().unwrap_or(0) > 0,
        "на `h_house` обязано быть тело стороны PLAYER: {by_side:?}"
    );
    // `logic_squad.rs` держит, что `h_house` формирует отряд ровно из одного бойца: без этой
    // строки проверка выше прошла бы и на карте, где отрядных тел нет вовсе.
    assert_eq!(
        squad_bodies,
        scene.squad().members.len(),
        "записей с младшим байтом 0x04 не столько, сколько бойцов в отряде"
    );
    assert_eq!(
        squad_bodies, 1,
        "logic_squad: h_house формирует отряд из одного бойца"
    );
    // На h_house есть тела всех видов, которые там вообще бывают: проверка выше была бы вакуумной,
    // если бы вид у всех совпадал.
    let kinds: std::collections::BTreeSet<u32> =
        entries.iter().map(|(_, word)| word & 0x700).collect();
    assert!(
        kinds.len() >= 2,
        "на h_house обязаны быть тела хотя бы двух видов, иначе проверка вида ничего не ловит"
    );
}

/// ⭐ Вступительная сцена карты РЕАЛЬНО правит реестр: семь `disappear` уносят записи, двенадцать
/// `spawnz` их добавляют — и номера снесённых ПЕРЕИСПОЛЬЗУЮТСЯ.
///
/// Проверяется цепочка целиком: объявление уровня, условия `context`/`hero`, триггер, очередь
/// актов, `ScriptWorld::disappear` → удаление из реестра, `ScriptWorld::spawn_by_sys_id` →
/// добавление. Ни один глагол здесь не зовётся напрямую.
#[test]
fn the_opening_scene_erases_and_adds_registry_entries_through_real_frames() {
    let Some(mut scene) = h_house() else {
        return;
    };
    let before = contents(scene.entities());
    assert_eq!(before.len(), 17, "recon-script-09 §6.1: сначала 17 тел");

    run_frames(&mut scene, 60);

    let after = contents(scene.entities());
    assert_eq!(
        after.len(),
        22,
        "recon-script-09 §6.2: после сцены на карте 22 тела -- 17 - 7 + 12"
    );
    // ⭐ `R4a2`: занятость слотов и наличие тел сходятся и ПОСЛЕ того, как сцена унесла семерых и
    // поставила двенадцать. До `R4a1` здесь стояло `population_placements().len() == 29`: список
    // тел рос на каждый `spawnz` и никогда не сжимался, потому что `disappear` в нём только
    // помечал. Считать «сколько тел на карте» его длиной больше нельзя.
    let slots: Vec<usize> = after.iter().map(|(slot, _)| *slot).collect();
    assert_eq!(
        slots,
        every_occupied_slot_has_a_body(&scene),
        "обход выдал не те слоты, что заняты в массиве, после вступительной сцены"
    );

    // ⭐ Номера ПЕРЕИСПОЛЬЗОВАНЫ: двенадцать новых тел не могли бы уместиться в номера 1..=22,
    // если бы номер выдавал монотонный счётчик -- тот дошёл бы до 29.
    let highest = after.iter().map(|(slot, _)| *slot).max().expect("не пусто");
    assert!(
        highest <= 22,
        "самый большой номер слота {highest}: дырки от снесённых тел не переиспользованы"
    );
    let freed: Vec<usize> = before
        .iter()
        .map(|(slot, _)| *slot)
        .filter(|slot| !after.iter().any(|(alive, _)| alive == slot))
        .collect();
    assert!(
        freed.is_empty(),
        "слоты {freed:?} остались пустыми, хотя новым телам номеров не хватило"
    );
}

/// ⭐ **`R4a2`: исчезнувшего тела НЕТ, а его номер выдаётся заново — на настоящих кадрах.**
///
/// `[ПСК 0x51F590]` у движка удаление из реестра ЕСТЬ уничтожение объекта: слот обнуляется
/// (`[ДИЗ 0x51F5C2: mov dword [eax+edx*4],0]`), и следом идёт удаляющий деструктор
/// (`[ДИЗ 0x51F5CD: call [eax]]`); «отцепить, но оставить жить» там нет
/// (`docs/audit/2026-08-22-registry-01-structure.md` §5). До `R4a2` порт запись снимал, а тело в
/// хранилище только помечал, и по прежнему номеру оно ещё выдавалось.
///
/// ⛔ **КРАСНЕЕТ на пометке вместо удаления**: помеченное тело достаётся по своему номеру
/// [`GameScene::try_body`], и первая же проверка ниже это ловит.
///
/// Ни одного вызова реестра руками: вступительная сцена `h_house` (`first_scene_act`) сама делает
/// пять `disappear` и пять `spawnz`, унося семь тел и ставя двенадцать.
#[test]
fn a_disappeared_body_is_unreachable_and_its_number_is_handed_out_again() {
    let Some(mut scene) = h_house() else {
        return;
    };
    // Те самые семеро, которых унесёт сцена: пять имён, которые называет `first_scene_act`
    // (`logic_pol_c4_wiring.rs` держит тот же список).
    let names = [
        "controller",
        "controller_n",
        "controller_w",
        "controller_w_n",
        "patrol_drone",
    ];
    let doomed: Vec<(usize, String)> = scene
        .bodies()
        .filter(|(_, placement)| names.contains(&placement.sys_name.as_str()))
        .map(|(number, placement)| (number, placement.sys_name.clone()))
        .collect();
    assert_eq!(
        doomed.len(),
        7,
        "recon-script-09 §6.2: пять `disappear` уносят семь тел, {doomed:?}"
    );

    run_frames(&mut scene, 60);

    // Ни одного из семи на карте не осталось — ни обходом, ни по имени.
    assert!(
        !scene
            .bodies()
            .any(|(_, placement)| names.contains(&placement.sys_name.as_str())),
        "обход выдал тело, которое сцена унесла"
    );

    for (number, name) in &doomed {
        // ⛔ Здесь красная реализация, которая тело лишь помечает: по прежнему номеру она отдаёт
        // ТО ЖЕ САМОЕ тело.
        assert_ne!(
            scene.try_body(*number).map(|placement| &placement.sys_name),
            Some(name),
            "по номеру #{number} достаётся всё то же тело {name}: исчезновение его лишь пометило"
        );
        // ⭐ И вторая половина: освободившийся номер выдан ЗАНОВО. Двенадцать новых тел не
        // уместились бы в номера `1..=22`, если бы номер выдавал монотонный счётчик, — а при
        // пометке вместо удаления эти семь номеров вообще не освободились бы.
        assert!(
            scene.entities().is_occupied(*number),
            "номер #{number}, освободившийся после {name}, не достался никому из двенадцати новых"
        );
        assert!(
            scene.try_body(*number).is_some(),
            "слот #{number} занят, а тела за ним нет"
        );
    }
}

/// ⭐ **`R4a1b`: вербовка ПЕРЕПИСЫВАЕТ слово живой записи, и узкая маска отвечает по-новому.**
///
/// `[ДИЗ 0x5C678D..0x5C67D8]` приём в отряд зовёт `sub_5287F0(тело, 4)`, а тот кончается тремя
/// вызовами по слову записи — `[ДИЗ 0x528A3E call 0x516670]` (старый младший байт),
/// `[ДИЗ 0x528A46 call 0x515A30]` (`and [ecx+8], ~байт`), `[ДИЗ 0x528A50 call 0x518F80]`
/// (`or [ecx+8], байт`). Разбор с инструкциями — у `Registry::set_team`.
///
/// ⛔ **КРАСНЕЕТ, если сторона правится только строкой тела.** Обход `walk(0x700, 0x04, 0x3B0000)`
/// завербованного не выдаст: слово останется с байтом `0x01`, каким его положила фабрика. Пока
/// все обходы порта идут широкой маской `0xFF`, это невидимо — узкие маски по стороне вносят
/// `R5`–`R9`, и вот тогда каждый завербованный отбирался бы неверно. Поэтому проверка стоит на
/// МАСКЕ, а не на составе отряда: состав был бы зелёным и до правки.
///
/// Скриптового вызова здесь нет: ставится кампания из одного триггера, а дальше идут настоящие
/// кадры и настоящий ответ клавишей на окно вербовки.
#[test]
fn recruiting_through_real_frames_rewrites_the_entrys_own_word() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    install_campaign("strigger r4a1b_join = context(h_house,0) : add_hero(bartolomiu).\n");
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(assets, "h_house") else {
        return;
    };
    let before = player_squad_slots(scene.entities());
    assert_eq!(
        before.len(),
        1,
        "на `h_house` за игрока стоит ровно одно тело, и узкая маска обязана выдать ровно его"
    );

    run_frames_answering(&mut scene, 20);

    let recruit = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "bartolomiu")
        .map(|(number, _)| number)
        .expect("`bartolomiu` стоит на h_house при фазе 0");
    assert_eq!(
        scene.body(recruit).team,
        PLAYER_TEAM,
        "вербовка не довела тело до отряда -- тест мерил бы пустоту"
    );

    let after = player_squad_slots(scene.entities());
    assert!(
        after.contains(&recruit),
        "узкая маска 0x04 не выдала завербованного #{recruit}: слово записи осталось прежним, \
         {after:?}"
    );
    assert_eq!(
        after.len(),
        before.len() + 1,
        "маска 0x04 обязана выдать ровно на одного больше"
    );

    // Переписан РОВНО младший байт: вид, место и номер у записи прежние.
    let word = scene
        .entities()
        .entry(recruit)
        .expect("завербованный лежит в реестре")
        .word();
    assert_eq!(word.kind(), KIND_PEOPLE, "вид записи не трогается");
    assert_eq!(word.place(), PLACE_ON_MAP, "место записи не трогается");
    assert_eq!(word.team(), TEAM_PLAYER_SQUAD);

    kdgame::logic::squad::roster::reset();
}

// ---------------------------------------------------------------------------------------------
// ⭐ `R4a2b`: НОМЕР ПЕРЕИСПОЛЬЗУЕТСЯ, а память о прежнем жильце — нет.
//
// `[ДИЗ 0x51F5C2..0x51F5CD]` удаление из реестра обнуляет слот и тут же зовёт удаляющий
// деструктор: `mov dword [eax+edx*4], 0`, затем `mov eax,[ecx]; push 1; call [eax]`. Сущности
// после этого нет вовсе. `[ДИЗ 0x516EB7..0x516ECC]` а номер живёт дальше и достаётся следующему
// созданному телу. Всё, что порт держит С КЛЮЧОМ-НОМЕРОМ (у движка этого нет: там либо поля самой
// сущности, либо ничего), обязано сниматься вместе со слотом — иначе новое тело донашивает чужое.
//
// Три проверки ниже — по одной на каждое такое хранилище, и ни одна не зовёт `forget_body_number`:
// номер освобождает НАСТОЯЩИЙ глагол `disappear` из очереди актов, а занимает его настоящий
// `spawnz`.
// ---------------------------------------------------------------------------------------------

/// ⭐ **Новое тело, занявшее освободившийся номер, НЕ наследует лист дерева поведения.**
///
/// ⛔ **КРАСНЕЕТ на прежнем поведении.** До `R4a2b` `AiSide::nodes` прореживанию не подлежал вовсе:
/// прореживался только `spent`, а узел лишь «выключался». Семь мест вида
/// `nodes.entry(body).or_insert_with(...)` отдавали новому телу СТАРЫЙ узел — чужую точку патруля,
/// чужого запомненного врага, чужую ногу маршрута, — а через `spent` ещё и «уже отходил», то есть
/// новое тело не ходило бы вовсе.
///
/// Ни одного вызова реестра и ни одной правки узла руками. Ход врага начинается настоящей сдачей
/// хода (`debug_end_turn`, та же дорога, что у клавиши), сторона врага думает и заводит листья на
/// СВОИ тела, и только после этого кампания уносит семерых и ставит двенадцать, переиспользуя их
/// номера.
///
/// ⭐ 2026-09-21: сцена-палач переехала с шипнутой `first_scene_act` на СОБСТВЕННЫЙ триггер
/// кампании по образцу шипнутой автобусной расписки `_bus_turn.act` (счётчик по `on_start_turn`,
/// исчезновение по порогу). Причина — гейт хода KDR-71 ≙ `sub_510260`: кольцо ходов не тикает,
/// пока очередь актов непуста, а `first_scene_act` занимает её первым же кадром уровня и
/// НАЧИНАЕТСЯ ровно с пяти `disappear` — при ней «листья ДО исчезновения» невыразимы в принципе,
/// что и держало тест красным с 2026-09-04. Триггер срабатывает на ВТОРОМ ходе игрока: ход врага
/// между ними сыгран, листья заведены, и только потом номера переезжают. (⚡ Тот же ход достижим
/// каждый раз на `china_town`: `_bus_turn.act` по `on_start_turn` делает `disappear` двух
/// автобусов и `spawnz` двух новых.)
#[test]
fn a_reused_number_does_not_inherit_the_previous_tenants_ai_leaf() {
    let Some(mut scene) = level_with_campaign(
        "h_house",
        // Расписание `_bus_turn.act`: счётчик тикает по `on_start_turn` (в оригинале это ТОЛЬКО
        // ход игрока: наблюдатель `sub_556210` отбрасывает все стороны, кроме 4), исчезновение —
        // по порогу счётчика. Порог 2 = ВТОРОЙ ход игрока: первый начался на загрузке.
        "counter r4a2b_turns;\n\
         trigger r4a2b_count = context(h_house) & on_start_turn : inc(r4a2b_turns);\n\
         trigger r4a2b_doom = context(h_house) & r4a2b_turns = 2 : disappear(controller) & \
             disappear(controller_n) & disappear(controller_w) & disappear(controller_w_n) & \
             disappear(patrol_drone) & spawnz(armored_vechicle) & spawnz(specops) & \
             spawnz(specops_1) & spawnz(specops_2) & spawnz(specops_3).\n",
    ) else {
        return;
    };
    let names = [
        "controller",
        "controller_n",
        "controller_w",
        "controller_w_n",
        "patrol_drone",
    ];
    let doomed: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| names.contains(&placement.sys_name.as_str()))
        .map(|(number, _)| number)
        .collect();
    assert_eq!(
        doomed.len(),
        7,
        "recon-script-09 §6.2: сцена уносит семерых"
    );

    // Ход игрока сдан — думать начинает сторона врага, и она заводит лист на каждое своё тело.
    // Гейт KDR-71 даёт кольцу тикать только при пустой очереди актов: крутим кадры до листьев.
    scene.debug_end_turn();
    let mut leaves_seen = false;
    for _ in 0..1200 {
        run_frames(&mut scene, 1);
        let with_leaves = scene.debug_bodies_with_ai_nodes();
        if doomed.iter().all(|number| with_leaves.contains(number)) {
            leaves_seen = true;
            break;
        }
    }
    assert!(
        leaves_seen,
        "сторона врага за 1200 кадров не завела листья на все семь тел: проверка мерила бы пустоту"
    );

    // Кадры до того мгновения, когда кампания уже унесла семерых и поставила двенадцать: ход
    // врага должен ДОиграть, кольцо — вернуться ко второму ходу игрока (порог счётчика), акт
    // исчезновения — сыграть и опустошить очередь. Дальше не крутим НАРОЧНО: у нового жильца
    // слота лист может появиться законно — своим первым ходом, — и проверять надо ровно то, что
    // он не достался ему по наследству.
    let mut reused = Vec::new();
    for _ in 0..6000 {
        run_frames(&mut scene, 1);
        reused = doomed
            .iter()
            .copied()
            .filter(|number| {
                scene
                    .try_body(*number)
                    .is_some_and(|placement| !names.contains(&placement.sys_name.as_str()))
            })
            .collect();
        if reused.len() == doomed.len() {
            break;
        }
    }
    assert_eq!(
        reused.len(),
        doomed.len(),
        "не все семь номеров достались новым телам, проверять нечего: {reused:?}"
    );

    let after = scene.debug_bodies_with_ai_nodes();
    for number in &doomed {
        assert!(
            !after.contains(number),
            "новое тело #{number} ({}) получило лист дерева от прежнего жильца слота: {after:?}",
            scene.body(*number).sys_name
        );
    }
}

/// ⭐ **Боец отряда отпускает номер, за которым его тела больше нет.**
///
/// ⛔ **КРАСНЕЕТ на прежнем поведении**: `SquadMember::body` не снимался ничем, а
/// `Squad::adopt_poses` ищет тело по нему (`find(body == Some(number))`). Освободившийся номер
/// достаётся новому телу — и на следующую карту уехала бы поза ЧУЖОГО тела.
///
/// Кампания здесь своя, из одного объявления: в поставке нет акта, который снимал бы с карты тело
/// отряда, а дорога до глагола та же самая — очередь актов и `ScriptWorld::disappear`.
#[test]
fn a_squad_member_lets_go_of_a_number_that_is_handed_out_again() {
    let Some(mut scene) = level_with_campaign(
        "h_house",
        "strigger r4a2b_squad = context(h_house,0) : disappear(player) & spawnz(specops).\n",
    ) else {
        return;
    };
    let number = scene
        .squad()
        .members
        .first()
        .and_then(|member| member.body)
        .expect("на `h_house` отряд из одного бойца, и тело ему уже выдано");
    assert_eq!(
        scene.body(number).sys_name,
        "player",
        "боец отряда связан не со своим телом -- проверка мерила бы пустоту"
    );

    let mut retaken = false;
    for _ in 0..60 {
        run_frames(&mut scene, 1);
        if scene
            .try_body(number)
            .is_some_and(|placement| placement.sys_name != "player")
        {
            retaken = true;
            break;
        }
    }
    assert!(
        retaken,
        "номер #{number} так и не достался новому телу: проверять нечего"
    );

    let member = scene
        .squad()
        .members
        .first()
        .cloned()
        .expect("боец на месте");
    assert_eq!(
        member.person, "player",
        "исчезновение тела отряд не распускает -- уходит только связь с телом"
    );
    assert_eq!(
        member.body,
        None,
        "боец отряда держит номер #{number}, за которым теперь стоит {:?}: на следующую карту \
         уедет поза чужого тела",
        scene.body(number).sys_name
    );
}

/// ⭐ **Открытый экран торговли отпускает торговца, которого скрипт снял с карты.**
///
/// ⛔ **КРАСНЕЕТ на прежнем поведении**: `trade_with` не входил в `forget_body_number` и
/// исчезновением не сбрасывался (сбрасывался только `selected`). Номер прилавка достаётся новому
/// телу, и открытый экран начинает показывать ЕГО товар — товар лежит внутри записи реестра.
///
/// `china_town`, потому что торговцы стоят там: `toru`, `samlee`, `doshi` (номера 58, 59, 60).
/// Экран открывается настоящей дверью `open_trade_with` (`sub_550E90`), а снимает торговца
/// настоящий глагол `disappear` из очереди актов.
#[test]
fn an_open_trade_screen_lets_go_of_a_trader_the_script_took_off_the_map() {
    let Some(mut scene) = level_with_campaign(
        "china_town",
        "strigger r4a2b_trade = context(china_town,0) : r4a2b_trade_act.\n\
         r4a2b_trade_act = sscene(wait(1) & disappear(toru) & spawnz(city_bus_02)).\n",
    ) else {
        return;
    };
    let traders: Vec<(usize, String)> = scene
        .bodies()
        .filter(|(_, placement)| placement.section == Section::Traders)
        .map(|(number, placement)| (number, placement.sys_name.clone()))
        .collect();
    assert!(
        traders.iter().any(|(_, name)| name == "toru"),
        "на `china_town` больше нет торговца `toru`, тест снялся с якоря: {traders:?}"
    );

    scene.debug_open_screen(kdgame::logic::screens::GameScreenState::Trade);
    run_frames(&mut scene, 1);
    let partner = scene
        .debug_trade_partner()
        .expect("экран торговли обязан открыться на торговце");
    assert_eq!(
        scene.body(partner).sys_name,
        "toru",
        "экран открылся не на том торговце -- дальше мерили бы не то"
    );

    let mut retaken = false;
    for _ in 0..80 {
        run_frames(&mut scene, 1);
        if scene
            .try_body(partner)
            .is_some_and(|placement| placement.sys_name != "toru")
        {
            retaken = true;
            break;
        }
    }
    assert!(
        retaken,
        "номер #{partner} так и не достался новому телу: проверять нечего"
    );
    assert_eq!(
        scene.debug_trade_partner(),
        None,
        "экран торговли держит номер #{partner}, за которым теперь стоит {:?}: покупатель увидит \
         прилавок нового жильца слота",
        scene.body(partner).sys_name
    );
}

/// ⭐ **`R4a2b`: увольнение из отряда переписывает слово ЖИВОЙ записи `4 → 8`.**
///
/// `[ДИЗ 0x5C71A0..0x5C71CA]` `sub_5C71A0` целиком: `call 0x516670` (младший байт), `cmp eax, 4`
/// (иначе выйти), `call [eax+0x14]` (слот 5), `mov [ebp+0xc], 8`, `jmp 0x5287F0`. Второй писатель
/// того же перехода — `sub_589E10` («уволить героя»): `[ДИЗ 0x589F93: push 8; 0x589F96: call
/// 0x5287F0]`, и там же обход `(0x100, 4, 0x3B0000)` с оповещением `0x2D` оставшимся
/// (`docs/audit/2026-08-22-registry-03-callers-b.md`).
///
/// ⛔ **КРАСНЕЕТ на прежнем поведении**: до `R4a2b` порт правил только строку команды тела, а
/// младший байт слова оставлял `0x04`. Узкая маска `0x04` продолжала бы выдавать уволенного как
/// бойца отряда, а снос на заходе `sub_50B960(0x700, 0xFFFFFFFB, 0x3B0000)` возил бы его за
/// игроком с карты на карту. Поэтому проверка стоит на МАСКАХ, а не на составе отряда: состав был
/// бы зелёным и до правки.
///
/// Глагол настоящий — `remove_hero` из очереди актов, дорога до сущности та же
/// (`PoL::HeroAct` → `ScriptWorld::squad_remove` → `sub_5C71A0`).
#[test]
fn dismissing_a_hero_through_real_frames_rewrites_the_entrys_own_word() {
    let Some(mut scene) = level_with_campaign(
        "h_house",
        "strigger r4a2b_dismiss = context(h_house,0) : remove_hero(player).\n",
    ) else {
        return;
    };
    let number = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "player")
        .map(|(number, _)| number)
        .expect("`player` стоит на h_house при фазе 0");
    assert_eq!(
        scene
            .entities()
            .entry(number)
            .expect("тело игрока лежит в реестре")
            .word()
            .team(),
        TEAM_PLAYER_SQUAD,
        "до увольнения тело обязано нести младший байт отряда"
    );
    assert!(
        player_squad_slots(scene.entities()).contains(&number),
        "узкая маска 0x04 не выдала тело отряда -- тест мерил бы пустоту"
    );
    // ⭐ `R5b`: гражданские на карте теперь есть и без увольнения (сторону раздаёт колонка
    // `team`), поэтому маска `0x08` сверяется ПРИРАЩЕНИЕМ, а не равенством одному номеру.
    let civilians_before = civilian_slots(scene.entities());
    assert!(
        !civilians_before.contains(&number),
        "тело отряда уже числится гражданским до увольнения"
    );

    run_frames(&mut scene, 20);

    assert!(
        !scene.squad().members.iter().any(|m| m.person == "player"),
        "глагол не довёл увольнение до отряда -- дальше мерили бы не то"
    );
    let word = scene
        .entities()
        .entry(number)
        .expect("уволенное тело остаётся в реестре: увольнение -- не уничтожение")
        .word();
    assert_eq!(
        word.team(),
        TEAM_CIVILIAN,
        "младший байт после увольнения остался {:#04x}: слово живой записи не переписано",
        word.team()
    );
    assert!(
        !player_squad_slots(scene.entities()).contains(&number),
        "узкая маска 0x04 всё ещё выдаёт уволенного #{number}"
    );
    let civilians_after = civilian_slots(scene.entities());
    let joined: Vec<usize> = civilians_after
        .iter()
        .copied()
        .filter(|slot| !civilians_before.contains(slot))
        .collect();
    assert_eq!(
        joined,
        vec![number],
        "маска 0x08 обязана прибавиться РОВНО на уволенного: было {civilians_before:?}, стало \
         {civilians_after:?}"
    );
    // Переписан РОВНО младший байт: вид и место у записи прежние.
    assert_eq!(word.kind(), KIND_PEOPLE, "вид записи не трогается");
    assert_eq!(word.place(), PLACE_ON_MAP, "место записи не трогается");
}

// ---------------------------------------------------------------------------------------------
// ⭐ `R4c`: СМЕРТЬ СПРАШИВАЕТ СТРАТЕГИЮ ГИБЕЛИ и снимает запись.
//
// `[ДИЗ 0x518C04..0x518C16]` `sub_518BC0` зовёт слот 3 объекта по `начинка+0x2C` и берёт ответ в
// `bl`; `[ДИЗ 0x518C28..0x518C63]` при ненулевом ответе — `mov ecx, 0x70F648; call 0x51F590`, то
// есть обнуление слота реестра и удаляющий деструктор. У человека `sub_582180` отвечает `1`
// (`[ДИЗ 0x5823BB: mov al,1]`), у одичавшей машины `sub_582050` — `0` (`[ДИЗ 0x582164: xor al,al]`).
//
// Ни один тест ниже не зовёт `erase`: номер освобождает НАСТОЯЩАЯ смерть, а занимает его
// настоящий `spawnz` из очереди актов.
// ---------------------------------------------------------------------------------------------

/// ⭐ **Человек погиб — запись ушла, номер достался следующему созданному телу, труп на месте.**
///
/// ⛔ **КРАСНЕЕТ на прежнем поведении** («смерть запись оставляет»): мёртвое тело так и лежало бы в
/// своём слоте, номер никому бы не достался, и первая же проверка про нового жильца провалилась бы.
/// ⛔ **КРАСНЕЕТ и на «всегда удалять» соседнего теста** — там ветка обратная.
///
/// Номер погибшего — это ПЕРВАЯ дырка снизу (`[ДИЗ 0x516EB7..0x516ECC]`: поиск свободного слота
/// идёт с единицы), поэтому в жертвы берётся тело с наименьшим номером, кроме бойца отряда: все
/// слоты под ним заняты, значит следующий `add` обязан отдать именно его.
#[test]
fn a_dead_humans_number_is_handed_to_the_next_body_and_the_corpse_stays() {
    let Some(mut scene) = level_with_campaign(
        "h_house",
        "strigger r4c_reuse = context(h_house,0) : spawnz(specops).\n",
    ) else {
        return;
    };
    let Some((victim, victim_name)) = scene
        .bodies()
        .filter(|(_, placement)| {
            placement.section == Section::People && placement.team != PLAYER_TEAM
        })
        .map(|(number, placement)| (number, placement.sys_name.clone()))
        .min_by_key(|&(number, _)| number)
    else {
        return;
    };
    let fell_at = scene.body(victim).position;
    let alive_before = scene.bodies().count();
    assert!(
        scene.debug_corpse_numbers().is_empty(),
        "до первой смерти трупов нет"
    );

    scene.debug_kill_body(victim, None);

    assert!(
        scene.try_body(victim).is_none(),
        "стратегия человека отвечает 1 -- слот #{victim} обязан обнулиться"
    );
    assert_eq!(
        scene.bodies().count(),
        alive_before - 1,
        "из общего списка ушла ровно одна запись"
    );
    assert_eq!(
        scene.debug_corpse_numbers(),
        vec![victim],
        "труп остался лежать под своим прежним номером"
    );

    // Номер выдаётся заново — настоящим `spawnz` из очереди актов.
    let mut retaken = None;
    for _ in 0..60 {
        run_frames(&mut scene, 1);
        if let Some(placement) = scene.try_body(victim) {
            retaken = Some(placement.sys_name.clone());
            break;
        }
    }
    let Some(tenant) = retaken else {
        panic!("номер #{victim} так и не достался новому телу: проверять нечего");
    };
    assert_ne!(
        tenant, victim_name,
        "по номеру #{victim} стоит НОВОЕ тело, а не воскресшее старое"
    );
    // ...и труп при этом на месте, со своим собственным местом, а не с местом нового жильца.
    let laid = scene.debug_corpse_display(victim);
    assert_eq!(laid.len(), 1, "труп никем не затёрт и не удвоен");
    assert_eq!(laid[0].1, fell_at, "в доме лежит место ТРУПА");
}

/// ⭐ **Стратегия, которая отказывается, запись НЕ отдаёт — и это одна проверка на обе мутации.**
///
/// ⛔ **КРАСНЕЕТ на «всегда удалять»**: машина с [`DeathStrategy::FeralCar`] исчезла бы из общего
/// списка.
/// ⛔ **КРАСНЕЕТ на «никогда не удалять»**: человек рядом, на той же карте и той же смертью,
/// обязан из списка уйти.
///
/// Обе половины стоят в одном тесте нарочно: правило «всегда» и правило «никогда» ловятся им
/// поодиночке, а вместе они и есть то, что задача переносит — ЛОГИЧЕСКИЙ ответ обработчика.
#[test]
fn only_the_strategy_that_refuses_keeps_its_entry() {
    let Some(mut scene) = h_house() else {
        return;
    };
    let Some(machine) = scene
        .bodies()
        .find(|(_, placement)| placement.section == Section::Vehicles)
        .map(|(number, _)| number)
    else {
        panic!("на `h_house` больше нет техники -- тест снялся с якоря");
    };
    let Some(person) = scene
        .bodies()
        .find(|(number, placement)| *number != machine && placement.section == Section::People)
        .map(|(number, _)| number)
    else {
        return;
    };
    let machine_word = scene
        .entities()
        .entry(machine)
        .expect("техника лежит в реестре")
        .word();
    assert_eq!(machine_word.kind(), KIND_VEHICLE, "это запись техники");

    // «Одичавшая» машина: у оригинала стратегию подменяют на ЖИВОЙ сущности (`sub_51FB70`), и
    // писателя у порта нет -- см. доку `GameScene::debug_set_death_strategy`.
    scene.debug_set_death_strategy(machine, DeathStrategy::FeralCar);
    assert!(
        !DeathStrategy::FeralCar.erases_the_registry_entry(),
        "sub_582050 отвечает 0 -- иначе тест мерил бы не ту ветку"
    );

    scene.debug_kill_body(machine, None);
    scene.debug_kill_body(person, None);

    assert!(
        scene.try_body(machine).is_some(),
        "стратегия ответила 0, а запись #{machine} всё равно снята"
    );
    assert_eq!(
        scene
            .entities()
            .entry(machine)
            .expect("запись на месте")
            .word(),
        machine_word,
        "запись отказавшей стратегии остаётся ТОЙ ЖЕ: слово вида не трогается"
    );
    assert!(
        scene.try_body(person).is_none(),
        "стратегия человека ответила 1, а запись #{person} осталась"
    );
    // Склад опустошается ДО развилки, поэтому вещи падают у обоих (`[ДИЗ 0x5822C6..0x58238B]`
    // против `0x582399`) -- отказ касается ровно записи реестра, и ничего больше.
    assert!(
        !scene.debug_world_drops().is_empty(),
        "оба обхода склада стоят до ответа стратегии"
    );
}

/// ⭐ **Новый жилец номера, освобождённого СМЕРТЬЮ, не наследует бойца отряда.**
///
/// Тот же дефект и та же дверь ([`GameScene::forget_body_number`]), что уже проверены для
/// исчезновения, — но приходит к ней теперь и смерть. ⛔ **КРАСНЕЕТ, если смерть зовёт `erase`
/// мимо этой двери**: `SquadMember::body` остался бы указывать в слот, за которым стоит чужое
/// тело, и `Squad::adopt_poses` увёз бы на следующую карту чужую позу.
///
/// Кампания своя, из одного объявления: в поставке нет акта, который убивал бы тело отряда.
#[test]
fn a_number_freed_by_a_death_does_not_hand_the_squad_member_to_its_new_tenant() {
    let Some(mut scene) = level_with_campaign(
        "h_house",
        "strigger r4c_squad = context(h_house,0) : spawnz(specops).\n",
    ) else {
        return;
    };
    let number = scene
        .squad()
        .members
        .first()
        .and_then(|member| member.body)
        .expect("на `h_house` отряд из одного бойца, и тело ему уже выдано");
    assert_eq!(
        scene.body(number).sys_name,
        "player",
        "боец отряда связан не со своим телом -- проверка мерила бы пустоту"
    );

    scene.debug_kill_body(number, None);
    assert!(
        scene.try_body(number).is_none(),
        "смерть обязана снять запись, иначе номер не освободится"
    );

    let mut retaken = false;
    for _ in 0..60 {
        run_frames(&mut scene, 1);
        if scene.try_body(number).is_some() {
            retaken = true;
            break;
        }
    }
    assert!(
        retaken,
        "номер #{number} так и не достался новому телу: проверять нечего"
    );

    let member = scene
        .squad()
        .members
        .first()
        .cloned()
        .expect("боец на месте");
    assert_eq!(
        member.person, "player",
        "смерть тела отряд не распускает -- уходит только связь с телом"
    );
    assert_eq!(
        member.body,
        None,
        "боец отряда держит номер #{number}, за которым теперь стоит {:?}",
        scene.body(number).sys_name
    );
}

// ---------------------------------------------------------------------------------------------
// ⭐ `R4e`: четыре хранилища, до которых единая дверь `GameScene::forget_body_number` не
// дотягивалась. Класс дефекта тот же, что у `R4a2b`/`R4c`, и проверки построены так же: номер
// освобождает НАСТОЯЩИЙ глагол `disappear` из очереди актов, а занимает его настоящий `spawnz`.
//
// Особый случай — стрелок. `[ДИЗ 0x5BA702..0x5BA712]` очередь пуль оригинала (`sub_5BA6B0`)
// каждый тик спрашивает `sub_523A40` про исполнителя и обнуляет его при отказе, а
// `[ДИЗ 0x523A90: cmp esi, [edx]]` эта проверка ищет в реестре ИМЕННО ЭТОТ УКАЗАТЕЛЬ. То есть у
// оригинала стрелок на переиспользованном номере не находится, и наследовать нечего. Номером
// держится только цель записи вида 3 (`[ДИЗ 0x5BA71B]`) — вот ТО перенесённый дефект, и его
// проверки ниже нарочно не трогают.
// ---------------------------------------------------------------------------------------------

/// Тело, которое согласится выстрелить в кого-нибудь на этой карте, среди носителей `sys_id`.
///
/// Перебор идёт настоящей фабрикой выстрела (`GameScene::debug_fire_between`) и после каждой
/// пробы откатывает и здоровье цели, и сам выстрел: иначе первая же проба съела бы патроны.
fn a_shooter_named(scene: &mut GameScene, sys_id: &str) -> Option<(usize, usize)> {
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let shooters: Vec<usize> = numbers
        .iter()
        .copied()
        .filter(|&number| scene.body(number).sys_name == sys_id)
        .collect();
    for shooter in shooters {
        for target in numbers.iter().copied() {
            if shooter == target || scene.body(target).health.is_none() {
                continue;
            }
            let full = scene.body(target).health;
            scene.body_mut(shooter).current_mp = Some(500);
            let fired = scene.debug_fire_between(shooter, target);
            scene.debug_finish_shot();
            scene.body_mut(target).health = full;
            if fired {
                return Some((shooter, target));
            }
        }
    }
    None
}

/// ⭐ **Новый жилец номера НЕ получает остаток очереди выстрела прежнего.**
///
/// ⛔ **КРАСНЕЕТ на прежнем поведении**: `active_shot` держал стрелка НОМЕРОМ и в
/// `forget_body_number` не входил, так что после `disappear` очередь пуль продолжала идти, а как
/// только слот занимал новый жилец — шла уже от его имени, его же клипами и его же патронами.
/// У оригинала так быть не может: `[ДИЗ 0x5BA703: call 0x523a40]` исполнитель проверяется ПО
/// УКАЗАТЕЛЮ (`[ДИЗ 0x523A90: cmp esi, [edx]]`), и переиспользованный слот содержит другой
/// указатель.
///
/// Глаголы настоящие: выстрел заводит `fire_between` (та же дверь, в которую заходят клавиша и
/// ИИ), номер освобождает `disappear` из очереди актов, занимает — `spawnz`.
///
/// ⚠️ **Мгновение мерится ДВАЖДЫ, и порядок здесь — половина проверки.** Первая половина ловит
/// кадр, на котором номер ОСВОБОДИЛСЯ, и сторожит, что до него выстрел ещё шёл: очередь пуль
/// конечна, и проверка, дождавшаяся нового жильца, была бы зелёной просто потому, что стрелять
/// давно перестали (так и вышло на первой редакции — мутация «не гасить стрелка» её не покраснила).
/// Вторая половина смотрит уже на нового жильца. `sscene` идёт без `wait`: очередь актов должна
/// успеть снять тело, пока выстрел жив.
#[test]
fn a_number_freed_mid_burst_does_not_hand_the_shot_to_its_new_tenant() {
    let Some(mut scene) = level_with_campaign(
        "h_house",
        "strigger r4e_shot = context(h_house,0) : r4e_shot_act.\n\
         r4e_shot_act = sscene(disappear(player) & spawnz(specops)).\n",
    ) else {
        return;
    };
    let Some((shooter, target)) = a_shooter_named(&mut scene, "player") else {
        eprintln!("skip: `player` на h_house не выстрелил ни в кого");
        return;
    };
    let full = scene.body(target).health;
    scene.body_mut(shooter).current_mp = Some(500);
    assert!(
        scene.debug_fire_between(shooter, target),
        "та же пара обязана выстрелить второй раз"
    );
    assert_eq!(
        scene.debug_shot_shooter(),
        Some(shooter),
        "выстрел не начался -- проверка мерила бы пустоту"
    );

    // Половина 1: кадр, на котором `disappear` освободил номер.
    let mut freed = false;
    let mut was_shooting_before_release = false;
    for _ in 0..400 {
        let shooting = scene.debug_shot_shooter() == Some(shooter);
        run_frames(&mut scene, 1);
        // Цель держится живой: её смерть освободила бы ЕЁ номер и увела бы проверку в сторону.
        if scene.try_body(target).is_some() {
            scene.body_mut(target).health = full;
        }
        if scene.try_body(shooter).is_none() {
            freed = true;
            was_shooting_before_release = shooting;
            break;
        }
    }
    assert!(freed, "`disappear` так и не освободил номер #{shooter}");
    assert!(
        was_shooting_before_release,
        "выстрел кончился РАНЬШЕ, чем номер освободился: проверять нечего"
    );
    assert_eq!(
        scene.debug_shot_shooter(),
        None,
        "очередь выстрела пережила снятие записи стрелка"
    );

    // Половина 2: номер занял новый жилец.
    let mut retaken = false;
    for _ in 0..200 {
        run_frames(&mut scene, 1);
        if scene.try_body(target).is_some() {
            scene.body_mut(target).health = full;
        }
        if scene.try_body(shooter).is_some() {
            retaken = true;
            break;
        }
    }
    assert!(
        retaken,
        "номер #{shooter} так и не достался новому телу: проверять нечего"
    );
    assert_ne!(
        scene.debug_shot_shooter(),
        Some(shooter),
        "очередь выстрела осталась на номере #{shooter}, за которым теперь стоит {:?}: стрелять \
         начнёт новый жилец слота",
        scene.body(shooter).sys_name
    );
}

/// ⭐ **Новый жилец номера НЕ докручивает поворот прежнего и не платит за него.**
///
/// ⛔ **КРАСНЕЕТ на прежнем поведении**: `active_rotation` не гасился ни смертью, ни
/// исчезновением, хотя соседний `active_movement` смерть гасила. `advance_active_rotation` крутит
/// и билит по номеру, то есть новому жильцу слота доставался чужой доворот и чужой счёт очков
/// хода.
///
/// ⚠️ Мгновение мерится дважды, по той же причине и тем же порядком, что у проверки выстрела:
/// поворот конечен, и проверка, дождавшаяся нового жильца, была бы зелёной просто оттого, что
/// крутить давно перестали.
#[test]
fn a_number_freed_mid_turn_does_not_hand_the_rotation_to_its_new_tenant() {
    let Some(mut scene) = level_with_campaign(
        "h_house",
        "strigger r4e_turn = context(h_house,0) : r4e_turn_act.\n\
         r4e_turn_act = sscene(disappear(player) & spawnz(specops)).\n",
    ) else {
        return;
    };
    let number = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "player")
        .map(|(number, _)| number)
        .expect("на `h_house` стоит тело `player`");
    scene.body_mut(number).current_mp = Some(500);
    let facing = scene.body(number).facing_degrees.to_radians() + std::f32::consts::PI;
    assert!(
        scene.debug_turn_body(number, facing),
        "поворот не завёлся -- проверка мерила бы пустоту"
    );
    assert_eq!(scene.debug_turning_body(), Some(number));

    // Половина 1: кадр, на котором `disappear` освободил номер.
    let mut freed = false;
    let mut was_turning_before_release = false;
    for _ in 0..400 {
        let turning = scene.debug_turning_body() == Some(number);
        run_frames(&mut scene, 1);
        if scene.try_body(number).is_none() {
            freed = true;
            was_turning_before_release = turning;
            break;
        }
    }
    assert!(freed, "`disappear` так и не освободил номер #{number}");
    assert!(
        was_turning_before_release,
        "поворот кончился РАНЬШЕ, чем номер освободился: проверять нечего"
    );
    assert_eq!(
        scene.debug_turning_body(),
        None,
        "поворот пережил снятие записи тела"
    );

    // Половина 2: номер занял новый жилец.
    let mut retaken = false;
    for _ in 0..200 {
        run_frames(&mut scene, 1);
        if scene.try_body(number).is_some() {
            retaken = true;
            break;
        }
    }
    assert!(
        retaken,
        "номер #{number} так и не достался новому телу: проверять нечего"
    );
    assert_ne!(
        scene.debug_turning_body(),
        Some(number),
        "поворот остался на номере #{number}, за которым теперь стоит {:?}: крутить и платить \
         будет новый жилец слота",
        scene.body(number).sys_name
    );
}

/// ⭐ **Новый жилец номера НЕ наследует подход «использовать» — ни как идущий, ни как цель.**
///
/// ⛔ **КРАСНЕЕТ на прежнем поведении**: `pending_use` держит ДВА номера и в
/// `forget_body_number` не входил вовсе (соседнее по смыслу `trade_with` входило — асимметрия без
/// обоснования). Убитый в пути торговец освобождает номер, новый жилец его занимает, и подход по
/// прибытии открывает прилавок ЧУЖОГО тела.
///
/// Карта — `h_house`: отряд игрока есть на ней при фазе `0`, а на `china_town` при той же фазе
/// героев ноль (`entering level china_town phase 0 with 0 hero(es)`), и выделять было бы некого.
/// Подход заводит настоящая дверь `start_use_approach` (левый клик по телу), номер освобождает
/// настоящий `disappear`, занимает — настоящий `spawnz`.
///
/// ⚠️ **Разведочный проход обязателен, и вот почему.** Кампания читается на ВХОДЕ в уровень,
/// значит имя снимаемого тела надо знать до загрузки; а к кому боец вообще может подойти, решает
/// проходимость карты (`use_approach_goal` + волна `PassField`), то есть узнать это можно только
/// на загруженной карте. Отсюда два прохода: первый ищет пару, второй меряет.
#[test]
fn a_number_freed_mid_approach_does_not_hand_the_use_to_its_new_tenant() {
    // --- проход 1: к кому боец `h_house` вообще может подойти -----------------------------------
    let Some(mut probe) = h_house() else {
        return;
    };
    let Some(probe_hero) = probe.squad().members.first().and_then(|member| member.body) else {
        eprintln!("skip: на h_house отряду не выдано тело");
        return;
    };
    probe.body_mut(probe_hero).current_mp = Some(500);
    assert!(
        probe.debug_select(probe_hero),
        "боец обязан выделиться -- иначе клик по телу не пойдёт"
    );
    let candidates: Vec<(usize, String)> = probe
        .bodies()
        .map(|(number, placement)| (number, placement.sys_name.clone()))
        .collect();
    let mut victim = None;
    for (number, sys_name) in candidates {
        if number == probe_hero || sys_name.is_empty() {
            continue;
        }
        probe.debug_use_body(number);
        if probe
            .debug_pending_use()
            .is_some_and(|(_, target)| target == number)
        {
            victim = Some(sys_name);
            break;
        }
    }
    let Some(victim) = victim else {
        eprintln!("skip: на h_house боец не может подойти ни к кому");
        return;
    };

    // --- проход 2: та же карта, но кампания снимает именно это имя -------------------------------
    // Спавнов пять — те же, что у шипнутой вступительной сцены: `disappear` может унести НЕСКОЛЬКО
    // тел одного имени, и заполнять надо все дырки, иначе нужный номер останется свободным.
    let source = format!(
        "strigger r4e_use = context(h_house,0) : r4e_use_act.\n\
         r4e_use_act = sscene(wait(1) & disappear({victim}) & spawnz(specops) & spawnz(specops_1) \
         & spawnz(specops_2) & spawnz(specops_3) & spawnz(armored_vechicle)).\n"
    );
    let Some(mut scene) = level_with_campaign("h_house", &source) else {
        return;
    };
    let hero = scene
        .squad()
        .members
        .first()
        .and_then(|member| member.body)
        .expect("отряд игрока на h_house");
    scene.body_mut(hero).current_mp = Some(500);
    assert!(scene.debug_select(hero));
    let target = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == victim)
        .map(|(number, _)| number)
        .expect("тело, найденное разведочным проходом, стоит и здесь");
    scene.debug_use_body(target);
    assert_eq!(
        scene.debug_pending_use(),
        Some((hero, target)),
        "подход завёлся не на тех телах -- дальше мерили бы не то"
    );

    let mut retaken = false;
    for _ in 0..300 {
        run_frames(&mut scene, 1);
        if scene
            .try_body(target)
            .is_some_and(|placement| placement.sys_name != victim)
        {
            retaken = true;
            break;
        }
    }
    assert!(
        retaken,
        "номер #{target} так и не достался новому телу: проверять нечего"
    );
    assert_eq!(
        scene.debug_pending_use().map(|(_, target)| target),
        None,
        "подход остался нацелен на номер #{target}, за которым теперь стоит {:?}: по прибытии \
         откроется прилавок нового жильца слота",
        scene.body(target).sys_name
    );
}

/// ⭐ **Новому жильцу номера НЕ возвращают походку и стойку прежнего.**
///
/// ⛔ **КРАСНЕЕТ на прежнем поведении**: `script_restore_gait` писала три параметра по НОМЕРУ и
/// безусловно. Скриптовая прогулка сохраняет походку и стойку тела в самом акте, а возвращает их
/// на первом же кадре после того, как прогулка кончилась, — и если к этому мгновению номер уже
/// занял новый жилец, стойку прежнего надевали на него.
///
/// У оригинала этого быть не может: `[ДИЗ 0x633A11..0x633A19]` `PoL::MovePersonAct::start`
/// подписывает свою вторую базу (`EntityObserver`) на САМОГО ходока с кодом 6, а
/// `[ДИЗ 0x518BD0..0x518BD8]` выбывание сущности этот код и рассылает; слот 1 наблюдателя
/// `[ДИЗ 0x6336A0..0x6336DE]` обнуляет `act+68`, и `[ПСК 0x633AB0]` `update` восстанавливает
/// параметры только при `*(this+68) != 0`.
///
/// Стойку прежнего жильца ставит НАСТОЯЩАЯ дверь приседа (`GameScene::set_stance`, `sub_545FC0`),
/// прогулку — настоящий глагол `walk`, снятие и повторную выдачу номера — `disappear`/`spawnz`.
#[test]
fn a_number_freed_mid_script_walk_does_not_hand_the_gait_to_its_new_tenant() {
    use kdgame::logic::movepoints::Stance;

    let Some(mut scene) = level_with_campaign(
        "h_house",
        "strigger r4e_walk = context(h_house,0) : r4e_walk_act.\n\
         r4e_walk_act = sscene((walk(player,28,36) | (wait(1) & disappear(player) & \
         spawnz(specops)))).\n",
    ) else {
        return;
    };
    let number = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "player")
        .map(|(number, _)| number)
        .expect("на `h_house` стоит тело `player`");
    scene.body_mut(number).current_mp = Some(500);
    if scene.set_stance(number, Stance::Crouch).is_none() {
        eprintln!("skip: на h_house нет `unit_inv.txt`, приседать нечем");
        return;
    }
    assert!(
        scene.body(number).stance.is_crouching(),
        "тело не присело -- сохранять акту будет нечего, и проверка станет пустой"
    );

    // Прогулка обязана НАЧАТЬСЯ: она и есть то, что кладёт присед в акт.
    let mut walking = false;
    for _ in 0..120 {
        run_frames(&mut scene, 1);
        if !scene.body(number).stance.is_crouching() {
            walking = true;
            break;
        }
    }
    assert!(
        walking,
        "скриптовая прогулка так и не переписала стойку -- сохранять было нечего"
    );

    let mut retaken = false;
    for _ in 0..400 {
        run_frames(&mut scene, 1);
        if scene
            .try_body(number)
            .is_some_and(|placement| placement.sys_name != "player")
        {
            retaken = true;
            break;
        }
    }
    assert!(
        retaken,
        "номер #{number} так и не достался новому телу: проверять нечего"
    );
    // Ещё кадры: возврат параметров идёт на первом же `update` акта после конца прогулки, а
    // прогулка кончается ПРИБЫТИЕМ. Их много нарочно: до `R4e` мувер продолжал вести исчезнувшее
    // тело до самой цели, и возврат приходил уже НА НОВОГО ЖИЛЬЦА — то есть именно это ожидание и
    // есть проверка.
    run_frames(&mut scene, 600);
    assert!(
        !scene.body(number).stance.is_crouching(),
        "новому жильцу номера #{number} ({:?}) вернули присед прежнего",
        scene.body(number).sys_name
    );
}

// ---------------------------------------------------------------------------------------------
// ⭐ `R5`: ШЕСТЬ УЗЛОВ ОБХОДА — отбор «свой» перестал быть сравнением строки.
//
// `[ДИЗ]` четыре узла задачи несут одну и ту же тройку масок, буква в букву:
//
// ```text
// 0x528bf9  push 0x3b0000 / push 4 / push 0x100   ; sub_5287F0  -- рассылка отряду
// 0x589fa9  push 0x3b0000 / push 4 / push 0x100   ; sub_589E10  -- увольнение
// 0x5c6504  push 0x3b0000 / push 4 / push 0x100   ; sub_5C64B0  -- пускать ли в отряд
// 0x5c6792  push 0x3b0000 / push esi / push 0x100 ; sub_5C6780  -- приём (esi = 4, выше cmp esi,4)
// ```
//
// а пятый и шестой (`sub_5573C0` и `sub_557510`) берут `(0x700, сторона, 0x3B0000)`.
// ---------------------------------------------------------------------------------------------

/// ⭐ **`R5.1`/`R5.2`/`R5.4`: отряд — это МАСКА ЗАПИСИ, а не строка `team` тела.**
///
/// Проверка ставит два тела в положение, где два хозяина расходятся, и смотрит, кого слушает
/// обход. Оба положения выразимы у порта потому, что состояние стороны у него лежит ДВАЖДЫ
/// (`HANDOFF.md`, инвариант 1), и ровно поэтому вопрос «кого слушать» имеет цену:
///
/// 1. **машина со строкой `player`** — старый отбор `bodies().filter(team == "player")` выдал бы
///    её, маска `0x100` не выдаёт. Это названная правка поведения: у оригинала первая маска
///    отбирает `HumanEntity`, и ни рассылка реплик, ни подсчёт мест в отряде техники не видят;
/// 2. **человек с ПУСТОЙ строкой, но с младшим байтом `0x04`** — старый отбор его терял, маска
///    выдаёт. У оригинала строки нет вовсе: сторона живёт только в слове записи.
///
/// ⛔ **КРАСНЕЕТ на прежней реализации в ОБЕ стороны**: наивный отбор по строке добавил бы машину
/// и потерял бы бойца.
#[test]
fn the_squad_walk_is_a_registry_mask_and_not_the_team_string() {
    let Some(mut scene) = h_house() else {
        return;
    };
    let before: Vec<usize> = scene.player_squad_people().map(|(n, _)| n).collect();
    assert_eq!(
        before.len(),
        1,
        "на `h_house` за игрока стоит ровно одно тело -- иначе тест мерит не то: {before:?}"
    );
    let member = before[0];

    // (1) Машине приписывается СТРОКА отряда, слово записи не трогается.
    let vehicle = scene
        .bodies()
        .find(|(_, placement)| placement.is_vehicle)
        .map(|(number, _)| number)
        .expect("на `h_house` стоят патрульные дроны");
    scene.body_mut(vehicle).team = PLAYER_TEAM.to_owned();
    assert_eq!(
        scene
            .entities()
            .entry(vehicle)
            .expect("машина лежит в реестре")
            .word()
            .kind(),
        KIND_VEHICLE,
        "вид записи обязан остаться машинным -- строка его не трогает"
    );
    let walked: Vec<usize> = scene.player_squad_people().map(|(n, _)| n).collect();
    assert!(
        !walked.contains(&vehicle),
        "маска 0x100 выдала машину #{vehicle} со строкой `player`: отбор идёт по строке, {walked:?}"
    );

    // (2) У бойца отряда строка стирается, младший байт слова остаётся `0x04`.
    scene.body_mut(member).team = String::new();
    let walked: Vec<usize> = scene.player_squad_people().map(|(n, _)| n).collect();
    assert_eq!(
        walked,
        vec![member],
        "маска 0x04 потеряла бойца #{member} с пустой строкой: отбор идёт по строке"
    );
}

/// ⭐ **`R5`: обход выдаёт номера ПО ВОЗРАСТАНИЮ СЛОТА, а не в порядке вступления и не по имени.**
///
/// `[ДИЗ 0x513AF0]` шаг итератора — это `+1` слот с пропуском пустых; порядок появления записей
/// в нём не участвует вовсе.
///
/// ⛔ **КРАСНЕЕТ на «собрать и отсортировать по чему-то другому»**: на `h_house` после вербовки
/// отряд это `player` (меньший номер) и `bartolomiu` (больший), то есть порядок по имени —
/// обратный порядку по номеру, и сортировка по имени даёт другую последовательность. Красным
/// станет и обход задом наперёд.
#[test]
fn the_squad_walk_yields_slot_numbers_in_ascending_order() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    install_campaign("strigger r5_order = context(h_house,0) : add_hero(bartolomiu).\n");
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(assets, "h_house") else {
        return;
    };
    run_frames_answering(&mut scene, 20);

    let walked: Vec<usize> = scene.player_squad_people().map(|(n, _)| n).collect();
    assert_eq!(
        walked.len(),
        2,
        "вербовка не довела `bartolomiu` до отряда -- порядок мерить не на чем: {walked:?}"
    );
    // Порядок по имени -- ОБРАТНЫЙ порядку по номеру, значит сортировка по имени была бы видна.
    let names: Vec<String> = walked
        .iter()
        .map(|&n| scene.body(n).sys_name.clone())
        .collect();
    assert_eq!(names, vec!["player".to_owned(), "bartolomiu".to_owned()]);
    assert!(
        walked.windows(2).all(|pair| pair[0] < pair[1]),
        "обход выдал номера не по возрастанию: {walked:?}"
    );
    // ...и это ровно те слоты, что дал бы прямой проход по массиву от нуля вверх.
    let by_scan: Vec<usize> = (0..SLOTS)
        .filter(|&slot| {
            scene.entities().entry(slot).is_some_and(|entry| {
                entry.word().kind() == KIND_PEOPLE && entry.word().team() == TEAM_PLAYER_SQUAD
            })
        })
        .collect();
    assert_eq!(walked, by_scan);

    kdgame::logic::squad::roster::reset();
}

/// ⭐ **`R5.4` ≙ `sub_5C6780`: «отряд был пуст» спрашивается ДО смены стороны.**
///
/// `[ДИЗ 0x5C67BD/0x5C67C8]` сравнение начала обхода с концом стоит ВЫШЕ `call 0x5287f0`
/// (`0x5C67D8`) — и иначе быть не может: смена стороны переписывает младший байт живой записи, и
/// после неё обход маской `4` выдаёт уже самого новичка.
///
/// ⛔ **КРАСНЕЕТ на «спросить после»**: отряд после перевода не пуст НИКОГДА, поэтому новичок не
/// стал бы выделенным ни разу.
///
/// Карта — `bar`: в её таблице расстановки нет ни одной строки со стороной `player`, то есть
/// отряд там действительно пуст (это же свойство карты использует `tests/level_hidden_movement.rs`).
#[test]
fn joining_an_empty_squad_selects_the_newcomer_and_joining_a_full_one_does_not() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    install_campaign("strigger r5_admit = context(bar,0) : add_hero(mike).\n");
    let assets = Rc::new(Assets::new(base.clone()));
    let Ok(mut scene) = GameScene::load(assets, "bar") else {
        return;
    };
    assert!(
        scene.player_squad_people().next().is_none(),
        "на `bar` отряд обязан быть пуст -- иначе ветка `sub_5C6780` не проверяется"
    );
    assert_eq!(scene.selected(), None, "выделять на пустом отряде нечего");

    run_frames_answering(&mut scene, 40);

    let recruit = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "mike")
        .map(|(number, _)| number)
        .expect("`mike` стоит на `bar` при фазе 0");
    assert_eq!(
        scene.body(recruit).team,
        PLAYER_TEAM,
        "вербовка не довела тело до отряда -- тест мерил бы пустоту"
    );
    assert_eq!(
        scene.selected(),
        Some(recruit),
        "отряд был пуст, значит новичок обязан стать выделенным (`sub_56B0E0(.., a1, 1)`)"
    );

    // Вторая половина: на карте, где отряд НЕ пуст, выделение не переезжает на новичка.
    runtime::reset();
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    install_campaign("strigger r5_admit2 = context(h_house,0) : add_hero(bartolomiu).\n");
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(assets, "h_house") else {
        return;
    };
    let squad_before: Vec<usize> = scene.player_squad_people().map(|(n, _)| n).collect();
    assert_eq!(squad_before.len(), 1, "на `h_house` отряд не пуст");
    let selected_before = scene.selected();

    run_frames_answering(&mut scene, 20);

    let recruit = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "bartolomiu")
        .map(|(number, _)| number)
        .expect("`bartolomiu` стоит на h_house при фазе 0");
    assert_eq!(scene.body(recruit).team, PLAYER_TEAM);
    assert_ne!(
        scene.selected(),
        Some(recruit),
        "отряд не был пуст -- выделение обязано остаться прежним"
    );
    assert_eq!(scene.selected(), selected_before);

    kdgame::logic::squad::roster::reset();
}

// ---------------------------------------------------------------------------------------------
// ⭐ `R5b`: СТОРОНА ПРИХОДИТ ИЗ ДАННЫХ — младший байт слова раздаёт расстановка.
//
// `[ДИЗ]` единственный писатель — `sub_51FDF0`, прямых вызовов ноль; его зовёт слот 5 таблицы
// `EntityBuilder` из трёх мест: `0x54C8AD` люди, `0x54ECF3` техника, `0x54DAE6` торговцы. Первые
// два берут значение у парсера колонки `team` (`sub_549160`: `player|p=4`, `enemy|e=2`,
// `civilian|c=8`, `none|n=1`), третье подаёт литеральную `8` (`[ДИЗ 0x54DAE1: push 8]`).
// Литералом `2` не подаёт ни одно место в бинарнике.
//
// `[ДАН]` замер по всем файлам расстановки игры: `enemy` 438, `civilian` 240, `none` 35,
// `player` 8; других значений в колонке нет.
// ---------------------------------------------------------------------------------------------

/// ⭐ **`R5b`: узкие маски сторон отбирают ровно тех, кого называет колонка `team`.**
///
/// ⛔ **КРАСНЕЕТ на «всем ставим `1`»** (байт не роздан вовсе): маски `0x02` и `0x08` не выдадут
/// никого, а `0xFF`-обход выдаст всех.
/// ⛔ **КРАСНЕЕТ на «всем, кроме отряда, ставим `2`»**: гражданские попадут под маску `0x02`, и
/// два множества перестанут быть непересекающимися. Проверка нарочно берёт карту, где есть и
/// враги, и гражданские: `[ДАН]` в поставке `civilian` 240 строк против `enemy` 438, и различить
/// их — половина задачи.
///
/// Ни один вызов реестра руками: карта просто загружена настоящим [`GameScene::load`], и стороны
/// сверяются с тем, что стоит в колонке `team` у каждого тела.
#[test]
fn the_side_masks_yield_exactly_what_the_spawn_tables_team_column_says() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    // Карты берутся такие, где в колонке есть обе стороны: `h_house` несёт врагов и технику,
    // `china_town` вдобавок гражданских и торговцев.
    for level in ["h_house", "china_town"] {
        runtime::reset();
        campaign::reset();
        let assets = Rc::new(Assets::new(base.clone()));
        let Ok(scene) = GameScene::load(assets, level) else {
            continue;
        };

        // Что говорит КОЛОНКА -- собирается из тел, а не из слова записи.
        let mut want_enemy: Vec<usize> = Vec::new();
        let mut want_civilian: Vec<usize> = Vec::new();
        let mut want_player: Vec<usize> = Vec::new();
        for (number, placement) in scene.bodies() {
            if placement.section == Section::Traders {
                // `[ДИЗ 0x54DAE1: push 8]` -- литерал, колонка у торговцев пуста.
                want_civilian.push(number);
                continue;
            }
            match placement.team.as_str() {
                "enemy" => want_enemy.push(number),
                "civilian" => want_civilian.push(number),
                "player" => want_player.push(number),
                _ => {}
            }
        }
        assert!(
            !want_enemy.is_empty(),
            "{level}: врагов в колонке нет -- маска 0x02 мерила бы пустоту"
        );
        assert!(
            !want_civilian.is_empty(),
            "{level}: гражданских и торговцев нет -- мутация «всем ставим 2» не различалась бы"
        );

        let walked = |mask: u8| -> Vec<usize> {
            scene
                .entities()
                .walk(ANY_KIND, u32::from(mask), ANY_PLACE)
                .map(|(slot, _)| slot)
                .collect::<Vec<_>>()
        };

        assert_eq!(
            walked(TEAM_ENEMY),
            want_enemy,
            "{level}: маска 0x02 выдала не ровно тех, у кого в колонке `enemy`"
        );
        assert_eq!(
            walked(TEAM_CIVILIAN),
            want_civilian,
            "{level}: маска 0x08 выдала не ровно гражданских и торговцев"
        );
        if !want_player.is_empty() {
            assert_eq!(
                walked(TEAM_PLAYER_SQUAD),
                want_player,
                "{level}: маска 0x04 выдала не ровно тела со стороной `player`"
            );
        }

        // ⭐ Маска `0x0A` -- «стороны 2 И 8» разом: ровно те две, у кого у оригинала бывает
        // подкоманда (три обхода задачи `N3`). Проверяется отдельно, потому что байтовое
        // пересечение `test [ecx+4],bl` -- ровно то место, где «маска по полному слову» дала бы
        // другой ответ.
        let mut both = want_enemy.clone();
        both.extend(want_civilian.iter().copied());
        both.sort_unstable();
        assert_eq!(
            walked(TEAM_ENEMY | TEAM_CIVILIAN),
            both,
            "{level}: маска 0x0A выдала не объединение сторон 2 и 8"
        );

        // ...и ни одна сторона не пересекается с другой: младший байт переписывается ЦЕЛИКОМ
        // (`[ДИЗ 0x51FDFD: not eax; 0x51FDFF: and eax,ecx]`), а не дополняется битом.
        for (left, right) in [
            (TEAM_ENEMY, TEAM_CIVILIAN),
            (TEAM_ENEMY, TEAM_PLAYER_SQUAD),
            (TEAM_CIVILIAN, TEAM_PLAYER_SQUAD),
            (TEAM_CREATED, TEAM_ENEMY),
        ] {
            let a = walked(left);
            let b = walked(right);
            assert!(
                !a.iter().any(|slot| b.contains(slot)),
                "{level}: тело попало под обе маски {left:#04x} и {right:#04x} разом"
            );
        }
    }
}

/// ⭐ **`R5f`: РАССЫЛКА реплик слушает маску на СВОЁМ пути, а не только у общей двери.**
///
/// ⛔ **КРАСНЕЕТ на ТОЧЕЧНОМ откате.** Соседние проверки этого файла меряют саму
/// `GameScene::player_squad_people`; верни кто-нибудь строковый фильтр внутрь
/// `broadcast_teammate_voices`, оставив общую дверь на месте, — они останутся зелёными. Здесь
/// проверяется путь: два хозяина стороны разведены (у бойца отряда стёрта СТРОКА, машине она
/// приписана), и рассылка обязана ответить как маска `(0x100, 4, 0x3B0000)`
/// (`[ДИЗ 0x528BF9..0x528C08]`), а не как строка.
///
/// Виновник события пропускается СРАВНЕНИЕМ НОМЕРОВ, а не отсутствием в выдаче
/// (`[ДИЗ 0x528C45: mov eax,[edi+4]; 0x528C4E: cmp eax,[esi+4]]`) — третья проверка держит это.
///
/// ⚠️ Наблюдение идёт швом `debug_teammate_broadcast`, а не очередью звука: `sub_445AD0` бросает
/// «звучать ли» (`70 %`) на генераторе, общем для всего процесса, так что по очереди получателей
/// не восстановить. Ввод при этом настоящий — кампания, кадры и ответ клавишей на окно вербовки.
#[test]
fn the_recruit_broadcast_follows_the_mask_and_not_the_team_string() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    install_campaign("strigger r5f_voice = context(h_house,0) : add_hero(bartolomiu).\n");
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(assets, "h_house") else {
        return;
    };
    let member = scene
        .player_squad_people()
        .map(|(number, _)| number)
        .next()
        .expect("на `h_house` за игрока стоит одно тело");
    let vehicle = scene
        .bodies()
        .find(|(_, placement)| placement.is_vehicle)
        .map(|(number, _)| number)
        .expect("на `h_house` стоят патрульные дроны");
    // Два хозяина стороны разводятся: боец теряет строку, машина её получает.
    scene.body_mut(member).team = String::new();
    scene.body_mut(vehicle).team = PLAYER_TEAM.to_owned();

    run_frames_answering(&mut scene, 20);

    let recruit = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "bartolomiu")
        .map(|(number, _)| number)
        .expect("`bartolomiu` стоит на h_house при фазе 0");
    assert_eq!(
        scene.body(recruit).team,
        PLAYER_TEAM,
        "вербовка не довела тело до отряда -- рассылки не было, тест мерил бы пустоту"
    );

    let told = scene.debug_teammate_broadcast().to_vec();
    assert!(
        told.contains(&member),
        "боец #{member} с ПУСТОЙ строкой команды реплики не получил: рассылка отбирает строкой, \
         {told:?}"
    );
    assert!(
        !told.contains(&vehicle),
        "машина #{vehicle} со строкой `player` получила реплику: рассылка отбирает строкой, \
         {told:?}"
    );
    assert!(
        !told.contains(&recruit),
        "новичок #{recruit} попал в число ОСТАЛЬНЫХ: сравнение номеров потеряно, {told:?}"
    );

    kdgame::logic::squad::roster::reset();
}

/// ⭐ **`R5f`: ЦИФРОВАЯ КЛАВИША ведёт к той же маске — путь до `squad_panel_order`.**
///
/// `[ДИЗ 0x570C9E]` панель отряда спрашивает `AsHuman()` (вид `0x100`) ДО команды (`4`), то есть у
/// её порядка та же пара масок, что у остальных узлов задачи `R5`. Клавиша `1` индексирует ровно
/// этот порядок (`sub_569D80` читает `byte_70DB8A`…`byte_70DB93`).
///
/// ⛔ **КРАСНЕЕТ на точечном откате**: верни в `squad_panel_order` прежнюю пару «строка `player`
/// плюс `!is_vehicle`» — боец с пустой строкой из порядка выпадет, клавиша попадёт в пустоту либо
/// в машину, которой строку приписали.
///
/// ⭐ 2026-09-21: заход выделения переведён на контракт KDR-144. Прежняя редакция требовала,
/// чтобы машина выделялась ПО СТРОКЕ `player` («`try_select` смотрит именно строку») — с
/// `1a19b45e` это взаимно противоречит проверке
/// `a_vehicle_is_selected_by_its_word_side_not_its_spawn_row` (выделение читает СЛОВО записи).
/// Суть проверки не тронута: клавиша должна отбирать порядок панели по маске, а не по строке.
///
/// Ввод настоящий: [`GameScene::on_event`] с тем же кодом клавиши, что приходит из окна.
#[test]
fn the_squad_number_key_follows_the_mask_and_not_the_team_string() {
    let Some(mut scene) = h_house() else {
        return;
    };
    let member = scene
        .player_squad_people()
        .map(|(number, _)| number)
        .next()
        .expect("на `h_house` за игрока стоит одно тело");
    let vehicle = scene
        .bodies()
        .find(|(_, placement)| placement.is_vehicle)
        .map(|(number, _)| number)
        .expect("на `h_house` стоят патрульные дроны");
    scene.body_mut(member).team = String::new();
    scene.body_mut(vehicle).team = PLAYER_TEAM.to_owned();
    // Выделение уводится НА МАШИНУ, чтобы клавиша меряла ПЕРЕХОД, а не совпадение с тем, что и
    // так было выделено. ⭐ Контракт выделения — KDR-144 (`1a19b45e` ≙ `sub_515A30`): гейт читает
    // СЛОВО записи (`can_select_byte(word_team, possess_any)`), строка расстановки — второй
    // хозяин, на выделение не влияющий. Поэтому настоящий путь выделить машину, чьё слово чужое,
    // — режим possession M5.4 (`-possess-any`/`KeyP`); строка `player`, приписанная машине,
    // выделения больше не даёт — и не должна.
    scene.set_possess_any(true);
    assert!(
        scene.debug_select(vehicle),
        "машина обязана выделяться в режиме possession -- иначе тест не отличит переход от \
         бездействия"
    );
    scene.set_possess_any(false);
    assert_eq!(scene.selected(), Some(vehicle));

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(
        UiEvent::Key {
            code: KeyCode::Digit1,
            state: UiElementState::Pressed,
            repeat: false,
        },
        &mut ctx,
    );

    assert_eq!(
        scene.selected(),
        Some(member),
        "клавиша `1` не встала на бойца #{member} с пустой строкой команды: порядок панели \
         отбирает маской вида и слова, а не строкой"
    );
}

/// ⭐ **`R5.6` ≙ `sub_557510` + `sub_557090`: ход игрока — это ОБХОД РЕЕСТРА, и форму игроку
/// отдаёт его КОНЕЦ.**
///
/// `[ДИЗ 0x557555..0x55758E]` начало хода строит пятёрку `(0x700, моя команда, 0x3B0000)`,
/// кладёт её в поля объекта и делает первый шаг (`sub_556CA0`); `[ДИЗ 0x5570F1..0x5570FA]` тик
/// кадра, добравшись до конца обхода, зовёт `sub_550490(FormMgr, 1)` — то самое «ход у игрока»,
/// которое опускает занавес скрытого движения.
///
/// ⛔ **КРАСНЕЕТ на мутации «не звать `enter_game` в ветке конца обхода»**: занавес остаётся
/// поднятым навсегда, и цикл ниже упирается в сторож.
///
/// ⭐ 2026-09-21: цикл ждёт крутящимися кадрами с закрытием реплик ([`run_frames_dismissing`]).
/// Прежняя редакция ждала «голыми» кадрами и упиралась в сторож на 8000: гейт хода KDR-71
/// ≙ `sub_510260` не тикает кольцо при непустой очереди актов, а шипнутая вступительная сцена
/// держит очередь репликами, которые в headless никто не закрывал. Контракт проверки не тронут:
/// форму игроку возвращает КОНЕЦ обхода, не событие и не клавиша.
///
/// ⚠️ **Чего эта проверка НЕ ловит, и это названо, а не подразумевается.** Верни кто-нибудь
/// `enter_game` на событие «начался ход» В ДОПОЛНЕНИЕ к концу обхода — она останется зелёной:
/// форма игроку всё равно вернётся, просто раньше. Красной она станет только на ЗАМЕНЕ, то есть
/// когда ветку конца обхода уберут. Отличить «дополнительно» от «вместо» здесь нечем: на шипнутых
/// данных реакций паники у порта нет, обход укладывается в один тик, и оба места приходятся на
/// один и тот же кадр.
///
/// ⚠️ Ветка ОДНОЙ ЗАПИСИ (передача тела объекту паники) здесь не измеряется: у порта нет
/// длящихся реакций, объект паники отцепляет тело в том же шаге, и наблюдать в нём между шагами
/// нечего. Её половина покрыта проверкой `a_panic_roll_opens_the_panic_screen_for_the_players_own_body`
/// в `level::scene::tests` — там те же два шага (`sub_5AD060` и `sub_550B40`).
#[test]
fn the_players_turn_is_a_registry_walk_and_its_end_hands_the_form_back() {
    let Some(mut scene) = h_house() else {
        return;
    };
    assert_eq!(
        player_squad_slots(scene.entities()).len(),
        1,
        "обход хода обязан быть непустым, иначе он кончается на первом же шаге"
    );
    // Кольцо уже прокрутило свой кадр на загрузке: обход исчерпан, форма у игрока.
    assert_eq!(
        scene.debug_player_turn_walk(),
        None,
        "пятёрка обязана быть доведена до конца"
    );
    assert_eq!(scene.forms().current(), Form::Game);
    assert!(!scene.hidden_movement_curtain_up());

    // Игрок отдаёт ход -- тем же путём, что и клавишей: занавес поднимается.
    scene.debug_pin_combat_mode(Some(true));
    scene.debug_end_turn();
    run_frames(&mut scene, 1);
    assert_eq!(
        scene.forms().current(),
        Form::HiddenMovement,
        "ход не ушёл компьютерной стороне -- дальше мерили бы не то"
    );
    assert_eq!(
        scene.debug_player_turn_walk(),
        None,
        "между ходами игрока пятёрка стоит на конце: тик кадра не делает ничего"
    );

    // ...и ход, вернувшийся к игроку, опускает занавес КОНЦОМ ОБХОДА, а не событием.
    //
    // ⭐ `R5f`: условие цикла — ФОРМА, а счётчик кадров только сторож. Прежняя редакция ставила
    // `frames < 8000` вторым условием цикла и проверяла его отдельным `assert!` ПОСЛЕ: вернись
    // форма ровно на восьмитысячном кадре, цикл вышел бы по счётчику, а проверка упала бы при
    // верном поведении.
    //
    // ⭐ 2026-09-21 (красный «чужой бейлайн», висел с 2026-09-04): кадры крутит
    // [`run_frames_dismissing`] — с закрытием реплик. Гейт KDR-71 ≙ `sub_510260` не тикает
    // кольцо, пока кампания играет сцену, а шипнутый `first_scene_act` держит очередь
    // репликами (`say_window_open` ≙ жетон `DialogScreen+92`: «пока true, вся очередь стоит»);
    // в headless конец фразы не наступает никогда, и ход врага не начинался вовсе. Закрываем
    // реплики тем же путём, что игрок, — дальше всё честно: ход врага играет до конца, кольцо
    // возвращается к игроку, обход кончается, и форму отдаёт именно КОНЕЦ обхода.
    let mut frames = 0usize;
    while scene.forms().current() == Form::HiddenMovement {
        assert!(
            frames < 8000,
            "форма так и не вернулась игроку за {frames} кадров: конец обхода не зовёт `enter_game`"
        );
        run_frames_dismissing(&mut scene, 1);
        frames += 1;
    }
    assert_eq!(scene.forms().current(), Form::Game);
    assert!(!scene.hidden_movement_curtain_up());
    assert_eq!(
        scene.debug_player_turn_walk(),
        None,
        "новый ход игрока построил пятёрку заново и снова довёл её до конца"
    );
}

/// ⭐ `R7`, узел `sub_510000` + `sub_528D60`: **боевая стойка расставляется последним шагом
/// загрузки уровня**, и решает её «кого вижу Я», а не «кто видит меня».
///
/// Проверка идёт по настоящему `h_house`, через `GameScene::load` — то есть по тому самому пути,
/// на котором вызов и стоит, а не вызовом внутренней функции.
///
/// # На чём она обязана краснеть
///
/// 1. «настороже все» / «настороже никто» — ловится двумя проверками на непустоту обеих групп;
/// 2. «стойку решает любой видимый, не только враждебный» — ловится сверкой с ожиданием, которое
///    тест строит сам из `debug_visible_bodies` и `debug_hostile_between`;
/// 3. **перевёрнутое направление** («меня видит враждебный») — тест собирает обе гипотезы и сперва
///    требует, чтобы на этой карте они РАСХОДИЛИСЬ, иначе сверка ничего бы не значила;
/// 4. «гражданский тоже встаёт» — отдельной проверкой: `sub_528D60` отсекает `type == civilian` до
///    всякой видимости.
#[test]
fn loading_a_level_puts_everyone_who_sees_a_hostile_into_the_guard_stance() {
    // `redhot`, а не `h_house`: замер по всем 32 шипнутым картам (см. док теста) даёт непустыми
    // ОБЕ группы только здесь -- 6 насторожённых из 25. На `h_house` насторожен ноль, и проверка
    // «всем 1» там ничего бы не поймала.
    let Some(scene) = map("redhot") else {
        return;
    };

    // Тот же обход, что у `sub_510000`: только люди, только стороны 2 и 4.
    let watchers: Vec<usize> = scene
        .entities()
        .walk(
            KIND_PEOPLE,
            u32::from(TEAM_ENEMY | TEAM_PLAYER_SQUAD),
            ANY_PLACE,
        )
        .map(|(number, _)| number)
        .collect();
    assert!(
        watchers.len() > 4,
        "на redhot маской (0x100, 6, 0x3B0000) вышло {} тел -- мерить нечего",
        watchers.len()
    );

    let civilian = |number: usize| {
        scene
            .try_body(number)
            .and_then(|placement| placement.role)
            .is_some_and(|role| role == kdgame::logic::people::PersonRole::Civilian)
    };
    // «Кого вижу я» -- гипотеза оригинала.
    let sees_hostile = |number: usize| {
        scene
            .debug_visible_bodies(number)
            .into_iter()
            .any(|other| scene.debug_hostile_between(number, other))
    };
    let mut alert = 0usize;
    let mut relaxed = 0usize;
    for number in watchers {
        let expected = !civilian(number) && sees_hostile(number);
        let placement = scene.try_body(number).expect("обход выдал занятый слот");
        assert_eq!(
            placement.alert, expected,
            "тело {number} ({}): подрежим {} при ожидании {expected}",
            placement.sys_name, placement.alert
        );
        // `sub_5460C0` переустанавливает позу тем же значением стойки -- у стоящего тела подрежим
        // виден в самой стойке.
        if !placement.stance.is_crouching() {
            let wanted = if expected {
                kdgame::logic::movepoints::Stance::GuardStand
            } else {
                kdgame::logic::movepoints::Stance::SimpleStand
            };
            assert_eq!(
                placement.stance, wanted,
                "тело {number} ({}): стойка разошлась с подрежимом",
                placement.sys_name
            );
        }
        if expected {
            alert += 1;
        } else {
            relaxed += 1;
        }
    }

    assert!(
        alert > 0,
        "никто не насторожен -- проверка не отличила бы «всем 2» от переноса"
    );
    assert!(
        relaxed > 0,
        "насторожены все -- проверка не отличила бы «всем 1» от переноса"
    );
}

/// ⭐ `R7`: гражданского не поднимает в боевую стойку ничто — `sub_528D60` отсекает
/// `people.txt::type == civilian` (`прототип+0x1A8 == 3`) ДО всякой видимости.
///
/// ⚠️ **На шипнутых данных эта ветка недостижима, и это замер, а не догадка.** Обход
/// `(0x100, 6, 0x3B0000)` берёт только стороны `2` и `4`, а тела с `type == civilian` стоят на
/// стороне `8`: по всем 32 картам игры в обход не попало НИ ОДНО такое тело (замер 2026-08-26,
/// разово прогнанный по `Data_unpacked/kdr_maps/Models/*.grid`). Поэтому случай строится вручную —
/// иначе проверка была бы пустой и снятие сторожа её бы не покрасило.
///
/// ⛔ Проверено мутацией: убрать `!civilian &&` из `recompute_alert_stances` — тест падает.
#[test]
fn a_civilian_never_takes_the_guard_stance() {
    let Some(mut scene) = map("redhot") else {
        return;
    };
    // Тело обхода, которое СЕЙЧАС насторожено: значит оно видит враждебного, и всё, что отделяет
    // его от расслабленной стойки, — это колонка `type`.
    let Some(alerted) = scene
        .entities()
        .walk(
            KIND_PEOPLE,
            u32::from(TEAM_ENEMY | TEAM_PLAYER_SQUAD),
            ANY_PLACE,
        )
        .map(|(number, _)| number)
        .collect::<Vec<_>>()
        .into_iter()
        .find(|&number| scene.debug_alert(number) == Some(true))
    else {
        panic!("на redhot никто не насторожен -- случай не построить");
    };

    scene
        .try_body_mut(alerted)
        .expect("номер взят из обхода")
        .role = Some(kdgame::logic::people::PersonRole::Civilian);
    scene.debug_recompute_alert_stances();

    let placement = scene.try_body(alerted).expect("номер взят из обхода");
    assert!(
        !placement.alert,
        "тело {alerted} ({}) с `type == civilian` осталось насторожено: сторож \
         `прототип+0x1A8 == 3` не сработал",
        placement.sys_name
    );
    assert_eq!(
        placement.stance,
        kdgame::logic::movepoints::Stance::SimpleStand,
        "подрежим сброшен, а стойка осталась боевой"
    );
}

/// ⭐ `R7`, направление: `sub_528D60` спрашивает **«кого вижу Я»**, а не «кто видит меня».
///
/// Спека `2026-08-24-registry-missing-subsystems.md` §1.9 утверждала обратное; дизассемблер
/// (`docs/audit/2026-08-26-registry-10-level-life.md` §4.1) показал, что обход фиксирует СТРОКУ
/// карты видимости — свой ключ `контекст+0x24`, — а значение клетки считает объект-строка про
/// объект-столбец.
///
/// ⭐ KDR-107: случай построен РАЗВОРОТОМ К НАБЛЮДАТЕЛЮ. Прежняя постройка («развернуть спиной
/// тех, кого тело видело») опиралась на стенослепую видимость, при которой на `redhot`
/// находилась изолированная взаимно видимая пара; при честной трассе вокруг тел тесно, и
/// разворот опустошает список видимых не у каждого. Обратная постройка сильнее: тело A, которое
/// само НЕ видит ни одного врага, разворачивается к наблюдателю B, который видит A уже сейчас.
/// «Меня видит враждебный» при этом истинно ДО разворота, и настороженность всё равно не
/// взводится — она взводится ровно в кадр, когда A САМ увидел B. Это и есть ответ на вопрос
/// «кого вижу Я».
///
/// ⛔ **Реализация «меня видит враждебный» обязана красить этот тест.** Проверено мутацией:
/// замена `sees_any_matching(number, …)` на обход «кто видит меня» взводит подрежим телу A ещё
/// ДО разворота (наблюдатель B видит его с самого начала), и `assert_eq!` о `Some(false)`
/// падает.
#[test]
fn the_guard_stance_asks_who_i_see_not_who_sees_me() {
    let Some(mut scene) = map("redhot") else {
        return;
    };

    // Пара: B (враг или боец отряда) видит A, враждебны друг другу; A само не видит НИКОГО
    // враждебного; A дальше от B, чем внутренний радиус (`sub_5800B0`: внутри 3.0 конус не
    // проверяется, разворот был бы бессмыслен), и после разворота к B конус ДОЛЖЕН накрыть B —
    // проба разворота это проверяет и возвращает ракурс.
    fn farther_than_inner_radius(scene: &GameScene, subject: usize, other: usize) -> bool {
        let a = scene.body(subject).position;
        let b = scene.body(other).position;
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        dx * dx + dy * dy > PERSON_INNER_RADIUS * PERSON_INNER_RADIUS
    }

    let mut chosen: Option<(usize, usize)> = None;
    let numbers: Vec<usize> = scene.body_numbers().collect();
    'outer: for watcher in &numbers {
        let watcher = *watcher;
        for watched in &numbers {
            let watched = *watched;
            if watcher == watched {
                continue;
            }
            if !scene.debug_hostile_between(watcher, watched)
                || !scene.debug_hostile_between(watched, watcher)
            {
                continue;
            }
            if !scene.debug_visible_bodies(watcher).contains(&watched) {
                continue; // B должен видеть A уже сейчас
            }
            if !farther_than_inner_radius(&scene, watched, watcher) {
                continue;
            }
            let sees_nobody = scene
                .debug_visible_bodies(watched)
                .into_iter()
                .all(|other| !scene.debug_hostile_between(watched, other));
            if !sees_nobody {
                continue;
            }
            // Проба разворота: A смотрит на B — конус должен накрыть B.
            let (a, b) = (scene.body(watched).position, scene.body(watcher).position);
            let toward = f32::atan2(b[1] - a[1], b[0] - a[0]).to_degrees() + 90.0;
            let facing = scene.body(watched).facing_degrees;
            scene
                .try_body_mut(watched)
                .expect("тело из обхода")
                .facing_degrees = toward;
            let now_sees = scene.debug_visible_bodies(watched).contains(&watcher);
            scene
                .try_body_mut(watched)
                .expect("тело из обхода")
                .facing_degrees = facing;
            if now_sees {
                chosen = Some((watched, watcher));
                break 'outer;
            }
        }
    }
    let Some((subject, watcher)) = chosen else {
        panic!("на redhot не нашлось пары «наблюдатель видит цель, цель сама никого не видит» -- мерить нечего");
    };

    // «Меня видит враждебный» истинно уже сейчас — а подрежима НЕТ.
    assert!(
        scene.debug_hostile_between(watcher, subject)
            && scene.debug_visible_bodies(watcher).contains(&subject),
        "пара построена так, что наблюдатель видит субъекта"
    );
    assert_eq!(
        scene.debug_alert(subject),
        Some(false),
        "тело {subject} само не видит ни одного врага, но насторожено -- это ответ на вопрос          «кто видит меня», то есть перевёрнутое направление"
    );

    // Развернуть К наблюдателю: теперь тело само видит врага.
    let (a, b) = (scene.body(subject).position, scene.body(watcher).position);
    let toward = f32::atan2(b[1] - a[1], b[0] - a[0]).to_degrees() + 90.0;
    scene
        .try_body_mut(subject)
        .expect("тело только что найдено обходом")
        .facing_degrees = toward;
    assert!(
        scene.debug_visible_bodies(subject).contains(&watcher),
        "после разворота к наблюдателю тело {subject} должно видеть его -- случай не построен"
    );

    scene.debug_recompute_alert_stances();
    assert_eq!(
        scene.debug_alert(subject),
        Some(true),
        "тело {subject} само увидело враждебного -- настороженность обязана взвестись"
    );
}

/// ⭐ `R7`, узел `sub_50DBC0`: **очки хода раздаются ВСЕМ записям на загрузке**, а не только той
/// стороне, чей ход начинается первым.
///
/// Обход широкий — `(0x700, 0xFF, 0x3B0000)`, — поэтому проверка требует полного запаса и у врагов,
/// и у гражданских, и у всего прочего, у чего вообще есть снимок движения.
///
/// ⚠️ **Снятие вызова этот тест НЕ красит, и это сказано вслух.** Полные очки телу выдаёт уже
/// расстановка (`[ДИЗ 0x54CFC8..0x54CFD7]` внутри `sub_54C000`), у оригинала так же; узел
/// `sub_50DBC0` на шипнутых картах лишь повторяет её результат. Проверка стоит сторожем: она
/// покраснеет, как только между расстановкой и концом загрузки появится что-то тратящее очки.
#[test]
fn loading_a_level_hands_a_full_turns_worth_to_every_body_not_just_the_first_side() {
    for level in ["redhot", "h_house"] {
        let Some(scene) = map(level) else {
            return;
        };
        let mut checked = 0usize;
        for (number, placement) in scene.bodies() {
            let Some(movement) = placement.movement.as_ref() else {
                continue;
            };
            checked += 1;
            assert_eq!(
                placement.current_mp,
                Some(movement.turn_start_mp.max(0)),
                "{level}: тело {number} ({}, команда {:?}) вошло в уровень с неполными очками хода",
                placement.sys_name,
                placement.team
            );
        }
        assert!(
            checked > 4,
            "{level}: тел со снимком движения всего {checked} -- мерить нечего"
        );
    }
}

/// ⭐ `R7`, узел `sub_50F780(3, 0)`: **на загрузке уровня событие `3` уходит КАЖДОЙ записи по её
/// собственной шине**, а следом `0xF` — на шину менеджера.
///
/// Получатель здесь и есть предмет проверки: `[ДИЗ 0x50F7D0: mov ecx, [ecx]]` берёт шину той
/// записи, до которой дошёл обход, а псевдокод этот `this` теряет. Проверка требует ровно по одной
/// рассылке на тело и сверяет отправителей поимённо.
#[test]
fn loading_a_level_sends_event_three_to_every_entity_and_then_fifteen_to_the_manager() {
    let Some(mut scene) = map("redhot") else {
        return;
    };
    let expected: Vec<usize> = scene.body_numbers().collect();
    assert!(
        expected.len() > 4,
        "на redhot в реестре {} тел -- мерить нечего",
        expected.len()
    );

    let log = scene.debug_drain_bus_log();
    let senders: Vec<Option<usize>> = log
        .iter()
        .filter(|entry| entry.bus == BusKind::Entity && entry.code == 3)
        .map(|entry| entry.sender)
        .collect();
    assert_eq!(
        senders,
        expected.iter().copied().map(Some).collect::<Vec<_>>(),
        "событие 3 ушло не тем записям либо не в порядке обхода реестра"
    );

    let manager: Vec<u16> = log
        .iter()
        .filter(|entry| entry.bus == BusKind::Manager)
        .map(|entry| entry.code)
        .collect();
    assert_eq!(
        manager,
        vec![0x0F],
        "на шину менеджера ушло не то, что шлёт хвост загрузки"
    );
    let last = log.last().expect("журнал не пуст");
    assert_eq!(
        (last.bus, last.code),
        (BusKind::Manager, 0x0F),
        "событие менеджера обязано быть ПОСЛЕ рассылки записям"
    );
}

/// ⭐ `R7`, узел «хвост кадра камеры» `sub_402CF0`: **клавиша `Y` включает вид из глаз ПЕРВОГО
/// ВЫДЕЛЕННОГО бойца стороны `4`**, а на теле не из отряда молчит.
///
/// Ввод настоящий — то же событие клавиши, что приходит из окна
/// (`[ДИЗ 0x403435]`: `byte_70DA9D`, DirectInput-код `0x15`).
///
/// ⛔ КРАСНЕЕТ на отборе «что выделено» без маски стороны: выделив врага, порт лез бы ему в глаза,
/// а обход `(0x700, 4, 0x3B0000)` такое тело не выдаёт вовсе.
#[test]
fn the_y_key_enters_the_eyes_of_a_squad_body_and_ignores_anyone_else() {
    let Some(mut scene) = h_house() else {
        return;
    };
    let press_y = |scene: &mut GameScene| {
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.on_event(
            UiEvent::Key {
                code: KeyCode::KeyY,
                state: UiElementState::Pressed,
                repeat: false,
            },
            &mut ctx,
        );
    };

    // Вход на уровень уже выделил бойца отряда (`sub_56EA70`).
    let squad = scene
        .entities()
        .walk(KIND_PEOPLE, u32::from(TEAM_PLAYER_SQUAD), ANY_PLACE)
        .map(|(number, _)| number)
        .next()
        .expect("на h_house отряд игрока не пуст");
    assert!(scene.debug_select(squad), "боец отряда не выделился");
    assert_eq!(scene.debug_person_camera_body(), None);

    press_y(&mut scene);
    assert_eq!(
        scene.debug_person_camera_body(),
        Some(squad),
        "клавиша Y не завела вид из глаз выделенного бойца"
    );
    press_y(&mut scene);
    assert_eq!(
        scene.debug_person_camera_body(),
        None,
        "повторная Y обязана вернуть камеру: `[ДИЗ 0x403442: cmp dword ptr [eax-4], 2]`"
    );

    // Тело НЕ из отряда: маска `4` его не выдаёт, значит вид из глаз не заводится. Обычным путём
    // такое тело не выделить (`squad::can_select`), поэтому включается отладочная одержимость —
    // тот же `KeyP`, что и в живом запуске.
    let Some(outsider) = scene.body_numbers().find(|&number| {
        scene
            .try_body(number)
            .is_some_and(|placement| placement.team != PLAYER_TEAM)
    }) else {
        panic!("на h_house нет ни одного тела вне отряда -- мерить нечего");
    };
    scene.debug_possess_any(true);
    assert!(scene.debug_select(outsider), "чужое тело не выделилось");
    press_y(&mut scene);
    assert_eq!(
        scene.debug_person_camera_body(),
        None,
        "вид из глаз завёлся на теле {outsider}, которое обход (0x700, 4, 0x3B0000) не выдаёт"
    );
}

/// ⭐ `R7`: **боевая стойка доходит до ФИГУРЫ** — тело, вставшее в неё на загрузке, получает
/// разовый пуш набора клипов, как и всякая другая смена стойки (`sub_449800`).
///
/// Слепок загрузки собран РАНЬШЕ пересчёта и держит стоячий блок, поэтому без пуша фигура
/// продолжала бы играть `Simple Stand`, хотя логически тело стоит в боевой.
#[test]
fn a_body_that_took_the_guard_stance_gets_its_clip_block_pushed_to_the_renderer() {
    let Some(mut scene) = map("redhot") else {
        return;
    };
    let alerted: Vec<usize> = scene
        .body_numbers()
        .filter(|&number| scene.debug_alert(number) == Some(true))
        .collect();
    assert!(
        !alerted.is_empty(),
        "на redhot никто не насторожен -- мерить нечего"
    );

    let pushed: Vec<usize> = scene
        .debug_pending_stance_pools()
        .iter()
        .map(|&(number, _)| number)
        .collect();
    for number in &alerted {
        assert!(
            pushed.contains(number),
            "тело {number} встало в боевую стойку, а рендеру об этом не сказали"
        );
    }
    for number in pushed {
        assert!(
            scene.debug_alert(number) == Some(true)
                || scene
                    .try_body(number)
                    .is_some_and(|placement| placement.stance.is_crouching()),
            "рендеру толкнули стойку тела {number}, которое её не меняло"
        );
    }

    // И это ДРУГИЕ клипы, а не тот же стоячий блок под новым именем. Замер по `redhot`: у
    // `guard`/`bodyguard` блок `Guard Stand` несёт 4 клипа покоя против 7 у `Simple Stand`.
    //
    // ⛔ КРАСНЕЕТ на реализации, где выбор блока остался двусторонним («присед или стоя»):
    // боевая стойка играла бы обычный покой.
    let probe = alerted[0];
    let guard_lazy = scene.debug_action_clip_count(probe, Action::Lazy);
    scene
        .try_body_mut(probe)
        .expect("номер взят из обхода")
        .stance = kdgame::logic::movepoints::Stance::SimpleStand;
    let stand_lazy = scene.debug_action_clip_count(probe, Action::Lazy);
    assert_ne!(
        guard_lazy, stand_lazy,
        "тело {probe} в боевой стойке играет тот же набор клипов, что и в обычной"
    );
}
