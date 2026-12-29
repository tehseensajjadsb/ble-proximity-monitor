//! The core of the desktop app. No Bluetooth or UI code outside `transport`
//! and `commands`.

#[cfg(feature = "app")]
pub mod app;
pub mod branding;
pub mod commands;
pub mod engine;
pub mod protocol;
pub mod runtime;
#[cfg(feature = "app")]
mod shell;
pub mod store;
pub mod transport;
