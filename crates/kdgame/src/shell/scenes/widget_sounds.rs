//! Звуки виджетов меню: отображение мыши на звук и проигрыватель.

use super::*;

// Звуки кнопок меню ≙ WidgetSoundMgr.
//
// * Ctor кнопки `sub_48AF60` кладёт три звука через `sub_4BD680`: слот 0 = `button_sound_normal`, 2
//   = `button_sound_selected`, 1 = `button_sound_pushed` {ДИЗ 0x48AF60} (порядок картинок
//   `sub_4BD660`); `static` (`sub_48BA10`) — один `static_sound_click`.
// * Менеджер — синглтон `dword_70D8D8` с ОДНИМ `Player` {ДИЗ 0x48C830}: vt[1] = `sub_48CE90`
//   (играть блок .seng по имени через Muffle `createEmitter`, слот +12), vt[2] = `sub_48D110` (стоп
//   без фейда).
// * Мышиный обработчик кнопки {ДИЗ 0x4BD3E0, три ветки целиком}: A — указатель над кнопкой при
//   `Normal` → **selected** БЕЗ проверки кнопки мыши (вход с зажатой звучит и selected, и pushed);
//   B — кнопка зажата и ещё не `Pushed` → **pushed**; C — клик при `Pushed` → **normal**, переход в
//   `Selected` и ЗАПУСК действия (слот 7 → слот 12 ребёнка).
// * Уход курсора `sub_4BD5F0` {ДИЗ}: был `Pushed` → **normal**, затем `Normal`; был `Selected` →
//   молча в `Normal`.
// * `Disabled` молчит (`sub_4BD3E0` выходит по `this[93] != 0` до веток); пустая колонка — слот
//   NULL, не звучит (проверка в плеере).

/// Три звуковых слота кнопки ≙ `Button+0x50/+0x54/+0x58`. Индексация по [`ButtonState`](crate::logic::interface::ButtonState) (normal=0/pushed=1/selected=2), НЕ по порядку колонок листа.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WidgetSounds {
    pub normal: String,
    pub pushed: String,
    pub selected: String,
}

impl WidgetSounds {
    /// Из колонок проекции (`WidgetKind::Button::sounds`, порядок normal/selected/pushed).
    pub(crate) fn from_columns(columns: &[String; 3]) -> Self {
        Self {
            normal: columns[0].clone(),
            selected: columns[1].clone(),
            pushed: columns[2].clone(),
        }
    }
}

/// Какие звуки играет одно событие мыши над кнопкой ≙ веткам A/B `sub_4BD3E0` и уходу `sub_4BD5F0` (см. таблицу выше). Возвращает имена блоков .seng в порядке веток: вход с зажатой кнопкой звучит как `selected`, затем `pushed`.
pub(crate) fn widget_mouse_sounds(
    sounds: &WidgetSounds,
    previous: HotspotState,
    inside: bool,
    down: bool,
) -> Vec<&str> {
    let fallback = crate::core::config::registry_flag(crate::core::config::HOVER_SOUNDS_KEY);
    widget_mouse_sounds_with(sounds, previous, inside, down, fallback)
}

/// Блок `interface.seng`, который играет наведение на кнопку, у которой данные своего звука наведения не несут, когда включён ключ порта [`HOVER_SOUNDS_KEY`](crate::core::config::HOVER_SOUNDS_KEY). Тот же блок и тот же путь (`widget_mouse_sounds` → `WidgetSoundPlayer::play`), каким журнал на J озвучивает вход курсора на свои кнопки (`JournalScreen.txt`, колонка `button_sound_selected`). {ДАН}
pub(crate) const HOVER_FALLBACK_BLOCK: &str = "journal_button_selected";

/// [`widget_mouse_sounds`] с явным флагом «звук наведения для кнопок без своего» (ключ порта, у оригинала такого нет). Данные кнопки главнее: если `button_sound_selected` задан, играет он.
pub(crate) fn widget_mouse_sounds_with(
    sounds: &WidgetSounds,
    previous: HotspotState,
    inside: bool,
    down: bool,
    hover_fallback: bool,
) -> Vec<&str> {
    let mut names = Vec::new();
    if previous == HotspotState::Disabled {
        return names;
    }
    if !inside {
        // Уход курсора {ДИЗ 0x4BD5F0}: из `Pushed` — normal, из `Selected` — молча.
        if previous == HotspotState::Pressed && !sounds.normal.is_empty() {
            names.push(sounds.normal.as_str());
        }
        return names;
    }
    // Ветка A {ДИЗ 0x4BD3E0}: без проверки кнопки мыши.
    if previous == HotspotState::Normal {
        if !sounds.selected.is_empty() {
            names.push(sounds.selected.as_str());
        } else if hover_fallback {
            names.push(HOVER_FALLBACK_BLOCK);
        }
    }
    // Ветка B: только на входе в `Pushed`.
    if down && previous != HotspotState::Pressed && !sounds.pushed.is_empty() {
        names.push(sounds.pushed.as_str());
    }
    names
}

/// Звук клика ≙ ветке C `sub_4BD3E0`: клик после нажатия играет слот **normal** — «нормальное» состояние и есть звук отпускания. Отпускание мимо кнопки молчит: событие клика доставляется только той кнопке, которую жали.
pub(crate) fn widget_release_sound(sounds: &WidgetSounds, clicked: bool) -> Option<&str> {
    (clicked && !sounds.normal.is_empty()).then_some(sounds.normal.as_str())
}

/// Длина диагностического хвоста `WidgetSoundPlayer::played_log` — тот же лимит, что у `SoundBridge::ui_log`.
pub(super) const WIDGET_SOUND_LOG_LIMIT: usize = 32;

/// ≙ `WidgetSoundMgr::Player` (общий игрок синглтона `dword_70D8D8` {ДИЗ 0x48C830}): играть блок `.seng` по имени — vt\[1\] `sub_48CE90` (Muffle `createEmitter`, слот +12). (vt\[2\] `sub_48D110` — стоп без фейда — вызова в порте не имеет: у оригинала общий игрок не останавливается при смене форм, и стопа на этих краях тоже нет.) Голоса 2D: блоки interface.seng несут `no3D`, позиция не задаётся. Эмиттер паркуется до конца голоса (у оригинала ссылку бросают сразу после `play()`, у muffle эмиттер владеет голосом — приём `SoundBridge::play_ui_oneshot`). Отсутствующий wav — промах в логе внутри muffle (`file not found`) и `None`: не падение, `console.wav` в поставке нет. Журнал имён ведётся и без звуковой системы — безголовые тесты меряют его, а не звук.
#[derive(Default)]
pub(crate) struct WidgetSoundPlayer {
    pub(super) parked: Vec<muffle::Emitter>,
    pub(super) played: Vec<String>,
}

impl WidgetSoundPlayer {
    /// vt\[1\] `sub_48CE90`: играть блок по имени. Пустое имя — пустая колонка, молчим.
    pub(crate) fn play(&mut self, name: &str) {
        if name.is_empty() {
            return;
        }
        self.play_parked(|sound| {
            sound.create_emitter(name).map(|mut emitter| {
                emitter.play();
                emitter
            })
        });
        self.log_played(name);
    }

    /// ≙ `WidgetSoundMgr::Sample` (ctor `sub_48C5C0`, вызов `sub_48CAC0(файл, "COMMON", 1.0f)` из читателя амбиента `sub_478110` {ДИЗ 0x478222..0x478245}): сэмпл амбиента — это ПАРА (файл, блок `COMMON` из `interface.seng`). Блок несёт свойства голоса (`no3D`), файл — сам звук; в порте эта пара — [`muffle::Sound::create_emitter_variant`] с блоком `COMMON` и файлом-вариантом. Эмиттер паркуется до конца голоса, как у остальных.
    pub(crate) fn play_ambient(&mut self, file: &str) {
        if file.is_empty() {
            return;
        }
        self.play_parked(|sound| {
            sound
                .create_emitter_variant(AMBIENT_BLOCK, file)
                .map(|mut emitter| {
                    emitter.play();
                    emitter
                })
        });
        self.log_played(file);
    }

    /// Общий хвост `play`/`play_ambient`: завести голос, если звук поднят, и припарковать эмиттер до конца голоса.
    pub(super) fn play_parked(
        &mut self,
        spawn: impl FnOnce(&mut muffle::Sound) -> Option<muffle::Emitter>,
    ) {
        self.parked.retain(muffle::Emitter::is_playing);
        if let Some(emitter) = crate::sound_with(spawn).flatten() {
            self.parked.push(emitter);
        }
    }

    pub(super) fn log_played(&mut self, name: &str) {
        if self.played.len() == WIDGET_SOUND_LOG_LIMIT {
            self.played.remove(0);
        }
        self.played.push(name.to_owned());
    }

    /// Последние сыгранные имена блоков в порядке запуска — диагностический шов.
    pub(crate) fn played_log(&self) -> &[String] {
        &self.played
    }
}
