# KDRPort — для разработчика

> Описание порта для игроков — в [README](../README.md); справка по настройкам — [docs/wiki](wiki/README.md). Пути ниже — от корня репозитория.

KDRPort — переписанный с нуля на Rust движок «Код Доступа: Рай» (ремастер на движке «Власть Закона» 1.64). Исходников оригинала нет: поведение восстановлено по исполняемым файлам и данным и сверено с оригиналом. Это не замена DLL один в один, а новая программа, которая ведёт себя как оригинал (по духу как DevilutionX для Diablo).

Правила работы с модулями и пометки доказательств: [`docs/00-canonical-module-flow.md`](00-canonical-module-flow.md). Очередь задач: [`notebook-todo.md`](../notebook-todo.md). Слои тестов: [`crates/kdgame/tests/README.md`](../crates/kdgame/tests/README.md).

## 1. Что поставить

### Rust
Нужен Rust через **rustup** — официальный установщик: <https://rustup.rs> (документация: <https://www.rust-lang.org/ru/tools/install>).

- **macOS / Linux:**
  ```bash
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
  ```
- **Windows:** скачать и запустить `rustup-init.exe` со страницы <https://rustup.rs>. Он попросит поставить **Visual Studio Build Tools** (компонент «Разработка классических приложений на C++») — <https://visualstudio.microsoft.com/ru/visual-cpp-build-tools/>.

После установки появятся `cargo` (сборка и тесты) и `rustc`. Проверка: `cargo --version`.

Версия, на которой собирается сервер сборок, — **1.97.1**. Поставить её и сделать основной:
```bash
rustup toolchain install 1.97.1 --component clippy rustfmt
rustup default 1.97.1
```

### Системные пакеты
Часть зависимостей собирает код на C (декодер видео openh264, звук на Linux), поэтому нужен компилятор C:

| Система | Что поставить |
|---|---|
| macOS | Command Line Tools: `xcode-select --install` |
| Ubuntu / Debian | `sudo apt install build-essential pkg-config libasound2-dev` |
| Fedora | `sudo dnf install gcc gcc-c++ pkgconf-pkg-config alsa-lib-devel` |
| Windows | Visual Studio Build Tools (см. выше) |

### Необязательно
- **ffmpeg** (по желанию) — только эталон для сверки декодера роликов (`cargo test -p bink --test reference`); игре он не нужен: ролики `.bik` порт играет сам. macOS: `brew install ffmpeg`, Ubuntu: `sudo apt install ffmpeg`, Windows: <https://ffmpeg.org/download.html>.
- **Python 3** — проверки `tools/check_wiring.py` и `tools/check_layers.py`.
- **Сборка под Windows с Mac или Linux:** `rustup target add x86_64-pc-windows-gnu` и mingw-w64 (macOS: `brew install mingw-w64`, Ubuntu: `sudo apt install gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64`).

## 2. Как собрать и запустить

Репозиторий — одно рабочее пространство cargo: корневой `Cargo.toml` перечисляет крейты в `crates/`.

```bash
git clone https://github.com/petrpopov/kdr.git && cd kdr

# Собрать всё (отладочная сборка, target/debug)
cargo build

# Собрать программы для игры (оптимизированная сборка, target/release)
cargo build --release -p kdr-game -p options_ui
#   target/release/kdrport          — игра
#   target/release/kdrport-options  — окно настроек

# Запустить игру с указанной папкой игры
KDR_GAME_DIR=/путь/к/ParadiseCrackedRemaster \
  cargo run -p kdr-game --bin kdrport --release -- -nointro -nofilms -windowed

# Сразу на карту (отладочный режим порта)
KDR_GAME_DIR=... cargo run -p kdr-game --bin kdrport --release -- -nointro -nofilms -windowed -level h_house
```

Нужна установленная игра — папка, где лежат `kdgame.exe` и `Data/`. Без `KDR_GAME_DIR` игра ищет её сама и при неудаче открывает окно выбора папки (см. раздел 5). На Windows вместо `KDR_GAME_DIR=... cargo run` в PowerShell: `$env:KDR_GAME_DIR="C:\Games\..."; cargo run ...`.

Флаги командной строки описаны в [docs/wiki/launch-flags.md](wiki/launch-flags.md).

**Сборка под Windows с Mac/Linux:**
```bash
cargo build --release --target x86_64-pc-windows-gnu -p kdr-game -p options_ui
```

**Пошаговая отладка** (lldb/gdb, без оптимизаций): `cargo build --profile debugging -p kdr-game`.

## 3. Тесты и проверки

```bash
cargo test -p kdgame                 # быстрые тесты игры, без данных игры (секунды)
cargo test -p kdgame --features scene   # плюс тесты на настоящих картах (нужна игра, KDR_GAME_DIR)
cargo test -p options -p options_ui -p skin_ui
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
python3 tools/check_wiring.py        # каждый модуль логики подключён к игре
python3 tools/check_layers.py        # слои kdgame не нарушены
```

Тесты kdgame — только в отладочном профиле, `CARGO_TARGET_DIR` не задавать. Все слои (карты, корпус всех карт, видеокарта) и что им нужно — в [`crates/kdgame/tests/README.md`](../crates/kdgame/tests/README.md). Полный прогон `cargo test --workspace` долгий.

### Где лежат данные игр: переменные окружения

В репозитории нет путей машины разработчика: тесты, примеры (`crates/*/examples`), прогонщик сценариев (`kdr-harness`) и скрипты `tools/` берут папки игр **только** из переменных окружения. Имена определены в одном месте — крейт `crates/test_paths` (`kdr_test_paths`), для скриптов — `tools/kdr_env.py`.

| переменная | что |
|---|---|
| `KDR_GAME_DIR` | основная установка, если задана ЯВНО (в команде или в shell); её же читает игра, см. раздел 5 |
| `KDR_REMASTER_DIR` | «Код Доступа: Рай» ремастер — основная установка, если `KDR_GAME_DIR` не задан |
| `KDR_REMASTER205_DIR` | ремастер 2.05 |
| `KDR_REMASTER21_DIR` | ремастер 2.1 |
| `KDR_STOCK_DIR` | «Власть Закона: Полицейские истории» 1.64 |
| `KDR_PC18_DIR` | «Код Доступа: Рай» 1.8.0 (до ремастера) |
| `KDR_PC_ORIGINAL_DIR` | «Код Доступа: Рай» первого издания (2002), только проверка ключей паков |
| `KDR_RECON_DIR` | корпус декомпиляции (приватный репозиторий `kdr-recon`) |

Частные переопределения (`KDR_MAPS`, `KDR_MODELS`, `KDR_DATA_UNPACKED`, `KDR_PAK_DIR`, `KDR_UNPACKED_DIR`, `KDR_SENG_DIR`, `KDR_BINK_DIRS`) по умолчанию считаются от основной установки.

Нет переменной — тест, которому нужна эта установка, пропускается и печатает `skip: переменная … не задана`. Исключение — слои `scene`/`corpus`/`gpu` крейта `kdgame`: им без основной установки включаться незачем, они падают с понятным сообщением. Примеры и `kdr-harness` без неё останавливаются с ошибкой (харнесс, взяв папку из `KDR_REMASTER_DIR`, сам выставляет `KDR_GAME_DIR` своему процессу — движку); скрипты `tools/` — тоже (`tools/kdr_env.py`).

**Чтобы не экспортировать руками**, значения кладутся в `.cargo/config.toml` секцией `[env]` в каталоге **выше** репозитория (cargo ищет `.cargo/config.toml` в текущем каталоге и во всех родительских, так что файл в родительском каталоге действует на все проекты внутри, включая рабочие копии `git worktree`). Сам файл в репозиторий не попадает. Пример `<родитель репозитория>/.cargo/config.toml`:

```toml
[env]
KDR_REMASTER_DIR = "/путь/к/ParadiseCrackedRemaster"
KDR_REMASTER205_DIR = "/путь/к/ParadiseCrackedRemaster_2.05"
KDR_REMASTER21_DIR = "/путь/к/ParadiseCrackedRemaster_2.1"
KDR_STOCK_DIR = "/путь/к/PowerOfLawMissions"
KDR_PC18_DIR = "/путь/к/ParadiseCracked_1.8.0"
KDR_PC_ORIGINAL_DIR = "/путь/к/ParadiseCracked"
KDR_RECON_DIR = "/путь/к/kdr-recon"
```

Переменная, заданная в окружении, главнее значения из файла. Скрипты `tools/` (их запускает не cargo) читают тот же файл сами через `tools/kdr_env.py`; shell-скрипты — так же: `GAME="$(python3 tools/kdr_env.py KDR_GAME_DIR)"`.

**`KDR_GAME_DIR` в `[env]` не класть.** `[env]` действует и на `cargo run`: игра и окно настроек берут `KDR_GAME_DIR` первым, и заданный там путь перебивал бы установку, выбранную в окне настроек. Поэтому основной ремастер в файле — `KDR_REMASTER_DIR`; тесты, примеры, харнесс и скрипты берут `KDR_GAME_DIR`, если он задан явно, иначе `KDR_REMASTER_DIR`. `cargo run -p kdr-game` без переменных в shell открывает запомненную установку.

Проверить, что тесты обходятся без данных: `env -u KDR_REMASTER_DIR … cargo test` не помогает (cargo снова подставит значение из файла) — временно переименуйте `.cargo/config.toml`.

## 4. Устройство репозитория

```
Cargo.toml        рабочее пространство
crates/
  mll_fs/         файловая система: паки (zip), диск, приоритеты
  mll_core/ storage/ muffle/ vis/ vis_mesh/   модули движка (бывшие DLL оригинала)
  kdgame/         игра: логика, уровни, интерфейс, бой, ИИ, сценарии, сейвы
  skin_ui/        окно, ввод, вывод на экран (winit + wgpu), звук
  bink/           декодер роликов Bink 1 и Bink Audio (чистый Rust)
  video/          ролики: `.bik` через bink, запасной путь — `.h264` через openh264
  options/        каталог настроек, раскладка клавиш, поиск папки игры, справка
  options_ui/     окно настроек kdrport-options (egui)
  gamepick/       окно выбора папки игры
  startup/        окно запуска (аналог StartUp.exe)
  game/           итоговая программа kdrport
  harness/        прогонщик сценариев без окна (снимки, проверки)
  test_paths/     пути к данным игр для тестов (переменные окружения, раздел 3)
kdrport_update/   правки данных игры, которые порт кладёт поверх паков
docs/ tools/ ci/ packaging/ .woodpecker/
```

## 5. Папка игры, папки порта и поставка

Порт называется **KDRPort**: программы `kdrport` и `kdrport-options`, в папке игры свои папки `kdrport_config/` (настройки игры: `system.cfg` без `port.*`), `kdrport_update/` (обновления), `kdrport_logs/` (журналы), `.kdrport_cache/` (кэш). Сейвы — в общей `saves/` (файлы порта `.json`).

Игровых данных в поставке нет. Порт ищет установленную игру (узнаётся по данным `Data/`, exe не нужен) так: `KDR_GAME_DIR`, затем последняя выбранная установка из списка `installs.txt` (macOS `~/Library/Application Support/KDRPort/`, Windows `%APPDATA%\KDRPort\`, Linux `~/.config/kdrport/`; прежний `game_dir.txt` переносится, код — `crates/options/src/installs.rs`), папка программы (на macOS ещё папка, где лежит `.app`), текущая папка. Не нашёл — окно выбора папки. Код: `crates/options/src/game_dir.rs`, окно — `crates/gamepick`. Старые имена папок (`kdr_config`, `kdr_update`, `logs`) переименовываются при запуске.

Пакеты выпуска (`ci/package.sh windows|linux|macos <метка> <папка программ>`): `KDRPort-<метка>-windows-x86_64.zip`, `KDRPort-<метка>-linux-x86_64.tar.gz`, `KDRPort-<метка>-macos.dmg` (`KDRPort.app` + `KDRPort Options.app`, `tools/make_macos_app.sh`).

## 6. Сервер сборок и выпуски

Сборки идут не на GitHub Actions, а на своём сервере (Woodpecker, `https://ci.ezheg.xyz`): описания в `.woodpecker/`.
- **Каждый пуш в `master` и pull request** — проверки на Linux (форматирование, `check_wiring`, `check_layers`, clippy, тесты) и Mac (clippy, тесты x86_64, сборка arm), сборка под Windows.
- **Метка `v*`** (`git tag v0.2.0 && git push origin v0.2.0`) — пакеты для трёх систем выкладываются черновиком в [Releases](https://github.com/petrpopov/kdr/releases); опубликовать — кнопкой Publish.

Сборщик Linux берёт код из копии репозитория на сервере (скачивание с GitHub оттуда очень медленное), поэтому у `origin` два адреса для `git push`: сначала копия на сервере, потом GitHub. Коммит, которого нет в копии (например, слияние на сайте GitHub), на Linux не соберётся.

## 7. Журналы

Каждый запуск `kdrport` пишет журнал: `<папка игры>/kdrport_logs/kdr_ГГГГ-ММ-ДД_ЧЧ-ММ-СС.log` (хранятся последние 20). В шапке — версия, система, пути и аргументы; падение видно по последней строке `process finished: killed by signal …`. **Если что-то сломалось — пришлите всю папку `kdrport_logs/`.** Выключить: флаг `-nolog` или «Диагностика → Писать журнал запуска» в `kdrport-options` (`port.log.enabled "0"`). Устройство: `kdrport` запускает сам себя дочерним процессом и копирует его вывод в файл и консоль (`crates/kdgame/src/core/logging.rs`).

## 8. Снимки экрана для README и проверки вида

Картинки в `docs/images/` сняты с порта, без правки руками:

- **Живое окно игры** — переменная `KDR_FRAME_SHOTS=<папка>`: каждые `KDR_FRAME_SHOTS_EVERY` секунд (по умолчанию 5) кадр, уходящий на экран, пишется в `<папка>/frame_NNN.png`. Работает и при заблокированном экране. Код: `crates/skin_ui/src/frame_shots.rs`.
  ```bash
  KDR_FRAME_SHOTS=/tmp/shots KDR_FRAME_SHOTS_EVERY=3 KDR_GAME_DIR=... \
      cargo run -p kdr-game --bin kdrport --release -- -nointro -nofilms -windowed
  ```
- **Сценарии без окна** — команда `screenshot <файл.png>` прогонщика `kdr-harness` (кадр 1280×720), см. `crates/harness/README.md`.
- **Окно настроек** — `kdrport-options --tab <вкладка> --screenshot <файл.png>`.

Настройки порта (`port.*`, `keys.cfg`, `launcher.cfg`) общие для всех игр и лежат в папке пользователя рядом с `installs.txt` (`port.cfg`, код — `crates/options/src/port_config.rs`); для `port.*` общий файл главнее `system.cfg` игры, при первом запуске он создаётся из `system.cfg` последней выбранной установки. Переменная `KDR_USER_DIR` подменяет папку пользователя целиком (список установок и общие настройки) — для ручных проверок, чтобы не трогать свои файлы. Тесты и стенд файлов машины не читают: запись (и чтение) настроек включает только настоящий запуск игры.

Перед запуском на настоящей папке игры сохраните `kdr_config/` и `kdrport_config/`: запуск переносит старые папки на новые имена, при выходе переписывает `system.cfg` игры (после переноса уже без `port.*`) и может записать размер окна. Удобнее собрать «теневую» папку из символических ссылок на содержимое игры со своей `kdrport_config/system.cfg`.

## 9. Метод

Для каждого модуля: разведка исполняемого файла (IDA, idalib) → переписать на Rust поведение → сверить с оригиналом (байт в байт, где есть эталон; вызовом исходной DLL, где важно поведение на краях). В каждом крейте ведётся таблица соответствия: экспорт оригинала → символ порта → чем проверено → состояние.

Все модули движка (`mll_fs`, `mll_core`, `storage`, `muffle`, `vis`, `vis_mesh`) и программы (`kdgame` → `kdrport`, `Options` → `kdrport-options`, `StartUp` → `startup`) перенесены и подключены. Что открыто и что ждёт проверки глазами — в [`notebook-todo.md`](../notebook-todo.md).
