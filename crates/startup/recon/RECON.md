# StartUp.exe — recon-доводка (Task 0.1 / Phase 0)

> Спека модуля: `docs/superpowers/specs/2026-07-24-startup-launcher-rust-port-design.md`.
> Карта целевых функций (RVA): `crates/startup/oracle/map/StartUp.json`.
> Канонический флоу модуля: `docs/00-canonical-module-flow.md`.

Это финальная recon-заметка первого исполняемого файла порта. Всё ниже снято прямым
декомпилом `StartUp.exe` через idalib (image base `0x400000`, работа по копии `/tmp/StartUp.exe`).

---

## 1. Идентичность бинаря — «Universal Launcher» проекта LauncherA

- `StartUp.exe` — x86-32, 468 КБ, image base `0x400000`.
- Проект **`LauncherA`**, тулчейн **VS2003** (MSPDB71). PDB-путь в бинаре:
  `D:\Sources\Projects\LauncherA\Executable\Bin\Release\StartUp.pdb`.
- Это переиспользуемый MiST Land «универсальный лаунчер», сконфигурированный под КДР
  через данные (`Launcher/profile.lsf` + ассеты), а не хардкодом.
- RTTI-классы: `xregistry_failure`, `xregistry_not_exist_failure`, `xregistry_var_cast_failure`,
  `xregistry_enroll_failure`, `launcher_failure`, `launcher_broken_installation`.
- Строка single-instance мьютекса: `CheckRecurrentStartForUniversalLauncher_0276772387008634`
  (создаётся в `sub_41DA60`).
- Строки-баннеры ошибок: `XRegistry: `, `Specified registry key [`, `General Launcher Error`.

## 2. Шесть импортируемых подсистем (и только они)

Таблица импортов подтверждает: **лаунчер линкует ноль движковых DLL, ни DDRAW, ни D3D**.
Весь рендер — чистый Win32/GDI.

| DLL | Роль | Ключевые импорты (снято из IAT) |
|---|---|---|
| **WINMM** | звук | `PlaySoundA` (fire-and-forget WAV) |
| **KERNEL32** | процесс/файлы | `CreateFileA`/`ReadFile`, `GetModuleHandleA`, `CreateMutexA`, тайминг |
| **USER32** | окно/сообщения/ввод | `CreateWindowExA`, `RegisterClassExA`, `DefWindowProcA`, `BeginPaint`/`EndPaint`, `MoveWindow`, `SetWindowRgn`/`GetWindowRgn`, `SetCapture`/`ReleaseCapture`, `SetTimer`, `MessageBoxA`, `EnumWindows`, `GetWindowTextA` |
| **GDI32** | 2D-растр/блит | `CreatePolygonRgn`, `CreateRectRgn`, `BitBlt`, `StretchDIBits`, `CreateCompatibleDC`, `CreateCompatibleBitmap`, `CreateFontIndirectA` |
| **ADVAPI32** | реестр | `RegOpenKeyA`, `RegQueryValueExA`, `RegSetValueExA`, `RegQueryInfoKeyA`, `RegCloseKey` |
| **SHELL32** | запуск | `ShellExecuteA` (exe/URL) |

## 3. Нет общего кода с внутриигровым журналом (доказано импортами и тулчейном)

| | `StartUp.exe` | внутриигровой журнал (внутри `kdgame.exe`) |
|---|---|---|
| Тулчейн / эпоха | VS2003, проект `LauncherA` | VS2012 |
| Механизм окна | Win32/GDI: `CreatePolygonRgn` + `SetWindowRgn` + `BitBlt`/`StretchDIBits` | движок поверх **DirectDraw** + UI-скрипты |
| Линкует движок | **нет (ноль)** | да (`vis`/`vis_mesh`/`mll_core`/`ddraw`/…) |
| Механизм запуска | `ShellExecuteA` | внутриигровой |

Разный тулчейн, эпоха и механизм рендера ⇒ переиспользовать код журнала для StartUp
нельзя и незачем; строим отдельный toolkit `skin_ui` (решение пользователя §1.3 спеки).

## 4. Модель данных `Launcher/profile.lsf` (12 КБ, собственный brace-DSL, НЕ ANTLR)

Грамматика (токены: идентификатор, `{ } = , |`, строка `"..."`, число, `//`-комментарий):

```
options {
  registry { install = "SOFTWARE\MiST land\PowerOfLawMissions"
             error_message = strres {locale/strres.txt, broken_installation} }
  no_run_if_present { strres {…, application}, strres {…, installator} }
}
background {
  image  = images/main.tga        // 556×487, 24bpp, БЕЗ альфы
  sound  = sounds/autorun.wav
  title  = strres {locale/strres.txt, caption}
  region = { 263,0, 263,1, 260,1, … }   // ~1000 пар (x,y) → полигон = форма окна
}
hotspot × 6 {
  rectangle = {x1,y1,x2,y2}
  action    = execute | close | close|execute            // битфлаги
  action=execute { path=…, workdir=…, arguments=… }
  images  { normal=…, selected=…, pressed=…, disabled=… } // подмножество
  sounds  { mouse_click=sounds/pressed.wav, mouse_over=sounds/selected.wav }
}
animation { delay=60, origin={253,52}, images={ picture_01.tga … picture_07.tga } }
tips_of_the_day { rectangle={287,263,477,434}, source=locale/tips.txt, font="Arial",90,0x0c9e4 }
```

- `strres {file,key}` — поиск значения в tab-separated `locale/strres.txt`
  (колонки `sysname` / `value` / `comment`).
- TGA — uncompressed (тип 0x02): часть 24bpp opaque, часть 32bpp с альфой.

### Шесть хотспотов (точные rect + действия)

| # | Назначение | rectangle {x1,y1,x2,y2} | action |
|---|---|---|---|
| 1 | `options.exe` | `{44,334,188,363}` | `execute` |
| 2 | `http://www.reality413.ru` | `{44,266,188,308}` | `execute` |
| 3 | `http://www.catswhoplay.com` | `{522,74,547,102}` | `execute` |
| 4 | `http://paradisecracked.ru` | `{44,365,188,395}` | `execute` |
| 5 | `kdgame.exe` (запуск игры) | `{76,119,204,176}` | **`close\|execute`** |
| 6 | выход | `{311,441,459,487}` | **`close`** |

### Анимация и подсказки

- `animation` — слайдшоу `picture_01.tga … picture_07.tga`, `delay=60`, `origin={253,52}`.
- `tips_of_the_day` — панель `{287,263,477,434}`, источник `locale/tips.txt`,
  шрифт `"Arial", 90, 0x0c9e4`.

## 5. Реестр — куст, значения и фактическое поведение (снято recon'ом, Phase 0)

**Куст: `HKEY_LOCAL_MACHINE` (`0x80000002`) — ВОССТАНОВЛЕНО, не по умолчанию.**

- Обёртка `RegOpenKeyA` — `sub_4146B0` (`__thiscall(this, HKEY hKey, a3)`): куст приходит
  **параметром** от вызывающего. Единственный вызывающий — `sub_41D230`, и там куст
  задан именованной константой, которую Hex-Rays распечатал напрямую:
  `sub_4146B0(HKEY_LOCAL_MACHINE, a2 + 96)`. `a2 + 96` — строка ключа из профиля
  (`SOFTWARE\MiST land\PowerOfLawMissions`). ⇒ открывается
  `HKLM\SOFTWARE\MiST land\PowerOfLawMissions`.

- **Лаунчер в этом билде НЕ пишет в реестр.** Обёртка `RegSetValueExA` — `sub_41AA70`
  (`REG_SZ`, имя значения `*a3`, данные `this+8`) присутствует в generic-классе `xregistry`,
  но у неё **ноль вызывающих** (xref пуст). То есть enroll/write-путь скомпилирован в бинарь,
  но StartUp его не дёргает. Реестр используется **только на чтение**.

- Чтение: `RegQueryValueExA`-ридер — `sub_41B310` (размер значения через `RegQueryInfoKeyA`
  max-value-len), тонкая thiscall-обёртка `sub_41B2F0` подставляет имя значения. Имена
  значений — динамические (из `strres`-записей `no_run_if_present`: `application`/`installator`),
  а не литералы в коде. Сам install-check — это факт открытия ключа (существование ⇒
  «установлено»; иначе — `launcher_broken_installation`).

- Закрытие: `sub_414240` — dtor класса `xregistry`, зовёт `RegCloseKey`.

**Вывод для порта (спека §5.4):** записи в реестр отсутствуют изначально ⇒ генерировать
нечего кроме опционального `install.reg` с одним ключом-путём. Заголовок `.reg` — под
`[HKEY_LOCAL_MACHINE\SOFTWARE\MiST land\PowerOfLawMissions]`. Реестр остаётся чистым по
умолчанию (пользователь импортирует `.reg` вручную). Куст восстановлен однозначно — HKCU
исключён (в коде именно HKLM).

## 6. Целевые функции (роли; RVA — в `oracle/map/StartUp.json`)

Все адреса при image base `0x400000`; в скобках — RVA.

- **`sub_41DA60`** (`0x1DA60`) — WinMain-инициализация: создаёт single-instance мьютекс
  `CheckRecurrent…`, затем строит окно+реестр через `sub_41D230`.
- **`sub_41D4A0`** (`0x1D4A0`) — цикл сообщений: `GetMessageA`/`TranslateMessage`/`DispatchMessageA`.
- **`sub_41D550`** (`0x1D550`) — завершение/cleanup (закрытие хендла мьютекса).
- **`sub_41D230`** (`0x1D230`) — конструктор приложения-окна: открывает
  `HKLM\SOFTWARE\MiST land\PowerOfLawMissions` (`sub_4146B0`), регистрирует класс окна
  (`RegisterClassExA`, wndproc `sub_41AD60`), строит скин-окно (`sub_41CEF0`), ставит таймер
  слайдшоу (`SetTimer 1000мс`), играет `autorun.wav` (`PlaySoundA`). **Здесь пинится куст HKLM.**
- **`sub_41CEF0`** (`0x1CEF0`) — построение скинованного окна: читает POINT-массив региона →
  `CreatePolygonRgn` → `CreateWindowExA` (style `0x80080000`) → `SetWindowRgn`; грузит фон
  и дочерние контролы/хотспоты.
- **`sub_41A670`** (`0x1A670`) — действие хотспота: `ShellExecuteA(NULL,"open", file@this+28,
  params@this+4, dir@this+16, SW_SHOWNORMAL)`; при провале (≤32) — `MessageBoxA(…, "Error", MB_ICONERROR)`;
  затем при флаге `this+56` — `SendMessageA(WM_CLOSE)` (это и есть `close|execute`).
- **`sub_4146B0`** (`0x146B0`) — `xregistry::open`: обёртка `RegOpenKeyA(hKey, key, &hkResult)`;
  куст — параметр (см. §5).
- **`sub_41AA70`** (`0x1AA70`) — `xregistry::enroll`: обёртка `RegSetValueExA` (`REG_SZ`).
  **Не используется** (ноль вызывающих) — reference только для полноты.
- **`sub_41B310`** (`0x1B310`) — `xregistry::query`: ридер `RegQueryValueExA` с преднастройкой
  размера через `RegQueryInfoKeyA`.
- **`sub_41B2F0`** (`0x1B2F0`) — тонкая thiscall-обёртка над `sub_41B310` (чтение значения по имени).
- **`sub_414240`** (`0x14240`) — dtor `xregistry`: `RegCloseKey`.
- **`sub_43BB70`** (`0x3BB70`) — открытие текстового файла: `CreateFileA` (switch по режиму доступа) —
  буферизованный ридер для `profile.lsf`/`locale/*.txt`.
- **`sub_43BDB0`** (`0x3BDB0`) — чтение текста: `ReadFile` + трансляция CRLF→LF (если не бинарный флаг `&4`).

## 7. Как воспроизвести recon

```bash
cp "/Volumes/T7/Games/ParadiseCrackedRemaster/StartUp.exe" /tmp/StartUp.exe
# 1) callers импортов реестра
TARGET=/tmp/StartUp.exe OUTDIR=/tmp/su_reg \
  DUMP_IMPORTS=RegOpenKeyA,RegSetValueExA,RegQueryValueExA .venv-ida/bin/python tools/ida_dump.py
# 2) декомпил конкретных обёрток
TARGET=/tmp/StartUp.exe OUTDIR=/tmp/su_reg2 \
  DUMP_EAS=0x4146b0,0x41aa70,0x41b310 .venv-ida/bin/python tools/ida_dump.py
# 3) пин куста: единственный caller RegOpenKeyA-обёртки — sub_41D230, куст = HKLM
```
`sub_41AA70` (RegSetValueExA) — без вызывающих; `sub_4146B0` вызывается только из `sub_41D230`,
где куст задан как `HKEY_LOCAL_MACHINE`.

## 8. disable / error / центрирование / заголовок (доводка 28.09, idalib по копии /tmp)

 DSL-словарь интернируется в ctor сканера `sub_407C20` → таблица `sub_406E50`
 (строка RVA → токен-id): `disable`=28, `always`=29, `if_installed`=30,
 `if_not_installed`=31, `error`=25, `path`=24, `workdir`=26, `arguments`=27.

- **`disable`** [ДИЗ]: hotspot-парсер `sub_411170` принимает `disable` рядом с `action`
  (первый цикл блока; затем `images`/`sounds`). Значения — `sub_40B950`: РОВНО
  `always`→режим 3 (`sub_407F00`), `if_installed`→1 (`sub_407F80`),
  `if_not_installed`→2 (`sub_408000`); любой иной токен — ANTLR NoViableAlt =
  профиль не открывается. Режим тождественно проносится в запись хотспота
  (`sub_4188A0`, dword 0). Применение — `sub_41C8A0`, хвост создания каждого
  контрола: режим 1 гасит при `!broken && regkey_open`, режим 2 — при
  `broken || !regkey_open`, режим 3 — всегда; `sub_415F30` ставит контролу
  disabled ( ctl+0x2C=1, ввод игнорируется). Здесь `broken` = байт app+0x18
  (ставится ТОЛЬКО в catch(launcher_broken_installation) внутри `sub_41CEF0`
  @0x41D128, после чего хотспоты ПЕРЕСТРАИВАЮТСЯ и выскакивает MessageBox
  «Error»/«Error content: […]»), а `regkey_open` = dword registry+0x18 (HKEY от
  `RegOpenKeyA`). Итого «установлено» := !broken_install && ключ HKLM открылся.
- **`error`** [ДИЗ]: НЕ значение disable. Токен 25 — КЛЮЧ exec-блока
  (`sub_40DC90` case 25 → `sub_40D410`: `error = strres{file,key}` в exec+128) —
  ресурс сообщения при провале запуска. Флаги `action` — только
  close(22)/execute(23) (`sub_40BA70`).
- **Центрирование окна** [ДИЗ `sub_41CEF0`]:
  `x=(GetSystemMetrics(16: SM_CXFULLSCREEN)−w)>>1`,
  `y=(GetSystemMetrics(17: SM_CYFULLSCREEN)−h)>>1` → CreateWindowExA.
- **Заголовок** [ДИЗ]: strres-резолвер `sub_41E8E0` при промахе возвращает
  синглтон `dword_46EB50`, инициализируемый литералом `"<str_res_not_found>"`
  @0x5C365 (инициализация 0x459F23..0x459F32); заголовок → `SetWindowTextA`
  (`sub_41CEF0`).
