//! The notice of a report that could not be made, and the listener of the Share menu's Download report item.

use std::rc::Rc;

use design_system_cityloom::{Notice, NoticeTone};
use leptos::prelude::*;

use crate::reporting::vm::ReportVm;
use crate::shared::bind::Bound;

/// Visible text in the status area, with a button to close it.
#[component]
pub fn ReportNotice(vm: Rc<ReportVm>) -> impl IntoView {
    let vm = Bound::new(vm);
    let word = move |key: &'static str| move || vm.with(|v| v.word(key));
    view! {
        {move || {
            vm.with(|v| v.report_failed())
                .then(|| {
                    view! {
                        <Notice
                            tone=NoticeTone::Warning
                            attr:id="report-notice"
                            actions=move || {
                                view! {
                                    <button
                                        type="button"
                                        id="report-notice-close"
                                        class="report-notice-close"
                                        aria-label=word("report-dismiss")
                                        on:click=move |_| vm.with(|v| v.dismiss_report_notice())
                                    >
                                        <span aria-hidden="true">"\u{d7}"</span>
                                    </button>
                                }
                            }
                        >
                            {word("report-failed")}
                        </Notice>
                    }
                })
        }}
    }
}

/// Draws the notice into the page's `#report-slot` and makes the Share menu's Download report item (`#report`, made by
/// the shell's `mount_shell`, which may come later: the listener is the document's) download the report. A page without
/// the slot gets neither.
pub fn mount_report(vm: Rc<ReportVm>) {
    #[cfg(target_arch = "wasm32")]
    {
        use leptos::wasm_bindgen::JsCast;
        use leptos::wasm_bindgen::prelude::Closure;
        use leptos::web_sys::{Element, Event};
        let Some(slot) = document().get_element_by_id("report-slot") else { return };
        let noticed = vm.clone();
        leptos::mount::mount_to(slot.unchecked_into(), move || view! { <ReportNotice vm=noticed.clone()/> }).forget();
        let cb = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
            let target = e.target().and_then(|t| t.dyn_into::<Element>().ok());
            if target.is_some_and(|t| t.closest("#report").ok().flatten().is_some()) {
                vm.download_report();
            }
        });
        let _ = document().add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = vm;
}
