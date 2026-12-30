//! The settings of the chosen stop, shown only while a stop is chosen (like a piece's): its name and length, and
//! remove it. A stop is added from the Add a piece menu. The kind is
//! chosen in that menu, when the stop is added. One named group, like the curbside commands; every control is a
//! tab stop.

use std::rc::Rc;

use cityloom_ui::Section;
use leptos::prelude::*;
use leptos::web_sys::HtmlInputElement;

use crate::street::view::curb_tools::typed_length;
use crate::street::view::focus_later;
use crate::street::vm::StreetVm;
use crate::street::vm::watch::SheetWatch;
use cityloom_util_text_model::catalogue::Side;
use cityloom_util_text_model::i18n::Args;

/// The cell of the stops rows that is chosen: its side and whether it is a stop (else a gap).
struct Chosen {
    side: Side,
    from_mm: i32,
    to_mm: i32,
    is_stop: bool,
}

fn chosen(w: SheetWatch) -> Option<Chosen> {
    let v = w.view();
    v.stops.sides.iter().find_map(|s| {
        let c = s.cells.get(s.selected?)?;
        Some(Chosen { side: s.side, from_mm: c.from_mm, to_mm: c.to_mm, is_stop: c.kind.is_some() })
    })
}

/// The strip to give the focus back to after a command.
fn strip_to_focus(w: SheetWatch) -> Option<&'static str> {
    chosen(w).map(|c| if c.side == Side::Left { "stop-strip-left" } else { "stop-strip-right" })
}

/// Gives the chosen stop the length that was typed.
pub fn commit_length(w: SheetWatch, typed: &str) -> bool {
    typed_length(w, typed, None).is_some_and(|mm| w.resize_stop(mm))
}

#[component]
pub fn StopTools(vm: Rc<StreetVm>) -> impl IntoView {
    let w = SheetWatch::new(vm);
    let text = move |key: &'static str| w.i18n().tr(key, &Args::new());
    let unit_text = move |key: &'static str| w.i18n().tr(key, &Args::new().str("unit", w.units().word()));
    let is_stop = move || chosen(w).is_some_and(|c| c.is_stop);
    let name_value = move || w.stop_name_shown();
    let length_value = move || chosen(w).filter(|c| c.is_stop).map(|c| w.units().number_in(c.to_mm - c.from_mm, w.i18n().locale())).unwrap_or_default();
    view! {
        <Show when=is_stop>
            <Section id="h-stop-tools" heading=Signal::derive(move || text("st-stop-tools")) labelled=true>
                <div class="zone-tools curb-tools" role="group" aria-label=move || text("st-stop-tools")>
                    <div class="zone-tool">
                        <label for="stop-name">{move || text("st-stop-name")}</label>
                        <input
                            id="stop-name"
                            type="text"
                            autocomplete="off"
                            prop:value=name_value
                            on:change=move |e| {
                                let input = event_target::<HtmlInputElement>(&e);
                                if !w.name_stop(&input.value()) {
                                    input.set_value(&name_value());
                                }
                            }
                        />
                    </div>
                    <div class="zone-tool">
                        <label for="stop-length">{move || unit_text("st-stop-length")}</label>
                        <input
                            id="stop-length"
                            type="text"
                            inputmode="decimal"
                            autocomplete="off"
                            prop:value=length_value
                            on:keydown=move |e| {
                                if e.key() == "Enter" {
                                    e.prevent_default();
                                    let input = event_target::<HtmlInputElement>(&e);
                                    if is_stop() && !commit_length(w, &input.value()) {
                                        input.set_value(&length_value());
                                    }
                                }
                            }
                        />
                    </div>
                    <div class="zone-tool">
                        <button
                            type="button"
                            id="stop-remove"
                            aria-disabled=move || (!is_stop()).then_some("true")
                            on:click=move |_| {
                                let side = strip_to_focus(w);
                                if w.remove_stop() && let Some(id) = side {
                                    focus_later(id);
                                }
                            }
                        >
                            {move || text("st-stop-remove")}
                        </button>
                    </div>
                </div>
            </Section>
        </Show>
    }
}
