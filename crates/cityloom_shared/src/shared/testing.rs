//! Helpers for the slices' tests: every slice's words, read from disk since the root's registry is above the slices,
//! and drawing components to HTML on the host.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;

use fluent_syntax::ast::{Entry, Expression, InlineExpression, Pattern, PatternElement};
use fluent_syntax::parser::parse;
use leptos::prelude::*;
use leptos::tachys::view::RenderHtml;

use crate::shared::i18n::{I18n, Locale, Resources};

/// The words of the app in `locale`: those of every editor crate's `src/*/i18n/`.
pub fn i18n_for(locale: Locale) -> Rc<I18n> {
    static WORDS: OnceLock<Vec<Resources>> = OnceLock::new();
    I18n::new(locale, WORDS.get_or_init(|| word_folders().into_iter().map(|(_, words)| words).collect()))
}

/// Every `i18n/` folder of the editor crates, with the words in it. Read again at each call, and never freed.
pub fn word_folders() -> Vec<(PathBuf, Resources)> {
    word_folders_under(&Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))
}

/// `word_folders`, of the crates under `dir` whose manifest marks them as the editor's (`editor = true` under
/// `[package.metadata.cityloom]`). A folder with no manifest of its own groups crates (`crates/streets/`).
fn word_folders_under(dir: &Path) -> Vec<(PathBuf, Resources)> {
    let mut out = Vec::new();
    for folder in folders_in(dir) {
        let Ok(manifest) = std::fs::read_to_string(folder.join("Cargo.toml")) else {
            out.extend(word_folders_under(&folder));
            continue;
        };
        let manifest: toml::Table = toml::from_str(&manifest).unwrap_or_else(|e| panic!("{}: {e}", folder.display()));
        let marked = manifest.get("package").and_then(|p| p.get("metadata")?.get("cityloom")?.get("editor")?.as_bool());
        if marked != Some(true) {
            continue;
        }
        // Bazel's runfiles hold a crate's manifest and words only, so one with no words, the composition root, has no
        // src/ in the tests of the other crates.
        let src = folder.join("src");
        if !src.is_dir() {
            continue;
        }
        for i18n in folders_in(&src).into_iter().map(|slice| slice.join("i18n")).filter(|i18n| i18n.is_dir()) {
            let read = |file: &str| -> &'static str {
                let path = i18n.join(file);
                Box::leak(std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).into_boxed_str())
            };
            out.push((i18n.clone(), Resources { en: read("en.ftl"), fr: read("fr.ftl") }));
        }
    }
    out
}

/// The folders in `dir`, sorted. Through links: Bazel's runfiles are links to the files.
fn folders_in(dir: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    let mut out: Vec<PathBuf> = entries.map(|entry| entry.unwrap().path()).filter(|path| path.is_dir()).collect();
    out.sort();
    out
}

/// What a `Said` says in English, in metres.
pub fn en(said: &crate::shared::said::Said) -> String {
    crate::shared::said::say_now(&i18n_for(crate::shared::i18n::Locale::En), crate::shared::units::Units::Metres, said)
}

/// What a `Said` says in Canadian French, in metres.
pub fn fr(said: &crate::shared::said::Said) -> String {
    crate::shared::said::say_now(&i18n_for(crate::shared::i18n::Locale::FrCa), crate::shared::units::Units::Metres, said)
}

/// A component drawn to HTML, without the empty comments (`<!>`) Leptos puts between nodes: nobody sees them, and there
/// are more of them when it is built with `--cfg erase_components`, as CI builds the tests.
pub fn html(view: impl FnOnce() -> AnyView) -> String {
    let owner = Owner::new();
    owner.set();
    view().to_html().replace("<!>", "")
}

pub fn count(html: &str, needle: &str) -> usize {
    html.matches(needle).count()
}

pub fn button_tag(html: &str, id: &str) -> String {
    let at = html.find(&format!("id=\"{id}\"")).unwrap();
    let start = html[..at].rfind("<button").unwrap();
    let end = html[at..].find('>').unwrap() + at;
    html[start..=end].to_string()
}

fn variables_in_inline(e: &InlineExpression<&str>, out: &mut BTreeSet<String>) {
    match e {
        InlineExpression::VariableReference { id } => {
            out.insert(id.name.to_string());
        }
        InlineExpression::Placeable { expression } => variables_in_expression(expression, out),
        InlineExpression::FunctionReference { arguments, .. } | InlineExpression::TermReference { arguments: Some(arguments), .. } => {
            for p in &arguments.positional {
                variables_in_inline(p, out);
            }
            for n in &arguments.named {
                variables_in_inline(&n.value, out);
            }
        }
        _ => {}
    }
}

fn variables_in_expression(e: &Expression<&str>, out: &mut BTreeSet<String>) {
    match e {
        Expression::Inline(i) => variables_in_inline(i, out),
        Expression::Select { selector, variants } => {
            variables_in_inline(selector, out);
            for v in variants {
                variables_in_pattern(&v.value, out);
            }
        }
    }
}

fn variables_in_pattern(p: &Pattern<&str>, out: &mut BTreeSet<String>) {
    for el in &p.elements {
        if let PatternElement::Placeable { expression } = el {
            variables_in_expression(expression, out);
        }
    }
}

fn messages(text: &str, lang: &str, problems: &mut Vec<String>) -> BTreeMap<String, BTreeSet<String>> {
    let resource = match parse(text) {
        Ok(r) => r,
        Err((r, errors)) => {
            problems.push(format!("{lang} does not parse: {errors:?}"));
            r
        }
    };
    let mut map = BTreeMap::new();
    for entry in &resource.body {
        if let Entry::Message(m) = entry {
            let mut vars = BTreeSet::new();
            if let Some(p) = &m.value {
                variables_in_pattern(p, &mut vars);
            }
            map.insert(m.id.name.to_string(), vars);
        }
    }
    map
}

/// What differs between the two languages of one slice: ids in one only, variables that differ,
/// and a file that does not parse.
pub fn parity_problems(en: &str, fr: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let (e, f) = (messages(en, "en", &mut problems), messages(fr, "fr", &mut problems));
    for id in e.keys().filter(|k| !f.contains_key(*k)) {
        problems.push(format!("{id}: missing in fr"));
    }
    for id in f.keys().filter(|k| !e.contains_key(*k)) {
        problems.push(format!("{id}: missing in en"));
    }
    for (id, ev) in &e {
        if let Some(fv) = f.get(id).filter(|fv| *fv != ev) {
            let join = |s: &BTreeSet<String>| s.iter().cloned().collect::<Vec<_>>().join(", ");
            problems.push(format!("{id}: variables differ (en: {}; fr: {})", join(ev), join(fv)));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_those_of_every_marked_crate_however_deep() {
        let dir = std::env::temp_dir().join(format!("cityloom-testing-words-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let marked = "[package.metadata.cityloom]\neditor = true\n";
        for (path, text) in [
            ("near/Cargo.toml", marked),
            ("near/src/street/i18n/en.ftl", "near-en"),
            ("near/src/street/i18n/fr.ftl", "near-fr"),
            ("near/src/plain/mod.rs", ""),
            // A crate with no words may have no src/ in Bazel's runfiles, which hold its manifest and its words.
            ("wordless/Cargo.toml", marked),
            ("group/deep/Cargo.toml", marked),
            ("group/deep/src/city/i18n/en.ftl", "deep-en"),
            ("group/deep/src/city/i18n/fr.ftl", "deep-fr"),
            ("unmarked/Cargo.toml", "[package]\nname = \"unmarked\"\n"),
            ("unmarked/src/map/i18n/en.ftl", "no"),
        ] {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let read: Vec<_> = word_folders_under(&dir).into_iter().map(|(folder, words)| (folder, words.en, words.fr)).collect();
        assert_eq!(read, [(dir.join("group/deep/src/city/i18n"), "deep-en", "deep-fr"), (dir.join("near/src/street/i18n"), "near-en", "near-fr")]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
