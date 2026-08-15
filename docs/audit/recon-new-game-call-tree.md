# Дерево вызовов «НОВАЯ ИГРА» → играбельный уровень

Раунд «загрузочный экран», 2026-08-15. Бриф: `docs/audit/_brief-loading-2026-08-15.md`.
Соседние отчёты того же раунда: `recon-loading-screen.md`, `recon-level-load-phases.md`.

Разметка: `[ДИЗ]` — дизассемблер/чтение образа, `[ДАН]` — данные игры, `[ВЫВ]` — вывод
(в т.ч. всё, что стоит только на псевдокоде Hex-Rays).

---

## TL;DR

* Наблюдённый владельцем порядок «ролик → песочные часы → экран загрузки» **воспроизводится
  кодом дословно** и весь целиком лежит в ОДНОЙ функции — конструкторе `Internal`
  **`sub_477A90`** @ `0x477A90`: сперва `sub_46AF10("episode1.bik")`, потом `sub_4797D0(1)`
  (смена видеорежима → пересоздание устройства → заглушка `sub_492DF0`), потом создание
  `GameScreen` и `LoadingScreen`.
* ⭐ **UNRESOLVED-1 прошлого агента закрыт.** `CutInRelay` переключает `External`↔`Internal`
  свой же **слот 2 = `sub_47A690`** @ `0x47A690`, который зовётся **каждый кадр** из
  `sub_47B3C0` @ `0x47B3C0` (тик `MenuMgr`). Переключение срабатывает, когда у текущего
  делегата взведён байт `+8`; кнопка «новая игра» его и взводит (`sub_47A1F0`, `*(this+8)=1`).
  ⇒ загрузочный экран при входе из главного меню **виден**, полоса не уходит в `nullsub_2`.
* ⭐ **UNRESOLVED-5/«стык половин» закрыт, лид прошлого агента оказался ЛОЖНЫМ.**
  `sub_4037F0`/`sub_403800` — не прогресс, а два тривиальных сеттера глобальных байт
  (`byte_70BC94`, `byte_70BC95`), по 13 байт каждый [ДИЗ]. Вторая половина `0.5 → 1.0`
  стартует в `sub_402990` шагом 2: `sub_50D8E0()` → `sub_50C4C0(obj, 0)`, где стоит
  `sub_54F320(0x3F000000, 0x3F800000)` = `ProgressBarImp(0.5f, 1.0f)`.
* Ролик — **`episode1.bik`**, имя **зашито в код** (`0x682B30`, единственный xref `sub_477A90`),
  играется **ДО** смены режима и только если запрашиваемый уровень совпадает со стартовым из
  `Scripts/startlevel.txt`.
* Режим действительно меняется: меню живёт в `sub_4797D0(0)` = **800×600**, игра —
  в `sub_4797D0(1)` = `system.video.width/height`. Это и есть источник заглушки.

---

## 1. ЛИНЕЙНОЕ ДЕРЕВО

Ниже — полный порядок. Отступ = вложенность вызова, `---кадр---` = возврат в главный цикл.

```
[кадр N]  пользователь жмёт «новая игра» в диалоге GameMenu
          диалог закрывается с кодом 1 в своём поле +84

MenuMgr::sub_47A080(screen)                       @0x47A080  (слот 12 vtable MenuMgr)
 └─ (*(MenuMgr+0x50)->vtable[1])(screen)          ; CutInRelay слот 1
     └─ CutInRelay::sub_479E00                    @0x479E00  ; форвард на делегата
         └─ External::sub_479E10(screen)          @0x479E10  ; диспетчер ПО ИМЕНИ экрана
             ; имена: MainMenu / GameMenu / OptionsMenu / VideoMenu / CreditsMenu / LoadingMenu
             └─ sub_47A1F0(External, screen)      @0x47A1F0
                 code==1 («новая игра»):
                   sub_5C28F0()                              ; сброс состояния
                   sub_48FC80("game.helper", 1)              ; конфиг
                   лениво: unk_70D3F8 = sub_478300()         ; @0x478300, scripts/startlevel.txt
                   MenuMgr.ic_LoadLevelModifier(+84).name(+4) = unk_70D3F8
                   MenuMgr.ic_LoadLevelModifier(+84).flag(+16) = 1
                   External.pending(+8) = 1                  ; <<< ВЗВОД ПЕРЕКЛЮЧАТЕЛЯ
                 code==2:  sub_47B240("LoadingMenu"); screen->vtable[17](1)
                 code==5:  sub_47B240("MainMenu")

---кадр N+1---
MenuMgr::sub_47B3C0()                             @0x47B3C0  (тик меню, каждый кадр)
 └─ (*(MenuMgr+0x50)->vtable[2])()                ; CutInRelay слот 2
     └─ CutInRelay::sub_47A690                    @0x47A690
         delegate->byte(+8) == 0 → просто форвард delegate->vtable[2]  (обычный кадр)
         delegate->byte(+8) != 0 → delete delegate;
             CutInRelay+16 == 0 → new(0x14) Internal = sub_477A90(MenuMgr); CutInRelay+16 = 1
             CutInRelay+16 != 0 → new(0x44) External = sub_477860(MenuMgr); CutInRelay+16 = 0

             └─ Internal::ctor sub_477A90         @0x477A90   ← ВСЯ ВИДИМАЯ ПОСЛЕДОВАТЕЛЬНОСТЬ
                 1. this+4 = MenuMgr; this+8 = 0; vptr = Internal; this+12 = 1; this+16 = 0
                 2. sub_50E4C0()
                 3. Muffle::ISound::instance()->vtable[13](2, 0)   ; переключение звук. режима
                 4. delete MenuMgr+96; MenuMgr+96 = 0
                 5. лениво dword_70D8D8 = sub_48C830(new 0x14);
                    (*(dword_70D8D8+4))->vtable[2]( MenuMgr+92 )
                 6. если ic_LoadLevelModifier.flag:
                       лениво unk_70D3F8 = sub_478300()
                       if (stricmp(unk_70D3F8, ic_LoadLevelModifier.name) == 0)
                          sub_4028F0();  sub_46AF10("episode1.bik")     ← ⓵ РОЛИК
                             └─ sub_46BCE0(vector<string>{"episode1.bik"})   @0x46BCE0
                                  sub_48E250(...)  ← смена режима на «видео» + ЗАГЛУШКА
                                  … проигрывание …
                                  sub_48E250(...)  ← возврат режима + ЗАГЛУШКА
                 7. sub_4797D0(1)                  @0x4797D0             ← ⓶ РЕЖИМ ИГРЫ
                       width  = system.video.width
                       height = system.video.height
                       → sub_48E250 → sub_492DF0   ← ЗАГЛУШКА hourglass «[PLEASE STAND BY]»
                 8. если прямоугольник MenuMgr ≠ (sub_493130(), sub_493140()):
                       sub_4BA8C0(0, 0, w, h);  sub_4BB260(MenuMgr)      ; перекладка UI под режим
                 9. new(0x12C) → sub_461C70  = экран **"GameScreen"**;  MenuMgr->vtable[1](add)
                10. если ic_LoadLevelModifier.flag  ИЛИ  ic_LoadSaveGameModifier(+88)+28 == 1:
                       если "LoadingScreen" уже есть — снять (MenuMgr->vtable[2])
                       new(0x64) → sub_474350 = **LoadingScreen**;  MenuMgr->vtable[1](add)
                       sub_47B240("LoadingScreen")   ← ⓷ ЭКРАН ЗАГРУЗКИ становится активным
                    иначе:
                       sub_47B240("GameScreen")
                11. (*(MenuMgr+100))->vtable[17](0)

---кадры N+2, N+3, N+4: машина состояний LoadingScreen+96, слот 37 = sub_474DD0 @0x474DD0---
 state 0 : this->vtable[40]() ; sub_475090(this, 0.0f)   ; экран нарисован, полоса на нуле
           +96 = 1
 state 1 : parent = this->vtable[7]() = MenuMgr
           parent->vtable[12] = MenuMgr::sub_47A080(this)
            └─ CutInRelay слот1 → Internal::sub_479FD0(screen)      @0x479FD0
                 имя == "LoadingScreen" → sub_47A520(Internal, screen)   @0x47A520
                 имя == "GameScreen"    → sub_47A300(Internal, screen)   (сейв/лоад)
                 └─ sub_47A520: screen+96 == 1 и ic_LoadLevelModifier.flag:
                      sub_402990( ic_LoadLevelModifier.name )     @0x402990   ←←← СТАРТ УРОВНЯ
                        1) ParadiseWorld::vtable[13] = sub_408A40
                             new(0x934) PoLGameLevel → sub_41C090 → **sub_41EF70**   [полоса 0.0 → 0.5]
                        2) sub_50D8E0()                          @0x50D8E0
                             delete dword_70F5B0; new(0x3C) → sub_50C4C0(obj, 0)     [полоса 0.5 → 1.0]
                               = GameLogicDetail::UsualLogicFrame
                        3) sub_5230E0("ld_levelstart"); sub_4028F0(); sub_46B880("Старт уровня")
                        4) ParadiseWorld::vtable[8] → PoLGameLevel::vtable[4] = sub_420A50
                      sub_4037F0(1)  → byte_70BC94 = 1
                      sub_403800(1)  → byte_70BC95 = 1
                      если Internal+12 != 0: --MenuMgr[+68];  Internal+12 = 0
           +96 = 2
 state 2 : sub_47B860(1);  parent->vtable[12](this) ещё раз
            └─ … → sub_47A520: screen+96 == 2 →
                 Internal+16 = 1
                 ic_LoadLevelModifier(+84)+16   = 0     ; снять «надо грузить уровень»
                 ic_LoadSaveGameModifier(+88)+28 = 0
           +96 = 3
 state 3 : return 1   ; экран снят, активной остаётся GameScreen → ИГРА
```

Доказательства к дереву:

* `sub_47A1F0` тело — [ВЫВ по псевдокоду], но каркас подтверждён: единственный вызывающий —
  `sub_479E10` [ДАН, `recon_query callers`], а `sub_479E10` = слот 1 vtable `External` `0x687F78`
  [ДАН, `vtables.tsv:2282`].
* Имена экранов прочитаны из образа по указателям [ДИЗ]:
  `off_6F20F4 → 0x685774 = "GameScreen"`, `off_6F27E0 → 0x687384 = "LoadingScreen"`,
  `off_6F28A0 → "MainMenu"`, `off_6F28A4 → "GameMenu"`, `off_6F28A8 → "VideoMenu"`,
  `off_6F28AC → "CreditsMenu"`, `off_6F28B8 → "OptionsMenu"`, `off_6F28BC → "LoadingMenu"`,
  `off_6F1EFC → "Console"`.
* `sub_479FD0` объявлен Hex-Rays как `__stdcall(void* a1)` — это потерянный `this` (ловушка №8
  наоборот): реально `__thiscall(Internal* this, Screen* screen)`, что видно по
  `sub_47A520(this, a2)` с двумя параметрами [ВЫВ].
* Слоты `CutInRelay` `0x688010` [ДАН, `vtables.tsv:2295-2301`]:
  `0 sub_479440 | 1 sub_479E00 | 2 sub_47A690 | 3 sub_47B660 | 4 sub_47B180 | 5 sub_479D80 | 6 sub_479B50`.

---

## 2. Ролик

**Какой:** `"episode1.bik"`, строка `0x682B30`, **единственный** xref — `sub_477A90` [ДАН,
`strings.tsv`]. Файл существует: `/Volumes/T7/Games/ParadiseCrackedRemaster/Video/episode1.bik` [ДАН].

**Откуда имя:** из **кода**, литералом. Ни в одном скрипте оно не встречается. Полный набор
литералов-роликов в образе и их xref'ы [ДАН, `strings.tsv`]:

| строка | xref |
|---|---|
| `pub_logo.bik`, `mist_logo.bik`, `intro.bik` | `sub_46B020` (стартовые логотипы) |
| `episode1.bik` | `sub_477A90` (вход в кампанию) |
| `episode2.bik`, `episode3.bik`, `final3.bik`, `final_best.bik` | только `sub_678F90` (таблица инициализаторов CRT) |

⇒ ролики 2/3/финалы литералами в коде есть, но проигрывающего кода на них нет — их зовут
по данным/скриптам либо это остатки [ВЫВ].

**Условие проигрывания** [ВЫВ по псевдокоду `sub_477A90`]:

```c
v8 = MenuMgr->ic_LoadLevelModifier;            // MenuMgr+84
if (v8->flag /*+16*/ != 0) {
    лениво unk_70D3F8 = sub_478300();          // scripts/startlevel.txt
    if (stricmp(unk_70D3F8.c_str(), v8->name.c_str()) == 0)
        sub_4028F0(), sub_46AF10("episode1.bik");
}
```

То есть ролик играет **только если загружаемый уровень — стартовый уровень кампании**.
Для новой игры `sub_47A1F0` кладёт в `ic_LoadLevelModifier.name` ровно `unk_70D3F8`, поэтому
сравнение всегда истинно ⇒ **на «новой игре» ролик играет всегда**. При загрузке сейва
`ic_LoadLevelModifier.flag == 0` ⇒ ролика нет. При переходе на `h_house` посреди кампании ролик
проиграется снова — родная особенность [ВЫВ].

**ДО или ПОСЛЕ смены режима:** **ДО**. `sub_46AF10(...)` стоит в теле `sub_477A90` строго перед
`sub_4797D0(1)` [ВЫВ по псевдокоду, порядок операторов]. Сам `sub_46BCE0` при этом ещё дважды
дёргает `sub_48E250` (@ строк «до плеера» и «после плеера»), то есть **заглушка мигает и вокруг
ролика тоже** — наблюдаемая владельцем заглушка между роликом и экраном загрузки может быть как
возвратной из `sub_46BCE0`, так и от `sub_4797D0(1)`; обе идут подряд [ВЫВ].

**`sub_46AF10` @ `0x46AF10`** — тонкая обёртка: строит `std::vector<std::string>` из одного
элемента и зовёт `sub_46BCE0(&vec)` [ВЫВ]. `sub_46BCE0` — плеер списка роликов, он же
владеет сменой видеорежима под видео (`DDFrame::VideoMode`, два вызова `sub_48E250`).

**Ключи командной строки** [ДАН, `strings.tsv` + xref]:

* `"-nointro"` @ `0x686310`… нет — `"-nointro"` @ **`0x686458`**, единственный xref **`sub_46B020`**
  (стартовые логотипы `pub_logo`/`mist_logo`/`intro`).
* `"-nofilms"` @ **`0x686310`**, единственный xref **`sub_46BCE0`** (сам плеер).
* `"-load"` @ упомянут в `sub_477610` (ctor `CutInRelay`) — ветка под `sub_43D2D0()`,
  собирающая `saves\<имя>.sav`; поскольку `sub_43D2D0` — константный `xor al,al; ret` [ДИЗ,
  прошлый отчёт], **эта ветка в шипнутой сборке мертва**.

⇒ **Оба ключа у оригинала ЕСТЬ.** `-nointro` гасит стартовые логотипы, `-nofilms` — сам плеер,
то есть он должен глушить и `episode1.bik` тоже. Точка проверки в `sub_46BCE0` —
`if (sub_4BD190(v18) == 0)` рядом со строкой `"mainmenu_no_film"`; `sub_4BD190` — предикат
«флаг есть в командной строке» [ВЫВ, дизассемблером не снят].
Дополнительно есть конфиг-ключ **`game.movies`** (`0x682BB8`, xref `sub_40C790`, `sub_40C880`,
`sub_4908A0`); `sub_40C880` вызывается `sub_46BCE0` в цикле по каждому имени ролика —
похоже на «отметить ролик просмотренным / проверить, показывать ли» [ВЫВ].

---

## 3. Почему меняется видеорежим

**Меняется, и это ключ к заглушке.** Виновник — **`sub_4797D0`** @ `0x4797D0`, у него три
вызывающих [ДАН, `recon_query callers`]:

| вызывающий | аргумент | смысл |
|---|---|---|
| `sub_477860` — ctor **`External`** | `sub_4797D0(0)` | **800×600**, режим главного меню |
| `sub_477A90` — ctor **`Internal`** | `sub_4797D0(1)` | `system.video.width/height`, режим игры |
| `sub_46B020` — стартовая последовательность | `(0)` или `(1)` в зависимости от `sub_43D2D0()` | загрузка |

Тело `sub_4797D0(a1)` [ВЫВ по псевдокоду, ключи-строки — ДАН]:

```
режим = DDFrame::VideoMode из sub_4AED20(dword_70E708)
если режим[10] == 0:
    driver = system.video.driver ; device = system.video.device ; bpp = system.video.bpp
    если system.video.windowed == 0  → freq = system.video.freq, type = 2 (fullscreen)
    иначе                            → freq = 0,                 type = 1 (windowed)
    a1 == 0 → w=800,  h=600
    a1 == 1 → w=system.video.width, h=system.video.height
```

⇒ На пути «новая игра» режим меняется **дважды** (или трижды): вход/выход плеера роликов
(`sub_46BCE0` → `sub_48E250` ×2) и `sub_4797D0(1)` в ctor `Internal`. Каждый `sub_48E250`
пересоздаёт устройство и сразу за этим `sub_492DF0` блитит `hourglass.tga` с надписью
`[PLEASE STAND BY]` [доказано координатором]. Заглушка на скриншоте владельца объяснена
полностью, никакого «отдельного экрана ожидания» в движке нет.

⚠️ Побочная находка, важная для порта: сразу после `sub_4797D0(1)` в `sub_477A90` идёт

```c
if (MenuMgr.rect.width != sub_493130() || MenuMgr.rect.height != sub_493140()) {
    sub_4BA8C0(0, 0, sub_493130(), sub_493140());   // корень UI = реальное разрешение
    sub_4BB260(MenuMgr);
}
```

то есть **после входа в игру система координат интерфейса перестаёт быть 800×600** и становится
реальным разрешением устройства [ВЫВ по псевдокоду]. При этом `LoadingScreen` и его полоса
жёстко берут 800×600-числа из `Scripts/progress.txt` (`114 391 714 408`) — значит на
разрешении выше 800×600 полоса оригинала висит в левом верхнем углу в абсолютных пикселях,
а не по центру. Это надо проверить глазами на оригинале, но код говорит именно так.

---

## 4. ⭐ Кто переключает `CutInRelay` с `External` на `Internal` (закрытие UNRESOLVED-1)

**Переключает слот 2 самого `CutInRelay` — `sub_47A690` @ `0x47A690`** [ВЫВ по псевдокоду,
принадлежность слоту — ДАН `vtables.tsv:2297`]:

```c
_DWORD *__thiscall sub_47A690(int this)          // this = CutInRelay
{
  v2 = *(BYTE**)(this + 12);                     // текущий делегат
  if ( v2[8] == 0 )                              // флаг «пора переключаться» НЕ взведён
      return (*(v2->vtable[2]))(v2);              //   → обычный форвард, состояние прежнее
  (*v2->vtable[0])(v2, 1);                       // scalar deleting dtor — снести делегата
  if ( *(DWORD*)(this + 16) != 0 ) {             // 1 → следующий External
      *(DWORD*)(this+12) = sub_477860(new(0x44), *(void**)(this+4));
      *(DWORD*)(this + 16) = 0;
  } else {                                       // 0 → следующий Internal
      *(DWORD*)(this+12) = sub_477A90(new(0x14), *(void**)(this+4));
      *(DWORD*)(this + 16) = 1;
  }
}
```

Раскладка `CutInRelay` [ВЫВ, из ctor `sub_477610` @ `0x477610`]:
`+0` vptr, `+4` `MenuMgr*`, `+8` байт (=0), `+12` делегат, `+16` «что создавать в следующий раз».
Ctor в ветке `else` (`sub_43D2D0()==0`, то есть всегда) ставит `+16 = 0` и создаёт
`External` (`new(0x44)`, `sub_477860`) ⇒ **первое же переключение даёт `Internal`**.

**Кто зовёт слот 2:** `sub_47B3C0` @ `0x47B3C0` — метод `MenuMgr`, который делает
`(*(*(this+20))->vtable[2])(*(this+20))` (форма `+ 20)` = dword-индекс, ловушка №5) и тут же
работает с курсором `qword_70DA40` и хит-тестом экранов ⇒ это **покадровый тик меню** [ВЫВ].
`callers: NONE` — зовётся через vtable `MenuMgr` (ловушка №3).

**Кто взводит флаг `+8`:** `sub_47A1F0` в ветке кода 1 (`*(BYTE*)(this + 8) = 1`) — то есть
именно кнопка «новая игра». Ctor'ы обоих делегатов обнуляют свой `+8` (`sub_477860`,
`sub_477A90` — `*((_BYTE*)this + 8) = 0`) [ВЫВ].

⇒ **Ответ на подвешенный вопрос: экран загрузки при входе из главного меню ВИДЕН.** Полоса
уходит в `nullsub_2` только пока активен `External`, а к моменту существования `LoadingScreen`
делегат уже `Internal` (он же этот экран и создал). Ситуация «`External` + `LoadingScreen`»
невозможна по построению.

Дополнительно:
* `CutInRelay` слот 1 = `sub_479E00` @ `0x479E00` — форвард `delegate->vtable[1]`; зовётся из
  `MenuMgr::sub_47A080` @ `0x47A080`, то есть **«экран закрылся»**. Это и есть шина, по которой
  и коды кнопок меню, и состояние `LoadingScreen` попадают в логику.
* `External` слот 1 = `sub_479E10` — диспетчер по имени закрывшегося экрана (6 имён меню).
* `Internal` слот 1 = `sub_479FD0` — диспетчер на два имени: `LoadingScreen` → `sub_47A520`,
  `GameScreen` → `sub_47A300`.

---

## 5. Стык половин полосы (закрытие UNRESOLVED-3/«где стартует 0.5 → 1.0»)

**Лид прошлого агента опровергнут** [ДИЗ]:

```
sub_4037F0 @0x4037F0  size=13   →  byte_70BC94 = a1; return a1;
sub_403800 @0x403800  size=13   →  byte_70BC95 = a1; return a1;
```

Это просто два глобальных байт-флага (по 13 байт тела). К прогресс-бару отношения не имеют.
**Не ищите их снова.**

**Настоящий стык — внутри `sub_402990`, шаг 2:**

```
sub_402990 (§7 отчёта recon-level-load-phases)
  шаг 1: ParadiseWorld::vt[13] → sub_408A40 → sub_41C090 → sub_41EF70    полоса 0.0 → 0.5
  шаг 2: sub_50D8E0()  @0x50D8E0
           delete dword_70F5B0
           new(0x3C) → sub_50C4C0(obj, 0)   = GameLogicDetail::UsualLogicFrame
             └─ sub_54F320(0x3F000000, 0x3F800000)  =  ProgressBarImp(0.5f, 1.0f)   ← ВТОРАЯ ПОЛОВИНА
  шаг 3: текст "ld_levelstart" («Старт уровня»)
  шаг 4: PoLGameLevel::vt[4] = sub_420A50
```

[ВЫВ по псевдокоду `sub_50D8E0`/`sub_50C4C0`; константы `1056964608`/`1065353216` = `0x3F000000`
= `0.5f` и `0x3F800000` = `1.0f` — арифметика точная, но `movss` дизассемблером не снят.]

**Важная поправка к прошлому отчёту:** там сказано «в момент „Старт уровня“ полоса на 0.5».
На деле шаг 2 идёт РАНЬШЕ шага 3, значит к моменту показа надписи «Старт уровня» полоса уже
проехала вторую половину и стоит близко к 1.0 [ВЫВ].

**Эмитенты второй половины** (найдены по xref строк `lgc_*` в `strings.tsv`, [ДАН]):

| ключ str_res | эмитент |
|---|---|
| `lgc_prepare_load` | `sub_50BF20` @ `0x50BF20` |
| `lgc_init_entities` | `sub_50C4C0` @ `0x50C4C0` |
| `lgc_prepare_spawn` | `sub_50C1D0` @ `0x50C1D0` |
| `lgc_load_entities` | `sub_510350` @ `0x510350` (слот 1 `EntityLoadProgressBar`) |
| `lgc_entity_spawned` | `sub_510530` @ `0x510530` (слот 1 `SpawnProgressBar`) |
| `lgc_load_level_data`, `lgc_load_players_data`, `lgc_load_menu_data`, `lgc_load_complete` | `sub_50EC10` @ `0x50EC10` |

⚠️ **`sub_50EC10` — это путь ЗАГРУЗКИ СЕЙВА, а не новой игры** [ВЫВ]: он принимает поток и
читает именованные чанки `sub_491090(buf, stream, "logic_entities"|"logic_level_data"|
"logic_bureau"|"logic_news"|"logic_money"|"logic_diary"|"logic_levels"|"logic_camera_pool"|
"logic_shield_pool"|"logic_objects_mgr"|"logic_enemy_detector"|…, 128)`. Он тоже ставит
`sub_54F320(0.5f, 1.0f)`. ⇒ **строки `lgc_load_level_data` / `lgc_load_players_data` /
`lgc_load_menu_data` / `lgc_load_complete` на НОВОЙ игре не показываются вообще** — только при
загрузке сейва. На новой игре видны `lgc_init_entities`, `lgc_prepare_spawn`,
`lgc_load_entities`, `lgc_entity_spawned`.

---

## 6. Что между `end` (0.5) и игровым экраном

Ответ дан машиной состояний в §1. Сжато:

1. `GameScreen` **создаётся РАНЬШЕ `LoadingScreen`** — оба в ctor `Internal` (`new(0x12C)`
   `sub_461C70` и `new(0x64)` `sub_474350`), но активным делают `LoadingScreen`
   (`sub_47B240("LoadingScreen")`) [ВЫВ].
2. Вся загрузка уровня (обе половины полосы) идёт **внутри одного вызова** `sub_47A520`,
   который сам вызван из `sub_474DD0` состояния 1. Главный цикл на это время заблокирован —
   именно поэтому `LoadingScreen` сам чистит/рисует/флипает кадр на каждый апдейт полосы
   (доказано в `recon-loading-screen.md`).
3. `LoadingScreen` снимается собственным слотом 37: состояние 1 и 2 оба зовут
   `MenuMgr::sub_47A080(this)`; после состояния 3 экран мёртв.
4. `GameForm`/`GameScreen` становится активной формой **не явным вызовом, а по остатку**:
   после снятия `LoadingScreen` фокус возвращается на единственный оставшийся экран
   [ВЫВ — явного `sub_47B240("GameScreen")` на этом пути нет; он есть только в `else`-ветке
   ctor `Internal`, когда загрузка не запрошена].
5. `sub_47A520` в состоянии 2 гасит обе «модификаторные» заявки
   (`ic_LoadLevelModifier+16 = 0`, `ic_LoadSaveGameModifier+28 = 0`) — чтобы повторного старта
   уровня не случилось.

Оговорка: в псевдокоде `sub_47A080` собственно «снятия экрана из списка» не видно — он зовёт
релей и, если тот не съел событие, отдельно обрабатывает `"Console"`. Где именно экран
выпиливается из контейнера `MenuMgr`, не доказано ⇒ см. UNRESOLVED-B.

---

## 7. Отряд игрока

**Источник имени стартового уровня — найден и доказан.** `sub_478300` @ `0x478300`:

```c
sub_4AAE60("scripts/startlevel.txt", …)          // VFS
если файл найден и непуст:  istringstream → sub_40D6D0(stream, this)   // читает строку
иначе:                      *this = "h_house"                          // ХАРДКОД-ФОЛБЭК
```
[ВЫВ по псевдокоду; строки `"scripts/startlevel.txt"` @ `0x688048` и `"h_house"` — ДАН,
`strings.tsv`, xref обеих = `sub_478300`.]

Файл в поставке КДР есть и содержит ровно `h_house` [ДАН,
`Data_unpacked/kdr_scripts/Scripts/startlevel.txt`, 9 байт]. Результат кэшируется в глобале
`unk_70D3F8` под однобитным замком `dword_70D404 & 1` и `atexit(sub_67E410)`.

**Само создание отряда — UNRESOLVED (задача D1), но направление сузилось до одной функции.**
Отряд рождается во второй половине полосы, внутри `sub_50C4C0` @ `0x50C4C0`
(`GameLogicDetail::UsualLogicFrame`, 1277 байт, ctor новой игры, `a2 == 0`). В его теле
подряд конструируются [ВЫВ по псевдокоду, имена vftable — ДАН]:

```
GameLogicDetail::UsualLevelData            sub_549830(+10, 0) / (+10, 1)
GameLogicDetail::InitQuestServer           sub_549830(+11, 1) / (+11, 5)
GameLogicDetail::PrintForceRelationChange  sub_575CA0
sub_54F320(0.5f, 1.0f)                     ← ProgressBarImp второй половины
GameLogicDetail::UsualLevelEnter           sub_549830(&v56, 1)      ← ГЛАВНЫЙ КАНДИДАТ
sub_50C1D0(...)                            ← lgc_prepare_spawn
EntityBuilder                              (vftable)
GameLogicDetail::DoNotSpawnKilledEntityRule      ×2
GameLogicDetail::DoNotSpawnKilledVehiclesRule
GameLogicDetail::DifficultyRespawnerRule
Spawner::Rule                              ×3,  sub_57A390, sub_50CB40
GameLogicDetail::SpawnProgressBar          sub_549BA0
lgc_init_entities                          sub_5230E0
```

Лид следующему агенту: `classes/GameLogicDetail__UsualLevelEnter.c` — слот 1 =
**`sub_5107C0` @ `0x5107C0`** (805 байт), это «вход отряда на уровень». Его коллы:
`sub_513AF0`, `sub_515920`, `sub_515EE0`, `sub_516550`, `sub_5205F0`, `sub_5206F0`,
`sub_522A10`, `sub_526E50`, `sub_52B920`, `sub_52C870`, `sub_52F680`, `sub_538050`,
`sub_546490`, `sub_5501C0`, `sub_5780E0`, `sub_578130`. Плюс класс
`GameLogicDetail::DoNotSpawnTeammateRule` (RTTI `.?AVDoNotSpawnTeammateRule@GameLogicDetail@@`
@ `0x702E74`) — по имени это правило «не спавнить сопартийца из расстановки», то есть отряд
кладётся отдельным механизмом от расстановки уровня, что согласуется с постановкой задачи.
Данных-кандидатов вида `squad.txt`/`party.txt`/`heroes.txt` в `strings.tsv` **нет**
[ДАН, отрицательный результат] — грепы `squad|party|otryad|team|heroes|players.txt|startgame`
дали только `teammate`, `subteam`, `level_heroes_dead_list`, `PlayerTeamSpectator`.
⇒ гипотеза: состав отряда лежит не в отдельном текстовом файле, а в логическом слое
(`InitQuestServer` / `UsualLevelData`) либо в скриптах логики.

---

## UNRESOLVED

**A. Состав и создание отряда игрока при новой игре (задача D1).** Сужено до `sub_50C4C0` →
`GameLogicDetail::UsualLevelEnter::sub_5107C0` @ `0x5107C0` и `DoNotSpawnTeammateRule`.
Файла-таблицы отряда в строках образа нет [ДАН, отрицательный результат — не ищите
`squad.txt`/`party.txt`]. Следующий шаг: разобрать `sub_5107C0` целиком и `sub_50C1D0`
(`lgc_prepare_spawn`), а также посмотреть, что читает `GameLogicDetail::InitQuestServer`.

**B. Где `MenuMgr` физически удаляет экран из списка.** В псевдокоде `sub_47A080` @ `0x47A080`
удаления нет — он зовёт релей и обрабатывает `"Console"`. Возможно, слот `+48` родителя у
`LoadingScreen` — это не `sub_47A080`, а другой слот, либо удаление в `sub_4BB4E0`/`sub_4BAAE0`.
Лид: снять дизассемблером `mov ecx,[…]; call [vtable+0x30]` в `sub_474DD0` и сверить с
`vtables.tsv` для `MenuMgr`.

**C. `-nofilms` / `-nointro` — предикат не снят дизассемблером.** Строки и их xref'ы доказаны
[ДАН], но конкретное сравнение (`sub_4BD190`, `sub_4BD010`) проверено только по псевдокоду.
Нужно `pe_disasm 0x4BD190` и `0x4BD010`, чтобы понять формат (точное совпадение? префикс?).

**D. Роль `game.movies`.** `sub_40C880` вызывается `sub_46BCE0` по каждому имени ролика,
`sub_40C790`/`sub_40C880` трогают конфиг-ключ `game.movies`. Механика (битовая маска
просмотренного? запрет повторного показа?) не вскрыта.

**E. Соотношение координат UI после смены режима.** `sub_477A90` переустанавливает корень
`MenuMgr` в реальное разрешение (`sub_4BA8C0(0,0,sub_493130(),sub_493140())`), а `LoadingScreen`
живёт на числах из `progress.txt` в 800×600. Как это выглядит на 1024×768 — не проверено;
требуется прогон оригинала.

**F. `sub_50E4C0`, `sub_48C830`, `MenuMgr+92`, `MenuMgr+96`, `MenuMgr+100`.** Объекты, которые
ctor'ы делегатов пересоздают/дёргают при переключении. Смысл не установлен; вероятно, ввод,
курсор и «шторка». Влияет на порядок инициализации в порте.

**G. `sub_461C70` (`GameScreen`, 0x12C байт)** в этом раунде не разбирался — это форма
игрового экрана, следующая большая цель после загрузки.
