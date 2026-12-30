"""Tests of slices.bzl."""

load("@bazel_skylib//lib:partial.bzl", "partial")
load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load(":slices.bzl", "CORE_STILL_USES", "DEPENDS", "EDITOR_CRATES", "ORDER", "PLUGINS", "editor_faults", "target_faults")

def _lib(slice, target = "lib"):
    return "//crates/cityloom_{}:{}".format(slice, target)

def _listed(of, on):
    return {of: {on: "a reason"}}

# The editor's crates with a model crate for the kernel and each slice.
_EDITORS = EDITOR_CRATES + ["cityloom_{}_model".format(slice) for slice in ORDER + ["shared"]]

def _of(slice, deps, depends = {}, dev_deps = []):
    """editor_faults of the crate `cityloom_<slice>`."""
    return editor_faults("cityloom_" + slice, deps, dev_deps, depends = depends, editors = _EDITORS)

# Each way to write a dependency on a crate, as BUILD files and native.existing_rule give it.
_SPELLINGS = [
    "//crates/cityloom_city:lib",
    "//crates/cityloom_city:testing",
    "//crates/cityloom_city",
    "@//crates/cityloom_city:lib",
    "@@//crates/cityloom_city:web",
]

def _unlisted_impl(ctx):
    env = unittest.begin(ctx)
    fault = ["cityloom_place: depends on cityloom_city, which DEPENDS does not list"]
    for spelling in _SPELLINGS:
        asserts.equals(env, fault, _of("place", [spelling]), spelling)
        asserts.equals(env, fault, _of("place", [], dev_deps = [spelling]), "for the tests: " + spelling)
        asserts.equals(env, [], _of("place", [spelling], _listed("place", "city")), spelling)

    # Crates of no slice, the crate's own targets and third-party crates are any crate's to use.
    asserts.equals(env, [], _of("place", [
        "//crates/streets/cityloom_streetsmodel:lib",
        "//crates/reporting/formats/pdf:lib",
        ":lib",
        "lib",
        "@crates//:serde",
        "@@rules_rust++crate+crates//:serde",
    ]))
    return unittest.end(env)

def _order_impl(ctx):
    env = unittest.begin(ctx)
    for slice, on in [("street", "city"), ("city", "editor")]:
        asserts.equals(
            env,
            ["cityloom_{}: depends on cityloom_{}, which is not below it".format(slice, on)],
            _of(slice, [_lib(on)], _listed(slice, on)),
        )
    return unittest.end(env)

def _itself_impl(ctx):
    env = unittest.begin(ctx)
    asserts.equals(env, [], _of("city", [], dev_deps = [":testing", _lib("city", "testing")]))
    return unittest.end(env)

def _reason_impl(ctx):
    env = unittest.begin(ctx)
    asserts.equals(
        env,
        ["DEPENDS: place on city gives no reason"],
        _of("place", [_lib("city")], {"place": {"city": " "}}),
    )
    return unittest.end(env)

def _unused_impl(ctx):
    env = unittest.begin(ctx)

    def of(slice, on, deps, dev_deps = []):
        return editor_faults("cityloom_" + slice, deps, dev_deps, depends = _listed(slice, on), unused = True)

    unused = ["DEPENDS: place on city is used by no target"]
    asserts.equals(env, unused, of("place", "city", []))
    asserts.equals(env, [], of("place", "city", [_lib("city")]))
    asserts.equals(env, [], of("place", "city", [], [_lib("city", "testing")]))

    # An entry that nothing could use is never used.
    asserts.equals(env, ["DEPENDS: place on shared is used by no target"], of("place", "shared", [_lib("shared")]))

    # A library's own dependencies alone do not say that the crate's tests use none.
    asserts.equals(env, [], _of("place", [], _listed("place", "city")))
    return unittest.end(env)

def _model_impl(ctx):
    env = unittest.begin(ctx)
    listed = _listed("junction", "street")

    # A model crate is under every slice's, and any slice may use its own with no entry of DEPENDS.
    asserts.equals(env, [], _of("street_model", [_lib("shared_model")]))
    asserts.equals(env, [], _of("street", [_lib("street_model"), _lib("shared_model"), _lib("shared")]))
    asserts.equals(env, [], _of("shared", [_lib("shared_model")]))

    # Another slice's model is listed as the slice is.
    asserts.equals(env, [], _of("junction_model", [_lib("street_model")], listed))
    asserts.equals(env, [], _of("junction", [_lib("street_model")], listed))
    asserts.equals(env, ["cityloom_junction: depends on cityloom_street_model, which DEPENDS does not list"], _of("junction", [_lib("street_model")]))
    asserts.equals(env, ["cityloom_street_model: depends on cityloom_junction_model, which is not below it"], _of("street_model", [_lib("junction_model")]))
    asserts.equals(env, ["cityloom_street: depends on cityloom_junction_model, which is not below it"], _of("street", [_lib("junction_model")]))

    # A model crate uses model crates alone, and the kernel's uses no slice's.
    for on in ["street", "shared"]:
        asserts.equals(
            env,
            ["cityloom_street_model: depends on cityloom_{}, and a model crate depends only on model crates".format(on)],
            _of("street_model", [_lib(on)]),
        )
    asserts.equals(env, ["cityloom_shared_model: depends on cityloom_sync_model, and depends on no slice"], _of("shared_model", [_lib("sync_model")]))

    # A crate's tests need not use what its slice's other crate does.
    asserts.equals(env, [], editor_faults("cityloom_street_model", [], [], depends = _listed("street", "sync"), editors = _EDITORS, unused = True))

    # Nor need a slice with a model crate: the dependency may be that crate's alone.
    split = editor_faults("cityloom_street", [_lib("street_model")], [], depends = _listed("street", "sync"), editors = _EDITORS, unused = True)
    asserts.equals(env, [], split)

    # No browser crate.
    asserts.equals(
        env,
        ["cityloom_street_model:lib: depends on leptos, and a model crate names no browser crate"],
        target_faults("lib", "cityloom_street_model", "cityloom_street_model", "crates", [], [], crates = ["serde", "leptos"]),
    )
    asserts.equals(env, [], target_faults("lib", "cityloom_street", "cityloom_street", "crates", [], [], crates = ["leptos"]))
    return unittest.end(env)

_model_test = unittest.make(_model_impl)

def _root_impl(ctx):
    env = unittest.begin(ctx)
    all = [_lib(slice) for slice in ORDER + ["shared"]]
    asserts.equals(env, [], _of("editor", all))
    return unittest.end(env)

def _shared_impl(ctx):
    env = unittest.begin(ctx)
    asserts.equals(env, [], _of("sync", [
        _lib("shared"),
        "//crates/streets/cityloom_streetsmodel:lib",
        "//crates/reporting/formats/pdf:lib",
    ]))
    for on in ["sync", "editor"]:
        asserts.equals(
            env,
            ["cityloom_shared: depends on cityloom_{}, and depends on no slice".format(on)],
            _of("shared", [_lib(on)], _listed("shared", on)),
        )
    return unittest.end(env)

def _named_impl(ctx):
    env = unittest.begin(ctx)
    asserts.equals(
        env,
        ["cityloom_records: not named for a slice of ORDER, shared or editor"],
        editor_faults("cityloom_records", [], [], editors = EDITOR_CRATES + ["cityloom_records"]),
    )
    asserts.equals(
        env,
        ["cityloom_street: its crate_name is cityloom_city, not its folder's name"],
        target_faults("lib", "cityloom_street", "cityloom_city", "crates", [], []),
    )
    return unittest.end(env)

def _outsider_impl(ctx):
    env = unittest.begin(ctx)
    for name in ["model", "cityloom_api"]:
        asserts.equals(
            env,
            ["{}: depends on cityloom_editor, an editor crate".format(name)],
            editor_faults(name, [_lib("editor", "web")], []),
        )

    # For its tests it may.
    asserts.equals(env, [], editor_faults("model", [], [_lib("editor")]))
    asserts.equals(env, [], editor_faults("model", ["//crates/reporting/cityloom_report:lib"], []))
    return unittest.end(env)

def _testing_impl(ctx):
    env = unittest.begin(ctx)
    for name, hub in [("lib", "crates"), ("web", "crates_web"), ("server", "crates_server"), ("program", "crates")]:
        found = target_faults(name, "cityloom_sync", "cityloom_sync", hub, [], [_lib("shared", "testing")])
        asserts.true(env, "cityloom_sync:{}: depends on {}, which only tests and `testing` libraries may".format(name, _lib("shared", "testing")) in found, str(found))
        found = target_faults(name, "cityloom_sync", "cityloom_sync", hub, ["testing"], [])
        asserts.true(env, "cityloom_sync:{}: turns on its testing feature, which only the `testing` library may".format(name) in found, str(found))
    asserts.equals(env, [], target_faults("testing", "cityloom_sync", "cityloom_sync", "crates", ["testing"], [
        _lib("shared", "testing"),
        "//crates/streets/cityloom_streetsmodel:lib",
    ]))
    return unittest.end(env)

def _shipped_impl(ctx):
    env = unittest.begin(ctx)
    for name, hub in [("web", "crates_web"), ("server", "crates_server")]:
        asserts.equals(env, [], target_faults(name, "model", "model", hub, ["import"], ["//crates/lower:" + name, ":" + name]))

        # Another flavour is built with the tests' third-party crates, or another program's.
        for dep in ["//crates/lower:lib", ":lib"]:
            asserts.equals(
                env,
                ["model:{}: depends on {}, which is not a `{}` target".format(name, dep, name)],
                target_faults(name, "model", "model", hub, [], [dep]),
            )
        asserts.equals(
            env,
            ["model:{}: depends on @crates//:leptos: third-party crates are named in `crates`, from its own hub".format(name)],
            target_faults(name, "model", "model", hub, [], ["@crates//:leptos"]),
        )
        asserts.equals(
            env,
            ["model:{}: turns on its ssr feature".format(name)],
            target_faults(name, "model", "model", hub, ["ssr"], []),
        )
        asserts.equals(
            env,
            ["model:{}: is built with the hub crates, not {}".format(name, hub)],
            target_faults(name, "model", "model", "crates", [], []),
        )

    # A program is shipped when its hub is a shipped one.
    asserts.equals(
        env,
        ["model:model_release: depends on :lib, which is not a `server` target"],
        target_faults("model_release", "model", "model", "crates_server", [], [":lib"]),
    )
    return unittest.end(env)

def _unreadable_impl(ctx):
    env = unittest.begin(ctx)
    asserts.equals(
        env,
        ["model:lib: cannot read its deps, which are not a list"],
        target_faults("lib", "model", "model", "crates", [], select({"//conditions:default": []})),
    )
    for dep in ["//third_party:thing", "//bazel:alias"]:
        asserts.equals(
            env,
            ["model:lib: depends on {}, which is not a library of crates/".format(dep)],
            target_faults("lib", "model", "model", "crates", [], [dep]),
        )
    asserts.equals(
        env,
        ["model:lib: depends on //crates/lower:other, which is not a library of crates/"],
        target_faults("lib", "model", "model", "crates", [], ["//crates/lower:other"]),
    )
    return unittest.end(env)

def _depends_impl(ctx):
    env = unittest.begin(ctx)

    # An entry of a crate that is not there is one no macro would look at.
    for of, ons in DEPENDS.items():
        asserts.true(env, "cityloom_" + of in EDITOR_CRATES, of)
        for on, why in ons.items():
            asserts.true(env, ORDER.index(on) < ORDER.index(of) and why.strip() != "", "{} on {}".format(of, on))
    return unittest.end(env)

def _plugins_impl(ctx):
    env = unittest.begin(ctx)
    plugins = {"street": "streets", "junction": "streets", "city": "transit"}

    def of(slice, deps, core_uses = {}, dev_deps = [], unused = False):
        depends = {slice: {"street": "a reason"}}
        return editor_faults("cityloom_" + slice, deps, dev_deps, depends = depends, plugins = plugins, core_uses = core_uses, unused = unused)

    asserts.equals(env, [], of("junction", [_lib("street")]))
    asserts.equals(env, ["cityloom_city: depends on cityloom_street, a plugin of another category"], of("city", [_lib("street")]))
    core = ["cityloom_map: is core, and depends on cityloom_street, a plugin"]
    asserts.equals(env, core, of("map", [_lib("street")]))
    asserts.equals(env, core, of("map", [], dev_deps = [_lib("street", "testing")]))
    asserts.equals(env, [], of("map", [_lib("street")], {"map": ["street"]}))
    asserts.equals(
        env,
        ["DEPENDS: map on street is used by no target", "CORE_STILL_USES: map on street is used by no target"],
        of("map", [], {"map": ["street"]}, unused = True),
    )

    # An output plugin is the root's alone, whatever core_uses says, and may use any travel plugin.
    plugins = {"street": "streets", "share": "output", "map": "output"}

    def on_output(slice, deps, on, core_uses = {}, dev_deps = []):
        depends = {slice: {on: "a reason"}}
        return editor_faults("cityloom_" + slice, deps, dev_deps, depends = depends, plugins = plugins, core_uses = core_uses)

    refused = ["cityloom_account: depends on cityloom_share, an output plugin"]
    asserts.equals(env, refused, on_output("account", [_lib("share")], "share"))
    asserts.equals(env, refused, on_output("account", [], "share", dev_deps = [_lib("share", "testing")]))
    asserts.equals(env, refused, on_output("account", [_lib("share")], "share", {"account": ["share"]}))
    asserts.equals(env, ["cityloom_map: depends on cityloom_share, an output plugin"], on_output("map", [_lib("share")], "share"))
    asserts.equals(env, [], on_output("map", [_lib("street")], "street"))
    asserts.equals(env, [], editor_faults("cityloom_editor", [_lib("share")], [], depends = {}, plugins = plugins, core_uses = {}))
    asserts.equals(
        env,
        ["cityloom_street: depends on cityloom_shell, an output plugin"],
        editor_faults("cityloom_street", [_lib("shell")], [], depends = {"street": {"shell": "a reason"}}, plugins = {"street": "streets", "shell": "output"}, core_uses = {}),
    )

    # An extension may use the core, travel plugins and the output plugin it extends; only the root may use one.
    plugins = {"street": "streets", "share": "output", "sync": "output", "account": "extension:share", "map": "extension:share", "standards": "extension:share"}

    def extended(slice, on, core_uses = {}):
        depends = {slice: {on: "a reason"}}
        return editor_faults("cityloom_" + slice, [_lib(on)], [], depends = depends, plugins = plugins, core_uses = core_uses)

    asserts.equals(env, [], extended("account", "share"))
    asserts.equals(env, [], extended("account", "street"))
    asserts.equals(env, [], extended("account", "shell"))
    asserts.equals(env, ["cityloom_account: depends on cityloom_sync, an output plugin"], extended("account", "sync"))
    asserts.equals(env, ["cityloom_map: depends on cityloom_account, an extension plugin"], extended("map", "account"))
    asserts.equals(env, ["cityloom_reporting: depends on cityloom_account, an extension plugin"], extended("reporting", "account"))
    asserts.equals(env, ["cityloom_city: depends on cityloom_standards, an extension plugin"], extended("city", "standards", {"city": ["standards"]}))
    asserts.equals(env, [], editor_faults("cityloom_editor", [_lib("account")], [], depends = {}, plugins = plugins, core_uses = {}))

    # A standard may use the core and no plugin; only the root may use one.
    plugins = {"street": "streets", "share": "output", "account": "standard"}
    asserts.equals(env, [], extended("account", "shell"))
    asserts.equals(env, ["cityloom_map: depends on cityloom_account, a standard plugin"], extended("map", "account", {"map": ["account"]}))
    asserts.equals(env, ["cityloom_reporting: depends on cityloom_account, a standard plugin"], extended("reporting", "account"))
    for on in ["street", "share"]:
        asserts.equals(env, ["cityloom_account: depends on cityloom_{}, and a standard plugin depends on no plugin".format(on)], extended("account", on))
    asserts.equals(env, [], editor_faults("cityloom_editor", [_lib("account")], [], depends = {}, plugins = plugins, core_uses = {}))
    return unittest.end(env)

def _tables_impl(ctx):
    env = unittest.begin(ctx)

    # A name that is no slice's is one the rules would never look up.
    for name in PLUGINS:
        asserts.true(env, name in ORDER, "PLUGINS: " + name)
    for of, ons in CORE_STILL_USES.items():
        asserts.true(env, of in ORDER and of not in PLUGINS, "CORE_STILL_USES: {} is no core slice".format(of))
        for on in ons:
            asserts.true(env, on in PLUGINS, "CORE_STILL_USES: {} on {}, no plugin".format(of, on))
            asserts.true(env, PLUGINS.get(on) != "output", "CORE_STILL_USES: {} on {}, an output plugin".format(of, on))
    for name, kind in PLUGINS.items():
        if kind.startswith("extension:"):
            host = kind.removeprefix("extension:")
            asserts.true(env, PLUGINS.get(host) == "output", "PLUGINS: {} extends {}, which is no output plugin".format(name, host))
            asserts.true(env, ORDER.index(host) < ORDER.index(name), "ORDER: {} is not above {}".format(name, host))
    return unittest.end(env)

# A rule has to be a global of its file, or Bazel refuses it.
_unlisted_test = unittest.make(_unlisted_impl)
_order_test = unittest.make(_order_impl)
_itself_test = unittest.make(_itself_impl)
_reason_test = unittest.make(_reason_impl)
_unused_test = unittest.make(_unused_impl)
_root_test = unittest.make(_root_impl)
_shared_test = unittest.make(_shared_impl)
_named_test = unittest.make(_named_impl)
_outsider_test = unittest.make(_outsider_impl)
_testing_test = unittest.make(_testing_impl)
_shipped_test = unittest.make(_shipped_impl)
_unreadable_test = unittest.make(_unreadable_impl)
_depends_test = unittest.make(_depends_impl)
_plugins_test = unittest.make(_plugins_impl)
_tables_test = unittest.make(_tables_impl)

def slices_test_suite(name):
    unittest.suite(
        name,
        *[
            partial.make(test, size = "small")
            for test in [
                _unlisted_test,
                _order_test,
                _itself_test,
                _reason_test,
                _unused_test,
                _root_test,
                _model_test,
                _shared_test,
                _named_test,
                _outsider_test,
                _testing_test,
                _shipped_test,
                _unreadable_test,
                _depends_test,
                _plugins_test,
                _tables_test,
            ]
        ]
    )
