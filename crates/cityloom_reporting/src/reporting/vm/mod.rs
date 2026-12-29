//! The report's view-model: builds the report from what it is handed, has it written as a PDF and saved, and says when
//! that failed.

pub mod report;
pub mod review;

use std::cell::Cell;
use std::rc::{Rc, Weak};

use cityloom_report::ReportData;
use leptos::prelude::*;

use crate::map::model::network::Severity;
use crate::map::model::report_input::ReportInput;
use crate::shared::i18n::{Args, I18n};
use crate::shared::ports::Ports;
use crate::shared::said::say_now;

/// Lends what the report is made from, as it stands when asked, to the function given.
pub type Inputs = Box<dyn Fn(&mut dyn FnMut(&ReportInput))>;

pub struct ReportVm {
    me: Weak<ReportVm>,
    ports: Ports,
    i18n: Rc<I18n>,
    /// The product's version, which the report names.
    version: &'static str,
    inputs: Inputs,
    /// Whether a report is being written: a second request meanwhile is ignored.
    running: Cell<bool>,
    /// Whether the last report attempt failed: the page shows `report-failed` until the next attempt or a dismissal.
    failed: ArcRwSignal<bool>,
}

impl ReportVm {
    pub fn new(ports: Ports, i18n: Rc<I18n>, version: &'static str, inputs: Inputs) -> Rc<ReportVm> {
        Rc::new_cyclic(|me| ReportVm { me: me.clone(), ports, i18n, version, inputs, running: Cell::new(false), failed: ArcRwSignal::new(false) })
    }

    /// A word of the report's, following the language (tracked, for a view).
    pub fn word(&self, key: &str) -> String {
        self.i18n.tr(key, &Args::new())
    }

    /// The report as data, worded in the language the page is in now.
    pub fn report_data(&self) -> ReportData {
        self.build().0
    }

    /// The report, and the name of the city it is of.
    fn build(&self) -> (ReportData, String) {
        let mut built = None;
        (self.inputs)(&mut |input| built = Some((self.report_of(input), input.view.name.to_string())));
        built.expect("the inputs call the function they are given")
    }

    fn report_of(&self, input: &ReportInput) -> ReportData {
        let v = &input.view;
        let by = |severity| input.network.findings.iter().filter(|f| f.severity == severity).count();
        let (place_pages, left_out, feeds) = report::place_pages(input.city, v, input.region, &self.i18n, input.units);
        // The area rules follow the network checks on one page: a city with none declared would leave a page nearly empty.
        let network_and_areas =
            [review::network_page(&input.network, &self.i18n, input.units), review::area_page(&input.areas, &self.i18n, input.units)].concat();
        let facts = report::Facts {
            area: v.name.to_string(),
            streets: v.edges.len(),
            junctions: v.nodes.iter().filter(|n| n.junction).count(),
            places: v.places,
            edited: v.edited,
            failing: v.failing,
            problems: by(Severity::Problem),
            notices: by(Severity::Notice),
            standard: say_now(&self.i18n, input.units, &crate::standards::model::in_force()),
            profile_figures: crate::standards::model::set_apart(&crate::standards::model::Field::FORM),
            place_pages,
            feeds,
            left_out,
            review_pages: vec![network_and_areas],
        };
        report::build(&facts, self.version, self.ports.storage.now_ms(), &self.i18n)
    }

    /// Writes the report as a PDF and gives it to the person to keep; says so when it cannot. A request made while
    /// one is under way is ignored.
    pub fn download_report(&self) {
        if self.running.replace(true) {
            return;
        }
        self.failed.set(false);
        let (data, city) = self.build();
        let name = format!("cityloom-{}.pdf", report::slug(&city));
        let Ok(json) = serde_json::to_string(&data) else {
            self.running.set(false);
            self.failure();
            return;
        };
        let me = self.me.clone();
        self.ports.pdf.write(
            json,
            Box::new(move |result| {
                let Some(vm) = me.upgrade() else { return };
                vm.running.set(false);
                let saved = match result {
                    Ok(bytes) => vm.ports.downloads.save(&name, "application/pdf", bytes),
                    Err(e) => Err(e),
                };
                if saved.is_err() {
                    vm.failure();
                }
            }),
        );
    }

    /// Says a report failed: to a screen reader and, until the next attempt or a dismissal, on the page.
    fn failure(&self) {
        self.failed.set(true);
        self.ports.announcer.say(&self.i18n.tr_now("report-failed", &Args::new()));
    }

    /// Whether the notice of a failed report is shown (tracked, for a view).
    pub fn report_failed(&self) -> bool {
        self.failed.get()
    }

    /// Closes the notice of a failed report.
    pub fn dismiss_report_notice(&self) {
        self.failed.set(false);
    }
}
