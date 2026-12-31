"""Tests of slices.bzl."""

load("@bazel_skylib//lib:partial.bzl", "partial")
load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load(":slices.bzl", "CORE_STILL_USES", "DEPENDS", "EDITOR_CRATES", "MAP_PLUGIN_CRATES", "ORDER", "PLUGINS", "PLUGIN_PLACES", "REGISTRY", "crate_visibility", "editor_package", "plugin_allows", "target_faults", "unreplaced_plugins")

def _lib(slice, target = "lib"):
    return editor_package("cityloom_" + slice) + ":" + target

def _visibility_impl(ctx):
    env = unittest.begin(ctx)
    editor = "//crates/editor/cityloom_editor:__pkg__"
    street = "//crates/streets/cityloom_street:__pkg__"
    junction = "//crates/streets/cityloom_junction:__pkg__"
    model = "//crates/streets/cityloom_junction_model:__pkg__"
    importer = "//crates/streets/cityloom_streetmodel_builder:__pkg__"
    for target in ["lib", "web", "testing"]:
        asserts.equals(env, ["//visibility:private"], crate_visibility("cityloom_editor", target))
        views = crate_visibility("cityloom_street", target)
        models = crate_visibility("cityloom_street_model", target)
        browser = crate_visibility("cityloom_util_browser", target)
        ports = crate_visibility("cityloom_util_ports_model", target)
        asserts.true(env, street in browser and model not in browser)
        asserts.true(env, model in ports and "//crates/util/cityloom_util_browser:__pkg__" in ports)
        asserts.false(env, "//crates/util/cityloom_util_browser:__pkg__" in models)
        asserts.false(env, "//crates/util/cityloom_util_ports_model:__pkg__" in browser)
        asserts.equals(env, target == "testing", importer in ports)
        asserts.equals(env, target == "testing", "//crates/projects/cityloom_share:__pkg__" in crate_visibility("cityloom_storage", target))
        asserts.false(env, model in crate_visibility("cityloom_storage", target))
        asserts.false(env, "//crates/server/cityloom_api:__pkg__" in crate_visibility("cityloom_storage", target))
        asserts.false(env, "//crates/city/cityloom_city:__pkg__" in crate_visibility("cityloom_shell", target))
        asserts.true(env, editor in views and junction in views)
        asserts.true(env, street in models and model in models and junction in models)
        asserts.false(env, model in views)
        asserts.false(env, street in crate_visibility("cityloom_junction_model", target))
        asserts.false(env, editor_package("cityloom_transit") + ":__pkg__" in views)
        asserts.equals(env, target == "testing", importer in crate_visibility("cityloom_city", target))
    for target in ["store", "server"]:
        asserts.equals(env, ["//crates/server/cityloom_api:__pkg__", "//crates/server/cityloom_worker:__pkg__"], crate_visibility("cityloom_storage", target))
    for target in ["model", "model_web", "model_server", "model_testing"]:
        asserts.true(env, "//crates/city/cityloom_city_model:__pkg__" in crate_visibility("cityloom_storage", target))
        asserts.false(env, "//crates/server/cityloom_api:__pkg__" in crate_visibility("cityloom_storage", target))
    return unittest.end(env)

def _registry_impl(ctx):
    env = unittest.begin(ctx)
    editor = "//crates/editor/cityloom_editor:__pkg__"
    registry = "//crates/editor/registry:__pkg__"
    for target in ["lib", "web", "testing"]:
        asserts.equals(env, [editor], crate_visibility(REGISTRY, target))
        for name in PLUGINS.keys() + ["standards"]:
            asserts.true(env, registry in crate_visibility("cityloom_" + name, target), name)
        asserts.false(env, registry in crate_visibility("cityloom_city", target))
        for name in MAP_PLUGIN_CRATES:
            assert_consumers = [registry, editor_package("cityloom_map_model") + ":__pkg__"]
            asserts.equals(env, assert_consumers, crate_visibility(name, target), name)
    return unittest.end(env)

_registry_test = unittest.make(_registry_impl)

def _twice_impl(ctx):
    env = unittest.begin(ctx)
    registry = {"//crates/editor/registry:lib": "//crates/editor/registry:testing"}
    deps = ["//crates/editor/registry:lib", _lib("cycling"), _lib("city")]
    fault = ["cityloom_cycling: the test takes the registry's `testing` library, so it replaces this plugin's `lib` too, or links it twice"]
    asserts.equals(env, fault, unreplaced_plugins(deps, registry))
    asserts.equals(env, [], unreplaced_plugins(deps, registry | {_lib("cycling"): _lib("cycling", "testing")}))
    asserts.equals(env, [], unreplaced_plugins(deps, {}))
    for name, places in PLUGIN_PLACES.items():
        asserts.true(env, name in PLUGINS, "PLUGIN_PLACES: {} is no plugin".format(name))
        for place in places:
            asserts.true(env, place in ["map", "standard"], "PLUGIN_PLACES: {}: no place {}".format(name, place))
    return unittest.end(env)

_twice_test = unittest.make(_twice_impl)

def _plugins_impl(ctx):
    env = unittest.begin(ctx)
    for consumer, provider in [("junction", "street"), ("map", "street"), ("reporting", "street"), ("presentation_screen", "presentation")]:
        asserts.true(env, plugin_allows(consumer, provider))
    for consumer, provider in [
        ("street", "transit"),
        ("project", "street"),
        ("reporting", "presentation"),
        ("street", "standard_qc_mtq"),
        ("presentation", "presentation_screen"),
        ("standard_qc_mtl", "street"),
    ]:
        asserts.false(env, plugin_allows(consumer, provider))
    return unittest.end(env)

def _model_impl(ctx):
    env = unittest.begin(ctx)
    # No browser crate.
    for name in MAP_PLUGIN_CRATES:
        asserts.true(env, bool(target_faults("lib", name, name, "crates", [], [], crates = ["leptos"])), name)
    asserts.equals(
        env,
        ["cityloom_street_model:lib: depends on leptos, and a model crate names no browser crate"],
        target_faults("lib", "cityloom_street_model", "cityloom_street_model", "crates", [], [], crates = ["serde", "leptos"]),
    )
    asserts.equals(env, [], target_faults("lib", "cityloom_street", "cityloom_street", "crates", [], [], crates = ["leptos"]))
    return unittest.end(env)

def _named_impl(ctx):
    env = unittest.begin(ctx)
    asserts.equals(
        env,
        ["cityloom_street: its crate_name is cityloom_city, not its folder's name"],
        target_faults("lib", "cityloom_street", "cityloom_city", "crates", [], []),
    )
    return unittest.end(env)

def _testing_impl(ctx):
    env = unittest.begin(ctx)
    for name, hub in [("lib", "crates"), ("web", "crates_web"), ("server", "crates_server"), ("program", "crates")]:
        found = target_faults(name, "cityloom_storage", "cityloom_storage", hub, ["testing"], [])
        asserts.true(env, "cityloom_storage:{}: turns on its testing feature, which only the `testing` library may".format(name) in found, str(found))
    asserts.equals(env, [], target_faults("testing", "cityloom_storage", "cityloom_storage", "crates", ["testing"], [
        "//crates/util/cityloom_util_ports_model:testing",
        "//crates/streets/cityloom_streetsmodel:lib",
    ]))
    return unittest.end(env)

def _shipped_impl(ctx):
    env = unittest.begin(ctx)
    for name, hub in [("web", "crates_web"), ("server", "crates_server")]:
        dep = "//crates/util/storage:model_" + name
        asserts.equals(env, [], target_faults(name, "cityloom_city_model", "cityloom_city_model", hub, [], [dep]))
        asserts.equals(env, [], target_faults("model_" + name, "cityloom_storage", "cityloom_storage_model", hub, [], []))
    asserts.true(env, bool(target_faults("model", "cityloom_storage", "cityloom_storage_model", "crates", [], [], crates = ["leptos"])))
    asserts.true(env, bool(target_faults("web", "cityloom_editor", "cityloom_editor", "crates_web", [], ["//crates/util/storage:store"])))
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

    for name in ORDER:
        asserts.true(env, "cityloom_" + name in EDITOR_CRATES or name == "sync" and "cityloom_storage" in EDITOR_CRATES, name)
    for name in EDITOR_CRATES:
        base = name.removeprefix("cityloom_").removesuffix("_model")
        asserts.true(env, name in MAP_PLUGIN_CRATES or base in ORDER + ["editor", "storage"] or base.startswith("util_"), name)
    for name in MAP_PLUGIN_CRATES:
        asserts.true(env, name in EDITOR_CRATES, name)
    for of, ons in DEPENDS.items():
        asserts.true(env, "cityloom_" + of in EDITOR_CRATES, of)
        for on, why in ons.items():
            asserts.true(env, ORDER.index(on) < ORDER.index(of) and why.strip() != "", "{} on {}".format(of, on))
    return unittest.end(env)

def _tables_impl(ctx):
    env = unittest.begin(ctx)

    # A name that is no slice's is one the rules would never look up.
    for name in PLUGINS:
        asserts.true(env, name in ORDER, "PLUGINS: " + name)
    for of, ons in CORE_STILL_USES.items():
        asserts.true(env, of in ORDER and of not in PLUGINS, "CORE_STILL_USES: {} is no core slice".format(of))
        for on in ons:
            asserts.true(env, on in DEPENDS.get(of, {}), "Unused CORE_STILL_USES grant: {} on {}".format(of, on))
            asserts.true(env, on in PLUGINS, "CORE_STILL_USES: {} on {}, no plugin".format(of, on))
            asserts.true(env, PLUGINS.get(on) != "output", "CORE_STILL_USES: {} on {}, an output plugin".format(of, on))
    for name, kind in PLUGINS.items():
        if kind.startswith("extension:"):
            host = kind.removeprefix("extension:")
            asserts.true(env, PLUGINS.get(host) == "output", "PLUGINS: {} extends {}, which is no output plugin".format(name, host))
            asserts.true(env, ORDER.index(host) < ORDER.index(name), "ORDER: {} is not above {}".format(name, host))
    return unittest.end(env)

_visibility_test = unittest.make(_visibility_impl)
_plugins_test = unittest.make(_plugins_impl)
_model_test = unittest.make(_model_impl)
_named_test = unittest.make(_named_impl)
_testing_test = unittest.make(_testing_impl)
_shipped_test = unittest.make(_shipped_impl)
_unreadable_test = unittest.make(_unreadable_impl)
_depends_test = unittest.make(_depends_impl)
_tables_test = unittest.make(_tables_impl)

def slices_test_suite(name):
    unittest.suite(
        name,
        *[
            partial.make(test, size = "small")
            for test in [
                _visibility_test,
                _plugins_test,
                _registry_test,
                _twice_test,
                _model_test,
                _named_test,
                _testing_test,
                _shipped_test,
                _unreadable_test,
                _depends_test,
                _tables_test,
            ]
        ]
    )
