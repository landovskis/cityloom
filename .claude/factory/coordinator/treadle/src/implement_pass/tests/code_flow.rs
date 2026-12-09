//! Tests of the code flow in the implement pass: every place is placed and named by a dry run, and a step that is not built yet is
//! handed back to a person, never skipped.

use treadle_core::code_answers::{RedAnswer, RedDone};
use treadle_core::implement_text::{Finding as TextFinding, green_record, red_record, rejected_record, review_record};

use super::*;

const SETUP_LABEL: &str = "label+ S-needs-review";

/// What the code flow's places look like in the world: the head, the PR, the records, and what a dry run says of it.
struct Scene {
    name: &'static str,
    wt: Option<String>,
    pr: Option<String>,
    records: Vec<String>,
    says: &'static str,
}

fn finding() -> TextFinding {
    TextFinding { file: "crates/x/src/a.rs".into(), line: Some(3), defect: "wrong".into(), why: "because".into(), fix: "right it".into() }
}

fn red(n: u32) -> String {
    red_record(&sha(n), "FAIL red gate", "wrote the tests").unwrap()
}

fn green(n: u32) -> String {
    green_record(&sha(n), &[], "PASS green gate", "built it", None).unwrap()
}

fn findings_at(n: u32) -> String {
    review_record(1, treadle_core::record::Verdict::Findings, &sha(n), false, &[finding()], "").unwrap()
}

fn pass_at(n: u32) -> String {
    review_record(1, treadle_core::record::Verdict::Pass, &sha(n), false, &[], "").unwrap()
}

/// One scene for each place the code flow is in while the issue is working.
fn scenes() -> Vec<Scene> {
    let scene = |name, wt: Option<u32>, pr: Option<u32>, records: Vec<String>, says| Scene { name, wt: wt.map(sha), pr: pr.map(sha), records, says };
    vec![
        scene("no worktree", None, None, vec![], "make the workspace"),
        scene("no commits", Some(0), None, vec![], "write the red tests"),
        scene("commits, no red record", Some(5), None, vec![], "run the red gate"),
        scene("red at the head", Some(5), None, vec![red(5)], "run the implementer"),
        scene("findings at the PR's head", Some(1), Some(1), vec![green(1), findings_at(1)], "send the review's findings to the implementer"),
        scene("worktree ahead of the PR, findings", Some(2), Some(1), vec![green(1), findings_at(1)], "run the green gate"),
        scene("review owed, head not green", Some(2), Some(2), vec![green(1), findings_at(1)], "run the green gate"),
        scene(
            "rejected, not built",
            Some(1),
            Some(1),
            vec![green(1), pass_at(1), rejected_record(1, &sha(1), &[], "{}").unwrap()],
            "build the fixes of rejection 1",
        ),
        scene("green at the head", Some(1), None, vec![green(1)], "run the reviewer"),
        scene("green and passed", Some(1), None, vec![green(1), pass_at(1)], "capture the evidence and open or edit the PR"),
        scene("PR open, nothing owed", Some(1), Some(1), vec![green(1), pass_at(1)], "prepare the PR with the merge station"),
    ]
}

fn rig_for(scene: &Scene, flow_line: &str) -> Rig {
    let rig = Rig::with_flow(flow_line);
    {
        let mut s = rig.w.s.borrow_mut();
        s.wt = scene.wt.clone();
        s.pr = scene.pr.as_ref().map(|head| PrRef { number: 9, url: PR_URL.into(), head: head.clone(), author_is_bot: true });
    }
    for body in &scene.records {
        rig.w.add_comment("bot", body);
    }
    rig
}

fn dry(rig: &Rig) -> ImplementReport {
    rig.run_with(ImplementOpts { max: None, dry_run: true })
}

#[test]
fn a_code_issue_is_placed_and_dry_run_prints_its_step() {
    for flow_line in ["Flow: code", "no flow line"] {
        let first = &scenes()[1];
        let rig = rig_for(first, flow_line);
        let report = dry(&rig);
        assert_eq!(report.lines, ["CLM-7: would write the red tests"], "{flow_line}: {report:?}");
        assert!(report.errors.is_empty(), "{flow_line}: {report:?}");
        assert!(rig.w.calls.borrow().is_empty() && rig.w.written().is_empty(), "{flow_line}");
    }
}

#[test]
fn dry_run_for_every_code_place_runs_nothing_and_writes_nothing() {
    for scene in scenes() {
        let rig = rig_for(&scene, "Flow: code");
        let (comments, labels) = (rig.w.s.borrow().comments.len(), rig.w.s.borrow().labels.clone());
        let report = dry(&rig);
        assert_eq!(report.lines, [format!("CLM-7: would {}", scene.says)], "{}: {report:?}", scene.name);
        assert!(report.errors.is_empty(), "{}: {report:?}", scene.name);
        assert!(rig.w.calls.borrow().is_empty(), "{}: {:?}", scene.name, rig.w.calls.borrow());
        assert!(rig.w.written().is_empty(), "{}: {:?}", scene.name, rig.w.written());
        let s = rig.w.s.borrow();
        assert_eq!((s.comments.len(), &s.labels), (comments, &labels), "{}", scene.name);
        assert_eq!(rig.store.round(ID, GREEN).unwrap(), 0, "{}", scene.name);
    }
}

#[test]
fn a_code_step_not_built_yet_is_handed_back_not_skipped() {
    // The red build and the red gate are built (see `code_red`): every later step still is not.
    for scene in scenes().into_iter().filter(|s| s.wt.is_some() && !s.says.starts_with("write the red") && s.says != "run the red gate") {
        let rig = rig_for(&scene, "Flow: code");
        let report = rig.run();
        assert_eq!(report.handed_back, 1, "{}: {report:?}", scene.name);
        assert!(report.errors.is_empty(), "{}: {report:?}", scene.name);
        let note = handed_back_text(&rig);
        assert!(note.contains("code flow:") && note.contains("is not built yet"), "{}: {note}", scene.name);
        assert_eq!(rig.w.written().last().map(String::as_str), Some(SETUP_LABEL), "{}: {:?}", scene.name, rig.w.written());
        for call in ["writer", "test_writer", "gate", "red", "green", "import", "reviewer", "capture", "evidence_check", "prepare"] {
            assert_eq!(rig.w.called(call), 0, "{}: {call}", scene.name);
        }
        assert!(rig.w.s.borrow().pushed.is_none(), "{}: nothing is pushed", scene.name);
    }
}

#[test]
fn a_code_issue_without_a_worktree_gets_its_workspace_and_then_the_hand_back() {
    let rig = rig_for(&scenes()[0], "Flow: code");
    let report = rig.run();
    assert_eq!((report.advanced, report.handed_back), (1, 1), "{report:?}");
    assert!(report.lines.iter().any(|l| l.contains("workspace ready")), "{report:?}");
    assert!(handed_back_text(&rig).contains("is not built yet"));
}

fn handed_back_text(rig: &Rig) -> String {
    rig.w.s.borrow().comments.iter().rev().find(|c| c.body.starts_with("**Factory \u{b7} handed back**")).map(|c| c.body.clone()).unwrap_or_default()
}

#[test]
fn code_counters_are_reset_by_a_persons_continue() {
    let rig = rig_for(&scenes()[3], "Flow: code");
    assert_eq!(rig.run().handed_back, 1);
    rig.w.s.borrow_mut().labels.clear();
    let kinds = [GREEN, EVIDENCE, "red", "accept", "merge-fix", "merge-main", "merge-rerun", "merge-wait"];
    for kind in kinds {
        rig.store.bump_round(ID, kind).unwrap();
    }
    // Nobody has answered: the counters stay.
    rig.run();
    for kind in kinds {
        assert_eq!(rig.store.round(ID, kind).unwrap(), 1, "{kind}");
    }
    rig.w.add_comment("bot", "Carry on.");
    rig.run();
    for kind in kinds {
        assert_eq!(rig.store.round(ID, kind).unwrap(), 0, "{kind}");
    }
}

/// `gate` over a code or docs issue whose host database is down; says how it ended.
fn gate_with_database_down(flow: Flow) -> (String, usize) {
    let rig = rig_for(&scenes()[2], "Flow: code");
    rig.w.s.borrow_mut().database_fails = true;
    let said = rig.with_env(|env| {
        let raw = rig.w.raw();
        let (facts, text) = read_facts(env, &raw).unwrap();
        let ws = Workspace { dir: rig.w.dir.clone(), port: 20007 };
        let work = WorkIssue { key: ID.into(), branch: BRANCH.into(), flow };
        let cx = Ctx { id: ID, raw: &raw, facts: &facts, text: &text, plan: String::new(), ws, head: sha(5), work, flow };
        match gate(env, &cx) {
            Ok(_) => "went on".to_string(),
            Err(End::Failed(why) | End::Waiting(why) | End::HandedBack(why) | End::Skipped(why)) => why,
            Err(End::Stop(_)) => "stopped".to_string(),
        }
    });
    (said, rig.w.called("gate"))
}

#[test]
fn a_down_host_database_does_not_stop_a_code_flow_gate_and_still_stops_the_docs_gate() {
    let (said, ran) = gate_with_database_down(Flow::Docs);
    assert!(said.contains("docker is down"), "{said}");
    assert_eq!(ran, 0);
    let (said, ran) = gate_with_database_down(Flow::Code);
    assert!(!said.contains("docker is down") && said.contains("code flow"), "{said}");
    assert_eq!(ran, 0, "the docs gate never judges a code issue");
}

// ------------------------------------------------------------------------------------------------------- the red step

/// The plan record's comment, as the pass hands it to a station.
fn plan_of(rig: &Rig) -> String {
    rig.w.s.borrow().comments.iter().find(|c| c.body.starts_with("**Factory \u{b7} plan**")).unwrap().body.clone()
}

fn fresh() -> Rig {
    rig_for(&scenes()[1], "Flow: code")
}

fn red_done(red: &str, notes: &str, bundle: Option<Vec<u8>>) -> Ran<Written<RedAnswer>> {
    Ran::Done(Written {
        answer: RedAnswer::Done(RedDone { red: red.into(), tests: vec!["a_test".into()], stubs: vec!["fn a()".into()], notes: notes.into() }),
        bundle,
    })
}

fn red_fail(report: &str) -> GateState {
    GateState::Done { verdict: GateVerdict::Fail(report.into()), report: report.into() }
}

fn refused(why: &str) -> GateState {
    GateState::Done { verdict: GateVerdict::Refused(why.into()), report: String::new() }
}

/// The calls of a pass but the housekeeping ones.
fn calls(rig: &Rig) -> Vec<String> {
    rig.w.calls.borrow().iter().filter(|c| !c.starts_with("release") && *c != "ensure_workspace" && *c != "sweep").cloned().collect()
}

#[test]
fn a_red_issue_goes_from_plan_to_a_red_record() {
    let rig = fresh();
    let report = rig.run();
    assert!(report.errors.is_empty(), "{report:?}");
    let written = rig.w.written();
    // The red commit stays local: the branch is pushed once it is green, so a red pass writes its record and nothing else.
    assert_eq!(written[0], "comment **Factory \u{b7} red** `H1`", "{written:?}");
    assert!(written.iter().all(|w| !w.starts_with("push") && !w.starts_with("pr ") && !w.starts_with("evidence")), "{written:?}");
    assert!(rig.w.s.borrow().pushed.is_none() && rig.w.s.borrow().pr.is_none());
    // Then the next step, which is not built yet, is handed back: the red step did not skip it.
    assert!(handed_back_text(&rig).contains("the implementer's build is not built yet"), "{}", handed_back_text(&rig));
    assert_eq!(calls(&rig)[..3], ["red_test_writer", "import", "red"]);
    // The test-writer was given the head, the issue's port and no problems; the import is the red one with the plan and the key.
    assert_eq!(*rig.w.red_asked.borrow(), [(None, sha(0), 20007)]);
    assert_eq!(*rig.w.imports.borrow(), [(Mode::Red, plan_of(&rig), Some("CLM-7".to_string()))]);
    // The gate ran in the sandbox: no host database is asked for, and it judged the imported head.
    assert_eq!(*rig.w.gate_reqs.borrow(), [(1, String::new(), sha(1))]);
    // The record holds the gate's report and the writer's notes, and the red counter is back to nothing.
    let record = rig.w.s.borrow().comments.iter().find(|c| c.body.starts_with("**Factory \u{b7} red**")).unwrap().body.clone();
    assert!(record.contains("PASS red gate") && record.contains("wrote the red tests"), "{record}");
    assert_eq!(rig.store.round(ID, RED).unwrap(), 0);
    // A second pass writes nothing more of the red step.
    let before = rig.w.written();
    rig.run();
    assert_eq!(rig.w.called("red_test_writer"), 1);
    assert_eq!(rig.w.called("red"), 1);
    assert!(rig.w.written()[before.len()..].iter().all(|w| !w.contains("red**")), "{:?}", rig.w.written());
}

#[test]
fn a_red_gate_fail_goes_back_to_the_test_writer_then_hands_back_at_the_limit() {
    let rig = fresh();
    let limit = rig.cfg.rounds_red;
    for n in 1..=limit + 1 {
        rig.w.s.borrow_mut().gates.push_back(red_fail(&format!("FAIL red gate: round {n}")));
    }
    let report = rig.run();
    assert!(report.errors.is_empty() && report.handed_back == 1, "{report:?}");
    // The first round has no problems; each next one is given the gate's own report.
    let asked: Vec<Option<String>> = rig.w.red_asked.borrow().iter().map(|a| a.0.clone()).collect();
    let mut want = vec![None];
    want.extend((1..=limit).map(|n| Some(format!("FAIL red gate: round {n}"))));
    assert_eq!(asked, want);
    assert_eq!(rig.w.called("red"), (limit + 1) as usize);
    assert_eq!(rig.store.round(ID, RED).unwrap(), limit + 1);
    let note = handed_back_text(&rig);
    assert!(note.contains(&format!("round {}", limit + 1)) || note.contains(&format!("{} times", limit + 1)), "{note}");
    assert!(note.contains(&format!("FAIL red gate: round {}", limit + 1)), "the last report is in the hand-back: {note}");
    assert!(rig.w.s.borrow().pushed.is_none(), "a failing red gate pushes nothing");
    assert!(rig.w.written().iter().all(|w| !w.contains("red**")), "{:?}", rig.w.written());
    assert_eq!(rig.w.written().last().map(String::as_str), Some(SETUP_LABEL));
    // Rounds from the gate's own count: each gate run is told which round it is.
    let rounds: Vec<u32> = rig.w.gate_reqs.borrow().iter().map(|r| r.0).collect();
    assert_eq!(rounds, (1..=limit + 1).collect::<Vec<_>>());
}

#[test]
fn a_red_gate_that_passes_after_a_fail_resets_the_red_rounds() {
    let rig = fresh();
    rig.w.s.borrow_mut().gates.push_back(red_fail("FAIL red gate"));
    rig.run();
    assert_eq!(rig.store.round(ID, RED).unwrap(), 0);
    assert_eq!(rig.w.called("red_test_writer"), 2);
    assert!(rig.w.written().contains(&"comment **Factory \u{b7} red** `H2`".to_string()), "{:?}", rig.w.written());
}

#[test]
fn a_red_import_refusal_hands_back_with_the_reasons() {
    let rig = fresh();
    rig.w.s.borrow_mut().import_refused = true;
    let report = rig.run();
    assert_eq!(report.handed_back, 1, "{report:?}");
    let note = handed_back_text(&rig);
    assert!(note.contains("refused") && note.contains("- a symlink"), "{note}");
    assert_eq!(rig.w.called("red"), 0);
    assert!(rig.w.s.borrow().pushed.is_none());
}

#[test]
fn a_red_head_that_is_not_where_the_station_says_is_handed_back_ungated() {
    let rig = fresh();
    rig.w.s.borrow_mut().head_lie = true;
    let report = rig.run();
    assert_eq!(report.handed_back, 1, "{report:?}");
    assert!(handed_back_text(&rig).contains(&sha(99)));
    assert_eq!((rig.w.called("red"), rig.w.s.borrow().pushed.is_none()), (0, true));
}

#[test]
fn a_question_is_handed_back_whole() {
    let rig = fresh();
    rig.w
        .s
        .borrow_mut()
        .red_writers
        .push_back(Ran::Done(Written { answer: RedAnswer::Question("Which page is meant: the old one or the new?".into()), bundle: None }));
    let report = rig.run();
    assert_eq!(report.handed_back, 1, "{report:?}");
    assert!(handed_back_text(&rig).contains("Which page is meant: the old one or the new?"));
    assert_eq!((rig.w.called("import"), rig.w.called("red")), (0, 0));
    assert_eq!(rig.w.written().last().map(String::as_str), Some(SETUP_LABEL));
}

#[test]
fn a_red_answer_with_no_commits_is_handed_back() {
    let rig = fresh();
    rig.w.s.borrow_mut().red_writers.push_back(red_done(&sha(1), "n", None));
    let report = rig.run();
    assert_eq!(report.handed_back, 1, "{report:?}");
    assert!(handed_back_text(&rig).contains("no commits"), "{}", handed_back_text(&rig));
    assert_eq!(rig.w.called("import"), 0);
}

#[test]
fn a_bad_red_reply_is_asked_once_more_and_then_handed_back() {
    let rig = fresh();
    rig.w.s.borrow_mut().red_writers.extend([Ran::Bad("invalid result: red".into()), Ran::Bad("invalid result: red".into())]);
    let report = rig.run();
    assert_eq!((report.handed_back, rig.w.called("red_test_writer")), (1, 2), "{report:?}");
    assert!(handed_back_text(&rig).contains("test-writer gave no valid answer twice"));
}

/// The writes of a whole clean red pass.
fn clean_red_writes() -> Vec<String> {
    let rig = fresh();
    rig.run();
    rig.w.written()
}

#[test]
fn a_kill_around_the_red_record_repeats_nothing() {
    let golden = clean_red_writes();
    assert_eq!(golden[0], "comment **Factory \u{b7} red** `H1`");
    for n in 1..=golden.len() {
        let rig = fresh();
        rig.w.fail_at.set(Some(n));
        rig.w.kill.set(true);
        assert!(catch_unwind(AssertUnwindSafe(|| rig.run())).is_err(), "write {n} was reached");
        rig.w.fail_at.set(None);
        rig.run();
        assert_eq!(rig.w.written(), golden, "killed at write {n}");
        // The red gate ran once more at most per kill, and no round of a pass is counted.
        assert_eq!(rig.store.round(ID, RED).unwrap(), 0, "killed at write {n}");
        assert!(rig.w.s.borrow().pushed.is_none(), "killed at write {n}");
    }
}

#[test]
fn the_notes_file_is_removed_once_the_record_is_posted() {
    let rig = fresh();
    rig.run();
    let notes = rig._tmp.path().join("scratch").join("clm-7").join("red-notes.txt");
    assert!(!notes.exists(), "the notes are removed once the record is posted");
    let records = rig.w.s.borrow().comments.iter().filter(|c| c.body.starts_with("**Factory \u{b7} red**")).count();
    assert_eq!(records, 1);
}

#[test]
fn a_long_note_is_capped_before_it_is_kept_and_recorded() {
    let rig = fresh();
    rig.w.s.borrow_mut().red_writers.push_back(red_done(&sha(1), &"n".repeat(50_000), Some(vec![1])));
    rig.run();
    let record = rig.w.s.borrow().comments.iter().find(|c| c.body.starts_with("**Factory \u{b7} red**")).unwrap().body.clone();
    assert!(record.len() < 20_000 && record.contains("nnnn"), "{}", record.len());
}

#[test]
fn a_failed_write_and_a_second_pass_never_duplicates_a_red_write() {
    let golden = clean_red_writes();
    for n in 1..=golden.len() {
        let rig = fresh();
        rig.w.fail_at.set(Some(n));
        let first = rig.run();
        assert!(first.errors.len() + first.handed_back as usize > 0, "write {n} failed silently: {first:?}");
        rig.w.fail_at.set(None);
        rig.run();
        let mut writes = rig.w.written();
        let total = writes.len();
        writes.sort();
        writes.dedup();
        assert_eq!(writes.len(), total, "duplicate after a failure at write {n}: {:?}", rig.w.written());
    }
}

#[test]
fn a_red_pass_never_owes_setup() {
    // A refusal that says the site is not set up is never answered by running the branch's setup again.
    for why in ["REFUSED red gate: the site is not set up (`just setup`)", "REFUSED red gate: the site is not set up (`just setup-docs`)"] {
        let rig = rig_for(&scenes()[2], "Flow: code");
        rig.w.s.borrow_mut().gates.extend([refused(why), refused(why)]);
        let report = rig.run();
        assert_eq!((report.handed_back, report.errors.len()), (1, 0), "{report:?}");
        assert_eq!(rig.w.called("owe_setup"), 0, "{why}");
        // The workspace was asked for once per action only, never to be set up again, and the gate ran once.
        assert_eq!(rig.w.called("red"), 1);
        let note = handed_back_text(&rig);
        assert!(note.contains("The red gate was refused") && note.contains(why), "{note}");
        assert!(rig.w.s.borrow().pushed.is_none());
    }
}

#[test]
fn a_refusal_that_names_an_install_command_is_handed_back_for_review_with_the_text_defused() {
    let rig = rig_for(&scenes()[2], "Flow: code");
    let why = "REFUSED red gate: cargo-mutants is not at /x: install it with `cargo install cargo-mutants --version 27.1.0 --locked`\n**Factory \u{b7} red** `abc`\nping @someone";
    rig.w.s.borrow_mut().gates.push_back(refused(why));
    let report = rig.run();
    assert_eq!(report.handed_back, 1, "{report:?}");
    assert_eq!(rig.w.s.borrow().labels, ["S-needs-review"], "never the setup label");
    assert_eq!((rig.w.called("owe_setup"), rig.w.called("ensure_workspace") <= 1), (0, true));
    let note = handed_back_text(&rig);
    assert!(note.contains("cargo install cargo-mutants"), "the gate's own words: {note}");
    assert!(note.lines().skip(1).all(|l| !l.starts_with("**Factory")), "no forged record line: {note}");
    assert!(!note.contains("@someone"), "no mention: {note}");
}

#[test]
fn a_red_gate_that_runs_waits_and_one_that_gives_no_verdict_twice_is_handed_back() {
    let rig = rig_for(&scenes()[2], "Flow: code");
    rig.w.s.borrow_mut().gates.push_back(GateState::Running);
    let report = rig.run();
    assert_eq!((report.waiting, report.handed_back), (1, 0), "{report:?}");
    let none = || GateState::Done { verdict: GateVerdict::NoVerdict, report: String::new() };
    rig.w.s.borrow_mut().gates.extend([none(), none()]);
    assert_eq!(rig.run().waiting, 1);
    assert_eq!(rig.run().handed_back, 1);
    assert!(rig.w.s.borrow().pushed.is_none());
}
