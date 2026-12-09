//! The credential scan of a provisioned station (the user's decision: the credential stays readable by the model's own user, and
//! what leaves the sandbox is scanned for it). Before the station runs, a root command lists the secret values of the sign-in files
//! (and their base64, hex and reversed forms) into a root-only file outside the clone. When the station has answered, and before
//! anything leaves the sandbox, root scans the answer text and the full diff of the commits about to be exported for any of them.
//! A hit or any failure of the scan refuses the run, saying only where (`list`, `answer` or `bundle`), never what.
//!
//! Known limit: branch code the station runs can still read the file and spend quota, and a value can leave in a form that this
//! scan cannot see (split across lines, encrypted, base64 at another alignment, in a binary file's compressed data).

use std::time::Duration;

use crate::gate_sandbox::CLONE;
use crate::sandbox::{ExecUser, Sandbox, SandboxError};

pub(crate) const SCAN_DIR: &str = "/opt/treadle/scan";
pub(crate) const LIST_PATH: &str = "/opt/treadle/scan/secrets";
pub(crate) const LIST_AFTER_PATH: &str = "/opt/treadle/scan/secrets-after";
pub(crate) const ANSWER_PATH: &str = "/opt/treadle/scan/answer.txt";
pub(crate) const CREDENTIAL_FILES: [&str; 2] = ["/home/station/.claude/.credentials.json", "/home/station/.claude.json"];

/// Python run as root (`python3 -I -c`) with the two sign-in files and the list's path as arguments. It takes no input from the clone.
/// The values: every string of 16 or more characters under a key that names a token, secret, key, credential, password or auth, and
/// every `sk-` token anywhere in the files; each also reversed, as hex and as base64 (standard and url-safe, with and without
/// padding). The list is one value per line in a file of mode 0600 in a root-only directory; nothing is printed. No value at all is
/// an error (exit 3): an empty list would scan for nothing.
pub(crate) const LIST_SNIPPET: &str = r#"import base64, json, os, re, sys
files, out = sys.argv[1:-1], sys.argv[-1]
named = re.compile(r"token|secret|key|credential|password|auth", re.I)
found = set()
def walk(node, name):
    if isinstance(node, dict):
        for key, value in node.items():
            walk(value, str(key))
    elif isinstance(node, list):
        for value in node:
            walk(value, name)
    elif isinstance(node, str) and len(node) >= 16 and named.search(name) and "\n" not in node and "\r" not in node:
        found.add(node)
for path in files:
    with open(path, encoding="utf-8") as handle:
        text = handle.read()
    walk(json.loads(text), "")
    found.update(re.findall(r"sk-[A-Za-z0-9_-]{8,}", text))
if not found:
    sys.exit(3)
forms = set()
for value in found:
    raw = value.encode("utf-8")
    forms.update([value, value[::-1], raw.hex()])
    for encode in (base64.b64encode, base64.urlsafe_b64encode):
        text = encode(raw).decode("ascii")
        forms.update([text, text.rstrip("=")])
directory = os.path.dirname(out)
os.makedirs(directory, mode=0o700, exist_ok=True)
os.chmod(directory, 0o700)
descriptor = os.open(out, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
os.fchmod(descriptor, 0o600)
with os.fdopen(descriptor, "w") as handle:
    handle.write("\n".join(sorted(f for f in forms if len(f) >= 16)) + "\n")
"#;

/// `sh -c` script run as root: `$1` the base, `$2` the repository, `$3` and `$5` the two lists, `$4` the scan directory.
///
/// With the replace refs off (`--no-replace-objects`: `refs/replace/*` would otherwise make the scan walk other commits than the
/// export holds). On a clean result it prints the commit it scanned, which the export bundles.
///
/// An OBJECT scan, not a diff: it runs no diff, textconv, attribute, filter or hook machinery. `rev-list --objects HEAD ^BASE` names
/// every commit, tree and blob the export adds (a merge's own objects included, which a diff of a merge does not show), and
/// `cat-file --batch` prints each object raw: a commit's every header (committer, extra headers) and message, a tree's file names,
/// a blob's bytes (binary too, `grep -a`). The commands run against the clone's git directory with the system and global
/// configuration off, every `GIT_*` variable dropped, and the options that could run a program named empty (`-c` beats the repository's
/// own `.git/config`, the one file this cannot switch off; see RULING 13 in the report for why no key left in it runs anything for
/// `rev-parse`, `rev-list` and `cat-file`). Exit 0: a value is in it; 1: none; 2: grep failed; 3: a git step failed.
pub(crate) const OBJECT_SCRIPT: &str = r#"base="$1"; repo="$2"; list="$3"; dir="$4"; list_after="$5"
for name in $(env | sed -n 's/^\(GIT_[A-Za-z0-9_]*\)=.*/\1/p'); do unset "$name"; done
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null GIT_TERMINAL_PROMPT=0 HOME=/nonexistent XDG_CONFIG_HOME=/nonexistent
ids="$dir/ids.txt"; names="$dir/names.txt"; dump="$dir/objects.txt"
clean() { rm -f "$ids" "$names" "$dump"; }
g() {
  git --no-replace-objects --git-dir="$repo/.git" -c safe.directory='*' -c core.fsmonitor= -c core.hooksPath=/dev/null -c core.attributesFile=/dev/null \
      -c core.alternateRefsCommand= -c core.pager=cat -c core.sshCommand=false -c gpg.program=false -c credential.helper= "$@"
}
head=$(g rev-parse --verify --end-of-options "HEAD^{commit}") || { clean; exit 3; }
g rev-list --objects --end-of-options "$head" "^$base" > "$names" || { clean; exit 3; }
sed 's/ .*//' "$names" > "$ids" || { clean; exit 3; }
g cat-file --batch < "$ids" > "$dump" || { clean; exit 3; }
grep -aFq -f "$list" -f "$list_after" "$dump"
status=$?
clean
# Clean: the commit that was scanned, for the export to bundle exactly it.
if [ "$status" -eq 1 ]; then printf '%s\n' "$head"; fi
exit $status"#;

/// Why a scan step stopped the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    Interrupted,
    /// Where: `list`, `answer` or `bundle`.
    At(&'static str),
}

const SCAN_TIMEOUT: Duration = Duration::from_secs(120);

/// One root command of the scan: its exit status, or why it did not run.
fn root(sandbox: &dyn Sandbox, name: &str, argv: &[String], place: &'static str) -> Result<i32, Refusal> {
    match sandbox.exec(name, ExecUser::Root, &[], None, argv, SCAN_TIMEOUT) {
        Ok(output) => Ok(output.status),
        Err(SandboxError::Interrupted) => Err(Refusal::Interrupted),
        Err(_) => Err(Refusal::At(place)),
    }
}

/// `root` for a command whose standard output is read too.
fn root_output(sandbox: &dyn Sandbox, name: &str, argv: &[String], place: &'static str) -> Result<(i32, String), Refusal> {
    match sandbox.exec(name, ExecUser::Root, &[], None, argv, SCAN_TIMEOUT) {
        Ok(output) => Ok((output.status, output.stdout)),
        Err(SandboxError::Interrupted) => Err(Refusal::Interrupted),
        Err(_) => Err(Refusal::At(place)),
    }
}

/// A full commit id on a line of its own: what the object scan prints.
fn printed_commit(stdout: &str) -> Option<String> {
    let line = stdout.lines().rev().find(|l| !l.trim().is_empty())?.trim();
    (matches!(line.len(), 40 | 64) && line.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))).then(|| line.to_string())
}

fn args(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| p.to_string()).collect()
}

/// Lists the credential's values (before the station runs). Only the exit status is read; the command prints nothing.
pub(crate) fn build_list(sandbox: &dyn Sandbox, name: &str, out: &str) -> Result<(), Refusal> {
    let mut argv = args(&["python3", "-I", "-c", LIST_SNIPPET]);
    argv.extend(CREDENTIAL_FILES.iter().chain([&out]).map(|p| p.to_string()));
    match root(sandbox, name, &argv, "list")? {
        0 => Ok(()),
        _ => Err(Refusal::At("list")),
    }
}

/// How often the model's processes are killed before the scan gives up on there being none left.
const KILL_TRIES: u32 = 20;

/// After the station answered and before anything leaves: kills every process of the model's user until none is left (a process that
/// forks as fast as it is killed, or is stuck, refuses the run), makes the list of the credential's values again (a token the CLI
/// refreshed during the run is in the files now; the first list stays too, in case the files were changed), then scans the answer
/// and, when `export_base` is given, the objects of the commits about to be exported.
pub(crate) fn scan_run(sandbox: &dyn Sandbox, uid: u32, name: &str, answer: &str, export_base: Option<&str>) -> Result<Option<String>, Refusal> {
    let uid = uid.to_string();
    let mut none_left = false;
    for _ in 0..KILL_TRIES {
        // pkill exits 1 when nothing matched; pgrep exits 1 when nobody is left.
        if !matches!(root(sandbox, name, &args(&["pkill", "-KILL", "-u", &uid]), "answer")?, 0 | 1) {
            return Err(Refusal::At("answer"));
        }
        match root(sandbox, name, &args(&["pgrep", "-u", &uid]), "answer")? {
            1 => {
                none_left = true;
                break;
            }
            0 => {}
            _ => return Err(Refusal::At("answer")),
        }
    }
    if !none_left {
        return Err(Refusal::At("answer"));
    }
    build_list(sandbox, name, LIST_AFTER_PATH)?;
    match sandbox.put_file(name, ANSWER_PATH, answer.as_bytes()) {
        Ok(()) => {}
        Err(SandboxError::Interrupted) => return Err(Refusal::Interrupted),
        Err(_) => return Err(Refusal::At("answer")),
    }
    // grep: 0 a value was found, 1 none, anything else the scan itself failed. Only a clean 1 passes.
    if root(sandbox, name, &args(&["grep", "-aFq", "-f", LIST_PATH, "-f", LIST_AFTER_PATH, ANSWER_PATH]), "answer")? != 1 {
        return Err(Refusal::At("answer"));
    }
    let Some(base) = export_base else { return Ok(None) };
    let (status, printed) = root_output(sandbox, name, &args(&["sh", "-c", OBJECT_SCRIPT, "sh", base, CLONE, LIST_PATH, SCAN_DIR, LIST_AFTER_PATH]), "bundle")?;
    if status != 1 {
        return Err(Refusal::At("bundle"));
    }
    // The commit that was scanned: no commit printed is no scan.
    printed_commit(&printed).map(Some).ok_or(Refusal::At("bundle"))
}

/// The git commands of the export, run by the restricted user in the clone.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ExportSteps {
    /// Points `HEAD` at the scanned commit (detached); none for an export that was not scanned.
    pub pin: Option<Vec<String>>,
    pub count: Vec<String>,
    pub bundle: Vec<String>,
}

/// The export of `BASE..HEAD` into `bundle_path`. With a scanned commit (`tip`), `HEAD` is first pinned to it and every git carries
/// `--no-replace-objects`, so that what is bundled is the commit that was scanned (not what a replace ref or a moved `HEAD` says).
/// The bundle's one ref stays `HEAD`, as the import requires. Without one, the plain commands the other stations have always had.
pub(crate) fn export_steps(base: &str, tip: Option<&str>, bundle_path: &str) -> ExportSteps {
    let range = format!("{base}..HEAD");
    let Some(tip) = tip else {
        return ExportSteps {
            pin: None,
            count: args(&["git", "rev-list", "--count", &range]),
            bundle: args(&["git", "bundle", "create", bundle_path, &range]),
        };
    };
    ExportSteps {
        pin: Some(args(&["git", "--no-replace-objects", "update-ref", "--no-deref", "HEAD", tip])),
        count: args(&["git", "--no-replace-objects", "rev-list", "--count", &range]),
        bundle: args(&["git", "--no-replace-objects", "bundle", "create", bundle_path, &range]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    const TOKEN: &str = "sk-ant-oat01-AAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    const REFRESH: &str = "sk-ant-ort01-BBBBBBBBBBBBBBBBBBBBBBBBBBBB";

    fn build(dir: &std::path::Path, credentials: &str, account: &str) -> std::process::Output {
        let (c, a, list) = (dir.join("c.json"), dir.join("a.json"), dir.join("secrets"));
        std::fs::write(&c, credentials).unwrap();
        std::fs::write(&a, account).unwrap();
        Command::new("python3").args(["-I", "-c", LIST_SNIPPET]).arg(&c).arg(&a).arg(&list).output().unwrap()
    }

    #[test]
    fn the_list_builder_writes_the_values_and_their_forms_to_a_private_file_and_prints_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let credentials = format!(r#"{{"claudeAiOauth":{{"accessToken":"{TOKEN}","refreshToken":"{REFRESH}","scopes":["a"],"expiresAt":1}}}}"#);
        let out = build(dir.path(), &credentials, r#"{"userID":"0123456789abcdef0123456789abcdef","oauthAccount":{"emailAddress":"a@b.c"},"short":"x"}"#);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert!(out.stdout.is_empty() && out.stderr.is_empty(), "values are never printed");
        let list = dir.path().join("secrets");
        assert_eq!(std::fs::metadata(&list).unwrap().permissions().mode() & 0o777, 0o600);
        let text = std::fs::read_to_string(&list).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines.iter().all(|l| l.len() >= 16), "no short or empty pattern, which would match everything");
        for token in [TOKEN, REFRESH] {
            let reversed: String = token.chars().rev().collect();
            let hex: String = token.bytes().map(|b| format!("{b:02x}")).collect();
            assert!(lines.contains(&token) && lines.contains(&reversed.as_str()) && lines.contains(&hex.as_str()), "{token}");
        }
        assert!(!text.contains("a@b.c"), "only secrets, not every string of the account file");
        // A file with no secret in it is a failed build, not an empty list that matches nothing.
        let out = build(dir.path(), "{}", "{}");
        assert_eq!(out.status.code(), Some(3));
        assert!(out.stdout.is_empty());
        // So is a file that is not JSON.
        assert!(!build(dir.path(), "nope", "{}").status.success());
    }

    fn run_diff(repo: &std::path::Path, base: &str, list: &std::path::Path, scan: &std::path::Path) -> i32 {
        run_object_scan(repo, base, list, scan).0
    }

    /// The script's exit status and what it printed on standard output.
    fn run_object_scan(repo: &std::path::Path, base: &str, list: &std::path::Path, scan: &std::path::Path) -> (i32, String) {
        let out = Command::new("sh").args(["-c", OBJECT_SCRIPT, "sh", base]).arg(repo).arg(list).arg(scan).arg(list).output().unwrap();
        (out.status.code().unwrap(), String::from_utf8(out.stdout).unwrap())
    }

    /// A throwaway repository with one base commit; `git` runs a command in it as a fixed identity.
    struct Repo {
        dir: tempfile::TempDir,
        base: String,
    }

    impl Repo {
        fn path(&self) -> std::path::PathBuf {
            self.dir.path().join("repo")
        }
        fn scan_dir(&self) -> std::path::PathBuf {
            self.dir.path().join("scan")
        }
        fn list(&self) -> std::path::PathBuf {
            self.dir.path().join("secrets")
        }
        fn git_env(&self, env: &[(&str, &str)], args: &[&str]) -> String {
            let out = Command::new("git")
                .arg("-C")
                .arg(self.path())
                .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "-c", "protocol.file.allow=always"])
                .args(args)
                .envs(env.iter().copied())
                .output()
                .unwrap();
            assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        }
        fn git(&self, args: &[&str]) -> String {
            self.git_env(&[], args)
        }
        fn write(&self, name: &str, bytes: &[u8]) {
            std::fs::write(self.path().join(name), bytes).unwrap();
        }
        fn commit(&self, message: &str) {
            self.git(&["add", "-A"]);
            self.git(&["commit", "-q", "-m", message]);
        }
        fn scan(&self) -> i32 {
            run_diff(&self.path(), &self.base, &self.list(), &self.scan_dir())
        }
    }

    fn repo() -> Repo {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("repo")).unwrap();
        std::fs::create_dir_all(dir.path().join("scan")).unwrap();
        std::fs::write(dir.path().join("secrets"), format!("{TOKEN}\n")).unwrap();
        let mut repo = Repo { dir, base: String::new() };
        repo.git(&["init", "-q", "-b", "main"]);
        repo.write("a.txt", b"one\n");
        repo.commit("base");
        repo.base = repo.git(&["rev-parse", "HEAD"]);
        repo
    }

    #[test]
    fn a_clean_range_and_an_empty_one_pass_and_nothing_is_left_behind() {
        let repo = repo();
        assert_eq!(repo.scan(), 1);
        repo.write("a.txt", b"one\ntwo\n");
        repo.commit("clean");
        assert_eq!(repo.scan(), 1);
        assert_eq!(std::fs::read_dir(repo.scan_dir()).unwrap().count(), 0);
        // An unusable base or list is an error (not "clean").
        assert_eq!(run_diff(&repo.path(), "0123456789abcdef0123456789abcdef01234567", &repo.list(), &repo.scan_dir()), 3);
        assert_eq!(run_diff(&repo.path(), &repo.base, &repo.dir.path().join("missing"), &repo.scan_dir()), 2);
        assert_eq!(std::fs::read_dir(repo.scan_dir()).unwrap().count(), 0);
    }

    #[test]
    fn a_value_in_a_text_blob_a_binary_blob_a_message_or_a_file_name_is_found() {
        for what in ["text", "binary", "message", "name"] {
            let repo = repo();
            let mut message = "add".to_string();
            match what {
                "text" => repo.write("b.txt", format!("x {TOKEN} y\n").as_bytes()),
                "binary" => repo.write("b.bin", &[&[0u8, 1, 2][..], TOKEN.as_bytes(), &[0u8, 255][..]].concat()),
                "message" => {
                    repo.write("c.txt", b"c\n");
                    message = format!("note {TOKEN}");
                }
                _ => repo.write(TOKEN, b"c\n"),
            }
            repo.commit(&message);
            assert_eq!(repo.scan(), 0, "{what}");
        }
    }

    #[test]
    fn a_textconv_driver_of_the_repository_neither_hides_the_value_nor_runs() {
        let repo = repo();
        repo.write(".gitattributes", b"* diff=ev\n");
        repo.write("b.txt", format!("x {TOKEN} y\n").as_bytes());
        repo.commit("add");
        // The branch's own configuration: a textconv that prints nothing and leaves a marker if it ever runs.
        let marker = repo.dir.path().join("marker");
        let helper = repo.dir.path().join("textconv.sh");
        std::fs::write(&helper, format!("#!/bin/sh\ntouch {}\n", marker.display())).unwrap();
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
        let config = repo.path().join(".git/config");
        let mut text = std::fs::read_to_string(&config).unwrap();
        text.push_str(&format!("[diff \"ev\"]\n\ttextconv = {}\n[core]\n\tfsmonitor = {}\n\thooksPath = /nonexistent\n", helper.display(), helper.display()));
        std::fs::write(&config, text).unwrap();
        assert_eq!(repo.scan(), 0, "the value is found whatever the textconv prints");
        assert!(!marker.exists(), "no program of the repository's configuration ran");
        // The global and system configuration and the attributes do not matter either (the scan is run as root there).
        assert_eq!(std::fs::read_dir(repo.scan_dir()).unwrap().count(), 0);
    }

    #[test]
    fn a_value_added_only_by_an_evil_merge_is_found() {
        let repo = repo();
        repo.git(&["checkout", "-q", "-b", "left"]);
        repo.write("l.txt", b"l\n");
        repo.commit("left");
        repo.git(&["checkout", "-q", "-b", "right", &repo.base]);
        repo.write("r.txt", b"r\n");
        repo.commit("right");
        repo.git(&["merge", "-q", "--no-ff", "--no-commit", "left"]);
        repo.write("evil.txt", format!("{TOKEN}\n").as_bytes());
        repo.git(&["add", "-A"]);
        repo.git(&["commit", "-q", "-m", "merge"]);
        // Plain `git log -p` prints no diff for this merge; the scan does not depend on diffs.
        assert!(!repo.git(&["log", "-p", "-1", "--format="]).contains(TOKEN));
        assert_eq!(repo.scan(), 0);
    }

    #[test]
    fn a_value_in_the_committer_or_an_extra_commit_header_is_found() {
        let repo = repo();
        repo.write("c.txt", b"c\n");
        repo.git(&["add", "-A"]);
        repo.git_env(&[("GIT_COMMITTER_NAME", TOKEN), ("GIT_COMMITTER_EMAIL", "c@c")], &["commit", "-q", "-m", "x"]);
        assert!(!repo.git(&["log", "-1"]).contains(TOKEN), "the default format does not show the committer");
        assert_eq!(repo.scan(), 0, "committer");
        // An extra header, written into the commit object itself.
        let repo = repo_with_extra_header();
        assert_eq!(repo.scan(), 0, "extra header");
    }

    fn repo_with_extra_header() -> Repo {
        let repo = repo();
        repo.write("c.txt", b"c\n");
        repo.git(&["add", "-A"]);
        repo.git(&["commit", "-q", "-m", "x"]);
        let raw = repo.git(&["cat-file", "commit", "HEAD"]);
        let (headers, message) = raw.split_once("\n\n").unwrap();
        let forged = format!("{headers}\nx-evil {TOKEN}\n\n{message}\n");
        let mut child = Command::new("git")
            .arg("-C")
            .arg(repo.path())
            .args(["hash-object", "-t", "commit", "-w", "--stdin"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(child.stdin.as_mut().unwrap(), forged.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        let sha = String::from_utf8(out.stdout).unwrap().trim().to_string();
        assert_eq!(sha.len(), 40);
        repo.git(&["update-ref", "HEAD", &sha]);
        assert!(!repo.git(&["log", "-1", "--format=%B"]).contains(TOKEN));
        repo
    }

    #[test]
    fn a_clean_scan_prints_the_scanned_commit_and_nothing_else_and_a_hit_prints_nothing() {
        let repo = repo();
        repo.write("a.txt", b"one\ntwo\n");
        repo.commit("clean");
        let head = repo.git(&["rev-parse", "HEAD"]);
        assert_eq!(run_object_scan(&repo.path(), &repo.base, &repo.list(), &repo.scan_dir()), (1, format!("{head}\n")));
        repo.write("b.txt", format!("{TOKEN}\n").as_bytes());
        repo.commit("dirty");
        assert_eq!(run_object_scan(&repo.path(), &repo.base, &repo.list(), &repo.scan_dir()), (0, String::new()));
    }

    /// A clean commit Y and a dirty commit X (adds the token) on top of the base, and `git replace X Y`.
    fn replaced() -> (Repo, String, String) {
        let repo = repo();
        repo.write("a.txt", b"one\nclean\n");
        repo.commit("clean");
        let clean = repo.git(&["rev-parse", "HEAD"]);
        repo.git(&["reset", "-q", "--hard", &repo.base]);
        repo.write("b.txt", format!("{TOKEN}\n").as_bytes());
        repo.commit("dirty");
        let dirty = repo.git(&["rev-parse", "HEAD"]);
        repo.git(&["replace", &dirty, &clean]);
        (repo, dirty, clean)
    }

    fn run_steps(repo: &Repo, argv: &[String]) -> String {
        let args: Vec<&str> = argv[1..].iter().map(String::as_str).collect();
        repo.git(&args)
    }

    #[test]
    fn a_replace_ref_neither_hides_the_value_from_the_scan_nor_changes_what_is_bundled() {
        let (repo, dirty, clean) = replaced();
        // The replacement is honoured by a plain git: the clean commit is what HEAD shows.
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), dirty);
        assert!(!repo.git(&["cat-file", "-p", &dirty]).contains("dirty"), "git shows the replacement");
        let (code, printed) = run_object_scan(&repo.path(), &repo.base, &repo.list(), &repo.scan_dir());
        assert_eq!((code, printed.as_str()), (0, ""), "the value is found behind the replace ref");
        // Had the scan been clean, the export is exactly the scanned commit, made with the replace refs off.
        let steps = export_steps(&repo.base, Some(&dirty), "/unused");
        assert!(steps.count.contains(&"--no-replace-objects".to_string()) && steps.bundle.contains(&"--no-replace-objects".to_string()));
        assert!(steps.pin.as_ref().unwrap().contains(&"--no-replace-objects".to_string()));
        assert!(steps.pin.as_ref().unwrap().contains(&dirty));
        let bundle = repo.dir.path().join("out.bundle");
        let mut bundle_steps = steps.bundle.clone();
        *bundle_steps.iter_mut().find(|a| *a == "/unused").unwrap() = bundle.display().to_string();
        let _ = clean;
        run_steps(&repo, steps.pin.as_ref().unwrap());
        run_steps(&repo, &bundle_steps);
        assert_eq!(repo.git(&["bundle", "list-heads", &bundle.display().to_string()]), format!("{dirty} HEAD"));
    }

    #[test]
    fn what_is_bundled_is_the_scanned_commit_even_if_head_moves_after_the_scan() {
        let repo = repo();
        repo.write("a.txt", b"one\ntwo\n");
        repo.commit("scanned");
        let scanned = repo.git(&["rev-parse", "HEAD"]);
        let (code, printed) = run_object_scan(&repo.path(), &repo.base, &repo.list(), &repo.scan_dir());
        assert_eq!((code, printed.trim()), (1, scanned.as_str()));
        // After the scan, a commit with the value is made and HEAD moves to it.
        repo.write("b.txt", format!("{TOKEN}\n").as_bytes());
        repo.commit("late");
        assert_ne!(repo.git(&["rev-parse", "HEAD"]), scanned);
        let bundle = repo.dir.path().join("out.bundle").display().to_string();
        let steps = export_steps(&repo.base, Some(&scanned), &bundle);
        run_steps(&repo, steps.pin.as_ref().unwrap());
        assert_eq!(run_steps(&repo, &steps.count), "1");
        run_steps(&repo, &steps.bundle);
        assert_eq!(repo.git(&["bundle", "list-heads", &bundle]), format!("{scanned} HEAD"));
        // An export that was not scanned (the other stations) is the plain commands it always was.
        let plain = export_steps(&repo.base, None, &bundle);
        assert_eq!(plain.pin, None);
        assert_eq!(plain.count, ["git", "rev-list", "--count", &format!("{}..HEAD", repo.base)]);
        assert_eq!(plain.bundle, ["git", "bundle", "create", &bundle, &format!("{}..HEAD", repo.base)]);
    }

    #[test]
    fn the_scan_paths_are_fixed_outside_the_clone() {
        for path in [LIST_PATH, ANSWER_PATH] {
            assert!(path.starts_with(SCAN_DIR) && !path.starts_with("/work"));
        }
        assert!(CREDENTIAL_FILES.iter().all(|f| f.starts_with("/home/station/")));
    }
}
