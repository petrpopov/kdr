//! Отладочный зонд импорта `.sav`: счётчики узлов свежей кампании.
use kdgame::data::Assets;
use kdgame::logic::pol::runtime::PolRuntime;

fn main() {
    let game = std::env::var("KDR_GAME_DIR")
        .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned());
    let assets = Assets::new(game.into());
    let runtime = PolRuntime::load(&assets);
    let snap = runtime.snapshot();
    println!(
        "counters {} triggers {} conds {} quests {} tasks {}",
        snap.counters.len(),
        snap.triggers.len(),
        snap.conditions.len(),
        snap.quests.len(),
        snap.tasks.len()
    );
}
