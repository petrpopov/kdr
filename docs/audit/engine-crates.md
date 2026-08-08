# Аудит: движковые крейты, объявленные ЗАКРЫТЫМИ (M0)

Домен: `crates/{mll_fs,mll_core,storage,vis,vis_mesh,muffle,skin_ui,startup}`.

## Охват

**Прочитано полностью:** `oracle/portmap.json` и `oracle/KNOWN_DIVERGENCES.md` всех восьми
крейтов; `crates/vis_mesh/oracle/DEFERRED-ORACLE.md`; `docs/current.md` (разделы про эти
крейты); `crates/skin_ui/README.md`; исходники, на которые указывают подозрительные строки
(`crates/vis_mesh/src/state.rs`, `crates/vis_mesh/src/render.rs`, `crates/mll_core` debug-модуль).

**Инструменты запущены:** `tools/check_exports.py` для всех 6 export-gated крейтов против
реальных DLL на смонтированном `/Volumes/T7/Games/ParadiseCrackedRemaster/` (mll_fs.dll,
mll_core.dll, Storage.dll, vis.dll, vis_mesh.dll, muffle.dll — все PASS) и против `StartUp.exe`
(N/A по конструкции — exe без таблицы экспорта, гейт у `startup` иной, см. F7). `grep` по всем
восьми `src/` на заглушки/TODO/эвристики. `cargo test -p vis_mesh --test masce_corpus` (2/2,
реальные шипнутые данные с T7) — узкий прогон, не полный гейт.

**Не прочитано и почему:**
- Тела оригинальных функций через дизассемблер (`tools/pe_disasm.py`) не поднимались — все
  расхождения ниже уже либо доказаны данными/дифф-оракулом в существующих KNOWN_DIVERGENCES,
  либо являются вопросом интеграции (не требуют дизассемблера).
- `crates/mll_fs/src`, `crates/mll_core/src`, `crates/storage/src` прочитаны точечно (через
  grep-паттерны и `check_exports.py` вывод), не построчно целиком — бюджет разумнее потратить на
  `vis_mesh`/`muffle`, где ставки выше. Если там есть тихие `PARTIAL`/`WRONG`, не выявленные
  grep'ом, это не проверено.
- Живой wine-дифф `run_oracle.sh` для `vis_mesh::traceRay` (104/104, заявлено в
  `DEFERRED-ORACLE.md`) **не перезапущен** — took the documented result at face value after
  confirming the underlying round-trip claim (`masce_corpus`, real данные) independently.
- `skin_ui` не имеет `oracle/portmap.json` вообще — см. F8, это осознанно не баг, но означает
  крейт вне механической проверки `check_exports.py`.

## Сводная таблица: реальный оракул vs unit-тест vs ничего

Считалось механически по `classes[].oracle` (или `functions[].verified_by` для `startup`) в
каждом `portmap.json`. «Verified» = сравнение с оригиналом: byte-exact против реальных `.mllev`,
direct-call через wine против настоящей DLL, либо живой дифф-трейс. «Unit-only» = тест круглого
рейса/поведения порта самого с собой (нет сверки с оригиналом). «Nothing/idiomatic» = помечено
`idiomatic`/`subsumed`/`deferred`, оракула нет и не может быть (осознанно).

| крейт | строк в ledger | verified (против оригинала) | unit-only (нет сверки) | nothing/n-a |
|---|---|---|---|---|
| `mll_fs` | 9 | 4 (`zip_sub_fs`, `hdd_sub_fs`, `fs_path`, `mask_regex` — все через direct-call replay vs реальной DLL) | 4 (`file_id`, `system`, `cache`, `fs_guider`) | 1 (`entry`, subsumed) |
| `mll_core` | 14 | 1 (`printf`/`vprintf` — 61 голден с реальной DLL под wine) | 4 (`time`, `timer`, `named_vars`, `text`) | 9 (`_time_init`, `wtext`, `log`, `log_holder`, `reporter`, `crash_info`, `_exception_handler_initor`, `renderer`, `query`, `profiler` — считал `_exception_handler_initor` тоже) |
| `storage` | 5 | 2 (`Repository`, `PersistentBase` — byte-exact против 32/32 реальных `.mllev`, 216/216 репо в `bar.mllev`) | 3 (`Registry`, оба Iterator-класса — идиоматика без сверки) | 0 |
| `vis` | 11 | ~7 (`Channel` частично, `Node`, `Shape`, `Material`, `OptionSet`, `ChannelBase`/`Piece` косвенно — byte-exact против реальных `.mllev`) | 3 (`Particles`, `PolyGroup`, `AnimTrack` — в шипнутых картах отсутствуют, только synthetic round-trip) | 1 (`ChannelMerger`, deferred) |
| `vis_mesh` | 8 | 1 (`MeshState` — живой wine-дифф `traceRay` против настоящей `vis_mesh.dll`, заявлено 104/104) | 7 (`Mesh`, `MeshStateAnim`, `MeshPiece`, `MeshAnim`, `MeshMgr`, `AnimMgr`, `MeshPolyGroup` — ledger описывает их оракул как «hermetic synthetic», см. F7 про несостыковку с реальным покрытием) | 0 |
| `muffle` | 1 (`ISound`, покрывает все 12 экспортов) | **0** — нет ни одного direct-call/wine-сравнения с реальной `muffle.dll` (см. F6) | 1 (behavioral: `.seng` голден-парсер + WAV/OGG против независимых референсных декодеров — сверка форматов, не сверка с оригинальным движком) | 0 |
| `startup` (функции, не экспорты) | 9 | ~3 (`lsf` парсер против ШИПНУТОГО `profile.lsf`, `skinned-window build` через `build_smoke` против реальных ассетов — сильная сверка с данными, но не с рантаймом оригинала) | ~5 (launch/gate/reg_export — unit только) | 1 (визуальный пиксельный гейт **DEFERRED**, скриншот оригинала не захвачен) |

Итог: реальная («сильная») верификация есть примерно у 18 из 57 строк ledger'а across шести
export-gated крейтов + частично у `startup`. Остальное либо честно помечено `idiomatic`/
`deferred`/`subsumed` (это НЕ дефект, если поведение действительно не наблюдаемо снаружи — и в
большинстве случаев так и есть, обоснование в тексте `notes`), либо покрыто только unit-тестом
порта самого с собой — то есть подозрение брифа подтверждается частично: имя привязано, но
поведение не всегда сверено с оригиналом. Обособленный и самый серьёзный случай — `muffle`
(F1/F2/F6 ниже).

## Находки

### F1. `muffle` полностью не подключена к рантайму `kdgame` — `MISSING`, severity `high`
* **Порт:** `crates/kdgame/Cargo.toml:13` — `muffle = { path = "../muffle" }` присутствует как
  зависимость, но `grep -rln "muffle::" --include="*.rs" .` (за пределами самого крейта `muffle`)
  не находит ни одного вызова во всём воркспейсе. `crates/kdgame/src/shell/app.rs` использует
  `skin_ui::audio::CpalSoundPlayer` (аудио лаунчер-тулкита `skin_ui`) — это **не** `muffle`.
  `crates/kdgame/src/logic/objects.rs:84-107` парсит `sounds=` (5 слотов, `;`-разделённые) в
  данных объектов, но нигде их не проигрывает.
* **Оригинал:** `kdgame.exe` через `muffle.dll`'s `ISound::emitSound`/`createEmitter` — источник
  всех игровых звуков (шаги, выстрелы, окружение, темы уровня — `docs/current.md:274-289`).
* **В чём расхождение:** ledger и `check_exports.py` показывают `muffle` как `DONE` (12/12
  экспортов учтены), и это верно на уровне «крейт `muffle` реализует контракт `ISound`». Но
  **ни разу не вызван из игры** — то есть в текущей сборке игра беззвучна везде, где решение о
  звуке принимает игровая логика, а не лаунчер. Это ровно тот класс дефекта, который бриф просил
  искать: «экспорт учтён ledger'ом, а функция за ним... сведена к другому символу» — здесь хуже:
  функция вообще не вызывается.
* **Confidence:** `proved-by-data` (grep по всему исходному дереву, ноль совпадений).
* **Что делать:** до M8–M11, которые опираются на `muffle` как на закрытый модуль, нужен
  минимум provisional-wiring: `Sound::init` в `shell/app.rs`/`core` рядом с уже существующим
  `CpalSoundPlayer`, и вызовы `emit_sound`/`emit_sound_variant` из мест, которые уже читают
  `Object::sounds` (`crates/kdgame/src/logic/objects.rs`) и из combat/AI кода M6/M7.
* **Цена:** M (сама проводка небольшая — API уже есть; риск в объёме мест, где нужно решить,
  какое событие какой звук проигрывает — это отдельная реконструкция per-событие).

### F2. `muffle` spatial-audio эвристики (rolloff/pan/fade/variant) не сверены с оригиналом — `INVENTED`, severity `medium`
* **Порт:** `crates/muffle/oracle/KNOWN_DIVERGENCES.md` пп.1–3,5 (сам крейт честно это
  документирует): `crates/muffle/src/math.rs:2-3,72` — линейная интерполяция `distance min max`
  вместо DS3D inverse-distance rolloff; линейный pan вместо DS3D 3D-панорамирования; `fade`-окна
  (5 мс declick, 0.5 с кроссфейд тем) — «not observable in data», то есть придуманные константы;
  интерпретация 2-строчного `emitSound`/`createEmitter` variant-аргумента помечена
  «Re-verify against kdgame's call sites when kdgame is decompiled/ported».
* **Оригинал:** DirectSound3D inverse-distance rolloff + честное 3D-панорамирование; реальные
  тайминги фейдов и семантика variant-строки видны только в дизассемблере `kdgame.exe`
  (вызывающая сторона) — не проверялись.
* **В чём расхождение:** проект сам классифицировал эти четыре решения как «behavioral choice»
  и явно отложил проверку до момента, когда `kdgame` будет декомпилирован/портирован. `kdgame`
  ЕГО и ПОРТИРОВАН (M1–M7 done), но проверка так и не проведена — вероятно потому, что F1
  (нулевая интеграция) сделала это неактуальным раньше времени. Как только `muffle` подключат
  (F1), эти четыре пункта станут наблюдаемым игровым поведением без проверки против оригинала.
* **Confidence:** `note` (проект сам это пометил; не переисследовано заново дизассемблером —
  вне бюджета этого прохода).
* **Что делать:** при выполнении F1 — заодно снять disasm/recon по вызывающим сайтам
  `emitSound`/`createEmitter` в `kdgame.exe` (по корпусу `~/.cache/kdr-recon/kdgame/`, там же,
  где велась остальная реконструкция M1–M7) и решить variant-строку по факту, не по гипотезе.
* **Цена:** S (recon-запрос по корпусу) + M (если variant-семантика окажется другой, править
  API).

### F3. `mll_core::debug::renderer` — обоснование деферрала частично устарело — `WRONG` (в документации), severity `low`
* **Порт:** `crates/mll_core/oracle/portmap.json` строка `renderer`: «requires the geometry/algebra
  crates (`base_aabb3`/`obb3`/`ray3`/…) which are not yet ported». На момент написания это было
  верно; сейчас `vis::algebra` (`crates/vis/src/algebra.rs`) и `vis_mesh::geometry`
  (`crates/vis_mesh/src/geometry.rs`) уже дают `Matrix3`/`Point3`/`Vector3`/`Obb3`/`Ray3` —
  почти весь набор примитивов, которые `renderer` перечисляет как блокер (кроме `base_frustum`).
* **Оригинал:** `debug::renderer` (23 экспорта) — отладочный wireframe-оверлей поверх геометрии.
* **В чём расхождение:** обоснование деферрала в ledger'е ссылается на несуществующую больше
  причину («примитивы не портированы») наравне с реальной («`kdgame.exe` не импортирует
  `renderer`» — подтверждено: `grep -rn "mll_core::" crates/kdgame/src` не находит
  `debug::renderer`/`query`/`profiler`, только `mll_core::text::decode_cp1251` и
  `mll_core::io::IbinStream`). Вторая причина сама по себе достаточна и остаётся верной, так что
  дефект чисто документационный — не мешает M8–M11.
* **Confidence:** `proved-by-data` (grep + прямое чтение исходников геометрии).
* **Что делать:** поправить формулировку в `portmap.json` (снять устаревшую часть про
  «geometry-крейты не портированы», оставить «не импортируется kdgame.exe» как единственную и
  достаточную причину) — не блокирует ничего, чистая гигиена ledger'а.
* **Цена:** S.

### F4. Устаревший комментарий про «stub» в `vis_mesh::state::init_matrices` — `WRONG` (в документации), severity `low`
* **Порт:** `crates/vis_mesh/src/state.rs:176` — doc-комментарий: «**Task 8 uses a stub
  `get_transformation_pure` (identity-compose of the local transform); Task 9 replaces it with the
  recon-pinned formula.**» Но код на `state.rs:242-248` уже реализует формулу
  `pre_rotate · R(rotation) · pre_translate · T(translation) · post_transform` — это и есть
  «recon-pinned formula», подтверждённая `KNOWN_DIVERGENCES.md` п.4 и живым дифф-оракулом
  (104/104, `DEFERRED-ORACLE.md`).
* **Оригинал:** формула компоновки костей, зафиксированная декомпилятором (RECON §6/§6b).
* **В чём расхождение:** сам код верный и проверенный; комментарий над ним лжёт о его состоянии
  (говорит «stub», хотя формула настоящая). Это ровно тот класс риска, о котором предупреждает
  `CLAUDE.md` проекта («псевдокод/комментарии уже дважды врали») — только тут соврал не
  Hex-Rays, а забытый комментарий из промежуточного таска. Для сегодняшнего поведения игры это
  ничего не меняет, но собьёт с толку следующего агента, который прочитает только
  doc-комментарий и решит, что тут ещё есть работа, либо что оракул врёт про 104/104.
* **Confidence:** `proved-by-disasm`-уровня для кода (сверено с текстом формулы в
  `KNOWN_DIVERGENCES.md` п.4, который сам получен из idalib); для факта устаревания комментария —
  `proved-by-data` (прямое чтение).
* **Что делать:** удалить/переписать фразу про «Task 8/Task 9 stub» в doc-комментарии
  `init_matrices` — заменить на ссылку на `get_transformation_pure`'s собственный doc-блок (он
  уже описывает формулу верно).
* **Цена:** S.

### F5. `muffle` не имеет direct-call оракула против настоящей `muffle.dll` вообще — `UNRESOLVED`-класс, severity `medium`
* **Порт:** `crates/muffle/oracle/` содержит только `map/`, `KNOWN_DIVERGENCES.md`,
  `portmap.json` — **нет `harness/`** (в отличие от `mll_fs/oracle/harness/`,
  `mll_core`'s direct-call harness, `vis_mesh/oracle/harness/direct_call/`). Единственная
  «сверка с оригиналом» в `portmap.json`'s `ISound` row — это независимые референсы (RIFF
  WAV-парсер, ffmpeg для OGG) и «gain law PROVEN from the decompile» (это чтение псевдокода,
  дизассемблерный уровень доказательства, не рантайм-сверка).
* **Оригинал:** `muffle.dll` — 12 экспортов под `ISound`, реализующих DirectSound8-движок.
* **В чём расхождение:** из шести export-gated крейтов домена только `muffle` не имеет вообще
  никакого wine/direct-call сравнения поведения с реальной DLL (`mll_fs`, `mll_core`, `vis_mesh`
  все имеют; `storage`/`vis` полагаются на byte-exact `.mllev`, что для них корректно — их
  контракт и есть сериализация; у `muffle` контракт — это звук, а не байты, и он не сверен).
  Формально «done» в ledger'е, а по факту это самый слабо верифицированный крейт в домене после
  самой проблемы интеграции (F1).
* **Confidence:** `proved-by-data` (отсутствие `oracle/harness/` — прямая проверка файловой
  структуры).
* **Что делать:** построить wine direct-call harness для `ISound::emitSound`/`createEmitter` по
  образцу `vis_mesh`'s (тот же паттерн: `LoadLibrary` + zeroed buffer + прямой вызов), сравнить
  хотя бы gain-law (уже «proven from decompile», должно совпасть тривиально) — это подтвердит
  метод и откроет путь к сверке rolloff/pan (F2) тем же харнессом.
* **Цена:** L (новый транспорт с нуля, DirectSound-объекты сложнее, чем `vis_mesh`'s POD-структуры).

### F6. `vis_mesh` ledger недооценивает собственное покрытие (`Mesh`, `MeshAnim`, …) — `WRONG` (в документации), severity `low`
* **Порт:** `crates/vis_mesh/oracle/portmap.json` строка `Mesh`: `"oracle": "hermetic
  synthetic-MASCEV04 load test (build a [Vis.*] mesh repo with the vis crate)"`. Но
  `crates/vis_mesh/tests/masce_corpus.rs` (запущен в рамках этого аудита:
  `cargo test -p vis_mesh --test masce_corpus` → 2 passed) реально грузит и рерайтит все 3162
  шипнутых `MASCEV04`-репозитория с T7 — то есть `Mesh::from_masce`/`Mesh::to_masce` покрыты
  настоящими данными, не только synthetic.
* **Оригинал:** н/п — это несостыковка внутри ledger'а порта, не расхождение с оригиналом.
* **В чём расхождение:** module-level `status` поле в том же `portmap.json` упоминает живой
  дифф-оракул и 3162 репозитория, но per-class строка `Mesh` (и симметрично `MeshAnim`) всё ещё
  говорит «hermetic synthetic» — старый текст, оставшийся с момента до M4 (когда
  `DEFERRED-ORACLE.md` ещё не был исправлен). Направление риска необычное: ledger выглядит
  СЛАБЕЕ, чем код есть на самом деле — но это всё равно ledger, которому нельзя верить не
  проверяя, что и было главным подозрением брифа.
* **Confidence:** `proved-by-data` (тест запущен, реальные файлы с T7).
* **Что делать:** обновить `oracle` текст у строк `Mesh`/`MeshAnim` в `portmap.json`, сославшись
  на `tests/masce_corpus.rs` и реальные 3162 репозитория.
* **Цена:** S.

## Проверено и расхождений НЕТ

- **`vis_mesh` дифф-оракул против `kdgame`-конверсии больше не отложен.** Пункт задания прямо
  просил проверить, не исчезла ли предпосылка деферрала (SKN2→MASCEV04 конверсия из M4). Она
  действительно исчезла — но проект это уже сам обнаружил и задокументировал:
  `crates/vis_mesh/oracle/DEFERRED-ORACLE.md` содержит явную пометку «STATUS CHANGE, M4» и
  описывает живой дифф против настоящей `vis_mesh.dll` (104/104 совпадений, `max|Δ|≈2.3e-5`,
  включая sabotage-проверку). Независимо перепроверена только «холодная» часть claim'а —
  `masce_corpus.rs` (реальные 3162 репозитория грузятся/рерайтятся без ошибок); сам wine-трейс
  не перезапускался (см. «Не прочитано»), но методология (sabotage check, честный fail-on-zero)
  читается как добросовестная, а не рубоштамп.
- **`check_exports.py` PASS на всех шести export-gated крейтах** против реальных DLL с
  смонтированного T7 (mll_fs, mll_core, Storage, vis, vis_mesh, muffle) — каждая группа
  экспортов из оригинала имеет строку в ledger'е, и каждая `ours`-ссылка резолвится в реальный
  символ порта. Это подтверждает механическую полноту (сторона A и сторона B гейта), но НЕ
  поведенческую — см. таблицу выше и находки F1/F2/F5.
- **`mll_core::debug::query`/`profiler` деферрал остаётся полностью обоснованным** — низкая
  ценность (профилирование), нет геометрической зависимости в отличие от `renderer`, `kdgame` их
  не импортирует.
- **`storage`'s `PtrJunction`-моделирование (индексная схема вместо 12-байтного refcount-узла)**
  — не понадобилось спорить: сам документ (`storage/oracle/KNOWN_DIVERGENCES.md` п.3)
  аргументирует ненаблюдаемость снаружи `Storage.dll`, и `vis`/`vis_mesh` (единственные
  потребители, теперь портированные) действительно используют `Ref`/индексы как ожидалось
  (`vis/oracle/KNOWN_DIVERGENCES.md` п.1).
- **Заглушечных паттернов (`todo!`/`unimplemented!`/`unreachable!`/явные TODO/FIXME) в
  восьми `src/`-деревьях почти нет** — единственный `unreachable!` (`crates/skin_ui/src/tga.rs:122`)
  стоит после явной валидации TGA image type парой строк выше (не заглушка, а
  exhaustiveness-guard). Grep на «for now»/«simplified»/«approximation»/«заглушка» дал 0
  совпадений в коде (только в doc-комментариях, честно оформленных как KNOWN_DIVERGENCES).
- **`skin_ui` без `oracle/portmap.json` — не дефект.** У крейта нет прямого оригинального DLL/EXE
  аналога (это инструментарий, написанный заново «по мотивам» механизма `StartUp.exe`); реальное
  сопоставление с оригиналом ведёт `startup/oracle/portmap.json` (9 функций StartUp.exe → символы
  в обоих крейтах), и он существует и заполнен.
- **`storage`'s type-table order (class-ordinal, не first-appearance)** — подтверждено
  регрессионным тестом и реальными данными (`bar.mllev`, `china_town.mllev`, `factory.mllev`,
  `final.mllev`), не гипотеза.

## UNRESOLVED

- **`storage::Repository::get_objects(class)` — exact-match vs subclass-inclusive** остаётся
  открытым вопросом (KNOWN_DIVERGENCES §7). Проверено: метод нигде не вызывается в `vis`/
  `vis_mesh`/`kdgame` (`grep -rn "get_objects" crates/vis/src crates/vis_mesh/src crates/kdgame/src`
  дал ноль совпадений) — то есть вопрос не наблюдаем на текущих данных и не блокирует M8–M11, но
  остаётся миной для любого будущего кода, который решит вызвать `get_objects(AbstractBase)`,
  ожидая получить производные классы.
- **Прямая построчная сверка `mll_fs`/`mll_core`/`storage`'s src** с их ledger-описаниями не
  проведена целиком (см. «Охват») — если там есть тихие `PARTIAL`, они не найдены в этом
  проходе; grep не заменяет чтение.
- **`muffle`'s wine direct-call харнесс** не построен и не проверен эмпирически в рамках этого
  прохода (F5) — только констатирован как отсутствующий по файловой структуре.
- **`startup`'s визуальный пиксельный гейт** остаётся честно отложен (нет захваченного
  референс-скриншота оригинала под wine из-за отсутствия TCC screen-recording permission на
  этой машине) — это уже задокументировано проектом (`oracle/CAPTURE.md`), не новая находка,
  но стоит внести в общий список «отложенных пунктов», раз бриф просил свести их воедино.

## Вывод

Из восьми крейтов домена шесть (`mll_fs`, `mll_core`, `storage`, `vis`, `vis_mesh`, `skin_ui`)
готовы служить основанием для M8–M11 в границах того, что они уже покрывают: механическая
полнота подтверждена (`check_exports.py` PASS), а расхождения с оригиналом либо доказаны данными
(byte-exact `.mllev`, дифф-трейс `vis_mesh`), либо честно помечены `idiomatic`/`deferred` с
обоснованием, которое выдержало перепроверку (кроме двух чисто документационных огрехов F3/F4/F6,
цена исправления — минуты). `startup` готов условно — его функциональное поведение подтверждено
реальными данными (`lsf_golden`, `build_smoke`), не хватает только финального пиксельного
сравнения, которое не блокирует игровую логику M8+. Седьмой крейт, `muffle`, **не готов** — не
потому, что его собственная реализация плоха (`.seng`-парсер, WAV/OGG-декодеры и микшер
протестированы честно и содержательно), а потому что (а) он **не вызывается из игры вообще**
(F1) и (б) даже когда его подключат, минимум четыре поведенческих решения (rolloff, pan, fade,
variant-семантика — F2) не сверены с оригиналом и не могут быть сверены без нового харнесса
(F5). Если M8–M11 предполагают звук в игре (боевые реплики, шаги, окружение — судя по уже
распарсенным `Object::sounds`), это первое, что надо закрыть, а не последнее.
