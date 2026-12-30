"""The crate that lists the editor's plugins, written from PLUGINS and PLUGIN_PLACES of slices.bzl, so that a new plugin
is listed with no edit of the editor. A list keeps the order of PLUGINS."""

load(":crate.bzl", "cityloom_library", "cityloom_library_variant")
load(":slices.bzl", "GROUPED_CRATES", "PLUGINS", "PLUGIN_PLACES")

def _source_impl(ctx):
    out = ctx.actions.declare_file("src/lib.rs")
    ctx.actions.write(out, ctx.attr.text)
    return [DefaultInfo(files = depset([out]))]

_source = rule(
    implementation = _source_impl,
    attrs = {"text": attr.string(mandatory = True)},
)

def _label(name, target):
    crate = "cityloom_" + name
    group = GROUPED_CRATES.get(crate)
    return "//crates/{}:{}".format("/".join([group, crate]) if group else crate, target)

def _list(name, item_type, names, const):
    """A public list named `name` of the `const` of each plugin of `names`."""
    items = "".join(["    &cityloom_{n}::{n}::{const},\n".format(n = n, const = const) for n in names])
    return "pub const {}: &[&{}] = &[\n{}];\n".format(name, item_type, items)

def _text():
    maps = [n for n in PLUGINS if "map" in PLUGIN_PLACES.get(n, [])]
    pages = [n for n in PLUGINS if "page" in PLUGIN_PLACES.get(n, [])]
    standards = [n for n in PLUGINS if "standard" in PLUGIN_PLACES.get(n, [])]
    return "\n".join([
        "//! The editor's plugins and what each provides. Written by bazel/registry.bzl from bazel/slices.bzl.\n",
        _list("PLUGINS", "dyn cityloom_plugin::Plugin", PLUGINS.keys(), "PLUGIN"),
        "/// Each plugin's id and the kind `PLUGINS` of slices.bzl gives it.\npub const KINDS: &[(&str, &str)] = &[\n{}];\n".format(
            "".join(["    (\"{}\", \"{}\"),\n".format(name, kind) for name, kind in PLUGINS.items()]),
        ),
        _list("PAGES", "dyn cityloom_page_plugin::PagePlugin", pages, "PLUGIN"),
        _list("MAPS", "dyn cityloom_map_plugin::MapPlugin", maps, "PLUGIN"),
        _list("STANDARDS", "cityloom_standards::standards::shipped::Shipped", standards, "STANDARD"),
    ])

def cityloom_registry():
    """The `lib`, `web` and `testing` libraries of `cityloom_registry`, over every plugin's."""
    _source(name = "source", text = _text())
    contracts = ["//crates/cityloom_plugin:lib", "//crates/editor/plugins/map:lib", "//crates/editor/plugins/page:lib"]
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
        deps = contracts + [_label(n, "testing") for n in ["standards"] + PLUGINS.keys()],
    )
