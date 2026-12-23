"""How a crate of crates/ is built by Bazel."""

load("@crates//:defs.bzl", crates_aliases = "aliases", crates_deps = "all_crate_deps")
load("@crates_server//:defs.bzl", server_aliases = "aliases", server_deps = "all_crate_deps")
load("@crates_web//:defs.bzl", web_aliases = "aliases", web_deps = "all_crate_deps")
load("@rules_rust//cargo:defs.bzl", "cargo_toml_env_vars")
load("@rules_rust//rust:defs.bzl", "rust_binary", "rust_library")

# Each hub of MODULE.bazel: the functions that list its crates.
_HUBS = {
    "crates": struct(aliases = crates_aliases, all_crate_deps = crates_deps),
    "crates_server": struct(aliases = server_aliases, all_crate_deps = server_deps),
    "crates_web": struct(aliases = web_aliases, all_crate_deps = web_deps),
}

# Files of a crate's src/ that only `cargo test` compiles (their `mod` lines are under #[cfg(test)]).
_TEST_ONLY = [
    "src/**/tests.rs",
    "src/**/*_guard.rs",
    "src/**/fixtures.rs",
    "src/atlas_contract.rs",
    "src/shared/contrast.rs",
    # By path, not by name: citymodel_builder's progress/testing.rs is part of its library.
    "src/shared/testing.rs",
    "src/street/view/iso/testing.rs",
    "src/testing.rs",
]

def _crate(name, crate_name, hub, deps, crate_features):
    """The attributes that a library and a binary of a crate of crates/ share."""
    third_party = _HUBS[hub]

    # CARGO_PKG_VERSION and the rest of what Cargo tells rustc about the package, so that the version is written once.
    env_vars = name + "_cargo_env"
    cargo_toml_env_vars(
        name = env_vars,
        src = "Cargo.toml",
    )

    return {
        "name": name,
        "aliases": third_party.aliases(package_name = native.package_name()),
        "crate_features": crate_features,
        "crate_name": crate_name,
        "edition": "2024",
        "proc_macro_deps": third_party.all_crate_deps(proc_macro = True, package_name = native.package_name()),
        "rustc_env": {
            "CARGO_MANIFEST_DIR": native.package_name(),
            "CARGO_MANIFEST_PATH": native.package_name() + "/Cargo.toml",
        },
        "rustc_env_files": [":" + env_vars],
        "visibility": ["//visibility:public"],
        "deps": third_party.all_crate_deps(normal = True, package_name = native.package_name()) + deps,
    }

def cityloom_library(name, crate_name, hub, deps = [], crate_features = [], compile_data = []):
    """A crate of crates/ as Cargo builds it without its tests.

    Args:
        name: The target. `web` is the one built for the browser, and only for it.
        crate_name: The crate's name.
        hub: The repository its third-party crates come from, one of _HUBS.
        deps: The crates of crates/ it depends on.
        crate_features: Its own features.
        compile_data: What it reads at compile time from outside its src/.
    """
    rust_library(
        srcs = native.glob(["src/**/*.rs"], exclude = _TEST_ONLY),
        # What the sources include_str!: translations and the like. Not the notes.
        compile_data = compile_data + native.glob(
            ["src/**"],
            allow_empty = True,
            exclude = [
                "src/**/*.md",
                "src/**/*.rs",
            ],
        ),
        target_compatible_with = ["@platforms//cpu:wasm32"] if name == "web" else [],
        **_crate(name, crate_name, hub, deps, crate_features)
    )

def cityloom_binary(name, crate_name, hub, deps, crate_features = []):
    """The program of a crate of crates/: its src/main.rs.

    Args:
        name: The target, and the file it makes.
        crate_name: The crate's name.
        hub: The repository its third-party crates come from, one of _HUBS.
        deps: The crates of crates/ it uses, its own library among them.
        crate_features: Its own features.
    """
    rust_binary(
        srcs = ["src/main.rs"],
        **_crate(name, crate_name, hub, deps, crate_features)
    )
