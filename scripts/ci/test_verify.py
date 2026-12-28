#!/usr/bin/env python3
"""The commands `just verify` runs (verify.py). Standard library only."""

from __future__ import annotations

import unittest

import ci_changes
import verify

TIERS = {
    "ui": ["map", "street"],
    "integration": ["sync"],
    "e2e": ["archive", "serve"],
    "archive_also": ["map", "street"],
}


def commands(**selected) -> list[list[str]]:
    return [step.command for step in verify.steps(ci_changes.Selection(tiers=TIERS, **selected))]


class Steps(unittest.TestCase):
    def test_a_spec_is_run_by_the_target_of_its_tier(self):
        self.assertEqual(
            commands(specs=["street"]),
            [["bazel", "test", "--config=erase", "//tests/e2e:ui", "--test_arg=tests/street.spec.ts"]],
        )

    def test_everything_is_every_tier_with_no_spec_named(self):
        self.assertEqual(
            commands(all=True),
            [["bazel", "test", "--config=erase", f"//tests/e2e:{tier}"] for tier in ("ui", "integration", "e2e")],
        )

    def test_only_the_integration_tier_needs_a_database(self):
        steps = verify.steps(ci_changes.Selection(tiers=TIERS, all=True))
        self.assertEqual([step.tier for step in steps if step.database], ["integration"])


if __name__ == "__main__":
    unittest.main()
