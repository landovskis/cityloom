//! The junction's model over a real city.

use crate::street::model::StreetExt;

#[test]
fn a_junction_from_a_city_has_the_name_the_city_gives_it() {
    let city = crate::city::model::City::new();
    let view = city.view(0);
    let node = view.nodes.iter().find(|n| n.junction).unwrap();
    let j = city.junction_editor(node.uid, 0).unwrap();
    assert_eq!(j.view().name, node.name);
}

#[test]
fn an_arm_is_the_street_it_reads() {
    let city = crate::city::model::City::new();
    let node = city.view(0).nodes.iter().find(|n| n.junction).unwrap().uid;
    let j = city.junction_editor(node, 0).unwrap();
    for a in &j.current().arms {
        let section = a.section.as_ref().expect("a city arm carries its street");
        assert_eq!(a.street_name(), section.title());
        assert_eq!(a.row_mm(), section.row_mm);
        assert_eq!(a.class(), Some(section.class));
    }
}
