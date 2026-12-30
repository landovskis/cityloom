//! The junction half of the comparison page: two designs of one junction (the baseline or a scenario each), opened
//! read-only, their views for the drawings, and what differs between them as `Said` data.
//!
//! The view-model never writes: it reads the designs as the city keeps them and rewrites the page's address (the
//! picks), nothing else. It takes ports already scoped to the project (`project::context::peek`).

use std::rc::Rc;

use crate::junction::model::State;
use crate::junction::model::compare::{arms, checks, control, others, signal};
use crate::junction::model::read_model::JView;
use crate::junction::vm::home::JunctionHome;
use cityloom_util_design::compare::{Compare, CompareHost, CompareState, DiffGroup, Pick, Summary};
use cityloom_util_ports_model::ports::Ports;
use cityloom_util_text_model::i18n::I18n;
use cityloom_util_text_model::said::{Arg, Said};
use cityloom_util_text_model::units::Units;

/// One side's design: the junction as kept, and what the drawing and the summary read of it.
struct Side {
    state: State,
    view: Rc<JView>,
}

pub struct JunctionCompareVm {
    shared: Compare<Side>,
    home: Rc<dyn JunctionHome>,
    node: u32,
}

impl JunctionCompareVm {
    /// The comparison of the junction of `home`, on the designs the page's address picks (`a=`, `b=`).
    /// None where the baseline cannot be opened (not a junction, or not in the city, or not drawable).
    pub fn new(ports: Ports, i18n: Rc<I18n>, home: Rc<dyn JunctionHome>) -> Option<Rc<Self>> {
        let node = home.node()?;
        let shared = Compare::open(ports, i18n, home.scenarios(), |id| Self::open_side(home.as_ref(), id))?;
        Some(Rc::new(JunctionCompareVm { shared, home, node }))
    }

    fn open_side(home: &dyn JunctionHome, id: Option<u32>) -> Option<Side> {
        let junction = home.junction_editor(id)?;
        Some(Side { state: junction.current().clone(), view: Rc::new(junction.view()) })
    }

    /// The two designs' views, for the drawings (watched: they change when a side is chosen again).
    pub fn views(&self) -> (Rc<JView>, Rc<JView>) {
        self.shared.read(|a, b| (a.view.clone(), b.view.clone()))
    }

    fn summary_of(a: &Side, b: &Side) -> Summary {
        let arm_lines = arms(&a.view, &b.view).iter().flat_map(|c| c.lines()).collect();
        let (passes, fails) = checks(&a.view, &b.view);
        let check = |key: &'static str, label: Said| Said::new(key).with("check", Arg::Said(Box::new(label)));
        let mut check_lines: Vec<Said> = passes.into_iter().map(|l| check("cmp-only-passes", l)).collect();
        check_lines.extend(fails.into_iter().map(|l| check("cmp-only-fails", l)));
        Summary {
            groups: vec![
                DiffGroup { heading: "cmp-h-control", lines: control(&a.view, &b.view) },
                DiffGroup { heading: "cmp-h-arms", lines: arm_lines },
                DiffGroup { heading: "cmp-h-signal", lines: signal(&a.view, &b.view) },
                DiffGroup { heading: "cmp-h-checks", lines: check_lines },
            ],
            also: others(&a.view, &b.view, &a.state, &b.state).into_iter().map(|o| Said::new(o.key())).collect(),
        }
    }
}

impl CompareHost for JunctionCompareVm {
    fn i18n(&self) -> Rc<I18n> {
        self.shared.i18n.clone()
    }

    fn compare_state(&self) -> &CompareState {
        &self.shared.state
    }

    fn choose(&self, side: Pick, id: Option<u32>) {
        self.shared.choose(side, id, self.home.scenarios(), |id| Self::open_side(self.home.as_ref(), id), Self::summary_of);
    }

    fn summary(&self) -> Summary {
        self.shared.read(Self::summary_of)
    }

    fn back_href(&self) -> String {
        cityloom_util_ports_model::project_id::link_for(&format!("intersection.html?junction={}", self.node), &*self.shared.ports.storage)
    }

    fn back_key(&self) -> &'static str {
        "cmp-back-junction"
    }

    fn place_name(&self) -> Said {
        self.shared.read_now(|a, _| a.view.name.clone())
    }

    fn units(&self) -> Units {
        self.shared.units()
    }

    fn set_units(&self, units: Units) {
        self.shared.set_units(units);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::junction::model::{Junction, ROUNDABOUT};
    use cityloom_util_text_model::i18n::Locale;

    use cityloom_util_text_model::said::say_now;

    /// One side of the comparison, read from `j` as `open_side` reads a design.
    fn side(j: &Junction) -> Side {
        Side { state: j.current().clone(), view: Rc::new(j.view()) }
    }

    fn group<'a>(summary: &'a Summary, heading: &str) -> &'a DiffGroup {
        summary.groups.iter().find(|g| g.heading == heading).unwrap()
    }

    #[test]
    fn a_turbo_layout_on_one_side_is_a_line_of_the_control_group() {
        let mut a = Junction::new(0);
        assert!(a.set_control(ROUNDABOUT));
        let mut b = a.clone();
        assert!(b.set_turbo(Some(0)));
        let label = b.view().turbo.as_ref().unwrap().label_key;
        let (en, fr) = (cityloom_util_text_model::word_testing::i18n_for(Locale::En), cityloom_util_text_model::word_testing::i18n_for(Locale::FrCa));

        let summary = JunctionCompareVm::summary_of(&side(&a), &side(&b));
        let lines = &group(&summary, "cmp-h-control").lines;
        assert_eq!(lines.iter().map(|l| l.key).collect::<Vec<_>>(), ["cmp-jn-turbo"], "{summary:?}");
        let line = &lines[0];
        let arg = |name: &str| line.args.iter().find(|(n, _)| *n == name).map(|(_, a)| a.clone()).unwrap();
        assert_eq!(arg("a"), Arg::Msg("cmp-jn-turbo-none"));
        let Arg::Said(b_said) = arg("b") else { panic!("{line:?}") };
        assert_eq!(b_said.key, label);
        assert_eq!(say_now(&en, Units::default(), line), "Turbo layout: none → Basic turbo roundabout, mini size");
        assert_eq!(say_now(&fr, Units::default(), line), "Giratoire turbo\u{a0}: aucun → Giratoire turbo de base, taille mini");

        let summary = JunctionCompareVm::summary_of(&side(&b), &side(&a));
        let lines = &group(&summary, "cmp-h-control").lines;
        assert_eq!(lines.iter().map(|l| l.key).collect::<Vec<_>>(), ["cmp-jn-turbo"], "{summary:?}");
        assert_eq!(say_now(&en, Units::default(), &lines[0]), "Turbo layout: Basic turbo roundabout, mini size → none");
        assert_eq!(say_now(&fr, Units::default(), &lines[0]), "Giratoire turbo\u{a0}: Giratoire turbo de base, taille mini → aucun");
    }
}
