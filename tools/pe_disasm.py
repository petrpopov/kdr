#!/usr/bin/env python3
"""Raw x86-32 disassembly of a VA range, straight from the PE file -- no IDA.

The point of this tool: `tools/ida_disasm.py` needs idalib and takes the single-threaded
IDA database, so two agents cannot use it at once and it cannot run while the GUI holds
the base. This one is plain python3 (pefile + capstone) over a copy of the binary, so any
number of agents can read instructions concurrently.

Use it whenever a claim rests on floating-point constants, __usercall, a lost `this` in
ECX, or control flow -- Hex-Rays has lied to this project four times already.

Usage:
  python3 tools/pe_disasm.py ~/Developer/projects/main/kdr-recon/kdgame/bin/kdgame.exe 0x5C39D0 0x5C3A71
"""
import sys

import capstone
import pefile


def main():
    if len(sys.argv) != 4:
        print(__doc__.strip(), file=sys.stderr)
        return 2

    exe_path, start_va, end_va = sys.argv[1], int(sys.argv[2], 16), int(sys.argv[3], 16)

    pe = pefile.PE(exe_path, fast_load=True)
    image_base = pe.OPTIONAL_HEADER.ImageBase
    data = pe.__data__

    section = None
    for sec in pe.sections:
        sec_va = image_base + sec.VirtualAddress
        if sec_va <= start_va < sec_va + sec.Misc_VirtualSize:
            section = sec
            break
    if section is None:
        print(f"error: VA {start_va:#x} not mapped by any section", file=sys.stderr)
        return 2

    # NB: this is a FILE offset, so it indexes the raw file bytes. It must NOT be handed
    # to pe.get_data(), which takes an RVA -- that mistake silently disassembles the
    # wrong address and still prints plausible-looking instructions.
    offset = section.PointerToRawData + (start_va - image_base - section.VirtualAddress)
    code = data[offset:offset + (end_va - start_va)]

    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    for insn in md.disasm(code, start_va):
        if insn.address >= end_va:
            break
        text = f"{insn.mnemonic} {insn.op_str}".rstrip()
        print(f"0x{insn.address:08x}  {insn.bytes.hex():<20} {text}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
