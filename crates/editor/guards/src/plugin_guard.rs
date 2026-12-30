//! Every plugin that implements the trait of a place is listed for it in `PLUGIN_PLACES` of `bazel/slices.bzl`, and so
//! in the registry: one left out would have no page, or no tools on its map, and no other test would say so.

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use crate::guard_sources::{self, Sources, tests::slices_bzl};

    /// Each place with a trait a plugin implements to fill it.
    const PLACES: &[(&str, &str)] = &[("map", "MapPlugin"), ("page", "PagePlugin")];

    /// The slices whose sources implement the trait `name`, but for the tests' stand-ins.
    fn implementing(name: &str, sources: &Sources) -> BTreeSet<String> {
        let held = |line: &str| {
            let (held, holder) = line.strip_prefix("impl ")?.split_once(" for ")?;
            Some(held.rsplit("::").next() == Some(name) && !holder.starts_with("StandIn"))
        };
        let implements = |text: &str| text.lines().any(|line| held(line) == Some(true));
        sources.iter().filter(|(_, text)| implements(text)).filter_map(|(path, _)| Some(path.split_once('/')?.0.to_string())).collect()
    }

    /// The plugins `PLUGIN_PLACES` of `bzl` lists for `place`.
    fn listed(bzl: &str, place: &str) -> BTreeSet<String> {
        let (_, dict) = bzl.split_once("\nPLUGIN_PLACES = {\n").expect("PLUGIN_PLACES");
        dict.lines()
            .take_while(|line| *line != "}")
            .filter_map(|line| line.trim().split_once(':'))
            .filter(|(_, places)| places.contains(&format!("\"{place}\"")))
            .map(|(plugin, _)| plugin.trim_matches('"').to_string())
            .collect()
    }

    #[test]
    fn every_plugin_that_implements_a_place_s_trait_is_listed_for_it() {
        let (bzl, sources) = (slices_bzl(), guard_sources::sources());
        for (place, name) in PLACES {
            let listed = listed(&bzl, place);
            assert!(!listed.is_empty(), "no plugin is listed for {place}");
            assert_eq!(implementing(name, &sources), listed, "implementers of {name} against \"{place}\" in PLUGIN_PLACES of bazel/slices.bzl");
        }
    }

    #[test]
    fn an_implementation_is_found_however_the_trait_is_named() {
        let text = |text: &str| text.to_string();
        let sources = Sources::from([
            ("a/mod.rs".into(), text("impl PagePlugin for APlugin {\n")),
            ("b/mod.rs".into(), text("impl cityloom_page_plugin::PagePlugin for BPlugin {\n")),
            ("c/mod.rs".into(), text("impl MapPlugin for CPlugin {\n")),
            ("d/mod.rs".into(), text("impl PagePlugin for StandInMap {\n")),
        ]);
        assert_eq!(implementing("PagePlugin", &sources), BTreeSet::from(["a".into(), "b".into()]));
    }

    #[test]
    fn a_plugin_s_places_are_read_line_by_line() {
        let bzl = "\nPLUGIN_PLACES = {\n    \"a\": [\"map\", \"page\"],\n    \"b\": [\"page\"],\n}\nOTHER = {\n    \"c\": [\"map\"],\n}\n";
        assert_eq!(listed(bzl, "map"), BTreeSet::from(["a".into()]));
        assert_eq!(listed(bzl, "page"), BTreeSet::from(["a".into(), "b".into()]));
    }
}
