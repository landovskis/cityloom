//! The controls the editor's pages share: a group of radio buttons, a stepper, a combobox, a section of the details
//! and the notes tray. (Form fields, notices and questions are the design system's.) Each word is a signal of the caller's: the crate holds no
//! wording, and depends on no other crate of the workspace.

pub mod keys;
pub mod tray;

mod combobox;
mod icons;
mod radio;
mod section;
mod stepper;

pub use {combobox::*, icons::*, radio::*, section::*, stepper::*};

#[cfg(test)]
mod testing;
