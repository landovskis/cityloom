//! A paired repository's clone under the workspace: `<dir>/<owner>/<name>/main` (the checkout) and
//! `<dir>/<owner>/<name>/worktrees`. Nothing here deletes, resets or forces anything in a clone.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::config::valid_repo;
use crate::shell::{Cmd, CmdOut, Shell};

const CLONE_TIMEOUT: Duration = Duration::from_secs(600);
const FETCH_TIMEOUT: Duration = Duration::from_secs(120);
const QUERY_TIMEOUT: Duration = Duration::from_secs(30);

/// (`<dir>/<repo>/main`, `<dir>/<repo>/worktrees`) for `repo` as `owner/name`.
#[allow(dead_code)] // first used by the runner's repo provisioning (Task 3)
pub fn repo_dirs(dir: &Path, repo: &str) -> (PathBuf, PathBuf) {
    let base = dir.join(repo);
    (base.join("main"), base.join("worktrees"))
}

/// The first line of git's standard error, the only part of it an error may carry.
fn first_line(out: &CmdOut) -> String {
    let line = out.stderr.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    if line.is_empty() { format!("exit status {:?}", out.status) } else { line.to_string() }
}

fn git(args: &[&str], timeout: Duration) -> Cmd {
    Cmd::new("git", args, timeout)
}

/// Whether `origin` names `repo` on GitHub, by one of the four accepted spellings, ignoring case.
fn origin_is(origin: &str, repo: &str) -> bool {
    let origin = origin.trim().to_ascii_lowercase();
    let repo = repo.to_ascii_lowercase();
    [format!("https://github.com/{repo}"), format!("https://github.com/{repo}.git"), format!("git@github.com:{repo}.git"), format!("git@github.com:{repo}")]
        .contains(&origin)
}

/// An origin as an error may show it: host and path, never the userinfo (a token in the URL).
fn shown_origin(origin: &str) -> String {
    let origin = origin.trim();
    let (authority, path) = match origin.split_once("://") {
        Some((_, rest)) => rest.split_once('/').unwrap_or((rest, "")),
        None => origin.split_once(':').unwrap_or((origin, "")),
    };
    let host = authority.rsplit('@').next().unwrap_or("");
    format!("{host}/{}", path.trim_end_matches(".git"))
}

/// Makes sure `repo` is cloned at its main path and up to date: clones it when absent, else checks that its
/// `origin` is the repository and fetches. Returns the main path.
#[allow(dead_code)] // first used by the runner's repo provisioning (Task 3)
pub fn ensure_clone(shell: &dyn Shell, dir: &Path, repo: &str) -> Result<PathBuf, String> {
    if !valid_repo(repo) {
        return Err(format!("\"{repo}\" is not a repository name (owner/name)"));
    }
    let (main, _) = repo_dirs(dir, repo);
    let main_arg = main.to_string_lossy().into_owned();
    if main.exists() {
        let out = shell.run(&git(&["-C", &main_arg, "remote", "get-url", "origin"], QUERY_TIMEOUT));
        if out.status != Some(0) {
            return Err(format!("{} exists but is not a git checkout with an origin ({}); left untouched", main.display(), first_line(&out)));
        }
        if !origin_is(&out.stdout, repo) {
            return Err(format!("{} has origin {} instead of {repo}; left untouched", main.display(), shown_origin(&out.stdout)));
        }
        let out = shell.run(&git(&["-C", &main_arg, "fetch", "--prune", "origin"], FETCH_TIMEOUT));
        if out.status != Some(0) {
            return Err(format!("fetch of {repo} failed: {}", first_line(&out)));
        }
        return Ok(main);
    }
    if let Some(parent) = main.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let url = format!("https://github.com/{repo}.git");
    let out = shell.run(&git(&["clone", &url, &main_arg], CLONE_TIMEOUT));
    if out.status != Some(0) {
        return Err(format!("clone of {repo} failed: {}", first_line(&out)));
    }
    Ok(main)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::Recorder;

    fn fail(stderr: &str) -> CmdOut {
        CmdOut { stdout: String::new(), stderr: stderr.to_string(), status: Some(128) }
    }

    fn strs(cmd: &Cmd) -> Vec<&str> {
        cmd.args.iter().map(String::as_str).collect()
    }

    fn with_main() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (main, _) = repo_dirs(dir.path(), "o/r");
        std::fs::create_dir_all(&main).unwrap();
        (dir, main)
    }

    #[test]
    fn repo_dirs_are_main_and_worktrees_under_the_repo() {
        let (m, w) = repo_dirs(Path::new("/w"), "o/r");
        assert_eq!((m, w), (PathBuf::from("/w/o/r/main"), PathBuf::from("/w/o/r/worktrees")));
    }

    #[test]
    fn a_missing_clone_is_cloned_from_github() {
        let dir = tempfile::tempdir().unwrap();
        let shell = Recorder::new(vec![Recorder::ok("")]);
        let main = ensure_clone(&shell, dir.path(), "o/r").unwrap();
        assert_eq!(main, dir.path().join("o/r/main"));
        assert!(dir.path().join("o/r").is_dir());
        let calls = shell.calls.borrow();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].program, "git");
        assert_eq!(strs(&calls[0]), ["clone", "https://github.com/o/r.git", main.to_str().unwrap()]);
        assert_eq!(calls[0].timeout, Duration::from_secs(600));
        assert!(calls[0].env.is_empty() && calls[0].env_only.is_none());
    }

    #[test]
    fn an_existing_clone_is_checked_and_fetched() {
        let (dir, main) = with_main();
        let shell = Recorder::new(vec![Recorder::ok("https://github.com/o/r.git\n"), Recorder::ok("")]);
        assert_eq!(ensure_clone(&shell, dir.path(), "o/r").unwrap(), main);
        let calls = shell.calls.borrow();
        let m = main.to_str().unwrap();
        assert_eq!(strs(&calls[0]), ["-C", m, "remote", "get-url", "origin"]);
        assert_eq!(strs(&calls[1]), ["-C", m, "fetch", "--prune", "origin"]);
        assert_eq!(calls[1].timeout, Duration::from_secs(120));
        assert_eq!(calls.len(), 2);
    }

    #[test]
    fn an_origin_of_another_repository_is_refused_and_not_fetched() {
        let (dir, _) = with_main();
        let shell = Recorder::new(vec![Recorder::ok("https://github.com/o/other.git\n")]);
        let err = ensure_clone(&shell, dir.path(), "o/r").unwrap_err();
        assert!(err.contains("o/other") && err.contains("o/r"), "{err}");
        assert_eq!(shell.calls.borrow().len(), 1);
    }

    #[test]
    fn origin_may_be_https_or_ssh_with_or_without_dot_git() {
        for origin in ["https://github.com/o/r", "https://github.com/o/r.git", "git@github.com:o/r.git", "git@github.com:o/r", "https://github.com/O/R.git"] {
            let (dir, _) = with_main();
            let shell = Recorder::new(vec![Recorder::ok(&format!("{origin}\n")), Recorder::ok("")]);
            assert!(ensure_clone(&shell, dir.path(), "o/r").is_ok(), "{origin}");
        }
        for origin in ["https://github.com/o/r.git/extra", "https://example.com/o/r.git", "https://token@github.com/o/r.git"] {
            let (dir, _) = with_main();
            let shell = Recorder::new(vec![Recorder::ok(&format!("{origin}\n"))]);
            assert!(ensure_clone(&shell, dir.path(), "o/r").is_err(), "{origin}");
        }
    }

    #[test]
    fn an_origin_error_never_shows_credentials_in_the_url() {
        for origin in
            ["https://x-access-token:ghs_SECRET@github.com/o/other.git", "ssh://deploy:ghs_SECRET@github.com/o/other.git", "git@github.com:o/other.git"]
        {
            let (dir, _) = with_main();
            let shell = Recorder::new(vec![Recorder::ok(&format!("{origin}\n"))]);
            let err = ensure_clone(&shell, dir.path(), "o/r").unwrap_err();
            assert!(err.contains("o/r") && err.contains("o/other"), "{err}");
            for secret in ["ghs_SECRET", "x-access-token", "deploy", "@"] {
                assert!(!err.contains(secret), "{secret} in {err}");
            }
        }
    }

    #[test]
    fn a_main_folder_that_is_not_a_checkout_is_refused_and_untouched() {
        let (dir, main) = with_main();
        let shell = Recorder::new(vec![fail("fatal: not a git repository\nmore")]);
        let err = ensure_clone(&shell, dir.path(), "o/r").unwrap_err();
        assert!(err.contains("not a git checkout") && err.contains("not a git repository") && !err.contains("more"), "{err}");
        assert!(main.is_dir());
        assert_eq!(shell.calls.borrow().len(), 1);
    }

    #[test]
    fn a_failed_clone_or_fetch_is_an_error_with_only_the_first_line_of_stderr() {
        let dir = tempfile::tempdir().unwrap();
        let shell = Recorder::new(vec![fail("fatal: auth failed for https://x:ghs_SECRET@github.com/o/r\nSECOND ghs_LINE")]);
        let err = ensure_clone(&shell, dir.path(), "o/r").unwrap_err();
        assert!(err.contains("clone") && err.contains("auth failed") && !err.contains("SECOND"), "{err}");

        let (dir, _) = with_main();
        let shell = Recorder::new(vec![Recorder::ok("git@github.com:o/r.git"), fail("fatal: boom\nSECOND")]);
        let err = ensure_clone(&shell, dir.path(), "o/r").unwrap_err();
        assert!(err.contains("fetch") && err.contains("boom") && !err.contains("SECOND"), "{err}");
    }

    #[test]
    fn an_invalid_repo_name_never_reaches_git() {
        let dir = tempfile::tempdir().unwrap();
        for bad in ["", "r", "../x", "o/..", "o/r/s", "-o/r x"] {
            let shell = Recorder::new(vec![]);
            assert!(ensure_clone(&shell, dir.path(), bad).is_err(), "{bad}");
            assert!(shell.calls.borrow().is_empty());
        }
    }
}
