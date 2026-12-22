//! What a junction can claim, Before (the junction as imported) against After (its design): the length of each
//! crossing, the longest walk without a refuge, the crossings added, the corners tightened and the control. Data only
//! (`shared::claims::Claim`), in the fixed order of `ClaimKind`; a claim whose value did not change is not offered.
//! Before's arms are its own, numbered by the junction made from the city, so an arm of After is paired with the one
//! of Before that carries the same street (`ArmView.edge`), or the same uid on a junction that is no city's.

use crate::junction::model::control_key;
use crate::junction::model::read_model::{ArmView, CornerView, JView};
use crate::shared::claims::{CheckRead, Claim, ClaimKey, ClaimKind, judged};
use crate::shared::said::{Arg, Said};

/// The claims of a junction whose Before is `before` and whose After is `after`.
pub fn claims(before: &JView, after: &JView) -> Vec<Claim> {
    let checks: Vec<CheckRead> = after.checks.iter().map(|c| (c.id, c.ok, c.profile_figures.as_slice())).collect();
    let claim = |kind: ClaimKind, arm: Option<u32>, said: Said, rules: Vec<&'static str>| judged(ClaimKey { kind, arm }, said, rules, &checks);
    let partner = |a: &ArmView| before.arms.iter().find(|b| paired(b, a));
    let mut out = Vec::new();
    for a in &after.arms {
        let (Some(b), Some(ac)) = (partner(a), a.crossing.as_ref()) else { continue };
        let Some(bc) = b.crossing.as_ref() else { continue };
        if bc.distance_mm != ac.distance_mm {
            let said = Said::new("claim-crossing")
                .with("arm", Arg::Said(Box::new(a.label.clone())))
                .with("before", Arg::Length(bc.distance_mm))
                .with("after", Arg::Length(ac.distance_mm));
            out.push(claim(ClaimKind::Crossing, Some(a.uid), said, vec!["crossing"]));
        }
    }
    if let (Some(b), Some(a)) = (longest_stage(before), longest_stage(after))
        && b != a
    {
        let said = Said::new("claim-longest-stage").with("before", Arg::Length(b)).with("after", Arg::Length(a));
        out.push(claim(ClaimKind::LongestStage, None, said, vec!["crossing"]));
    }
    let added = after.arms.iter().filter(|a| a.crossing.is_some() && partner(a).is_none_or(|b| b.crossing.is_none())).count();
    if added > 0 {
        out.push(claim(ClaimKind::CrossingsAdded, None, Said::new("claim-crossings-added").with("count", Arg::Num(added as i64)), Vec::new()));
    }
    let tightened = after
        .arms
        .iter()
        .filter_map(|a| Some((corner_of(before, partner(a)?.uid)?, corner_of(after, a.uid)?)))
        .filter(|(b, a)| a.radius_mm < b.radius_mm)
        .count();
    if tightened > 0 {
        // No check judges a corner's turning speed against a source yet, so the claim rests on no rule.
        let said = Said::new("claim-corners")
            .with("count", Arg::Num(tightened as i64))
            .with("before", fastest(&before.corners))
            .with("after", fastest(&after.corners));
        out.push(claim(ClaimKind::Corners, None, said, Vec::new()));
    }
    if before.control_index != after.control_index {
        let said =
            Said::new("claim-control").with("before", Arg::Msg(control_key(before.control_index))).with("after", Arg::Msg(control_key(after.control_index)));
        out.push(claim(ClaimKind::Control, None, said, Vec::new()));
    }
    out
}

/// Whether arm `b` of Before is arm `a` of After: the same street, or the same uid on a junction that is no city's.
fn paired(b: &ArmView, a: &ArmView) -> bool {
    if a.edge != 0 || b.edge != 0 { a.edge == b.edge } else { a.uid == b.uid }
}

/// The corner of `view` clockwise of arm `uid`.
fn corner_of(view: &JView, uid: u32) -> Option<&CornerView> {
    view.corners.iter().find(|c| c.uid == uid)
}

/// The longest walk without a refuge over the junction's crossings, if it has any.
fn longest_stage(view: &JView) -> Option<i32> {
    view.arms.iter().filter_map(|a| a.crossing.as_ref().map(|c| c.stage_mm)).max()
}

/// The fastest turn at any corner, in whole km/h.
fn fastest(corners: &[CornerView]) -> Arg {
    let kmh = corners.iter().map(|c| c.speed_kmh).fold(0.0_f64, f64::max).round() as i64;
    Arg::Said(Box::new(Said::new("st-speed-kmh").with("kmh", Arg::Num(kmh))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junction::model::Junction;
    use crate::shared::testing::{en, fr};

    fn arm_of(j: &Junction, bearing: i32) -> u32 {
        j.current().arms.iter().find(|a| a.bearing == bearing).unwrap().uid
    }

    fn kinds(claims: &[Claim]) -> Vec<ClaimKind> {
        claims.iter().map(|c| c.key.kind).collect()
    }

    fn said(claims: &[Claim], kind: ClaimKind) -> Said {
        claims.iter().find(|c| c.key.kind == kind).unwrap_or_else(|| panic!("no {kind:?} claim in {:?}", kinds(claims))).said.clone()
    }

    /// The claims of sample `n` once `edit` is made to it.
    fn after(n: usize, edit: impl FnOnce(&mut Junction)) -> Vec<Claim> {
        let before = Junction::new(n);
        let mut j = Junction::new(n);
        edit(&mut j);
        claims(&before.view(), &j.view())
    }

    #[test]
    fn an_unchanged_junction_offers_no_claims() {
        let j = Junction::new(0);
        assert!(claims(&j.view(), &j.view()).is_empty());
    }

    #[test]
    fn a_bulb_shortens_its_crossing() {
        let mut arm = 0;
        let c = after(0, |j| {
            arm = arm_of(j, 90); // Sample Street 1, road 11.4 m
            assert!(j.set_bulb(arm, 0, true));
        });
        assert_eq!(kinds(&c), [ClaimKind::Crossing], "the street across keeps its 11.4 m, still the longest walk");
        assert_eq!(c[0].key.arm, Some(arm));
        assert_eq!(c[0].rules, ["crossing"]);
        assert!(en(&c[0].said).ends_with(": 11.4 m before, 9.0 m after."), "{}", en(&c[0].said));
        assert!(en(&c[0].said).starts_with("Crossing "), "{}", en(&c[0].said));
    }

    #[test]
    fn an_island_taken_out_lengthens_the_longest_walk() {
        let c = after(0, |j| {
            let (n, s) = (arm_of(j, 0), arm_of(j, 180));
            assert!(j.set_island(n, false) && j.set_island(s, false));
        });
        assert!(kinds(&c).contains(&ClaimKind::LongestStage), "{:?}", kinds(&c));
        assert_eq!(en(&said(&c, ClaimKind::LongestStage)), "Longest walk without a refuge: 11.4 m before, 20.0 m after.");
        assert!(!kinds(&c).contains(&ClaimKind::Crossing), "an island changes the stages, not the curb-to-curb length");
    }

    #[test]
    fn a_new_crossing_is_counted_not_measured() {
        let mut before = Junction::new(0);
        let arm = arm_of(&before, 90);
        assert!(before.set_crossing(arm, false));
        let mut j = before.clone();
        assert!(j.set_crossing(arm, true));
        let c = claims(&before.view(), &j.view());
        assert_eq!(kinds(&c), [ClaimKind::CrossingsAdded]);
        assert_eq!(en(&c[0].said), "One crossing added.");
        assert_eq!(fr(&c[0].said), "Une traversée ajoutée.");
    }

    #[test]
    fn tightened_corners_and_their_fastest_turn() {
        let c = after(0, |j| {
            let uids: Vec<u32> = j.current().arms.iter().map(|a| a.uid).collect();
            for uid in uids {
                assert!(j.set_corner(uid, 3_000));
            }
        });
        assert_eq!(kinds(&c), [ClaimKind::Corners]);
        assert_eq!(en(&c[0].said), "4 corners tightened: fastest turn 15 km/h before, 11 km/h after.");
        assert!(c[0].rules.is_empty(), "no rule judges a turn against a source");
    }

    #[test]
    fn a_new_control_is_claimed() {
        let c = after(1, |j| assert!(j.set_control(crate::junction::model::ALL_WAY_STOP)));
        assert_eq!(kinds(&c), [ClaimKind::Control]);
        assert_eq!(en(&c[0].said), "Control: Side streets stop before, All-way stop after.");
        assert_eq!(fr(&c[0].said), "Contrôle\u{a0}: Arrêt sur les rues secondaires avant, Arrêt toutes directions après.");
    }

    #[test]
    fn a_signal_and_a_roundabout_are_claimed() {
        use crate::junction::model::{ROUNDABOUT, SIGNAL};
        let c = after(1, |j| assert!(j.set_control(SIGNAL)));
        assert_eq!(en(&said(&c, ClaimKind::Control)), "Control: Side streets stop before, Traffic signal after.");
        let c = after(1, |j| assert!(j.set_control(ROUNDABOUT)));
        assert_eq!(en(&said(&c, ClaimKind::Control)), "Control: Side streets stop before, Roundabout after.");
        assert_eq!(fr(&said(&c, ClaimKind::Control)), "Contrôle\u{a0}: Arrêt sur les rues secondaires avant, Carrefour giratoire après.");
    }

    #[test]
    fn arms_are_paired_by_their_street_not_their_uid() {
        let before = Junction::new(0);
        let mut j = Junction::new(0);
        let arm = arm_of(&j, 90);
        assert!(j.set_bulb(arm, 0, true));
        let (mut b, mut a) = (before.view(), j.view());
        for (i, x) in b.arms.iter_mut().enumerate() {
            x.edge = 100 + i as u32;
        }
        for (i, x) in a.arms.iter_mut().enumerate() {
            x.edge = 100 + i as u32;
            x.uid += 50;
        }
        for x in &mut a.corners {
            x.uid += 50;
        }
        let c = claims(&b, &a);
        assert_eq!(kinds(&c), [ClaimKind::Crossing]);
        assert_eq!(c[0].key.arm, Some(arm + 50), "the key holds the design's arm");
    }

    #[test]
    fn claims_come_in_the_fixed_order() {
        let c = after(0, |j| {
            let (e, n, s) = (arm_of(j, 90), arm_of(j, 0), arm_of(j, 180));
            assert!(j.set_bulb(e, 0, true));
            assert!(j.set_island(n, false) && j.set_island(s, false));
            assert!(j.set_corner(e, 3_000));
            assert!(j.set_control(crate::junction::model::ALL_WAY_STOP));
        });
        assert_eq!(kinds(&c), [ClaimKind::Crossing, ClaimKind::LongestStage, ClaimKind::Corners, ClaimKind::Control]);
    }
}
