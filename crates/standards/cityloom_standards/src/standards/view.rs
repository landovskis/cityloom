//! The Profiles section: it binds to `StandardsVm` and decides nothing.

use std::rc::Rc;

use design_system_cityloom::{
    Confirm, ConfirmActions, EmptyState, Fold, FormField, Notice, NoticeTone, Record, RecordList, Select, StatusTag, StatusTone, TextInput,
};
use leptos::prelude::*;

use crate::standards::model::{Field, Group, Measure};
use crate::standards::text::{figure_label, say};
use crate::standards::vm::{FOREIGN, Form, FormView, Row, ShippedRow, StandardsVm};
use cityloom_util_text_model::catalogue::kind_key;
use cityloom_util_text_model::i18n::Args;

type Vm = StoredValue<Rc<StandardsVm>, LocalStorage>;

fn word(vm: Vm, key: &str) -> String {
    vm.with_value(|v| v.word(key))
}

fn words(vm: Vm, key: &'static str) -> Signal<String> {
    Signal::derive(move || word(vm, key))
}

fn named(vm: Vm, key: &str, name: &str) -> String {
    vm.with_value(|v| v.named(key, name))
}

/// A file as a `data:` address that a link can download, the text written as percent escapes.
pub fn data_address(text: &str) -> String {
    let mut out = String::from("data:application/json;charset=utf-8,");
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A name for the downloaded file: letters and digits of the profile's name, else `standards`.
pub fn file_name(name: &str) -> String {
    let slug: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let slug = slug.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    format!("{}.json", if slug.is_empty() { "standards" } else { &slug })
}

/// The question asked in a row before its profile is removed. It takes the focus on its safe answer as it opens (effects do
/// not run on the host); `Profiles` gives the focus back.
fn remove_question(vm: Vm, id: String, name: String) -> impl IntoView {
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| focus("#standards-remove-no"));
    view! {
        <Confirm labelled_by="standards-remove-question" on_escape=Callback::new(move |_| vm.with_value(|v| v.cancel_remove()))>
            <p id="standards-remove-question">{move || named(vm, "standards-remove-ask", &name)}</p>
            <ConfirmActions>
                <button type="button" class="btn btn--outline" id="standards-remove-no" on:click=move |_| vm.with_value(|v| v.cancel_remove())>
                    {move || word(vm, "standards-cancel")}
                </button>
                <button type="button" class="btn btn--danger" id="standards-remove-yes" on:click=move |_| {
                    vm.with_value(|v| v.remove(&id));
                }>{move || word(vm, "standards-remove-confirm")}</button>
            </ConfirmActions>
        </Confirm>
    }
}

/// Moves focus to the element `selector` picks, if the page has it.
#[cfg(target_arch = "wasm32")]
fn focus(selector: &str) {
    use wasm_bindgen::JsCast;
    if let Some(el) = document().query_selector(selector).ok().flatten().and_then(|e| e.dyn_into::<leptos::web_sys::HtmlElement>().ok()) {
        let _ = el.focus();
    }
}

fn list_row(vm: Vm, row: Row) -> impl IntoView {
    let (id, name) = (row.id.clone(), row.name.clone());
    let (edit_id, export_id, remove_id, ask_id) = (id.clone(), id.clone(), id.clone(), id.clone());
    let (n1, n2, n3) = (name.clone(), name.clone(), name.clone());
    let asking = {
        let id = id.clone();
        move || vm.with_value(|v| v.removing()).as_deref() == Some(id.as_str())
    };
    // The question is drawn again each time it is asked.
    let (question, id_asked) = (StoredValue::new(name.clone()), StoredValue::new(remove_id));
    let in_force = move || row.in_force.then(|| view! { <StatusTag tone=StatusTone::Accent>{move || word(vm, "standards-in-force-label")}</StatusTag> });
    let actions = move || {
        view! {
                <button type="button" class="btn btn--outline" id=format!("standards-edit-{id}") aria-label=move || named(vm, "standards-edit-named", &n1)
                    on:click=move |_| vm.with_value(|v| v.begin_edit(&edit_id))>
                    {move || word(vm, "standards-edit")}
                </button>
                <button type="button" class="btn btn--outline" id=format!("standards-export-{id}") aria-label=move || named(vm, "standards-export-named", &n2)
                    on:click=move |_| { vm.with_value(|v| v.export(&export_id)); }>
                    {move || word(vm, "standards-export")}
                </button>
                <button type="button" class="btn btn--outline" id=format!("standards-remove-{id}") aria-label=move || named(vm, "standards-remove-named", &n3)
                    on:click=move |_| vm.with_value(|v| v.ask_remove(&ask_id))>
                    {move || word(vm, "standards-remove")}
                </button>
        }
    };
    view! {
        <Record title=name aside=in_force actions=actions>
            <Show when=asking>
                {remove_question(vm, id_asked.get_value(), question.get_value())}
            </Show>
        </Record>
    }
}

/// A profile that comes with CityLoom: it is chosen in the menu and copied, never edited, exported or removed here.
fn shipped_row(vm: Vm, row: ShippedRow) -> impl IntoView {
    let (id, name) = (row.id, row.name);
    let of_name = name.clone();
    let tags = move || {
        view! {
            <StatusTag>{move || word(vm, "standards-shipped-badge")}</StatusTag>
            {row.in_force.then(|| view! { <StatusTag tone=StatusTone::Accent>{move || word(vm, "standards-in-force-label")}</StatusTag> })}
        }
    };
    let actions = move || {
        view! {
            <button type="button" class="btn btn--outline" id=format!("standards-copy-{id}") aria-label=move || named(vm, "standards-copy-named", &of_name)
                on:click=move |_| { vm.with_value(|v| v.copy(id)); }>
                {move || word(vm, "standards-copy")}
            </button>
        }
    };
    view! { <Record title=name aside=tags actions=actions/> }
}

fn edit_form(vm: Vm, f: FormView) -> impl IntoView {
    // A copy opens the form unasked: the focus goes to its name, so a screen reader is where the copy is (effects do not
    // run on the host).
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| {
        if untrack(|| vm.with_value(|v| v.take_form_focus())) {
            focus("#standards-rename");
        }
    });
    let id = f.id.clone();
    let name_ref = NodeRef::<leptos::html::Input>::new();
    let length_refs: Vec<NodeRef<leptos::html::Input>> = f.lengths.iter().map(|_| NodeRef::new()).collect();
    let speeds_ref = NodeRef::<leptos::html::Input>::new();
    let target_refs: Vec<NodeRef<leptos::html::Input>> = f.targets.iter().map(|_| NodeRef::new()).collect();
    let (kind_ref, min_ref, max_ref) = (NodeRef::<leptos::html::Select>::new(), NodeRef::<leptos::html::Input>::new(), NodeRef::<leptos::html::Input>::new());
    let value = |r: &NodeRef<leptos::html::Input>| r.get().map(|i| i.value()).unwrap_or_default();
    let (save_id, width_id) = (id.clone(), id.clone());
    let (length_refs2, target_refs2) = (length_refs.clone(), target_refs.clone());
    let on_save = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let form = Form {
            name: value(&name_ref),
            lengths: length_refs2.iter().map(value).collect(),
            speeds: value(&speeds_ref),
            targets: target_refs2.iter().map(value).collect(),
        };
        vm.with_value(|v| v.save(&save_id, &form));
    };
    let editing_name = f.name.clone();
    // Each figure's field, in the group of the form it is shown in.
    let mut by_group: Vec<Vec<AnyView>> = Group::ALL.iter().map(|_| Vec::new()).collect();
    for (l, r) in f.lengths.iter().zip(&length_refs) {
        let (field, hint, shown, r) = (l.field, l.builtin.clone(), l.value.clone(), *r);
        let input_id = format!("standards-{}", slug(field));
        let label = Signal::derive(move || vm.with_value(|v| figure_label(&v.i18n(), v.units(), field)));
        let hint = Signal::derive(move || vm.with_value(|v| say(&v.i18n(), v.units(), &hint)));
        let inputmode = if matches!(field.measure(), Measure::Length | Measure::Area | Measure::Pace) { "decimal" } else { "numeric" };
        let k = Group::ALL.iter().position(|&g| g == l.group).unwrap_or(0);
        by_group[k].push(
            view! {
                <FormField id=input_id label=label hint=hint>
                    // A property, not an attribute: the form is rebuilt in place on a save, and shows the figure as kept.
                    <TextInput {..} node_ref=r inputmode=inputmode prop:value=shown.clone()/>
                </FormField>
            }
            .into_any(),
        );
    }
    let targets = f
        .targets
        .iter()
        .zip(&target_refs)
        .map(|(t, r)| {
            let (class, class_key, shown, r) = (t.class, t.class_key, t.value.clone(), *r);
            let input_id = format!("standards-target-{class}");
            let label = Signal::derive(move || {
                vm.with_value(|v| {
                    let class = v.word(class_key);
                    v.i18n().tr("standards-target-label", &Args::new().str("class", class))
                })
            });
            view! {
                <FormField id=input_id label=label>
                    <TextInput {..} node_ref=r inputmode="numeric" value=shown.clone()/>
                </FormField>
            }
        })
        .collect_view();
    let widths = f
        .widths
        .iter()
        .map(|w| {
            let (kind, said, clear_id) = (w.kind, w.said.clone(), id.clone());
            view! {
                <li>
                    <span>{move || vm.with_value(|v| say(&v.i18n(), v.units(), &said))}</span>
                    <button type="button" class="btn btn--outline" id=format!("standards-width-clear-{kind}")
                        on:click=move |_| { vm.with_value(|v| v.clear_widths(&clear_id, kind)); }>
                        {move || vm.with_value(|v| {
                            let k = v.word(&kind_key(kind));
                            v.i18n().tr("standards-width-clear", &Args::new().str("kind", k.to_lowercase()))
                        })}
                    </button>
                </li>
            }
        })
        .collect_view();
    let none = f.widths.is_empty();
    let warnings = f.warnings.clone();
    let has_warnings = !warnings.is_empty();
    let kinds = StoredValue::new(vm.with_value(|v| v.kinds()));
    // The speed limits on offer and the class targets are the street's own figures.
    let (speeds, name) = (f.speeds.clone(), f.name.clone());
    let width_label = move |key: &'static str| Signal::derive(move || vm.with_value(|v| v.i18n().tr(key, &Args::new().str("unit", v.units().word()))));
    let mut street = Some(view! {
        <FormField id="standards-speeds" label=words(vm, "standards-speeds-label")>
            <TextInput {..} node_ref=speeds_ref value=speeds.clone()/>
        </FormField>
        {targets}
    });
    let groups = Group::ALL
        .iter()
        .zip(by_group)
        .map(|(&group, fields)| {
            let key = group.key();
            let extra = if group == Group::Street { street.take() } else { None };
            view! {
                <fieldset class="standards-group">
                    <legend>{move || word(vm, key)}</legend>
                    {fields}
                    {extra}
                </fieldset>
            }
        })
        .collect_view();
    view! {
        <form class="standards-edit" id="standards-edit-form" aria-labelledby="standards-editing" on:submit=on_save>
            <h4 id="standards-editing">{move || named(vm, "standards-editing", &editing_name)}</h4>
            <FormField id="standards-rename" label=words(vm, "standards-rename-label")>
                <TextInput {..} node_ref=name_ref value=name.clone() maxlength="60"/>
            </FormField>
            {groups}
            <button type="submit" class="btn btn--primary" id="standards-save">{move || word(vm, "standards-save")}</button>
            <button type="button" class="btn btn--outline" id="standards-close" on:click=move |_| vm.with_value(|v| v.close_edit())>
                {move || word(vm, "standards-close")}
            </button>
            {has_warnings.then(|| view! {
                <Notice tone=NoticeTone::Warning attr:id="standards-warnings">
                    <h5>{move || word(vm, "standards-warnings-heading")}</h5>
                    <ul>{warnings.iter().cloned().map(|w| view! { <li>{move || vm.with_value(|v| say(&v.i18n(), v.units(), &w))}</li> }).collect_view()}</ul>
                </Notice>
            })}
            <div class="standards-widths">
                <h5>{move || word(vm, "standards-width-heading")}</h5>
                {none.then(|| view! { <p>{move || word(vm, "standards-width-none")}</p> })}
                <ul id="standards-widths">{widths}</ul>
                <FormField id="standards-width-kind" label=words(vm, "standards-width-kind-label")>
                    <Select {..} node_ref=kind_ref>
                        {kinds.get_value().into_iter().map(|k| view! { <option value=k>{move || word(vm, &kind_key(k))}</option> }).collect_view()}
                    </Select>
                </FormField>
                <FormField id="standards-width-min" label=width_label("standards-width-min-label")>
                    <TextInput {..} node_ref=min_ref inputmode="decimal"/>
                </FormField>
                <FormField id="standards-width-max" label=width_label("standards-width-max-label")>
                    <TextInput {..} node_ref=max_ref inputmode="decimal"/>
                </FormField>
                <button type="button" class="btn btn--outline" id="standards-width-set" on:click=move |_| {
                    let kind = kind_ref.get().map(|s| s.value()).unwrap_or_default();
                    vm.with_value(|v| v.set_widths(&width_id, &kind, &value(&min_ref), &value(&max_ref)));
                }>{move || word(vm, "standards-width-set")}</button>
            </div>
        </form>
    }
}

/// The id of a length figure's input.
fn slug(field: Field) -> &'static str {
    match field {
        Field::AccessLane => "access-lane",
        Field::CrossingClearance => "crossing-clearance",
        Field::DoorBuffer => "door-buffer",
        Field::PatioWalk => "patio-walk",
        Field::StopMin => "stop-min",
        Field::SpeedChoices => "speed-choices",
        Field::Width => "width",
        Field::TargetSpeed => "target-speed",
        Field::Ramp => "ramp",
        Field::TableMin => "table-min",
        Field::PlateauMin => "plateau-min",
        Field::TableSpeed => "table-speed",
        Field::CalmingStopClear => "calming-stop-clear",
        Field::CalmingJunctionClear => "calming-junction-clear",
        Field::ChicaneBuildout => "chicane-buildout",
        Field::ChicaneGap => "chicane-gap",
        Field::ChicaneSpeed => "chicane-speed",
        Field::FilterMin => "filter-min",
        Field::ClearPath => "clear-path",
        Field::Sightline => "sightline",
        Field::BioswaleMin => "bioswale-min",
        Field::TreeSpacingS => "tree-spacing-s",
        Field::TreeSpacingM => "tree-spacing-m",
        Field::TreeSpacingL => "tree-spacing-l",
        Field::TreeSoilS => "tree-soil-s",
        Field::TreeSoilM => "tree-soil-m",
        Field::TreeSoilL => "tree-soil-l",
        Field::Boarding => "boarding",
        Field::ShelterDepth => "shelter-depth",
        Field::IslandBike => "island-bike",
        Field::StopJunctionClear => "stop-junction-clear",
        Field::TransitionSpeed => "transition-speed",
        Field::CrossingStage => "crossing-stage",
        Field::RefugeIsland => "refuge-island",
        Field::TurnSpeed => "turn-speed",
        Field::RaisedTurnSpeed => "raised-turn-speed",
        Field::CornerSidewalk => "corner-sidewalk",
        Field::WalkSpeed => "walk-speed",
        Field::MaxCycle => "max-cycle",
        Field::SignalArms => "signal-arms",
        Field::TurboSkew => "turbo-skew",
        Field::CrossingWidth => "crossing-width",
        Field::BlockLength => "block-length",
        Field::LaneStep => "lane-step",
    }
}

fn exported_file(vm: Vm, name: String, text: String) -> impl IntoView {
    let href = data_address(&text);
    let download = file_name(&name);
    let label = name.clone();
    view! {
        <div class="standards-export" id="standards-export-file">
            // The shared form field has no control of several lines, so its markup is written here.
            <div class="form-field">
                <label class="form-field__label" for="standards-exported">{move || named(vm, "standards-exported-label", &label)}</label>
                <textarea class="form-field__control" id="standards-exported" readonly rows="8">{text}</textarea>
            </div>
            <a id="standards-download" href=href download=download>{move || word(vm, "standards-download")}</a>
            <button type="button" class="btn btn--outline" id="standards-export-close" on:click=move |_| vm.with_value(|v| v.close_export())>
                {move || word(vm, "standards-close")}
            </button>
        </div>
    }
}

/// The Profiles section of the street page's details panel, at its Street level.
#[component]
pub fn Profiles(vm: Rc<StandardsVm>) -> impl IntoView {
    let vm: Vm = StoredValue::new_local(vm);
    let create_ref = NodeRef::<leptos::html::Input>::new();
    let import_ref = NodeRef::<leptos::html::Textarea>::new();
    let select_ref = NodeRef::<leptos::html::Select>::new();
    // "Manage profiles" opens by itself while a profile is being edited or exported, and is never closed for the person:
    // closing an edit leaves the profiles in view.
    let manage_ref = NodeRef::<leptos::html::Details>::new();
    let busy = move || vm.with_value(|v| v.form().is_some() || v.exported().is_some());
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| {
        if busy()
            && let Some(details) = manage_ref.get()
        {
            details.set_open(true);
        }
    });
    // Once the question asked before a profile is removed is answered, focus goes back to the profile's Remove button, or
    // to the disclosure the list is in when the profile is gone.
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |asked: Option<Option<String>>| {
        let asking = vm.with_value(|v| v.removing());
        if let (None, Some(id)) = (&asking, asked.flatten()) {
            if untrack(|| vm.with_value(|v| v.rows())).iter().any(|r| r.id == id) {
                focus(&format!("#standards-remove-{id}"));
            } else {
                focus("#standards-manage > summary");
            }
        }
        asking
    });
    let on_create = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let name = create_ref.get().map(|i| i.value()).unwrap_or_default();
        if vm.with_value(|v| v.create(&name))
            && let Some(i) = create_ref.get()
        {
            i.set_value("");
        }
    };
    let on_import = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let text = import_ref.get().map(|i| i.value()).unwrap_or_default();
        if vm.with_value(|v| v.import(&text))
            && let Some(i) = import_ref.get()
        {
            i.set_value("");
        }
    };
    view! {
        <section class="standards zone-row" aria-labelledby="standards-heading">
            <h3 id="standards-heading" class="sr-only">{move || word(vm, "standards-heading")}</h3>
            <label for="standards-in-force" class="zone-l">{move || word(vm, "standards-row")}</label>
            <div class="zone-c">
                <select
                    id="standards-in-force"
                    aria-label=move || word(vm, "standards-in-force-label")
                    node_ref=select_ref
                    disabled=move || vm.with_value(|v| v.read_only())
                    on:change=move |ev| {
                        let value = event_target_value(&ev);
                        // The project's copy of a profile kept elsewhere is already in force: nothing to choose.
                        if value != FOREIGN && !vm.with_value(|v| v.select((!value.is_empty()).then_some(value.as_str()))) {
                            // A refused choice: the menu shows again what is in force.
                            if let Some(menu) = select_ref.get_untracked() {
                                menu.set_value(&vm.with_value(|v| v.menu_value()));
                            }
                        }
                    }
                >
                    <option value="" selected=move || vm.with_value(|v| v.in_force().is_none() && v.foreign().is_none())>
                        {move || word(vm, "standards-builtin")}
                    </option>
                    {move || {
                        vm.with_value(|v| v.foreign()).map(|name| {
                            view! { <option value=FOREIGN selected=true>{move || named(vm, "standards-option-foreign", &name)}</option> }
                        })
                    }}
                    {move || {
                        vm.with_value(|v| v.shipped_rows())
                            .into_iter()
                            .map(|r| view! { <option value=r.id selected=r.in_force>{r.name.clone()}</option> })
                            .collect_view()
                    }}
                    {move || {
                        vm.with_value(|v| v.rows())
                            .into_iter()
                            .map(|r| view! { <option value=r.id.clone() selected=r.in_force>{r.name.clone()}</option> })
                            .collect_view()
                    }}
                </select>
            <p id="standards-active" class="zone-hint" role="status">{move || vm.with_value(|v| v.in_force_text())}</p>
            <Show when=move || vm.with_value(|v| v.legacy())>
                <p id="standards-legacy" class="zone-hint">
                    {move || word(vm, if vm.with_value(|v| v.read_only()) { "standards-legacy-read-only" } else { "standards-legacy" })}
                </p>
                <Show when=move || !vm.with_value(|v| v.read_only())>
                    <button type="button" class="btn btn--outline" id="standards-keep-current" on:click=move |_| {
                        // The button goes once it has done its work: the focus goes to the menu, which now shows the choice.
                        if vm.with_value(|v| v.keep_current()) {
                            #[cfg(target_arch = "wasm32")]
                            focus("#standards-in-force");
                        }
                    }>{move || word(vm, "standards-keep-current")}</button>
                </Show>
            </Show>
            <Show when=move || vm.with_value(|v| v.foreign().is_some() && !v.read_only())>
                <button type="button" class="btn btn--outline" id="standards-keep-foreign" on:click=move |_| {
                    // The button goes once it has done its work: the focus goes to the menu, which now shows the choice.
                    if vm.with_value(|v| v.keep_foreign()) {
                        #[cfg(target_arch = "wasm32")]
                        focus("#standards-in-force");
                    }
                }>{move || word(vm, "standards-keep-foreign")}</button>
            </Show>
            <Notice tone=NoticeTone::Error attr:id="standards-error" attr:hidden=move || vm.with_value(|v| v.error()).is_none()>
                {move || vm.with_value(|v| v.error()).unwrap_or_default()}
            </Notice>
            // Keeping profiles is a setting of the browser, not of this street: it waits behind a disclosure, which
            // opens by itself while a profile is being edited or exported.
            <Fold label=words(vm, "standards-manage") open=busy() {..} id="standards-manage" node_ref=manage_ref>
            <p class="standards-intro">{move || word(vm, "standards-intro")}</p>
            <h4 id="standards-shipped-label">{move || word(vm, "standards-shipped-label")}</h4>
            <p class="standards-shipped-intro">{move || word(vm, "standards-shipped-intro")}</p>
            <RecordList attr:id="standards-shipped" attr:aria-labelledby="standards-shipped-label">
                {move || vm.with_value(|v| v.shipped_rows()).into_iter().map(|r| shipped_row(vm, r)).collect_view()}
            </RecordList>
            <h4>{move || word(vm, "standards-profiles-label")}</h4>
            {move || {
                let rows = vm.with_value(|v| v.rows());
                if rows.is_empty() {
                    view! { <EmptyState><p>{word(vm, "standards-none")}</p></EmptyState> }.into_any()
                } else {
                    view! { <RecordList attr:id="standards-list">{rows.into_iter().map(|r| list_row(vm, r)).collect_view()}</RecordList> }.into_any()
                }
            }}
            {move || vm.with_value(|v| v.exported()).map(|(name, text)| exported_file(vm, name, text))}
            {move || vm.with_value(|v| v.form()).map(|f| edit_form(vm, f))}
            <form class="standards-create" on:submit=on_create>
                <FormField id="standards-name" label=words(vm, "standards-name-label")>
                    <TextInput {..} node_ref=create_ref maxlength="60"/>
                </FormField>
                <button type="submit" class="btn btn--outline" id="standards-create">{move || word(vm, "standards-create")}</button>
            </form>
            <Fold label=words(vm, "standards-import-open") attr:id="standards-import-open">
                <form class="standards-import" on:submit=on_import>
                    <div class="form-field">
                        <label class="form-field__label" for="standards-import-text">{move || word(vm, "standards-import-label")}</label>
                        <textarea class="form-field__control" id="standards-import-text" node_ref=import_ref rows="4"></textarea>
                    </div>
                    <button type="submit" class="btn btn--outline" id="standards-import">{move || word(vm, "standards-import")}</button>
                </form>
            </Fold>
            </Fold>
            </div>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_offered_as_a_data_address_and_named_after_its_profile() {
        assert_eq!(data_address("{\"a\": 1}"), "data:application/json;charset=utf-8,%7B%22a%22%3A%201%7D");
        assert_eq!(file_name("City of X (2026)"), "city-of-x-2026.json");
        assert_eq!(file_name("***"), "standards.json");
    }
}
