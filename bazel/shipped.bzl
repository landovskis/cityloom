"""A copy of the Cargo workspace cut down to the crates one build ships.

crate_universe gives each third-party crate the union of the features a whole workspace asks for, dev-dependencies
included. Cargo does not: it leaves dev-dependencies and unselected members out of a build. So each shipped build gets
its crates from a workspace with only its members and without their dev-dependencies, made from the real manifests and
Cargo.lock.
"""

def _is_test_only(header):
    """Whether a table of a manifest is there for tests or examples alone."""
    return header in ["[[test]]", "[[example]]"] or "dev-dependencies" in header.strip("[]").split(".")

def _member_manifest(text, no_default_features):
    """A member's manifest without what only its tests and examples need."""
    kept = []
    header = ""
    emptied = False
    for line in text.split("\n"):
        # An indented header would not be seen, and its table would be taken for part of the one above.
        if line.lstrip().startswith("[") and not line.startswith("["):
            fail("a table header is indented: " + line)
        if line.startswith("["):
            header = line.split("#")[0].strip()
        if _is_test_only(header):
            continue
        # A form _is_test_only does not know would keep a dev-dependency, and its features, without a word.
        if "dev-dependencies" in line.split("#")[0]:
            fail("a kept line names dev-dependencies: " + line)
        if no_default_features and header == "[features]" and line.startswith("default ="):
            line = "default = []"
            emptied = True
        kept.append(line)
    if no_default_features and not emptied:
        fail("no `default =` line under [features] to empty")
    return "\n".join(kept)

def _root_manifest(text, members):
    """The workspace's manifest, naming `members` alone."""
    lines = text.split("\n")
    found = [i for i, line in enumerate(lines) if line.startswith("members = [") and line.endswith("]")]
    if len(found) != 1:
        fail("Cargo.toml does not have one `members = [...]` line")
    lines[found[0]] = "members = %s" % ["crates/" + member for member in members]
    return "\n".join(lines)

def _pins(lock):
    """The lines of a Cargo.lock that say where a crate comes from and what its content is."""
    return [line for line in lock.split("\n") if line.startswith("source = ") or line.startswith("checksum = ")]

def _shipped_workspace_impl(rctx):
    for member in rctx.attr.members:
        directory = "crates/" + member
        manifest = rctx.read(rctx.attr.manifest.same_package_label(directory + "/Cargo.toml"))
        rctx.file(
            directory + "/Cargo.toml",
            _member_manifest(manifest, member in rctx.attr.no_default_features),
        )

        # Cargo wants a member's targets to exist. Nothing compiles these.
        rctx.file(directory + "/src/lib.rs", "")
        rctx.file(directory + "/src/main.rs", "fn main() {}\n")

    rctx.file("Cargo.toml", _root_manifest(rctx.read(rctx.attr.manifest), rctx.attr.members))
    lock = rctx.read(rctx.attr.lockfile)
    rctx.file("Cargo.lock", lock)

    # The lock still lists what the dropped members and dev-dependencies needed, which `cargo metadata --locked` refuses
    # later. Running it without --locked drops those entries and keeps the versions of the others.
    cargo_home = rctx.path("cargo_home")
    result = rctx.execute(
        [rctx.path(rctx.attr._cargo), "metadata", "--format-version=1"],
        environment = {
            "CARGO_HOME": str(cargo_home),
            "RUSTC": str(rctx.path(rctx.attr._rustc)),
        },
        timeout = 1200,
    )
    if result.return_code != 0:
        fail("cargo metadata failed:\n" + result.stderr)
    rctx.delete(cargo_home)

    real = {line: True for line in _pins(lock)}
    moved = [line for line in _pins(rctx.read("Cargo.lock", watch = "no")) if line not in real]
    if moved:
        fail("The cut-down Cargo.lock has what the real one does not:\n" + "\n".join(moved))

    rctx.file("BUILD.bazel", """exports_files(glob(["Cargo.*", "crates/**/Cargo.toml"]))\n""")

shipped_workspace = repository_rule(
    implementation = _shipped_workspace_impl,
    doc = "Cargo.toml, Cargo.lock and crates/<member>/Cargo.toml of the shipped members alone.",
    attrs = {
        "manifest": attr.label(mandatory = True, doc = "The workspace's Cargo.toml."),
        "lockfile": attr.label(mandatory = True, doc = "The workspace's Cargo.lock."),
        "members": attr.string_list(mandatory = True, doc = "The folders of crates/ that ship, as paths below it."),
        "no_default_features": attr.string_list(doc = "Members whose default features no shipped build turns on."),
        "_cargo": attr.label(default = "@cargo_tools//:bin/cargo"),
        "_rustc": attr.label(default = "@cargo_tools//:bin/rustc"),
    },
)
