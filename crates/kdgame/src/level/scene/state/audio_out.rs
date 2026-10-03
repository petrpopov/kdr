use crate::level::scene::*;

/// Звук и эффекты: мост звука, музыка, менеджер эффектов, таблица эффектов, размещения и источники звука уровня (только данные).
pub(in crate::level::scene) struct AudioOut {
    /// Играющая сторона `Muffle::ISound` уровня (`SndPlayerImp` оригинала, [`crate::logic::sound::SoundBridge`]); без звукового движка (все headless-прогоны) ничего не играет.
    pub(in crate::level::scene) sound: sound::SoundBridge,
    /// Фоновая музыка ≙ `ThemesManager` + `EnemyMusicChanger` + плеер `sub_557700` (`crate::logic::music`).
    /// Заводится [`GameScene::start_level_music`], тикается из [`GpuScene::tick`] рядом с кольцом ходов (у оригинала оба в `sub_510280`);
    /// без звуковой системы решение видно в [`GameScene::debug_theme`].
    pub(in crate::level::scene) music: crate::logic::music::MusicDirector,
    /// `Scripts/Effects/3DEffects.txt` на весь уровень: звук именованной системы эффектов ([`EffectTable::system_sound`]).
    pub(in crate::level::scene) effect_table: EffectTable,
    /// Живые событийные эффекты — `EffectManager` (`0x4A2490`, `level/effects.rs`).
    /// Кадровый тик — в [`GpuScene::tick`], походовый — на смене хода в [`GameScene::pump_turn_ring`]; спрайты — в [`GpuScene::render`].
    pub(in crate::level::scene) effects: effects::EffectManager,
    /// Источники звука самой карты — узлы `general/floors/*/sound/*`, фаза `G` загрузки (`sub_41FED0`, `0x41FED0`); вектор поля уровня `+0x8E0`.
    /// Отдельно от [`Self::sounds`]: активация уровня (`sub_420A50`) читает их уже после полной загрузки.
    pub(in crate::level::scene) sound_placements: Vec<crate::data::level::document::SoundPlacement>,
    /// Те же источники в работе: зацикленные голоса и сроки случайных. Заводит [`GameScene::activate_level_sounds`] ≙ `sub_420A50`,
    /// тикает [`GpuScene::tick`] ≙ `sub_4210E0` (`PoLGameLevel` слот 3).
    pub(in crate::level::scene) sounds: LevelSounds,
}
