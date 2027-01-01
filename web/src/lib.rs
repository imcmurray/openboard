//! 🦀 OpenBoard in the browser: a Leptos app compiled to WebAssembly, served by `openboard-server`.
//!
//! `model`, `address`, `appearance`, `board`, `commands`, `cues`, `devices`, `display`, `draft`, `filters`,
//! `glass`, `glyphs`, `home`, `icons`, `indicator`, `lens`, `markdown`, `menu`, `planning`, `reminders`, `shortcuts`, `sort`, `spaces`, `spring`, `team_view`,
//! `theme`, `time`, and `api::decode` are plain Rust, tested with `cargo test`; `ui` draws them.

pub mod address;
pub mod api;
pub mod appearance;
pub mod board;
pub mod commands;
pub mod cues;
pub mod devices;
pub mod display;
pub mod draft;
pub mod filters;
pub mod glass;
pub mod glyphs;
pub mod home;
pub mod icons;
pub mod indicator;
pub mod lens;
pub mod level;
pub mod links;
pub mod markdown;
pub mod menu;
pub mod model;
pub mod org;
pub mod planning;
pub mod reminders;
pub mod shortcuts;
pub mod sort;
pub mod spaces;
pub mod spring;
pub mod team;
pub mod team_view;
pub mod theme;
pub mod time;
pub mod ui;
