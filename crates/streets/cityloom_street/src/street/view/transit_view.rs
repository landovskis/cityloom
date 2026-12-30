//! The transit section of the details panel's Street level (CLM-143): the routes that run the street with their buses
//! per hour, the scheduled time to travel it, and the timetable's stops, each with whether the street has it. Nothing
//! is drawn until there are facts. What is shown and offered is `StreetVm::transit_section`'s to say.

use std::rc::Rc;

use cityloom_ui::Section;
use design_system_cityloom::DataTable;
use leptos::prelude::*;

use crate::street::model::{StopMatch, Subject, TransitRoute, TransitTravel};
use crate::street::view::panel_path::CURRENT_ID;
use crate::street::vm::StreetVm;
use crate::street::vm::transit::{TimetableStop, TransitSection};
use crate::street::vm::watch::SheetWatch;
use cityloom_util_place_model::ends::EndView;
use cityloom_util_text_model::i18n::Args;
use cityloom_util_text_model::said;
use cityloom_util_text_model::time::day_text;
use cityloom_util_text_model::units::Units;

/// The periods of the figures, in their order (`cityloom_transitmodel::Period::ALL`).
const PERIODS: [&str; 6] =
    ["st-transit-weekday-am", "st-transit-weekday-midday", "st-transit-weekday-pm", "st-transit-weekday-evening", "st-transit-saturday", "st-transit-sunday"];

/// The two ways along a street: forward, from its first end to its last, then backward.
const WAYS: [bool; 2] = [true, false];

fn word(w: SheetWatch, key: &str) -> String {
    w.i18n().tr(key, &Args::new())
}

/// The street's two ends, the first first, where the page has them.
type Ends = StoredValue<Vec<EndView>, LocalStorage>;

/// `toward`, naming the end a bus going `forward` heads for, with the point of the compass where both ends read the
/// same; else `plain` (forward, backward), where the page has no ends or they are one place (a loop).
fn way(w: SheetWatch, ends: Ends, forward: bool, toward: &str, plain: [&str; 2]) -> String {
    ends.with_value(|ends| {
        let place = match ends.as_slice() {
            [first, last] => {
                let name = |end: &EndView| said::say(&w.i18n(), w.units(), &end.name);
                let (here, other) = if forward { (last, first) } else { (first, last) };
                let place = name(here);
                if place != name(other) {
                    Some(place)
                } else {
                    here.heading.as_ref().map(|heading| {
                        let args = Args::new().str("place", place).str("heading", said::say(&w.i18n(), w.units(), heading));
                        w.i18n().tr("st-transit-place-heading", &args)
                    })
                }
            }
            _ => None,
        };
        match place {
            Some(place) => w.i18n().tr(toward, &Args::new().str("place", place)),
            None => word(w, plain[usize::from(!forward)]),
        }
    })
}

/// The headings of the six periods.
fn periods(w: SheetWatch) -> impl IntoView + use<> {
    PERIODS.map(|key| view! { <th scope="col">{move || word(w, key)}</th> })
}

/// Buses per hour to one decimal, with the decimal mark of the language (`Units` writes a length in thousandths so).
fn per_hour(w: SheetWatch, buses: f64) -> String {
    Units::Metres.number_in((buses * 1000.0).round() as i32, w.i18n().locale())
}

/// A route's row: its number and name with who runs it, and its figures in the direction of `forward`. A route that
/// only OpenStreetMap maps (no feed fetched) has no figure, whatever it holds.
fn route_row(w: SheetWatch, r: &TransitRoute, forward: bool) -> impl IntoView + use<> {
    let number = r.reference.clone();
    let name = r.name.clone();
    let title = move || {
        let number = if number.is_empty() { word(w, "st-transit-no-number") } else { number.clone() };
        format!("{number} {name}").trim_end().to_string()
    };
    let agency = (!r.agency.is_empty()).then(|| view! { <span class="transit-agency">{r.agency.clone()}</span> });
    let figures = r.buses_per_hour.filter(|_| r.fetched.is_some()).map(|(one, other)| if forward { one } else { other });
    let cells = match figures {
        Some(figures) => figures.map(|b| view! { <td class="data-table__num">{move || per_hour(w, b)}</td> }).collect_view().into_any(),
        None => view! { <td colspan="6">{move || word(w, "st-transit-unknown")}</td> }.into_any(),
    };
    view! { <tr><th scope="row">{title} {agency}</th>{cells}</tr> }
}

fn routes(w: SheetWatch, all: &[TransitRoute], ends: Ends) -> impl IntoView + use<> {
    if all.is_empty() {
        return view! { <p class="hint">{move || word(w, "st-transit-no-routes")}</p> }.into_any();
    }
    WAYS.into_iter()
        .filter_map(|forward| {
            let rows: Vec<_> = all.iter().filter(|r| if forward { r.forward } else { r.backward }).map(|r| route_row(w, r, forward)).collect();
            if rows.is_empty() {
                return None;
            }
            let caption = Signal::derive(move || way(w, ends, forward, "st-transit-toward", ["st-transit-forward", "st-transit-backward"]));
            let id = if forward { "st-transit-fwd" } else { "st-transit-bwd" };
            Some(view! {
                <DataTable id=id caption=caption>
                    <thead><tr><th scope="col">{move || word(w, "st-transit-route")}</th>{periods(w)}</tr></thead>
                    <tbody>{rows}</tbody>
                </DataTable>
            })
        })
        .collect_view()
        .into_any()
}

fn duration(w: SheetWatch, seconds: Option<u32>) -> String {
    let Some(seconds) = seconds else { return word(w, "st-transit-no-service") };
    let args = Args::new().str("min", (seconds / 60).to_string()).str("s", (seconds % 60).to_string());
    w.i18n().tr(if seconds < 60 { "st-transit-duration-seconds" } else { "st-transit-duration" }, &args)
}

/// A feed by the agency (none where not named) and the day it was fetched.
fn source_line(w: SheetWatch, agency: &str, fetched: &str) -> String {
    let date = day_text(&w.i18n(), fetched).unwrap_or_else(|| fetched.to_string());
    if agency.is_empty() {
        w.i18n().tr("st-transit-source-date", &Args::new().str("date", date))
    } else {
        w.i18n().tr("st-transit-source", &Args::new().str("agency", agency.to_string()).str("date", date))
    }
}

fn travel_times(w: SheetWatch, all: &[TransitTravel], ends: Ends) -> Option<impl IntoView + use<>> {
    if all.is_empty() {
        return None;
    }
    let rows: Vec<_> = WAYS
        .into_iter()
        .flat_map(|forward| all.iter().filter(move |t| t.forward == forward))
        .map(|t| {
            // Two feeds may time the same way: each row then says whose it is, and of which day.
            let shared = all.iter().filter(|o| o.forward == t.forward).count() > 1;
            let source = shared.then(|| {
                let (agency, fetched) = (t.agency.clone(), t.fetched.clone());
                view! { <span class="transit-agency">{move || source_line(w, &agency, &fetched)}</span> }
            });
            let forward = t.forward;
            let head = move || way(w, ends, forward, "st-transit-way", ["st-transit-way-forward", "st-transit-way-backward"]);
            let cells = t.seconds.map(|s| view! { <td class="data-table__num">{move || duration(w, s)}</td> });
            view! { <tr><th scope="row">{head} {source}</th>{cells}</tr> }
        })
        .collect();
    let caption = Signal::derive(move || word(w, "st-transit-travel"));
    Some(view! {
        <DataTable id="st-transit-travel" caption=caption>
            <thead><tr><th scope="col">{move || word(w, "st-transit-direction")}</th>{periods(w)}</tr></thead>
            <tbody>{rows}</tbody>
        </DataTable>
        <p class="hint">{move || word(w, "st-transit-travel-note")}</p>
    })
}

/// A stop of the timetable: its name and routes, its feed where the section has more than one (`of_feeds`), whether
/// the street has it, and the Add where one is offered.
fn stop_item(w: SheetWatch, i: usize, s: &TimetableStop, of_feeds: bool) -> impl IntoView + use<> {
    let source = of_feeds.then(|| {
        let (agency, fetched) = (s.stop.agency.clone(), s.stop.fetched.clone());
        view! { <span class="transit-serving">{move || source_line(w, &agency, &fetched)}</span> }
    });
    let name = s.stop.name.clone();
    let served = s.stop.routes.join(", ");
    let count = s.stop.routes.len() as i64;
    let serving = (count > 0).then(|| {
        view! { <span class="transit-serving">{move || w.i18n().tr("st-transit-stop-routes", &Args::new().num("count", count).str("routes", served.clone()))}</span> }
    });
    let status = s.status.map(|status| {
        let key = match status {
            StopMatch::Matched => "st-transit-on-street",
            StopMatch::Missing { .. } => "st-transit-missing",
            StopMatch::Beyond => "st-transit-beyond",
        };
        view! { <span class="transit-status">{move || word(w, key)}</span> }
    });
    let add = s.add.map(|would| {
        let (id, forward, of) = (s.stop.id.clone(), s.stop.forward, name.clone());
        let why_id = format!("st-transit-why-{i}");
        let why = would.err().map(|refusal| {
            let id = why_id.clone();
            view! { <span class="add-reason" id=id>{move || said::say(&w.i18n(), w.units(), &refusal.said_for(Subject::Stop))}</span> }
        });
        let refused = why.is_some();
        view! {
            <button
                type="button"
                class="btn btn--outline"
                aria-disabled=refused.then_some("true")
                aria-describedby=refused.then_some(why_id)
                on:click=move |_| {
                    // The stop added is the chosen one, so the panel shows its level: the focus goes to the path's step.
                    if w.add_transit_stop(&id, forward) {
                        cityloom_util_view::focus::after_press(CURRENT_ID);
                    }
                }
            >
                {move || word(w, "st-transit-add")}
                <span class="sr-only">", " {of}</span>
            </button>
            {why}
        }
    });
    view! {
        <li>
            <span class="transit-stop-name">{name.clone()}</span>
            {serving}
            {source}
            {status}
            {add}
        </li>
    }
}

fn stop_lists(w: SheetWatch, all: &[TimetableStop], ends: Ends, of_feeds: bool) -> impl IntoView + use<> {
    WAYS.into_iter()
        .filter_map(|forward| {
            let items: Vec<_> = all.iter().enumerate().filter(|(_, s)| s.stop.forward == forward).map(|(i, s)| stop_item(w, i, s, of_feeds)).collect();
            if items.is_empty() {
                return None;
            }
            let head = move || way(w, ends, forward, "st-transit-stops", ["st-transit-stops-forward", "st-transit-stops-backward"]);
            let id = if forward { "st-transit-stops-fwd" } else { "st-transit-stops-bwd" };
            Some(view! {
                <h4 class="transit-h" id=id>{head}</h4>
                <ul class="transit-stops" aria-labelledby=id>{items}</ul>
            })
        })
        .collect_view()
}

fn feed_lines(w: SheetWatch, feeds: Vec<(Option<String>, String)>) -> impl IntoView + use<> {
    feeds
        .into_iter()
        .map(|(agency, fetched)| {
            let line = move || source_line(w, agency.as_deref().unwrap_or_default(), &fetched);
            view! { <p class="hint">{line}</p> }
        })
        .collect_view()
}

fn section(w: SheetWatch, facts: TransitSection, ends: Ends) -> impl IntoView + use<> {
    let TransitSection { timetable, routes: all, travel, stops, blocked, feeds } = facts;
    let no_timetable = (!timetable).then(|| view! { <p class="hint">{move || word(w, "st-transit-no-timetable")}</p> });
    let blocked = blocked.map(|refusal| view! { <p class="hint">{move || said::say(&w.i18n(), w.units(), &refusal.said_for(Subject::Stop))}</p> });
    // Built here, not among the section's children, which may not borrow the facts.
    let content = view! {
        {routes(w, &all, ends)}
        {travel_times(w, &travel, ends)}
        {stop_lists(w, &stops, ends, feeds.len() > 1)}
        {blocked}
        {feed_lines(w, feeds)}
    };
    view! {
        <div class="transit-facts">
            <Section id="st-transit-h" heading=Signal::derive(move || word(w, "st-transit")) labelled=true>
                {no_timetable}
                {content}
            </Section>
        </div>
    }
}

/// `ends` are the street's two ends, the first first: they name the directions.
#[component]
pub fn StreetTransit(vm: Rc<StreetVm>, ends: Option<Vec<EndView>>) -> impl IntoView {
    let w = SheetWatch::new(vm);
    let ends = StoredValue::new_local(ends.unwrap_or_default());
    move || w.transit_section().map(|facts| section(w, facts, ends))
}
