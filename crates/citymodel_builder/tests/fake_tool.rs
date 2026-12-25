//! The stand-in programs of `support`: each can be run as soon as it is written, however many tests write and run theirs
//! at once.

#[allow(dead_code)]
mod support;

use std::process::Command;
use std::thread;

use support::fake_tool;

/// Linux refuses to run a file that any process holds open for writing ("Text file busy"), and a child one test thread
/// is starting holds whatever this process had open when it was forked, until it runs its own program.
#[test]
fn a_fake_tool_runs_while_other_threads_are_starting_theirs() {
    thread::scope(|threads| {
        for _ in 0..8 {
            threads.spawn(|| {
                let dir = tempfile::tempdir().unwrap();
                for n in 0..100 {
                    let tool = fake_tool(dir.path(), &format!("tool{n}"), "exit 0");
                    let status = Command::new(&tool).status().unwrap_or_else(|e| panic!("cannot run {}: {e}", tool.display()));
                    assert!(status.success());
                }
            });
        }
    });
}
