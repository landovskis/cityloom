use std::cell::Cell;
use std::rc::Rc;

use super::model::{self, ACCESS_LANE_MM, Field, Refusal};
use super::view::Profiles;
use super::vm::{Form, StandardsVm};
use cityloom_util_ports_model::ports::{MemoryStorage, RecordingAnnouncer, test_ports};
use cityloom_util_text_model::i18n::Locale;
use cityloom_util_text_model::units::Units;
use cityloom_util_text_model::word_testing::count;
use cityloom_util_view::testing::html;

struct T {
    vm: Rc<StandardsVm>,
    said: Rc<RecordingAnnouncer>,
    storage: Rc<MemoryStorage>,
    changes: Rc<Cell<u32>>,
    _restore: model::Restore,
}

fn setup() -> T {
    let (ports, said, storage) = test_ports();
    let changes = Rc::new(Cell::new(0));
    let seen = changes.clone();
    let vm = StandardsVm::new(
        ports,
        cityloom_util_text_model::word_testing::i18n_for(Locale::En),
        Rc::new(|| Units::Metres),
        Rc::new(move || seen.set(seen.get() + 1)),
    );
    T { vm, said, storage, changes, _restore: model::activate_for_test("", model::Standards::default()) }
}

fn form(vm: &StandardsVm, id: &str) -> Form {
    let f = vm.form().unwrap_or_else(|| panic!("no form for {id}"));
    Form {
        name: f.name,
        lengths: f.lengths.iter().map(|l| l.value.clone()).collect(),
        speeds: f.speeds,
        targets: f.targets.iter().map(|t| t.value.clone()).collect(),
    }
}

#[test]
fn creating_a_profile_lists_it_opens_its_form_and_says_so() {
    let t = setup();
    assert!(t.vm.rows().is_empty());
    assert!(t.vm.create("City of X"));
    let rows = t.vm.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "City of X");
    assert!(!rows[0].in_force);
    assert_eq!(t.vm.editing().as_deref(), Some(rows[0].id.as_str()));
    assert_eq!(t.said.take(), vec!["Created the profile \"City of X\".".to_string()]);
    assert_eq!(t.changes.get(), 1);
}

#[test]
fn a_refusal_says_why_shows_it_and_keeps_nothing() {
    let t = setup();
    assert!(!t.vm.create("   "));
    assert_eq!(t.vm.error().as_deref(), Some("Give the profile a name."));
    assert_eq!(t.said.take(), vec!["Give the profile a name.".to_string()]);
    assert!(t.vm.rows().is_empty());
    assert_eq!(t.changes.get(), 0);
    t.vm.create("A");
    assert_eq!(t.vm.error(), None);
    assert!(!t.vm.create("a"));
    assert_eq!(t.vm.error().as_deref(), Some("Another profile already has that name."));
}

#[test]
fn choosing_a_profile_puts_it_in_force_and_names_it_where_the_page_asks() {
    let t = setup();
    t.vm.create("City of X");
    let id = t.vm.rows()[0].id.clone();
    assert_eq!(t.vm.in_force_text(), "The checks use the built-in standards.");
    assert!(t.vm.select(Some(&id)));
    assert_eq!(t.vm.in_force().as_deref(), Some(id.as_str()));
    assert_eq!(t.vm.in_force_text(), "The checks use the standard \"City of X\".");
    assert_eq!(model::active_name(), Some(cityloom_util_text_model::said::Arg::Text("City of X".into())));
    assert!(t.vm.select(None));
    assert_eq!(model::active_name(), None);
    assert_eq!(t.vm.in_force_text(), "The checks use the built-in standards.");
}

#[test]
fn saving_reads_the_figures_in_the_pages_units_and_refuses_a_bad_one_with_its_range() {
    let t = setup();
    t.vm.create("X");
    let id = t.vm.rows()[0].id.clone();
    let mut f = form(&t.vm, &id);
    assert_eq!(f.lengths[0], "3.00");
    f.lengths[0] = "3,5".into();
    f.speeds = "20, 40 ,30".into();
    f.targets[3] = "30".into();
    assert!(t.vm.save(&id, &f));
    let saved = t.vm.form().unwrap();
    assert_eq!(saved.lengths[0].value, "3.50");
    assert_eq!(saved.speeds, "20, 30, 40");
    assert_eq!(saved.targets[3].value, "30");
    // not a number
    f.lengths[1] = "far".into();
    assert!(!t.vm.save(&id, &f));
    assert_eq!(t.vm.error().as_deref(), Some("That is not a number."));
    // out of range, with the range
    f.lengths[1] = "5".into();
    f.lengths[0] = "0.5".into();
    assert!(!t.vm.save(&id, &f));
    assert_eq!(t.vm.error().as_deref(), Some("Emergency access lane width must be between 2.0 m and 6.0 m."));
    assert!(!t.vm.save(&id, &Form { speeds: "".into(), ..form(&t.vm, &id) }));
    assert_eq!(t.vm.error().as_deref(), Some("List at least one speed limit."));
    // what was kept before stays
    assert_eq!(t.vm.form().unwrap().lengths[0].value, "3.50");
}

#[test]
fn editing_the_profile_in_force_changes_the_figures_the_checks_read() {
    let t = setup();
    t.vm.create("X");
    let id = t.vm.rows()[0].id.clone();
    t.vm.select(Some(&id));
    let mut f = form(&t.vm, &id);
    f.lengths[0] = "4".into();
    t.vm.save(&id, &f);
    assert_eq!(model::access_lane_mm(), 4000);
    assert_ne!(model::access_lane_mm(), ACCESS_LANE_MM);
}

#[test]
fn a_looser_figure_is_kept_and_the_form_warns_of_it() {
    let t = setup();
    t.vm.create("X");
    let id = t.vm.rows()[0].id.clone();
    let mut f = form(&t.vm, &id);
    assert!(t.vm.form().unwrap().warnings.is_empty());
    f.lengths[0] = "2.5".into();
    assert!(t.vm.save(&id, &f));
    let warnings = t.vm.form().unwrap().warnings;
    assert_eq!(warnings.len(), 1);
    assert_eq!(cityloom_util_text_model::word_testing::en(&warnings[0]), "Emergency access lane width: 2.5 m is looser than the built-in 3.0 m.");
}

#[test]
fn widths_are_set_validated_and_reset_for_a_kind() {
    let t = setup();
    t.vm.create("X");
    let id = t.vm.rows()[0].id.clone();
    assert!(t.vm.set_widths(&id, "travel", "2.8", "3.6"));
    let widths = t.vm.form().unwrap().widths;
    assert_eq!(widths.len(), 1);
    assert_eq!(cityloom_util_text_model::word_testing::en(&widths[0].said), format!("Driving lane: 2.8 m to 3.6 m (built-in {})", builtin_travel()));
    assert!(!t.vm.set_widths(&id, "travel", "3.6", "2.8"));
    assert_eq!(t.vm.error().as_deref(), Some("The narrowest width of a driving lane must not be over its widest."));
    assert!(!t.vm.set_widths(&id, "travel", "x", "2.8"));
    assert!(t.vm.clear_widths(&id, "travel"));
    assert!(t.vm.form().unwrap().widths.is_empty());
}

fn builtin_travel() -> String {
    let k = &cityloom_util_text_model::catalogue::KINDS[cityloom_util_text_model::catalogue::kind_index("travel").unwrap()];
    format!("{:.1} m to {:.1} m", k.min_mm as f64 / 1000.0, k.max_mm as f64 / 1000.0)
}

#[test]
fn opening_a_profile_shows_its_form_and_closing_it_puts_the_form_away() {
    let t = setup();
    assert!(t.vm.create("A"));
    assert!(t.vm.create("B"));
    let rows = t.vm.rows();
    let (a, b) = (rows[0].id.clone(), rows[1].id.clone());
    assert_eq!(t.vm.editing().as_deref(), Some(b.as_str()));
    t.vm.begin_edit(&a);
    assert_eq!(t.vm.editing().as_deref(), Some(a.as_str()));
    let f = t.vm.form().unwrap();
    assert_eq!((f.id.as_str(), f.name.as_str()), (a.as_str(), "A"));
    t.vm.begin_edit(&b);
    assert_eq!(t.vm.editing().as_deref(), Some(b.as_str()));
    let f = t.vm.form().unwrap();
    assert_eq!((f.id.as_str(), f.name.as_str()), (b.as_str(), "B"));
    // a refusal showing and a removal asked
    assert!(!t.vm.create("   "));
    assert_eq!(t.vm.error().as_deref(), Some("Give the profile a name."));
    t.vm.ask_remove(&a);
    assert_eq!(t.vm.removing().as_deref(), Some(a.as_str()));
    // an unknown profile changes nothing
    t.vm.begin_edit("nope");
    assert_eq!(t.vm.editing().as_deref(), Some(b.as_str()));
    assert_eq!(t.vm.removing().as_deref(), Some(a.as_str()));
    assert_eq!(t.vm.error().as_deref(), Some("Give the profile a name."));
    // opening one puts the question and the refusal away
    t.vm.begin_edit(&a);
    assert_eq!(t.vm.editing().as_deref(), Some(a.as_str()));
    assert_eq!(t.vm.removing(), None);
    assert_eq!(t.vm.error(), None);
    // closing the form puts it away with its refusal, and keeps the profiles
    assert!(!t.vm.create("   "));
    assert!(t.vm.error().is_some());
    t.vm.close_edit();
    assert_eq!(t.vm.editing(), None);
    assert!(t.vm.form().is_none());
    assert_eq!(t.vm.error(), None);
    assert_eq!(t.vm.rows().len(), 2);
}

#[test]
fn closing_the_export_hides_its_text_and_keeps_the_profiles() {
    let t = setup();
    assert!(t.vm.create("A"));
    assert!(t.vm.create("B"));
    let rows = t.vm.rows();
    let (a, b) = (rows[0].id.clone(), rows[1].id.clone());
    assert!(t.vm.export(&a));
    assert_eq!(t.vm.exported().map(|(name, _)| name).as_deref(), Some("A"));
    t.vm.close_export();
    assert_eq!(t.vm.exported(), None);
    assert_eq!(t.vm.rows().into_iter().map(|r| r.name).collect::<Vec<_>>(), vec!["A", "B"]);
    assert_eq!(t.vm.editing().as_deref(), Some(b.as_str()));
}

#[test]
fn a_width_range_wider_than_the_built_in_one_at_either_end_warns_of_it() {
    let k = &cityloom_util_text_model::catalogue::KINDS[cityloom_util_text_model::catalogue::kind_index("travel").unwrap()];
    let m = |mm: i32| format!("{:.1}", f64::from(mm) / 1000.0);
    let t = setup();
    assert!(t.vm.create("X"));
    let id = t.vm.rows()[0].id.clone();
    let warnings = || t.vm.form().unwrap().warnings;
    assert!(warnings().is_empty());
    // the built-in range, and one inside it
    assert!(t.vm.set_widths(&id, "travel", &m(k.min_mm), &m(k.max_mm)));
    assert!(warnings().is_empty());
    assert!(t.vm.set_widths(&id, "travel", &m(k.min_mm + 100), &m(k.max_mm - 100)));
    assert!(warnings().is_empty());
    // wider at one end, then at the other
    for (lo, hi) in [(k.min_mm - 100, k.max_mm), (k.min_mm, k.max_mm + 100)] {
        assert!(t.vm.set_widths(&id, "travel", &m(lo), &m(hi)));
        let w = warnings();
        assert_eq!(w.len(), 1, "{lo} to {hi}");
        assert_eq!(
            cityloom_util_text_model::word_testing::en(&w[0]),
            format!("Piece widths of a driving lane: {} m to {} m is wider than the built-in {}.", m(lo), m(hi), builtin_travel())
        );
    }
    assert!(t.vm.clear_widths(&id, "travel"));
    assert!(warnings().is_empty());
}

#[test]
fn removing_asks_first_and_puts_the_built_in_standards_back_if_it_was_in_force() {
    let t = setup();
    t.vm.create("X");
    let id = t.vm.rows()[0].id.clone();
    t.vm.select(Some(&id));
    t.vm.ask_remove(&id);
    assert_eq!(t.vm.removing().as_deref(), Some(id.as_str()));
    t.vm.cancel_remove();
    assert_eq!(t.vm.removing(), None);
    assert_eq!(t.vm.rows().len(), 1);
    t.vm.ask_remove(&id);
    assert!(t.vm.remove(&id));
    assert!(t.vm.rows().is_empty());
    assert_eq!(t.vm.editing(), None);
    assert_eq!(model::active_name(), None);
}

#[test]
fn an_export_is_shown_and_imports_into_another_browser_with_the_same_validation() {
    let t = setup();
    t.vm.create("City of X");
    let id = t.vm.rows()[0].id.clone();
    let mut f = form(&t.vm, &id);
    f.lengths[0] = "3.5".into();
    t.vm.save(&id, &f);
    assert!(t.vm.export(&id));
    let (name, text) = t.vm.exported().unwrap();
    assert_eq!(name, "City of X");
    assert!(text.contains("\"schema_version\""));
    let other = setup();
    assert!(other.vm.import(&text));
    assert_eq!(other.vm.rows()[0].name, "City of X");
    assert!(!other.vm.import("{}"));
    assert_eq!(other.vm.error().as_deref(), Some("That text is not an exported CityLoom standards profile."));
    assert!(!other.vm.import(&text.replace("City of X", "City of Z").replace("\"access_lane_mm\": 3500", "\"access_lane_mm\": 100")));
    assert!(other.vm.error().unwrap().starts_with("Emergency access lane width must be between"));
}

#[test]
fn a_blocked_storage_is_said() {
    let t = setup();
    t.storage.blocked(true);
    assert!(!t.vm.create("X"));
    assert!(t.vm.error().unwrap().starts_with("The browser would not keep the profile"));
}

#[test]
fn the_section_draws_its_controls_and_follows_the_profiles() {
    let t = setup();
    let vm = t.vm.clone();
    let before = html(|| leptos::prelude::IntoAny::into_any(leptos::prelude::view! { <Profiles vm=vm.clone()/> }));
    assert!(before.contains("id=\"standards-in-force\"") && before.contains("id=\"standards-create\"") && before.contains("id=\"standards-import\""));
    assert!(before.contains("No profile yet.") && before.contains("The checks use the built-in standards."));
    assert_eq!(count(&before, "standards-edit-form"), 0);
    t.vm.create("City of X");
    let vm = t.vm.clone();
    let after = html(|| leptos::prelude::IntoAny::into_any(leptos::prelude::view! { <Profiles vm=vm.clone()/> }));
    assert!(after.contains("City of X") && after.contains("id=\"standards-edit-form\"") && after.contains("id=\"standards-save\""));
    assert!(after.contains("Emergency access lane width (m)") && after.contains("Built-in: 3.0 m"));
    assert!(!after.contains("No profile yet."));
}

#[test]
fn the_standard_in_force_is_one_row_and_the_profiles_are_kept_behind_manage_profiles() {
    let t = setup();
    let vm = t.vm.clone();
    let h = html(|| leptos::prelude::IntoAny::into_any(leptos::prelude::view! { <Profiles vm=vm.clone()/> }));
    // the row: a short label, inside the menu's fuller name
    assert!(h.contains(r#"<label for="standards-in-force" class="zone-l">Standard</label>"#), "{h}");
    assert!(h.contains(r#"aria-label="Standard in force""#), "{h}");
    let manage = &h[h.find("standards-manage").expect("a disclosure for the profiles")..];
    let manage_tag = &h[h[..h.find("standards-manage").unwrap()].rfind('<').unwrap()..];
    assert!(manage_tag.starts_with("<details") && !manage_tag[..manage_tag.find('>').unwrap()].contains("open"), "closed at first: {manage_tag}");
    assert!(manage.contains(">Manage profiles</span>"), "{manage}");
    for id in ["standards-create", "standards-import-text"] {
        assert!(manage.contains(&format!("id=\"{id}\"")), "{id} is inside: {manage}");
    }
    assert!(manage.contains(">Import a profile</span>"), "importing is a step further in: {manage}");
    assert!(h.find("standards-intro").unwrap() > h.find("standards-manage").unwrap(), "the explanation is with the profiles");
    // A profile being edited opens the disclosure, so its form is in view.
    t.vm.create("City of X");
    let vm = t.vm.clone();
    let h = html(|| leptos::prelude::IntoAny::into_any(leptos::prelude::view! { <Profiles vm=vm.clone()/> }));
    let manage_tag = &h[h[..h.find("standards-manage").unwrap()].rfind('<').unwrap()..];
    assert!(manage_tag[..manage_tag.find('>').unwrap()].contains("open"), "{manage_tag}");
}

#[test]
fn the_refusals_have_reasons_in_both_languages() {
    use cityloom_util_text_model::said::Said;
    let refusals = [
        Refusal::NameEmpty,
        Refusal::NameTooLong { max: 60 },
        Refusal::NameTaken,
        Refusal::Length { field: Field::StopMin, min_mm: 3000, max_mm: 30000 },
        Refusal::Speed { min_kmh: 5, max_kmh: 130 },
        Refusal::SpeedsEmpty,
        Refusal::SpeedsMany { max: 24 },
        Refusal::SpeedsOrder,
        Refusal::UnknownKind("x".into()),
        Refusal::UnknownClass("x".into()),
        Refusal::WidthOrder { kind: "travel" },
        Refusal::NotANumber,
        Refusal::Unknown,
        Refusal::TooMany { max: 20 },
        Refusal::Storage,
        Refusal::Newer,
        Refusal::ImportUnreadable,
        Refusal::ImportVersion { found: 2 },
        Refusal::Shipped,
    ];
    for r in refusals {
        let said: Said = r.said();
        for locale in Locale::ALL {
            let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
            assert!(i18n.has_message(said.key, locale), "{} in {}", said.key, locale.tag());
        }
        assert!(!cityloom_util_text_model::word_testing::en(&said).is_empty());
        assert!(!cityloom_util_text_model::word_testing::fr(&said).contains("{"), "{:?}", said);
    }
}

fn profiles(vm: &Rc<StandardsVm>) -> String {
    let vm = vm.clone();
    html(|| leptos::prelude::IntoAny::into_any(leptos::prelude::view! { <Profiles vm=vm.clone()/> }))
}

/// What an element of the page holds between the end of its opening tag, found by its id, and its closing tag.
fn inner(h: &str, id: &str, close: &str) -> String {
    let at = h.find(&format!("id=\"{id}\"")).unwrap_or_else(|| panic!("no {id} in {h}"));
    let start = h[at..].find('>').unwrap() + at + 1;
    let end = h[start..].find(close).unwrap() + start;
    h[start..end].to_string()
}

/// The words of a markup fragment: its tags and Leptos's markers taken out, its spaces trimmed.
fn words(fragment: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in fragment.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

/// The opening tag of the element with this id.
fn tag(h: &str, id: &str) -> String {
    let at = h.find(&format!("id=\"{id}\"")).unwrap_or_else(|| panic!("no {id} in {h}"));
    let start = h[..at].rfind('<').unwrap();
    let end = h[at..].find('>').unwrap() + at;
    h[start..=end].to_string()
}

#[test]
fn removing_a_profile_asks_in_its_row_first() {
    let t = setup();
    t.vm.create("City of X");
    let id = t.vm.rows()[0].id.clone();
    let h = profiles(&t.vm);
    assert_eq!(count(&h, "class=\"confirm\""), 0, "{h}");
    assert_eq!(count(&h, "id=\"standards-remove-yes\""), 0, "{h}");
    t.vm.ask_remove(&id);
    let h = profiles(&t.vm);
    let at = h.find("class=\"confirm\"").unwrap_or_else(|| panic!("no question in {h}"));
    let block = &h[h[..at].rfind('<').unwrap()..=at + h[at..].find('>').unwrap()];
    assert!(block.starts_with("<div") && block.contains(r#"role="group""#) && block.contains(r#"aria-labelledby="standards-remove-question""#), "{block}");
    let ask = inner(&h, &format!("standards-remove-{id}"), "</li>");
    assert!(ask.contains("class=\"confirm\""), "the question is in the profile's row: {ask}");
    assert!(h.find("standards-remove-no\"").unwrap() < h.find("standards-remove-yes\"").unwrap(), "the safe answer is first: {h}");
    assert_eq!(words(&inner(&h, "standards-remove-question", "</p>")), "Remove the profile \"City of X\"?", "{h}");
    assert_eq!(words(&inner(&h, "standards-remove-yes", "</button>")), "Yes, remove it", "{h}");
    assert_eq!(words(&inner(&h, "standards-remove-no", "</button>")), "Cancel", "{h}");
    t.vm.cancel_remove();
    let h = profiles(&t.vm);
    assert_eq!(count(&h, "class=\"confirm\""), 0, "{h}");
    assert_eq!(count(&h, "id=\"standards-remove-yes\""), 0, "{h}");
}

#[test]
fn the_edit_form_lists_the_widths_set_and_says_when_there_are_none() {
    let t = setup();
    t.vm.create("City of X");
    let id = t.vm.rows()[0].id.clone();
    let none = "Every kind of piece keeps its built-in widths.";
    let h = profiles(&t.vm);
    assert!(h.contains("Piece widths"), "{h}");
    assert!(h.contains(none), "{h}");
    assert_eq!(words(&inner(&h, "standards-widths", "</ul>")), "", "{h}");
    assert_eq!(count(&inner(&h, "standards-widths", "</ul>"), "<li"), 0, "{h}");
    assert!(t.vm.set_widths(&id, "travel", "2.8", "3.6"));
    let h = profiles(&t.vm);
    let list = inner(&h, "standards-widths", "</ul>");
    assert_eq!(count(&list, "<li"), 1, "{list}");
    assert!(words(&list).contains(&format!("Driving lane: 2.8 m to 3.6 m (built-in {})", builtin_travel())), "{list}");
    assert!(list.contains("id=\"standards-width-clear-travel\""), "{list}");
    assert_eq!(words(&inner(&h, "standards-width-clear-travel", "</button>")), "Reset driving lane", "{h}");
    assert!(!h.contains(none), "{h}");
}

#[test]
fn the_edit_form_shows_its_warnings_only_when_a_figure_is_looser() {
    let t = setup();
    t.vm.create("X");
    let id = t.vm.rows()[0].id.clone();
    let h = profiles(&t.vm);
    assert_eq!(count(&h, "standards-warnings"), 0, "{h}");
    let mut f = form(&t.vm, &id);
    f.lengths[0] = "2.5".into();
    assert!(t.vm.save(&id, &f));
    let h = profiles(&t.vm);
    assert!(h.contains("id=\"standards-warnings\""), "{h}");
    let warnings = inner(&h, "standards-warnings", "</div>");
    assert!(warnings.contains("Looser than the built-in standards"), "{warnings}");
    assert!(words(&warnings).contains("Emergency access lane width: 2.5 m is looser than the built-in 3.0 m."), "{warnings}");
}

#[test]
fn an_exported_profile_is_shown_to_copy_and_to_download() {
    let t = setup();
    t.vm.create("City of X");
    let id = t.vm.rows()[0].id.clone();
    assert!(t.vm.export(&id));
    let h = profiles(&t.vm);
    let file = inner(&h, "standards-export-file", "</div>");
    assert!(h.contains(r#"<label for="standards-exported" class="form-field__label">"#), "{h}");
    assert_eq!(words(&inner(&h, "standards-export-file", "</label>")), "Exported profile \"City of X\" (copy it, or download it)", "{file}");
    let textarea = tag(&h, "standards-exported");
    assert!(textarea.starts_with("<textarea") && textarea.contains("readonly"), "{textarea}");
    assert!(inner(&h, "standards-exported", "</textarea>").contains("schema_version"), "{file}");
    let link = tag(&h, "standards-download");
    assert!(link.starts_with("<a "), "{link}");
    assert!(link.contains(r#"download="city-of-x.json""#), "{link}");
    let href = &link[link.find("href=\"").expect("an href") + 6..];
    let href = &href[..href.find('"').unwrap()];
    assert!(href.starts_with("data:application/json;charset=utf-8,%7B"), "{href}");
    assert!(href.contains("%22schema_version%22"), "{href}");
    assert_eq!(words(&inner(&h, "standards-download", "</a>")), "Download file", "{file}");
    assert_eq!(words(&inner(&h, "standards-export-close", "</button>")), "Close", "{file}");
    t.vm.close_export();
    let h = profiles(&t.vm);
    assert_eq!(count(&h, "standards-export-file"), 0, "{h}");
}

#[test]
fn english_and_french_hold_the_same_messages() {
    assert_eq!(cityloom_util_text_model::word_testing::parity_problems(super::RESOURCES.en, super::RESOURCES.fr), Vec::<String>::new());
}

// ---- the figures of the street checks, grouped as the checks are (CLM-109) ----

use super::model::{Group, Measure};
use super::store::StandardsStore;

/// The section in `locale`, its lengths typed in `units`.
fn setup_in(locale: Locale, units: Units) -> T {
    let (ports, said, storage) = test_ports();
    let changes = Rc::new(Cell::new(0));
    let seen = changes.clone();
    let vm =
        StandardsVm::new(ports, cityloom_util_text_model::word_testing::i18n_for(locale), Rc::new(move || units), Rc::new(move || seen.set(seen.get() + 1)));
    T { vm, said, storage, changes, _restore: model::activate_for_test("", model::Standards::default()) }
}

/// Where a figure's field is in the form.
fn at(field: Field) -> usize {
    Field::FORM.iter().position(|&f| f == field).unwrap()
}

/// The figures profile `id` holds as kept.
fn kept(t: &T, id: &str) -> model::Standards {
    StandardsStore::new(t.storage.clone()).get(id).unwrap().standards
}

#[test]
fn the_form_holds_every_figure_and_saves_each_in_its_measure() {
    let t = setup();
    assert!(t.vm.create("X"));
    let id = t.vm.rows()[0].id.clone();
    let view = t.vm.form().unwrap();
    assert_eq!(view.lengths.iter().map(|l| l.field).collect::<Vec<_>>(), Field::FORM.to_vec());
    for l in &view.lengths {
        assert!(l.group.fields().contains(&l.field), "{:?} is shown in its group, not {:?}", l.field, l.group);
    }
    assert_eq!(view.lengths[at(Field::Ramp)].value, "1.20");
    assert_eq!(view.lengths[at(Field::TableSpeed)].value, "50");
    assert_eq!(view.lengths[at(Field::TreeSoilS)].value, "2.25");
    let mut f = form(&t.vm, &id);
    f.lengths[at(Field::Ramp)] = "2".into();
    f.lengths[at(Field::TableSpeed)] = "40".into();
    f.lengths[at(Field::TreeSoilS)] = "3".into();
    assert!(t.vm.save(&id, &f), "{:?}", t.vm.error());
    let st = kept(&t, &id);
    assert_eq!((st.figure(Field::Ramp), st.figure(Field::TableSpeed), st.figure(Field::TreeSoilS)), (Some(2_000), Some(40), Some(3_000_000)));
    let shown = t.vm.form().unwrap();
    assert_eq!(
        (
            shown.lengths[at(Field::Ramp)].value.as_str(),
            shown.lengths[at(Field::TableSpeed)].value.as_str(),
            shown.lengths[at(Field::TreeSoilS)].value.as_str()
        ),
        ("2.00", "40", "3.00")
    );
    // A length is read in the page's units.
    let feet = setup_in(Locale::En, Units::Feet);
    assert!(feet.vm.create("Y"));
    let id = feet.vm.rows()[0].id.clone();
    let mut f = form(&feet.vm, &id);
    f.lengths[at(Field::Ramp)] = "5".into();
    assert!(feet.vm.save(&id, &f), "{:?}", feet.vm.error());
    assert_eq!(kept(&feet, &id).figure(Field::Ramp), Some(1_524));
    assert_eq!(feet.vm.form().unwrap().lengths[at(Field::Ramp)].value, "5.00");
}

#[test]
fn an_out_of_range_new_figure_is_refused_with_its_range_and_nothing_is_kept() {
    let t = setup();
    assert!(t.vm.create("X"));
    let id = t.vm.rows()[0].id.clone();
    t.said.take();
    let before = kept(&t, &id);
    assert_eq!(form(&t.vm, &id).lengths.len(), Field::FORM.len());
    let mut f = form(&t.vm, &id);
    f.lengths[at(Field::TableMin)] = "2".into();
    assert!(!t.vm.save(&id, &f));
    let length = "Shortest raised table must be between 3.0 m and 12.0 m.";
    assert_eq!(t.vm.error().as_deref(), Some(length));
    let mut f = form(&t.vm, &id);
    f.lengths[at(Field::TableSpeed)] = "120".into();
    assert!(!t.vm.save(&id, &f));
    let speed = "Highest speed limit for a raised table must be between 25 and 100 km/h.";
    assert_eq!(t.vm.error().as_deref(), Some(speed));
    assert_eq!(t.said.take(), vec![length.to_string(), speed.to_string()]);
    assert_eq!(kept(&t, &id), before, "nothing is kept");
}

/// The groups of the edit form, each as its markup from `<fieldset` to `</fieldset>`.
fn groups(h: &str) -> Vec<String> {
    h.split("<fieldset").skip(1).map(|g| g[..g.find("</fieldset>").unwrap_or_else(|| panic!("an open group in {h}"))].to_string()).collect()
}

/// The words of a group's legend.
fn legend(group: &str) -> String {
    let from = group.find("<legend").unwrap_or_else(|| panic!("no legend in {group}"));
    words(&group[from..from + group[from..].find("</legend>").unwrap()])
}

/// The words of a figure's field, from its label to the next label.
fn field_words(h: &str, slug: &str) -> String {
    let at = h.find(&format!("for=\"standards-{slug}\"")).unwrap_or_else(|| panic!("no label for standards-{slug} in {h}"));
    let rest = &h[at..];
    let start = rest.find('>').unwrap() + 1;
    let end = rest[start..].find("<label").map_or(rest.len(), |e| start + e);
    words(&rest[start..end])
}

#[test]
fn the_edit_form_has_one_group_per_family_of_checks() {
    let t = setup();
    assert!(t.vm.create("City of X"));
    let h = profiles(&t.vm);
    let groups = groups(&h);
    assert_eq!(groups.len(), Group::ALL.len(), "{h}");
    for g in &groups {
        let open = &g[..g.find('>').unwrap()];
        assert!(open.contains(r#"class="standards-group""#), "{open}");
    }
    assert_eq!(
        groups.iter().map(|g| legend(g)).collect::<Vec<_>>(),
        ["Street", "Curbside", "Transit stops", "Traffic calming", "Trees and planting", "Transitions between zones", "Junctions", "Network"]
    );
    let inputs: [&[&str]; 8] = [
        &["access-lane", "speeds"],
        &["crossing-clearance", "door-buffer", "patio-walk"],
        &["stop-min", "boarding", "shelter-depth", "island-bike", "stop-junction-clear"],
        &[
            "ramp",
            "table-min",
            "plateau-min",
            "table-speed",
            "calming-stop-clear",
            "calming-junction-clear",
            "chicane-buildout",
            "chicane-gap",
            "chicane-speed",
            "filter-min",
        ],
        &["clear-path", "sightline", "bioswale-min", "tree-spacing-s", "tree-spacing-m", "tree-spacing-l", "tree-soil-s", "tree-soil-m", "tree-soil-l"],
        &["transition-speed"],
        &["crossing-stage", "refuge-island", "turn-speed", "raised-turn-speed", "corner-sidewalk", "walk-speed", "max-cycle", "signal-arms", "turbo-skew"],
        &["crossing-width", "block-length", "lane-step"],
    ];
    for (k, slugs) in inputs.iter().enumerate() {
        for slug in *slugs {
            let id = format!("id=\"standards-{slug}\"");
            assert_eq!(groups.iter().map(|g| count(g, &id)).collect::<Vec<_>>(), (0..8).map(|j| usize::from(j == k)).collect::<Vec<_>>(), "{slug}");
        }
    }
    for class in cityloom_util_text_model::catalogue::StreetClass::ALL {
        assert!(groups[0].contains(&format!("id=\"standards-target-{}\"", class.id())), "the targets are in the Street group: {}", groups[0]);
    }
    let ramp = field_words(&h, "ramp");
    assert!(ramp.contains("Ramp of a raised table (m)") && ramp.contains("Built-in: 1.2 m"), "{ramp}");
    let speed = field_words(&h, "table-speed");
    assert!(speed.contains("Highest speed limit for a raised table (km/h)") && speed.contains("Built-in: 50 km/h"), "{speed}");
    let soil = field_words(&h, "tree-soil-s");
    assert!(soil.contains("Soil area for a small tree (m²)") && soil.contains("Built-in: 2.25 m²"), "{soil}");
    for (slug, label, hint) in [
        ("crossing-stage", "Longest crossing in one go (m)", "Built-in: 15.0 m"),
        ("turn-speed", "Fastest turn beside a crossing (km/h)", "Built-in: 20 km/h"),
        ("walk-speed", "Walking speed across a street (m/s)", "Built-in: 1.0 m/s"),
        ("max-cycle", "Longest signal cycle (s)", "Built-in: 120 s"),
        ("signal-arms", "Most streets at a signal", "Built-in: 4"),
        ("turbo-skew", "Off-square angle a turbo roundabout warns of (°)", "Built-in: 10°"),
        ("crossing-width", "Widest pedestrian crossing (m)", "Built-in: 4.5 m"),
        ("block-length", "Longest block (m)", "Built-in: 250.0 m"),
        ("lane-step", "Most lanes gained or lost from one street to the next", "Built-in: 1"),
    ] {
        let said = field_words(&h, slug).replace('\u{a0}', " ");
        assert!(said.contains(label) && said.contains(hint), "{slug}: {said}");
    }
}

#[test]
fn the_junction_figures_are_typed_in_their_units_and_saved() {
    let t = setup();
    assert!(t.vm.create("X"));
    let id = t.vm.rows()[0].id.clone();
    let shown = |t: &T, field: Field| t.vm.form().unwrap().lengths[at(field)].value.clone();
    let before = [Field::WalkSpeed, Field::MaxCycle, Field::SignalArms, Field::TurboSkew].map(|f| shown(&t, f));
    assert_eq!(before, ["1.00", "120", "4", "10"]);
    let mut f = form(&t.vm, &id);
    for (field, typed) in [(Field::WalkSpeed, "0.8 m/s"), (Field::MaxCycle, "90"), (Field::SignalArms, "5"), (Field::TurboSkew, "8")] {
        f.lengths[at(field)] = typed.into();
    }
    assert!(t.vm.save(&id, &f), "{:?}", t.vm.error());
    let st = kept(&t, &id);
    assert_eq!([Field::WalkSpeed, Field::MaxCycle, Field::SignalArms, Field::TurboSkew].map(|f| st.figure(f)), [Some(800), Some(90), Some(5), Some(8)]);
    let mut f = form(&t.vm, &id);
    f.lengths[at(Field::MaxCycle)] = "90.5".into();
    assert!(!t.vm.save(&id, &f), "a whole number of seconds");
    assert_eq!(t.vm.error().as_deref(), Some("That is not a number."));
    let feet = setup_in(Locale::En, Units::Feet);
    assert!(feet.vm.create("Y"));
    let id = feet.vm.rows()[0].id.clone();
    let mut f = form(&feet.vm, &id);
    f.lengths[at(Field::WalkSpeed)] = "4 ft/s".into();
    assert!(feet.vm.save(&id, &f), "{:?}", feet.vm.error());
    assert_eq!(kept(&feet, &id).figure(Field::WalkSpeed), Some(1_219));
}

#[test]
fn a_figure_left_as_it_is_shown_in_feet_is_kept_to_the_millimetre() {
    let t = setup_in(Locale::En, Units::Feet);
    assert!(t.vm.create("X"));
    let id = t.vm.rows()[0].id.clone();
    let mut f = form(&t.vm, &id);
    f.lengths[at(Field::MaxCycle)] = "90".into();
    assert!(t.vm.save(&id, &f), "{:?}", t.vm.error());
    let st = kept(&t, &id);
    for field in Field::FORM.into_iter().filter(|f| *f != Field::MaxCycle) {
        assert_eq!(st.figure(field), field.builtin(), "{field:?}: its rounded feet are not a new figure");
    }
}

#[test]
fn a_limit_typed_as_the_refusal_words_it_is_accepted_in_both_units() {
    for (units, locale) in [Units::Metres, Units::Feet].into_iter().flat_map(|u| [(u, Locale::En), (u, Locale::FrCa)]) {
        let t = setup_in(locale, units);
        assert!(t.vm.create("X"));
        let id = t.vm.rows()[0].id.clone();
        for field in Field::FORM {
            let (lo, hi) = field.range().unwrap();
            for limit in [lo, hi] {
                let mut f = form(&t.vm, &id);
                f.lengths[at(field)] = match field.measure() {
                    Measure::Length | Measure::Pace => units.fine_in(limit as i32, locale),
                    Measure::Area => units.area_fixed_in(limit, if units == Units::Feet { 1 } else { 2 }, locale),
                    _ => limit.to_string(),
                };
                assert!(t.vm.save(&id, &f), "{field:?} {:?}: {:?}", f.lengths[at(field)], t.vm.error());
                let saved = kept(&t, &id).figure(field).unwrap();
                assert!((lo..=hi).contains(&saved), "{field:?} {units:?}: {saved}");
            }
        }
        let mut f = form(&t.vm, &id);
        f.lengths[at(Field::WalkSpeed)] = if units == Units::Feet { "1.6" } else { "0.5" }.into();
        assert!(t.vm.save(&id, &f));
        assert_eq!(kept(&t, &id).figure(Field::WalkSpeed), Some(500), "the limit itself, not 488 mm/s");
        let mut f = form(&t.vm, &id);
        for outside in if units == Units::Feet { ["1.5", "6.7"] } else { ["0.49", "2.01"] } {
            f.lengths[at(Field::WalkSpeed)] = outside.into();
            assert!(!t.vm.save(&id, &f), "{outside}: what is truly outside is still refused");
        }
    }
}

#[test]
fn the_groups_and_new_figures_are_worded_in_french() {
    let t = setup_in(Locale::FrCa, Units::Metres);
    assert!(t.vm.create("Ville de X"));
    let h = profiles(&t.vm);
    let legends: Vec<String> = groups(&h).iter().map(|g| legend(g)).collect();
    assert!(legends.iter().any(|l| l == "Apaisement de la circulation"), "{legends:?}");
    assert!(legends.iter().any(|l| l == "Arbres et plantations"), "{legends:?}");
    let ramp = field_words(&h, "ramp");
    assert!(ramp.contains("Rampe d’un plateau surélevé (m)"), "{ramp}");
    assert!(ramp.contains("De base\u{a0}: 1,2\u{a0}m"), "{ramp}");
    assert_eq!(legends.last().map(String::as_str), Some("Réseau"));
    for (slug, label, hint) in [
        ("crossing-stage", "Plus longue traversée d’un seul coup (m)", "De base\u{a0}: 15,0\u{a0}m"),
        ("walk-speed", "Vitesse de marche pour traverser une rue (m/s)", "De base\u{a0}: 1,0\u{a0}m/s"),
        ("max-cycle", "Cycle de feux le plus long (s)", "De base\u{a0}: 120\u{a0}s"),
        ("signal-arms", "Nombre maximal de rues à des feux", "De base\u{a0}: 4"),
        ("turbo-skew", "Écart à l’équerre signalé à un giratoire turbo (°)", "De base\u{a0}: 10°"),
        ("crossing-width", "Largeur maximale d’un passage pour piétons (m)", "De base\u{a0}: 4,5\u{a0}m"),
        ("block-length", "Longueur maximale d’un îlot (m)", "De base\u{a0}: 250,0\u{a0}m"),
        ("lane-step", "Nombre maximal de voies gagnées ou perdues d’une rue à la suivante", "De base\u{a0}: 1"),
    ] {
        let said = field_words(&h, slug);
        assert!(said.contains(label) && said.contains(hint), "{slug}: {said}");
    }
}

// ---- the profiles that come with CityLoom (CLM-112) ----

#[test]
fn a_profile_that_comes_with_cityloom_is_listed_apart_and_chosen_as_an_own_one() {
    use super::shipped::testing::QUEBEC_MTQ;
    let t = setup();
    assert!(t.vm.rows().is_empty(), "the browser's own list stays empty");
    let shipped = t.vm.shipped_rows();
    assert_eq!(shipped.iter().map(|r| (r.id, r.name.as_str(), r.in_force)).collect::<Vec<_>>(), [(QUEBEC_MTQ, "Québec (MTQ)", false)]);
    assert!(t.vm.select(Some(QUEBEC_MTQ)));
    assert!(t.vm.shipped_rows()[0].in_force);
    assert_eq!(t.vm.in_force().as_deref(), Some(QUEBEC_MTQ));
    assert_eq!(t.vm.in_force_text(), "The checks use the standard \"Québec (MTQ)\".");
    assert_eq!(t.said.take(), vec!["The checks now use the standard \"Québec (MTQ)\".".to_string()]);
    assert_eq!(model::kind_bounds(cityloom_util_text_model::catalogue::kind_index("parking").unwrap()).0, 2500);
    assert_eq!(t.changes.get(), 1);
}

#[test]
fn copying_a_profile_that_comes_with_cityloom_makes_an_own_one_and_opens_it_to_edit() {
    use super::shipped::{shipped, testing::QUEBEC_MTQ};
    let t = setup();
    assert!(t.vm.copy(QUEBEC_MTQ));
    let rows = t.vm.rows();
    assert_eq!(rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Québec (MTQ) (copy)"]);
    assert_eq!(t.vm.editing().as_deref(), Some(rows[0].id.as_str()));
    assert_eq!(kept(&t, &rows[0].id), shipped(QUEBEC_MTQ).unwrap().standards());
    assert_eq!(t.said.take(), vec!["Copied \"Québec (MTQ)\" as the profile \"Québec (MTQ) (copy)\".".to_string()]);
    assert_eq!(t.vm.in_force(), None, "the copy is not chosen");
    // A second copy takes the next free name.
    assert!(t.vm.copy(QUEBEC_MTQ));
    assert_eq!(t.vm.rows()[1].name, "Québec (MTQ) (copy 2)");
    // The shipped profile itself is never edited.
    t.vm.begin_edit(QUEBEC_MTQ);
    assert_ne!(t.vm.editing().as_deref(), Some(QUEBEC_MTQ));
}

#[test]
fn a_copy_is_named_in_the_pages_language() {
    let t = setup_in(Locale::FrCa, Units::Metres);
    assert!(t.vm.copy(super::shipped::testing::QUEBEC_MTQ));
    assert_eq!(t.vm.rows()[0].name, "Québec (MTQ) (copie)");
    assert_eq!(t.said.take(), vec!["Profil «\u{a0}Québec (MTQ)\u{a0}» copié dans le profil «\u{a0}Québec (MTQ) (copie)\u{a0}».".to_string()]);
}

#[test]
fn the_section_lists_the_shipped_profiles_with_copy_only_and_offers_them_in_the_menu() {
    let t = setup();
    let h = profiles(&t.vm);
    let list = inner(&h, "standards-shipped", "</ul>");
    assert!(list.contains("Québec (MTQ)") && list.contains("Comes with CityLoom"), "{list}");
    assert!(tag(&h, "standards-copy-qc-mtq").contains(r#"aria-label="Copy Québec (MTQ)""#), "{h}");
    for id in ["standards-edit-qc-mtq", "standards-export-qc-mtq", "standards-remove-qc-mtq"] {
        assert!(!h.contains(id), "{id}: a shipped profile is only copied");
    }
    assert!(h.contains(r#"<option value="qc-mtq">Québec (MTQ)</option>"#) || h.contains(r#"<option value="qc-mtq" "#), "{h}");
    assert!(words(&inner(&h, "standards-shipped-label", "</h4>")).contains("Profiles that come with CityLoom"), "{h}");
}

#[test]
fn under_a_shipped_profile_a_widths_note_names_where_its_narrowest_was_checked() {
    use cityloom_util_text_model::catalogue::kind_index;
    let t = setup();
    assert!(t.vm.select(Some(super::shipped::testing::QUEBEC_MTQ)));
    let note = |locale, kind: &str| {
        let i18n = cityloom_util_text_model::word_testing::i18n_for(locale);
        let said = model::note_width(kind_index(kind).unwrap()).unwrap();
        let text = cityloom_util_text_model::said::say_now(&i18n, Units::Metres, &said);
        assert!(i18n.missing().is_empty(), "{:?}", i18n.missing());
        text
    };
    let ch5 = "Conception routière, Tome I, chapitre 5, Profils en travers (2019-06-15)";
    assert_eq!(
        note(Locale::En, "parking"),
        format!("Standard Québec (MTQ): 2.5 m to 3.0 m (built-in 2.1 m to 3.0 m); narrowest from {ch5}, § 5.4.3, checked on December 21, 2026")
    );
    assert!(
        note(Locale::FrCa, "bike").ends_with("chapitre 15, Voies cyclables (2026-06-15), § 15.4.2.2, vérifiée le 21 décembre 2026"),
        "{}",
        note(Locale::FrCa, "bike")
    );
    // An own profile's widths name no document.
    t.vm.create("Own");
    let id = t.vm.rows()[0].id.clone();
    t.vm.set_widths(&id, "parking", "2.5", "3");
    t.vm.select(Some(&id));
    assert_eq!(note(Locale::En, "parking"), "Standard Own: 2.5 m to 3.0 m (built-in 2.1 m to 3.0 m)");
}

#[test]
fn a_copy_of_a_long_name_is_cut_so_that_its_suffix_fits() {
    let t = setup();
    let long = "x".repeat(model::MAX_NAME);
    assert!(t.vm.create(&long));
    let id = t.vm.rows()[0].id.clone();
    assert!(t.vm.copy(&id), "{:?}", t.vm.error());
    let copy = t.vm.rows()[1].name.clone();
    assert!(copy.ends_with(" (copy)") && copy.chars().count() == model::MAX_NAME, "{copy}");
    assert!(t.vm.copy(&id));
    assert!(t.vm.rows()[2].name.ends_with(" (copy 2)"), "{}", t.vm.rows()[2].name);
}

#[test]
fn a_copy_asks_once_for_the_focus_to_go_to_its_form() {
    let t = setup();
    assert!(!t.vm.take_form_focus());
    assert!(t.vm.copy(super::shipped::testing::QUEBEC_MTQ));
    assert!(t.vm.take_form_focus(), "the form the copy opened takes the focus");
    assert!(!t.vm.take_form_focus(), "once");
}

mod per_project_in_force {
    use std::rc::Rc;

    use crate::standards::model::{self, Standards};
    use crate::standards::per_project::{KEY, Kept, OwnCopy, keep};
    use crate::standards::store::{StandardsStore, activate};
    use cityloom_util_ports_model::ports::{MemoryStorage, Storage};
    use cityloom_util_ports_model::scoped::ScopedStorage;
    use cityloom_util_text_model::said::Arg;

    fn own(uid: &str, access: i32) -> Kept {
        let mut standards = Standards::default();
        standards.access_lane_mm = access;
        Kept::Own(Box::new(OwnCopy { uid: uid.into(), name: format!("Own {access}"), standards, source: None }))
    }

    /// The root storage with the browser's own profile `s1` (access 3500) chosen.
    fn browser() -> Rc<dyn Storage> {
        let root: Rc<dyn Storage> = Rc::new(MemoryStorage::default());
        let store = StandardsStore::new(root.clone());
        let id = store.create("Browser's").unwrap();
        let mut s = Standards::default();
        s.access_lane_mm = 3500;
        store.update(&id, s).unwrap();
        store.select(Some(&id)).unwrap();
        root
    }

    fn scoped(root: &Rc<dyn Storage>, project: &str) -> Rc<dyn Storage> {
        Rc::new(ScopedStorage::new(root.clone(), project))
    }

    #[test]
    fn a_project_profile_wins_over_the_browser() {
        let _r = model::activate_for_test("", Standards::default());
        let root = browser();
        let p1 = scoped(&root, "p1");
        keep(&*p1, &Kept::Shipped("qc-mtq".into())).unwrap();
        activate(p1);
        assert_eq!(model::active_name(), Some(Arg::Msg("standards-profile-qc-mtq")));
        assert_eq!(model::standards(), crate::standards::shipped::shipped("qc-mtq").unwrap().standards());
    }

    #[test]
    fn two_projects_keep_two_profiles() {
        let _r = model::activate_for_test("", Standards::default());
        let root = browser();
        let (p1, p2) = (scoped(&root, "p1"), scoped(&root, "p2"));
        keep(&*p1, &Kept::Builtin).unwrap();
        keep(&*p2, &own("u2", 4000)).unwrap();
        activate(p1);
        assert_eq!((model::access_lane_mm(), model::active_name()), (model::ACCESS_LANE_MM, None));
        activate(p2);
        assert_eq!((model::access_lane_mm(), model::active_name()), (4000, Some(Arg::Text("Own 4000".into()))));
    }

    #[test]
    fn a_legacy_project_follows_the_browser() {
        let _r = model::activate_for_test("", Standards::default());
        let root = browser();
        activate(scoped(&root, "p3"));
        assert_eq!(model::access_lane_mm(), 3500);
    }

    #[test]
    fn an_unreadable_document_is_the_builtin_figures() {
        let _r = model::activate_for_test("", Standards::default());
        let root = browser();
        let p4 = scoped(&root, "p4");
        p4.remember(KEY, "{damaged");
        activate(p4);
        assert_eq!((model::access_lane_mm(), model::active_name()), (model::ACCESS_LANE_MM, None));
    }

    #[test]
    fn a_change_to_the_library_keeps_the_projects_profile_in_force() {
        let _r = model::activate_for_test("", Standards::default());
        let root = browser();
        let p1 = scoped(&root, "p1");
        keep(&*p1, &Kept::Builtin).unwrap();
        activate(p1.clone());
        StandardsStore::new(p1).create("Another").unwrap();
        assert_eq!((model::access_lane_mm(), model::active_name()), (model::ACCESS_LANE_MM, None));
    }
}

/// The Profiles section on a page opened in a project (CLM-113): a choice is the project's, not the browser's.
mod project_choice {
    use std::rc::Rc;

    use crate::standards::model::{self, Standards};
    use crate::standards::per_project::{Kept, OwnCopy, Read, keep, read};
    use crate::standards::store::StandardsStore;
    use crate::standards::vm::StandardsVm;
    use cityloom_util_ports_model::ports::{MemoryStorage, RecordingAnnouncer, Storage, test_ports};
    use cityloom_util_ports_model::scoped::ScopedStorage;
    use cityloom_util_text_model::i18n::Locale;
    use cityloom_util_text_model::units::Units;

    struct P {
        vm: Rc<StandardsVm>,
        said: Rc<RecordingAnnouncer>,
    }

    /// The section on a page of project `id` over the browser `root`; copies of shared designs are the ids `s-…`.
    fn open(root: &Rc<dyn Storage>, id: &str, read_only: bool) -> P {
        let (mut ports, said, _) = test_ports();
        let scoped = ScopedStorage::new(root.clone(), id);
        ports.storage = Rc::new(if read_only { scoped.only_to_read() } else { scoped });
        let owned: Rc<dyn Fn(&str) -> bool> = Rc::new(|p: &str| !p.starts_with("s-"));
        let vm = StandardsVm::new_in(
            ports,
            root.clone(),
            owned,
            cityloom_util_text_model::word_testing::i18n_for(Locale::En),
            Rc::new(|| Units::Metres),
            Rc::new(|| {}),
        );
        P { vm, said }
    }

    fn root() -> Rc<dyn Storage> {
        Rc::new(MemoryStorage::default())
    }

    fn in_project(root: &Rc<dyn Storage>, id: &str) -> Read {
        read(&ScopedStorage::new(root.clone(), id))
    }

    fn own_of(root: &Rc<dyn Storage>, id: &str) -> OwnCopy {
        match in_project(root, id) {
            Read::Kept(Kept::Own(copy)) => *copy,
            other => panic!("{id} keeps {other:?}"),
        }
    }

    fn foreign(root: &Rc<dyn Storage>, project: &str, name: &str) {
        let copy = OwnCopy { uid: "u3".into(), name: name.into(), standards: Standards::default(), source: Some("other:s1".into()) };
        keep(&ScopedStorage::new(root.clone(), project), &Kept::Own(Box::new(copy))).unwrap();
    }

    #[test]
    fn choosing_writes_the_project_not_the_browser() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        let p1 = open(&root, "p1", false);
        assert!(p1.vm.select(Some("qc-mtq")));
        assert_eq!(in_project(&root, "p1"), Read::Kept(Kept::Shipped("qc-mtq".into())));
        assert_eq!(in_project(&root, "p2"), Read::Legacy, "another project is left as it was");
        assert_eq!(StandardsStore::new(root.clone()).active_id(), None, "the browser's choice is left as it was");
        assert_eq!(p1.vm.in_force().as_deref(), Some("qc-mtq"));
        assert_eq!(model::active_name(), Some(cityloom_util_text_model::said::Arg::Msg("standards-profile-qc-mtq")));
        assert!(p1.said.take().last().is_some_and(|s| s.contains("Québec")));
    }

    #[test]
    fn choosing_builtin_is_a_choice() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        let p1 = open(&root, "p1", false);
        assert!(p1.vm.legacy());
        assert!(p1.vm.select(None));
        assert_eq!(in_project(&root, "p1"), Read::Kept(Kept::Builtin));
        assert!(!p1.vm.legacy());
        assert_eq!(p1.vm.in_force(), None);
    }

    #[test]
    fn choosing_an_own_profile_keeps_a_copy_of_it_with_the_project() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        let p1 = open(&root, "p1", false);
        assert!(p1.vm.create("Mine"));
        assert!(p1.vm.select(Some("s1")));
        let copy = own_of(&root, "p1");
        assert_eq!((copy.name.as_str(), copy.source.clone()), ("Mine", StandardsStore::new(root.clone()).source_of("s1")));
        assert!(!copy.uid.is_empty());
        assert_eq!(p1.vm.in_force().as_deref(), Some("s1"));
        assert!(p1.vm.rows()[0].in_force);
    }

    #[test]
    fn an_edit_reaches_the_projects_using_the_profile() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        let (p1, p2) = (open(&root, "p1", false), open(&root, "p2", false));
        assert!(p1.vm.create("Mine"));
        assert!(p1.vm.select(Some("s1")) && p2.vm.select(Some("s1")));
        assert!(p1.vm.set_widths("s1", "travel", "3.2", "4.0"));
        for p in ["p1", "p2"] {
            assert_eq!(own_of(&root, p).standards.kind_widths.get("travel").map(|r| r.min_mm), Some(3200), "{p}");
        }
        let mut form = super::form(&p1.vm, "s1");
        form.name = "Ours".into();
        assert!(p1.vm.save("s1", &form));
        assert_eq!(own_of(&root, "p2").name, "Ours", "a rename reaches it too");
        assert_eq!(model::kind_bounds(cityloom_util_text_model::catalogue::kind_index("travel").unwrap()).0, 3200, "and the page's figures follow");
    }

    #[test]
    fn an_edit_says_which_projects_it_could_not_reach() {
        let _r = model::activate_for_test("", Standards::default());
        let memory = Rc::new(MemoryStorage::default());
        let root: Rc<dyn Storage> = memory.clone();
        let (p1, p2) = (open(&root, "p1", false), open(&root, "p2", false));
        assert!(p1.vm.create("Mine"));
        assert!(p1.vm.select(Some("s1")) && p2.vm.select(Some("s1")));
        p1.said.take();
        memory.refuse(&format!("{}@p2", crate::standards::per_project::KEY));
        assert!(p1.vm.set_widths("s1", "travel", "3.2", "4.0"), "the profile itself is saved");
        let said = p1.said.take();
        // one message: the page's live region keeps only the last one said
        assert!(said.iter().any(|s| s.contains("Set the widths") && s.contains("1 project using it could not be updated")), "{said:?}");
        assert!(p1.vm.error().is_some_and(|e| e.contains("1 project using it could not be updated")), "shown, not only said");
    }

    #[test]
    fn an_edit_reaches_the_first_projects_copy() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        let first = open(&root, cityloom_util_ports_model::project_id::FIRST, false);
        assert!(first.vm.create("Mine"));
        assert!(first.vm.select(Some("s1")));
        assert!(root.recall(&format!("{}@first", crate::standards::per_project::KEY)).is_some());
        assert!(first.vm.clear_widths("s1", "travel") && first.vm.set_widths("s1", "travel", "3.2", "4.0"));
        assert_eq!(own_of(&root, cityloom_util_ports_model::project_id::FIRST).standards.kind_widths.get("travel").map(|r| r.min_mm), Some(3200));
    }

    #[test]
    fn an_edit_never_reaches_a_copy_from_another_browser() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        let p1 = open(&root, "p1", false);
        assert!(p1.vm.create("Mine"));
        assert!(p1.vm.select(Some("s1")));
        foreign(&root, "p3", "Mine");
        let before = own_of(&root, "p3");
        assert!(p1.vm.set_widths("s1", "travel", "3.2", "4.0"));
        assert_eq!(own_of(&root, "p3"), before);
    }

    #[test]
    fn an_edit_skips_the_copies_of_shared_designs() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        let p1 = open(&root, "p1", false);
        assert!(p1.vm.create("Mine"));
        assert!(p1.vm.select(Some("s1")));
        let copy = own_of(&root, "p1");
        keep(&ScopedStorage::new(root.clone(), "s-abc"), &Kept::Own(Box::new(copy.clone()))).unwrap();
        assert!(p1.vm.set_widths("s1", "travel", "3.2", "4.0"));
        assert_eq!(own_of(&root, "s-abc"), copy, "a shared design stays as it was shared");
    }

    #[test]
    fn a_foreign_copy_is_offered_and_can_be_kept() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        foreign(&root, "p3", "Theirs");
        let p3 = open(&root, "p3", false);
        assert!(p3.vm.create("Theirs"), "a name the kept copy will not take");
        assert_eq!(p3.vm.foreign().as_deref(), Some("Theirs"));
        assert_eq!(p3.vm.in_force(), None);
        assert_eq!(model::active_name(), Some(cityloom_util_text_model::said::Arg::Text("Theirs".into())), "the project's copy is in force all the same");
        assert!(p3.vm.keep_foreign());
        let store = StandardsStore::new(root.clone());
        let kept = store.list().into_iter().find(|p| p.name == "Theirs (copy)").expect("added to the profiles");
        let copy = own_of(&root, "p3");
        assert_eq!((copy.uid.as_str(), copy.source.clone()), ("u3", store.source_of(&kept.id)), "the same profile, now this browser's");
        assert_eq!(p3.vm.foreign(), None);
        assert_eq!(p3.vm.in_force(), Some(kept.id));
        assert!(p3.said.take().last().is_some_and(|s| s.contains("Theirs (copy)")));
    }

    #[test]
    fn a_read_only_page_cannot_choose() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        foreign(&root, "p3", "Theirs");
        let p3 = open(&root, "p3", true);
        let before = in_project(&root, "p3");
        assert!(!p3.vm.select(Some("qc-mtq")));
        assert!(!p3.vm.select(None));
        assert!(!p3.vm.keep_foreign());
        assert_eq!(in_project(&root, "p3"), before);
        assert!(StandardsStore::new(root.clone()).list().is_empty());
        assert!(p3.vm.read_only());
        assert!(p3.vm.error().is_some());
    }

    #[test]
    fn deleting_an_own_profile_leaves_the_copies() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        let p1 = open(&root, "p1", false);
        assert!(p1.vm.create("Mine"));
        assert!(p1.vm.select(Some("s1")));
        assert!(p1.vm.remove("s1"));
        assert_eq!(own_of(&root, "p1").name, "Mine");
        assert_eq!(model::active_name(), Some(cityloom_util_text_model::said::Arg::Text("Mine".into())), "still in force");
        assert_eq!(p1.vm.foreign().as_deref(), Some("Mine"), "offered to keep again");
    }

    fn drawn(vm: &Rc<StandardsVm>) -> String {
        super::profiles(vm)
    }

    #[test]
    fn a_legacy_project_says_so() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        let p1 = open(&root, "p1", false);
        let h = drawn(&p1.vm);
        assert!(h.contains(r#"id="standards-legacy""#) && h.contains("no profile of its own yet") && h.contains("Choosing one"), "{h}");
        assert!(p1.vm.select(None));
        assert!(!drawn(&p1.vm).contains("standards-legacy"));
    }

    /// A root that gives random numbers, as a browser does.
    fn random_root() -> Rc<dyn Storage> {
        let m = MemoryStorage::default();
        m.with_randomness(true);
        Rc::new(m)
    }

    #[test]
    fn choosing_an_own_profile_again_keeps_its_identity() {
        let _r = model::activate_for_test("", Standards::default());
        let root = random_root();
        let p1 = open(&root, "p1", false);
        assert!(p1.vm.create("Mine"));
        let id = StandardsStore::new(root.clone()).list()[0].id.clone();
        assert!(p1.vm.select(Some(&id)));
        let first = own_of(&root, "p1").uid;
        assert!(p1.vm.select(None));
        assert!(p1.vm.select(Some(&id)));
        assert_eq!(own_of(&root, "p1").uid, first, "the same profile, the same copy");
    }

    #[test]
    fn keeping_a_legacy_projects_profile_keeps_the_tag_its_milestones_hold() {
        let _r = model::activate_for_test("", Standards::default());
        let root = random_root();
        let store = StandardsStore::new(root.clone());
        let id = store.create("Mine").unwrap();
        assert!(store.select(Some(&id)).is_ok());
        let scoped: Rc<dyn Storage> = Rc::new(ScopedStorage::new(root.clone(), "p1"));
        let before = crate::standards::per_project::in_force_tag(&scoped);
        assert!(open(&root, "p1", false).vm.keep_current());
        assert_eq!(crate::standards::per_project::in_force_tag(&scoped), before);
    }

    #[test]
    fn a_foreign_profile_added_and_chosen_again_keeps_its_identity() {
        let _r = model::activate_for_test("", Standards::default());
        let root = random_root();
        foreign(&root, "p1", "City of Y");
        let p1 = open(&root, "p1", false);
        assert!(p1.vm.keep_foreign());
        let id = StandardsStore::new(root.clone()).list()[0].id.clone();
        assert!(p1.vm.select(None));
        assert!(p1.vm.select(Some(&id)));
        assert_eq!(own_of(&root, "p1").uid, "u3", "the profile's identity, wherever it is chosen");
    }

    #[test]
    fn keeping_a_legacy_profile_from_a_library_with_no_browser_id_keeps_the_tag() {
        let _r = model::activate_for_test("", Standards::default());
        let root = random_root();
        let library = r#"{"version":2,"active":"s1","next_id":2,"profiles":[{"id":"s1","name":"Mine","standards":{}}]}"#;
        assert!(root.remember("cityloom-standards", library));
        let scoped: Rc<dyn Storage> = Rc::new(ScopedStorage::new(root.clone(), "p1"));
        let before = crate::standards::per_project::in_force_tag(&scoped);
        assert!(open(&root, "p1", false).vm.keep_current());
        assert_eq!(crate::standards::per_project::in_force_tag(&scoped), before);
    }

    #[test]
    fn a_copys_uid_is_a_fixed_hash_of_its_source() {
        assert_ne!(crate::standards::per_project::uid_of("b:s1"), crate::standards::per_project::uid_of("c:s1"));
        assert_eq!(crate::standards::per_project::uid_of(""), "cbf29ce484222325", "FNV-1a's offset: a milestone's tag must never move");
    }

    #[test]
    fn choosing_another_profile_adds_the_projects_foreign_copy_first() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        foreign(&root, "p1", "City of Y");
        let p1 = open(&root, "p1", false);
        assert!(p1.vm.select(None));
        let names: Vec<String> = StandardsStore::new(root.clone()).list().into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["City of Y"], "its figures are not lost");
        assert_eq!(in_project(&root, "p1"), Read::Kept(Kept::Builtin));
        let said = p1.said.take();
        assert!(said.iter().any(|s| s.contains("Added the profile \"City of Y\"") && s.contains("built-in standards")), "one message: {said:?}");
    }

    #[test]
    fn the_same_foreign_copy_in_two_projects_is_added_once() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        foreign(&root, "p1", "City of Y");
        foreign(&root, "p2", "City of Y");
        assert!(open(&root, "p1", false).vm.select(None));
        let p2 = open(&root, "p2", false);
        p2.said.take();
        assert!(p2.vm.select(None));
        let names: Vec<String> = StandardsStore::new(root.clone()).list().into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["City of Y"], "the profile it already has, not a second copy");
        assert!(p2.said.take().iter().all(|s| !s.contains("Added the profile")), "nothing was added");
    }

    #[test]
    fn add_to_my_profiles_on_a_copy_already_added_says_nothing_was_added() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        foreign(&root, "p1", "City of Y");
        foreign(&root, "p2", "City of Y");
        assert!(open(&root, "p1", false).vm.keep_foreign());
        let p2 = open(&root, "p2", false);
        p2.said.take();
        assert!(p2.vm.keep_foreign());
        assert_eq!(StandardsStore::new(root.clone()).list().len(), 1);
        let said = p2.said.take();
        assert!(said.iter().all(|s| !s.contains("Added the profile")) && said.iter().any(|s| s.contains("City of Y")), "{said:?}");
    }

    #[test]
    fn a_foreign_copy_with_other_figures_is_added_beside_the_one_already_there() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        foreign(&root, "p1", "City of Y");
        assert!(open(&root, "p1", false).vm.select(None));
        let mut changed = Standards::default();
        changed.access_lane_mm += 100;
        let copy = OwnCopy { uid: "u3".into(), name: "City of Y".into(), standards: changed, source: Some("other:s1".into()) };
        keep(&ScopedStorage::new(root.clone(), "p2"), &Kept::Own(Box::new(copy))).unwrap();
        assert!(open(&root, "p2", false).vm.select(None));
        assert_eq!(StandardsStore::new(root.clone()).list().len(), 2, "its own figures are kept too");
    }

    #[test]
    fn a_foreign_copy_that_cannot_be_added_refuses_the_choice() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        let store = StandardsStore::new(root.clone());
        for n in 0..crate::standards::store::MAX_PROFILES {
            store.create(&format!("P{n}")).unwrap();
        }
        foreign(&root, "p1", "City of Y");
        let p1 = open(&root, "p1", false);
        assert!(!p1.vm.select(None));
        assert!(matches!(in_project(&root, "p1"), Read::Kept(Kept::Own(_))), "the project keeps its copy");
        assert_eq!(p1.vm.menu_value(), crate::standards::vm::FOREIGN, "the menu goes back to what is in force");
    }

    #[test]
    fn a_choice_of_no_such_profile_adds_nothing() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        foreign(&root, "p1", "City of Y");
        assert!(!open(&root, "p1", false).vm.select(Some("s9")));
        assert!(StandardsStore::new(root.clone()).list().is_empty());
    }

    #[test]
    fn a_legacy_project_keeps_the_profile_it_shows() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        assert!(StandardsStore::new(root.clone()).select(Some("qc-mtq")).is_ok());
        let p1 = open(&root, "p1", false);
        assert!(drawn(&p1.vm).contains(r#"id="standards-keep-current""#));
        let read_only = open(&root, "p1", true);
        let h = drawn(&read_only.vm);
        assert!(h.contains("no profile of its own yet") && !h.contains("Choosing one"), "no invitation it cannot keep: {h}");
        assert!(!read_only.vm.keep_current(), "a read-only page cannot");
        assert!(p1.vm.keep_current());
        assert!(!p1.vm.legacy());
        assert!(!drawn(&p1.vm).contains("standards-keep-current"));
    }

    #[test]
    fn the_menu_offers_a_foreign_copy_and_keeping_it() {
        let _r = model::activate_for_test("", Standards::default());
        let root = root();
        foreign(&root, "p3", "Theirs");
        let h = drawn(&open(&root, "p3", false).vm);
        assert!(h.contains("Theirs (kept with this project)"), "{h}");
        assert!(h.contains(r#"id="standards-keep-foreign""#) && h.contains("Add to my profiles"), "{h}");
        let read_only = drawn(&open(&root, "p3", true).vm);
        assert!(read_only.contains("disabled") && !read_only.contains("standards-keep-foreign"), "{read_only}");
    }
}
