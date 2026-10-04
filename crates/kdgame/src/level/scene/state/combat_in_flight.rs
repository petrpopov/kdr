use crate::level::scene::*;

/// Бой в полёте: идущий выстрел, броски, физика гранаты, ожидающие прилёты и последние отладочные замеры.
pub(in crate::level::scene) struct CombatInFlight {
    /// Единственное тело, которое СТРЕЛЯЕТ: `ShootActivity` (`sub_5BBA80`, vtable `0x697ED4`, тик `sub_5BBE30`), строится [`GameScene::fire_between`] как `sub_5AE2E0`.
    /// Рядом с движением и поворотом, потому что у оригинала это один и тот же объект в слоте узла `+0x10`, тикаемый раз за кадр.
    pub(in crate::level::scene) shot: Option<ActiveShot>,
    /// Летящие гранаты — `GrenadeThrowManager`+`ThrowActivity` (`sub_5AE600`), тик [`GameScene::advance_active_throw`]; вектор, потому что активности живут на телах.
    pub(in crate::level::scene) throws: Vec<ActiveThrow>,
    /// ≙ флаг `dword_70BE18` + `sub_40D840`: константы физики гранаты из `Scripts/grenade.txt` читаются при ПЕРВОМ полёте; [`None`] — ещё не читали ([`Self::grenade_physics`]).
    pub(in crate::level::scene) grenade_physics: Option<crate::logic::grenade::GrenadePhysics>,
    /// Тестовый шов: точка ПОСЛЕДНЕЙ детонации ([`GameScene::detonate_grenade`]); двери рвутся по 3D-дистанции, нужна точка настоящего взрыва.
    pub(in crate::level::scene) last_blast: Option<[f32; 3]>,
    /// Тестовый шов: сколько раз ветка подбора отклонения первой пули (`sub_5BDF90`) бросала жребий направления.
    /// Очередь из N пуль даёт РОВНО ОДИН подбор: прилетевшие пули её не опустошают ([`ShootManager::bullets_fired`](crate::logic::shoot_activity::ShootManager::bullets_fired)).
    pub(in crate::level::scene) scatter_picks: usize,
    /// Тестовый шов: полилиния последней детонации.
    pub(in crate::level::scene) last_flight: Option<crate::logic::grenade::Flight>,
    /// Чья стрелковая активность обрабатывает ПРИЛЁТЫ ПУЛЬ прямо сейчас: `advance_active_shot` вынимает `active_shot` из поля на время кадра, а слушателю смерти (`sub_5832E0`, проверка `sub_633800(entity+48)` «стреляю») нужно знать, что выстрел ещё ЖИВ — убийство пулей происходит именно в этом окне.
    pub(in crate::level::scene) arrivals_live: Option<usize>,
    /// Тестовый шов: что последнему выстрелу сказали про спину цели ([`attack::Target::from_rear`]); `None` до первого выстрела.
    /// Нужен, чтобы отличить вычисленный флаг от зашитой константы: пишет [`GameScene::fire_between`] на каждом выстреле (включая промах — флаг считается до броска).
    pub(in crate::level::scene) last_shot_from_rear: Option<bool>,
}

impl CombatInFlight {
    /// СТРЕЛОК. Цель записи очереди остаётся номером нарочно (док двери [`GameScene::forget_body_number`]).
    pub(in crate::level::scene) fn forget(&mut self, number: usize) {
        if self
            .shot
            .as_ref()
            .is_some_and(|shot| shot.activity.shooter == number)
        {
            self.shot = None;
        }
    }
}
