//! The rail of the editor's categories on the map pages: one link each, to the category's page. The page says which
//! categories there are and where they lead; the words are the shell's.

use std::rc::Rc;

use cityloom_plugin::Category;
use leptos::prelude::*;

use cityloom_util_text_model::i18n::{Args, I18n};

/// A category and the file in web/ that its link opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailItem {
    pub category: Category,
    pub file: &'static str,
}

/// What the page does as a link of the rail is pressed, told the file it opens: the page keeps what the next one is
/// to carry on with.
pub type Leaving = Rc<dyn Fn(&'static str)>;

/// The links are written bare: the shell's bind adds the project, and `view=1`, to every `a[href]`.
#[component]
pub fn CategoryRail(items: Vec<RailItem>, current: Category, i18n: Rc<I18n>, #[prop(optional)] leaving: Option<Leaving>) -> impl IntoView {
    let leaving = StoredValue::new_local(leaving);
    let i18n = StoredValue::new_local(i18n);
    let tr = move |key: &'static str| i18n.with_value(|i| i.tr(key, &Args::new()));
    view! {
        <nav class="category-rail" data-covers="" aria-label=move || tr("rail-label")>
            {items
                .into_iter()
                .map(|RailItem { category, file }| {
                    view! {
                        <a href=file aria-current=(category == current).then_some("page") data-category=category.id() on:click=move |e| {
                            // a modified press opens another tab or window and leaves this page as it is
                            let elsewhere = e.meta_key() || e.ctrl_key() || e.shift_key() || e.alt_key();
                            if let Some(leaving) = leaving.get_value().filter(|_| !elsewhere) {
                                leaving(file);
                            }
                        }>
                            <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
                                <path d=icon(category) fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"></path>
                            </svg>
                            <span>{move || tr(name(category))}</span>
                        </a>
                    }
                })
                .collect_view()}
        </nav>
    }
}

/// The message of a category's name.
fn name(category: Category) -> &'static str {
    match category {
        Category::Streets => "rail-streets",
        Category::Transit => "rail-transit",
        Category::Cycling => "rail-cycling",
    }
}

/// A category's icon, on a 16 by 16 grid: a road, a bus, a bicycle.
fn icon(category: Category) -> &'static str {
    match category {
        Category::Streets => "M4.5 2 2 14M11.5 2 14 14M8 2v2M8 7v2M8 12v2",
        Category::Transit => "M3 12V4a2 2 0 0 1 2-2h6a2 2 0 0 1 2 2v8H3M3 7.5h10M5 12v2M11 12v2M5.5 10h.01M10.5 10h.01",
        Category::Cycling => {
            "M1 11a2.75 2.75 0 1 0 5.5 0 2.75 2.75 0 1 0-5.5 0M9.5 11a2.75 2.75 0 1 0 5.5 0 2.75 2.75 0 1 0-5.5 0M3.75 11 6 6h5l1.25 5M6 6l2.5 5L11 6M5 4h2M11 6l-.7-2.5H12"
        }
    }
}
