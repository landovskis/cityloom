#!/usr/bin/env python3
"""The Bazel commands behind `just e2e` and its siblings (e2e.py). Standard library only."""

from __future__ import annotations

import unittest

import e2e

TIERS = {"ui": ["map", "street"], "integration": ["sync"], "e2e": ["archive"], "archive_also": ["map", "street"]}
TEST = ["bazel", "test", "--config=erase"]


def commands(*args: str, tier: str | None = None) -> list[list[str]]:
    return e2e.commands(list(args), TIERS, tier)


class Commands(unittest.TestCase):
    def test_no_argument_runs_every_tier_in_one_build(self):
        self.assertEqual(commands(), [[*TEST, "--keep_going", "//tests/e2e:ui", "//tests/e2e:integration", "//tests/e2e:e2e"]])

    def test_a_spec_runs_in_its_tier(self):
        self.assertEqual(commands("tests/sync.spec.ts"), [[*TEST, "//tests/e2e:integration", "--test_arg=tests/sync.spec.ts"]])

    def test_a_path_from_the_repository_root_and_a_line_number_are_understood(self):
        self.assertEqual(
            commands("tests/e2e/tests/map.spec.ts:12"), [[*TEST, "//tests/e2e:ui", "--test_arg=tests/map.spec.ts:12"]]
        )

    def test_specs_of_two_tiers_are_two_runs_with_the_options_in_both(self):
        self.assertEqual(
            commands("tests/sync.spec.ts", "--retries=0", "tests/street.spec.ts"),
            [
                [*TEST, "//tests/e2e:ui", "--test_arg=tests/street.spec.ts", "--test_arg=--retries=0"],
                [*TEST, "//tests/e2e:integration", "--test_arg=tests/sync.spec.ts", "--test_arg=--retries=0"],
            ],
        )

    def test_a_filter_with_no_spec_may_match_no_test_of_a_tier(self):
        self.assertEqual(
            commands("--grep=@smoke"),
            [[*TEST, "--keep_going", "//tests/e2e:ui", "//tests/e2e:integration", "//tests/e2e:e2e",
              "--test_arg=--grep=@smoke", "--test_arg=--pass-with-no-tests"]],
        )

    def test_a_named_tier_takes_the_arguments_as_they_are(self):
        self.assertEqual(
            commands("tests/map.spec.ts", tier="e2e"), [[*TEST, "//tests/e2e:e2e", "--test_arg=tests/map.spec.ts"]]
        )

    def test_a_spec_of_no_tier_is_refused(self):
        with self.assertRaises(SystemExit):
            commands("tests/nothing.spec.ts")

    def test_only_a_known_tier_can_select_a_bazel_target(self):
        with self.assertRaises(SystemExit):
            commands(tier="other")

    def test_debug_rejects_an_option_disguised_as_a_spec(self):
        with self.assertRaises(SystemExit):
            e2e.debug("--config=tests/street.spec.ts", TIERS)

    def test_debug_opens_a_window_on_the_specs_tier(self):
        self.assertEqual(
            e2e.debug("tests/street.spec.ts", TIERS),
            ["bazel", "run", "--config=erase", "//tests/e2e:ui", "--", "tests/street.spec.ts", "--headed"],
        )


if __name__ == "__main__":
    unittest.main()
