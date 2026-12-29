//! What each slice may use of another, and each layer inside a slice: the dependency rule and the layers of the root
//! `CLAUDE.md`, held by tests.
//!
//! `ALLOWED` is the rule. A use of another slice by production code that no entry allows fails, and so does an entry
//! nothing uses, so the table says neither less nor more than the code does. `shared` uses no slice, whatever the table
//! says; `lib.rs`, the composition root, may use any; a folder of `src/` that is neither in `SLICES` nor `shared` fails.
//! All of it holds for every editor crate (`guard_sources`), a slice split between two being one slice: a path that
//! starts with an editor crate's name, a leading `::` or not, reads as if it started with `crate`, the crate's own name
//! included, and so does that name after `crate`, where a re-export of the whole crate would put it. So a crate or slice
//! given another name (`use cityloom_records as r;`) is held as `use crate as r;` is, and a `pub use` of another crate's
//! item is a use of it by the file that holds it; a composition root's are its own business, as all its paths are.
//!
//! `ORDER` ranks the slices, lowest first, as the crates they are to become, which cannot use one above them; `shared`
//! is below all. A composition root, of whichever crate, is above all, so no folder may use what it holds. No slice uses a
//! higher one, whatever `ALLOWED` says.
//!
//! The layer rules: in the slices of `layout_guard::LAYERED`, the model uses neither the view-model nor the view of its
//! slice, its renderers (`draw/`) use neither either, the model does not use the renderers, and the view-model does not use
//! the view; none takes the slice whole (`use crate::junction`, its glob), which
//! would open them. The library rules, in every slice: the model names neither Leptos nor the browser's crates, whether in
//! a path, an import or an attribute, nor a crate of the same family (`gloo_timers`), and nor do the renderers; the view-model may name Leptos, but
//! neither the browser's crates, even through Leptos, nor Leptos's `document()` and `window()`. The slice's `model.rs` and
//! what is under its `model/` are the model, `vm.rs` and what is under `vm/` the view-model; no other file is held to these
//! rules. `EXCEPTIONS` lets a break pass, with the reason; an entry no break matches fails, and so does a blank reason.
//!
//! A root's paths are not held, so every crate's `lib.rs` but `cityloom_editor`'s holds only `mod` (its body in another
//! file) and `use`, and no root has an `extern crate .. as`, which would give a crate a name no rule knows.
//!
//! The product's version is `cityloom_editor`'s, so only that crate's `lib.rs` reads `CARGO_PKG_VERSION`: another crate
//! would get its own. Elsewhere `env!` and `option_env!` take a string literal, so that none reads it unseen.
//!
//! The files are read from disk with Rust's own lexer (`proc_macro2`), from each crate's `lib.rs` down the `mod` declarations, so a
//! path in a macro's body (`view!`, `vec!`) counts and one in a comment or a string does not. Test code is exempt: an
//! item under `#[cfg(test)]`, and a file whose `mod` declaration is, whatever the file's name. A file that several
//! declarations of production code name, one for a crate's `testing` feature and one for its absence, is read once.
//!
//! Its limits:
//! - It reads names, not resolved items: an item one slice re-exports counts as that slice's. A root's `pub use` of a
//!   slice's item under a name of the root's own counts as that name, whichever crate the slice is in.
//! - `ALLOWED` lets a root module that is not a slice, or a function of the root, pass as a target; `ORDER` does not.
//! - It does not see a path in a string (`#[serde(with = "..")]`), or what a macro builds.
//! - Only exactly `cfg(test)` is test code: what is under `cfg(any(.., test))` is production.
//! - After the first braces of an item, a statement or a list's element under `#[cfg(test)]`, the rest of it (an `else`,
//!   a method call) is production.
//! - A generic parameter, or a closure's parameter, under `#[cfg(test)]` may hide what follows it, in other items too.
//! - Under `#[cfg(test)]`, a `<` with no space before it opens generic arguments, so a comparison or a shift rustfmt has
//!   not spaced may hide the elements after it, up to a `>`.
//! - In a macro whose elements end at anything but a `;`, a comma or braces, one under `#[cfg(test)]` may hide the next.
//! - An item of a layer that the slice's root, or another module, re-exports passes as theirs.
//! - The layer is the file's: an inline `mod model { .. }` elsewhere is in none.
//! - A bare `document()` or `window()` in a view-model counts as Leptos's, even when it is the file's own function.
//! - Leptos's `document` or `window` given as a value without a call, or called through an alias or an imported module of
//!   Leptos (`prelude::window()`), passes.
//! - A name of the code's own that begins as a library's does (`leptos_rules`, a field `web_sys`) counts as the library.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::str::FromStr;

use proc_macro2::{Delimiter, Group, Ident, Spacing, TokenStream, TokenTree};

use crate::guard_sources::{self, Sources};
use crate::i18n_guard::{is_cfg_test, is_punct};
use crate::layout_guard::LAYERED;

/// A crate's composition root, which may use any slice.
const ROOT: &str = "lib.rs";

/// The root of the crate that is the editor: the one root that holds code, and the one file that reads the product's
/// version, which is its own crate's (a slice's crate has another).
const EDITOR_ROOT: &str = "cityloom_editor/lib.rs";

/// The kernel every slice may use, and which may use no slice.
const SHARED: &str = "shared";

/// The slices: every folder of `src/` but `shared`.
const SLICES: &[&str] = &[
    "account",
    "archive",
    "city",
    "cycling",
    "junction",
    "map",
    "place",
    "presentation",
    "presentation_junction",
    "presentation_screen",
    "presentation_street",
    "project",
    "reporting",
    "restriction",
    "share",
    "shell",
    "standard_qc_mtl",
    "standard_qc_mtq",
    "standards",
    "street",
    "sync",
    "timeline",
    "transit",
];

/// The slices, lowest first: each is to be a crate that uses only those before it, and `shared`. `bazel/slices.bzl` holds
/// their crates to it, with its own copy of this list, which `guard_sources` holds equal.
pub(crate) const ORDER: &[&str] = &[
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
];

/// Any slice of `SLICES`, as an entry's `by` or as the first component of its `uses`.
const ANY: &str = "*";

/// Leptos, which a model may not name. A crate whose name goes on after a `_` is of its family.
const LEPTOS_CRATE: &str = "leptos";

/// The browser's crates, with their families, which neither a model nor a view-model may name.
const BROWSER_CRATES: &[&str] = &["web_sys", "js_sys", "gloo", "wasm_bindgen"];

/// Leptos's functions that give the browser's objects, which a view-model may not call.
const BROWSER_CALLS: &[&str] = &["document", "window"];

/// The layers, as a break names them.
const MODEL: &str = "model";
const DRAW: &str = "draw";
const VIEW_MODEL: &str = "view-model";

/// What some code may use of another slice, or a layer against its rules.
struct Entry {
    /// Who: a slice's folder, a file (`map/vm/report.rs`), or `ANY` slice.
    by: &'static [&'static str],
    /// What: module paths from the slice, each covering what is under it; `*::model` is any slice's model.
    uses: &'static [&'static str],
    why: &'static str,
}

const ALLOWED: &[Entry] = &[
    Entry { by: &[ANY], uses: &["*::model"], why: "A slice may use another slice's model." },
    Entry {
        by: &[ANY],
        uses: &["city::store", "city::projection", "city::edits"],
        why: "Any slice may use the city's documents, the projection and the edits.",
    },
    Entry {
        by: &["city/binding.rs"],
        uses: &["street::StreetHome", "junction::JunctionHome"],
        why: "The city's binding is the street and junction pages' home: it implements the ports their view-models reach their city through.",
    },
    Entry { by: &[ANY], uses: &["restriction::store"], why: "Any slice may use the kept restrictions." },
    Entry {
        by: &["restriction/on_street.rs"],
        uses: &["street::AreaCheck", "street::StreetAreas"],
        why: "The areas a street lies in are the street page's checks: it implements the port the street's view-models judge a design through.",
    },
    Entry { by: &[ANY], uses: &["sync::hub"], why: "A slice reaches the sync only through its hub and its model." },
    Entry {
        by: &["map"],
        uses: &["standards::store"],
        why: "The map page activates and reads the standards profile that is kept, so it agrees with the street and junction pages, which the composition root opens, on a design's figures.",
    },
    Entry {
        by: &["project", "share", "archive", "timeline"],
        uses: &["standards::per_project"],
        why: "A project's standards profile is one of its records (CLM-113): the project lists and tombstones it with the project's other records, a share link and a design archive carry it with the design, and a milestone records which one it was made under.",
    },
    Entry { by: &["share"], uses: &["project::copies"], why: "Opening a share link makes the copy of a shared design." },
    Entry { by: &["shell"], uses: &["sync::SyncVm"], why: "The shell builds the sync's view-model." },
    Entry {
        by: &["map", "archive"],
        uses: &["project::context"],
        why: "These ask which project a page is opened in, and the area that project's record names, which they give the city's store.",
    },
    Entry { by: &["account/mod.rs"], uses: &["archive::ArchiveVm"], why: "The account page mounts the archive panel." },
    Entry { by: &["account/mod.rs"], uses: &["archive::ArchiveView"], why: "The account page mounts the archive panel." },
    Entry {
        by: &["street/view/notes_tray.rs", "junction/view/notes_tray.rs"],
        uses: &["shell::tray"],
        why: "The notes trays of the street and junction pages use the shell's helper functions (checks_page, changes_page, tr) but not Tray itself, which is now in cityloom_ui.",
    },
    Entry { by: &["map/mod.rs", "account/mod.rs"], uses: &["shell::mount", "shell::NotesAtStart"], why: "These pages mount the shell around themselves." },
    Entry {
        by: &["street/mod.rs", "junction/mod.rs"],
        uses: &["shell::mount_with_notes", "shell::NotesAtStart"],
        why: "The two pages with a notes' tray hand which of its tabs is shown to the tray and to the shell, which remembers it.",
    },
    Entry {
        by: &["street/vm/mod.rs", "junction/vm/mod.rs", "map/vm/mod.rs"],
        uses: &["shell::Target"],
        why: "A page's view-model is the target of the shell's commands.",
    },
    Entry {
        by: &["account/mod.rs", "map/mod.rs", "street/mod.rs", "junction/mod.rs"],
        uses: &["shell::ShellPorts"],
        why: "A page keeps what its shell is handed, which the composition root makes, until the shell is mounted.",
    },
    Entry { by: &["project/in_shell.rs"], uses: &["shell::ports"], why: "The projects are what the shell asks about the page's own: they implement its port." },
    Entry { by: &["archive/vm.rs"], uses: &["shell::ports::Export"], why: "The archive is what the shell's Share menu exports with." },
    Entry { by: &["account/mod.rs"], uses: &["shell::Bare"], why: "The account page gives the shell no target." },
    Entry {
        by: &["map/vm/mod.rs", "map/vm/areas.rs", "map/view/mod.rs", "map/view/areas_view.rs"],
        uses: &["restriction::draw"],
        why: "The map draws an area's outline with the restriction slice's pure state machine.",
    },
    Entry {
        by: &["map/mod.rs"],
        uses: &["place::loader::Loader", "place::why_no_roads"],
        why: "The map page asks the place slice's loader for the roads around its place: those kept with its roads, else fetched once from the tiles and kept; the loader is the only code that reads the tile index and tiles. A map with no roads shows why the page's load could not have them, which the place slice alone knows.",
    },
    Entry {
        by: &["map/view/mod.rs"],
        uses: &["place::end_loading", "place::reword_loading"],
        why: "The map page's loader is the place slice's, kept up since the roads were got: the map takes it down once it has drawn the streets, and words it again on a switch of language meanwhile.",
    },
    Entry {
        by: &["reporting"],
        uses: &["street::draw::figure", "junction::draw::figure"],
        why: "The report draws the figures of the streets and the junctions.",
    },
    Entry {
        by: &["reporting/from_documents.rs"],
        uses: &[
            "standards::store",
            "standards::per_project",
            "city::RESOURCES",
            "junction::RESOURCES",
            "map::RESOURCES",
            "restriction::RESOURCES",
            "standards::RESOURCES",
            "street::RESOURCES",
        ],
        why: "A report built from stored documents has no page to hand it the profile in force or the words, and checks the profile can be read.",
    },
    Entry {
        by: &["project/vm.rs", "project/text.rs"],
        uses: &["place::gazetteer"],
        why: "A new project's place is chosen from the places the place slice finds.",
    },
    Entry {
        by: &["project/getting.rs"],
        uses: &["place::loader"],
        why: "The home page gets a new project's streets through the loader, the only code that asks for them.",
    },
    Entry {
        by: &["project/loading.rs"],
        uses: &["place::loader", "place::set_why_no_roads", "place::show_loading", "place::hold_loading", "place::problem_in_words"],
        why: "The pages get their project's roads before they open the city: through the place slice's loader, showing and wording it as that slice does, and telling it why there are none, for the map to show.",
    },
    Entry { by: &["project/store.rs"], uses: &["timeline::store"], why: "A project's milestones are among its records, which deleting the project blanks." },
    Entry {
        by: &["city/records.rs", "restriction/records.rs", "timeline/records.rs", "presentation/records.rs", "standards/records.rs", "project/records.rs"],
        uses: &["sync::source"],
        why: "Each slice that keeps records gives the sync their source: it implements the sync's port.",
    },
    Entry { by: &["shell/ports.rs"], uses: &["sync::source::Sources"], why: "The shell is handed the sources its sync reads through." },
    Entry {
        by: &["account/mod.rs"],
        uses: &["project::model"],
        why: "The account page is handed what travels with a design, for the archive panel it mounts.",
    },
    Entry {
        by: &["standard_qc_mtl", "standard_qc_mtq"],
        uses: &["standards::model", "standards::shipped"],
        why: "A standard plugin is a profile the standards slice lists, of that slice's figures.",
    },
    Entry { by: &["presentation_junction"], uses: &["junction::figure"], why: "A junction step shows the report's 2.5D figure." },
    Entry { by: &["presentation_street"], uses: &["street::drawing"], why: "A street step shows the report's 2.5D figures where the browser can draw no map." },
    Entry { by: &["presentation_junction", "presentation_street"], uses: &["presentation::step"], why: "A step plugin implements the presentation's port." },
    Entry {
        by: &["presentation_screen"],
        uses: &["presentation::format", "presentation::step", "presentation::store", "presentation::talk"],
        why: "Full screen implements the presentation's port and delivers its talk.",
    },
];

/// The breaks of a layer's rules that are let pass, if any.
const EXCEPTIONS: &[Entry] = &[];

/// A use of another slice. Their order is by file, then line, then path.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Use {
    file: String,
    line: usize,
    /// From the slice, without `crate::`: `city::store::CityStore`, `city::store::*`. The crate's root is `crate`.
    path: String,
}

/// A use a layer's rules do not allow its file. Their order is their uses'.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Break {
    used: Use,
    /// `model` or `view-model`.
    layer: &'static str,
}

/// What a path is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// From the crate's root.
    Crate,
    /// From the crate's root, after `in`, as in a visibility.
    Visibility,
    /// From Leptos or a crate of the browser's.
    Library,
    /// `document` or `window` called by its name alone.
    Call,
}

/// A path production code holds.
struct Reading {
    file: String,
    line: usize,
    /// From the crate's root or the library.
    path: Vec<String>,
    kind: Kind,
    /// Whether it opens what it names to other names: an alias, or `self` in a group.
    opens: bool,
}

impl Reading {
    fn used(&self, path: String) -> Use {
        Use { file: self.file.clone(), line: self.line, path }
    }
}

/// Every use of another slice by production code, sorted, each once.
fn uses(sources: &Sources) -> Vec<Use> {
    sorted(readings(sources).iter().filter_map(use_of_another))
}

/// The uses of what ranks above their file: a slice later in `ORDER`, or what the composition root holds, which ranks
/// above them all. A file in no ranked folder, as `shared`'s are, is below every slice.
fn upward(sources: &Sources) -> Vec<Use> {
    let rank = |slice: &str| ORDER.iter().position(|ranked| *ranked == slice);
    let mut found = sorted(readings(sources).iter().filter_map(|reading| use_of_another(reading).or_else(|| use_of_root(reading))));
    found.retain(|u| {
        let used = u.path.split("::").next().and_then(rank).unwrap_or(ORDER.len());
        folder(&u.file).and_then(rank).is_none_or(|own| used > own)
    });
    found
}

/// The use `reading` is, if it is from a folder of `src/` of what is in neither a slice nor `shared`, so in the
/// composition root: an item, an import or a module of its own.
fn use_of_root(reading: &Reading) -> Option<Use> {
    folder(&reading.file)?;
    let first = reading.path.first().filter(|_| matches!(reading.kind, Kind::Crate | Kind::Visibility))?;
    (first != SHARED && !SLICES.contains(&first.as_str())).then(|| reading.used(reading.path.join("::")))
}

/// Every path production code holds.
fn readings(sources: &Sources) -> Vec<Reading> {
    read_all(sources).1
}

/// The files of `sources` that production code is read from, and every path they hold.
fn read_all(sources: &Sources) -> (BTreeSet<&str>, Vec<Reading>) {
    let crates = editor_crates(sources);
    let (mut files, mut found) = (BTreeSet::new(), Vec::new());
    for root in sources.keys().filter(|file| is_root(file)) {
        read(sources, &crates, root, &[], &mut files, &mut found);
    }
    (files, found)
}

/// The names of the editor's crates, from their roots: in production `guard_sources::CRATES`, each of which has one.
fn editor_crates(sources: &Sources) -> Vec<&str> {
    sources.keys().filter(|file| is_root(file)).filter_map(|file| file.split_once('/')).map(|(krate, _)| krate).collect()
}

/// Whether `file` is a crate's composition root: `lib.rs`, or `<crate>/lib.rs` as `guard_sources` keys it.
fn is_root(file: &str) -> bool {
    file == ROOT || file.split_once('/').is_some_and(|(krate, rest)| rest == ROOT && krate != SHARED && !SLICES.contains(&krate))
}

/// `found` in order, each once.
fn sorted<T: Ord>(found: impl Iterator<Item = T>) -> Vec<T> {
    let mut found: Vec<T> = found.collect();
    found.sort();
    found.dedup();
    found
}

/// The use `reading` is, if it is of another slice, or of the crate's root itself when it opens it to other names. The
/// composition roots' are their own business.
fn use_of_another(reading: &Reading) -> Option<Use> {
    if is_root(&reading.file) || !matches!(reading.kind, Kind::Crate | Kind::Visibility) {
        return None;
    }
    let path = match reading.path.as_slice() {
        [] if reading.opens => "crate".to_string(),
        [star] if star == "*" => "crate::*".to_string(),
        [slice, ..] if SLICES.contains(&slice.as_str()) && folder(&reading.file) != Some(slice) => reading.path.join("::"),
        _ => return None,
    };
    Some(reading.used(path))
}

/// The break `reading` is, if its file is in a layer whose rules do not allow it.
fn break_by(reading: &Reading) -> Option<Break> {
    let layer = layer(&reading.file)?;
    let breaks = match reading.kind {
        Kind::Crate | Kind::Visibility => breaks_layer(layer, reading),
        Kind::Library => layer != VIEW_MODEL || reaches_browser(&reading.path),
        Kind::Call => layer == VIEW_MODEL,
    };
    breaks.then(|| Break { used: reading.used(reading.path.join("::")), layer })
}

/// Whether `reading`, a path of the crate in a file of `layer`, is of a layer of its own slice that `layer` may not use, or
/// takes the slice whole.
fn breaks_layer(layer: &str, reading: &Reading) -> bool {
    let [slice, rest @ ..] = reading.path.as_slice() else { return false };
    if folder(&reading.file) != Some(slice) || !LAYERED.contains(&slice.as_str()) {
        return false;
    }
    match rest {
        [] => reading.kind != Kind::Visibility,
        [next, ..] => next == "*" || next == "view" || next == "vm" && layer != VIEW_MODEL || next == "draw" && layer == MODEL,
    }
}

/// Whether `path`, of a library, names a crate of the browser's, through Leptos or not, or is of Leptos's `document` or
/// `window`.
fn reaches_browser(path: &[String]) -> bool {
    path.iter().any(|name| is_browser(name)) || path.last().is_some_and(|name| BROWSER_CALLS.contains(&name.as_str()))
}

/// Adds `file`, which is `module`, to `files` and its paths to `found`, and so on for the files of the modules it
/// declares. A file already in `files` is left as it is.
fn read<'a>(sources: &'a Sources, crates: &[&str], file: &'a str, module: &[String], files: &mut BTreeSet<&'a str>, found: &mut Vec<Reading>) {
    if !files.insert(file) {
        return;
    }
    let stream = TokenStream::from_str(&sources[file]).unwrap_or_else(|e| panic!("{} does not lex: {e}", guard_sources::path(file)));
    Reader { sources, crates, file, files, found }.walk(stream, module);
}

/// What reads one file.
struct Reader<'a, 'b> {
    sources: &'a Sources,
    /// The editor crates' names.
    crates: &'b [&'b str],
    file: &'a str,
    files: &'b mut BTreeSet<&'a str>,
    found: &'b mut Vec<Reading>,
}

impl Reader<'_, '_> {
    /// Reads the production code of `stream`, which stands in `module`.
    fn walk(&mut self, stream: TokenStream, module: &[String]) {
        let t: Vec<TokenTree> = stream.into_iter().collect();
        let mut i = 0;
        while i < t.len() {
            i = self.step(&t, i, module);
        }
    }

    /// Reads what begins at `t[i]`, and gives where it ends.
    fn step(&mut self, t: &[TokenTree], i: usize, module: &[String]) -> usize {
        if is_punct(&t[i], '#') && t.get(i + 1).is_some_and(is_cfg_test) {
            return after_test_code(t, i + 2);
        }
        if let Some(end) = self.declaration(t, i, module) {
            return end;
        }
        if starts_path(t, i) || self.starts_crate(t, i) {
            let kind = if i >= 1 && is_word(&t[i - 1], "in") { Kind::Visibility } else { Kind::Crate };
            return self.path(t, i, module, kind, false);
        }
        if starts_library(t, i) {
            return self.path(t, i, &[], Kind::Library, false);
        }
        if is_bare_call(t, i) {
            self.keep(t[i].span().start().line, &[t[i].to_string()], Kind::Call, false);
        }
        if let TokenTree::Group(group) = &t[i] {
            self.walk(group.stream(), module);
        }
        i + 1
    }

    /// Reads the module that a `mod` at `t[i]` declares in `module`, if there is one, and gives where it ends.
    fn declaration(&mut self, t: &[TokenTree], i: usize, module: &[String]) -> Option<usize> {
        let [keyword, TokenTree::Ident(name), body, ..] = &t[i..] else { return None };
        if !is_word(keyword, "mod") {
            return None;
        }
        let mut inner = module.to_vec();
        inner.push(bare(name));
        if let Some(group) = braced(body) {
            self.walk(group.stream(), &inner);
        } else if is_punct(body, ';') {
            self.declared(&inner);
        } else {
            return None;
        }
        Some(i + 3)
    }

    /// Reads the file of `module`, which this file declares.
    fn declared(&mut self, module: &[String]) {
        let path = module.join("/");
        let files = [format!("{path}.rs"), format!("{path}/mod.rs")];
        let Some((file, _)) = files.iter().find_map(|file| self.sources.get_key_value(file)) else {
            panic!("{} declares the module {}, which has no file", guard_sources::path(self.file), module.join("::"));
        };
        read(self.sources, self.crates, file, module, self.files, self.found);
    }

    /// Whether `name` is an editor crate's.
    fn is_editor_crate(&self, name: &Ident) -> bool {
        self.crates.iter().any(|krate| name == krate)
    }

    /// Whether `t[i]` is an editor crate's name that begins a path or is given an alias. A `::` before it does not matter:
    /// a path that holds the name further on is read as the crate's too, which can only refuse more.
    fn starts_crate(&self, t: &[TokenTree], i: usize) -> bool {
        let TokenTree::Ident(name) = &t[i] else { return false };
        self.is_editor_crate(name) && !follows_dot(t, i) && (is_separator(t, i + 1) || t.get(i + 1).is_some_and(|next| is_word(next, "as")))
    }

    /// Finds what the path of `kind` at `t[i]` names, from `from` (a group's names are `grouped`), and gives where the path
    /// ends.
    fn path(&mut self, t: &[TokenTree], mut i: usize, from: &[String], kind: Kind, grouped: bool) -> usize {
        let mut at = from.to_vec();
        while let Some(part) = t.get(i) {
            let mut opens = false;
            match part {
                TokenTree::Ident(name) if name == "crate" || self.is_editor_crate(name) => at.clear(),
                TokenTree::Ident(name) if name == "self" => opens = grouped,
                TokenTree::Ident(name) if name == "super" => {
                    at.pop();
                }
                TokenTree::Ident(name) => at.push(bare(name)),
                star if is_punct(star, '*') => at.push("*".to_string()),
                group => {
                    let Some(group) = braced(group) else { return i };
                    self.names(group, &at, kind);
                    return i + 1;
                }
            }
            i += 1;
            if is_separator(t, i) && t.get(i + 2).is_some_and(is_part) {
                i += 2;
                continue;
            }
            opens |= t.get(i).is_some_and(|next| is_word(next, "as"));
            self.keep(part.span().start().line, &at, kind, opens);
            return i;
        }
        i
    }

    /// Finds what each name of the group of a path of `kind` names, from `from`.
    fn names(&mut self, group: &Group, from: &[String], kind: Kind) {
        let t: Vec<TokenTree> = group.stream().into_iter().collect();
        let mut i = 0;
        while i < t.len() {
            i = self.path(&t, i, from, kind, true);
            // An alias changes nothing in what is used.
            i += t[i..].iter().take_while(|x| !is_punct(x, ',')).count() + 1;
        }
    }

    fn keep(&mut self, line: usize, path: &[String], kind: Kind, opens: bool) {
        self.found.push(Reading { file: self.file.to_string(), line, path: path.to_vec(), kind, opens });
    }
}

/// Where what is under a `#[cfg(test)]` ends, from what follows it: an item or a statement at its `;` or its braces, a
/// field or a struct literal's entry at its comma, anything else (an element of a list, a match arm, an expression
/// statement, a macro) at the first of the three. Without a comma outside `<..>`, the first comma is the one.
fn after_test_code(t: &[TokenTree], start: usize) -> usize {
    let begin = after_visibility(t, start);
    let field = is_field(t, begin);
    let item = is_item(t, begin);
    let mut depth = 0_usize;
    let mut first_comma = None;
    for i in begin..t.len() {
        if is_punct(&t[i], ';') || !field && braced(&t[i]).is_some() {
            return i + 1;
        }
        if opens_angle(t, i) {
            depth += 1;
        } else if is_punct(&t[i], '>') && !is_joint(&t[i - 1], '-') && !is_joint(&t[i - 1], '=') {
            depth = depth.saturating_sub(1);
        } else if is_punct(&t[i], ',') && !item {
            if depth == 0 {
                return i + 1;
            }
            first_comma.get_or_insert(i + 1);
        }
    }
    first_comma.unwrap_or(t.len())
}

/// Where the attributes and the visibility at `t[i]` end.
fn after_visibility(t: &[TokenTree], mut i: usize) -> usize {
    while t.get(i).is_some_and(|x| is_punct(x, '#')) {
        i += 2;
    }
    if t.get(i).is_some_and(|x| is_word(x, "pub")) {
        i += 1;
        if t.get(i).is_some_and(parenthesized) {
            i += 1;
        }
    }
    i
}

/// Whether a field or a struct literal's entry is at `t[i]`: a name and one `:`.
fn is_field(t: &[TokenTree], i: usize) -> bool {
    matches!(t.get(i), Some(TokenTree::Ident(_))) && t.get(i + 1).is_some_and(|x| is_punct(x, ':')) && !is_separator(t, i + 1)
}

/// Whether an item or a statement with a keyword of its own is at `t[i]`, so it has a `;` or braces and a comma before
/// them does not end it. The types `fn(..)` and `for<..> fn(..)` are neither.
fn is_item(t: &[TokenTree], mut i: usize) -> bool {
    const WORDS: &[&str] = &["use", "mod", "impl", "struct", "enum", "trait", "type", "const", "static", "let", "if", "match", "for", "while", "loop"];
    while t.get(i).is_some_and(|x| ["async", "unsafe", "extern"].iter().any(|word| is_word(x, word))) {
        i += 1;
        if is_word(&t[i - 1], "extern") && matches!(t.get(i), Some(TokenTree::Literal(_))) {
            i += 1;
        }
    }
    let (Some(word), Some(next)) = (t.get(i), t.get(i + 1)) else { return false };
    if is_word(word, "fn") {
        return !parenthesized(next);
    }
    WORDS.iter().any(|w| is_word(word, w)) && !(is_word(word, "for") && is_punct(next, '<'))
}

/// Whether `t[i]` opens generic arguments: a `<` right after what it belongs to, or after another that opens them. A
/// comparison or a shift has a space before it.
fn opens_angle(t: &[TokenTree], i: usize) -> bool {
    is_punct(&t[i], '<') && if is_joint(&t[i - 1], '<') { opens_angle(t, i - 1) } else { t[i - 1].span().end() == t[i].span().start() }
}

/// Whether a path from the crate, this module or the one above begins at `t[i]`.
fn starts_path(t: &[TokenTree], i: usize) -> bool {
    let above = is_word(&t[i], "crate") || is_word(&t[i], "super");
    if !above && !is_word(&t[i], "self") || i >= 2 && is_separator(t, i - 2) {
        return false;
    }
    is_separator(t, i + 1) || above && t.get(i + 1).is_some_and(|x| is_word(x, "as"))
}

/// Whether Leptos or a crate of the browser's is named at `t[i]`, with a path after it or not. A field or a method is not
/// one; what follows a `::` is, as in `::web_sys`.
fn starts_library(t: &[TokenTree], i: usize) -> bool {
    let TokenTree::Ident(name) = &t[i] else { return false };
    let name = bare(name);
    (is_of(LEPTOS_CRATE, &name) || is_browser(&name)) && !follows_dot(t, i)
}

/// Whether `document()` or `window()` is at `t[i]`, called by its name alone.
fn is_bare_call(t: &[TokenTree], i: usize) -> bool {
    let called = matches!(t.get(i + 1), Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis && g.stream().is_empty());
    let declared = i >= 1 && is_word(&t[i - 1], "fn");
    let in_path = i >= 2 && is_separator(t, i - 2);
    called && BROWSER_CALLS.iter().any(|name| is_word(&t[i], name)) && !declared && !in_path && !follows_dot(t, i)
}

/// Whether `t[i]` follows a `.`, and not the `..` of a range.
fn follows_dot(t: &[TokenTree], i: usize) -> bool {
    i >= 1 && is_punct(&t[i - 1], '.') && !(i >= 2 && is_joint(&t[i - 2], '.'))
}

/// Whether `name` is the crate `library` or one of its family: its name, then `_` and more.
fn is_of(library: &str, name: &str) -> bool {
    name.strip_prefix(library).is_some_and(|rest| rest.is_empty() || rest.starts_with('_'))
}

fn is_browser(name: &str) -> bool {
    BROWSER_CRATES.iter().any(|library| is_of(library, name))
}

/// Whether `t` can follow a `::` in a path: a name, a glob or a group. A turbofish cannot, so the path stops before it.
fn is_part(t: &TokenTree) -> bool {
    matches!(t, TokenTree::Ident(_)) || is_punct(t, '*') || braced(t).is_some()
}

/// Whether `t[i]` begins a `::`.
fn is_separator(t: &[TokenTree], i: usize) -> bool {
    matches!(t.get(i..), Some([a, b, ..]) if is_joint(a, ':') && is_punct(b, ':'))
}

/// Whether `t` is `c` with another punctuation mark right after it.
fn is_joint(t: &TokenTree, c: char) -> bool {
    matches!(t, TokenTree::Punct(p) if p.as_char() == c && p.spacing() == Spacing::Joint)
}

fn is_word(t: &TokenTree, word: &str) -> bool {
    matches!(t, TokenTree::Ident(name) if name == word)
}

fn braced(t: &TokenTree) -> Option<&Group> {
    match t {
        TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => Some(g),
        _ => None,
    }
}

fn parenthesized(t: &TokenTree) -> bool {
    matches!(t, TokenTree::Group(g) if g.delimiter() == Delimiter::Parenthesis)
}

/// The name without the `r#` a raw identifier has.
fn bare(name: &Ident) -> String {
    name.to_string().trim_start_matches("r#").to_string()
}

/// The folder of `src/` that `file` is in: its slice's, or `shared`. A file at the top of `src/`, a crate's root among
/// them, is in none.
fn folder(file: &str) -> Option<&str> {
    file.split_once('/').filter(|_| !is_root(file)).map(|(folder, _)| folder)
}

/// The layer of its slice that `file` is in, if it is in one the rules hold.
fn layer(file: &str) -> Option<&'static str> {
    let (slice, rest) = file.split_once('/')?;
    if !SLICES.contains(&slice) {
        return None;
    }
    // the presenting page's view-model and the offline one, beside the panel's `vm.rs`
    if file == "presentation/talk.rs" || file == "presentation_screen/present.rs" || file == "presentation_screen/offline_vm.rs" {
        return Some(VIEW_MODEL);
    }
    match rest.split('/').next()? {
        "model" | "model.rs" => Some(MODEL),
        "vm" | "vm.rs" => Some(VIEW_MODEL),
        // a folder only: `restriction/draw.rs` is a view
        "draw" if rest.contains('/') => Some(DRAW),
        _ => None,
    }
}

/// Whether an entry's `by` names `file`.
fn names(by: &str, file: &str) -> bool {
    by == file || folder(file).is_some_and(|folder| by == folder || by == ANY && SLICES.contains(&folder))
}

/// Whether an entry's `pattern` covers `path`, component by component. Nothing covers the crate's root.
fn covers(pattern: &str, path: &str) -> bool {
    let mut path = path.split("::");
    let mut pattern = pattern.split("::");
    let same_slice = path.next().is_some_and(|slice| SLICES.contains(&slice) && pattern.next().is_some_and(|p| p == ANY || p == slice));
    same_slice && pattern.all(|p| path.next() == Some(p))
}

/// What is wrong with each use that `allowed` does not let its file make, in the order of `uses`.
fn refused(uses: &[Use], allowed: &[Entry]) -> Vec<String> {
    let may = |u: &Use| allowed.iter().any(|e| e.by.iter().any(|by| names(by, &u.file)) && e.uses.iter().any(|pattern| covers(pattern, &u.path)));
    uses.iter()
        .filter(|u| folder(&u.file) == Some(SHARED) || !may(u))
        .map(|u| format!("src/{}:{}: uses {}, which ALLOWED does not let it use", u.file, u.line, u.path))
        .collect()
}

/// Each pair of who and what in `allowed` that no use matches, in the table's order.
fn dead(uses: &[Use], allowed: &[Entry]) -> Vec<String> {
    pairs(allowed)
        .filter(|(by, pattern)| !uses.iter().any(|u| names(by, &u.file) && covers(pattern, &u.path)))
        .map(|(by, pattern)| format!("ALLOWED: nothing in {by} uses {pattern}"))
        .collect()
}

/// Each pair of who and what in `entries`, in the table's order.
fn pairs(entries: &[Entry]) -> impl Iterator<Item = (&'static str, &'static str)> {
    entries.iter().flat_map(|e| e.by.iter().flat_map(|by| e.uses.iter().map(move |pattern| (*by, *pattern))))
}

/// Every break of a layer rule or a library rule by production code, sorted, each once.
fn broken(sources: &Sources) -> Vec<Break> {
    sorted(readings(sources).iter().filter_map(break_by))
}

/// Whether an exception's `by` and `pattern` let `broken` pass: the file is named, and the path begins with the pattern,
/// component by component.
fn excepts(by: &str, pattern: &str, broken: &Break) -> bool {
    let mut path = broken.used.path.split("::");
    names(by, &broken.used.file) && pattern.split("::").all(|p| path.next() == Some(p))
}

/// What is wrong with each break that no entry of `exceptions` lets pass, in their order.
fn unexcepted(breaks: &[Break], exceptions: &[Entry]) -> Vec<String> {
    breaks
        .iter()
        .filter(|b| !pairs(exceptions).any(|(by, pattern)| excepts(by, pattern, b)))
        .map(|Break { used, layer }| format!("src/{}:{}: uses {}, which a {layer} may not use", used.file, used.line, used.path))
        .collect()
}

/// Each pair of who and what in `exceptions` that no break matches, in the table's order, then each entry without a
/// reason.
fn faulty(breaks: &[Break], exceptions: &[Entry]) -> Vec<String> {
    let idle = pairs(exceptions)
        .filter(|(by, pattern)| !breaks.iter().any(|b| excepts(by, pattern, b)))
        .map(|(by, pattern)| format!("EXCEPTIONS: nothing in {by} breaks a rule with {pattern}"));
    let unexplained = exceptions.iter().filter(|e| e.why.trim().is_empty()).map(|e| format!("EXCEPTIONS: no reason for what {:?} may use: {:?}", e.by, e.uses));
    idle.chain(unexplained).collect()
}

/// `messages` as lines, the file a line starts with (`src/<path>:`) by its path from the repository's root.
fn located(messages: &[String]) -> String {
    let locate = |message: &String| match message.strip_prefix("src/").and_then(|rest| rest.split_once(':')) {
        Some((file, rest)) => format!("{}:{rest}", guard_sources::path(file)),
        None => message.clone(),
    };
    messages.iter().map(locate).collect::<Vec<_>>().join("\n")
}

/// The composition root's tests of what spans several slices, a folder of its `src/` that is no slice.
const ACROSS: &str = "across";

/// The folders of `src` that are neither a slice, `shared` nor `across`, sorted. A hidden one is the system's or an editor's.
fn unknown_folders(src: &Path) -> Vec<String> {
    let mut unknown = Vec::new();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        if entry.file_type().unwrap().is_dir() && !name.starts_with('.') && name != SHARED && name != ACROSS && !SLICES.contains(&name.as_str()) {
            unknown.push(name);
        }
    }
    unknown.sort();
    unknown
}

/// Where `sources` read the version of the crate that holds them, other than in the root that hands it on: test code
/// too, which would expect the wrong one. A variable named by anything but a string (`concat!`, a macro's `$n`) may be
/// the version, so it is one.
fn version_readers(sources: &Sources) -> Vec<String> {
    let mut found = Vec::new();
    for (file, text) in sources.iter().filter(|(file, _)| *file != EDITOR_ROOT) {
        let stream = TokenStream::from_str(text).unwrap_or_else(|e| panic!("{} does not lex: {e}", guard_sources::path(file)));
        let mut lines = Vec::new();
        version_lines(stream, &mut lines);
        found.extend(
            lines.into_iter().map(|line| {
                format!("src/{file}:{line}: reads the version of its own crate, or a variable no string names; only {EDITOR_ROOT} reads the version")
            }),
        );
    }
    found
}

/// Adds to `lines` the line of each `env!` or `option_env!` in `stream` of a variable of the package's version, or of
/// one not named by a string literal.
fn version_lines(stream: TokenStream, lines: &mut Vec<usize>) {
    let t: Vec<TokenTree> = stream.into_iter().collect();
    for (i, token) in t.iter().enumerate() {
        if let TokenTree::Group(group) = token {
            version_lines(group.stream(), lines);
        }
        let [TokenTree::Ident(name), bang, TokenTree::Group(arguments), ..] = &t[i..] else { continue };
        if (name == "env" || name == "option_env")
            && is_punct(bang, '!')
            && !arguments.stream().into_iter().next().is_some_and(|first| names_another_variable(&first))
        {
            lines.push(name.span().start().line);
        }
    }
}

/// Whether `argument` is a string literal that names a variable other than the package's version.
fn names_another_variable(argument: &TokenTree) -> bool {
    let TokenTree::Literal(literal) = argument else { return false };
    let text = literal.to_string();
    text.starts_with(['"', 'r']) && !text.contains("CARGO_PKG_VERSION")
}

/// What is wrong with the crates' roots in `sources`. A root's paths are its own business, so every root but the
/// editor's holds only `mod` and `use` (a model crate's may declare a module inline, holding the same); and no root, the editor's included, gives a crate another name by
/// `extern crate .. as`. A line with both faults has the second's message.
fn root_faults(sources: &Sources) -> Vec<String> {
    let mut found = Vec::new();
    for file in sources.keys().filter(|file| is_root(file)) {
        let stream = TokenStream::from_str(&sources[file]).unwrap_or_else(|e| panic!("{} does not lex: {e}", guard_sources::path(file)));
        let mut faults = BTreeMap::new();
        if file != EDITOR_ROOT {
            let inline = file.ends_with("_model/lib.rs");
            faults.extend(other_items(stream.clone(), inline).into_iter().map(|line| (line, "holds more than `mod` and `use`, which this root may not")));
        }
        let mut renamed = Vec::new();
        renamed_crates(stream, &mut renamed);
        faults.extend(renamed.into_iter().map(|line| (line, "gives a crate another name")));
        found.extend(faults.into_iter().map(|(line, fault)| format!("src/{file}:{line}: {fault}")));
    }
    found
}

/// Adds to `lines` the line of each `extern crate .. as` in `stream`, public or not.
fn renamed_crates(stream: TokenStream, lines: &mut Vec<usize>) {
    let t: Vec<TokenTree> = stream.into_iter().collect();
    for (i, token) in t.iter().enumerate() {
        if let TokenTree::Group(group) = token {
            renamed_crates(group.stream(), lines);
        }
        if let [external, krate, _, alias, ..] = &t[i..]
            && is_word(external, "extern")
            && is_word(krate, "crate")
            && is_word(alias, "as")
        {
            lines.push(external.span().start().line);
        }
    }
}

/// The line of each item of `stream` that is neither a `use` nor a `mod` whose body is another file, nor, where
/// `inline`, a `mod` whose braces hold only such items.
fn other_items(stream: TokenStream, inline: bool) -> Vec<usize> {
    let t: Vec<TokenTree> = stream.into_iter().collect();
    let mut lines = Vec::new();
    let mut i = 0;
    while i < t.len() {
        // An attribute of the crate's own, `#![..]`; `after_visibility` passes an item's.
        if is_punct(&t[i], '#') && t.get(i + 1).is_some_and(|x| is_punct(x, '!')) {
            i += 3;
            continue;
        }
        let at = after_visibility(&t, i);
        let Some(word) = t.get(at) else { break };
        let module = is_word(word, "mod") && t.get(at + 2).is_some_and(|x| is_punct(x, ';'));
        let body = if inline && is_word(word, "mod") { t.get(at + 2).and_then(braced) } else { None };
        if let Some(body) = body {
            lines.extend(other_items(body.stream(), inline));
        } else if !module && !is_word(word, "use") {
            lines.push(word.span().start().line);
        }
        // An item ends at its `;` or, but for a `use`, at its braces, with the `;` some have after them.
        let ends = |x: &TokenTree| is_punct(x, ';') || !is_word(word, "use") && braced(x).is_some();
        i = t[at..].iter().position(ends).map_or(t.len(), |end| at + end + 1);
        i += usize::from(t.get(i).is_some_and(|x| is_punct(x, ';')));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[(&str, &str)]) -> Sources {
        files.iter().map(|(path, text)| (path.to_string(), text.to_string())).collect()
    }

    /// A model crate declares its slice inline, so that its files do not take the paths of the slice's own crate.
    #[test]
    fn a_model_crate_s_root_may_declare_its_modules_inline() {
        let root = "pub mod street {\n    pub mod model;\n    pub use cityloom_sync_model::sync;\n}\n";
        assert_eq!(root_faults(&tree(&[("cityloom_street_model/lib.rs", root)])), Vec::<String>::new());
        let logic = "pub mod street {\n    pub fn open() {}\n}\n";
        let found = root_faults(&tree(&[("cityloom_street_model/lib.rs", logic)]));
        assert_eq!(found, ["src/cityloom_street_model/lib.rs:2: holds more than `mod` and `use`, which this root may not"]);
        // No other crate's may.
        assert_eq!(root_faults(&tree(&[("cityloom_street/lib.rs", root)])).len(), 1);
    }

    /// Both crates of a split slice are read: the model's inline declaration does not hide the slice's `mod.rs`.
    #[test]
    fn both_crates_of_a_split_slice_are_read() {
        let sources = tree(&[
            ("cityloom_editor/lib.rs", ""),
            ("cityloom_junction_model/lib.rs", "pub mod junction {\n    pub mod model;\n}\n"),
            ("cityloom_junction/lib.rs", "pub mod junction;\n"),
            ("junction/mod.rs", "fn f() { crate::reporting::vm::open(); }\n"),
            ("junction/model/mod.rs", "fn f() { crate::map::model::open(); }\n"),
        ]);
        let used: Vec<String> = upward(&sources).into_iter().map(|u| u.path).collect();
        assert_eq!(used, ["reporting::vm::open", "map::model::open"]);
    }

    /// The line and path of each use in `junction/mod.rs` holding `code`.
    fn found(code: &str) -> Vec<(usize, String)> {
        uses(&tree(&[("lib.rs", "mod junction;"), ("junction/mod.rs", code)]))
            .into_iter()
            .map(|u| {
                assert_eq!(u.file, "junction/mod.rs");
                (u.line, u.path)
            })
            .collect()
    }

    fn at(expected: &[(usize, &str)]) -> Vec<(usize, String)> {
        expected.iter().map(|(line, path)| (*line, path.to_string())).collect()
    }

    fn used(file: &str, line: usize, path: &str) -> Use {
        Use { file: file.to_string(), line, path: path.to_string() }
    }

    fn one(file: &str, path: &str) -> Use {
        used(file, 1, path)
    }

    /// Holds that `allowed` refuses each of `no` with its own message, and lets each of `yes` pass.
    fn holds(allowed: &[Entry], no: &[(&str, &str)], yes: &[(&str, &str)]) {
        for (file, path) in no {
            let message = format!("src/{file}:1: uses {path}, which ALLOWED does not let it use");
            assert_eq!(refused(&[one(file, path)], allowed), [message]);
        }
        for (file, path) in yes {
            assert_eq!(refused(&[one(file, path)], allowed), Vec::<String>::new(), "{file} may use {path}");
        }
    }

    #[test]
    fn the_present_view_model_is_one_file_of_one_slice() {
        assert_eq!(layer("presentation_screen/present.rs"), Some(VIEW_MODEL));
        assert_eq!(layer("street/present.rs"), None, "a file of that name elsewhere is no view-model for it");
    }

    #[test]
    fn a_plain_use_of_another_slice_is_found() {
        let code = "use crate::street::vm::StreetVm;\nuse crate::junction::vm::JunctionVm;\nuse crate::shared::units::Units;\nuse crate::json;\n";
        assert_eq!(found(code), at(&[(1, "street::vm::StreetVm")]));
    }

    #[test]
    fn every_name_of_a_grouped_and_nested_use_is_found_on_its_line() {
        let code = "use crate::{\n    city::edits,\n    street::{model::Street, vm::{StreetVm, keys}},\n    shared::units::Units,\n};\n";
        assert_eq!(found(code), at(&[(2, "city::edits"), (3, "street::model::Street"), (3, "street::vm::StreetVm"), (3, "street::vm::keys")]));
    }

    #[test]
    fn self_in_a_group_is_the_module_itself() {
        let code = "use crate::city::edits::{self, Draft};\nuse crate::street::{self};\nuse crate::junction::vm::{self};\n";
        assert_eq!(found(code), at(&[(1, "city::edits"), (1, "city::edits::Draft"), (2, "street")]));
    }

    #[test]
    fn an_alias_does_not_hide_a_use() {
        let code = "use crate::street::vm::StreetVm as Vm;\nuse crate::city as town;\nuse crate::sync::model::{self as sync, Kind as K};\nuse crate as root;\nuse crate::{self as top};\n";
        let expected = [(1, "street::vm::StreetVm"), (2, "city"), (3, "sync::model"), (3, "sync::model::Kind"), (4, "crate"), (5, "crate")];
        assert_eq!(found(code), at(&expected));
    }

    #[test]
    fn a_glob_is_a_use_of_what_it_opens() {
        let code = "use crate::street::vm::*;\nuse crate::city::{store::*, edits};\nuse crate::*;\nuse crate::junction::vm::*;\n";
        assert_eq!(found(code), at(&[(1, "street::vm::*"), (2, "city::edits"), (2, "city::store::*"), (3, "crate::*")]));
    }

    #[test]
    fn a_path_written_in_place_is_found() {
        let code = "fn f(vm: &crate::street::vm::StreetVm) -> u32 {\n    let n = crate::city::store::open::<u32>(1);\n    vec![crate::sync::hub::flush()];\n    <crate::street::model::Street as Default>::default().n + n\n}\n";
        let expected = [(1, "street::vm::StreetVm"), (2, "city::store::open"), (3, "sync::hub::flush"), (4, "street::model::Street")];
        assert_eq!(found(code), at(&expected));
    }

    #[test]
    fn a_path_inside_view_is_found() {
        let code = "fn f() -> impl IntoView {\n    view! {\n        <section class=\"x\">\n            <crate::street::view::Panel vm=vm on:click=move |_| crate::sync::hub::flush()/>\n            {move || crate::city::store::name()}\n        </section>\n    }\n}\n";
        assert_eq!(found(code), at(&[(4, "street::view::Panel"), (4, "sync::hub::flush"), (5, "city::store::name")]));
    }

    #[test]
    fn a_super_path_is_found_only_when_it_leaves_the_slice() {
        let leaving = tree(&[
            ("lib.rs", "mod junction;"),
            ("junction/mod.rs", "mod vm;\nuse super::street::vm::StreetVm;\n"),
            (
                "junction/vm/mod.rs",
                "mod keys;\nuse super::super::city::store::CityStore;\nuse self::super::super::city::keys;\nmod inner {\n    use super::super::super::street::view;\n}\n",
            ),
            ("junction/vm/keys.rs", "use super::{super::super::street::model::Street, JunctionVm};\nuse super::super::super::*;\n"),
        ]);
        let expected = [
            used("junction/mod.rs", 2, "street::vm::StreetVm"),
            used("junction/vm/keys.rs", 1, "street::model::Street"),
            used("junction/vm/keys.rs", 2, "crate::*"),
            used("junction/vm/mod.rs", 2, "city::store::CityStore"),
            used("junction/vm/mod.rs", 3, "city::keys"),
            used("junction/vm/mod.rs", 5, "street::view"),
        ];
        assert_eq!(uses(&leaving), expected);

        let staying = tree(&[
            ("lib.rs", "mod junction;"),
            ("junction/mod.rs", "mod model;\nmod vm;\n"),
            ("junction/model.rs", ""),
            (
                "junction/vm/mod.rs",
                "mod keys;\nuse super::model::Junction;\nuse self::keys::Key;\npub(super) fn f() {}\npub(in super::super) fn g() {}\npub(in crate::junction) fn h(&self) { self.go(); super::model::rules(); crate::json(&1); crate::i18n_browser(); }\nmod inner {\n    use super::*;\n}\n",
            ),
            ("junction/vm/keys.rs", "use super::super::model::{self, Junction};\nuse super::super::*;\n"),
        ]);
        assert_eq!(uses(&staying), []);
    }

    #[test]
    fn a_pub_use_of_another_slice_is_found() {
        let code = "pub use crate::street::vm::StreetVm;\npub(crate) use crate::city::{store, edits::Draft};\n";
        assert_eq!(found(code), at(&[(1, "street::vm::StreetVm"), (2, "city::edits::Draft"), (2, "city::store")]));
    }

    #[test]
    fn comments_and_strings_do_not_count() {
        let code = "//! crate::street::vm::StreetVm\n/// See [`crate::street::vm`].\nfn f() {\n    // crate::street::vm::open();\n    /* crate::street::vm::open() */\n    let a = \"crate::street::vm\";\n    let b = r#\"crate::street::view\"#;\n    crate::city::store::open();\n}\n";
        assert_eq!(found(code), at(&[(8, "city::store::open")]));
    }

    #[test]
    fn what_is_under_cfg_test_does_not_count_and_only_that() {
        let items = "#[cfg(test)]\nuse crate::street::vm::{StreetVm, keys};\n#[cfg(test)]\nfn sample() { crate::street::vm::open(); }\n#[cfg(test)]\nthread_local! { static N: u32 = crate::street::vm::n(); }\nfn f() {\n    #[cfg(test)]\n    crate::street::vm::open();\n    crate::city::store::open();\n}\n#[cfg(test)]\npub(crate) mod fixtures {\n    mod deep {\n        use crate::street::vm::StreetVm;\n    }\n}\nuse crate::sync::hub;\n";
        assert_eq!(found(items), at(&[(10, "city::store::open"), (18, "sync::hub")]));

        let fields = "struct Store {\n    #[cfg(test)]\n    seen: Vec<crate::street::vm::StreetVm>,\n    #[cfg(test)]\n    pub(crate) pairs: Map<u32, crate::street::vm::Key>,\n    city: crate::city::store::CityStore,\n}\nfn new() -> Store {\n    Store {\n        #[cfg(test)]\n        seen: crate::street::vm::none(),\n        city: crate::city::store::open(),\n    }\n}\n";
        assert_eq!(found(fields), at(&[(6, "city::store::CityStore"), (12, "city::store::open")]));

        let production = "#[cfg(any(target_arch = \"wasm32\", test))]\nfn f() { crate::street::vm::open(); }\n#[cfg(not(test))]\nfn g() { crate::street::view::draw(); }\n#[cfg(target_arch = \"wasm32\")]\nuse crate::street::vm::keys;\n";
        assert_eq!(found(production), at(&[(2, "street::vm::open"), (4, "street::view::draw"), (6, "street::vm::keys")]));
    }

    #[test]
    fn what_is_under_cfg_test_in_a_list_ends_at_its_own_comma() {
        let shorthand = "fn new() -> S {\n    S {\n        #[cfg(test)]\n        seen,\n        city: crate::city::store::open(),\n    }\n}\n";
        let arm = "fn f(k: Kind) -> u32 {\n    match k {\n        #[cfg(test)]\n        Kind::Seen => crate::street::vm::open(),\n        Kind::Kept => crate::city::store::open(),\n    }\n}\n";
        let variant = "enum Kind {\n    #[cfg(test)]\n    Seen(crate::street::vm::Key),\n    Kept(crate::city::store::Key),\n}\n";
        let tuple = "struct S(\n    #[cfg(test)]\n    crate::street::vm::Key,\n    crate::city::store::Key,\n);\n";
        let call = "fn f() {\n    g(\n        #[cfg(test)]\n        crate::street::vm::open(),\n        crate::city::store::open(),\n    );\n}\n";
        let in_macro = "fn f() {\n    g![\n        #[cfg(test)]\n        crate::street::vm::open(),\n        crate::city::store::open(),\n    ];\n}\n";
        let comparison = "fn new() -> S {\n    S {\n        #[cfg(test)]\n        n: a < b,\n        city: crate::street::vm::open(),\n    }\n}\n";
        let shift = "fn new() -> S {\n    S {\n        #[cfg(test)]\n        n: 1 << 2,\n        city: crate::street::vm::open(),\n    }\n}\n";
        let samples = [
            ("a shorthand field", shorthand, (5, "city::store::open")),
            ("a match arm", arm, (5, "city::store::open")),
            ("an enum variant", variant, (4, "city::store::Key")),
            ("a field of a tuple struct", tuple, (4, "city::store::Key")),
            ("a call's argument", call, (5, "city::store::open")),
            ("a macro's argument", in_macro, (5, "city::store::open")),
            ("a field whose value holds a comparison", comparison, (5, "street::vm::open")),
            ("a field whose value holds a shift", shift, (5, "street::vm::open")),
        ];
        let mut wrong = Vec::new();
        for (name, code, expected) in samples {
            let (found, expected) = (found(code), at(&[expected]));
            if found != expected {
                wrong.push(format!("{name}: found {found:?}, not {expected:?}"));
            }
        }
        assert!(wrong.is_empty(), "{} of {} samples:\n{}", wrong.len(), samples.len(), wrong.join("\n"));
    }

    #[test]
    fn a_qualified_path_in_generic_arguments_does_not_end_what_is_under_cfg_test() {
        let field = "struct S {\n    #[cfg(test)]\n    seen: Map<<X as Tr>::Out, crate::street::vm::Key>,\n    city: crate::city::store::Key,\n}\n";
        let tuple = "struct S(\n    #[cfg(test)]\n    Map<<X as Tr>::Out, crate::street::vm::Key>,\n    crate::city::store::Key,\n);\n";
        let first = "struct S {\n    #[cfg(test)]\n    seen: Map<Vec<<X as Tr>::Out>, crate::street::vm::Key>,\n    city: crate::city::store::Key,\n}\n";
        let samples = [
            ("a field", field, (4, "city::store::Key")),
            ("a field of a tuple struct", tuple, (4, "city::store::Key")),
            ("a field whose first argument holds it", first, (4, "city::store::Key")),
        ];
        let mut wrong = Vec::new();
        for (name, code, expected) in samples {
            let (found, expected) = (found(code), at(&[expected]));
            if found != expected {
                wrong.push(format!("{name}: found {found:?}, not {expected:?}"));
            }
        }
        assert!(wrong.is_empty(), "{} of {} samples:\n{}", wrong.len(), samples.len(), wrong.join("\n"));
    }

    #[test]
    fn a_file_is_test_code_by_its_declaration_not_its_name() {
        let declared_for_tests = tree(&[
            ("lib.rs", "mod junction;"),
            ("junction/mod.rs", "pub mod model;\n#[cfg(test)]\npub(in crate::junction) mod tests;\n"),
            ("junction/tests.rs", "use crate::street::vm::StreetVm;"),
            ("junction/model/mod.rs", "#[cfg(test)]\npub(crate) mod fixtures;\nuse crate::city::store::CityStore;\n"),
            ("junction/model/fixtures.rs", "mod deep;\nuse crate::street::vm::StreetVm;"),
            ("junction/model/fixtures/deep.rs", "use crate::street::vm::StreetVm;"),
        ]);
        assert_eq!(uses(&declared_for_tests), [used("junction/model/mod.rs", 3, "city::store::CityStore")]);

        let named_for_tests = tree(&[
            ("lib.rs", "mod junction;"),
            ("junction/mod.rs", "mod fixtures;\nmod tests;\n"),
            ("junction/fixtures.rs", "use crate::street::vm::StreetVm;"),
            ("junction/tests.rs", "use crate::street::vm::StreetVm;"),
        ]);
        let expected = [used("junction/fixtures.rs", 1, "street::vm::StreetVm"), used("junction/tests.rs", 1, "street::vm::StreetVm")];
        assert_eq!(uses(&named_for_tests), expected);
    }

    #[test]
    fn the_composition_root_may_use_any_slice_and_shared_none() {
        let root = tree(&[
            ("lib.rs", "mod junction;\nmod street;\nfn f() { street::vm::open(); crate::city::store::open(); shell::mount(); }\nuse shell::Bare;\n"),
            ("junction/mod.rs", "use crate::street::vm::StreetVm;"),
            ("street/mod.rs", ""),
        ]);
        assert_eq!(uses(&root), [used("junction/mod.rs", 1, "street::vm::StreetVm")]);

        let shared = tree(&[("lib.rs", "mod shared;"), ("shared/mod.rs", "use crate::city::store::CityStore;")]);
        let all = [Entry { by: &["*", "shared", "shared/mod.rs"], uses: &["city::store"], why: "A sample." }];
        assert_eq!(refused(&uses(&shared), &all), ["src/shared/mod.rs:1: uses city::store::CityStore, which ALLOWED does not let it use"]);
    }

    #[test]
    fn every_crate_is_read_from_its_own_root() {
        let two = tree(&[
            ("cityloom_domain/lib.rs", "pub mod street {\n    pub mod model;\n}\nfn f() { crate::street::model::open(); }\n"),
            ("street/model/mod.rs", "use crate::street::vm::StreetVm;\nuse crate::junction::vm::JunctionVm;\n"),
            ("cityloom_editor/lib.rs", "mod junction;\nfn f() { crate::junction::vm::open(); }\n"),
            ("junction/mod.rs", "use crate::street::vm::StreetVm;"),
        ]);
        let expected = [used("junction/mod.rs", 1, "street::vm::StreetVm"), used("street/model/mod.rs", 2, "junction::vm::JunctionVm")];
        assert_eq!(uses(&two), expected);
        assert_eq!(broken(&two), [model_breaks("street/model/mod.rs", "street::vm::StreetVm")]);
    }

    #[test]
    fn an_upward_use_across_crates_is_found() {
        let two = two_crates(&[
            ("cityloom_records/lib.rs", "pub mod city;\npub mod sync;\npub fn json() {}\n"),
            ("sync/mod.rs", "use cityloom_editor::junction::model::Junction;\nfn f() { cityloom_editor::say(); }\n"),
            ("street/mod.rs", "use cityloom_records::json;\nuse cityloom_records::sync::model::Kind;\n"),
        ]);
        let expected = [used("street/mod.rs", 1, "json"), used("sync/mod.rs", 1, "junction::model::Junction"), used("sync/mod.rs", 2, "say")];
        assert_eq!(upward(&two), expected);
    }

    #[test]
    fn a_crate_s_re_export_is_not_a_use() {
        let two = tree(&[("cityloom_editor/lib.rs", "pub use cityloom_sync::sync;\n"), ("cityloom_sync/lib.rs", "pub mod sync;\n"), ("sync/mod.rs", "")]);
        assert_eq!(uses(&two), []);
        assert_eq!(upward(&two), []);
    }

    #[test]
    fn a_message_names_the_real_path_of_its_file() {
        let messages = ["src/shared/units.rs:3: uses x".to_string(), "src/none/such.rs:1: uses y".to_string(), "ALLOWED: nothing".to_string()];
        assert_eq!(located(&messages), "crates/cityloom_shared_model/src/shared/units.rs:3: uses x\nsrc/none/such.rs:1: uses y\nALLOWED: nothing");
    }

    #[test]
    fn a_module_declared_for_tests_and_not_is_read_once() {
        let declared = "#[cfg(any(test, feature = \"testing\"))]\npub mod vm;\n#[cfg(not(any(test, feature = \"testing\")))]\nmod vm;\n";
        let twice = tree(&[("lib.rs", "mod junction;"), ("junction/mod.rs", declared), ("junction/vm.rs", "use crate::street::vm::StreetVm;")]);
        let paths: Vec<String> = readings(&twice).into_iter().filter(|r| r.file == "junction/vm.rs").map(|r| r.path.join("::")).collect();
        assert_eq!(paths, ["street::vm::StreetVm"]);
    }

    /// Two editor crates, `cityloom_editor` with `files` and `cityloom_records` holding a store.
    fn two_crates(files: &[(&str, &str)]) -> Sources {
        let mut two = tree(&[
            ("cityloom_records/lib.rs", "pub mod city;\npub mod sync;\n"),
            ("city/mod.rs", "pub mod store;\n"),
            ("city/store.rs", ""),
            ("sync/mod.rs", ""),
            ("cityloom_editor/lib.rs", "mod junction;\nmod street;\n"),
            ("junction/mod.rs", ""),
            ("street/mod.rs", ""),
        ]);
        two.extend(tree(files));
        two
    }

    #[test]
    fn another_editor_crates_name_reads_as_crate_and_the_table_holds() {
        let code = "use cityloom_records::city::store::CityStore;\nuse cityloom_records::sync::vm::SyncVm;\n";
        let two = two_crates(&[("street/mod.rs", code)]);
        assert_eq!(uses(&two), [used("street/mod.rs", 1, "city::store::CityStore"), used("street/mod.rs", 2, "sync::vm::SyncVm")]);
        assert_eq!(refused(&uses(&two), ALLOWED), ["src/street/mod.rs:2: uses sync::vm::SyncVm, which ALLOWED does not let it use"]);
    }

    #[test]
    fn another_editor_crates_name_is_read_wherever_it_stands() {
        let samples: &[(&str, &[&str])] = &[
            ("use cityloom_records::sync::vm::SyncVm;", &["sync::vm::SyncVm"]),
            ("use ::cityloom_records::sync::vm::SyncVm;", &["sync::vm::SyncVm"]),
            ("fn f(v: &cityloom_records::sync::vm::SyncVm) {}", &["sync::vm::SyncVm"]),
            ("fn f() { let n = ::cityloom_records::sync::vm::open::<u32>(); }", &["sync::vm::open"]),
            ("fn f() { view! { <cityloom_records::sync::view::Panel/> } }", &["sync::view::Panel"]),
            ("use cityloom_records::{sync::{self, vm::SyncVm}, city::store};", &["city::store", "sync", "sync::vm::SyncVm"]),
            ("use {cityloom_records::sync::vm, std::rc::Rc};", &["sync::vm"]),
            ("pub use cityloom_records::sync::vm::SyncVm;", &["sync::vm::SyncVm"]),
            ("pub(crate) use cityloom_records::sync::*;", &["sync::*"]),
            ("use cityloom_records::*;", &["crate::*"]),
            ("use cityloom_records as records;", &["crate"]),
            ("extern crate cityloom_records as records;", &["crate"]),
            ("use cityloom_records::{self as records};", &["crate"]),
            ("use cityloom_records::sync as s;", &["sync"]),
            ("use cityloom_editor::junction::vm::JunctionVm;", &["junction::vm::JunctionVm"]),
            // Not an editor crate's name: another crate of the workspace, a field, a comment, a string, test code.
            ("use cityloom_ui::tray::Tray;", &[]),
            ("fn f(a: &A) { a.cityloom_records.sync(); }", &[]),
            ("// cityloom_records::sync::vm\nfn f() { \"cityloom_records::sync::vm\"; }", &[]),
            ("#[cfg(test)]\nuse cityloom_records::sync::vm::SyncVm;", &[]),
        ];
        let mut wrong = Vec::new();
        for (code, expected) in samples {
            let found: Vec<String> = uses(&two_crates(&[("street/mod.rs", code)])).into_iter().map(|u| u.path).collect();
            if found != *expected {
                wrong.push(format!("{code}: found {found:?}, not {expected:?}"));
            }
        }
        assert!(wrong.is_empty(), "{} of {} samples:\n{}", wrong.len(), samples.len(), wrong.join("\n"));
    }

    #[test]
    fn a_model_that_names_another_crates_view_model_breaks_a_rule() {
        let two = two_crates(&[
            ("street/mod.rs", "mod model;"),
            ("street/model/mod.rs", "use cityloom_editor::street::vm::StreetVm;\nfn f() { ::cityloom_records::street::view::draw(); }"),
        ]);
        let expected =
            [model_breaks("street/model/mod.rs", "street::vm::StreetVm"), Break { used: used("street/model/mod.rs", 2, "street::view::draw"), layer: "model" }];
        assert_eq!(broken(&two), expected);
    }

    #[test]
    fn re_exporting_what_a_lower_crate_holds_neither_breaks_a_rule_nor_opens_a_way_round_one() {
        let two = two_crates(&[
            ("cityloom_editor/lib.rs", "pub use cityloom_shared::shared;\nmod junction;\nmod street;\n"),
            ("cityloom_shared/lib.rs", "pub mod shared;\n"),
            ("shared/mod.rs", ""),
            ("street/mod.rs", "pub use cityloom_domain::street::model;\nuse crate::shared::units::Units;\nuse crate::street::model::Street;\n"),
            ("cityloom_domain/lib.rs", "pub mod street {\n    pub mod model;\n}\n"),
            ("street/model/mod.rs", ""),
            ("junction/mod.rs", "pub use cityloom_records::sync::vm;\nuse crate::street::model::Street;\n"),
        ]);
        assert_eq!(uses(&two), [used("junction/mod.rs", 1, "sync::vm"), used("junction/mod.rs", 2, "street::model::Street")]);
        assert_eq!(broken(&two), []);
        assert_eq!(refused(&uses(&two), ALLOWED), ["src/junction/mod.rs:1: uses sync::vm, which ALLOWED does not let it use"]);
    }

    #[test]
    fn a_use_not_allowed_is_refused_with_its_file_line_and_path() {
        let allowed = [
            Entry { by: &["*"], uses: &["*::model", "city::store"], why: "A sample." },
            Entry { by: &["street/view/notes_tray.rs"], uses: &["shell::tray"], why: "A sample." },
            Entry { by: &["share"], uses: &["project::copies"], why: "A sample." },
        ];
        let junction = tree(&[
            ("lib.rs", "mod junction;"),
            ("junction/mod.rs", "mod vm;"),
            ("junction/vm.rs", "\nuse crate::street::vm::StreetVm;\nuse crate::street::model::Street;\n"),
        ]);
        assert_eq!(refused(&uses(&junction), &allowed), ["src/junction/vm.rs:2: uses street::vm::StreetVm, which ALLOWED does not let it use"]);

        holds(
            &allowed,
            &[
                ("junction/vm.rs", "city::stores::x"),
                ("junction/vm.rs", "street"),
                ("junction/vm.rs", "street::*"),
                ("street/view/notes.rs", "shell::tray::Tray"),
                ("shell/vm.rs", "project::copies::keep"),
                ("shell/vm.rs", "project::context::read_only"),
                ("glue.rs", "city::store::CityStore"),
            ],
            &[
                ("junction/vm.rs", "city::store"),
                ("junction/vm.rs", "city::store::*"),
                ("street/view/notes_tray.rs", "shell::tray::Tray"),
                ("share/vm.rs", "project::copies::keep"),
            ],
        );
    }

    #[test]
    fn an_entry_nothing_uses_is_dead() {
        let allowed = [
            Entry { by: &["street", "map/vm/mod.rs"], uses: &["city::store", "city::keys"], why: "A sample." },
            Entry { by: &["*"], uses: &["*::model", "place::area"], why: "A sample." },
        ];
        let uses = [
            one("street/vm/mod.rs", "city::store::CityStore"),
            one("map/vm/mod.rs", "city::keys"),
            one("map/view/mod.rs", "city::store::CityStore"),
            one("junction/mod.rs", "street::model"),
        ];
        let expected =
            ["ALLOWED: nothing in street uses city::keys", "ALLOWED: nothing in map/vm/mod.rs uses city::store", "ALLOWED: nothing in * uses place::area"];
        assert_eq!(dead(&uses, &allowed), expected);
    }

    #[test]
    fn a_folder_that_is_no_known_slice_is_unknown() {
        let src = std::env::temp_dir().join(format!("cityloom-dependency-guard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&src);
        for folder in ["junction", "street", "shared", "bikeshare", ".cache"] {
            std::fs::create_dir_all(src.join(folder)).unwrap();
        }
        std::fs::write(src.join("lib.rs"), "").unwrap();
        assert_eq!(unknown_folders(&src), ["bikeshare"]);
        std::fs::remove_dir_all(src).unwrap();
    }

    #[test]
    fn the_guard_reaches_no_fewer_files_than_before() {
        let sources = guard_sources::sources();
        let (files, _) = read_all(&sources);
        assert!(files.len() >= 320, "only {} of the editor crates' files are read from their roots", files.len());
    }

    #[test]
    fn production_code_uses_only_what_the_table_allows() {
        let unknown: Vec<String> = guard_sources::CRATES
            .iter()
            .flat_map(|krate| {
                let src = guard_sources::crate_dir(&guard_sources::crates_dir(), krate).join("src");
                unknown_folders(&src).into_iter().map(move |folder| format!("crates/{krate}/src/{folder}/"))
            })
            .collect();
        assert!(unknown.is_empty(), "folders of src/ that are neither in SLICES nor {SHARED}:\n{}", unknown.join("\n"));
        let uses = uses(&guard_sources::sources());
        let refused = refused(&uses, ALLOWED);
        assert!(refused.is_empty(), "{}", located(&refused));
        let dead = dead(&uses, ALLOWED);
        assert!(dead.is_empty(), "{}", dead.join("\n"));
        for entry in ALLOWED {
            assert!(!entry.why.trim().is_empty(), "no reason for what {:?} may use: {:?}", entry.by, entry.uses);
        }
    }

    #[test]
    fn the_table_holds_the_dependency_rule() {
        holds(
            ALLOWED,
            &[
                ("junction/vm/mod.rs", "street::vm::StreetVm"),
                ("junction/mod.rs", "street"),
                ("street/mod.rs", "crate::*"),
                ("street/view/notes.rs", "shell::tray::Tray"),
                ("share/vm.rs", "restriction::draw::Draw"),
                ("shared/units.rs", "city::edits::Draft"),
                ("junction/view/page.rs", "shell::mount"),
                ("map/vm/mod.rs", "street::drawing"),
                ("share/vm.rs", "project::context::open_page"),
                ("shell/vm.rs", "project::context::open_page"),
                ("city/binding.rs", "project::context::area_of"),
                ("city/store.rs", "project::context::area_of"),
                ("account/vm.rs", "standards::store::activate"),
                ("junction/mod.rs", "standards::store::activate"),
                ("shell/vm.rs", "project::copies::keep"),
                ("shell/vm.rs", "project::context::read_only"),
                ("account/mod.rs", "project::migrate::move_legacy_work"),
                ("account/vm.rs", "sync::SyncVm"),
                ("street/model/mod.rs", "city::scenario::Action"),
                ("sync/local.rs", "project::store::ProjectStore"),
                ("presentation/mod.rs", "project::context::area_of"),
                ("place/mod.rs", "project::context::peek"),
            ],
            &[
                ("map/vm/mod.rs", "standards::store::activate"),
                ("timeline/work.rs", "city::edits::Draft"),
                ("share/model.rs", "archive::model::read_edits"),
                ("junction/model/mod.rs", "street::model::Street"),
                ("street/view/notes_tray.rs", "shell::tray::Tray"),
                ("reporting/report.rs", "street::draw::figure"),
                ("project/in_shell.rs", "shell::ports::OpenProject"),
                ("city/records.rs", "sync::source::RecordSource"),
            ],
        );
    }

    /// A sample's lines, each with the paths that break a rule on it. `SLICE` and `LAYER` stand for a slice and a layer.
    type Lines<'a> = &'a [(&'a str, &'a [&'a str])];

    /// The slices whose layers are held to the layer rules.
    const LAYERED_SLICES: &[&str] = &["street", "junction", "map"];

    /// The ways a file at the top of a layer takes the `LAYER` of its slice.
    const FROM_THE_TOP: Lines = &[
        ("use crate::SLICE::LAYER::Panel;", &["SLICE::LAYER::Panel"]),
        ("use crate::{SLICE::{RESOURCES, LAYER::{Panel, frame::Frame}}, shared::units::Units};", &["SLICE::LAYER::Panel", "SLICE::LAYER::frame::Frame"]),
        ("use crate::SLICE::LAYER::{self, frame};", &["SLICE::LAYER", "SLICE::LAYER::frame"]),
        ("use crate::SLICE::{", &[]),
        ("    LAYER::Panel,", &["SLICE::LAYER::Panel"]),
        ("    LAYER::{", &[]),
        ("        Frame,", &["SLICE::LAYER::Frame"]),
        ("    },", &[]),
        ("};", &[]),
        ("use crate::SLICE::LAYER::Panel as P;", &["SLICE::LAYER::Panel"]),
        ("use crate::SLICE::LAYER as other;", &["SLICE::LAYER"]),
        ("use crate::SLICE::{LAYER as again, RESOURCES};", &["SLICE::LAYER"]),
        ("use crate::SLICE::LAYER::*;", &["SLICE::LAYER::*"]),
        ("use crate::SLICE::{LAYER::*, RESOURCES};", &["SLICE::LAYER::*"]),
        ("fn f(p: &crate::SLICE::LAYER::Panel) { <crate::SLICE::LAYER::Frame as Default>::default(); }", &["SLICE::LAYER::Frame", "SLICE::LAYER::Panel"]),
        ("fn g() { for p in crate::SLICE::LAYER::PANELS {} vec![crate::SLICE::LAYER::open::<u32>(1)]; }", &["SLICE::LAYER::PANELS", "SLICE::LAYER::open"]),
        ("fn h() { view! { <crate::SLICE::LAYER::Panel on:click=move |_| crate::SLICE::LAYER::go()/> } }", &["SLICE::LAYER::Panel", "SLICE::LAYER::go"]),
        ("use super::LAYER::Panel;", &["SLICE::LAYER::Panel"]),
        ("use super::{LAYER::frame, RESOURCES};", &["SLICE::LAYER::frame"]),
        ("use self::super::LAYER;", &["SLICE::LAYER"]),
        ("use super::super::SLICE::LAYER::draw;", &["SLICE::LAYER::draw"]),
        ("mod inner { use super::super::LAYER::draw; }", &["SLICE::LAYER::draw"]),
        ("fn k() { super::LAYER::draw(); }", &["SLICE::LAYER::draw"]),
        ("pub use crate::SLICE::LAYER::Panel;", &["SLICE::LAYER::Panel"]),
        ("pub(crate) use super::LAYER::{Frame, draw};", &["SLICE::LAYER::Frame", "SLICE::LAYER::draw"]),
    ];

    /// The ways a deeper file of a layer takes the `LAYER` of its slice.
    const FROM_BELOW: Lines = &[
        ("use crate::SLICE::LAYER::Panel;", &["SLICE::LAYER::Panel"]),
        ("use super::super::LAYER::Panel;", &["SLICE::LAYER::Panel"]),
        ("use super::super::{LAYER::{Frame, draw as d}, RESOURCES};", &["SLICE::LAYER::Frame", "SLICE::LAYER::draw"]),
        ("use super::{super::LAYER, Rule};", &["SLICE::LAYER"]),
        ("use super::super::LAYER::*;", &["SLICE::LAYER::*"]),
        ("use super::super::super::SLICE::LAYER as other;", &["SLICE::LAYER"]),
        ("mod inner { use super::super::super::LAYER::draw; }", &["SLICE::LAYER::draw"]),
        ("fn f() { super::super::LAYER::draw(); }", &["SLICE::LAYER::draw"]),
        ("fn g() { view! { <super::super::LAYER::Panel/> } }", &["SLICE::LAYER::Panel"]),
        ("pub use super::super::LAYER::Panel;", &["SLICE::LAYER::Panel"]),
    ];

    /// The ways a file names the browser's crates, without Leptos.
    const BROWSER: Lines = &[
        ("use web_sys::Window;", &["web_sys::Window"]),
        ("use js_sys::Date;", &["js_sys::Date"]),
        ("use gloo::events;", &["gloo::events"]),
        ("use gloo_timers::callback::Timeout;", &["gloo_timers::callback::Timeout"]),
        ("use wasm_bindgen::prelude::*;", &["wasm_bindgen::prelude::*"]),
        ("use wasm_bindgen_futures::spawn_local;", &["wasm_bindgen_futures::spawn_local"]),
        ("use web_sys;", &["web_sys"]),
        ("use web_sys::{self, Document, console::log_1};", &["web_sys", "web_sys::Document", "web_sys::console::log_1"]),
        ("use {js_sys::Math, web_sys::Event};", &["js_sys::Math", "web_sys::Event"]),
        ("use web_sys::{", &[]),
        ("    Document,", &["web_sys::Document"]),
        ("};", &[]),
        ("use js_sys as js;", &["js_sys"]),
        ("use js_sys::Array as List;", &["js_sys::Array"]),
        ("use ::gloo::net;", &["gloo::net"]),
        ("use l::web_sys::Element;", &["web_sys::Element"]),
        ("pub(crate) use js_sys::Map;", &["js_sys::Map"]),
        ("fn f(e: &web_sys::Event) -> f64 { js_sys::Date::now() }", &["js_sys::Date::now", "web_sys::Event"]),
        ("fn g() { ::web_sys::window(); vec![gloo::net::get::<u32>(1)]; }", &["gloo::net::get", "web_sys::window"]),
        ("fn h() { for i in 0..js_sys::Math::floor(2.5) {} }", &["js_sys::Math::floor"]),
        ("#[wasm_bindgen] pub fn k() {}", &["wasm_bindgen"]),
        ("#[wasm_bindgen(js_name = m)] pub fn l() {}", &["wasm_bindgen"]),
        ("#[wasm_bindgen::prelude::wasm_bindgen] pub fn n() {}", &["wasm_bindgen::prelude::wasm_bindgen"]),
        ("#[cfg_attr(target_arch = \"wasm32\", wasm_bindgen)] pub fn o() {}", &["wasm_bindgen"]),
        ("use gloomy::Sky;", &[]),
        ("use crate::shared::web_sys::Ports;", &[]),
        ("fn p(ports: &Ports) { ports.web_sys().js_sys; }", &[]),
    ];

    /// `file` holding `code`, in a slice whose `mod.rs` declares the three layers, the other files holding nothing but
    /// the declaration of `file` where it is deeper than its layer's own file.
    fn sample(file: &str, code: &str) -> Sources {
        let (slice, rest) = file.split_once('/').unwrap();
        let mut files = tree(&[("lib.rs", &format!("mod {slice};")), (&format!("{slice}/mod.rs"), "mod model;\nmod draw;\nmod vm;\nmod view;\n")]);
        for layer in ["model", "draw", "vm", "view"] {
            let deeper = rest.strip_prefix(&format!("{layer}/")).and_then(|name| name.strip_suffix(".rs")).filter(|name| *name != "mod");
            let own = if rest == format!("{layer}.rs") { file.to_string() } else { format!("{slice}/{layer}/mod.rs") };
            files.insert(own, deeper.map(|name| format!("mod {name};")).unwrap_or_default());
        }
        files.insert(file.to_string(), code.to_string());
        files
    }

    /// Holds that the rules break in `file` holding `lines`, with the paths beside each line and no other.
    #[track_caller]
    fn breaks(file: &str, lines: Lines) {
        breaks_as(file, lines, "SLICE", "LAYER");
    }

    /// `breaks`, with `slice` for `SLICE` and `layer` for `LAYER`.
    #[track_caller]
    fn breaks_as(file: &str, lines: Lines, slice: &str, layer: &str) {
        let fill = |text: &str| text.replace("SLICE", slice).replace("LAYER", layer);
        let file = fill(file);
        let code: String = lines.iter().map(|(text, _)| fill(text) + "\n").collect();
        let side = match file.split('/').nth(1).unwrap() {
            "draw" => "draw",
            folder if folder.starts_with("model") => "model",
            _ => "view-model",
        };
        let mut expected = Vec::new();
        for (i, (_, paths)) in lines.iter().enumerate() {
            expected.extend(paths.iter().map(|path| Break { used: used(&file, i + 1, &fill(path)), layer: side }));
        }
        expected.sort();
        assert_eq!(broken(&sample(&file, &code)), expected, "in {file}:\n{code}");
    }

    fn model_breaks(file: &str, path: &str) -> Break {
        Break { used: one(file, path), layer: "model" }
    }

    fn vm_breaks(file: &str, path: &str) -> Break {
        Break { used: one(file, path), layer: "view-model" }
    }

    #[test]
    fn a_model_that_uses_its_view_model_or_view_breaks_a_rule() {
        for slice in LAYERED_SLICES {
            for layer in ["vm", "view"] {
                breaks_as("SLICE/model/mod.rs", FROM_THE_TOP, slice, layer);
                breaks_as("SLICE/model.rs", FROM_THE_TOP, slice, layer);
                breaks_as("SLICE/model/rules.rs", FROM_BELOW, slice, layer);
            }
        }
    }

    #[test]
    fn a_model_that_uses_its_renderers_breaks_a_rule() {
        for slice in LAYERED_SLICES {
            breaks_as("SLICE/model/mod.rs", FROM_THE_TOP, slice, "draw");
        }
    }

    #[test]
    fn a_renderer_that_uses_its_view_model_or_view_breaks_a_rule() {
        for slice in LAYERED_SLICES {
            for layer in ["vm", "view"] {
                breaks_as("SLICE/draw/mod.rs", FROM_THE_TOP, slice, layer);
                breaks_as("SLICE/draw/figure.rs", FROM_BELOW, slice, layer);
            }
        }
    }

    #[test]
    fn a_renderer_that_names_leptos_or_the_browser_breaks_a_rule() {
        breaks("street/draw/figure.rs", &[("use leptos::prelude::*;", &["leptos::prelude::*"]), ("use web_sys::Element;", &["web_sys::Element"])]);
        breaks("street/draw/figure.rs", &[("use crate::street::model::Street;", &[])]);
    }

    #[test]
    fn a_view_model_that_uses_its_view_breaks_a_rule() {
        for slice in LAYERED_SLICES {
            breaks_as("SLICE/vm/mod.rs", FROM_THE_TOP, slice, "view");
            breaks_as("SLICE/vm.rs", FROM_THE_TOP, slice, "view");
            breaks_as("SLICE/vm/keys.rs", FROM_BELOW, slice, "view");
        }
    }

    #[test]
    fn a_layer_may_use_what_is_below_it() {
        breaks(
            "junction/model/rules.rs",
            &[
                ("use crate::junction::model::Junction;", &[]),
                ("use super::{Junction, geometry::*, view::sight, vm};", &[]),
                ("use super::super::model as own;", &[]),
                ("use crate::junction::viewer::Viewer;", &[]),
                ("use super::super::view::draw;", &["junction::view::draw"]),
            ],
        );
        breaks(
            "junction/vm/keys.rs",
            &[
                ("use crate::junction::model::{self, Junction};", &[]),
                ("use super::super::model::*;", &[]),
                ("use crate::junction::vm::{JunctionVm, text::*};", &[]),
                ("use super::{super::vm as own, watch::Watch};", &[]),
                ("use crate::junction::vm::view::Shown;", &[]),
                ("use super::view::Shown as S;", &[]),
                ("use crate::junction::view::Shown as T;", &["junction::view::Shown"]),
            ],
        );

        let above = tree(&[
            ("lib.rs", "mod junction;"),
            (
                "junction/mod.rs",
                "mod model;\nmod vm;\nmod view;\nuse view::Page;\nuse self::vm::JunctionVm;\npub use crate::junction::{model::Junction, view::*};\n",
            ),
            ("junction/model/mod.rs", "use crate::junction::vm::JunctionVm;"),
            ("junction/vm/mod.rs", ""),
            ("junction/view/mod.rs", "use crate::junction::{model::Junction, view::Panel, vm::JunctionVm};\nuse super::*;\nuse crate::junction;\n"),
        ]);
        assert_eq!(broken(&above), [model_breaks("junction/model/mod.rs", "junction::vm::JunctionVm")]);

        breaks(
            "share/model.rs",
            &[
                ("use crate::share::vm::ShareVm;", &[]),
                ("use super::view::Panel;", &[]),
                ("use super::*;", &[]),
                ("use crate::share;", &[]),
                ("use web_sys::Window;", &["web_sys::Window"]),
            ],
        );
        breaks("share/vm.rs", &[("use crate::share::view::Panel;", &[]), ("use super::*;", &[]), ("use web_sys::Window;", &["web_sys::Window"])]);
    }

    #[test]
    fn taking_the_slice_whole_from_a_layer_breaks_a_rule() {
        const TOP: Lines = &[
            ("use crate::SLICE;", &["SLICE"]),
            ("use crate::SLICE as j;", &["SLICE"]),
            ("use crate::SLICE::{self};", &["SLICE"]),
            ("use crate::SLICE::{self as k, RESOURCES};", &["SLICE"]),
            ("use crate::{SLICE, shared::units::Units};", &["SLICE"]),
            ("use crate::SLICE::*;", &["SLICE::*"]),
            ("pub(in crate::SLICE) fn f() {}", &[]),
            ("pub(in super::super::SLICE) fn g() {}", &[]),
            ("use crate::SLICE::RESOURCES;", &[]),
            ("fn h() { crate::SLICE::open(); super::open(); }", &[]),
            ("use super::super::SLICE as l;", &["SLICE"]),
            ("use super as m;", &["SLICE"]),
            ("use super::{self as n};", &["SLICE"]),
            ("use super::*;", &["SLICE::*"]),
            ("pub(in crate::SLICE) use super::{*, RESOURCES};", &["SLICE::*"]),
        ];
        const BELOW: Lines = &[
            ("use crate::SLICE as j;", &["SLICE"]),
            ("use super::super as k;", &["SLICE"]),
            ("use super::super::{self as l};", &["SLICE"]),
            ("use super::super::*;", &["SLICE::*"]),
            ("use super::{super::*, Rule};", &["SLICE::*"]),
            ("pub(in super::super) fn f() {}", &[]),
            ("pub(in crate::SLICE) struct S;", &[]),
            ("pub(super) fn g() {}", &[]),
            ("use super::*;", &[]),
            ("use super::super::RESOURCES;", &[]),
        ];
        for slice in LAYERED_SLICES {
            for layer in ["model", "vm"] {
                breaks_as("SLICE/LAYER/mod.rs", TOP, slice, layer);
                breaks_as("SLICE/LAYER/rules.rs", BELOW, slice, layer);
            }
        }
    }

    #[test]
    fn the_report_may_draw_other_slices_figures_but_not_use_their_views() {
        holds(
            ALLOWED,
            &[("reporting/report.rs", "map::view::details"), ("reporting/report.rs", "map::vm::MapVm")],
            &[("reporting/report.rs", "street::draw::figure"), ("reporting/report.rs", "junction::draw::figure")],
        );
    }

    #[test]
    fn a_model_that_names_leptos_or_the_browser_breaks_a_rule() {
        const LEPTOS: Lines = &[
            ("use leptos::prelude::RwSignal;", &["leptos::prelude::RwSignal"]),
            ("use leptos::{prelude::*, web_sys::Window};", &["leptos::prelude::*", "leptos::web_sys::Window"]),
            ("use {leptos::prelude::*, web_sys::Window};", &["leptos::prelude::*", "web_sys::Window"]),
            ("use leptos as l;", &["leptos"]),
            ("use leptos::prelude::Memo as M;", &["leptos::prelude::Memo"]),
            ("use leptos_dom::helpers;", &["leptos_dom::helpers"]),
            ("fn f(n: ::leptos::prelude::RwSignal<u32>) { leptos::prelude::signal(0); }", &["leptos::prelude::RwSignal", "leptos::prelude::signal"]),
            ("fn g() { leptos::prelude::document(); leptos::view! { <p/> } }", &["leptos::prelude::document", "leptos::view"]),
            ("use leptosphere::Crust;", &[]),
            ("use crate::shared::leptos::Glue;", &[]),
            ("fn h() { document(); window(); }", &[]),
        ];
        for file in ["junction/model/mod.rs", "junction/model/rules.rs", "share/model.rs"] {
            breaks(file, LEPTOS);
            breaks(file, BROWSER);
        }
    }

    #[test]
    fn a_view_model_that_names_the_browser_breaks_a_rule() {
        const THROUGH_LEPTOS: Lines = &[
            ("use leptos::web_sys::HtmlElement;", &["leptos::web_sys::HtmlElement"]),
            ("use leptos::wasm_bindgen::JsCast;", &["leptos::wasm_bindgen::JsCast"]),
            ("use leptos::{prelude::*, web_sys::Window};", &["leptos::web_sys::Window"]),
            ("use {leptos::prelude::*, web_sys::Window};", &["web_sys::Window"]),
            ("use leptos::web_sys as w;", &["leptos::web_sys"]),
            ("fn f() { leptos::leptos_dom::helpers::set_timeout(); leptos::reexport::js_sys::eval(); }", &["leptos::reexport::js_sys::eval"]),
            ("use leptos as l;", &[]),
            ("use leptos_dom::helpers;", &[]),
        ];
        for file in ["junction/vm/mod.rs", "junction/vm/keys.rs", "share/vm.rs"] {
            breaks(file, THROUGH_LEPTOS);
            breaks(file, BROWSER);
        }
    }

    #[test]
    fn leptos_document_and_window_in_a_view_model_break_a_rule() {
        const CALLS: Lines = &[
            ("fn f() { leptos::prelude::document(); }", &["leptos::prelude::document"]),
            ("fn g() { leptos::leptos_dom::helpers::window(); }", &["leptos::leptos_dom::helpers::window"]),
            ("fn h() { document().body(); }", &["document"]),
            ("fn k() -> String { let at = window().location(); format!(\"{:?}\", window().name()) }", &["window"]),
            ("fn l() { if let Some(body) = document().body() { show(&body, || window()); } }", &["document", "window"]),
        ];
        const IMPORTS: Lines = &[
            ("use leptos::prelude::{document, RwSignal};", &["leptos::prelude::document"]),
            ("use leptos::prelude::window as w;", &["leptos::prelude::window"]),
            ("use leptos::{prelude::*, leptos_dom::helpers::{window, set_timeout}};", &["leptos::leptos_dom::helpers::window"]),
            ("use leptos_dom::helpers::document as d;", &["leptos_dom::helpers::document"]),
            ("use leptos::prelude::*;", &[]),
            ("fn f() { document().body(); }", &["document"]),
            ("fn g() { window().location(); }", &["window"]),
        ];
        for file in ["junction/vm/mod.rs", "junction/vm/keys.rs", "share/vm.rs"] {
            breaks(file, CALLS);
            breaks(file, IMPORTS);
        }
    }

    #[test]
    fn a_document_or_window_of_the_code_itself_breaks_no_rule() {
        breaks(
            "junction/vm/mod.rs",
            &[
                ("use leptos::prelude::*;", &[]),
                ("fn f(page: &Page) { page.document(); }", &[]),
                ("fn g(&self) { self.window().open(); }", &[]),
                ("impl Page { fn document(&self) {} fn window() {} }", &[]),
                ("fn h() { let window = 3; f(window); }", &[]),
                ("fn k() { f(|window| (window + 1)); }", &[]),
                ("fn l() { window(1); }", &[]),
                ("fn m() { Self::document(); }", &[]),
                ("fn n() { crate::shared::page::document(); }", &[]),
                ("fn o() { storage::window(); }", &[]),
                ("fn p() { super::document(); }", &[]),
                ("use crate::shared::page::{document, window as w};", &[]),
                ("fn q() { document(); }", &["document"]),
            ],
        );
    }

    #[test]
    fn a_view_model_may_use_leptos_signals() {
        breaks(
            "junction/vm/mod.rs",
            &[
                ("use leptos::prelude::*;", &[]),
                ("use leptos::prelude::{RwSignal, Memo};", &[]),
                ("fn f() { leptos::prelude::signal(0); }", &[]),
                ("fn g() { leptos::task::spawn_local(); }", &[]),
            ],
        );
        breaks(
            "junction/model/mod.rs",
            &[
                ("use leptos::prelude::*;", &["leptos::prelude::*"]),
                ("use leptos::prelude::{RwSignal, Memo};", &["leptos::prelude::Memo", "leptos::prelude::RwSignal"]),
                ("fn f() { leptos::prelude::signal(0); }", &["leptos::prelude::signal"]),
                ("fn g() { leptos::task::spawn_local(); }", &["leptos::task::spawn_local"]),
            ],
        );
    }

    #[test]
    fn the_layer_rules_read_production_code_only() {
        breaks(
            "junction/vm/mod.rs",
            &[
                ("//! crate::junction::view::Panel, web_sys::Window", &[]),
                ("/// See [`crate::junction::view`], `web_sys::Window` and `document()`.", &[]),
                ("fn f() { /* web_sys::window() */ let a = \"crate::junction::view document()\"; } // document()", &[]),
                ("fn g() { r#\"js_sys::Date\"#; document(); }", &["document"]),
                ("#[cfg(test)]", &[]),
                ("use crate::junction::view::{Panel, draw};", &[]),
                ("#[cfg(test)]", &[]),
                ("fn h() { web_sys::window(); document(); }", &[]),
                ("#[cfg(test)]", &[]),
                ("mod fixtures { use super::super::view::Panel; use js_sys::Date; }", &[]),
                ("use super::view::Panel;", &["junction::view::Panel"]),
                ("fn k() {", &[]),
                ("    #[cfg(test)]", &[]),
                ("    document().body();", &[]),
                ("    js_sys::Date::now();", &["js_sys::Date::now"]),
                ("}", &[]),
                ("struct Shown {", &[]),
                ("    #[cfg(test)]", &[]),
                ("    seen: Vec<web_sys::Window>,", &[]),
                ("    kept: crate::junction::view::Kept,", &["junction::view::Kept"]),
                ("}", &[]),
                ("#[cfg(target_arch = \"wasm32\")]", &[]),
                ("use web_sys::Event;", &["web_sys::Event"]),
                ("#[cfg(not(test))]", &[]),
                ("fn l() { crate::junction::view::draw(); window(); }", &["junction::view::draw", "window"]),
            ],
        );

        let code = "use crate::junction::view::Panel;\nuse leptos::prelude::*;\n";
        let by_declaration = tree(&[
            ("lib.rs", "mod junction;"),
            ("junction/mod.rs", "mod model;"),
            ("junction/model/mod.rs", "#[cfg(test)]\nmod fixtures;\nmod tests;\n"),
            ("junction/model/fixtures.rs", code),
            ("junction/model/tests.rs", code),
        ]);
        let expected = [(1, "junction::view::Panel"), (2, "leptos::prelude::*")]
            .map(|(line, path)| Break { used: used("junction/model/tests.rs", line, path), layer: "model" });
        assert_eq!(broken(&by_declaration), expected);
    }

    #[test]
    fn only_a_slices_model_and_view_model_are_held_to_the_library_rules() {
        let code = "use leptos::prelude::*; use web_sys::Window; fn f() { document(); }\n";
        let declaring = |modules: &str| format!("{modules}\n{code}");
        let sources = tree(&[
            ("lib.rs", &declaring("mod junction; mod share; mod shared;")),
            ("junction/mod.rs", &declaring("mod view;")),
            ("junction/view/mod.rs", &declaring("mod model; mod vm;")),
            ("junction/view/model.rs", code),
            ("junction/view/vm.rs", code),
            ("share/mod.rs", &declaring("mod models; mod store; mod view; mod vm;")),
            ("share/models.rs", code),
            ("share/store.rs", code),
            ("share/view.rs", code),
            ("share/vm.rs", code),
            ("shared/mod.rs", &declaring("mod model; mod vm;")),
            ("shared/model.rs", code),
            ("shared/vm.rs", code),
        ]);
        assert_eq!(broken(&sources), [vm_breaks("share/vm.rs", "document"), vm_breaks("share/vm.rs", "web_sys::Window")]);
    }

    #[test]
    fn a_break_is_refused_with_its_file_line_path_and_layer() {
        let sources = tree(&[
            ("lib.rs", "mod junction;"),
            ("junction/mod.rs", "mod model;\nmod vm;\n"),
            (
                "junction/vm/mod.rs",
                "mod keys;\nuse web_sys::Window;\nuse super::view::Panel;\nuse leptos::{prelude::*, web_sys::Event};\nfn f() { document(); document(); leptos::prelude::window(); }\n",
            ),
            ("junction/vm/keys.rs", "use super::super::*;\n"),
            (
                "junction/model/mod.rs",
                "use crate::junction::{vm::JunctionVm, view::{draw, draw as d}};\nuse super::super::junction;\nuse leptos::prelude::*;\n\nuse js_sys::Date;\n",
            ),
        ]);
        let expected = [
            "src/junction/model/mod.rs:1: uses junction::view::draw, which a model may not use",
            "src/junction/model/mod.rs:1: uses junction::vm::JunctionVm, which a model may not use",
            "src/junction/model/mod.rs:2: uses junction, which a model may not use",
            "src/junction/model/mod.rs:3: uses leptos::prelude::*, which a model may not use",
            "src/junction/model/mod.rs:5: uses js_sys::Date, which a model may not use",
            "src/junction/vm/keys.rs:1: uses junction::*, which a view-model may not use",
            "src/junction/vm/mod.rs:2: uses web_sys::Window, which a view-model may not use",
            "src/junction/vm/mod.rs:3: uses junction::view::Panel, which a view-model may not use",
            "src/junction/vm/mod.rs:4: uses leptos::web_sys::Event, which a view-model may not use",
            "src/junction/vm/mod.rs:5: uses document, which a view-model may not use",
            "src/junction/vm/mod.rs:5: uses leptos::prelude::window, which a view-model may not use",
        ];
        assert_eq!(unexcepted(&broken(&sources), &[]), expected);
    }

    #[test]
    fn an_exception_lets_its_break_pass_and_no_other() {
        let exceptions = [
            Entry { by: &["junction/vm/mod.rs"], uses: &["web_sys", "junction::view"], why: "A sample." },
            Entry { by: &["map"], uses: &["leptos::prelude", "js_sys::Date"], why: "A sample." },
        ];
        let covered = [
            vm_breaks("junction/vm/mod.rs", "web_sys"),
            vm_breaks("junction/vm/mod.rs", "web_sys::Window"),
            vm_breaks("junction/vm/mod.rs", "junction::view"),
            vm_breaks("junction/vm/mod.rs", "junction::view::Panel"),
            model_breaks("map/model/mod.rs", "leptos::prelude::*"),
            vm_breaks("map/vm/camera.rs", "js_sys::Date::now"),
        ];
        assert_eq!(unexcepted(&covered, &exceptions), Vec::<String>::new());

        let others = [
            model_breaks("junction/model/mod.rs", "web_sys::Window"),
            model_breaks("junction/model/mod.rs", "junction::view::Panel"),
            model_breaks("junction/model/mod.rs", "leptos::prelude::*"),
            vm_breaks("junction/vm/keys.rs", "web_sys::Window"),
            vm_breaks("junction/vm/mod.rs", "junction"),
            vm_breaks("junction/vm/mod.rs", "junction::viewer::Viewer"),
            vm_breaks("junction/vm/mod.rs", "web_sys_more::Window"),
            vm_breaks("junction/vm/mod.rs", "leptos::web_sys::Window"),
            model_breaks("map/model/mod.rs", "leptos"),
            vm_breaks("map/vm/camera.rs", "js_sys"),
            vm_breaks("map/vm/camera.rs", "web_sys::Window"),
        ];
        for other in others {
            let message = format!("src/{}:1: uses {}, which a {} may not use", other.used.file, other.used.path, other.layer);
            assert_eq!(unexcepted(&[covered[0].clone(), other], &exceptions), [message]);
        }
    }

    #[test]
    fn an_exception_nothing_uses_or_without_a_reason_is_faulty() {
        let breaks = broken(&tree(&[
            ("lib.rs", "mod junction;\nmod share;\n"),
            ("junction/mod.rs", "mod vm;"),
            ("junction/vm/mod.rs", "mod keys;\nuse leptos::prelude::*;\nuse web_sys::Window;\n"),
            ("junction/vm/keys.rs", "use super::super::view::Panel;"),
            ("share/mod.rs", "mod model;"),
            ("share/model.rs", "use leptos::prelude::*;"),
        ]));
        let sound = [
            Entry { by: &["junction/vm/mod.rs"], uses: &["web_sys"], why: "A sample." },
            Entry { by: &["junction"], uses: &["junction::view", "web_sys::Window"], why: "A sample." },
            Entry { by: &["share/model.rs"], uses: &["leptos"], why: "A sample." },
        ];
        assert_eq!(faulty(&breaks, &sound), Vec::<String>::new());

        let unsound = [
            Entry { by: &["share"], uses: &["leptos::prelude"], why: " \n" },
            Entry { by: &["junction/vm/mod.rs", "junction/vm/keys.rs"], uses: &["web_sys", "junction::view"], why: "A sample." },
            Entry { by: &["junction/vm/mod.rs"], uses: &["leptos::prelude"], why: "A sample." },
            Entry { by: &["map", "street"], uses: &["js_sys"], why: "" },
        ];
        let expected = [
            "EXCEPTIONS: nothing in junction/vm/mod.rs breaks a rule with junction::view",
            "EXCEPTIONS: nothing in junction/vm/keys.rs breaks a rule with web_sys",
            "EXCEPTIONS: nothing in junction/vm/mod.rs breaks a rule with leptos::prelude",
            "EXCEPTIONS: nothing in map breaks a rule with js_sys",
            "EXCEPTIONS: nothing in street breaks a rule with js_sys",
            "EXCEPTIONS: no reason for what [\"share\"] may use: [\"leptos::prelude\"]",
            "EXCEPTIONS: no reason for what [\"map\", \"street\"] may use: [\"js_sys\"]",
        ];
        assert_eq!(faulty(&breaks, &unsound), expected);
    }

    #[test]
    fn the_order_names_every_slice_once() {
        let mut order = ORDER.to_vec();
        order.sort_unstable();
        assert_eq!(order, SLICES);
    }

    #[test]
    fn an_upward_use_is_found() {
        let sources = Sources::from([
            ("lib.rs".into(), "mod sync; mod city;".into()),
            ("sync/mod.rs".into(), "use crate::city::store::CityStore;".into()),
            ("city/mod.rs".into(), "use crate::sync::model::Kind;".into()),
        ]);
        let found: Vec<_> = upward(&sources).into_iter().map(|u| (u.file, u.path)).collect();
        assert_eq!(found, [("sync/mod.rs".to_string(), "city::store::CityStore".to_string())]);
    }

    #[test]
    fn what_shared_uses_of_a_slice_is_upward_and_what_a_slice_uses_of_shared_is_not() {
        let sources = tree(&[
            ("lib.rs", "mod shared; mod sync; fn f() { crate::map::open(); }"),
            ("shared/mod.rs", "use crate::sync::model::Kind;"),
            ("sync/mod.rs", "use crate::shared::units::Units;"),
        ]);
        assert_eq!(upward(&sources), [used("shared/mod.rs", 1, "sync::model::Kind")]);
    }

    #[test]
    fn what_the_composition_root_holds_is_above_every_slice_and_shared() {
        let sources = tree(&[
            ("lib.rs", "mod shared; mod map; mod sync; pub fn json() {} fn f() { crate::json(); }"),
            ("shared/mod.rs", "use super::json;\nuse crate::shared::units::Units;\n"),
            ("map/mod.rs", "#[cfg(target_arch = \"wasm32\")]\nfn f() { let i = crate::i18n_browser(&p); }\n#[cfg(test)]\nfn g() { crate::i18n_for(l); }\n"),
            ("sync/mod.rs", "use crate::{i18n_for, shared::units::Units};\nfn f() { super::json(); }\n"),
        ]);
        let expected =
            [used("map/mod.rs", 2, "i18n_browser"), used("shared/mod.rs", 1, "json"), used("sync/mod.rs", 1, "i18n_for"), used("sync/mod.rs", 2, "json")];
        assert_eq!(upward(&sources), expected);
        assert_eq!(uses(&sources), []);
    }

    #[test]
    fn no_slice_uses_a_higher_one() {
        assert_eq!(upward(&guard_sources::sources()), []);
    }

    #[test]
    fn production_code_keeps_to_its_layer() {
        let breaks = broken(&guard_sources::sources());
        let refused = unexcepted(&breaks, EXCEPTIONS);
        assert!(refused.is_empty(), "{}", located(&refused));
        let faulty = faulty(&breaks, EXCEPTIONS);
        assert!(faulty.is_empty(), "{}", faulty.join("\n"));
    }

    #[test]
    fn only_the_editor_s_root_reads_a_crate_s_version() {
        let read = "const V: &str = env!(\"CARGO_PKG_VERSION\");\n";
        let others = "// env!(\"CARGO_PKG_VERSION\")\nconst S: &str = \"env!(CARGO_PKG_VERSION)\";\nfn f() { g(env!(\"CARGO_PKG_VERSION\")); }\n#[cfg(test)]\nmod tests {\n    fn t() { option_env!(\"CARGO_PKG_VERSION_MAJOR\"); }\n}\nconst N: &str = env!(\"CARGO_PKG_NAME\");\n";
        let sources = tree(&[("cityloom_editor/lib.rs", read), ("cityloom_shared/lib.rs", read), ("shell/mod.rs", others)]);
        let found: Vec<String> = version_readers(&sources).iter().map(|m| m.split_once(": ").unwrap().0.to_string()).collect();
        assert_eq!(found, ["src/cityloom_shared/lib.rs:1", "src/shell/mod.rs:3", "src/shell/mod.rs:6"]);
    }

    #[test]
    fn a_variable_named_by_anything_but_a_string_is_refused() {
        let others = "const A: &str = env!(concat!(\"CARGO_PKG_\", \"VERSION\"));\nmacro_rules! read {\n    ($n:expr) => {\n        env!($n)\n    };\n}\nconst B: Option<&str> = option_env!(NAME);\nconst C: &str = env!(r\"CARGO_MANIFEST_DIR\");\nconst D: bool = env != (1);\n";
        let sources = tree(&[("cityloom_editor/lib.rs", others), ("shell/mod.rs", others)]);
        let found: Vec<String> = version_readers(&sources).iter().map(|m| m.split_once(": ").unwrap().0.to_string()).collect();
        assert_eq!(found, ["src/shell/mod.rs:1", "src/shell/mod.rs:4", "src/shell/mod.rs:7"]);
    }

    #[test]
    fn no_slice_reads_its_own_crate_s_version() {
        let found = version_readers(&guard_sources::sources());
        assert!(found.is_empty(), "{}", located(&found));
    }

    /// The file and line of each fault of the roots of `files`.
    fn root_lines(files: &[(&str, &str)]) -> Vec<String> {
        root_faults(&tree(files)).iter().map(|m| m.split_once(": ").unwrap().0.to_string()).collect()
    }

    #[test]
    fn a_lower_crate_s_root_may_declare_modules_and_use() {
        let root = "//! The kernel.\n\n#![recursion_limit = \"1024\"]\n\n/// Shared.\npub mod shared;\n#[cfg(test)]\nuse shared::testing::{dom, ssr};\npub(crate) mod a;\nmod r#b;\npub use shared::json;\npub(in crate::shared) use shared::{atlas, symbols};\nuse ::std::fmt as f;\n#[cfg(test)]\nmod guard;\n";
        assert_eq!(root_lines(&[("cityloom_shared/lib.rs", root)]), Vec::<String>::new());
    }

    #[test]
    fn a_lower_crate_s_root_holds_no_logic() {
        for item in [
            "fn f() {}",
            "pub fn f() {}",
            "const A: u8 = 0;",
            "static A: u8 = 0;",
            "struct A;",
            "impl A {}",
            "trait A {}",
            "type A = u8;",
            "macro_rules! a { () => {} }",
            "include!(\"more.rs\");",
            "thread_local! { static A: u8 = 0; }",
            "mod inline { fn f() {} }",
            "pub extern crate cityloom_sync as sync;",
            "extern crate cityloom_sync;",
            "#[cfg(test)]\nmod tests {}",
            "#[wasm_bindgen]\npub fn f() {}",
            "pub(crate) const A: u8 = 0;",
        ] {
            let root = format!("pub mod shared;\n{item}\n");
            let line = 1 + item.lines().count();
            assert_eq!(root_lines(&[("cityloom_shared/lib.rs", &root)]), [format!("src/cityloom_shared/lib.rs:{line}")], "{item}");
        }
    }

    #[test]
    fn each_item_of_a_root_is_read_to_its_end() {
        let root = "fn a() {}\nconst B: S = S { x: 0 };\nstruct C;\nuse x::{y, z};\nextern crate w as v;\nmod d {}\nmod e;\nfn f() {}\n";
        let expected = [1, 2, 3, 5, 6, 8].map(|line| format!("src/cityloom_shared/lib.rs:{line}"));
        assert_eq!(root_lines(&[("cityloom_shared/lib.rs", root)]), expected);
        let nested = "mod inner {\n    pub extern crate cityloom_sync as sync;\n}\n";
        assert_eq!(root_lines(&[("cityloom_editor/lib.rs", nested)]), ["src/cityloom_editor/lib.rs:2"]);
    }

    #[test]
    fn no_root_gives_a_crate_another_name() {
        let logic = "fn f() {}\nextern crate std;\npub extern crate core;\n";
        assert_eq!(root_lines(&[("cityloom_editor/lib.rs", logic)]), Vec::<String>::new());
        let renamed = "mod junction;\npub extern crate cityloom_sync as sync;\n#[cfg(test)]\npub(crate) extern crate cityloom_city as city;\n";
        let expected = ["src/cityloom_editor/lib.rs:2", "src/cityloom_editor/lib.rs:4"];
        assert_eq!(root_lines(&[("cityloom_editor/lib.rs", renamed)]), expected);
        let private = "mod junction;\nextern crate cityloom_sync as sync;\nfn f() {\n    extern crate std as s;\n}\n";
        let expected = ["src/cityloom_editor/lib.rs:2", "src/cityloom_editor/lib.rs:4"];
        assert_eq!(root_lines(&[("cityloom_editor/lib.rs", private)]), expected);
        // Only a root's: a slice's `extern crate` is read as a use.
        assert_eq!(root_lines(&[("junction/mod.rs", renamed)]), Vec::<String>::new());
    }

    #[test]
    fn every_crate_s_root_is_as_it_may_be() {
        let found = root_faults(&guard_sources::sources());
        assert!(found.is_empty(), "{}", located(&found));
    }
}
