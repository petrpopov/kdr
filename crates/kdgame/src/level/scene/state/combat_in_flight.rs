use crate::level::scene::*;

/// Бой в полёте: идущий выстрел, броски, физика гранаты, ожидающие прилёты и последние отладочные замеры.
pub(in crate::level::scene) struct CombatInFlight {
    /// Единственное тело, которое СТРЕЛЯЕТ: `ShootActivity` (`sub_5BBA80`, vtable `0x697ED4`, тик `sub_5BBE30`), строится [`GameScene::fire_between`] как `sub_5AE2E0`.
    /// Рядом с движением и поворотом, потому что у оригинала это один и тот же объект в слоте узла `+0x10`, тикаемый раз за кадр.
    pub(in crate::level::scene) shot: Option<ActiveShot>,
    /// Летящие гранаты — `GrenadeThrowManager`+`ThrowActivity` (`sub_5AE600`), тик [`GameScene::advance_active_throw`]; вектор, потому что активности живут на телах.
    pub(in crate::level::scene) throws: Vec<ActiveThrow>,
    /// Поставленные силовые экраны — `logic_shield_pool` (`sub_52BC60`): их ловит пуля ([`GameScene::shield_catching`]), ход игрока снимает счётчик ([`GameScene::tick_shields`]).
    pub(in crate::level::scene) shields: crate::logic::shield::ShieldPool<effects::EffectHandle>,
    /// Брошенные камеры — `logic_camera_pool` (`sub_52B800`): видят чужие тела в радиусе, ход игрока снимает счётчик ([`GameScene::tick_shields`]).
    pub(in crate::level::scene) cameras: crate::logic::shield::CameraPool<effects::EffectHandle>,
    /// Точки пуль, пойманных щитом и ещё не прилетевших: прилёт без цели с такой точкой играет `hit_shield`, а не ломает стекло ([`GameScene::shield_hit_arrived`]).
    pub(in crate::level::scene) shield_arrivals: Vec<[f32; 3]>,
    /// ≙ флаг `dword_70BE18` + `sub_40D840`: константы физики гранаты из `Scripts/grenade.txt` читаются при ПЕРВОМ полёте; [`None`] — ещё не читали ([`Self::grenade_physics`]).
    pub(in crate::level::scene) grenade_physics: Option<crate::logic::grenade::GrenadePhysics>,
    /// Тестовый шов: точка ПОСЛЕДНЕЙ детонации ([`GameScene::detonate_grenade`]); двери рвутся по 3D-дистанции, нужна точка настоящего взрыва.
    pub(in crate::level::scene) last_blast: Option<[f32; 3]>,
    /// Тестовый шов: сколько раз подбор отклонения промаха (`sub_5BDF90`) бросал жребий направления: по одному разу на каждую промахнувшуюся пулю очереди.
    pub(in crate::level::scene) scatter_picks: usize,
    /// Тестовый шов: дистанция, от которой `release_grenade` посчитал радиус разброса последнего броска (`sub_5BC750`: от позиции бросающего, не от глаз).
    pub(in crate::level::scene) last_throw_distance: Option<f32>,
    /// Тестовый шов: полилиния последней детонации.
    pub(in crate::level::scene) last_flight: Option<crate::logic::grenade::Flight>,
    /// Чья стрелковая активность обрабатывает ПРИЛЁТЫ ПУЛЬ прямо сейчас: `advance_active_shot` вынимает `active_shot` из поля на время кадра, а слушателю смерти (`sub_5832E0`, проверка `sub_633800(entity+48)` «стреляю») нужно знать, что выстрел ещё ЖИВ — убийство пулей происходит именно в этом окне.
    pub(in crate::level::scene) arrivals_live: Option<usize>,
    /// {РЕШ YOLO «Случайные жертвы не ссорят с фракцией»} Кого целил удар, который сейчас убивает: `Some(Some(тело))` — прилёты пуль и снарядов по телу, граната, брошенная в тело; `Some(None)` — удар ни в кого (выстрел или бросок в точку, взрыв погибшей техники); `None` — смерть не от удара (давка, кровотечение, скрипт). Погибший, не совпавший с целью, — случайная жертва ([`GameScene::accidental_victim`]). Ставится и снимается вокруг доставки урона, вложенные взрывы восстанавливают прежнее значение.
    pub(in crate::level::scene) strike_aim: Option<Option<usize>>,
    /// Тестовый шов: что последнему выстрелу сказали про спину цели ([`attack::Target::from_rear`]); `None` до первого выстрела.
    /// Нужен, чтобы отличить вычисленный флаг от зашитой константы: пишет [`GameScene::fire_between`] на каждом выстреле (включая промах — флаг считается до броска).
    pub(in crate::level::scene) last_shot_from_rear: Option<bool>,
    /// Пары «стрелок — цель», которым первая пуля очереди отказала по линии стрельбы (стена). Запись живёт, пока оба тела стоят там же, где стояли: сдвинулся любой — линия новая и спрашивается заново ([`LineRefusal::still_holds`]).
    /// Нужна ИИ: у оригинала узел при `нет линии огня` кладёт цель в список игнорирования; без памяти порт стрелял бы в ту же стену снова и снова, не тратя ничего.
    pub(in crate::level::scene) line_refusals: Vec<LineRefusal>,
    /// Остаток патронов машин, которые уже стреляли: номер тела → остаток (`VehicleContext+0x44` оригинала). Нет записи — остаток начальный, колонка `shots` строки `tech.txt` ([`GameScene::machine_ammo_of`]).
    /// В сейв идёт отдельным куском `SaveData::machine_ammo` (у оригинала ячейка пишется, `sub_518A20`); старый файл без куска даёт начальный остаток.
    pub(in crate::level::scene) machine_ammo: std::collections::BTreeMap<usize, i32>,
    /// {РЕШ YOLO «Безоружная техника высаживает водителя»} Машины, из которых водитель уже вышел: второй раз не выходит, машина сдаёт ход ([`GameScene::disarmed_machine_stands_down`]). В сейв — кусок `SaveData::dismounted_machines`.
    pub(in crate::level::scene) dismounted: std::collections::BTreeSet<usize>,
    /// Машины без водителя по данным ([`crate::logic::dismount::NoDriver`]): ответ записан в журнал один раз, дальше ход как у оригинала. В сейв не идёт: ответ данных тот же после загрузки.
    pub(in crate::level::scene) no_driver: std::collections::BTreeSet<usize>,
    /// Флаг двух костей дула машины (`Vehicle+0x3E0`, [`crate::logic::vehicle_muzzle`]): номер тела → какая кость ответит следующей. Живёт на модели всю её жизнь на карте; нет записи — первая кость.
    /// В сейв не идёт: модель машины строится заново при загрузке карты {ВЫВ}. `RefCell` — пуля зовёт слот 5 посреди заимствования тел (`trace_first_bullet`), как у оригинала, где флаг живёт на модели, а не в записи выстрела.
    pub(in crate::level::scene) muzzle_cycles: std::cell::RefCell<
        std::collections::BTreeMap<usize, crate::logic::vehicle_muzzle::MuzzleCycle>,
    >,
    /// Тестовый шов: треугольники позы тела для трассы пули, заданные руками (безоконный прогон позы не знает): номер тела → мировые треугольники ([`GameScene::bullet_hit_mesh`]).
    pub(in crate::level::scene) posed_mesh_seam:
        std::collections::BTreeMap<usize, std::sync::Arc<[[glam::Vec3; 3]]>>,
}

/// Отказ линии стрельбы на первой пуле очереди ([`CombatInFlight::line_refusals`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::level::scene) struct LineRefusal {
    pub(in crate::level::scene) shooter: usize,
    pub(in crate::level::scene) target: usize,
    pub(in crate::level::scene) shooter_at: [f32; 3],
    pub(in crate::level::scene) target_at: [f32; 3],
}

impl CombatInFlight {
    /// СТРЕЛОК. Цель записи очереди остаётся номером нарочно (док двери [`GameScene::forget_body_number`]).
    pub(in crate::level::scene) fn forget(&mut self, number: usize) {
        // Освобождённый номер получит новое тело: память о водителе прежней машины ему не принадлежит.
        self.dismounted.remove(&number);
        self.no_driver.remove(&number);
        if self
            .shot
            .as_ref()
            .is_some_and(|shot| shot.activity.shooter == number)
        {
            self.shot = None;
        }
    }
}

impl LineRefusal {
    /// Отказ ещё действует, пока оба тела стоят там же: сдвинулся любой — линия другая.
    pub(in crate::level::scene) fn still_holds(
        &self,
        shooter_at: [f32; 3],
        target_at: [f32; 3],
    ) -> bool {
        self.shooter_at == shooter_at && self.target_at == target_at
    }
}
