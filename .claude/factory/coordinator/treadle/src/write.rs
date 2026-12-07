//! Treadle's write path to Linear: comments, states and labels.

use serde_json::{Value, json};
use treadle_core::claude::redact;

use crate::linear::LinearClient;
use crate::source::SourceError;

/// Writes to an issue, found by its full identifier (`CLM-95`).
pub trait IssueWriter {
    fn post_comment(&self, identifier: &str, body: &str) -> Result<(), SourceError>;
    /// Moves the issue to the state of that name in its team.
    fn set_state(&self, identifier: &str, state: &str) -> Result<(), SourceError>;
    /// Adds the label of that name, keeping the issue's other labels.
    fn add_label(&self, identifier: &str, label: &str) -> Result<(), SourceError>;
    /// Removes the label of that name; an absent label is not an error.
    fn remove_label(&self, identifier: &str, label: &str) -> Result<(), SourceError>;
}

/// A list of `{ id name }` nodes; `hasNextPage` is asked so a cut list is seen.
const LIST: &str = "{ nodes { id name } pageInfo { hasNextPage } }";

const COMMENT: &str = "mutation($issueId: String!, $body: String!) { commentCreate(input: { issueId: $issueId, body: $body }) { success } }";
const UPDATE: &str = "mutation($id: String!, $input: IssueUpdateInput!) { issueUpdate(id: $id, input: $input) { success } }";

type Named<'a> = Vec<(&'a str, &'a str)>;

/// The (id, name) of each node of a list, an error naming the list when it is
/// missing, has a node without an id or a name, or has more pages than were read.
fn named<'a>(data: &'a Value, pointer: &str) -> Result<Named<'a>, SourceError> {
    let bad = |why: &str| SourceError::Malformed(format!("{pointer}: {why}"));
    let list = data.pointer(pointer).ok_or_else(|| bad("missing"))?;
    if list.pointer("/pageInfo/hasNextPage").and_then(Value::as_bool).ok_or_else(|| bad("no pageInfo.hasNextPage"))? {
        return Err(bad("has more entries than were read"));
    }
    let nodes = list.get("nodes").and_then(Value::as_array).ok_or_else(|| bad("no nodes"))?;
    nodes
        .iter()
        .map(|n| match (n.get("id").and_then(Value::as_str), n.get("name").and_then(Value::as_str)) {
            (Some(id), Some(name)) => Ok((id, name)),
            _ => Err(bad("a node without an id or a name")),
        })
        .collect()
}

/// The one entry of that name; none is `Ok(None)`, several are an error naming it.
fn by_name<'a>(entries: &Named<'a>, name: &str, what: &str) -> Result<Option<&'a str>, SourceError> {
    let mut ids: Vec<&str> = entries.iter().filter(|(_, n)| *n == name).map(|(id, _)| *id).collect();
    ids.dedup();
    match ids.as_slice() {
        [] => Ok(None),
        [id] => Ok(Some(id)),
        _ => Err(SourceError::Malformed(format!("more than one {what} named {name:?}"))),
    }
}

impl LinearClient {
    /// The issue found by identifier, with `fields` of it, and `extra` beside it.
    fn lookup(&self, identifier: &str, fields: &str, extra: &str) -> Result<Value, SourceError> {
        let data = self.query(&format!("query($id: String!) {{ issue(id: $id) {{ id {fields} }} {extra} }}"), json!({ "id": identifier }))?;
        if data.pointer("/issue/id").and_then(Value::as_str).is_none() {
            return Err(SourceError::Malformed(format!("no issue {identifier}")));
        }
        Ok(data)
    }

    fn issue_id(data: &Value) -> &str {
        data.pointer("/issue/id").and_then(Value::as_str).unwrap_or_default()
    }

    /// Sends a mutation; only its own field, `field`, answering `success: true` is accepted.
    fn mutate(&self, query: &str, variables: Value, field: &str) -> Result<(), SourceError> {
        let data = self.query(query, variables)?;
        match data.pointer(&format!("/{field}/success")).and_then(Value::as_bool) {
            Some(true) => Ok(()),
            Some(false) => Err(SourceError::Malformed(format!("{field} was refused"))),
            None => Err(SourceError::Malformed(format!("no {field} in the answer"))),
        }
    }

    fn update(&self, data: &Value, input: Value) -> Result<(), SourceError> {
        self.mutate(UPDATE, json!({ "id": LinearClient::issue_id(data), "input": input }), "issueUpdate")
    }

    /// The issue's labels, and the id of the label of that name: the issue's
    /// team's own label wins over a workspace label of the same name.
    fn labels(&self, identifier: &str, label: &str) -> Result<(Value, Option<String>), SourceError> {
        let fields = format!("labels(first: 250) {LIST} team {{ labels(first: 250) {LIST} }}");
        let extra = format!("issueLabels(first: 250, filter: {{ team: {{ null: true }} }}) {LIST}");
        let data = self.lookup(identifier, &fields, &extra)?;
        let team = named(&data, "/issue/team/labels")?;
        let workspace = named(&data, "/issueLabels")?;
        named(&data, "/issue/labels")?;
        let id = match by_name(&team, label, "team label")? {
            Some(id) => Some(id),
            None => by_name(&workspace, label, "workspace label")?,
        };
        let id = id.map(str::to_string);
        Ok((data, id))
    }
}

impl IssueWriter for LinearClient {
    fn post_comment(&self, identifier: &str, body: &str) -> Result<(), SourceError> {
        let data = self.lookup(identifier, "", "")?;
        self.mutate(COMMENT, json!({ "issueId": LinearClient::issue_id(&data), "body": body }), "commentCreate")
    }

    fn set_state(&self, identifier: &str, state: &str) -> Result<(), SourceError> {
        let data = self.lookup(identifier, &format!("team {{ states(first: 250) {LIST} }}"), "")?;
        let states = named(&data, "/issue/team/states")?;
        let id = by_name(&states, state, "state")?.ok_or_else(|| SourceError::Malformed(format!("no state named {state:?}")))?;
        self.update(&data, json!({ "stateId": id }))
    }

    fn add_label(&self, identifier: &str, label: &str) -> Result<(), SourceError> {
        let (data, id) = self.labels(identifier, label)?;
        let id = id.ok_or_else(|| SourceError::Malformed(format!("no label named {label:?}")))?;
        if named(&data, "/issue/labels")?.iter().any(|(held, _)| *held == id) {
            return Ok(());
        }
        self.update(&data, json!({ "addedLabelIds": [id] }))
    }

    fn remove_label(&self, identifier: &str, label: &str) -> Result<(), SourceError> {
        let (data, _) = self.labels(identifier, label)?;
        let held = named(&data, "/issue/labels")?;
        let Some(id) = by_name(&held, label, "label on the issue")? else { return Ok(()) };
        self.update(&data, json!({ "removedLabelIds": [id] }))
    }
}

/// Files a bug found while building an issue, in the team's Triage, related to that issue.
#[allow(dead_code)] // until the tests flow calls it
pub trait IssueCreator {
    /// Files the bug in the team's Triage state, in the project, and relates it to
    /// `related_to` (a full identifier). Returns the new issue's identifier.
    /// A failure to relate, after the issue was created, is an error naming the new issue.
    fn create_in_triage(&self, team: &str, project_id: &str, title: &str, description: &str, related_to: &str) -> Result<String, SourceError>;
    /// The identifier of the bug of that title Treadle already filed for `related_to`, if any.
    fn find_filed(&self, related_to: &str, title: &str) -> Result<Option<String>, SourceError>;
}

/// The longest title and description filed, in characters.
const MAX_TITLE: usize = 200;
const MAX_DESCRIPTION: usize = 20_000;
const CUT: &str = "\n\n[cut: too long]";
const RELATED: &str = "related";

const TEAM_FOR_BUG: &str = "query TeamForBug($id: String!, $team: String!) { issue(id: $id) { id } \
     teams(first: 2, filter: { name: { eq: $team } }) { nodes { id name states(first: 250) { nodes { id name } pageInfo { hasNextPage } } } pageInfo { hasNextPage } } }";
const CREATE_BUG: &str = "mutation CreateBug($input: IssueCreateInput!) { issueCreate(input: $input) { success issue { id identifier } } }";
const RELATE_BUG: &str = "mutation RelateBug($input: IssueRelationCreateInput!) { issueRelationCreate(input: $input) { success } }";
const FIND_BUG: &str = "query FindBug($id: String!, $title: String!, $creator: ID!) { \
     issue(id: $id) { id team { id } \
       relations(first: 250) { nodes { type relatedIssue { id } } pageInfo { hasNextPage } } \
       inverseRelations(first: 250) { nodes { type issue { id } } pageInfo { hasNextPage } } } \
     issues(first: 50, filter: { title: { eq: $title }, creator: { id: { eq: $creator } } }) { \
       nodes { id identifier title creator { id } state { name } team { id } } pageInfo { hasNextPage } } }";

/// The bug Treadle filed earlier, and whether it hangs off the source issue yet.
struct Filed {
    id: String,
    identifier: String,
    source_id: String,
    related: bool,
}

fn text_at<'a>(node: &'a Value, pointer: &str) -> Result<&'a str, SourceError> {
    node.pointer(pointer).and_then(Value::as_str).ok_or_else(|| SourceError::Malformed(format!("{pointer}: missing")))
}

/// The ids on the far side of the issue's `related` relations in one direction.
fn related_ids(issue: &Value, list: &str, side: &str) -> Result<Vec<String>, SourceError> {
    let bad = |why: &str| SourceError::Malformed(format!("/issue/{list}: {why}"));
    let page = issue.get(list).ok_or_else(|| bad("missing"))?;
    if page.pointer("/pageInfo/hasNextPage").and_then(Value::as_bool) != Some(false) {
        return Err(bad("has more entries than were read"));
    }
    let nodes = page.get("nodes").and_then(Value::as_array).ok_or_else(|| bad("no nodes"))?;
    let mut ids = Vec::new();
    for node in nodes {
        if node.get("type").and_then(Value::as_str) == Some(RELATED) {
            ids.push(text_at(node, &format!("/{side}/id"))?.to_string());
        }
    }
    Ok(ids)
}

/// A title as filed: secrets redacted, one line, cut to its limit, never empty.
fn bug_title(title: &str, secret: &str) -> Result<String, SourceError> {
    let redacted = redact(title, &[secret.to_string()]);
    let one_line: String = redacted.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let words: Vec<&str> = one_line.split_whitespace().collect();
    let cut: String = words.join(" ").chars().take(MAX_TITLE).collect();
    let cut = cut.trim_end().to_string();
    if cut.is_empty() {
        return Err(SourceError::Malformed("a bug needs a title".to_string()));
    }
    Ok(cut)
}

/// A description as filed: secrets redacted, cut to its limit.
fn bug_description(text: &str, secret: &str) -> String {
    let redacted = redact(text, &[secret.to_string()]);
    if redacted.chars().count() <= MAX_DESCRIPTION {
        return redacted;
    }
    let keep = MAX_DESCRIPTION - CUT.chars().count();
    redacted.chars().take(keep).chain(CUT.chars()).collect()
}

impl LinearClient {
    /// The earlier filing of that title for the source issue, if any. Only an issue
    /// Treadle's own account created counts. One related to the source counts in any
    /// state; one not yet related counts only while it is still in Triage, in the
    /// source's team: that is a filing whose relation failed.
    fn filed(&self, related_to: &str, title: &str) -> Result<Option<Filed>, SourceError> {
        let title = bug_title(title, self.secret())?;
        let creator = self.viewer_id()?;
        let data = self.query(FIND_BUG, json!({ "id": related_to, "title": title, "creator": creator }))?;
        let issue = data.get("issue").filter(|i| !i.is_null()).ok_or_else(|| SourceError::Malformed(format!("no issue {related_to}")))?;
        let source_id = text_at(issue, "/id")?;
        let team = text_at(issue, "/team/id")?;
        let mut related = related_ids(issue, "relations", "relatedIssue")?;
        related.extend(related_ids(issue, "inverseRelations", "issue")?);
        let page = data.get("issues").ok_or_else(|| SourceError::Malformed("issues: missing".to_string()))?;
        if page.pointer("/pageInfo/hasNextPage").and_then(Value::as_bool) != Some(false) {
            return Err(SourceError::Malformed("issues: has more entries than were read".to_string()));
        }
        let nodes = page.get("nodes").and_then(Value::as_array).ok_or_else(|| SourceError::Malformed("issues: no nodes".to_string()))?;
        let mut unrelated = None;
        for node in nodes {
            if text_at(node, "/title")? != title || text_at(node, "/creator/id")? != creator {
                continue;
            }
            let (id, identifier) = (text_at(node, "/id")?, text_at(node, "/identifier")?);
            let found = |related: bool| Filed { id: id.to_string(), identifier: identifier.to_string(), source_id: source_id.to_string(), related };
            if related.iter().any(|r| r == id) {
                return Ok(Some(found(true)));
            }
            if unrelated.is_none() && text_at(node, "/team/id")? == team && text_at(node, "/state/name")? == self.triage_state() {
                unrelated = Some(found(false));
            }
        }
        Ok(unrelated)
    }

    fn relate_bug(&self, bug_id: &str, bug: &str, source_id: &str, related_to: &str) -> Result<(), SourceError> {
        let input = json!({ "issueId": bug_id, "relatedIssueId": source_id, "type": RELATED });
        self.mutate(RELATE_BUG, json!({ "input": input }), "issueRelationCreate")
            .map_err(|e| SourceError::Malformed(format!("{bug} is filed in Triage but could not be related to {related_to}: {e}")))
    }

    /// Files the bug unless the source issue already has it; one that is filed but not
    /// yet related only gets its relation. Returns the bug's identifier.
    #[allow(dead_code)] // until the tests flow calls it
    pub fn file_bug_once(&self, team: &str, project_id: &str, title: &str, description: &str, related_to: &str) -> Result<String, SourceError> {
        match self.filed(related_to, title)? {
            Some(Filed { identifier, related: true, .. }) => Ok(identifier),
            Some(Filed { id, identifier, source_id, related: false }) => {
                self.relate_bug(&id, &identifier, &source_id, related_to)?;
                Ok(identifier)
            }
            None => self.create_in_triage(team, project_id, title, description, related_to),
        }
    }
}

impl IssueCreator for LinearClient {
    fn create_in_triage(&self, team: &str, project_id: &str, title: &str, description: &str, related_to: &str) -> Result<String, SourceError> {
        let title = bug_title(title, self.secret())?;
        let description = bug_description(description, self.secret());
        let data = self.query(TEAM_FOR_BUG, json!({ "id": related_to, "team": team }))?;
        let source_id = data.pointer("/issue/id").and_then(Value::as_str).ok_or_else(|| SourceError::Malformed(format!("no issue {related_to}")))?;
        let teams = data.pointer("/teams").ok_or_else(|| SourceError::Malformed("teams: missing".to_string()))?;
        if teams.pointer("/pageInfo/hasNextPage").and_then(Value::as_bool) != Some(false) {
            return Err(SourceError::Malformed("teams: has more entries than were read".to_string()));
        }
        let [team_node] = teams.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default() else {
            return Err(SourceError::Malformed(format!("not exactly one team named {team:?}")));
        };
        let states = named(team_node, "/states")?;
        let triage = self.triage_state();
        let state_id = by_name(&states, triage, "state")?.ok_or_else(|| SourceError::Malformed(format!("no state named {triage:?}")))?;
        let mut input = json!({ "teamId": text_at(team_node, "/id")?, "stateId": state_id, "title": title, "description": description });
        if !project_id.is_empty() {
            input["projectId"] = json!(project_id);
        }
        let data = self.query(CREATE_BUG, json!({ "input": input }))?;
        match data.pointer("/issueCreate/success").and_then(Value::as_bool) {
            Some(true) => {}
            Some(false) => return Err(SourceError::Malformed("issueCreate was refused".to_string())),
            None => return Err(SourceError::Malformed("no issueCreate in the answer".to_string())),
        }
        let issue =
            data.pointer("/issueCreate/issue").filter(|i| !i.is_null()).ok_or_else(|| SourceError::Malformed("issueCreate answered no issue".to_string()))?;
        let (id, identifier) = (text_at(issue, "/id")?, text_at(issue, "/identifier")?);
        self.relate_bug(id, identifier, source_id, related_to)?;
        Ok(identifier.to_string())
    }

    fn find_filed(&self, related_to: &str, title: &str) -> Result<Option<String>, SourceError> {
        Ok(self.filed(related_to, title)?.map(|f| f.identifier))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::SecretString;
    use crate::testutil::serve;
    use std::sync::{Arc, Mutex};

    fn client(url: String) -> LinearClient {
        LinearClient::new(url, SecretString::new("lin_api_SECRET".into()))
    }

    const FEASIBLE: &str = "S-feasible · faisable";
    const REVIEW: &str = "S-review · révision";

    fn list(nodes: Value) -> Value {
        json!({ "nodes": nodes, "pageInfo": { "hasNextPage": false } })
    }

    /// The lookup answer: the issue holds the labels `held`.
    fn lookup(held: Value) -> Value {
        json!({"data": {
            "issue": {"id": "uuid-95", "labels": list(held),
                "team": {"states": list(json!([{"id": "st-todo", "name": "Todo"}, {"id": "st-prog", "name": "In Progress"}])),
                         "labels": list(json!([{"id": "l-feasible", "name": FEASIBLE}, {"id": "l-other", "name": "other"}]))}},
            "issueLabels": list(json!([{"id": "l-review", "name": REVIEW}]))
        }})
    }

    type Writes = Arc<Mutex<Vec<(String, Value)>>>;

    /// A server that answers the lookup with `answer` and every mutation with
    /// `mutation(query)`; it records the mutations and the lookups' queries.
    fn fake(answer: Value, mutation: impl Fn(&str) -> String + Send + 'static) -> (String, Writes, Writes) {
        let writes: Writes = Arc::default();
        let lookups: Writes = Arc::default();
        let (w, l) = (writes.clone(), lookups.clone());
        let url = serve(move |auth, req| {
            assert_eq!(auth, "lin_api_SECRET");
            let query = req["query"].as_str().unwrap().to_string();
            if query.starts_with("mutation") {
                w.lock().unwrap().push((query.clone(), req["variables"].clone()));
                return (200, mutation(&query));
            }
            assert_eq!(req["variables"]["id"], "CLM-95", "the issue is found by its identifier");
            l.lock().unwrap().push((query, req["variables"].clone()));
            (200, answer.to_string())
        });
        (url, writes, lookups)
    }

    fn ok(query: &str) -> String {
        let name = if query.contains("commentCreate") { "commentCreate" } else { "issueUpdate" };
        json!({"data": {name: {"success": true}}}).to_string()
    }

    fn recording(held: Value) -> (String, Writes) {
        let (url, writes, _) = fake(lookup(held), ok);
        (url, writes)
    }

    #[test]
    fn a_comment_is_created_on_the_issue_found_by_identifier() {
        let (url, writes, lookups) = fake(json!({"data": {"issue": {"id": "uuid-95"}}}), ok);
        let body = "line \"one\"\n{ not: graphql }";
        client(url).post_comment("CLM-95", body).unwrap();
        let writes = writes.lock().unwrap();
        assert_eq!(writes.len(), 1, "one write after the lookup");
        assert!(writes[0].0.contains("commentCreate") && !writes[0].0.contains("not: graphql"), "the body is a variable, never in the query");
        assert_eq!(writes[0].1, json!({"issueId": "uuid-95", "body": body}));
        let lookups = lookups.lock().unwrap();
        assert!(!lookups[0].0.contains("labels") && !lookups[0].0.contains("states"), "a comment needs only the issue id: {}", lookups[0].0);
    }

    #[test]
    fn a_state_is_set_by_name_in_the_issues_team() {
        let (url, writes) = recording(json!([]));
        client(url).set_state("CLM-95", "In Progress").unwrap();
        let writes = writes.lock().unwrap();
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].1, json!({"id": "uuid-95", "input": {"stateId": "st-prog"}}));
    }

    #[test]
    fn adding_a_label_sends_only_the_added_id() {
        let (url, writes) = recording(json!([{"id": "l-other", "name": "other"}]));
        let c = client(url);
        c.add_label("CLM-95", FEASIBLE).unwrap();
        c.add_label("CLM-95", REVIEW).unwrap();
        let writes = writes.lock().unwrap();
        assert_eq!(writes[0].1, json!({"id": "uuid-95", "input": {"addedLabelIds": ["l-feasible"]}}), "a team label");
        assert_eq!(writes[1].1, json!({"id": "uuid-95", "input": {"addedLabelIds": ["l-review"]}}), "a workspace label");
    }

    #[test]
    fn adding_a_label_the_issue_holds_sends_no_update() {
        let (url, writes) = recording(json!([{"id": "l-feasible", "name": FEASIBLE}]));
        client(url).add_label("CLM-95", FEASIBLE).unwrap();
        assert!(writes.lock().unwrap().is_empty());
    }

    #[test]
    fn removing_a_label_sends_only_the_removed_id() {
        let (url, writes) = recording(json!([{"id": "l-other", "name": "other"}, {"id": "l-feasible", "name": FEASIBLE}]));
        client(url).remove_label("CLM-95", FEASIBLE).unwrap();
        let writes = writes.lock().unwrap();
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].1, json!({"id": "uuid-95", "input": {"removedLabelIds": ["l-feasible"]}}));
    }

    #[test]
    fn removing_an_absent_label_is_not_an_error() {
        let (url, writes) = recording(json!([{"id": "l-other", "name": "other"}]));
        client(url).remove_label("CLM-95", FEASIBLE).unwrap();
        assert!(writes.lock().unwrap().is_empty(), "no update is sent");
    }

    #[test]
    fn an_unknown_state_or_label_name_is_an_error_naming_it() {
        let (url, writes) = recording(json!([]));
        let c = client(url);
        let state = c.set_state("CLM-95", "Nowhere").unwrap_err();
        assert!(matches!(&state, SourceError::Malformed(m) if m.contains("Nowhere")), "{state:?}");
        let label = c.add_label("CLM-95", "S-feasible - faisable").unwrap_err();
        assert!(matches!(&label, SourceError::Malformed(m) if m.contains("S-feasible - faisable")), "{label:?}");
        assert!(writes.lock().unwrap().is_empty(), "nothing is written");
    }

    #[test]
    fn an_unknown_issue_is_an_error_naming_it() {
        let (url, writes, _) = fake(json!({"data": {"issue": null}}), ok);
        let c = client(url);
        for error in [c.post_comment("CLM-95", "b"), c.set_state("CLM-95", "Todo"), c.add_label("CLM-95", FEASIBLE), c.remove_label("CLM-95", FEASIBLE)] {
            assert!(matches!(&error, Err(SourceError::Malformed(m)) if m.contains("CLM-95")), "{error:?}");
        }
        assert!(writes.lock().unwrap().is_empty());
    }

    #[test]
    fn a_list_with_more_pages_is_an_error_naming_it_never_a_cut_list() {
        let cases: [(&str, &str); 4] =
            [("/issue/team/states", "state"), ("/issue/labels", "label"), ("/issue/team/labels", "label"), ("/issueLabels", "label")];
        for (pointer, kind) in cases {
            let mut answer = lookup(json!([]));
            *answer.pointer_mut(&format!("/data{pointer}/pageInfo/hasNextPage")).unwrap() = json!(true);
            let (url, writes, _) = fake(answer, ok);
            let c = client(url);
            let error = if kind == "state" { c.set_state("CLM-95", "Todo") } else { c.add_label("CLM-95", FEASIBLE) }.unwrap_err();
            assert!(matches!(&error, SourceError::Malformed(m) if m.contains(pointer)), "{pointer}: {error:?}");
            if kind == "label" {
                let error = c.remove_label("CLM-95", FEASIBLE).unwrap_err();
                assert!(matches!(&error, SourceError::Malformed(m) if m.contains(pointer)), "{pointer}: {error:?}");
            }
            assert!(writes.lock().unwrap().is_empty(), "{pointer}: nothing is written");
        }
    }

    #[test]
    fn the_lookups_ask_whether_a_list_has_more() {
        let (url, _, lookups) = fake(lookup(json!([])), ok);
        let c = client(url);
        c.set_state("CLM-95", "Todo").unwrap();
        c.add_label("CLM-95", FEASIBLE).unwrap();
        for (query, _) in lookups.lock().unwrap().iter() {
            assert_eq!(query.matches("first: 250").count(), query.matches("hasNextPage").count(), "{query}");
        }
    }

    #[test]
    fn a_team_label_wins_over_a_workspace_label_of_the_same_name() {
        let mut answer = lookup(json!([]));
        answer["data"]["issueLabels"] = list(json!([{"id": "l-workspace-dup", "name": "other"}]));
        let (url, writes, _) = fake(answer, ok);
        client(url).add_label("CLM-95", "other").unwrap();
        assert_eq!(writes.lock().unwrap()[0].1, json!({"id": "uuid-95", "input": {"addedLabelIds": ["l-other"]}}));
    }

    #[test]
    fn two_labels_of_one_name_in_a_list_are_an_error_naming_it() {
        let mut answer = lookup(json!([]));
        answer["data"]["issue"]["team"]["labels"] = list(json!([{"id": "a", "name": "twin"}, {"id": "b", "name": "twin"}]));
        let (url, writes, _) = fake(answer, ok);
        let error = client(url).add_label("CLM-95", "twin").unwrap_err();
        assert!(matches!(&error, SourceError::Malformed(m) if m.contains("twin")), "{error:?}");
        assert!(writes.lock().unwrap().is_empty());
    }

    #[test]
    fn two_states_of_one_name_are_an_error_naming_it() {
        let mut answer = lookup(json!([]));
        answer["data"]["issue"]["team"]["states"] = list(json!([{"id": "a", "name": "Todo"}, {"id": "b", "name": "Todo"}]));
        let (url, _, _) = fake(answer, ok);
        let error = client(url).set_state("CLM-95", "Todo").unwrap_err();
        assert!(matches!(&error, SourceError::Malformed(m) if m.contains("Todo")), "{error:?}");
    }

    #[test]
    fn a_node_without_an_id_or_a_name_is_an_error_not_skipped() {
        for node in [json!({"id": "x"}), json!({"name": "Todo"})] {
            let mut answer = lookup(json!([]));
            answer["data"]["issue"]["team"]["states"] = list(json!([node, {"id": "st-todo", "name": "Todo"}]));
            let (url, writes, _) = fake(answer, ok);
            let error = client(url).set_state("CLM-95", "Todo").unwrap_err();
            assert!(matches!(&error, SourceError::Malformed(m) if m.contains("/issue/team/states")), "{error:?}");
            assert!(writes.lock().unwrap().is_empty());
        }
    }

    fn all_writes(c: &LinearClient) -> [Result<(), SourceError>; 4] {
        [c.post_comment("CLM-95", "b"), c.set_state("CLM-95", "Todo"), c.add_label("CLM-95", FEASIBLE), c.remove_label("CLM-95", "other")]
    }

    #[test]
    fn a_refused_mutation_is_an_error_not_ignored() {
        let (url, _, _) = fake(lookup(json!([{"id": "l-other", "name": "other"}])), |q| {
            let name = if q.contains("commentCreate") { "commentCreate" } else { "issueUpdate" };
            json!({"data": {name: {"success": false}}}).to_string()
        });
        for result in all_writes(&client(url)) {
            assert!(matches!(&result, Err(SourceError::Malformed(m)) if m.contains("refused")), "{result:?}");
        }
    }

    #[test]
    fn a_graphql_error_on_a_mutation_is_an_error() {
        let (url, _, _) = fake(lookup(json!([{"id": "l-other", "name": "other"}])), |_| json!({"errors": [{"message": "Forbidden"}]}).to_string());
        for result in all_writes(&client(url)) {
            assert!(matches!(&result, Err(SourceError::Malformed(m)) if m.contains("Forbidden")), "{result:?}");
        }
    }

    #[test]
    fn one_mutations_answer_does_not_satisfy_the_other() {
        let (url, _, _) = fake(lookup(json!([{"id": "l-other", "name": "other"}])), |q| {
            let name = if q.contains("commentCreate") { "issueUpdate" } else { "commentCreate" };
            json!({"data": {name: {"success": true}}}).to_string()
        });
        for result in all_writes(&client(url)) {
            assert!(result.is_err(), "{result:?}");
        }
    }

    #[test]
    fn the_token_never_appears_in_an_error_or_debug_output() {
        let url = serve(|_, _| (401, r#"{"errors":[{"message":"Authentication required"}]}"#.to_string()));
        let c = client(url);
        for error in all_writes(&c).into_iter().map(Result::unwrap_err) {
            assert_eq!(error, SourceError::Status(401));
            assert!(!error.to_string().contains("lin_api_SECRET"));
            assert!(!format!("{error:?}").contains("lin_api_SECRET"));
        }
        assert!(!format!("{c:?}").contains("lin_api_SECRET"));
    }
}

#[cfg(test)]
mod filing_tests {
    use super::*;
    use crate::source::SecretString;
    use crate::testutil::serve;
    use std::sync::{Arc, Mutex};

    const KEY: &str = "lin_api_SECRET";

    #[derive(Default)]
    struct State {
        /// Every request: (operation name, variables, query text).
        ops: Vec<(String, Value, String)>,
        /// The issues filed: id, identifier, title, creator, state, team.
        issues: Vec<Value>,
        /// (issue, related issue) of each relation created.
        relations: Vec<(String, String)>,
        fail_relation: bool,
        echo_key: bool,
        extra_candidates: Vec<Value>,
    }

    type Shared = Arc<Mutex<State>>;

    fn list(nodes: Value) -> Value {
        json!({ "nodes": nodes, "pageInfo": { "hasNextPage": false } })
    }

    fn op(query: &str) -> String {
        let rest = query.strip_prefix("mutation ").or_else(|| query.strip_prefix("query ")).unwrap_or(query);
        rest.split(['(', ' ', '{']).next().unwrap_or("").to_string()
    }

    fn fake() -> (LinearClient, Shared) {
        let state: Shared = Arc::default();
        let s = state.clone();
        let url = serve(move |auth, req| {
            assert_eq!(auth, KEY);
            let query = req["query"].as_str().unwrap().to_string();
            let vars = req["variables"].clone();
            let name = if query.contains("viewer {") { "Viewer".to_string() } else { op(&query) };
            let mut st = s.lock().unwrap();
            st.ops.push((name.clone(), vars.clone(), query));
            if st.echo_key {
                return (200, json!({"errors": [{"message": format!("bad request, headers were Authorization: {auth}")}]}).to_string());
            }
            let answer = match name.as_str() {
                "Viewer" => json!({"data": {"viewer": {"id": "me"}}}),
                "TeamForBug" => {
                    let issue = if vars["id"] == "CLM-95" { json!({"id": "uuid-95"}) } else { Value::Null };
                    let team = list(json!([{"id": "team-1", "name": "Cityloom", "states": list(json!([
                        {"id": "st-triage", "name": "Triage"}, {"id": "st-todo", "name": "Todo"}]))}]));
                    json!({"data": {"issue": issue, "teams": team}})
                }
                "CreateBug" => {
                    let n = st.issues.len() + 1;
                    let input = &vars["input"];
                    st.issues.push(json!({"id": format!("uuid-{}", 100 + n), "identifier": format!("CLM-{}", 100 + n), "title": input["title"],
                        "creator": {"id": "me"}, "state": {"name": "Triage"}, "team": {"id": input["teamId"]}}));
                    json!({"data": {"issueCreate": {"success": true, "issue": {"id": format!("uuid-{}", 100 + n), "identifier": format!("CLM-{}", 100 + n)}}}})
                }
                "RelateBug" => {
                    if st.fail_relation {
                        json!({"errors": [{"message": "relation service down"}]})
                    } else {
                        let input = &vars["input"];
                        st.relations.push((input["issueId"].as_str().unwrap().to_string(), input["relatedIssueId"].as_str().unwrap().to_string()));
                        json!({"data": {"issueRelationCreate": {"success": true}}})
                    }
                }
                "FindBug" => {
                    let outgoing: Vec<Value> = st
                        .relations
                        .iter()
                        .filter(|(from, _)| from == "uuid-95")
                        .map(|(_, to)| json!({"type": "related", "relatedIssue": {"id": to}}))
                        .collect();
                    let incoming: Vec<Value> =
                        st.relations.iter().filter(|(_, to)| to == "uuid-95").map(|(from, _)| json!({"type": "related", "issue": {"id": from}})).collect();
                    let mut nodes: Vec<Value> = st.issues.iter().filter(|i| i["title"] == vars["title"]).cloned().collect();
                    nodes.extend(st.extra_candidates.clone());
                    json!({"data": {"issue": {"id": "uuid-95", "team": {"id": "team-1"}, "relations": list(json!(outgoing)), "inverseRelations": list(json!(incoming))},
                        "issues": list(json!(nodes))}})
                }
                other => panic!("unexpected operation {other}"),
            };
            (200, answer.to_string())
        });
        (LinearClient::new(url, SecretString::new(KEY.into())), state)
    }

    fn names(state: &Shared) -> Vec<String> {
        state.lock().unwrap().ops.iter().map(|(n, _, _)| n.clone()).collect()
    }

    const TITLE: &str = "empty street panics";

    fn file(c: &LinearClient) -> Result<String, SourceError> {
        c.file_bug_once("Cityloom", "proj-1", TITLE, "test `x` fails: boom", "CLM-95")
    }

    #[test]
    fn the_mutations_run_in_order_with_their_values_as_variables() {
        let (c, state) = fake();
        let id = c.create_in_triage("Cityloom", "proj-1", TITLE, "the description", "CLM-95").unwrap();
        assert_eq!(id, "CLM-101");
        let st = state.lock().unwrap();
        let ops: Vec<&str> = st.ops.iter().map(|(n, _, _)| n.as_str()).collect();
        assert_eq!(ops, ["TeamForBug", "CreateBug", "RelateBug"]);
        assert_eq!(
            st.ops[1].1,
            json!({"input": {"teamId": "team-1", "stateId": "st-triage", "projectId": "proj-1", "title": TITLE, "description": "the description"}})
        );
        assert_eq!(st.ops[2].1, json!({"input": {"issueId": "uuid-101", "relatedIssueId": "uuid-95", "type": "related"}}));
    }

    #[test]
    fn filing_twice_files_once() {
        let (c, state) = fake();
        assert_eq!(file(&c).unwrap(), "CLM-101");
        assert_eq!(file(&c).unwrap(), "CLM-101", "the second pass finds the first's issue");
        let st = state.lock().unwrap();
        assert_eq!(st.issues.len(), 1);
        assert_eq!(st.relations, [("uuid-101".to_string(), "uuid-95".to_string())]);
    }

    #[test]
    fn a_relation_failure_after_create_is_reported_and_the_next_pass_adds_only_the_relation() {
        let (c, state) = fake();
        state.lock().unwrap().fail_relation = true;
        let error = file(&c).unwrap_err();
        assert!(matches!(&error, SourceError::Malformed(m) if m.contains("CLM-101") && m.contains("CLM-95")), "{error:?}");
        assert_eq!(state.lock().unwrap().issues.len(), 1, "the issue stands");
        {
            let mut st = state.lock().unwrap();
            st.fail_relation = false;
            st.ops.clear();
        }
        assert_eq!(file(&c).unwrap(), "CLM-101");
        let st = state.lock().unwrap();
        assert_eq!(st.issues.len(), 1, "no second issue");
        assert_eq!(st.relations, [("uuid-101".to_string(), "uuid-95".to_string())]);
        assert!(!st.ops.iter().any(|(n, _, _)| n == "CreateBug"));
    }

    #[test]
    fn a_lookalike_of_someone_else_or_outside_triage_does_not_count() {
        let (c, state) = fake();
        let lookalike = |creator: &str, team: &str, st: &str| json!({"id": "uuid-x", "identifier": "CLM-9", "title": TITLE, "creator": {"id": creator}, "state": {"name": st}, "team": {"id": team}});
        state.lock().unwrap().extra_candidates =
            vec![lookalike("someone", "team-1", "Triage"), lookalike("me", "team-2", "Triage"), lookalike("me", "team-1", "Done")];
        assert_eq!(file(&c).unwrap(), "CLM-101", "filed anew");
        assert!(state.lock().unwrap().relations.contains(&("uuid-101".to_string(), "uuid-95".to_string())));
    }

    #[test]
    fn a_related_one_in_any_state_counts() {
        let (c, state) = fake();
        state.lock().unwrap().extra_candidates = vec![json!({"id": "uuid-7", "identifier": "CLM-7", "title": TITLE, "creator": {"id": "me"},
            "state": {"name": "Done"}, "team": {"id": "team-2"}})];
        state.lock().unwrap().relations.push(("uuid-7".to_string(), "uuid-95".to_string()));
        assert_eq!(c.find_filed("CLM-95", TITLE).unwrap(), Some("CLM-7".to_string()));
    }

    #[test]
    fn nothing_filed_is_none() {
        let (c, _) = fake();
        assert_eq!(c.find_filed("CLM-95", TITLE).unwrap(), None);
    }

    #[test]
    fn the_key_never_appears_in_an_error_or_debug_output() {
        let (c, state) = fake();
        state.lock().unwrap().echo_key = true;
        for error in
            [c.create_in_triage("Cityloom", "proj-1", TITLE, "d", "CLM-95").unwrap_err(), c.find_filed("CLM-95", TITLE).unwrap_err(), file(&c).unwrap_err()]
        {
            assert!(matches!(&error, SourceError::Malformed(m) if m.contains("bad request")), "{error:?}");
            assert!(!error.to_string().contains(KEY) && !format!("{error:?}").contains(KEY), "{error:?}");
        }
        assert!(!format!("{c:?}").contains(KEY));
    }

    #[test]
    fn a_secret_in_the_text_is_not_sent() {
        let (c, state) = fake();
        c.create_in_triage("Cityloom", "proj-1", &format!("leak {KEY}"), &format!("key {KEY} and more"), "CLM-95").unwrap();
        let st = state.lock().unwrap();
        assert!(!st.ops.iter().any(|(_, v, q)| v.to_string().contains(KEY) || q.contains(KEY)));
    }

    #[test]
    fn a_hostile_title_is_a_variable_never_part_of_the_query() {
        let (c, state) = fake();
        let hostile = "x\"} } \n mutation { issueDelete(id: \"1\") { success } }";
        let description = "d\"}\n{";
        c.create_in_triage("Cityloom", "proj-1", hostile, description, "CLM-95").unwrap();
        c.find_filed("CLM-95", hostile).unwrap();
        let st = state.lock().unwrap();
        let sent_title = "x\"} } mutation { issueDelete(id: \"1\") { success } }";
        assert_eq!(st.ops[1].1["input"]["title"], sent_title, "one line, carried whole");
        assert_eq!(st.ops[1].1["input"]["description"], description);
        for (_, _, query) in &st.ops {
            assert!(!query.contains("issueDelete"), "{query}");
        }
        let find = st.ops.iter().find(|(n, _, _)| n == "FindBug").unwrap();
        assert_eq!(find.1["title"], sent_title, "the search uses the same title");
    }

    #[test]
    fn lengths_are_capped_and_an_empty_title_files_nothing() {
        let (c, state) = fake();
        c.create_in_triage("Cityloom", "proj-1", &"t".repeat(500), &"é".repeat(30_000), "CLM-95").unwrap();
        {
            let st = state.lock().unwrap();
            let input = &st.ops[1].1["input"];
            assert_eq!(input["title"].as_str().unwrap().chars().count(), 200);
            assert!(input["description"].as_str().unwrap().chars().count() <= 20_000);
        }
        state.lock().unwrap().ops.clear();
        for title in ["", "  \n\t ", "\u{0}"] {
            assert!(matches!(c.create_in_triage("Cityloom", "proj-1", title, "d", "CLM-95"), Err(SourceError::Malformed(_))), "{title:?}");
            assert!(matches!(c.find_filed("CLM-95", title), Err(SourceError::Malformed(_))));
        }
        assert!(state.lock().unwrap().ops.is_empty(), "no request for a title that cannot be filed");
    }

    #[test]
    fn an_unknown_source_issue_or_team_is_an_error_and_files_nothing() {
        let (c, state) = fake();
        let error = c.create_in_triage("Cityloom", "proj-1", TITLE, "d", "CLM-1").unwrap_err();
        assert!(matches!(&error, SourceError::Malformed(m) if m.contains("CLM-1")), "{error:?}");
        assert!(!names(&state).contains(&"CreateBug".to_string()));
    }

    #[test]
    fn graphql_errors_refusals_and_a_null_issue_are_errors() {
        let answers = [
            ("CreateBug", json!({"errors": [{"message": "Forbidden"}]}), "Forbidden"),
            ("CreateBug", json!({"data": {"issueCreate": {"success": false, "issue": null}}}), "refused"),
            ("CreateBug", json!({"data": {"issueCreate": {"success": true, "issue": null}}}), "issueCreate"),
            ("RelateBug", json!({"data": {"issueRelationCreate": {"success": false}}}), "refused"),
        ];
        for (when, answer, expect) in answers {
            let url = serve(move |_, req| {
                let query = req["query"].as_str().unwrap();
                if query.contains("viewer {") {
                    return (200, json!({"data": {"viewer": {"id": "me"}}}).to_string());
                }
                match op(query).as_str() {
                    "TeamForBug" => (
                        200,
                        json!({"data": {"issue": {"id": "uuid-95"}, "teams": list(json!([{"id": "team-1", "name": "Cityloom",
                            "states": list(json!([{"id": "st-triage", "name": "Triage"}]))}]))}})
                        .to_string(),
                    ),
                    n if n == when => (200, answer.to_string()),
                    "CreateBug" => (200, json!({"data": {"issueCreate": {"success": true, "issue": {"id": "u", "identifier": "CLM-101"}}}}).to_string()),
                    other => panic!("{other}"),
                }
            });
            let c = LinearClient::new(url, SecretString::new(KEY.into()));
            let error = c.create_in_triage("Cityloom", "proj-1", TITLE, "d", "CLM-95").unwrap_err();
            assert!(matches!(&error, SourceError::Malformed(m) if m.contains(expect)), "{when}: {error:?}");
        }
    }

    #[test]
    fn a_failing_server_is_a_typed_error_never_a_panic() {
        let c = LinearClient::new(serve(|_, _| (500, "{}".to_string())), SecretString::new(KEY.into()));
        assert_eq!(c.create_in_triage("Cityloom", "proj-1", TITLE, "d", "CLM-95").unwrap_err(), SourceError::Status(500));
        assert_eq!(c.find_filed("CLM-95", TITLE).unwrap_err(), SourceError::Status(500));
        let down = LinearClient::new("http://127.0.0.1:1/graphql".to_string(), SecretString::new(KEY.into()));
        assert!(matches!(file(&down), Err(SourceError::Transport(_))));
    }

    #[test]
    fn more_candidates_than_were_read_is_an_error_not_a_guess() {
        let url = serve(|_, req| {
            if req["query"].as_str().unwrap().contains("viewer {") {
                return (200, json!({"data": {"viewer": {"id": "me"}}}).to_string());
            }
            let page = json!({"nodes": [], "pageInfo": {"hasNextPage": true}});
            (
                200,
                json!({"data": {"issue": {"id": "u", "team": {"id": "t"}, "relations": list(json!([])), "inverseRelations": list(json!([]))}, "issues": page}})
                    .to_string(),
            )
        });
        let c = LinearClient::new(url, SecretString::new(KEY.into()));
        assert!(matches!(c.find_filed("CLM-95", TITLE), Err(SourceError::Malformed(_))));
    }
}
