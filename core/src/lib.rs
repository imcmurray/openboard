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
    AgentSession, Cycle, Lane, Module, NewProject, Pin, PinKind, Priority, Project, TaskChange, TaskItem, TaskKind,
    TaskLabel, TaskStatus, ThemeMode,
};
pub use search::SearchResults;
pub use store::ProjectStore;
pub use transfer::{ImportMode, ImportSummary};
