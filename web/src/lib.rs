//! 🦀 OpenBoard in the browser: a Leptos app compiled to WebAssembly, served by `openboard-server`.
//!
//! `model`, `board`, `markdown`, `time`, and `api::decode` are plain Rust, tested with `cargo test`;
//! `ui` draws them.

pub mod api;
pub mod board;
pub mod markdown;
pub mod model;
pub mod team;
pub mod time;
pub mod ui;
