//! A way to deliver a presentation, as the panel reaches it: a plugin of the presentation implements it, and
//! `cityloom_editor`'s `lib.rs` hands it to the panel.

use leptos::prelude::*;

use cityloom_util_ports_model::ports::Storage;

pub trait Format {
    /// The address that presents the project of `storage`, read-only where the storage is.
    fn href(&self, storage: &dyn Storage) -> String;
    /// Called as the panel's page is mounted.
    fn register(&self);
    /// Called as the panel's level is shown.
    fn check(&self);
    /// What the panel shows of it, under the link.
    fn control(&self) -> AnyView;
}
