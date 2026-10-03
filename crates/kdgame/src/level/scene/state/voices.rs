use crate::level::scene::*;

/// Озвучка: память голосов видимости, состояние голосов выстрела, схемы и логические звуки.
pub(in crate::level::scene) struct Voices {
    /// Память `StrategyDetail::VisSndPlayer` (композит `sub_57EBA0` строит его по `sub_57F3B0` на КАЖДОЕ тело со схемой звука): карта «уже отреагированных» номеров (`+16`, чистится `sub_583BC0`) и максимум видимой опасности (`+8`). Ключ — номер тела-НАБЛЮДАТЕЛЯ; запись умирает вместе с телом (наблюдатель висит на сущности), порт вычищает записи исчезнувших тел в [`GameScene::observe_squad_sight`]. Обработчик — [`GameScene::vis_snd_player_notices`].
    pub(in crate::level::scene) vis_memory: std::collections::BTreeMap<usize, VisVoiceMemory>,
    /// Состояние `StrategyDetail::ShootSndPlayer` (тот же композит): флаги `+8` (бит 3 «снова та же цель», бит 2 «взрыв лёг на записанную цель»), записанная цель `+16`, счётчик промахов `+12` (ветка `sub_583B20`: три ПОДРЯД завершённых выстрела по одной цели без попадания → «critical miss»). Ключ — номер тела-СТРЕЛКА; обработчики — [`Self::shoot_snd_player_*`].
    pub(in crate::level::scene) shoot_state: std::collections::BTreeMap<usize, ShootVoiceState>,
    /// `Scripts/species/sounds.txt` — звуковые схемы персонажей (`sub_448F40`); пустая таблица — без голоса.
    pub(in crate::level::scene) schemes: sound::SoundSchemes,
    /// `Scripts/Logic/logic_sounds.txt` ≙ cue-таблица `SndPlayerImp` (`sub_558100` → `sub_558BF0`; ленивая инициализация: флаг `dword_70FEE8`, читатель `sub_557790`).
    /// Пустая — молчат перетаскивание, отказ покупки, продажа, levelup, журнал.
    pub(in crate::level::scene) logic_sounds: crate::logic::logic_sounds::LogicSounds,
}
