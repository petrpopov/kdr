//! Звук: звуки уровня и музыкальная тема.

use crate::level::scene::*;

impl GameScene {
    /// **U8** ≙ `sub_420A50` (`0x420A50`), `PoLGameLevel` слот 4 — активация уровня в той
    /// части, что касается звука: зацикленные источники карты заводятся и начинают звучать,
    /// случайным разбрасываются сроки первого проигрывания.
    ///
    /// Часы берутся те же, что у оригинала: `[ДИЗ 0x420C74]` `movss xmm0, [0x70d960]` — это
    /// [`Self::clock_seconds`], на входе в уровень ещё нулевые.
    ///
    /// ⛔ Стоит в самом конце загрузки не для красоты: и выбор имени зацикленному
    /// (`sub_438560`), и разброс старта (`sub_4FAB30`) тратят общий `rand()`
    /// ([`crate::logic::rng`]), из которого до этого черпала расстановка. У оригинала порядок
    /// такой же — активация это шаг 4 `sub_402990`, а загрузка целиком шаг 1.
    pub(in crate::level::scene) fn activate_level_sounds(&mut self) {
        let placements = std::mem::take(&mut self.sound_placements);
        self.sounds = LevelSounds::activate(&placements, self.clock_seconds);
        self.sound_placements = placements;
    }

    /// ≙ `sub_50E4C0` (инициализация логики читает `Themes.txt` и
    /// `system.sound.themes`) + `sub_50E370` (событие 1 входа на уровень подписывает
    /// `EnemyMusicChanger` и НЕМЕДЛЕННО стартует тему, `sub_558AE0` → `sub_558C60`).
    /// Зовётся из [`Self::load`] рядом с [`Self::activate_level_sounds`] — тоже «старт
    /// звука уровня», после расстановки и пересчёта боевого режима.
    ///
    /// Ключ таблицы — имя карты, при промахе номер эпизода (`sub_558B90`). Заодно здесь
    /// `game.sound.musicvol` доезжает до группы 1 muffle — слот +40 с `vol*0.01`
    /// (`[ДИЗ 0x480C74]`); в оригинале то же значение подаётся на старте (`sub_402650`)
    /// и из меню.
    pub(in crate::level::scene) fn start_level_music(&mut self) {
        // Слот 7 таблицы `off_7035F8` = `system.sound.themes` (`[ДАН]` дамп таблицы);
        // 0 гасит музыку целиком (байт `ThemesManager+8`).
        let disabled = self.system_config.get_int("system.sound.themes") == Some(0);
        let table = match std::fs::read(self.assets.asset("Scripts/ThemesManager/Themes.txt")) {
            Ok(bytes) => crate::logic::music::ThemeTable::parse(&bytes),
            Err(error) => {
                eprintln!(
                    "kdr level {}: no Themes.txt ({error}); the level runs silent",
                    self.level_name
                );
                crate::logic::music::ThemeTable::default()
            }
        };
        let episode =
            crate::logic::campaign::peek(crate::logic::campaign::Campaign::episode).unwrap_or(0);
        if let Some(cue) = self
            .music
            .enter_level(table, &self.level_name, episode, disabled)
        {
            self.play_theme_cue(&cue);
        }
        // Громкости всех четырёх групп из реестра: `sub_402650` применяет их слотом +40
        // с `vol*0.01` (`[ДИЗ 0x480C74]`) — music→1, voices→2, effects→3, ambient→5.
        crate::logic::sound::apply_registry_volumes(&self.system_config);
    }

    /// Отдать запрос темы звуковому движку. Без устройства `Sound::with` = `None` —
    /// тихий пропуск, тот же режим, в котором живут все остальные мосты сцены.
    pub(in crate::level::scene) fn play_theme_cue(&mut self, cue: &crate::logic::music::ThemeCue) {
        // Одна строка на фактическую смену темы — чтобы сеанс владельца мерил
        // решение плеера, а не ухо (ступень, суммарная опасность видимых врагов, боевой
        // режим; слова владельца 2026-09-07: «не было перехода даже при 6 врагах»).
        eprintln!(
            "kdr music: ступень {} ({}) -- боевой={}, опасность видимых={}",
            cue.index,
            cue.file,
            self.combat_mode,
            self.effective_seen_danger()
        );
        muffle::Sound::with(|sound| {
            sound.play_theme_variant(crate::logic::music::THEME_GROUP, &cue.file);
        });
    }

    /// Плёнка сюжетного ролика доиграла (или пропущена) — вернуть тему уровня.
    /// Пара к [`MusicDirector::film_cut_theme`], вызванному в [`Self::play_movie`]; без
    /// уровня/themes темы и не было — `None`, тихий пропуск.
    pub(in crate::level::scene) fn resume_level_theme(&mut self) {
        if let Some(cue) = self.music.resume_after_film() {
            self.play_theme_cue(&cue);
        }
    }

    /// Источники звука карты в работе — диагностический и тестовый шов.
    #[must_use]
    pub fn level_sounds(&self) -> &LevelSounds {
        &self.sounds
    }

    /// Разобранные записи источников звука карты, в порядке архива.
    #[must_use]
    pub fn sound_placements(&self) -> &[crate::level::document::SoundPlacement] {
        &self.sound_placements
    }
}
