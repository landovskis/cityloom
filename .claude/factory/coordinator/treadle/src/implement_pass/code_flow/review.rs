//! The code flow's review (`factory-review`): the reviewer reads the diff, the plan and what the red and green gates said, never
//! what the test-writer or the implementer said of their work. A clean review is recorded once (the pass's own `review`, shared
//! with the other flows: its round counting, its kill-safe record and its `Changes stored data:` line are the same).
//!
//! The findings of a review go to the implementer, within `rounds.review`, with one exception: a finding whose defect begins
//! `Red commit ` is about what the test-writer's commit holds. No later commit mends it, and the implementer may not rewrite a
//! commit, so no implementer is ever dispatched for a record that holds one: the issue is handed back to a person, on the pass that
//! posts the record and on every later pass that meets it (a person who only removes the label brings the same hand-back again).

use treadle_core::implement::latest_review;
use treadle_core::record::{RecordKind, Verdict};

use super::{capped, defused, ends, green};
use crate::implement_pass::{Ctx, End, ImplementEnv, Next, findings_text};

/// What a finding of a red commit's looks like in a review record: the list item's place, then the defect, which begins
/// `Red commit `. Matched anywhere in an item's line, so that a file name with a backtick in it cannot hide the tag.
const RED_COMMIT_FINDING: &str = "`: Red commit ";

/// Whether a review record holds a finding against a red commit.
pub(super) fn has_red_commit_finding(record: &str) -> bool {
    record.lines().any(|l| l.starts_with("- `") && l.contains(RED_COMMIT_FINDING))
}

/// The fenced report of the newest counting record of a kind (between its fences), and nothing else of the record: what the
/// writer said of its work is not the reviewer's to read.
fn fenced(env: &ImplementEnv, cx: &Ctx, pick: impl Fn(&RecordKind) -> bool) -> Option<String> {
    let record = cx.facts.records.iter().filter(|r| env.trust.counts(r) && pick(&r.kind)).max_by_key(|r| (r.created_at, r.comment_id.clone()))?;
    let body = &cx.text.comments.iter().find(|c| c.id == record.comment_id)?.body;
    let mut lines = body.lines().skip(1).skip_while(|l| !l.trim_start().starts_with("```"));
    let fence = lines.next()?.trim().to_string();
    let inner: Vec<&str> = lines.take_while(|l| l.trim() != fence).collect();
    Some(inner.join("\n"))
}

/// What both gates said: the red gate's report (the tests fail) and the green gate's at the head (they pass).
pub(in crate::implement_pass) fn gate_report(env: &ImplementEnv, cx: &Ctx) -> Option<String> {
    let red = fenced(env, cx, |k| matches!(k, RecordKind::Red { .. }))?;
    let green = fenced(env, cx, |k| matches!(k, RecordKind::Green { sha, .. } if *sha == cx.head))?;
    Some(format!("The red gate's report:\n{red}\n\nThe green gate's report at the head:\n{green}"))
}

/// The findings of the latest review, at the head, to the implementer: unless one is against a red commit, which a person decides.
pub(super) fn findings_back(env: &ImplementEnv, cx: &Ctx) -> Result<Next, End> {
    let findings = findings_text(env, cx)?;
    if has_red_commit_finding(&findings) {
        let why = format!(
            "The review has a finding against the red commit, which the implementer may not change, so no implementer was dispatched. A person decides: mend the red commit and push it, take the PR over, or drop the issue. The review's findings:\n{}",
            capped(&defused(&findings))
        );
        return Err(ends(env, cx.id, &env.cfg.needs_review_label, &why));
    }
    green::build(env, cx, Some(&findings))
}

/// The review step: findings already made at this head go back (never to a reviewer again), otherwise the reviewer is asked.
pub(super) fn review(env: &ImplementEnv, cx: &Ctx) -> Result<Next, End> {
    if let Some((_, Verdict::Findings, sha)) = latest_review(cx.facts, env.trust)
        && sha == cx.head
    {
        return findings_back(env, cx);
    }
    if gate_report(env, cx).is_none() {
        let why = "The red or green record has no gate report to show the reviewer, so it was not asked.";
        return Err(ends(env, cx.id, &env.cfg.needs_review_label, why));
    }
    crate::implement_pass::review(env, cx)
}
