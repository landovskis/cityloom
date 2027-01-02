"""The deploy's artifact name and download arguments."""

import contextlib
import io
import json
import unittest
from pathlib import Path
from unittest.mock import patch

import city_data


class CityData(unittest.TestCase):
    def test_invalid_names_never_reach_gh_or_github_output(self):
        for name in ["--help", "tiles\nfound=true", "tiles&per_page=1"]:
            with patch("sys.argv", ["city_data.py", name, "out"]), patch("city_data.gh") as gh:
                with contextlib.redirect_stderr(io.StringIO()), contextlib.redirect_stdout(io.StringIO()) as output:
                    self.assertEqual(city_data.main(), 2)
                gh.assert_not_called()
                self.assertEqual(output.getvalue(), "")

    def test_download_arguments_are_bound_to_their_flags(self):
        run = {"id": 123, "repository_id": 1, "head_repository_id": 1, "head_branch": "main"}
        listing = {"artifacts": [{"workflow_run": run, "expired": False, "created_at": "2026-01-01"}]}
        with patch("city_data.gh", return_value=json.dumps(listing)) as gh:
            self.assertTrue(city_data.restore("owner/project", "tiles-montreal", Path("--output")))
            gh.assert_called_with("run", "download", "123", "--repo=owner/project", "--name=tiles-montreal", "--dir=--output")
