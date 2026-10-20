//! Болтовня: пул `random sound` схемы, циклический тикер `sub_44A570`, текущий голос банка, речь.

/// Нижняя доля периода болтовни при назначении следующего срока: `(rand01·0.2 + 0.9)·период`,
/// `{ДИЗ sub_44A570}` `double 0.9` по VA `0x6849F0` (порт считает во `f32`).
pub(super) const CHATTER_JITTER_BASE: f32 = 0.9;
/// Размах случайной доли периода болтовни: `double 0.2` по VA `0x682110` (`{ДИЗ sub_44A570}`).
pub(super) const CHATTER_JITTER_SPAN: f32 = 0.2;
/// Предел перебросов жребия, пока выпадает прошлая запись: число порта (у оригинала цикл без
/// предела), страховка от бесконечного цикла на испорченном генераторе.
pub(super) const CHATTER_REROLL_GUARD: i32 = 64;

/// Запись `random sound` одной схемы: что и как часто говорить ([`SoundBridge::tick_scheme_chatter`]).
#[derive(Clone, Copy)]
pub struct ChatterPool<'a> {
    /// Номер тела: голосовой банк свой у каждого тела.
    pub body: usize,
    /// Имя схемы тела (для журнала `kdr voice:`).
    pub scheme: &'a str,
    /// Имена cue ячейки в порядке файла.
    pub names: &'a [String],
    /// Число после `=`: период в секундах.
    pub period: f32,
    /// Плоская (`2d:`) или позиционная (`3d:`) запись.
    pub flat: bool,
    /// Позиция тела для позиционной записи.
    pub position: [f32; 3],
    /// Колонка `Priority` строки (`random sound` — `1`).
    pub priority: i32,
    /// Внешний запрет: окно реплики или сценка скрипта. `{ВЫВ}` замер владельца по оригиналу: болтовня не звучит поверх `say`/`sscene`; действует как флаг «перенести» оригинала (дедлайн уезжает вперёд).
    pub hold: bool,
}

/// Таймер одной записи `random sound` банка схемы.
#[derive(Default)]
pub(super) struct SchemeChatter {
    /// `*(this+17)`: дедлайн. Запись создаётся нулём (`{ДАН}`), но порт при первом тике ставит его как при переносе: `{ВЫВ}` замер владельца — при входе на карту болтовни нет, она возникает при простое ([`SoundBridge::tick_scheme_chatter`]).
    pub(super) next_at: f32,
    /// Дедлайн уже назначен.
    pub(super) armed: bool,
    /// `*(this+4)`: прошлый индекс, `None` = `-1`.
    pub(super) last: Option<usize>,
}

/// Состояние тикера `sub_44A570`: период `*(this+3)`, прошлый индекс `*(this+4)` (`-1` = не
/// играли), байты `+4`/`+5` — флаги 2D/CYCLED, дедлайн `*(this+17)`, записи `*(this+5)..*(this+6)`
/// по 12 байт — имена cue. Жребий — СВОЙ сеяный LCG (тот же MSVC-генератор, что у частиц
/// `level::particles`): оригинал крутит общий `rand()`, честное совпадение невозможно и не
/// заявляется — заявлен детерминизм порта для тестов и захвата.
pub(super) struct CycledChatter {
    /// Имена cue в порядке файла; `sounds/units/<имя>.wav` строит [`unit_variant_path`].
    pub(super) names: Vec<String>,
    /// Период в секундах («=600» ячейки `random sound` у `player`).
    pub(super) interval: f32,
    /// Байт `+4` пула: плоская ветка — `sub_448890`, позиционная — `sub_448930`.
    pub(super) flat: bool,
    /// Позиция тела для позиционного банка; у плоского не читается.
    pub(super) position: [f32; 3],
    /// `*(this+4)`: индекс прошлой записи, `None` = `-1`.
    pub(super) last: Option<usize>,
    /// `*(this+17)`: время следующего жребия.
    pub(super) next_at: f32,
    /// Сеяный генератор жребия и джиттера.
    pub(super) rng: crate::logic::rng::CrtRand,
}

/// Слот «что звучит сейчас» одного банка — запись оригинала `+0x20` байтами наружу.
pub(super) struct CurrentVoice {
    /// Имя образца, ушедшее в микшер, и его приоритет (`запись+0x40` банка).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub(super) variant: String,
    pub(super) priority: i32,
    /// Живой голос, если звуковую систему удалось поднять; `None` — доиграла мгновенно.
    pub(super) voice: Option<muffle::Emitter>,
}

/// ≙ `WidgetSoundMgr::Reference` (`sub_48CAC0` строит его безусловно) плюс живой голос в его поле
/// `+8`, который заводит `Player::vt[1]` (`sub_48CE90`) и только если `ISound` поднят. Без звуковой
/// системы у оригинала остаётся дескриптор без голоса,
/// и хвост `sub_45D720` всё равно проходит по нему целиком.
pub(super) struct Speech {
    /// Имя образца — то, что ушло в `sub_48CAC0` (диагностика и тестовый шов).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub(super) variant: String,
    /// `Reference+8`: живой голос, если удалось завести.
    pub(super) voice: Option<muffle::Emitter>,
}
