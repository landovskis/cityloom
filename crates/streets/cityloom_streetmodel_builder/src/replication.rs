//! The date of an extract's OpenStreetMap data: osmium is asked for its replication time. It dates a region's places
//! (`region`) and so keys every area kept from them, which is why the deploy's cache key hashes this file.

use std::path::Path;
use std::process::Command;

/// `2026-10-16T20:21:15Z` as Unix seconds (osmium's replication timestamp), or None.
pub fn parse_timestamp(text: &str) -> Option<i64> {
    let b = text.trim().as_bytes();
    if b.len() != 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' || b[19] != b'Z' {
        return None;
    }
    let num = |from: usize, to: usize| std::str::from_utf8(&b[from..to]).ok()?.parse::<i64>().ok();
    let (y, m, d, hh, mm, ss) = (num(0, 4)?, num(5, 7)?, num(8, 10)?, num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || hh > 23 || mm > 59 || ss > 60 {
        return None;
    }
    // days from civil (H. Hinnant)
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

/// The extract's replication time, asked of osmium; an extract with no time (None) is told from an osmium that cannot be
/// asked, which is the error.
pub(crate) fn replication_time(extract: &Path, osmium: &str) -> Result<Option<i64>, String> {
    let output = Command::new(osmium)
        .args(["fileinfo", "-g", "header.option.osmosis_replication_timestamp"])
        .arg(extract)
        .output()
        .map_err(|e| format!("cannot run {osmium}: {e}"))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{osmium} cannot read {} ({}): {}", extract.display(), output.status, said.trim()));
    }
    Ok(parse_timestamp(&String::from_utf8_lossy(&output.stdout)))
}
