//! Отладочные доступы: бой, броски, разрушения, взлом.

use crate::level::scene::*;

impl GameScene {
    /// Диагностический шов: модели лежащих предметов, нарисованные ЭТИМ кадром.
    /// Строит ТОТ ЖЕ список, что уходит в рендер ([`Self::scattered_item_frame`]), тем же
    /// приёмом «шов строит кадр», что у [`Self::debug_interface_picture_keys`]:
    /// проверка мерит нарисованный слой, а не реестр.
    pub fn debug_scattered_items(&mut self) -> Vec<crate::level::gpu::ScatteredItemDraw> {
        self.scattered_item_frame().1
    }

    /// Тот же кадр целиком — виды вместе со списком, как их принимает
    /// [`super::gpu::GpuLevel::set_scattered_items`]. Оффскрин-прогон проверяет им всю цепочку
    /// до нарисованного кадра ([`super::gpu::GpuLevel::scattered_item_stats`]).
    pub fn debug_scattered_frame(
        &mut self,
    ) -> (
        Vec<std::sync::Arc<crate::level::gpu::ScatteredItemKind>>,
        Vec<crate::level::gpu::ScatteredItemDraw>,
    ) {
        self.scattered_item_frame()
    }

    /// Test/capture seam: the pixel size of a loaded interface picture, or `None` if the resources
    /// carry none under that logical name.
    ///
    /// Size rather than a bare `bool` on purpose: [`Self::ensure_picture`] inserts a `1×1`
    /// transparent stand-in for a path it could NOT load, so «есть запись» and «картинка
    /// действительно открылась» are different questions, and a test that asked the first would pass
    /// on a missing file.
    /// **V1c** test/capture seam: номера тел в том порядке, в каком панель рисует свои строки.
    ///
    /// Отдаёт тот же [`Self::squad_panel_order`], что индексирует цифровой ряд, — и в этом весь
    /// смысл крючка: тест обязан уметь спросить «кто ПЕРВАЯ строка» и сравнить с тем, кого выделила
    /// клавиша `1`.
    #[must_use]
    pub fn debug_hud_monitor_bodies(&self) -> Vec<usize> {
        self.squad_panel_order()
    }

    /// **V1b** test/capture seam: кого сейчас спрашивают окном «Взять %s в команду?», если
    /// оно поднято. `None` — окна нет.
    #[must_use]
    pub fn debug_recruit_question(&self) -> Option<&str> {
        self.recruit_question
            .as_ref()
            .map(|pending| pending.sys_id.as_str())
    }

    /// **п.30 аудита (§D)** test/capture seam: кого сейчас спрашивают окном «уволить
    /// %s?» ([`Self::dismiss_question`]), если оно поднято. `None` — окна нет.
    #[must_use]
    pub fn debug_dismiss_question(&self) -> Option<&str> {
        self.dismiss_question
            .as_ref()
            .map(|pending| pending.sys_id.as_str())
    }

    #[must_use]
    pub fn debug_picture_size(&self, logical: &str) -> Option<(u32, u32)> {
        self.ui_resources
            .picture(logical)
            .map(|image| (image.width, image.height))
    }

    /// Тестовый шов: реплики очереди отряда в порядке запуска
    /// ([`crate::logic::sound::SoundBridge::voice_log`]). Проверять их иначе нечем — на безголовой
    /// машине звука нет вовсе, а слухом порядок ловит только владелец.
    #[must_use]
    pub fn debug_voice_log(&self) -> &[String] {
        self.sound.voice_log()
    }

    /// **W1** тестовый шов: UI-cue (`logic_sounds.txt`) в порядке эмитирования
    /// ([`crate::logic::sound::SoundBridge::ui_log`]) — перетаскивание, отказ покупки, продажа,
    /// levelup, журнал. Тот же договор, что у [`Self::debug_voice_log`].
    #[must_use]
    pub fn debug_ui_cue_log(&self) -> &[String] {
        self.sound.ui_log()
    }

    /// M13 (P1-16) test/capture seam: run [`Self::active_shot`] to completion right now, jumping the
    /// level clock forward to each animation deadline instead of waiting for real frames.
    ///
    /// A headless test has no frame loop, and the whole point of this milestone is that a shot no
    /// longer finishes inside [`Self::fire_between`]. Bounded rather than `while`, so a machine that
    /// somehow cannot finish fails the test instead of hanging it.
    ///
    /// Returns **every clip request the shot made**, in order -- the same
    /// `(index, action)` pairs [`Self::take_shot_action`] hands the renderer frame by frame. That is
    /// the only way a test without a window can see the thing this whole milestone exists for.
    pub fn debug_finish_shot(&mut self) -> Vec<(usize, Action)> {
        let dt = 1.0 / 30.0;
        let mut played = Vec::new();
        for _ in 0..4096 {
            let Some(shot) = self.active_shot.as_ref() else {
                break;
            };
            let deadline = shot.activity.deadline();
            self.clock_seconds = self.clock_seconds.max(deadline) + dt;
            self.advance_active_shot(dt);
            // Возврат — прежняя пара `(index, action)`: вариант клипа остаётся внутри заказа
            // тестам же важен КОД анимации.
            if let Some((index, action, _clip)) = self.take_shot_action() {
                played.push((index, action));
            }
        }
        played
    }

    /// test/capture seam: run every [`ActiveThrow`] to its DETONATION, jumping the
    /// level clock past each animation deadline and each flight duration the way a real frame
    /// loop would ([`Self::debug_finish_shot`]'s twin).
    ///
    /// Returns every clip request the throws made, in order — the
    /// `(index, action)` pairs [`Self::take_throw_action`] hands the renderer. A bounded loop,
    /// so a throw that can never finish fails the test instead of hanging it.
    pub fn debug_finish_throw(&mut self) -> Vec<(usize, Action)> {
        let dt = 1.0 / 30.0;
        let mut played = Vec::new();
        for _ in 0..4096 {
            if self.active_throws.is_empty() {
                break;
            }
            let next = self
                .active_throws
                .iter()
                .map(|throw| {
                    throw
                        .detonate_at
                        .unwrap_or_else(|| throw.activity.deadline())
                })
                .fold(self.clock_seconds, f32::max);
            self.clock_seconds = next + dt;
            self.advance_active_throw(dt);
            // Тот же срез, что у [`Self::debug_finish_shot`]: наружу — пара, вариант внутри
            // заказа.
            if let Some((index, action, _clip)) = self.take_throw_action() {
                played.push((index, action));
            }
        }
        played
    }

    /// Test seam: is a grenade flying right now, and where is its detonation due?
    #[must_use]
    pub fn debug_active_throw(&self) -> Option<(usize, f32)> {
        self.active_throws
            .first()
            .map(|throw| (throw.thrower, throw.detonate_at.unwrap_or(f32::MAX)))
    }

    /// Test seam: где рвалась последняя граната (см. поле [`Self::debug_last_blast`]).
    #[must_use]
    pub fn debug_last_blast_point(&self) -> Option<[f32; 3]> {
        self.debug_last_blast
    }

    /// P7 test seam: сколько раз first-ветка подбора отклонения (
    /// `sub_5BDF90`) крутила жребий направления. Приёмка контракта `sub_5BA230`+0x38: очередь
    /// из N пуль с промахами насчитывает ровно один подбор, как бы много пуль ни успело
    /// прилететь к началу следующей.
    #[must_use]
    pub fn debug_scatter_picks(&self) -> usize {
        self.scatter_picks
    }

    /// Глазная доводка 10.09: полилиния полёта последней гранаты.
    #[must_use]
    pub fn debug_last_flight(&self) -> Option<&crate::logic::grenade::Flight> {
        self.debug_last_flight.as_ref()
    }

    /// M13 (P1-16) test seam: how many clips the `(stance, class, action)` cell of `body` resolved.
    ///
    /// Exists so a test can tell "the port never asked for the shot animation" from "the shipped
    /// data has no shot animation for this body", which is the one distinction
    /// `docs/06-spec-driven-porting.md` insists on not guessing at.
    #[must_use]
    pub fn debug_action_clip_count(&self, body: usize, action: Action) -> usize {
        let Some(pools) = self.body_pools(body) else {
            return 0;
        };
        let stance = self
            .try_body(body)
            .map_or(movepoints::Stance::SimpleStand, |placement| {
                placement.stance
            });
        let block = pools.for_stance(stance);
        match action {
            Action::Shoot => block.shoot.len(),
            Action::ShootRecoil => block.shoot_recoil.len(),
            Action::Walk => block.walk.len(),
            Action::Run => block.run.len(),
            Action::Turn => block.turn.len(),
            Action::Lazy => block.lazy.len(),
            _ => block.stay.len(),
        }
    }

    /// M13 (P1-16) test/capture seam: is a shot playing out right now?
    #[must_use]
    pub fn debug_shot_playing(&self) -> bool {
        self.active_shot.is_some()
    }

    /// test/capture hook: fires exactly the way the key does.
    pub fn debug_fire_at_cursor(&mut self) -> bool {
        self.fire_at_cursor()
    }

    /// `R4d` test/capture seam: начать НАСТОЯЩИЙ выстрел одного тела по другому
    /// ([`Self::fire_between`]) — та же дверь, в которую заходят и клавиша, и ИИ, без выделения,
    /// курсора и подбора цели.
    ///
    /// Существует по той же причине, что [`Self::debug_kill_body`]: проверке, которой нужен ДЛИННЫЙ
    /// клип на настоящих кадрах (`Shoot`/`ShootRecoil` — единственные такие у порта), иначе
    /// пришлось бы воспроизводить весь путь наведения, а он к делу не относится.
    pub fn debug_fire_between(&mut self, shooter: usize, target: usize) -> bool {
        self.fire_between(shooter, target)
    }

    /// test/capture seam: выстрел В ТОЧКУ ([`Self::shoot_at_point`] ≙
    /// `sub_5B71F0`) — «исход 4» (пуля ловится мешом объекта) проверяется именно на нём:
    /// точка за стеклом, тело не нужно.
    pub fn debug_shoot_at_point(&mut self, shooter: usize, aim: [f32; 3]) -> bool {
        self.shoot_at_point(shooter, aim)
    }

    /// Test seam: подвинуть часы сцены на `dt` и сделать ОДИН шаг полёта
    /// осколков/обломков ([`Self::advance_destruction`] ≙ `sub_4D1570`/`sub_4EF230`) — то,
    /// что [`Self::tick`] делает каждый кадр, для тестов без окна.
    pub fn debug_advance_destruction(&mut self, dt: f32) {
        self.clock_seconds += dt;
        self.advance_destruction(dt);
    }

    /// Test seam: волна обломков ctor `sub_4EE760` по СВОИМ aabb/hitpoint,
    /// без разрушения объекта — точечные проверки формул масштаба/скоростей/углов и
    /// расхода RNG за обломок.
    #[must_use]
    pub fn debug_spawn_debris_flight(
        &mut self,
        crush: objects::CrushType,
        at: [f32; 3],
        aabb: ([f32; 3], [f32; 3]),
        hitpoint: Option<[f32; 3]>,
    ) -> usize {
        self.spawn_debris_flight(crush, at, Some(aabb), hitpoint, "debris_test")
    }

    /// Test seam: сколько осколков стекла живо и их кадровые матрицы —
    /// движение меряется по трансляции матрицы (сама геометрия — в дроу слепка).
    #[must_use]
    pub fn debug_shard_pushes(&self) -> Vec<(usize, [f32; 16])> {
        self.shard_pushes()
    }

    /// P1-18 test/capture seam: what the pull running right now is aimed at.
    ///
    /// Exists because "a shot happened" and "a shot at a POINT happened" are two different claims,
    /// and only the second one is what `sub_5B71F0` adds. A turn-long test cannot tell them apart
    /// from outside without this.
    #[must_use]
    pub fn debug_shot_target(&self) -> Option<ShootTarget> {
        self.active_shot.as_ref().map(|shot| shot.activity.target)
    }

    /// `R4e` test seam: КТО стреляет прямо сейчас.
    ///
    /// Отдельно от [`Self::debug_shot_playing`] потому, что проверка про переиспользованный номер
    /// спрашивает именно «чей это выстрел», а не «идёт ли выстрел»: пока стрелок держался номером,
    /// остаток очереди на освободившемся слоте уезжал новому жильцу, и «выстрел идёт» было бы
    /// зелёным и до правки. Разбор — дока [`Self::forget_body_number`].
    #[must_use]
    pub fn debug_shot_shooter(&self) -> Option<usize> {
        self.active_shot.as_ref().map(|shot| shot.activity.shooter)
    }

    /// M11-fix wave 3 test/capture seam: throws exactly the way the `V` key does.
    pub fn debug_throw_at_cursor(&mut self) -> bool {
        self.throw_at_cursor()
    }

    /// test/capture seam: поджечь землю в точке — тот же вызов, что делает
    /// [`Self::detonate_grenade`] для огненного слота взрыва. Возвращает, сколько клиньев
    /// зажглось (0 — точка мимо сетки или диск без клиньев).
    pub fn debug_ignite_ground(&mut self, at: [f32; 3], radius: f32, amount: f32) -> usize {
        let ground = self.ground_z_at(at);
        let clock = self.clock_seconds;
        let Self {
            effects,
            effect_table,
            sealed_grid,
            rng,
            ..
        } = self;
        let Some(grid) = sealed_grid.as_deref() else {
            return 0;
        };
        effects.ignite_ground(effect_table, grid, at, ground, clock, radius, amount, rng)
    }

    /// test/capture seam: клетки, горящие прямо сейчас —
    /// [`EffectManager::burning_cells`] (поле `cell+0x2C` оригинала).
    #[must_use]
    pub fn debug_burning_cells(&self) -> Vec<usize> {
        self.effects.burning_cells()
    }

    /// test/capture seam: величина огня на клетке —
    /// [`EffectManager::fire_amount_at`] (`cell+0x2C` → RiskSiteImp+4).
    #[must_use]
    pub fn debug_fire_amount_at(&self, hex: usize) -> Option<f32> {
        self.effects.fire_amount_at(hex)
    }

    /// test/capture seam: сколько клиньев огня живо —
    /// [`EffectManager::ground_fire_count`] (число RiskSite'ов).
    #[must_use]
    pub fn debug_ground_fire_count(&self) -> usize {
        self.effects.ground_fire_count()
    }

    /// test/capture seam: счётчик шагов сквозь огонь тела — `strategy[+88]`
    /// ([`PopulationPlacement::fire_steps`]).
    #[must_use]
    pub fn debug_fire_steps(&self, index: usize) -> u32 {
        self.try_body(index)
            .map_or(0, |placement| placement.fire_steps)
    }

    /// Блок D, тестовый и капчур-шов: имена ЖИВЫХ систем событийных эффектов, в порядке
    /// порождения.
    ///
    /// Это то самое, чем проверяется «выстрел перестал быть немым»: гейт на логике менеджера
    /// зелен и тогда, когда `apply_bullet_arrival` его вообще не зовёт.
    #[must_use]
    pub fn debug_effect_systems(&self) -> Vec<&str> {
        self.effects.live_systems()
    }

    /// Блок D: сыграть систему по имени в точке — тот же путь, которым идёт ВЗРЫВ
    /// ([`Self::play_explosion_effect`], включая посадку на землю и Ground-набор id). Нужен
    /// капчуру: у него нет ни клика, ни очереди активностей, а показать эффект глазами надо.
    pub fn debug_play_effect(&mut self, system: &str, at: [f32; 3]) {
        self.play_explosion_effect(system, at);
    }

    /// Блок D: снимок спрайтов живых эффектов на момент `now` — вход
    /// [`GpuLevel::set_event_effect_sprites`] для капчура, который рисует мимо
    /// [`GpuScene::render`].
    #[must_use]
    pub fn debug_effect_sprites(
        &self,
        now: f32,
    ) -> Vec<(String, Vec<crate::level::particles::ParticleSprite>)> {
        self.effects.sprites_by_material(now)
    }

    /// **L4** test/capture seam: где тело ПРЯМО СЕЙЧАС —
    /// [`Self::entity_world_position`]'s own public seam. Во время ходьбы это точка на маршруте, а
    /// не клетка, с которой боец ушёл.
    #[must_use]
    pub fn debug_body_world_position(&self, index: usize) -> Option<[f32; 3]> {
        self.entity_world_position(index)
    }

    /// **L4** test/capture seam: спрайты кольца выделения ПРЯМО СЕЙЧАС —
    /// [`Self::selection_ring_sprites`]'s own public seam.
    ///
    /// Нужен ровно затем, чтобы тест мерил то, что видит игрок: где кольцо нарисовано, пока боец
    /// идёт. Живой прогон 2026-08-19, находка 6.
    #[must_use]
    pub fn debug_selection_ring_sprites(
        &self,
    ) -> Vec<(String, Vec<crate::level::particles::ParticleSprite>)> {
        self.selection_ring_sprites()
    }

    /// Блок D: кадровый тик менеджера на заданных часах — для капчура, который двигает время
    /// сам, а не через [`GpuScene::tick`].
    pub fn debug_tick_effects(&mut self, now: f32) {
        self.effects.tick(now);
    }

    /// M11-fix wave 3 test/capture seam: `throw_between` without a cursor, so a headless test can
    /// aim at a chosen point.
    pub fn debug_throw_between(&mut self, thrower_index: usize, aim: [f32; 3]) -> bool {
        self.throw_between(thrower_index, aim)
    }

    /// M11-fix test/capture hook: what the last resolved shot was told about its target's back --
    /// [`Self::last_shot_from_rear`]'s own doc for why this is observable at all.
    #[must_use]
    pub fn debug_last_shot_from_rear(&self) -> Option<bool> {
        self.last_shot_from_rear
    }

    /// M8 block 8: whether the sticky hack mode is armed — for the live HUD/log and for tests.
    #[must_use]
    pub fn debug_hack_mode(&self) -> bool {
        self.hack_mode
    }

    /// **порт-онли шов чтения.** Шесть входов гейта взлома
    /// ([`Self::hack_attempt`]) наружу: parity-тест писателя имплантов сравнивает
    /// `wisdom_eff` гейта с тем, что показывает лист персонажа, НАСТОЯЩИМ чтением
    /// потребителя (`0x562040`), а не пересчётом формулы в самом тесте.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_hack_attempt(
        &self,
        actor: Option<usize>,
        target: Option<usize>,
    ) -> hack::HackAttempt {
        self.hack_attempt(actor, target)
    }
}
