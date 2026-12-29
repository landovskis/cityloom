//! Small GTFS feeds written here, shared by the reader's tests. The zips are "stored" (uncompressed), made by hand.
// Each test program uses a part of this.
#![allow(dead_code)]
use std::collections::BTreeMap;
use std::path::Path;

use cityloom_transitmodel::Feed;
use cityloom_transitmodel::schedule::TransitNetwork;
use cityloom_transitmodel_builder::gtfs::{self, GtfsError};
use time::Date;
use time::macros::date;

pub const MONDAY: Date = date!(2026 - 01 - 05);

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

pub fn zip(files: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, content) in files {
        let offset = out.len() as u32;
        let crc = crc32(content);
        let size = content.len() as u32;
        let name_len = name.len() as u16;
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend(20u16.to_le_bytes());
        out.extend([0u8; 2 + 2 + 2]);
        out.extend(0x21u16.to_le_bytes());
        out.extend(crc.to_le_bytes());
        out.extend(size.to_le_bytes());
        out.extend(size.to_le_bytes());
        out.extend(name_len.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(name.as_bytes());
        out.extend(content);

        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        central.extend([0u8; 2 + 2 + 2]);
        central.extend(0x21u16.to_le_bytes());
        central.extend(crc.to_le_bytes());
        central.extend(size.to_le_bytes());
        central.extend(size.to_le_bytes());
        central.extend(name_len.to_le_bytes());
        central.extend([0u8; 2 + 2 + 2 + 2 + 4]);
        central.extend(offset.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let central_offset = out.len() as u32;
    let count = files.len() as u16;
    out.extend(&central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(central_offset.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

pub fn hms(secs: u32) -> String {
    format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

pub const H: u32 = 3600;

pub const CAL: &str = "service_id,monday,tuesday,wednesday,thursday,friday,saturday,sunday,start_date,end_date\n";

/// The feed the tests' zips are said to be of.
pub fn feed() -> Feed {
    Feed {
        id: "f-test~metro".into(),
        url: "http://example.test/gtfs.zip".into(),
        agency: "Agency".into(),
        licence: "CC BY 4.0".into(),
        licence_url: "https://agency.example/licence".into(),
        credit: None,
    }
}

/// The bytes of a zip read into its transit network, with a scratch directory of its own.
pub fn transform_bytes(bytes: &[u8], from: Date) -> Result<TransitNetwork, GtfsError> {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let zip = dir.path().join("feed.zip");
    std::fs::write(&zip, bytes).expect("the zip is written");
    let scratch = dir.path().join("scratch");
    std::fs::create_dir(&scratch).expect("a scratch directory");
    let result = gtfs::transform(&zip, &scratch, from, &feed());
    assert_eq!(left_in(&scratch), 0, "no scratch file is left");
    result
}

pub fn left_in(dir: &Path) -> usize {
    std::fs::read_dir(dir).expect("the scratch directory").count()
}

/// A feed in files: one agency, one route R1 and stops A, B, C, with the weekday service WK all of 2026.
pub struct Files(pub BTreeMap<String, Vec<u8>>);

impl Files {
    pub fn new() -> Files {
        let mut f = Files(BTreeMap::new());
        f.set("agency.txt", "agency_id,agency_name,agency_url,agency_timezone\nA1,Metro,http://example.test,America/Montreal\n");
        f.set("routes.txt", "route_id,agency_id,route_short_name,route_long_name,route_type\nR1,A1,10,Main Street,3\n");
        f.set("stops.txt", "stop_id,stop_name,stop_lat,stop_lon\nA,Alpha,45.0,-73.0\nB,Bravo,45.1,-73.1\nC,Charlie,45.2,-73.2\n");
        f.set("trips.txt", "route_id,service_id,trip_id,direction_id\n");
        f.set("stop_times.txt", "trip_id,arrival_time,departure_time,stop_id,stop_sequence\n");
        f.set("calendar.txt", &format!("{CAL}WK,1,1,1,1,1,0,0,20260101,20261231\n"));
        f
    }

    pub fn set(&mut self, name: &str, content: &str) -> &mut Files {
        self.set_bytes(name, content.as_bytes())
    }

    pub fn set_bytes(&mut self, name: &str, content: &[u8]) -> &mut Files {
        self.0.insert(name.to_string(), content.to_vec());
        self
    }

    pub fn append(&mut self, name: &str, rows: &str) -> &mut Files {
        self.0.get_mut(name).expect("the file exists").extend_from_slice(rows.as_bytes());
        self
    }

    pub fn without(&mut self, name: &str) -> &mut Files {
        self.0.remove(name);
        self
    }

    /// A trip of route R1 with its stops and their times in seconds, the first one's departure being its start.
    pub fn trip(&mut self, service: &str, id: &str, direction: u8, stops: &[(&str, u32)]) -> &mut Files {
        self.trip_of("R1", service, id, direction, stops)
    }

    pub fn trip_of(&mut self, route: &str, service: &str, id: &str, direction: u8, stops: &[(&str, u32)]) -> &mut Files {
        self.append("trips.txt", &format!("{route},{service},{id},{direction}\n"));
        for (i, (stop, secs)) in stops.iter().enumerate() {
            let t = hms(*secs);
            self.append("stop_times.txt", &format!("{id},{t},{t},{stop},{}\n", i + 1));
        }
        self
    }

    /// A trip over A then B, ten minutes apart, starting at `start`.
    pub fn ab(&mut self, service: &str, id: &str, start: u32) -> &mut Files {
        self.trip(service, id, 0, &[("A", start), ("B", start + 600)])
    }

    pub fn zip(&self) -> Vec<u8> {
        zip(&self.0)
    }

    pub fn result(&self) -> Result<TransitNetwork, GtfsError> {
        transform_bytes(&self.zip(), MONDAY)
    }

    pub fn network_from(&self, from: Date) -> TransitNetwork {
        transform_bytes(&self.zip(), from).expect("the feed is read")
    }

    pub fn network(&self) -> TransitNetwork {
        self.network_from(MONDAY)
    }
}
