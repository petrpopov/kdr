# 2026-07-22 — 2026-07-27. Движковые DLL и лаунчер

Эпоха, в которой был принят курс на полный порт на Rust и снизу вверх закрыт весь движковый стек:
`mll_fs` → `mll_core` → `Storage` → `muffle` / `vis` → `vis_mesh`, плюс первый исполняемый файл —
`StartUp.exe` (`skin_ui` + `startup`). `mutual` отложен с обоснованием. Всё, что было до этого
(`Options` на C++ и фреймворк дифференциального оракула), осталось как история exe-трека.
Заканчивается эпоха на моменте, когда все 7 движковых модулей и лаунчер портированы, а работа над
рендерером уровней (`kdgame` M2) ещё не началась.

Источник — `HANDOFF.md`; здесь только то, что в нём зафиксировано.

## Архитектурное решение (2026-07-22)

Авторитетная спека: `docs/superpowers/specs/2026-07-22-full-port-rust-architecture-and-mll_fs.md`.

* **Порт целиком пишется на Rust.** Модель — «переписать всё и проверить оракулом», а НЕ
  ABI-совместимая замена: `kdgame.exe` тоже переписывается, поэтому наши модули общаются через новые
  чистые Rust-интерфейсы. Оракул — сравнение выходов во время разработки, никогда не рантайм-мост
  ⇒ ни STLport, ни MSVC, ни ABI-ограничений.
* **Cargo workspace**, один крейт на движковый модуль (`crates/<module>/`), один финальный бинарник
  `game` (статическая линковка, никаких DLL-границ между нашими модулями).
* **7 движковых модулей:** `mll_fs` → `mll_core`/`storage`/`mutual` → `muffle` (аудио)/`vis`/
  `vis_mesh` (3D) → затем exe (`kdgame`).
* **6 сторонних библиотек ЗАМЕНЯЮТСЯ, а не портируются:** stlport→`std`, boost_regex→`regex`,
  zlib→`miniz_oxide`, antlr→свой парсер на Rust, ijl10→`jpeg-decoder`/выброс (JPEG-ассетов нет),
  BINKW32→рантайм-декод через `ffmpeg` (все `.bik` — Bink1 `BIKi`). `ijl10` и `BINKW32` нужны только
  на уровне `kdgame.exe` — ни одна движковая DLL их не использует.
* **Port ledger** на крейт (`oracle/portmap.json`): оригинальный **манглированный экспорт** → наш
  Rust-символ → оракул → статус. Это одновременно межсессионный «розеттский камень» для будущего
  порта `kdgame` и чеклист полноты (все N экспортов).
* Чистый **safe** Rust для логики (`#![forbid(unsafe_code)]`), pure-Rust зависимости, `cargo test`
  на macOS (в повседневном цикле ни VM, ни Frida, ни C-тулчейна).

`CLAUDE.md` на тот момент всё ещё описывал более ранний подход C++/mingw «Track-A Windows-only» —
для движкового порта Rust-спека его отменяет.

**Критерий готовности модуля (4 пункта, спека §13):** `cargo test` · оракул ·
`tools/check_exports.py <dll> <portmap.json>` PASS · `fmt`/`clippy`.

**Рецепт запуска нового модуля:** `git checkout -b feat/<m>`, recon через idalib
(`tools/ida_dump.py`), `superpowers:writing-plans`, дальше `docs/00-canonical-module-flow.md`.
Шаблон для копирования — `crates/mll_fs/`.

## `mll_fs` — пилот, полный direct-call оракул

Крейт `crates/mll_fs/`, pure safe Rust (`#![forbid(unsafe_code)]`). Первый проход смержен в
`94d7bd1`; полный оракул — ветка `feat/mll_fs-oracle-full`.

**Портировано (все классы):** `crc32`, `zipcrypto` (PKWARE), `inflate` (`miniz_oxide`),
`zip_archive`, `pak` (чтение; read-only `SubFs` с регистронезависимым точным поиском и обходом
центрального каталога), `fs_path`, `mask`, трейт `SubFs`, `hdd_sub_fs` (диск + итератор), `file_id`,
`system` (монтирование/резолв/итерация), `cache`, `fs_guider`.

**Ключевые находки:**
* Путь чтения `.pak` — **стандартный ZIP** (ZipCrypto + метод 0/8 deflate), а `Data_unpacked/` —
  байт-точный ground truth ⇒ основному оракулу не нужны ни VM, ни оригинальная DLL.
* `.pak` **только на чтение** — записи в `zip_sub_fs` бросают исключение.
* `is_valid(name)` = «маска СОВПАДАЕТ», а не «маска компилируется».
* `file_exists` истинно и для каталогов (точный регистронезависимый поиск, каталоги хранятся как
  `foo/`).
* `date()`: у zip это DOS-время, интерпретируемое как **локальное** (зависит от TZ хоста), против
  нашего UTC; у hdd — точный mtime. Отсутствующие пути дают чистый или мусорный результат в
  зависимости от файловой системы.

**Чем проверено.** Байт-точный `data_unpacked_oracle` **203/203** (проверен саботажем) · `hdd`
(реальный temp-каталог) · `system`/`cache`/`file_id` (поведенческие) · **`direct_call_replay`
(4 теста) против ОРИГИНАЛЬНОЙ `mll_fs.dll`**: `fs_path` (14 голденов), `mask_regex` (50),
`zip_sub_fs` (19, под env-гейтом), `hdd_sub_fs` (9, герметичный).

**Транспорт оракула — direct-call и он работает целиком:** mingw-харнесс делает `LoadLibrary`
оригинальной `mll_fs.dll` под wine, **конструирует STLport-строки `basic_string`** (конструктор по
RVA `0x6F40` в `stlport.dll`, фиктивный аллокатор; `c_str` по `0x8DD0`) и дёргает методы объектов
оригинала, выгружая JSON-голдены, которые затем реплеятся чистым Rust.

**Где лежит:** ledger `oracle/portmap.json`; расхождения `oracle/KNOWN_DIVERGENCES.md`; харнесс и
скрипты захвата `oracle/harness/direct_call/`; recon `crates/mll_fs/recon/RECON.md`; ABI-карта
`oracle/map/mll_fs.json`.

**Отложено в `mll_fs` (единственное):** прогон `new_iterator`/`sub_fs_iter` из оригинала для сверки
порядка итерации значение-в-значение (auto_ptr RVO + неоткрытые слоты vtable итератора + ABI
`file_id` = отдельный проход recon; риск краша/зависания под wine). Покрыто декомпилированным
`new_iterator` (порядок центрального каталога) + ground truth центрального каталога; записано в
`oracle/portmap.json` как `deferred`.

## `mll_core`

Ветка `feat/mll_core`, крейт `crates/mll_core/`. План:
`docs/superpowers/plans/2026-07-22-mll_core-port-utils-io-debug.md`.

**Портированный объём:** `utils::time`/`timer` (→ `Instant`/`Duration`, секунды прошедшего времени;
сырые тики не воспроизводятся), `utils::named_vars` (точный текстовый формат `{ "k" "v" }` +
бинарный `u32`+cstr), `io::printf`/`vprintf` (C-printf → String), манипуляторы кавычек/токенов
`io` (`text.rs`). `debug` log/report/crash сделан **идиоматично** (Rust panic hook + логирование,
без faithful `report.html`).

**Отложено:** `debug::renderer` (нужна геометрия; `kdgame` его не импортирует),
`debug::profiler`/`query`.

**Чем проверено.** **25 тестов**, включая **direct-call оракул printf** — 61 голден, снятый
значение-в-значение с оригинальной `mll_core.dll` под wine. Единственное расхождение — минимум трёх
цифр в экспоненте у MSVCR110 (`e+004`), задокументировано; `%f`/`%g` совпали точно.
`check_exports.py` PASS (110/110); сам инструмент стал **generic по namespace** и сохранил обратную
совместимость с `mll_fs`.

## `Storage` (+ поглощение `mutual`)

Ветка `feat/storage`, крейт `crates/storage/` (pure safe Rust, зависит от `mll_core`), **58
экспортов**. План: `docs/superpowers/plans/2026-07-22-storage-port-rust.md`.

Фреймворк сериализации движка. Формат потока `Repository` воспроизведён **байт-точно**:
`[tag][version{0,2}][таблица типов = имена классов в порядке ординалов][RLE индексов классов]
[на объект: [u32 len][blob]]`. Кодировка: u32 LE, строки с NUL-терминатором.

**Ключевые находки:**
* **Поглотил RTTI-роль `mutual`** → `Registry`/`ClassInfo` (имя↔класс, родитель/уровень/`is_a`).
  Data-зависимый вопрос, который блокировал решение по `mutual`, получил ответ **ДА**:
  сериализованные блобы действительно кодируют строки `class_info::name()` вида `[Ns.Class<T>]`.
* Тела объектов остаются **непрозрачными** (`RawPersistent`), пока `vis`/`vis_mesh` не
  зарегистрируют классы `[Vis.*]` — ровно как у оригинала, чей базовый `store` пуст.

**Чем проверено.** Краеугольный оракул — байт-точный round-trip реальных карт `.mllev`: первый
mesh-репозиторий **32/32** карт байт-идентичен (362 объекта); у `bar.mllev` байт-точны **все
216/216** вложенных репозиториев (`tests/mllev_ground_truth.rs`, проверено саботажем). 14 тестов;
`check_exports.py` PASS (58/58, инструмент расширен на namespace `Storage`); `fmt`/`clippy` чисто.

**Отложено:** direct-call оракул (follow-up).

## `muffle` (аудио)

Смержен в `main`, merge-коммит `4c3bd18`. Крейт `crates/muffle/` (pure safe Rust,
`#![forbid(unsafe_code)]`, без C-зависимостей → «чисто для iPad»), **12 экспортов**. Design-спека
`docs/superpowers/specs/2026-07-23-muffle-audio-port-design.md`, план
`docs/superpowers/plans/2026-07-23-muffle-audio-port.md`.

Весь движок (DirectSound8 + winmm + OGG/WAV + ANTLR-скрипт звука) за тонким фасадом `Muffle::ISound`.
Экспортируемый контракт `ISound` сохранён (`initInstance`/`instance`/`isInitialized`/`shutInstance`,
`emitSound`×2, `createEmitter`×2) как `api::Sound`.

**Заменено целиком:** буферы DirectSound/COM → **`cpal`** (WASAPI/CoreAudio, включая **iOS**/ALSA/
AAudio, за трейтом `Backend`); `OggDecoder`/`WaveDecoder` → **`symphonia`** (WAV + OGG/Vorbis, чистый
Rust); `FileMgmt` → наш **`mll_fs`** (за трейтом `FileSource`); поток `Worker` → потоки `std` +
колбэк cpal.

**Переимплементировано своё:** микшер (сумма N голосов → cpal), на голос — усиление/панорама/3D-
затухание по дистанции/фейд, зацикливание, жизненный цикл one-shot против эмиттера, слой темы/музыки,
рукописный парсер `.seng` + резолв имени в звук. **Закон усиления доказан по декомпиляции:**
`script.volume × api_vol × fade × distance_atten`. Неэкспортируемые швы `IEmitter`/`SndServices`/
`IThemeSession` стали `emitter::Emitter` / трейтом `Backend` / `theme::ThemeSession`.

**Чем проверено** (аудио не сравнимо побайтово между бэкендами, поэтому: декод = ground truth,
разбор = голден, микшер = поведенчески): голден-разбор `.seng` — **52 блока** по реальному корпусу,
проверка саботажем и на свежесть (`tests/seng_parse.rs`); WAV **сэмпл-в-сэмпл** против независимого
RIFF-парсера на **40** реальных игровых WAV (`tests/wav_decode.rs`); OGG **с допуском** против
референса ffmpeg — максимальная разница на сэмпл **~3.6e-7** на 6 реальных OGG, EPS 2e-4
(`tests/ogg_decode.rs`; symphonia клампит в [-1,1], поэтому референс ffmpeg перед сравнением тоже
клампится — KNOWN_DIVERGENCES #6); поведенческие сьюты микшера/голоса/ядра + сквозной
`tests/sound_api.rs`. Гейт: `cargo test -p muffle` = **59 passed + 1 ignored** (живой тест
cpal-устройства); `check_exports.py` **PASS 12/12**; `fmt` + workspace `clippy --all-targets -D
warnings` чисто; живой смоук `cargo run -p muffle --example play` открывает дефолтное устройство
cpal (44100/2) и играет реальный звук КДР.

**Открытые вопросы фазы 1, закрытые в порте:** vtable `IEmitter` из 9 методов восстановлена;
двухстроковый селектор `emitSound`/`createEmitter` = путь файла в VFS (пусто ⇒ дефолт), перепроверить
на kdgame; стриминг темы = одна активная сессия, кроссфейд 0.5 c; полный набор ключевых слов `.seng`
покрыт парсером. **Отложено (задокументировано):** точная кривая обратного роллоффа DS3D (у нас
линейная), пользовательский EQ (faithful-дефолт — нет), direct-call/kdgame-верификация конвенции
строк-вариантов и неэкспортируемых виртуальных методов (мастер-громкость / слушатель / темы).

**Где лежит:** ledger `crates/muffle/oracle/portmap.json`; ABI-карта `oracle/map/Muffle.json`;
расхождения `oracle/KNOWN_DIVERGENCES.md`; README `crates/muffle/README.md`; recon
`crates/muffle/recon/RECON.md`.

## `vis` — сериализуемая объектная модель геометрии

Смержен в `main`, merge `0029a8b`, запушен. Крейт `crates/vis/` (pure safe Rust,
`#![forbid(unsafe_code)]`, поверх `crates/storage/`). План
`docs/superpowers/plans/2026-07-23-vis-port.md`.

**Это НЕ графический рендерер**, а **сериализуемая объектная модель сцены/геометрии `[Vis.*]` поверх
`Storage`** («Storage, часть 2»): 13 конкретных наследников `PersistentBase` (`Node`, `Shape`,
`Particles`, `Material`, `PolyGroup`, `AnimTrack`, 7× `Channel<T>`, встроенный `OptionSet`) + 2
абстрактные базы (`Piece`, `ChannelBase`), чьи тела наполняют непрозрачные блобы `RawPersistent`
из настоящих `.mllev`. `vis.dll` импортирует ТОЛЬКО `Storage`+`mutual`+stlport+CRT — ни DDRAW, ни
D3D, ни `mll_core`, ни `mll_fs`; прежняя формулировка «бэкенд → wgpu» была неверна, растеризация и
трассировка луч/OBB живут в `vis_mesh`/kdgame.

**Шов:** `vis` = геометрические **ДАННЫЕ** (сериализованная объектная модель); `vis_mesh` = рантайм-
меш и `traceRay`/OBB-трассировка (локус бага прицела), построенные из этих объектов.

**Ключевые находки:**
* Ссылка (`PtrJunction`) в теле объекта — это одиночный little-endian **`u32` junction id, null =
  `0xFFFFFFFF`** (решено по 3098 реальным телам `[Vis.*]` + декомпиляции слота Storage; Storage
  оставлял тела непрозрачными). Выставлено как `storage::slot::Ref`, провалидировано оракулом.
* `OptionSet` = сохраняющий порядок `Vec<(name, value)>`, байт-точный по построению — **эмпирически
  подтверждено на всех 5750 непустых `OptionSet` у `[Vis.Shape]`** в шипнутых картах (воспроизводит
  порядок на проводе, который давал оригинальный STLport-хеш). У Node/Material `OptionSet` пусты, как
  и каждое `Material.body`.
* Версия `AnimTrack` = `{0,1}` (глобалы `0x10025050/54`).
* Порядок таблицы типов — **алфавитный**: `register_all` в алфавитном порядке воспроизводит таблицу
  типов каждого шипнутого репозитория.

**Чем проверено.** Байт-точный типизированный round-trip `.mllev` на **32/32** реальных картах
(~362 объекта `[Vis.*]` в первом репозитории каждой карты + все 216 репозиториев `bar.mllev`) через
типизированные фабрики + синтетический round-trip по всем 13 классам
(`crates/vis/tests/mllev_vis_oracle.rs` + `synthetic_roundtrip.rs`); `check_exports.py` **PASS (395
экспортов → 13 классов)**; `cargo test -p vis`/`-p storage` зелёные; `fmt`/`clippy` чисто.

**Где лежит:** ledger `crates/vis/oracle/portmap.json`; ABI-карта `oracle/map/Vis.json`; расхождения
`oracle/KNOWN_DIVERGENCES.md`; README `crates/vis/README.md`; recon `crates/vis/recon/RECON.md`.

## `vis_mesh` — рантайм-меш и трассировка лучей

Смержен в `main`, merge `e36c04a`, запушен. Крейт `crates/vis_mesh/` (pure safe Rust,
`#![forbid(unsafe_code)]`, поверх `crates/vis/` + `crates/storage/` + `crates/mll_core/`). План
`docs/superpowers/plans/2026-07-23-vis_mesh-port.md`.

Слой **рантайм-меша и трассировки луч/OBB**, который потребляет сериализованные объекты `[Vis.*]` и
превращает их в **позируемую, трассируемую лучом** модель. **НЕ рендерер** — не импортирует ни
DDRAW, ни D3D, ни GDI: чистая математика и данные.

**Классы:** `Mesh` (скин MASCEV04) · `MeshPiece` (треугольники на shape + локальный OBB + трассировка
с гейтом по материалу) · `MeshState` (дерево мировых матриц по костям + мировой OBB;
`traceRay`/`traceRayWithGroup`/TraceType; отсев по всему мешу → инверсия в локальные координаты кости
→ отсев по OBB куска → ray-vs-triangle с ближайшим попаданием) · `MeshStateAnim` (проигрывание
ключевых кадров; **faithful устаревший мировой OBB** — после тика анимации `calc_obb` не зовётся) ·
`MeshMgr`/`AnimMgr` (владеющие кэши за файловым швом `MeshSource`). Геометрические примитивы
(`Ray3`/`Obb3` + слэб ray-vs-OBB + ray-vs-triangle + 4×4 умножение/инверсия/трансформ) переиспользуют
`vis::algebra`; порядок элементов матрицы и порядок композиции `getTransformationPure`
**закреплены recon'ом** (RECON §6/§6b, конвенция вектор-строка —
`pre_rotate·R·pre_translate·T·post_transform`).

**Фундаментальная находка (шов).** `vis_mesh.dll` грузит меши и анимации как **`Storage::Repository`
формата MASCEV04** с объектами `[Vis.*]` (RECON §3) — тот же формат Storage, который `crates/storage`
и `crates/vis` уже читают и пишут байт-точно, поэтому загрузчики меша/анимации это **чистое
переиспользование** (`Repository::restore` через `vis::register_all` + обход типизированных объектов:
`Mesh::from_masce`/`MeshAnim::from_masce`), а не отдельный байтовый парсер. Шипнутые
`.SKIN`(`SKN2`)/`.SKEL` — **форматы kdgame** (`Data_unpacked/` = 0 `.masce`, 614 `.SKIN`; строки
`SKN2` в `vis_mesh.dll` нет), поэтому их парсеры и конверсия `SKN2→MASCEV04` относятся к будущему
порту `kdgame`. Заметка о формате сохранена в `crates/vis_mesh/recon/SKN2-FORMAT.md` (в git,
помечена в шапке как kdgame'вская).

**Чем проверено.** **40 тестов, полностью герметичных** (юниты geometry/mesh/piece/state/anim/mgr +
синтетические, но в настоящем формате, MASCEV04 load/pose/trace round-trip'ы, собранные в памяти
крейтом `vis`; `.masce` не поставляется, гейтить не на чем). `check_exports.py` **PASS (114
экспортов → 8 классов)**, регрессий по vis/Storage/muffle/mll_fs/mll_core нет;
`cargo test -p vis_mesh`/`-p vis`/`-p storage` зелёные; `fmt`/`clippy` чисто.

**Дифференциальный оракул против оригинала ОТЛОЖЕН** до порта `kdgame`
(`crates/vis_mesh/oracle/DEFERRED-ORACLE.md`): чтобы трассировать оригинальную DLL, нужен меш
MASCEV04, а он появится только когда будет построен конвертер `SKN2→MASCEV04` из kdgame.
Опциональный **непроверяющий load-spike под wine** (`oracle/harness/direct_call/`) уже доказал, что
оригинальная `vis_mesh.dll` и её 5 зависимостей грузятся через `LoadLibrary` под wine-11.0
(`MeshMgr::instance` найден и вызван, краша нет) — транспорт де-рискован.

**Где лежит:** ledger `crates/vis_mesh/oracle/portmap.json`; ABI-карта `oracle/map/VisMesh.json`;
расхождения `oracle/KNOWN_DIVERGENCES.md`; README `crates/vis_mesh/README.md`; recon
`crates/vis_mesh/recon/RECON.md`.

## `mutual` — ОТЛОЖЕН (2026-07-23)

Отреконен полностью (`crates/mutual/recon/RECON.md`) и затем пропущен: это рукописный **cross-DLL
RTTI** + реестр ресурсов, который существует только потому, что старый C++ не умеет
`dynamic_cast`/`typeid` через границы DLL — проблема **исчезает** в нашем едином статически
слинкованном Rust-бинарнике.

Соответствия: `class_info` → система типов Rust; `get_rtti_service` → Rust-реестр; `MlResourceMgr` →
коллекция ресурсов (`slice()`/матрица кастов/`<=`/`>` не импортируются ни одним потребителем =
мёртвый код). Сервисы строятся **там, где они нужны потребителям, совместно со `Storage`**;
единственный data-зависимый риск — сериализация в `Storage` через `class_info::name()` — был закрыт
при порте `Storage` (см. выше: ответ ДА).

Крейт исключён из cargo workspace. Разбор — `docs/current.md` → «Why `mutual` is deferred».

## `StartUp.exe` — лаунчер (`skin_ui` + `startup`)

Смержен в `main` (`4107a08` + полировка `c3cc7e7`), запушен. Первый портированный исполняемый файл.

Оригинал — **data-driven** «Universal Launcher» от MiST Land (проект VS2003 `LauncherA`),
сконфигурированный под КДР целиком через `Launcher/profile.lsf` + ассеты; линкует **НОЛЬ** движковых
DLL (чистый Win32/GDI + ADVAPI32 + WINMM + SHELL32) — то есть не зависит ни от `muffle`, ни от
`vis` и т.д.

**`crates/skin_ui/`** — **переиспользуемый кроссплатформенный тулкит скиновых окон произвольной
формы** (winit + **wgpu**), намеренно generic (ничего не знает ни про лаунчеры, ни про `profile.lsf`):
`raster` (ARGB Canvas + блиты), `shape` (полигональная `Mask` + хит-тест), `tga`, `text` (fontdue +
вшитый DejaVu Sans), `audio` (шов `SoundPlayer` + `CpalSoundPlayer`), `widget` (автомат `Hotspot<A>` +
`SlideShow` + `TextPanel`), `app` (детерминированный `render()` у `SkinnedWindow<A>`), `window`
(живой цикл + generic-шов `icon_png`). **Презентует через wgpu (композитный `alpha_mode`) ради
НАСТОЯЩЕГО прозрачного окна произвольной формы** на macOS/Windows/Linux — **softbuffer выброшен**:
его macOS-бэкенд хардкодит `NoneSkipFirst`, то есть игнорирует попиксельную альфу и даёт непрозрачную
чёрную коробку вокруг скина. Safe Rust, кроме **одного** маленького блока `#[cfg(macos)]` на `objc2`,
ставящего иконку в Dock (единственный `unsafe` в крейте). **20 тестов.**
Крейт заявлен как фундамент будущего окна внутриигрового журнала в стиле `poweroflawenc` в порте
`kdgame` (его предполагаемый второй потребитель) и как **первый GPU-рендерящий компонент проекта** —
зародыш рендерера `kdgame`.

**`crates/startup/`** — бинарник лаунчера (`#![forbid(unsafe_code)]`): `lsf` (токенизатор +
парсер рекурсивного спуска + модель фигурно-скобочного DSL `profile.lsf`, **не ANTLR**),
`strres`/`tips` (CP1251), `gate` (проба установки + однонстанс-лок через `fs2`), `launch`
(URL/exe/алиас/закрытие), `reg_export` (`.reg`), `app` (Profile→`SkinnedWindow`; **случайный совет
дня и случайная стартовая картинка на каждый запуск**, recon-точный кегль совета = `90` из профиля =
9pt ≈ 12px) + `main` (+`--export-reg`). Вшита **иконка лаунчера**, извлечённая из `.rsrc` exe и
применяемая кроссплатформенно (Dock на macOS + окно на Windows/Linux). **21 тест.**

**Находка recon:** оригинал **никогда не пишет в реестр** — обёртка записи `RegSetValueExA`
`sub_41AA70` мертва (ноль вызывающих); он только ЧИТАЕТ
`HKLM\SOFTWARE\MiST land\PowerOfLawMissions` (существование ⇒ установлено). Поэтому порт по умолчанию
не пишет ничего: проверка установки — читающий `InstallProbe`, а импортируемый `install.reg`
выдаётся только по явному флагу `--export-reg`.

**Чем проверено.** Голден-разбор ШИПНУТОГО `profile.lsf` в точную модель (`tests/lsf_golden.rs`) +
headless-гейт связности `build_smoke` против реального каталога Launcher + юнит-сьюты `skin_ui`;
`cargo test --workspace` зелёный (движковых регрессий нет), `fmt`/`clippy -D warnings` чисто.
**Визуальный гейт ОТЛОЖЕН** (`tests/visual_gate.rs` готов и зелёный — при отсутствии референса
скипается, активируется, когда референс появится; референсный скриншот требует ручного захвата под
wine с выданным разрешением Screen Recording, рецепт `crates/startup/oracle/CAPTURE.md`) — зеркалит
конвенцию отложенного оракула `vis_mesh`.

**Где лежит:** ledger `crates/startup/oracle/portmap.json` (НЕ гейтится по экспортам — у exe их нет;
отображает recon-функции цели → Rust-символы → верификацию); расхождения
`crates/startup/oracle/KNOWN_DIVERGENCES.md`; recon `crates/startup/recon/RECON.md`; READMEs
`crates/startup/README.md` + `crates/skin_ui/README.md`.

## `Options` (C++, историческое) и фреймворк дифференциального оракула

Оба смержены в `main` до Rust-эпохи и сохранены как завершённая история exe-трека.

* **`Options/faithful/`** — законченный C++-проект (config, mod_scan CP1251, video_modes; Win32 UI;
  пресеты CMake; Frida-оракул). Рабочий пример flow с Frida.
* **Фреймворк дифференциального оракула** — «зови оригинал, диффай выходы». Модуль-локальный
  (`<module>/faithful/oracle/`). Три стадии: **map** (`tools/ida_dump.py` MAP_EMIT) · **capture**
  (Frida для exe / direct-call для DLL) · **replay**. Конвенции остаются в силе и не зависят от
  языка: никогда не выдумывать голдены; сравнивать функционально; терпеть задокументированные
  платформенные артефакты через `KNOWN_DIVERGENCES.md`, проверенный саботажем; отложенное — отложить
  честно. Детали окружения захвата Frida: `Options/faithful/oracle/README.md`, память
  `kdr-frida-capture-env`.

## Тулчейн, сложившийся к концу эпохи

* **Rust / cargo** — основной тулчейн порта: установка через `rustup` (`~/.cargo/bin`,
  `source ~/.cargo/env`); `cargo build|test|run`, `cargo fmt`, `cargo clippy -- -D warnings`. Нативно
  на Mac, без VM. Workspace в корне репозитория (`Cargo.toml`, `members=["crates/*"]`), `/target` в
  gitignore.
* **idalib** (headless recon, по-прежнему используется на каждый модуль): venv `.venv-ida` (py3.10,
  `idapro`). Паттерн: `import idapro` первым → `open_database(path, True)` → `ida_auto.auto_wait()` →
  `ida_hexrays.decompile`. Работать по копии в `/tmp`. Инструмент `tools/ida_dump.py` (декомпиляция
  по имени/адресу/xref + MAP_EMIT). IDA демангли́т MSVC-имена C++ → читаемые сигнатуры. База образа
  DLL — `0x10000000` (прибавлять к RVA).
* **objdump** (`objdump -p`) читает экспорты/импорты PE прямо на Mac (кто что импортирует,
  зависимости).
* **mingw-w64** (brew, `i686-w64-mingw32-*`) — только для истории C++ `Options`/оракула и для
  direct-call харнесса под wine; НЕ для Rust-порта.
* **wine** (`/Applications/Wine Stable.app/…`) — запускает Windows exe/DLL на Mac (харнесс Плана 4).
* **`tools/check_exports.py <dll> <portmap.json>`** — гейт полноты порта по экспортам; по ходу эпохи
  стал generic по namespace (`mll_fs` → `mll_core` → `Storage` → `Muffle` → `Vis` → `VisMesh`).

**Репозиторий:** `github.com/petrpopov/kdr` (приватный), каталог
`/Users/petrpopov/Developer/projects/main/kdr`. Оригинальные бинарники:
`/Volumes/T7/Games/ParadiseCrackedRemaster/` (КДР) и `/Volumes/T7/Games/PowerOfLawMissions/`
(сток 1.64 — DLL идентичны). Пароль паков `[removed]*******************`; распакованное →
`…/Data_unpacked/<pak>/<entry>` (байт-точный ground truth).

## Ловушки и опровергнутые гипотезы

Проверено, закрыто, переоткрывать не надо.

1. **Порт — НЕ ABI drop-in.** Не гоняться за раскладкой STLport/MSVC для нашего кода; ABI оригинала
   трогает только одноразовый харнесс под wine. Rust интеропится через C ABI, но наши модули линкуются
   на уровне Rust (границы нет), поэтому вопрос просто не возникает.
2. **`mutual` — это cross-DLL RTTI, а не полезная библиотека.** Он существует из-за ограничения
   старого C++ на `dynamic_cast`/`typeid` через границу DLL; в едином статическом Rust-бинарнике
   проблема исчезает. Портировать его отдельно не нужно; RTTI-роль поглощена `Storage`.
   `MlResourceMgr::slice()`/матрица кастов/`<=`/`>` не импортируются никем — мёртвый код.
3. **`date()` в zip и на диске — разные вещи.** У zip это DOS-время как **локальное** (зависит от TZ
   хоста) против нашего UTC; у hdd — точный mtime. Расхождение задокументировано, а не «починено».
4. **`vis` — не рендерер, а объектная модель данных.** Формулировка «бэкенд → wgpu» была ошибочной:
   `vis.dll` не импортирует ни DDRAW, ни D3D. Растеризация и трассировка луч/OBB — в `vis_mesh` и
   `kdgame`.
5. **`vis_mesh` — тоже не рендерер** (ноль импортов DDRAW/D3D/GDI): чистая математика и данные.
   И он не имеет собственного байтового парсера — грузит репозитории Storage формата MASCEV04.
6. **Шипнутые `.SKIN`(`SKN2`)/`.SKEL` — не формат `vis_mesh`.** Строки `SKN2` в `vis_mesh.dll` нет,
   `.masce` в `Data_unpacked/` ноль при 614 `.SKIN` ⇒ парсер и конверсия принадлежат `kdgame`.
7. **`softbuffer` непригоден для прозрачного окна на macOS** — бэкенд хардкодит `NoneSkipFirst`,
   игнорирует попиксельную альфу и рисует непрозрачную чёрную коробку. Отсюда wgpu в `skin_ui`.
8. **Лаунчер не пишет в реестр.** Обёртка `RegSetValueExA` (`sub_41AA70`) мертва — ноль вызывающих;
   реестр только читается.
9. **`.pak` — обычный ZIP и только на чтение.** ZipCrypto + метод 0/8; записи в `zip_sub_fs`
   бросают исключение. Ground truth уже распакован — VM для основного оракула не нужна.
10. **`is_valid(name)` у маски — это совпадение, а не «маска скомпилировалась»**; `file_exists`
    истинно и для каталогов (хранятся как `foo/`).
11. **Расхождение printf у MSVCR110** — минимум три цифры в экспоненте (`e+004`). Это платформенный
    артефакт, а не баг порта; `%f`/`%g` совпадают точно.
12. **Порядок компонент кватерниона в потоке — `(w,x,y,z)`.** Ловушка `crates/vis/src/algebra.rs`,
    вскрытая уже в следующую эпоху (M2.1, 2026-07-28): порт читал `(x,y,z,w)`, а все 3162 шипнутых
    узла несут `1,0,0,0`, что при таком чтении превращается в поворот на 180° вокруг X у каждого
    меша — весь мир рендерился зеркально по Y и Z. Пряталось потому, что полы и объекты зеркалились
    вместе. Доказательство: сырые вершины floor-репозиториев точно совпадают с `general/basis`,
    значит покоящийся поворот обязан быть единичным. Байт-точный оракул `.mllev` при этом продолжал
    проходить — чтение и запись были переставлены симметрично.

## Что из этой эпохи осталось незакрытым

* **Дифференциальный оракул `vis_mesh` — ОТЛОЖЕН** до порта `kdgame`
  (`crates/vis_mesh/oracle/DEFERRED-ORACLE.md`). Разблокируется конвертером `SKN2→MASCEV04`: скормить
  байты MASCEV04 конвертера И оригинальной `vis_mesh.dll` под wine (транспорт доказан load-spike'ом),
  И нашему `Mesh::from_masce`, затем диффать `traceRay`/`traceRayWithGroup`.
* **Direct-call оракул `Storage` — ОТЛОЖЕН** (follow-up). Байт-точный оракул по реальным `.mllev`
  есть, вызова оригинальной DLL нет.
* **Визуальный гейт `startup` — ОТЛОЖЕН.** `tests/visual_gate.rs` готов и зелёный, но без референса
  скипается; референс требует ручного захвата под wine с разрешением Screen Recording, рецепт
  `crates/startup/oracle/CAPTURE.md`.
* **Итерация `mll_fs` (`new_iterator`/`sub_fs_iter`) из оригинала — ОТЛОЖЕНА** (auto_ptr RVO +
  неоткрытые слоты vtable итератора + ABI `file_id`; риск краша/зависания под wine). Записано в
  `oracle/portmap.json`.
* **`mll_core`: `debug::renderer` (нужна геометрия, kdgame его не импортирует),
  `debug::profiler`/`query` — не портированы.** `debug` log/report/crash сделан идиоматично, без
  faithful `report.html`.
* **`muffle`:** точная кривая обратного роллоффа DS3D (у нас линейная), пользовательский EQ
  (faithful-дефолт — нет), direct-call/kdgame-верификация конвенции строк-вариантов и
  неэкспортируемых виртуальных методов (мастер-громкость / слушатель / темы).
* **`mutual`** как отдельный крейт не портирован и исключён из workspace — сознательно; его сервисы
  строятся у потребителей.
* **`ijl10` и `BINKW32`** — замена на уровне `kdgame.exe` в эпоху не входила и осталась за будущими
  вехами порта.
