//! Звук: звуки уровня и музыкальная тема.

use crate::level::scene::*;

impl GameScene {
    /// ≙ `sub_420A50` (`0x420A50`), `PoLGameLevel` слот 4 — активация уровня в части звука: зацикленные источники карты заводятся и начинают звучать, случайным разбрасываются сроки первого проигрывания. Часы те же, что у оригинала: `{ДИЗ 0x420C74}` `movss xmm0, [0x70d960]` — это [`World::clock_seconds`], на входе в уровень ещё нулевые.
    /// ⛔ Стоит в самом конце загрузки не для красоты: и выбор имени зацикленному (`sub_438560`), и разброс старта (`sub_4FAB30`) тратят общий `rand()` ([`crate::logic::rng`]), из которого до этого черпала расстановка. У оригинала порядок тот же: активация — шаг 4 `sub_402990`, загрузка целиком — шаг 1.
    pub(in crate::level::scene) fn activate_level_sounds(&mut self) {
        let placements = std::mem::take(&mut self.audio.sound_placements);
        self.audio.sounds = LevelSounds::activate(&placements, self.world.clock_seconds);
        self.audio.sound_placements = placements;
    }

    /// ≙ `sub_50E4C0` (инициализация логики читает `Themes.txt` и `system.sound.themes`) + `sub_50E370` (событие 1 входа подписывает `EnemyMusicChanger` и НЕМЕДЛЕННО стартует тему, `sub_558AE0` → `sub_558C60`). Зовётся из [`Self::load`] рядом с [`Self::activate_level_sounds`], после расстановки и пересчёта боевого режима.
    /// Ключ таблицы — имя карты, при промахе номер эпизода (`sub_558B90`). Заодно `game.audio.sound.musicvol` доезжает до группы 1 muffle — слот +40 с `vol*0.01` (`{ДИЗ 0x480C74}`); оригинал подаёт то же значение на старте (`sub_402650`) и из меню.
    pub(in crate::level::scene) fn start_level_music(&mut self) {
        // Тема и громкости групп пишутся в процессный `muffle::Sound`: тест, поднявший звук рядом, не должен видеть эту запись.
        #[cfg(test)]
        let _audio = crate::test_support::audio_singleton();
        // Слот 7 таблицы `off_7035F8` = `system.sound.themes` (`{ДАН}` дамп таблицы); 0 гасит музыку целиком (байт `ThemesManager+8`).
        let disabled = self.level.system_config.get_int("system.sound.themes") == Some(0);
        let table = match std::fs::read(self.level.assets.asset("Scripts/ThemesManager/Themes.txt"))
        {
            Ok(bytes) => crate::logic::music::ThemeTable::parse(&bytes),
            Err(error) => {
                eprintln!(
                    "kdrport level {}: no Themes.txt ({error}); the level runs silent",
                    self.level.name
                );
                crate::logic::music::ThemeTable::default()
            }
        };
        let episode =
            crate::logic::campaign::peek(crate::logic::campaign::Campaign::episode).unwrap_or(0);
        if let Some(cue) = self
            .audio
            .music
            .enter_level(table, &self.level.name, episode, disabled)
        {
            self.play_theme_cue(&cue);
        }
        // Первый ход игрока уже начался (sentinel-кадр `pump_turn_ring` выше), а `enter_level` стёр счётчик опасности вместе с его окном хода: у оригинала подписка (`sub_50E370`, событие 1) стоит РАНЬШЕ первого кадра кольца, так что старт хода до changer'а доходит. Без повтора бой первого хода (на freezone — весь бой с Лорис) шёл при ступени 1 {ВЫВ}.
        if self.player_side_has_the_turn() {
            self.audio.music.on_player_turn_start();
        }
        // Громкости всех четырёх групп из реестра: `sub_402650` применяет их слотом +40 с `vol*0.01` (`{ДИЗ 0x480C74}`) — music→1, voices→2, effects→3, ambient→5.
        crate::logic::sound::apply_registry_volumes(&self.level.system_config);
    }

    /// Выключатель `system.sound.themes` сменился посреди уровня: погасить играющую тему или запустить тему текущей ступени.
    pub(in crate::level::scene) fn apply_themes_switch(&mut self, disabled: bool) {
        match self.audio.music.set_disabled(disabled) {
            crate::logic::music::ThemeSwitch::Unchanged => {}
            crate::logic::music::ThemeSwitch::Stop => {
                let _ = crate::sound_with(|sound| sound.stop_theme());
            }
            crate::logic::music::ThemeSwitch::Start(cue) => self.play_theme_cue(&cue),
        }
    }

    /// Отдать запрос темы звуковому движку. Без устройства `Sound::with` = `None` — тихий пропуск, как у остальных мостов сцены.
    pub(in crate::level::scene) fn play_theme_cue(&mut self, cue: &crate::logic::music::ThemeCue) {
        // Одна строка на фактическую смену темы: сеанс меряет решение плеера (ступень, суммарная опасность видимых врагов, боевой режим), а не ухо.
        eprintln!(
            "kdrport music: ступень {} ({}) -- боевой={}, опасность видимых={}",
            cue.index,
            cue.file,
            self.world.combat.current,
            self.effective_seen_danger()
        );
        crate::sound_with(|sound| {
            sound.play_theme_variant(crate::logic::music::THEME_GROUP, &cue.file);
        });
    }

    /// Плёнка сюжетного ролика доиграла (или пропущена) — вернуть тему уровня. Пара к [`MusicDirector::film_cut_theme`](crate::logic::music::MusicDirector::film_cut_theme) из `Self::play_movie`; нет уровня/themes — темы и не было, `None`, тихий пропуск.
    pub(in crate::level::scene) fn resume_level_theme(&mut self) {
        if let Some(cue) = self.audio.music.resume_after_film() {
            self.play_theme_cue(&cue);
        }
    }

    /// Источники звука карты в работе — диагностический и тестовый шов.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn level_sounds(&self) -> &LevelSounds {
        &self.audio.sounds
    }

    /// Разобранные записи источников звука карты, в порядке архива.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn sound_placements(&self) -> &[crate::data::level::document::SoundPlacement] {
        &self.audio.sound_placements
    }
}
