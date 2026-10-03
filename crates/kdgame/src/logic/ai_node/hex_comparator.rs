//! Выбор клетки для узлов: `HexComparator`, радиусы хода и подбор кандидатов.

/// Радиус квадрата кандидатов `FixedEnemyNode`, в клетках.
///
/// Доказано дизассемблером дважды: в конструкторе `sub_59C760` и в десериализаторе `sub_59CAC0`
/// (узел из уровня и из сейва получают один диск):
///
/// ```asm
/// ; sub_59C760, FixedEnemyNode::ctor
/// 0x0059c898  mov  eax, [ebx + 0x18]     ; node+24 = the body's entity id
/// 0x0059c8a4  call 0x5b5370              ; ...its CURRENT cell
/// 0x0059c8ae  lea  esi, [ebx + 0x2c]     ; node+44 <- that cell = the POST
/// 0x0059c8cd  lea  eax, [ebx + 0x4c]     ; node+76 = the candidate vector
/// 0x0059c8d1  push 0xa                   ; radius = 10, a real immediate
/// 0x0059c8d4  call 0x5b47d0
///
/// ; sub_59CAC0, the LOAD branch
/// 0x0059cc44  lea  ebx, [edi + 0x2c]     ; &node[+44] -- the post cell (x, y)
/// 0x0059ccb5  lea  eax, [edi + 0x4c]     ; &node[+76] -- the cached candidate list
/// 0x0059ccb8  push eax
/// 0x0059ccb9  push 0xa                   ; the same radius
/// 0x0059ccbb  push ebx
/// 0x0059ccc3  call 0x5b47d0
/// ```
///
/// Множество клеток, на которых стоит фиксированное тело, задаётся один раз вокруг ПОСТА и не
/// пересчитывается; `thinkBase`/`thinkAttack` лишь перефильтровывают этот список. Поэтому `fixed`
/// не бродит, а не из-за правила в компараторе. Пост — клетка тела на момент сборки узла
/// (`sub_5B5370`, «на какой клетке сущность»), писатель `node+44` — `0x0059c8ae`.
pub const POST_CANDIDATE_RADIUS: i32 = 10;

/// `sub_5B47D0`: сырые клетки, диск вокруг `center` радиуса `radius` (`0x5B47D0`, 199 байт).
///
/// * квадрат полуоткрытый: `for (x = cx - r; x < cx + r; ++x)`, достигает `cx + r - 1`, но не `cx + r`;
///   диск смещён на клетку в сторону максимума — асимметрия оригинала;
/// * допуск — `sqrt`, УСЕЧЁННЫЙ ДО ЦЕЛОГО: `(int)sqrtf(dx*dx + dy*dy) <= r`, диск на клетку толще,
///   чем при сравнении float с float (те клетки, у которых расстояние в `(r, r+1)`, входят):
///
///   ```asm
///   0x005b4819  cvtdq2ps  xmm0, xmm0
///   0x005b481c  sqrtps    xmm0, xmm0
///   0x005b481f  cvttss2si eax, xmm0     ; <-- the truncation, in an INTEGER register
///   0x005b4823  cmp       eax, edx      ; edx = r
///   0x005b4825  jg        0x5b4872      ; keep while trunc(sqrt(d2)) <= r
///   ```
/// * проходимость не проверяется, только границы карты: её решает позже [`keep_reachable`].
///
/// Порядок выдачи x-major по возрастанию, затем y: [`pick_best`] берёт первый элемент начальным, и ничьи решает порядок скана.
#[must_use]
pub fn candidate_disc(
    center: (i32, i32),
    radius: i32,
    width: usize,
    height: usize,
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if radius <= 0 {
        return out;
    }
    #[expect(
        clippy::cast_possible_wrap,
        reason = "grid dimensions are file-bounded (57x77 on the largest shipped map)"
    )]
    let (width, height) = (width as i32, height as i32);
    for x in (center.0 - radius)..(center.0 + radius) {
        for y in (center.1 - radius)..(center.1 + radius) {
            let (dx, dy) = (center.0 - x, center.1 - y);
            #[expect(
                clippy::cast_precision_loss,
                reason = "the engine's own `(float)(dx*dx + dy*dy)` before `sqrtps`"
            )]
            let root = ((dx * dx + dy * dy) as f32).sqrt();
            #[expect(
                clippy::cast_possible_truncation,
                reason = "the engine's own `cvttss2si` at 0x5B481F -- the truncation IS the rule"
            )]
            let far = root as i32;
            if far <= radius && x >= 0 && x < width && y >= 0 && y < height {
                #[expect(
                    clippy::cast_sign_loss,
                    reason = "both are bounds-checked non-negative in the same condition"
                )]
                out.push((x as usize, y as usize));
            }
        }
    }
    out
}

/// `sub_530FD0`: «половина маршрута» — erase головы вектора, остаётся `ceil(n/2)`.
///
/// ```text
/// sub_530FD0(&route, begin, begin + floor(n/2)):  erase ГОЛОВЫ вектора, остаётся ceil(n/2)
/// ```
///
/// У оригинала путь лежит в векторе target-first (порядок `PassField::path_to`, «Built target-first,
/// reversed once at the end»), поэтому erase головы сносит дальнюю от тела половину, и остаётся ближняя
/// `ceil(n/2)` клеток: «закрывает полдистанции за ход» по своим клеткам. Вызывающий — `Assault::thinkAttack`
/// («подойдем поближе», interrupt `1`).
///
/// У порта путь в движковом порядке (первый шаг — сосед тела), поэтому то же самое — `truncate(n - n/2)`:
/// остаются первые `ceil(n/2)` шагов, `n = 1` не режется.
#[must_use]
pub fn half_route(path: &[usize]) -> Vec<usize> {
    let keep = path.len() - path.len() / 2;
    path[..keep].to_vec()
}

/// `sub_527720`: угол в очках хода БЕЗ свёртки [`super::movepoints::turn_cost`] (`0x527720`-`0x52775A`, 12 инструкций).
///
/// ```asm
/// 0x00527726  movss     xmm0, [ebp + 8]        ; the angle, in radians
/// 0x0052772b  divss     xmm0, [0x703f64]       ; / turn_threshold_radians
/// 0x00527736  cvtps2pd  xmm0, xmm0
/// 0x0052773e  call      [0x6812b8]             ; ceil, in DOUBLE
/// 0x0052774c  cvtpd2ps  xmm0, xmm0
/// 0x00527753  cvttss2si eax, xmm0
/// ```
///
/// Не `turn_cost`: тот (`sub_527848`) берёт `fmod` по `2pi` и сворачивает всё выше `pi`, так что полный
/// круг даёт `0`. `sub_527720` — голый `ceil(a / threshold)`; `sub_59FD00` зовёт его с `2*pi`, резервируя
/// цену ПОЛНОГО разворота. С `turn_cost` резерв был бы нулевым.
///
/// Круг через `f64` опущен без последствий: `f32 -> f64` точен, `ceil` малого значения переживает сужение.
#[must_use]
pub fn angle_mp(angle: f32, turn_threshold_radians: f32) -> i32 {
    if turn_threshold_radians <= 0.0 {
        // ОТСТУПЛЕНИЕ: оригинал делит на ноль и получает x86 «integer indefinite» (как `movepoints::turn_cost`);
        // в данных `90.0`, живое тело сюда не доходит.
        return 0;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the engine's own `cvttss2si` on a `ceil` result"
    )]
    let mp = (angle / turn_threshold_radians).ceil() as i32;
    mp
}

/// `sub_5B56C0`: очки хода в РАДИУС В ГЕКСАХ обычным знаковым делением (`0x5B56C0`-`0x5B5734`).
/// Константы радиуса в ней нет вовсе:
///
/// ```asm
/// 0x005b56c7  cmp   edi, 1              ; mp < 1 -> return 0, before anything else
/// 0x005b56eb  call  [eax + 0x14]        ; the entity's PERSON...
/// 0x005b570f  call  [eax + 0x1c]        ; ...or, failing that, its VEHICLE
/// 0x005b56fb  call  0x516510            ; the price of ONE hex, the same snapshot a walk debits
/// 0x005b5704  cdq
/// 0x005b5706  idiv  ecx                 ; SIGNED division, truncating toward zero
/// ```
///
/// Та же арифметика, что у [`super::movepoints::hex_budget`], с явным балансом вместо живого (`sub_581A90`
/// и `sub_5B56C0` делят на один `sub_516510`). Трудность была в том, КАКОЙ баланс передаёт вызывающий
/// ([`walk_candidate_radius`]). Нулевая цена гекса даёт `0`, а не фолт `idiv`.
#[must_use]
pub const fn mp_radius_hexes(mp: i32, mp_per_hex: i32) -> i32 {
    if mp < 1 || mp_per_hex == 0 {
        return 0;
    }
    mp / mp_per_hex
}

/// Ответ [`walk_candidate_radius`]: ширина диска и оплачивается ли ещё выстрел внутри него.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalkRadius {
    /// Радиус для [`candidate_disc`]; `<= 0` — диска нет и тело в этот ход клетку не выбирает (`sub_59FD00`: `test eax, eax / je` по `0x59FE0D`).
    pub radius: i32,
    /// `[ebp-0x1d]` из `sub_59FD00`: `true`, пока резерв на выстрел удержан; `false`, когда лестница кончилась и резерв отдан на ходьбу.
    pub shot_reserved: bool,
}

/// РЕЗЕРВ, который боевые узлы удерживают, прежде чем превратить очки хода в радиус ходьбы:
/// пролог `sub_59FD00` и лестница режимов огня (`0x59FD00`-`0x59FDFE`).
///
/// ```asm
/// 0x0059fd3e  mov  [ebp-0x18], 2               ; the ladder's tail: modes 2 then 1...
/// 0x0059fd45  mov  [ebp-0x14], 1               ; ...after the opening mode 0
/// 0x0059fd4c  call 0x5b5280                    ; esi = the body's move points
/// 0x0059fd57  call 0x5b55b0                    ; [ebp-0x24] = one shot, in mode 0
/// 0x0059fd62  mov  dword ptr [esp], 0x40c90fdb ; 6.28318548f = 2*pi   -- READ AS BYTES
/// 0x0059fd69  call 0x527720                    ; a FULL sweep, priced in MP
/// 0x0059fd6e  mov  ecx, [0x703ea4]             ; mps_for_pose_change
/// 0x0059fd74  add  ecx, [ebp-0x24]             ; + the shot
/// 0x0059fd77  sub  esi, eax                    ; MP -= the sweep
/// 0x0059fd79  sub  esi, ecx                    ; MP -= (shot + pose change)
/// 0x0059fd83  call 0x5b56c0                    ; radius = what is LEFT / the price of a hex
/// 0x0059fd8b  test eax, eax / jg 0x59fdfe      ; positive -> the ladder is skipped entirely
/// ```
///
/// Без резерва [`HexComparator::patrol_prefers`] на `MP / mp_per_hex` дал бы патрулирующему телу радиус,
/// достаточный, чтобы выйти из боя (вне дальности оружия предикат предпочитает клетку, ДАЛЬШУЮ от цели);
/// так был измерен регресс `specops`. Движок столько места не даёт.
///
/// Постоянная часть резерва на данных игры — 15 MP: `turn_angle_for_1mp = 90`, загрузчик умножает на
/// `pi/360` (не `pi/180`) в `pi/4`, `2*pi / (pi/4)` ровно `8.0` в `f32`, `ceil` даёт `8`, плюс
/// `mps_for_pose_change = 7`. Это следствие ДАННЫХ, не образа: встроенный дефолт по `0x703F64` равен
/// `0x3FC90FDA` (на ULP ниже `pi/2`) и дал бы `ceil 5`; поэтому порог — параметр.
///
/// Лестница: пока радиус неположителен, узел покупает более дешёвый выстрел, режимы `0` -> `2` -> `1`
/// (`sub_537EF0` делит `mp_to_shot` на `autoshot_mps_factor` для `2` и `snapshot_mps_factor` для `1`).
/// Каждая ступень сначала возвращает прежний резерв (`0x59FDC1 add esi, [ebp-0x24]`). Если не помогли
/// все три, резерв выстрела снимается (`0x59FDF7`), и [`WalkRadius::shot_reserved`] это записывает, как `[ebp-0x1d]`.
///
/// Не воспроизведена одна проверка: голова цикла перепроверяет `sub_527160(bodyEntity, targetPoint)`
/// (`0x59FDAC`) и выходит из лестницы при ненулевом ответе. `sub_527160` — предикат «расстояние против
/// `damage_falloff`» семьи `sub_527130` (грузит `+136` патрона по `0x5271FE`), до конца не прочитан.
/// Без него лестница всегда доходит до конца, так что резерв может быть только НИЖЕ движкового, не более чем на один выстрел.
///
/// `shot_mp` — цена выстрела на каждой ступени в порядке лестницы (`mode 0`, `mode 2`, `mode 1`).
#[must_use]
pub fn walk_candidate_radius(
    mp: i32,
    full_turn_mp: i32,
    mps_for_pose_change: i32,
    shot_mp: [i32; 3],
    mp_per_hex: i32,
) -> WalkRadius {
    let mut reserve = shot_mp[0];
    let mut left = mp - full_turn_mp - (mps_for_pose_change + reserve);
    let mut radius = mp_radius_hexes(left, mp_per_hex);
    let mut rung = 0usize;
    while radius <= 0 && rung < 2 {
        // `0x59FDC1 add esi, [ebp-0x24]`: резерв прежней ступени возвращается первым.
        left += reserve;
        rung += 1;
        reserve = shot_mp[rung];
        left -= reserve;
        radius = mp_radius_hexes(left, mp_per_hex);
    }
    if rung == 2 && radius <= 0 {
        // `0x59FDF7 add esi, [ebp-0x24]` / `0x59FDFA mov byte ptr [ebp-0x1d], 0`: идти на весь бюджет без резерва выстрела.
        left += reserve;
        return WalkRadius {
            radius: mp_radius_hexes(left, mp_per_hex),
            shot_reserved: false,
        };
    }
    WalkRadius {
        radius,
        shot_reserved: true,
    }
}

/// `sub_5B54F0`: оставить только клетки, до которых тело может дойти.
///
/// ```text
/// basis[56*idx + 12] != -1  &&  (strict == 0 || basis[56*idx + 52] == 0)
/// ```
///
/// `+12` — РАССТОЯНИЕ ПОЛЯ ПРОХОДИМОСТИ, не индекс этажа: волна `sub_55A080` (её гоняет `sub_55C270`, у
/// порта [`super::path::PassField`]) пишет `-1` в `+12` всех клеток и `0` в стартовую
/// (`00559D30_sub_559D30.c:56`/`:80`, `0055A080_sub_55A080.c:44`/`:68`); каждый вызов фильтра идёт сразу
/// после `sub_55C270(entity, 0, 0, 0)`, так что тест значит «клетка достижима в этот ход». Форма записи
/// клетки: `+0/+4/+8` мировая точка, `+12` расстояние волны, `+16` индекс свойства плюс один, `+20..+40`
/// шесть цен рёбер, `+48` занимающий (`sub_55AC80`), `+44`/`+52` не читаются.
///
/// `strict` не воспроизведён и намеренно пуст: все вызовы передают `1`, значит проверка `+52 == 0` в
/// оригинале активна, но `+52` в корпусе никто не пишет, и её смысл неизвестен. Параметр оставлен, чтобы
/// вызовы фиксировали, какие из них движок гоняет строго.
#[must_use]
pub fn keep_reachable<F>(
    candidates: &[(usize, usize)],
    mut reachable: F,
    strict: bool,
) -> Vec<(usize, usize)>
where
    F: FnMut((usize, usize)) -> bool,
{
    let _ = strict;
    candidates
        .iter()
        .copied()
        .filter(|&cell| reachable(cell))
        .collect()
}

/// `sub_5B48A0`: редуктор, рукописный `min_element`.
///
/// Предикат зовётся как `comp(this, &candidate[i], &best)` (`0x5B48D0`-`0x5B492D`), и `true` значит «кандидат
/// ЗАМЕНЯЕТ лучшего»; начальный лучший — `candidate[0]`. У пустого списка победителя нет: движок пишет
/// `(0, 0)`, здесь `None`, иначе тела уходили бы в угол карты.
#[must_use]
pub fn pick_best<T, F>(candidates: &[T], mut better: F) -> Option<T>
where
    T: Copy,
    F: FnMut(T, T) -> bool,
{
    let mut best = *candidates.first()?;
    for &candidate in &candidates[1..] {
        if better(candidate, best) {
            best = candidate;
        }
    }
    Some(best)
}

/// `sub_530F60`: расстояние, которым меряют все `*HexComparator` (`0x530F60`, 52 байта).
///
/// ```asm
/// 0x00530f69  movss xmm0, [ecx + 4]     ; b.y
/// 0x00530f6e  movss xmm1, [ecx]         ; b.x
/// 0x00530f72  subss xmm0, [eax + 4]     ; -= a.y
/// 0x00530f77  subss xmm1, [eax]         ; -= a.x
/// 0x00530f83  addss xmm0, xmm1
/// 0x00530f87  sqrtps xmm0, xmm0
/// ```
///
/// ПЛОСКОЕ: третья компонента (`+8`) не трогается, тело на галерее над клеткой для компаратора на том же расстоянии, что и на полу под ней.
#[must_use]
pub fn plane_distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    (dx * dx + dy * dy).sqrt()
}

/// Расстояние, на котором останавливается `AssaultHexComparator` (`sub_5B31E0`).
///
/// Хвост грузит его из `0x68B200`, там `00 00 a0 40` = `5.0f`. Клетка в радиусе всегда лучше клетки
/// снаружи, а внутри побеждает ДАЛЬНЯЯ, так что это кольцо, к которому подходят ([`HexComparator::assault_standoff`]).
/// Не то же `5.0`, что радиус обстрела `AssaultNode`: тот другой dword (`0x697C18`) с теми же байтами.
pub const ASSAULT_STANDOFF: f32 = 5.0;

/// `ai[+416]`: доля полного урона выстрела, которую `AssaultHexComparator` требует сохранить в выбранной клетке.
///
/// Это `ai_min_damage` из `people.txt`, делённое на 100. `sub_5193A0` пишет встроенный дефолт
/// `0x005195CF mov dword ptr [ebx + 0x1a0], 0x42480000` (`50.0f`), перезаписывает из файла только при наличии
/// колонки (`0051B8D0_sub_51B8D0.c:821`, `dword_703144`, парс под `if (dword_703144 != 0)`), и масштабирует
/// `0x0051A5C7 mulss xmm0, [0x6822EC]` (`0a d7 23 3c` = `f32(0.01)`).
///
/// В поставляемом `people.txt` колонок `ai_*` нет (24 колонки), `dword_703144` остаётся нулём, и каждое
/// тело игры живёт на дефолте; `50.0 * f32(0.01)` ровно `0.5f`. Поэтому это константа, а не колонка [`super::people`].
///
/// Соседний `ai[+420]` (дефолт `70`, `0x005195D9 mov dword ptr [ebx + 0x1a4], 0x46`, колонка `ai_min_accuracy`)
/// относится к ключу K3, который не воспроизведён ([`HexComparator::assault_prefers`]).
pub const AI_MIN_DAMAGE_DEFAULT: f32 = 0.5;

/// `ai[+420]`: минимальная точность в процентах, ниже которой `sub_5B6130` объявляет позицию негодной (ключ K3).
/// Дефолт пишется `0x005195D9 mov dword ptr [ebx + 0x1a4], 0x46` (= 70), колонка `ai_min_accuracy` (`sub_51B8D0`);
/// на поставляемом `people.txt` колонок `ai_*` нет. Сравнение в `5B6130` целочисленное: `sub_527930(...) < ai[+420] → false`.
pub const AI_MIN_ACCURACY_DEFAULT: i32 = 70;

/// Какое из четырёх тел `operator()` использовать. Всё остальное общее (конструктор `sub_5B3110`,
/// генератор кандидатов, фильтр, редуктор), так что класс ИИ по манере ходьбы — это только этот enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HexComparatorKind {
    /// `FixedHexComparator` (`sub_5B3880`, vtable ставит `sub_5B30F0`): ближайшая к своей точке побеждает ([`HexComparator::fixed_prefers`]).
    Fixed,
    /// `PatrolHexComparator` (`sub_5B3C10`, vtable ставит `sub_5B31A0`): дальняя побеждает в обеих ветках ([`HexComparator::patrol_prefers`]).
    ///
    /// Кандидаты — как у `sub_59FD00`: [`candidate_disc`] вокруг ТЕКУЩЕЙ клетки тела с радиусом [`walk_candidate_radius`].
    /// Угловой арифметики в наборе нет, только `2*pi` для `sub_527720`, оценивающий полный разворот в бюджете ходьбы
    Patrol,
    /// `AssaultHexComparator` (`sub_5B31E0`, vtable ставит `sub_5B30D0`): два решённых ключа, затем кольцо `5.0` ([`HexComparator::assault_prefers`]).
    Assault,
    /// `WalkingTechHexComparator` (`sub_5B4130`, vtable ставит `sub_5B31C0`): как [`Self::Fixed`] плюс одна ветка ([`HexComparator::walking_tech_prefers`]).
    ///
    /// Кандидаты — тот же диск [`walk_candidate_radius`], что у [`Self::Patrol`]: шесть из десяти вызывающих
    /// `sub_5B56C0` (`sub_5A9000`…`sub_5AC340`) ставят `sub_5B31C0`, а `sub_5A5730` повторяет пролог `sub_59FD00` побайтно.
    WalkingTech,
}

/// Что `AssaultHexComparator` находит в руках тела: решает, какие из его ключей вообще говорят.
///
/// `sub_5B31E0`, `0x5B3305`-`0x5B34D5`: `sub_516A10(container, 5)` даёт слот руки, `sub_4FB390` его тип. Тип `1`
/// огнестрел (ключ K2), `4` граната (K1); любое другое, пустая рука или огнестрел без патрона оставляют флаги
/// нулями пролога и уходят прямо в хвост `5.0` (`0x5B3319 je 0x5B3645`). [`Self::None`] — ответ самого движка.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AssaultArmament {
    /// Пустые руки, предмет не огнестрел и не граната, или огнестрел без патрона.
    None,
    /// Тип `1` с патроном: решает K2, K1 всегда ничья (`0x5B3397`/`0x5B339B` пишут `1` в ОБА слота K1).
    Firearm {
        /// `R` = `item[+100] + cartridge[+100]`, две колонки `basic_damage` как int.
        ///
        /// `+100` — `basic_damage` [ДИЗ] (по тому же способу, что `range`): `sub_542F90` резолвит литерал
        /// `"basic_damage"` в пару индексов `dword_7042AC`/`dword_7042B0` (`00542F90_sub_542F90.c:325`/`:330`), `sub_5401D0`
        /// кладёт её по `0x005406A3` в `0x005406DA lea eax, [ebx + 0x64]` (`0x64` = `100`). Патроны: `sub_540CE0`
        /// резолвит `"basic_damage"` в `dword_7041BC`, `sub_53DE10` пишет в `0x0053E081 lea eax, [esi + 0x64]`.
        /// Аксессор компаратора `sub_537830` — одна инструкция `0x00537830 lea eax, [ecx + 0x64]`.
        damage: i32,
        /// `W`: `damage_falloff` ПАТРОНА, его `+136` как `f32`.
        ///
        /// `sub_540CE0` резолвит литерал `"damage_falloff"` в `dword_704254`/`dword_704258` (`00540CE0_sub_540CE0.c:596`),
        /// `sub_53DE10` кладёт по `0x0053E42A` в `0x0053E466 lea eax, [esi + 0x88]` (`0x88` = `136`) через FLOAT-экстрактор
        /// `[0x681844]`, не целочисленный `[0x68195C]`.
        ///
        /// В поставляемом `ammunition.txt` это `0` у 58 из 61 строки; ненулевой falloff только у дробовых
        /// (`standart_shot` 14, `heavy_shot` 21, `fiery_shot` 21), а `W == 0.0` делает оба флага K2 единицей (`0x5B3366 jnp 0x5B34BC`),
        /// то есть ничью. K2 меняет выбор клетки только у дробовиков: баланс движка, не недоделка.
        falloff: f32,
    },
    /// Тип `4`: решает K1, у K2 своего значения нет.
    Grenade {
        /// `sub_527CC0`: `(float)(strength_base + strength_bonus) / grenade_distance_factor` (`0x527CC0`-`0x527CF4`);
        /// в `unit_inv.txt` делитель `grenade_distance_factor 3.3`, комментарий в файле «strength / GDF».
        throw_distance: f32,
    },
}

/// Один собранный `HexComparator`: состояние `sub_5B3110`, которое читает предикат.
///
/// `sub_5B3110`: `+4` id владельца, `+8` id второй сущности, `+12..+20` мировая точка владельца,
/// `+24..+32` второй сущности, обе через `sub_546990` один раз в конструкторе. Объект живёт один `think()`,
/// точки не двигаются, пока работает редуктор.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HexComparator {
    pub(super) owner: [f32; 2],
    pub(super) target: [f32; 2],
    pub(super) range: f32,
    pub(super) armament: AssaultArmament,
    pub(super) damage_frac: f32,
    pub(super) damage_fall_off_factor: f32,
}

impl HexComparator {
    /// `sub_5B3110` плюс блок дальности, который каждый `operator()` пересчитывает в начале.
    /// Ключи атаки отключены ([`AssaultArmament::None`]) — так движок ведёт тело без пригодного в руках; вооружение добавляет [`Self::with_armament`].
    #[must_use]
    pub fn new(owner: [f32; 2], target: [f32; 2], range: i32) -> Self {
        Self {
            owner,
            target,
            #[expect(
                clippy::cast_precision_loss,
                reason = "the engine's own `(float)v4` on an int range column"
            )]
            range: Self::effective_range(range) as f32,
            armament: AssaultArmament::None,
            damage_frac: AI_MIN_DAMAGE_DEFAULT,
            damage_fall_off_factor: crate::logic::unit_inv::DAMAGE_FALL_OFF_FACTOR_DEFAULT,
        }
    }

    /// Включить два решённых ключа [`Self::assault_prefers`]: то, что `sub_5B31E0` читает из слота руки и `unit_inv.txt` на каждом сравнении.
    /// Отдельно от [`Self::new`]: остальные три класса этого не читают, `sub_5B3110` один на все четыре `operator()`.
    #[must_use]
    pub const fn with_armament(
        mut self,
        armament: AssaultArmament,
        damage_fall_off_factor: f32,
    ) -> Self {
        self.armament = armament;
        self.damage_fall_off_factor = damage_fall_off_factor;
        self
    }

    /// `if (v4 > 1) --v4;` в конце блока дальности всех четырёх тел: `0` и `1` не трогаются, остальное теряет единицу
    /// (с `>=` вместо `>` пистолет с дальностью `1` стал бы `0`).
    #[must_use]
    pub const fn effective_range(range: i32) -> i32 {
        if range > 1 {
            range - 1
        } else {
            range
        }
    }

    /// Дальность компаратора ПЕРСОНЫ до [`Self::effective_range`] (`sub_5B3880`, `0x5B38DD`-`0x5B3912`).
    ///
    /// ```asm
    /// 0x005b38dd  cmp  eax, 1              ; item type == 1 (firearm)
    /// 0x005b38e0  jne  0x5b3914
    /// 0x005b38e4  call 0x538050            ; the cartridge loaded in it (item+24)
    /// 0x005b38e9  test eax, eax
    /// 0x005b38eb  je   0x5b3914            ; NO CARTRIDGE -> the range stays ZERO
    /// 0x005b38f6  call 0x537fb0            ; weapon row's `range`
    /// 0x005b390d  call 0x537fb0            ; cartridge row's `range`
    /// 0x005b3912  add  edi, eax
    /// ```
    ///
    /// * `sub_537FB0` отдаёт `*(this + 29)`, dword строки `+116` — колонку `range`: `sub_5401D0` кладёт её через пару
    ///   `dword_7042CC`/`dword_7042D0` в `[ebx + 0x74]` (`0x005407a7`), пару `sub_542F90` берёт из литерала `"range"`
    ///   (`00542F90_sub_542F90.c:427`/`:436`). Итого `range` из `weapons.txt` плюс `range` из `ammunition.txt`;
    /// * у незаряженного оружия дальность ноль (`je` пропускает сумму), и тело с пустым оружием считает все клетки вне дальности: так в движке.
    ///
    /// Ветка типа `4` (граната, `v4 = (int)sub_527CC0(item)`) не воспроизведена: у порта нет аксессора дальности броска,
    /// тело с одними гранатами проходит здесь с дальностью ноль.
    #[must_use]
    pub const fn person_range(weapon_range: i32, cartridge_range: Option<i32>) -> i32 {
        match cartridge_range {
            Some(cartridge) => weapon_range + cartridge,
            None => 0,
        }
    }

    /// `true`, когда `candidate` заменяет `best`: единственный вызов редуктора ([`pick_best`], `sub_5B48A0`), разведённый по `operator()` класса.
    #[must_use]
    pub fn prefers(&self, kind: HexComparatorKind, candidate: [f32; 2], best: [f32; 2]) -> bool {
        match kind {
            HexComparatorKind::Fixed => self.fixed_prefers(candidate, best),
            HexComparatorKind::Patrol => self.patrol_prefers(candidate, best),
            HexComparatorKind::Assault => self.assault_prefers(candidate, best),
            HexComparatorKind::WalkingTech => self.walking_tech_prefers(candidate, best),
        }
    }

    /// `FixedHexComparator::operator()`: `sub_5B3880`, 784 байта.
    ///
    /// ```text
    /// dc = dist(candidate, TARGET);  db = dist(best, TARGET)
    /// if (range >= dc && db >  range) return true      // candidate can shoot, best cannot
    /// if (dc >  range && range >= db) return false     // best can shoot, candidate cannot
    /// return dist(best, OWNER) > dist(candidate, OWNER)
    /// ```
    ///
    /// Направление развязки `0x5B3B80` (`comiss xmm0, [ebp+8]; seta al`, `xmm0` — расстояние лучшего до точки
    /// владельца): `best > candidate` побеждает, то есть побеждает кандидат БЛИЖЕ к месту, где тело стояло при
    /// сборке компаратора («стационар не сходит с места»). Оба гейта берут `>=` с одной стороны и `>` с другой, так что кандидат ровно на `range` стреляет.
    #[must_use]
    pub fn fixed_prefers(&self, candidate: [f32; 2], best: [f32; 2]) -> bool {
        let dc = plane_distance(candidate, self.target);
        let db = plane_distance(best, self.target);
        if self.range >= dc && db > self.range {
            return true;
        }
        if dc > self.range && self.range >= db {
            return false;
        }
        plane_distance(best, self.owner) > plane_distance(candidate, self.owner)
    }

    /// `PatrolHexComparator::operator()`: `sub_5B3C10`, 1145 байт.
    ///
    /// ```text
    /// dc = dist(candidate, TARGET);  db = dist(best, TARGET)
    /// if (range >= dc && db >  range) return true      // in range beats out of range
    /// if (dc >  range && range >= db) return false
    /// if (dc <= range || db <= range)                  // ...i.e. BOTH in range by now
    ///     return dist(candidate, OWNER) >= dist(best, OWNER)
    /// return dc >= db                                  // both out of range: measured to the TARGET
    /// ```
    ///
    /// Ловушка: обе развязки сравнивают кандидата с лучшим, тогда как [`Self::fixed_prefers`] сравнивает лучшего
    /// с кандидатом; перенос из Hex-Rays без взгляда на порядок операндов переворачивает одну из них, и тест по
    /// той же ошибочной формуле проходит. Два слота стека — scratch, которым тело затёрло свои аргументы:
    ///
    /// ```asm
    /// ; both out of range -- the reference point is [esi+0x18] = this+24 = the TARGET
    /// 0x005b3f8a  mov  eax, [ebp + 8]      ; the CANDIDATE cell...
    /// 0x005b3fa8  fstp dword ptr [ebp + 8] ; ...its distance lands in [ebp+8]
    /// 0x005b3fc6  fstp dword ptr [ebp + 0xc]   ; the BEST's in [ebp+0xc]
    /// 0x005b3fd3  comiss xmm0, [ebp + 0xc] ; xmm0 = the CANDIDATE's
    /// 0x005b3fd9  setae al                 ; -> dist(candidate) >= dist(best)
    ///
    /// ; both in range -- the reference point is [esi+0xc] = this+12 = the OWNER
    /// 0x005b4079  comiss xmm0, [ebp + 0xc] ; same shape, same direction
    /// 0x005b407f  setae al
    /// ```
    ///
    /// У `FixedHexComparator` (`0x5B3B80 comiss xmm0, [ebp+8]` / `seta`, `xmm0` — расстояние ЛУЧШЕГО) наоборот: патрульное
    /// тело предпочитает клетку ДАЛЬШЕ от места, где стояло, фиксированное БЛИЖЕ. `>=` вместо `>`: при равноудалённых
    /// кандидатах побеждает ПОСЛЕДНИЙ в скане, у `fixed` с `>` ПЕРВЫЙ.
    #[must_use]
    pub fn patrol_prefers(&self, candidate: [f32; 2], best: [f32; 2]) -> bool {
        let dc = plane_distance(candidate, self.target);
        let db = plane_distance(best, self.target);
        if self.range >= dc && db > self.range {
            return true;
        }
        if dc > self.range && self.range >= db {
            return false;
        }
        if dc <= self.range || db <= self.range {
            return plane_distance(candidate, self.owner) >= plane_distance(best, self.owner);
        }
        dc >= db
    }

    /// `WalkingTechHexComparator::operator()`: `sub_5B4130`, 476 байт.
    ///
    /// ```text
    /// dc = dist(candidate, TARGET);  db = dist(best, TARGET)
    /// if (range >= dc && db >  range) return true
    /// if (dc >  range && range >= db) return false
    /// if (dc >  range && db >  range) return db > dc          // BOTH out of range: close in
    /// return dist(best, OWNER) > dist(candidate, OWNER)       // both in range: stay put
    /// ```
    ///
    /// Третьей ветки у `FixedHexComparator` нет, и в ней вся разница: вне досягаемости шагающая техника тянется
    /// к цели, а неподвижный страж жмётся к посту.
    ///
    /// ```asm
    /// 0x005b4233  comiss xmm1, xmm0        ; xmm1 = dc, xmm0 = range
    /// 0x005b4236  jbe  0x5b424e            ; dc <= range -> the owner tail
    /// 0x005b4238  comiss xmm2, xmm0        ; xmm2 = db
    /// 0x005b423b  jbe  0x5b424e
    /// 0x005b423f  comiss xmm2, xmm1        ; both out of range...
    /// 0x005b4244  seta al                  ; ...-> db > dc, nearer to the TARGET wins
    /// ...
    /// 0x005b4296  movss xmm0, [edi + 0xc]  ; the tail's reference is this+12 = the OWNER
    /// 0x005b42e1  movss xmm0, [ebp + 0xc]  ; = dist(BEST, owner)
    /// 0x005b42eb  comiss xmm0, [ebp + 8]   ; vs dist(CANDIDATE, owner)
    /// 0x005b42f1  seta al                  ; -> best > candidate, NEARER wins (as `fixed`)
    /// ```
    ///
    /// `range` здесь не оружейная: класс не трогает `sub_516A10(body, 5)` и таблицы оружия, его `v4` — слот 7
    /// сущности (`sub_5B23E0` -> `sub_516690`, строка `tech.txt`, которую порт читает через
    /// [`crate::logic::people::TechInfo::as_weapon`]); имя колонки в корпусе не найдено. Её подаёт
    /// вызывающий (`level::scene::GameScene::ai_weapon_range`), «оружейная дальность» — это чтение, не доказанное имя.
    #[must_use]
    pub fn walking_tech_prefers(&self, candidate: [f32; 2], best: [f32; 2]) -> bool {
        let dc = plane_distance(candidate, self.target);
        let db = plane_distance(best, self.target);
        if self.range >= dc && db > self.range {
            return true;
        }
        if dc > self.range && self.range >= db {
            return false;
        }
        if dc > self.range && db > self.range {
            return db > dc;
        }
        plane_distance(best, self.owner) > plane_distance(candidate, self.owner)
    }

    /// ХВОСТ `AssaultHexComparator::operator()` (`sub_5B31E0`), блок `0x5B3645`-`0x5B3695`.
    ///
    /// ```text
    /// dc = dist(candidate, TARGET);  db = dist(best, TARGET)
    /// if (dc >  5.0 && db >  5.0) return db >  dc     // outside: come closer
    /// if (dc <= 5.0 && db <= 5.0) return db <= dc     // inside: back off
    /// return db > 5.0                                // one of each: the one inside 5.0 wins
    /// ```
    ///
    /// Идеальная клетка как можно ближе к `5.0` СНИЗУ: дистанция стояния, не прижимание. Hex-Rays склеивает
    /// два 32-битных аргумента тела в один фальшивый `__int64`, и порядок операндов по псевдокоду не прочесть:
    ///
    /// ```asm
    /// 0x005b3645  movss  xmm0, [0x68b200]  ; 00 00 a0 40 = 5.0f
    /// 0x005b364d  movss  xmm2, [ebp - 0xc] ; v52 = dist(CANDIDATE, target)
    /// 0x005b3655  movss  xmm1, [ebp + 8]   ; = dist(BEST, target)
    /// 0x005b3661  comiss xmm1, xmm2 / seta   ; both > 5.0  -> db > dc
    /// 0x005b367a  comiss xmm1, xmm2 / setbe  ; both <= 5.0 -> db <= dc
    /// 0x005b3689  comiss xmm1, xmm0 / seta   ; one of each -> db > 5.0
    /// ```
    ///
    /// Хвост достигается только когда ключи перед ним дали ничью; `sub_5B31E0` лексикографична, [`Self::assault_prefers`] — целое тело, а это
    /// отдельная функция, потому что она последняя инстанция каждого пути.
    #[must_use]
    pub fn assault_standoff(&self, candidate: [f32; 2], best: [f32; 2]) -> bool {
        let dc = plane_distance(candidate, self.target);
        let db = plane_distance(best, self.target);
        if dc > ASSAULT_STANDOFF && db > ASSAULT_STANDOFF {
            return db > dc;
        }
        if dc <= ASSAULT_STANDOFF && db <= ASSAULT_STANDOFF {
            return db <= dc;
        }
        db > ASSAULT_STANDOFF
    }

    /// `AssaultHexComparator::operator()` целиком: `sub_5B31E0`, `0x5B31E0`-`0x5B369A`.
    ///
    /// ```text
    /// dc = dist(candidate, TARGET);  db = dist(best, TARGET)
    ///
    /// // K1 -- a GRENADE only: "can I even reach from there"
    /// if grenade:
    ///     t = max(throw_distance - 1.0, 1.0)
    ///     if (t > dc) != (t > db) return t > dc
    ///     // otherwise both K2 flags end up equal, whichever way K1 went -> fall to the tail
    ///
    /// // K2 -- a FIREARM only: "is the shot still worth taking from there"
    /// if firearm && W != 0:
    ///     R   = weapon.basic_damage + cartridge.basic_damage
    ///     v(d)= R - d * W / damage_fall_off_factor          // sub_527130
    ///     thr = ai_min_damage * R                            // ai[+416], 0.5 on shipped data
    ///     if (v(dc) > thr) != (v(db) > thr) return v(dc) > thr
    ///
    /// return assault_standoff(candidate, best)               // the 5.0 ring
    /// ```
    ///
    /// K2 — УРОН НА ЭТОЙ ДИСТАНЦИИ, не «в дальности / вне»: `sub_527130` это четыре SSE-инструкции
    /// (`0x527130`-`0x527157`), `arg1 - arg0 * arg2 / [0x703F0C]`, базовый урон минус затухание.
    ///
    /// Порядок операндов, который переворачивается молча:
    ///
    /// ```asm
    /// 0x005b3510  comiss xmm0, [ebp - 0xc] / seta   ; xmm0 = t, [ebp-0xc] = dc  -> K1c = t > dc
    /// 0x005b3517  comiss xmm0, [ebp + 8]   / seta   ; [ebp+8] = db              -> K1b = t > db
    /// 0x005b3443  comiss xmm0, xmm1        / seta   ; xmm0 = v(dc), xmm1 = thr  -> K2c
    /// 0x005b3467  comiss xmm0, xmm1        / seta   ; xmm0 = v(db)              -> K2b
    /// 0x005b3538  cmp al, [ebp - 3]  / jne 0x5b368f ; K1c != K1b -> return K1c (al is already it)
    /// 0x005b3544  cmp bl, cl         / je  0x5b3635 ; K2c != K2b -> return K2c
    /// ```
    ///
    /// Оба аргумента затираются своими расстояниями до всего этого (`0x5B32E8 fstp dword ptr [ebp + 8]`), поэтому
    /// порядок по псевдокоду не прочесть ([`Self::assault_standoff`]).
    ///
    /// Ключ K3 не воспроизведён, и это не отступление, а недостижимое в ОРИГИНАЛЕ: K3 («шанс попадания не меньше
    /// `ai[+420]`», `sub_527930`) считается ТОЛЬКО когда два флага K2 РАСХОДЯТСЯ (`0x5B3470 cmp byte ptr [ebp-1], cl` /
    /// `0x5B3473 je 0x5B34C4` пропускает блок при равенстве), а СРАВНИВАЕТСЯ только когда они СОВПАДАЮТ
    /// (`0x5B3544 cmp bl, cl` / `0x5B3546 je 0x5B3635`, `bl`/`cl` перезагружены из тех же слотов `0x5B3532`/`0x5B3535`).
    /// Множества не пересекаются: на любом пути к `cmp bh, [ebp-6]` оба флага K3 всё ещё нули пролога, а где не нули,
    /// функция уже вернулась. `sub_527930` зовётся дважды за сравнение, результат всякий раз выбрасывается; почти
    /// наверняка баг 1.64 (охрана читается так, будто хотела `==`). `sub_527930` — обычный `__cdecl` с тремя
    /// стековыми аргументами (пролог `55 8bec 83ec2c`, чистка 24 байт на два вызова `0x5B3492 add esp, 0x18`);
    /// регистры в сигнатуре Hex-Rays вымышлены.
    ///
    /// Ветка техники не воспроизведена, потому что в оригинале падает: `0x5B3557` (в сущности нет персоны) идёт той
    /// же формой по `+132`/`+172` из `tech.txt` и зовёт `sub_5B23E0` дважды с явно обнулённым `ecx` (`0x5B35F2` и
    /// `0x5B3611`, байты `33c9`), разыменовывая `*(int*)0x0C`; `AssaultTechEnemyNode` при перепозиционировании
    /// получает access violation. ОТСТУПЛЕНИЕ: порт отвечает [`AssaultArmament::None`] для техники и идёт в хвост.
    #[must_use]
    pub fn assault_prefers(&self, candidate: [f32; 2], best: [f32; 2]) -> bool {
        let dc = plane_distance(candidate, self.target);
        let db = plane_distance(best, self.target);
        match self.armament {
            AssaultArmament::Grenade { throw_distance } => {
                // `0x5B34F4 subss`, `0x5B3509 cmovbe`: `max(throw - 1.0, 1.0)`.
                let reach = (throw_distance - 1.0).max(1.0);
                let key_candidate = reach > dc;
                let key_best = reach > db;
                if key_candidate != key_best {
                    return key_candidate;
                }
                // Обе в досягаемости: `0x5B3529` ставит оба флага K2 в `1`; обе вне: остаются нулями. В обоих случаях K2 ничья, решает хвост.
            }
            AssaultArmament::Firearm { damage, falloff } => {
                // `0x5B335B ucomiss` против `[0x682C0C]` (`00 00 00 00`): патрон без falloff делает оба флага K2 единицей, K2 ничья (58 из 61 патрона).
                if falloff != 0.0 {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "the engine's own `cvtdq2ps` on the summed int damage"
                    )]
                    let full = damage as f32;
                    let threshold = self.damage_frac * full;
                    // `sub_527130`: `R - d * W / damage_fall_off_factor`.
                    let left =
                        |distance: f32| full - distance * falloff / self.damage_fall_off_factor;
                    let key_candidate = left(dc) > threshold;
                    let key_best = left(db) > threshold;
                    if key_candidate != key_best {
                        return key_candidate;
                    }
                }
            }
            // Пустые руки, незаряженное оружие или предмет другого типа: флаги нули пролога, `0x5B3319 je 0x5B3645` ведёт в хвост.
            AssaultArmament::None => {}
        }
        self.assault_standoff(candidate, best)
    }
}
