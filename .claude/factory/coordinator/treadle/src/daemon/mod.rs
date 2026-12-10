//! The daemon: one long-running process that wakes the loops Treadle owns.

#[cfg_attr(not(test), expect(dead_code))] // the daemon command (a later task) uses it; remove this then
pub mod start;

#[cfg_attr(not(test), expect(dead_code))] // the daemon command (a later task) uses it; remove this then
pub mod worker;

#[cfg_attr(not(test), expect(dead_code))] // the daemon command (a later task) uses it; remove this then
pub mod scheduler;

#[cfg_attr(not(test), expect(dead_code))] // the daemon command (a later task) uses it; remove this then
pub mod watchdog;

#[cfg_attr(not(test), expect(dead_code))] // the daemon command (a later task) uses it; remove this then
pub mod shutdown;

#[cfg_attr(not(test), expect(dead_code))] // the daemon command (a later task) uses it; remove this then
pub mod panic_hook;

#[cfg_attr(not(test), expect(dead_code))] // the daemon command (a later task) uses it; remove this then
pub mod receiver;

#[cfg_attr(not(test), expect(dead_code))] // the daemon command (a later task) uses it; remove this then
pub mod silent;

#[cfg_attr(not(test), expect(dead_code))] // the daemon command (a later task) uses it; remove this then
pub mod status;
