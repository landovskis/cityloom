"""The Bazel build that sits beside Cargo (MODULE.bazel): `just test-scripts`.

What has to be written down twice is held to agree here.
"""

from __future__ import annotations

import re
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


class Versions(unittest.TestCase):
    def test_the_rust_release_is_the_toolchains(self) -> None:
        toolchain = tomllib.loads((ROOT / "rust-toolchain.toml").read_text(encoding="utf-8"))
        module = (ROOT / "MODULE.bazel").read_text(encoding="utf-8")
        self.assertEqual(
            re.findall(r'^RUST = "(.*)"$', module, re.M),
            [toolchain["toolchain"]["channel"]],
            "MODULE.bazel and rust-toolchain.toml name different Rust releases",
        )


if __name__ == "__main__":
    unittest.main()
