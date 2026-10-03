//! Где предмет в руке висит на анимированном теле: `world = objWorld ∘ boneMatrix ∘ localPoint`.
//!
//! Это слот 5 vtable `Person` (`sub_444CB0`): его просит код стрельбы за точкой дула и им рисуется `.SKIN` предмета в руке. Три факта сняты с дизассемблера, и все три несут нагрузку.
//! (1) Кость ЗАШИТА как `"Bip01 R Hand"` ([`HELD_ITEM_BONE`]): `sub_444CB0` передаёт этот литерал в `sub_4557A0` (имя -> индекс кости) и читает `boneRecord + 28` (матрица кости) из `sub_444E70`. Колонка `shot_bone` у `people.txt` — СПИСОК через запятую, разбираемый `sub_42C2B0` в `HumanInfo+220`, этим слотом НЕ используется; `view_bone` — якорь КАМЕРЫ (`PersonBoneCameraStrategy`, `0x4B7C10`), тоже не он. Чередование двух стволов (`*(this+248) ^= 1`) — аналог для ТЕХНИКИ `sub_444DC0`, не этот.
//! (2) Дополнительного поворота НЕТ: локальная точка преобразуется матрицей кости, затем мировой матрицей сущности по `this+404` — и это вся цепочка, ни кватерниона смещения руки, ни поправочной матрицы на оружие.
//! (3) `objWorld` идёт ПОСЛЕДНИМ: `sub_4B6890` — преобразование точки, применяемое после матрицы кости, так что композиция матриц даёт `objWorld * boneMatrix` в конвенции вектор-столбцов `glam`.
//!
//! Конвенция: [`crate::model::pose::BonePose::matrix`] уже хранится так, что `matrix * point.extend(1.0)` в точности воспроизводит арифметику векторов-строк `sub_4567C0` (строки движка становятся столбцами `glam`, см. раздел «Bone matrix convention» того модуля). Здесь это не выводится заново и не «чинится», а только композируется — поэтому каждая функция ниже берёт мировую матрицу объекта простым [`Mat4`] и умножает слева.
//!
//! [`object_world`] строит эту матрицу так же, как `crate::level::skin_pass` размещает скиннинговые вершины тела (`world = rotation * local + position`, `rotation = Quat::from_rotation_z(facing_degrees.to_radians())`), чтобы предмет и держащая его рука не разъехались из-за двух разных размещений одного тела.

use glam::{Mat4, Quat, Vec3};

use super::pose::Pose;

/// Кость, на которой висит каждый предмет в руке и каждая точка дула у ЧЕЛОВЕКА, зашита в `sub_444CB0` строковым литералом. Дальше сопоставляется без учёта регистра ([`crate::model::pose::Pose::index_of`]), что нужно поставочному корпусу: регистр имён костей в парных файлах непоследователен.
pub const HELD_ITEM_BONE: &str = "Bip01 R Hand";

/// Мировая матрица сущности (`this+404` у `sub_444CB0`) для тела в `position` с курсом `facing_degrees` вокруг `+Z`.
///
/// `facing_degrees` — СОХРАНЁННЫЙ курс (инвариант [`crate::logic::facing`]), и сырой `RotZ(stored)` — ровно то, что строит оригинал: `sub_449660` отдаёт сам скаляр, который хранит в `Person+0x170`, в `sub_4B6840`, пишущую `m11=cos m12=sin m21=-sin m22=cos` и ничего больше, и эта матрица идёт прямо в `SetTransform(D3DTRANSFORMSTATE_WORLD)`. Значит `+-pi/2` здесь не нужно, а вперёд смотрит собственная локальная `-Y` модели.
///
/// Намеренно ТО ЖЕ размещение, что `crate::level::skin_pass::Instance` применяет к своим вершинам (`self.rotation * local + self.position`), а не выведенное независимо: предмет с иной конвенцией съезжал бы с руки у каждого тела с ненулевым курсом, а ошибка проявлялась бы лишь на 11 из 12 часовых направлений.
#[must_use]
pub fn object_world(position: Vec3, facing_degrees: f32) -> Mat4 {
    Mat4::from_rotation_translation(Quat::from_rotation_z(facing_degrees.to_radians()), position)
}

/// `objWorld ∘ boneMatrix` для кости `bone_name` — мировое преобразование для рисования сетки, вершины которой заданы в локальном пространстве этой кости.
///
/// `None`, когда в позе такой кости нет (`sub_4557A0` вернул «не найдено»): в поставочном корпусе действительно есть клипы без костей, которые называет парный `.SKIN` (`women_army`, 4 клипа из 633), так что это настоящая ветка, а не защитная.
#[must_use]
pub fn bone_attachment(object_world: Mat4, pose: &Pose, bone_name: &str) -> Option<Mat4> {
    let index = pose.index_of(bone_name)?;
    Some(object_world * pose.bone(index).matrix())
}

/// [`bone_attachment`] на [`HELD_ITEM_BONE`] — преобразование, которым рисуется `.SKIN` предмета в руке.
///
/// Этого вызова хочет рендерер: построить [`object_world`] из размещения тела, взять его текущую [`Pose`], и результат — матрица модели предмета.
#[must_use]
pub fn held_item_world(object_world: Mat4, pose: &Pose) -> Option<Mat4> {
    bone_attachment(object_world, pose, HELD_ITEM_BONE)
}

/// Сам `sub_444CB0`: одна точка в локальном пространстве кости — в мировое.
///
/// Записано как два преобразования, которые оригинал применяет по порядку (матрица кости, затем мировая матрица сущности), а не как `bone_attachment(..).transform_point3(local)`, чтобы порядок композиции читался в единственном месте, где он определён. Оба написания согласны (соответствующий тест это проверяет), но построчно дизассемблеру соответствует только это.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub fn attached_point(
    object_world: Mat4,
    pose: &Pose,
    bone_name: &str,
    local: Vec3,
) -> Option<Vec3> {
    let index = pose.index_of(bone_name)?;
    let in_model_space = pose.bone(index).transform_point(local);
    Some(object_world.transform_point3(in_model_space))
}
