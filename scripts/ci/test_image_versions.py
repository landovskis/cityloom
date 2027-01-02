"""Tests of image_versions.py: python3 -m unittest discover -s scripts/ci -p 'test_*.py'."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import image_versions

MODULE = 'RUST = "1.2.3"\nWASM_BINDGEN = "0.2.9"\n'
LOCK = '[[package]]\nname = "wasm-bindgen"\nversion = "0.2.9"\n'
PNPM = """lockfileVersion: '9.0'

importers:

  .:
    dependencies:
      maplibre-gl:
        specifier: ^1.0.0
        version: 1.0.0

  tests/e2e:
    devDependencies:
      '@playwright/test':
        specifier: ^4.5.0
        version: 4.5.6

packages:

  '@playwright/test@9.9.9':
    resolution: {integrity: sha512-x}
"""


class Versions(unittest.TestCase):
    def read(self, module: str, lock: str = LOCK, pnpm: str = PNPM) -> dict[str, str]:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            files = {
                "MODULE.bazel": module,
                "third_party/crates_web.lock": lock,
                "pnpm-lock.yaml": pnpm,
            }
            for path, text in files.items():
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).write_text(text, encoding="utf-8")
            return image_versions.image_versions(root)

    def test_the_releases_of_module_bazel(self) -> None:
        self.assertEqual(self.read(MODULE), {"rust": "1.2.3", "wasm-bindgen": "0.2.9", "playwright": "4.5.6"})

    def test_a_missing_line_stops(self) -> None:
        for module in ['RUST = "1.2.3"\n', 'WASM_BINDGEN = "0.2.9"\n']:
            with self.assertRaises(SystemExit):
                self.read(module)

    def test_the_program_and_the_crate_of_wasm_bindgen_are_one_release(self) -> None:
        lock = LOCK.replace("0.2.9", "0.2.10")
        with self.assertRaisesRegex(SystemExit, "0.2.9.*0.2.10"):
            self.read(MODULE, lock)

    def test_no_playwright_in_the_lock_stops(self) -> None:
        pnpm = PNPM.replace("'@playwright/test':", "other:")
        with self.assertRaisesRegex(SystemExit, "@playwright/test.*pnpm-lock.yaml"):
            self.read(MODULE, pnpm=pnpm)

    def test_this_repository_s_files_are_read(self) -> None:
        self.assertEqual(set(image_versions.image_versions(Path(__file__).resolve().parents[2])), {"rust", "wasm-bindgen", "playwright"})


if __name__ == "__main__":
    unittest.main()
