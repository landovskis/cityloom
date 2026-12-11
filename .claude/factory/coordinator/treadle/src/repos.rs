//! A paired repository's clone under the workspace: `<dir>/<owner>/<name>/main` (the checkout) and
//! `<dir>/<owner>/<name>/worktrees`. Nothing here deletes, resets or forces anything in a clone.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::config::{pairings, valid_repo};
use crate::loops::{LoopArgs, LoopOutcome};
use crate::shell::{Cmd, CmdOut, Shell};

const CLONE_TIMEOUT: Duration = Duration::from_secs(600);
const FETCH_TIMEOUT: Duration = Duration::from_secs(120);
const QUERY_TIMEOUT: Duration = Duration::from_secs(30);

/// (`<dir>/<repo>/main`, `<dir>/<repo>/worktrees`) for `repo` as `owner/name`.
pub fn repo_dirs(dir: &Path, repo: &str) -> (PathBuf, PathBuf) {
    let base = dir.join(repo);
    (base.join("main"), base.join("worktrees"))
}

/// `line` without the userinfo of any URL in it: `scheme://user:token@host/p` is `scheme://host/p`, and a bare
/// `user:token@host/p` is `host/p`. Git may echo the credentials of a URL it was given.
fn strip_userinfo(line: &str) -> String {
    line.split_whitespace()
        .map(|word| match word.find("://") {
            Some(i) => {
                let (head, rest) = word.split_at(i + 3);
                let authority_end = rest.find('/').unwrap_or(rest.len());
                match rest[..authority_end].rfind('@') {
                    Some(at) => format!("{head}{}", &rest[at + 1..]),
                    None => word.to_string(),
                }
            }
            None => match word.find('@') {
                Some(at) if word[..at].contains(':') && !word[..at].contains('/') => word[at + 1..].to_string(),
                _ => word.to_string(),
            },
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The first line of git's standard error, the only part of it an error may carry, without any credentials in a URL.
fn first_line(out: &CmdOut) -> String {
    let line = out.stderr.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    if line.is_empty() { format!("exit status {:?}", out.status) } else { strip_userinfo(line) }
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

/// What to run a pass over: without a `[workspace]` the arguments as they are; with one, one `LoopArgs` per distinct
/// paired repository, its root the clone's main checkout (cloned or fetched first). A repository whose clone fails is
/// left out with one line on `err`; `Err` only when none remains.
pub fn roots(args: &LoopArgs, shell: &dyn Shell, err: &mut dyn Write) -> Result<Vec<LoopArgs>, String> {
    let pairs = match pairings(&args.config).map_err(|problems| problems.join("\n"))? {
        None => return Ok(vec![args.clone()]),
        Some(p) => p,
    };
    let mut found = Vec::new();
    for repo in &pairs.repos {
        match ensure_clone(shell, &pairs.dir, repo) {
            Ok(main) => found.push(LoopArgs { config: args.config.clone(), root: main }),
            Err(e) => {
                let _ = writeln!(err, "repository {repo} skipped: {e}");
            }
        }
    }
    if found.is_empty() { Err("no paired repository could be prepared".to_string()) } else { Ok(found) }
}

/// The root a single-repository command works in: without a `[workspace]` `root` as given; with one, the clone of
/// `repo` (any case), or of the only paired repository when `repo` is `None`. A clone problem is said on `err`.
pub fn root_for(config: &Path, root: &Path, repo: Option<&str>, shell: &dyn Shell, err: &mut dyn Write) -> Result<PathBuf, String> {
    if let Some(name) = repo.filter(|n| !valid_repo(n)) {
        return Err(format!("\"{name}\" is not a repository name (owner/name)"));
    }
    let Some(pairs) = pairings(config).map_err(|problems| problems.join("\n"))? else {
        return Ok(root.to_path_buf());
    };
    let known = pairs.repos.join(", ");
    let chosen = match (repo, pairs.repos.as_slice()) {
        (Some(name), repos) => {
            repos.iter().find(|r| r.eq_ignore_ascii_case(name)).ok_or_else(|| format!("{name} is not a paired repository (one of: {known})"))?
        }
        (None, [only]) => only,
        (None, _) => return Err(format!("name the repository with --repo (one of: {known})")),
    };
    ensure_clone(shell, &pairs.dir, chosen).map_err(|e| {
        let _ = writeln!(err, "repository {chosen}: {e}");
        format!("repository {chosen} could not be prepared")
    })
}

/// One outcome for the passes over several repositories. A refusal counts only when every repository refused; `changed`
/// is true when any pass that ran changed something; errors outrank a busy lock, which outranks success.
pub fn combine(outcomes: Vec<LoopOutcome>) -> LoopOutcome {
    let mut changed = false;
    let (mut errors, mut busy, mut ran) = (false, false, false);
    let mut first_refusal = None;
    for outcome in outcomes {
        match outcome {
            LoopOutcome::Refused(m) => {
                first_refusal.get_or_insert(m);
                continue;
            }
            LoopOutcome::Ok { changed: c } => changed |= c,
            LoopOutcome::Errors { changed: c } => {
                changed |= c;
                errors = true;
            }
            LoopOutcome::LockBusy => busy = true,
        }
        ran = true;
    }
    match (ran, errors, busy) {
        (false, _, _) => LoopOutcome::Refused(first_refusal.unwrap_or_else(|| "no repository to run".to_string())),
        (_, true, _) => LoopOutcome::Errors { changed },
        (_, _, true) => LoopOutcome::LockBusy,
        _ => LoopOutcome::Ok { changed },
    }
}

/// Runs `f` once per `roots`, in order, and combines the outcomes. A repository that refused while another did not has
/// its reason said on `err`.
pub fn each(args: &LoopArgs, shell: &dyn Shell, err: &mut dyn Write, f: &mut dyn FnMut(&LoopArgs, &mut dyn Write) -> LoopOutcome) -> LoopOutcome {
    let all = match roots(args, shell, err) {
        Ok(all) => all,
        Err(m) => return LoopOutcome::Refused(m),
    };
    let outcomes: Vec<LoopOutcome> = all.iter().map(|a| f(a, &mut *err)).collect();
    if outcomes.iter().any(|o| !matches!(o, LoopOutcome::Refused(_))) {
        for (a, o) in all.iter().zip(&outcomes) {
            if let LoopOutcome::Refused(m) = o {
                let _ = writeln!(err, "{} skipped: {m}", a.root.display());
            }
        }
    }
    combine(outcomes)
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

    #[test]
    fn credentials_in_a_url_of_gits_error_are_dropped() {
        for (line, shown) in [
            ("fatal: unable to access 'https://x:ghs_SECRET@github.com/o/r.git/'", "fatal: unable to access 'https://github.com/o/r.git/'"),
            ("fatal: bad ssh://deploy:ghs_SECRET@github.com/o/r", "fatal: bad ssh://github.com/o/r"),
            ("fatal: cannot reach x-access-token:ghs_SECRET@github.com/o/r", "fatal: cannot reach github.com/o/r"),
            ("fatal: git@github.com:o/r.git denied", "fatal: git@github.com:o/r.git denied"),
        ] {
            let got = first_line(&fail(line));
            assert_eq!(got, shown);
            assert!(!got.contains("ghs_SECRET"));
        }
    }

    fn args_with(dir: &Path, toml: &str) -> LoopArgs {
        let config = dir.join("treadle.toml");
        std::fs::write(&config, toml).unwrap();
        LoopArgs { config, root: dir.join("root") }
    }

    fn two_repos(dir: &Path) -> LoopArgs {
        let ws = dir.join("ws");
        args_with(
            dir,
            &format!(
                "[workspace]\ndir = \"{}\"\n[[teams]]\nname = \"A\"\nrepo = \"o/a\"\n[[teams]]\nname = \"B\"\nrepo = \"o/b\"\n[[teams]]\nname = \"C\"\nrepo = \"o/a\"\n",
                ws.display()
            ),
        )
    }

    fn one_repo(dir: &Path) -> LoopArgs {
        let ws = dir.join("ws");
        args_with(dir, &format!("[workspace]\ndir = \"{}\"\n[[teams]]\nname = \"A\"\nrepo = \"o/a\"\n", ws.display()))
    }

    #[test]
    fn root_for_without_a_workspace_is_the_root_and_runs_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let args = args_with(dir.path(), "allowed_authors = []\n");
        let shell = Recorder::new(vec![]);
        let mut err = Vec::new();
        assert_eq!(root_for(&args.config, &args.root, None, &shell, &mut err), Ok(args.root.clone()));
        assert!(shell.calls.borrow().is_empty() && err.is_empty());
    }

    #[test]
    fn root_for_the_only_repo_needs_no_flag() {
        let dir = tempfile::tempdir().unwrap();
        let args = one_repo(dir.path());
        let shell = Recorder::new(vec![Recorder::ok("")]);
        let got = root_for(&args.config, &args.root, None, &shell, &mut Vec::new());
        assert_eq!(got, Ok(dir.path().join("ws/o/a/main")));
        assert_eq!(shell.calls.borrow().len(), 1);
    }

    #[test]
    fn root_for_several_repos_wants_the_flag_and_names_them() {
        let dir = tempfile::tempdir().unwrap();
        let args = two_repos(dir.path());
        let shell = Recorder::new(vec![]);
        let got = root_for(&args.config, &args.root, None, &shell, &mut Vec::new());
        assert_eq!(got, Err("name the repository with --repo (one of: o/a, o/b)".to_string()));
        assert!(shell.calls.borrow().is_empty());
    }

    #[test]
    fn root_for_an_unknown_repo_lists_the_known_ones_and_runs_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let args = two_repos(dir.path());
        let shell = Recorder::new(vec![]);
        let got = root_for(&args.config, &args.root, Some("o/zzz"), &shell, &mut Vec::new()).unwrap_err();
        assert!(got.contains("o/zzz") && got.contains("o/a, o/b"), "{got}");
        assert!(shell.calls.borrow().is_empty());
    }

    #[test]
    fn root_for_a_named_repo_is_its_clone_whatever_the_case() {
        let dir = tempfile::tempdir().unwrap();
        let args = two_repos(dir.path());
        let shell = Recorder::new(vec![Recorder::ok("")]);
        let got = root_for(&args.config, &args.root, Some("O/B"), &shell, &mut Vec::new());
        assert_eq!(got, Ok(dir.path().join("ws/o/b/main")));
        assert!(strs(&shell.calls.borrow()[0]).join(" ").contains("o/b/main"));
    }

    #[test]
    fn root_for_checks_the_name_before_anything_else() {
        let dir = tempfile::tempdir().unwrap();
        let args = args_with(dir.path(), "allowed_authors = []\n");
        let shell = Recorder::new(vec![]);
        let got = root_for(&args.config, &args.root, Some("../etc"), &shell, &mut Vec::new()).unwrap_err();
        assert!(got.contains("not a repository name"), "{got}");
    }

    #[test]
    fn root_for_says_a_clone_problem_on_err() {
        let dir = tempfile::tempdir().unwrap();
        let args = one_repo(dir.path());
        let shell = Recorder::new(vec![fail("fatal: no such repository")]);
        let mut err = Vec::new();
        let got = root_for(&args.config, &args.root, None, &shell, &mut err).unwrap_err();
        assert!(got.contains("o/a"), "{got}");
        assert!(String::from_utf8(err).unwrap().contains("no such repository"));
    }

    #[test]
    fn without_a_workspace_the_args_pass_through_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let args = args_with(dir.path(), "allowed_authors = []\n");
        let shell = Recorder::new(vec![]);
        let mut err = Vec::new();
        let got = roots(&args, &shell, &mut err).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!((&got[0].config, &got[0].root), (&args.config, &args.root));
        assert!(shell.calls.borrow().is_empty() && err.is_empty());
    }

    #[test]
    fn each_repo_gets_its_own_root() {
        let dir = tempfile::tempdir().unwrap();
        let args = two_repos(dir.path());
        let shell = Recorder::new(vec![Recorder::ok(""), Recorder::ok("")]);
        let mut err = Vec::new();
        let mut seen = Vec::new();
        let out = each(&args, &shell, &mut err, &mut |a, _| {
            seen.push(a.root.clone());
            LoopOutcome::Ok { changed: true }
        });
        let ws = dir.path().join("ws");
        assert_eq!(seen, [ws.join("o/a/main"), ws.join("o/b/main")], "teams A and C share a repo: one call");
        assert_eq!(shell.calls.borrow().len(), 2);
        assert_eq!(out, LoopOutcome::Ok { changed: true });
    }

    #[test]
    fn a_repo_that_cannot_be_cloned_is_skipped_and_said_on_stderr() {
        let dir = tempfile::tempdir().unwrap();
        let args = two_repos(dir.path());
        let shell = Recorder::new(vec![fail("fatal: no such repository"), Recorder::ok("")]);
        let mut err = Vec::new();
        let mut seen = Vec::new();
        each(&args, &shell, &mut err, &mut |a, _| {
            seen.push(a.root.clone());
            LoopOutcome::Ok { changed: false }
        });
        assert_eq!(seen, [dir.path().join("ws/o/b/main")]);
        let said = String::from_utf8(err).unwrap();
        assert!(said.contains("o/a") && said.contains("no such repository"), "{said}");
        assert_eq!(said.lines().count(), 1);
    }

    #[test]
    fn all_repos_failing_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let args = two_repos(dir.path());
        let shell = Recorder::new(vec![fail("fatal: x"), fail("fatal: y")]);
        let mut err = Vec::new();
        assert!(roots(&args, &shell, &mut err).is_err());
        let shell = Recorder::new(vec![fail("fatal: x"), fail("fatal: y")]);
        let out = each(&args, &shell, &mut err, &mut |_, _| panic!("no repository to run"));
        assert!(matches!(out, LoopOutcome::Refused(_)), "{out:?}");
    }

    #[test]
    fn each_says_why_a_repo_refused_when_another_ran() {
        let dir = tempfile::tempdir().unwrap();
        let args = two_repos(dir.path());
        let shell = Recorder::new(vec![Recorder::ok(""), Recorder::ok("")]);
        let mut err = Vec::new();
        let mut n = 0;
        let out = each(&args, &shell, &mut err, &mut |_, _| {
            n += 1;
            if n == 1 { LoopOutcome::Refused("not owned".into()) } else { LoopOutcome::Ok { changed: false } }
        });
        assert_eq!(out, LoopOutcome::Ok { changed: false });
        assert!(String::from_utf8(err).unwrap().contains("not owned"));
    }

    #[test]
    fn combine_follows_the_precedence_and_ors_changed() {
        use LoopOutcome::*;
        let refused = |m: &str| Refused(m.to_string());
        assert_eq!(combine(vec![]), refused("no repository to run"));
        assert_eq!(combine(vec![refused("a"), refused("b")]), refused("a"));
        assert_eq!(combine(vec![refused("a"), Ok { changed: false }]), Ok { changed: false });
        assert_eq!(combine(vec![Ok { changed: false }, Ok { changed: true }]), Ok { changed: true });
        assert_eq!(combine(vec![Ok { changed: true }, LockBusy]), LockBusy);
        assert_eq!(combine(vec![LockBusy, Ok { changed: true }, Errors { changed: false }]), Errors { changed: true });
        assert_eq!(combine(vec![Errors { changed: false }, LockBusy, refused("x")]), Errors { changed: false });
        assert_eq!(combine(vec![LockBusy]), LockBusy);
    }
}
