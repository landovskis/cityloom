use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// An OpenStreetMap way, by its id, with the version OpenStreetMap had of it when the data was read, when that is known.
/// Two refs are equal only if their versions are too: to ask whether a road was made from a way, compare `id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct WayRef {
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<i32>,
}

impl WayRef {
    /// A way whose version is not known.
    pub fn new(id: i64) -> WayRef {
        WayRef { id, version: None }
    }

    pub fn with_version(id: i64, version: i32) -> WayRef {
        WayRef { id, version: Some(version) }
    }
}

/// An OpenStreetMap node, by its id, with the version OpenStreetMap had of it when the data was read, when that is known.
/// Two refs are equal only if their versions are too: to ask whether a node was made from an OSM node, compare `id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NodeRef {
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<i32>,
}

impl NodeRef {
    /// A node whose version is not known.
    pub fn new(id: i64) -> NodeRef {
        NodeRef { id, version: None }
    }

    pub fn with_version(id: i64, version: i32) -> NodeRef {
        NodeRef { id, version: Some(version) }
    }
}

/// An OpenStreetMap way (of a street) or node (of a junction) that a place the city keeps was made from, and the
/// version it had when the data was read. Unlike `OsmRef`, it does not say which of the two it is: the place does.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SourceRef {
    pub id: i64,
    pub version: Option<i32>,
}

/// An OpenStreetMap way a road or a bike track was read from: its id, the version it had when it was read, and all
/// its tags as OpenStreetMap has them, before the importer reads any of them otherwise.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceWay {
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<i32>,
    pub tags: BTreeMap<String, String>,
}

/// A thing in OpenStreetMap that a road or a node was made from: a way or a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsmRef {
    Way(WayRef),
    Node(NodeRef),
}

impl OsmRef {
    /// The OSM id, which is only unique among the ways or among the nodes.
    pub fn id(self) -> i64 {
        match self {
            OsmRef::Way(w) => w.id,
            OsmRef::Node(n) => n.id,
        }
    }
}

impl From<WayRef> for OsmRef {
    fn from(w: WayRef) -> Self {
        OsmRef::Way(w)
    }
}

impl From<NodeRef> for OsmRef {
    fn from(n: NodeRef) -> Self {
        OsmRef::Node(n)
    }
}

impl From<WayRef> for i64 {
    fn from(w: WayRef) -> Self {
        w.id
    }
}

impl From<NodeRef> for i64 {
    fn from(n: NodeRef) -> Self {
        n.id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_and_a_node_of_one_id_are_not_the_same_thing() {
        assert_ne!(OsmRef::from(WayRef::new(1)), OsmRef::from(NodeRef::new(1)));
        assert_eq!(OsmRef::from(NodeRef::new(1)).id(), 1);
    }

    #[test]
    fn a_source_way_is_kept_with_its_version_and_all_its_tags() {
        let way = SourceWay { id: 7, version: Some(3), tags: BTreeMap::from([("highway".into(), "residential".into())]) };
        let json = serde_json::to_string(&way).unwrap();
        assert_eq!(json, r#"{"id":7,"version":3,"tags":{"highway":"residential"}}"#);
        assert_eq!(serde_json::from_str::<SourceWay>(&json).unwrap(), way);
        assert_eq!(serde_json::to_string(&SourceWay { version: None, ..way }).unwrap(), r#"{"id":7,"tags":{"highway":"residential"}}"#);
    }
}
