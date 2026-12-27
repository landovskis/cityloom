//! OpenStreetMap's XML.

use std::str::FromStr;

use roxmltree::{Document, Node};

use super::{Element, Member, MemberKind, NodeID, Tags, WayID, on_earth};

pub fn read(osm: &[u8], mut each: impl FnMut(Element)) -> Result<(), String> {
    let text = std::str::from_utf8(osm).map_err(|e| format!("the XML is not text: {e}"))?;
    let document = Document::parse(text).map_err(|e| format!("the XML cannot be read: {e}"))?;
    // what was deleted may have no position
    for node in document.descendants().filter(|node| node.attribute("visible") != Some("false")) {
        let element = match node.tag_name().name() {
            // a way may have a box of its own
            "bounds" if node.parent() == Some(document.root_element()) => Element::Bounds {
                south: attribute(node, "minlat")?,
                west: attribute(node, "minlon")?,
                north: attribute(node, "maxlat")?,
                east: attribute(node, "maxlon")?,
            },
            "node" => Element::Node {
                id: NodeID(attribute(node, "id")?),
                lon: attribute(node, "lon")?,
                lat: attribute(node, "lat")?,
                tags: tags(node)?,
                version: version(node),
            },
            "way" => {
                let nodes = children(node, "nd").map(|nd| attribute(nd, "ref").map(NodeID)).collect::<Result<_, _>>()?;
                Element::Way { id: WayID(attribute(node, "id")?), nodes, tags: tags(node)?, version: version(node) }
            }
            "relation" => {
                let members = children(node, "member").map(member).collect::<Result<_, _>>()?;
                Element::Relation { id: attribute(node, "id")?, members, tags: tags(node)? }
            }
            _ => continue,
        };
        each(on_earth(element)?);
    }
    Ok(())
}

fn member(of: Node) -> Result<Member, String> {
    let kind = match of.attribute("type") {
        Some("node") => MemberKind::Node,
        Some("way") => MemberKind::Way,
        Some("relation") => MemberKind::Relation,
        _ => return Err(unreadable(of, "type")),
    };
    Ok(Member { kind, id: attribute(of, "ref")?, role: of.attribute("role").unwrap_or_default().to_owned() })
}

fn children<'a, 'i: 'a>(of: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    of.children().filter(move |child| child.tag_name().name() == name)
}

fn attribute<T: FromStr>(of: Node, name: &str) -> Result<T, String> {
    of.attribute(name).and_then(|value| value.parse().ok()).ok_or_else(|| unreadable(of, name))
}

fn unreadable(of: Node, name: &str) -> String {
    let at = of.document().text_pos_at(of.range().start);
    format!("the XML's <{}> at line {} has no `{name}` that can be read", of.tag_name().name(), at.row)
}

fn version(of: Node) -> Option<i32> {
    of.attribute("version").and_then(|version| version.parse().ok())
}

fn tags(of: Node) -> Result<Tags, String> {
    children(of, "tag").map(|tag| Ok((attribute(tag, "k")?, attribute(tag, "v")?))).collect()
}
