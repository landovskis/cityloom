"""Which of the editor's crates may depend on which, and what only the tests may use. The macros of crate.bzl fail on a
break, so the package does not load; slices_test.bzl holds the rules.

A slice's crate depends on another's only where DEPENDS lists it, with the reason, and never on one that is not before it
in ORDER. `cityloom_shared` is under all of them: any may depend on it, and it depends on none. `cityloom_editor`, the
composition root, is over all of them and may depend on any. The slices of PLUGINS are the editor's plugins, each with its
kind: a travel category, "output", "standard" or "extension:<host>". A travel plugin depends on another only of its own category, and a slice that is
not a plugin, the core, on none, but for the pairs CORE_STILL_USES still lists. An output plugin may depend on the core
and on any travel plugin, and nothing but `cityloom_editor` depends on one. An extension, "extension:<host>", is a plugin
of an output plugin: it may depend on what an output plugin may, and on its host, and nothing but `cityloom_editor`
depends on it, its host included. A "standard", a design standard's figures, may depend on the core and on no plugin,
and nothing but `cityloom_editor` depends on one.

A slice may be split in two: `cityloom_<slice>_model` holds what runs without a browser, and `cityloom_<slice>` the
rest. Every model crate is under every slice's, ordered among themselves as their slices are. A model crate depends only
on model crates and names no crate of the browser's (_BROWSER). A pair of DEPENDS covers both crates of each slice, and a
slice needs no entry for its own model.

A dependency for the tests is held as any other is, except
a crate's on itself. No other crate may depend on an editor crate, but for its tests.

A crate's `testing` library opens what it keeps private, and Leptos's `ssr`, which the hub `crates` has, puts a server's
rendering in what is shipped. So a library or program takes a `testing` library only if it is one itself, and what is
shipped, the `web` and `server` targets, takes only `web` and `server` targets of this repository and the third-party
crates of its own hub.
"""

# The slices, lowest first, as dependency_guard.rs has them (guard_sources.rs holds the two equal).
ORDER = [
    "sync",
    "standards",
    "standard_qc_mtq",
    "standard_qc_mtl",
    "shell",
    "street",
    "junction",
    "cycling",
    "city",
    "restriction",
    "timeline",
    "place",
    "transit",
    "project",
    "archive",
    "share",
    "account",
    "map",
    "presentation",
    "presentation_junction",
    "presentation_screen",
    "presentation_street",
    "reporting",
]

# The crates the editor is made of, as guard_sources.rs has them (it holds the two equal).
EDITOR_CRATES = [
    "cityloom_editor",
    "cityloom_shared",
    "cityloom_shared_model",
    "cityloom_sync",
    "cityloom_sync_model",
    "cityloom_standards",
    "cityloom_standards_model",
    "cityloom_standard_qc_mtq",
    "cityloom_standard_qc_mtl",
    "cityloom_shell",
    "cityloom_street",
    "cityloom_street_model",
    "cityloom_junction",
    "cityloom_junction_model",
    "cityloom_cycling",
    "cityloom_city",
    "cityloom_city_model",
    "cityloom_restriction",
    "cityloom_restriction_model",
    "cityloom_presentation",
    "cityloom_presentation_junction",
    "cityloom_presentation_screen",
    "cityloom_presentation_street",
    "cityloom_timeline",
    "cityloom_place",
    "cityloom_transit",
    "cityloom_project",
    "cityloom_archive",
    "cityloom_share",
    "cityloom_account",
    "cityloom_map",
    "cityloom_map_model",
    "cityloom_reporting",
    "cityloom_reporting_model",
]

# The editor's crates that are in a folder of crates/ of their own, by that folder; the others are directly in crates/.
GROUPED_CRATES = {
    "cityloom_editor": "editor",
    "cityloom_sync": "sync",
    "cityloom_sync_model": "sync",
    "cityloom_street": "streets",
    "cityloom_street_model": "streets",
    "cityloom_timeline": "projects",
    "cityloom_project": "projects",
    "cityloom_reporting": "reporting",
    "cityloom_reporting_model": "reporting",
    "cityloom_standards": "standards",
    "cityloom_standards_model": "standards",
    "cityloom_standard_qc_mtq": "standards",
    "cityloom_standard_qc_mtl": "standards",
}

# The crates whose folder is not named for them, by their package.
RENAMED_FOLDERS = {
    "crates/editor/plugins/map": "cityloom_map_plugin",
    "crates/editor/plugins/page": "cityloom_page_plugin",
    "crates/reporting/formats/pdf": "cityloom_report_pdf",
}

def crate_of_package(package):
    """The name of the crate of crates/ in `package`: its folder's, but for those of RENAMED_FOLDERS."""
    return RENAMED_FOLDERS.get(package, package.split("/")[-1])

# The dependencies between the slices' crates, by slice names: the crate's, then each it may use, with why.
DEPENDS = {
    "shell": {
        "sync": "The shell builds the sync's view-model over the record sources it is handed.",
    },
    "standards": {
        "sync": "A project's standards profile is a record that syncs: it is marked, and the sync reads it through `records`.",
    },
    "standard_qc_mtq": {
        "standards": "A design standard is figures the standards slice lists.",
    },
    "standard_qc_mtl": {
        "standards": "A design standard is figures the standards slice lists.",
    },
    "street": {
        "shell": "The street page mounts the shell around itself, and its view-model is the shell's target.",
        "standards": "A street's checks, and the widths its pieces may take, follow the figures of the standards in force.",
        "sync": "The street's view-model reloads a street that a sync has changed.",
    },
    "junction": {
        "shell": "The junction page mounts the shell around itself, and its view-model is the shell's target.",
        "standards": "A junction's checks follow the figures of the standards in force.",
        "street": "A junction is made of the streets that meet at it: its model reads each arm's street.",
        "sync": "The junction's view-model reloads a junction that a sync has changed.",
    },
    "city": {
        "junction": "A city keeps its junctions' designs, and its binding is the junction page's home.",
        "standards": "A city's junctions are laid out by the built-in figures, whatever the profile in force.",
        "street": "A city keeps its streets' designs, and its binding is the street page's home.",
        "sync": "A city's edits are records that sync: each is marked, and the sync reads them through `records`.",
    },
    "restriction": {
        "city": "A rule checks the streets of the city, placed by the city's projection.",
        "street": "A rule checks each street's design, and is the street page's check of the areas a street lies in.",
        "sync": "A rule is a record that syncs: it is marked, and the sync reads it through `records`.",
    },
    "presentation": {
        "city": "A step is a street or a junction of the city, named and drawn from it.",
        "project": "The presentation travels with a project's design: it implements `project`'s port for that.",
        "sync": "The presentation and its photos are records that sync: each is marked, and the sync reads them through `records`.",
    },
    "presentation_junction": {
        "city": "A junction step finds its place and its scenarios in the city.",
        "junction": "A junction step shows the junction's figures.",
        "presentation": "It extends the presentation: a kind of its steps.",
    },
    "presentation_screen": {
        "city": "The present page shows the city's streets and junctions.",
        "presentation": "It extends the presentation: the way it is delivered.",
        "sync": "An offline copy is dated as the sync dates a change.",
    },
    "presentation_street": {
        "city": "A street step finds its place and its scenarios in the city.",
        "presentation": "It extends the presentation: a kind of its steps.",
        "street": "A street step shows the street's figures where no map can be drawn, and words its pieces.",
    },
    "timeline": {
        "city": "A milestone is a snapshot of the city's edits, read from their store and restored to it.",
        "restriction": "A milestone holds the rules as well as the designs.",
        "standards": "A milestone records the standards profile it was made under.",
        "sync": "Milestones are records that sync: each is marked, and the sync reads them through `records`.",
    },
    "place": {
        "city": "The roads got for a place are kept in the city's store.",
    },
    "transit": {
        "city": "The facts are kept beside the city's roads and joined to them.",
    },
    "project": {
        "city": "A project's area, streets and edits are the city's documents: the project lists them, moves and deletes them.",
        "place": "A new project's place is chosen from those the place slice finds, and its roads are got through that slice's loader.",
        "restriction": "A project's rules are among its records.",
        "shell": "The projects are what the shell asks about the page's own: they implement its port.",
        "standards": "A project's standards profile is one of its records.",
        "sync": "Projects are records that sync: each is marked, and the sync reads them through `records`.",
        "timeline": "A project's milestones are among its records.",
    },
    "archive": {
        "city": "An archive carries the city's edits, and is read into its store.",
        "project": "The archive is of the project the page is opened in, whose record names its area.",
        "restriction": "An archive carries the rules with the designs.",
        "shell": "The archive is what the shell's Share menu exports with: it implements the shell's port.",
        "standards": "A project's standards profile travels with its design.",
        "sync": "What an import writes is marked to sync.",
    },
    "share": {
        "archive": "A shared design is read as an archive's edits and rules are.",
        "city": "A shared design carries the city's edits.",
        "project": "A shared design opens as a copy the project slice keeps, and a project's links end before it does.",
        "restriction": "A shared design carries the rules with the designs.",
        "standards": "A project's standards profile travels with its design.",
        "sync": "A link's times are stamped as the sync's are.",
    },
    "account": {
        "archive": "The account page mounts the archive panel.",
        "project": "The account page is handed what travels with a design, for the archive panel it mounts.",
        "shell": "The account page mounts the shell around itself.",
        "sync": "The account's choice of where the work is kept starts and stops the sync, through its hub.",
    },
    "map": {
        "city": "The map draws the city, and reaches its documents and projection.",
        "junction": "The map words the junctions' checks.",
        "place": "The map page asks for the roads around its place, and shows why there are none.",
        "project": "The map asks which project a page is opened in, and that project's area.",
        "restriction": "The map declares the area rules, draws their outlines and tints the streets that break them.",
        "shell": "The map page mounts the shell around itself, and its view-model is the shell's target.",
        "standards": "The map activates the standards profile and judges designs by it.",
        "street": "The map words the streets' checks.",
    },
    "reporting": {
        "city": "The report says what the city holds: its streets, junctions and changed places.",
        "junction": "The report words a junction's checks and draws its figures.",
        "map": "The report is made from what the map has worked out: `ReportInput`, and its network findings.",
        "restriction": "The report lists the declared areas and the streets that break their rules.",
        "standards": "The report names the standards in force and marks the rules they set.",
        "street": "The report words a street's checks and draws its figures.",
    },
}

# The plugins, by slice names, each with its kind, one to a line: guard_sources.rs holds them to what the code
# declares.
PLUGINS = {
    "cycling": "cycling",
    "junction": "streets",
    "presentation": "output",
    "presentation_junction": "extension:presentation",
    "presentation_screen": "extension:presentation",
    "presentation_street": "extension:presentation",
    "reporting": "output",
    "standard_qc_mtl": "standard",
    "standard_qc_mtq": "standard",
    "street": "streets",
    "transit": "transit",
}

# The core slices that still depend on a plugin, each with those it uses. It only shrinks: no pair is added, and the
# work that takes the streets out of the core empties it.
CORE_STILL_USES = {
    "city": ["junction", "street"],
    "map": ["junction", "street"],
    "restriction": ["street"],
}

# The third-party crates that only a browser can run, or that bring them: no model crate names one.
_BROWSER = [
    "any_spawner",
    "design_system_cityloom",
    "gloo",
    "js-sys",
    "leptos",
    "wasm-bindgen",
    "wasm-bindgen-futures",
    "web-sys",
]

# The targets of a crate of crates/ that another may depend on.
_LIBRARIES = ["lib", "web", "server", "testing"]

# The hubs of what is shipped, each with the name of the targets built from it.
_SHIPPED = {
    "crates_web": "web",
    "crates_server": "server",
}

def _parsed(label, own):
    """The crate of crates/ that `label` is in, `own` for a label of its own package, and the target; None outside."""
    path = label.lstrip("@")
    if not path.startswith("//"):
        # "@hub//:name" is a third-party crate's.
        return None if "//" in path else (own, path.removeprefix(":"))
    package, _, target = path[2:].partition(":")
    if not package.startswith("crates/"):
        return None
    return (crate_of_package(package), target or package.split("/")[-1])

def _crates_of(labels, own):
    """The crates of crates/ that `labels` are in, each once, in their order."""
    found = {}
    for label in labels:
        parsed = _parsed(label, own)
        if parsed:
            found[parsed[0]] = True
    return found.keys()

def _rank(crate):
    """Where the crate is in the order of the crates, `cityloom_shared` under every slice and `cityloom_editor` over
    them; a name that is none of these has no place."""
    if not crate.startswith("cityloom_"):
        return None
    name = crate.removeprefix("cityloom_")
    if name == "shared_model":
        return -len(ORDER) - 1
    if name.endswith("_model"):
        # Below 0, the kernel's: in the slices' order.
        slice = name.removesuffix("_model")
        return ORDER.index(slice) - len(ORDER) if slice in ORDER else None
    if name == "shared":
        return 0
    if name == "editor":
        return len(ORDER) + 1
    return ORDER.index(name) + 1 if name in ORDER else None

def _host(kind):
    """The plugin that a plugin of kind `kind` extends; None where it extends none."""
    return kind.removeprefix("extension:") if kind.startswith("extension:") else None

def editor_faults(crate, deps, dev_deps, depends = DEPENDS, editors = EDITOR_CRATES, unused = False, plugins = PLUGINS, core_uses = CORE_STILL_USES):
    """What is wrong with the dependencies of a crate of crates/ on its others, by the slices' rules.

    Args:
        crate: Its folder's name.
        deps: The labels of what its library or program depends on.
        dev_deps: Those of what only its tests do.
        depends: The listed dependencies.
        editors: The crates the editor is made of.
        unused: Whether these are all its dependencies, so that a listed pair none of them uses is a fault.
        plugins: The plugins' categories.
        core_uses: The plugins each core slice still depends on.

    Returns:
        The faults, as strings.
    """
    if crate not in editors:
        return [
            "{}: depends on {}, an editor crate".format(crate, on)
            for on in _crates_of(deps, crate)
            if on in editors
        ]
    rank = _rank(crate)
    if rank == None:
        return ["{}: not named for a slice of ORDER, shared or editor".format(crate)]
    of = crate.removeprefix("cityloom_")
    model = of.endswith("_model")
    slice = of.removesuffix("_model")
    listed = depends.get(slice, {})
    used = {}
    faults = []
    for on_crate in _crates_of(deps + dev_deps, crate):
        below = _rank(on_crate)
        if below == None or on_crate == crate or of == "editor":
            continue
        on_name = on_crate.removeprefix("cityloom_")
        on = on_name.removesuffix("_model")
        if model and not on_name.endswith("_model"):
            faults.append("{}: depends on {}, and a model crate depends only on model crates".format(crate, on_crate))
        elif slice == "shared" and on != "shared":
            faults.append("{}: depends on {}, and depends on no slice".format(crate, on_crate))
        elif below >= rank or (on != slice and _rank("cityloom_" + on) >= _rank("cityloom_" + slice)):
            faults.append("{}: depends on {}, which is not below it".format(crate, on_crate))
        elif on != "shared" and on != slice:
            used[on] = True
            if on not in listed:
                faults.append("{}: depends on {}, which DEPENDS does not list".format(crate, on_crate))
            if on not in plugins:
                continue
            host = _host(plugins.get(slice, ""))
            if plugins[on] == "standard":
                faults.append("{}: depends on {}, a standard plugin".format(crate, on_crate))
            elif plugins.get(slice) == "standard":
                faults.append("{}: depends on {}, and a standard plugin depends on no plugin".format(crate, on_crate))
            elif _host(plugins[on]):
                faults.append("{}: depends on {}, an extension plugin".format(crate, on_crate))
            elif plugins[on] == "output":
                if host != on:
                    faults.append("{}: depends on {}, an output plugin".format(crate, on_crate))
            elif plugins.get(slice) == "output" or host:
                continue
            elif slice in plugins:
                if plugins[slice] != plugins[on]:
                    faults.append("{}: depends on {}, a plugin of another category".format(crate, on_crate))
            elif on not in core_uses.get(slice, []):
                faults.append("{}: is core, and depends on {}, a plugin".format(crate, on_crate))

    # A slice with a model crate has its dependencies split between two crates, and neither shows one to be unused.
    split = "cityloom_{}_model".format(slice) in _crates_of(deps + dev_deps, crate)
    unused = unused and not model and not split
    for on, why in listed.items():
        if not why.strip():
            faults.append("DEPENDS: {} on {} gives no reason".format(slice, on))
        if unused and on not in used:
            faults.append("DEPENDS: {} on {} is used by no target".format(slice, on))
    for on in core_uses.get(slice, []):
        if unused and on not in used:
            faults.append("CORE_STILL_USES: {} on {} is used by no target".format(slice, on))
    return faults

def target_faults(name, crate, crate_name, hub, crate_features, deps, crates = []):
    """What is wrong with a library or program of a crate of crates/, whichever crate it is.

    Args:
        name: The target.
        crate: Its crate's folder's name.
        crate_name: The crate's name, as the code has it.
        hub: The repository its third-party crates come from.
        crate_features: Its own features.
        deps: Its `deps`: the crates of crates/.
        crates: The third-party crates it names, macros among them.

    Returns:
        The faults, as strings.
    """
    at = "{}:{}".format(crate, name)
    if type(deps) != "list":
        return ["{}: cannot read its deps, which are not a list".format(at)]
    faults = []
    if crate_name != crate:
        faults.append("{}: its crate_name is {}, not its folder's name".format(crate, crate_name))
    shipped = _SHIPPED.get(hub)
    if name in _SHIPPED.values() and shipped != name:
        faults.append("{}: is built with the hub {}, not crates_{}".format(at, hub, name))
    if name != "testing" and "testing" in crate_features:
        faults.append("{}: turns on its testing feature, which only the `testing` library may".format(at))
    if shipped and "ssr" in crate_features:
        faults.append("{}: turns on its ssr feature".format(at))
    if crate.endswith("_model"):
        faults += ["{}: depends on {}, and a model crate names no browser crate".format(at, on) for on in crates if on in _BROWSER]
    for label in deps:
        parsed = _parsed(label, crate)
        if shipped and label.startswith("@") and not parsed:
            faults.append("{}: depends on {}: third-party crates are named in `crates`, from its own hub".format(at, label))
        elif not parsed or parsed[1] not in _LIBRARIES:
            faults.append("{}: depends on {}, which is not a library of crates/".format(at, label))
        elif name != "testing" and parsed[1] == "testing":
            faults.append("{}: depends on {}, which only tests and `testing` libraries may".format(at, label))
        elif shipped and parsed[1] != shipped:
            faults.append("{}: depends on {}, which is not a `{}` target".format(at, label, shipped))
    return faults
