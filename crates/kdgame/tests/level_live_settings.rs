//! ⭐ Приоритет 1 — ГЕЙТ ПРОВОДКИ: настройка, изменённая при уже идущем уровне, действует на этом
//! уровне, а не со следующего запуска.
//!
//! Дефект, ради которого этот файл заведён (`oracle/KNOWN_DIVERGENCES.md`, секция `B2b/B3`): уровень
//! жил на СНИМКЕ реестра, снятом в момент загрузки. Игрок снимал галку «показывать движение врага»
//! во внутриигровом меню, `ok` обновлял реестр и писал файл — а маска у живого уровня оставалась
//! старой до конца сеанса. Ровно то же было у гаммы, и там это виднее всего: рампа
//! (`present_blit.wgsl` ≙ `sub_4ACDA0`) в порте есть и работает, но экспонента бралась из снимка,
//! поэтому картинка при таскании ползунка не менялась.
//!
//! ⛔ **Всё в ОДНОМ тесте, и это не лень.** И реестр настроек (≙ `dword_70D90C`), и движковая ячейка
//! гаммы (≙ `dword_6F3640`) — процессные глобалы, а тесты внутри одного бинаря идут параллельно. Два
//! теста, трогающих их, гонялись бы друг с другом. Отдельный бинарь + одна функция = детерминизм.
//!
//! Гейт не только на уровень: половина проверок ниже — про то, ЧТО пишет ползунок. Сеттер оригинала
//! (`sub_480740`) реестр не трогает вовсе, он бьёт по движку; реестр пишут только аплаеры `ok`/
//! `cancel` (`sub_409FC0`). Порт, который провёл бы гамму через реестр, не светлел бы при таскании
//! и не возвращал бы картинку по `cancel`.

use kdgame::core::config::{
    engine_gamma, init_registry, registry, set_engine_gamma, SystemConfig, GAMMA_MAX, GAMMA_MIN,
};
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::options::OptionsWrapper;
use kdgame::shell::Assets;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

/// Тот же уровень, на котором стоит гейт занавеса (`level_hidden_movement.rs`): у него есть сторона
/// противника, то есть маска скрытого движения на нём вообще что-то значит.
const LEVEL: &str = "bar";

/// `system.video.gamma`, запись 7 — единственная ⚡ запись, у которой в этом порте есть движковая
/// половина.
const GAMMA_REC: usize = 7;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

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
    // -- 1. Движковая ячейка гаммы: ползунок бьёт по ней, а не по реестру ------------------------
    //
    // ⛔ Реестр здесь пиннится СВОИМ значением, а не читается с диска: иначе тест зависел бы от
    // `~/Library/Application Support/KDRemaster/system.cfg` разработчика. Это тот же класс защиты,
    // что и `ScratchConfigDir` у экрана настроек, — только тут файл вообще не трогается.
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
    // менял, а реестр в этот момент говорит своё. Без этого свойства всякий захват и всякий тест,
    // грузящий уровень с пиннутым конфигом, тихо переехал бы на настройки профиля.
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
        // ⚠️ Имена берутся из таблицы порта, а не переписываются руками: в ней десять записей на
        // ВОСЕМЬ разных ключей (`enemy_related.move` стоит дважды — это воспроизведённый shipped-баг,
        // `docs/bugs/2026-08-06-hidden-movement-enemy-shoot-checkbox.md`), и выдуманное имя тихо
        // ничего бы не выключило.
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
}
