# Options.exe — reconstruction project

Первый реальный таргет реконструкции: **`Options.exe`** — маленький GUI-конфигуратор
Paradise Cracked Remaster (короткое окно с опциями → сохранение в конфиг).
x86-32 PE, VS2012, STLport. ~223 функции. Источник:
`/Volumes/T7/Games/ParadiseCrackedRemaster/Options.exe`.

Цель: восстановить исходники и превратить в **компилируемый проект**.

## Структура
- `recon/` — вывод headless-разведки (карты: функции, импорты, строки, ресурсы, псевдокод).
- `src/` — реконструированный исходник (компилируемый проект).

## План
1. **Recon** (headless idalib) — метаданные, entry points, импорты (механизм конфига:
   INI `GetPrivateProfileString` / реестр `Reg*` / свой файл `CreateFile`?), строки
   (пути/ключи), список функций, диалоговые процедуры.
2. **Ресурсы** — вытащить DIALOG-шаблон(ы), строки, иконки из `.rsrc` (UI — декларативно,
   без реверса).
3. **Логика** — декомпилировать `WinMain` → `DialogProc`: загрузка конфига → заполнение
   контролов → по OK чтение контролов → запись конфига. + формат конфига.
4. **Reassembly** — собрать компилируемый Win32-проект (later: кроссплатформенный вариант).

## Как гонять recon
`TARGET=<copy> OUTDIR=Options/recon .venv-ida/bin/python tools/pe_recon.py`
(работать по копии бинарника в /tmp — см. корневой CLAUDE.md).

## Recon-находки (2026-07-21)
x86-32 PE, image base 0x400000, entry `start` @0x40aac6 (CRT→WinMain). 223 функции.
Импорты: COMCTL32, **DDRAW**, USER32, SHELL32, ole32, KERNEL32, MSVCR110 (VS2012), stlport.
Оригинал: `Options\Options.cpp`, PDB `C:\Work\CWP\VZ_CODE\executable\bin\Retail\Options.pdb`.

**Что делает программа:** пейджевый диалог опций «Paradise Cracked Options» с вкладками
Video/Game/Input/Mod; читает/пишет `system.cfg`; перечисляет видеорежимы через DirectDraw.

**C++ классы (из RTTI):** `Wnd` → `Dialog`; `MainWnd`; страницы `VideoPageDlg`,
`GamePageDlg`, `InputPageDlg`, `ModPageDlg`; `VFile` (загрузка файла в память);
`CasusImprovisus` (тип исключения).

**Config = `system.cfg`**, текстовый формат `ключ "значение"` (форматы `%s "%d"\n`,
`%s "%f"\n`, `%s "%s"\n`). Полная схема ключей (это и есть модель настроек):
`system.video.{driver,device,intel,width,height,bpp,freq,windowed,triple,gamma,`
`reflection,mipmap,texquality,effectsquality,shadowquality,lightmaps,usecompressing,`
`tl_optimization}`, `system.sound.type`. Плюс `%dx%d` для комбобокса разрешений, `\info.txt`.

**Ключевые адреса:**
- `start` @0x40aac6; создание диалога `sub_4047B0` (CreateDialogParamA, DialogProc=`DialogFunc`,
  `this` через SetWindowLongA GWLP_USERDATA).
- Конфиг: `VFile::load`=`sub_404B40` (fread всего файла), `fopen` в `sub_404C30`/`sub_406380`,
  `GetCurrentDirectoryA` в `sub_405820`.
- DDRAW: `DirectDrawEnumerateExA`/`DirectDrawCreateEx`/`EnumDisplaySettingsA` — перечисление режимов.
- Per-control geters/seters: кластер `GetWindowTextA`/`SetDlgItemTextA`/`SendMessageA`
  (0x408xxx–0x40Axxx) — по функции на поле опции.

## Ресурсы (извлечены → recon/resources/dialogs.txt)
5 диалогов:
- **101** `MainWnd` «Настройки игры»: `SysTabControl32`(1003) + Применить(1)/Отмена(2)/Запуск игры(3) + лого + «…Ремастер by Paradise Team v.2.04».
- **102** `VideoPageDlg` «Видео»: комбо driver(1004)/device(1007)/resolution(1008)/bpp(1006)/freq(1005); чек windowed(1009) mipmap(1010) triple(1011) usecompressing(1012) tl_optimization(1013) lightmaps(1015) reflection(1019) intel(1020); слайдеры texquality(1016) gamma(1014) effectsquality(1017) shadowquality(1018).
- **103** `InputPageDlg` «Управление»: слайдер мыши(1012) → system.input.sensitivity.
- **108** `ModPageDlg` «Наименование модификации»: комбо модов(1024)→game.mod, автор(1025), описание(1026); из `mods\`+`\info.txt`.
- **109** `GamePageDlg` «Настройки игрового процесса»: слайдеры anispeed(1015)/camera_speed(1016); чекбоксы game.* (dynamic_lights, mark_path, …); комбо сложности(1019).

## Полная схема конфига `system.cfg`
Неймспейсы: `system.video.*` (все 18 ключей выше), `system.sound.type`,
`system.input.sensitivity`, `system.net.refreshtime`; и `game.*`
(anispeed, camera_speed, dynamic_lights, mark_path, animaquality, mod, …).

## Статус — КОМПИЛИРУЕТСЯ ✅ (2026-07-21)
Реконструированный проект в `src/` собирается кросс-компиляцией с macOS в рабочий
Windows-exe, самодостаточный (только системные DLL).

**Сборка:** `bash Options/src/build.sh` (нужен `brew install mingw-w64`) →
`Options/build/Options.exe` (PE32+ GUI x86-64). Для 32-битной сборки: `TRIPLE=i686-w64-mingw32 bash build.sh`.

Проверено:
- ✅ Компиляция + линковка без ошибок.
- ✅ Все **5 диалогов** в пересобранном exe совпадают с оригиналом (style/rect/caption/контролы), кириллица корректна.
- ✅ **config-модуль** (точная схема `sub_407C20` + load/save) проверен round-trip'ом на хосте: формат `ключ "значение"` идентичен оригиналу.
- ✅ Самодостаточный: импортирует только COMCTL32/KERNEL32/USER32/SHELL32 + UCRT.

Файлы `src/`: `config.h/.cpp` (хранилище настроек), `main.cpp` (WinMain + таб + страницы + привязки), `Options.rc` + `resource.h` (ресурсы), `build.sh`, `CMakeLists.txt`.

## Исправлено ✅ (подтверждено в рантайме на Win11)
- ✅ **Логотип**: BITMAP-ресурс `LOGO` (93×302, извлечён из оригинала → `src/res/LOGO.bmp`)
  включён в `.rc`; статик `SS_BITMAP "logo"` грузит его по имени. Виден.
- ✅ **Кириллица/«?»**: сборка переведена на **Unicode** (W-API + широкие литералы,
  `-finput-charset=UTF-8`). Текст читается на любой системной локали (наша версия здесь
  лучше оригинала — оригинал мозаичит на не-RU локали). Проверено: весь UI читаем.
- ⚠️ Урок: пересобранный exe надо реально доносить до места запуска в Windows-VM
  (частая ловушка — запуск старой копии). Проверять `certutil -hashfile Options.exe SHA256`.

## Порт до 1:1 (2026-07-21) — заглушки заменены реальной логикой
Сборка теперь **32-битная** (`i686-w64-mingw32`, как оригинал) — даёт DirectDraw7/Direct3D7.
- ✅ **Путь конфига** = `%APPDATA%\KDRemaster\system.cfg` (было cwd; из `sub_406560`+«KDRemaster»).
- ✅ **Видео** — реальное перечисление `video_enum.cpp`: `DirectDrawEnumerateExA` (драйверы) →
  `DirectDrawCreateEx`+`EnumDisplayModes` (режимы: разрешение/палитра/частота) →
  `IDirect3D7::EnumDevices` (устройства: Direct3D HAL / T&L HAL / RGB Emulation). Смена
  драйвера перестраивает зависимые комбо. Фоллбэк `EnumDisplaySettings`, если DDRAW пуст.
- ✅ **Моды** — реальный скан `modscan.cpp`: `<cwd>\Mods\*` → `info.txt` (`key = "value"`, CP1251),
  комбо имён, `game.mod`=папка, автор/описание в статиках, обновление по выбору.
- ✅ **Комбо сложности** (`game.type`) + все чекбоксы/ползунки привязаны из `DefaultConfig`.

## ФИНАЛ — работает на Win11 ✅ (2026-07-21, подтверждено юзером)
Зависание и рендер побеждены после интерактивной отладки прямо в Parallels-госте
(скриншоты `prlctl capture`, запуск в session 1 через scheduled task `/it`).

- ✅ **Зависание при клике в комбо УБРАНО.** Причина оказалась НЕ в DirectDraw, а в том,
  что страницы-диалоги были **детьми таб-контрола**. Вернул их в **дети главного диалога**
  (стандартный property-sheet паттерн) — зависание ушло.
- ✅ **Вкладки читаются** — добавлен **application manifest** (comctl32 v6 + Win10/11).
- ✅ **Видео без DirectDraw** (`video_enum.cpp`): драйверы `EnumDisplayDevices`, режимы
  `EnumDisplaySettings`, устройства = стандартный список (Direct3D HAL / RGB Emulation).
  DirectDraw убран намеренно — он захватывал реальный дисплей и вешал GDI (это и был баг),
  и он всё равно replace-target. Точное D3D7-перечисление устройств вернём при переписи рендера.
- ✅ Реальный скан модов, путь конфига `%APPDATA%\KDRemaster\system.cfg`, все привязки.
- ✅ `SetForegroundWindow` — окно выходит на передний план при запуске.

## Мелочи на потом (не блокируют)
- ⚠️ **Подписи чекбоксов на стр. Видео обрезаны** под comctl32 v6 на Win11 («В О», «Мипм»).
  Под wine — норм; расширить нельзя (справа трекбары). Возможно, специфика Parallels/DPI. TODO.
- 🔲 Точные **диапазоны трекбаров** (сейчас TRK_I 0..10, TRK_F 0..4×) — свериться с `recon/logic/`.
- 🔲 **Иконка приложения** (GROUP_ICON 107) — сейчас дефолтная mingw.
- 🔲 Убрать отладочный каркас (`OPT_SELFTEST`-самотест, трассировку `dbg`) при финализации.

## Как я гонял под Windows (для будущих сессий)
- Скриншот госта: `prlctl capture "Windows 11" -f /tmp/x.png`.
- Клавиши: `prlctl send-key-event "Windows 11" --scancode <ДЕСЯТИЧНЫЙ> --event press|release` (Alt=56, Tab=15).
- Запуск GUI в интерактивной session 1 (без пароля, пока юзер залогинен):
  `schtasks /create /tn X /tr <exe> /sc ONCE /st 00:00 /ru petrpopov /it /f` → `schtasks /run /tn X`.
  (`prlctl exec` сам по себе — session 0, без интерактива.)
- Гость видит Mac: `\\Mac\Home\...` и диск `Z:`.
