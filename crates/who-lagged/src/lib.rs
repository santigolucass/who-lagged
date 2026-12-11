//! Who Lagged? app logic. Platform-neutral modules are tested on any OS.
pub mod recorder;
pub mod detect;
pub mod settings;
pub mod storage;
pub mod autostart;
pub mod icon;
#[cfg(windows)]
pub mod win;

#[cfg(windows)]
pub use wl_collect::win::util::sys32;
