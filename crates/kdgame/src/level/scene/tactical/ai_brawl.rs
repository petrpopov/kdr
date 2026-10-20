//! Тактика: YOLO «Не показывать бой ИИ с ИИ» (`port.yolo.hide_ai_brawl`).
//!
//! {ВЫВ решение владельца} У оригинала мгновенность действия решает только видимость: мувер `sub_4507D0` ведёт нарисованное тело в реальном времени ({ДИЗ 0x450841..0x450872}), клип выстрела/броска/поворота у нарисованного тела в кадре длится свой срок (`sub_448B40`, `sub_4492B0`), а камера строит объект слежения по слотам `CameramanImp` (`sub_52AB50`, `sub_52AC50`, `sub_52AD60`, `sub_52AEC0`). Бой двух фракций ИИ на глазах у отряда поэтому идёт секундами. С галкой такое действие играется, как у тела, которого отряд не видит: ходьба быстрым мувером (`sub_450130`), клипы и поворот со сроком «сейчас», без объекта слежения камеры и без обёртки `DamageTake`.
//!
//! Решение принимается один раз, при постройке активности, и едет на ней (`brawl_hidden` у ходьбы, поворота, выстрела, броска): исход хода от галки не зависит — те же проверки на каждой клетке, те же броски генератора, тот же урон; меняется только, сколько кадров это занимает и смотрит ли камера.
//!
//! «Отряд не участвует» ({ВЫВ решение порта}, у оригинала такого понятия нет):
//! * действует тело не из стороны отряда по слову записи (боец, его машина и роботы, паникующий боец — всегда показываются);
//! * ходьба и поворот: тело в бою (видит враждебных себе — само или его группа, тот же вопрос, что у выбора цели ИИ, [`GameScene::ai_target_for`], [`GameScene::group_visible_hostiles`]), и среди этих враждебных нет никого из стороны отряда. Тело, которое никого враждебного не видит (патруль, мирные), показывается как прежде: это не бой;
//! * выстрел и бросок: цель — тело не из стороны отряда, и взрыв снаряда или гранаты (радиус `range` гранаты, радиус патрона или машины) не накрывает никого из отряда. Выстрел или бросок в точку без тела-цели показывается.
//!
//! Выключено — каждая проверка отвечает `false`, поведение оригинала не меняется.

use crate::level::scene::*;

impl GameScene {
    /// Включена ли функция (общий YOLO и своя галка).
    #[must_use]
    pub(in crate::level::scene) fn hide_ai_brawl_on(&self) -> bool {
        yolo_on(crate::core::config::YOLO_HIDE_AI_BRAWL_KEY)
    }

    /// Может ли действие `actor` вообще быть скрыто: галка, тело живо и не из стороны отряда (по слову записи: боец, его техника, машина с бойцом) и не паникующий боец ([`Self::armed4`]).
    fn ai_brawl_actor(&self, actor: usize) -> bool {
        self.hide_ai_brawl_on()
            && !self.is_gone(actor)
            && !self.in_squad_word(actor)
            && !self.armed4(actor)
    }

    /// Ходьба или поворот `body` — бой ИИ с ИИ, который галка прячет: тело видит (само или группой) хоть одно враждебное себе тело, и ни одно из них не из стороны отряда.
    #[must_use]
    pub(in crate::level::scene) fn ai_brawl_hidden_walk(&self, body: usize) -> bool {
        if !self.ai_brawl_actor(body) {
            return false;
        }
        let mut hostiles: Vec<usize> = self
            .visible_bodies_matching(body, |other| self.hostile_between(body, other))
            .unwrap_or_default();
        let subteam = self
            .try_body(body)
            .map(|placement| placement.subteam.clone())
            .unwrap_or_default();
        if !subteam.is_empty() {
            hostiles.extend(self.group_visible_hostiles(&subteam));
        }
        !hostiles.is_empty() && !hostiles.iter().any(|&other| self.in_squad_word(other))
    }

    /// Выстрел или бросок `actor` по `target` — бой ИИ с ИИ, который галка прячет: цель есть и не из стороны отряда, а взрыв радиусом `blast_radius` в точке цели `aim` не задевает никого из отряда.
    #[must_use]
    pub(in crate::level::scene) fn ai_brawl_hidden_strike(
        &self,
        actor: usize,
        target: Option<usize>,
        aim: Option<[f32; 3]>,
        blast_radius: Option<f32>,
    ) -> bool {
        let Some(target) = target else {
            return false;
        };
        if !self.ai_brawl_actor(actor) || self.in_squad_word(target) {
            return false;
        }
        let (Some(aim), Some(radius)) = (aim.or_else(|| self.body_aim_point(target)), blast_radius)
        else {
            return true;
        };
        let aim = Vec3::from_array(aim);
        !self.bodies().any(|(number, placement)| {
            self.in_squad_word(number)
                && !placement.is_gone()
                && Vec3::from_array(placement.position).distance(aim) <= radius
        })
    }

    /// Радиус взрыва, который несёт пуля `shooter` (снаряд патрона или орудия машины), — тот же выбор, что у записи выстрела ([`ActiveShot::new`]); `None` — обычная пуля.
    #[must_use]
    pub(in crate::level::scene) fn shot_blast_radius(&self, shooter: usize) -> Option<f32> {
        let placement = self.try_body(shooter)?;
        let (weapon, ammo) = Self::body_weapon(placement, &self.level.item_tables)?;
        let blast = match ammo {
            Some(ammo) => explosion::Blast::from_shell(weapon, ammo, [0.0; 3]),
            None if placement.is_vehicle => explosion::Blast::from_machine_shell(
                weapon,
                self.tech_shell_radius(&placement.sys_name),
                [0.0; 3],
            ),
            None => None,
        };
        blast.map(|blast| blast.radius)
    }

    /// Строка лога и событие трассы: действие скрыто галкой.
    pub(in crate::level::scene) fn note_ai_brawl_hidden(
        &mut self,
        actor: usize,
        target: Option<usize>,
        what: &str,
    ) {
        eprintln!(
            "kdrport level {}: {what} of body #{actor} is an AI-vs-AI fight the squad takes no part \
             in -- played at once, no camera (YOLO hide_ai_brawl)",
            self.level.name
        );
        self.note_trace("ai_brawl_hidden", Some(actor), target, what.to_owned());
    }
}
