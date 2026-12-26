//! A `city::model` test over the restriction slice's Bendville.

use crate::city::model::City;

#[test]
fn a_street_s_shape_and_where_the_layout_lies_can_be_read_without_drawing_the_city() {
    let city = City::from_network(&crate::restriction::fixtures::bent_network(), "Bendville");
    assert_eq!(city.street_shape(1), Some(city.view(0).edges[0].shape_mm.clone()));
    assert_eq!(city.street_shape(99), None);
    assert_eq!(city.origin_m(), city.view(0).origin_m);
    assert_eq!(City::new().origin_m(), None, "the sample city lies nowhere");
}
