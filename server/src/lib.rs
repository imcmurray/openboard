//! 🌐 OpenBoard for a team: an HTTP server over `openboard-core`.
//!
//! Each person on the team gets a personal link, `/u/<token>/`. The token names them, so every change
//! they make shows their name in the task's History. There are no passwords: anyone holding a link
//! acts as that person, so links are shared privately and replaced in `team.json` when one leaks.

pub mod access;
pub mod app;
pub mod backup;
pub mod devices;
pub mod people;
pub mod reminders;
pub mod team;
