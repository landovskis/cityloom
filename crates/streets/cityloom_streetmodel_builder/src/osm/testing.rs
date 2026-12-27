//! Writes small PBF files for the tests, broken ones too.

use super::MemberKind;

/// An id, a latitude, a longitude, the tags and the version, 0 for none.
type Node = (i64, f64, f64, Vec<(&'static str, &'static str)>, i32);
/// An id, the nodes, the tags and the version, 0 for none.
type Way = (i64, Vec<i64>, Vec<(&'static str, &'static str)>, i32);
/// An id, the members (kind, id and role) and the tags.
type Relation = (i64, Vec<(MemberKind, i64, &'static str)>, Vec<(&'static str, &'static str)>);

#[derive(Default)]
pub struct Pbf {
    /// The south, west, north and east of the box its header says.
    pub header_box: Option<[f64; 4]>,
    pub nodes: Vec<Node>,
    pub ways: Vec<Way>,
    /// The nodes in one list, as most files have them.
    pub dense: bool,
    pub relations: Vec<Relation>,
    /// Without the texts its tags point at.
    pub no_texts: bool,
    /// What its header says a reader must know of, and may, beside the usual.
    pub required: Option<&'static str>,
    pub optional: Option<&'static str>,
}

/// A number as protocol buffers write it.
fn varint(mut n: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    while n >= 0x80 {
        bytes.push(n as u8 | 0x80);
        n >>= 7;
    }
    bytes.push(n as u8);
    bytes
}

/// A number that may be below zero, as protocol buffers write it short.
fn signed(n: i64) -> Vec<u8> {
    varint(((n << 1) ^ (n >> 63)) as u64)
}

fn number(field: u64, value: Vec<u8>) -> Vec<u8> {
    [varint(field << 3), value].concat()
}

fn bytes(field: u64, value: &[u8]) -> Vec<u8> {
    [varint(field << 3 | 2), varint(value.len() as u64), value.to_vec()].concat()
}

fn list(field: u64, values: impl IntoIterator<Item = Vec<u8>>) -> Vec<u8> {
    bytes(field, &values.into_iter().flatten().collect::<Vec<u8>>())
}

/// Each number less the one before it.
fn steps(numbers: impl IntoIterator<Item = i64>) -> Vec<Vec<u8>> {
    let mut last = 0;
    numbers.into_iter().map(|n| signed(n - std::mem::replace(&mut last, n))).collect()
}

/// A block of a file: how long its header is, the header, the content.
fn block(kind: &str, content: &[u8]) -> Vec<u8> {
    let content = [bytes(1, content), number(2, varint(content.len() as u64))].concat();
    let header = [bytes(1, kind.as_bytes()), number(3, varint(content.len() as u64))].concat();
    [(header.len() as u32).to_be_bytes().to_vec(), header, content].concat()
}

fn e7(degrees: f64) -> i64 {
    (degrees * 1e7).round() as i64
}

pub fn pbf(file: &Pbf) -> Vec<u8> {
    let mut texts: Vec<&str> = vec![""];
    let mut text = |t: &'static str| {
        texts.push(t);
        varint(texts.len() as u64 - 1)
    };
    let keys_and_values = |text: &mut dyn FnMut(&'static str) -> Vec<u8>, tags: &[(&'static str, &'static str)]| -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
        tags.iter().map(|(k, v)| (text(k), text(v))).unzip()
    };
    let info = |version: i32| if version == 0 { Vec::new() } else { bytes(4, &number(1, varint(version as u64))) };

    let mut group = Vec::new();
    if file.dense {
        let texts = file.nodes.iter().flat_map(|(.., tags, _)| {
            let (keys, values) = keys_and_values(&mut text, tags);
            keys.into_iter().zip(values).flat_map(|(k, v)| [k, v]).chain([varint(0)]).collect::<Vec<_>>()
        });
        let texts = list(10, texts.collect::<Vec<_>>());
        // the reader wants the time, the changeset and the user beside each version
        let versions = list(1, file.nodes.iter().map(|node| varint(node.4 as u64)));
        let others = (2..=5).flat_map(|field| list(field, file.nodes.iter().map(|_| varint(0))));
        let versions = bytes(5, &versions.into_iter().chain(others).collect::<Vec<u8>>());
        let ids = list(1, steps(file.nodes.iter().map(|node| node.0)));
        let lats = list(8, steps(file.nodes.iter().map(|node| e7(node.1))));
        let lons = list(9, steps(file.nodes.iter().map(|node| e7(node.2))));
        group.extend(bytes(2, &[ids, versions, lats, lons, texts].concat()));
    } else {
        for (id, lat, lon, tags, version) in &file.nodes {
            let (keys, values) = keys_and_values(&mut text, tags);
            let node = [number(1, signed(*id)), list(2, keys), list(3, values), info(*version), number(8, signed(e7(*lat))), number(9, signed(e7(*lon)))];
            group.extend(bytes(1, &node.concat()));
        }
    }
    let mut groups = bytes(2, &group);
    for (id, nodes, tags, version) in &file.ways {
        let (keys, values) = keys_and_values(&mut text, tags);
        let way = [number(1, varint(*id as u64)), list(2, keys), list(3, values), info(*version), list(8, steps(nodes.iter().copied()))];
        groups.extend(bytes(2, &bytes(3, &way.concat())));
    }
    for (id, members, tags) in &file.relations {
        let (keys, values) = keys_and_values(&mut text, tags);
        let roles: Vec<Vec<u8>> = members.iter().map(|&(_, _, role)| text(role)).collect();
        let ids = steps(members.iter().map(|member| member.1));
        let kinds = members.iter().map(|member| varint(member.0 as u64));
        let relation = [number(1, varint(*id as u64)), list(2, keys), list(3, values), list(8, roles), list(9, ids), list(10, kinds)];
        groups.extend(bytes(2, &bytes(4, &relation.concat())));
    }
    let kept = if file.no_texts { 1 } else { texts.len() };
    let table: Vec<u8> = texts[..kept].iter().flat_map(|t| bytes(1, t.as_bytes())).collect();

    let nano = |degrees: f64| signed(e7(degrees) * 100);
    let header_box = file
        .header_box
        .map(|[south, west, north, east]| bytes(1, &[number(1, nano(west)), number(2, nano(east)), number(3, nano(north)), number(4, nano(south))].concat()));
    let feature = |field: u64, name: Option<&str>| name.map(|name| bytes(field, name.as_bytes())).unwrap_or_default();
    let features = [bytes(4, b"OsmSchema-V0.6"), bytes(4, b"DenseNodes"), feature(4, file.required), feature(5, file.optional)].concat();
    let header = [header_box.unwrap_or_default(), features].concat();
    [block("OSMHeader", &header), block("OSMData", &[bytes(1, &table), groups].concat())].concat()
}
