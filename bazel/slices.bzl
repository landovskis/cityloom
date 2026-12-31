"""Editor library visibility and Rust target conventions.

DEPENDS lists consumers first. Invert it into exact package grants on the
providing libraries. Bazel checks the actual edges at analysis time, including
tests and targets declared outside the crate macros. Only target-specific
constraints (features, hubs and library variants) need macro checks.
"""

# The slices, lowest first.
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
    "cityloom_util_browser",
    "cityloom_util_design",
    "cityloom_util_design_model",
    "cityloom_util_draw_model",
    "cityloom_util_place_model",
    "cityloom_util_ports_model",
    "cityloom_util_text_model",
    "cityloom_util_view",
    "cityloom_storage",
    "cityloom_standards",
    "cityloom_standards_model",
    "cityloom_standard_qc_mtq",
    "cityloom_standard_qc_mtl",
    "cityloom_shell",
    "cityloom_street",
    "cityloom_street_map",
    "cityloom_street_model",
    "cityloom_junction",
    "cityloom_junction_model",
    "cityloom_cycling",
    "cityloom_cycling_map",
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
    "cityloom_transit_map",
    "cityloom_project",
    "cityloom_archive",
    "cityloom_share",
    "cityloom_account",
    "cityloom_map",
    "cityloom_map_model",
    "cityloom_reporting",
    "cityloom_reporting_model",
]

UTIL_CRATES = [crate for crate in EDITOR_CRATES if crate.startswith("cityloom_util_")]

# The editor's crates that are in a folder of crates/ of their own, by that folder; the others are directly in crates/.
GROUPED_CRATES = {
    "cityloom_editor": "editor",
    "cityloom_shell": "editor",
    "cityloom_ui": "editor",
    "cityloom_map": "map",
    "cityloom_map_model": "map",
    "cityloom_restriction": "restrictions",
    "cityloom_restriction_model": "restrictions",
    "cityloom_archive": "projects",
    "cityloom_share": "projects",
    "cityloom_street": "streets",
    "cityloom_street_map": "streets",
    "cityloom_street_model": "streets",
    "cityloom_junction": "streets",
    "cityloom_junction_model": "streets",
    "cityloom_presentation_street": "streets",
    "cityloom_presentation_junction": "streets",
    "cityloom_cycling": "cycling",
    "cityloom_cycling_map": "cycling",
    "cityloom_transit": "transit",
    "cityloom_transit_map": "transit",
    "cityloom_city": "city",
    "cityloom_city_model": "city",
    "cityloom_presentation": "presentation",
    "cityloom_presentation_screen": "presentation",
    "cityloom_timeline": "projects",
    "cityloom_project": "projects",
    "cityloom_place": "projects",
    "cityloom_reporting": "reporting",
    "cityloom_reporting_model": "reporting",
    "cityloom_standards": "standards",
    "cityloom_standards_model": "standards",
    "cityloom_standard_qc_mtq": "standards",
    "cityloom_standard_qc_mtl": "standards",
}

# The crates whose folder is not named for them, by their package.
RENAMED_FOLDERS = {
    "crates/util/storage": "cityloom_storage",
    "crates/editor/plugins/map": "cityloom_map_plugin",
    "crates/editor/plugins/page": "cityloom_page_plugin",
    "crates/editor/registry": "cityloom_registry",
    "crates/reporting/formats/pdf": "cityloom_report_pdf",
}

# The generated crate that lists the plugins (registry.bzl). It depends on each of them, and only cityloom_editor on it.
REGISTRY = "cityloom_registry"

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
# declares. Their order is the order the registry lists them in.
PLUGINS = {
    "street": "streets",
    "junction": "streets",
    "transit": "transit",
    "cycling": "cycling",
    "reporting": "output",
    "presentation": "output",
    "presentation_street": "extension:presentation",
    "presentation_junction": "extension:presentation",
    "presentation_screen": "extension:presentation",
    "standard_qc_mtq": "standard",
    "standard_qc_mtl": "standard",
}

# What each plugin provides beyond its words: "map", a map page of its own tools (`MAP` in the companion crate is a `MapPlugin`), or
# "standard", a design standard's figures (`STANDARD`). registry.bzl writes a list of each.
PLUGIN_PLACES = {
    "street": ["map"],
    "transit": ["map"],
    "cycling": ["map"],
    "standard_qc_mtq": ["standard"],
    "standard_qc_mtl": ["standard"],
}

# Map plugins are browser-free companions to travel plugins. Only the registries assemble them.
MAP_PLUGIN_CRATES = ["cityloom_" + name + "_map" for name, places in PLUGIN_PLACES.items() if "map" in places]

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
_STORAGE = "//crates/util/storage"
_STORAGE_TARGETS = {
    "model": "lib",
    "model_web": "web",
    "model_server": "server",
    "model_testing": "testing",
    "store": "lib",
}

# The hubs of what is shipped, each with the name of the targets built from it.
_SHIPPED = {
    "crates_web": "web",
    "crates_server": "server",
}

def _library_target(label):
    """The target name of a local library label, or None outside crates/."""
    path = label.lstrip("@")
    if not path.startswith("//"):
        # "@hub//:name" is a third-party crate's.
        return None if "//" in path else path.removeprefix(":")
    package, _, target = path[2:].partition(":")
    if not package.startswith("crates/"):
        return None
    if package == _STORAGE[2:]:
        return _STORAGE_TARGETS.get(target, target)
    return target or package.split("/")[-1]

def unreplaced_plugins(deps, replaced):
    """The faults of a test that takes the registry's `testing` library, which holds every plugin's: a plugin that the
    test keeps as `lib` among `deps` is then linked twice. `replaced` is the test's, label to label."""
    if "//crates/editor/registry:testing" not in replaced.values():
        return []
    fault = "{}: the test takes the registry's `testing` library, so it replaces this plugin's `lib` too, or links it twice"
    found = []
    for dep in deps:
        label = str(dep).lstrip("@")
        if label in replaced or not label.startswith("//crates/") or _library_target(label) != "lib":
            continue
        crate = crate_of_package(label[2:].partition(":")[0])
        if crate.removeprefix("cityloom_") in PLUGINS:
            found.append(fault.format(crate))
    return found

def editor_package(crate):
    """The absolute Bazel package of an editor crate."""
    if crate == "cityloom_storage":
        return _STORAGE
    group = "util" if crate in UTIL_CRATES else GROUPED_CRATES.get(crate)
    return "//crates/" + (group + "/" if group else "") + crate

def plugin_allows(consumer, provider):
    """Whether the plugin categories permit a DEPENDS entry."""
    kind = PLUGINS.get(provider)
    if not kind:
        return True
    source = PLUGINS.get(consumer, "")
    if kind == "standard" or kind.startswith("extension:") or source == "standard":
        return False
    if kind == "output":
        return source == "extension:" + provider
    if not source:
        return provider in CORE_STILL_USES.get(consumer, [])
    return source == kind or source == "output" or source.startswith("extension:")

def _visibility():
    """Grant each approved slice access to its providers and their models."""
    editor = editor_package("cityloom_editor") + ":__pkg__"
    grants = {crate: [editor] for crate in EDITOR_CRATES}
    grants["cityloom_editor"] = ["//visibility:private"]
    grants["cityloom_storage_model"] = [editor]
    for consumer, providers in DEPENDS.items():
        for provider, why in providers.items():
            edge = "DEPENDS: {} on {}".format(consumer, provider)
            if not why.strip():
                fail(edge + " needs a reason")
            if ORDER.index(provider) >= ORDER.index(consumer):
                fail(edge + " violates slice order")
            if not plugin_allows(consumer, provider):
                fail(edge + " violates plugin boundaries")

    for crate in EDITOR_CRATES:
        if crate == "cityloom_editor":
            continue
        model = crate.endswith("_model") or crate in MAP_PLUGIN_CRATES
        consumer = crate.removeprefix("cityloom_").removesuffix("_model")
        package = editor_package(crate) + ":__pkg__"
        providers = DEPENDS.get(consumer, {}).keys()
        if crate in MAP_PLUGIN_CRATES:
            providers = ["city", "standards"]
        for utility in UTIL_CRATES:
            if utility != crate and (not model or utility.endswith("_model")):
                grants[utility].append(package)
        for provider in providers:
            base = "cityloom_storage" if provider == "sync" else "cityloom_" + provider
            if not model:
                grants[base].append(package)
            if base + "_model" in grants:
                grants[base + "_model"].append(package)
        if crate + "_model" in grants:
            grants[crate + "_model"].append(package)

    # The registry takes every plugin and the standards' figures.
    registry = "//crates/editor/registry:__pkg__"
    for name in PLUGINS.keys() + ["standards"]:
        grants["cityloom_" + name].append(registry)
    # Map plugins and the contract use the same browser-free city read and standards as the map.
    contract = "//crates/editor/plugins/map:__pkg__"
    for provider in ["cityloom_city_model", "cityloom_standards_model", "cityloom_util_text_model"]:
        grants[provider].append(contract)
    for crate in MAP_PLUGIN_CRATES:
        grants[crate] = [registry, editor_package("cityloom_map_model") + ":__pkg__"]
    grants[REGISTRY] = [editor]

    return grants

_VISIBILITY = _visibility()

def crate_visibility(crate, target):
    """Exact consumers of an editor library. Other crates keep their existing public API."""
    if crate == "cityloom_storage":
        if target in ["store", "server"]:
            return ["//crates/server/cityloom_api:__pkg__", "//crates/server/cityloom_worker:__pkg__"]
        if target.startswith("model"):
            return _VISIBILITY["cityloom_storage_model"]
    if crate == "cityloom_map_plugin":
        consumers = MAP_PLUGIN_CRATES + ["cityloom_map", "cityloom_map_model", "cityloom_editor", "cityloom_reporting", "cityloom_reporting_model"]
        return [editor_package(name) + ":__pkg__" for name in consumers] + ["//crates/editor/registry:__pkg__"]
    if crate not in _VISIBILITY:
        return ["//visibility:public"]
    packages = _VISIBILITY[crate]
    # The share tests inspect sync records. The importer parity example and tests use the editor models.
    if target == "testing" and crate == "cityloom_storage":
        return packages + ["//crates/projects/cityloom_share:__pkg__"]
    if target == "testing" and crate in ["cityloom_city", "cityloom_junction", "cityloom_util_place_model", "cityloom_util_ports_model"]:
        return packages + ["//crates/streets/cityloom_streetmodel_builder:__pkg__"]
    return packages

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
    if crate == "cityloom_storage" and name in _STORAGE_TARGETS and name != "store":
        crate = "cityloom_storage_model"
    if crate_name != crate:
        faults.append("{}: its crate_name is {}, not its folder's name".format(crate, crate_name))
    shipped = _SHIPPED.get(hub)
    variant = _STORAGE_TARGETS.get(name, name) if crate in ["cityloom_storage", "cityloom_storage_model"] else name
    if variant in _SHIPPED.values() and shipped != variant:
        faults.append("{}: is built with the hub {}, not crates_{}".format(at, hub, name))
    if variant != "testing" and "testing" in crate_features:
        faults.append("{}: turns on its testing feature, which only the `testing` library may".format(at))
    if shipped and "ssr" in crate_features:
        faults.append("{}: turns on its ssr feature".format(at))
    if crate.endswith("_model") or crate in MAP_PLUGIN_CRATES:
        faults += ["{}: depends on {}, and a model crate names no browser crate".format(at, on) for on in crates if on in _BROWSER]
    for label in deps:
        target = _library_target(label)
        if crate == "cityloom_storage" and label.startswith(":"):
            target = _STORAGE_TARGETS.get(target, target)
        if shipped and label.startswith("@") and not target:
            faults.append("{}: depends on {}: third-party crates are named in `crates`, from its own hub".format(at, label))
        elif target not in _LIBRARIES:
            faults.append("{}: depends on {}, which is not a library of crates/".format(at, label))
        elif shipped and target != shipped:
            faults.append("{}: depends on {}, which is not a `{}` target".format(at, label, shipped))
    return faults
