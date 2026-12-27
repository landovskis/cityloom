//! Postgres's binary `COPY` encoding, for a row too large to bind as a parameter and for many rows: the sender keeps one
//! piece of it in memory at a time. <https://www.postgresql.org/docs/current/sql-copy.html>, "Binary Format".

use time::macros::{date, datetime};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// The type ids an array names its elements by.
const BOOL: i32 = 16;
const INT4: i32 = 23;
const FLOAT8: i32 = 701;

/// The bytes of a `COPY`, as they are built: the header, each row's field count and fields, then the trailer. A field
/// is its length followed by its bytes, and every number is big-endian.
pub(super) struct CopyBuf(pub Vec<u8>);

impl CopyBuf {
    /// The signature, the flags (none set) and the length of the header extension (none).
    pub fn header(&mut self) {
        self.0.extend_from_slice(b"PGCOPY\n\xff\r\n\0");
        self.0.extend_from_slice(&[0; 8]);
    }

    /// The start of a row of `fields` fields.
    pub fn row(&mut self, fields: i16) {
        self.0.extend_from_slice(&fields.to_be_bytes());
    }

    pub fn uuid(&mut self, value: Uuid) {
        self.field(value.as_bytes());
    }

    pub fn text(&mut self, value: &str) {
        self.field(value.as_bytes());
    }

    pub fn bool(&mut self, value: bool) {
        self.field(&[u8::from(value)]);
    }

    pub fn int4(&mut self, value: i32) {
        self.field(&value.to_be_bytes());
    }

    pub fn int8(&mut self, value: i64) {
        self.field(&value.to_be_bytes());
    }

    /// A `timestamptz`: microseconds since 2000-01-01 UTC.
    pub fn timestamptz(&mut self, value: OffsetDateTime) {
        let since = (value - datetime!(2000-01-01 00:00 UTC)).whole_microseconds();
        self.int8(i64::try_from(since).expect("the years of an OffsetDateTime are within an i64 of microseconds"));
    }

    pub fn float8(&mut self, value: f64) {
        self.field(&value.to_be_bytes());
    }

    /// A `date`: days since 2000-01-01.
    pub fn date(&mut self, value: Date) {
        self.int4(value.to_julian_day() - date!(2000 - 01 - 01).to_julian_day());
    }

    pub fn null(&mut self) {
        self.bytes_len(-1);
    }

    pub fn bool_array(&mut self, values: &[bool]) {
        self.array(BOOL, values.iter().map(|&value| Some([u8::from(value)])));
    }

    pub fn int4_array(&mut self, values: &[Option<i32>]) {
        self.array(INT4, values.iter().map(|value| value.map(i32::to_be_bytes)));
    }

    pub fn float8_array(&mut self, values: &[f64]) {
        self.array(FLOAT8, values.iter().map(|value| Some(value.to_be_bytes())));
    }

    /// An array of one dimension, counted from 1: the dimensions, whether it holds a null, its elements' type, then the
    /// dimension's length and first index, and each element as a field. An empty array has no dimension.
    fn array<const N: usize>(&mut self, element: i32, values: impl ExactSizeIterator<Item = Option<[u8; N]>> + Clone) {
        let start = self.0.len();
        // The field's length, written once it is known.
        self.bytes_len(0);
        let count = values.len();
        let header = [i32::from(count > 0), i32::from(values.clone().any(|value| value.is_none())), element];
        self.0.extend(header.iter().flat_map(|number| number.to_be_bytes()));
        if count > 0 {
            self.bytes_len(length(count));
            self.bytes_len(1);
        }
        for value in values {
            match value {
                Some(bytes) => self.field(&bytes),
                None => self.null(),
            }
        }
        let written = length(self.0.len() - start - 4);
        self.0[start..start + 4].copy_from_slice(&written.to_be_bytes());
    }

    /// The length of a `bytea` field, whose bytes are sent after what is here.
    pub fn bytes_len(&mut self, length: i32) {
        self.0.extend_from_slice(&length.to_be_bytes());
    }

    /// The end of the rows: a field count of -1.
    pub fn trailer(&mut self) {
        self.row(-1);
    }

    fn field(&mut self, bytes: &[u8]) {
        self.bytes_len(length(bytes.len()));
        self.0.extend_from_slice(bytes);
    }
}

/// The length of a field built here. The longest is an array of a feed's shape, which the reader holds far below this.
fn length(bytes: usize) -> i32 {
    i32::try_from(bytes).expect("a field built here is at most some hundred megabytes")
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn a_timestamp_counts_from_2000() {
        let mut buf = CopyBuf(Vec::new());
        buf.timestamptz(datetime!(2000-01-01 00:00:01 UTC));
        assert_eq!(buf.0, [&8i32.to_be_bytes()[..], &1_000_000i64.to_be_bytes()].concat());
    }

    #[test]
    fn a_date_counts_from_2000() {
        let mut buf = CopyBuf(Vec::new());
        buf.date(date!(1999 - 12 - 31));
        assert_eq!(buf.0, [4i32.to_be_bytes(), (-1i32).to_be_bytes()].concat());
    }

    #[test]
    fn an_array_gives_its_length_and_marks_its_nulls() {
        let numbers = |values: &[i32]| values.iter().flat_map(|value| value.to_be_bytes()).collect::<Vec<u8>>();
        let mut buf = CopyBuf(Vec::new());
        buf.int4_array(&[Some(7), None]);
        // 32 bytes: one dimension, with a null, of int4; two elements from 1; 7; null.
        assert_eq!(buf.0, numbers(&[32, 1, 1, 23, 2, 1, 4, 7, -1]));
        let mut empty = CopyBuf(Vec::new());
        empty.float8_array(&[]);
        assert_eq!(empty.0, numbers(&[12, 0, 0, 701]));
    }
}
