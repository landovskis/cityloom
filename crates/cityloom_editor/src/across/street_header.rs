//! The street page's header (`street::view::page`) over a real city.

use crate::shared::ends::EndView;
use crate::shared::said;

#[test]
fn the_ends_of_a_city_street_are_read_from_the_city() {
    let city = crate::city::model::City::new();
    let ends = city.street_ends(1);
    let i18n = crate::shared::testing::i18n_for(crate::shared::i18n::Locale::En);
    let read = |e: &EndView| (said::say_now(&i18n, crate::shared::units::Units::Metres, &e.name), e.junction, e.uid);
    assert_eq!(ends.iter().map(read).collect::<Vec<_>>(), [("the edge of the map".to_string(), false, 1), ("Junction 4".to_string(), true, 2)]);
    assert!(city.street_ends(99).is_empty());
}
