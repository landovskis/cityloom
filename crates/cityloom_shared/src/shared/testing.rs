//! Helpers for the slices' tests: every slice's words, read from disk since the root's registry is above the slices,
//! and drawing components to HTML on the host.

use leptos::prelude::*;
use leptos::tachys::view::RenderHtml;

pub use cityloom_shared_model::shared::word_testing::*;

/// A component drawn to HTML, without the empty comments (`<!>`) Leptos puts between nodes: nobody sees them, and there
/// are more of them when it is built with `--cfg erase_components`, as CI builds the tests.
pub fn html(view: impl FnOnce() -> AnyView) -> String {
    let owner = Owner::new();
    owner.set();
    view().to_html().replace("<!>", "")
}
