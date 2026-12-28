//! What a press on the category rail takes to the page it opens: each category page is a load of its own, which
//! would otherwise drop the selected streets, the change picked or under review for them, and the last change's Undo.

use leptos::prelude::*;

use crate::map::model::corridor::{self, Op, UndoStep};
use crate::map::vm::{MapVm, Stage};
use crate::street::model::Street;

/// The file of the page it is for, the project, the selected streets, the change picked, whether it was under review,
/// and the change to take back with each street as it was and as it was left.
type Handover = (String, Option<String>, Vec<u32>, String, bool, Option<(String, Vec<(u32, Street, Street)>)>);

impl MapVm {
    /// Keeps what the page at `file` is to carry on with: the rail calls it as its link is pressed.
    pub fn hand_over(&self, file: &str) {
        let undo = self.undoable.get_untracked().map(|(op, undo)| {
            let steps = undo.steps.into_iter().map(|s| (s.street, s.before, s.after)).collect();
            (op.id().to_string(), steps)
        });
        let kept: Handover = (
            file.to_string(),
            self.project(),
            self.selection.streets_now(),
            self.corridor_op.get_untracked().id().to_string(),
            matches!(self.corridor.get_untracked(), Stage::Reviewing(_)),
            undo,
        );
        if let Ok(kept) = serde_json::to_string(&kept) {
            self.ports.page.keep_for_next(&kept);
        }
    }

    /// Takes up what the page before handed to this one, if the rail opened it from the same project: whatever was
    /// kept is used up either way.
    pub fn take_over(&self) {
        let Some(kept) = self.ports.page.take_kept() else { return };
        let Ok((file, project, streets, op, reviewing, undo)) = serde_json::from_str::<Handover>(&kept) else { return };
        let path = self.ports.page.path();
        let here = path.split(['?', '#']).next().and_then(|path| path.rsplit('/').next());
        if here != Some(file.as_str()) || project != self.project() {
            return;
        }
        self.selection.restore(streets);
        self.show_selection();
        if let Some(op) = Op::from_id(&op) {
            self.corridor_op.set(op);
        }
        let streets = self.selection.streets_now();
        if reviewing && !streets.is_empty() && !self.read_only() {
            // Tried again rather than carried: the streets may have changed on the way.
            let plan = corridor::plan(&self.store.open(), self.store.region(), self.corridor_op.get_untracked(), &streets);
            self.corridor.set(Stage::Reviewing(plan));
        }
        self.undoable.set(undo.and_then(|(op, steps)| {
            let steps = steps.into_iter().map(|(street, before, after)| UndoStep { street, before, after }).collect();
            Some((Op::from_id(&op)?, corridor::Undo { steps }))
        }));
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use crate::map::model::corridor::{self, Op, Outcome};
    use crate::map::vm::{MapVm, Stage};
    use crate::shared::i18n::Locale;
    use crate::shared::ports::{MemoryStorage, Ports, Storage, test_ports_with_page};
    use crate::shared::scoped::ScopedStorage;
    use crate::street::model::Template;

    /// Two streets of the sample city that take the greenway.
    fn streets(vm: &MapVm) -> [u32; 2] {
        let city = vm.store.open();
        let mut ready = (1..=22u32).filter(|&s| corridor::plan(&city, 0, Op::Template(Template::Greenway), &[s]).rows[0].outcome == Outcome::Ready);
        [ready.next().unwrap(), ready.next().unwrap()]
    }

    /// A page of the sample city at `path`, over the ports of one tab.
    fn page(ports: &Ports, path: &str) -> Rc<MapVm> {
        ports.page.replace_path(path);
        let vm = MapVm::on_sample(ports.clone(), crate::shared::testing::i18n_for(Locale::En));
        vm.take_over();
        vm
    }

    fn select(vm: &MapVm, streets: [u32; 2]) {
        for s in streets {
            vm.toggle_selected(Some(&format!("s-{s}")));
        }
        vm.set_corridor_op("greenway");
    }

    #[test]
    fn the_selected_streets_and_the_review_go_to_the_page_the_rail_opens() {
        let (ports, ..) = test_ports_with_page();
        let from = page(&ports, "/map.html?project=p1");
        let two = streets(&from);
        select(&from, two);
        from.review_corridor();
        from.hand_over("transit.html");
        let to = page(&ports, "/transit.html?project=p1");
        assert_eq!(to.selection().streets(), two.to_vec());
        assert_eq!(to.corridor_op(), Op::Template(Template::Greenway));
        assert!(matches!(to.corridor_stage(), Stage::Reviewing(_)));
    }

    #[test]
    fn the_last_change_can_still_be_undone_there() {
        let (ports, ..) = test_ports_with_page();
        let from = page(&ports, "/map.html");
        let two = streets(&from);
        let before = from.store.open().street_editor(two[0], 0).unwrap().snapshot();
        select(&from, two);
        from.review_corridor();
        from.apply_corridor();
        from.hand_over("cycling.html");
        let to = page(&ports, "/cycling.html");
        assert_eq!(to.corridor_undo_label().as_deref(), Some("Undo: Neighbourhood greenway on 2 streets"));
        to.undo_corridor();
        assert_eq!(to.store.open().street_editor(two[0], 0).unwrap().snapshot(), before);
    }

    #[test]
    fn it_is_taken_once_and_only_by_the_page_it_was_meant_for() {
        let (ports, ..) = test_ports_with_page();
        let from = page(&ports, "/map.html");
        let two = streets(&from);
        select(&from, two);
        from.hand_over("transit.html");
        assert!(page(&ports, "/cycling.html").selection().streets().is_empty(), "another page");
        assert!(page(&ports, "/transit.html").selection().streets().is_empty(), "and it is gone");
        from.hand_over("transit.html");
        assert_eq!(page(&ports, "/transit.html?x=1").selection().streets(), two.to_vec());
        assert!(page(&ports, "/transit.html").selection().streets().is_empty(), "a reload starts afresh");
    }

    #[test]
    fn a_change_picked_but_not_reviewed_arrives_unreviewed() {
        let (ports, ..) = test_ports_with_page();
        let from = page(&ports, "/map.html");
        select(&from, streets(&from));
        from.hand_over("transit.html");
        let to = page(&ports, "/transit.html");
        assert_eq!((to.corridor_op(), to.corridor_stage()), (Op::Template(Template::Greenway), Stage::Idle));
    }

    #[test]
    fn what_another_project_or_nothing_readable_left_is_used_up_and_ignored() {
        let (ports, ..) = test_ports_with_page();
        for kept in [r#"["transit.html","p9",[1],"greenway",false,null]"#, "not json", r#"["transit.html"]"#] {
            ports.page.keep_for_next(kept);
            assert!(page(&ports, "/transit.html").selection().streets().is_empty(), "{kept}");
            assert_eq!(ports.page.take_kept(), None, "{kept}");
        }
    }

    #[test]
    fn an_undo_of_an_unknown_change_is_dropped_and_the_selection_still_arrives() {
        let (ports, ..) = test_ports_with_page();
        ports.page.keep_for_next(r#"["transit.html",null,[1],"gone",true,["gone",[]]]"#);
        let to = page(&ports, "/transit.html");
        assert_eq!((to.selection().streets(), to.corridor_undo_label()), (vec![1], None));
    }

    #[test]
    fn a_street_edited_on_the_way_is_not_put_back() {
        let (ports, _, storage) = test_ports_with_page();
        let from = page(&ports, "/map.html");
        let two = streets(&from);
        select(&from, two);
        from.review_corridor();
        from.apply_corridor();
        from.hand_over("transit.html");
        let store = crate::city::store::CityStore::sample(storage.clone());
        let mut editor = store.open().street_editor(two[0], 0).unwrap();
        let piece = editor.view().segments[0].uid;
        assert!(editor.set_width(piece, editor.view().segments[0].width_mm + 300));
        assert!(store.write_street(two[0], editor.snapshot()));
        let to = page(&ports, "/transit.html");
        to.undo_corridor();
        assert_eq!(to.store.open().street_editor(two[0], 0).unwrap().snapshot(), editor.snapshot());
    }

    #[test]
    fn a_read_only_page_gets_the_selection_but_no_review() {
        let (ports, ..) = test_ports_with_page();
        ports.page.keep_for_next(r#"["transit.html","p1",[1],"greenway",true,null]"#);
        let view: Rc<dyn Storage> = Rc::new(ScopedStorage::new(Rc::new(MemoryStorage::default()), "p1").only_to_read());
        let to = page(&Ports { storage: view, ..ports }, "/transit.html");
        assert_eq!((to.selection().streets(), to.corridor_stage()), (vec![1], Stage::Idle));
    }
}
