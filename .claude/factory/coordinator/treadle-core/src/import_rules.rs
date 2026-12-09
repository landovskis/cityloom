//! The rules of the code flow that are not about one path: what a stub is, the red commit's trailer, and what the
//! implementer may change in manifests. Pure functions: the host reads git and the plan, and hands the facts here.

/// One commit of a station's bundle, as `git log` gives it. Lists of them are OLDEST FIRST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitInfo {
    pub sha: String,
    pub message: String,
}

/// Whether `new` is `old` plus stubs: no line of `old` is removed or changed, and every added line is a signature,
/// a `todo!()` body or a placeholder value. Line-based and strict: a line it does not recognise is not a stub, so
/// the red commit is refused (fail closed) and the test-writer writes the stub in the plain forms its brief shows.
pub fn is_stub_diff(old: &str, new: &str) -> bool {
    let mut old_lines = old.lines().peekable();
    for line in new.lines() {
        if old_lines.peek() == Some(&line) {
            old_lines.next();
        } else if !is_stub_line(line) {
            return false;
        }
    }
    // Every old line was kept, in order: none was removed or changed. (Which of equal lines counts as the added one
    // does not matter: the added lines are the same multiset either way.)
    old_lines.next().is_none()
}

/// Whether `new` is `old` with lines added and none removed or changed (a table of a guard gains an entry).
pub fn is_additions_only(old: &str, new: &str) -> bool {
    added_lines(old, new).is_some()
}

/// The lines of `new` that `old` does not account for, in order, each with whether the line before it in `new` is also
/// added; `None` if an old line was removed or changed.
/// An added line, with the line before it in `new` and whether that one is added too.
type Added<'a> = (&'a str, Option<(&'a str, bool)>);

fn added_lines<'a>(old: &str, new: &'a str) -> Option<Vec<Added<'a>>> {
    let mut old_lines = old.lines().peekable();
    let mut added = Vec::new();
    let mut previous: Option<(&str, bool)> = None;
    for line in new.lines() {
        if old_lines.peek() == Some(&line) {
            old_lines.next();
            previous = Some((line, false));
        } else {
            added.push((line, previous));
            previous = Some((line, true));
        }
    }
    old_lines.next().is_none().then_some(added)
}

/// Whether `new` is the Fluent file `old` plus new messages: every added line is blank, a `#` comment, a message or
/// term head `id = text`, or an indented continuation (attribute, variant, text) of an added message. An indented line
/// right after an old line would change an old message, and a head right after an old line ending in `=` would cut
/// its value off, so both are refused.
pub fn is_fluent_additions(old: &str, new: &str) -> bool {
    let Some(added) = added_lines(old, new) else { return false };
    added.iter().all(|(line, previous)| {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            return true;
        }
        if line.starts_with([' ', '\t']) {
            return previous.is_some_and(|(_, was_added)| was_added);
        }
        let Some((id, _)) = line.split_once('=') else { return false };
        let id = id.trim_end();
        let id = id.strip_prefix('-').unwrap_or(id);
        let head = id.starts_with(|c: char| c.is_ascii_alphabetic()) && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
        head && !previous.is_some_and(|(p, was_added)| !was_added && p.trim_end().ends_with('='))
    })
}

/// What the red commit may do to `path`, from its old and new content: the one proof the host hands `check_import` as
/// `stub_only`. Guard tables, the feature list and Fluent files take additions; every other file takes stubs only.
pub fn is_red_change(path: &str, old: &str, new: &str) -> bool {
    if crate::import_check::RED_ADDITIONS.contains(&path) {
        is_additions_only(old, new)
    } else if path.ends_with(".ftl") {
        is_fluent_additions(old, new)
    } else {
        is_stub_diff(old, new)
    }
}

/// A body that adds no behaviour: `todo!()`, or the smallest value that compiles (`test-writer.md`).
fn is_placeholder(expr: &str) -> bool {
    let e = expr.trim().trim_end_matches(';').trim();
    let todo = e
        .strip_prefix("todo!(")
        .and_then(|r| r.strip_suffix(')'))
        .is_some_and(|m| m.is_empty() || (m.starts_with('"') && m.ends_with('"') && m.len() >= 2 && !m[1..m.len() - 1].contains('"')));
    todo || matches!(
        e,
        "Vec::new()"
            | "String::new()"
            | "Default::default()"
            | "None"
            | "false"
            | "true"
            | "()"
            | "0"
            | "0.0"
            | "\"\""
            | "HashMap::new()"
            | "BTreeMap::new()"
            | "HashSet::new()"
    )
}

const ITEM_WORDS: &[&str] = &["fn", "struct", "enum", "trait", "impl", "type", "mod"];

fn is_stub_line(line: &str) -> bool {
    let t = line.trim();
    let t = t.strip_prefix("#[cfg(test)] ").unwrap_or(t).trim_start();
    if t.is_empty() || t.starts_with("//") || matches!(t, "}" | "};" | "}," | ")" | "),") || is_placeholder(t) {
        return true;
    }
    if t == "#[cfg(test)]" || (t.starts_with("#[derive(") && t.ends_with(")]")) {
        return true;
    }
    // Strip a visibility and the qualifiers of an item, then see if it is one.
    let mut rest = t;
    if let Some(r) = rest.strip_prefix("pub") {
        rest = match r.strip_prefix('(') {
            Some(inner) => inner.split_once(')').map_or("", |(_, after)| after),
            None => r,
        };
        rest = rest.trim_start();
    }
    if rest.starts_with("use ") {
        return rest.ends_with(';');
    }
    while let Some(r) = ["async ", "unsafe ", "const "].iter().find_map(|q| rest.strip_prefix(q)) {
        rest = r;
    }
    let word = rest.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("");
    if ITEM_WORDS.contains(&word) {
        return is_item_line(rest);
    }
    is_field_or_variant(rest) || is_signature_close(t)
}

/// `fn ...`, `struct ...` and the like: a head that opens a block or ends a declaration, or a one-line item whose
/// body is a placeholder. Exactly one `{`, last, so nothing runs before it.
fn is_item_line(item: &str) -> bool {
    let opens = item.matches('{').count();
    if item.ends_with('{') {
        return opens == 1;
    }
    if opens == 0 {
        return item.ends_with(';') || item.ends_with('(') || item.ends_with(',');
    }
    // `fn f() -> T { body }`: one body, between the first `{` and the last `}`.
    let Some((_, body)) = item.split_once('{') else { return false };
    let Some(body) = body.strip_suffix('}') else { return false };
    opens == 1 && (body.trim().is_empty() || is_placeholder(body))
}

/// `name: Type,` (a field or parameter) or `name: placeholder,` (a new field in a literal), `&self,`, `Variant,` or
/// `Variant(Type),`. What follows a colon or a bracket is type syntax or a placeholder, never a call or a path of
/// behaviour: `x: evil(),` and `Some(evil()),` are code.
fn is_field_or_variant(t: &str) -> bool {
    let Some(body) = t.strip_suffix(',') else { return false };
    if matches!(body, "self" | "&self" | "&mut self" | "mut self") {
        return true;
    }
    if let Some((name, ty)) = body.split_once(':') {
        let name = name.trim().trim_start_matches("pub ").trim();
        return is_ident(name) && (is_placeholder(ty) || is_type(ty));
    }
    let (name, tail) = body.split_once('(').map_or((body, None), |(n, r)| (n, Some(r)));
    is_ident(name) && name.starts_with(|c: char| c.is_ascii_uppercase()) && tail.is_none_or(|r| r.strip_suffix(')').is_some_and(is_type))
}

/// Type syntax only: names, `::`, `<>`, `&`, `[]`, lifetimes, tuples; no `name(` (a call), no operators, no literals.
fn is_type(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() || !s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '<' | '>' | '&' | '[' | ']' | '\'' | '(' | ')' | ',' | ' ')) {
        return false;
    }
    let mut depth = 0i32;
    let mut before: Option<char> = None; // the last character that is not a space
    for c in s.chars() {
        match c {
            '(' if before.is_some_and(|b| b.is_ascii_alphanumeric() || b == '_' || b == '>') => return false,
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return false;
        }
        if c != ' ' {
            before = Some(c);
        }
    }
    depth == 0 && s.chars().any(|c| c.is_ascii_alphanumeric() || c == '(')
}

fn is_ident(s: &str) -> bool {
    !s.is_empty() && s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The end of a multi-line signature: `) -> T {`, `) {`, `) -> T;`.
fn is_signature_close(t: &str) -> bool {
    t.starts_with(')') && (t.ends_with('{') && t.matches('{').count() == 1 || t.ends_with(';') && !t.contains('{'))
}

/// `commits` are OLDEST FIRST. The first new commit carries the `Factory-Red: <key>` line; later ones need not. `version_path_ok` is the host's
/// word that the commits are on the path the import accepts. The line is read as `gate.py` reads it (a whole line of
/// the message, anywhere in it), not as git's own trailer block, which a blank line before it would hide.
pub fn check_red_commits(commits: &[CommitInfo], key: &str, version_path_ok: bool) -> Result<(), Vec<String>> {
    let mut faults = Vec::new();
    if !version_path_ok {
        faults.push("the red commits are not on the path the import accepts".to_string());
    }
    if !key.strip_prefix("CLM-").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
        faults.push(format!("the issue key {key:?} is not CLM-<digits>"));
        return Err(faults);
    }
    let want = format!("Factory-Red: {key}");
    match commits.first() {
        None => faults.push(format!("no commit: the first new commit must carry the line `{want}`")),
        Some(first) if !first.message.lines().any(|l| l == want) => {
            faults.push(format!("{}: the first new commit lacks the line `{want}`", first.sha));
        }
        Some(_) => {}
    }
    if faults.is_empty() { Ok(()) } else { Err(faults) }
}

/// The path of the editor's manifest, whose version line only the batch that merges the pull request raises.
const VERSION_MANIFEST: &str = "crates/cityloom_editor/Cargo.toml";

/// What the green commits may not change besides paths: the version line, and a manifest or lock the plan's
/// `## Dependencies` section does not name. A manifest is named by its path. A lock follows its ecosystem: it is
/// allowed once the section names a manifest of that ecosystem (a `Cargo.toml`, a `package.json`), since adding the
/// dependency there rewrites the lock. A plan with no such section (empty text) allows none.
pub fn check_green_extras(entries_manifest_or_lock_changed: &[String], plan_dependencies: &str, version_line_changed: bool) -> Result<(), Vec<String>> {
    let mut faults = Vec::new();
    if version_line_changed {
        faults.push(format!("{VERSION_MANIFEST}: the version line changes, which only the batch that merges the pull request may do, never the implementer"));
    }
    let tokens: Vec<&str> = plan_dependencies
        .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '/' | '-')))
        .map(|t| t.trim_end_matches('.'))
        .filter(|t| !t.is_empty())
        .collect();
    let names_manifest = |file: &str| tokens.iter().any(|t| *t == file || t.ends_with(&format!("/{file}")));
    for path in entries_manifest_or_lock_changed {
        let base = path.rsplit('/').next().unwrap_or(path);
        let named = tokens.contains(&path.as_str())
            || match base {
                "Cargo.lock" => names_manifest("Cargo.toml"),
                "package-lock.json" | "yarn.lock" | "pnpm-lock.yaml" => names_manifest("package.json"),
                _ => false,
            };
        if !named {
            faults.push(format!("{path}: a manifest or lock the plan's `## Dependencies` does not name, which the implementer may not change"));
        }
    }
    if faults.is_empty() { Ok(()) } else { Err(faults) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(message: &str) -> CommitInfo {
        CommitInfo { sha: "a".repeat(40), message: message.into() }
    }

    // ---- is_stub_diff
    #[test]
    fn a_new_function_with_a_todo_body_is_a_stub() {
        let old = "pub fn a() -> u8 {\n    1\n}\n";
        let new = "pub fn a() -> u8 {\n    1\n}\n\n/// Splits.\npub fn split(x: &str) -> Vec<String> {\n    todo!()\n}\n";
        assert!(is_stub_diff(old, new));
        assert!(is_stub_diff("", "pub fn f() -> bool {\n    false\n}\n"));
        assert!(is_stub_diff(
            "",
            "pub struct S {\n    pub a: u32,\n}\nimpl S {\n    pub fn n(&self) -> Option<u8> { None }\n    pub fn m(\n        &self,\n        x: u8,\n    ) -> u8 {\n        todo!(\"later\")\n    }\n}\n"
        ));
        assert!(is_stub_diff("", "use crate::a::{B, C};\n#[derive(Debug)]\npub enum E {\n    A,\n    B(u8),\n}\n"));
    }
    #[test]
    fn behaviour_is_no_stub() {
        let old = "pub fn a() -> u8 {\n    1\n}\n";
        assert!(!is_stub_diff(old, "pub fn a() -> u8 {\n    2\n}\n"), "a changed line");
        assert!(!is_stub_diff(old, "pub fn a() -> u8 {\n}\n"), "a removed line");
        assert!(!is_stub_diff(old, "pub fn a() -> u8 {\n    1\n}\npub fn b() -> u8 {\n    a() + 1\n}\n"));
        assert!(!is_stub_diff("", "pub fn b() -> u8 { evil(); 0 }\n"));
        assert!(!is_stub_diff("", "pub fn b() -> u8 { 7 }\n"));
        assert!(!is_stub_diff("", "pub fn b() { evil(); if c {\n    todo!()\n}\n}\n"));
        assert!(!is_stub_diff("", "let x = 1;\n"));
        assert!(!is_stub_diff("", "#[allow(dead_code)]\n"));
        assert!(!is_stub_diff("", "#[ignore]\n"));
        assert!(!is_stub_diff("", "pub const X: u8 = compute();\n"));
    }
    #[test]
    fn a_call_in_a_field_or_variant_line_is_no_stub() {
        let old = "let a = S {\n    y: 1,\n};\n";
        for line in ["    x: evil(),", "    x: self.secret(),", "    Some(evil()),", "    x: a + b,", "    x: Foo::new(1),", "    X(f(1)),"] {
            let new = format!("let a = S {{\n    y: 1,\n{line}\n}};\n");
            assert!(!is_stub_diff(old, &new), "{line}");
        }
        for line in [
            "    x: u32,",
            "    pub x: Vec<(u8, String)>,",
            "    x: &'a [u8],",
            "    x: Vec::new(),",
            "    x: None,",
            "    V(Vec<u8>),",
            "    V(u8, String),",
            "    V,",
        ] {
            let new = format!("pub enum E {{\n    y: 1,\n{line}\n}}\n");
            assert!(is_stub_diff("pub enum E {\n    y: 1,\n}\n", &new), "{line}");
        }
    }
    #[test]
    fn additions_only_and_fluent_additions() {
        assert!(is_additions_only("a\nb\n", "a\nx\nb\ny\n"));
        assert!(!is_additions_only("a\nb\n", "a\nc\n"));
        assert!(!is_additions_only("a\nb\n", "a\n"));
        let old = "hello = Hi\nbye = Bye\n";
        assert!(is_fluent_additions(old, "hello = Hi\nbye = Bye\n\n# new\nnew-one = N { $n }\n    .title = T\n"));
        assert!(is_fluent_additions(old, "hello = Hi\nnew =\n    multi\n    line\nbye = Bye\n"));
        assert!(!is_fluent_additions(old, "hello = Hello\nbye = Bye\n"), "a changed message");
        assert!(!is_fluent_additions(old, "bye = Bye\n"), "a removed message");
        assert!(!is_fluent_additions(old, "hello = Hi\n    extra\nbye = Bye\n"), "a continuation of an old message");
        assert!(!is_fluent_additions("a =\n    v\n", "a =\nb = x\n    v\n"), "cuts an old value");
        assert!(!is_fluent_additions(old, "hello = Hi\nbye = Bye\nnot a message\n"));
        assert!(!is_fluent_additions(old, "hello = Hi\nbye = Bye\n1x = y\n"));
        assert!(is_red_change("crates/cityloom_editor/src/dependency_guard.rs", "a\n", "a\nb\n"));
        assert!(!is_red_change("crates/cityloom_editor/src/dependency_guard.rs", "a\nb\n", "a\n"));
        assert!(!is_red_change("crates/x/src/i18n/en.ftl", "a = b\n", "a = c\n"));
        assert!(!is_red_change("crates/x/src/lib.rs", "", "fn f() { evil() }\n"));
    }
    #[test]
    fn a_malformed_key_is_refused() {
        for key in ["", "CLM-", "clm-1", "CLM-1x", "CLM-1\nx", "42"] {
            let c = [commit(&format!("Factory-Red: {key}\n"))];
            assert!(check_red_commits(&c, key, true).is_err(), "{key:?}");
        }
    }
    #[test]
    fn an_unchanged_file_is_a_stub_diff_of_nothing() {
        assert!(is_stub_diff("a\nb\n", "a\nb\n"));
    }

    // ---- check_red_commits
    #[test]
    fn red_needs_the_trailer_on_its_first_commit() {
        let ok = [commit("Tests for the split\n\nFactory-Red: CLM-42\n"), commit("more tests\n")];
        assert_eq!(check_red_commits(&ok, "CLM-42", true), Ok(()));
        let faults = check_red_commits(&[commit("Tests\n"), commit("more\n\nFactory-Red: CLM-42\n")], "CLM-42", true).unwrap_err();
        assert!(faults[0].contains("Factory-Red: CLM-42"), "{faults:?}");
        for message in ["Factory-Red: CLM-43\n", "x Factory-Red: CLM-42\n", "Factory-Red: CLM-42 \n", "factory-red: CLM-42\n", "Factory-Red:CLM-42\n"] {
            assert!(check_red_commits(&[commit(message)], "CLM-42", true).is_err(), "{message:?}");
        }
        assert!(check_red_commits(&[], "CLM-42", true).is_err(), "no commit is no red commit");
        assert!(check_red_commits(&ok, "CLM-42", false).is_err(), "off the accepted path");
    }
    #[test]
    fn a_trailer_after_a_blank_line_still_counts() {
        // The runbooks grep the message by line, as gate.py does: git's own trailer block would miss this.
        assert_eq!(check_red_commits(&[commit("Subject\n\nBody\n\nFactory-Red: CLM-7\n\nCo-Authored-By: X\n")], "CLM-7", true), Ok(()));
    }

    // ---- check_green_extras
    fn changed(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|p| p.to_string()).collect()
    }
    #[test]
    fn green_refuses_the_version_line() {
        let faults = check_green_extras(&[], "", true).unwrap_err();
        assert!(faults[0].contains("version"), "{faults:?}");
        assert_eq!(check_green_extras(&[], "", false), Ok(()));
    }
    #[test]
    fn green_refuses_an_unnamed_dependency() {
        let faults = check_green_extras(&changed(&["crates/x/Cargo.toml", "Cargo.lock"]), "", false).unwrap_err();
        assert_eq!(faults.len(), 2);
        let faults = check_green_extras(&changed(&["crates/x/Cargo.toml"]), "Add `serde` to crates/y/Cargo.toml.", false).unwrap_err();
        assert_eq!(faults.len(), 1);
        // A prefix of a path is not the path.
        assert!(check_green_extras(&changed(&["crates/x/Cargo.toml"]), "crates/x/Cargo.toml.bak", false).is_err());
        assert!(check_green_extras(&changed(&["Cargo.lock"]), "Add serde.", false).is_err());
    }
    #[test]
    fn green_allows_a_named_dependency() {
        let plan = "- `serde` 1.0 in `crates/x/Cargo.toml`, for the wire format.\n";
        assert_eq!(check_green_extras(&changed(&["crates/x/Cargo.toml"]), plan, false), Ok(()));
        // Naming a manifest of the ecosystem names the lock that follows it.
        assert_eq!(check_green_extras(&changed(&["crates/x/Cargo.toml", "Cargo.lock"]), plan, false), Ok(()));
        assert!(check_green_extras(&changed(&["website/package-lock.json"]), plan, false).is_err(), "another ecosystem");
    }
    #[test]
    fn green_refusal_text_names_the_path_and_rule() {
        let faults = check_green_extras(&changed(&["crates/x/Cargo.toml"]), "", true).unwrap_err();
        assert!(faults.iter().any(|f| f.contains("crates/x/Cargo.toml") && f.contains("## Dependencies")), "{faults:?}");
        assert!(faults.iter().any(|f| f.contains("crates/cityloom_editor/Cargo.toml") && f.contains("version")), "{faults:?}");
    }
}
