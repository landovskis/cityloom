//! The port to the GUI server: one read-only GET that returns the JSON body.

use std::future::Future;

/// Why a GET gave no usable body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiFailure {
    /// The request never completed (server down, network).
    Unreachable,
    /// The server answered 503 "store busy".
    Busy,
    /// Any other non-success status.
    Status(u16),
    /// A success status whose body was not the expected JSON.
    Malformed,
}

impl ApiFailure {
    /// The failure for a non-success HTTP status.
    pub fn from_status(status: u16) -> ApiFailure {
        match status {
            503 => ApiFailure::Busy,
            other => ApiFailure::Status(other),
        }
    }
}

/// Read-only access to the API. The browser implementation uses `fetch` (which is asynchronous, so
/// the port is too); tests use a fake that answers at once.
pub trait Api {
    fn get_json(&self, path: &str) -> impl Future<Output = Result<String, ApiFailure>>;
}
