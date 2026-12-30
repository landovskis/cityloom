//! What a view-model's core asks of its model. Here, below the core, so that a model crate can say it of its own types.

/// A model a view-model presents a view of.
pub trait Presents {
    type View;
    fn present(&self) -> Self::View;
}
