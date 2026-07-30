"""Tests for tools/recon_normalize.py -- Hex-Rays pseudocode -> valid C."""
import json
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

import recon_normalize as rn


class TestToValidC(unittest.TestCase):
    def test_strips_register_annotations_and_usercall(self):
        # This is the REAL signature of sub_4ACDA0, the gamma ramp -- the
        # function the raw corpus loses. Verbatim from the corpus.
        src = "int __usercall sub_4ACDA0@<eax>(int a1@<edi>, int a2@<esi>, float a3)"
        out = rn.to_valid_c(src)
        self.assertNotIn("@<", out)
        self.assertNotIn("__usercall", out)
        self.assertIn("sub_4ACDA0", out)
        self.assertIn("float a3", out)

    def test_strips_every_calling_convention(self):
        for conv in ("__thiscall", "__stdcall", "__fastcall", "__cdecl",
                     "__userpurge", "__noreturn", "__hidden"):
            out = rn.to_valid_c(f"int {conv} f(int a)")
            self.assertNotIn(conv, out, f"{conv} survived")
            self.assertIn("f(int a)", out)

    def test_does_not_touch_identifiers_that_merely_contain_a_convention(self):
        src = "int my__cdecl_helper(int a);"
        self.assertEqual(rn.to_valid_c(src), src)

    def test_leaves_ordinary_pseudocode_alone(self):
        src = "  v3 = *(_DWORD *)(a1 + 0xCC);\n  return __PAIR__(v3, 0);\n"
        self.assertEqual(rn.to_valid_c(src), src)

    def test_inline_asm_body_is_commented_out(self):
        # 3 functions in the corpus carry __asm, which is not valid C and
        # would drop them from the graph entirely.
        src = "int f()\n{\n  __asm { int 3 }\n  return 0;\n}\n"
        out = rn.to_valid_c(src)
        self.assertNotIn("__asm {", out)
        self.assertIn("/* __asm", out)
        self.assertIn("return 0;", out)


class TestCppLeakage(unittest.TestCase):
    """The 22 functions the 1000-slice lost. Every signature here is verbatim
    from the kdgame corpus."""

    def test_qualified_return_type_becomes_a_c_identifier(self):
        src = "std::exception * sub_402280(std::exception *this, int a2)"
        out = rn.to_valid_c(src)
        self.assertNotIn("::", out)
        self.assertIn("std__exception * sub_402280(", out)

    def test_templated_qualified_method_name_is_flattened(self):
        src = ("int _STL::basic_streambuf<char,_STL::char_traits<char>>::"
               "~basic_streambuf<char,_STL::char_traits<char>>()")
        out = rn.to_valid_c(src)
        self.assertNotIn("::", out)
        self.assertNotIn("<", out)
        self.assertNotIn("~", out)
        self.assertTrue(out.startswith("int _STL__basic_streambuf"))
        self.assertTrue(out.endswith("()"))

    def test_backtick_quoted_msvc_name_loses_the_stray_apostrophe(self):
        # The apostrophe opens a char literal to a C lexer and can swallow the
        # rest of the function.
        src = "  *(_DWORD *)this = &mll::debug::exception::`vftable';"
        out = rn.to_valid_c(src)
        self.assertNotIn("'", out)
        self.assertNotIn("`", out)
        self.assertIn("mll__debug__exception__vftable", out)

    def test_raw_mangled_name_in_the_body_is_flattened(self):
        src = "  return __imp_??1?$basic_streambuf@DV?$char_traits@D@_STL@@@_STL@@UAE@XZ();"
        out = rn.to_valid_c(src)
        self.assertNotIn("?", out)
        self.assertNotIn("@", out)
        self.assertIn("__imp_", out)

    def test_a_comparison_is_never_mistaken_for_a_template(self):
        # No `::` anywhere, so the qualified-name rule must not fire at all.
        for src in ("  v3 = a < b, c > d;\n",
                    "  if ( v1 < v2 && v3 > v4 )\n",
                    "  return __PAIR__(v3, 0);\n"):
            self.assertEqual(rn.to_valid_c(src), src)

    def test_a_qualified_call_followed_by_a_comparison_stops_at_the_call(self):
        out = rn.to_valid_c("  if ( _STL::min(a, b) < c )\n")
        self.assertEqual(out, "  if ( _STL__min(a, b) < c )\n")


class TestPointerSpacing(unittest.TestCase):
    def test_pointer_return_type_stays_parseable(self):
        src = "_DWORD *__thiscall sub_4A0270(_DWORD *this, int a2)"
        out = rn.to_valid_c(src)
        self.assertNotIn("__thiscall", out)
        self.assertIn("_DWORD *", out)
        self.assertIn("sub_4A0270(", out)


class TestHeader(unittest.TestCase):
    def _header(self, **kw):
        base = dict(
            ea="0x4ACDA0", name="sub_4ACDA0", size=96, status="decompiled",
            demangled="sub_4ACDA0", callers=[("0x418890", "sub_418890")],
            callees=[], strings=["system.cfg"], notes=[],
        )
        base.update(kw)
        return rn.build_header(**base)

    def test_header_is_a_c_comment_block(self):
        h = self._header()
        self.assertTrue(h.startswith("//"))
        for line in h.splitlines():
            self.assertTrue(line.startswith("//"), f"not a comment: {line!r}")

    def test_header_carries_address_size_and_status(self):
        h = self._header()
        self.assertIn("0x4ACDA0", h)
        self.assertIn("size=96", h)
        self.assertIn("decompiled", h)

    def test_header_lists_callers_callees_and_strings(self):
        h = self._header()
        self.assertIn("sub_418890", h)
        self.assertIn("system.cfg", h)

    def test_header_embeds_annotations_so_they_become_the_docstring(self):
        h = self._header(notes=[{
            "title": "gamma ramp builder", "body": "exponent is 1/gamma",
            "tags": ["gamma", "video"], "status": "understood",
            "by": "handoff", "date": "2026-07-30",
        }])
        self.assertIn("KNOWN: gamma ramp builder", h)
        self.assertIn("exponent is 1/gamma", h)
        self.assertIn("gamma", h)
        self.assertIn("understood", h)

    def test_unannotated_function_says_so_explicitly(self):
        # An agent must be able to ask "what is still unexplored" -- silence is
        # ambiguous, an explicit marker is searchable.
        self.assertIn("UNANNOTATED", self._header())

    def test_multiline_annotation_body_stays_commented(self):
        h = self._header(notes=[{
            "title": "t", "body": "line one\nline two", "tags": [],
            "status": "partial", "by": "a", "date": "2026-07-30",
        }])
        for line in h.splitlines():
            self.assertTrue(line.startswith("//"), f"escaped the comment: {line!r}")
        self.assertIn("line two", h)


class TestRenderFunction(unittest.TestCase):
    def test_body_is_normalized_and_header_prepended(self):
        body = "int __usercall sub_4ACDA0@<eax>(int a1@<edi>)\n{\n  return a1;\n}\n"
        out = rn.render_function(header="// H\n", body=body)
        self.assertTrue(out.startswith("// H\n"))
        self.assertNotIn("__usercall", out)
        self.assertNotIn("@<", out)

    def test_failed_function_becomes_a_valid_c_stub(self):
        raw = ("// sub_1 @ 0x1\n"
               "// DECOMPILATION FAILED: MERR_BADSP\n"
               "0x1  mov eax, 1\n0x3  retn\n")
        out = rn.render_failed_function(header="// H\n", name="sub_1", raw=raw)
        self.assertIn("void sub_1(", out)          # a definition the parser sees
        self.assertIn("MERR_BADSP", out)           # the reason survives
        self.assertIn("mov eax, 1", out)           # the disassembly survives
        self.assertNotIn("\n0x1  mov", out)        # but not as bare code


class TestBuildTree(unittest.TestCase):
    def _corpus(self, root):
        os.makedirs(os.path.join(root, "code"))
        os.makedirs(os.path.join(root, "code_failed"))
        with open(os.path.join(root, "meta.json"), "w") as fh:
            json.dump({"sha256": "abc123"}, fh)
        with open(os.path.join(root, "functions.tsv"), "w") as fh:
            fh.write("0x4ACDA0\t96\t.text\tdecompiled\tsub_4ACDA0\tsub_4ACDA0\n")
            fh.write("0x418890\t32\t.text\tfailed\tsub_418890\tsub_418890\n")
        open(os.path.join(root, "callgraph.tsv"), "w").close()
        open(os.path.join(root, "strings.tsv"), "w").close()
        with open(os.path.join(root, "code", "004ACDA0_sub_4ACDA0.c"), "w") as fh:
            fh.write("// sub_4ACDA0 @ 0x4ACDA0\n"
                     "int __usercall sub_4ACDA0@<eax>(int a1@<edi>)\n{\n  return a1;\n}\n")
        with open(os.path.join(root, "code_failed", "00418890_sub_418890.txt"), "w") as fh:
            fh.write("// sub_418890 @ 0x418890\n"
                     "// DECOMPILATION FAILED: MERR_BADSP\n0x418890  mov eax, 1\n")
        return root

    def test_every_function_gets_exactly_one_output_file(self):
        with tempfile.TemporaryDirectory() as d:
            corpus_dir = self._corpus(os.path.join(d, "kdgame"))
            out = os.path.join(d, "out")
            n = rn.build_tree(corpus_dir, out, notes_path=None)
            self.assertEqual(n, 2)
            produced = []
            for dirpath, _, files in os.walk(out):
                produced += [f for f in files if f.endswith(".c")]
            self.assertEqual(len(produced), 2)

    def test_output_is_valid_c_and_carries_the_header(self):
        with tempfile.TemporaryDirectory() as d:
            corpus_dir = self._corpus(os.path.join(d, "kdgame"))
            out = os.path.join(d, "out")
            rn.build_tree(corpus_dir, out, notes_path=None)
            text = ""
            for dirpath, _, files in os.walk(out):
                for f in files:
                    if "4ACDA0" in f:
                        text = open(os.path.join(dirpath, f)).read()
            self.assertIn("size=96", text)
            self.assertNotIn("__usercall", text)
            self.assertNotIn("@<", text)

    def test_rebuild_is_idempotent(self):
        with tempfile.TemporaryDirectory() as d:
            corpus_dir = self._corpus(os.path.join(d, "kdgame"))
            out = os.path.join(d, "out")
            rn.build_tree(corpus_dir, out, notes_path=None)
            first = {}
            for dirpath, _, files in os.walk(out):
                for f in files:
                    first[f] = open(os.path.join(dirpath, f)).read()
            rn.build_tree(corpus_dir, out, notes_path=None)
            second = {}
            for dirpath, _, files in os.walk(out):
                for f in files:
                    second[f] = open(os.path.join(dirpath, f)).read()
            self.assertEqual(first, second)

    def test_stale_files_from_a_previous_build_are_removed(self):
        with tempfile.TemporaryDirectory() as d:
            corpus_dir = self._corpus(os.path.join(d, "kdgame"))
            out = os.path.join(d, "out")
            os.makedirs(out)
            open(os.path.join(out, "ghost.c"), "w").write("void ghost(void){}\n")
            rn.build_tree(corpus_dir, out, notes_path=None)
            self.assertFalse(os.path.exists(os.path.join(out, "ghost.c")))

    def test_limit_takes_the_first_n_functions_by_address(self):
        with tempfile.TemporaryDirectory() as d:
            corpus_dir = self._corpus(os.path.join(d, "kdgame"))
            out = os.path.join(d, "out")
            n = rn.build_tree(corpus_dir, out, notes_path=None, limit=1)
            self.assertEqual(n, 1)


if __name__ == "__main__":
    unittest.main()
