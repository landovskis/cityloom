//! What the "OpenStreetMap" section of a selected piece says, worked out from the piece, its street and the ways the
//! kept network holds: no DOM, no signals, no words (the wording is `Said`, the view's to say).

use std::collections::{BTreeMap, BTreeSet};

use crate::street::model::{Segment, Street, Variant};
use cityloom_streetsmodel::SourceWay;
use cityloom_streetsmodel::street::{PieceSource, ReadWay, Rewrite, deciding, rewrites};
use cityloom_util_place_model::provenance::osm_url;
use cityloom_util_text_model::catalogue::KINDS;
use cityloom_util_text_model::said::{Arg, Said};

/// Where a piece came from, as the section says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OsmSource {
    /// The piece matches what was read.
    AsRead(Read),
    /// The piece was changed since it was read. `was` says what it was read as ("1.5 m bike lane").
    Edited { was: Said, read: Read },
    /// The piece has no source on a street that has them: it was added.
    Added,
    /// The piece has no source on a street kept before sources were: nothing can be said of it.
    SavedBefore,
}

/// How the piece's width was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WidthRead {
    /// From a tag of a way.
    Tagged { key: String, value: String },
    /// From no tag: the importer's default for the kind.
    Default,
    /// No width tag was found, but it cannot be said that there was none: the kept network does not hold every way of
    /// the piece, or a way gives widths by side and the piece, in the middle of its road, has none.
    Unknown,
}

/// What a piece was read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Read {
    pub width: WidthRead,
    /// `(read_width_mm, width_mm)` where the fit to the kind moved the width.
    pub fitted: Option<(i32, i32)>,
    pub ways: Vec<WayShown>,
    pub tracks: Vec<WayShown>,
}

/// A way a piece was read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WayShown {
    pub id: i64,
    pub version: Option<i32>,
    pub url: String,
    /// The way's tags; none where the kept network does not hold the way at that version.
    pub tags: Option<WayTags>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WayTags {
    /// The tags that decided the piece (a width key is not among them).
    pub deciding: Vec<(String, String)>,
    /// Where the importer read a tag otherwise than OpenStreetMap says it.
    pub rewrites: Vec<Rewrite>,
    /// Every other tag of the way, by key.
    pub others: Vec<(String, String)>,
}

/// The way `id` at `version` among `ways`, which are in order of id as a network keeps them; a version unknown on either
/// side matches.
fn held(ways: &[SourceWay], id: i64, version: Option<i32>) -> Option<&SourceWay> {
    let way = &ways[ways.binary_search_by_key(&id, |w| w.id).ok()?];
    (version.is_none() || way.version.is_none() || way.version == version).then_some(way)
}

/// The most ways, and the most tracks, one piece is said to come from: a stored source is a document's to say, and each
/// way shown is drawn with all its tags.
const MAX_WAYS: usize = 64;

/// `ways` each once (by id and version), in their order, and no more than `MAX_WAYS` of them.
fn bounded<T>(ways: &[T], key: impl Fn(&T) -> (i64, Option<i32>)) -> impl Iterator<Item = &T> {
    let mut seen = BTreeSet::new();
    ways.iter().filter(move |way| seen.insert(key(way))).take(MAX_WAYS)
}

/// A time window as two sources are compared: its start, end, kind, direction and days.
type Window<'a> = (i32, i32, usize, Option<usize>, Option<&'a str>);

/// What OpenStreetMap says of time windows, in order of start (they never overlap): not the surface, the editor's own.
fn windows(variants: &[Variant]) -> Vec<Window<'_>> {
    let mut windows: Vec<_> = variants.iter().map(|v| (v.from_min, v.to_min, v.kind, v.direction, v.days.as_deref())).collect();
    windows.sort_unstable();
    windows
}

/// What the section says of `segment`, a piece of `street`'s section shown, given the ways the kept network holds.
pub fn osm_source(segment: &Segment, street: &Street, ways: &[SourceWay]) -> OsmSource {
    let Some(source) = &segment.source else {
        return if street.pieces_sourced { OsmSource::Added } else { OsmSource::SavedBefore };
    };
    let read = read_of(source, ways);
    if segment.kind == source.kind
        && segment.width_mm == source.width_mm
        && segment.direction == source.direction
        && windows(&segment.variants) == windows(&source.variants)
    {
        return OsmSource::AsRead(read);
    }
    let kind = KINDS.get(source.kind).map_or(KINDS[segment.kind].id, |k| k.id);
    let was = Said::new("osm-was").with("width", Arg::Length(source.width_mm)).with("kind", Arg::KindLower(kind));
    OsmSource::Edited { was, read }
}

fn read_of(source: &PieceSource, ways: &[SourceWay]) -> Read {
    let mut width = None;
    let mut width_by_side = false;
    let mut show = |id: i64, version: Option<i32>, against: bool, is_road: bool| {
        let tags = held(ways, id, version).map(|way| {
            let read_way = ReadWay { id, version, against };
            let found = deciding(source, &read_way, &way.tags);
            if width.is_none() {
                width = found.width.map(|(key, value)| WidthRead::Tagged { key, value });
            }
            width_by_side |= found.width_by_side;
            // the importer's rewrites are of the road's own tags, not of a track's
            let rewrites = if is_road { rewrites(source, &read_way, &way.tags) } else { Vec::new() };
            // a map keeps its tags by key
            let others: BTreeMap<&String, &String> = way.tags.iter().filter(|(key, _)| !found.kind.iter().any(|(k, _)| k == *key)).collect();
            WayTags { deciding: found.kind, rewrites, others: others.into_iter().map(|(k, v)| (k.clone(), v.clone())).collect() }
        });
        WayShown { id, version, url: osm_url("way", id), tags }
    };
    let ways_shown: Vec<WayShown> = bounded(&source.ways, |w| (w.id, w.version)).map(|w| show(w.id, w.version, w.against, true)).collect();
    let tracks: Vec<WayShown> = bounded(&source.tracks, |w| (w.id, w.version)).map(|w| show(w.id, w.version, false, false)).collect();
    let all_held = ways_shown.iter().chain(&tracks).all(|way| way.tags.is_some());
    Read {
        width: width.unwrap_or(if all_held && !width_by_side { WidthRead::Default } else { WidthRead::Unknown }),
        fitted: (source.read_width_mm != source.width_mm).then_some((source.read_width_mm, source.width_mm)),
        ways: ways_shown,
        tracks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::model::{Editor, Speed, StreetExt, Variant, Zone};
    use cityloom_streetsmodel::street::{ReadLane, RoadSide};
    use cityloom_streetsmodel::{Direction, LaneKind, WayRef};
    use cityloom_util_text_model::catalogue::{REGIONS, Side, kind_index};

    fn tags(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn way(id: i64, version: Option<i32>, pairs: &[(&str, &str)]) -> SourceWay {
        SourceWay { id, version, tags: tags(pairs) }
    }

    fn lane(kind: LaneKind, direction: Direction, width_mm: i32) -> ReadLane {
        ReadLane { kind, direction, width_mm, buffer_type: None }
    }

    /// A bike lane read from way 7 (version 3) at its left, 1.5 m wide.
    fn bike_source() -> PieceSource {
        PieceSource {
            kind: kind_index("bike").unwrap(),
            read_width_mm: 1_500,
            width_mm: 1_500,
            direction: Some(0),
            variants: Vec::new(),
            side: RoadSide::Left,
            lanes: vec![lane(LaneKind::Bike, Direction::Forward, 1_500)],
            ways: vec![ReadWay { id: 7, version: Some(3), against: false }],
            tracks: Vec::new(),
        }
    }

    fn piece(source: Option<PieceSource>) -> Segment {
        let mut s = Segment::new(1, kind_index("bike").unwrap(), 1_500);
        s.direction = Some(0);
        s.source = source;
        s
    }

    fn street(sourced: bool) -> Street {
        Street { pieces_sourced: sourced, ..Street::sample(0, Side::Right) }
    }

    fn bike_way() -> SourceWay {
        way(7, Some(3), &[("highway", "residential"), ("cycleway:left", "lane"), ("cycleway:left:width", "1.5"), ("name", "Main")])
    }

    fn read_of_piece(o: OsmSource) -> Read {
        match o {
            OsmSource::AsRead(r) | OsmSource::Edited { read: r, .. } => r,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_unedited_piece_reads_as_imported_with_its_ways_link_and_deciding_tags() {
        let o = osm_source(&piece(Some(bike_source())), &street(true), &[bike_way()]);
        let OsmSource::AsRead(read) = o else { panic!("{o:?}") };
        assert_eq!(read.ways.len(), 1);
        let w = &read.ways[0];
        assert_eq!((w.id, w.version), (7, Some(3)));
        assert_eq!(w.url, "https://www.openstreetmap.org/way/7");
        let t = w.tags.as_ref().unwrap();
        assert_eq!(t.deciding, [("cycleway:left".to_string(), "lane".to_string())]);
    }

    #[test]
    fn a_piece_whose_width_was_tagged_says_which_tag() {
        let read = read_of_piece(osm_source(&piece(Some(bike_source())), &street(true), &[bike_way()]));
        assert_eq!(read.width, WidthRead::Tagged { key: "cycleway:left:width".into(), value: "1.5".into() });
    }

    #[test]
    fn a_piece_whose_width_was_a_default_says_so() {
        let untagged = way(7, Some(3), &[("cycleway:left", "lane")]);
        let read = read_of_piece(osm_source(&piece(Some(bike_source())), &street(true), &[untagged]));
        assert_eq!(read.width, WidthRead::Default);
    }

    #[test]
    fn a_piece_whose_ways_tags_were_not_kept_does_not_say_its_width_was_a_default() {
        let read = read_of_piece(osm_source(&piece(Some(bike_source())), &street(true), &[]));
        assert_eq!(read.width, WidthRead::Unknown, "no way held");
        let source = PieceSource { tracks: vec![WayRef::with_version(9, 2)], ..bike_source() };
        let untagged = way(7, Some(3), &[("cycleway:left", "lane")]);
        let read = read_of_piece(osm_source(&piece(Some(source.clone())), &street(true), &[untagged]));
        assert_eq!(read.width, WidthRead::Unknown, "the track is not held");
        let read = read_of_piece(osm_source(&piece(Some(source)), &street(true), &[bike_way()]));
        assert!(matches!(read.width, WidthRead::Tagged { .. }), "a tag found on a held way is still said");
    }

    #[test]
    fn a_piece_in_the_middle_of_its_road_does_not_say_a_width_tagged_by_side_was_a_default() {
        let source = PieceSource { side: RoadSide::Middle, ..bike_source() };
        let tagged = way(7, Some(3), &[("cycleway:left:width", "1.5")]);
        let read = read_of_piece(osm_source(&piece(Some(source.clone())), &street(true), &[tagged]));
        assert_eq!(read.width, WidthRead::Unknown);
        let untagged = way(7, Some(3), &[("highway", "residential")]);
        let read = read_of_piece(osm_source(&piece(Some(source)), &street(true), &[untagged]));
        assert_eq!(read.width, WidthRead::Default);
    }

    #[test]
    fn a_piece_fitted_to_its_kind_says_both_widths() {
        let source = PieceSource { read_width_mm: 900, width_mm: 1_200, ..bike_source() };
        let mut p = piece(Some(source));
        p.width_mm = 1_200;
        let o = osm_source(&p, &street(true), &[bike_way()]);
        assert_eq!(read_of_piece(o).fitted, Some((900, 1_200)));
        let read = read_of_piece(osm_source(&piece(Some(bike_source())), &street(true), &[bike_way()]));
        assert_eq!(read.fitted, None);
    }

    #[test]
    fn a_piece_of_another_width_or_kind_or_direction_is_edited_and_says_what_it_was_read_as() {
        let mut wider = piece(Some(bike_source()));
        wider.width_mm = 1_800;
        let mut other_kind = piece(Some(bike_source()));
        other_kind.kind = kind_index("travel").unwrap();
        let mut turned = piece(Some(bike_source()));
        turned.direction = Some(1);
        for p in [wider, other_kind, turned] {
            let o = osm_source(&p, &street(true), &[bike_way()]);
            let OsmSource::Edited { was, .. } = o else { panic!("{o:?}") };
            assert_eq!(was, Said::new("osm-was").with("width", Arg::Length(1_500)).with("kind", Arg::KindLower("bike")));
        }
    }

    #[test]
    fn a_piece_changed_and_changed_back_reads_as_imported() {
        let mut p = piece(Some(bike_source()));
        p.width_mm = 2_000;
        p.width_mm = 1_500;
        assert!(matches!(osm_source(&p, &street(true), &[bike_way()]), OsmSource::AsRead(_)));
    }

    #[test]
    fn a_new_material_or_curb_is_not_an_edit() {
        let mut p = piece(Some(bike_source()));
        p.material = (p.material + 1) % 3;
        p.curb = Some(0);
        p.tram = true;
        assert!(matches!(osm_source(&p, &street(true), &[bike_way()]), OsmSource::AsRead(_)));
    }

    /// A window the piece was read with, a bus lane on weekday mornings.
    fn morning() -> Variant {
        Variant { kind: kind_index("bus").unwrap(), material: 0, direction: Some(0), from_min: 360, to_min: 600, days: Some("Mo-Fr".into()) }
    }

    /// A piece read with two windows, the morning's and the evening's, and holding them.
    fn timed_piece() -> Segment {
        let windows = vec![morning(), Variant { from_min: 870, to_min: 1140, ..morning() }];
        let mut p = piece(Some(PieceSource { variants: windows.clone(), ..bike_source() }));
        p.variants = windows;
        p
    }

    #[test]
    fn a_piece_holding_the_windows_it_was_read_with_reads_as_imported() {
        let mut p = timed_piece();
        assert!(matches!(osm_source(&p, &street(true), &[bike_way()]), OsmSource::AsRead(_)));
        p.variants.reverse();
        p.variants[0].material = 1;
        assert!(matches!(osm_source(&p, &street(true), &[bike_way()]), OsmSource::AsRead(_)), "neither order nor surface is an edit");
    }

    #[test]
    fn a_piece_whose_read_windows_were_removed_or_changed_is_edited() {
        let change = |edit: fn(&mut Vec<Variant>)| {
            let mut p = timed_piece();
            edit(&mut p.variants);
            osm_source(&p, &street(true), &[bike_way()])
        };
        for o in [
            change(|v| v.clear()),
            change(|v| v.truncate(1)),
            change(|v| v[0].kind = kind_index("parking").unwrap()),
            change(|v| v[0].from_min += 15),
            change(|v| v[0].to_min += 15),
            change(|v| v[0].direction = Some(1)),
            change(|v| v[0].days = None),
        ] {
            assert!(matches!(o, OsmSource::Edited { .. }), "{o:?}");
        }
    }

    #[test]
    fn a_window_added_to_a_piece_read_with_none_is_an_edit() {
        let mut p = piece(Some(bike_source()));
        p.variants = vec![morning()];
        assert!(matches!(osm_source(&p, &street(true), &[bike_way()]), OsmSource::Edited { .. }));
    }

    #[test]
    fn a_piece_without_a_source_on_a_sourced_street_was_added() {
        assert_eq!(osm_source(&piece(None), &street(true), &[bike_way()]), OsmSource::Added);
    }

    #[test]
    fn a_piece_without_a_source_on_a_street_kept_before_was_saved_before_sources() {
        assert_eq!(osm_source(&piece(None), &street(false), &[bike_way()]), OsmSource::SavedBefore);
    }

    #[test]
    fn a_way_the_kept_network_does_not_hold_says_its_tags_were_not_kept() {
        let read = read_of_piece(osm_source(&piece(Some(bike_source())), &street(true), &[way(8, Some(3), &[])]));
        assert_eq!((read.ways[0].id, read.ways[0].tags.is_some()), (7, false));
        assert_eq!(read.ways[0].url, "https://www.openstreetmap.org/way/7");
    }

    #[test]
    fn a_way_at_another_version_says_its_tags_were_not_kept() {
        let read = read_of_piece(osm_source(&piece(Some(bike_source())), &street(true), &[way(7, Some(4), &[("cycleway:left", "lane")])]));
        assert!(read.ways[0].tags.is_none());
        let unversioned = read_of_piece(osm_source(&piece(Some(bike_source())), &street(true), &[way(7, None, &[("cycleway:left", "lane")])]));
        assert!(unversioned.ways[0].tags.is_some(), "a version unknown on one side matches");
    }

    #[test]
    fn a_bike_lane_from_a_track_shows_the_tracks_way_and_tags() {
        let source = PieceSource { ways: Vec::new(), tracks: vec![WayRef::with_version(9, 2)], ..bike_source() };
        let track = way(9, Some(2), &[("highway", "cycleway"), ("width", "2.5"), ("surface", "asphalt")]);
        let read = read_of_piece(osm_source(&piece(Some(source)), &street(true), &[track]));
        assert!(read.ways.is_empty());
        assert_eq!(read.tracks.len(), 1);
        assert_eq!(read.tracks[0].url, "https://www.openstreetmap.org/way/9");
        let t = read.tracks[0].tags.as_ref().unwrap();
        assert!(t.others.contains(&("surface".to_string(), "asphalt".to_string())));
    }

    #[test]
    fn a_separately_mapped_sidewalk_says_so() {
        let source = PieceSource {
            kind: kind_index("sidewalk").unwrap(),
            lanes: vec![lane(LaneKind::Sidewalk, Direction::Both, 2_000)],
            side: RoadSide::Right,
            ways: vec![ReadWay { id: 7, version: None, against: false }],
            ..bike_source()
        };
        let road = way(7, None, &[("highway", "residential"), ("sidewalk:right", "separate")]);
        let read = read_of_piece(osm_source(&piece(Some(source)), &street(true), &[road]));
        assert_eq!(read.ways[0].tags.as_ref().unwrap().rewrites, [Rewrite::SidewalkSeparate { key: "sidewalk:right".into() }]);
    }

    #[test]
    fn the_importers_rewrites_are_said() {
        let source = PieceSource { tracks: vec![WayRef::new(9)], ..bike_source() };
        let road = way(7, Some(3), &[("cycleway:left", "separate")]);
        let read = read_of_piece(osm_source(&piece(Some(source)), &street(true), &[road]));
        let t = read.ways[0].tags.as_ref().unwrap();
        assert_eq!(t.rewrites, [Rewrite::CyclewaySeparate { key: "cycleway:left".into() }]);
    }

    #[test]
    fn a_stored_source_shows_each_way_and_track_once_and_no_more_than_64_of_each() {
        let many = |n: i64| (0..n).flat_map(|id| [id, id]);
        let ways = many(100).map(|id| ReadWay { id, version: Some(1), against: false }).collect();
        let tracks = many(100).map(|id| WayRef::with_version(id, 1)).collect();
        let read = read_of_piece(osm_source(&piece(Some(PieceSource { ways, tracks, ..bike_source() })), &street(true), &[]));
        let ids = |shown: &[WayShown]| shown.iter().map(|w| w.id).collect::<Vec<_>>();
        assert_eq!(ids(&read.ways), (0..64).collect::<Vec<_>>());
        assert_eq!(ids(&read.tracks), (0..64).collect::<Vec<_>>());
        let ways = [1, 2, 1].map(|version| ReadWay { id: 7, version: Some(version), against: false }).to_vec();
        let read = read_of_piece(osm_source(&piece(Some(PieceSource { ways, ..bike_source() })), &street(true), &[]));
        assert_eq!(read.ways.iter().map(|w| (w.id, w.version)).collect::<Vec<_>>(), [(7, Some(1)), (7, Some(2))], "a version apart is another way");
    }

    #[test]
    fn the_other_tags_are_listed_by_key() {
        let read = read_of_piece(osm_source(&piece(Some(bike_source())), &street(true), &[bike_way()]));
        let t = read.ways[0].tags.as_ref().unwrap();
        let keys: Vec<&str> = t.others.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["cycleway:left:width", "highway", "name"]);
    }

    #[test]
    fn a_street_opened_in_a_left_hand_region_reads_its_unedited_piece_as_imported() {
        let region = REGIONS.iter().position(|r| r.id == "united-kingdom").unwrap();
        let mut s = street(true);
        s.segments = vec![timed_piece()];
        s.zones.clear();
        let shown = Editor::from_street(&s, &s, region).snapshot();
        let p = &shown.segments[0];
        assert_ne!(p.direction, Some(0), "the piece's direction is flipped");
        assert!(p.variants.iter().all(|v| v.direction != Some(0)), "and its windows'");
        assert!(matches!(osm_source(p, &shown, &[bike_way()]), OsmSource::AsRead(_)));
    }

    #[test]
    fn a_reversed_zoned_street_s_own_zone_pieces_read_as_imported() {
        let mut s = street(true);
        s.segments = vec![timed_piece()];
        let mut own = s.segments.clone();
        own[0].uid = s.next_uid;
        s.next_uid += 1;
        s.length_mm = Some(80_000);
        s.zones = vec![
            Zone { from_mm: 0, segments: None, name: None, speed: Speed::Undecided },
            Zone { from_mm: 30_000, segments: Some(own), name: None, speed: Speed::Undecided },
        ];
        let back = s.reversed();
        let p = &back.zones.iter().find_map(|z| z.segments.as_ref()).unwrap()[0];
        assert_ne!(p.direction, Some(0), "the piece's direction is flipped");
        assert!(p.variants.iter().all(|v| v.direction != Some(0)), "and its windows'");
        assert!(matches!(osm_source(p, &back, &[bike_way()]), OsmSource::AsRead(_)));
    }

    /// A sidewalk and a travel lane each way, the traffic on the right, every piece read as it is; the lane going
    /// away has `windows`.
    fn two_way_street(windows: &[Variant]) -> Street {
        let read = |uid: u32, kind: &str, width_mm: i32, direction: Option<usize>, windows: &[Variant]| {
            let mut p = Segment::new(uid, kind_index(kind).unwrap(), width_mm);
            p.direction = direction;
            p.variants = windows.to_vec();
            let kind = p.kind;
            p.source = Some(PieceSource { kind, read_width_mm: width_mm, width_mm, direction, variants: p.variants.clone(), ..bike_source() });
            p
        };
        let mut s = street(true);
        s.segments = vec![read(1, "sidewalk", 2_000, None, &[]), read(2, "travel", 3_300, Some(1), &[]), read(3, "travel", 3_300, Some(0), windows)];
        s.next_uid = 4;
        s.row_mm = 8_600;
        s.zones.clear();
        s
    }

    #[test]
    fn a_sourced_street_switched_to_a_left_hand_region_reads_as_imported() {
        let uk = REGIONS.iter().position(|r| r.id == "united-kingdom").unwrap();
        let reads_as_imported = |e: &Editor, uid: u32| {
            let shown = e.snapshot();
            let p = shown.segments.iter().find(|p| p.uid == uid).unwrap();
            let o = osm_source(p, &shown, &[bike_way()]);
            assert!(matches!(o, OsmSource::AsRead(_)), "piece {uid}: {o:?}");
        };

        // untouched: the lanes are laid out for the region
        let s = two_way_street(&[]);
        let mut e = Editor::from_street(&s, &s, 0);
        assert!(e.set_region(uk));
        assert_eq!(e.snapshot().segments[1].direction, Some(0), "the lanes changed sides");
        for uid in 1..=3 {
            reads_as_imported(&e, uid);
        }

        // edited, with a window read: the change of side is one more change, mirroring every piece
        let s = two_way_street(&[morning()]);
        let mut e = Editor::from_street(&s, &s, 0);
        assert!(e.set_width(1, 2_100));
        assert!(e.set_region(uk));
        assert_eq!(e.snapshot().segments[2].variants[0].direction, Some(1), "the window changed sides");
        reads_as_imported(&e, 2);
        reads_as_imported(&e, 3);
        assert!(e.undo());
        reads_as_imported(&e, 3);
    }

    /// An untouched sourced street of `pieces` (kind, width, direction, time windows), each read as it is, shown with
    /// traffic on the right, then switched to a left-hand region.
    fn switched_left(pieces: &[(&str, i32, Option<usize>, &[Variant])]) -> Street {
        let uk = REGIONS.iter().position(|r| r.id == "united-kingdom").unwrap();
        let mut s = two_way_street(&[]);
        s.segments = (1..)
            .zip(pieces)
            .map(|(uid, &(kind, width_mm, direction, windows))| {
                let mut p = Segment::new(uid, kind_index(kind).unwrap(), width_mm);
                (p.direction, p.variants) = (direction, windows.to_vec());
                let kind = p.kind;
                p.source = Some(PieceSource { kind, read_width_mm: width_mm, width_mm, direction, variants: p.variants.clone(), ..bike_source() });
                p
            })
            .collect();
        s.next_uid = pieces.len() as u32 + 1;
        s.row_mm = pieces.iter().map(|p| p.1).sum();
        let mut e = Editor::from_street(&s, &s, 0);
        assert!(e.set_region(uk));
        let shown = e.snapshot();
        for p in &shown.segments {
            let o = osm_source(p, &shown, &[bike_way()]);
            assert!(matches!(o, OsmSource::AsRead(_)), "piece {}: {o:?}", p.uid);
        }
        assert!(e.view().revisions.is_empty(), "an untouched street is only laid out anew");
        shown
    }

    #[test]
    fn an_untouched_one_way_street_switched_to_a_left_hand_region_stays_one_way() {
        let shown = switched_left(&[("travel", 3_300, Some(0), &[]), ("travel", 3_300, Some(0), &[])]);
        assert_eq!(shown.segments.iter().map(|p| p.direction).collect::<Vec<_>>(), [Some(1), Some(1)]);
    }

    #[test]
    fn an_untouched_street_s_bike_lane_and_time_windows_switch_sides_with_its_lanes() {
        let windows = [morning()];
        let shown = switched_left(&[("bike", 1_500, Some(1), &[]), ("travel", 3_300, Some(1), &[]), ("travel", 3_300, Some(0), &windows)]);
        assert_eq!(shown.segments.iter().map(|p| p.direction).collect::<Vec<_>>(), [Some(0), Some(0), Some(1)]);
        assert_eq!(shown.segments[2].variants[0].direction, Some(1));
    }

    #[test]
    fn a_reversed_street_s_unedited_piece_reads_as_imported() {
        let mut s = street(true);
        s.segments = vec![piece(Some(bike_source()))];
        s.zones.clear();
        let back = s.reversed();
        let p = &back.segments[0];
        assert_ne!(p.direction, Some(0), "the piece's direction is flipped");
        assert!(matches!(osm_source(p, &back, &[bike_way()]), OsmSource::AsRead(_)));
    }
}
