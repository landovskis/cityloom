"""Tests of clippy_report.py: python3 -m unittest discover -s scripts/ci -p 'test_*.py'."""

import json
import unittest

import clippy_report


def diagnostic(code, message="unneeded `return` statement", line=3):
    """A line of rustc's `--error-format=json`."""
    return json.dumps(
        {
            "$message_type": "diagnostic",
            "message": message,
            "code": None if code is None else {"code": code, "explanation": None},
            "level": "warning",
            "spans": [{"file_name": "crates/x/src/lib.rs", "line_start": line, "is_primary": True}],
            "children": [],
        }
    )


class Convert(unittest.TestCase):
    def test_a_clippy_lint_is_wrapped_as_cargo_would(self):
        line = diagnostic("clippy::needless_return")
        converted = clippy_report.convert([line + "\n"], ".")
        self.assertEqual([json.loads(c) for c in converted], [{"manifest_path": ".", "message": json.loads(line)}])

    def test_what_is_not_a_clippy_lint_is_dropped(self):
        lines = [
            diagnostic("unused_variables"),
            diagnostic(None),
            "warning: a line that is not JSON\n",
            '{"$message_type":"artifact","artifact":"x.rmeta","emit":"metadata"}\n',
            "[1, 2]\n",
            "\n",
        ]
        self.assertEqual(clippy_report.convert(lines, "."), [])

    def test_what_two_targets_of_one_crate_both_say_is_written_once(self):
        lines = [
            diagnostic("clippy::needless_return"),
            diagnostic("clippy::needless_return"),
            diagnostic("clippy::needless_return", line=9),
        ]
        self.assertEqual(len(clippy_report.convert(lines, ".")), 2)


class DiagnosticFiles(unittest.TestCase):
    def test_the_diagnostics_of_the_build_are_read_from_its_events(self):
        events = [
            json.dumps({"progress": {}}),
            json.dumps(
                {
                    "namedSetOfFiles": {
                        "files": [
                            {"name": "crates/a/lib.clippy.diagnostics", "uri": "file:///out/a%20b/lib.clippy.diagnostics"},
                            {"name": "crates/a/liba.rmeta", "uri": "file:///out/liba.rmeta"},
                        ]
                    }
                }
            ),
        ]
        self.assertEqual(clippy_report.diagnostic_files(events), ["/out/a b/lib.clippy.diagnostics"])

    def test_a_build_that_made_none_is_an_error(self):
        with self.assertRaises(ValueError):
            clippy_report.diagnostic_files([json.dumps({"progress": {}})])


if __name__ == "__main__":
    unittest.main()
