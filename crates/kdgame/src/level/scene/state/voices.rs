use crate::level::scene::*;

/// Озвучка: память голосов видимости, состояние голосов выстрела, схемы и логические звуки.
pub(in crate::level::scene) struct Voices {
    /// Память `StrategyDetail::VisSndPlayer` (композит `sub_57EBA0` строит его по `sub_57F3B0` на КАЖДОЕ тело со схемой звука): карта «уже отреагированных» номеров (`+16`, чистится `sub_583BC0`) и максимум видимой опасности (`+8`). Ключ — номер тела-НАБЛЮДАТЕЛЯ; запись умирает вместе с телом (наблюдатель висит на сущности), порт вычищает записи исчезнувших тел в [`GameScene::observe_squad_sight`]. Обработчик — [`GameScene::vis_snd_player_notices`].
    pub(in crate::level::scene) vis_memory: std::collections::BTreeMap<usize, VisVoiceMemory>,
    /// Состояние `StrategyDetail::ShootSndPlayer` (тот же композит): флаги `+8` (бит 3 «снова та же цель», бит 2 «взрыв лёг на записанную цель»), записанная цель `+16`, счётчик промахов `+12` (ветка `sub_583B20`: три ПОДРЯД завершённых выстрела по одной цели без попадания → «critical miss»). Ключ — номер тела-СТРЕЛКА; обработчики — `GameScene::shoot_snd_player_*`.
    pub(in crate::level::scene) shoot_state: std::collections::BTreeMap<usize, ShootVoiceState>,
    /// `Scripts/species/sounds.txt` — звуковые схемы персонажей (`sub_448F40`); пустая таблица — без голоса.
    pub(in crate::level::scene) schemes: sound::SoundSchemes,
    /// `Scripts/Logic/logic_sounds.txt` ≙ cue-таблица `SndPlayerImp` (`sub_558100` → `sub_558BF0`; ленивая инициализация: флаг `dword_70FEE8`, читатель `sub_557790`).
    /// Пустая — молчат перетаскивание, отказ покупки, продажа, levelup, журнал.
    pub(in crate::level::scene) logic_sounds: crate::logic::logic_sounds::LogicSounds,
    /// Состояние СВОЕГО генератора болтовни `random sound`: оригинал крутит общий `rand()`, а общий генератор мира порт не трогает на каждый кадр (бросок тика идёт каждый кадр и сдвинул бы все остальные броски).
    pub(in crate::level::scene) chatter_rng: crate::logic::rng::CrtRand,
    /// Пулы `random sound` по схемам (нижний регистр): имена из ячейки `2d:` и период после `=`; `None` — у схемы строки нет. Заполняется лениво.
    pub(in crate::level::scene) chatter_pools:
        std::collections::BTreeMap<String, Option<(Vec<String>, f32)>>,
    /// Реплики видимости («замечен враг», «treatment», «pretty girl»), ждущие очереди: `(тело, строка)`. {ВЫВ} факт владельца: оригинал не говорит разом, а по очереди в случайном порядке; механизм в коде не найден (`sub_583BF0` → `sub_547660` → `sub_445B40` → `sub_444510` звучит сразу, очередь `sub_449DA0` берёт лишь события `19`..`22`). Выбирает и играет [`GameScene::pump_sighting_voices`].
    pub(in crate::level::scene) pending_sightings:
        std::collections::VecDeque<(usize, sound::VoiceLine)>,
}

impl Voices {
    /// Первая встреча наблюдателя с сущностью: номер вставляется в карту «уже отреагированных» (`+16`) ДО остального; `true` — номер новый, `false` — повтор (молчит).
    pub(in crate::level::scene) fn first_sighting(
        &mut self,
        observer: usize,
        entity: usize,
    ) -> bool {
        self.vis_memory
            .entry(observer)
            .or_default()
            .seen
            .insert(entity)
    }

    /// Реплика на встречу с ВРАГОМ по сумме опасности `danger` видимых врагов: не выросла против записанного максимума (`+8`) — «enemy sighted», иначе максимум растёт и звучит `treatment low/med/high` ([`sound::treatment_subkey`]).
    /// Запись наблюдателя заводит [`Self::first_sighting`] — вызывать только после неё.
    pub(in crate::level::scene) fn enemy_sighted_voice(
        &mut self,
        observer: usize,
        danger: i32,
    ) -> sound::VoiceLine {
        let memory = self
            .vis_memory
            .get_mut(&observer)
            .expect("entry inserted above");
        if danger <= memory.max_danger {
            two_d_voice(sound::EVENT_ENEMY_SIGHTED)
        } else {
            memory.max_danger = danger;
            sound::VoiceLine {
                row: sound::EVENT_TREATMENT,
                subkey: sound::treatment_subkey(danger),
                flat: true,
            }
        }
    }

    /// Старт активности СТРЕЛЬБЫ: `ActivityStatusSender` (`sub_5C1130`) шлёт код `43` с грузом `{0}`, и `sub_583B20` кладёт в флаги слово `1` — биты «снова та же цель» и «попал» гаснут ДО выстрела. Без этого бит «попал» прошлой очереди переживал бы все следующие и счётчик промахов не рос бы никогда. Цель и счётчик остаются.
    pub(in crate::level::scene) fn begin_shot(&mut self, shooter: usize) {
        let state = self.shoot_state.entry(shooter).or_default();
        state.same_target = false;
        state.hit_target = false;
    }

    /// Выстрел в ТОЧКУ: груз события `6` несёт цель `0` (`sub_5B71F0` имени цели не даёт) — ветка «иная цель» `sub_5833B0`: биты гаснут, счётчик промахов обнуляется, записанная цель `0`.
    pub(in crate::level::scene) fn record_shot_at_point(&mut self, shooter: usize) {
        let state = self.shoot_state.entry(shooter).or_default();
        state.same_target = false;
        state.hit_target = false;
        state.miss_streak = 0;
        state.target = None;
    }

    /// Выстрел произведён: стрелявший ведёт запись цели — та же цель ставит бит «снова та же», иная чистит биты «снова»/«попал» и перезаписывает цель. Первая записанная цель — та же ветка «иная цель».
    pub(in crate::level::scene) fn record_shot_target(&mut self, shooter: usize, target: usize) {
        let state = self.shoot_state.entry(shooter).or_default();
        if state.target == Some(target) {
            state.same_target = true;
        } else {
            state.same_target = false;
            state.hit_target = false;
            state.target = Some(target);
        }
    }

    /// Взрыв выстрела лёг на записанную цель стрелявшего — ставит бит «попал».
    pub(in crate::level::scene) fn record_explosion_hit(
        &mut self,
        shooter: usize,
        hit_target: Option<usize>,
    ) {
        let mark_hit = hit_target.is_some_and(|target| {
            self.shoot_state
                .get(&shooter)
                .is_some_and(|state| state.target == Some(target))
        });
        if let Some(state) = self.shoot_state.get_mut(&shooter) {
            if mark_hit {
                state.hit_target = true;
            }
        }
    }

    /// Завершённый выстрел: при бите «снова та же цель» и без «попал» счётчик промахов растёт, иначе сбрасывается; `true` — третий подряд (счётчик сброшен, звучит «critical miss»).
    pub(in crate::level::scene) fn finish_shot(&mut self, shooter: usize) -> bool {
        let Some(state) = self.shoot_state.get_mut(&shooter) else {
            return false;
        };
        if state.same_target && !state.hit_target {
            state.miss_streak += 1;
        } else {
            state.miss_streak = 0;
        }
        if state.miss_streak == 3 {
            state.miss_streak = 0;
            return true;
        }
        false
    }

    /// Старт не-стрелковой активности гасит биты «снова та же цель»/«попал» и счётчик промахов.
    pub(in crate::level::scene) fn reset_shoot_flags(&mut self, body: usize) {
        if let Some(state) = self.shoot_state.get_mut(&body) {
            state.same_target = false;
            state.hit_target = false;
            state.miss_streak = 0;
        }
    }
}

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
