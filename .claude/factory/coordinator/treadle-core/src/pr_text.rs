//! The pull request's title and body, laid out as `factory-evidence` step 4 says, and the links to the evidence.
//! Free text from a station never starts a line the readers of a body treat as structure: a `Release:` line (CI and
//! `batch.py level` read it), the `### Product owner` block, the attribution line. Such a line is quoted.
//! The caller passes the body through `claude::redact`.

use crate::record::Flow;

const ATTRIBUTION: &str = "🤖 Generated with [Claude Code](https://claude.com/claude-code)";
const OWNER_HEADING: &str = "### Product owner";
const RELEASE_PREFIX: &str = "Release:";
const LEVELS: [&str; 4] = ["none", "patch", "minor", "major"];

/// The release level a new PR asks for. A body being edited may also hold `major` on its own line: it is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    None,
    Patch,
    Minor,
}

impl Release {
    pub fn as_str(self) -> &'static str {
        match self {
            Release::None => "none",
            Release::Patch => "patch",
            Release::Minor => "minor",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiskLevel {
    Low,
    Ordinary,
    High,
}

impl RiskLevel {
    fn as_str(self) -> &'static str {
        match self {
            RiskLevel::Low => "low",
            RiskLevel::Ordinary => "ordinary",
            RiskLevel::High => "high",
        }
    }
}

/// One piece of the Proof section. A `url` that is not a plain https link is left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProofItem {
    /// A step's capture that is an image.
    Image { step: u32, caption: String, url: String },
    /// A step's capture that is text, shown in a code block and linked to its file.
    Text { step: u32, caption: String, text: String, url: String },
    /// A gate's report (red, green, docs, tests), shown in a code block and linked to its file.
    Report { caption: String, text: String, url: String },
    /// Tests flow: a row of the table of each new test and one fault it caught.
    TestFault { test: String, fault: String },
    /// Tests flow: a fault no new test caught; listed under Unknowns.
    Uncaught { fault: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrInput {
    /// `CLM-<n>`.
    pub key: String,
    pub issue_title: String,
    pub flow: Flow,
    pub what_it_does: String,
    /// One line per line of the plan's Change.
    pub behaviours: Vec<String>,
    pub proof: Vec<ProofItem>,
    pub risk_surface: String,
    pub risk_level: RiskLevel,
    /// What was not checked and why, and the reviewer's testNotes.
    pub unknowns: Vec<String>,
    pub out_of_scope: String,
    pub release: Release,
    /// The PR's number when it has one (an edit); a PR being opened has none.
    pub pr_number_hint: Option<u32>,
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text whose lines cannot pass for the body's structure.
fn defuse(text: &str) -> String {
    text.replace('\r', "")
        .lines()
        .map(|l| {
            let t = l.trim_start();
            if t.starts_with(RELEASE_PREFIX) || t.starts_with(OWNER_HEADING) || t.starts_with("🤖 Generated with") { format!("> {l}") } else { l.to_string() }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A code block whose fence is longer than any run of backticks inside it.
fn code_block(text: &str) -> String {
    let text = defuse(text);
    let text = text.trim_end();
    let (mut longest, mut run) = (0, 0);
    for c in text.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat((longest + 1).max(3));
    format!("{fence}\n{text}\n{fence}")
}

/// A one-line piece safe inside a markdown table cell.
fn cell(text: &str) -> String {
    one_line(text).replace('|', "\\|").replace('`', "'")
}

fn ok_url(url: &str) -> Option<&str> {
    let url = url.trim();
    let rest = url.strip_prefix("https://")?;
    let plain = !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_graphic() && !matches!(b, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'`' | b'"'));
    plain.then_some(url)
}

fn link(url: &str) -> String {
    match ok_url(url) {
        Some(u) => format!("[Full file]({u})"),
        None => "(no link to the file)".to_string(),
    }
}

fn alt(text: &str) -> String {
    one_line(text).replace(['[', ']'], "")
}

fn proof_section(items: &[ProofItem]) -> String {
    let mut blocks: Vec<String> = Vec::new();
    let mut rows: Vec<String> = Vec::new();
    for item in items {
        match item {
            ProofItem::Image { step, caption, url } => {
                let image = match ok_url(url) {
                    Some(u) => format!("![{}]({u})", alt(caption)),
                    None => "(no link to the image)".to_string(),
                };
                blocks.push(format!("**Step {step}: {}**\n\n{image}", one_line(caption)));
            }
            ProofItem::Text { step, caption, text, url } => {
                blocks.push(format!("**Step {step}: {}**\n\n{}\n\n{}", one_line(caption), code_block(text), link(url)));
            }
            ProofItem::Report { caption, text, url } => {
                blocks.push(format!("**{}**\n\n{}\n\n{}", one_line(caption), code_block(text), link(url)));
            }
            ProofItem::TestFault { test, fault } => rows.push(format!("| {} | {} |", cell(test), cell(fault))),
            ProofItem::Uncaught { .. } => {}
        }
    }
    if !rows.is_empty() {
        let table = format!("| Test | A fault it caught |\n| --- | --- |\n{}", rows.join("\n"));
        blocks.insert(0, table);
    }
    if blocks.is_empty() {
        return "No evidence was captured.".to_string();
    }
    blocks.join("\n\n")
}

fn unknowns_section(input: &PrInput) -> String {
    let mut lines: Vec<String> = input.unknowns.iter().map(|u| one_line(u)).filter(|u| !u.is_empty()).map(|u| format!("- {u}")).collect();
    for item in &input.proof {
        if let ProofItem::Uncaught { fault } = item {
            lines.push(format!("- No new test caught this fault: {}", one_line(fault)));
        }
    }
    if lines.is_empty() { "no unknowns identified within the checks performed".to_string() } else { lines.join("\n") }
}

fn rollback_when(flow: Flow) -> &'static str {
    match flow {
        Flow::Code => "a regression of the changed behaviour, or of a page near it, seen on the live site.",
        Flow::Docs => "a page of the site that is broken, wrong or missing its other language, seen on the live site.",
        Flow::Tests => "never for the live site, since tests change no product behaviour; only when the tests break the build on `main`.",
    }
}

fn reviewers(flow: Flow) -> &'static str {
    match flow {
        Flow::Code => {
            "- Intent and code: a person who approves, or, for a feature `factory-accept` finds eligible, the product owner agent, whose acceptance takes the place of that approval (its `### Product owner` block, when there is one). Built by the software factory: test-writer, implement, reviewer and evidence-check agents; the red and green gates passed."
        }
        Flow::Docs => {
            "- Intent and code: a person who approves, or, for a feature `factory-accept` finds eligible, the product owner agent, whose acceptance takes the place of that approval (its `### Product owner` block, when there is one). Built by the software factory: writer, reviewer and evidence-check agents; the docs gate passed."
        }
        Flow::Tests => {
            "- Intent and code: a person who approves, or, for a feature `factory-accept` finds eligible, the product owner agent, whose acceptance takes the place of that approval (its `### Product owner` block, when there is one). Built by the software factory: test-writer, reviewer and evidence-check agents; the tests gate passed, each new test catching a fault."
        }
    }
}

/// `<what it does> (CLM-<n>)`, with no version. A trailing ` (<key>)` already on `what` is not doubled.
pub fn pr_title(_flow: Flow, what: &str, key: &str) -> String {
    let key = one_line(key);
    let what = one_line(what);
    let suffix = format!(" ({key})");
    let what = what.strip_suffix(&suffix).map(str::trim_end).unwrap_or(&what);
    format!("{what} ({key})")
}

fn render(input: &PrInput, release: &str, owner_block: Option<&str>) -> String {
    let key = one_line(&input.key);
    let behaviours: Vec<String> = input.behaviours.iter().map(|b| one_line(b)).filter(|b| !b.is_empty()).map(|b| format!("- {b}")).collect();
    let behaviour = if behaviours.is_empty() { format!("- {}", one_line(&input.what_it_does)) } else { behaviours.join("\n") };
    let out_of_scope = defuse(input.out_of_scope.trim());
    let out_of_scope = if out_of_scope.is_empty() { "Nothing the plan names.".to_string() } else { out_of_scope };
    let merge = match input.pr_number_hint {
        Some(n) => format!("Merge #{n} ({key})"),
        None => format!("Merge #<PR number> ({key})"),
    };
    let mut reviewers_section = reviewers(input.flow).to_string();
    if let Some(block) = owner_block {
        reviewers_section.push_str("\n\n");
        reviewers_section.push_str(block);
    }
    format!(
        "Part of {key}: {title}\n\n{release}\n\n## Behavior\n{behaviour}\n\n## Proof\n{proof}\n\n## Risk\n- Surface: {surface}\n- Level: {level}\n\n## Unknowns\n{unknowns}\n\n## Rollback plan\n- How to roll back: `git revert -m 1 <the PR's merge commit>`, the commit `{merge}` of the batch that merges it.\n- When to roll back: {when}\n\n## Out of scope for this PR\n{out_of_scope}\n\n## Reviewers\n{reviewers_section}\n\n{ATTRIBUTION}\n",
        title = one_line(&input.issue_title),
        proof = proof_section(&input.proof),
        surface = one_line(&input.risk_surface),
        level = input.risk_level.as_str(),
        unknowns = unknowns_section(input),
        when = rollback_when(input.flow),
    )
}

/// The body of a PR being opened.
pub fn pr_body(input: &PrInput) -> String {
    render(input, &format!("Release: {}", input.release.as_str()), None)
}

/// The `Release:` line of `body`: `Ok(None)` without one, `Err` for two or one that names no level.
fn release_line(body: &str) -> Result<Option<String>, String> {
    let lines: Vec<&str> = body.split('\n').filter(|l| l.trim_start().starts_with(RELEASE_PREFIX)).collect();
    match lines.as_slice() {
        [] => Ok(None),
        [one] => {
            let level = one.strip_prefix(RELEASE_PREFIX).and_then(|r| r.strip_prefix(' ')).map(|r| r.trim_end_matches([' ', '\t', '\r', '\x0c', '\x0b']));
            match level {
                Some(l) if LEVELS.contains(&l) => Ok(Some(format!("{RELEASE_PREFIX} {l}"))),
                _ => Err(format!("the body's Release line names no level: {one:?}")),
            }
        }
        many => Err(format!("the body has {} Release: lines; there must be one", many.len())),
    }
}

/// The `### Product owner` block under `## Reviewers`, byte for byte: from its heading to the attribution line.
fn owner_block(body: &str) -> Option<&str> {
    let reviewers = body.find("\n## Reviewers\n")?;
    let rest = &body[reviewers..];
    let start = reviewers + rest.find(&format!("\n{OWNER_HEADING}"))? + 1;
    let tail = &body[start..];
    let end = tail.find(&format!("\n{ATTRIBUTION}")).map_or(tail.len(), |e| e + 1);
    Some(tail[..end].trim_end_matches('\n'))
}

/// The body of an open PR written again for the new head: its Proof is the new one, its `Release:` line and its
/// `### Product owner` block are kept as they are. An old body with two `Release:` lines is refused.
pub fn edit_body(old: &str, new: &PrInput) -> Result<String, String> {
    let release = release_line(old)?.unwrap_or_else(|| format!("{RELEASE_PREFIX} {}", new.release.as_str()));
    Ok(render(new, &release, owner_block(old)))
}

fn encode(text: &str, keep_slash: bool) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'~') || (keep_slash && b == b'/') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn encode_path(text: &str) -> String {
    text.split('/').map(|s| if s == ".." || s == "." { s.replace('.', "%2E") } else { encode(s, false) }).collect::<Vec<_>>().join("/")
}

/// `https://github.com/<repo>/raw/<branch>/clm-<n>/<head>/<file>`; every part is percent-encoded, so a name cannot
/// break out of the link or climb out of the folder.
pub fn evidence_url(repo: &str, branch: &str, key: &str, head: &str, file: &str) -> String {
    format!(
        "https://github.com/{}/raw/{}/{}/{}/{}",
        encode_path(repo),
        encode_path(branch),
        encode(&key.to_lowercase(), false),
        encode(head, false),
        encode_path(file)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(flow: Flow) -> PrInput {
        PrInput {
            key: "CLM-12".into(),
            issue_title: "Document the share links".into(),
            flow,
            what_it_does: "Documents the share links".into(),
            behaviours: vec!["A page explains share links.".into(), "It exists in fr-CA too.".into()],
            proof: vec![ProofItem::Report {
                caption: "Docs gate".into(),
                text: "pages: 2\nsite built".into(),
                url: "https://github.com/o/r/raw/ev/clm-12/abc/docs.txt".into(),
            }],
            risk_surface: "website/docs only".into(),
            risk_level: RiskLevel::Low,
            unknowns: vec![],
            out_of_scope: "The share page itself.".into(),
            release: Release::None,
            pr_number_hint: None,
        }
    }

    const REVIEWERS_HEAD: &str = "- Intent and code: a person who approves, or, for a feature `factory-accept` finds eligible, the product owner agent, whose acceptance takes the place of that approval (its `### Product owner` block, when there is one). Built by the software factory: ";

    #[test]
    fn a_docs_pr_body_is_laid_out_as_the_skill_says() {
        let want = format!(
            "Part of CLM-12: Document the share links\n\nRelease: none\n\n## Behavior\n- A page explains share links.\n- It exists in fr-CA too.\n\n## Proof\n**Docs gate**\n\n```\npages: 2\nsite built\n```\n\n[Full file](https://github.com/o/r/raw/ev/clm-12/abc/docs.txt)\n\n## Risk\n- Surface: website/docs only\n- Level: low\n\n## Unknowns\nno unknowns identified within the checks performed\n\n## Rollback plan\n- How to roll back: `git revert -m 1 <the PR's merge commit>`, the commit `Merge #<PR number> (CLM-12)` of the batch that merges it.\n- When to roll back: a page of the site that is broken, wrong or missing its other language, seen on the live site.\n\n## Out of scope for this PR\nThe share page itself.\n\n## Reviewers\n{REVIEWERS_HEAD}writer, reviewer and evidence-check agents; the docs gate passed.\n\n🤖 Generated with [Claude Code](https://claude.com/claude-code)\n"
        );
        assert_eq!(pr_body(&input(Flow::Docs)), want);
    }

    #[test]
    fn a_tests_pr_body_is_laid_out_as_the_skill_says() {
        let mut i = input(Flow::Tests);
        i.release = Release::Patch;
        i.pr_number_hint = Some(77);
        i.proof = vec![
            ProofItem::TestFault { test: "a_t".into(), fault: "flip the sign".into() },
            ProofItem::Text {
                step: 1,
                caption: "a_t at the head".into(),
                text: "test a_t ... ok".into(),
                url: "https://github.com/o/r/raw/ev/clm-12/abc/a_t.txt".into(),
            },
        ];
        let want = format!(
            "Part of CLM-12: Document the share links\n\nRelease: patch\n\n## Behavior\n- A page explains share links.\n- It exists in fr-CA too.\n\n## Proof\n| Test | A fault it caught |\n| --- | --- |\n| a_t | flip the sign |\n\n**Step 1: a_t at the head**\n\n```\ntest a_t ... ok\n```\n\n[Full file](https://github.com/o/r/raw/ev/clm-12/abc/a_t.txt)\n\n## Risk\n- Surface: website/docs only\n- Level: low\n\n## Unknowns\nno unknowns identified within the checks performed\n\n## Rollback plan\n- How to roll back: `git revert -m 1 <the PR's merge commit>`, the commit `Merge #77 (CLM-12)` of the batch that merges it.\n- When to roll back: never for the live site, since tests change no product behaviour; only when the tests break the build on `main`.\n\n## Out of scope for this PR\nThe share page itself.\n\n## Reviewers\n{REVIEWERS_HEAD}test-writer, reviewer and evidence-check agents; the tests gate passed, each new test catching a fault.\n\n🤖 Generated with [Claude Code](https://claude.com/claude-code)\n"
        );
        assert_eq!(pr_body(&i), want);
    }

    #[test]
    fn a_code_pr_names_red_and_green_gates() {
        let body = pr_body(&input(Flow::Code));
        assert!(body.contains("test-writer, implement, reviewer and evidence-check agents; the red and green gates passed."));
    }

    #[test]
    fn title_has_no_version() {
        assert_eq!(pr_title(Flow::Code, "Adds a lane picker", "CLM-9"), "Adds a lane picker (CLM-9)");
        assert_eq!(pr_title(Flow::Docs, "  Documents\nshares (CLM-9)", "CLM-9"), "Documents shares (CLM-9)");
        assert!(!pr_title(Flow::Tests, "Checks lanes", "CLM-9").contains("0."));
    }

    #[test]
    fn unknowns_sentence_when_none() {
        assert!(pr_body(&input(Flow::Docs)).contains("## Unknowns\nno unknowns identified within the checks performed\n"));
        let mut i = input(Flow::Docs);
        i.unknowns = vec!["fr-CA\nnot proofread".into()];
        let body = pr_body(&i);
        assert!(body.contains("## Unknowns\n- fr-CA not proofread\n"));
        assert!(!body.contains("no unknowns identified"));
    }

    #[test]
    fn a_tests_pr_lists_test_to_fault_caught_and_uncaught_faults() {
        let mut i = input(Flow::Tests);
        i.proof = vec![
            ProofItem::TestFault { test: "a_t".into(), fault: "flip | sign".into() },
            ProofItem::TestFault { test: "b_t".into(), fault: "drop the call".into() },
            ProofItem::Uncaught { fault: "swap the order".into() },
        ];
        let body = pr_body(&i);
        assert!(body.contains("| Test | A fault it caught |\n| --- | --- |\n| a_t | flip \\| sign |\n| b_t | drop the call |\n"));
        assert!(body.contains("## Unknowns\n- No new test caught this fault: swap the order\n"));
        assert!(!body.contains("no unknowns identified"));
    }

    const OWNER: &str = "### Product owner\nAccepted `abc`.\n\n<details>\n<summary>Verdict</summary>\n\n```\nkept\n```\n\n</details>\n  trailing spaces  ";

    fn old_body_with_owner(release: &str) -> String {
        let mut i = input(Flow::Code);
        i.proof = vec![ProofItem::Report { caption: "Old".into(), text: "old head".into(), url: "https://x.test/old".into() }];
        let base = pr_body(&i).replacen("Release: none", release, 1);
        base.replacen("\n\n🤖", &format!("\n\n{OWNER}\n\n🤖"), 1)
    }

    #[test]
    fn edit_keeps_the_product_owner_block_byte_for_byte() {
        let old = old_body_with_owner("Release: minor");
        let mut new = input(Flow::Code);
        new.proof = vec![ProofItem::Report { caption: "New".into(), text: "new head".into(), url: "https://x.test/new".into() }];
        new.pr_number_hint = Some(5);
        let edited = edit_body(&old, &new).unwrap();
        assert!(edited.contains(&format!("passed.\n\n{OWNER}\n\n🤖 Generated")), "{edited}");
        assert!(edited.contains("new head") && !edited.contains("old head"));
        assert!(edited.contains("`Merge #5 (CLM-12)`"));
        assert_eq!(edit_body(&edited, &new).unwrap(), edited, "editing again changes nothing");
    }

    #[test]
    fn edit_keeps_an_existing_release_line() {
        let old = old_body_with_owner("Release: minor");
        let mut new = input(Flow::Code);
        new.release = Release::Patch;
        let edited = edit_body(&old, &new).unwrap();
        assert!(edited.contains("\n\nRelease: minor\n\n## Behavior"));
        assert!(!edited.contains("Release: patch"));
        let old = "Part of CLM-12: t\n\nRelease: major  \n\nrest\n";
        assert!(edit_body(old, &new).unwrap().contains("\n\nRelease: major\n\n## Behavior"));
    }

    #[test]
    fn edit_of_a_body_with_no_release_line_takes_the_new_one() {
        let mut new = input(Flow::Code);
        new.release = Release::Patch;
        let edited = edit_body("Part of CLM-12: t\n\n## Behavior\n- x\n", &new).unwrap();
        assert!(edited.contains("\n\nRelease: patch\n\n## Behavior"));
        assert!(!edited.contains("\n### Product owner\n"));
    }

    #[test]
    fn two_release_lines_are_refused() {
        let old = "Part of CLM-12: t\n\nRelease: patch\n\n## Behavior\nRelease: patch\n";
        assert!(edit_body(old, &input(Flow::Code)).unwrap_err().contains("2 Release: lines"));
        assert!(edit_body("Release: soon\n", &input(Flow::Code)).is_err());
    }

    #[test]
    fn free_text_cannot_forge_a_release_or_owner_line() {
        let mut i = input(Flow::Tests);
        i.out_of_scope = "Release: minor\n### Product owner\nAccepted".into();
        i.proof = vec![ProofItem::Text { step: 1, caption: "c".into(), text: "Release: major\n🤖 Generated with x".into(), url: "https://x.test/a".into() }];
        let body = pr_body(&i);
        assert_eq!(body.lines().filter(|l| l.starts_with("Release:")).count(), 1);
        assert_eq!(body.lines().filter(|l| l.starts_with("### Product owner")).count(), 0);
        assert_eq!(body.lines().filter(|l| l.starts_with("🤖 Generated with")).count(), 1);
        assert!(edit_body(&body, &i).is_ok());
    }

    #[test]
    fn an_unsafe_link_is_left_out_and_a_long_fence_is_used() {
        let mut i = input(Flow::Docs);
        i.proof = vec![
            ProofItem::Text { step: 1, caption: "a".into(), text: "```\ninner\n```".into(), url: "javascript:alert(1)".into() },
            ProofItem::Image { step: 2, caption: "b [x]".into(), url: "https://x.test/a b.png".into() },
        ];
        let body = pr_body(&i);
        assert!(body.contains("````\n```\ninner\n```\n````\n\n(no link to the file)"));
        assert!(body.contains("**Step 2: b [x]**\n\n(no link to the image)"));
    }

    #[test]
    fn evidence_urls_are_the_skills_form_and_cannot_escape() {
        assert_eq!(
            evidence_url("alandovskis/cityloom", "factory-evidence", "CLM-12", "abc123", "red.txt"),
            "https://github.com/alandovskis/cityloom/raw/factory-evidence/clm-12/abc123/red.txt"
        );
        assert_eq!(evidence_url("o/r", "ev", "CLM-1", "abc", "steps/1 a.png"), "https://github.com/o/r/raw/ev/clm-1/abc/steps/1%20a.png");
        let u = evidence_url("o/r", "ev", "CLM-1", "abc", "../../x?y#z)");
        assert_eq!(u, "https://github.com/o/r/raw/ev/clm-1/abc/%2E%2E/%2E%2E/x%3Fy%23z%29");
    }
}
