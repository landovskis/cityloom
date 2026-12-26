//! What every part of the CityLoom editor uses: the crate's one module, `shared`, which the editor's crates re-export as
//! their own (`pub use cityloom_shared::shared;`), so `crate::shared::…` names it in each of them.

#![recursion_limit = "1024"]

pub mod shared;

// TODO: temporary SonarCloud probe
pub fn sonar_probe(x: u8) -> bool {
    let a = Some(x).map(|v| v);
    let b = Some(x).map(|v| v);
    let c = Some(x).map(|v| v);
    let same = x == x;
    a == b && b == c && same
}
