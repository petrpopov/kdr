//! Общий набор помощников для интеграционных тестов `kdgame` (один на все слои).
//!
//! Подключается как `mod common;` в корне слоя (`tests/<слой>/main.rs`).

#![allow(dead_code)]

pub mod gpu;

/// Замок звукового синглтона `muffle::Sound` на весь бинарь слоя: тест, поднимающий звук, и тест, читающий журнал реплик (`SoundBridge::voice_log` не пишет реплику, которая не заиграла при поднятом звуке), не должны идти рядом.
static AUDIO: std::sync::Mutex<()> = std::sync::Mutex::new(());

thread_local! {
    static AUDIO_HELD: std::cell::RefCell<Option<std::sync::MutexGuard<'static, ()>>> =
        const { std::cell::RefCell::new(None) };
}

/// Берёт замок звука до конца теста (поток теста живёт ровно столько); повторный вызов в том же потоке не блокируется.
pub fn hold_audio_for_test() {
    AUDIO_HELD.with(|held| {
        let mut held = held.borrow_mut();
        if held.is_none() {
            *held = Some(
                AUDIO
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()),
            );
        }
    });
}

/// Замок звука на время одного блока (тест, поднимающий `Sound::init`).
pub fn audio_lock() -> std::sync::MutexGuard<'static, ()> {
    AUDIO
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
pub mod measured;
pub mod paths;
pub mod shipped_corpus;
pub mod spawn_raw;

#[allow(unused_imports)]
pub use paths::*;

/// Кампания из одного триггера поставки — `strigger start_game` (`Scripts/acts/__sys.act`) без
/// хвоста `& first_scene_act`: журнал наполняется тремя `addrec`, а вступительная катсцена, под
/// которой клавиша `J` не доходит до формы игрока (очередь актов непуста — `sub_510260`), не
/// начинается. Строка берётся из файла, а не переписывается.
pub fn install_start_game_records_only(assets: &kdgame::data::Assets) {
    let text = std::fs::read(assets.asset("Scripts/acts/__sys.act"))
        .expect("Scripts/acts/__sys.act must be readable");
    let text = String::from_utf8_lossy(&text);
    let line = text
        .lines()
        .find(|line| line.starts_with("strigger start_game"))
        .expect("__sys.act must declare `strigger start_game`");
    let records = line
        .strip_suffix(" & first_scene_act.")
        .expect("start_game must end with `& first_scene_act.`");
    let mut runtime = kdgame::logic::pol::runtime::PolRuntime::from_sources(vec![(
        "start_game.act".to_owned(),
        format!("{records}.\n").into_bytes(),
    )]);
    runtime.load_data(assets);
    kdgame::logic::pol::runtime::install(runtime);
}
