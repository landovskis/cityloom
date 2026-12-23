//! Helpers for drawing components to HTML on the host, shared by the slices' tests.

use leptos::prelude::*;
use leptos::tachys::view::RenderHtml;

/// What a `Said` says in English, in metres.
pub fn en(said: &crate::shared::said::Said) -> String {
    crate::shared::said::say_now(&crate::i18n_for(crate::shared::i18n::Locale::En), crate::shared::units::Units::Metres, said)
}

/// What a `Said` says in Canadian French, in metres.
pub fn fr(said: &crate::shared::said::Said) -> String {
    crate::shared::said::say_now(&crate::i18n_for(crate::shared::i18n::Locale::FrCa), crate::shared::units::Units::Metres, said)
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
