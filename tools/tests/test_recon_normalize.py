"""Tests for tools/recon_normalize.py -- Hex-Rays pseudocode -> valid C."""
import os
import sys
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


if __name__ == "__main__":
    unittest.main()
