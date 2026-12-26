//! Postgres's binary `COPY` encoding, for a row too large to bind as a parameter: the sender keeps one piece of it in
//! memory at a time. <https://www.postgresql.org/docs/current/sql-copy.html>, "Binary Format".

use time::OffsetDateTime;
use time::macros::datetime;
use uuid::Uuid;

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

    pub fn int8(&mut self, value: i64) {
        self.field(&value.to_be_bytes());
    }

    /// A `timestamptz`: microseconds since 2000-01-01 UTC.
    pub fn timestamptz(&mut self, value: OffsetDateTime) {
        let since = (value - datetime!(2000-01-01 00:00 UTC)).whole_microseconds();
        self.int8(i64::try_from(since).expect("the years of an OffsetDateTime are within an i64 of microseconds"));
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
        self.bytes_len(i32::try_from(bytes.len()).expect("a field built here is a few hundred bytes"));
        self.0.extend_from_slice(bytes);
    }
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
}
