#!/usr/bin/env python3
"""Turn a recon corpus into a tree that codebase-memory-mcp can index.

WHY THIS EXISTS: Hex-Rays output is NOT valid C. A measurement on a 300-function
slice of the kdgame corpus: the raw pseudocode yields 217/300 Function nodes --
28% silently vanish, among them sub_4ACDA0, the gamma ramp, whose signature is

    int __usercall sub_4ACDA0@<eax>(int a1@<edi>, int a2@<esi>, float a3)

Stripping the register annotations and the calling conventions brings that to
300/300. The losses are worst exactly where the code is hardest (SSE/float), so
leaving them out would blind the index in the places it is most needed.
"""
import re

# Calling conventions and Hex-Rays type modifiers. \b on both sides so that an
# identifier merely CONTAINING one (my__cdecl_helper) is left alone.
_CONVENTIONS = re.compile(
    r"\b__(?:usercall|userpurge|thiscall|stdcall|fastcall|cdecl|noreturn|hidden)\b"
)
# Register bindings: @<eax>, @<edi>, @<xmm0>...
_REG_BINDING = re.compile(r"@<[^>]*>")
# Inline asm blocks -- 3 functions in the corpus. Not valid C at all.
_ASM_BLOCK = re.compile(r"__asm\s*\{([^}]*)\}", re.DOTALL)


def _comment_out_asm(match):
    """The braces have to GO, not just be wrapped: a `{` left inside the comment
    still reads as an unbalanced block to anything doing brace matching, and the
    literal `__asm {` is exactly the token sequence we are removing. The
    instructions themselves are kept verbatim so a human can still read them."""
    inner = match.group(1).replace("*/", "* /")
    return "/* __asm\n" + inner + "\n*/"


def to_valid_c(text):
    """Rewrite Hex-Rays pseudocode into something a C parser accepts.

    Deliberately textual, not a parser: the goal is only to get tree-sitter to
    recognise the function definition. Semantics are untouched -- the body is
    still the same pseudocode, and recon_query.py still serves the ORIGINAL
    text when a human needs to read it.
    """
    text = _ASM_BLOCK.sub(_comment_out_asm, text)
    text = _REG_BINDING.sub("", text)
    text = _CONVENTIONS.sub("", text)
    return text


def _comment(lines):
    return "".join("// " + ln.rstrip() + "\n" if ln.strip() else "//\n" for ln in lines)


def build_header(ea, name, size, status, demangled, callers, callees, strings, notes):
    """The block comment placed directly above the function.

    MEASURED: a comment in this position becomes Function.docstring in the graph
    and is BM25-indexed. That is why the IDA call graph, the referenced strings
    and the accumulated annotations all go HERE -- it makes them searchable
    without a second index.
    """
    lines = [f"{name} @ {ea}  size={size}  status={status}"]
    if demangled and demangled != name:
        lines.append(f"demangled: {demangled}")
    if callers:
        lines.append("callers: " + ", ".join(f"{n}({e})" for e, n in callers[:24]))
        if len(callers) > 24:
            lines.append(f"  ... and {len(callers) - 24} more callers")
    else:
        lines.append("callers: NONE in the direct call graph "
                     "(may still be reached through a vtable slot)")
    if callees:
        lines.append("callees: " + ", ".join(f"{n}({e})" for e, n in callees[:24]))
        if len(callees) > 24:
            lines.append(f"  ... and {len(callees) - 24} more callees")
    if strings:
        lines.append("strings: " + ", ".join(repr(s) for s in strings[:12]))
        if len(strings) > 12:
            lines.append(f"  ... and {len(strings) - 12} more strings")
    if notes:
        for rec in notes:
            lines.append("")
            lines.append(f"KNOWN: {rec['title']}  [{rec['status']}]"
                         f"  tags={','.join(rec['tags']) or '-'}"
                         f"  by {rec['by']} on {rec['date']}")
            for bl in rec["body"].splitlines():
                lines.append("  " + bl)
    else:
        lines.append("UNANNOTATED: nobody has recorded what this function does yet.")
    return _comment(lines)


def render_function(header, body):
    """Header + normalized body, ready to be written into the index tree."""
    return header + to_valid_c(body)


def render_failed_function(header, name, raw):
    """Hex-Rays could not decompile this one. Emit a VALID C definition anyway,
    with the reason and the raw disassembly inside a comment, so the function
    still exists as a node in the graph instead of silently disappearing --
    which would read as 'no such function' rather than 'we could not decompile
    it'. Three functions in the kdgame corpus are in this state.
    """
    safe = raw.replace("*/", "* /")
    return (
        header
        + f"void {name}(void)\n{{\n"
        + "  /* DECOMPILATION FAILED -- raw disassembly follows:\n"
        + "".join("     " + ln.rstrip() + "\n" for ln in safe.splitlines())
        + "  */\n}\n"
    )
