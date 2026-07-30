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
import argparse
import os
import re
import shutil
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import recon_corpus
import recon_note

# Calling conventions and Hex-Rays type modifiers. \b on both sides so that an
# identifier merely CONTAINING one (my__cdecl_helper) is left alone.
_CONVENTIONS = re.compile(
    r"\b__(?:usercall|userpurge|thiscall|stdcall|fastcall|cdecl|noreturn|hidden)\b"
)
# Register bindings: @<eax>, @<edi>, @<xmm0>...
_REG_BINDING = re.compile(r"@<[^>]*>")
# Inline asm blocks -- 3 functions in the corpus. Not valid C at all.
_ASM_BLOCK = re.compile(r"__asm\s*\{([^}]*)\}", re.DOTALL)
# Everything the corpus body puts above the declaration: the banner
#     // sub_4ACDA0 @ 0x4ACDA0
# and, on some functions, a Hex-Rays remark such as `// attributes: thunk` or
# `// local variable allocation has failed, the output may be wrong!`. Anchored
# to the very start, so a `//` line inside the body is never touched.
_LEADING_COMMENTS = re.compile(r"\A(?://[^\n]*\n)+")
# The banner's text alone (the `//` already stripped) -- pure duplication of
# what the header and the node already carry.
_BANNER = re.compile(r"\A\S+\s*@\s*0[xX][0-9A-Fa-f]+\Z")

# --- C++ leakage -------------------------------------------------------------
# MEASURED on the 1000-function slice: 978/1000 Function nodes. All 22 losses
# were C++ names leaking out of Hex-Rays into the DECLARATION, e.g.
#     std::exception * sub_402280(std::exception *this, int a2)
#     int _STL::basic_streambuf<char,_STL::char_traits<char>>::~basic_streambuf<...>()
# A `::` inside a PARAMETER is tolerated by the C grammar's error recovery, but
# a `::` in the return type or in the function name is not: the whole definition
# stops being a definition and the function silently leaves the graph. These are
# exactly the STL/exception/Vis wrapper frames, which is where a crash trace
# lands -- the worst possible place to be blind.
#
# A template argument list. One level of nesting is enough for this binary
# (`basic_string<char,_STL::char_traits<char>,_STL::allocator<char>>`); the
# character class excludes `;{}()` so a run-on match cannot cross a statement.
_TEMPLATE_ARGS = r"<[^<>;{}()]*(?:<[^<>;{}()]*>[^<>;{}()]*)*>"
# A qualified C++ name. At least one `::` is REQUIRED, so an ordinary comparison
# (`a < b, c > d`) can never be mistaken for a template.
_CPP_QUALIFIED = re.compile(
    r"\b[A-Za-z_]\w*(?:" + _TEMPLATE_ARGS + r")?"
    r"(?:::~?[A-Za-z_]\w*(?:" + _TEMPLATE_ARGS + r")?)+"
)
# MSVC's backtick-quoted special names: `vftable', `RTTI Type Descriptor'.
# The lone apostrophe is worse than it looks -- to a C lexer it opens a
# character literal that runs until the next apostrophe, which can swallow the
# closing brace of the function.
_TICK_NAME = re.compile(r"`([^`'\n]*)'")
# Raw MSVC mangled names that survive into the body, e.g.
#     __imp_??1?$basic_streambuf@DV?$char_traits@D@_STL@@@_STL@@UAE@XZ()
# The `@` is required in the match so that a ternary `a ? b : c` is never hit.
_MANGLED = re.compile(r"\?[\w?$]*@[\w?$@]*")


def _flatten(text):
    """Any C++ punctuation -> underscores, giving a single valid C identifier."""
    return re.sub(r"[^0-9A-Za-z_]", "_", text)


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
    text = _TICK_NAME.sub(lambda m: _flatten(m.group(1)), text)
    text = _MANGLED.sub(lambda m: _flatten(m.group(0)), text)
    text = _CPP_QUALIFIED.sub(lambda m: _flatten(m.group(0)), text)
    return text


def _comment(lines):
    """Wrap the header lines in ONE block comment.

    MEASURED against the real indexer, and the reason this is not a run of `//`
    lines: a `/* ... */` above a definition becomes Function.docstring WHOLE,
    every line of it; a run of `//` lines contributes only its LAST line; and a
    `//` line following a block comment wins outright, discarding the block. A
    multi-line header therefore only survives as a block.

    Any `*/` in the free-text part is escaped -- otherwise an annotation body
    that happens to quote one would close the header early, truncating the
    docstring and spilling the rest into the C source as code.
    """
    out = ["/*"]
    for ln in lines:
        text = ln.rstrip().replace("*/", "* /")
        out.append(" * " + text if text else " *")
    out.append(" */")
    return "\n".join(out) + "\n"


def build_header(ea, name, size, status, demangled, callers, callees, strings, notes):
    """The block comment placed directly above the function.

    MEASURED: a comment in this position becomes Function.docstring in the graph
    and is BM25-indexed. That is why the IDA call graph, the referenced strings
    and the accumulated annotations all go HERE -- it makes them searchable
    without a second index.

    ORDER MATTERS. The stored docstring is TRUNCATED at ~500 characters, so
    whatever sits at the end of a long header is simply not queryable. The
    knowledge -- KNOWN / UNANNOTATED -- therefore comes FIRST, right after the
    identity line: "which functions are already understood" is the question the
    index exists to answer, while the call graph is also reachable through the
    CALLS edges and the raw corpus.
    """
    lines = [f"{name} @ {ea}  size={size}  status={status}"]
    if demangled and demangled != name:
        lines.append(f"demangled: {demangled}")
    if notes:
        for rec in notes:
            lines.append(f"KNOWN: {rec['title']}  [{rec['status']}]"
                         f"  tags={','.join(rec['tags']) or '-'}"
                         f"  by {rec['by']} on {rec['date']}")
            for bl in rec["body"].splitlines():
                lines.append("  " + bl)
            lines.append("")
    else:
        lines.append("UNANNOTATED: nobody has recorded what this function does yet.")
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
    return _comment(lines)


def _merge_into_block(header, lines):
    """Move `lines` inside the header's block comment, just before its close."""
    cut = header.rindex("*/")
    extra = "".join(" * " + ln.replace("*/", "* /") + "\n" for ln in lines)
    return header[:cut].rstrip() + "\n" + extra + header[cut:]


def render_function(header, body):
    """Header + normalized body, ready to be written into the index tree.

    NOTHING may be left between the header and the declaration: the indexer
    takes the NEAREST comment as the docstring, so a single surviving `//` line
    discards the whole header. Corpus bodies open with a `// <name> @ <ea>`
    banner and sometimes a Hex-Rays remark (`// attributes: thunk`). The banner
    is dropped -- it only repeats what the node already knows -- and any real
    remark is folded into the header block, where it stays searchable.
    """
    match = _LEADING_COMMENTS.match(body)
    if match:
        body = body[match.end():]
        remarks = [ln[2:].strip() for ln in match.group(0).splitlines()]
        remarks = [r for r in remarks if r and not _BANNER.match(r)]
        if remarks:
            header = _merge_into_block(header, remarks)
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


def write_vtable_files(rows, out_dir):
    """Emit one C file per class from vtables.tsv rows.

    Each vtable becomes a struct of function pointers. The point is NOT to
    produce compilable code -- it is that the graph indexer resolves each
    initialiser to the function it names, so "who implements slot N of
    GameScreen" becomes an ordinary graph query. That question is what two
    static recon rounds failed to answer.

    rows: iterable of (class, vtable_ea, slot_index, func_ea, func_name).
    The slot index is cast to int because build_tree feeds rows straight out of
    the TSV, where it is text -- sorted as text, slot 10 would precede slot 2
    and every slot number past 9 would be wrong.
    """
    by_class = {}
    for cls, vt_ea, slot, fea, fname in rows:
        by_class.setdefault((cls, vt_ea), []).append((int(slot), fea, fname))

    os.makedirs(out_dir, exist_ok=True)
    used = set()
    for (cls, vt_ea), slots in sorted(by_class.items()):
        slots.sort()
        safe = "".join(c if c.isalnum() or c == "_" else "_" for c in cls)[:120]
        # MEASURED on kdgame: 92 class names own more than one vftable (125
        # extra tables), because multiple inheritance gives one table per base,
        # and truncation/sanitisation can collide two different names as well.
        # Without the address suffix those tables would overwrite each other and
        # the secondary bases -- exactly the dispatch a direct-call graph misses
        # hardest -- would silently not exist. The ARRAY keeps the plain name so
        # a query can still ask for `vtable_GameScreen` without knowing an
        # address; only the FILE is disambiguated.
        stem = f"vtable_{safe}"
        if stem in used:
            stem = f"vtable_{safe}__{vt_ea}"
        used.add(stem)
        lines = [
            f"// vtable of {cls} @ {vt_ea}  ({len(slots)} slots)",
            "// Generated from vtables.tsv by tools/recon_vtables.py.",
            "// Each entry is a virtual method: the call site reaches it through",
            "// `call [reg + 4*slot]`, which no direct-call graph can see.",
            "",
        ]
        seen = set()
        for _, _, fname in slots:
            if fname not in seen:
                lines.append(f"void {fname}(void);")
                seen.add(fname)
        lines += ["", f"void *vtable_{safe}[] = {{"]
        for slot, fea, fname in slots:
            lines.append(f"    {fname},   // slot {slot} @ {fea}")
        lines += ["};", ""]
        with open(os.path.join(out_dir, f"{stem}.c"), "w",
                  encoding="utf-8") as fh:
            fh.write("\n".join(lines))
    return len(by_class)


def _bucket_for(ea):
    """Group functions into 64 KiB address buckets. Purely so that path_filter
    in the search tools can scope a query to a region of the binary, and so no
    single directory holds 10k files."""
    return f"seg_{(int(ea, 16) >> 16) << 16:08X}"


def build_tree(corpus_dir, out_dir, notes_path, limit=0):
    """Write the indexable C tree. Returns the number of functions written.

    The tree is DERIVED: it is wiped and rebuilt every time, so it can never
    drift from the corpus. Nothing here belongs in git.
    """
    corpus = recon_corpus.Corpus(corpus_dir)
    notes = recon_note.load(notes_path, sha256=corpus.sha256) if notes_path else {}

    if os.path.isdir(out_dir):
        shutil.rmtree(out_dir)
    os.makedirs(out_dir)

    eas = sorted(corpus.functions, key=lambda x: int(x, 16))
    if limit:
        eas = eas[:limit]

    written = 0
    for ea in eas:
        fn = corpus.functions[ea]
        body_path = corpus.body_path(ea)
        if body_path is None:
            continue
        raw = open(body_path, encoding="utf-8", errors="replace").read()
        header = build_header(
            ea=ea, name=fn.name, size=fn.size, status=fn.status,
            demangled=fn.demangled, callers=corpus.callers_of(ea),
            callees=corpus.callees_of(ea), strings=corpus.strings_of(ea),
            notes=notes.get(ea, []),
        )
        if fn.status == "failed":
            text = render_failed_function(header, fn.name, raw)
        else:
            text = render_function(header, raw)

        bucket = os.path.join(out_dir, _bucket_for(ea))
        os.makedirs(bucket, exist_ok=True)
        safe = "".join(c if c.isalnum() or c in "_." else "_" for c in fn.name)[:100]
        with open(os.path.join(bucket, f"{int(ea, 16):08X}_{safe}.c"), "w",
                  encoding="utf-8") as fh:
            fh.write(text)
        written += 1

    # Vtables are skipped on a --limit run: the slice holds an address range,
    # while a vtable's slots point all over the binary, so the emitted files
    # would reference functions the slice does not contain.
    vtables_tsv = os.path.join(corpus.path, "vtables.tsv")
    if os.path.isfile(vtables_tsv) and not limit:
        rows = []
        with open(vtables_tsv, encoding="utf-8") as fh:
            for line in fh:
                parts = line.rstrip("\n").split("\t")
                if len(parts) >= 5:
                    rows.append(tuple(parts[:5]))
        n_cls = write_vtable_files(rows, os.path.join(out_dir, "_vtables"))
        print(f"  + {n_cls} vtable files from {len(rows)} slots")
    return written


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--target", default="kdgame", help="corpus stem, e.g. kdgame")
    ap.add_argument("--cache-root", default=None)
    ap.add_argument("--limit", type=int, default=0,
                    help="only the first N functions by address (for timing runs)")
    ap.add_argument("--out", default=None,
                    help="default: <corpus>/index_src")
    args = ap.parse_args()

    corpus_dir = recon_corpus.cache_dir_for(args.target, args.cache_root)
    out_dir = args.out or os.path.join(corpus_dir, "index_src")
    notes_path = recon_note.annotations_path(args.target)

    t0 = time.time()
    n = build_tree(corpus_dir, out_dir, notes_path, limit=args.limit)
    notes = recon_note.load(notes_path)
    print(f"wrote {n} functions to {out_dir} in {time.time() - t0:.1f}s")
    print(f"annotations merged in: {sum(len(v) for v in notes.values())} "
          f"on {len(notes)} function(s)")
    print(f"index it with: index_repository(repo_path='{out_dir}', mode='fast')")


if __name__ == "__main__":
    main()
