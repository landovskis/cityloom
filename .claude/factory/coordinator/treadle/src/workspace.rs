//! The issue's workspace: its own git worktree `<worktrees>/clm-<n>`, set up for its flow, and the port it serves on.
//! A worktree somebody else made (the skills do) is adopted only as it is: clean, on the issue's branch and registered
//! with the main checkout. A worktree Treadle made but could not finish setting up is marked inside its private git
//! directory, where git never reports it as a change, and the next pass repeats the setup only.

use std::path::{Path, PathBuf};
use std::time::Duration;

use treadle_core::record::Flow;

use crate::config::Config;
use crate::git_host::GitHost;
use crate::shell::{Cmd, Shell};
use crate::store::{Step, Store};

/// The file in the worktree's private git directory that says Treadle made the worktree and has not finished
/// setting it up. It is written when the worktree is made and removed when setup succeeds. A worktree without it
/// was made by someone else (the skills do) and is adopted as it is.
const MARKER: &str = "treadle-setup-pending";
/// The lease name of a setup (one heavy step of the issue).
const SETUP_STEP: &str = "setup";
/// Where the port search starts: `20000 + the issue's number`.
const PORT_BASE: u16 = 20000;
/// A setup command (`npm ci`, `just setup`) may take this long before it is a failure.
const SETUP_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// The lease on a setup: longer than every command it runs, so a lease that outlives a killed pass still ends.
const SETUP_LEASE_SECONDS: i64 = 2 * 3600;
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
/// How much of a failed command's standard error goes into the reason.
const REASON_CHARS: usize = 500;

/// The issue a workspace is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkIssue {
    /// The identifier, `CLM-<n>`.
    pub key: String,
    pub branch: String,
    pub flow: Flow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    pub dir: PathBuf,
    pub port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceProblem {
    /// A person has to look: why, in words.
    HandBack(String),
    /// Setup cannot start because the heavy steps are at their limit; try again on the next pass. Nothing was made or run.
    Busy,
    /// Git, the store or the disk failed; not about this issue, so not a hand-back.
    Error(String),
}

/// `CLM-<n>` to `<n>`.
fn issue_number(key: &str) -> Option<u32> {
    let digits = key.strip_prefix("CLM-")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// Whether a variable of the parent's environment reaches host commands (Ruling 3): the search path and home, the
/// language, the temporary folder, the toolchains' own settings, the issue's database and port. No token of any
/// service is on the list.
fn allowed_name(name: &str) -> bool {
    matches!(name, "PATH" | "HOME" | "LANG" | "TMPDIR" | "E2E_PORT" | "DATABASE_URL")
        || name.starts_with("NODE_")
        || name.starts_with("CARGO_")
        || name.starts_with("RUSTUP_")
}

/// The only environment a host command of the issue's gets: `parent` filtered by [`allowed_name`], and the issue's
/// own `E2E_PORT` (an inherited one is replaced).
pub(crate) fn filtered_env(parent: impl IntoIterator<Item = (String, String)>, port: u16) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = parent.into_iter().filter(|(name, _)| allowed_name(name) && name != "E2E_PORT").collect();
    env.push(("E2E_PORT".to_string(), port.to_string()));
    env
}

/// The setup of a flow: program, arguments and working directory relative to the worktree.
fn setup_commands(flow: Flow) -> Option<Vec<(&'static str, &'static [&'static str], &'static str)>> {
    match flow {
        Flow::Docs => Some(vec![("npm", &["ci"], "tests/e2e"), ("just", &["setup-docs"], "")]),
        Flow::Tests => Some(vec![("just", &["setup"], "")]),
        Flow::Code => None,
    }
}

/// Whether something listens on `port` (`lsof` lists it and exits 0).
fn listening(shell: &dyn Shell, port: u16) -> bool {
    let mut cmd = Cmd::new("lsof", &["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN"], PROBE_TIMEOUT);
    cmd.env_only = Some(std::env::vars().filter(|(name, _)| name == "PATH").collect());
    let out = shell.run(&cmd);
    out.status == Some(0) && !out.stdout.trim().is_empty()
}

fn has_room(store: &Store, limit: u32, now: i64) -> Result<bool, WorkspaceProblem> {
    let running = store.running_heavy(now).map_err(|e| WorkspaceProblem::Error(e.to_string()))?;
    Ok(running < limit)
}

/// Makes or adopts the issue's workspace `<worktrees>/clm-<n>` and gives it its port. `git` works in the main
/// checkout; `shell` runs the setup commands and the port probe. `now` is seconds since the Unix epoch.
///
/// - An existing directory is adopted only as a registered worktree of the main checkout, on the issue's branch,
///   and clean (untracked files count). A worktree Treadle made whose setup did not finish (marked) skips the
///   cleanliness test, since the setup it left half-done may have written files, and has its setup run again.
/// - Otherwise the branch must be on neither origin nor in a worktree already; the worktree is made from
///   `origin/<base>` and set up by flow. Nothing is pushed.
/// - Setup is a heavy step: with the limit reached the answer is [`WorkspaceProblem::Busy`] and nothing was run.
pub fn ensure_workspace(git: &GitHost, shell: &dyn Shell, store: &mut Store, cfg: &Config, issue: &WorkIssue, now: i64) -> Result<Workspace, WorkspaceProblem> {
    let hand_back = |why: String| Err(WorkspaceProblem::HandBack(why));
    let error = |why: &dyn std::fmt::Display| WorkspaceProblem::Error(why.to_string());
    let Some(number) = issue_number(&issue.key) else { return hand_back(format!("{:?} is not an issue identifier like CLM-12", issue.key)) };
    let Some(commands) = setup_commands(issue.flow) else { return hand_back(format!("{} is in the code flow, which has no workspace here", issue.key)) };
    let heavy_limit = cfg.implement().map_err(|problems| WorkspaceProblem::Error(problems.join("; ")))?.heavy_limit;
    let dir = cfg.worktrees.join(format!("clm-{number}"));

    let (marker, pending) = if std::fs::symlink_metadata(&dir).is_err() {
        if !has_room(store, heavy_limit, now)? {
            return Err(WorkspaceProblem::Busy);
        }
        let marker = make(git, cfg, issue, &dir)?;
        (marker, true)
    } else {
        let marker = adopt(git, cfg, issue, &dir)?;
        let pending = marker.exists();
        if pending && !has_room(store, heavy_limit, now)? {
            return Err(WorkspaceProblem::Busy);
        }
        (marker, pending)
    };

    let port = store.port_for(&issue.key, PORT_BASE, &|port| listening(shell, port)).map_err(|e| error(&e))?;
    if pending {
        setup(shell, store, &issue.key, &dir, &commands, port, now)?;
        std::fs::remove_file(&marker).map_err(|e| WorkspaceProblem::Error(format!("could not remove {}: {e}", marker.display())))?;
    }
    Ok(Workspace { dir, port })
}

/// Checks an existing directory is the issue's worktree; returns where its setup marker would be.
fn adopt(git: &GitHost, cfg: &Config, issue: &WorkIssue, dir: &Path) -> Result<PathBuf, WorkspaceProblem> {
    let hand_back = |why: String| Err(WorkspaceProblem::HandBack(why));
    let error = |why: &dyn std::fmt::Display| WorkspaceProblem::Error(why.to_string());
    if std::fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_symlink()) {
        return hand_back(format!("{} is a symbolic link, not a worktree", dir.display()));
    }
    let real = std::fs::canonicalize(dir).map_err(|e| error(&e))?;
    if std::fs::canonicalize(&cfg.main_checkout).is_ok_and(|main| main == real) {
        return hand_back(format!("{} is the main checkout, not a worktree of it", dir.display()));
    }
    let listed = git.worktrees().map_err(|e| error(&e))?;
    if !listed.iter().any(|(path, _)| std::fs::canonicalize(path).is_ok_and(|p| p == real)) {
        return hand_back(format!("{} exists but is not a worktree of the main checkout", dir.display()));
    }
    let wt = GitHost { shell: git.shell, repo: dir.to_path_buf() };
    let on = wt.current_branch().map_err(|e| error(&e))?;
    if on != issue.branch {
        let shown = if on.is_empty() { "no branch (detached)".to_string() } else { format!("branch {on}") };
        return hand_back(format!("{} is on {shown}, not {}", dir.display(), issue.branch));
    }
    let marker = wt.git_dir().map_err(|e| error(&e))?.join(MARKER);
    if !marker.exists() && !wt.status_clean().map_err(|e| error(&e))? {
        return hand_back(format!("{} is not clean: it has uncommitted or untracked files", dir.display()));
    }
    Ok(marker)
}

/// Makes the worktree of a new branch from `origin/<base>` and marks it as not yet set up; returns the marker.
fn make(git: &GitHost, cfg: &Config, issue: &WorkIssue, dir: &Path) -> Result<PathBuf, WorkspaceProblem> {
    let hand_back = |why: String| Err(WorkspaceProblem::HandBack(why));
    let error = |why: &dyn std::fmt::Display| WorkspaceProblem::Error(why.to_string());
    git.fetch().map_err(|e| error(&e))?;
    let branch = &issue.branch;
    if git.rev_parse(&format!("refs/remotes/origin/{branch}")).is_ok() {
        return hand_back(format!("branch {branch} is already on origin, so it is not a new workspace's branch"));
    }
    if git.rev_parse(&format!("refs/heads/{branch}")).is_ok() {
        let held = git.worktrees().map_err(|e| error(&e))?.into_iter().find(|(_, on)| on.as_deref() == Some(branch.as_str()));
        return hand_back(match held {
            Some((path, _)) => format!("branch {branch} is already checked out in the worktree {path}"),
            None => format!("branch {branch} already exists in the main checkout"),
        });
    }
    git.worktree_add(dir, branch, &format!("origin/{}", cfg.github_base))
        .map_err(|e| WorkspaceProblem::HandBack(format!("the worktree could not be made: {e}")))?;
    let wt = GitHost { shell: git.shell, repo: dir.to_path_buf() };
    let marker = wt.git_dir().map_err(|e| error(&e))?.join(MARKER);
    std::fs::write(&marker, "Treadle made this worktree and has not finished setting it up.\n")
        .map_err(|e| WorkspaceProblem::Error(format!("could not write {}: {e}", marker.display())))?;
    Ok(marker)
}

/// Runs the flow's setup commands under a heavy lease that is released whatever happens.
fn setup(shell: &dyn Shell, store: &Store, key: &str, dir: &Path, commands: &[(&str, &[&str], &str)], port: u16, now: i64) -> Result<(), WorkspaceProblem> {
    let lease = Step {
        issue: key.to_string(),
        step: SETUP_STEP.to_string(),
        head: String::new(),
        pid: std::process::id(),
        started_at: now,
        expires_at: now + SETUP_LEASE_SECONDS,
        heavy: true,
        verdict_path: None,
    };
    store.begin_step(&lease).map_err(|e| WorkspaceProblem::Error(e.to_string()))?;
    let ran = run_setup(shell, dir, commands, port);
    let released = store.finish_step(key, SETUP_STEP);
    ran?;
    released.map(drop).map_err(|e| WorkspaceProblem::Error(e.to_string()))
}

fn run_setup(shell: &dyn Shell, dir: &Path, commands: &[(&str, &[&str], &str)], port: u16) -> Result<(), WorkspaceProblem> {
    for (program, args, sub) in commands {
        let mut cmd = Cmd::new(program, args, SETUP_TIMEOUT);
        cmd.cwd = Some(if sub.is_empty() { dir.to_path_buf() } else { dir.join(sub) });
        cmd.env_only = Some(filtered_env(std::env::vars(), port));
        let out = shell.run(&cmd);
        if out.status != Some(0) {
            let shown = format!("{program} {}", args.join(" "));
            let tail: String = out.stderr.trim().chars().rev().take(REASON_CHARS).collect::<Vec<_>>().into_iter().rev().collect();
            let why = match out.status {
                None => format!("setup failed: `{shown}` did not finish (it timed out or could not be run)"),
                Some(code) => format!("setup failed: `{shown}` exited {code}: {tail}"),
            };
            return Err(WorkspaceProblem::HandBack(why));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ImplementConfig;
    use crate::shell::{CmdOut, RealShell, Recorder};
    use crate::store::Store;
    use std::path::Path;
    use std::process::Command;
    use treadle_core::record::Flow;

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git").current_dir(dir).args(args).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    struct World {
        _tmp: tempfile::TempDir,
        root: std::path::PathBuf,
        cfg: Config,
        db: std::path::PathBuf,
    }

    impl World {
        fn main(&self) -> std::path::PathBuf {
            self.root.join("main")
        }
        fn dir(&self, n: u32) -> std::path::PathBuf {
            self.root.join("worktrees").join(format!("clm-{n}"))
        }
        fn store(&self) -> Store {
            Store::open(&self.db).unwrap()
        }
    }

    fn world() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let (origin, main, worktrees) = (root.join("origin.git"), root.join("main"), root.join("worktrees"));
        std::fs::create_dir_all(&origin).unwrap();
        std::fs::create_dir_all(&main).unwrap();
        std::fs::create_dir_all(&worktrees).unwrap();
        git(&origin, &["init", "-q", "--bare", "-b", "main"]);
        git(&main, &["init", "-q", "-b", "main"]);
        for (k, v) in [("user.name", "T"), ("user.email", "t@example.com"), ("commit.gpgsign", "false")] {
            git(&main, &["config", k, v]);
        }
        std::fs::write(main.join("a.txt"), "a\n").unwrap();
        git(&main, &["add", "a.txt"]);
        git(&main, &["commit", "-q", "-m", "base"]);
        git(&main, &["remote", "add", "origin", origin.to_str().unwrap()]);
        git(&main, &["push", "-q", "origin", "main"]);
        let mut cfg = crate::testutil::config(vec![]);
        cfg.worktrees = worktrees;
        cfg.main_checkout = main;
        cfg.github_base = "main".to_string();
        cfg.implement = Ok(ImplementConfig {
            enabled: true,
            scratch_dir: root.join("scratch"),
            logs_dir: root.join("logs"),
            tools_dir: root.join("tools"),
            heavy_limit: 5,
            gate_docs_timeout_min: 30,
            gate_tests_timeout_min: 60,
            max_import_bytes: 5 << 20,
            sonar: None,
        });
        World { db: root.join("treadle.db"), cfg, root, _tmp: tmp }
    }

    fn issue(n: u32, flow: Flow) -> WorkIssue {
        WorkIssue { key: format!("CLM-{n}"), branch: format!("clm-{n}-a-change"), flow }
    }

    fn free() -> CmdOut {
        CmdOut { stdout: String::new(), stderr: String::new(), status: Some(1) }
    }

    fn failed(stderr: &str) -> CmdOut {
        CmdOut { stdout: String::new(), stderr: stderr.to_string(), status: Some(1) }
    }

    /// Runs `ensure_workspace` with real git for the repository and `setup` for everything else.
    fn ensure(w: &World, store: &mut Store, setup: &dyn Shell, i: &WorkIssue) -> Result<Workspace, WorkspaceProblem> {
        let real = RealShell { interrupted: || false };
        let host = GitHost { shell: &real, repo: w.main() };
        ensure_workspace(&host, setup, store, &w.cfg, i, 1000)
    }

    fn calls(shell: &Recorder) -> Vec<(String, Vec<String>, Option<std::path::PathBuf>)> {
        shell.calls.borrow().iter().map(|c| (c.program.clone(), c.args.clone(), c.cwd.clone())).collect()
    }

    fn skill_made(w: &World, n: u32) -> std::path::PathBuf {
        let dir = w.dir(n);
        git(&w.main(), &["worktree", "add", "-q", "-b", &format!("clm-{n}-a-change"), dir.to_str().unwrap(), "origin/main"]);
        dir
    }

    fn marker_exists(dir: &Path) -> bool {
        let out = Command::new("git").current_dir(dir).args(["rev-parse", "--absolute-git-dir"]).output().unwrap();
        Path::new(String::from_utf8_lossy(&out.stdout).trim()).join(MARKER).exists()
    }

    #[test]
    fn a_skill_made_clean_worktree_is_adopted_untouched() {
        let w = world();
        let dir = skill_made(&w, 7);
        let head = git(&dir, &["rev-parse", "HEAD"]);
        let setup = Recorder::new(vec![free()]);
        let got = ensure(&w, &mut w.store(), &setup, &issue(7, Flow::Docs)).unwrap();
        assert_eq!(got, Workspace { dir: dir.clone(), port: 20007 });
        let ran = calls(&setup);
        assert_eq!(ran.len(), 1, "only the port probe runs, no setup: {ran:?}");
        assert_eq!(ran[0].0, "lsof");
        assert_eq!(git(&dir, &["rev-parse", "HEAD"]), head);
        assert_eq!(git(&dir, &["status", "--porcelain"]), "");
        assert!(!marker_exists(&dir));
    }

    #[test]
    fn a_dirty_worktree_is_handed_back_and_an_untracked_file_makes_it_dirty() {
        for tracked in [true, false] {
            let w = world();
            let dir = skill_made(&w, 7);
            if tracked {
                std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
            } else {
                std::fs::write(dir.join("new.txt"), "x\n").unwrap();
            }
            let setup = Recorder::new(vec![]);
            let got = ensure(&w, &mut w.store(), &setup, &issue(7, Flow::Docs));
            assert!(matches!(&got, Err(WorkspaceProblem::HandBack(why)) if why.contains("not clean")), "tracked={tracked}: {got:?}");
            assert!(calls(&setup).is_empty());
        }
    }

    #[test]
    fn a_worktree_on_another_branch_is_handed_back() {
        let w = world();
        let dir = skill_made(&w, 7);
        git(&dir, &["checkout", "-q", "-b", "other"]);
        let setup = Recorder::new(vec![]);
        let got = ensure(&w, &mut w.store(), &setup, &issue(7, Flow::Docs));
        assert!(matches!(&got, Err(WorkspaceProblem::HandBack(why)) if why.contains("other") && why.contains("clm-7-a-change")), "{got:?}");
    }

    #[test]
    fn a_directory_that_is_not_a_worktree_of_the_main_checkout_is_handed_back() {
        let w = world();
        // A plain folder, and a clone of its own on the right branch: neither is the main checkout's worktree.
        std::fs::create_dir_all(w.dir(7)).unwrap();
        std::fs::write(w.dir(7).join("keep.txt"), "mine\n").unwrap();
        let setup = Recorder::new(vec![]);
        let got = ensure(&w, &mut w.store(), &setup, &issue(7, Flow::Docs));
        assert!(matches!(&got, Err(WorkspaceProblem::HandBack(why)) if why.contains("not a worktree")), "{got:?}");
        assert!(w.dir(7).join("keep.txt").exists());

        let dir = w.dir(8);
        std::fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q", "-b", "clm-8-a-change"]);
        let got = ensure(&w, &mut w.store(), &setup, &issue(8, Flow::Docs));
        assert!(matches!(&got, Err(WorkspaceProblem::HandBack(why)) if why.contains("not a worktree")), "{got:?}");
        assert!(calls(&setup).is_empty());
    }

    #[test]
    fn a_branch_already_on_origin_is_handed_back_naming_it_and_nothing_is_made() {
        let w = world();
        git(&w.main(), &["push", "-q", "origin", "main:refs/heads/clm-7-a-change"]);
        let setup = Recorder::new(vec![]);
        let got = ensure(&w, &mut w.store(), &setup, &issue(7, Flow::Docs));
        assert!(matches!(&got, Err(WorkspaceProblem::HandBack(why)) if why.contains("clm-7-a-change") && why.contains("origin")), "{got:?}");
        assert!(!w.dir(7).exists());
        assert!(calls(&setup).is_empty());
    }

    #[test]
    fn a_branch_checked_out_in_another_worktree_is_handed_back_naming_it() {
        let w = world();
        let elsewhere = w.root.join("elsewhere");
        git(&w.main(), &["worktree", "add", "-q", "-b", "clm-7-a-change", elsewhere.to_str().unwrap(), "origin/main"]);
        let setup = Recorder::new(vec![]);
        let got = ensure(&w, &mut w.store(), &setup, &issue(7, Flow::Docs));
        assert!(matches!(&got, Err(WorkspaceProblem::HandBack(why)) if why.contains("clm-7-a-change") && why.contains("elsewhere")), "{got:?}");
        assert!(!w.dir(7).exists());
    }

    #[test]
    fn a_new_docs_workspace_is_made_from_origin_base_and_set_up_in_order() {
        let w = world();
        let setup = Recorder::new(vec![free(), Recorder::ok(""), Recorder::ok("")]);
        let got = ensure(&w, &mut w.store(), &setup, &issue(7, Flow::Docs)).unwrap();
        assert_eq!(got, Workspace { dir: w.dir(7), port: 20007 });
        assert_eq!(git(&w.dir(7), &["branch", "--show-current"]), "clm-7-a-change");
        assert_eq!(git(&w.dir(7), &["rev-parse", "HEAD"]), git(&w.main(), &["rev-parse", "origin/main"]));
        let ran = calls(&setup);
        assert_eq!(ran[0].0, "lsof");
        assert_eq!(ran[0].1, ["-nP", "-iTCP:20007", "-sTCP:LISTEN"]);
        assert_eq!((ran[1].0.as_str(), ran[1].1.clone(), ran[1].2.clone()), ("npm", vec!["ci".to_string()], Some(w.dir(7).join("tests/e2e"))));
        assert_eq!((ran[2].0.as_str(), ran[2].1.clone(), ran[2].2.clone()), ("just", vec!["setup-docs".to_string()], Some(w.dir(7))));
        assert_eq!(ran.len(), 3);
        assert!(!marker_exists(&w.dir(7)));
        assert_eq!(git(&w.dir(7), &["status", "--porcelain"]), "");
        // Nothing was pushed.
        assert_eq!(git(&w.main(), &["ls-remote", "--heads", "origin"]).lines().count(), 1);
    }

    #[test]
    fn a_new_tests_workspace_runs_just_setup_only() {
        let w = world();
        let setup = Recorder::new(vec![free(), Recorder::ok("")]);
        ensure(&w, &mut w.store(), &setup, &issue(7, Flow::Tests)).unwrap();
        let ran = calls(&setup);
        assert_eq!(ran.len(), 2, "{ran:?}");
        assert_eq!((ran[1].0.as_str(), ran[1].1.clone(), ran[1].2.clone()), ("just", vec!["setup".to_string()], Some(w.dir(7))));
    }

    #[test]
    fn the_code_flow_has_no_workspace_here() {
        let w = world();
        let setup = Recorder::new(vec![]);
        let got = ensure(&w, &mut w.store(), &setup, &issue(7, Flow::Code));
        assert!(matches!(got, Err(WorkspaceProblem::HandBack(_))));
        assert!(!w.dir(7).exists());
    }

    #[test]
    fn a_key_that_is_not_an_issue_number_is_handed_back() {
        let w = world();
        let setup = Recorder::new(vec![]);
        for key in ["", "CLM-", "CLM-../x", "7", "CLM-7/../../x"] {
            let bad = WorkIssue { key: key.to_string(), branch: "b".to_string(), flow: Flow::Docs };
            assert!(matches!(ensure(&w, &mut w.store(), &setup, &bad), Err(WorkspaceProblem::HandBack(_))), "{key:?}");
        }
    }

    #[test]
    fn a_failed_setup_leaves_the_dir_and_the_next_pass_repeats_setup_only() {
        let w = world();
        let first = Recorder::new(vec![free(), failed("npm ERR! network")]);
        let got = ensure(&w, &mut w.store(), &first, &issue(7, Flow::Docs));
        assert!(matches!(&got, Err(WorkspaceProblem::HandBack(why)) if why.contains("npm ci") && why.contains("network")), "{got:?}");
        assert!(w.dir(7).is_dir(), "the directory stays");
        assert!(marker_exists(&w.dir(7)));
        assert_eq!(git(&w.dir(7), &["status", "--porcelain"]), "", "the marker does not dirty the tree");
        let listed = git(&w.main(), &["worktree", "list", "--porcelain"]);

        let second = Recorder::new(vec![Recorder::ok(""), Recorder::ok("")]);
        let got = ensure(&w, &mut w.store(), &second, &issue(7, Flow::Docs)).unwrap();
        assert_eq!(got, Workspace { dir: w.dir(7), port: 20007 });
        let ran = calls(&second);
        assert_eq!(ran.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["npm", "just"], "setup only, the port is kept: {ran:?}");
        assert_eq!(git(&w.main(), &["worktree", "list", "--porcelain"]), listed, "no second worktree add");
        assert!(!marker_exists(&w.dir(7)));

        // Set up now: the next pass adopts it as it is.
        let third = Recorder::new(vec![]);
        ensure(&w, &mut w.store(), &third, &issue(7, Flow::Docs)).unwrap();
        assert!(calls(&third).is_empty());
    }

    #[test]
    fn a_setup_command_that_times_out_is_a_failed_setup_too() {
        let w = world();
        let setup = Recorder::new(vec![free(), Recorder::ok(""), CmdOut { stdout: String::new(), stderr: String::new(), status: None }]);
        let got = ensure(&w, &mut w.store(), &setup, &issue(7, Flow::Docs));
        assert!(matches!(&got, Err(WorkspaceProblem::HandBack(why)) if why.contains("just setup-docs") && why.contains("did not finish")), "{got:?}");
        assert!(marker_exists(&w.dir(7)));
    }

    #[test]
    fn two_issues_get_different_ports_and_each_keeps_its_own() {
        let w = world();
        let mut store = w.store();
        let a = ensure(&w, &mut store, &Recorder::new(vec![free(), Recorder::ok("")]), &issue(7, Flow::Tests)).unwrap();
        let b = ensure(&w, &mut store, &Recorder::new(vec![free(), Recorder::ok("")]), &issue(8, Flow::Tests)).unwrap();
        assert_eq!((a.port, b.port), (20007, 20008));
        let again = ensure(&w, &mut store, &Recorder::new(vec![]), &issue(7, Flow::Tests)).unwrap();
        assert_eq!(again.port, 20007);
    }

    #[test]
    fn a_listening_port_is_skipped() {
        let w = world();
        let busy = CmdOut { stdout: "node 1 u TCP *:20007 (LISTEN)\n".to_string(), stderr: String::new(), status: Some(0) };
        let setup = Recorder::new(vec![busy, free(), Recorder::ok("")]);
        let got = ensure(&w, &mut w.store(), &setup, &issue(7, Flow::Tests)).unwrap();
        assert_eq!(got.port, 20008);
    }

    #[test]
    fn at_the_heavy_limit_the_workspace_is_busy_and_nothing_runs() {
        let w = world();
        let mut store = w.store();
        for n in 1..=5 {
            let step = crate::store::Step {
                issue: format!("CLM-{}", 100 + n),
                step: "gate".to_string(),
                head: "h".to_string(),
                pid: 1,
                started_at: 900,
                expires_at: 5000,
                heavy: true,
                verdict_path: None,
            };
            store.begin_step(&step).unwrap();
        }
        let setup = Recorder::new(vec![]);
        let got = ensure(&w, &mut store, &setup, &issue(7, Flow::Docs));
        assert_eq!(got, Err(WorkspaceProblem::Busy));
        assert!(calls(&setup).is_empty());
        assert!(!w.dir(7).exists(), "no worktree is made while setup could not start");
        assert_eq!(store.running_heavy(1000).unwrap(), 5);
    }

    #[test]
    fn a_resumed_setup_at_the_limit_is_busy_and_keeps_its_marker() {
        let w = world();
        let first = Recorder::new(vec![free(), failed("boom")]);
        ensure(&w, &mut w.store(), &first, &issue(7, Flow::Docs)).unwrap_err();
        let mut store = w.store();
        for n in 1..=5 {
            let step = crate::store::Step {
                issue: format!("CLM-{}", 100 + n),
                step: "gate".to_string(),
                head: "h".to_string(),
                pid: 1,
                started_at: 900,
                expires_at: 5000,
                heavy: true,
                verdict_path: None,
            };
            store.begin_step(&step).unwrap();
        }
        let setup = Recorder::new(vec![]);
        assert_eq!(ensure(&w, &mut store, &setup, &issue(7, Flow::Docs)), Err(WorkspaceProblem::Busy));
        assert!(calls(&setup).is_empty());
        assert!(marker_exists(&w.dir(7)));
    }

    /// A shell that, for each command, reads what a second connection to the store sees.
    struct Probe {
        db: std::path::PathBuf,
        seen: std::cell::RefCell<Vec<(u32, bool)>>,
        script: Recorder,
    }

    impl Shell for Probe {
        fn run(&self, cmd: &crate::shell::Cmd) -> CmdOut {
            let other = Store::open(&self.db).unwrap();
            self.seen.borrow_mut().push((other.running_heavy(1000).unwrap(), other.step("CLM-7", "setup").unwrap().is_some_and(|s| s.heavy)));
            self.script.run(cmd)
        }
    }

    #[test]
    fn setup_holds_a_heavy_lease_and_releases_it_on_success_and_on_failure() {
        for ok in [true, false] {
            let w = world();
            let script = Recorder::new(vec![free(), if ok { Recorder::ok("") } else { failed("x") }]);
            let probe = Probe { db: w.db.clone(), seen: Default::default(), script };
            let mut store = w.store();
            let got = ensure(&w, &mut store, &probe, &issue(7, Flow::Tests));
            assert_eq!(got.is_ok(), ok);
            // The port probe runs before the lease; the setup command runs under it.
            assert_eq!(*probe.seen.borrow(), vec![(0, false), (1, true)], "ok={ok}");
            assert_eq!(store.running_heavy(1000).unwrap(), 0, "ok={ok}");
            assert!(store.step("CLM-7", "setup").unwrap().is_none(), "ok={ok}");
        }
    }

    #[test]
    fn setup_commands_get_only_the_allow_listed_environment() {
        let w = world();
        let setup = Recorder::new(vec![free(), Recorder::ok(""), Recorder::ok("")]);
        ensure(&w, &mut w.store(), &setup, &issue(7, Flow::Docs)).unwrap();
        for cmd in setup.calls.borrow().iter().skip(1) {
            let env = cmd.env_only.as_ref().expect("env_only is set");
            assert!(cmd.env.is_empty() && cmd.env_remove.is_empty());
            for (name, _) in env {
                assert!(allowed_name(name), "{name} is not on the list");
            }
            assert!(env.contains(&("E2E_PORT".to_string(), "20007".to_string())), "{env:?}");
        }
    }

    #[test]
    fn the_filtered_environment_keeps_the_list_and_nothing_else() {
        let parent: Vec<(String, String)> = [
            ("PATH", "/bin"),
            ("HOME", "/h"),
            ("LANG", "C"),
            ("TMPDIR", "/t"),
            ("DATABASE_URL", "postgres://x"),
            ("E2E_PORT", "1"),
            ("NODE_OPTIONS", "--x"),
            ("CARGO_HOME", "/c"),
            ("RUSTUP_HOME", "/r"),
            ("RUSTUP_TOOLCHAIN", "stable"),
            ("GH_TOKEN", "ghs_secret"),
            ("GITHUB_TOKEN", "ghs_secret"),
            ("ANTHROPIC_API_KEY", "sk-secret"),
            ("LINEAR_API_KEY", "lin_secret"),
            ("NODEJS_X", "no"),
            ("MYCARGO_X", "no"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let got: std::collections::BTreeMap<String, String> = filtered_env(parent, 20007).into_iter().collect();
        let names: Vec<&str> = got.keys().map(String::as_str).collect();
        assert_eq!(names, ["CARGO_HOME", "DATABASE_URL", "E2E_PORT", "HOME", "LANG", "NODE_OPTIONS", "PATH", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN", "TMPDIR"]);
        assert_eq!(got["E2E_PORT"], "20007", "the issue's port replaces any inherited one");
    }
}
