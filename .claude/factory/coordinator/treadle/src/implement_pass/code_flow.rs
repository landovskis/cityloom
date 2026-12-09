//! The code flow's steps in the implement pass.
//!
//! Each step of the flow is built by its own task of phase 2f. Until it is, it is a hand-back to a person: the pass never
//! skips a code step silently, and never ends an action as if the issue had moved when nothing was done.
//!
//! Built: the red step (`red`: the red test-writer and the red gate). What the steps share is here: how a gate's state is
//! judged (`judged`) and the push as the App (`push`).
//!
//! A code step never owes the workspace's setup again: that would run the BRANCH's `justfile` on the host (`just setup`), and
//! the host never runs branch code. A gate that is refused for a site that is not set up is handed back with its own words.

use treadle_core::implement::Step;

use super::{Ctx, End, GateState, ImplementEnv, NO_VERDICT, Next, PushOutcome, bump, hand_back, shown};
use crate::gate_cmd::{GateVerdict, needs_setup};

mod red;

/// The words of a step in a hand-back.
fn name(step: Step) -> &'static str {
    match step {
        Step::RedBuild => "the red build",
        Step::RedGate => "the red gate",
        Step::ImplementBuild { findings: false } => "the implementer's build",
        Step::ImplementBuild { findings: true } => "the implementer's fix of the review's findings",
        Step::GreenGate => "the green gate",
        Step::Rejection { .. } => "the build of a rejection's fixes",
        Step::Review => "the review",
        Step::Evidence | Step::OpenOrEditPr => "the evidence and the PR",
        Step::Prepare => "the merge station's preparation",
        Step::Build { .. } | Step::Gate => "a step of another flow",
        Step::CreateWorkspace | Step::Skip(_) | Step::HandBack(_) => "a step that needs no station",
    }
}

/// One action of the code flow, after the workspace is made. Every step is handed back until it is built.
pub(super) fn act_code(env: &ImplementEnv, cx: &Ctx, step: Step) -> Result<Next, End> {
    match step {
        Step::RedBuild => return red::build(env, cx, None),
        Step::RedGate => return red::gate(env, cx),
        _ => {}
    }
    let why = format!("code flow: {} is not built yet", name(step));
    hand_back(env, cx.id, &env.cfg.needs_review_label, None, &why).map(|()| Next::End(End::HandedBack(why)))
}

/// Hands the issue back to a person and says how the action ends: as a hand-back, or as the failure of the hand-back itself.
pub(super) fn ends(env: &ImplementEnv, id: &str, label: &str, text: &str) -> End {
    match hand_back(env, id, label, None, text) {
        Ok(()) => End::HandedBack(shown(text).lines().next().unwrap_or_default().to_string()),
        Err(end) => end,
    }
}

/// What a finished gate said: its report on a pass, its problems on a fail.
pub(super) enum Judged {
    Pass(String),
    Fail(String),
}

/// What a gate's state comes to, for the gate called `name` (its lease's step name and its words): a gate that is not done waits
/// or ends the issue, one that is done says `Pass` or `Fail`. A refusal and a missing verdict end here, and a finished gate's
/// lease is collected.
///
/// A refusal is never answered by owing the workspace's setup again (see the module's words): a missing tool is handed back with
/// its install command under the setup label, anything else, "just setup" included, with the gate's own refusal.
pub(super) fn judged(env: &ImplementEnv, id: &str, name: &str, state: GateState) -> Result<Judged, End> {
    let label = &env.cfg.needs_review_label;
    match state {
        GateState::Running => Err(End::Waiting(format!("the {name} gate is running"))),
        GateState::Busy => Err(End::Waiting("the heavy steps are at their limit; the gate starts next pass".to_string())),
        GateState::Unverified(why) => {
            Err(ends(env, id, label, &format!("The {name} gate's old process cannot be shown to be Treadle's own, so nothing was stopped or started: {why}")))
        }
        GateState::Error(why) => Err(End::Failed(format!("the {name} gate: {why}"))),
        GateState::Done { verdict: GateVerdict::Pass, report } => Ok(Judged::Pass(report)),
        GateState::Done { verdict: GateVerdict::Fail(out), .. } => Ok(Judged::Fail(out)),
        GateState::Done { verdict: GateVerdict::Refused(why), .. } => {
            env.gates.release(id, name);
            let (label, text) = match needs_setup(&why) {
                Some(command) => {
                    (&env.cfg.needs_setup_label, format!("The {name} gate was refused and needs a tool installed. Install it with: {command}\n{why}"))
                }
                None => (label, format!("The {name} gate was refused:\n{why}")),
            };
            Err(ends(env, id, label, &text))
        }
        GateState::Done { verdict: GateVerdict::NoVerdict, .. } => {
            env.gates.release(id, name);
            if bump(env, id, NO_VERDICT)? > 1 {
                return Err(ends(
                    env,
                    id,
                    label,
                    &format!("The {name} gate gave no verdict twice (it crashed, was killed, or said one thing and exited another)."),
                ));
            }
            Err(End::Waiting(format!("the {name} gate gave no verdict; it runs again next pass")))
        }
    }
}

/// Pushes the branch as the App unless origin already has the head (a pass killed after the push). A rejected push is handed
/// back: it is never forced.
pub(super) fn push(env: &ImplementEnv, cx: &Ctx) -> Result<(), End> {
    match env.pubr.remote_head(&cx.ws.dir, &cx.raw.branch) {
        Ok(Some(head)) if head == cx.head => Ok(()),
        Ok(_) => match env.pubr.push_branch(&cx.ws.dir, &cx.raw.branch) {
            PushOutcome::Rejected(why) => {
                Err(ends(env, cx.id, &env.cfg.needs_review_label, &format!("The branch could not be pushed (a rejected push is never forced): {why}")))
            }
            _ => Ok(()),
        },
        Err(why) => Err(End::Failed(format!("the branch on origin cannot be read, so nothing was pushed: {why}"))),
    }
}
