'use strict';
// Frida agent for the KDR differential oracle (Task 4 spike + Task 5 capture).
// Builds NativeFunctions into the live original Options.exe from oracle/map/Options.json
// and drives the config ops (defaults / set / — load later).
//
// ABI notes (from the map, corrected for the actual call):
//   * Config is a GLOBAL object (three STL maps), so DefaultConfig() takes NO args and
//     save() takes only a `char` flag — its output path is hardcoded inside the exe.
//   * The decompiler typed the setters' key pointer as `int`; for the CALL we use the
//     semantically correct signatures: setInt(char* key, int), setFloat(char* key,
//     float), setStr(char* key, char* value). We take RVA + calling convention from the
//     map but override the arg *types* for correct marshalling.
//   * save(flag): flag 0 forces the write past the exe's `if (a1==0 || <loaded>) ...` guard.

let MAP = null;
let base = null;
const fn = {};

// Map an x86 Windows calling convention name to a Frida NativeFunction ABI name.
function ccToAbi(cc) {
  switch (cc) {
    case 'cdecl':    return 'mscdecl';
    case 'stdcall':  return 'stdcall';
    case 'thiscall': return 'thiscall';
    case 'fastcall': return 'mscfastcall';
    default:         return 'mscdecl';
  }
}

function entry(name) {
  const f = MAP.functions.find((x) => x.name === name);
  if (!f) throw new Error('map missing function: ' + name);
  return f;
}
function addrOf(name) { return base.add(parseInt(entry(name).rva, 16)); }
function abiOf(name)  { return ccToAbi(entry(name).cc); }

function moduleBase() {
  // Prefer the exact PE by name; fall back to the process main module.
  let m = null;
  try { m = Process.findModuleByName(MAP.binary); } catch (e) {}
  if (m) return m.base;
  const mods = Process.enumerateModules();
  return mods[0].base;
}

function build() {
  base = moduleBase();
  fn.DefaultConfig = new NativeFunction(addrOf('DefaultConfig'), 'int',  [],                     abiOf('DefaultConfig'));
  fn.setInt        = new NativeFunction(addrOf('setInt'),        'int',  ['pointer', 'int'],     abiOf('setInt'));
  fn.setFloat      = new NativeFunction(addrOf('setFloat'),      'int',  ['pointer', 'float'],   abiOf('setFloat'));
  fn.setStr        = new NativeFunction(addrOf('setStr'),        'int',  ['pointer', 'pointer'], abiOf('setStr'));
  fn.save          = new NativeFunction(addrOf('save'),          'void', ['int'],                abiOf('save'));
}

// Probe the CRT file-open calls so we learn WHERE save() writes (the path is hardcoded
// in the exe, not passed as an argument). This both proves the call reached save and
// hands the driver the produced cfg path.
let lastOpenPath = null;
function installOpenProbe() {
  const mods = ['msvcr110.dll', 'msvcrt.dll', 'ucrtbase.dll', 'msvcr120.dll'];
  const syms = ['fopen', '_fsopen', 'fopen_s'];
  const wsyms = ['_wfopen', '_wfsopen'];
  for (const modName of mods) {
    let m = null;
    try { m = Process.findModuleByName(modName); } catch (e) {}
    if (!m) continue;
    for (const s of syms) {
      let ex = null;
      try { ex = m.findExportByName(s); } catch (e) {}   // Frida 17: instance method
      if (!ex) continue;
      try {
        Interceptor.attach(ex, {
          onEnter(a) {
            // fopen_s puts the path in arg1; others in arg0.
            const p = (s === 'fopen_s') ? a[1] : a[0];
            try { lastOpenPath = p.readUtf8String(); } catch (e) {}
          },
        });
      } catch (e) {}
    }
    for (const s of wsyms) {
      let ex = null;
      try { ex = m.findExportByName(s); } catch (e) {}
      if (!ex) continue;
      try {
        Interceptor.attach(ex, {
          onEnter(a) {
            try { lastOpenPath = a[0].readUtf16String(); } catch (e) {}
          },
        });
      } catch (e) {}
    }
  }
}

// Read a file produced in the target (guest) process and return its text, so the
// remote driver gets the cfg content over RPC without any shared-filesystem access.
function readProduced(path) {
  if (!path) return null;
  try { return File.readAllText(path); } catch (e) {}
  try {
    const bytes = File.readAllBytes(path);
    return Array.prototype.map.call(new Uint8Array(bytes),
      (b) => String.fromCharCode(b)).join('');
  } catch (e) { return null; }
}

function applyAssignments(items) {
  for (const a of items) {
    const key = Memory.allocUtf8String(a.key);
    if (a.type === 'i') fn.setInt(key, a.value | 0);
    else if (a.type === 'f') fn.setFloat(key, a.value);
    else if (a.type === 's') fn.setStr(key, Memory.allocUtf8String(String(a.value)));
  }
}

rpc.exports = {
  // Resolve base, build NativeFunctions, install the open-probe. Returns diagnostics.
  init(mapJson) {
    MAP = JSON.parse(mapJson);
    build();
    installOpenProbe();
    return {
      base: base.toString(),
      binary: MAP.binary,
      addrs: {
        DefaultConfig: addrOf('DefaultConfig').toString(),
        save: addrOf('save').toString(),
      },
    };
  },
  // Minimal GO probe: DefaultConfig() then save(0). Returns the produced cfg content.
  defaultsSave() {
    lastOpenPath = null;
    fn.DefaultConfig();
    fn.save(0);
    return { savedPath: lastOpenPath, content: readProduced(lastOpenPath) };
  },
  // Capture op: DefaultConfig() + fuzzed setters + save(0).
  setSave(assignmentsJson) {
    lastOpenPath = null;
    fn.DefaultConfig();
    applyAssignments(JSON.parse(assignmentsJson));
    fn.save(0);
    return { savedPath: lastOpenPath, content: readProduced(lastOpenPath) };
  },
};
