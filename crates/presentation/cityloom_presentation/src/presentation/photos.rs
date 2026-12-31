//! A step's photos, as far as they are decided without a browser: how one is made small enough (`cityloom_util_ports_model::photo_plan`,
//! which the browser's picker follows) and what it is called.

/// A new photo's id, `p-` and 12 hexadecimal digits of `random` (`Storage::random_hex`); None where it has fewer.
pub fn photo_id(random: &str) -> Option<String> {
    random.get(..12).map(|hex| format!("p-{hex}"))
}
