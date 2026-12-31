//! The map's details, one level at a time under a path, as the street and junction pages have them: the city
//! (`#map-city`: whether it works, the goal, a row per network check, and rows to the area rules, the selected streets
//! and the changes), the place a press shows (`#map-place`), the area rules (`#map-areas`), a network check
//! (`#map-check`, `network_view::NetworkCheckPane`), the selected streets (`#map-selection`) or the places changed
//! (`#map-changes`) or the project's presentation (`#map-presentation`, mounted by `lib.rs` into
//! `#presentation-slot`). A first press on a place shows it here (`MapVm::pick`); a second press on it, or Open (a link to
//! the address of its row, `picked_row`), opens its editor. The city's rows to the other levels are `AreasRow`,
//! `SelectionRow` and `ChangesRow`, each a `go_row`.

use std::rc::Rc;

use design_system_cityloom::{FormField, Select};
use leptos::prelude::*;

use cityloom_ui::Section;

use crate::map::vm::{MapLevel, MapVm, NetworkPlace};
use cityloom_util_view::bind::Bound;

/// The id of the path's current step, which takes the focus after its City step is pressed.
const CURRENT: &str = "map-path-current";

/// Moves the focus to the path's current step once the details are drawn again: from there Tab enters the level. Not
/// if the person has moved the focus on to another control before that frame (`cityloom_util_view::focus::after_press`).
pub(crate) fn focus_current() {
    cityloom_util_view::focus::after_press(CURRENT);
}

/// The shell's own control to press so the details are shown, given the notes toggle's `aria-expanded`: the toggle,
/// if they are closed. The map slice does not reach the shell's view-model; it presses what a person would.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn reveal_clicks(panel_expanded: Option<&str>) -> Vec<&'static str> {
    if panel_expanded == Some("false") { vec!["notes-toggle"] } else { Vec::new() }
}

/// Shows the details if they are closed, and says again what the map had just said, which the shell's toggle spoke
/// over: a press that shows a place, an area or the selection there is otherwise shown in a closed panel.
pub(crate) fn reveal(vm: Bound<MapVm>) {
    #[cfg(target_arch = "wasm32")]
    {
        use leptos::wasm_bindgen::JsCast;

        let doc = document();
        let expanded = doc.get_element_by_id("notes-toggle").and_then(|el| el.get_attribute("aria-expanded"));
        for id in reveal_clicks(expanded.as_deref()) {
            if let Some(el) = doc.get_element_by_id(id).and_then(|el| el.dyn_into::<leptos::web_sys::HtmlElement>().ok()) {
                el.click();
                vm.with(|v| v.say_again());
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = vm;
}

/// The page's element of each level, and whether it is the level `level`.
fn levels(level: &MapLevel) -> [(&'static str, bool); 7] {
    [
        ("map-city", *level == MapLevel::City),
        ("map-place", matches!(level, MapLevel::Place(_))),
        ("map-areas", *level == MapLevel::Areas),
        ("map-check", matches!(level, MapLevel::Check(_))),
        ("map-selection", *level == MapLevel::Selection),
        ("map-changes", *level == MapLevel::Changes),
        ("map-presentation", *level == MapLevel::Presentation),
    ]
}

/// The path: City, or City › the level shown (a place, Area rules, a network check, Selected streets, the
/// presentation). It also shows
/// the level it names and hides the others. While an outline is drawn or named the city is not a step back: Finish, Save or Cancel come first.
#[component]
pub fn MapPath(vm: Rc<MapVm>) -> impl IntoView {
    let vm = Bound::new(vm);
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |before: Option<MapLevel>| {
        let level = vm.with(|v| v.level());
        let doc = document();
        for (id, shown) in levels(&level) {
            if let Some(el) = doc.get_element_by_id(id) {
                let _ = if shown { el.remove_attribute("hidden") } else { el.set_attribute("hidden", "") };
            }
        }
        // A level other than the city, newly chosen (a press on the map shows a place, an area or the selection),
        // is shown even where the details were closed.
        if before.is_some_and(|b| b != level) && level != MapLevel::City {
            reveal(vm);
        }
        level
    });
    #[cfg(not(target_arch = "wasm32"))]
    let _ = levels;
    move || {
        let label = vm.with(|v| v.word("map-path-label"));
        let city = vm.with(|v| v.word("map-path-city"));
        let here = match vm.with(|v| v.level()) {
            MapLevel::City => None,
            MapLevel::Place(_) => vm.with(|v| v.picked_row().map(|row| v.say(&row.name))),
            MapLevel::Areas => Some(vm.with(|v| v.word("restriction-panel"))),
            MapLevel::Check(id) => Some(vm.with(|v| v.check_label(&id))),
            MapLevel::Selection => Some(vm.with(|v| v.word("sel-heading"))),
            MapLevel::Changes => Some(vm.with(|v| v.word("map-changes-heading"))),
            MapLevel::Presentation => Some(vm.with(|v| v.word("presentation-heading"))),
        };
        match here {
            None => view! {
                <nav aria-label=label class="panel-path">
                    <ol><li><span id=CURRENT class="path-here" aria-current="location" tabindex="-1">{city}</span></li></ol>
                </nav>
            }
            .into_any(),
            Some(here) => {
                let back = if vm.with(|v| v.can_leave_areas()) {
                    view! {
                        <button type="button" class="path-step" id="map-path-city" on:click=move |_| { vm.with(|v| v.show_city()); focus_current(); }>
                            {city}
                        </button>
                    }
                    .into_any()
                } else {
                    view! { <span class="path-still">{city}</span> }.into_any()
                };
                view! {
                    <nav aria-label=label class="panel-path">
                        <ol>
                            <li>{back}</li>
                            <li><span id=CURRENT class="path-here" aria-current="location" tabindex="-1">{here}</span></li>
                        </ol>
                    </nav>
                }
                .into_any()
            }
        }
    }
}

/// A row of the city's that leads to another level: its title, the small print that counts what is there, and the
/// level it shows when pressed (the focus then goes to the path, where Tab enters that level).
fn go_row(vm: Bound<MapVm>, id: &'static str, title: &'static str, summary: fn(&MapVm) -> String, go: fn(&MapVm)) -> impl IntoView {
    view! {
        <ul class="places-list map-go">
            <li>
                <button type="button" class="place-row" id=id on:click=move |_| { vm.with(go); focus_current(); }>
                    <b>{move || vm.with(|v| v.word(title))}</b>
                    <small>{move || vm.with(summary)}</small>
                </button>
            </li>
        </ul>
    }
}

/// The city's row to the changes: how many places are changed.
#[component]
pub fn ChangesRow(vm: Rc<MapVm>) -> impl IntoView {
    go_row(Bound::new(vm), "map-go-changes", "map-changes-heading", MapVm::changes_summary, MapVm::show_changes)
}

/// The city's row to the selected streets: how many there are.
#[component]
pub fn SelectionRow(vm: Rc<MapVm>) -> impl IntoView {
    go_row(Bound::new(vm), "map-go-selection", "sel-heading", MapVm::selection_summary, MapVm::show_selected_streets)
}

/// The city's row to the presentation: how many places it holds.
#[component]
pub fn PresentationRow(vm: Rc<MapVm>) -> impl IntoView {
    go_row(Bound::new(vm), "map-go-presentation", "presentation-heading", MapVm::presentation_summary, MapVm::show_presentation)
}

/// The city's row to the area rules: how many there are, and how many streets break them.
#[component]
pub fn AreasRow(vm: Rc<MapVm>) -> impl IntoView {
    go_row(Bound::new(vm), "map-go-areas", "restriction-panel", MapVm::areas_summary, MapVm::show_areas)
}

/// The city's line saying there is no timetable for its buses; nothing where there is one. It comes once the server has
/// answered, or has not, so it is a status.
#[component]
pub fn TransitLine(vm: Rc<MapVm>) -> impl IntoView {
    let vm = Bound::new(vm);
    view! {
        <div role="status">{move || vm.with(|v| v.transit_notice()).map(|line| view! { <p class="hint" id="map-transit">{line}</p> })}</div>
    }
}

/// The Transit layer's controls: its switch and period, and while it is shown its legend and its streets listed by
/// band. Nothing until there is something to say of transit; without a timetable the switch is disabled, described by
/// `TransitLine`. Each part is drawn again by itself, so that a control keeps the focus.
#[component]
pub fn TransitLayer(vm: Rc<MapVm>) -> impl IntoView {
    let vm = Bound::new(vm);
    let known = Memo::new(move |_| vm.with(|v| v.transit_known()));
    move || known.get().then(|| transit_controls(vm))
}

fn transit_controls(vm: Bound<MapVm>) -> impl IntoView {
    let word = move |key: &'static str| move || vm.with(|v| v.word(key));
    let available = move || vm.with(|v| v.transit_available());
    let on = move || vm.with(|v| v.transit_on());
    view! {
        <section class="map-transit-layer" aria-labelledby="h-transit">
            <h2 id="h-transit" class="note-h">{word("map-transit-heading")}</h2>
            <div class="map-transit-controls">
                <label class="map-transit-switch">
                    <input
                        type="checkbox"
                        id="map-transit-on"
                        checked=on
                        prop:checked=on
                        disabled=move || !available()
                        aria-describedby=move || (!available()).then_some("map-transit")
                        on:change=move |e| vm.with(|v| v.set_transit_on(event_target_checked(&e)))
                    />
                    <span>{word("map-transit-show")}</span>
                </label>
                <FormField id="map-transit-period" label=Signal::derive(word("map-transit-period"))>
                    <Select
                        {..}
                        disabled=move || !available()
                        on:change=move |e| {
                            if let Ok(period) = event_target_value(&e).parse() {
                                vm.with(|v| v.set_transit_period(period));
                            }
                        }
                    >
                        // counted untracked: a switch of language redraws each option's words, not the controls
                        {(0..untrack(|| vm.with(|v| v.transit_periods())).len())
                            .map(|i| {
                                let chosen = move || vm.with(|v| v.transit_period()) == i;
                                view! {
                                    <option value=i.to_string() selected=chosen prop:selected=chosen>
                                        {move || vm.with(|v| v.transit_periods().swap_remove(i))}
                                    </option>
                                }
                            })
                            .collect_view()}
                    </Select>
                </FormField>
            </div>
            {move || on().then(|| view! { {transit_legend(vm)} {transit_list(vm)} })}
        </section>
    }
}

/// Each line's name beside a picture of it as the map draws it: along each side of a street, on its border.
fn transit_legend(vm: Bound<MapVm>) -> impl IntoView {
    // half the height of the picture's street, and the middle of the picture
    const STREET: f64 = 2.0;
    const MIDDLE: f64 = 14.0;
    let entries = move || {
        vm.with(|v| v.transit_legend())
            .into_iter()
            .map(|key| {
                let colours = |(light, dark): (&str, &str)| format!("--light:{light};--dark:{dark}");
                let (casing, colour) = (colours(key.casing), colours(key.colour));
                let from_middle = STREET + key.border + key.width / 2.0;
                let dashes = key.dashes.map(|[dash, gap]| format!("{dash} {gap}"));
                let sides = [MIDDLE - from_middle, MIDDLE + from_middle];
                view! {
                    <li data-band=key.band>
                        <svg class="transit-swatch" viewBox="0 0 36 28" width="36" height="28" aria-hidden="true" focusable="false">
                            <rect class="transit-street" x="0" y=MIDDLE - STREET width="36" height=2.0 * STREET />
                            {sides
                                .map(|y| view! { <line x1="0" x2="36" y1=y y2=y style=casing.clone() stroke-width=key.width + 2.0 * key.border /> })
                                .collect_view()}
                            {sides
                                .map(|y| {
                                    view! { <line x1="0" x2="36" y1=y y2=y style=colour.clone() stroke-width=key.width stroke-dasharray=dashes.clone() /> }
                                })
                                .collect_view()}
                        </svg>
                        <span>{key.label}</span>
                    </li>
                }
            })
            .collect_view()
    };
    view! {
        <div id="map-transit-legend">
            <h3 class="note-h">{move || vm.with(|v| v.word("map-transit-legend"))}</h3>
            <ul>{entries}</ul>
        </div>
    }
}

/// The layer's streets in words, under the line each is drawn with; a press shows a street in the details.
fn transit_list(vm: Bound<MapVm>) -> impl IntoView {
    let groups = move || {
        vm.with(|v| v.transit_groups())
            .into_iter()
            .map(|group| {
                view! {
                    <div data-band=group.band>
                        <h4 class="map-transit-band">{group.label}</h4>
                        <ul class="net-links">
                            {group.places.into_iter().map(|p| place_link(vm, p)).collect_view()}
                            {group.more.map(|m| view! { <li class="net-more-places">{m}</li> })}
                        </ul>
                    </div>
                }
            })
            .collect_view()
    };
    view! {
        <div id="map-transit-list">
            <h3 class="note-h">{move || vm.with(|v| v.word("map-transit-streets"))}</h3>
            {groups}
        </div>
    }
}

/// The bus routes of the street shown.
fn picked_transit(vm: Bound<MapVm>) -> impl IntoView {
    move || {
        vm.with(|v| v.picked_transit()).map(|transit| {
            let heading = Signal::derive(move || vm.with(|v| v.word("map-transit-routes")));
            let routes = transit
                .routes
                .into_iter()
                .map(|r| view! { <li><b>{r.reference}</b><span>{r.figure}</span>{r.source.map(|s| view! { <small>{s}</small> })}</li> })
                .collect_view();
            view! {
                <Section id="map-place-transit" heading=heading>
                    {transit.period.map(|p| view! { <p class="hint">{p}</p> })}
                    {transit
                        .total
                        .map(|total| {
                            view! {
                                <p class="map-place-transit-total">
                                    <b>{move || vm.with(|v| v.word("map-transit-total"))}</b>
                                    " "
                                    <span>{total}</span>
                                </p>
                            }
                        })}
                    <ul class="map-place-transit">{routes}</ul>
                </Section>
            }
        })
    }
}

/// A place listed by its name, a press on which shows it in the details, as a press on the map does.
pub(super) fn place_link(vm: Bound<MapVm>, place: NetworkPlace) -> impl IntoView {
    let hot = place.hot.clone();
    view! {
        <li>
            <button type="button" class="net-link" data-hot=place.hot on:click=move |_| {
                vm.with(|v| v.pick(Some(&hot)));
                focus_current();
            }>{place.name}</button>
        </li>
    }
}

/// The place a press shows: its name and small print, the checks it fails (or that every one passes), for a street its
/// pieces, its traffic calming and its bus routes, and how to open it or, for a street, add it to the selection.
#[component]
pub fn PlacePane(vm: Rc<MapVm>) -> impl IntoView {
    let vm = Bound::new(vm);
    move || {
        let Some(row) = vm.with(|v| v.picked_row()) else { return ().into_any() };
        let street = row.hot.starts_with("s-");
        let uid = row.hot.get(2..).and_then(|u| u.parse::<u32>().ok()).unwrap_or(0);
        let (name, sub) = vm.with(|v| (v.say(&row.name), v.say(&row.sub)));
        let failing = vm.with(|v| v.picked_failing().iter().map(|s| v.say(s)).collect::<Vec<_>>());
        let checks = if failing.is_empty() {
            view! { <p class="insp-range map-place-ok">{vm.with(|v| v.word("map-place-ok"))}</p> }.into_any()
        } else {
            view! {
                <h3 class="note-h">{vm.with(|v| v.word("map-place-failing"))}</h3>
                <ul class="map-place-failing">{failing.into_iter().map(|f| view! { <li>{f}</li> }).collect_view()}</ul>
            }
            .into_any()
        };
        let lists = vm.with(|v| v.picked_pieces());
        let pieces = (!lists.is_empty()).then(|| {
            let heading = Signal::derive(move || vm.with(|v| v.pieces_heading()));
            view! {
                <Section id="map-place-pieces" heading=heading>
                    {lists
                        .into_iter()
                        .map(|list| {
                            view! {
                                {list.heading.map(|h| view! { <h4 class="map-place-stretch">{h}</h4> })}
                                <ul class="map-place-pieces">{list.items.into_iter().map(|i| view! { <li>{i}</li> }).collect_view()}</ul>
                            }
                        })
                        .collect_view()}
                </Section>
            }
        });
        let elements = vm.with(|v| v.picked_calming());
        let calming = (!elements.is_empty()).then(|| {
            let heading = Signal::derive(move || vm.with(|v| v.word("map-place-calming")));
            view! {
                <Section id="map-place-calming" heading=heading>
                    <ul class="map-place-calming">{elements.into_iter().map(|i| view! { <li>{i}</li> }).collect_view()}</ul>
                </Section>
            }
        });
        let open = vm.with(|v| v.word(if street { "map-open-street" } else { "map-open-junction" }));
        let select = street.then(|| {
            let hot = row.hot.clone();
            let label = move || vm.with(|v| v.word(if v.selection().contains(uid) { "map-drop-selection" } else { "map-add-selection" }));
            view! {
                <button type="button" class="btn btn--outline" id="map-place-select" on:click=move |_| {
                    let before = vm.with(|v| v.level());
                    vm.with(|v| v.toggle_selected(Some(&hot)));
                    // added, the street shows the selection, and this button goes with the place's level; dropped or
                    // refused, the button stays, and so does the focus
                    if vm.with(|v| v.level()) != before {
                        focus_current();
                    }
                }>
                    {label}
                </button>
            }
        });
        // adding changes the project, so a read-only page does not offer it
        let add = (!vm.with(|v| v.read_only())).then(|| {
            view! {
                <button type="button" class="btn btn--outline" id="map-add-to-presentation" on:click=move |_| { vm.with(|v| v.add_to_presentation()); focus_current(); }>
                    {move || vm.with(|v| v.word("map-add-to-presentation"))}
                </button>
            }
        });
        view! {
            <div class="insp-head"><div><h2 class="insp-name">{name}</h2><p class="insp-sub">{sub}</p></div></div>
            <section class="insp-sec">{checks}</section>
            {pieces}
            {calming}
            {picked_transit(vm)}
            <div class="map-place-actions">
                <a class="btn btn--primary" id="map-open-place" href=row.href.clone()>{open}</a>
                {select}
                {add}
            </div>
        }
        .into_any()
    }
}
