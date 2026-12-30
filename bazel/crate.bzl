"""How a crate of crates/ is built by Bazel."""

load("@rules_rust//rust:defs.bzl", "rust_binary", "rust_library", "rust_shared_library", "rust_test")
load(":slices.bzl", "EDITOR_CRATES", "UTIL_CRATES", "crate_of_package", "crate_visibility", "editor_package", "target_faults", "unreplaced_plugins")

# A third-party crate that the code names otherwise than its package does: its name in the hubs (package_alias in
# third_party/crates.MODULE.bazel) is the name it is used under.
_RENAMED = ["design_system_cityloom"]

# The editor crates' packages: directly in crates/, or in their group's folder.
_EDITOR_PACKAGES = [editor_package(crate) for crate in EDITOR_CRATES]

# What a test that reads every editor crate's words takes as data.
EDITOR_GUARD_INPUTS = [package + ":guard_inputs" for package in _EDITOR_PACKAGES]

# The guards and the editor's cross-slice tests read every utility source.
UTIL_SOURCES = [editor_package(crate) + ":sources" for crate in UTIL_CRATES] + ["//crates/util/storage:sources"]

# Files of a crate's src/ that only the tests compile (their `mod` lines are under #[cfg(test)]).
_TEST_ONLY = [
    "src/**/tests.rs",
    "src/**/*_guard.rs",
    "src/guard_sources.rs",
    "src/**/fixtures.rs",
    "src/atlas_contract.rs",
    "src/across/**/*.rs",
    # By path, not by name: cityloom_streetmodel_builder's progress/testing.rs is part of its library.
    "src/street/draw/iso/testing.rs",
]

# Files that a library built with its `testing` feature compiles as well (their `mod` lines are under
# #[cfg(any(test, feature = "testing"))]).
_TESTING_FEATURE = [
    "src/contrast.rs",
    "src/testing.rs",
    "src/word_testing.rs",
    "src/sync/testing.rs",
    "src/street/model/fixtures.rs",
    "src/junction/model/fixtures.rs",
    "src/city/model/fixtures.rs",
    "src/restriction/fixtures.rs",
]

def _labels(hub, crates):
    """The targets of the hub's third-party crates."""
    return ["@{}//:{}".format(hub, crate) for crate in crates]

def _aliases(hub, crates):
    """What rustc is told to call those of _RENAMED."""
    return {"@{}//:{}".format(hub, crate): crate for crate in crates if crate in _RENAMED}

def _package_crate():
    """The name of the package's crate."""
    return crate_of_package(native.package_name())

def _check(faults):
    """Fails the package's loading on a break of the rules of slices.bzl."""
    if faults:
        fail("\n".join(["the crate rules (bazel/slices.bzl):"] + faults))

def _crate(name, crate_name, hub, deps, crate_features, crates, proc_macro_crates, version = None):
    """The attributes that a library and a binary of a crate of crates/ share."""
    crate = _package_crate()

    _check(target_faults(name, crate, crate_name, hub, crate_features, deps, crates = crates + proc_macro_crates))

    return {
        "name": name,
        "aliases": _aliases(hub, crates + proc_macro_crates),
        "crate_features": crate_features,
        "crate_name": crate_name,
        "edition": "2024",
        "proc_macro_deps": _labels(hub, proc_macro_crates),
        "rustc_env": {"CARGO_MANIFEST_DIR": native.package_name()},
        # CARGO_PKG_VERSION; rules_rust's own default when None.
        "version": version,
        "visibility": crate_visibility(crate, name),
        "testonly": "testing" in crate_features,
        "deps": _labels(hub, crates) + deps,
    }

def cityloom_library_variant(
        name,
        crate_name,
        hub,
        deps = [],
        crates = [],
        proc_macro_crates = [],
        crate_features = [],
        compile_data = [],
        cdylib = False,
        version = None,
        srcs = None,
        crate_root = None):
    """One target of a crate of crates/, without its tests: its `server` or `testing` library. cityloom_library
    declares `lib` and `web`.

    Args:
        name: The target. `web` is the one built for the browser, and only for it.
        crate_name: The crate's name.
        hub: The repository its third-party crates come from, a hub of third_party/crates.MODULE.bazel.
        deps: The crates of crates/ it depends on.
        crates: The third-party crates it depends on, by their names in the hub.
        proc_macro_crates: Those of them that are macros.
        crate_features: Its own features.
        compile_data: What it reads at compile time from outside its src/.
        cdylib: Whether it is linked into a module of its own, as wasm-bindgen reads it, which no crate can depend on.
        version: The CARGO_PKG_VERSION its code is compiled with: the editor's alone has one, the product's.
        srcs: Its sources, where they are not the package's own: a generated crate's.
        crate_root: The library's entry point when the package has more than one.
    """
    # What the editor's guards read of every crate of crates/ (editor/cityloom_editor/src/guard_sources.rs): its
    # BUILD.bazel, which makes it a crate, and whether it has words of its own.
    if name == "lib":
        native.filegroup(
            name = "guard_inputs",
            srcs = ["BUILD.bazel"] + native.glob(["src/*/i18n/**"], allow_empty = True),
            # The tests of every editor crate read the words too.
            visibility = [package + ":__pkg__" for package in _EDITOR_PACKAGES],
        )

    # A file of _TESTING_FEATURE may match a pattern of _TEST_ONLY (a fixtures.rs): it is added back.
    if srcs == None:
        srcs = native.glob(["src/**/*.rs"], exclude = _TEST_ONLY + _TESTING_FEATURE)
        if "testing" in crate_features:
            srcs = srcs + native.glob(_TESTING_FEATURE, allow_empty = True)
    rule = rust_shared_library if cdylib else rust_library
    rule(
        srcs = srcs,
        crate_root = crate_root,
        # What the sources include_str!: translations and the like. Not the notes.
        compile_data = compile_data + native.glob(
            ["src/**"],
            allow_empty = True,
            exclude = [
                "src/**/*.md",
                "src/**/*.rs",
            ],
        ),
        target_compatible_with = ["@platforms//cpu:wasm32"] if hub == "crates_web" else [],
        **_crate(name, crate_name, hub, deps, crate_features, crates, proc_macro_crates, version)
    )

def cityloom_library(
        crate_name,
        deps = [],
        crates = [],
        proc_macro_crates = [],
        crate_features = [],
        compile_data = [],
        version = None,
        web = True,
        web_crates = None,
        web_cdylib = False,
        srcs = None):
    """A crate of crates/, without its tests: `lib`, built for any platform, and `web`, built for wasm32 only.

    Args:
        crate_name: The crate's name.
        deps: The `lib` targets of the crates of crates/ it depends on. `web` takes their `web` targets.
        crates: The third-party crates it depends on, by their names in the hubs.
        proc_macro_crates: Those of them that are macros.
        crate_features: Its own features.
        compile_data: What it reads at compile time from outside its src/.
        version: The CARGO_PKG_VERSION its code is compiled with: the editor's alone has one, the product's.
        web: Whether it has a `web` target. The server's crates have none.
        web_crates: The third-party crates of `web`, where they are not `crates`.
        web_cdylib: Whether `web` is linked into a module of its own, as wasm-bindgen reads it.
        srcs: Its sources, where they are not the package's own: a generated crate's.
    """
    shared = {
        "srcs": srcs,
        "crate_name": crate_name,
        "proc_macro_crates": proc_macro_crates,
        "crate_features": crate_features,
        "compile_data": compile_data,
        "version": version,
    }
    cityloom_library_variant(name = "lib", hub = "crates", deps = deps, crates = crates, **shared)
    if not web:
        return
    _check(["{}: cityloom_library takes `lib` or `model` targets, not {}".format(crate_name, dep) for dep in deps if not dep.endswith(":lib") and not dep.endswith(":model")])
    cityloom_library_variant(
        name = "web",
        hub = "crates_web",
        deps = [dep.removesuffix(":lib") + ":web" if dep.endswith(":lib") else dep + "_web" for dep in deps],
        crates = crates if web_crates == None else web_crates,
        cdylib = web_cdylib,
        **shared
    )

def cityloom_binary(name, crate_name, hub, deps, crates = [], proc_macro_crates = [], crate_features = []):
    """The program of a crate of crates/: its src/main.rs.

    Args:
        name: The target, and the file it makes.
        crate_name: The crate's name.
        hub: The repository its third-party crates come from, a hub of third_party/crates.MODULE.bazel.
        deps: The crates of crates/ it uses, its own library among them.
        crates: The third-party crates it depends on, by their names in the hub.
        proc_macro_crates: Those of them that are macros.
        crate_features: Its own features.
    """
    rust_binary(
        srcs = ["src/main.rs"],
        **_crate(name, crate_name, hub, deps, crate_features, crates, proc_macro_crates)
    )

def _list(value):
    # existing_rule gives a list back as a tuple, which a list cannot be added to. A select() stays as it is.
    return value if type(value) == "select" else list(value)

def _test_aliases(library, dev_crates):
    """The library's renamed crates and those of the dev-dependencies, of the hub `crates`."""
    aliases = dict(library["aliases"])
    aliases.update(_aliases("crates", dev_crates))
    return aliases

def _test(
        lib,
        crate_name,
        compile_data,
        deps,
        dev_crates = [],
        dev_proc_macro_crates = [],
        rustc_env = {},
        replaced = {},
        **kwargs):
    """A test compiled as its library is, with the dev-dependencies as well.

    Args:
        lib: The library tested, declared above in the same package, from the hub `crates`.
        crate_name: The test's crate's name, or None for the library's.
        compile_data: What only the test reads at compile time.
        deps: What it depends on beside the library's dependencies and the dev-dependencies.
        dev_crates: The third-party crates only the tests depend on, by their names in the hub `crates`.
        dev_proc_macro_crates: Those of them that are macros.
        rustc_env: What rustc is told beside what the library's is.
        replaced: Dependencies of the library that the test takes another target for: label to label.
        **kwargs: The attributes of rust_test.
    """
    library = native.existing_rule(lib.removeprefix(":"))
    if not library:
        fail("{} is not a library of this package declared before its tests".format(lib))
    _check(unreplaced_plugins(list(library["deps"]) + deps, replaced))
    rust_test(
        aliases = _test_aliases(library, dev_crates + dev_proc_macro_crates),
        compile_data = _list(library["compile_data"]) + compile_data,
        crate_features = _list(library["crate_features"]),
        crate_name = crate_name or library["crate_name"],
        edition = library["edition"],
        proc_macro_deps = _list(library["proc_macro_deps"]) + _labels("crates", dev_proc_macro_crates),
        # CARGO_MANIFEST_DIR.
        rustc_env = dict(library["rustc_env"], **rustc_env),
        version = library["version"],
        deps = [replaced.get(str(dep), dep) for dep in _list(library["deps"])] + _labels("crates", dev_crates) + deps,
        **kwargs
    )

def cityloom_example(name, lib, root, deps = [], dev_crates = [], dev_proc_macro_crates = []):
    """An example of a package as a program, to `bazel run`: compiled as the tests are, with the dev-dependencies.

    Args:
        name: The target. Not the example's own name, which its tests have.
        lib: The package's library, one of this package from the hub `crates`.
        root: The example's main.rs. Its sources are the .rs files of that folder.
        deps: The crates of crates/ it depends on beside the library's.
        dev_crates: The third-party crates only the tests and examples depend on, by their names in the hub `crates`.
        dev_proc_macro_crates: Those of them that are macros.
    """
    library = native.existing_rule(lib.removeprefix(":"))
    rust_binary(
        name = name,
        # The dev-dependencies are what tests may use, and so is this.
        testonly = True,
        srcs = native.glob([root.rsplit("/", 1)[0] + "/**/*.rs"]),
        aliases = _test_aliases(library, dev_crates + dev_proc_macro_crates),
        crate_features = _list(library["crate_features"]),
        crate_root = root,
        edition = library["edition"],
        proc_macro_deps = _list(library["proc_macro_deps"]) + _labels("crates", dev_proc_macro_crates),
        rustc_env = library["rustc_env"],
        version = library["version"],
        deps = [lib] + _list(library["deps"]) + _labels("crates", dev_crates) + deps,
    )

def cityloom_unit_test(
        name,
        lib,
        data = [],
        compile_data = [],
        deps = [],
        dev_crates = [],
        dev_proc_macro_crates = [],
        replaced = {},
        env_inherit = [],
        size = "small",
        srcs = None):
    """The tests in a library's own sources.

    Not rust_test's `crate`: it takes no sources beside the library's, and the library leaves the test-only files out.

    Args:
        name: The target: `unit`, in every crate.
        lib: The library tested, one of this package from the hub `crates`.
        srcs: The library and test sources when a package holds more than one library.
        data: What the tests read at run time.
        compile_data: What only the tests read at compile time.
        deps: The crates of crates/ only the tests depend on.
        dev_crates: The third-party crates only the tests depend on, by their names in the hub `crates`.
        dev_proc_macro_crates: Those of them that are macros.
        replaced: The library's dependencies that the tests take with their `testing` feature: label to label.
        env_inherit: The caller's environment variables the tests see.
        size: Bazel's size of the test, which sets its time limit: small, 1 minute; medium, 5; large, 15. A test
            whose slowest run in CI passes 20 seconds is medium.
    """
    _test(
        lib,
        name = name,
        size = size,
        srcs = native.glob(["src/**/*.rs"]) if srcs == None else srcs,
        compile_data = compile_data,
        crate_name = None,
        crate_root = native.existing_rule(lib.removeprefix(":")).get("crate_root") or "src/lib.rs",
        data = data,
        deps = deps,
        dev_crates = dev_crates,
        dev_proc_macro_crates = dev_proc_macro_crates,
        replaced = replaced,
        env_inherit = env_inherit,
    )

def cityloom_main_test(name, lib, dev_crates = [], dev_proc_macro_crates = [], size = "small"):
    """The tests in src/main.rs, a test binary apart from the library's.

    Args:
        name: The target: `unit_main`, in every crate that has one.
        lib: The package's library, one of this package from the hub `crates`. The program's name is the library's.
        dev_crates: The third-party crates only the tests depend on, by their names in the hub `crates`.
        dev_proc_macro_crates: Those of them that are macros.
        size: Bazel's size of the test, which sets its time limit: small, 1 minute; medium, 5; large, 15. A test
            whose slowest run in CI passes 20 seconds is medium.
    """
    _test(
        lib,
        name = name,
        size = size,
        srcs = ["src/main.rs"],
        compile_data = [],
        crate_name = None,
        crate_root = "src/main.rs",
        deps = [lib],
        dev_crates = dev_crates,
        dev_proc_macro_crates = dev_proc_macro_crates,
    )

def cityloom_integration_tests(
        lib,
        data = [],
        compile_data = [],
        deps = [],
        dev_crates = [],
        dev_proc_macro_crates = [],
        env_inherit = [],
        shared = [],
        roots = {},
        binaries = [],
        size = "small",
        sizes = {},
        tags = [],
        untagged = []):
    """The tests of a package's tests/ folder, a target for each.

    Every tests/*.rs is a test, named after the file: a new one needs no edit here. A test that is a folder,
    tests/<name>/main.rs, is named in `roots`, and the package does not load until it is. So is an example that has
    tests to run.

    Args:
        lib: The library tested, one of this package from the hub `crates`.
        data: What the tests read at run time.
        compile_data: What they read at compile time.
        deps: The crates of crates/ only the tests depend on.
        dev_crates: The third-party crates only the tests depend on, by their names in the hub `crates`.
        dev_proc_macro_crates: Those of them that are macros.
        env_inherit: The caller's environment variables the tests see.
        shared: The sources every test has beside its own, such as tests/support/mod.rs.
        roots: Each test that is a folder, or an example with tests: its name to its root file. Its sources are the
            folder's .rs files.
        binaries: The package's programs, cityloom_binary targets such as ":name". Every test can run them:
            env!("CARGO_BIN_EXE_name") is the program's path. The path is relative to the workspace's
            folder among the runfiles, so it breaks for a test that changes its working folder.
        size: Bazel's size of each test, which sets its time limit (see cityloom_unit_test).
        sizes: The size of each test that differs from `size`: its name to its size.
        tags: Bazel's tags of each test that `untagged` does not name, so that a new test gets them.
        untagged: The tests that go without `tags`.
    """
    for main in native.glob(["tests/*/main.rs"], allow_empty = True):
        if main not in roots.values():
            fail("{}/{} is a test that no target runs: name it in `roots`".format(native.package_name(), main))

    # Each test's name to its root file and the sources of its own.
    tests = {
        source.removeprefix("tests/").removesuffix(".rs"): (source, [source])
        for source in native.glob(["tests/*.rs"], allow_empty = True)
    }
    for name, root in roots.items():
        if name in tests:
            fail("{}: `roots` names {}, which would replace the test {}".format(native.package_name(), name, tests[name][0]))
        tests[name] = (root, native.glob([root.rsplit("/", 1)[0] + "/**/*.rs"]))

    for name in sizes:
        if name not in tests:
            fail("{}: `sizes` names {}, which is not a test".format(native.package_name(), name))

    for name in untagged:
        if name not in tests:
            fail("{}: `untagged` names {}, which is not a test".format(native.package_name(), name))

    for binary in binaries:
        if not binary.startswith(":"):
            fail('{}: `binaries` takes targets of this package, such as ":name", not {}'.format(native.package_name(), binary))

    # Relative to the workspace's folder among the runfiles, where a test starts.
    programs = {
        "CARGO_BIN_EXE_" + binary.removeprefix(":"): "$(rootpath {})".format(binary)
        for binary in binaries
    }

    for name, (root, sources) in tests.items():
        _test(
            lib,
            name = name,
            size = sizes.get(name, size),
            srcs = sources + shared,
            compile_data = compile_data,
            crate_name = name,
            crate_root = root,
            data = data + binaries,
            deps = [lib] + deps,
            dev_crates = dev_crates,
            dev_proc_macro_crates = dev_proc_macro_crates,
            env_inherit = env_inherit,
            rustc_env = programs,
            tags = [] if name in untagged else tags,
        )
