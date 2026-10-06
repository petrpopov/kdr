# Правила для агентов, правящих баги KDR

- Отвечать по-русски. Крейт `crates/kdgame`, пути в задачах — от `crates/kdgame/src/`.
- git только как `/usr/bin/git` (обычный `git` перехватывает хук).
- **Шаг 0:** `/usr/bin/git merge main` в своём worktree (worktree создан от старого коммита; в main уже есть
  волна 0, HEAD main = 1558a6a8 или новее). Проверить `/usr/bin/git log --oneline -1`. Не слилось — остановиться и сообщить.
- Запрещено: `git checkout --`, `git stash`, `git add -A`, `cargo fmt --all` (только `rustfmt <свой файл>`),
  `cargo test --workspace`, `--all-features`, удалять чужие файлы, задавать `CARGO_TARGET_DIR`, release-профиль для тестов.
- Опора — код оригинала: корпус и дизассемблер (`tools/recon_query.py`, `tools/ida_disasm.py`, `tools/pe_disasm.py`,
  `recon/`, `docs/archive/RECON-CHEATSHEET.md`). Псевдокод Hex-Rays — гипотеза до проверки дизассемблером. Данные игры:
  `KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster`; распакованные скрипты: `scratch/kdr_scripts_unpacked/`
  (в основном чекауте `/Users/petrpopov/Developer/projects/main/kdr/scratch/...`, если в worktree нет).
  Если поведение оригинала вывести нельзя — не угадывать, описать в отчёте.
- Логи прогонов владельца: `/Users/petrpopov/Developer/projects/main/kdr/run1.log`, `run2.log`, свежий — `bgrun.log`
  (большие, grep; в `bgrun.log` блоки `kdr DUMP`). Анализ багов: `bugs/plan.md` (раунд 1), `bugs/plan-round2.md` (раунд 2)
  — в основном чекауте `/Users/petrpopov/Developer/projects/main/kdr/bugs/`.
- Комментарии: одна строка смысла + причина/ловушка; пометки источника `{ДИЗ}`, `{ПСК sub_X}`, `{ДАН}`, `{ВЫВ}`;
  без номеров задач и дат. `sub_XXXXXX` в doc-комментариях читает `tools/portmap_gen.py`.
- На каждый баг — тест, который падает до правки (проверить, что падает).
- Модуль не готов, пока игра его не вызывает: грепнуть вызывающих ключевой функции, `python3 tools/check_wiring.py` (exit 0).
- **Перед коммитом обязательно, целиком:**
  - `cargo test -p kdgame --lib`
  - `KDR_GAME_DIR=… cargo test -p kdgame --features scene --test scene --test unit --no-fail-fast` (~2 мин)
  - `--features scene --lib <фильтры по теме>`
  - `python3 tools/check_wiring.py`, `python3 tools/portmap_gen.py`
  - clippy: известная чужая ошибка в `vis_mesh/src/mesh.rs:306` — игнорировать; своих новых предупреждений быть не должно.
  Красный чужой тест: разобраться, устарел ли он законно (доказать по оригиналу) или правка ошибочна.
- Коммит в свою ветку: `/usr/bin/git add <файлы поимённо>`, сообщение по-русски, последняя строка
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Отчёт ≤ 300 слов: ветка, хэш, по каждому багу «исправлено / частично / нет» и почему, что установлено по оригиналу
  (адреса), какие тесты прогнаны и итог.
