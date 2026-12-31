//! Full screen as the panel reaches it: the Present link and the offline line with its button.

use std::rc::Rc;

use leptos::prelude::*;

use crate::presentation::format::Format;
use crate::presentation_screen::offline_view::OfflineControl;
use crate::presentation_screen::offline_vm::OfflineVm;
use cityloom_util_place_model::area::Area;
use cityloom_util_ports_model::ports::{Ports, Storage};
use cityloom_util_ports_model::project_id::link_for;
use cityloom_util_text_model::i18n::I18n;

pub struct ScreenFormat {
    offline: Rc<OfflineVm>,
}

impl ScreenFormat {
    /// Over the project `ports.storage` keeps, whose area is `area`, in the words of `i18n`.
    pub fn new(ports: Ports, i18n: Rc<I18n>, area: Area) -> Rc<ScreenFormat> {
        Rc::new(ScreenFormat { offline: OfflineVm::new(ports, i18n, area) })
    }

    /// Whether the presentation can run offline.
    pub fn offline(&self) -> &Rc<OfflineVm> {
        &self.offline
    }
}

impl Format for ScreenFormat {
    fn href(&self, storage: &dyn Storage) -> String {
        link_for("present.html", storage)
    }

    fn register(&self) {
        self.offline.register();
    }

    fn check(&self) {
        self.offline.check();
    }

    fn control(&self) -> AnyView {
        view! { <OfflineControl vm=self.offline.clone()/> }.into_any()
    }
}
