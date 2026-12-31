"""`browser_test`: one tier of the browser tests (tests/e2e/tiers.json) as a test."""

load("@aspect_rules_js//js:defs.bzl", "js_test")

def browser_test(name, tier, size, data = [], env = {}, env_inherit = [], tags = []):
    """The specs of a tier, over the built site and server, in the pinned Chromium.

    `manual`: `bazel test //...` builds no wasm as it ships. `exclusive`: Playwright uses every core itself.

    Args:
        name: The target.
        tier: The tier of tiers.json, a Playwright project of playwright.config.ts.
        size: Bazel's size of the test, which sets its time limit: large, 15 minutes; enormous, 60.
        data: What this tier needs beside the site, the server and what every spec reads.
        env: Its own environment.
        env_inherit: The variables it takes from the caller, beside CI.
        tags: Its own tags.
    """
    js_test(
        name = name,
        size = size,
        tags = ["manual", "exclusive"] + tags,
        entry_point = "bazel-run.mjs",
        args = [tier],
        # the pinned browser is read where Bazel unpacked it
        no_copy_to_bin = [
            "//bazel:chromium_headless_shell",
            "//bazel:chromium_headless_shell_files",
        ],
        data = [
            "package.json",
            "playwright.config.ts",
            "tiers.json",
            ":fixtures",
            ":node_modules/@axe-core/playwright",
            ":node_modules/@playwright/test",
            ":node_modules/pdfjs-dist",
            "//:site",
            "//:version_for_e2e",
            "//bazel:chromium_headless_shell",
            "//bazel:chromium_headless_shell_files",
            "//crates/server/cityloom_api:cityloom_api",
            "//crates/server/cityloom_api:places_folder",
            "//crates/streets/cityloom_streetsmodel:version_for_e2e",
        ] + native.glob(
            [
                "tests/**",
                "fixtures/**",
            ],
            exclude = ["fixtures/generated/**"],
        ) + data,
        env = dict({
            "CITYLOOM_E2E_SITE": "$(rootpath //:site)",
            "CITYLOOM_E2E_SERVER": "$(rootpath //crates/server/cityloom_api:cityloom_api)",
            "CITYLOOM_E2E_CHROMIUM": "$(rootpath //bazel:chromium_headless_shell)",
        }, **env),
        env_inherit = ["CI"] + env_inherit,
    )
