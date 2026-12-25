//! Feature areas: one module per top-level [`crate::shell::nav::Destination`], plus the
//! first-launch [`setup`] screen. Each composes the [`crate::ui`] kit and reads the theme.

pub mod chat;
pub mod local_models;
pub mod models;
pub mod settings;
pub mod setup;
