use cityloom_streetmodel_builder::replication;

#[test]
fn parse_timestamp_reads_osmiums_form() {
    assert_eq!(replication::parse_timestamp("2026-10-16T20:21:15Z"), Some(1792182075));
    assert_eq!(replication::parse_timestamp("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(replication::parse_timestamp("2000-02-29T23:59:59Z"), Some(951868799));
    for bad in ["2026-13-01T00:00:00Z", "2026-10-16 20:21:15", "", "x"] {
        assert_eq!(replication::parse_timestamp(bad), None, "{bad:?}");
    }
}
