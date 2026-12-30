//! The street page's header (`street::view::page`) over a real city.

use cityloom_util_place_model::ends::EndView;
use cityloom_util_text_model::said;

#[test]
fn the_ends_of_a_city_street_are_read_from_the_city() {
    let city = crate::city::model::City::new();
    let ends = city.street_ends(1);
    let i18n = cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En);
    let read = |e: &EndView| (said::say_now(&i18n, cityloom_util_text_model::units::Units::Metres, &e.name), e.junction, e.uid);
    assert_eq!(ends.iter().map(read).collect::<Vec<_>>(), [("the edge of the map".to_string(), false, 1), ("Junction 4".to_string(), true, 2)]);
    assert!(city.street_ends(99).is_empty());
}
