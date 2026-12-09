//! The code flow's red step (`factory-build` steps 1 and 2): the red test-writer writes the failing tests and their stubs as
//! the red commit, the red gate runs them in the gate sandbox, and a pass is recorded.
//!
//! The red commit stays LOCAL: the branch is pushed only once it is green (README, spec table), so a red pass writes one thing,
//! the `red` record, preceded by a read of what it would write, so a pass killed around it repeats nothing. The writer's notes
//! are kept (capped) under the scratch folder between the actions, because the record is posted by a later one, and removed
//! once it is.
//!
//! A failed gate counts its round (`bump`) before the writer is asked again; a pass killed between the two counts that failure
//! again when the gate runs afresh. The docs flow's gate has the same shape (it can only hand back sooner), so this matches it.
//!
//! The host never runs the branch's code: the writer and the gate both run in sandboxes, and the host only imports the
//! writer's commits (`Mode::Red`, which refuses anything but tests, their stubs and the guard tables) and compares heads.

use std::path::PathBuf;

use treadle_core::claude::redact;
use treadle_core::code_answers::RedAnswer;
use treadle_core::implement_text;
use treadle_core::import_check::Mode;
use treadle_core::record::RecordKind;

use super::{Judged, judged};
use crate::implement_pass::{Ctx, End, GateReq, ImplementEnv, NO_VERDICT, Next, RED, ask, bump, failed, handed, interrupted, reset, round_of};
use crate::import::{ImportCtx, ImportRefusal};
use crate::source::IssueText;

/// The step name of the red gate's lease.
const GATE: &str = "red";

fn notes_path(env: &ImplementEnv, id: &str) -> Result<PathBuf, End> {
    let implement = env.cfg.implement().map_err(|p| End::Failed(format!("[implement] does not load: {}", p.join("; "))))?;
    let number = crate::workspace::issue_number(id).ok_or_else(|| End::Failed(format!("{id} has no issue number")))?;
    Ok(implement.scratch_dir.join(format!("clm-{number}")).join("red-notes.txt"))
}

/// The most of the writer's notes that are kept and recorded, in characters.
const NOTES_CAP: usize = 8 * 1024;

fn capped(notes: &str) -> String {
    match notes.char_indices().nth(NOTES_CAP) {
        Some((at, _)) => format!("{}\n[cut]", &notes[..at]),
        None => notes.to_string(),
    }
}

/// The test-writer's notes of its last round, as the record will hold them (none when it left none).
fn load_notes(env: &ImplementEnv, id: &str) -> Result<String, End> {
    let path = notes_path(env, id)?;
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => failed(format!("{} cannot be read: {e}", path.display())),
    }
}

fn save_notes(env: &ImplementEnv, id: &str, notes: &str) -> Result<(), End> {
    let path = notes_path(env, id)?;
    let fail = |e: &dyn std::fmt::Display| End::Failed(format!("{} cannot be written: {e}", path.display()));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| fail(&e))?;
    }
    crate::implement_real::write_private(&path, notes).map_err(|e| fail(&e))
}

/// Whether a `red` record for the head is already posted.
fn recorded(env: &ImplementEnv, cx: &Ctx, now: &IssueText) -> bool {
    now.comments
        .iter()
        .filter_map(treadle_core::record::parse_record)
        .any(|r| env.trust.counts(&r) && matches!(&r.kind, RecordKind::Red { sha } if *sha == cx.head))
}

/// Step 1: the red test-writer, its commits through the import checks. `problems` is the red gate's report on a later round.
pub(super) fn build(env: &ImplementEnv, cx: &Ctx, problems: Option<&str>) -> Result<Next, End> {
    let label = &env.cfg.needs_review_label;
    interrupted(env)?;
    let brief = cx.brief();
    let written = ask(env, cx.id, "red test-writer", || env.stations.red_test_writer(&brief, problems))?;
    let done = match written.answer {
        RedAnswer::Question(question) => return handed(env, cx.id, label, None, &question),
        RedAnswer::Done(done) => done,
    };
    let Some(bundle) = written.bundle else {
        return handed(env, cx.id, label, None, &format!("The red test-writer made no commits. Its notes: {}", done.notes));
    };
    // Kept before the import: a pass killed between the two asks the writer again and keeps its newer notes.
    save_notes(env, cx.id, &capped(&done.notes))?;
    let ctx = ImportCtx { plan: &cx.plan, red_key: Some(cx.id) };
    let imported = match env.git.import(&cx.ws.dir, Mode::Red, &bundle, &cx.head, &ctx) {
        Ok(imported) => imported,
        Err(ImportRefusal(reasons)) => {
            return handed(
                env,
                cx.id,
                label,
                None,
                &format!("The red test-writer's commits were refused, so nothing was imported:\n- {}", reasons.join("\n- ")),
            );
        }
    };
    if imported.commits.is_empty() {
        return handed(env, cx.id, label, None, &format!("The red test-writer's commits changed nothing. Its notes: {}", done.notes));
    }
    // The station's own word for where it stands must be where the host's worktree now is.
    if done.red != imported.head {
        return handed(
            env,
            cx.id,
            label,
            None,
            &format!("The red test-writer reported the head {} but the worktree is at {}; nothing was gated or pushed.", done.red, imported.head),
        );
    }
    Ok(Next::Again(format!("the red test-writer's {} commit(s) imported, head {}", imported.commits.len(), imported.head)))
}

/// Step 2: the red gate, in the gate sandbox. A pass is pushed and recorded; a failure goes back to the test-writer within
/// `rounds.red`, with the gate's problems.
pub(super) fn gate(env: &ImplementEnv, cx: &Ctx) -> Result<Next, End> {
    let id = cx.id;
    let round = round_of(env, id, RED)? + 1;
    // The red gate runs in the gate sandbox, which makes its own database: none is asked of the host.
    let req = GateReq { issue: id, dir: &cx.ws.dir, head: &cx.head, round, port: cx.ws.port, database_url: "", now: (env.now)() };
    match judged(env, id, GATE, env.gates.red(&req))? {
        Judged::Pass(report) => pass(env, cx, &report),
        Judged::Fail(out) => {
            let n = bump(env, id, RED)?;
            env.gates.release(id, GATE);
            if n > env.cfg.rounds_red {
                let limit = env.cfg.rounds_red;
                let why = format!("The red gate failed {n} times, which is past the {limit} rounds allowed. Its last report:\n{out}");
                return handed(env, id, &env.cfg.needs_review_label, Some(n), &why);
            }
            // Round n of the fix: the test-writer gets the gate's problems.
            build(env, cx, Some(&out))
        }
    }
}

/// The gate passed: post the `red` record once. Nothing is pushed: the branch goes up with its green commits.
fn pass(env: &ImplementEnv, cx: &Ctx, report: &str) -> Result<Next, End> {
    let id = cx.id;
    interrupted(env)?;
    // Read again: the record may be there (a pass killed after it), and then nothing is written.
    let now = env.reader.issue(id).map_err(|e| End::Failed(format!("{id} could not be read again: {e}")))?;
    if !recorded(env, cx, &now) {
        interrupted(env)?;
        let body = implement_text::red_record(&cx.head, &redact(report, env.secrets), &load_notes(env, id)?).map_err(End::Failed)?;
        env.writer.post_comment(id, &redact(&body, env.secrets)).map_err(|e| End::Failed(format!("{id}: the red record could not be posted: {e}")))?;
    }
    if let Ok(path) = notes_path(env, id) {
        // A leftover file only holds notes the next record would overwrite.
        let _ = std::fs::remove_file(path);
    }
    reset(env, id, &[RED, NO_VERDICT]);
    env.gates.release(id, GATE);
    Ok(Next::Again(format!("the red gate passed at {}; recorded", cx.head)))
}
