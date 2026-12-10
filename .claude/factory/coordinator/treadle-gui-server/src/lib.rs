//! The Treadle GUI server: reads the coordinator store and answers the browser.

pub mod hidden;
pub mod http;
pub mod judging;
pub mod reader;
pub mod router;
pub mod serve;
#[cfg(test)]
mod testdb;
pub mod views;
