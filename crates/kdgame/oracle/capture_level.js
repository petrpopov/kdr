'use strict';
// Frida agent for the original `kdgame.exe` level-load stage oracle.
//
// The driver must call `rpc.exports.init()` with the verbatim contents of
// `oracle/map/LevelLoad.json`.  Addresses and calling conventions come exclusively from that
// map.  `stlStringCStr` is an IAT entry mapped from sub_40F1D0's two actual calls: it decodes the
// two `_STL::basic_string` objects through their method, not through guessed object offsets.
// Every `send()` payload is one JSONL event string; the host writes that payload verbatim to a
// non-proprietary reference trace.

let map = null;
let base = null;
let stlCStr = null;
let currentLoad = null;

function entry(name) {
  const value = map.functions.find((item) => item.name === name);
  if (!value) throw new Error(`LevelLoad map is missing ${name}`);
  return value;
}

function rva(name) {
  const value = entry(name);
  if (value.address_kind === 'iat') {
    return base.add(parseInt(value.rva, 16)).readPointer();
  }
  return base.add(parseInt(value.rva, 16));
}

function abi(cc) {
  switch (cc) {
    case 'cdecl': return 'mscdecl';
    case 'thiscall': return 'thiscall';
    default: throw new Error(`unsupported mapped calling convention ${cc}`);
  }
}

function moduleBase() {
  const exact = Process.findModuleByName(map.binary);
  if (!exact) throw new Error(`mapped binary is not loaded: ${map.binary}`);
  return exact.base;
}

function decodeStlString(pointer) {
  // Calling the mapped c_str method is the ABI-grounded conversion for the actual STL object.
  // Do not replace this with `pointer.readPointer()` or a short-string offset assumption.
  const chars = stlCStr(pointer);
  if (chars.isNull()) throw new Error('mapped basic_string::c_str returned NULL');
  return chars.readUtf8String();
}

function emit(event) {
  send(JSON.stringify(event));
}

function install() {
  const load = entry('loadLevel');
  const progress = entry('progress');
  const cstr = entry('stlStringCStr');
  if (load.address_kind || progress.address_kind || cstr.address_kind !== 'iat') {
    throw new Error('LevelLoad map has an unexpected address kind');
  }

  stlCStr = new NativeFunction(rva('stlStringCStr'), cstr.ret === 'char *' ? 'pointer' : cstr.ret,
    ['pointer'], abi(cstr.cc));

  Interceptor.attach(rva('loadLevel'), {
    onEnter() {
      currentLoad = { entered: false, level: null };
    },
    onLeave() {
      // `sub_41EF70`'s inferred int return is a destructor's return value, not a success bool.
      // A normal Frida onLeave means this invocation returned normally; exceptions have no leave.
      if (currentLoad && currentLoad.entered) emit({ event: 'level_leave', ok: true });
      currentLoad = null;
    },
  });

  Interceptor.attach(rva('progress'), {
    onEnter(args) {
      if (!currentLoad) return;
      const stage = decodeStlString(args[0]);
      const level = decodeStlString(args[1]);
      if (!currentLoad.entered) {
        currentLoad.entered = true;
        currentLoad.level = level;
        emit({ event: 'level_enter', level });
      } else if (currentLoad.level !== level) {
        throw new Error(`level changed within one load: ${currentLoad.level} -> ${level}`);
      }
      emit({ event: 'stage', name: stage });
    },
  });
}

rpc.exports = {
  init(mapJson) {
    map = JSON.parse(mapJson);
    if (map.image_base !== '0x400000') throw new Error(`unexpected map image base ${map.image_base}`);
    base = moduleBase();
    install();
    return {
      binary: map.binary,
      moduleBase: base.toString(),
      loadLevel: rva('loadLevel').toString(),
      progress: rva('progress').toString(),
      stlStringCStr: rva('stlStringCStr').toString(),
    };
  },
};
