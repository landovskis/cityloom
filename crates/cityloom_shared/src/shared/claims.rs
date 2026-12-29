//! Headline claims (CLM-119): a few plain things a place can say of its design, Before (the place as imported)
//! against After (the design), such as how much shorter a crossing became. Each slice's model works out its own claims
//! (`street::model::claims`, `junction::model::claims`); this kernel holds what they share: the kinds, in the fixed
//! order a council hears them (most telling first), the claim itself as data (a `Said`, never words), when a claim may
//! name the standard it meets, and which claims a place shows given the advocate's choice. No wording here.

use std::collections::BTreeSet;
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use crate::shared::i18n::I18n;
use crate::shared::place_facts::{FeedDate, TransitCopy};
use crate::shared::said::{Arg, Said};
use crate::shared::sources::{Confidence, FIGURES, Figure, cite_in, verified_sources};
use crate::shared::units::Units;

/// What a claim is about. The order of declaration is the order claims are offered in, most telling first, decided
/// with a school-crossing proposal in mind: the transit claims of either page first, then the street's, then the
/// junction's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClaimKind {
    BusLane,
    BusStops,
    SignalPriority,
    QueueJump,
    Speed,
    Raised,
    Walking,
    Cycling,
    Planting,
    Transit,
    Driving,
    Parking,
    Crossing,
    LongestStage,
    CrossingsAdded,
    Corners,
    Control,
}

/// Which claim: its kind, and for a crossing the uid of the design's arm it crosses. This is what is saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ClaimKey {
    pub kind: ClaimKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arm: Option<u32>,
}

impl ClaimKey {
    /// The key of a claim of `kind` about no arm.
    pub fn of(kind: ClaimKind) -> ClaimKey {
        ClaimKey { kind, arm: None }
    }

    /// A name for the claim unique among a place's claims, fit for an element id: its kind as saved, and its arm.
    pub fn id(self) -> String {
        let kind = serde_json::to_value(self.kind).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
        match self.arm {
            Some(arm) => format!("{kind}-{arm}"),
            None => kind,
        }
    }
}

/// The standard a claim meets: the documents its Verified figures were checked against, and where and when each
/// figure was checked there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meets {
    /// Titles of the documents, as `SOURCES` gives them.
    pub sources: Vec<&'static str>,
    /// One line for each checked figure (`src-figure-verified`).
    pub figures: Vec<Said>,
}

/// One claim a place can make: the measurement in a `Said`, the rules (check ids) it rests on, and the standard it
/// meets, only when every figure it rests on is Verified and After passes each of those checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    pub key: ClaimKey,
    pub said: Said,
    pub rules: Vec<&'static str>,
    pub meets: Option<Meets>,
    /// Where the figures come from, said in a line under the claim (`source_line`); only a transit claim has one.
    pub source: Option<Said>,
    /// The feeds a transit claim's figures were read from, each with its date; none for any other claim, nor for
    /// routes of OpenStreetMap.
    pub feeds: Vec<FeedDate>,
}

/// One claim the advocate chose, with a line of their own words (empty for none). The words are kept as typed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chosen {
    pub key: ClaimKey,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// The claims the advocate chose for one design, in their order. A chosen claim that no longer holds stays here,
/// hidden, and comes back in its place once it holds again. The choice also keeps the design's copy of the transit
/// figures, where one was made. Read from saved data, a choice keeps each key once (the
/// first), at most `MAX_CHOSEN` keys, and each line of words trimmed and cut at `MAX_NOTE_CHARS`, as `set_note` would
/// have kept it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Loaded")]
pub struct Choice {
    pub chosen: Vec<Chosen>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transit: Option<TransitCopy>,
}

/// A choice as saved, before it is settled.
#[derive(Deserialize)]
struct Loaded {
    chosen: Vec<Chosen>,
    #[serde(default)]
    transit: Option<TransitCopy>,
}

impl From<Loaded> for Choice {
    fn from(loaded: Loaded) -> Choice {
        let mut seen = std::collections::HashSet::new();
        let chosen = loaded
            .chosen
            .into_iter()
            .filter(|c| seen.insert(c.key))
            .take(MAX_CHOSEN)
            .map(|c| Chosen { key: c.key, note: c.note.trim().chars().take(MAX_NOTE_CHARS).collect::<String>().trim_end().to_string() })
            .collect();
        Choice { chosen, transit: loaded.transit }
    }
}

/// What a place shows: the chosen claims that hold, in the advocate's order, each with their words; the other claims
/// offered, in the fixed order; and the chosen keys that no longer hold.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub chosen: Vec<(Claim, String)>,
    pub rest: Vec<Claim>,
    pub hidden: Vec<ClaimKey>,
}

/// How many claims are chosen when the advocate has chosen none yet.
pub const DEFAULT_CHOSEN: usize = 3;
/// The longest line of the advocate's own words, in characters.
pub const MAX_NOTE_CHARS: usize = 140;
/// The most claims a choice read from saved data keeps: far more than any place offers.
pub const MAX_CHOSEN: usize = 64;

/// Why the advocate's words were refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteRefusal {
    /// Longer than `MAX_NOTE_CHARS`.
    TooLong,
}

impl NoteRefusal {
    /// What the refusal says.
    pub fn said(self) -> Said {
        match self {
            NoteRefusal::TooLong => Said::new("claim-note-too-long").with("max", Arg::Num(MAX_NOTE_CHARS as i64)),
        }
    }
}

/// What the claims panel (`claims_view::ClaimsPanel`) asks of the page it is on: the street's and the junction's
/// view-models implement it over the design shown. Every command says what it did in the page's live region and
/// keeps the choice; on a page shown read-only it is refused as every edit is.
pub trait ClaimsHost {
    fn i18n(&self) -> Rc<I18n>;
    fn units(&self) -> Units;
    fn read_only(&self) -> bool;
    /// Tracked: the claims of the design shown, against Before.
    fn shown(&self) -> Shown;
    /// Chooses `key`, last. Whether it was chosen.
    fn choose(&self, key: ClaimKey) -> bool;
    /// No longer chooses `key`. Whether it was dropped.
    fn drop_claim(&self, key: ClaimKey) -> bool;
    /// Moves `key` one place earlier (`by` < 0) or later. Whether it moved.
    fn move_claim(&self, key: ClaimKey, by: i32) -> bool;
    /// Sets the advocate's words on `key`. Whether they were kept (unchanged words are kept too).
    fn set_note(&self, key: ClaimKey, text: &str) -> bool;
    /// Tracked: why the words last typed for `key` were refused, until words are taken for it or the choice is reloaded.
    fn note_refused(&self, key: ClaimKey) -> Option<Said>;
    /// Tracked: where the design keeps timetable figures and the schedule they came from has been replaced, the oldest
    /// date only they have, then the oldest only the current facts have (`TransitCopy::replaced_by`). `None` while
    /// facts are unavailable.
    fn replaced(&self) -> Option<(Option<String>, Option<String>)>;
    /// Takes the current figures in place of the ones kept, where they were replaced. Whether they were taken.
    fn update_figures(&self) -> bool;
    /// Tracked: for the view to call whenever the facts change, so that the claims they hide or bring back are not
    /// said as an edit's doing.
    fn follow_facts(&self);
}

/// What a place shows of `offered` (in the fixed order) given the advocate's `choice`; `None`, never chosen, chooses
/// the first `DEFAULT_CHOSEN`.
pub fn shown(offered: &[Claim], choice: Option<&Choice>) -> Shown {
    let Some(choice) = choice else {
        let chosen = offered.iter().take(DEFAULT_CHOSEN).map(|c| (c.clone(), String::new())).collect();
        return Shown { chosen, rest: offered.iter().skip(DEFAULT_CHOSEN).cloned().collect(), hidden: Vec::new() };
    };
    let mut s = Shown::default();
    for c in &choice.chosen {
        match offered.iter().find(|o| o.key == c.key) {
            Some(claim) => s.chosen.push((claim.clone(), c.note.clone())),
            None => s.hidden.push(c.key),
        }
    }
    s.rest = offered.iter().filter(|o| !choice.chosen.iter().any(|c| c.key == o.key)).cloned().collect();
    s
}

/// A check of After as a claim reads it: its id, whether it passes and the figures the standards profile in force
/// sets in it.
pub type CheckRead<'a> = (&'static str, bool, &'a [&'static str]);

/// The claim `key` saying `said`, resting on `rules`, with the standard it meets given the checks of After.
pub fn judged(key: ClaimKey, said: Said, rules: Vec<&'static str>, after: &[CheckRead]) -> Claim {
    judged_in(FIGURES, key, said, rules, after)
}

/// The same, read against a table of figures of the caller's.
pub(crate) fn judged_in(figures: &[Figure], key: ClaimKey, said: Said, rules: Vec<&'static str>, after: &[CheckRead]) -> Claim {
    let passing: Vec<(&'static str, bool)> = after.iter().map(|&(id, ok, _)| (id, ok)).collect();
    let overridden: Vec<&'static str> = after.iter().filter(|(id, ..)| rules.contains(id)).flat_map(|(_, _, f)| f.iter().copied()).collect();
    let meets = meets_in(figures, &rules, &passing, &overridden);
    Claim { key, said, rules, meets, source: None, feeds: Vec::new() }
}

/// The standard the claim resting on `rules` meets, read against `figures`: `after` holds each check of After by id
/// with whether it passes, `overridden` the figures the standards profile in force sets.
pub fn meets_in(figures: &[Figure], rules: &[&'static str], after: &[(&'static str, bool)], overridden: &[&'static str]) -> Option<Meets> {
    if rules.is_empty() {
        return None;
    }
    let mut m = Meets { sources: Vec::new(), figures: Vec::new() };
    for rule in rules {
        let passes = after.iter().any(|(id, ok)| id == rule && *ok);
        let citation = cite_in(figures, rule, overridden);
        if !passes || citation.confidence != Confidence::Verified {
            return None;
        }
        for title in verified_sources(figures, rule) {
            if !m.sources.contains(&title) {
                m.sources.push(title);
            }
        }
        for line in citation.figures {
            if !m.figures.contains(&line) {
                m.figures.push(line);
            }
        }
    }
    Some(m)
}

/// Things said one after the other (`a; b; c`); none for nothing.
pub fn listed(items: Vec<Said>) -> Option<Said> {
    items.into_iter().rev().reduce(|rest, first| Said::new("claim-list-more").with("first", Arg::Said(Box::new(first))).with("rest", Arg::Said(Box::new(rest))))
}

/// How `routes`, each a number and its agency, are named, one for each number of an agency: with the agency where the
/// number is under more than one among `among`, all the routes the claim says.
pub fn route_names(routes: &[(&str, &str)], among: &[(&str, &str)]) -> Vec<Said> {
    let mut each: Vec<(&str, &str)> = Vec::new();
    for &(reference, agency) in routes {
        let one = (reference.trim(), agency.trim());
        if !each.contains(&one) {
            each.push(one);
        }
    }
    let text = |text: &str| Arg::Text(text.to_string());
    let shared = |reference: &str, agency: &str| among.iter().any(|&(r, a)| r.trim() == reference && a.trim() != agency);
    each.into_iter()
        .map(|(reference, agency)| {
            if !agency.is_empty() && shared(reference, agency) {
                Said::new("claim-route-agency").with("reference", text(reference)).with("agency", text(agency))
            } else {
                Said::new("claim-text").with("text", text(reference))
            }
        })
        .collect()
}

/// The line under a transit claim: "STM, schedule of 2026-12-21", each agency and date once and in order, blank ones
/// left out; "Schedule of 2026-12-21" where no agency has a name; "Routes from OpenStreetMap" where the claim rests on
/// no feed.
pub fn source_line(agencies: &[String], sources: &[FeedDate]) -> Said {
    fn each_once<'a>(texts: impl Iterator<Item = &'a String>) -> Option<Arg> {
        let texts: BTreeSet<&str> = texts.map(|t| t.trim()).filter(|t| !t.is_empty()).collect();
        let texts = texts.into_iter().map(|t| Said::new("claim-text").with("text", Arg::Text(t.to_string()))).collect();
        listed(texts).map(|said| Arg::Said(Box::new(said)))
    }
    if sources.is_empty() {
        return Said::new("claim-source-osm");
    }
    let date = each_once(sources.iter().map(|s| &s.date)).unwrap_or_else(|| Arg::Text(String::new()));
    match each_once(agencies.iter()) {
        Some(agencies) => Said::new("claim-source-feed").with("agencies", agencies).with("date", date),
        None => Said::new("claim-source-date").with("date", date),
    }
}

/// What a claim says, with the standard it meets where it names one.
pub fn with_meets(claim: &Claim) -> Said {
    let titles = claim.meets.as_ref().map(|m| m.sources.iter().map(|t| Said::new("claim-text").with("text", Arg::Text(t.to_string()))).collect());
    match titles.and_then(listed) {
        Some(sources) => Said::new("claim-meets").with("claim", Arg::Said(Box::new(claim.said.clone()))).with("sources", Arg::Said(Box::new(sources))),
        None => claim.said.clone(),
    }
}

impl Choice {
    /// The choice that keeps what is shown, so that a first edit starts from the claims chosen by default.
    pub fn from_shown(shown: &Shown) -> Choice {
        let chosen = shown.chosen.iter().map(|(c, note)| Chosen { key: c.key, note: note.clone() });
        let hidden = shown.hidden.iter().map(|key| Chosen { key: *key, note: String::new() });
        Choice { chosen: chosen.chain(hidden).collect(), transit: None }
    }

    /// Chooses `key`, last. Whether it was not chosen already.
    pub fn choose(&mut self, key: ClaimKey) -> bool {
        if self.chosen.iter().any(|c| c.key == key) {
            return false;
        }
        self.chosen.push(Chosen { key, note: String::new() });
        true
    }

    /// No longer chooses `key`, with its words. Whether it was chosen.
    pub fn drop_claim(&mut self, key: ClaimKey) -> bool {
        let before = self.chosen.len();
        self.chosen.retain(|c| c.key != key);
        self.chosen.len() != before
    }

    /// Moves `key` one place earlier (`by` < 0) or later among the chosen claims that are `offered`, past any hidden
    /// one. Whether it moved.
    pub fn move_claim(&mut self, key: ClaimKey, by: i32, offered: &[ClaimKey]) -> bool {
        let Some(at) = self.chosen.iter().position(|c| c.key == key) else { return false };
        if by == 0 || !offered.contains(&key) {
            return false;
        }
        let held = |c: &Chosen| offered.contains(&c.key);
        let other = if by < 0 { self.chosen[..at].iter().rposition(held) } else { self.chosen[at + 1..].iter().position(held).map(|i| at + 1 + i) };
        match other {
            Some(other) => {
                self.chosen.swap(at, other);
                true
            }
            None => false,
        }
    }

    /// Sets the advocate's words on chosen `key`, trimmed; blank clears them. Whether they changed.
    pub fn set_note(&mut self, key: ClaimKey, text: &str) -> Result<bool, NoteRefusal> {
        let text = text.trim();
        if text.chars().count() > MAX_NOTE_CHARS {
            return Err(NoteRefusal::TooLong);
        }
        match self.chosen.iter_mut().find(|c| c.key == key) {
            Some(c) if c.note != text => {
                c.note = text.to_string();
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transit_kinds_are_offered_before_the_speed_limit() {
        use ClaimKind::*;
        assert!(BusLane < BusStops && BusStops < SignalPriority && SignalPriority < QueueJump && QueueJump < Speed);
        let ids = [BusLane, BusStops, SignalPriority, QueueJump].map(|k| ClaimKey::of(k).id());
        assert_eq!(ids, ["bus-lane", "bus-stops", "signal-priority", "queue-jump"]);
    }

    fn a_copy() -> TransitCopy {
        let sources = vec![feed("f-a", "2026-12-21")];
        TransitCopy { street: Some(StreetPlaceFacts { sources, ..Default::default() }), junction: None }
    }

    fn feed(feed: &str, date: &str) -> FeedDate {
        FeedDate { feed: feed.to_owned(), version: "v1".to_owned(), date: date.to_owned() }
    }

    #[test]
    fn a_choice_without_a_copy_is_written_as_before() {
        let choice = pick(&[(key(Speed), "")]);
        assert_eq!(serde_json::to_string(&choice).unwrap(), r#"{"chosen":[{"key":{"kind":"speed"}}]}"#);
    }

    #[test]
    fn a_copy_survives_loading() {
        let choice = Choice { transit: Some(a_copy()), ..pick(&[(key(BusLane), "")]) };
        let json = serde_json::to_string(&choice).unwrap();
        assert_eq!(json, r#"{"chosen":[{"key":{"kind":"bus-lane"}}],"transit":{"street":{"sources":[{"feed":"f-a","version":"v1","date":"2026-12-21"}]}}}"#);
        assert_eq!(serde_json::from_str::<Choice>(&json).unwrap(), choice);
    }

    #[test]
    fn source_line_names_each_agency_once() {
        let agencies = ["STM", "RTL", "STM"].map(String::from);
        let line = source_line(&agencies, &[feed("f-a", "2026-12-21")]);
        assert_eq!(en(&line), "RTL; STM, schedule of 2026-12-21");
        assert_eq!(fr(&line), "RTL; STM, horaire du 2026-12-21");

        // Each date once, in order.
        let sources = [feed("f-a", "2026-12-21"), feed("f-b", "2026-11-02"), feed("f-c", "2026-12-21")];
        assert_eq!(en(&source_line(&agencies, &sources)), "RTL; STM, schedule of 2026-11-02; 2026-12-21");

        // Blank names and dates are left out; a feed with no named agency is still a schedule, not OpenStreetMap.
        let sources = [feed("f-a", "2026-12-21"), feed("f-b", "  ")];
        for blank in [&[][..], &[""][..], &["  "][..]] {
            let line = source_line(&blank.iter().map(|a| a.to_string()).collect::<Vec<_>>(), &sources);
            assert_eq!(en(&line), "Schedule of 2026-12-21", "{blank:?}");
            assert_eq!(fr(&line), "Horaire du 2026-12-21", "{blank:?}");
        }
        let line = source_line(&["", "STM", " STM "].map(String::from), &sources);
        assert_eq!(en(&line), "STM, schedule of 2026-12-21");
        assert_eq!(fr(&line), "STM, horaire du 2026-12-21");

        let osm = source_line(&[], &[]);
        assert_eq!(en(&osm), "Routes from OpenStreetMap");
        assert_eq!(fr(&osm), "Lignes tirées d’OpenStreetMap");
    }

    #[test]
    fn a_claim_key_names_an_element_by_its_kind_and_arm() {
        assert_eq!(ClaimKey::of(ClaimKind::LongestStage).id(), "longest-stage");
        assert_eq!(ClaimKey::of(ClaimKind::CrossingsAdded).id(), "crossings-added");
        assert_eq!(ClaimKey { kind: ClaimKind::Crossing, arm: Some(4) }.id(), "crossing-4");
        let all = [
            ClaimKind::BusLane,
            ClaimKind::BusStops,
            ClaimKind::SignalPriority,
            ClaimKind::QueueJump,
            ClaimKind::Speed,
            ClaimKind::Raised,
            ClaimKind::Walking,
            ClaimKind::Cycling,
            ClaimKind::Planting,
            ClaimKind::Transit,
            ClaimKind::Driving,
            ClaimKind::Parking,
            ClaimKind::Crossing,
            ClaimKind::LongestStage,
            ClaimKind::CrossingsAdded,
            ClaimKind::Corners,
            ClaimKind::Control,
        ];
        let ids: std::collections::HashSet<String> = all.iter().map(|k| ClaimKey::of(*k).id()).collect();
        assert_eq!(ids.len(), all.len(), "{ids:?}");
        assert!(ids.iter().all(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_lowercase() || c == '-')), "{ids:?}");
    }
    use crate::shared::place_facts::{FeedDate, StreetPlaceFacts, TransitCopy};
    use crate::shared::sources::{Day, Place, Value, Verification};
    use crate::shared::testing::{en, fr};

    fn claim(kind: ClaimKind, arm: Option<u32>) -> Claim {
        Claim { key: ClaimKey { kind, arm }, said: Said::new("claim-test"), rules: Vec::new(), meets: None, source: None, feeds: Vec::new() }
    }

    fn key(kind: ClaimKind) -> ClaimKey {
        ClaimKey::of(kind)
    }

    fn keys(claims: &[(Claim, String)]) -> Vec<ClaimKey> {
        claims.iter().map(|(c, _)| c.key).collect()
    }

    fn pick(items: &[(ClaimKey, &str)]) -> Choice {
        Choice { chosen: items.iter().map(|(key, note)| Chosen { key: *key, note: note.to_string() }).collect(), transit: None }
    }

    use ClaimKind::*;

    #[test]
    fn no_choice_shows_the_first_three_offered_in_order() {
        let offered = [claim(Speed, None), claim(Raised, None), claim(Walking, None), claim(Parking, None)];
        let s = shown(&offered, None);
        assert_eq!(keys(&s.chosen), [key(Speed), key(Raised), key(Walking)]);
        assert!(s.chosen.iter().all(|(_, note)| note.is_empty()));
        assert_eq!(s.rest.iter().map(|c| c.key).collect::<Vec<_>>(), [key(Parking)]);
        assert!(s.hidden.is_empty());
    }

    #[test]
    fn a_choice_keeps_its_order_and_notes() {
        let offered = [claim(Speed, None), claim(Raised, None), claim(Walking, None), claim(Parking, None)];
        let choice = pick(&[(key(Parking), "School side"), (key(Speed), "")]);
        let s = shown(&offered, Some(&choice));
        assert_eq!(s.chosen.iter().map(|(c, n)| (c.key, n.as_str())).collect::<Vec<_>>(), [(key(Parking), "School side"), (key(Speed), "")]);
        assert_eq!(s.rest.iter().map(|c| c.key).collect::<Vec<_>>(), [key(Raised), key(Walking)]);
    }

    #[test]
    fn a_chosen_claim_no_longer_offered_is_hidden_and_comes_back() {
        let crossing = ClaimKey { kind: Crossing, arm: Some(4) };
        let choice = pick(&[(crossing, "Near the school"), (key(Speed), "")]);
        let s = shown(&[claim(Speed, None)], Some(&choice));
        assert_eq!(keys(&s.chosen), [key(Speed)]);
        assert_eq!(s.hidden, [crossing]);
        let s = shown(&[claim(Speed, None), claim(Crossing, Some(4))], Some(&choice));
        assert_eq!(keys(&s.chosen), [crossing, key(Speed)]);
        assert_eq!(s.chosen[0].1, "Near the school");
        assert!(s.hidden.is_empty());
    }

    #[test]
    fn an_empty_choice_shows_none() {
        let offered = [claim(Speed, None), claim(Raised, None)];
        let s = shown(&offered, Some(&Choice::default()));
        assert!(s.chosen.is_empty());
        assert_eq!(s.rest.len(), 2);
    }

    #[test]
    fn the_defaults_become_a_choice_for_a_first_edit() {
        let offered = [claim(Speed, None), claim(Raised, None), claim(Walking, None), claim(Parking, None)];
        let choice = Choice::from_shown(&shown(&offered, None));
        assert_eq!(choice, pick(&[(key(Speed), ""), (key(Raised), ""), (key(Walking), "")]));
    }

    #[test]
    fn choosing_and_dropping() {
        let mut c = pick(&[(key(Speed), "")]);
        assert!(c.choose(key(Parking)));
        assert!(!c.choose(key(Parking)));
        assert_eq!(c, pick(&[(key(Speed), ""), (key(Parking), "")]));
        assert!(c.drop_claim(key(Speed)));
        assert!(!c.drop_claim(key(Speed)));
        assert_eq!(c, pick(&[(key(Parking), "")]));
    }

    #[test]
    fn notes_are_trimmed_cleared_and_capped() {
        let mut c = pick(&[(key(Speed), "")]);
        assert_eq!(c.set_note(key(Speed), "  hi  "), Ok(true));
        assert_eq!(c.chosen[0].note, "hi");
        assert_eq!(c.set_note(key(Speed), "hi"), Ok(false));
        assert_eq!(c.set_note(key(Speed), "   "), Ok(true));
        assert_eq!(c.chosen[0].note, "");
        assert_eq!(c.set_note(key(Speed), &"é".repeat(MAX_NOTE_CHARS + 1)), Err(NoteRefusal::TooLong));
        assert_eq!(c.chosen[0].note, "");
        assert_eq!(c.set_note(key(Speed), &"é".repeat(MAX_NOTE_CHARS)), Ok(true));
        assert_eq!(c.set_note(key(Parking), "x"), Ok(false), "a claim not chosen takes no words");
        assert_eq!(en(&NoteRefusal::TooLong.said()), "Your own words can be at most 140 characters long.");
    }

    #[test]
    fn move_skips_hidden_claims() {
        let (a, h, b) = (key(Speed), key(Raised), key(Walking));
        let offered = [a, b];
        let mut c = pick(&[(a, ""), (h, ""), (b, "")]);
        assert!(c.move_claim(b, -1, &offered));
        assert_eq!(c, pick(&[(b, ""), (h, ""), (a, "")]));
        assert!(!c.move_claim(a, 1, &offered), "the last offered claim cannot move later");
        assert!(!c.move_claim(b, -1, &offered), "the first cannot move earlier");
        assert!(!c.move_claim(h, 1, &offered), "a hidden claim does not move");
        assert!(c.move_claim(b, 1, &offered));
        assert_eq!(c, pick(&[(a, ""), (h, ""), (b, "")]));
    }

    /// `FIGURES` with the figures of `rule` checked against `source`.
    fn verified(rule: &str, source: &'static str) -> Vec<Figure> {
        let ids = crate::shared::sources::figures_of(rule);
        let v = Verification { source, place: Place::Section("8.10.2"), value: Value::Length(2_000), checked: Day { year: 2026, month: 12, day: 1 } };
        FIGURES.iter().map(|f| Figure { verified: ids.contains(&f.id).then_some(v), ..*f }).collect()
    }

    #[test]
    fn a_claim_meets_only_when_every_rule_is_verified_and_passes() {
        let figs = verified("crossing", "mtq-t1-c8");
        let m = meets_in(&figs, &["crossing"], &[("crossing", true)], &[]).expect("meets");
        assert_eq!(m.sources.len(), 1);
        assert!(m.sources[0].contains("chapitre 8"), "{:?}", m.sources);
        assert_eq!(m.figures.len(), crate::shared::sources::figures_of("crossing").len());
        assert_eq!(meets_in(&figs, &["crossing"], &[("crossing", false)], &[]), None, "After fails the rule");
        assert_eq!(meets_in(&figs, &["crossing"], &[], &[]), None, "After has no such check");
        assert_eq!(meets_in(&figs, &[], &[], &[]), None, "a claim on no rule names no standard");
        assert_eq!(meets_in(&figs, &["crossing"], &[("crossing", true)], &["refuge-island"]), None, "a profile sets a figure");
        let mut one_short = figs.clone();
        let first = crate::shared::sources::figures_of("crossing")[0];
        one_short.iter_mut().filter(|f| f.id == first).for_each(|f| f.verified = None);
        assert_eq!(meets_in(&one_short, &["crossing"], &[("crossing", true)], &[]), None, "one figure is not checked");
    }

    #[test]
    fn a_judged_claim_reads_only_the_profile_figures_of_its_own_rules() {
        let figs = verified("crossing", "mtq-t1-c8");
        let judge = |after: &[CheckRead]| judged_in(&figs, key(Crossing), Said::new("claim-text"), vec!["crossing"], after);
        assert!(judge(&[("crossing", true, &[])]).meets.is_some());
        assert!(judge(&[("crossing", true, &[]), ("turning-speed", true, &["refuge-island"])]).meets.is_some(), "another check's figure");
        assert_eq!(judge(&[("crossing", true, &["refuge-island"])]).meets, None, "the profile sets one of its figures");
        assert_eq!(judge(&[("crossing", false, &[])]).meets, None);
        let c = judge(&[]);
        assert_eq!((c.key, c.rules, c.meets), (key(Crossing), vec!["crossing"], None));
    }

    #[test]
    fn a_loaded_choice_keeps_at_most_max_chosen() {
        let many: Vec<String> = (0..MAX_CHOSEN as u32 + 40).map(|a| format!(r#"{{"key":{{"kind":"crossing","arm":{a}}}}}"#)).collect();
        let c: Choice = serde_json::from_str(&format!(r#"{{"chosen":[{}]}}"#, many.join(","))).unwrap();
        assert_eq!(c.chosen.len(), MAX_CHOSEN);
        assert_eq!(c.chosen[0].key, ClaimKey { kind: Crossing, arm: Some(0) }, "the first are kept");
        assert_eq!(c.chosen[MAX_CHOSEN - 1].key, ClaimKey { kind: Crossing, arm: Some(MAX_CHOSEN as u32 - 1) }, "in order");
        let twice = format!(r#"{{"chosen":[{},{}]}}"#, many[0], many.join(","));
        let c: Choice = serde_json::from_str(&twice).unwrap();
        assert_eq!(c.chosen.len(), MAX_CHOSEN, "a key repeated takes no place of its own");
        assert_eq!(c.chosen[MAX_CHOSEN - 1].key.arm, Some(MAX_CHOSEN as u32 - 1));
    }

    #[test]
    fn a_loaded_note_cut_at_the_limit_ends_in_no_space() {
        let note = format!("{} tail", "x".repeat(MAX_NOTE_CHARS - 1));
        let c: Choice = serde_json::from_str(&format!(r#"{{"chosen":[{{"key":{{"kind":"speed"}},"note":"{note}"}}]}}"#)).unwrap();
        assert_eq!(c.chosen[0].note, "x".repeat(MAX_NOTE_CHARS - 1));
    }

    #[test]
    fn a_loaded_choice_keeps_each_key_once_and_its_words_within_the_limit() {
        let long = "x".repeat(MAX_NOTE_CHARS + 50);
        let json = format!(
            r#"{{"chosen":[{{"key":{{"kind":"speed"}},"note":"  {long}  "}},{{"key":{{"kind":"walking"}},"note":"   "}},{{"key":{{"kind":"speed"}},"note":"again"}}]}}"#
        );
        let c: Choice = serde_json::from_str(&json).unwrap();
        assert_eq!(c.chosen.len(), 2, "the second speed is dropped: {c:?}");
        assert_eq!(c.chosen[0].note.chars().count(), MAX_NOTE_CHARS);
        assert!(c.chosen[0].note.starts_with('x'));
        assert_eq!(c.chosen[1], Chosen { key: key(Walking), note: String::new() });
        assert_eq!(serde_json::from_str::<Choice>(&serde_json::to_string(&c).unwrap()).unwrap(), c);
    }

    #[test]
    fn a_claim_that_meets_says_so_in_both_languages() {
        let figs = verified("crossing", "mtq-t1-c8");
        let mut c = claim(Crossing, Some(1));
        c.said = Said::new("claim-list-more").with("first", Arg::Text("a".into())).with("rest", Arg::Text("b".into()));
        assert_eq!(with_meets(&c), c.said, "no standard, the measurement alone");
        c.meets = meets_in(&figs, &["crossing"], &[("crossing", true)], &[]);
        let title = c.meets.as_ref().unwrap().sources[0];
        assert_eq!(en(&with_meets(&c)), format!("a; b Meets {title}."));
        assert_eq!(fr(&with_meets(&c)), format!("a; b Conforme à\u{a0}: {title}."));
    }

    #[test]
    fn claims_list_reads_in_both_languages() {
        assert_eq!(listed(Vec::new()), None);
        let t = |s: &str| Said::new("claim-list-more").with("first", Arg::Text(s.into())).with("rest", Arg::Text(String::new()));
        let one = listed(vec![t("x")]).unwrap();
        assert_eq!(one, t("x"));
        let text = |s: &str| Said::new("claim-text").with("text", Arg::Text(s.into()));
        let three = listed(vec![text("a"), text("b"), text("c")]).unwrap();
        assert_eq!(en(&three), "a; b; c");
        assert_eq!(fr(&three), "a; b; c");
    }

    #[test]
    fn a_choice_survives_json_and_omits_empty_notes() {
        let json = r#"{"chosen":[{"key":{"kind":"crossing","arm":4}},{"key":{"kind":"longest-stage"},"note":"x"}]}"#;
        let c: Choice = serde_json::from_str(json).unwrap();
        assert_eq!(c, pick(&[(ClaimKey { kind: Crossing, arm: Some(4) }, ""), (key(LongestStage), "x")]));
        assert_eq!(serde_json::to_string(&c).unwrap(), json);
    }
}
