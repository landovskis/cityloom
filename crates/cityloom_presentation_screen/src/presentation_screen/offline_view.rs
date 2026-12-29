//! Whether the presentation can run offline, and the button that makes it so: it binds to `OfflineVm` and decides
//! nothing. The map's panel and the present page's title step each show one.

use std::rc::Rc;

use design_system_cityloom::{Notice, NoticeTone, StatusTag, StatusTone};
use leptos::prelude::*;

use crate::presentation_screen::offline::Readiness;
use crate::presentation_screen::offline_vm::OfflineVm;

#[component]
pub fn OfflineControl(vm: Rc<OfflineVm>) -> impl IntoView {
    let vm = StoredValue::new_local(vm);
    let tone = Signal::derive(move || {
        vm.with_value(|v| match v.readiness() {
            _ if v.making() => StatusTone::Neutral,
            Readiness::Ready { .. } => StatusTone::Good,
            Readiness::Checking | Readiness::NotReady => StatusTone::Neutral,
            Readiness::Unavailable | Readiness::OutOfDate => StatusTone::Warning,
        })
    });
    view! {
        <div class="presentation-offline">
            // a given-up keep only changes this line, so a screen reader is told of it here
            <p id="presentation-offline-status" role="status">
                <StatusTag tone=tone>{move || vm.with_value(|v| v.status_text())}</StatusTag>
            </p>
            <button
                type="button"
                id="presentation-offline-make"
                class="btn btn--outline"
                aria-disabled=move || vm.with_value(|v| v.making() || v.readiness() == Readiness::Unavailable).then_some("true")
                aria-describedby="presentation-offline-status"
                // a press of the pointer takes no focus, so that Space and Enter stay the present page's step keys
                on:mousedown=|ev| ev.prevent_default()
                on:click=move |_| vm.with_value(|v| v.make_ready())
            >
                {move || vm.with_value(|v| v.word("presentation-offline-make-ready"))}
            </button>
            {move || {
                vm.with_value(|v| v.failed())
                    .then(|| {
                        view! {
                            <Notice tone=NoticeTone::Error>{move || vm.with_value(|v| v.failure_text())}</Notice>
                        }
                    })
            }}
        </div>
    }
}
