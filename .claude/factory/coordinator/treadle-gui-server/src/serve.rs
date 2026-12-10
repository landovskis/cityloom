//! A thin blocking adapter between `tiny_http` and the pure `http` types.

use std::net::SocketAddr;
use std::sync::Arc;

use crate::http::{Guard, Req, Resp};

/// Why the server could not start.
#[derive(Debug)]
pub struct ServeError(pub String);

impl std::fmt::Display for ServeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ServeError {}

/// A running server, for tests to stop.
pub struct Handle {
    server: Arc<tiny_http::Server>,
    port: u16,
    thread: std::thread::JoinHandle<()>,
}

impl Handle {
    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn stop(self) {
        self.server.unblock();
        let _ = self.thread.join();
    }
}

/// Binds `addr` (loopback only) and answers requests on a thread.
pub fn serve_on(addr: SocketAddr, handler: impl Fn(Req) -> Resp + Send + Sync + 'static) -> Result<Handle, ServeError> {
    if !addr.ip().is_loopback() {
        return Err(ServeError("refusing to bind a non-loopback address".into()));
    }
    let server = tiny_http::Server::http(addr).map_err(|e| ServeError(e.to_string()))?;
    let port = server.server_addr().to_ip().ok_or_else(|| ServeError("no IP address bound".into()))?.port();
    let server = Arc::new(server);
    let guard = Guard { port };
    let thread = {
        let server = Arc::clone(&server);
        std::thread::spawn(move || {
            for request in server.incoming_requests() {
                let resp = handle(&guard, &handler, &request);
                let _ = request.respond(to_tiny(resp));
            }
        })
    };
    Ok(Handle { server, port, thread })
}

/// Binds `addr` (loopback only) and serves until the process ends.
pub fn serve(addr: SocketAddr, handler: impl Fn(Req) -> Resp + Send + Sync + 'static) -> Result<(), ServeError> {
    let handle = serve_on(addr, handler)?;
    let _ = handle.thread.join();
    Ok(())
}

fn header(request: &tiny_http::Request, name: &'static str) -> Option<String> {
    request.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str().to_string())
}

fn handle(guard: &Guard, handler: &impl Fn(Req) -> Resp, request: &tiny_http::Request) -> Resp {
    let req = Req {
        method: request.method().as_str().to_string(),
        path: request.url().to_string(),
        host: header(request, "Host"),
        origin: header(request, "Origin"),
        authorization: header(request, "Authorization"),
    };
    match guard.check(&req) {
        Ok(()) => handler(req),
        Err(resp) => resp,
    }
}

fn to_tiny(resp: Resp) -> tiny_http::Response<std::io::Cursor<Vec<u8>>> {
    let mut out = tiny_http::Response::from_data(resp.body).with_status_code(resp.status);
    for (k, v) in resp.headers {
        if let Ok(h) = tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()) {
            out.add_header(h);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    fn ok(_: Req) -> Resp {
        Resp { status: 200, headers: vec![], body: b"hello".to_vec() }
    }

    #[test]
    fn serve_refuses_a_non_loopback_address() {
        assert!(serve("0.0.0.0:0".parse().unwrap(), ok).is_err());
        assert!(serve("192.168.1.10:0".parse().unwrap(), ok).is_err());
        assert!(serve_on("0.0.0.0:0".parse().unwrap(), ok).is_err());
    }

    fn get(port: u16, host: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn a_real_request_is_guarded_by_host() {
        let h = serve_on("127.0.0.1:0".parse().unwrap(), ok).unwrap();
        let port = h.port();
        let bad = get(port, "evil.test");
        assert!(bad.starts_with("HTTP/1.1 403"), "{bad}");
        assert!(!bad.contains("evil"));
        let good = get(port, &format!("127.0.0.1:{port}"));
        assert!(good.starts_with("HTTP/1.1 200"), "{good}");
        assert!(good.ends_with("hello"));
        h.stop();
    }
}
