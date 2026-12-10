//! The read-only views the router serves, one module per page.

pub mod issue;
pub mod line;
pub mod overview;

use treadle_api::{Owner, PlaceName, Waiting};

use crate::reader::DecisionRow;

/// What a person waits for, in plain English.
pub(crate) fn waiting_detail(what: Waiting) -> &'static str {
    match what {
        Waiting::Decide => "Handed back: decide whether the code, the plan or a test is wrong",
        Waiting::Approve => "PR awaiting your approval on GitHub",
    }
}

/// An issue being worked on: someone owns it and it is neither closed nor handed back.
pub(crate) fn in_flight(row: &DecisionRow) -> bool {
    row.owner != Owner::None && !matches!(row.place, PlaceName::Closed | PlaceName::WaitingForPerson)
}
