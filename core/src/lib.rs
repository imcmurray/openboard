pub mod agent;
mod checklist;
pub mod cli;
mod db;
mod error;
pub mod ffi;
mod git;
mod model;
pub mod previous;
mod search;
mod store;
mod transfer;

pub use error::CoreError;
pub use git::{CommitDetails, GitCommit};
pub use model::{
    AgentSession, Cycle, DeviceTasks, FiredReminder, Lane, MAX_TASK_DEVICES, Module, NewProject, Pin, PinKind,
    Priority, Project, ReminderAction, ReminderNote, TaskChange, TaskItem, TaskKind, TaskLabel, TaskReminder,
    TaskStatus, ThemeMode, normalize_device,
};
pub use search::SearchResults;
pub use store::ProjectStore;
pub use transfer::{ImportMode, ImportSummary};
