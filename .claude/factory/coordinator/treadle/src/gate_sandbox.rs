//! The gate and app sandbox runner: the one place branch code runs for a code-flow issue. A job is a copy of the issue's
//! workspace in a fresh `sbx` sandbox that first has the registries and a trusted provisioning script, then fetches the
//! locked dependencies as the restricted user, then loses its network for good, and only then runs the trusted `gate.py`
//! (or, for the app step, the job's command). Whatever happens, the sandbox is removed.
//!
//! Fail closed: any failure before the gate run destroys the sandbox and answers `REFUSED gate sandbox: <why>` with
//! exit 2; a failed `set_network(None)` means nothing from the branch runs at all. No secret is ever put in an
//! argument vector, an environment or a log: the sandbox holds no credential (the restricted user is made here, without
//! the model's), and the only environment of the run is the throwaway database's URL, the port and two fixed paths.
//!
//! The hidden command `treadle gate-sandbox run --job <json> --config <toml>` runs one job with the real `sbx` and
//! prints the gate's output on standard output, so `bgstep` writes the `.out` and `.exit` files around it; the files the
//! job names are written into the job's `out_dir`, and what was dropped is told on standard error.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::claude_cmd::new_nonce;
use crate::config::{GateSandboxConfig, load};
use crate::runner::{HOME, describe, named};
use crate::sandbox::{ExecUser, Network, Process, Sandbox, SandboxError, SandboxSpec, Sbx};

/// The prefix of every gate sandbox's name; the sweep at the start of a job removes the stale ones.
pub const GATE_PREFIX: &str = "treadle-gate-";
/// Where the clone is inside the sandbox: the path `provision.sh` expects.
const CLONE: &str = "/work/repo";
const MAIN_MOUNT: &str = "/opt/treadle/main";
const TILES_MOUNT: &str = "/opt/treadle/tiles";
const GATE_PY: &str = "/opt/treadle/gate.py";
const PROVISION_PATH: &str = "/opt/treadle/provision.sh";
const BROWSERS: &str = "/opt/treadle/browsers";
/// Inputs the job gives the gate (the faults) and the folder the named outputs are read from.
const IN_DIR: &str = "/tmp/gate-in";
const OUT_DIR: &str = "/tmp/gate-out";
const FAULTS_PATH: &str = "/tmp/gate-in/faults.json";

const SETUP_TIMEOUT: Duration = Duration::from_secs(60);
/// Provisioning installs packages and compiles tools; fetching downloads the locks' crates and packages.
const PROVISION_TIMEOUT: Duration = Duration::from_secs(1800);
const FETCH_TIMEOUT: Duration = Duration::from_secs(1800);
const NETWORK_SLACK: Duration = Duration::from_secs(300);
pub const MAX_FILE: u64 = 8 * 1024 * 1024;
pub const MAX_TOTAL: u64 = 32 * 1024 * 1024;
const REASON_CHARS: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateSandboxJob {
    pub issue: String,
    /// `red`, `green`, `tests` or `app`.
    pub step: String,
    /// The issue's worktree on the host: the sandbox is cloned from it, never mounted writable.
    pub workspace: PathBuf,
    /// The main checkout: mounted read-only, the source of the trusted `gate.py` and `Cargo.lock`.
    pub main: PathBuf,
    pub head: String,
    pub base: String,
    pub red: Option<String>,
    pub port: u16,
    pub faults_file: Option<PathBuf>,
    pub proved: Option<String>,
    pub out_dir: PathBuf,
    pub timeout: Duration,
    /// The app step's command, run instead of `gate.py`.
    pub command: Option<Vec<String>>,
    /// The restricted user's numeric id (the station sandboxes' `restricted_uid`).
    pub restricted_uid: u32,
    /// The files to read out of the sandbox's output folder, by name.
    pub outputs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobResult {
    pub exit: i32,
    pub out: String,
    pub files: Vec<(String, Vec<u8>)>,
    /// Outputs not returned, each with its reason (a bad name or size, a wrong picture, a file that is not there).
    pub dropped: Vec<String>,
}

const REFUSED: i32 = 2;

fn refused(why: &str) -> JobResult {
    let why: String = why.chars().take(REASON_CHARS).collect();
    JobResult { exit: REFUSED, out: format!("REFUSED gate sandbox: {why}\n"), files: vec![], dropped: vec![] }
}

fn hex(value: &str) -> bool {
    !value.is_empty() && value.len() <= 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A revision name the gate takes: not an option, no space or control character.
fn plain_ref(value: &str) -> bool {
    !value.is_empty() && !value.starts_with('-') && !value.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// An output name: `[A-Za-z0-9._-]{1,64}`, and not a dot name.
fn valid_output_name(name: &str) -> bool {
    (1..=64).contains(&name.len()) && !name.starts_with('.') && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn valid_job(job: &GateSandboxJob) -> Result<(), String> {
    if !job.issue.strip_prefix("CLM-").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
        return Err("the issue is not a CLM number".into());
    }
    if !["red", "green", "tests", "app"].contains(&job.step.as_str()) {
        return Err("the step is not red, green, tests or app".into());
    }
    if !hex(&job.head) || !plain_ref(&job.base) || job.red.as_deref().is_some_and(|r| !hex(r)) || job.proved.as_deref().is_some_and(|p| !hex(p)) {
        return Err("a head, base, red or proved revision is not a revision".into());
    }
    if (job.step == "green") != job.red.is_some() {
        return Err("green needs a red commit and no other step takes one".into());
    }
    if (job.step == "tests") != job.faults_file.is_some() {
        return Err("tests needs the faults file and no other step takes one".into());
    }
    match (&job.command, job.step.as_str()) {
        (Some(command), "app") if !command.is_empty() => {}
        (None, "app") => return Err("the app step needs a command".into()),
        (Some(_), _) => return Err("only the app step takes a command".into()),
        _ => {}
    }
    if job.outputs.iter().any(|n| !valid_output_name(n)) {
        return Err("an output name is not [A-Za-z0-9._-]{1,64}".into());
    }
    if job.timeout.is_zero() || !job.workspace.is_absolute() || !job.main.is_absolute() {
        return Err("the timeout, the workspace or the main checkout is not usable".into());
    }
    Ok(())
}

/// The start time inside a gate sandbox's name (`treadle-gate-<epoch>-<fragment>`); `None` for any other.
fn started_at(name: &str) -> Option<i64> {
    let (epoch, fragment) = name.strip_prefix(GATE_PREFIX)?.split_once('-')?;
    (!fragment.is_empty() && epoch.bytes().all(|b| b.is_ascii_digit())).then(|| epoch.parse().ok()).flatten()
}

/// Removes the gate sandboxes a dead run left: older than the longest a job can take, or of an unknown name. A younger
/// one may be another job's, running now, and is left alone (as the model stations' sweep does).
fn remove_stale(sandbox: &dyn Sandbox, now: i64, job: &GateSandboxJob) {
    let max_age = (job.timeout + PROVISION_TIMEOUT + FETCH_TIMEOUT + NETWORK_SLACK + Duration::from_secs(600)).as_secs();
    let oldest_live = now.saturating_sub(i64::try_from(max_age).unwrap_or(i64::MAX));
    let Ok(names) = sandbox.list_named(GATE_PREFIX) else { return };
    for name in names.into_iter().filter(|n| n.starts_with(GATE_PREFIX)) {
        if started_at(&name).is_none_or(|t| t < oldest_live) {
            let _ = sandbox.remove(&name);
        }
    }
}

/// Removes the sandbox when it goes out of scope, a panic or an early return included.
struct Destroy<'a> {
    sandbox: &'a dyn Sandbox,
    name: String,
}

impl Drop for Destroy<'_> {
    fn drop(&mut self) {
        let _ = self.sandbox.remove(&self.name);
    }
}

fn argv(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

/// The environment of the fetch and of the run: in-sandbox constants only, never a host value.
fn base_env() -> Vec<(String, String)> {
    vec![("HOME".to_string(), HOME.to_string()), ("PLAYWRIGHT_BROWSERS_PATH".to_string(), BROWSERS.to_string())]
}

/// The last line of provision's output, strictly `DATABASE_URL=postgres://...` with no space, quote or control character.
fn database_url(stdout: &str) -> Option<String> {
    let line = stdout.lines().rev().find(|l| !l.trim().is_empty())?;
    let url = line.strip_prefix("DATABASE_URL=")?;
    (url.starts_with("postgres://")
        && url.len() > "postgres://".len()
        && url.bytes().all(|b| b.is_ascii_graphic() && b != b'"' && b != b'\'' && b != b'\\' && b != b'`' && b != b'$'))
    .then(|| url.to_string())
}

fn has_magic(name: &str, bytes: &[u8]) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".png") {
        bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a])
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        bytes.starts_with(&[0xff, 0xd8, 0xff])
    } else {
        true
    }
}

/// Runs a root or restricted command that must exit 0; the reason names the command's first word and its status only
/// (its output is the sandbox's, never repeated).
fn must(
    sandbox: &dyn Sandbox,
    name: &str,
    user: ExecUser,
    env: &[(String, String)],
    workdir: Option<&str>,
    command: &[String],
    timeout: Duration,
) -> Result<String, String> {
    match sandbox.exec(name, user, env, workdir, command, timeout) {
        Ok(output) if output.status == 0 => Ok(output.stdout),
        Ok(output) => Err(format!("{} exited {}", command[0], output.status)),
        Err(e) => Err(format!("{}: {}", command[0], describe(&e))),
    }
}

/// Runs one job. Every step is a call of `sandbox`; see the module's text for the order.
pub fn run_job(sandbox: &dyn Sandbox, cfg: &GateSandboxConfig, job: &GateSandboxJob, now: &dyn Fn() -> i64) -> JobResult {
    if let Err(why) = valid_job(job) {
        return refused(&why);
    }
    let started = now();
    remove_stale(sandbox, started, job);
    // Everything read from the host is read before the sandbox exists.
    let provision = match std::fs::read(&cfg.provision_script) {
        Ok(bytes) => bytes,
        Err(e) => return refused(&format!("the provision script cannot be read: {e}")),
    };
    let faults = match &job.faults_file {
        Some(path) => match std::fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(e) => return refused(&format!("the faults file cannot be read: {e}")),
        },
        None => None,
    };
    let name = match new_nonce().and_then(|nonce| named("gate", started, &nonce)) {
        Ok(name) => name,
        Err(why) => return refused(&why),
    };

    let spec = SandboxSpec {
        name: name.clone(),
        source_repo: job.workspace.clone(),
        cpus: cfg.cpus,
        memory: cfg.memory.clone(),
        network: Network::Registries(cfg.registries.clone()),
        read_only_mounts: vec![(job.main.clone(), MAIN_MOUNT.to_string()), (cfg.tiles_dir.clone(), TILES_MOUNT.to_string())],
    };
    if let Err(e) = sandbox.create(&spec) {
        // A failed create may still have left something behind.
        let _ = sandbox.remove(&name);
        return refused(&format!("the sandbox could not be created: {}", describe(&e)));
    }
    let _destroy = Destroy { sandbox, name: name.clone() };
    let name = name.as_str();
    let uid = job.restricted_uid;
    let restricted = ExecUser::Uid(uid);
    let owner = format!("{uid}:{uid}");
    let workspace = job.workspace.to_string_lossy();
    let root = |command: &[String], timeout| must(sandbox, name, ExecUser::Root, &[], None, command, timeout);

    // Only the registries, while the tools and the locked dependencies are fetched.
    if let Err(e) = sandbox.set_network(name, &Network::Registries(cfg.registries.clone())) {
        return refused(&format!("the registries could not be allowed: {}", describe(&e)));
    }
    // The clone lands at the workspace's own path; provision.sh knows it at CLONE. No model credential is copied.
    let setup: Vec<Vec<String>> = vec![
        argv(&["mkdir", "-p", "/work"]),
        vec!["mv".into(), workspace.to_string(), CLONE.into()],
        vec!["useradd".into(), "-u".into(), uid.to_string(), "-m".into(), "-d".into(), HOME.into(), "-s".into(), "/bin/sh".into(), "station".into()],
        vec!["git".into(), "config".into(), "--file".into(), format!("{HOME}/.gitconfig"), "safe.directory".into(), CLONE.into()],
        vec!["chown".into(), "-h".into(), owner.clone(), format!("{HOME}/.gitconfig")],
        argv(&["mkdir", "-p", IN_DIR, OUT_DIR]),
        vec!["chown".into(), owner.clone(), OUT_DIR.into()],
    ];
    for step in &setup {
        if let Err(why) = root(step, SETUP_TIMEOUT) {
            return refused(&format!("setup failed: {why}"));
        }
    }
    if let Err(e) = sandbox.put_file(name, PROVISION_PATH, &provision) {
        return refused(&format!("the provision script could not be placed: {}", describe(&e)));
    }
    let role = if job.step == "app" { "app" } else { "gate" };
    let url = match root(&["bash".into(), PROVISION_PATH.into(), role.into()], PROVISION_TIMEOUT) {
        Ok(stdout) => match database_url(&stdout) {
            Some(url) => url,
            None => return refused("provisioning gave no DATABASE_URL line"),
        },
        Err(why) => return refused(&format!("provisioning failed: {why}")),
    };
    // The clone belongs to the restricted user from here (links are not followed).
    if let Err(why) = root(&["chown".into(), "-R".into(), "-h".into(), owner, CLONE.into()], SETUP_TIMEOUT) {
        return refused(&format!("setup failed: {why}"));
    }

    // The clone must be what the gate is to judge.
    let env = base_env();
    let git = |args: &[&str]| must(sandbox, name, restricted, &env, Some(CLONE), &argv(args), SETUP_TIMEOUT);
    match git(&["git", "rev-parse", "HEAD"]) {
        Ok(head) if head.trim() == job.head => {}
        Ok(_) => return refused("the clone is not at the head to be judged"),
        Err(why) => return refused(&format!("the clone cannot be read: {why}")),
    }
    let mut revisions = vec![format!("{}^{{commit}}", job.base)];
    revisions.extend(job.red.iter().map(|r| format!("{r}^{{commit}}")));
    for revision in &revisions {
        if let Err(why) = git(&["git", "rev-parse", "--verify", "--end-of-options", revision]) {
            return refused(&format!("the clone lacks a revision the gate needs: {why}"));
        }
    }

    // Fetch step: no package code runs.
    let fetch = [(CLONE.to_string(), argv(&["cargo", "fetch", "--locked"])), (format!("{CLONE}/tests/e2e"), argv(&["npm", "ci", "--ignore-scripts"]))];
    for (dir, command) in &fetch {
        if let Err(why) = must(sandbox, name, restricted, &env, Some(dir), command, FETCH_TIMEOUT) {
            return refused(&format!("the fetch step failed: {why}"));
        }
    }

    // No network from here on. If this cannot be shown, nothing from the branch runs.
    if let Err(e) = sandbox.set_network(name, &Network::None) {
        return refused(&format!("the network could not be closed: {}", describe(&e)));
    }
    if let Some(bytes) = &faults
        && let Err(e) = sandbox.put_file(name, FAULTS_PATH, bytes)
    {
        return refused(&format!("the faults could not be placed: {}", describe(&e)));
    }

    // The gate's whole environment.
    let mut run_env = base_env();
    run_env.push(("DATABASE_URL".to_string(), url));
    run_env.push(("E2E_PORT".to_string(), job.port.to_string()));
    let command = match &job.command {
        Some(command) => command.clone(),
        None => {
            let mut c = argv(&["python3", GATE_PY, &job.step, "--repo", CLONE, "--base", &job.base]);
            if let Some(red) = &job.red {
                c.extend(["--red".to_string(), red.clone()]);
            }
            if faults.is_some() {
                c.extend(["--faults".to_string(), FAULTS_PATH.to_string()]);
            }
            if let Some(proved) = &job.proved {
                c.extend(["--proved".to_string(), proved.clone()]);
            }
            c
        }
    };
    let output = match sandbox.exec(name, restricted, &run_env, Some(CLONE), &command, job.timeout) {
        Ok(output) => output,
        Err(SandboxError::TimedOut) => return refused("timed out"),
        Err(e) => return refused(&format!("the gate could not be run: {}", describe(&e))),
    };
    if !(0..=255).contains(&output.status) {
        return refused("the gate was killed");
    }

    let (files, dropped) = read_outputs(sandbox, name, &job.outputs);
    JobResult { exit: output.status, out: output.stdout, files, dropped }
}

/// The named files of the output folder, each checked; what fails a check is dropped and told.
fn read_outputs(sandbox: &dyn Sandbox, name: &str, names: &[String]) -> (Vec<(String, Vec<u8>)>, Vec<String>) {
    let (mut files, mut dropped, mut total) = (Vec::new(), Vec::new(), 0u64);
    for file in names {
        if !valid_output_name(file) {
            dropped.push(format!("{file}: not an allowed name"));
            continue;
        }
        let bytes = match sandbox.get_file(name, &format!("{OUT_DIR}/{file}"), MAX_FILE) {
            Ok(bytes) => bytes,
            Err(e) => {
                dropped.push(format!("{file}: {}", describe(&e)));
                continue;
            }
        };
        let size = bytes.len() as u64;
        if size > MAX_FILE || total.saturating_add(size) > MAX_TOTAL {
            dropped.push(format!("{file}: too large"));
        } else if !has_magic(file, &bytes) {
            dropped.push(format!("{file}: not the kind of picture its name says"));
        } else {
            total += size;
            files.push((file.clone(), bytes));
        }
    }
    (files, dropped)
}

// ---------------------------------------------------------------------------------------------- the command

struct CliArgs {
    job: PathBuf,
    config: PathBuf,
    root: PathBuf,
}

fn parse_cli(args: &[String]) -> Result<CliArgs, String> {
    if args.len() < 2 || args[0] != "gate-sandbox" || args[1] != "run" {
        return Err("usage: treadle gate-sandbox run --job <file> --config <file> [--root <dir>]".into());
    }
    let (mut job, mut config, mut root) = (None, None, PathBuf::from("."));
    let mut rest = args[2..].iter();
    while let Some(arg) = rest.next() {
        let mut value = |what: &str| rest.next().map(PathBuf::from).ok_or(format!("{what} needs a value"));
        match arg.as_str() {
            "--job" => job = Some(value("--job")?),
            "--config" => config = Some(value("--config")?),
            "--root" => root = value("--root")?,
            other => return Err(format!("unexpected argument {other}")),
        }
    }
    Ok(CliArgs { job: job.ok_or("--job needs a file")?, config: config.ok_or("--config needs a file")?, root })
}

/// Writes the returned files into `dir`, each through a temporary name and a rename (never through a link).
fn write_files(dir: &Path, files: &[(String, Vec<u8>)]) -> Result<(), String> {
    for (name, bytes) in files {
        if !valid_output_name(name) {
            return Err(format!("{name} is not an allowed name"));
        }
        let tmp = dir.join(format!(".{name}.tmp"));
        let _ = std::fs::remove_file(&tmp);
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(|e| format!("{} cannot be written: {e}", tmp.display()))?;
        std::io::Write::write_all(&mut file, bytes).map_err(|e| format!("{} cannot be written: {e}", tmp.display()))?;
        std::fs::rename(&tmp, dir.join(name)).map_err(|e| format!("{name} cannot be put in place: {e}"))?;
    }
    Ok(())
}

/// `treadle gate-sandbox run`: gives the gate's own exit status as `Ok(true)` (0), `Ok(false)` (1) or an empty `Err` (2 and
/// anything else), after the output is printed.
pub fn run_cli(args: &[String]) -> Result<bool, String> {
    let parsed = parse_cli(args)?;
    let text = std::fs::read_to_string(&parsed.job).map_err(|e| format!("{} cannot be read: {e}", parsed.job.display()))?;
    let job: GateSandboxJob = serde_json::from_str(&text).map_err(|e| format!("the job file is not a job: {e}"))?;
    let root = std::fs::canonicalize(&parsed.root).map_err(|e| format!("{} cannot be found: {e}", parsed.root.display()))?;
    let cfg = load(&root, &parsed.config).map_err(|problems| problems.join("\n"))?;
    let gate = cfg.implement().map_err(|p| p.join("; "))?.gate_sandbox.clone().ok_or("[implement.gate_sandbox] is not configured")?;
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().and_then(|d| i64::try_from(d.as_secs()).ok()).unwrap_or(0);
    let result = run_job(&Sbx::new(Process), &gate, &job, &now);
    if let Err(why) = write_files(&job.out_dir, &result.files) {
        print!("{}", result.out);
        eprintln!("{why}");
        return Err(String::new());
    }
    print!("{}", result.out);
    for line in &result.dropped {
        eprintln!("dropped {line}");
    }
    match result.exit {
        0 => Ok(true),
        1 => Ok(false),
        _ => Err(String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::ExecOutput;
    use std::cell::RefCell;
    use std::collections::HashMap;

    const URL: &str = "DATABASE_URL=postgres://treadle_gate@localhost/cityloom?host=/run/treadle-pg";
    const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

    #[derive(Debug, Clone, PartialEq)]
    enum Call {
        List(String),
        Create(SandboxSpec),
        SetNetwork(Network),
        Exec { user: ExecUser, env: Vec<(String, String)>, argv: Vec<String> },
        Put(String),
        Get(String),
        Remove(String),
    }

    struct Fake {
        calls: RefCell<Vec<Call>>,
        listing: Vec<String>,
        deny: Result<(), SandboxError>,
        provision_stdout: String,
        head: String,
        gate: Result<ExecOutput, SandboxError>,
        files: HashMap<String, Vec<u8>>,
    }

    impl Fake {
        fn new() -> Fake {
            Fake {
                calls: RefCell::new(vec![]),
                listing: vec![],
                deny: Ok(()),
                provision_stdout: format!("noise\n{URL}\n"),
                head: HEAD.to_string(),
                gate: Ok(ExecOutput { status: 0, stdout: "PASS\n".into(), stderr: String::new() }),
                files: HashMap::new(),
            }
        }
        fn calls(&self) -> Vec<Call> {
            self.calls.borrow().clone()
        }
    }

    impl Sandbox for Fake {
        fn create(&self, spec: &SandboxSpec) -> Result<(), SandboxError> {
            self.calls.borrow_mut().push(Call::Create(spec.clone()));
            Ok(())
        }
        fn set_network(&self, _: &str, network: &Network) -> Result<(), SandboxError> {
            self.calls.borrow_mut().push(Call::SetNetwork(network.clone()));
            if *network == Network::None { self.deny.clone() } else { Ok(()) }
        }
        fn exec(&self, _: &str, user: ExecUser, env: &[(String, String)], _: Option<&str>, argv: &[String], _: Duration) -> Result<ExecOutput, SandboxError> {
            self.calls.borrow_mut().push(Call::Exec { user, env: env.to_vec(), argv: argv.to_vec() });
            let ok = |stdout: &str| Ok(ExecOutput { status: 0, stdout: stdout.into(), stderr: String::new() });
            match argv[0].as_str() {
                "bash" => ok(&self.provision_stdout),
                "git" if argv[1] == "rev-parse" && argv[2] == "HEAD" => ok(&format!("{}\n", self.head)),
                "python3" => self.gate.clone(),
                _ if argv[0] == "echo" => self.gate.clone(),
                _ => ok(""),
            }
        }
        fn remove(&self, name: &str) -> Result<(), SandboxError> {
            self.calls.borrow_mut().push(Call::Remove(name.into()));
            Ok(())
        }
        fn list_named(&self, prefix: &str) -> Result<Vec<String>, SandboxError> {
            self.calls.borrow_mut().push(Call::List(prefix.into()));
            Ok(self.listing.clone())
        }
        fn put_file(&self, _: &str, dest: &str, _: &[u8]) -> Result<(), SandboxError> {
            self.calls.borrow_mut().push(Call::Put(dest.into()));
            Ok(())
        }
        fn get_file(&self, _: &str, src: &str, _: u64) -> Result<Vec<u8>, SandboxError> {
            self.calls.borrow_mut().push(Call::Get(src.into()));
            self.files.get(src).cloned().ok_or(SandboxError::NotFound)
        }
    }

    struct Env {
        dir: tempfile::TempDir,
        cfg: GateSandboxConfig,
    }

    fn env() -> Env {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("provision.sh"), "#!/bin/bash\n").unwrap();
        std::fs::write(dir.path().join("faults.json"), "[]").unwrap();
        let cfg = GateSandboxConfig {
            cpus: 4,
            memory: "8g".into(),
            red_timeout_min: 30,
            green_timeout_min: 30,
            app_timeout_min: 30,
            provision_script: dir.path().join("provision.sh"),
            tiles_dir: "/srv/tiles".into(),
            registries: vec!["index.crates.io".into(), "static.crates.io".into()],
        };
        Env { dir, cfg }
    }

    fn job(step: &str) -> GateSandboxJob {
        GateSandboxJob {
            issue: "CLM-12".into(),
            step: step.into(),
            workspace: "/srv/worktrees/clm-12".into(),
            main: "/srv/main".into(),
            head: HEAD.into(),
            base: "origin/main".into(),
            red: (step == "green").then(|| "abcdef0".to_string()),
            port: 8140,
            faults_file: None,
            proved: None,
            out_dir: "/tmp/out".into(),
            timeout: Duration::from_secs(600),
            command: None,
            restricted_uid: 2001,
            outputs: vec![],
        }
    }

    fn tests_job(env: &Env) -> GateSandboxJob {
        GateSandboxJob { faults_file: Some(env.dir.path().join("faults.json")), ..job("tests") }
    }

    fn run(fake: &Fake, env: &Env, job: &GateSandboxJob) -> JobResult {
        run_job(fake, &env.cfg, job, &|| 1_800_000_000)
    }

    fn index_of(calls: &[Call], pred: impl Fn(&Call) -> bool) -> usize {
        calls.iter().position(pred).expect("the call is there")
    }

    fn is_exec(call: &Call, first: &str) -> bool {
        matches!(call, Call::Exec { argv, .. } if argv[0] == first)
    }

    #[test]
    fn the_order_is_create_provision_fetch_deny_run_destroy() {
        let (fake, env) = (Fake::new(), env());
        let result = run(&fake, &env, &job("red"));
        assert_eq!((result.exit, result.out.as_str()), (0, "PASS\n"));
        let calls = fake.calls();
        let create = index_of(&calls, |c| matches!(c, Call::Create(_)));
        let provision = index_of(&calls, |c| is_exec(c, "bash"));
        let fetch = index_of(&calls, |c| is_exec(c, "cargo"));
        let npm = index_of(&calls, |c| is_exec(c, "npm"));
        let deny = index_of(&calls, |c| *c == Call::SetNetwork(Network::None));
        let gate = index_of(&calls, |c| is_exec(c, "python3"));
        let remove = calls.iter().rposition(|c| matches!(c, Call::Remove(_))).unwrap();
        assert!(create < provision && provision < fetch && fetch < npm && npm < deny && deny < gate && gate < remove, "{calls:?}");
        assert_eq!(remove, calls.len() - 1, "nothing after the destroy");
        let Call::Create(spec) = &calls[create] else { unreachable!() };
        assert_eq!(spec.network, Network::Registries(env.cfg.registries.clone()));
        assert_eq!(spec.source_repo, job("red").workspace);
        assert_eq!(spec.read_only_mounts, vec![("/srv/main".into(), MAIN_MOUNT.to_string()), ("/srv/tiles".into(), TILES_MOUNT.to_string())]);
        assert!(spec.name.starts_with(GATE_PREFIX), "{}", spec.name);
        assert!(calls.contains(&Call::SetNetwork(Network::Registries(env.cfg.registries.clone()))));
        // Nothing of the branch runs before the registries are closed: every command before the deny is a setup or fetch.
    }

    #[test]
    fn a_failed_deny_never_runs_the_gate() {
        let (mut fake, env) = (Fake::new(), env());
        fake.deny = Err(SandboxError::Failed("rule not removed".into()));
        let result = run(&fake, &env, &job("green"));
        assert_eq!(result.exit, 2);
        assert!(result.out.starts_with("REFUSED gate sandbox: the network could not be closed"), "{}", result.out);
        let calls = fake.calls();
        assert!(!calls.iter().any(|c| is_exec(c, "python3")), "{calls:?}");
        assert!(!calls.iter().any(|c| matches!(c, Call::Get(_))), "nothing is read out of it");
        assert!(matches!(calls.last(), Some(Call::Remove(_))), "and it is destroyed");
    }

    #[test]
    fn the_gate_runs_as_the_restricted_user_with_only_the_gate_environment() {
        let (fake, env) = (Fake::new(), env());
        let mut j = job("green");
        j.proved = Some("fedcba9".into());
        run(&fake, &env, &j);
        let calls = fake.calls();
        let Some(Call::Exec { user, env: run_env, argv }) = calls.iter().find(|c| is_exec(c, "python3")) else { panic!("{calls:?}") };
        assert_eq!(*user, ExecUser::Uid(2001));
        let mut keys: Vec<&str> = run_env.iter().map(|(k, _)| k.as_str()).collect();
        keys.sort();
        assert_eq!(keys, ["DATABASE_URL", "E2E_PORT", "HOME", "PLAYWRIGHT_BROWSERS_PATH"]);
        let get = |k: &str| run_env.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str());
        assert_eq!(get("DATABASE_URL"), Some(&URL["DATABASE_URL=".len()..]));
        assert_eq!(get("E2E_PORT"), Some("8140"));
        assert_eq!(argv[..3], ["python3", GATE_PY, "green"]);
        assert!(argv.windows(2).any(|w| w == ["--red", "abcdef0"]) && argv.windows(2).any(|w| w == ["--base", "origin/main"]));
        assert!(argv.windows(2).any(|w| w == ["--proved", "fedcba9"]));
        assert!(argv.iter().all(|a| !a.contains("postgres://")), "no URL in an argument vector");
        // Root runs only the setup, provision and the chown; every fetch and git command is the restricted user's.
        for c in &calls {
            if let Call::Exec { user: ExecUser::Root, argv, .. } = c {
                assert!(["mkdir", "mv", "useradd", "git", "chown", "bash"].contains(&argv[0].as_str()), "{argv:?}");
                assert!(argv[0] != "git" || argv.contains(&"--file".to_string()), "root git only writes the user's gitconfig: {argv:?}");
            }
        }
        // The model's credentials are never copied in.
        assert!(!calls.iter().any(|c| matches!(c, Call::Exec { argv, .. } if argv.iter().any(|a| a.contains("credentials")))));
    }

    #[test]
    fn outputs_with_bad_names_or_sizes_are_dropped() {
        let (mut fake, env) = (Fake::new(), env());
        let png = [&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a][..], b"data"].concat();
        for (name, bytes) in [
            ("shot.png", png.clone()),
            ("fake.png", b"<html>".to_vec()),
            ("pic.jpg", vec![0xff, 0xd8, 0xff, 0xe0]),
            ("bad.jpg", b"GIF89".to_vec()),
            ("big.txt", vec![b'x'; MAX_FILE as usize + 1]),
            ("report.txt", b"ok".to_vec()),
        ] {
            fake.files.insert(format!("{OUT_DIR}/{name}"), bytes);
        }
        let mut j = job("red");
        j.outputs = ["shot.png", "fake.png", "pic.jpg", "bad.jpg", "big.txt", "report.txt", "missing.txt"].map(String::from).to_vec();
        let result = run(&fake, &env, &j);
        let kept: Vec<&str> = result.files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(kept, ["shot.png", "pic.jpg", "report.txt"]);
        let dropped = result.dropped.join("\n");
        for name in ["fake.png", "bad.jpg", "big.txt", "missing.txt"] {
            assert!(dropped.contains(name), "{dropped}");
        }
        // A name outside the pattern never reaches the sandbox: the job is refused whole.
        for bad in ["../x", "a/b", "", ".hidden", &"n".repeat(65), "sp ace"] {
            let mut j = job("red");
            j.outputs = vec![bad.to_string()];
            let fake = Fake::new();
            let result = run(&fake, &env, &j);
            assert_eq!(result.exit, 2, "{bad}");
            assert!(fake.calls().iter().all(|c| !matches!(c, Call::Create(_) | Call::Get(_))), "{bad}");
        }
        // The total is limited too.
        let mut fake = Fake::new();
        let names: Vec<String> = (0..5).map(|i| format!("f{i}.txt")).collect();
        for n in &names {
            fake.files.insert(format!("{OUT_DIR}/{n}"), vec![b'x'; MAX_FILE as usize]);
        }
        let mut j = job("red");
        j.outputs = names;
        let result = run(&fake, &env, &j);
        assert_eq!((result.files.len(), result.dropped.len()), (4, 1));
    }

    #[test]
    fn a_gate_pass_fail_and_refused_keep_gate_py_exit_codes() {
        let env = env();
        for (status, stdout) in [(0, "PASS\n"), (1, "FAIL page\n"), (2, "REFUSED red gate: dirty\n")] {
            let mut fake = Fake::new();
            fake.gate = Ok(ExecOutput { status, stdout: stdout.into(), stderr: String::new() });
            let result = run(&fake, &env, &job("red"));
            assert_eq!((result.exit, result.out.as_str()), (status, stdout));
        }
        let mut fake = Fake::new();
        fake.gate = Ok(ExecOutput { status: -1, stdout: "partial".into(), stderr: String::new() });
        let result = run(&fake, &env, &job("red"));
        assert_eq!(result.exit, 2);
        assert!(result.out.starts_with("REFUSED gate sandbox:"), "a gate killed by a signal has no verdict");
    }

    #[test]
    fn the_sandbox_is_destroyed_after_a_timeout() {
        let (mut fake, env) = (Fake::new(), env());
        fake.gate = Err(SandboxError::TimedOut);
        let result = run(&fake, &env, &tests_job(&env));
        assert_eq!((result.exit, result.out.as_str()), (2, "REFUSED gate sandbox: timed out\n"));
        assert!(matches!(fake.calls().last(), Some(Call::Remove(_))));
    }

    #[test]
    fn a_stale_gate_sandbox_is_removed_at_start() {
        let (mut fake, env) = (Fake::new(), env());
        let now = 1_800_000_000;
        fake.listing = vec![
            format!("{GATE_PREFIX}{}-aaaaaaaa", now - 100_000),
            format!("{GATE_PREFIX}{}-bbbbbbbb", now - 30),
            format!("{GATE_PREFIX}odd"),
            "treadle-triage-1-aaaaaaaa".into(),
        ];
        run(&fake, &env, &job("red"));
        let calls = fake.calls();
        assert_eq!(calls[0], Call::List(GATE_PREFIX.into()));
        let removed_early: Vec<&Call> = calls.iter().take_while(|c| !matches!(c, Call::Create(_))).filter(|c| matches!(c, Call::Remove(_))).collect();
        assert_eq!(removed_early, [&Call::Remove(format!("{GATE_PREFIX}{}-aaaaaaaa", now - 100_000)), &Call::Remove(format!("{GATE_PREFIX}odd"))]);
    }

    #[test]
    fn the_app_step_runs_the_given_command_not_gate_py() {
        let (fake, env) = (Fake::new(), env());
        let mut j = job("app");
        j.command = Some(argv(&["echo", "serve"]));
        let result = run(&fake, &env, &j);
        assert_eq!(result.exit, 0);
        let calls = fake.calls();
        assert!(!calls.iter().any(|c| is_exec(c, "python3")));
        let Some(Call::Exec { user, env: run_env, .. }) = calls.iter().find(|c| is_exec(c, "echo")) else { panic!("{calls:?}") };
        assert_eq!(*user, ExecUser::Uid(2001));
        assert!(run_env.iter().any(|(k, _)| k == "DATABASE_URL") && run_env.iter().any(|(k, _)| k == "E2E_PORT"));
        assert!(calls.iter().any(|c| matches!(c, Call::Exec { argv, .. } if argv[0] == "bash" && argv[2] == "app")), "the app role is provisioned");
        let mut gate_step_with_command = job("red");
        gate_step_with_command.command = Some(argv(&["echo"]));
        assert_eq!(run(&Fake::new(), &env, &gate_step_with_command).exit, 2);
        assert_eq!(run(&Fake::new(), &env, &job("app")).exit, 2, "the app step needs a command");
    }

    #[test]
    fn provision_output_without_a_database_url_line_refuses() {
        let env = env();
        for stdout in [
            "",
            "all done\n",
            "DATABASE_URL=mysql://x\n",
            "DATABASE_URL=postgres://a b\n",
            "DATABASE_URL=postgres://u@h/d\nmore\n",
            " DATABASE_URL=postgres://u@h/d\n",
        ] {
            let mut fake = Fake::new();
            fake.provision_stdout = stdout.into();
            let result = run(&fake, &env, &job("red"));
            assert_eq!(result.exit, 2, "{stdout:?}");
            assert!(result.out.starts_with("REFUSED gate sandbox: provisioning gave no DATABASE_URL line"), "{}", result.out);
            let calls = fake.calls();
            assert!(!calls.iter().any(|c| is_exec(c, "python3") || is_exec(c, "cargo")), "{stdout:?}");
            assert!(matches!(calls.last(), Some(Call::Remove(_))));
        }
    }

    #[test]
    fn a_clone_at_another_head_is_refused_and_destroyed() {
        let (mut fake, env) = (Fake::new(), env());
        fake.head = "f".repeat(40);
        let result = run(&fake, &env, &job("red"));
        assert!(result.out.contains("not at the head"), "{}", result.out);
        assert!(!fake.calls().iter().any(|c| is_exec(c, "python3")));
    }

    #[test]
    fn a_panic_still_destroys_the_sandbox() {
        let fake = Fake::new();
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = Destroy { sandbox: &fake, name: "treadle-gate-1-aa".into() };
            panic!("boom");
        }));
        assert!(caught.is_err());
        assert_eq!(fake.calls(), [Call::Remove("treadle-gate-1-aa".into())]);
    }

    #[test]
    fn the_command_line_takes_a_job_and_a_config() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let parsed = parse_cli(&args(&["gate-sandbox", "run", "--job", "j.json", "--config", "t.toml"])).unwrap();
        assert_eq!((parsed.job, parsed.config), (PathBuf::from("j.json"), PathBuf::from("t.toml")));
        assert!(parse_cli(&args(&["gate-sandbox", "run", "--config", "t.toml"])).is_err());
        assert!(parse_cli(&args(&["gate-sandbox", "run", "--job", "j", "--config", "t", "--x"])).is_err());
    }

    #[test]
    fn written_files_never_go_through_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        std::fs::write(&outside, "keep").unwrap();
        let out = dir.path().join("out");
        std::fs::create_dir(&out).unwrap();
        std::os::unix::fs::symlink(&outside, out.join("a.txt")).unwrap();
        write_files(&out, &[("a.txt".into(), b"new".to_vec())]).unwrap();
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "keep");
        assert_eq!(std::fs::read_to_string(out.join("a.txt")).unwrap(), "new");
        assert!(write_files(&out, &[("../b".into(), vec![])]).is_err());
    }
}
