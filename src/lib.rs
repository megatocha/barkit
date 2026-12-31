//! What widgets on the Windows 11 taskbar have in common: a canvas with text, animations, colors of the
//! system, the taskbars and the room left on them, starting together with Windows, updates.
//!
//! It came out of BudsBar. The rules are the same: no dependencies besides `windows`, no timers that poll,
//! no Direct2D, because it brings 12 MB of Direct3D with it.
#![cfg(windows)]

pub mod anim;
pub mod bluetooth;
pub mod files;
pub mod gfx;
pub mod headphones;
pub mod instance;
pub mod lang;
pub mod neighbors;
pub mod radio;
pub mod raster;
pub mod shell;
pub mod sound;
pub mod startup;
pub mod theme;
pub mod turn;
pub mod update;
