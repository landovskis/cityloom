//! The code flow's steps in the implement pass.
//!
//! Each step of the flow is built by its own task of phase 2f. Until it is, it is a hand-back to a person: the pass never
//! skips a code step silently, and never ends an action as if the issue had moved when nothing was done.

use treadle_core::implement::Step;

use super::{Ctx, End, ImplementEnv, Next, hand_back};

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
    let why = format!("code flow: {} is not built yet", name(step));
    hand_back(env, cx.id, &env.cfg.needs_review_label, None, &why).map(|()| Next::End(End::HandedBack(why)))
}
