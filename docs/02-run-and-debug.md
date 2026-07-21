# 02 — Запуск и отладка Windows-exe с Mac

Два канала: **wine** (быстро, интерактивно, на Mac) и **Parallels + `prlctl`** (реальная
Win11, можно видеть экран и слать ввод). У каждого своя ниша.

---

## A. Wine (Mac) — быстрый интерактивный прогон
Установлен `/Applications/Wine Stable.app`. Бинарь:
`/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine`.
```bash
WINE="/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine"
"$WINE" Options/build/Options.exe
```
- ✅ Интерактивный GUI на Mac, клики работают, кириллица рендерится.
- ⚠️ Установка требует `sudo` (GStreamer) — ставить в **обычном терминале** (`brew install --cask wine-stable`),
  через headless-сессию не пройдёт (нет TTY для пароля).
- ⚠️ Wine **эмулирует** DirectDraw/comctl32 иначе, чем реальная Windows: часть багов под wine
  НЕ воспроизводится (напр., DirectDraw-зависание Options было только под Parallels-Win11).
  Значит: wine — для быстрой проверки логики, Parallels — для верности реальной ОС.

## B. Parallels «Windows 11» через `prlctl` — реальная ОС, я вижу и управляю
VM запущена, интерактивный юзер `petrpopov` в **session 1 (console, Active)**.

### Выполнить команду в госте (⚠️ session 0, БЕЗ интерактива)
```bash
prlctl exec "Windows 11" whoami                 # -> nt authority\system (session 0!)
prlctl exec "Windows 11" cmd /c "dir C:\ & ..."
```
`prlctl exec` — как SYSTEM в session 0: GUI-окна НЕ видны юзеру, интерактивные баги
(клики, отрисовка) не воспроизводятся. Годится для файлов, сборки-логов, headless-прогонов.

### Скриншот экрана госта
```bash
prlctl capture "Windows 11" -f /tmp/guest.png    # затем читаю /tmp/guest.png
```

### Отправить клавиши (scancode — ДЕСЯТИЧНЫЙ!)
```bash
# Alt+Tab (Alt=56, Tab=15)
prlctl send-key-event "Windows 11" --scancode 56 --event press
prlctl send-key-event "Windows 11" --scancode 15 --event press
prlctl send-key-event "Windows 11" --scancode 15 --event release
prlctl send-key-event "Windows 11" --scancode 56 --event release
```
Полезные scancode (set 1, десятичные): Enter=28, Esc=1, Tab=15, Space=57, F4=62, Alt=56,
Ctrl=29, Shift=42, Down=80, Up=72. (`--scancode 0x38` НЕ принимается — только десятичные.)

### Запустить GUI в ИНТЕРАКТИВНОЙ session 1 (чтобы реально увидеть/потрогать)
`prlctl exec` не годится (session 0). Трюк — scheduled task с `/it` (без пароля, пока юзер
залогинен):
```bash
VM="Windows 11"
prlctl exec "$VM" schtasks /create /tn OptRun /tr "C:\opttest\Options.exe" \
  /sc ONCE /st 00:00 /ru petrpopov /it /f
prlctl exec "$VM" schtasks /run /tn OptRun          # запустится в session 1
sleep 3; prlctl capture "$VM" -f /tmp/g.png          # смотрю окно
# убрать: prlctl exec "$VM" schtasks /delete /tn OptRun /f
```
Окно, запущенное задачей, из-за foreground-lock не выходит вперёд само — либо `SetForegroundWindow`
в коде, либо Alt+Tab через `send-key-event`.

### Гость видит файлы Mac
Через общие папки: `\\Mac\Home\...` (мой home) и диск **`Z:`**. Диск `Y:` = внешний T7.
Так гость запускает мой свежий билд без копирования:
`\\Mac\Home\Developer\projects\main\kdr\Options\build\Options.exe`.

---

## Приёмы отладки

### 1. Трассировка в файл
В коде — `dbg(...)` пишет пошаговый лог в `options_debug.log` (в cwd), **только если задан
`OPT_SELFTEST`**. Последняя строка лога = где застряло. Так я локализовал, что зависание —
ПОСЛЕ `WM_INITDIALOG` (в модальном цикле), а не в инициализации.

### 2. Headless-самотест (`OPT_SELFTEST=1`)
Приложение по таймеру само гоняет UI (переключает вкладки, кликает комбо `WM_LBUTTONDOWN`,
делает readback, закрывается), логируя шаги. Гоняется через `prlctl exec` (session 0) —
проверяет ЛОГИКУ обработчиков без интерактива:
```bash
prlctl exec "$VM" cmd /c "cd /d C:\opttest & set OPT_SELFTEST=1 & Options.exe & \
  ping -n 7 127.0.0.1 >nul & type options_debug.log"
```
⚠️ Важно: **дисплейно-зависимые баги в session 0 НЕ ловятся** (нет реального экрана). Такие —
только интерактивно (способ B выше, session 1) или под wine.

### 3. Ловушка старой копии
Симптом «пересобрал, а поведение то же» = запускается СТАРЫЙ бинарь. Всегда сверять:
```bash
# Windows: certutil -hashfile Options.exe SHA256   (сравнить с mac: shasum -a 256)
```

### 4. Зависший процесс / уборка за собой
```bash
prlctl exec "$VM" tasklist | grep -i options.exe
prlctl exec "$VM" cmd /c "taskkill /IM Options.exe /F & \
  schtasks /delete /tn OptRun /f & schtasks /delete /tn OptTest /f & rmdir /s /q C:\opttest"
```
Всегда прибираться: мои прогоны оставляли мигающие консоли/процессы, что пугало юзера.

---

## Что чем ловить (шпаргалка)
| Тип бага | Где ловить |
|---|---|
| Логика/поток, краш при старте | headless самотест + трассировка (`prlctl exec`, session 0) |
| Рендер, клики, модальные циклы, DirectDraw/дисплей | интерактивно (Parallels session 1 через schtasks, или wine) |
| Быстрая проверка «вообще работает» | wine на Mac |
| Верность реальной Win11 | Parallels |
