/// The version of what the importer makes of a tile. Raise it when the importer's output changes for the same data,
/// so that the areas kept from a tile are read again. (An area read from Overpass keeps no checksum and is not
/// read again.)
///
/// 2: a bike track or a sidewalk mapped as a way of its own (`cycleway:both=separate`, `sidewalk:both=separate`) is a
/// lane beside the road.
///
/// 3: a road with no name is left out.
///
/// 4: a buffer between lanes is planting only when its type says planter or grass; any other (a curb, paint, posts,
/// a barrier, a shoulder) is a median; a bike track that runs both ways (a separate cycleway that is not one-way, or
/// `cycleway:<side>:oneway=no`) is one two-way bike lane.
///
/// 5: a curb buffer between a bike lane or a sidewalk and a road lane is that piece's own curb (its width joins the
/// piece's, up to its maximum; what is past it stays a buffer); any other buffer that is not planted (a curb, paint,
/// posts, a barrier, a shoulder) is the neutral `buffer`, not a median.
///
/// 6: the bike tracks mapped as ways of their own are in the tile and the Overpass answer (`highway=cycleway`, and
/// `path` or `footway` designated for bicycles); a track beside a road that is not one-way makes that road's lane
/// two-way, and the tracks themselves are not streets.
///
/// 7: a street carries the speed limit of its road (`maxspeed`).
///
/// 8: a bus window of a lane that is parking the rest of the time keeps the way the lane runs (it was two-way).
///
/// 9: the network is kept in its own shape (junctions with a provenance and a position, lanes with a direction and
/// shape, corridors), which an earlier network cannot be read as.
///
/// 10: the importer runs once over the whole area at pack time (`cityloom_streetmodel_builder`), and the editor cuts a place out
/// of the tile.
///
/// 11: the roads of one block, split where nothing but their lanes or speed changes (a plain connection between two
/// ways of the same name and type), are one road with a zone for each piece.
///
/// 12: a junction made of several nodes (the carriageways of a divided road) is signalled when any of them is, and
/// signals tagged on a way's approach that osm2streets put on a split of the way are carried on to the junction
/// they face.
///
/// 13: the network keeps every tag of the OSM ways its roads and bike tracks were read from (`Network::ways`), and
/// each lane names the ways it was read from (`Lane::ways`) and the track mapped apart that it is (`Lane::tracks`).
///
/// 14: each road records which of its OSM ways are drawn against it (`Road::against`), so that a piece's source reads
/// the tags of the right side of a way.
///
/// 15: two one-way pieces of a street are the halves of a divided one only where they run opposite ways side by side;
/// short pieces that follow each other were joined too, into a street of both directions.
///
/// 16: the painted buffer of a bike lane is a buffer, as wide as OpenStreetMap says, and one of 0 m is not there; it was
/// a lane for nobody, which the editor drew as a median, 60 cm wide at least.
///
/// 17: a junction without signals has the control its stop and yield signs say: every street stops (`Signs`), the roads
/// named go free (`Priority`), or nothing is mapped (`None`); every one of them was `Signs`.
///
/// 18: a junction lies in the middle of the area its streets' ends enclose; it lay in the middle of the outline
/// osm2streets drew.
///
/// 19: a street with a piece so short that its junctions leave nothing of it is no longer lost whole when the piece is
/// joined to it.
///
/// 20: where a way's lists of its lanes disagree on how many there are, those that miscount the way's own `lanes` are
/// left out if the way then has as many as it counts; some of these ways had osm2streets' lanes, often one too few.
///
/// 21: each street and junction keeps the bus routes that use it, and the network those routes.
///
/// The e2e test `world.spec.ts` names the version in what it expects to be kept: raise it there too.
///
/// CI keeps the tiles until the sources that make them change, and does not count this crate's `street` and
/// `catalogue` modules among them (`.github/workflows/postsubmit.yml`, the `tiles` cache key): the importer and the tile code
/// must not use them, or the key must count them again.
pub const IMPORTER_VERSION: u32 = 21;

/// A tile's checksum as an area made from it is kept: with the version of the importer that read it.
pub fn with_importer(checksum: &str) -> String {
    with_importer_version(checksum, IMPORTER_VERSION)
}

/// `with_importer`, for an area that the importer of `version` made, which may not be this one.
pub fn with_importer_version(checksum: &str, version: u32) -> String {
    format!("{checksum}+i{version}")
}

/// The version of the importer that made an area kept with `checksum` (`with_importer`'s `+i<N>`); none where the
/// checksum does not say.
pub fn importer_of(checksum: &str) -> Option<u32> {
    checksum.rsplit_once("+i")?.1.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_checksum_is_kept_with_the_importer_version() {
        assert_eq!(with_importer("ab12"), "ab12+i21");
        assert_eq!(IMPORTER_VERSION, 21);
    }

    #[test]
    fn an_area_another_importer_made_is_kept_with_that_version() {
        assert_eq!(with_importer_version("ab12", 9), "ab12+i9");
        assert_eq!(importer_of(&with_importer_version("ab12", 9)), Some(9));
    }

    #[test]
    fn the_importer_version_is_read_back_from_a_kept_checksum() {
        assert_eq!(importer_of(&with_importer("ab12")), Some(IMPORTER_VERSION));
        assert_eq!(importer_of("ab12+i10"), Some(10));
        assert_eq!(importer_of("ab12"), None, "a checksum kept without the importer's version");
        assert_eq!(importer_of("ab12+i"), None);
        assert_eq!(importer_of("ab12+ix"), None);
        assert_eq!(importer_of(""), None);
    }
}
