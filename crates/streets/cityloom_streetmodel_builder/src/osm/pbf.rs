//! OpenStreetMap's PBF, its binary format.

use osmpbf::{BlobDecode, BlobReader, Element as Raw};

use super::{Element, NodeID, Tags, WayID, on_earth};

/// The features a file may need of its reader. One with any other (a history, which has every version of an element) is
/// refused.
const KNOWN: [&str; 2] = ["OsmSchema-V0.6", "DenseNodes"];
/// Has the nodes' positions in the ways, and leaves out most nodes.
const LOCATIONS_ON_WAYS: &str = "LocationsOnWays";

pub fn read(osm: &[u8], mut each: impl FnMut(Element)) -> Result<(), String> {
    let damaged = |e: osmpbf::Error| format!("the PBF file is damaged: {e}");
    let mut rest = osm;
    // One reader a block: a reader of them all takes a file cut within a block's length for a whole one.
    loop {
        let blob = BlobReader::new(&mut rest).next().ok_or("the PBF file is cut short")?;
        match blob.map_err(damaged)?.decode().map_err(damaged)? {
            BlobDecode::OsmHeader(header) => {
                let unknown = header.required_features().iter().find(|feature| !KNOWN.contains(&feature.as_str()));
                if let Some(feature) = unknown.or_else(|| header.optional_features().iter().find(|feature| *feature == LOCATIONS_ON_WAYS)) {
                    return Err(format!("the PBF file is of a kind that is not read: {feature}"));
                }
                if let Some(of) = header.bbox() {
                    // whichever of the two a writer calls the top
                    let (south, north) = (of.bottom.min(of.top), of.bottom.max(of.top));
                    each(on_earth(Element::Bounds { south, west: of.left, north, east: of.right })?);
                }
            }
            BlobDecode::OsmData(block) => {
                for raw in block.elements() {
                    if let Some(element) = element(&raw, block.raw_stringtable())? {
                        each(on_earth(element)?);
                    }
                }
            }
            BlobDecode::Unknown(kind) => return Err(format!("the PBF file has a block of no known kind: {kind}")),
        }
        if rest.is_empty() {
            return Ok(());
        }
    }
}

/// A node or a way, whose tags are places in the block's `texts`; none for a relation.
fn element(raw: &Raw, texts: &[Vec<u8>]) -> Result<Option<Element>, String> {
    Ok(Some(match raw {
        Raw::Node(node) => {
            let tags = tags(node.raw_tags().map(|(k, v)| (k as usize, v as usize)), texts).ok_or_else(|| lost("node", node.id()))?;
            Element::Node { id: NodeID(node.id()), lon: node.lon(), lat: node.lat(), tags, version: node.info().version() }
        }
        Raw::DenseNode(node) => {
            let tags = tags(node.raw_tags().map(|(k, v)| (k as usize, v as usize)), texts).ok_or_else(|| lost("node", node.id()))?;
            Element::Node { id: NodeID(node.id()), lon: node.lon(), lat: node.lat(), tags, version: node.info().map(|info| info.version()) }
        }
        Raw::Way(way) => {
            let tags = tags(way.raw_tags().map(|(k, v)| (k as usize, v as usize)), texts).ok_or_else(|| lost("way", way.id()))?;
            Element::Way { id: WayID(way.id()), nodes: way.refs().map(NodeID).collect(), tags, version: way.info().version() }
        }
        Raw::Relation(_) => return Ok(None),
    }))
}

/// The library's own tags stop at the first whose text is not there.
fn tags(at: impl Iterator<Item = (usize, usize)>, texts: &[Vec<u8>]) -> Option<Tags> {
    let text = |at: usize| texts.get(at).and_then(|text| std::str::from_utf8(text).ok()).map(str::to_owned);
    at.map(|(key, value)| Some((text(key)?, text(value)?))).collect()
}

fn lost(kind: &str, id: i64) -> String {
    format!("the PBF file is damaged: it lacks the text of a tag of {kind} {id}")
}
