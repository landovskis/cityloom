"""Tests of clippy_report.py: python3 -m unittest discover -s scripts/ci -p 'test_*.py'."""

import contextlib
import io
import json
import tempfile
import unittest
from pathlib import Path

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
    def test_a_clippy_lint_is_wrapped_as_sonar_reads_it(self):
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

    def test_each_file_is_listed_once_in_order(self):
        def named(*names):
            return json.dumps({"namedSetOfFiles": {"files": [{"name": n, "uri": "file:///out/" + n} for n in names]}})

        events = [named("b.clippy.diagnostics"), named("a.clippy.diagnostics", "b.clippy.diagnostics")]
        self.assertEqual(clippy_report.diagnostic_files(events), ["/out/a.clippy.diagnostics", "/out/b.clippy.diagnostics"])

    def test_a_build_that_made_none_is_an_error(self):
        events = [json.dumps({"progress": {}})]
        with self.assertRaises(ValueError):
            clippy_report.diagnostic_files(events)


class Main(unittest.TestCase):
    def test_the_report_of_a_build_is_printed(self):
        with tempfile.TemporaryDirectory() as folder:
            diagnostics = Path(folder) / "lib.clippy.diagnostics"
            diagnostics.write_text(diagnostic("clippy::needless_return") + "\n")
            events = Path(folder) / "events.json"
            events.write_text(json.dumps({"namedSetOfFiles": {"files": [{"name": diagnostics.name, "uri": diagnostics.as_uri()}]}}) + "\n")
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(clippy_report.main([str(events)]), 0)
        self.assertEqual(json.loads(out.getvalue())["manifest_path"], ".")

    def test_events_cannot_redirect_diagnostics_to_an_unrelated_file(self):
        with tempfile.TemporaryDirectory() as folder:
            events = Path(folder) / "events.json"
            file = {"name": "lib.clippy.diagnostics", "uri": events.as_uri()}
            events.write_text(json.dumps({"namedSetOfFiles": {"files": [file]}}))
            args = [str(events)]
            with self.assertRaises(ValueError):
                clippy_report.main(args)

    def test_a_diagnostics_suffix_does_not_authorize_an_unrelated_directory(self):
        with tempfile.TemporaryDirectory() as folder, tempfile.TemporaryDirectory() as other:
            diagnostics = Path(other) / "lib.clippy.diagnostics"
            diagnostics.touch()
            events = Path(folder) / "events.json"
            file = {"name": diagnostics.name, "uri": diagnostics.as_uri()}
            events.write_text(json.dumps({"namedSetOfFiles": {"files": [file]}}))
            args = [str(events)]
            with self.assertRaises(ValueError):
                clippy_report.main(args)

    def test_without_the_events_it_says_how_to_run_it(self):
        with contextlib.redirect_stderr(io.StringIO()) as error:
            self.assertEqual(clippy_report.main([]), 2)
        self.assertIn("clippy_report.py", error.getvalue())


if __name__ == "__main__":
    unittest.main()
