//! The controls of `cityloom_ui` are the only ones of their kind: no slice draws its own radio group, stepper, headed
//! section of the details or tray; and the question asked before something is done is the design system's.

#[cfg(test)]
mod tests {
    use crate::guard_sources::{self, Sources, tests::crates_with};

    const STREET: &str = "street/view/inspector.rs";
    const JUNCTION: &str = "junction/view/inspector.rs";
    const ACCOUNT: &str = "account/view.rs";

    /// The part of a file before its first test module (`#[cfg(test)]`, then `mod` or `pub mod`).
    fn before_tests(text: &str) -> &str {
        let cut = text.match_indices("#[cfg(test)]").find(|(at, attribute)| {
            let next = text[at + attribute.len()..].trim_start();
            let next = next.strip_prefix("pub ").unwrap_or(next);
            next.starts_with("mod ")
        });
        cut.map_or(text, |(at, _)| &text[..at])
    }

    /// The editor's code: every file of every editor crate but the tests and the guards, by its path under `src`.
    fn code() -> Vec<(String, String)> {
        let all = code_of(guard_sources::sources());
        assert!(all.len() > 100 && all.iter().any(|(path, _)| path == STREET), "the editor's code is read: {} files", all.len());
        all
    }

    /// `code`, of `sources`.
    fn code_of(sources: Sources) -> Vec<(String, String)> {
        sources
            .into_iter()
            .filter(|(path, _)| {
                let name = path.rsplit('/').next().unwrap();
                name != "tests.rs" && name != "guard_sources.rs" && !name.ends_with("_guard.rs")
            })
            .map(|(path, text)| (path, before_tests(&text).to_string()))
            .collect()
    }

    /// The files `paths`, where each is from the repository's root, as a failure names them.
    fn found_in(paths: &[&str]) -> String {
        paths.iter().map(|path| guard_sources::path(path)).collect::<Vec<_>>().join(", ")
    }

    fn of<'a>(code: &'a [(String, String)], path: &str) -> &'a str {
        &code.iter().find(|(p, _)| p == path).unwrap_or_else(|| panic!("{}", guard_sources::path(path))).1
    }

    /// The files that hold `needle`.
    fn holding<'a>(code: &'a [(String, String)], needle: &str) -> Vec<&'a str> {
        code.iter().filter(|(_, text)| text.contains(needle)).map(|(path, _)| path.as_str()).collect()
    }

    /// How many times `text` uses the component `name`: `<Name` and then no letter, digit or underscore.
    fn uses(text: &str, name: &str) -> usize {
        let open = format!("<{name}");
        text.match_indices(&open).filter(|(at, o)| !text[at + o.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_')).count()
    }

    /// Those of the files `paths` that do not use the component `name`.
    fn without<'a>(code: &[(String, String)], name: &str, paths: &[&'a str]) -> Vec<&'a str> {
        paths.iter().copied().filter(|path| uses(of(code, path), name) == 0).collect()
    }

    #[test]
    fn a_control_of_a_slice_s_own_is_found_in_whichever_crate_holds_it() {
        let crates = ["upper", "lower"];
        let dir = crates_with(
            "ui",
            &[
                ("upper/src/lib.rs", ""),
                ("upper/src/street/view/inspector.rs", "<RadioGroup/>"),
                ("lower/src/lib.rs", ""),
                ("lower/src/city/view.rs", r#"<div role="radiogroup">"#),
                ("lower/src/city/tests.rs", r#"<div role="radiogroup">"#),
            ],
        );
        let code = code_of(guard_sources::read(&dir, &crates));
        let found = holding(&code, r#"role="radiogroup""#);
        assert_eq!(found, ["city/view.rs"]);
        assert_eq!(guard_sources::path_in(&dir, &crates, found[0]), "crates/lower/src/city/view.rs");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_radio_group_is_the_ui_crate_s() {
        let code = code();
        for own in [r#"role="radiogroup""#, r#"role="radio""#, r#"type="radio""#] {
            let found = holding(&code, own);
            assert_eq!(found, Vec::<&str>::new(), "{own}: use cityloom_ui's RadioGroup, in {}", found_in(&found));
        }
        let lacking = without(&code, "RadioGroup", &[STREET, JUNCTION, ACCOUNT]);
        assert_eq!(lacking, Vec::<&str>::new(), "no RadioGroup in {}", found_in(&lacking));
    }

    #[test]
    fn every_stepper_is_the_ui_crate_s() {
        let code = code();
        let found = holding(&code, r#"class="stepper""#);
        assert_eq!(found, Vec::<&str>::new(), "use cityloom_ui's Stepper, in {}", found_in(&found));
        let lacking = without(&code, "Stepper", &[STREET, JUNCTION]);
        assert_eq!(lacking, Vec::<&str>::new(), "no Stepper in {}", found_in(&lacking));
    }

    /// Whether `text` holds a section of the details with a heading directly inside it.
    fn headed_section(text: &str) -> bool {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        text.split(r#"<section class="insp-sec"#).skip(1).any(|rest| {
            let contents = rest.split_once('>').map_or("", |(_, c)| c).trim_start();
            contents.starts_with(r#"<h3 class="note-h""#)
        })
    }

    #[test]
    fn every_headed_inspector_section_is_the_ui_crate_s() {
        let code = code();
        let own: Vec<&str> = code.iter().filter(|(_, text)| headed_section(text)).map(|(path, _)| path.as_str()).collect();
        assert_eq!(own, Vec::<&str>::new(), "use cityloom_ui's Section, in {}", found_in(&own));
        let of_the_ui =
            [STREET, JUNCTION, "street/view/calming_tools.rs", "street/view/curb_tools.rs", "street/view/green_tools.rs", "street/view/stop_tools.rs"];
        let lacking = without(&code, "Section", &of_the_ui);
        assert_eq!(lacking, Vec::<&str>::new(), "no Section in {}", found_in(&lacking));
    }

    #[test]
    fn every_confirmation_is_the_design_system_s() {
        let code = code();
        let found = holding(&code, r#"class="confirm""#);
        assert_eq!(found, Vec::<&str>::new(), "use design_system_cityloom's Confirm, in {}", found_in(&found));
        let asked = [(ACCOUNT, 2), ("archive/view.rs", 1), ("project/view.rs", 1), ("timeline/view.rs", 1), ("share/view.rs", 1), ("standards/view.rs", 1)];
        for (path, times) in asked {
            assert_eq!(uses(of(&code, path), "Confirm"), times, "{}", guard_sources::path(path));
        }
    }

    #[test]
    fn every_tab_and_scrolling_table_is_the_design_system_s() {
        let code = code();
        // The add menu's arrows go from its search through its topics to their items, so its tabs are our own markup, under
        // the design system's class.
        let tabs = holding(&code, r#"role="tab""#);
        assert_eq!(tabs, ["street/view/add_menu.rs"], "use design_system_cityloom's TabList, in {}", found_in(&tabs));
        assert!(of(&code, "street/view/add_menu.rs").contains(r#"class="tab-list__tab""#));
        let found = holding(&code, r#"class="data-table""#);
        assert_eq!(found, Vec::<&str>::new(), "use design_system_cityloom's DataTable, in {}", found_in(&found));
        let lacking = without(&code, "DataTable", &[JUNCTION]);
        assert_eq!(lacking, Vec::<&str>::new(), "no DataTable in {}", found_in(&lacking));
    }

    #[test]
    fn every_button_says_which_kind_of_the_design_system_s_it_is() {
        for (path, text) in code() {
            for after in text.split(r#"class="btn"#).skip(1) {
                // `btns` and `btn-ico` are other classes.
                let another = !after.starts_with([' ', '"']);
                assert!(
                    another || after.starts_with(" btn--"),
                    "{}: class=\"btn{}: say btn--primary, --outline, --quiet or --danger",
                    guard_sources::path(&path),
                    after.lines().next().unwrap_or("")
                );
            }
        }
    }

    #[test]
    fn every_tray_is_the_ui_crate_s() {
        let code = code();
        for own in [r#"class="tray-toggle""#, r#"class="tray-handle""#, r#"class="tray-body""#] {
            let found = holding(&code, own);
            assert_eq!(found, Vec::<&str>::new(), "{own}: use cityloom_ui's Tray, in {}", found_in(&found));
        }
        let trays = ["street/view/notes_tray.rs", "junction/view/notes_tray.rs"];
        let lacking = without(&code, "cityloom_ui::tray::Tray", &trays);
        assert_eq!(lacking, Vec::<&str>::new(), "no cityloom_ui::tray::Tray in {}", found_in(&lacking));
    }

    #[test]
    fn the_helpers_the_ui_crate_replaced_are_gone() {
        let code = code();
        let replaced: [(&str, &[&str]); 3] =
            [(STREET, &["radio", "radio_keys", "tick"]), (JUNCTION, &["tick", "focus_radio", "choice_radio", "show_detection"]), (ACCOUNT, &["radio"])];
        let left: Vec<String> = replaced
            .iter()
            .flat_map(|(path, helpers)| helpers.iter().map(move |helper| (path, helper)))
            .filter(|(path, helper)| of(&code, path).contains(&format!("fn {helper}(")))
            .map(|(path, helper)| format!("{}: {helper}", guard_sources::path(path)))
            .collect();
        assert_eq!(left, Vec::<String>::new());
    }
}
