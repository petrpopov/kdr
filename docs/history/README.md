# История работ по движку

Один документ на эпоху, по датам. Здесь лежит то, что УЖЕ сделано и доказано: находки, числа,
адреса функций, опровергнутые гипотезы. `HANDOFF.md` в корне намеренно короткий и говорит только
про следующую сессию — всё остальное живёт здесь.

Читать при вопросах вида «а это уже разбирали?» и «почему сделано именно так».

| Документ | Эпоха | О чём |
|---|---|---|
| [2026-07-22--2026-07-27-engine-dlls-and-launcher.md](2026-07-22--2026-07-27-engine-dlls-and-launcher.md) | движковые DLL и лаунчер | архитектура порта на Rust, `mll_fs`, `mll_core`, `Storage`, `muffle`, `vis`, `vis_mesh`, `StartUp.exe`, дифф-оракл |
| [2026-07-28-m2-base-level-and-lightmaps.md](2026-07-28-m2-base-level-and-lightmaps.md) | M2 base + M2.1 | загрузка уровня, базовая текстура, лайтмапы, `general/basis`, порядок кватерниона |
| [2026-07-29-m2.2-m2.7-renderer-fidelity.md](2026-07-29-m2.2-m2.7-renderer-fidelity.md) | M2.2–M2.7 | состояние отрисовки, DDS, этажи, multipass, небо, анимация, мипмапы |
| [2026-07-30-recon-graph-gamma-atlas-sky.md](2026-07-30-recon-graph-gamma-atlas-sky.md) | recon-граф и цвет | весь `kdgame.exe` в графе, гамма-рампа, атлас снизу вверх и BGR, оси скайбокса |
| [2026-07-31-effects-lighting-and-mipmaps.md](2026-07-31-effects-lighting-and-mipmaps.md) | эффекты и освещение | halo, частицы, лайтмап объектов, потерянный `tan`, альфа кадра, мип-путь оригинала, вырожденные UV данных КДР |
| [2026-08-01-m3-completion-and-m4-data-layer.md](2026-08-01-m3-completion-and-m4-data-layer.md) | M3 закрыт, данные M4 | флаги `-entry`/`-phase`, смена карты, спавн предметов, формат `.SKEL` с нуля, три магии `.SKIN`, `species`, `people`/`tech`, спавн-таблицы |

## Смежные документы

* `docs/m2-status.md` — что в M2 готово и что нет, единым списком.
* `docs/bugs/` — найденные и НЕ исправленные расхождения с оригиналом.
* `docs/00-canonical-module-flow.md` — playbook порта любого модуля.
* `docs/04-recon-corpus.md` + `docs/RECON-CHEATSHEET.md` — как спрашивать граф `kdgame.exe`.
* `recon/annotations/kdgame.jsonl` — заметки по функциям оригинала (в git, переживают пересборку).
