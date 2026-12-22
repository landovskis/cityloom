//! The view of the shell: binds the markup every page keeps for the account menu,
//! the sidebar buttons and the notes tabs to a `ShellVm`. Each property is an
//! effect that sets an attribute; each event is forwarded to a command.

use std::rc::Rc;

use design_system_cityloom::{Notice, NoticeTone};
use leptos::prelude::*;
use leptos::web_sys::{Element, Event, EventTarget, HtmlElement, HtmlSelectElement, KeyboardEvent, MediaQueryList, MouseEvent};
use wasm_bindgen::prelude::*;

use crate::shared::i18n::{Args, I18n, Locale};
use crate::shared::units::Units;
use crate::shell::popover::PopoverViewModel;
use crate::shell::session_view::SessionMenu;
use crate::shell::share_view::{ShareMenu, share_has_report};
use crate::shell::vm::{NotesAtStart, RegionOption, ShellVm, Target, Theme};

fn listen<E: JsCast + 'static>(target: &EventTarget, event: &str, mut f: impl FnMut(E) + 'static) {
    let cb = Closure::<dyn FnMut(Event)>::new(move |e: Event| f(e.unchecked_into()));
    let _ = target.add_event_listener_with_callback(event, cb.as_ref().unchecked_ref());
    cb.forget();
}

/// Syncing runs when the tab shows again, when the network returns and, with `keepalive`, when the page is left. On
/// `pagehide` the shell asks the editors to write what they hold itself (`hub::flush`) before it sends, so the last
/// edit is marked and sent whatever order the page's `pagehide` handlers run in.
fn bind_sync(vm: &Rc<ShellVm>) {
    let sync = vm.sync();
    let (window, doc) = (leptos::prelude::window(), document());
    let (v, d) = (vm.clone(), doc.clone());
    listen(&doc, "visibilitychange", move |_: Event| {
        if !d.hidden() {
            v.network_back();
        }
    });
    let v = vm.clone();
    listen(&window, "online", move |_: Event| v.network_back());
    listen(&window, "pagehide", move |_: Event| {
        crate::sync::hub::flush();
        sync.leave();
    });
}

fn by_id(id: &str) -> Option<Element> {
    document().get_element_by_id(id)
}

fn all(selector: &str) -> Vec<Element> {
    let Ok(list) = document().query_selector_all(selector) else { return Vec::new() };
    (0..list.length()).filter_map(|i| list.item(i)).filter_map(|n| n.dyn_into().ok()).collect()
}

/// Typing in a field: the page's keys are not for it.
fn typing(target: Option<EventTarget>) -> bool {
    target.and_then(|t| t.dyn_into::<Element>().ok()).is_some_and(|e| e.closest("input, select, textarea").ok().flatten().is_some())
}

/// The notice that the project's earlier edits were cleared, with a button to close it (as the map's report notice).
#[component]
pub fn EditsClearedNotice(vm: Rc<ShellVm>) -> impl IntoView {
    let vm = StoredValue::new_local(vm);
    view! {
        {move || {
            vm.get_value()
                .edits_cleared()
                .then(|| {
                    let i18n = vm.get_value().i18n();
                    let (cleared, dismiss) = (i18n.tr("shell-edits-cleared", &Args::new()), i18n.tr("shell-notice-dismiss", &Args::new()));
                    view! {
                        <div class="shell-notice">
                            <Notice
                                tone=NoticeTone::Warning
                                actions=move || {
                                    view! {
                                        <button
                                            type="button"
                                            on:click=move |_| {
                                                vm.get_value().dismiss_edits_cleared();
                                                focus_after_notice();
                                            }
                                        >
                                            {dismiss}
                                        </button>
                                    }
                                }
                            >
                                {cleared}
                            </Notice>
                        </div>
                    }
                })
        }}
    }
}

/// Where focus goes once the notice is closed, so a keyboard user keeps their place rather than starting again from
/// the top of the page: the drawing (`#wrap`) where the page has one, else the page's `main`, which is made focusable
/// from script only (`tabindex="-1"`) when it is not already.
fn focus_after_notice() {
    let target = by_id("wrap").or_else(|| document().query_selector("main").ok().flatten());
    if let Some(el) = target.and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
        if !el.has_attribute("tabindex") {
            el.set_tab_index(-1);
        }
        let _ = el.focus();
    }
}

/// Binds the page's shell markup to a view-model made for `target`. `details_word`
/// is the message that names what the details panel holds on this page.
pub fn mount(i18n: Rc<I18n>, target: Rc<dyn Target>, details_word: &'static str, notes: NotesAtStart) {
    let tabs = all(".notes [role=tab]").iter().map(|t| t.id()).collect();
    let dark = leptos::prelude::window().match_media("(prefers-color-scheme: dark)").ok().flatten();
    // An editor has too little room for its notes beside the drawing below this width.
    let roomy = leptos::prelude::window().match_media("(min-width: 1360px)").ok().flatten().is_none_or(|m| m.matches());
    let vm = ShellVm::new_with(
        crate::shared::platform::browser_ports(),
        i18n,
        target,
        details_word,
        tabs,
        dark.as_ref().is_some_and(|m| m.matches()),
        notes.open(roomy),
    );
    // The markup's links to the map and the editors open them in the page's project, whichever another tab opened since.
    for a in all("a[href]") {
        if let Some(href) = a.get_attribute("href") {
            let linked = vm.link(&href);
            if linked != href {
                let _ = a.set_attribute("href", &linked);
            }
        }
    }
    // A page that shows its project read-only says so first among the top bar's buttons, on every page of the project.
    if vm.read_only()
        && let Some(end) = document().query_selector(".top-end").ok().flatten()
        && let Ok(slot) = document().create_element("div")
    {
        slot.set_class_name("read-only-slot");
        let _ = end.insert_before(&slot, end.first_child().as_ref());
        let i18n = vm.i18n();
        leptos::mount::mount_to(slot.unchecked_into(), move || view! { <ReadOnlyTag i18n=i18n/> }).forget();
    }
    // The pages that have a Share button keep a slot for it; its markup is made here, once. This comes before
    // `bind_menu` and the Print binding below, which find the button, the menu and Print by id.
    if let Some(slot) = by_id("share-slot") {
        let i18n = vm.i18n();
        let report = share_has_report(slot.get_attribute("data-share").as_deref());
        leptos::mount::mount_to(slot.unchecked_into(), move || view! { <ShareMenu i18n=i18n report=report/> }).forget();
    }
    // Every page keeps a slot for the sign-in menu; what it holds is made here, once.
    if let Some(slot) = by_id("session-slot") {
        let session = vm.session();
        session.start();
        leptos::mount::mount_to(slot.unchecked_into(), move || view! { <SessionMenu vm=session/> }).forget();
    }
    bind_sync(&vm);
    // The notice that earlier edits were cleared, or on a copy of a shared design the one that offers to fork it (a page
    // shown read-only clears nothing), goes where a screen reader meets it first: at the top of an editor's column
    // (street, intersection), above its title, so it pushes the title down instead of covering it; elsewhere before the
    // page's `main`. The top bar has no room for the fork beside its read-only tag at most widths.
    if let Ok(slot) = document().create_element("div") {
        let placed = if let Some(column) = document().query_selector(".stage-main").ok().flatten() {
            column.prepend_with_node_1(&slot).is_ok()
        } else if let Some(main) = document().query_selector("main").ok().flatten() {
            main.before_with_node_1(&slot).is_ok()
        } else {
            false
        };
        if placed {
            let notice = vm.clone();
            if vm.can_fork() {
                leptos::mount::mount_to(slot.unchecked_into(), move || view! { <ForkNotice vm=notice/> }).forget();
            } else {
                leptos::mount::mount_to(slot.unchecked_into(), move || view! { <EditsClearedNotice vm=notice/> }).forget();
            }
        }
    }
    // The effects live as long as the page.
    let owner = Owner::new();
    owner.with(|| {
        bind_language(&vm);
        bind_units(&vm);
        bind_region(&vm);
        bind_theme(&vm, dark);
        bind_menu(&vm);
        bind_sidebars(&vm);
        bind_tabs(&vm);
    });
    if let Some(print) = by_id("print") {
        let v = vm.clone();
        listen(&print, "click", move |_: MouseEvent| {
            v.close_share();
            // The menu is hidden under the focus; the Share button takes it so it is not lost.
            if let Some(share) = by_id("share-btn").and_then(|b| b.dyn_into::<HtmlElement>().ok()) {
                let _ = share.focus();
            }
            let _ = leptos::prelude::window().print();
        });
    }
    if let Some(export) = by_id("share-export") {
        let v = vm.clone();
        // The archive holds the work of the page's project (the sync keeps the root storage); with none it does nothing.
        let archive = crate::archive::vm::ArchiveVm::for_page(crate::shared::platform::browser_ports(), vm.i18n());
        listen(&export, "click", move |_: MouseEvent| {
            v.close_share();
            // As for Print: the menu is hidden under the focus, so the Share button takes it. The result is announced.
            if let Some(share) = by_id("share-btn").and_then(|b| b.dyn_into::<HtmlElement>().ok()) {
                let _ = share.focus();
            }
            archive.export();
        });
    }
    // The map page's Share menu downloads the report; the map slice does that on its own listener on the same
    // button, and the shell only closes the menu and returns the focus, as for Print.
    if let Some(report) = by_id("report") {
        let v = vm.clone();
        listen(&report, "click", move |_: MouseEvent| {
            v.close_share();
            if let Some(share) = by_id("share-btn").and_then(|b| b.dyn_into::<HtmlElement>().ok()) {
                let _ = share.focus();
            }
        });
    }
    crate::shell::header::watch();
    std::mem::forget(owner);
}

/// What the top bar of a page that shows its project read-only says: "Read-only" to the eye, the whole sentence to a
/// screen reader, in the page's language.
#[component]
pub fn ReadOnlyTag(i18n: Rc<I18n>) -> impl IntoView {
    let i18n = StoredValue::new_local(i18n);
    let say = move |key: &'static str| move || i18n.with_value(|i| i.tr(key, &Args::new()));
    view! {
        <p class="read-only-tag" id="read-only-tag">
            <svg class="btn-ico" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
                <rect x="3.5" y="7" width="9" height="6.5" rx="1.5"/>
                <path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2"/>
            </svg>
            <span aria-hidden="true">{say("read-only-tag")}</span>
            <span class="sr-only">{say("read-only-note")}</span>
        </p>
    }
}

/// What the pages of a copy of a shared design say under the top bar (#223): that the design was shared and how to
/// change it, then that the copy was made (`ShellVm::fork_note`), and the fork (`ForkAction`). Not a live region: the
/// fork's outcome is announced when it happens, so it is the shared notice's markup without its role.
#[component]
pub fn ForkNotice(vm: Rc<ShellVm>) -> impl IntoView {
    let note = StoredValue::new_local(vm.clone());
    view! {
        <div class="shell-notice fork-notice">
            <div class="notice">
                <div class="notice__body">
                    <p>{move || note.with_value(|v| v.fork_note())}</p>
                </div>
                <div class="notice__actions">
                    <ForkAction vm=vm/>
                </div>
            </div>
        </div>
    }
}

/// In the notice of a copy of a shared design (#223): a button that makes it one of the person's projects
/// (`ShellVm::fork`), described by what it does; once made, a link to the same page of the new project, opened to edit,
/// which takes the focus (the result is announced too); a failure shown beside the button, which stays to try again.
#[component]
pub fn ForkAction(vm: Rc<ShellVm>) -> impl IntoView {
    let vm = StoredValue::new_local(vm);
    let say = move |key: &'static str| move || vm.with_value(|v| v.i18n().tr(key, &Args::new()));
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| {
        if vm.with_value(|v| v.forked()).is_some()
            && let Some(link) = by_id("fork-open").and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            let _ = link.focus();
        }
    });
    view! {
        {move || match vm.with_value(|v| v.forked()) {
            Some(href) => {
                view! {
                    <a class="fork-open" id="fork-open" href=href>
                        {say("shell-fork-open")}
                    </a>
                }
                    .into_any()
            }
            None => {
                view! {
                    <button
                        type="button"
                        id="fork-btn"
                        aria-describedby=move || if vm.with_value(|v| v.fork_error()).is_some() { "fork-hint fork-error" } else { "fork-hint" }
                        on:click=move |_| vm.with_value(|v| v.fork())>
                        <svg class="btn-ico" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
                            <rect x="5.5" y="5.5" width="8" height="8" rx="1.5"/>
                            <path d="M10.5 3.5v-1h-8v8h1"/>
                        </svg>
                        <span>{say("shell-fork")}</span>
                    </button>
                    <span class="sr-only" id="fork-hint">{say("shell-fork-hint")}</span>
                    {move || vm.with_value(|v| v.fork_error()).map(|error| view! { <span class="fork-error" id="fork-error">{error}</span> })}
                }
                    .into_any()
            }
        }}
    }
}

/// The attributes a page's markup may have translated, as `data-i18n-<name>="key"`.
const TRANSLATED_ATTRIBUTES: [&str; 4] = ["aria-label", "title", "placeholder", "content"];

/// The value of attribute `name` in `tag` (the text between `<` and `>`), if it has one in double quotes.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    let len = tag[start..].find('"')?;
    Some(&tag[start..start + len])
}

/// Every message the markup asks for, with the English text the markup has meanwhile: `(key, text)` for each
/// `data-i18n="key"` (the text up to the next tag) and `(key, value)` for each `data-i18n-<attribute>="key"`
/// (the value of that attribute on the same tag).
pub fn i18n_keys(html: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        // The tag ends at the first `>` outside quotes.
        let mut quote = false;
        let Some(end) = rest.find(|c: char| {
            quote ^= c == '"';
            c == '>' && !quote
        }) else {
            break;
        };
        let (tag, after) = (&rest[..end], &rest[end + 1..]);
        if tag.starts_with(['/', '!']) {
            continue;
        }
        if let Some(key) = attribute(tag, "data-i18n") {
            let text = &after[..after.find('<').unwrap_or(after.len())];
            found.push((key.to_string(), text.trim().to_string()));
        }
        for name in TRANSLATED_ATTRIBUTES {
            if let Some(key) = attribute(tag, &format!("data-i18n-{name}")) {
                found.push((key.to_string(), attribute(tag, name).unwrap_or_default().to_string()));
            }
        }
        rest = after;
    }
    found
}

/// "Version 0.2.0": the editor crate's own version, which is the product's.
pub fn version_label(i18n: &I18n) -> String {
    i18n.tr("ui-version", &Args::new().str("version", env!("CARGO_PKG_VERSION")))
}

/// Puts the words of the active language into the markup under `root`. It reads the locale, so run in an
/// effect it is done again when the language changes. The `<title>` is deliberately left out: the page that
/// knows its own title (a street named for where it runs) sets it, so it carries no `data-i18n`.
pub fn apply_translations(root: &Element, i18n: &I18n) {
    let _ = i18n.locale();
    let each = |selector: &str| -> Vec<Element> {
        let Ok(list) = root.query_selector_all(selector) else { return Vec::new() };
        (0..list.length()).filter_map(|i| list.item(i)).filter_map(|n| n.dyn_into().ok()).collect()
    };
    for el in each("[data-i18n]") {
        let key = el.get_attribute("data-i18n").unwrap_or_default();
        el.set_text_content(Some(&i18n.tr(&key, &Args::new())));
    }
    for el in each("[data-version]") {
        el.set_text_content(Some(&version_label(i18n)));
    }
    for name in TRANSLATED_ATTRIBUTES {
        for el in each(&format!("[data-i18n-{name}]")) {
            let key = el.get_attribute(&format!("data-i18n-{name}")).unwrap_or_default();
            let _ = el.set_attribute(name, &i18n.tr(&key, &Args::new()));
        }
    }
}

fn bind_language(vm: &Rc<ShellVm>) {
    for b in all("[data-lang]") {
        let (v, tag) = (vm.clone(), b.get_attribute("data-lang").unwrap_or_default());
        listen(&b, "click", move |_: MouseEvent| v.set_locale(Locale::parse(&tag)));
        let v = vm.clone();
        Effect::new(move |_| {
            let on = v.locale().tag() == b.get_attribute("data-lang").unwrap_or_default();
            let _ = b.set_attribute("aria-pressed", &on.to_string());
        });
    }
    let v = vm.clone();
    Effect::new(move |_| {
        if let Some(root) = document().document_element() {
            apply_translations(&root, &v.i18n());
        }
    });
}

fn bind_units(vm: &Rc<ShellVm>) {
    for b in all(".unit[data-unit]") {
        let (v, units) = (vm.clone(), b.get_attribute("data-unit").unwrap_or_default());
        listen(&b, "click", move |_: MouseEvent| v.set_units(Units::parse(&units)));
        let v = vm.clone();
        Effect::new(move |_| {
            let on = v.units().word() == b.get_attribute("data-unit").unwrap_or_default();
            let _ = b.set_attribute("aria-pressed", &on.to_string());
        });
    }
}

fn bind_region(vm: &Rc<ShellVm>) {
    let Some(pick) = by_id("region").and_then(|e| e.dyn_into::<HtmlSelectElement>().ok()) else { return };
    // Shown read-only, a street's or junction's region is the design's drive side: it is shown and cannot be chosen
    // (`ShellVm::region_locked`); a read-only map's stays free.
    pick.set_disabled(vm.region_locked());
    let v = vm.clone();
    let p = pick.clone();
    listen(&pick, "change", move |_: Event| v.choose_region(&p.value()));
    // The options are rebuilt when the language changes (`regions` reads it), and the chosen one is
    // selected again, because replacing the options drops the selection.
    let v = vm.clone();
    Effect::new(move |_| {
        pick.set_inner_html(&region_options_html(&v.regions()));
        pick.set_value(&v.region());
    });
}

/// The `<option>`s of the region list.
pub(crate) fn region_options_html(regions: &[RegionOption]) -> String {
    regions.iter().map(|r| format!("<option value=\"{}\">{}</option>", r.id, r.label)).collect()
}

fn bind_theme(vm: &Rc<ShellVm>, dark: Option<MediaQueryList>) {
    if let Some(dark) = dark {
        let v = vm.clone();
        let d = dark.clone();
        listen(&dark, "change", move |_: Event| v.follow_system(d.matches()));
    }
    for b in all(".theme") {
        let theme = if b.get_attribute("data-theme-set").as_deref() == Some("dark") { Theme::Dark } else { Theme::Light };
        let v = vm.clone();
        listen(&b, "click", move |_: MouseEvent| v.choose_theme(theme));
        let v = vm.clone();
        Effect::new(move |_| {
            let _ = b.set_attribute("aria-pressed", &(v.theme() == theme).to_string());
        });
    }
    let v = vm.clone();
    Effect::new(move |_| {
        if let (Some(t), Some(root)) = (v.chosen_theme(), document().document_element()) {
            let _ = root.set_attribute("data-theme", t.word());
        }
    });
}

/// The settings, the help (the keyboard shortcuts), the share menu and the sign-in menu are popovers that work alike.
fn bind_menu(vm: &Rc<ShellVm>) {
    let account = bind_popover(&vm.settings(), "account-btn", "account-menu", "account-btn-label", "account-heading", true);
    let help = bind_popover(&vm.help(), "help-btn", "help-menu", "help-btn-label", "help-heading", true);
    let share = bind_popover(&vm.share(), "share-btn", "share-menu", "share-btn-label", "share-heading", true);
    // The sign-in button says the person's name: its words (and its heading's) are the component's.
    let session = bind_popover(&vm.session().popover(), "session-btn", "session-menu", "", "", false);
    let popovers: Vec<(Element, Rc<PopoverViewModel>)> = [(account, vm.settings()), (help, vm.help()), (share, vm.share()), (session, vm.session().popover())]
        .into_iter()
        .filter_map(|(b, p)| b.map(|b| (b, p)))
        .collect();
    let v = vm.clone();
    listen(&document(), "keydown", move |e: KeyboardEvent| {
        if e.key() != "Escape" {
            return;
        }
        let open = popovers.iter().find(|(_, p)| p.is_open_now()).map(|(b, _)| b.clone());
        if v.escape() {
            e.stop_propagation();
            if let Some(b) = open.and_then(|b| b.dyn_into::<HtmlElement>().ok()) {
                let _ = b.focus();
            }
        }
    });
}

/// Binds a button and the popover it opens to `vm`; none of this if the page has not both. The words of the
/// button and of the heading come from `vm`, unless `name_button` is false: then the component that drew the
/// button words it. Gives back the button.
fn bind_popover(vm: &Rc<PopoverViewModel>, button: &str, popover: &str, label: &str, heading: &str, name_button: bool) -> Option<Element> {
    let (btn, menu) = (by_id(button)?, by_id(popover)?);
    let v = vm.clone();
    listen(&btn, "click", move |_: MouseEvent| v.toggle());
    let (v, m, b) = (vm.clone(), menu.clone(), btn.clone());
    listen(&document(), "pointerdown", move |e: Event| {
        let inside = |el: &Element| e.target().and_then(|t| t.dyn_into::<leptos::web_sys::Node>().ok()).is_some_and(|n| el.contains(Some(&n)));
        if v.is_open_now() && !inside(&m) && !inside(&b) {
            v.close();
        }
    });
    let (v, m, b) = (vm.clone(), menu.clone(), btn.clone());
    listen(&menu, "focusout", move |e: leptos::web_sys::FocusEvent| {
        let Some(to) = e.related_target().and_then(|t| t.dyn_into::<leptos::web_sys::Node>().ok()) else { return };
        if !m.contains(Some(&to)) && !b.contains(Some(&to)) {
            v.close();
        }
    });
    let (v, b) = (vm.clone(), btn.clone());
    Effect::new(move |_| {
        let open = v.open();
        menu.unchecked_ref::<HtmlElement>().set_hidden(!open);
        let _ = b.set_attribute("aria-expanded", &open.to_string());
    });
    // The label is hidden on a narrow screen, so the button is named for assistive technology by attribute too.
    if name_button {
        let (v, b) = (vm.clone(), btn.clone());
        Effect::new(move |_| {
            let _ = b.set_attribute("aria-label", &v.label());
        });
        for (id, words) in [(label, PopoverViewModel::label as fn(&PopoverViewModel) -> String), (heading, PopoverViewModel::heading)] {
            if let Some(el) = by_id(id) {
                let v = vm.clone();
                Effect::new(move |_| el.set_text_content(Some(&words(&v))));
            }
        }
    }
    Some(btn)
}

fn bind_sidebars(vm: &Rc<ShellVm>) {
    let root = document().document_element();
    for (button, key, data) in [("inspector-toggle", "[", "inspector"), ("notes-toggle", "]", "notes")] {
        let Some(btn) = by_id(button) else { continue };
        let toggle = {
            let v = vm.clone();
            move || if data == "inspector" { v.toggle_inspector() } else { v.toggle_notes() }
        };
        let t = toggle.clone();
        listen(&btn, "click", move |_: MouseEvent| t());
        listen(&document(), "keydown", move |e: KeyboardEvent| {
            if e.key() != key || e.meta_key() || e.ctrl_key() || e.alt_key() || typing(e.target()) {
                return;
            }
            e.prevent_default();
            toggle();
        });
        let (v, root) = (vm.clone(), root.clone());
        Effect::new(move |_| {
            let open = if data == "inspector" { v.inspector_open() } else { v.notes_open() };
            if let Some(root) = &root {
                let _ = root.set_attribute(&format!("data-{data}"), if open { "open" } else { "closed" });
            }
            let _ = btn.set_attribute("aria-expanded", &open.to_string());
        });
    }
}

fn bind_tabs(vm: &Rc<ShellVm>) {
    for t in all(".notes [role=tab]") {
        let (v, id) = (vm.clone(), t.id());
        listen(&t, "click", move |_: MouseEvent| v.show_tab(&id));
        let (v, id) = (vm.clone(), t.id());
        listen(&t, "keydown", move |e: KeyboardEvent| {
            if let Some(to) = v.tab_key(&id, &e.key()) {
                e.prevent_default();
                if let Some(el) = by_id(&to).and_then(|el| el.dyn_into::<HtmlElement>().ok()) {
                    let _ = el.focus();
                }
            }
        });
        let v = vm.clone();
        Effect::new(move |_| {
            let on = v.tab() == t.id();
            let _ = t.set_attribute("aria-selected", &on.to_string());
            t.unchecked_ref::<HtmlElement>().set_tab_index(if on { 0 } else { -1 });
            if let Some(panel) = t.get_attribute("aria-controls").and_then(|id| by_id(&id)) {
                panel.unchecked_into::<HtmlElement>().set_hidden(!on);
            }
        });
    }
}
