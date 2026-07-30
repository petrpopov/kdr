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


if __name__ == "__main__":
    unittest.main()
