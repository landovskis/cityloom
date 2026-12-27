"""The design system's stylesheets, for its crates under Bazel.

Its crates include_str! files of `styles/`, at the top of their git repository. crate_universe's repository for a git
crate holds the crate's folder alone, and no annotation keeps the rest, so those includes find nothing. The script made
here patches such a repository: it fetches `styles/` into the crate's folder and points the includes there.
"""

def _git_source(lock, crate):
    """The remote and commit that the lock pins the git crate `crate` to."""
    for package in lock.split("[[package]]"):
        lines = package.split("\n")
        if "name = \"%s\"" % crate not in lines:
            continue
        for line in lines:
            if line.startswith("source = \"git+"):
                source = line.removeprefix("source = \"git+").removesuffix("\"")
                return source.split("#")[0].split("?")[0], source.split("#")[1]
    fail("the lock has no git crate named " + crate)

_SCRIPT = """set -eu
git init --quiet .styles_checkout
git -C .styles_checkout fetch --quiet --depth=1 '{remote}' '{commit}'
git -C .styles_checkout checkout --quiet FETCH_HEAD -- styles
mv .styles_checkout/styles styles
rm -rf .styles_checkout
# From src/, the repository's top is three folders up. The crate's folder, where styles/ now is, is one.
for file in src/*.rs; do
    sed 's#"\\.\\./\\.\\./\\.\\./styles/#"../styles/#g' "$file" > "$file.patched"
    mv "$file.patched" "$file"
done
# An include the rewrite does not know would only fail later, as a file the compiler cannot find.
if grep -rnF '../../styles/' src >&2; then
    echo "design_system.bzl: src/ still includes ../../styles/ after the rewrite (the lines above)" >&2
    exit 1
fi
"""

def _design_system_styles_impl(rctx):
    remote, commit = _git_source(rctx.read(rctx.attr.lockfile), rctx.attr.crate)
    rctx.file("add_styles.sh", _SCRIPT.format(remote = remote, commit = commit))
    rctx.file("BUILD.bazel", """exports_files(["add_styles.sh"])\n""")

design_system_styles = repository_rule(
    implementation = _design_system_styles_impl,
    doc = "add_styles.sh, the patch that gives a crate of the design system its stylesheets.",
    attrs = {
        "crate": attr.string(mandatory = True, doc = "A crate of the design system, to find its commit by."),
        "lockfile": attr.label(mandatory = True, doc = "The lock of the hub that has the crate (third_party/<hub>.lock)."),
    },
)
