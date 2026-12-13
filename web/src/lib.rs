//! 🦀 OpenBoard in the browser: a Leptos app compiled to WebAssembly, served by `openboard-server`.
//!
//! `model`, `address`, `board`, `cues`, `icons`, `markdown`, `menu`, `planning`, `spaces`, `time`,
//! and `api::decode` are plain Rust, tested with `cargo test`; `ui` draws them.

pub mod address;
pub mod api;
pub mod board;
pub mod cues;
pub mod icons;
pub mod markdown;
pub mod menu;
pub mod model;
pub mod planning;
pub mod spaces;
pub mod team;
pub mod time;
pub mod ui;
