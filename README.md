<div align="center">

<img src="docs/images/logo.png" width="88" height="88" alt="KDRPort">

<h1>KDRPort</h1>

<p>
  <strong>Кроссплатформенный игровой движок для «Кода Доступа: Рай» и «Власти Закона».</strong><br>
  Написан с нуля на Rust — запускается нативно на Windows, macOS и Linux без Wine, эмуляторов и старых DLL.
</p>

<p>
  Русский · <a href="README.en.md">English</a>
</p>

<p>
  <a href="https://github.com/petrpopov/kdr/releases/latest"><strong>Скачать релиз</strong></a> ·
  <a href="https://kdrport.ru">Сайт проекта</a> ·
  <a href="docs/wiki/README.md">Справка</a> ·
  <a href="docs/ENGINE-FEATURES.md">Возможности</a> ·
  <a href="docs/ENGINE-FIXES.md">Исправления</a>
</p>

<p>
  <a href="https://github.com/petrpopov/kdr/releases/latest"><img src="https://img.shields.io/badge/version-v0.2.2-D6598F?style=flat-square&labelColor=2B1B29" alt="Version v0.2.2"></a>
  <img src="https://img.shields.io/badge/Rust-2021-D6598F?style=flat-square&labelColor=2B1B29&logo=rust&logoColor=F2E6E0" alt="Written in Rust">
  <img src="https://img.shields.io/badge/platforms-Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-D6598F?style=flat-square&labelColor=2B1B29" alt="Platforms: Windows, macOS, Linux">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-D6598F?style=flat-square&labelColor=2B1B29" alt="License: Apache-2.0"></a>
</p>

<br>

<img src="docs/images/showcase.gif" width="800" alt="Геймплей KDRPort в «Коде Доступа: Рай», «Ремастере» и «Власти Закона»">
<br>
<sub>«Код Доступа: Рай», «Код Доступа: Рай. Ремастер» и «Власть Закона» на современном движке KDRPort.</sub>

</div>

---

## Совместимые игры Reality 4.13

| Игра | Поддерживаемая версия | Примечание |
|---|---|---|
| **Код Доступа: Рай** (*Paradise Cracked*) | `1.8.0` | Работает на логике движка «Власти Закона» (есть мирный режим и вид из глаз) |
| **[Код Доступа: Рай. Ремастер](https://paradisecracked.ru)** | `2.04` и новее | Проверено на версиях игры от [команды Ремастера](https://paradisecracked.ru) 2.04+, но поскольку это не связанные проекты, гарантия совместимости не 100%, а 99,95% |
| **Власть Закона: Полицейские Истории** | `1.64` | Оригинальная «Власть Закона» (не ПИ) тоже должна поддерживаться, но не проверялась |

> [!IMPORTANT]
> **Игровые данные не входят в комплект.** Для работы нужна ваша собственная копия игры (папка `Data` с `.pak`-архивами). Оригинальный `.exe` и Windows-библиотеки не требуются.

---

## Ключевые возможности

- **Нативный рендеринг и звук на Rust** — графический стек `wgpu` + `winit` и аудиодвижок `cpal` + `symphonia` вместо DirectDraw / Direct3D 7, без Wine и эмуляции.
- **Широкий экран и масштаб интерфейса** — любые разрешения, режим окна, полный экран без рамки, расширенный горизонтальный обзор без обрезки по вертикали, масштабирование HUD и размытый фон для меню 4:3.
- **KDRPort Options** — менеджер нескольких установок, переназначение клавиш, выбор модов, редактор сохранений (JSON и импорт старых `.sav`) и загрузка [HD-паков](docs/wiki/hd-resources.md) (интерфейс 4×, ролики 2× AV1).
- **Встроенный декодер видео** — оригинальные ролики Bink (`.bik`) воспроизводятся напрямую, без сторонних кодеков.
- **Распаковка установщиков без Windows** — достаёт игровые данные из setup `.exe` и `.zip` прямо в окне запуска или через `kdrport --unpack-installer`.
- **[YOLO Mode](docs/wiki/yolo.md)** — отключаемый набор улучшений геймплея (по умолчанию выключен): отряд больше 6 бойцов, групповое выделение и одновременные приказы, отмена хода (`Ctrl+Z`), поездки на трамвае, перенос машин и дронов между картами, извлечение имплантов и другое.
- **Исправлены ошибки оригинала** — устранены десятки вылетов, ошибок освещения, зависаний хода ИИ и падений парсеров данных (см. [полный список](docs/ENGINE-FIXES.md)); правки данных из `kdrport_update/` применяются неразрушающе поверх оригинальных паков.
- **Поддержка оригинальных модификаций** — родные моды поддерживаются в теории, но глубокой проверки не было, поэтому возможны ошибки. Если столкнётесь с проблемой — [создайте issue](https://github.com/petrpopov/kdr/issues).

---

## Скриншоты

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/screen-access-code.webp" alt="Код Доступа: Рай 1.8.0 в KDRPort">
      <br>
      <sub><b>Код Доступа: Рай (1.8.0)</b> — Оригинал</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/screen-access-code-remaster.webp" alt="Код Доступа: Рай. Ремастер в KDRPort">
      <br>
      <sub><b>Код Доступа: Рай. Ремастер</b> — от команды <a href="https://paradisecracked.ru">Ремастера</a></sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/screen-rule-of-law.webp" alt="Власть Закона: Полицейские Истории в KDRPort">
      <br>
      <sub><b>Власть Закона (1.64)</b></sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/screen-options.webp" alt="Окно настроек KDRPort Options">
      <br>
      <sub><b>KDRPort Options</b> — настройки, установки, сейвы и HD-паки</sub>
    </td>
  </tr>
</table>

---

## YOLO Mode

Изменения, о которых меня никто не просил, но я всё равно их сделал — хотелось избавиться от части ограничений и сделать игру такой, какой всегда её хотелось видеть. По умолчанию все опции выключены и включаются в настройках. **Теперь можно:**

- Вынимать импланты (наконец-то!). Правда, за это есть штрафы.
- Отключать надоедливую тяжёлую музыку.
- Взять в отряд больше шести персонажей.
- Отдавать команды нескольким участникам отряда одновременно.
- Отменить последний ход, если случайно кликнул не туда.
- Бегать без потери точности.
- Подсвечивать все активные двери и сейфы по `Tab`.
- Кликать на активные объекты за закрытыми дверями.
- Перевозить дроны и машины с карты на карту.

Полный список опций — в [справке по YOLO Mode](docs/wiki/yolo.md).

---

## Быстрый старт

Скачайте сборку для вашей системы на странице [**Releases**](https://github.com/petrpopov/kdr/releases/latest) или на [kdrport.ru/download](https://kdrport.ru/download).

### Windows

- Распакуйте `.zip` куда угодно и запустите `kdrport.exe` (настройки — `kdrport-options.exe`).
- Сборка не подписана: если SmartScreen покажет предупреждение, нажмите **«Подробнее» → «Выполнить в любом случае»**.

### macOS

- Откройте `.dmg` (macOS 11+, Intel и Apple Silicon) и перетащите `KDRPort.app` и `KDRPort Options.app` в «Программы».
- Приложение не подписано, поэтому перед первым запуском снимите карантин в Терминале:

```sh
xattr -c "/Applications/KDRPort.app"
xattr -c "/Applications/KDRPort Options.app"
```

### Linux

- Распакуйте `.tar.gz` и запустите `./kdrport` (настройки — `./kdrport-options`).
- Если файл не запускается, дайте право на запуск: `chmod +x kdrport kdrport-options`.

При первом запуске укажите папку с установленной игрой (`Data`) или нажмите **«Распаковать игру из установщика…»** (из терминала: `kdrport --unpack-installer <файл_установщика> <папка_назначения>`). Подробнее — в [руководстве по запуску](docs/wiki/getting-started.md).

---

## Сборка из исходников

Требуется установленный [Rust](https://rustup.rs/) (edition 2021). На **Linux** дополнительно нужны заголовочные файлы ALSA и `pkg-config`:

```sh
# Ubuntu / Debian
sudo apt install build-essential pkg-config libasound2-dev

# Fedora
sudo dnf install gcc gcc-c++ pkgconf-pkg-config alsa-lib-devel
```

Сборка движка (`kdrport`) и окна настроек (`kdrport-options`):

```sh
git clone https://github.com/petrpopov/kdr.git
cd kdr
cargo build --release --locked -p kdr-game -p options_ui
```

Готовые бинарники появятся в `target/release/`:

```sh
# Запуск окна настроек
./target/release/kdrport-options

# Или прямой запуск игры
KDR_GAME_DIR=/path/to/game ./target/release/kdrport
```

---

## Документация

| Раздел | Описание |
|---|---|
| [Оглавление справки](docs/wiki/README.md) | Все настройки графики, звука, камеры, интерфейса и управления |
| [Быстрый старт](docs/wiki/getting-started.md) | Поиск игры, распаковка установщиков, пути конфигов и сейвов |
| [YOLO Mode](docs/wiki/yolo.md) | Подробное описание опциональных улучшений геймплея |
| [HD-ресурсы](docs/wiki/hd-resources.md) | Установка интерфейса 4× и роликов 2× через Options |
| [Консоль](docs/wiki/console.md) и [Диагностика](docs/wiki/debug.md) | Команды игровой консоли, журналы запуска и флаги |
| [Возможности порта](docs/ENGINE-FEATURES.md) | Сводка того, что добавил KDRPort |
| [Ошибки и исправления](docs/ENGINE-FIXES.md) | Какие баги оригинала исправлены и что работает иначе |
| [Решение проблем](docs/wiki/faq.md) | Ответы на частые вопросы |

---

## Где взять файлы старых игр?

Участники группы об играх на движке Reality 4.13 собрали ссылки на дистрибутивы в [обсуждении ВКонтакте](https://vk.ru/topic-215565701_49424403?offset=180).

KDRPort не распространяет файлы игр. Группа не связана с проектом и его сайтом.

---

## Лицензия

KDRPort — независимый открытый проект. Исходный код распространяется по лицензии [Apache License 2.0](LICENSE) (см. также [NOTICE](NOTICE)).

Игровые данные «Кода Доступа: Рай» и «Власти Закона» (паки, карты, текстуры, звук, видео, тексты) в поставку не входят, лицензией Apache 2.0 не покрываются и принадлежат своим правообладателям.
