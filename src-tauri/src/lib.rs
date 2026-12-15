pub mod app;
#[cfg(windows)]
pub mod window;
#[cfg(windows)]
pub mod focus;
mod hotkey;
#[cfg(windows)]
pub mod theme;
pub mod tray;
pub mod hooks_ctl;
#[cfg(windows)]
pub mod autostart;
#[cfg(windows)]
pub(crate) mod uia;
pub mod model;
pub mod reducer;
pub mod core;
pub mod server;
pub mod hook_cli;
pub mod facts;
pub mod notify;
pub mod usage;
pub mod codex_usage;
pub mod stats;
pub mod installer;
pub mod config;
pub mod winstore;
#[cfg(windows)]
pub(crate) mod win32;

// macOS: the same modules behind the same functions, drawn around the notch instead of on the taskbar.
#[cfg(target_os = "macos")]
#[path = "mac/window.rs"]
pub mod window;
#[cfg(target_os = "macos")]
#[path = "mac/focus.rs"]
pub mod focus;
#[cfg(target_os = "macos")]
#[path = "mac/autostart.rs"]
pub mod autostart;
#[cfg(target_os = "macos")]
#[path = "mac/proc.rs"]
pub(crate) mod proc;
