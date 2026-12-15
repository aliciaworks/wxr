#!/usr/bin/env python3
"""Offline regression tests for the Apple declaration checker's own parsing.

The network check answers whether a declaration matches Apple. These tests answer the earlier question: did
the checker read the declarations at all? A moved module and an inherent method mistaken for an extern
function both otherwise reach CI as either a missing file or a declaration with no oracle.
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# Running the file directly puts Tools/, rather than the repository root, first on sys.path.
sys.path.insert(0, str(ROOT))

from Tools import check_apple_sys as apple


class DeclarationTests(unittest.TestCase):
    def test_the_default_module_exists_and_has_the_device_anchor_declaration(self):
        source = ROOT / apple.DEFAULT_SOURCE
        self.assertTrue(source.is_file(), source)
        declarations = apple.declared(source)
        self.assertIn("cp_drawable_set_device_anchor", declarations)
        self.assertNotIn("columns", declarations)

    def test_inherent_methods_are_not_apple_declarations(self):
        text = '''
pub struct Float3x3([f32; 12]);
impl Float3x3 {
    pub fn columns(self) -> [f32; 9] {
        let value = self.0;
        [value[0]; 9]
    }
}
unsafe extern "C-unwind" {
    pub fn cp_drawable_set_device_anchor(drawable: *mut c_void, device_anchor: *mut c_void);
}
'''
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "mod.rs"
            source.write_text(text)
            declarations = apple.declared(source)
        self.assertEqual(set(declarations), {"cp_drawable_set_device_anchor"})
        arguments, returns = declarations["cp_drawable_set_device_anchor"]
        self.assertEqual(len(arguments), 2)
        self.assertEqual(returns, "void")

    def test_an_extern_array_return_keeps_its_whole_type(self):
        text = '''
unsafe extern "C" {
    pub fn ar_example_get_extent(anchor: *const c_void) -> [f32; 3];
}
'''
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "mod.rs"
            source.write_text(text)
            declarations = apple.declared(source)
        self.assertEqual(set(declarations), {"ar_example_get_extent"})


if __name__ == "__main__":
    unittest.main()
