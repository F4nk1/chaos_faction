//! Chaos Faction 2 Native Rust Reimplementation.
//!
//! Strict module separation:
//! - `core`: Pure deterministic 38 Hz simulation (zero macroquad/steamworks dependency)
//! - `net`: Abstract `NetTransport` trait + `SteamTransport` (AppID 480) + `LoopbackTransport`
//! - `render`: `macroquad` 2D puppet rendering, camera, VFX, audio, HUD, input capture
//! - `app`: Listen Server / Client session orchestration and menu/lobby UI

pub mod app;
pub mod core;
pub mod net;
pub mod render;
