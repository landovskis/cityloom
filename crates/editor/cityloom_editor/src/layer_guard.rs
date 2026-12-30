//! Check layers within a slice, crate roots and product version use.
//! Bazel target visibility controls dependencies between crates.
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
pub(crate) const SLICES: &[&str] = &[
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

/// Match every slice in an exception's `by` field.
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

/// An exception to a layer rule.
struct Entry {
    /// Who: a slice's folder, a file (`map/vm/report.rs`), or `ANY` slice.
    by: &'static [&'static str],
    /// What: path prefixes matched one component at a time.
    uses: &'static [&'static str],
    why: &'static str,
}

/// The breaks of a layer's rules that are let pass, if any.
const EXCEPTIONS: &[Entry] = &[];

/// A path in production code. Their order is by file, then line, then path.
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
}

impl Reading {
    fn used(&self, path: String) -> Use {
        Use { file: self.file.clone(), line: self.line, path }
    }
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
            return self.path(t, i, module, kind);
        }
        if starts_library(t, i) {
            return self.path(t, i, &[], Kind::Library);
        }
        if is_bare_call(t, i) {
            self.keep(t[i].span().start().line, &[t[i].to_string()], Kind::Call);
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

    /// Finds what the path of `kind` at `t[i]` names, from `from`, and gives where the path
    /// ends.
    fn path(&mut self, t: &[TokenTree], mut i: usize, from: &[String], kind: Kind) -> usize {
        let mut at = from.to_vec();
        while let Some(part) = t.get(i) {
            match part {
                TokenTree::Ident(name) if name == "crate" || self.is_editor_crate(name) => at.clear(),
                TokenTree::Ident(name) if name == "self" => {}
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
            self.keep(part.span().start().line, &at, kind);
            return i;
        }
        i
    }

    /// Finds what each name of the group of a path of `kind` names, from `from`.
    fn names(&mut self, group: &Group, from: &[String], kind: Kind) {
        let t: Vec<TokenTree> = group.stream().into_iter().collect();
        let mut i = 0;
        while i < t.len() {
            i = self.path(&t, i, from, kind);
            // An alias changes nothing in what is used.
            i += t[i..].iter().take_while(|x| !is_punct(x, ',')).count() + 1;
        }
    }

    fn keep(&mut self, line: usize, path: &[String], kind: Kind) {
        self.found.push(Reading { file: self.file.to_string(), line, path: path.to_vec(), kind });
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
        let root = "pub mod street {\n    pub mod model;\n    pub use cityloom_storage_model::sync;\n}\n";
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
        let (files, _) = read_all(&sources);
        assert!(files.contains("junction/mod.rs") && files.contains("junction/model/mod.rs"));
    }

    fn used(file: &str, line: usize, path: &str) -> Use {
        Use { file: file.to_string(), line, path: path.to_string() }
    }

    fn one(file: &str, path: &str) -> Use {
        used(file, 1, path)
    }

    #[test]
    fn a_message_names_the_real_path_of_its_file() {
        let messages = ["src/units.rs:3: uses x".to_string(), "src/none/such.rs:1: uses y".to_string(), "EXCEPTIONS: nothing".to_string()];
        assert_eq!(located(&messages), "crates/util/cityloom_util_text_model/src/units.rs:3: uses x\nsrc/none/such.rs:1: uses y\nEXCEPTIONS: nothing");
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
    fn a_folder_that_is_no_known_slice_is_unknown() {
        let src = std::env::temp_dir().join(format!("cityloom-layer-guard-{}", std::process::id()));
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
    fn every_source_folder_is_known() {
        let unknown: Vec<String> = guard_sources::CRATES
            .iter()
            .flat_map(|krate| {
                let src = guard_sources::crate_dir(&guard_sources::crates_dir(), krate).join("src");
                unknown_folders(&src)
                    .into_iter()
                    .filter(|folder| *krate != "cityloom_storage" || folder != "store")
                    .filter(|folder| *krate != "cityloom_util_draw_model" || !matches!(folder.as_str(), "diagram" | "iso"))
                    .map(move |folder| format!("crates/{krate}/src/{folder}/"))
            })
            .collect();
        assert!(unknown.is_empty(), "folders of src/ that are neither in SLICES nor {SHARED}:\n{}", unknown.join("\n"));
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
        let sources = tree(&[("cityloom_editor/lib.rs", read), ("cityloom_util_browser/lib.rs", read), ("shell/mod.rs", others)]);
        let found: Vec<String> = version_readers(&sources).iter().map(|m| m.split_once(": ").unwrap().0.to_string()).collect();
        assert_eq!(found, ["src/cityloom_util_browser/lib.rs:1", "src/shell/mod.rs:3", "src/shell/mod.rs:6"]);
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
        assert_eq!(root_lines(&[("cityloom_util_browser/lib.rs", root)]), Vec::<String>::new());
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
            "pub extern crate cityloom_storage as sync;",
            "extern crate cityloom_storage;",
            "#[cfg(test)]\nmod tests {}",
            "#[wasm_bindgen]\npub fn f() {}",
            "pub(crate) const A: u8 = 0;",
        ] {
            let root = format!("pub mod shared;\n{item}\n");
            let line = 1 + item.lines().count();
            assert_eq!(root_lines(&[("cityloom_util_browser/lib.rs", &root)]), [format!("src/cityloom_util_browser/lib.rs:{line}")], "{item}");
        }
    }

    #[test]
    fn each_item_of_a_root_is_read_to_its_end() {
        let root = "fn a() {}\nconst B: S = S { x: 0 };\nstruct C;\nuse x::{y, z};\nextern crate w as v;\nmod d {}\nmod e;\nfn f() {}\n";
        let expected = [1, 2, 3, 5, 6, 8].map(|line| format!("src/cityloom_util_browser/lib.rs:{line}"));
        assert_eq!(root_lines(&[("cityloom_util_browser/lib.rs", root)]), expected);
        let nested = "mod inner {\n    pub extern crate cityloom_storage as sync;\n}\n";
        assert_eq!(root_lines(&[("cityloom_editor/lib.rs", nested)]), ["src/cityloom_editor/lib.rs:2"]);
    }

    #[test]
    fn no_root_gives_a_crate_another_name() {
        let logic = "fn f() {}\nextern crate std;\npub extern crate core;\n";
        assert_eq!(root_lines(&[("cityloom_editor/lib.rs", logic)]), Vec::<String>::new());
        let renamed = "mod junction;\npub extern crate cityloom_storage as sync;\n#[cfg(test)]\npub(crate) extern crate cityloom_city as city;\n";
        let expected = ["src/cityloom_editor/lib.rs:2", "src/cityloom_editor/lib.rs:4"];
        assert_eq!(root_lines(&[("cityloom_editor/lib.rs", renamed)]), expected);
        let private = "mod junction;\nextern crate cityloom_storage as sync;\nfn f() {\n    extern crate std as s;\n}\n";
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
