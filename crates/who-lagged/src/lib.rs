//! Who Lagged? app logic. Platform-neutral modules are tested on any OS.
pub mod recorder;
pub mod detect;
pub mod settings;
pub mod storage;
pub mod autostart;
#[cfg(windows)]
pub mod win;
