"""The versions the toolchain images and the CI jobs share (scripts/ci/image_versions.py): `just test-scripts`.

The Rust release lives in rust-toolchain.toml, the one place rustup, the images and the deploy all read it from.
"""

from __future__ import annotations

import contextlib
import io
import json
import os
import shutil
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts" / "ci"))

import image_versions  # noqa: E402

TOOLCHAIN = '[toolchain]\nchannel = "1.100.0"\ncomponents = ["rustfmt", "clippy"]\n'
CARGO = '[package]\nname = "cityloom_editor"\nversion = "0.116.10"\n\n[dependencies]\nwasm-bindgen = "0.2.130"\n'
LOCK = {"packages": {"node_modules/@playwright/test": {"version": "1.65.1"}}}


class ImageVersions(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        (self.root / "crates" / "cityloom_editor").mkdir(parents=True)
        (self.root / "tests" / "e2e").mkdir(parents=True)
        (self.root / "rust-toolchain.toml").write_text(TOOLCHAIN, encoding="utf-8")
        (self.root / "crates" / "cityloom_editor" / "Cargo.toml").write_text(CARGO, encoding="utf-8")
        (self.root / "tests" / "e2e" / "package-lock.json").write_text(json.dumps(LOCK), encoding="utf-8")

    def test_reads_channel(self) -> None:
        self.assertEqual(image_versions.image_versions(self.root)["rust"], "1.100.0")

    def test_reads_wasm_bindgen(self) -> None:
        self.assertEqual(image_versions.image_versions(self.root)["wasm-bindgen"], "0.2.130")

    def test_reads_playwright(self) -> None:
        self.assertEqual(image_versions.image_versions(self.root)["playwright"], "1.65.1")

    def test_missing_channel_fails(self) -> None:
        (self.root / "rust-toolchain.toml").write_text("[toolchain]\ncomponents = []\n", encoding="utf-8")
        with self.assertRaises(SystemExit) as caught:
            image_versions.image_versions(self.root)
        self.assertIn("rust-toolchain.toml", str(caught.exception))

    def test_github_output(self) -> None:
        out = self.root / "github_output"
        with (
            mock.patch.dict(os.environ, {"GITHUB_OUTPUT": str(out)}),
            mock.patch.object(sys, "argv", ["image_versions.py", "--root", str(self.root)]),
            contextlib.redirect_stdout(io.StringIO()) as printed,
        ):
            self.assertEqual(image_versions.main(), 0)
        expected = "rust=1.100.0\nwasm-bindgen=0.2.130\nplaywright=1.65.1\n"
        self.assertEqual(printed.getvalue(), expected)
        self.assertEqual(out.read_text(encoding="utf-8"), expected)


if __name__ == "__main__":
    unittest.main()
