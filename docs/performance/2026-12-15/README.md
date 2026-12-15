# Как повторить аудит 15.12.2026

**После внедрения:** [Сравнение версий, проверенные изменения и незакрытые цели](implementation/README.md). Ниже сохранена исходная точка.

[Метрики и ограничения](../../specs/2026-12-15-game-performance.md) · [План](../../plans/2026-12-15-game-performance.md)

- [runs.csv](runs.csv): 29 вариантов × 7 запусков = **203 успешных прогона**. Одна строка — один процесс, без разогрева. Суффикс `/base` — штатные сценарии штатным бинарником. `load_*` — штатный бинарник, остальные без `/base` — измерительная копия. Пустое поле = не измерялось.
- [logging.csv](logging.csv): ещё 21 запуск штатного бинарника, приёмники stderr: обычный файл, читаемый родителем pipe и null. Это не сравнение режимов настроек игры.
- [profiles.csv](profiles.csv): 5 отдельных запусков с выборочным профилированием, **не** для сравнения времени. Имена в заголовке — фрагменты символов оптимизированного бинарника. В CSV нет игровых ресурсов и личных путей.

**Среда:** macOS arm64, Apple M3 Max, 14 CPU, 36 ГиБ, Cargo 1.97.1, commit `3d0d5b8fc30d66ca1c6422a001b9b504c0f7f152`. Модели и другие тяжёлые процессы должны быть остановлены, сборки завершены; не запускать серии одновременно. Использован отдельный временный корень с девятью `Data/*.pak` из ParadiseCrackedRemaster_2.1, без пользовательских настроек, модов, Видео и binks-kdr. При такой конфигурации в журнале есть предупреждения об отдельных материалах, анимациях и отсутствии интерфейсного sign.bik; не использовать снимки как эталон полной поставки. Кеш ОС не очищался, первую инициализацию драйвера исключали прогревом. Не переносить цифры на USB или другой набор данных.

## Штатный запуск

Из корня репозитория в bash. Указать исходную установку через KDR_GAME_DIR; пример копирует только паки во временный каталог. Нужны несколько ГиБ свободного места. Не очищать каталог игры.

```bash
set -eu
cargo build --locked --offline --release -p kdr-harness
h=target/release/kdr-harness
bench=$(mktemp -d)
mkdir -p "$bench/game/Data"
cp "${KDR_GAME_DIR:?задайте каталог ремастера}"/Data/*.pak "$bench/game/Data/"
export KDR_GAME_DIR="$bench/game" KDR_CACHE_DIR="$bench/warm"
unset KDR_NO_PREFETCH RAYON_NUM_THREADS PROBE_RENDER PROBE_UNSEEN
cat > "$bench/load_china_town.kdr" <<'SCENE'
launch -level china_town -rngseed 4242 -nointro -nofilms -notriggers
wait screen game timeout 1800
expect screen game
SCENE
cat > "$bench/ai_china_town.kdr" <<'SCENE'
launch -level china_town -rngseed 4242 -nointro -nofilms -notriggers -autoturn
wait screen game timeout 1800
wait 60 ticks
wait 1000 ticks
expect screen game
SCENE
measure() {
  local bin="$1" script="$2" id="$3"
  mkdir -p "$bench/$id"
  /usr/bin/time -l "$bin" run "$script" --out "$bench/$id" \
      >"$bench/$id/out" 2>"$bench/$id/err"
}
measure "$h" "$bench/load_china_town.kdr" warmup
for i in {0..6}; do
  measure "$h" "$bench/load_china_town.kdr" "std$i"
  KDR_CACHE_DIR="$bench/fresh$i" measure "$h" "$bench/load_china_town.kdr" "emptystd$i"
  measure "$h" crates/harness/scenarios/kdr7_group_vision.kdr "group$i"
done
echo "$bench"
```

- Аналогично `off` и `emptyoff`: задать `KDR_NO_PREFETCH=1`, брать собственный новый каталог для каждого emptyoff. Штатный режим — **удалить** переменную, не 0. `one`: только `RAYON_NUM_THREADS=1`. В основной серии порядок std → off → one менялся на обратный через раунд; после std и off шёл соответствующий пустой запуск.
- Для `ai_*` менять только карту. Для `idle_*` убрать `-autoturn`. В `/rayon-N` менять только RAYON_NUM_THREADS перед запуском. Порядок: Python `rng=random.Random(4242)`, для каждого из 7 раундов заново создать список `[1,2,4,6,8,10,14,0]`, вызвать `rng.shuffle`; 0 обозначает отсутствие переменной. На каждый вариант — новый процесс. Для сценариев 7, 108 и 113 брать одноимённые файлы из crates/harness/scenarios без правок. При смене карты предварительно один раз пройти её с общим кешем.
- `report_ms` — report.json → millis, `screen_ms` — steps[1].millis, `wait_ms` — steps[3].millis для 1000 тиков. Каждая команда округляется вниз до мс. `rss_mib` — maximum resident set size из /usr/bin/time -l в байтах / 2²⁰. Сравнивать только успешные отчёты с ожидаемым числом тиков. Для `trace_sha256` использовать `shasum -a 256` от байтов trace.jsonl. У сценариев почти без событий совпадение хеша малоинформативно.
- Сравнение приёмников: тот же ai_china_town без /usr/bin/time, 7 чередующихся раундов file→pipe→null и обратно. Pipe вычитывался через Python subprocess.run с stderr=PIPE; это не весь оконный логгер. Для профилей отдельно запустить обычный бинарник с stderr в файл, через ~140 мс вызвать `sample "$pid" 1 1 -file "$bench/profile.txt"`. Процесс завершается раньше секунды. В дереве главного потока для каждого символа суммировать размеры поддеревьев внутри tick_frame, не повторять тот же символ у потомка. Пропущено начало сценария; проценты — доли выборок, не точная доля CPU всего запуска.
- На другой системе сравнивать эффект A/B внутри неё, а не время со значениями выше. Для полной игры есть отдельные `KDR_BOOT_TIMES=1` и `KDR_LOOP_STATS=1`; их не подменяют данные этого отчёта.

## Воспроизведение покадровой пробы

Ниже — изменения **только временной копии** `crates/harness/src/host.rs` для того же commit. Сохранить блок в `$bench/probe.diff`. Игровые библиотеки и сценарии не модифицировались. Это не патч ускорения и не предложение менять обычный screenshot.

```diff
--- host.rs
+++ host.rs
@@ -225,12 +225,15 @@
         if self.finished {
             return;
         }
+        let t0 = std::time::Instant::now();
         let cmd = self.with_scene(|scene, ctx| match scene {
             SceneNode::Canvas(scene) => scene.tick(TICK, ctx),
             SceneNode::Gpu(scene) => scene.tick(TICK, ctx),
         });
+        let ns = t0.elapsed().as_nanos();
         self.apply(cmd);
         self.ticks += 1;
+        eprintln!("T {} {}",self.ticks,ns);
         self.drain_game_trace();
         self.pump_watch();
     }
@@ -673,6 +676,7 @@
         });
         let view = color.create_view(&Default::default());
         let mut encoder = device.create_command_encoder(&Default::default());
+        let t1 = std::time::Instant::now();
         {
             let mut frame = GpuFrame {
                 device,
@@ -696,6 +700,14 @@
                 }
             }
         }
+        let cpu = t1.elapsed().as_nanos();
+        if std::env::var_os("PROBE_RENDER").is_some() {
+            queue.submit([encoder.finish()]);
+            let sent = t1.elapsed().as_nanos();
+            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
+            eprintln!("R {} {} {}",cpu,sent,t1.elapsed().as_nanos());
+            return Ok(());
+        }
         let padded = (width * 4).div_ceil(256) * 256;
         let buffer = device.create_buffer(&wgpu::BufferDescriptor {
             label: Some("harness-readback"),
```

Сборка как в опыте из уже собранных зависимостей release. При нескольких вариантах одной зависимости лучше использовать чистую сборку: скрипт останавливается, а не выбирает произвольный файл. Для второго варианта сохранить следующий блок как `$bench/clock.diff`.

```diff
--- host.rs
+++ host.rs
@@ -33,7 +33,7 @@

 /// Один тик логики. Оконный драйвер тикает реальным dt; прогонщику нужен фиксированный,
 /// иначе прогон зависит от скорости машины.
-pub const TICK: Duration = Duration::from_millis(16);
+pub const TICK: Duration = Duration::from_millis(10);

 /// Виртуальная поверхность «окна» в физических пикселях. Это размер кадра игры
 /// (`frame_size` игровой сцены) и размер скриншотов.
@@ -694,7 +694,7 @@
                 present: None,
             };
             match driver.scene_mut() {
-                SceneNode::Gpu(scene) => scene.render(&mut ctx, &mut frame),
+                SceneNode::Gpu(scene) => if std::env::var_os("PROBE_UNSEEN").is_some() { scene.render_unseen(&mut ctx, &mut frame) } else { scene.render(&mut ctx, &mut frame) },
                 SceneNode::Canvas(_) => {
                     return Err(HarnessError::ExpectedGameFrame);
                 }
```

```bash
cp -R crates/harness/src "$bench/src"
build_probe() {
  local args=() lib files
  for lib in kdgame skin_ui glam winit wgpu pollster png thiserror; do
    files=(target/release/deps/lib"$lib"-*.rlib)
    [[ ${#files[@]} == 1 && -f ${files[0]} ]] || return 1
    args+=(--extern "$lib=${files[0]}")
  done
  rustc --edition 2021 --crate-name kdr_harness --crate-type rlib -C opt-level=3 \
    -C embed-bitcode=yes -L dependency=target/release/deps "${args[@]}" \
    "$bench/src/lib.rs" -o "$bench/libkdr_harness.rlib"
  rustc --edition 2021 -C opt-level=3 -C lto -L dependency=target/release/deps \
    --extern kdr_harness="$bench/libkdr_harness.rlib" \
    "$bench/src/bin/kdr-harness.rs" -o "$bench/$1"
}
patch "$bench/src/host.rs" < "$bench/probe.diff"
build_probe probe16
patch "$bench/src/host.rs" < "$bench/clock.diff"
build_probe probe10
{
  head -2 "$bench/load_china_town.kdr"
  echo 'wait 60 ticks'
  for i in {1..121}; do printf 'wait 1 ticks\nscreenshot f.png\n'; done
  echo 'expect screen game'
} > "$bench/frame.kdr"
measure "$bench/probe16" "$bench/ai_china_town.kdr" ai-example
PROBE_RENDER=1 measure "$bench/probe10" "$bench/frame.kdr" shown-example
PROBE_RENDER=1 PROBE_UNSEEN=1 measure "$bench/probe10" "$bench/frame.kdr" unseen-example
```

- `probe16`: логика, масштабирование и контрольный `render_*` при 16 мс. `probe10`: только `shown_*` и `unseen_*` с dt=10 мс. Перед первым кадром 60 тиков без вызова рендера; это не копия всего оконного планировщика. Внеэкранное устройство не обязано иметь тот же набор возможностей и кешей, что окно.
- Строки stderr `T номер наносекунды` измеряют with_scene до применения SceneCmd. Вывод метки за интервалом всё же входит в команду wait. Для ai/idle брать последние 1000 из 1062, для kdr108/113 исключить первые 2. `peak_at` — номер в Host с единицы. Время вызова получено монотонными часами и может включать ожидание, не аппаратный счётчик циклов.
- `R encode submit sync` — накопительные наносекунды от одного начала до конца вызова, возврата submit и конца poll соответственно, их не складывают. Первый sync отдельно, для остальных статистик взять вызовы 22…121 включительно. Перед серией прогреть каждую карту отдельным процессом. Вывод кадров в файл специально заменён ожиданием; на это время влияют очередь и синхронизация.
- Выборочный процентиль: отсортировать N значений, позиция с единицы = ceil(p·N/100); `p100` — максимум. Преобразовать нс в мс. Сначала получить статистику одного процесса, затем медиану семи результатов. Проверить разброс, первый ошибочный тик, сопоставимость объёма работы и режим вывода. Не включать подготовку и компиляцию в измерение.

Проверка итоговой таблицы из корня проекта:

```python
import csv, statistics as st
from collections import defaultdict
groups = defaultdict(list)
with open("docs/performance/2026-12-15/runs.csv") as f:
    for row in csv.DictReader(f):
        groups[row["case"]].append(row)
assert len(groups) == 29
for key, rows in sorted(groups.items()):
    assert sorted(int(r["rep"]) for r in rows) == list(range(7))
    assert len({r["trace_sha256"] for r in rows}) == 1
    cols = ("screen_ms", "wait_ms", "tick_p95_ms", "first_sync_ms", "rss_mib")
    print(key, {c: st.median(float(r[c]) for r in rows) for c in cols if rows[0][c]})
```
