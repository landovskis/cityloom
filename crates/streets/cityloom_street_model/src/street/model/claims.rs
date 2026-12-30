//! What a street can claim, Before (the street as imported) against After (its design): the speed limit, the raised
//! elements, the space for each way of getting about (in metres and as a share of the width), and trees and planting.
//! Data only (`cityloom_util_design_model::claims::Claim`), in the fixed order of `ClaimKind`; a claim whose value did not change is not
//! offered. The views of both are the editors' (`Editor::view`), as the report reads them.

use crate::street::model::transit_claims::{bus_lane, bus_stops};
use crate::street::model::{CalmingKind, CalmingKindExt, GreenKind, SegView, Street, View};
use cityloom_util_design_model::claims::{CheckRead, Claim, ClaimKey, ClaimKind, judged, listed};
use cityloom_util_design_model::place_facts::StreetPlaceFacts;
use cityloom_util_text_model::catalogue::{KINDS, Mode};
use cityloom_util_text_model::said::{Arg, Said};

/// The raised elements in the order a claim lists them.
const RAISED: [CalmingKind; 4] = [CalmingKind::Table, CalmingKind::Crossing, CalmingKind::Chicane, CalmingKind::ModalFilter];

/// The claims of a street whose Before is `before` (its view and street) and whose After is `after`. `transit` is what
/// is known of its buses; with none, no transit claim is offered.
pub fn claims(before: &View, before_street: &Street, after: &View, after_street: &Street, transit: Option<&StreetPlaceFacts>) -> Vec<Claim> {
    let checks: Vec<CheckRead> = after.checks.iter().map(|c| (c.id, c.ok, c.profile_figures.as_slice())).collect();
    let claim = |kind: ClaimKind, said: Said, rules: Vec<&'static str>| judged(ClaimKey::of(kind), said, rules, &checks);
    let mut out = Vec::new();
    out.extend(transit.and_then(|facts| bus_lane(before_street, after_street, facts)));
    out.extend(transit.and_then(|facts| bus_stops(after_street, facts)));
    // the street's own limit: a stretch's own is no claim of the whole street
    if before.street_speed_kmh != after.street_speed_kmh {
        let said = Said::new("claim-speed").with("before", speed(before.street_speed_kmh)).with("after", speed(after.street_speed_kmh));
        out.push(claim(ClaimKind::Speed, said, Vec::new()));
    }
    let changed: Vec<Said> = RAISED
        .iter()
        .filter_map(|&kind| {
            let (b, a) = (raised(before_street, kind), raised(after_street, kind));
            (b != a).then(|| Said::new("claim-raised-kind").with("kind", Arg::Msg(kind.name_key())).with("before", Arg::Num(b)).with("after", Arg::Num(a)))
        })
        .collect();
    if let Some(changes) = listed(changed) {
        out.push(claim(ClaimKind::Raised, Said::new("claim-raised").with("changes", Arg::Said(Box::new(changes))), vec!["calming-length"]));
    }
    let space = |kind: ClaimKind, mode: &'static str, measure: &dyn Fn(&View) -> i32| {
        let (b, a) = (measure(before), measure(after));
        (b != a).then(|| {
            let said = Said::new("claim-space")
                .with("mode", Arg::Msg(mode))
                .with("before", Arg::Length(b))
                .with("before_pct", Arg::Num(pct(b, before.total_mm)))
                .with("after", Arg::Length(a))
                .with("after_pct", Arg::Num(pct(a, after.total_mm)));
            claim(kind, said, Vec::new())
        })
    };
    out.extend(space(ClaimKind::Walking, "claim-mode-walking", &|v| share_mm(v, Mode::Foot)));
    out.extend(space(ClaimKind::Cycling, "claim-mode-cycling", &|v| share_mm(v, Mode::Bike)));
    let (trees, planted) = ((planting(before_street).0, planting(after_street).0), (planting(before_street).1, planting(after_street).1));
    if trees.0 != trees.1 || planted.0 != planted.1 {
        let said = Said::new("claim-planting")
            .with("before_trees", Arg::Num(trees.0))
            .with("after_trees", Arg::Num(trees.1))
            .with("before", Arg::Length(planted.0))
            .with("after", Arg::Length(planted.1));
        out.push(claim(ClaimKind::Planting, said, Vec::new()));
    }
    out.extend(space(ClaimKind::Transit, "claim-mode-transit", &|v| share_mm(v, Mode::Transit)));
    out.extend(space(ClaimKind::Driving, "claim-mode-driving", &|v| share_mm(v, Mode::Vehicle) - parking_mm(&v.segments)));
    out.extend(space(ClaimKind::Parking, "claim-mode-parking", &|v| parking_mm(&v.segments)));
    out
}

/// A speed limit as a claim says it: its km/h, or no limit.
fn speed(kmh: Option<u16>) -> Arg {
    Arg::Said(Box::new(match kmh {
        Some(k) => Said::new("st-speed-kmh").with("kmh", Arg::Num(i64::from(k))),
        None => Said::new("claim-no-limit"),
    }))
}

/// The width a mode has, as the width table gives it.
fn share_mm(v: &View, mode: Mode) -> i32 {
    v.outcomes.share.iter().find(|s| s.mode == mode).map_or(0, |s| s.mm)
}

/// The width of the parking and loading lanes at the time of day the view is drawn at, as the width table measures
/// every mode then: a piece that is another lane at that time is that lane.
fn parking_mm(segments: &[SegView]) -> i32 {
    segments.iter().filter(|s| matches!(KINDS[s.kind].id, "parking" | "loading")).map(|s| s.width_mm).sum()
}

/// `mm` as a whole percentage of `total_mm`, rounded as the width table rounds it.
fn pct(mm: i32, total_mm: i32) -> i64 {
    (f64::from(mm) * 100.0 / f64::from(total_mm.max(1))).round() as i64
}

/// How many raised elements of `kind` the street has.
fn raised(street: &Street, kind: CalmingKind) -> i64 {
    street.calming.iter().filter(|c| c.kind == kind).count() as i64
}

/// The street's trees, counted, and the length planted otherwise (beds, rain gardens, bioswales).
fn planting(street: &Street) -> (i64, i32) {
    let trees = street.green.iter().filter(|g| g.kind == GreenKind::Tree).count() as i64;
    (trees, street.green.iter().filter(|g| g.kind != GreenKind::Tree).map(|g| g.length_mm).sum())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::model::{Calming, Editor, Green, StreetExt};
    use cityloom_util_text_model::catalogue::{REGIONS, Side, kind_index};
    use cityloom_util_text_model::word_testing::{en, fr};

    fn view(today: &Street, now: &Street) -> View {
        let region = REGIONS.iter().position(|r| r.drive_side == Side::Right).unwrap_or(0);
        Editor::from_street(today, now, region).view()
    }

    /// The claims of `after` against Sample Street 1 as Before.
    fn claims_of(after: &Street) -> Vec<Claim> {
        let before = Street::sample(0, Side::Right);
        claims(&view(&before, &before), &before, &view(&before, after), after, None)
    }

    fn kinds(claims: &[Claim]) -> Vec<ClaimKind> {
        claims.iter().map(|c| c.key.kind).collect()
    }

    fn said(claims: &[Claim], kind: ClaimKind) -> Said {
        claims.iter().find(|c| c.key.kind == kind).unwrap_or_else(|| panic!("no {kind:?} claim in {:?}", kinds(claims))).said.clone()
    }

    fn piece(s: &mut Street, id: &str) -> usize {
        s.segments.iter().position(|p| p.kind == kind_index(id).unwrap()).unwrap()
    }

    fn raised(kind: CalmingKind, from_mm: i32) -> Calming {
        Calming { from_mm, length_mm: kind.default_mm(), kind, first: None }
    }

    fn tree(from_mm: i32) -> Green {
        Green { kind: GreenKind::Tree, from_mm, length_mm: 1_000, offset_mm: 1_000, width_mm: 1_000, size: None }
    }

    /// Sample Street 1 with its first sidewalk a metre wider and its first parking lane a metre narrower.
    fn wider_sidewalk() -> Street {
        let mut s = Street::sample(0, Side::Right);
        let walk = piece(&mut s, "sidewalk");
        s.segments[walk].width_mm += 1_000;
        let park = piece(&mut s, "parking");
        s.segments[park].width_mm -= 1_000;
        s
    }

    #[test]
    fn an_unchanged_street_offers_no_claims() {
        assert!(claims_of(&Street::sample(0, Side::Right)).is_empty());
    }

    #[test]
    fn a_widened_sidewalk_offers_walking_and_parking_space() {
        let c = claims_of(&wider_sidewalk());
        assert_eq!(kinds(&c), [ClaimKind::Walking, ClaimKind::Parking]);
        assert_eq!(en(&said(&c, ClaimKind::Walking)), "Space for walking: 6.6 m (37 %) before, 7.6 m (42 %) after.");
        assert_eq!(en(&said(&c, ClaimKind::Parking)), "Space for parking: 4.8 m (27 %) before, 3.8 m (21 %) after.");
        assert!(c.iter().all(|c| c.key.arm.is_none()));
    }

    #[test]
    fn claims_come_in_the_fixed_order() {
        let mut s = wider_sidewalk();
        s.speed = crate::street::model::Speed::Kmh(30);
        s.calming.push(raised(CalmingKind::Crossing, 10_000));
        s.green.push(tree(20_000));
        let c = claims_of(&s);
        assert_eq!(kinds(&c), [ClaimKind::Speed, ClaimKind::Raised, ClaimKind::Walking, ClaimKind::Planting, ClaimKind::Parking]);
    }

    #[test]
    fn no_limit_is_said_as_no_limit() {
        let mut before = Street::sample(0, Side::Right);
        before.speed = crate::street::model::Speed::NotSet;
        let mut after = before.clone();
        after.speed = crate::street::model::Speed::Kmh(30);
        let c = claims(&view(&before, &before), &before, &view(&before, &after), &after, None);
        assert_eq!(en(&said(&c, ClaimKind::Speed)), "Speed limit goes from no limit to 30 km/h.");
        let back = claims(&view(&after, &after), &after, &view(&after, &before), &before, None);
        assert_eq!(en(&said(&back, ClaimKind::Speed)), "Speed limit goes from 30 km/h to no limit.");
    }

    #[test]
    fn parking_is_not_counted_as_driving() {
        let mut s = Street::sample(0, Side::Right);
        let park = piece(&mut s, "parking");
        s.segments.remove(park);
        let c = claims_of(&s);
        assert!(kinds(&c).contains(&ClaimKind::Parking));
        assert!(!kinds(&c).contains(&ClaimKind::Driving), "no lane of travel changed: {:?}", kinds(&c));
    }

    #[test]
    fn a_lane_that_changes_with_the_clock_is_measured_as_what_it_is_at_noon() {
        let mut s = Street::sample(0, Side::Right);
        let park = piece(&mut s, "parking");
        let travel = kind_index("travel").unwrap();
        // A window over the noon the views are drawn at: then the piece is a lane of travel.
        s.segments[park].variants.push(crate::street::model::Variant {
            kind: travel,
            material: KINDS[travel].materials[0],
            direction: Some(0),
            from_min: 11 * 60,
            to_min: 14 * 60,
            days: None,
        });
        let c = claims_of(&s);
        assert_eq!(kinds(&c), [ClaimKind::Driving, ClaimKind::Parking], "measured at noon, as the width table measures every mode");
    }

    #[test]
    fn a_parking_lane_that_is_a_bus_lane_at_noon_takes_nothing_from_driving() {
        let mut s = Street::sample(0, Side::Right);
        let park = piece(&mut s, "parking");
        let bus = kind_index("bus").unwrap();
        s.segments[park].variants.push(crate::street::model::Variant {
            kind: bus,
            material: KINDS[bus].materials[0],
            direction: Some(0),
            from_min: 11 * 60,
            to_min: 14 * 60,
            days: None,
        });
        let c = claims_of(&s);
        assert!(!kinds(&c).contains(&ClaimKind::Driving), "no lane of travel changed: {:?}", kinds(&c));
        assert!(kinds(&c).contains(&ClaimKind::Transit) && kinds(&c).contains(&ClaimKind::Parking), "at noon it is a bus lane, not parking: {:?}", kinds(&c));
    }

    #[test]
    fn a_narrower_lane_of_travel_is_driving_space() {
        let mut s = Street::sample(0, Side::Right);
        let lane = piece(&mut s, "travel");
        s.segments[lane].width_mm -= 300;
        let walk = piece(&mut s, "sidewalk");
        s.segments[walk].width_mm += 300;
        let c = claims_of(&s);
        assert_eq!(kinds(&c), [ClaimKind::Walking, ClaimKind::Driving]);
        assert_eq!(en(&said(&c, ClaimKind::Driving)), "Space for driving: 6.6 m (37 %) before, 6.3 m (35 %) after.");
    }

    #[test]
    fn a_bike_lane_and_a_bus_lane_are_cycling_and_transit_space() {
        let mut s = Street::sample(0, Side::Right);
        let park = piece(&mut s, "parking");
        s.segments[park].kind = kind_index("bike").unwrap();
        let lane = piece(&mut s, "travel");
        s.segments[lane].kind = kind_index("bus").unwrap();
        let c = claims_of(&s);
        assert_eq!(kinds(&c), [ClaimKind::Cycling, ClaimKind::Transit, ClaimKind::Driving, ClaimKind::Parking]);
        assert_eq!(en(&said(&c, ClaimKind::Cycling)), "Space for cycling: 0.0 m (0 %) before, 2.4 m (13 %) after.");
        assert_eq!(en(&said(&c, ClaimKind::Transit)), "Space for transit: 0.0 m (0 %) before, 3.3 m (18 %) after.");
        assert_eq!(en(&said(&c, ClaimKind::Driving)), "Space for driving: 6.6 m (37 %) before, 3.3 m (18 %) after.", "two travel lanes, then one");
    }

    #[test]
    fn lengths_follow_the_units_chosen() {
        let c = claims_of(&wider_sidewalk());
        let i18n = cityloom_util_text_model::word_testing::i18n_for(cityloom_util_text_model::i18n::Locale::En);
        let feet = cityloom_util_text_model::said::say_now(&i18n, cityloom_util_text_model::units::Units::Feet, &said(&c, ClaimKind::Walking));
        assert_eq!(feet, "Space for walking: 21.7 ft (37 %) before, 24.9 ft (42 %) after.");
    }

    #[test]
    fn raised_lists_each_kind_that_changed() {
        let mut s = Street::sample(0, Side::Right);
        s.calming.push(raised(CalmingKind::Crossing, 10_000));
        s.calming.push(raised(CalmingKind::Chicane, 30_000));
        let c = claims_of(&s);
        assert_eq!(kinds(&c), [ClaimKind::Raised]);
        assert_eq!(en(&said(&c, ClaimKind::Raised)), "Raised elements: Raised crossing: 0 before, 1 after; Chicane: 0 before, 1 after.");
        assert_eq!(c[0].rules, ["calming-length"]);
    }

    #[test]
    fn trees_and_planting_are_one_claim() {
        let mut s = Street::sample(0, Side::Right);
        s.green.push(tree(10_000));
        s.green.push(tree(20_000));
        s.green.push(Green { kind: GreenKind::Bed, from_mm: 30_000, length_mm: 4_000, offset_mm: 1_000, width_mm: 1_000, size: None });
        let c = claims_of(&s);
        assert_eq!(kinds(&c), [ClaimKind::Planting]);
        assert_eq!(en(&said(&c, ClaimKind::Planting)), "Trees: 0 before, 2 after; planting: 0.0 m before, 4.0 m after.");
    }

    #[test]
    fn fr_words_follow_oqlf() {
        let c = claims_of(&wider_sidewalk());
        assert_eq!(fr(&said(&c, ClaimKind::Walking)), "Espace pour la marche\u{a0}: 6,6\u{a0}m (37\u{a0}%) avant, 7,6\u{a0}m (42\u{a0}%) après.");
    }
}
