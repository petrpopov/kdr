//! GPU-сторона всего населения уровня: несколько расставленных анимированных тел (`crate::level::gpu::PlacedCharacterInstance`), каждое со своей позой и перекрёстным затуханием, рисуются по общим ресурсам на ВИД, а не на тело. Структурно это форма [`super::particle_pass`]: симуляция (выборка клипов, скиннинг: [`crate::model::pose`]/[`crate::model::skin_mesh`]) о wgpu не знает, а модуль лишь превращает её выход в буферы.
//! Общие на вид ресурсы: модуль шейдера, сэмплер и layout конвейера — один раз на [`SkinPass`]; один [`wgpu::RenderPipeline`] на РАЗЛИЧНЫЙ [`BlendMode`] по всем кускам всех видов (`Self::pipelines`); один bind group (текстура + сэмплер + uniform альфа-теста) и один индексный буфер на `(вид, кусок)` (`KindPiece`). Действительно по-телесный только деформированный вершинный буфер (`InstancePiece`): поза каждого тела двигает вершины по-своему.
//! Привязка [`crate::model::skin_mesh::BoneBinding`] перестраивается при КАЖДОЙ смене клипа (`sub_44A000` / `sub_455510`): у разных клипов список костей может отличаться (случай `women_army`), и привязка к порядку костей уходящего клипа молча промахнулась бы по индексам входящего.
//! Диспетчер простоя (`crate::logic::idle`): `Instance` по умолчанию играет [`crate::model::species::Action::Stay`] (ячейка `SimpleStand`/`Freehands`/`Stay` в species/*.txt — обычно ОДИН клип `f_st_stay_01`) и изредка уходит на пул `Action::Lazy` (ячейка, которой раньше пользовались исключительно) — бросок `Stay -> Lazy` из `crate::logic::idle::dispatch`; конечный автомат (`sub_443880`/`sub_448B40`/`sub_44AF50`) `Instance::update` повторяет почти дословно. [`IdleInstanceSetup::lazy_pool`] может быть пуст (вид с пустой ячейкой `Lazy`): тогда `Instance::resolved_next_action` падает в `Stay`, а не выбирает из пустоты.
//! Оба пула делят ОДИН поток [`crate::logic::rng::Lehmer`] на тело (зерно — [`super::gpu::PlacedCharacterInstance::rng_seed`]) для первого клипа, каждого броска и каждого перевыбора варианта (`sub_44A000`: `rand() % count`, без весов и без исключения только что игравшего клипа). Самый первый клип тела врезается без смешивания (инициализация оригинала передаёт блендом `0`); ПОСЛЕДНЯЯ выбранная поза законченного клипа замораживается и перекрёстно затухает в свежую позу нового за [`crate::model::pose::Clip::blend_duration`] (`sub_455510`/`sub_4566E0`, `0.9` с у `crate::logic::idle::requested_blend_seconds` для `Lazy`/`Stay`). [`SkinPass::create`] (сигнатура неизменна — фикстуры теней и мутаций зовут её напрямую) строит тела с пустым `Lazy`; настоящий путь населения (`crate::level::gpu`) зовёт [`SkinPass::create_with_idle_pools`].
//! Предмет в руке (`sub_444CB0`, [`IdleInstanceSetup::held_kind`]): оригинал рисует его отдельной сеткой по `world = objWorld ∘ boneMatrix ∘ localPoint` от зашитой кости `"Bip01 R Hand"` (дизассемблер и отсутствие доп. поворота — [`crate::model::attachment`]). Геометрия предмета строится ОДИН раз на вид, без позы ([`crate::model::skin_mesh::SkinMesh::rest_positions`], `Kind::rest`): все 49 поставочных `.SKIN` оружия несут ровно одну кость `Bip01 R Hand`, одно влияние на вершину, вес `1.0` (замер), так что вершины уже в пространстве кости руки и скиннить нечего. Каждый кадр ТЕКУЩАЯ поза тела (та же смешанная [`Pose`], а не второй сэмпл) даёт [`crate::model::attachment::held_item_world`], и вершины предмета преобразуются одной матрицей — на CPU в тот же промежуточный буфер тела (новый uniform модельной матрицы на экземпляр потребовал бы свой bind-group layout, шейдер и набор конвейеров). Предмет рисуется в ТОМ ЖЕ проходе и теми же конвейерами сразу за держащим телом: отдельный проход дал бы второй набор конвейеров и второй шанс разойтись по состоянию глубины.
//! Предмет ОБЫЧНО, но не всегда непрозрачен: по всем 31 поставочному уровню предметы в руках дают 149 слотов `(вид, кусок)`: **147** `BlendMode::Opaque`, **1** `Blend { SrcAlpha, InvSrcAlpha }` и **1** `ModulateOpaqueFallback { DstColor, One }` — оба у одного предмета, `mark21` у `energy` (`mark21shad` — заодно единственный слот с альфа-тестом в корпусе — и `mark21gridshad`). Они рисуются вперемешку с непрозрачными телами при `depth_write_enabled: true` без сортировки от дальнего к ближнему, то есть смешивание неточное. Это не РЕГРЕССИЯ предмета: куски ТЕЛ на тех же картах смешиваются по тому же правилу (**139** из **1077** слотов персонажей без предметов не `Opaque`), порядок — вопрос всего прохода.
//! `held_item_world` — `None` у тела, чей текущий клип не имеет дорожки `Bip01 R Hand`: тело в этот кадр просто не рисует предмет, а не рисует его в начале координат. Это страховка, а не наблюдаемый случай: из 434 вооружённых тел на всех 31 уровне каждый клип каждого пула `Stay` и `Lazy` несёт дорожку `Bip01 R Hand` (замер: 0 без неё); без кости только клипы `mor_*` (монстры), а с оружием их не играет никто. Читать как «порт не гадает, куда деть непривязанный предмет», а не «некоторые тела бросают оружие».
//! Поворот вокруг мирового `+Z`: [`super::gpu::PlacedCharacterInstance::facing_degrees`] вращает уже деформированные вершины модельного пространства вокруг `+Z` ДО переноса на `Instance::position` (`world = rotation * deformed_local + position`) — ровно мировая матрица `RotZ(stored)` у `sub_449660`; проход потребляет сохранённый поворот СЫРЫМ и обязан так и делать (инвариант — [`crate::logic::facing`], как часовое чтение доезжает до поля — его документ). Рисуется только базовая стадия, без освещения, без цвета вершин, `cull_mode: None`: на `.SKIN` нет набора UV лайтмапа, `tcGen reflection` вне объёма, нормали и цвета вершин после скиннинга нет, а измеренной конвенции лицевой стороны для деформированной геометрии персонажей (как `winding.rs` для уровня) не существует.

use super::assets::DecodedTexture;
use super::gpu::{blend_state, pipeline_blend, ScatteredItemDraw, ScatteredItemKind};
use super::shader::BlendMode;
use crate::logic::idle::{self, DispatchOutcome};
use crate::logic::rng::Lehmer;
use crate::model::attachment;
use crate::model::pose::{Clip, Pose, DEFAULT_ANISPEED};
use crate::model::skin_mesh::{BoneBinding, DeformedMesh, SkinMesh};
use crate::model::species::Action;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};
use std::collections::HashMap;
use std::sync::Arc;
use wgpu::util::DeviceExt;

mod arena;
mod controls;
mod gpu_skin;
mod instance;
mod pass;
mod scatter;
mod setup;
#[cfg(test)]
mod tests;

use self::arena::*;
use self::gpu_skin::*;
pub use self::instance::PosedWorld;
use self::instance::*;
pub use self::pass::*;
pub use self::setup::*;
