//! 🦀 OpenBoard in the browser: a Leptos app compiled to WebAssembly, served by `openboard-server`.
//!
//! `model`, `address`, `appearance`, `board`, `commands`, `cues`, `display`, `draft`, `filters`,
//! `glyphs`, `icons`, `markdown`, `menu`, `planning`, `spaces`, `theme`, `time`, and `api::decode` are
//! plain Rust, tested with `cargo test`; `ui` draws them.

pub mod address;
pub mod api;
pub mod appearance;
pub mod board;
pub mod commands;
pub mod cues;
pub mod display;
pub mod draft;
pub mod filters;
pub mod glyphs;
pub mod icons;
pub mod markdown;
pub mod menu;
pub mod model;
pub mod planning;
pub mod spaces;
pub mod team;
pub mod theme;
pub mod time;
pub mod ui;
