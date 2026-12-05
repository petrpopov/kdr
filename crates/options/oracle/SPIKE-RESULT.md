# Frida Feasibility Spike — Result: ✅ **GO**

_Task 4 of the differential-oracle framework. Decision gate: can Frida CALL a function
inside the live original `Options.exe`?_ **Yes — proven end to end.**

## Verdict

Frida successfully called `DefaultConfig()` + `save(0)` inside the **live, unmodified
original `Options.exe`** and we captured its genuine default `system.cfg`. That captured
default is now the first real oracle golden, and the native replay test
(`oracle_replay_options`) passes against it — i.e. **our reconstruction's config output is
byte-identical to the original binary's** (after CRLF normalization). This also confirms
the map's ABI (`oracle/map/Options.json`) is correct: a wrong calling convention or a
wrong config-passing model would have produced garbage defaults.

## Working environment (reproducible)

**Remote Frida into the Parallels "Windows 11" ARM64 guest, driven from the Mac.**

- The x86-32 `Options.exe` runs under Windows-on-ARM's **x86 emulation**. The pivotal
  unknown — _can Frida instrument an emulated x86 process?_ — is **answered YES**.
- Transport: an **x86 `frida-server` (17.16.3, matching the Mac `frida`)** runs inside the
  guest; the Mac driver (`spike.py`) connects to it as a **remote device over TCP**
  (`10.211.x.x` -> `<guest-ip>:27042`) and spawns/instruments the target there. No Python needed in the
  guest; the agent source + map are injected/passed over the wire.
- The agent reads the produced cfg **in-guest** (Frida `File` API) and returns it over RPC,
  so no shared filesystem between Mac and guest is required.

### Setup that worked (exact steps)

1. Mac: `oracle/.venv-frida` with `frida`+`frida-tools` 17.16.3.
2. Download the **matching x86** server: `frida-server-17.16.3-windows-x86.exe` (PE32 i386).
3. Guest `C:\spike\` holds: `frida-server.exe`, `Options.exe`, **`stlport.dll`** (from the
   game root — a required dependency). `MSVCR110.dll` is already present in the guest's
   `C:\Windows\SysWOW64` (VC++ 2012 x86 redist); other imports (DDRAW/COMCTL32/USER32/…)
   are system DLLs available under emulation.
4. Guest firewall: allow inbound TCP 27042.
5. Guest: run `frida-server.exe -l 0.0.0.0:27042` (started via `prlctl exec`, session 0 /
   SYSTEM — fine for a headless call).
6. Mac: `oracle/.venv-frida/bin/python oracle/harness/spike.py --env parallels-win11-remote-x86
   --host <guest-ip>:27042 --exe "C:\spike\Options.exe" --cwd "C:\spike"`

## Captured default `system.cfg` (proof)

`save()` writes to **`%APPDATA%\KDRemaster\system.cfg`** (a hardcoded path — NOT the CWD;
under the session-0 SYSTEM account `%APPDATA%` resolves to `…\systemprofile\AppData\…`).
The agent's `fopen` hook captured the path; the content (CRLF, as the Windows text-mode
`save` emits) begins:

```
game.dynamic_lights "1"
game.environment "1"
...
system.video.width "1024"
system.video.height "768"
system.video.bpp "16"
system.video.freq "85"
...
system.input.sensitivity "1.700000"
...
game.mod ""
```

Stored verbatim (CRLF) at
`crates/options/tests/golden/Options/defaults/case0/expected.cfg`.

## Findings that matter for Task 5 (capture)

- **Injection into an emulated x86 process works** — validated separately with a healthy
  x86 console probe (`add(2,3)→5`) and then with the real `Options.exe`.
- **Missing dependency DLLs**, not emulation, caused the first "terminated during
  injection" — `stlport.dll` must sit next to `Options.exe` in `C:\spike`.
- **`save(char flag)`**: pass `0` to force the write past the exe's
  `if (a1==0 || <loaded>) …` guard. `save` takes NO path; output goes to the hardcoded
  `%APPDATA%\KDRemaster\system.cfg`.
- **Config is a global** — `DefaultConfig()` takes no args; the setters take
  `(char* key, value)` (the decompiler typed the key ptr as `int`; the agent overrides to
  the correct marshalling types).
- **Output is CRLF** — the replay test normalizes `\r`, and the golden is committed with
  `.gitattributes` (`*.cfg -text`) so git preserves the bytes.
- **Frida 17 API**: export lookup is `module.findExportByName(sym)` (instance method);
  `Module.findExportByName(mod, sym)` was removed.

## Next (Task 5)

Generalize the spike into a batch capture (`capture_options.py`) over the fuzz cases in the
same environment: extend the agent with `setSave`/`loadSave` (already stubbed) and write one
`expected.cfg` per case. Consider spawning a fresh process (or `DefaultConfig()`-reset)
between cases so state can't leak, especially for `load_save` (unknown keys).
