//! The bus routes of the details panel (CLM-143): at the Junction level all of them, by the street they arrive by, and
//! at a street's level its own, each with its turn, the street it leaves by and its buses per hour. Nothing is drawn
//! until there are facts. What is listed is `JunctionVm::transit_list`'s to say.

use cityloom_ui::Section;
use design_system_cityloom::DataTable;
use leptos::prelude::*;

use crate::junction::model::transit_facts::{ArmGroup, ArmName, PassageRow, PassageTurn, TransitList};
use crate::junction::vm::watch::Watch;
use cityloom_util_text_model::i18n::Args;
use cityloom_util_text_model::time::day_text;
use cityloom_util_text_model::units::Units;

/// The periods of the figures, in their order (`cityloom_transitmodel::Period::ALL`).
const PERIODS: [&str; 6] =
    ["jn-routes-weekday-am", "jn-routes-weekday-midday", "jn-routes-weekday-pm", "jn-routes-weekday-evening", "jn-routes-saturday", "jn-routes-sunday"];

fn arm_name(w: Watch, name: &ArmName) -> String {
    let arm = w.say(&name.label);
    match name.bearing {
        Some(degrees) => w.i18n().tr("jn-routes-arm-bearing", &Args::new().str("arm", arm).num("degrees", i64::from(degrees))),
        None => arm,
    }
}

fn number(w: Watch, reference: &str) -> String {
    if reference.is_empty() { w.tr("jn-routes-no-number") } else { reference.to_string() }
}

fn turn_key(turn: Option<PassageTurn>) -> &'static str {
    match turn {
        Some(PassageTurn::Straight) => "jn-routes-straight",
        Some(PassageTurn::Left) => "jn-routes-left",
        Some(PassageTurn::Right) => "jn-routes-right",
        Some(PassageTurn::UTurn) => "jn-routes-uturn",
        None => "jn-routes-not-known",
    }
}

/// Buses per hour to one decimal, with the decimal mark of the language (`Units` writes a length in thousandths so).
fn per_hour(w: Watch, buses: f64) -> String {
    Units::Metres.number_in((buses * 1000.0).round() as i32, w.i18n().locale())
}

fn row(w: Watch, r: PassageRow) -> impl IntoView + use<> {
    let PassageRow { reference, agency, turn, leaves, buses_per_hour } = r;
    let agency = (!agency.is_empty()).then(|| view! { <span class="transit-agency">{agency}</span> });
    // The turn and the street left by are under the route, so the first figure shows without scrolling.
    let way = move || {
        let street =
            leaves.as_ref().map_or_else(|| w.tr("jn-routes-leaves-not-known"), |l| w.i18n().tr("jn-routes-to", &Args::new().str("street", arm_name(w, l))));
        w.i18n().tr("jn-routes-way", &Args::new().str("turn", w.tr(turn_key(turn))).str("street", street))
    };
    let cells = match buses_per_hour {
        Some(figures) => figures.map(|b| view! { <td class="data-table__num">{move || per_hour(w, b)}</td> }).collect_view().into_any(),
        None => view! { <td colspan="6">{move || w.tr("jn-routes-unknown")}</td> }.into_any(),
    };
    view! {
        <tr>
            <th scope="row">{move || number(w, &reference)} {agency} <span class="transit-way">{way}</span></th>
            {cells}
        </tr>
    }
}

fn group(w: Watch, g: ArmGroup) -> impl IntoView {
    let id = g.arm.as_ref().map_or_else(|| "jn-routes-unknown-arm".to_string(), |(uid, _)| format!("jn-routes-arm-{uid}"));
    let arm = g.arm.map(|(_, name)| name);
    let caption = Signal::derive(move || match &arm {
        Some(name) => w.i18n().tr("jn-routes-caption", &Args::new().str("street", arm_name(w, name))),
        None => w.tr("jn-routes-caption-unknown"),
    });
    let rows: Vec<_> = g.rows.into_iter().map(|r| row(w, r)).collect();
    view! {
        <DataTable id=id caption=caption>
            <thead>
                <tr>
                    <th scope="col">{move || w.tr("jn-routes-route")}</th>
                    {PERIODS.map(|key| view! { <th scope="col">{move || w.tr(key)}</th> })}
                </tr>
            </thead>
            <tbody>{rows}</tbody>
        </DataTable>
    }
}

fn openstreetmap(w: Watch, references: Vec<String>) -> Option<impl IntoView> {
    if references.is_empty() {
        return None;
    }
    let items: Vec<_> = references.into_iter().map(|r| view! { <li>{move || number(w, &r)}</li> }).collect();
    Some(view! {
        <h4 class="transit-h" id="jn-routes-osm">{move || w.tr("jn-routes-osm")}</h4>
        <ul class="transit-mapped" aria-labelledby="jn-routes-osm">{items}</ul>
        <p class="insp-range">{move || w.tr("jn-routes-osm-note")}</p>
    })
}

fn section(w: Watch, list: TransitList, one_street: bool) -> impl IntoView {
    let TransitList { timetable, groups, openstreetmap: mapped, unplaced_elsewhere, feeds } = list;
    let hint = move |key: &'static str| view! { <p class="insp-range">{move || w.tr(key)}</p> };
    let empty = groups.is_empty() && mapped.is_empty();
    let content = view! {
        {(!timetable).then(|| hint("jn-routes-no-timetable"))}
        {empty.then(|| hint(if one_street { "jn-routes-none-arm" } else { "jn-routes-none" }))}
        {(!empty).then(|| hint("jn-routes-today"))}
        <div class="transit-tables">{groups.into_iter().map(|g| group(w, g)).collect_view()}</div>
        {openstreetmap(w, mapped)}
        {unplaced_elsewhere.then(|| hint("jn-routes-unplaced"))}
        {feeds
            .into_iter()
            .map(|(agency, fetched)| {
                let line = move || {
                    let date = day_text(&w.i18n(), &fetched).unwrap_or_else(|| fetched.clone());
                    match &agency {
                        Some(agency) => w.i18n().tr("jn-routes-source", &Args::new().str("agency", agency.clone()).str("date", date)),
                        None => w.i18n().tr("jn-routes-source-date", &Args::new().str("date", date)),
                    }
                };
                view! { <p class="insp-range">{line}</p> }
            })
            .collect_view()}
    };
    view! {
        <Section id="i-h-timetable" heading=Signal::derive(move || w.tr("jn-routes")) span=true>{content}</Section>
    }
}

/// The bus routes through the junction, or those arriving by the arm `only`.
pub fn bus_routes(w: Watch, only: Option<u32>) -> impl IntoView {
    let list = Memo::new(move |_| w.transit_list(only));
    move || list.get().map(|list| section(w, list, only.is_some()))
}
