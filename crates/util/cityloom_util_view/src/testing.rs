//! Drawing components to HTML on the host for tests.

use leptos::prelude::*;
use leptos::tachys::view::RenderHtml;

/// A component drawn to HTML, without the empty comments (`<!>`) Leptos puts between nodes: nobody sees them, and there
/// are more of them when it is built with `--cfg erase_components`, as CI builds the tests.
pub fn html(view: impl FnOnce() -> AnyView) -> String {
    let owner = Owner::new();
    owner.set();
    view().to_html().replace("<!>", "")
}
