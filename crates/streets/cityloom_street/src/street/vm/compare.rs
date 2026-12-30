//! The street half of the comparison page: two designs of one street (the baseline or a scenario each), opened
//! read-only, their views for the drawings, and what differs between them as `Said` data.
//!
//! The view-model never writes: it reads the designs as the city keeps them and rewrites the page's address (the
//! picks), nothing else. It takes ports already scoped to the project (`project::context::peek`).

use std::rc::Rc;

use crate::street::model::compare::{lanes, others, pieces};
use crate::street::model::{Street, StreetExt, View, Walk};
use crate::street::vm::areas::{AreaCheck, StreetAreas};
use crate::street::vm::home::StreetHome;
use crate::street::vm::impact::{Cause, Input, diff};
use cityloom_util_design::compare::{Compare, CompareHost, CompareState, DiffGroup, Pick, Summary};
use cityloom_util_ports_model::ports::Ports;
use cityloom_util_text_model::i18n::I18n;
use cityloom_util_text_model::said::{Arg, Said};
use cityloom_util_text_model::units::Units;

/// One side's design: the street as kept, and what the drawings and the summary read of it.
struct Side {
    street: Street,
    view: Rc<View>,
    /// The whole street, to see it from the sidewalk.
    walk: Rc<Walk>,
    findings: Vec<AreaCheck>,
}

pub struct StreetCompareVm {
    shared: Compare<Side>,
    home: Rc<dyn StreetHome>,
    edge: u32,
    /// The areas the street lies in, read once when the page opens.
    areas: Rc<dyn StreetAreas>,
}

impl StreetCompareVm {
    /// The comparison of the street of `home`, on the designs the page's address picks (`a=`, `b=`), each checked
    /// against `areas`, those the street lies in. None where the baseline cannot be opened (not a street, or not in the
    /// city).
    pub fn new(ports: Ports, i18n: Rc<I18n>, home: Rc<dyn StreetHome>, areas: Rc<dyn StreetAreas>) -> Option<Rc<Self>> {
        let edge = home.edge()?;
        let shared = Compare::open(ports, i18n, home.scenarios(), |id| Self::open_side(&*home, &*areas, id))?;
        Some(Rc::new(StreetCompareVm { shared, home, edge, areas }))
    }

    fn open_side(home: &dyn StreetHome, areas: &dyn StreetAreas, id: Option<u32>) -> Option<Side> {
        let editor = home.street_editor(id)?;
        let street = editor.snapshot();
        let findings = areas.checks(&street);
        Some(Side { street, view: Rc::new(editor.view()), walk: Rc::new(editor.walk()), findings })
    }

    /// The two designs' views, for the drawings (watched: they change when a side is chosen again).
    pub fn views(&self) -> (Rc<View>, Rc<View>) {
        self.shared.read(|a, b| (a.view.clone(), b.view.clone()))
    }

    /// The two designs' whole streets, for the eye-level view, watched as `views` are.
    pub fn walks(&self) -> (Rc<Walk>, Rc<Walk>) {
        self.shared.read(|a, b| (a.walk.clone(), b.walk.clone()))
    }

    fn summary_of(a: &Side, b: &Side) -> Summary {
        let impact = diff(Cause::Edit, &Input::of(&a.view, &a.findings), &Input::of(&b.view, &b.findings));
        let mut space: Vec<Said> = impact.uses.iter().map(|u| u.said()).collect();
        space.extend(impact.class.clone());
        let lane_lines = lanes(&a.street, &b.street).iter().map(|l| l.said()).collect();
        let (stretches, changes) = pieces(&a.street, &b.street);
        let mut piece_lines: Vec<Said> = stretches.then(|| Said::new("cmp-stretches-differ")).into_iter().collect();
        piece_lines.extend(changes.iter().map(|c| c.said()));
        let check = |key: &'static str, label: &Said| Said::new(key).with("check", Arg::Said(Box::new(label.clone())));
        let mut checks: Vec<Said> = impact.now_passing.iter().map(|l| check("cmp-only-passes", l)).collect();
        checks.extend(impact.now_failing.iter().map(|l| check("cmp-only-fails", l)));
        Summary {
            groups: vec![
                DiffGroup { heading: "cmp-h-space", lines: space },
                DiffGroup { heading: "cmp-h-lanes", lines: lane_lines },
                DiffGroup { heading: "cmp-h-pieces", lines: piece_lines },
                DiffGroup { heading: "cmp-h-checks", lines: checks },
            ],
            also: others(&a.street, &b.street).into_iter().map(|o| Said::new(o.key())).collect(),
        }
    }
}

impl CompareHost for StreetCompareVm {
    fn i18n(&self) -> Rc<I18n> {
        self.shared.i18n.clone()
    }

    fn compare_state(&self) -> &CompareState {
        &self.shared.state
    }

    fn choose(&self, side: Pick, id: Option<u32>) {
        self.shared.choose(side, id, self.home.scenarios(), |id| Self::open_side(&*self.home, &*self.areas, id), Self::summary_of);
    }

    fn summary(&self) -> Summary {
        self.shared.read(Self::summary_of)
    }

    fn back_href(&self) -> String {
        cityloom_util_ports_model::project_id::link_for(&format!("street.html?street={}", self.edge), &*self.shared.ports.storage)
    }

    fn back_key(&self) -> &'static str {
        "cmp-back-street"
    }

    fn place_name(&self) -> Said {
        self.shared.read_now(|a, _| a.street.title())
    }

    fn units(&self) -> Units {
        self.shared.units()
    }

    fn set_units(&self, units: Units) {
        self.shared.set_units(units);
    }
}
