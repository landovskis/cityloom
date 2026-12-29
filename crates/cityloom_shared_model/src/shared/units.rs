//! Lengths as the resident reads them: metres or feet, to one decimal.

use crate::shared::i18n::Locale;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Units {
    #[default]
    Metres,
    Feet,
}

const MM_PER_FOOT: f64 = 304.8;
const MM2_PER_SQUARE_FOOT: f64 = MM_PER_FOOT * MM_PER_FOOT;

impl Units {
    /// `"ft"` is feet; anything else is metres.
    pub fn parse(word: &str) -> Units {
        if word == "ft" { Units::Feet } else { Units::Metres }
    }

    pub fn word(self) -> &'static str {
        match self {
            Units::Metres => "m",
            Units::Feet => "ft",
        }
    }

    /// A length in millimetres without its unit, to a tenth: 11.4 (11,4 in French).
    pub fn number_in(self, mm: i32, locale: Locale) -> String {
        let text = match self {
            Units::Metres => {
                // Whole tenths of a metre, a tie going away from zero.
                let tenths = (mm.unsigned_abs() + 50) / 100;
                let sign = if mm < 0 && tenths > 0 { "-" } else { "" };
                format!("{sign}{}.{}", tenths / 10, tenths % 10)
            }
            Units::Feet => {
                let text = format!("{:.1}", mm as f64 / MM_PER_FOOT);
                // A negative length under a twentieth of a foot reads zero, and zero has no sign.
                if text == "-0.0" { "0.0".to_string() } else { text }
            }
        };
        mark(text, locale)
    }

    pub fn number(self, mm: i32) -> String {
        self.number_in(mm, Locale::En)
    }

    /// A length in millimetres to `places` decimals, for a field to hold.
    pub fn fixed_in(self, mm: i32, places: usize, locale: Locale) -> String {
        let per = match self {
            Units::Metres => 1000.0,
            Units::Feet => MM_PER_FOOT,
        };
        mark(format!("{:.*}", places, mm as f64 / per), locale)
    }

    pub fn fixed(self, mm: i32, places: usize) -> String {
        self.fixed_in(mm, places, Locale::En)
    }

    /// Whole millimetres for a number typed in these units.
    pub fn mm(self, typed: f64) -> i32 {
        let per = match self {
            Units::Metres => 1000.0,
            Units::Feet => MM_PER_FOOT,
        };
        (typed * per).round() as i32
    }

    /// A length as a street shows it: to a tenth of a metre, or to a hundredth
    /// when it is not a whole tenth; feet to a tenth, or, for a length that is
    /// not zero but would read zero to a tenth, to a hundredth, or a thousandth
    /// when the hundredth would read zero too.
    pub fn fine_in(self, mm: i32, locale: Locale) -> String {
        match self {
            Units::Metres if mm % 100 != 0 => self.fixed_in(mm, 2, locale),
            Units::Feet if mm != 0 && reads_zero(mm, 1) => {
                let places = if reads_zero(mm, 2) { 3 } else { 2 };
                self.fixed_in(mm, places, locale)
            }
            _ => self.number_in(mm, locale),
        }
    }

    pub fn fine(self, mm: i32) -> String {
        self.fine_in(mm, Locale::En)
    }

    /// A street length with its unit: 3.3 m.
    pub fn length_fine_in(self, mm: i32, locale: Locale) -> String {
        format!("{}{}{}", self.fine_in(mm, locale), unit_gap(locale), self.word())
    }

    pub fn length_fine(self, mm: i32) -> String {
        self.length_fine_in(mm, Locale::En)
    }

    /// A change in length with its sign, `+1.2` or `\u{2212}1.2`, and `0` for none.
    pub fn signed_in(self, mm: i32, locale: Locale) -> String {
        match mm {
            0 => "0".to_string(),
            _ => format!("{}{}", if mm > 0 { "+" } else { "\u{2212}" }, self.fine_in(mm.abs(), locale)),
        }
    }

    pub fn signed(self, mm: i32) -> String {
        self.signed_in(mm, Locale::En)
    }

    /// The step a typed width is rounded to, fine enough for what the width field shows (two places): 10 mm in
    /// metres, the whole millimetre in feet.
    pub fn width_snap_mm(self) -> i32 {
        match self {
            Units::Metres => 10,
            Units::Feet => 1,
        }
    }

    /// How far a width nudge moves a piece: a tenth of a metre, or about a foot.
    pub fn step_mm(self) -> i32 {
        match self {
            Units::Metres => 100,
            Units::Feet => 305,
        }
    }

    /// A length with its unit: 11.4 m (11,4 m, with a no-break space, in French).
    pub fn length_in(self, mm: i32, locale: Locale) -> String {
        format!("{}{}{}", self.number_in(mm, locale), unit_gap(locale), self.word())
    }

    pub fn length(self, mm: i32) -> String {
        self.length_in(mm, Locale::En)
    }

    /// A length with its unit, to the whole unit, as a scale bar marks it: 20 m, 66 ft.
    pub fn length_whole_in(self, mm: i32, locale: Locale) -> String {
        format!("{}{}{}", self.fixed_in(mm, 0, locale), unit_gap(locale), self.word())
    }

    /// The unit an area is written in: `m²` or `ft²`.
    pub fn area_word(self) -> &'static str {
        match self {
            Units::Metres => "m²",
            Units::Feet => "ft²",
        }
    }

    /// Square millimetres in one square unit.
    fn mm2_per(self) -> f64 {
        match self {
            Units::Metres => 1_000_000.0,
            Units::Feet => MM2_PER_SQUARE_FOOT,
        }
    }

    /// An area in square millimetres with its unit: square metres to two decimals, square feet to one (2,25 m², with a
    /// no-break space, in French).
    pub fn area_in(self, mm2: i64, locale: Locale) -> String {
        let places = match self {
            Units::Metres => 2,
            Units::Feet => 1,
        };
        format!("{}{}{}", self.area_fixed_in(mm2, places, locale), unit_gap(locale), self.area_word())
    }

    /// An area in square millimetres to `places` decimals, without its unit, for a field to hold.
    pub fn area_fixed_in(self, mm2: i64, places: usize, locale: Locale) -> String {
        mark(format!("{:.*}", places, mm2 as f64 / self.mm2_per()), locale)
    }
}

// Whether a length in feet reads zero to `places` decimals.
fn reads_zero(mm: i32, places: i32) -> bool {
    (mm as f64 / MM_PER_FOOT * 10f64.powi(places)).round() == 0.0
}

/// The decimal mark of the language, given a number written with a point.
fn mark(text: String, locale: Locale) -> String {
    if locale == Locale::FrCa { text.replace('.', ",") } else { text }
}

/// What sits between a number and its unit.
fn unit_gap(locale: Locale) -> char {
    if locale == Locale::FrCa { '\u{a0}' } else { ' ' }
}

/// A whole number with its thousands set apart: a comma in English, a no-break space in French.
pub fn group_thousands(n: i64, locale: Locale) -> String {
    let digits = n.unsigned_abs().to_string();
    let gap = if locale == Locale::FrCa { '\u{a0}' } else { ',' };
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(gap);
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// A number as typed, with a comma or a point for the decimal mark and spaces
/// (ordinary or no-break) between thousands.
pub fn parse_number(text: &str) -> Option<f64> {
    let cleaned: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.chars().filter(|c| matches!(c, ',' | '.')).count() > 1 {
        return None;
    }
    cleaned.replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

/// A length typed in the page's units, as `45`, `4,5` or `4,5 m` (the unit word may follow), in millimetres; None
/// when it is not a number.
pub fn parse_length_mm(typed: &str, units: Units) -> Option<i32> {
    let typed = typed.trim();
    let word = units.word();
    let number = match typed.len().checked_sub(word.len()) {
        Some(at) if typed.is_char_boundary(at) && typed[at..].eq_ignore_ascii_case(word) => &typed[..at],
        _ => typed,
    };
    parse_number(number).map(|v| units.mm(v))
}

/// An area typed in the page's units, as `3`, `2,25` or `2,25 m²` (the unit word may follow), in square millimetres;
/// None when it is not a number.
pub fn parse_area_mm2(typed: &str, units: Units) -> Option<i64> {
    let typed = typed.trim();
    let number = typed.strip_suffix(units.area_word()).unwrap_or(typed);
    parse_number(number).map(|v| (v * units.mm2_per()).round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_length_is_read_in_the_pages_units_with_or_without_the_unit_word() {
        assert_eq!(parse_length_mm("45", Units::Metres), Some(45_000));
        assert_eq!(parse_length_mm("4,5 m", Units::Metres), Some(4_500));
        assert_eq!(parse_length_mm(" 4.5M ", Units::Metres), Some(4_500));
        assert_eq!(parse_length_mm("10 ft", Units::Feet), Some(3_048));
        assert_eq!(parse_length_mm("abc", Units::Metres), None);
        assert_eq!(parse_length_mm("m", Units::Metres), None);
        assert_eq!(parse_length_mm("", Units::Metres), None);
        assert_eq!(parse_length_mm("é", Units::Feet), None, "a multi-byte character cannot split the word");
    }

    #[test]
    fn french_writes_a_decimal_comma_and_a_space_before_the_unit() {
        assert_eq!(Units::Metres.length_in(11_400, Locale::FrCa), "11,4\u{a0}m");
        assert_eq!(Units::Metres.length_fine_in(3_250, Locale::FrCa), "3,25\u{a0}m");
        assert_eq!(Units::Feet.length_in(3_048, Locale::FrCa), "10,0\u{a0}ft");
        assert_eq!(Units::Metres.length_in(11_400, Locale::En), "11.4 m");
        assert_eq!(Units::Metres.length_whole_in(20_000, Locale::FrCa), "20\u{a0}m");
        assert_eq!(Units::Feet.length_whole_in(20_000, Locale::En), "66 ft");
    }

    #[test]
    fn signed_lengths_use_the_locale_too() {
        assert_eq!(Units::Metres.signed_in(1_200, Locale::FrCa), "+1,2");
        assert_eq!(Units::Metres.signed_in(-1_200, Locale::FrCa), "\u{2212}1,2");
        assert_eq!(Units::Metres.signed_in(0, Locale::FrCa), "0");
    }

    #[test]
    fn numbers_and_field_text_use_the_locale() {
        assert_eq!(Units::Metres.number_in(11_400, Locale::FrCa), "11,4");
        assert_eq!(Units::Metres.fine_in(2_750, Locale::FrCa), "2,75");
        assert_eq!(Units::Metres.fixed_in(3_300, 2, Locale::FrCa), "3,30");
        assert_eq!(Units::Metres.fixed_in(3_300, 2, Locale::En), "3.30");
    }

    #[test]
    fn thousands_are_grouped_by_locale() {
        assert_eq!(group_thousands(12_345, Locale::En), "12,345");
        assert_eq!(group_thousands(12_345, Locale::FrCa), "12\u{a0}345");
        assert_eq!(group_thousands(-1_234_567, Locale::FrCa), "-1\u{a0}234\u{a0}567");
        assert_eq!(group_thousands(999, Locale::FrCa), "999");
    }

    #[test]
    fn a_typed_number_may_use_a_comma_or_a_point() {
        assert_eq!(parse_number("2,5"), Some(2.5));
        assert_eq!(parse_number("2.5"), Some(2.5));
        assert_eq!(parse_number(" 1\u{a0}234,5 "), Some(1234.5));
        assert_eq!(parse_number(""), None);
        assert_eq!(parse_number("abc"), None);
        assert_eq!(parse_number("1,2,3"), None);
    }

    #[test]
    fn metres_are_written_to_a_tenth() {
        assert_eq!(Units::Metres.number(11_400), "11.4");
        assert_eq!(Units::Metres.number(3_000), "3.0");
        assert_eq!(Units::Metres.number(0), "0.0");
        assert_eq!(Units::Metres.number(36_000), "36.0");
    }

    #[test]
    fn a_tie_between_two_tenths_goes_away_from_zero() {
        assert_eq!(Units::Metres.number(150), "0.2");
        assert_eq!(Units::Metres.number(-150), "-0.2");
        assert_eq!(Units::Metres.number(149), "0.1");
    }

    #[test]
    fn a_negative_length_keeps_its_sign_and_zero_has_none() {
        assert_eq!(Units::Metres.number(-450), "-0.5");
        assert_eq!(Units::Metres.number(-10), "0.0");
    }

    #[test]
    fn feet_drop_the_sign_of_a_length_that_reads_zero() {
        assert_eq!(Units::Feet.number(-10), "0.0");
        assert_eq!(Units::Feet.number_in(-10, Locale::FrCa), "0,0");
        assert_eq!(Units::Feet.number(-15), "0.0");
        assert_eq!(Units::Feet.length(-10), "0.0 ft");
        // The sign stays when the tenth is not zero.
        assert_eq!(Units::Feet.number(-16), "-0.1");
        assert_eq!(Units::Feet.number(-450), "-1.5");
    }

    #[test]
    fn feet_are_written_to_a_tenth() {
        assert_eq!(Units::Feet.number(3_048), "10.0");
        assert_eq!(Units::Feet.number(11_400), "37.4");
        assert_eq!(Units::Feet.number(0), "0.0");
    }

    #[test]
    fn a_length_carries_its_unit() {
        assert_eq!(Units::Metres.length(11_400), "11.4 m");
        assert_eq!(Units::Feet.length(3_048), "10.0 ft");
    }

    #[test]
    fn units_are_read_from_the_page_s_word() {
        assert_eq!(Units::parse("ft"), Units::Feet);
        assert_eq!(Units::parse("m"), Units::Metres);
        assert_eq!(Units::parse("cubits"), Units::Metres);
        assert_eq!(Units::Feet.word(), "ft");
        assert_eq!(Units::Metres.word(), "m");
    }

    #[test]
    fn an_input_shows_a_length_to_the_places_it_asks_for() {
        assert_eq!(Units::Metres.fixed(11_400, 1), "11.4");
        assert_eq!(Units::Metres.fixed(-100, 2), "-0.10");
        assert_eq!(Units::Metres.fixed(0, 2), "0.00");
        assert_eq!(Units::Feet.fixed(3_048, 1), "10.0");
        assert_eq!(Units::Feet.fixed(100, 2), "0.33");
    }

    #[test]
    fn a_typed_number_becomes_whole_millimetres() {
        assert_eq!(Units::Metres.mm(11.4), 11_400);
        assert_eq!(Units::Metres.mm(0.1234), 123);
        assert_eq!(Units::Metres.mm(-0.1), -100);
        assert_eq!(Units::Feet.mm(10.0), 3_048);
        assert_eq!(Units::Feet.mm(0.5), 152);
    }

    #[test]
    fn a_street_length_shows_a_tenth_or_a_hundredth_when_it_needs_one() {
        assert_eq!(Units::Metres.fine(3_000), "3.0");
        assert_eq!(Units::Metres.fine(2_700), "2.7");
        assert_eq!(Units::Metres.fine(2_750), "2.75");
        // 0.305 is a hair under in binary, and rounds down, as the page always did.
        assert_eq!(Units::Metres.fine(305), "0.30");
        assert_eq!(Units::Feet.fine(3_048), "10.0");
        assert_eq!(Units::Feet.fine(2_750), "9.0");
    }

    #[test]
    fn feet_show_a_short_length_to_the_hundredth_or_the_thousandth_rather_than_zero() {
        assert_eq!(Units::Feet.fine(10), "0.03");
        assert_eq!(Units::Feet.fine_in(10, Locale::FrCa), "0,03");
        assert_eq!(Units::Feet.fine(15), "0.05");
        assert_eq!(Units::Feet.fine(16), "0.1");
        assert_eq!(Units::Feet.fine(20), "0.1");
        assert_eq!(Units::Feet.fine(1), "0.003");
        assert_eq!(Units::Feet.fine_in(1, Locale::FrCa), "0,003");
        assert_eq!(Units::Feet.fine(-10), "-0.03");
        assert_eq!(Units::Feet.fine(0), "0.0");
        assert_eq!(Units::Feet.fine(3_048), "10.0");
        assert_eq!(Units::Feet.length_fine(10), "0.03 ft");
        assert_eq!(Units::Feet.length_fine_in(10, Locale::FrCa), "0,03\u{a0}ft");
        assert_eq!(Units::Feet.signed(10), "+0.03");
        assert_eq!(Units::Feet.signed(-1), "\u{2212}0.003");
        // Metres are unchanged.
        assert_eq!(Units::Metres.fine(10), "0.01");
        assert_eq!(Units::Metres.fine(2_700), "2.7");
    }

    #[test]
    fn a_change_in_length_has_its_sign_and_zero_has_none() {
        assert_eq!(Units::Metres.signed(0), "0");
        assert_eq!(Units::Metres.signed(1_200), "+1.2");
        assert_eq!(Units::Metres.signed(-1_200), "\u{2212}1.2");
        assert_eq!(Units::Metres.signed(-250), "\u{2212}0.25");
        assert_eq!(Units::Feet.signed(3_048), "+10.0");
    }

    #[test]
    fn a_typed_width_snaps_to_what_the_field_can_show() {
        assert_eq!(Units::Metres.width_snap_mm(), 10);
        assert_eq!(Units::Feet.width_snap_mm(), 1);
    }

    #[test]
    fn the_units_have_a_step() {
        assert_eq!(Units::Metres.step_mm(), 100);
        assert_eq!(Units::Feet.step_mm(), 305);
    }

    #[test]
    fn an_area_is_written_and_read_in_the_page_s_units() {
        assert_eq!((Units::Metres.area_word(), Units::Feet.area_word()), ("m²", "ft²"));
        assert_eq!(Units::Metres.area_in(2_250_000, Locale::En), "2.25 m²");
        assert_eq!(Units::Metres.area_in(2_250_000, Locale::FrCa), "2,25\u{a0}m²");
        assert_eq!(Units::Feet.area_in(2_250_000, Locale::En), "24.2 ft²");
        assert_eq!(Units::Feet.area_in(2_250_000, Locale::FrCa), "24,2\u{a0}ft²");
        assert_eq!(Units::Metres.area_fixed_in(3_000_000, 2, Locale::En), "3.00");
        assert_eq!(Units::Metres.area_fixed_in(3_500_000, 2, Locale::FrCa), "3,50");
        assert_eq!(Units::Feet.area_fixed_in(3_000_000, 2, Locale::En), "32.29");
        assert_eq!(parse_area_mm2("3", Units::Metres), Some(3_000_000));
        assert_eq!(parse_area_mm2("2,25 m²", Units::Metres), Some(2_250_000));
        assert_eq!(parse_area_mm2(" 2.25m² ", Units::Metres), Some(2_250_000));
        assert_eq!(parse_area_mm2("30 ft²", Units::Feet), Some(2_787_091));
        assert_eq!(parse_area_mm2("30", Units::Feet), Some(2_787_091));
        for nothing in ["", "m²", "abc"] {
            assert_eq!(parse_area_mm2(nothing, Units::Metres), None, "{nothing:?}");
        }
    }
}
