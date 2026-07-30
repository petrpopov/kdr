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
