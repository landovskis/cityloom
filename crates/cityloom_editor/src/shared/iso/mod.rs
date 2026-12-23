//! What the street's and the junction's 2.5D drawings really share. There is no slice dependency here: each
//! slice keeps its own projection and its own filter ids.

pub mod format;
pub mod ground;
pub mod paint;
pub mod person;
pub mod shading;
