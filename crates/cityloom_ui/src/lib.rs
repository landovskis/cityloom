//! The controls the editor's pages share: a stepper, a section of the details
//! and the notes tray. (Radio buttons, form fields, notices and questions are the design system's.) Each word is a signal of the caller's: the crate holds no
//! wording, and depends on no other crate of the workspace.

pub mod keys;
pub mod tray;

mod icons;
mod section;
mod stepper;

pub use {icons::*, section::*, stepper::*};

#[cfg(test)]
mod testing;
