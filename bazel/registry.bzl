"""The crate that lists the editor's plugins, written from PLUGINS and PLUGIN_PLACES of slices.bzl, so that a new plugin
is listed with no edit of the editor. A list keeps the order of PLUGINS."""

load(":crate.bzl", "cityloom_library", "cityloom_library_variant")
load(":slices.bzl", "GROUPED_CRATES", "PLUGINS", "PLUGIN_PLACES")

def _source_impl(ctx):
    out = ctx.actions.declare_file(ctx.attr.path)
    ctx.actions.write(out, ctx.attr.text)
    return [DefaultInfo(files = depset([out]))]

_source = rule(
    implementation = _source_impl,
    attrs = {"text": attr.string(mandatory = True), "path": attr.string(default = "src/lib.rs")},
)

def _label(name, target):
    crate = "cityloom_" + name
    group = GROUPED_CRATES.get(crate)
    return "//crates/{}:{}".format("/".join([group, crate]) if group else crate, target)

def _list(name, item_type, names, const):
    """A public list named `name` of the `const` of each plugin of `names`."""
    items = "".join(["    &cityloom_{n}::{n}::{const},\n".format(n = n, const = const) for n in names])
    return "pub const {}: &[&{}] = &[\n{}];\n".format(name, item_type, items)

def _maps():
    return [n for n in PLUGINS if "map" in PLUGIN_PLACES.get(n, [])]

def map_plugins():
    """Browser-free plugin list, built for the map and the server's design review report."""
    names = [n + "_map" for n in _maps()]
    _source(name = "maps", path = "src/maps.rs", text = _list("MAPS", "dyn cityloom_map_plugin::MapPlugin", names, "MAP"))
    return [_label(n, "lib") for n in names]

def _text():
    maps = "".join([
        "    RegisteredMap {{ owner: &cityloom_{n}::{n}::PLUGIN, map: &cityloom_{n}_map::{n}_map::MAP }},\n".format(n = n)
        for n in _maps()
    ])
    standards = [n for n in PLUGINS if "standard" in PLUGIN_PLACES.get(n, [])]
    return "\n".join([
        "//! The editor's plugins and what each provides. Written by bazel/registry.bzl from bazel/slices.bzl.\n",
        _list("PLUGINS", "dyn cityloom_plugin::Plugin", PLUGINS.keys(), "PLUGIN"),
        "#[derive(Clone, Copy)]",
        "pub struct RegisteredMap<'a> { pub owner: &'a dyn cityloom_plugin::Plugin, pub map: &'a dyn cityloom_map_plugin::MapPlugin }",
        "pub const MAPS: &[RegisteredMap<'static>] = &[\n{}];".format(maps),
        _list("STANDARDS", "cityloom_standards::standards::shipped::Shipped", standards, "STANDARD"),
    ])

def cityloom_registry():
    """The `lib`, `web` and `testing` libraries of `cityloom_registry`, over every plugin's."""
    _source(name = "source", text = _text())
    contracts = ["//crates/cityloom_plugin:lib", "//crates/editor/plugins/map:lib"] + [_label(n + "_map", "lib") for n in _maps()]
    testing = [dep if dep == "//crates/cityloom_plugin:lib" else dep.replace(":lib", ":testing") for dep in contracts]
    cityloom_library(
        crate_name = "cityloom_registry",
        srcs = [":source"],
        deps = contracts + [_label(n, "lib") for n in ["standards"] + PLUGINS.keys()],
    )
    cityloom_library_variant(
        name = "testing",
        crate_features = ["testing"],
        crate_name = "cityloom_registry",
        hub = "crates",
        srcs = [":source"],
        deps = testing + [_label(n, "testing") for n in ["standards"] + PLUGINS.keys()],
    )
