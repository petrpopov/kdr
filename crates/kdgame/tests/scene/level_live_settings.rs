//! ГЕЙТ ПРОВОДКИ: настройка, изменённая при идущем уровне, действует на этом уровне, а не со
//! следующего запуска. Уровень жил на СНИМКЕ реестра: галка «показывать движение врага» писала
//! реестр и файл, а маска живого уровня оставалась старой; у гаммы виднее всего — рампа
//! (`present_blit.wgsl` ≙ `sub_4ACDA0`) есть, но экспонента бралась из снимка. ⛔ Всё в ОДНОМ тесте
//! не от лени: реестр настроек (≙ `dword_70D90C`) и ячейка гаммы (≙ `dword_6F3640`) — процессные
//! глобалы, тесты в бинаре идут параллельно: отдельный бинарь + одна функция = детерминизм. Сеттер
//! оригинала (`sub_480740`) реестр не трогает, бьёт по движку; реестр пишут только аплаеры
//! `ok`/`cancel` (`sub_409FC0`).

use crate::common::game_dir;
use kdgame::core::config::{
    engine_gamma, init_registry, registry, set_engine_gamma, SystemConfig, GAMMA_MAX, GAMMA_MIN,
};
use kdgame::data::Assets;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::options::OptionsWrapper;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::rc::Rc;
use std::time::Duration;

/// Тот же уровень, на котором стоит гейт занавеса (`level_hidden_movement.rs`): у него есть сторона
/// противника, то есть маска скрытого движения на нём вообще что-то значит.
const LEVEL: &str = "bar";

/// `system.video.gamma`, запись 7 — единственная ⚡ запись, у которой в этом порте есть движковая
/// половина.
const GAMMA_REC: usize = 7;

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn level_available() -> bool {
    game_dir()
        .join("Data_unpacked/kdr_maps/Maps")
        .join(format!("{LEVEL}.mllev"))
        .exists()
}

#[test]
fn a_setting_changed_mid_level_reaches_that_level() {
    // 1. Движковая ячейка гаммы: ползунок бьёт по ней, не по реестру. ⛔ Реестр пиннится СВОИМ
    //    значением, не читается с диска (иначе зависимость от `~/Library/Application
    //    Support/KDRemaster/system.cfg` разработчика — как `ScratchConfigDir` у экрана настроек,
    //    только файл не трогается).
    init_registry(SystemConfig::default());
    set_engine_gamma(SystemConfig::default().video().gamma);
    assert_eq!(engine_gamma(), 0.8, "дефолт реестра sub_4908A0");

    let mut wrapper = OptionsWrapper::new();
    let mut config = SystemConfig::default();

    // `sub_480740`: `sub_4ACDA0(p * 3.0)`, и НИ ОДНОГО писателя реестра в списке вызываемых.
    wrapper.set(GAMMA_REC, 1.0, &config);
    assert_eq!(
        engine_gamma(),
        3.0,
        "ползунок на максимуме = 1.0 * 3.0, движок получил значение сразу"
    );
    assert_eq!(
        config.get_str("system.video.gamma"),
        None,
        "⛔ сеттер реестр НЕ пишет -- иначе `back` сохранял бы то, что игрок не подтверждал"
    );

    // Промежуточное положение таскания -- та же дорога. Это и есть «тянешь -- светлеет».
    wrapper.set(GAMMA_REC, 0.5, &config);
    assert_eq!(engine_gamma(), 1.5);

    // Клампы оригинала (`0x4acdb5` / `0x4acdce` кладут 0.5f / 6.0f).
    set_engine_gamma(0.1);
    assert_eq!(engine_gamma(), GAMMA_MIN);
    set_engine_gamma(99.0);
    assert_eq!(engine_gamma(), GAMMA_MAX);

    // -- 2. Аплаер двигает ОБЕ половины ----------------------------------------------------------
    //
    // `sub_409FC0` = `v = p * 3.0; sub_48FFC0("system.video.gamma", v); sub_4ACDA0(v)`.
    wrapper.set(GAMMA_REC, 1.0, &config);
    wrapper.apply(&mut config);
    assert_eq!(config.float("system.video.gamma"), 3.0, "ok записал ключ");
    assert_eq!(engine_gamma(), 3.0, "...и та же величина ушла в движок");

    // `cancel` возвращает обе: бэкап снят в момент немедленного применения.
    let mut reverting = OptionsWrapper::new();
    reverting.set(GAMMA_REC, 1.0, &config); // бэкап = 3.0 в единицах ползунка = 1.0
    reverting.set(GAMMA_REC, 0.0, &config); // ...утащили в ноль
    assert_eq!(engine_gamma(), GAMMA_MIN, "0.0 * 3.0 = 0.0, кламп даёт 0.5");
    reverting.revert(&mut config);
    assert_eq!(
        engine_gamma(),
        3.0,
        "⛔ картинка обязана вернуться туда, где была: cancel зовёт тот же слот со старым значением"
    );

    // -- 3. И то же самое, но на ЖИВОМ уровне ----------------------------------------------------
    if !level_available() {
        eprintln!(
            "skip: секция уровня пропущена, корпуса нет ({})",
            game_dir().display()
        );
        return;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load_debug(
        assets,
        LEVEL,
        &DebugOptions::default(),
        &SystemConfig::default(),
    )
    .expect("bar must load");

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let frame = |scene: &mut GameScene| {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(Duration::from_millis(16), &mut ctx);
    };

    // Уровень загружен с ЯВНЫМ конфигом. Первый тик обязан оставить его в покое: игрок ничего не
    // менял, а реестр в этот момент говорит своё.
    let loaded_word = scene.hidden_movement_word();
    frame(&mut scene);
    assert_eq!(
        scene.hidden_movement_word(),
        loaded_word,
        "⛔ тик без изменений в реестре не трогает настройки уровня"
    );

    // ...а теперь игрок снимает галку во внутриигровом меню: `ok` пишет реестр.
    {
        let mut config = registry().lock().unwrap_or_else(|e| e.into_inner());
        // ⚠️ Имена — из таблицы порта, не руками: в ней десять записей на ВОСЕМЬ ключей
        // (`enemy_related.move` дважды — воспроизведённый shipped-баг), выдуманное имя тихо ничего
        // не выключило бы.
        for (key, _) in kdgame::logic::hidden_movement::CHECKBOX_TABLE {
            config.set_int(key, 0);
        }
    }
    frame(&mut scene);
    assert_eq!(
        scene.hidden_movement_word(),
        0,
        "⛔ ЭТО И ЕСТЬ ДЕФЕКТ: изменение доезжает до идущего уровня, а не до следующего запуска"
    );

    // -- 4. Следующая карта видит то же, что меню ------------------------------------------------
    //
    // Переход по выходу, `level(X)`, F9 и «загрузить» строят следующую сцену с НАСТРОЙКАМИ УРОВНЯ
    // (`LevelData::system_config`), а не с реестром. Уровень жил на снимке момента загрузки: галка,
    // снятая во внутриигровом меню, действовала до конца карты, а на следующей возвращалась, хотя
    // меню (оно перечитывает реестр, `sub_47FDB0`) показывало её снятой. Оригинал читает флажки
    // реестра в начале каждого хода ИИ (`sub_5104A0` → `sub_50DC20` → `sub_522910` → `sub_48F550`),
    // разрыва у него нет.
    assert!(
        !scene
            .level_config()
            .flag("game.hidden_movement.enemy_related.move"),
        "⛔ настройки уровня следуют за реестром: их понесёт переход на следующую карту"
    );
    let next = GameScene::load_debug(
        Rc::new(Assets::new(game_dir())),
        LEVEL,
        &DebugOptions::default(),
        scene.level_config(),
    )
    .expect("bar must load again");
    assert_eq!(
        next.hidden_movement_word(),
        0,
        "⛔ следующая карта не возвращает снятые в меню галки"
    );
    drop(next);

    // -- 5. Скорость камеры: `ok` применяет сразу ------------------------------------------------
    //
    // Применитель `sub_409DD0` пишет обе движковые ячейки ДО реестра (`0x409E0B movss [0x6f1008],
    // xmm0`, `0x409E13 movss [0x6f1004], xmm0`, затем `call 0x48ffc0`): ползунок «скорость камеры»
    // действует на идущем уровне, не со следующей загрузки.
    registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .set_float("game.camera_speed", 3.0);
    frame(&mut scene);
    assert_eq!(
        scene.camera().camera_speed(),
        3.0,
        "⛔ скорость камеры из меню доходит до идущего уровня"
    );
    // Сразу назад: реестр общий на процесс, а сцены соседних тестов этого бинаря тоже следят за ним.
    registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .set_float("game.camera_speed", 1.5);
    frame(&mut scene);
    assert_eq!(scene.camera().camera_speed(), 1.5);

    // Гамма -- второй канал, и он идёт мимо реестра.
    set_engine_gamma(2.5);
    frame(&mut scene);
    assert_eq!(
        scene.gamma(),
        2.5,
        "⛔ экспонента рампы у идущего уровня следует за движковой ячейкой"
    );

    // ...и обратно, чтобы значение не утекло в соседние проверки этого же процесса.
    set_engine_gamma(0.8);
    frame(&mut scene);
    assert_eq!(scene.gamma(), 0.8);
    init_registry(SystemConfig::default());
}
