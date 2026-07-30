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

    def test_header_is_one_block_comment(self):
        # MEASURED on the real indexer: a BLOCK comment above a definition lands
        # in Function.docstring whole, while a run of `//` lines contributes
        # only its LAST line -- and a `//` line placed after a block comment
        # wins outright, throwing the block away. So the header has to be one
        # `/* ... */` and nothing else.
        h = self._header()
        self.assertTrue(h.startswith("/*"), f"does not open a block: {h[:20]!r}")
        self.assertTrue(h.rstrip().endswith("*/"), f"does not close: {h[-20:]!r}")
        self.assertNotIn("//", h)

    def test_header_body_never_closes_the_comment_early(self):
        # An annotation body is free text and may contain `*/`. Left as is it
        # would end the header mid-way, dropping everything after it out of the
        # docstring and spilling raw text into the C source.
        h = self._header(notes=[{
            "title": "uses /* and */ markers",
            "body": "the loop ends at */ in the original listing",
            "tags": [], "status": "partial", "by": "a", "date": "2026-07-30",
        }])
        self.assertEqual(h.count("*/"), 1, "the comment closes more than once")
        self.assertTrue(h.rstrip().endswith("*/"))
        self.assertIn("* /", h)                     # escaped, not deleted
        self.assertIn("in the original listing", h)  # and nothing was lost

    def test_everything_lives_inside_the_single_comment(self):
        h = self._header(notes=[{
            "title": "gamma ramp builder", "body": "exponent is 1/gamma",
            "tags": ["gamma"], "status": "understood",
            "by": "handoff", "date": "2026-07-30",
        }])
        inner = h[h.index("/*") + 2:h.rindex("*/")]
        for probe in ("0x4ACDA0", "size=96", "callers:", "system.cfg",
                      "KNOWN: gamma ramp builder", "exponent is 1/gamma"):
            self.assertIn(probe, inner, f"{probe!r} is outside the comment")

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

    def test_knowledge_comes_before_the_call_graph(self):
        # MEASURED: the stored docstring is truncated at ~500 characters, and a
        # function with many callers/callees/strings overruns that easily. With
        # the marker last, 443 of 10041 functions lost it. The knowledge is the
        # thing the index exists to answer questions about, so it goes first.
        h = self._header(callees=[(f"0x{i:06X}", f"sub_{i:06X}") for i in range(24)],
                         strings=[f"string number {i}" for i in range(12)])
        self.assertLess(h.index("UNANNOTATED"), h.index("callers:"))
        annotated = self._header(
            callees=[(f"0x{i:06X}", f"sub_{i:06X}") for i in range(24)],
            notes=[{"title": "gamma ramp builder", "body": "exponent is 1/gamma",
                    "tags": ["gamma"], "status": "understood",
                    "by": "handoff", "date": "2026-07-30"}])
        self.assertLess(annotated.index("KNOWN:"), annotated.index("callers:"))
        self.assertLess(annotated.index("exponent is 1/gamma"),
                        annotated.index("callers:"))

    def test_unannotated_function_says_so_explicitly(self):
        # An agent must be able to ask "what is still unexplored" -- silence is
        # ambiguous, an explicit marker is searchable.
        self.assertIn("UNANNOTATED", self._header())

    def test_multiline_annotation_body_stays_commented(self):
        h = self._header(notes=[{
            "title": "t", "body": "line one\nline two", "tags": [],
            "status": "partial", "by": "a", "date": "2026-07-30",
        }])
        self.assertEqual(h.count("/*"), 1)
        self.assertEqual(h.count("*/"), 1)
        self.assertIn("line one", h)
        self.assertIn("line two", h)


class TestRenderFunction(unittest.TestCase):
    def test_body_is_normalized_and_header_prepended(self):
        body = "int __usercall sub_4ACDA0@<eax>(int a1@<edi>)\n{\n  return a1;\n}\n"
        out = rn.render_function(header="/* H */\n", body=body)
        self.assertTrue(out.startswith("/* H */\n"))
        self.assertNotIn("__usercall", out)
        self.assertNotIn("@<", out)

    def test_the_corpus_banner_line_is_dropped(self):
        # Every decompiled body in the corpus opens with its own `// <name> @
        # <ea>` line. Left in place it sits BETWEEN the header and the
        # definition, and -- being the nearest comment -- it becomes the whole
        # docstring, hiding the metadata and the annotations behind it.
        body = ("// sub_4ACDA0 @ 0x4ACDA0\n"
                "int sub_4ACDA0(int a1)\n{\n  return a1;\n}\n")
        out = rn.render_function(header="/* H */\n", body=body)
        self.assertNotIn("// sub_4ACDA0 @ 0x4ACDA0", out)
        self.assertIn("int sub_4ACDA0(int a1)", out)
        # and the header is now the last comment before the definition
        self.assertTrue(out.startswith("/* H */\nint sub_4ACDA0"))

    def test_a_hex_rays_remark_moves_into_the_header_block(self):
        # 239 corpus bodies carry a second leading `//` line -- `// attributes:
        # thunk`, `// local variable allocation has failed`. One is enough to
        # discard the header, so it cannot simply be left in place; and it is
        # worth keeping, so it cannot simply be deleted.
        body = ("// sub_1 @ 0x1\n"
                "// attributes: thunk\n"
                "int sub_1(int a1)\n{\n  return a1;\n}\n")
        out = rn.render_function(header="/*\n * H\n */\n", body=body)
        self.assertEqual(out.count("//"), 0)
        self.assertIn("attributes: thunk", out)
        self.assertEqual(out.count("*/"), 1)
        head, _, rest = out.partition("*/\n")
        self.assertIn("attributes: thunk", head)   # inside the block
        self.assertTrue(rest.startswith("int sub_1("))  # nothing left between

    def test_a_body_without_a_banner_is_untouched(self):
        body = "int sub_1(int a1)\n{\n  // sub_1 @ 0x1 mentioned inside\n  return a1;\n}\n"
        out = rn.render_function(header="/* H */\n", body=body)
        self.assertEqual(out, "/* H */\n" + body)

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


class TestVtableEmission(unittest.TestCase):
    ROWS = [
        ("GameScreen", "0x6857A4", 0, "0x461C70", "sub_461C70"),
        ("GameScreen", "0x6857A4", 1, "0x461D00", "sub_461D00"),
        ("GameScreen::MessageWindow", "0x685854", 0, "0x462000", "sub_462000"),
    ]

    def test_one_file_per_class(self):
        with tempfile.TemporaryDirectory() as d:
            n = rn.write_vtable_files(self.ROWS, d)
            self.assertEqual(n, 2)
            produced = sorted(os.listdir(d))
            self.assertEqual(len(produced), 2)

    def test_file_is_valid_c_with_a_pointer_per_slot(self):
        with tempfile.TemporaryDirectory() as d:
            rn.write_vtable_files(self.ROWS, d)
            text = ""
            for f in os.listdir(d):
                if "MessageWindow" not in f and "GameScreen" in f:
                    with open(os.path.join(d, f)) as fh:
                        text = fh.read()
            self.assertIn("void sub_461C70(void);", text)   # forward declaration
            self.assertIn("sub_461C70,", text)              # slot 0 initialiser
            self.assertIn("slot 0", text)                   # slot index is greppable
            self.assertIn("0x6857A4", text)                 # vtable address
            self.assertTrue(text.count("{") == text.count("}"))

    def test_nested_class_name_is_sanitized_into_a_filename(self):
        with tempfile.TemporaryDirectory() as d:
            rn.write_vtable_files(self.ROWS, d)
            names = os.listdir(d)
            self.assertTrue(any("MessageWindow" in n for n in names))
            self.assertTrue(all(":" not in n for n in names))

    def test_a_function_filling_two_slots_is_declared_once(self):
        # REAL case: GameScreen slots 29 and 30 both point at sub_630B80. A
        # repeated forward declaration is legal C, but a repeated DEFINITION
        # would not be -- and the indexer is what has to stay happy here.
        rows = [
            ("GameScreen", "0x6857A4", 29, "0x630B80", "sub_630B80"),
            ("GameScreen", "0x6857A4", 30, "0x630B80", "sub_630B80"),
        ]
        with tempfile.TemporaryDirectory() as d:
            rn.write_vtable_files(rows, d)
            with open(os.path.join(d, os.listdir(d)[0])) as fh:
                text = fh.read()
            self.assertEqual(text.count("void sub_630B80(void);"), 1)
            self.assertEqual(text.count("sub_630B80,"), 2)  # both slots kept

    def test_slots_are_emitted_in_index_order_even_if_the_rows_are_not(self):
        # Slot ORDER is the whole point: "who implements slot N" is answered by
        # counting initialisers, so a shuffled input must not shift the answer.
        rows = [
            ("C", "0x1000", 2, "0x30", "sub_30"),
            ("C", "0x1000", 0, "0x10", "sub_10"),
            ("C", "0x1000", 1, "0x20", "sub_20"),
        ]
        with tempfile.TemporaryDirectory() as d:
            rn.write_vtable_files(rows, d)
            with open(os.path.join(d, os.listdir(d)[0])) as fh:
                text = fh.read()
            self.assertLess(text.index("slot 0"), text.index("slot 1"))
            self.assertLess(text.index("slot 1"), text.index("slot 2"))

    def test_slot_index_arrives_as_a_string_from_the_tsv(self):
        # build_tree feeds rows straight out of vtables.tsv, where every field
        # is text; sorting those as strings would put slot 10 before slot 2.
        rows = [("C", "0x1000", str(i), f"0x{i:X}0", f"sub_{i}") for i in range(12)]
        with tempfile.TemporaryDirectory() as d:
            rn.write_vtable_files(rows, d)
            with open(os.path.join(d, os.listdir(d)[0])) as fh:
                text = fh.read()
            self.assertLess(text.index("slot 2 "), text.index("slot 10 "))

    def test_two_vtables_of_one_class_do_not_overwrite_each_other(self):
        # MEASURED on kdgame: 92 class names own more than one vftable, because
        # multiple inheritance emits one per base. Keying the filename on the
        # name alone would drop 125 tables on the floor without a word.
        rows = [
            ("Widget", "0x1000", 0, "0x10", "sub_10"),
            ("Widget", "0x2000", 0, "0x20", "sub_20"),
        ]
        with tempfile.TemporaryDirectory() as d:
            n = rn.write_vtable_files(rows, d)
            self.assertEqual(n, 2)
            self.assertEqual(len(os.listdir(d)), 2)
            bodies = []
            for f in os.listdir(d):
                with open(os.path.join(d, f)) as fh:
                    bodies.append(fh.read())
            self.assertTrue(any("0x1000" in b for b in bodies))
            self.assertTrue(any("0x2000" in b for b in bodies))

    def test_build_tree_emits_vtables_when_the_corpus_has_them(self):
        with tempfile.TemporaryDirectory() as d:
            corpus_dir = TestBuildTree._corpus(self, os.path.join(d, "kdgame"))
            with open(os.path.join(corpus_dir, "vtables.tsv"), "w") as fh:
                fh.write("GameScreen\t0x6857A4\t0\t0x461C70\tsub_461C70\n")
            out = os.path.join(d, "out")
            rn.build_tree(corpus_dir, out, notes_path=None)
            produced = os.listdir(os.path.join(out, "_vtables"))
            self.assertEqual(len(produced), 1)
            self.assertIn("GameScreen", produced[0])


if __name__ == "__main__":
    unittest.main()
