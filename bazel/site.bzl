"""`site`: the pages as the deploy copies them, with the wasm built as `just build` builds it."""

load("@bazel_skylib//rules:common_settings.bzl", "BuildSettingInfo")

_EXTRA = "@rules_rust//rust/settings:extra_rustc_flag"
_EXTRA_EXEC = "@rules_rust//rust/settings:extra_exec_rustc_flag"
_ERASE = "--cfg=erase_components"

# The files of MapLibre, ES modules that find each other beside themselves.
_MAPLIBRE = ["maplibre-gl.mjs", "maplibre-gl-shared.mjs", "maplibre-gl-worker.mjs", "maplibre-gl.css"]

def _release_wasm(settings, _attr):
    """.bazelrc's `release-wasm`, or `release-quick` with //bazel:site_quick, whatever the command line says.

    The tests are built with `--config=erase`, which a module that ships is built without; `-Dwarnings` stays.
    """
    return {
        "//command_line_option:platforms": str(Label("//bazel/triples:wasm")),
        "//command_line_option:compilation_mode": "opt",
        "@rules_rust//rust/settings:lto": "off",
        "@rules_rust//rust/settings:codegen_units": -1 if settings["//bazel:site_quick"] else 1,
        _EXTRA: [f for f in settings[_EXTRA] if f != _ERASE] + ["-Copt-level=s"],
        _EXTRA_EXEC: [f for f in settings[_EXTRA_EXEC] if f != _ERASE],
    }

_release_wasm_transition = transition(
    implementation = _release_wasm,
    inputs = [_EXTRA, _EXTRA_EXEC, "//bazel:site_quick"],
    outputs = [
        "//command_line_option:platforms",
        "//command_line_option:compilation_mode",
        "@rules_rust//rust/settings:lto",
        "@rules_rust//rust/settings:codegen_units",
        _EXTRA,
        _EXTRA_EXEC,
    ],
)

def _site_impl(ctx):
    out = ctx.actions.declare_directory(ctx.label.name)
    files = [struct(from_ = f.path, to = f.short_path.removeprefix("web/")) for f in ctx.files.pages]
    files += [struct(from_ = f.path, to = "pkg/" + f.basename) for f in ctx.files.modules]
    maplibre = ctx.files.maplibre[0]
    files += [struct(from_ = maplibre.path + "/dist/" + name, to = "vendor/" + name) for name in _MAPLIBRE]

    manifest = ctx.actions.declare_file(ctx.label.name + ".manifest.json")
    ctx.actions.write(manifest, json.encode({
        "quick": ctx.attr._quick[BuildSettingInfo].value,
        "files": [{"from": f.from_, "to": f.to} for f in files],
    }))

    node = ctx.toolchains["@rules_nodejs//nodejs:toolchain_type"].nodeinfo.node
    ctx.actions.run(
        executable = node,
        arguments = [ctx.file._assemble.path, ctx.file._precompress.path, manifest.path, out.path],
        inputs = ctx.files.pages + ctx.files.modules + ctx.files.maplibre +
                 [manifest, ctx.file._assemble, ctx.file._precompress],
        outputs = [out],
        mnemonic = "Site",
        progress_message = "Assembling and compressing the site of %{label}",
    )
    return DefaultInfo(files = depset([out]), runfiles = ctx.runfiles([out]))

site = rule(
    implementation = _site_impl,
    doc = "A folder laid out as web/, without web/data.",
    attrs = {
        "pages": attr.label_list(allow_files = True, doc = "The tracked files of web/."),
        "modules": attr.label_list(cfg = _release_wasm_transition, doc = "The `bindgen` targets."),
        "maplibre": attr.label(doc = "The folder of the maplibre-gl package."),
        "_assemble": attr.label(default = "//bazel:precompress_site.mjs", allow_single_file = True),
        "_precompress": attr.label(default = "//:scripts/precompress.mjs", allow_single_file = True),
        "_quick": attr.label(default = "//bazel:site_quick"),
        "_allowlist_function_transition": attr.label(
            default = "@bazel_tools//tools/allowlists/function_transition_allowlist",
        ),
    },
    toolchains = ["@rules_nodejs//nodejs:toolchain_type"],
)
