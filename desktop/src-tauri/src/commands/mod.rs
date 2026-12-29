//! What the screens ask for and are told. `views` is plain Rust so it can be
//! tested; `handlers` are the thin Tauri commands around it.

#[cfg(feature = "app")]
pub mod handlers;
pub mod views;
