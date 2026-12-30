//! The links to where a street or a junction came from, drawn.

use leptos::prelude::*;

use cityloom_util_place_model::provenance::{OsmRef, osm_label, osm_url};

/// Links to the pages on OpenStreetMap of the ways or nodes (`kind`) a place was made from.
#[component]
pub fn Sources(kind: &'static str, refs: Vec<OsmRef>) -> impl IntoView {
    let last = refs.len().saturating_sub(1);
    refs.into_iter()
        .enumerate()
        .map(|(i, r)| view! { <a href=osm_url(kind, r.id) rel="noopener">{osm_label(kind, &r)}</a>{(i < last).then_some(", ")} })
        .collect_view()
}
