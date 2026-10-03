//! Фон главного меню: пул шумов, случайный ряд, тик.

use super::*;

// -- Амбиент главного меню ≙ External+0x0C/+0x28 (noise.txt / thunder.txt) ----------------------
//
// Разведка R5g (спека script-coverage W5g, копия /tmp/kdr_w5c.exe, idalib; все адреса — [ДИЗ],
// инструкции перечитаны сырым дизассемблером):
//
// * Конструктор оболочки меню `External` (`sub_477860`) сразу после установки vtable строит
//   ДВА амбиент-члена: `ecx = this+0x0C` с `scripts/interface/noise.txt`, затем `ecx =
//   this+0x28` с `scripts/interface/thunder.txt` [ДИЗ 0x477893..0x4778b9]. Класс владельца —
//   `CutInRelay` (`sub_477610`: `new(0x44)` → External на `+0x0C`).
// * Читатель `sub_478110` [ДИЗ, вся функция]: `this+0` — имя файла; `this+4..0xC` —
//   `vector<Sample*>` (пул); `this+0x10 = 10.0f` (`0x41200000`); `this+0x14 = 0`;
//   `this+0x18 = 40`. Строки `i = 1..row_count`: строка без колонок пропускается, ПУСТАЯ
//   `cell(i,0)` обрывает чтение (`jz loc_47827E`), иначе сэмпл `sub_48CAC0(mgr, cell(i,0),
//   "COMMON", 1.0f)` — и push_back в пул. После цикла: `columns(row 0) > 1` → `this+0x18 =
//   atoi(cell(0,1))` [ДИЗ 0x478284..0x4782b4] — период читается из ЗАГОЛОВОЧНОЙ строки
//   (`Sample Description<TAB>30`).
// * Тикер — слот 2 `External` (`sub_47A7A0`): каждый кадр зовёт `sub_47B430` на ОБОИХ
//   членах [ДИЗ 0x47a7c8..0x47a7d3], а `sub_47B430` [ДИЗ, вся функция]:
//   ```text
//   пул пуст                    -> ничего
//   next_fire == 0.0            -> next_fire = now           ; первый кадр
//   now - next_fire <= delay    -> ничего                    ; comiss + jbe
//   иначе:  WidgetSoundMgr::Player->play(pool[rand() % n])   ; равномерный выбор
//           next_fire = now
//           delay = (float)(rand() % period + 10)            ; idiv + add 0Ah
//   ```
//   Часы `now` — глобальные `dword_70D960` (те же, что у титров); плеер — ТОТ ЖЕ синглтон
//   `dword_70D8D8`/`sub_45B7D0`, что играет кнопки меню (W2).
// * [ДАН] Шипнутые файлы: `Noise.txt` — 13 сэмплов, период 30; `Thunder.txt` — 3, период 15.
//   Интервал следующего удара: шум `[10, 39]` с, гром `[10, 24]` с, дефолт (без числа в
//   заголовке) — `[10, 49]` с.
//
// ⚠️ [ВЫВ] Две несводимости, честно: (1) `rand()` — CRT MSVCR110, глобальный и где-то
// засеянный; бит-в-бит его не воспроизвести, порт держит СВОЙ сидируемый генератор
// (равномерный `value % n`, как `div`/`idiv` оригинала). (2) часы порта — накопленный `dt`
// тика сцены, а не глобальные `dword_70D960`: у `MenuScene` других часов нет.

/// Блок `interface.seng`, поверх которого амбиент играет свои файлы, — литерал `"COMMON"`
/// из `sub_48CAC0`/`sub_48C5C0` [ДИЗ 0x47822d]. В шипнутом `interface.seng` это
/// `effect COMMON { no3D; file "bad.wav"; }` — файл блока перекрывается вариантом.
pub(crate) const AMBIENT_BLOCK: &str = "COMMON";

/// Период по умолчанию — литерал `mov dword ptr [ebx+18h], 28h` [ДИЗ 0x478173].
pub(crate) const AMBIENT_PERIOD_DEFAULT: u32 = 40;

/// Первый интервал — литерал `mov dword ptr [ebx+10h], 41200000h` (= 10.0f) [ДИЗ 0x478165].
pub(crate) const AMBIENT_DELAY_FIRST: f32 = 10.0;

/// Прибавка к остатку `rand() % period` — `add edx, 0Ah` [ДИЗ 0x47b4bf].
pub(crate) const AMBIENT_DELAY_FLOOR: u32 = 10;

/// Один амбиентный пул ≙ объект `sub_478110` (поля `+4..+0xC` пул, `+0x10` интервал,
/// `+0x14` следующий удар, `+0x18` период).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AmbientPool {
    /// Пути сэмплов (`cell(i,0)` строк 1..N) — то, что уходит в
    /// [`WidgetSoundPlayer::play_ambient`] и в журнал имён.
    pub samples: Vec<String>,
    /// `atoi(cell(0,1))` заголовка, дефолт [`AMBIENT_PERIOD_DEFAULT`].
    pub period: u32,
    /// Текущий интервал до следующего удара, секунды (пишется и читается только тикером).
    pub delay_secs: f32,
    /// Время следующего удара по часам сцены; `None` ≙ «ещё не тикали» (оригинал: `0.0`).
    pub next_fire: Option<f32>,
}

impl Default for AmbientPool {
    fn default() -> Self {
        Self {
            samples: Vec::new(),
            period: AMBIENT_PERIOD_DEFAULT,
            delay_secs: AMBIENT_DELAY_FIRST,
            next_fire: None,
        }
    }
}

impl AmbientPool {
    /// ≙ `sub_478110` минус построение сэмплов (порт строит их в момент игры): CP1251,
    /// записи кончаются CRLF, поля — TAB. Три правила читателя [ДИЗ, вся функция]:
    /// строка 0 — заголовок (`columns > 1` → период = `atoi(cell(0,1))`); строка БЕЗ
    /// колонок — пропуск (`jz 0x478259`); строка с ПУСТОЙ `cell(i,0)` — обрыв чтения
    /// (`jz 0x47827E`). Через [`crate::logic::table::Table`] писать нельзя: тот ВЫБРАСЫВАЕТ
    /// строки-разделители, а здесь пустая строка — управление потоком чтения.
    pub(crate) fn parse(bytes: &[u8]) -> Self {
        let mut pool = Self::default();
        let text = mll_core::text::decode_cp1251(bytes);
        for (index, line) in text.split("\r\n").enumerate() {
            let fields: Vec<&str> = line.split('\t').collect();
            if index == 0 {
                if fields.len() > 1 {
                    pool.period = ambient_atoi(fields[1]);
                }
                continue;
            }
            if fields.len() == 1 && fields[0].is_empty() {
                continue;
            }
            if fields[0].is_empty() {
                break;
            }
            pool.samples.push(fields[0].to_owned());
        }
        pool
    }
}

/// `atoi` той же формы, что у слотов раскладки ([`crate::logic::slots`]): нечисловая или
/// пустая ячейка — ноль, паники нет ни на каком файле.
pub(super) fn ambient_atoi(cell: &str) -> u32 {
    let digits: String = cell
        .trim()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().unwrap_or(0)
}

/// Сидируемый генератор ≙ CRT `rand()` [ВЫВ]: равномерность та же (`value % n`), поток —
/// свой (xorshift32), чтобы тесты и реплеи были детерминированы.
#[derive(Clone, Debug)]
pub(crate) struct AmbientRng {
    pub(super) state: u32,
}

impl AmbientRng {
    pub(crate) fn new(seed: u32) -> Self {
        // Нулевое состояние xorshift не ходит — подмешиваем нечётную константу.
        Self {
            state: seed.wrapping_mul(2_669_970_391).wrapping_add(1) | 1,
        }
    }

    pub(super) fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x
    }

    /// `rand() % n` тикера (`div esi` / `idiv [esi+18h]`). `n == 0` у оригинала — деление
    /// на ноль (период 0 в файле); порт отрезает его до 1, как уже делает раскладка иконок.
    pub(crate) fn below(&mut self, n: u32) -> u32 {
        self.next_u32() % n.max(1)
    }
}

/// Один шаг амбиента ≙ `sub_47B430` [ДИЗ, вся функция]: решил ли тик ударить, и если да —
/// какой сэмпл играть. Часы (`now`, секунды) подаёт владелец — у оригинала это глобальные
/// `dword_70D960`, у сцены — накопленный `dt`.
pub(crate) fn ambient_tick(
    pool: &mut AmbientPool,
    now: f32,
    rng: &mut AmbientRng,
) -> Option<String> {
    if pool.samples.is_empty() {
        return None;
    }
    let next = match pool.next_fire {
        None => {
            pool.next_fire = Some(now);
            return None;
        }
        Some(next) => next,
    };
    if now - next <= pool.delay_secs {
        return None;
    }
    let pick = pool
        .samples
        .get(rng.below(pool.samples.len() as u32) as usize)
        .cloned();
    pool.next_fire = Some(now);
    let spread = rng.below(pool.period) + AMBIENT_DELAY_FLOOR;
    pool.delay_secs = spread as f32;
    pick
}

/// Оба пула + часы + генератор ≙ пара членов `External+0x0C/+0x28` и его слот 2.
#[derive(Debug)]
pub(crate) struct MenuAmbient {
    pub(super) noise: AmbientPool,
    pub(super) thunder: AmbientPool,
    pub(super) clock_secs: f32,
    pub(super) rng: AmbientRng,
}

impl MenuAmbient {
    /// Сид — время запуска: оригинал сеет CRT `rand` где-то при старте процесса [ВЫВ].
    pub(crate) fn new(noise: AmbientPool, thunder: AmbientPool, seed: u32) -> Self {
        Self {
            noise,
            thunder,
            clock_secs: 0.0,
            rng: AmbientRng::new(seed),
        }
    }

    /// Пустой амбиент — для тестов и деградации без данных.
    pub(crate) fn silent() -> Self {
        Self::new(AmbientPool::default(), AmbientPool::default(), 0)
    }

    /// Слот 2 `External` (`sub_47A7A0`): прогнать часы и тикнуть оба пула. Порядок —
    /// оригинала: сначала noise, потом thunder [ДИЗ 0x47a7c8..0x47a7d3].
    pub(crate) fn tick(&mut self, dt: Duration, player: &mut WidgetSoundPlayer) {
        self.clock_secs += dt.as_secs_f32();
        let now = self.clock_secs;
        if let Some(sample) = ambient_tick(&mut self.noise, now, &mut self.rng) {
            player.play_ambient(&sample);
        }
        if let Some(sample) = ambient_tick(&mut self.thunder, now, &mut self.rng) {
            player.play_ambient(&sample);
        }
    }
}

/// Прочитать один амбиентный пул из `Scripts/interface/<имя>.txt` — тот же путь, по которому
/// лежат и листы экранов (у оригинала — литералы `scripts/interface/noise.txt` и
/// `scripts/interface/thunder.txt` [ДИЗ 0x477893/0x4778ad]).
pub(super) fn read_ambient_pool(assets: &Assets, name: &str) -> AmbientPool {
    let path = assets.screen_file(name);
    match std::fs::read(&path) {
        Ok(bytes) => AmbientPool::parse(&bytes),
        Err(error) => {
            eprintln!(
                "kdr menu: ambient {name}.txt ({}) не читается: {error}",
                path.display()
            );
            AmbientPool::default()
        }
    }
}

/// Сид амбиентного генератора — наносекунды старта сцены.
pub(super) fn ambient_seed() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.subsec_nanos())
        .unwrap_or(0)
}
