//! The "OpenStreetMap source" section at the bottom of a selected piece's panel: where the piece was read from, as one
//! disclosure that stays closed until it is opened. It changes nothing, so it is drawn the same on a page that is
//! read-only. What it says is the view-model's (`OsmSource`); the view words it and draws it.
//!
//! The tags are contributors' free text, so they are drawn as text nodes and never as markup.

use cityloom_ui::Section;
use leptos::prelude::*;

use crate::street::vm::osm_source::{OsmSource, Read, WayShown, WayTags, WidthRead};
use crate::street::vm::watch::SheetWatch;
use cityloom_streetsmodel::street::Rewrite;
use cityloom_util_text_model::i18n::Args;
use cityloom_util_text_model::said::{Arg, Said, say};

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
                            {move || source.get().map(|s| body(w, uid, s))}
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
fn body(w: SheetWatch, uid: u32, source: OsmSource) -> AnyView {
    match source {
        OsmSource::Added => view! { <p>{text(w, "osm-added-note")}</p> }.into_any(),
        OsmSource::SavedBefore => {
            // Start over is not offered on a page that is read-only
            let start_over = (!w.read_only()).then(|| format!(" {}", text(w, "osm-saved-before-start-over")));
            view! { <p>{text(w, "osm-saved-before-note")}{start_over}</p> }.into_any()
        }
        OsmSource::AsRead(read) => read_view(w, uid, read, false).into_any(),
        OsmSource::Edited { was, read } => {
            let line = w.i18n().tr("osm-edited-was", &Args::new().str("was", say(&w.i18n(), w.units(), &was)));
            view! { <p>{line}</p>{read_view(w, uid, read, true)} }.into_any()
        }
    }
}

/// How the piece was read: its width, then the ways and tracks it came from. Over the ways of an `edited`
/// piece, a line says that their tags describe it as it was read, not as it is.
fn read_view(w: SheetWatch, uid: u32, read: Read, edited: bool) -> impl IntoView {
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
    let ways = read.ways.into_iter().map(|way| way_view(w, uid, way, false)).collect_view();
    let tracks = read.tracks.into_iter().map(|way| way_view(w, uid, way, true)).collect_view();
    view! {
        {width.map(|width| view! { <p>{width}</p> })}
        {fitted}
        {edited.then(|| view! { <p>{text(w, "osm-as-it-was-read")}</p> })}
        {ways}
        {tracks}
    }
}

/// A way the piece was read from: a link to it on OpenStreetMap, then what is known of its tags. `track` is a way
/// mapped beside the road.
fn way_view(w: SheetWatch, uid: u32, way: WayShown, track: bool) -> impl IntoView {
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
        Some(tags) => {
            // the piece's and the way's own, so that each list is named by its own label
            let label = format!("osm-{uid}-{}-{}", if track { "track" } else { "way" }, way.id);
            tags_view(w, tags, label).into_any()
        }
    };
    let shown = i18n.tr(key, &args);
    let name = i18n.tr("osm-way-open", &Args::new().str("way", shown.clone()));
    view! {
        <div class="osm-way">
            <p><a href=way.url target="_blank" rel="noopener noreferrer" aria-label=name>{shown}</a></p>
            {tags}
        </div>
    }
}

fn tags_view(w: SheetWatch, tags: WayTags, label: String) -> impl IntoView {
    let i18n = w.i18n();
    let deciding = (!tags.deciding.is_empty()).then(|| {
        view! {
            <p class="osm-tags-label" id=label.clone()>{text(w, "osm-deciding-tags")}</p>
            <dl class="osm-tags" aria-labelledby=label>{pairs(tags.deciding)}</dl>
        }
    });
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
                <summary>{text(w, "osm-other-tags")}</summary>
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
