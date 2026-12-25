#![allow(dead_code)]
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use cityloom_streetmodel_builder::city::City;
use cityloom_streetmodel_builder::metro_index::Grid;
use cityloom_streetmodel_builder::progress::testing::SharedBuf;
use cityloom_streetmodel_builder::progress::{Progress, Spec};
use cityloom_streetmodel_builder::tiles::{CityGrid, Margin};

/// Montréal's grid and margin, as they were before they came from a file.
pub const MONTREAL_GRID: Grid = Grid { lon0: -74.4, lat0: 45.2, dlon: 0.0257, dlat: 0.018, nx: 51, ny: 34 };
pub const MONTREAL_MARGIN: Margin = Margin { lon: 0.0064, lat: 0.0045 };

/// Montréal as a config gives it, its extract at an address nothing listens on.
pub fn montreal() -> City {
    City {
        id: "montreal".into(),
        extract_url: "http://127.0.0.1:1/quebec-latest.osm.pbf".into(),
        tiles: "metro".into(),
        grid: CityGrid { west: -74.4, south: 45.2, tile_width: 0.0257, tile_height: 0.018, columns: 51, rows: 34 },
        margin: MONTREAL_MARGIN,
        prebuilt: true,
        listed: None,
        more_extract_urls: Vec::new(),
    }
}

/// A made-up city's config, valid as the file `cities/testville.toml`. The margin is about 630 m by 670 m.
pub const TESTVILLE: &str = r#"
id = "testville"
extract_url = "http://127.0.0.1:1/extracts/testville-latest.osm.pbf"

[grid]
west = 10.0
south = 45.0
tile_width = 0.02
tile_height = 0.015
columns = 3
rows = 2

[margin]
lon = 0.008
lat = 0.006
"#;

/// Writes `root/cities/<id>.toml`; returns its path.
pub fn write_city(root: &Path, id: &str, text: &str) -> PathBuf {
    let dir = root.join("cities");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{id}.toml"));
    fs::write(&path, text).unwrap();
    path
}

/// `TESTVILLE` for another id, so with its own extract and tiles folder too.
pub fn city_named(id: &str) -> String {
    TESTVILLE.replace("testville", id).replace("\n[grid]", &format!("tiles = \"metro-{id}\"\n\n[grid]"))
}

/// A script named `name` in `dir` that appends its arguments, one invocation per line, to `dir/<name>.log` and then
/// runs `body` (shell, `$LOG` is that file). Returns the directory to put on a command line as the program's path.
/// A shell writes the script, so this process never holds it open for writing: Linux would not run it ("Text file busy")
/// while a child that another test thread had just forked still held that open file.
pub fn fake_tool(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    let log = dir.join(format!("{name}.log"));
    let script = format!("#!/bin/sh\nLOG='{}'\necho \"$@\" >> \"$LOG\"\n{body}\n", log.display());
    let mut shell = Command::new("/bin/sh").args(["-c", "cat > \"$0\" && chmod 755 \"$0\""]).arg(&path).stdin(Stdio::piped()).spawn().unwrap();
    // The pipe is closed once written, which ends `cat`.
    shell.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    assert!(shell.wait().unwrap().success(), "cannot write {}", path.display());
    path
}

pub fn calls(dir: &Path, name: &str) -> Vec<String> {
    fs::read_to_string(dir.join(format!("{name}.log"))).unwrap_or_default().lines().map(str::to_string).collect()
}

/// A `Progress` that writes plain lines to a shared buffer and keeps its logs under `dir/logs`.
pub fn quiet_progress(specs: Vec<Spec>, dir: &Path) -> (Progress, SharedBuf) {
    let sink = SharedBuf::default();
    let clock = Arc::new(|| 0.0);
    let progress = Progress::with(specs, dir.join("logs"), dir.to_path_buf(), Box::new(sink.clone()), false, clock);
    (progress, sink)
}

/// What a test server was asked.
pub struct Request {
    pub path: String,
    /// `N` of a `Range: bytes=N-` header.
    pub range_from: Option<u64>,
    /// The `Host` header, `127.0.0.1:port`: what a test writes an absolute address from.
    pub host: String,
    /// The `Accept-Encoding` header.
    pub accept_encoding: Option<String>,
}

pub enum Reply {
    /// `content_length` is what the header says; it may be larger than the body sent, to make a truncated answer.
    Body {
        status: u16,
        body: Vec<u8>,
        content_length: Option<usize>,
    },
    /// A 302 to this address, which may be relative.
    Redirect(String),
    Status(u16),
}

fn read_request(stream: &TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let path = line.split_whitespace().nth(1)?.to_string();
    let (mut range_from, mut host, mut accept_encoding) = (None, String::new(), None);
    loop {
        line.clear();
        reader.read_line(&mut line).ok()?;
        let header = line.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            let value = value.trim();
            match name.to_ascii_lowercase().as_str() {
                "range" => range_from = value.strip_prefix("bytes=").and_then(|v| v.strip_suffix('-')).and_then(|v| v.parse().ok()),
                "host" => host = value.to_string(),
                "accept-encoding" => accept_encoding = Some(value.to_string()),
                _ => {}
            }
        }
    }
    Some(Request { path, range_from, host, accept_encoding })
}

fn answer(mut stream: TcpStream, reply: Reply) {
    let head = |status: u16| {
        let reason = match status {
            200 => "OK",
            206 => "Partial Content",
            302 => "Found",
            404 => "Not Found",
            416 => "Range Not Satisfiable",
            _ => "Other",
        };
        format!("HTTP/1.1 {status} {reason}\r\n")
    };
    let _ = match reply {
        Reply::Body { status, body, content_length } => {
            let mut out = head(status);
            if let Some(length) = content_length {
                out.push_str(&format!("Content-Length: {length}\r\n"));
            }
            out.push_str("Connection: close\r\n\r\n");
            stream.write_all(out.as_bytes()).and_then(|()| stream.write_all(&body))
        }
        Reply::Redirect(to) => stream.write_all(format!("{}Location: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", head(302)).as_bytes()),
        Reply::Status(status) => stream.write_all(format!("{}Content-Length: 0\r\nConnection: close\r\n\r\n", head(status)).as_bytes()),
    };
    let _ = stream.flush();
}

/// A one-thread-per-connection HTTP server on 127.0.0.1 for the download tests. `handler(request)` answers each
/// request. Returns the address (`http://127.0.0.1:port`) and the accepting thread, which runs until the test ends.
pub fn serve(handler: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let handler = Arc::new(handler);
    let thread = std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let handler = Arc::clone(&handler);
            std::thread::spawn(move || {
                if let Some(request) = read_request(&stream) {
                    answer(stream, handler(&request));
                }
            });
        }
    });
    (address, thread)
}
