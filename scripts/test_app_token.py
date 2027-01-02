"""Tests of app_token.py: python3 -m unittest discover -s scripts -p 'test_*.py'."""

from __future__ import annotations

import json
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import app_token


class Token(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.key = self.root / "key.pem"
        subprocess.run(["openssl", "genrsa", "-out", str(self.key), "2048"], check=True, capture_output=True)

    def app(self, value: object) -> None:
        (self.root / ".github").mkdir(exist_ok=True)
        (self.root / ".github" / "issue-flow.json").write_text(json.dumps({"app": value}), encoding="utf-8")

    def test_the_app_s_token_is_asked_for_its_installation(self) -> None:
        self.app({"id": 1, "installationId": 2, "privateKeyPath": str(self.key)})
        asked: list[str] = []

        def post(url: str, headers: dict[str, str]) -> tuple[int, str]:
            asked.append(url)
            return 201, '{"token": "t"}'

        self.assertEqual(app_token.installation_token(app_token.load_app(self.root), post), "t")
        self.assertEqual(asked, ["https://api.github.com/app/installations/2/access_tokens"])

    def test_missing_openssl_is_reported_separately(self) -> None:
        key = str(self.key)
        with patch.dict("os.environ", {"PATH": ""}):
            with self.assertRaisesRegex(app_token.ConfigError, "OpenSSL"):
                app_token.app_jwt(1, key)

    def test_a_missing_key_and_a_bad_key_have_the_same_error(self) -> None:
        errors = []
        for name in ["missing.pem", "bad.pem"]:
            path = self.root / name
            if name == "bad.pem":
                path.write_text("invalid")
            key = str(path)
            with self.assertRaises(app_token.ConfigError) as error:
                app_token.app_jwt(1, key)
            errors.append(str(error.exception))
        self.assertEqual(errors[0], errors[1])

    def test_every_problem_with_the_app_s_settings_is_listed(self) -> None:
        self.app({"id": True, "privateKeyPath": "key.pem"})
        with self.assertRaises(app_token.ConfigError) as raised:
            app_token.load_app(self.root)
        self.assertEqual(len(raised.exception.problems), 3)


if __name__ == "__main__":
    unittest.main()
