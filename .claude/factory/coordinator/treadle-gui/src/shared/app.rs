//! The application root: route in, screen out. Screens added by later tasks hook in at `screen`.

use leptos::prelude::*;

use crate::attention::view::AttentionScreen;
use crate::issue::view::IssueScreen;
use crate::line::view::LineScreen;
use crate::morning::view::MorningScreen;
use crate::overview::view::OverviewScreen;
use crate::shared::browser::use_route;
use crate::shared::nav::nav_items;
use crate::shared::router::Route;
use crate::shared::shell::Shell;

#[component]
pub fn App() -> impl IntoView {
    let route = use_route();
    let nav = Signal::derive(move || nav_items(&route.get()));
    view! {
        <Shell nav=nav>{move || screen(&route.get())}</Shell>
    }
}

/// The screen for a route. Task 13 replaces the placeholders here, one arm each.
pub fn screen(route: &Route) -> AnyView {
    match route {
        Route::Overview => view! { <OverviewScreen /> }.into_any(),
        Route::Morning => view! { <MorningScreen /> }.into_any(),
        Route::Attention => view! { <AttentionScreen /> }.into_any(),
        Route::Line(project) => view! { <LineScreen project=project.clone() /> }.into_any(),
        Route::Issue(key) => view! { <IssueScreen key=key.clone() /> }.into_any(),
        Route::Health => placeholder("Health"),
    }
}

fn placeholder(name: &'static str) -> AnyView {
    view! {
        <section>
            <h1>{name}</h1>
            <p class="muted">"This screen is not built yet."</p>
        </section>
    }
    .into_any()
}
