//! The "OpenStreetMap source" section at the bottom of a selected piece's panel: where the piece was read from, as one
//! disclosure that stays closed until it is opened. It changes nothing, so it is drawn the same on a page that is
//! read-only. What it says is the view-model's (`OsmSource`); the view words it and draws it.
//!
//! The tags are contributors' free text, so they are drawn as text nodes and never as markup.

use cityloom_ui::Section;
use leptos::prelude::*;

use crate::shared::i18n::Args;
use crate::shared::said::{Arg, Said, say};
use crate::street::vm::osm_source::{OsmSource, Read, WayShown, WayTags, WidthRead};
use crate::street::vm::watch::SheetWatch;
use cityloom_model::street::Rewrite;

/// The section of piece `uid`.
pub fn osm_source_section(w: SheetWatch, uid: u32) -> impl IntoView {
    // The disclosure keeps its element, and so whether it is open, across edits of the street: only its words change.
    let source = Memo::new(move |_| w.osm_source(uid));
    let present = Memo::new(move |_| source.with(Option::is_some));
    let heading = Signal::derive(move || w.i18n().tr("inspector-osm", &Args::new()));
    let summary = move || {
        let key = match source.get() {
            Some(OsmSource::AsRead(_)) => "osm-as-read",
            Some(OsmSource::Edited { .. }) => "osm-edited",
            Some(OsmSource::Added) => "osm-added",
            Some(OsmSource::SavedBefore) | None => "osm-saved-before",
        };
        w.i18n().tr(key, &Args::new())
    };
    view! {
        <Section id="i-h-osm" heading=heading>
            {move || {
                present.get().then(|| {
                    view! {
                        <details class="src osm-src">
                            <summary>{summary}</summary>
                            {move || source.get().map(|s| body(w, s))}
                        </details>
                    }
                })
            }}
        </Section>
    }
}

fn text(w: SheetWatch, key: &str) -> String {
    w.i18n().tr(key, &Args::new())
}

/// What opening the disclosure shows.
fn body(w: SheetWatch, source: OsmSource) -> AnyView {
    match source {
        OsmSource::Added => view! { <p>{text(w, "osm-added-note")}</p> }.into_any(),
        OsmSource::SavedBefore => view! { <p>{text(w, "osm-saved-before-note")}</p> }.into_any(),
        OsmSource::AsRead(read) => read_view(w, read, false).into_any(),
        OsmSource::Edited { was, read } => {
            let line = w.i18n().tr("osm-edited-was", &Args::new().str("was", say(&w.i18n(), w.units(), &was)));
            view! { <p>{line}</p>{read_view(w, read, true)} }.into_any()
        }
    }
}

/// How the piece was read: its width, the sidewalk, then the ways and tracks it came from. Over the ways of an `edited`
/// piece, a line says that their tags describe it as it was read, not as it is.
fn read_view(w: SheetWatch, read: Read, edited: bool) -> impl IntoView {
    let i18n = w.i18n();
    let width = match &read.width {
        WidthRead::Tagged { key, value } => Some(i18n.tr("osm-width-tagged", &Args::new().str("key", key.clone()).str("value", value.clone()))),
        WidthRead::Default => Some(text(w, "osm-width-default")),
        WidthRead::Unknown => None,
    };
    let fitted = read.fitted.map(|(read_mm, width_mm)| {
        let said = Said::new("osm-width-fitted").with("read", Arg::Length(read_mm)).with("width", Arg::Length(width_mm));
        view! { <p>{say(&i18n, w.units(), &said)}</p> }
    });
    let sidewalk = read.separate_sidewalk.map(|key| view! { <p>{i18n.tr("osm-separate-sidewalk", &Args::new().str("key", key))}</p> });
    let ways = read.ways.into_iter().map(|way| way_view(w, way, false)).collect_view();
    let tracks = read.tracks.into_iter().map(|way| way_view(w, way, true)).collect_view();
    view! {
        {width.map(|width| view! { <p>{width}</p> })}
        {fitted}
        {sidewalk}
        {edited.then(|| view! { <p>{text(w, "osm-as-it-was-read")}</p> })}
        {ways}
        {tracks}
    }
}

/// A way the piece was read from: a link to it on OpenStreetMap, then what is known of its tags. `track` is a way
/// mapped beside the road.
fn way_view(w: SheetWatch, way: WayShown, track: bool) -> impl IntoView {
    let i18n = w.i18n();
    let id = way.id.to_string();
    let (key, args) = match (track, way.version) {
        (false, Some(v)) => ("osm-way", Args::new().str("id", id).str("version", v.to_string())),
        (false, None) => ("osm-way-unversioned", Args::new().str("id", id)),
        (true, Some(v)) => ("osm-track", Args::new().str("id", id).str("version", v.to_string())),
        (true, None) => ("osm-track-unversioned", Args::new().str("id", id)),
    };
    let tags = match way.tags {
        None => view! { <p>{text(w, "osm-tags-not-kept")}</p> }.into_any(),
        Some(tags) => tags_view(w, tags).into_any(),
    };
    view! {
        <div class="osm-way">
            <p><a href=way.url target="_blank" rel="noopener noreferrer">{i18n.tr(key, &args)}</a></p>
            {tags}
        </div>
    }
}

fn tags_view(w: SheetWatch, tags: WayTags) -> impl IntoView {
    let i18n = w.i18n();
    let deciding = (!tags.deciding.is_empty()).then(|| view! { <dl class="osm-tags" aria-label=text(w, "osm-deciding-tags")>{pairs(tags.deciding)}</dl> });
    let rewrite = |r| {
        let (key, tag) = match r {
            Rewrite::SidewalkSeparate { key } => ("osm-rewrite-sidewalk-separate", key),
            Rewrite::CyclewaySeparate { key } => ("osm-rewrite-cycleway-separate", key),
            Rewrite::TwoWayTrack { key } => ("osm-rewrite-two-way-track", key),
        };
        view! { <li>{i18n.tr(key, &Args::new().str("key", tag))}</li> }
    };
    let rewrites = (!tags.rewrites.is_empty()).then(|| view! { <ul>{tags.rewrites.into_iter().map(rewrite).collect_view()}</ul> });
    let others = (!tags.others.is_empty()).then(|| {
        view! {
            <details class="src">
                <summary>{text(w, "osm-all-tags")}</summary>
                <dl class="osm-tags">{pairs(tags.others)}</dl>
            </details>
        }
    });
    view! {
        {deciding}
        {rewrites}
        {others}
    }
}

/// Tags as a definition list's terms and descriptions.
fn pairs(tags: Vec<(String, String)>) -> impl IntoView {
    tags.into_iter().map(|(k, v)| view! { <dt>{k}</dt><dd>{v}</dd> }).collect_view()
}
