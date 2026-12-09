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

/// `sh -c` script run as root: `$1` the base, `$2` the repository, `$3` the list, `$4` the scan directory. It writes the full
/// diff (`log -p --text`: binary files as text, commit messages too) of `$1..HEAD` to a file there and greps it for the list.
/// Exit 0: a value is in it; 1: none; 2: grep failed; 3: the log could not be made.
pub(crate) const DIFF_SCRIPT: &str = r#"base="$1"; repo="$2"; list="$3"; out="$4/diff.txt"
if ! git -c "safe.directory=$repo" -C "$repo" log -p --text --no-color "$base..HEAD" > "$out"; then rm -f "$out"; exit 3; fi
grep -aFq -f "$list" "$out"
status=$?
rm -f "$out"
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

fn args(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| p.to_string()).collect()
}

/// Lists the credential's values (before the station runs). Only the exit status is read; the command prints nothing.
pub(crate) fn build_list(sandbox: &dyn Sandbox, name: &str) -> Result<(), Refusal> {
    let mut argv = args(&["python3", "-I", "-c", LIST_SNIPPET]);
    argv.extend(CREDENTIAL_FILES.iter().chain([&LIST_PATH]).map(|p| p.to_string()));
    match root(sandbox, name, &argv, "list")? {
        0 => Ok(()),
        _ => Err(Refusal::At("list")),
    }
}

/// After the station answered and before anything leaves: stops what the model's user left running (so nothing can change the
/// files under the scan), then scans the answer and, when `export_base` is given, the diff of the commits about to be exported.
pub(crate) fn scan_run(sandbox: &dyn Sandbox, uid: u32, name: &str, answer: &str, export_base: Option<&str>) -> Result<(), Refusal> {
    // pkill exits 1 when nothing matched.
    if !matches!(root(sandbox, name, &args(&["pkill", "-KILL", "-u", &uid.to_string()]), "answer")?, 0 | 1) {
        return Err(Refusal::At("answer"));
    }
    match sandbox.put_file(name, ANSWER_PATH, answer.as_bytes()) {
        Ok(()) => {}
        Err(SandboxError::Interrupted) => return Err(Refusal::Interrupted),
        Err(_) => return Err(Refusal::At("answer")),
    }
    // grep: 0 a value was found, 1 none, anything else the scan itself failed. Only a clean 1 passes.
    if root(sandbox, name, &args(&["grep", "-aFq", "-f", LIST_PATH, ANSWER_PATH]), "answer")? != 1 {
        return Err(Refusal::At("answer"));
    }
    if let Some(base) = export_base
        && root(sandbox, name, &args(&["sh", "-c", DIFF_SCRIPT, "sh", base, CLONE, LIST_PATH, SCAN_DIR]), "bundle")? != 1
    {
        return Err(Refusal::At("bundle"));
    }
    Ok(())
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
        Command::new("sh").args(["-c", DIFF_SCRIPT, "sh", base]).arg(repo).arg(list).arg(scan).output().unwrap().status.code().unwrap()
    }

    #[test]
    fn the_diff_script_finds_a_value_in_any_added_line_or_message_and_otherwise_says_clean() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, scan) = (dir.path().join("repo"), dir.path().join("scan"));
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::create_dir_all(&scan).unwrap();
        let list = dir.path().join("secrets");
        std::fs::write(&list, format!("{TOKEN}\n")).unwrap();
        let git = |args: &[&str]| {
            let out = Command::new("git").arg("-C").arg(&repo).args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(args).output().unwrap();
            assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        };
        git(&["init", "-q", "-b", "main"]);
        std::fs::write(repo.join("a.txt"), "one\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "base"]);
        let base = git(&["rev-parse", "HEAD"]);
        // Nothing new, then a clean commit.
        assert_eq!(run_diff(&repo, &base, &list, &scan), 1);
        std::fs::write(repo.join("a.txt"), "one\ntwo\n").unwrap();
        git(&["commit", "-q", "-am", "clean"]);
        assert_eq!(run_diff(&repo, &base, &list, &scan), 1);
        // A value in an added line of a text file, in a binary file, and in a message each count.
        type Write<'a> = Box<dyn Fn() + 'a>;
        let cases: [(&str, Write); 3] = [
            ("text", Box::new(|| std::fs::write(repo.join("b.txt"), format!("x {TOKEN} y\n")).unwrap())),
            ("binary", Box::new(|| std::fs::write(repo.join("b.bin"), [&[0u8, 1, 2][..], TOKEN.as_bytes(), &[0u8, 255][..]].concat()).unwrap())),
            ("message", Box::new(|| std::fs::write(repo.join("c.txt"), "c\n").unwrap())),
        ];
        for (what, write) in cases {
            git(&["reset", "-q", "--hard", "HEAD"]);
            let head = git(&["rev-parse", "HEAD"]);
            write();
            git(&["add", "."]);
            let message = if what == "message" { format!("note {TOKEN}") } else { "add".to_string() };
            git(&["commit", "-q", "-m", &message]);
            assert_eq!(run_diff(&repo, &base, &list, &scan), 0, "{what}");
            git(&["reset", "-q", "--hard", &head]);
        }
        // It leaves nothing behind in the scan directory.
        assert_eq!(std::fs::read_dir(&scan).unwrap().count(), 0);
        // An unusable base or list is an error (not "clean").
        assert_eq!(run_diff(&repo, "0123456789abcdef0123456789abcdef01234567", &list, &scan), 3);
        assert_eq!(run_diff(&repo, &base, &dir.path().join("missing"), &scan), 2);
    }

    #[test]
    fn the_scan_paths_are_fixed_outside_the_clone() {
        for path in [LIST_PATH, ANSWER_PATH] {
            assert!(path.starts_with(SCAN_DIR) && !path.starts_with("/work"));
        }
        assert!(CREDENTIAL_FILES.iter().all(|f| f.starts_with("/home/station/")));
    }
}
