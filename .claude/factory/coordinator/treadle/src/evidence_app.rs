//! The code flow's evidence of the running app: the app is built and served in the `app` gate sandbox, which takes the screenshots
//! (English and fr-CA, one page each) and hands them back as data. The host never runs the branch's code or the app: this module
//! holds no shell, no process and no server, only a `AppRunner`, which in the real pass is `gate_sandbox::run_job`.
//!
//! What comes back is what `run_job` lets out of a sandbox (an allow-listed name, a size cap, the picture's magic bytes) and
//! nothing else: a screenshot that was not asked for is ignored, one that was asked for and did not come is a gap. Everything the
//! evidence folder ends up holding is scanned for secrets (`evidence::sweep`), and a secret found deletes the file and makes the
//! whole capture a gap: nothing is published, and the folder is removed. Pages that were planned and gave no screenshot are a gap.
//!
//! The pages shown are the ones of the app the branch changes: a changed `web/<page>.html`, and the page of a changed
//! `web/<page>.js` or `.css` when `web/<page>.html` exists. A branch that changes no page has nothing a person could see (server,
//! model): its evidence is the red and green gate reports alone, no app job is run, and the PR says so (`factory-evidence` 1.3).
//!
//! The screenshots are the INITIAL loads of the changed pages, not the feature exercised: their captions and the PR say so. A page
//! that needs a project opens as a redirect to `index.html?missing=1` when cold; the capture cannot tell (carried: live, the capture
//! should run the plan's named spec or a seeded project).

use std::path::{Path, PathBuf};
use std::time::Duration;

use treadle_core::record::Flow;

use crate::config::GateSandboxConfig;
use crate::evidence::{self, Capture, Facts, Gap, Plan, TextSource, file_name, new_evidence_dir, plain_segment, plan_capture, spec, sweep, write_new};
use crate::gate_cmd::GateCmd;
use crate::gate_sandbox::{GateSandboxJob, JobResult, lease_for, run_job};
use crate::implement_pass::{CaptureError, CaptureReq, Captured, Capturer, Shot};
use crate::sandbox::Sandbox;
use crate::store::{Step as Lease, Store};

/// The trusted capture script, run in place from the read-only main checkout (as `gate.py` is).
pub const APP_SCRIPT: &str = "/opt/treadle/main/.claude/factory/capture-app.sh";
/// The step name of the capture's lease (the host capture's too: one capture at a time per issue).
const CAPTURE_STEP: &str = "capture";
/// The most of the gate reports the PR's code block shows.
const TEXT_SHOWN: usize = 8000;
/// The longest an output name may be (`gate_sandbox`'s rule).
const NAME_MAX: usize = 64;
const MAX_FILE: usize = 8 * 1024 * 1024;
const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

// -------------------------------------------------------------------------------------------------------- the plan

/// The captures of a code-flow branch: the gate reports, then each changed page in English and in fr-CA. Anything that is not a
/// known shape is a `Capture::Gap`. Called by `plan_capture` for `Flow::Code`.
pub fn plan_code(changed: &[String], port: u16, dir: &Path) -> Plan {
    let caption = "The red gate's report (the new tests failing) and the green gate's report at the head (the same tests passing)".to_string();
    let mut caps = vec![Capture::Text { caption, file: file_name(1, "gate-report", "txt"), source: TextSource::GateReport }];
    let (mut pages, mut gaps): (Vec<&str>, Vec<Capture>) = (Vec::new(), Vec::new());
    for path in changed {
        let Some(name) = path.strip_prefix("web/").and_then(|rest| rest.strip_suffix(".html")) else { continue };
        if !plain_segment(name) {
            gaps.push(Capture::Gap(format!("{path}: not a plain page name, so it is not served or shown")));
        } else if !pages.contains(&name) {
            pages.push(name);
        }
    }
    for page in pages {
        for (label, lang, tag) in [("English", "en-CA", "en"), ("fr-CA", "fr-CA", "fr-CA")] {
            let url = format!("http://127.0.0.1:{port}/{page}.html");
            let file = file_name(caps.len() + 1, &format!("{page}-{tag}"), "png");
            if file.len() > NAME_MAX {
                gaps.push(Capture::Gap(format!("web/{page}.html: its screenshot's file name is longer than {NAME_MAX} characters")));
                break;
            }
            caps.push(Capture::Screenshot {
                caption: format!("Full-page screenshot of the initial load of the {label} page {url} in the running app (the page as first opened, not the feature exercised)"),
                out: dir.join(&file),
                spec: spec("npx", &["playwright", "screenshot", "--full-page", "--lang", lang, &url, &file], "tests/e2e"),
                file,
                url,
            });
        }
    }
    caps.extend(gaps);
    Plan { captures: caps, skipped: Vec::new() }
}

/// What the script is given for one screenshot.
struct Shown {
    lang: String,
    url: String,
    file: String,
    caption: String,
}

fn shown_of(cap: &Capture, port: u16) -> Result<Option<Shown>, Gap> {
    let Capture::Screenshot { caption, file, url, spec, .. } = cap else { return Ok(None) };
    let lang = spec.args.iter().position(|a| a == "--lang").and_then(|i| spec.args.get(i + 1)).cloned().unwrap_or_default();
    let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    let url_ok = url.strip_prefix(&format!("http://127.0.0.1:{port}/")).is_some_and(plain);
    if !(plain(&lang) && plain(file) && file.ends_with(".png") && url_ok) {
        return Err(Gap(format!("the plan for {file} is not one the app sandbox takes")));
    }
    Ok(Some(Shown { lang, url: url.clone(), file: file.clone(), caption: caption.clone() }))
}

// ------------------------------------------------------------------------------------------------------- the capture

/// Runs a job in a sandbox and answers what came out. The real one is `SandboxRunner`.
pub trait AppRunner {
    fn run(&self, job: &GateSandboxJob) -> JobResult;
}

/// `gate_sandbox::run_job` with the real (or a fake) sandbox.
pub struct SandboxRunner<'a> {
    pub sandbox: &'a dyn Sandbox,
    pub cfg: &'a GateSandboxConfig,
    pub now: &'a dyn Fn() -> i64,
}

impl AppRunner for SandboxRunner<'_> {
    fn run(&self, job: &GateSandboxJob) -> JobResult {
        run_job(self.sandbox, self.cfg, job, self.now)
    }
}

/// The capture of the code flow: in the `app` gate sandbox, never on the host. A heavy lease is held for it, so the limit on
/// heavy steps counts it.
pub struct AppCapturer<'a> {
    pub gate: &'a GateCmd,
    pub runner: &'a dyn AppRunner,
    pub store: &'a Store,
    pub heavy_limit: u32,
    /// The main checkout (mounted read-only in the sandbox: the trusted script comes from it).
    pub main: PathBuf,
    /// The base the branch is judged against (`origin/main`).
    pub base: String,
    pub restricted_uid: u32,
    pub timeout: Duration,
    /// Token values no capture may hold.
    pub secrets: Vec<String>,
}

fn gap(why: impl Into<String>) -> CaptureError {
    CaptureError::Gap(why.into())
}

/// One line of the sandbox's output, short, with nothing that pings anyone, and withheld when it holds a secret.
fn excerpt(out: &str, secrets: &[String]) -> String {
    let line: String = out.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().chars().take(200).collect();
    match evidence::scan(out.as_bytes(), secrets) {
        Some(what) => format!("(its output is withheld: it holds {what})"),
        None => line.replace('@', "@\u{200b}"),
    }
}

impl Capturer for AppCapturer<'_> {
    fn capture(&self, req: &CaptureReq) -> Result<Captured, CaptureError> {
        if req.flow != Flow::Code {
            return Err(gap("the app sandbox captures only the code flow's evidence"));
        }
        match self.store.running_heavy(req.now) {
            Ok(running) if running >= self.heavy_limit => return Err(CaptureError::Busy),
            Ok(_) => {}
            Err(e) => return Err(gap(e.to_string())),
        }
        let lease = Lease {
            issue: req.issue.to_string(),
            step: CAPTURE_STEP.to_string(),
            head: req.head.to_string(),
            pid: 0,
            started_at: req.now,
            expires_at: req.now + i64::try_from(lease_for(self.timeout).as_secs()).unwrap_or(i64::MAX / 2),
            heavy: true,
            verdict_path: None,
        };
        self.store.begin_step(&lease).map_err(|e| gap(e.to_string()))?;
        let result = self.capture_held(req);
        let _ = self.store.finish_step(req.issue, CAPTURE_STEP);
        result
    }
}

impl AppCapturer<'_> {
    fn capture_held(&self, req: &CaptureReq) -> Result<Captured, CaptureError> {
        let dir = new_evidence_dir(self.gate, req.issue, req.dir).map_err(|g| gap(g.0))?;
        let result = self.in_sandbox(req, &dir);
        if result.is_err() {
            // Nothing of a capture that failed is kept: it may hold what the scan found.
            let _ = std::fs::remove_dir_all(&dir);
        }
        result
    }

    /// The changed paths and the page of each changed script or style sheet of a page that exists (a plain file, no link followed).
    fn changed_with_pages(&self, req: &CaptureReq) -> Vec<String> {
        let mut all = req.changed.to_vec();
        for path in req.changed {
            let page = path.strip_prefix("web/").and_then(|r| r.strip_suffix(".js").or_else(|| r.strip_suffix(".css")));
            let Some(page) = page.filter(|p| plain_segment(p)) else { continue };
            let html = format!("web/{page}.html");
            if !all.contains(&html) && std::fs::symlink_metadata(req.dir.join(&html)).is_ok_and(|m| m.is_file()) {
                all.push(html);
            }
        }
        all
    }

    fn in_sandbox(&self, req: &CaptureReq, dir: &Path) -> Result<Captured, CaptureError> {
        let plan = plan_capture(Flow::Code, &self.changed_with_pages(req), &Facts::new(), &[], req.port, dir);
        let gaps: Vec<&str> = plan.captures.iter().filter_map(|c| if let Capture::Gap(why) = c { Some(why.as_str()) } else { None }).collect();
        if !gaps.is_empty() {
            return Err(gap(gaps.join("; ")));
        }
        let mut shots = Vec::new();
        for cap in &plan.captures {
            shots.extend(shown_of(cap, req.port).map_err(|g| gap(g.0))?);
        }
        let caption = plan_caption(&plan);
        let report = report_file(&plan).ok_or_else(|| gap("the plan has no gate report"))?;
        if shots.is_empty() {
            // Nothing a person sees: the gate reports alone, and no app job.
            write_new(&dir.join(&report), req.gate_report.as_bytes()).map_err(|g| gap(g.0))?;
            sweep(dir, &self.secrets).map_err(|g| gap(g.0))?;
            let shot = Shot { n: 1, caption, file: report, text: Some(req.gate_report.chars().take(TEXT_SHOWN).collect()) };
            return Ok(Captured { dir: dir.to_path_buf(), shots: vec![shot], skipped: plan.skipped });
        }
        let mut command: Vec<String> = ["sh", APP_SCRIPT, &req.port.to_string()].map(String::from).to_vec();
        for shot in &shots {
            command.extend([shot.lang.clone(), shot.url.clone(), shot.file.clone()]);
        }
        let job = GateSandboxJob {
            issue: req.issue.to_string(),
            step: "app".to_string(),
            workspace: req.dir.to_path_buf(),
            main: self.main.clone(),
            head: req.head.to_string(),
            base: self.base.clone(),
            red: None,
            port: req.port,
            faults_file: None,
            proved: None,
            out_dir: dir.to_path_buf(),
            timeout: self.timeout,
            command: Some(command),
            restricted_uid: self.restricted_uid,
            outputs: shots.iter().map(|s| s.file.clone()).collect(),
            report: None,
        };
        let result = self.runner.run(&job);
        if result.exit != 0 {
            return Err(gap(format!("the app could not be captured in its sandbox (exit {}): {}", result.exit, excerpt(&result.out, &self.secrets))));
        }
        if !result.dropped.is_empty() {
            let named: Vec<String> = result.dropped.iter().map(|d| excerpt(d, &self.secrets)).collect();
            return Err(gap(format!("the app sandbox's outputs were refused: {}", named.join("; "))));
        }
        if result.files.is_empty() {
            return Err(gap("the capture has no screenshot of the running app: the sandbox returned none"));
        }
        let mut steps =
            vec![evidence::Step { n: 1, caption: plan_caption(&plan), file: report_file(&plan).ok_or_else(|| gap("the plan has no gate report"))? }];
        write_new(&dir.join(&steps[0].file), req.gate_report.as_bytes()).map_err(|g| gap(g.0))?;
        for shot in &shots {
            let bytes = result
                .files
                .iter()
                .find(|(name, _)| *name == shot.file)
                .map(|(_, bytes)| bytes)
                .ok_or_else(|| gap(format!("{}: the app sandbox returned no such screenshot", shot.file)))?;
            if !bytes.starts_with(&PNG_MAGIC) || bytes.len() > MAX_FILE {
                return Err(gap(format!("{}: not a picture within the size cap", shot.file)));
            }
            write_new(&dir.join(&shot.file), bytes).map_err(|g| gap(g.0))?;
            steps.push(evidence::Step { n: u32::try_from(steps.len() + 1).unwrap_or(u32::MAX), caption: shot.caption.clone(), file: shot.file.clone() });
        }
        // The scan covers every file the folder holds: the report as well as the pictures (a text chunk of one included).
        sweep(dir, &self.secrets).map_err(|g| gap(g.0))?;
        let shots = steps
            .iter()
            .map(|s| Shot {
                n: s.n,
                caption: s.caption.clone(),
                file: s.file.clone(),
                text: (s.n == 1).then(|| req.gate_report.chars().take(TEXT_SHOWN).collect()),
            })
            .collect();
        Ok(Captured { dir: dir.to_path_buf(), shots, skipped: plan.skipped })
    }
}

fn report_file(plan: &Plan) -> Option<String> {
    plan.captures.iter().find_map(|c| if let Capture::Text { file, source: TextSource::GateReport, .. } = c { Some(file.clone()) } else { None })
}

fn plan_caption(plan: &Plan) -> String {
    plan.captures
        .iter()
        .find_map(|c| if let Capture::Text { caption, source: TextSource::GateReport, .. } = c { Some(caption.clone()) } else { None })
        .unwrap_or_default()
}

/// The pass's one `Capturer`: the code flow's evidence is the app sandbox's, every other flow's is the host's.
pub struct RoutedCapturer<'a> {
    pub host: &'a dyn Capturer,
    pub app: &'a dyn Capturer,
}

impl Capturer for RoutedCapturer<'_> {
    fn capture(&self, req: &CaptureReq) -> Result<Captured, CaptureError> {
        if req.flow == Flow::Code { self.app.capture(req) } else { self.host.capture(req) }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    const HEAD: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
    const TOKEN: &str = "ghp_0123456789abcdefghijklmnopqrstuvwxyz";

    fn png(extra: &[u8]) -> Vec<u8> {
        let mut bytes = PNG_MAGIC.to_vec();
        bytes.extend_from_slice(extra);
        bytes
    }

    struct World {
        _tmp: tempfile::TempDir,
        gate: GateCmd,
        wt: PathBuf,
        store: Store,
    }

    fn world() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let (main, worktrees) = (root.join("main"), root.join("worktrees"));
        let wt = worktrees.join("clm-7");
        std::fs::create_dir_all(&main).unwrap();
        std::fs::create_dir_all(wt.join("web")).unwrap();
        let gate = GateCmd {
            main,
            logs_dir: root.join("logs"),
            scratch_dir: root.join("scratch"),
            worktrees,
            docs_timeout: Duration::from_secs(60),
            tests_timeout: Duration::from_secs(60),
            parent_env: Vec::new(),
        };
        let store = Store::open(&root.join("t.db")).unwrap();
        World { _tmp: tmp, gate, wt, store }
    }

    /// A runner that records its jobs and answers with `answer`.
    struct Fake<'a> {
        jobs: RefCell<Vec<GateSandboxJob>>,
        answer: Box<dyn Fn(&GateSandboxJob) -> JobResult + 'a>,
    }

    impl AppRunner for Fake<'_> {
        fn run(&self, job: &GateSandboxJob) -> JobResult {
            self.jobs.borrow_mut().push(job.clone());
            (self.answer)(job)
        }
    }

    fn pictures(job: &GateSandboxJob) -> JobResult {
        JobResult { exit: 0, out: String::new(), files: job.outputs.iter().map(|n| (n.clone(), png(n.as_bytes()))).collect(), dropped: vec![] }
    }

    fn fake<'a>(answer: impl Fn(&GateSandboxJob) -> JobResult + 'a) -> Fake<'a> {
        Fake { jobs: RefCell::default(), answer: Box::new(answer) }
    }

    fn capturer<'a>(w: &'a World, runner: &'a dyn AppRunner, limit: u32, secrets: Vec<String>) -> AppCapturer<'a> {
        AppCapturer {
            gate: &w.gate,
            runner,
            store: &w.store,
            heavy_limit: limit,
            main: w.gate.main.clone(),
            base: "origin/main".into(),
            restricted_uid: 2001,
            timeout: Duration::from_secs(600),
            secrets,
        }
    }

    fn req<'a>(w: &'a World, changed: &'a [String], report: &'a str) -> CaptureReq<'a> {
        CaptureReq { issue: "CLM-7", dir: &w.wt, head: HEAD, port: 20007, flow: Flow::Code, changed, gate_report: report, database_url: "", now: 1_800_000_000 }
    }

    fn paths(p: &[&str]) -> Vec<String> {
        p.iter().map(|s| s.to_string()).collect()
    }

    fn gap_of(r: Result<Captured, CaptureError>) -> String {
        match r {
            Err(CaptureError::Gap(why)) => why,
            other => panic!("not a gap: {other:?}"),
        }
    }

    #[test]
    fn the_plan_has_the_reports_then_both_languages_per_page_and_gaps_for_the_rest() {
        let plan = plan_code(&paths(&["crates/x/src/a.rs", "web/map.html", "web/map.js", "web/about.html"]), 20007, Path::new("/e"));
        let files: Vec<&str> = plan
            .captures
            .iter()
            .map(|c| match c {
                Capture::Text { file, .. } | Capture::Screenshot { file, .. } => file.as_str(),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(files, ["01-gate-report.txt", "02-map-en.png", "03-map-fr-CA.png", "04-about-en.png", "05-about-fr-CA.png"]);
        let Capture::Screenshot { url, spec, .. } = &plan.captures[2] else { panic!() };
        assert_eq!(url, "http://127.0.0.1:20007/map.html");
        assert!(spec.args.windows(2).any(|w| w == ["--lang", "fr-CA"]), "{spec:?}");
        // A branch with no page of the app has the gate reports alone: nothing to show is no gap.
        for none in [paths(&["crates/x/src/a.rs"]), paths(&["web/map.js"]), paths(&[])] {
            let plan = plan_code(&none, 20007, Path::new("/e"));
            assert!(matches!(plan.captures.as_slice(), [Capture::Text { .. }]), "{none:?}: {plan:?}");
        }
        // The pictures say what they are: the first load of the page, not the feature exercised.
        let Capture::Screenshot { caption, .. } = &plan.captures[1] else { panic!() };
        assert!(caption.contains("initial load") && caption.contains("not the feature exercised"), "{caption}");
        let hostile = plan_code(&paths(&["web/a b.html", "web/../x.html"]), 20007, Path::new("/e"));
        assert_eq!(hostile.captures.iter().filter(|c| matches!(c, Capture::Gap(_))).count(), 2);
        assert!(!hostile.captures.iter().any(|c| matches!(c, Capture::Screenshot { .. })));
    }

    #[test]
    fn plan_capture_plans_the_code_flow_with_this_plan() {
        let changed = paths(&["web/map.html"]);
        let plan = plan_capture(Flow::Code, &changed, &Facts::new(), &[], 20007, Path::new("/e"));
        assert_eq!(plan, plan_code(&changed, 20007, Path::new("/e")));
    }

    #[test]
    fn the_code_flow_captures_in_the_app_sandbox_never_on_the_host() {
        let w = world();
        std::fs::write(w.wt.join("web/map.html"), "x").unwrap();
        let during = RefCell::new(None);
        let runner = fake(|job| {
            *during.borrow_mut() = Some(w.store.running_heavy(1_800_000_000).unwrap());
            pictures(job)
        });
        let changed = paths(&["crates/x/src/a.rs", "web/map.js"]);
        let captured = capturer(&w, &runner, 5, vec![]).capture(&req(&w, &changed, "red\n\ngreen")).unwrap();
        // One job, the app step, the trusted script from the read-only main mount, over a copy of the issue's workspace.
        let jobs = runner.jobs.borrow();
        assert_eq!(jobs.len(), 1);
        let job = &jobs[0];
        assert_eq!((job.step.as_str(), job.workspace.as_path(), job.head.as_str(), job.port), ("app", w.wt.as_path(), HEAD, 20007));
        let command = job.command.clone().unwrap();
        assert_eq!(command[..3], ["sh", APP_SCRIPT, "20007"]);
        assert_eq!(command[3..], ["en-CA", "http://127.0.0.1:20007/map.html", "02-map-en.png", "fr-CA", "http://127.0.0.1:20007/map.html", "03-map-fr-CA.png"]);
        assert_eq!(job.outputs, ["02-map-en.png", "03-map-fr-CA.png"]);
        assert!(job.red.is_none() && job.faults_file.is_none() && job.report.is_none());
        crate::gate_sandbox::valid_job(job).unwrap();
        // The capture held a heavy lease while it ran, and let it go.
        assert_eq!((*during.borrow(), w.store.running_heavy(1_800_000_000).unwrap()), (Some(1), 0));
        // What came back is in the evidence folder, outside the worktree, with the report first.
        assert!(!captured.dir.starts_with(&w.wt));
        let names: Vec<&str> = captured.shots.iter().map(|s| s.file.as_str()).collect();
        assert_eq!(names, ["01-gate-report.txt", "02-map-en.png", "03-map-fr-CA.png"]);
        assert_eq!(captured.shots[0].text.as_deref(), Some("red\n\ngreen"));
        assert_eq!(std::fs::read_to_string(captured.dir.join("01-gate-report.txt")).unwrap(), "red\n\ngreen");
        assert!(std::fs::read(captured.dir.join("02-map-en.png")).unwrap().starts_with(&PNG_MAGIC));
        assert_eq!(captured.shots.iter().map(|s| s.n).collect::<Vec<_>>(), [1, 2, 3]);
    }

    #[test]
    fn the_heavy_limit_is_kept_and_other_flows_are_not_captured_here() {
        let w = world();
        let runner = fake(pictures);
        let changed = paths(&["web/map.html"]);
        let busy = capturer(&w, &runner, 1, vec![]);
        w.store
            .begin_step(&Lease {
                issue: "CLM-9".into(),
                step: "red".into(),
                head: HEAD.into(),
                pid: 0,
                started_at: 1_800_000_000,
                expires_at: 1_800_009_999,
                heavy: true,
                verdict_path: None,
            })
            .unwrap();
        assert_eq!(busy.capture(&req(&w, &changed, "r")), Err(CaptureError::Busy));
        assert!(runner.jobs.borrow().is_empty());
        let mut docs = req(&w, &changed, "r");
        docs.flow = Flow::Docs;
        assert!(matches!(capturer(&w, &runner, 5, vec![]).capture(&docs), Err(CaptureError::Gap(_))));
        assert!(runner.jobs.borrow().is_empty());
    }

    #[test]
    fn a_secret_in_a_capture_fails_closed() {
        let changed = paths(&["web/map.html"]);
        type Answer = Box<dyn Fn(&GateSandboxJob) -> JobResult>;
        let cases: Vec<(&str, Answer, &str)> = vec![
            (
                "a token in a picture's text chunk",
                Box::new(|job| {
                    let mut r = pictures(job);
                    r.files[0].1 = png(format!("tEXt Comment\0{TOKEN}").as_bytes());
                    r
                }),
                "gate report",
            ),
            ("a token in the gate report", Box::new(pictures), TOKEN),
            (
                "a token value Treadle holds",
                Box::new(|job| {
                    let mut r = pictures(job);
                    r.files[1].1 = png(b"tEXt the-exact-secret-value");
                    r
                }),
                "gate report",
            ),
        ];
        for (name, answer, report) in cases {
            let w = world();
            let runner = fake(answer);
            let report = if report == "gate report" { "clean report".to_string() } else { format!("report with {report}") };
            let result = capturer(&w, &runner, 5, vec!["the-exact-secret-value".into()]).capture(&req(&w, &changed, &report));
            let why = gap_of(result);
            assert!(!why.contains(TOKEN) && !why.contains("the-exact-secret-value"), "{name}: {why}");
            assert!(why.contains("not published"), "{name}: {why}");
            // Nothing is left of the capture: no folder holds the token.
            let folder = w.gate.scratch_dir.join("clm-7/evidence-1");
            assert!(!folder.exists(), "{name}: {folder:?}");
            assert_eq!(w.store.running_heavy(1_800_000_000).unwrap(), 0, "{name}");
        }
    }

    #[test]
    fn a_secret_in_the_sandbox_output_is_not_repeated_in_the_gap() {
        let w = world();
        let runner = fake(|_| JobResult { exit: 1, out: format!("boom {TOKEN}\n"), files: vec![], dropped: vec![] });
        let why = gap_of(capturer(&w, &runner, 5, vec![]).capture(&req(&w, &paths(&["web/map.html"]), "r")));
        assert!(why.contains("exit 1") && why.contains("withheld") && !why.contains(TOKEN), "{why}");
        let runner = fake(|_| JobResult { exit: 1, out: "failed @everyone\n".into(), files: vec![], dropped: vec![] });
        let why = gap_of(capturer(&w, &runner, 5, vec![]).capture(&req(&w, &paths(&["web/map.html"]), "r")));
        assert!(!why.contains("@everyone") && why.contains("failed"), "{why}");
    }

    #[test]
    fn a_capture_with_no_screenshots_is_a_gap() {
        let changed = paths(&["web/map.html"]);
        let w = world();
        // The sandbox ran and returned nothing.
        let none = fake(|_| JobResult { exit: 0, out: String::new(), files: vec![], dropped: vec![] });
        assert!(gap_of(capturer(&w, &none, 5, vec![]).capture(&req(&w, &changed, "r"))).contains("no screenshot"));
        // One of two came back; one was dropped by the runner; a wrong picture; a failing run.
        let half = fake(|job| JobResult { files: pictures(job).files.into_iter().take(1).collect(), ..pictures(job) });
        assert!(gap_of(capturer(&w, &half, 5, vec![]).capture(&req(&w, &changed, "r"))).contains("03-map-fr-CA.png"));
        let dropped = fake(|job| JobResult { dropped: vec!["02-map-en.png: too large".into()], ..pictures(job) });
        assert!(gap_of(capturer(&w, &dropped, 5, vec![]).capture(&req(&w, &changed, "r"))).contains("too large"));
        let wrong = fake(|job| JobResult { files: job.outputs.iter().map(|n| (n.clone(), b"not a picture".to_vec())).collect(), ..pictures(job) });
        assert!(gap_of(capturer(&w, &wrong, 5, vec![]).capture(&req(&w, &changed, "r"))).contains("picture"));
        let failing = fake(|job| JobResult { exit: 2, out: "REFUSED gate sandbox: x\n".into(), ..pictures(job) });
        assert!(gap_of(capturer(&w, &failing, 5, vec![]).capture(&req(&w, &changed, "r"))).contains("exit 2"));
        // No gap leaves a folder or a lease behind.
        assert_eq!(w.store.running_heavy(1_800_000_000).unwrap(), 0);
        assert!(std::fs::read_dir(w.gate.scratch_dir.join("clm-7")).unwrap().next().is_none());
    }

    #[test]
    fn a_planned_page_with_no_screenshot_is_a_gap() {
        let w = world();
        let none = fake(|_| JobResult { exit: 0, out: String::new(), files: vec![], dropped: vec![] });
        let why = gap_of(capturer(&w, &none, 5, vec![]).capture(&req(&w, &paths(&["web/map.html"]), "r")));
        assert!(why.contains("no screenshot"), "{why}");
        assert_eq!(none.jobs.borrow().len(), 1);
    }

    #[test]
    fn a_branch_with_no_page_is_evidenced_by_the_gate_reports_alone() {
        let w = world();
        let runner = fake(pictures);
        let backend = paths(&["crates/x/src/a.rs", "web/map.js"]);
        let captured = capturer(&w, &runner, 5, vec![]).capture(&req(&w, &backend, "red\n\ngreen")).unwrap();
        assert!(runner.jobs.borrow().is_empty(), "no app job is started");
        assert_eq!(captured.shots.len(), 1);
        assert_eq!((captured.shots[0].file.as_str(), captured.shots[0].text.as_deref()), ("01-gate-report.txt", Some("red\n\ngreen")));
        assert_eq!(std::fs::read_to_string(captured.dir.join("01-gate-report.txt")).unwrap(), "red\n\ngreen");
        assert_eq!(w.store.running_heavy(1_800_000_000).unwrap(), 0);
        // The report is still scanned.
        let why = gap_of(capturer(&w, &runner, 5, vec![]).capture(&req(&w, &backend, TOKEN)));
        assert!(why.contains("not published") && !why.contains(TOKEN), "{why}");
    }

    #[test]
    fn what_the_runner_dropped_is_scanned_before_it_is_shown() {
        let w = world();
        let runner = fake(|job| JobResult { dropped: vec![format!("02-map-en.png: {TOKEN} @all")], ..pictures(job) });
        let why = gap_of(capturer(&w, &runner, 5, vec![]).capture(&req(&w, &paths(&["web/map.html"]), "r")));
        assert!(!why.contains(TOKEN) && !why.contains("@all") && why.contains("withheld"), "{why}");
    }

    #[test]
    fn a_picture_that_was_not_asked_for_is_ignored() {
        let w = world();
        let runner = fake(|job| {
            let mut r = pictures(job);
            r.files.push(("extra.png".into(), png(b"x")));
            r
        });
        let captured = capturer(&w, &runner, 5, vec![]).capture(&req(&w, &paths(&["web/map.html"]), "r")).unwrap();
        assert!(!captured.dir.join("extra.png").exists());
        assert_eq!(captured.shots.len(), 3);
    }

    #[test]
    fn the_routed_capturer_sends_the_code_flow_to_the_app_sandbox_and_the_rest_to_the_host() {
        struct Named(&'static str, RefCell<Vec<&'static str>>);
        impl Capturer for Named {
            fn capture(&self, _: &CaptureReq) -> Result<Captured, CaptureError> {
                self.1.borrow_mut().push(self.0);
                Err(CaptureError::Busy)
            }
        }
        let (host, app) = (Named("host", RefCell::default()), Named("app", RefCell::default()));
        let w = world();
        let changed = paths(&[]);
        let routed = RoutedCapturer { host: &host, app: &app };
        for flow in [Flow::Docs, Flow::Tests, Flow::Code] {
            let mut r = req(&w, &changed, "r");
            r.flow = flow;
            let _ = routed.capture(&r);
        }
        assert_eq!((host.1.borrow().len(), app.1.borrow().clone()), (2, vec!["app"]));
    }
}
