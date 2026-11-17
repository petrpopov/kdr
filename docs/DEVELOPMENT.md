# KDRPort — для разработчика

Описание для игроков — [README](../README.md), справка по настройкам — [docs/wiki](wiki/README.md). Пути — от корня репозитория.

KDRPort — движок «Код Доступа: Рай», переписанный на Rust. Исходников оригинала нет: поведение восстановлено по исполняемым файлам и данным и сверено с оригиналом.

Порядок работы с модулями — [`docs/00-canonical-module-flow.md`](00-canonical-module-flow.md), задачи — [`notebook-todo.md`](../notebook-todo.md), слои тестов — [`crates/kdgame/tests/README.md`](../crates/kdgame/tests/README.md).

## 1. Что поставить

**Rust** через [rustup](https://rustup.rs). Версия сервера сборок — 1.97.1:
```bash
rustup toolchain install 1.97.1 --component clippy rustfmt
rustup default 1.97.1
```
На Windows rustup попросит Visual Studio Build Tools (компонент «Разработка классических приложений на C++»).

**Компилятор C** (openh264, звук на Linux):

| Система | Пакеты |
|---|---|
| macOS | `xcode-select --install` |
| Ubuntu / Debian | `sudo apt install build-essential pkg-config libasound2-dev` |
| Fedora | `sudo dnf install gcc gcc-c++ pkgconf-pkg-config alsa-lib-devel` |
| Windows | Visual Studio Build Tools |

**По желанию:** Python 3 (проверки в `tools/`); ffmpeg (только сверка декодера роликов, `cargo test -p bink --test reference`); для сборки под Windows с Mac/Linux — `rustup target add x86_64-pc-windows-gnu` и mingw-w64.

## 2. Сборка и запуск

```bash
git clone https://github.com/petrpopov/kdr.git && cd kdr
cargo build                                          # всё, отладочная сборка
cargo build --release -p kdr-game -p options_ui      # target/release/kdrport, kdrport-options

KDR_GAME_DIR=/путь/к/игре cargo run -p kdr-game --bin kdrport --release -- -nointro -nofilms -windowed
# сразу на карту:  ... -- -nointro -nofilms -windowed -level h_house

cargo build --release --target x86_64-pc-windows-gnu -p kdr-game -p options_ui   # Windows с Mac/Linux
cargo build --profile debugging -p kdr-game                                       # для отладчика
```

Папка игры — та, где лежит `Data/`. Без `KDR_GAME_DIR` порт ищет игру сам (раздел 5). Флаги запуска — [docs/wiki/launch-flags.md](wiki/launch-flags.md).

## 3. Тесты и проверки

```bash
cargo test -p kdgame                     # быстрые, без данных игры
cargo test -p kdgame --features scene    # на настоящих картах (нужна игра)
cargo test -p options -p options_ui -p skin_ui
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
python3 tools/check_wiring.py            # каждый модуль логики подключён к игре
python3 tools/check_layers.py            # зависимости слоёв kdgame идут только вниз
```

Тесты kdgame — только в отладочном профиле, `CARGO_TARGET_DIR` не задавать.

### Пути к данным игр

Тесты, примеры, `kdr-harness` и скрипты `tools/` берут папки игр только из переменных окружения (имена — `crates/test_paths`, для скриптов — `tools/kdr_env.py`). Одна переменная на игру:

| переменная | что |
|---|---|
| `KDR_GAME_DIR` | основная установка, если задана явно; её же читает игра |
| `KDR_REMASTER_DIR` | «Код Доступа: Рай» ремастер — основная установка, если `KDR_GAME_DIR` не задан |
| `KDR_PC18_DIR` | «Код Доступа: Рай» до ремастера |
| `KDR_STOCK_DIR` | «Власть Закона: Полицейские истории» |
| `KDR_RECON_DIR` | корпус декомпиляции (`kdr-recon`) |

Нет переменной — тест пропускается с сообщением `skip: …`; слои `scene`/`corpus`/`gpu` без основной установки падают.

Значения удобно положить в `.cargo/config.toml` в каталоге **выше** репозитория (cargo читает его для всех вложенных проектов, скрипты — через `tools/kdr_env.py`):

```toml
[env]
KDR_REMASTER_DIR = "/путь/к/ParadiseCrackedRemaster"
KDR_PC18_DIR = "/путь/к/ParadiseCracked"
KDR_STOCK_DIR = "/путь/к/PowerOfLawMissions"
KDR_RECON_DIR = "/путь/к/kdr-recon"
```

`KDR_GAME_DIR` в этот файл не класть: cargo подставит его и в `cargo run`, и он перебьёт установку, выбранную в окне настроек.

## 4. Устройство репозитория

```
crates/
  mll_fs/                                     файловая система: паки, диск, приоритеты
  mll_core/ storage/ muffle/ vis/ vis_mesh/   модули движка (бывшие DLL)
  kdgame/      игра: логика, уровни, интерфейс, бой, ИИ, сценарии, сейвы
  skin_ui/     окно, ввод, вывод на экран (winit + wgpu), звук
  bink/        декодер роликов Bink
  video/       ролики (.bik, запасной путь .h264)
  options/     настройки, клавиши, поиск папки игры, справка
  options_ui/  окно настроек kdrport-options
  gamepick/    окно выбора папки игры
  startup/     окно запуска (аналог StartUp.exe)
  game/        программа kdrport
  harness/     прогонщик сценариев без окна
  test_paths/  пути к данным игр для тестов
kdrport_update/   правки данных игры поверх паков
docs/ tools/ ci/ packaging/ .woodpecker/ (последний не используется)
```

## 5. Папки и поставка

В папке игры порт заводит `kdrport_config/` (`system.cfg`), `kdrport_update/`, `kdrport_logs/`, `.kdrport_cache/`; сейвы — в `saves/` (`.json`).

Порядок поиска игры: `KDR_GAME_DIR` → последняя выбранная установка (`installs.txt`) → папка программы (на macOS и папка `.app`) → текущая папка → окно выбора.

Папка пользователя KDRPort (`installs.txt`, `port.cfg`, `keys.cfg`, `launcher.cfg`): macOS `~/Library/Application Support/KDRPort/`, Windows `%APPDATA%\KDRPort\`, Linux `~/.config/kdrport/`. `KDR_USER_DIR` подменяет её целиком.

Пакеты (`ci/package.sh windows|linux|macos <метка> <папка>`): zip для Windows, tar.gz для Linux, dmg с `KDRPort.app` и `KDRPort Options.app` для macOS. Данных игры в поставке нет.

## 6. Сборки и выпуски

Сервера сборок больше нет: коммиты отправляются прямо на GitHub (`git push`), проверки (раздел 3) запускаются локально, выпуски собираются на Mac с Apple Silicon. `.woodpecker/` и `ci/linux.Dockerfile` остались от бывшего сервера Woodpecker и не используются.

Выпуск — одной командой из корня репозитория:

```bash
git tag v1.2.3 && git push origin master v1.2.3
ci/release-local.sh v1.2.3               # три пакета в dist/ и черновик выпуска на GitHub
ci/release-local.sh v1.2.3 --no-upload   # только собрать
KDR_RELEASE_REF=master ci/release-local.sh v1.2.3 --no-upload   # пробная сборка ветки под будущей меткой
```

Собирается коммит метки, а не рабочее дерево: исходники выгружаются через `git archive` в `~/.cache/kdrport-release/src` (`KDR_RELEASE_WORK`), там же кэши сборки, так что повторный выпуск идёт быстро. Метка и коммит попадают в строку версии программ (`KDRPORT_RELEASE_TAG`, `KDRPORT_COMMIT`).

| система | как собирается | пакет |
|---|---|---|
| macOS | `x86_64-apple-darwin` + `aarch64-apple-darwin`, `MACOSX_DEPLOYMENT_TARGET=11.0`, склейка `lipo` | `KDRPort-<метка>-macos.dmg` |
| Windows | `x86_64-pc-windows-gnu` через mingw-w64 из Homebrew (`brew install mingw-w64`; среда выполнения UCRT — есть в Windows 10 и новее) | `KDRPort-<метка>-windows-x86_64.zip` |
| Linux | `x86_64-unknown-linux-gnu` в docker `--platform linux/amd64` на `rust:<версия rustc>-bookworm` | `KDRPort-<метка>-linux-x86_64.tar.gz` |

Linux: образ `kdrport-release-linux:<версия rustc>` собирается сам при первом выпуске (pkg-config и libasound2-dev с зеркала `KDR_DEBIAN_MIRROR`, по умолчанию `mirror.yandex.ru`: из контейнера на этой машине не открываются deb.debian.org, crates.io и GitHub). Крейты скачивает `cargo fetch` на самом Mac, контейнер берёт их из `~/.cargo` и собирает без сети; `target` лежит в томе docker `kdr-target-linux`. После сборки скрипт проверяет, что программам хватает glibc 2.35 (Ubuntu 22.04). Rust в образе — той же версии, что локальный `rustc` (образ с новой версией соберётся сам).

Выкладка — `ci/upload-release.sh`: создаёт черновик выпуска (если его ещё нет) и загружает пакеты с заменой. Нужен `gh auth login` или `GH_TOKEN`. Метка должна быть уже отправлена на GitHub и указывать на тот же коммит — иначе скрипт остановится. Черновик публикуется вручную на странице [Releases](https://github.com/petrpopov/kdr/releases).

## 7. Журналы

Каждый запуск пишет `<игра>/kdrport_logs/kdrport_ГГГГ-ММ-ДД_ЧЧ-ММ-СС.log` (последние 20): версия, система, пути, аргументы, код выхода. При ошибке присылайте папку `kdrport_logs/` целиком. Выключить: `-nolog` или `port.log.enabled "0"`.

## 8. Снимки экрана

- Живое окно: `KDR_FRAME_SHOTS=<папка>` (кадр раз в `KDR_FRAME_SHOTS_EVERY` секунд, по умолчанию 5).
- Без окна: команда `screenshot <файл.png>` в сценарии `kdr-harness` (`crates/harness/README.md`).
- Окно настроек: `kdrport-options --tab <вкладка> --screenshot <файл.png>`.

Перед запуском на настоящей папке игры сохраните `kdrport_config/`: порт переписывает `system.cfg` при выходе.
