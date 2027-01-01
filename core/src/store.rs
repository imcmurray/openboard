use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::{Connection, TransactionBehavior};

use crate::checklist;
use crate::db;
use crate::error::CoreError;
use crate::model::{
    AgentSession, Cycle, DeviceTasks, FiredReminder, ItemLink, Lane, LinkKind, MAX_REMINDER_NOTE,
    MAX_REMINDER_NOTE_BODY, MAX_REPEAT_MONTHS, MAX_TASK_DEVICES, Module, NewProject, PROJECT_COLORS, Pin, PinKind,
    Priority, Project, ProjectPerson, ProjectRole, REMINDER_ACTOR, ReminderAction, ReminderNote, TaskArrival,
    TaskAssignment, TaskChange, TaskItem, TaskKind, TaskLabel, TaskReminder, TaskStatus, add_months, normalize_agent,
    normalize_assignee, normalize_claim_key, normalize_device, normalized_key, normalized_theme_colors,
    reminder_summary, required_text, suggested_key, validate_cycle_dates, validate_date,
};
use crate::search::{SearchIndex, SearchResults};
use crate::transfer::{self, ImportMode, ImportSummary};

pub const IN_MEMORY: &str = ":memory:";

pub struct ProjectStore {
    connection: Mutex<Connection>,
    search_index: Mutex<SearchIndex>,
    actor: Mutex<String>,
}

impl ProjectStore {
    pub fn open(path: String) -> Result<Arc<Self>, CoreError> {
        let mut connection = if path == IN_MEMORY {
            Connection::open_in_memory()?
        } else {
            if let Some(parent) = Path::new(&path).parent() {
                std::fs::create_dir_all(parent)?;
            }
            Connection::open(&path)?
        };
        // Agents run as their own processes on the same file. Every write transaction takes the
        // write lock when it begins, so what it reads can't change under it before it commits.
        connection.set_transaction_behavior(TransactionBehavior::Immediate);
        db::prepare(&connection)?;
        Ok(Arc::new(Self {
            connection: Mutex::new(connection),
            search_index: Mutex::default(),
            actor: Mutex::new(String::new()),
        }))
    }

    pub fn projects(&self, include_archived: bool) -> Result<Vec<Project>, CoreError> {
        db::projects(&self.connection(), include_archived)
    }

    pub fn create_project(&self, name: String) -> Result<Project, CoreError> {
        self.create_project_from(NewProject::named(name))
    }

    pub fn create_project_from(&self, draft: NewProject) -> Result<Project, CoreError> {
        let name = required_text(&draft.name, "Project name")?;
        let theme_colors = normalized_theme_colors(&draft.theme_colors)?;
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let id = db::new_id();
        let key = if draft.key.trim().is_empty() {
            db::unique_key(&transaction, &suggested_key(&name), &id)?
        } else {
            let key = normalized_key(&draft.key)?;
            if db::key_is_taken(&transaction, &key, &id)? {
                return Err(CoreError::invalid(format!("Another project already uses the key {key}.")));
            }
            key
        };
        let icon = draft.icon.trim();
        let color = draft.color.trim();
        let project = Project {
            key,
            // An empty icon is no icon (a dot), as with `update_project`.
            icon: icon.to_string(),
            color: if color.is_empty() {
                PROJECT_COLORS[db::project_count(&transaction)? % PROJECT_COLORS.len()].to_string()
            } else {
                color.to_string()
            },
            id,
            name,
            notes: String::new(),
            archived: false,
            sort_order: db::next_project_order(&transaction)?,
            created_at: db::now_millis(),
            theme_colors,
            theme_mode: draft.theme_mode,
            theme_intensity: draft.theme_intensity.clamp(0, 100),
            theme_grain: draft.theme_grain.clamp(0, 100),
        };
        db::upsert_project(&transaction, &project)?;
        db::insert_default_lanes(&transaction, &project.id)?;
        transaction.commit()?;
        Ok(project)
    }

    /// The key a new project with this name would get, for the New Project form's preview.
    pub fn suggest_project_key(&self, name: String) -> Result<String, CoreError> {
        db::unique_key(&self.connection(), &suggested_key(&name), "")
    }

    pub fn rename_project(&self, id: String, name: String) -> Result<Project, CoreError> {
        let name = required_text(&name, "Project name")?;
        let connection = self.connection();
        let project = Project { name, ..db::project(&connection, &id)? };
        db::upsert_project(&connection, &project)?;
        Ok(project)
    }

    /// Saves name, notes, key, icon, color, and theme. The key must be unique; existing task ids
    /// follow it. Theme intensity and grain are clamped to 0...100.
    pub fn update_project(&self, project: Project) -> Result<Project, CoreError> {
        updated_project(&self.connection(), project)
    }

    /// Saves the Project Settings sheet in one transaction: the project, its labels as edited, a
    /// label typed but not yet added (an empty name adds none), and its linked Git repository (none
    /// unlinks it). Nothing is written unless all of it is valid, so a refused key doesn't leave
    /// renamed labels or a new link behind.
    pub fn save_project_settings(
        &self,
        project: Project,
        labels: Vec<TaskLabel>,
        new_label_name: String,
        new_label_color: String,
        repository: Option<String>,
    ) -> Result<Project, CoreError> {
        let repository = repository_path(repository)?;
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let saved = updated_project(&transaction, project)?;
        for label in labels {
            if db::label(&transaction, &label.id)?.project_id != saved.id {
                return Err(CoreError::invalid("A label can only be saved with its own project."));
            }
            updated_label(&transaction, label)?;
        }
        if !new_label_name.trim().is_empty() {
            new_label(&transaction, saved.id.clone(), &new_label_name, new_label_color)?;
        }
        linked_repository(&transaction, &saved.id, repository)?;
        transaction.commit()?;
        Ok(saved)
    }

    /// Moves an active project to `index` among the active projects. Archived projects keep
    /// their place after them.
    pub fn move_project(&self, id: String, index: u32) -> Result<Vec<Project>, CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let project = db::project(&transaction, &id)?;
        if project.archived {
            return Err(CoreError::invalid("Archived projects are not in the sidebar."));
        }
        let (archived, mut active): (Vec<Project>, Vec<Project>) =
            db::projects(&transaction, true)?.into_iter().partition(|project| project.archived);
        active.retain(|other| other.id != id);
        active.insert((index as usize).min(active.len()), project);
        let order: Vec<String> = active.into_iter().chain(archived).map(|project| project.id).collect();
        db::set_project_order(&transaction, &order)?;
        let projects = db::projects(&transaction, false)?;
        transaction.commit()?;
        Ok(projects)
    }

    pub fn labels(&self, project_id: String) -> Result<Vec<TaskLabel>, CoreError> {
        db::labels(&self.connection(), &project_id)
    }

    pub fn create_label(&self, project_id: String, name: String, color: String) -> Result<TaskLabel, CoreError> {
        new_label(&self.connection(), project_id, &name, color)
    }

    /// Saves a label's name and color.
    pub fn update_label(&self, label: TaskLabel) -> Result<TaskLabel, CoreError> {
        updated_label(&self.connection(), label)
    }

    pub fn delete_label(&self, id: String) -> Result<(), CoreError> {
        let deleted = self.connection().execute("DELETE FROM label WHERE id = ?1", [&id])?;
        if deleted == 0 {
            return Err(CoreError::not_found(&id));
        }
        Ok(())
    }

    /// Replaces the task's labels. Every label must belong to the task's project.
    pub fn set_task_labels(&self, task_id: String, label_ids: Vec<String>) -> Result<TaskItem, CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let task = db::task(&transaction, &task_id)?;
        for label_id in &label_ids {
            if db::label(&transaction, label_id)?.project_id != task.project_id {
                return Err(CoreError::invalid("A task can only use labels from its own project."));
            }
        }
        db::set_task_labels(&transaction, &task_id, &label_ids)?;
        let updated = db::task(&transaction, &task_id)?;
        let names = |ids: &[String]| -> Result<String, CoreError> {
            let mut names = ids
                .iter()
                .map(|id| db::label(&transaction, id).map(|label| label.name))
                .collect::<Result<Vec<_>, _>>()?;
            names.sort();
            Ok(names.join(", "))
        };
        let (before, after) = (names(&task.label_ids)?, names(&updated.label_ids)?);
        if before != after {
            record(&transaction, &task_id, "labels", &before, &after, &self.current_actor())?;
        }
        transaction.commit()?;
        Ok(updated)
    }

    pub fn set_project_archived(&self, id: String, archived: bool) -> Result<Project, CoreError> {
        let connection = self.connection();
        let project = Project { archived, ..db::project(&connection, &id)? };
        db::upsert_project(&connection, &project)?;
        Ok(project)
    }

    pub fn delete_project(&self, id: String) -> Result<(), CoreError> {
        let deleted = self.connection().execute("DELETE FROM project WHERE id = ?1", [&id])?;
        if deleted == 0 {
            return Err(CoreError::not_found(&id));
        }
        Ok(())
    }

    /// The project's lanes in board order; the backlog comes first.
    pub fn lanes(&self, project_id: String) -> Result<Vec<Lane>, CoreError> {
        db::lanes(&self.connection(), &project_id)
    }

    /// Adds a board lane. Lanes that are not Done go in front of the first Done lane.
    pub fn create_lane(&self, project_id: String, name: String, status: TaskStatus) -> Result<Lane, CoreError> {
        let name = required_text(&name, "Lane name")?;
        if status == TaskStatus::Backlog {
            return Err(CoreError::invalid("A project has a single backlog."));
        }
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        if !db::project_exists(&transaction, &project_id)? {
            return Err(CoreError::not_found(&project_id));
        }
        let lanes = db::lanes(&transaction, &project_id)?;
        let position = match status {
            TaskStatus::Done => lanes.len(),
            _ => lanes.iter().position(|lane| lane.status == TaskStatus::Done).unwrap_or(lanes.len()),
        };
        let mut order: Vec<String> = lanes.into_iter().map(|lane| lane.id).collect();
        let lane = Lane { id: db::new_id(), project_id, name, status, sort_order: 0 };
        order.insert(position, lane.id.clone());
        db::upsert_lane(&transaction, &lane)?;
        db::set_lane_order(&transaction, &order)?;
        let created = db::lane(&transaction, &lane.id)?;
        transaction.commit()?;
        Ok(created)
    }

    pub fn rename_lane(&self, id: String, name: String) -> Result<Lane, CoreError> {
        let name = required_text(&name, "Lane name")?;
        let connection = self.connection();
        let lane = Lane { name, ..db::lane(&connection, &id)? };
        db::upsert_lane(&connection, &lane)?;
        Ok(lane)
    }

    /// Changes what a lane means (To Do, In Progress, Done) and updates every task in it.
    pub fn set_lane_status(&self, id: String, status: TaskStatus) -> Result<Lane, CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let lane = db::lane(&transaction, &id)?;
        if lane.status == TaskStatus::Backlog || status == TaskStatus::Backlog {
            return Err(CoreError::invalid(
                "The backlog stays the backlog. Other lanes can be To Do, In Progress, or Done.",
            ));
        }
        let lane = Lane { status, ..lane };
        db::upsert_lane(&transaction, &lane)?;
        let actor = self.current_actor();
        for task_id in db::task_ids_in_lane(&transaction, &lane.id)? {
            let task = db::task(&transaction, &task_id)?.with_status(status);
            db::upsert_task(&transaction, &task)?;
            end_claim_if_finished(&transaction, &task, &actor)?;
        }
        transaction.commit()?;
        Ok(lane)
    }

    /// Moves a board lane to `index` among the board lanes (the backlog is not counted).
    pub fn move_lane(&self, id: String, index: u32) -> Result<Vec<Lane>, CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let lane = db::lane(&transaction, &id)?;
        if lane.status == TaskStatus::Backlog {
            return Err(CoreError::invalid("The backlog is not on the board."));
        }
        let lanes = db::lanes(&transaction, &lane.project_id)?;
        let (backlog, board): (Vec<Lane>, Vec<Lane>) =
            lanes.into_iter().partition(|lane| lane.status == TaskStatus::Backlog);
        let mut board: Vec<String> = board.into_iter().map(|lane| lane.id).filter(|other| *other != id).collect();
        board.insert((index as usize).min(board.len()), id);
        let order: Vec<String> = backlog.into_iter().map(|lane| lane.id).chain(board).collect();
        db::set_lane_order(&transaction, &order)?;
        let lanes = db::lanes(&transaction, &lane.project_id)?;
        transaction.commit()?;
        Ok(lanes)
    }

    /// Deletes a board lane after moving its tasks to the end of `move_tasks_to`.
    pub fn delete_lane(&self, id: String, move_tasks_to: String) -> Result<(), CoreError> {
        let mut connection = self.connection();
        // Read the lanes and their tasks inside the transaction, so a task an agent moves into this
        // lane meanwhile moves out with the rest instead of going with the lane.
        let transaction = connection.transaction()?;
        let lane = db::lane(&transaction, &id)?;
        if lane.status == TaskStatus::Backlog {
            return Err(CoreError::invalid("The backlog can't be deleted."));
        }
        let target = db::lane(&transaction, &move_tasks_to)?;
        if target.id == lane.id || target.project_id != lane.project_id {
            return Err(CoreError::invalid("Choose another lane in the same project for its tasks."));
        }
        let moving = db::task_ids_in_lane(&transaction, &lane.id)?;
        let order: Vec<String> =
            db::task_ids_in_lane(&transaction, &target.id)?.into_iter().chain(moving.clone()).collect();

        for task_id in &moving {
            let task = db::task(&transaction, task_id)?;
            let moved = TaskItem { lane_id: target.id.clone(), ..task }.with_status(target.status);
            db::upsert_task(&transaction, &moved)?;
            let actor = self.current_actor();
            record(&transaction, task_id, "status", &lane.name, &target.name, &actor)?;
            end_claim_if_finished(&transaction, &moved, &actor)?;
        }
        db::set_task_order(&transaction, &order)?;
        transaction.execute("DELETE FROM lane WHERE id = ?1", [&lane.id])?;
        transaction.commit()?;
        Ok(())
    }

    /// Every task in the project, ordered within its lane.
    pub fn tasks(&self, project_id: String) -> Result<Vec<TaskItem>, CoreError> {
        db::tasks_in_project(&self.connection(), &project_id)
    }

    /// Every project's tasks for the Team page: those not Done, and those finished at `done_since`
    /// (ms since 1970) or later. Archived tasks and projects are left out.
    pub fn team_tasks(&self, done_since: i64) -> Result<Vec<TaskItem>, CoreError> {
        db::team_tasks(&self.connection(), done_since)
    }

    /// Repository paths belong to this machine and are deliberately excluded from exports.
    pub fn project_repository(&self, project_id: String) -> Result<Option<String>, CoreError> {
        let connection = self.connection();
        db::project(&connection, &project_id)?;
        let mut statement = connection.prepare("SELECT path FROM project_repository WHERE project_id = ?1")?;
        let mut rows = statement.query([project_id])?;
        Ok(rows.next()?.map(|row| row.get(0)).transpose()?)
    }

    pub fn set_project_repository(&self, project_id: String, path: Option<String>) -> Result<(), CoreError> {
        let path = repository_path(path)?;
        let connection = self.connection();
        db::project(&connection, &project_id)?;
        linked_repository(&connection, &project_id, path)
    }

    pub fn commit_details(&self, project_id: String, id: String) -> Result<crate::CommitDetails, CoreError> {
        let path = self
            .project_repository(project_id)?
            .ok_or_else(|| CoreError::invalid("Link a local Git repository in Project Settings first."))?;
        crate::git::details(&path, &id)
    }

    pub fn resolve_commit(&self, project_id: String, id: String) -> Result<crate::GitCommit, CoreError> {
        let path = self
            .project_repository(project_id)?
            .ok_or_else(|| CoreError::invalid("Link a local Git repository in Project Settings first."))?;
        crate::git::resolve(&path, id.trim())
    }

    /// Adds a task to the top or the bottom of `lane_id` and gives it the project's next number.
    pub fn create_task(&self, lane_id: String, title: String, at_top: bool) -> Result<TaskItem, CoreError> {
        let title = required_text(&title, "Task title")?;
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let lane = db::lane(&transaction, &lane_id)?;
        let task = insert_task_in_lane(&transaction, &lane, title, at_top, &self.current_actor(), |task| task)?;
        let created = db::task(&transaction, &task.id)?;
        transaction.commit()?;
        Ok(created)
    }

    /// Saves title, notes, type, priority, due date, commit metadata, cycle, and module. Lanes change through `move_task`,
    /// labels through `set_task_labels`.
    pub fn update_task(&self, task: TaskItem) -> Result<TaskItem, CoreError> {
        self.update_task_fields(task, true)
    }

    /// Like `update_task`, for an editor that started from `base`: only the fields that differ from
    /// `base` are saved, onto the task as it is now, so an edit made meanwhile elsewhere (an agent,
    /// the board, the command) to a field this editor didn't touch stays.
    pub fn update_task_from(&self, base: TaskItem, edited: TaskItem) -> Result<TaskItem, CoreError> {
        let mut handle = self.connection();
        let transaction = handle.transaction()?;
        let saved = db::task(&transaction, &edited.id)?;
        // A commit id and its timestamp travel together: the editor linked another commit or it didn't.
        let commit_changed = edited.commit_id != base.commit_id || edited.commit_date != base.commit_date;
        let (commit_id, commit_date) = if commit_changed {
            (edited.commit_id, edited.commit_date)
        } else {
            (saved.commit_id.clone(), saved.commit_date.clone())
        };
        let patch = TaskItem {
            title: if edited.title != base.title { edited.title } else { saved.title.clone() },
            notes: if edited.notes != base.notes { edited.notes } else { saved.notes.clone() },
            kind: if edited.kind != base.kind { edited.kind } else { saved.kind },
            priority: if edited.priority != base.priority { edited.priority } else { saved.priority },
            due_date: if edited.due_date != base.due_date { edited.due_date } else { saved.due_date.clone() },
            commit_id,
            commit_date,
            cycle_id: if edited.cycle_id != base.cycle_id { edited.cycle_id } else { saved.cycle_id.clone() },
            module_id: if edited.module_id != base.module_id { edited.module_id } else { saved.module_id.clone() },
            ..saved.clone()
        };
        let written = write_task_edit(&transaction, &saved, patch, true, &self.current_actor())?;
        transaction.commit()?;
        Ok(written)
    }

    pub fn search(&self, query: String, limit: u32) -> Result<SearchResults, CoreError> {
        let connection = self.connection();
        self.search_index.lock().unwrap_or_else(|error| error.into_inner()).search(&connection, &query, limit)
    }

    pub fn search_tasks(&self, query: String, limit: u32) -> Result<Vec<TaskItem>, CoreError> {
        Ok(self.search(query, limit)?.tasks)
    }

    pub fn cycles(&self, project_id: String) -> Result<Vec<Cycle>, CoreError> {
        db::cycles(&self.connection(), Some(&project_id))
    }

    pub fn create_cycle(
        &self,
        project_id: String,
        name: String,
        start_date: String,
        end_date: String,
    ) -> Result<Cycle, CoreError> {
        let name = required_text(&name, "Cycle name")?;
        validate_cycle_dates(&start_date, &end_date)?;
        let connection = self.connection();
        if !db::project_exists(&connection, &project_id)? {
            return Err(CoreError::not_found(&project_id));
        }
        let cycle = Cycle {
            id: db::new_id(),
            sort_order: db::next_order(&connection, "cycle", &project_id)?,
            project_id,
            name,
            start_date,
            end_date,
        };
        db::upsert_cycle(&connection, &cycle)?;
        Ok(cycle)
    }

    /// Saves a cycle's name and dates.
    pub fn update_cycle(&self, cycle: Cycle) -> Result<Cycle, CoreError> {
        let name = required_text(&cycle.name, "Cycle name")?;
        validate_cycle_dates(&cycle.start_date, &cycle.end_date)?;
        let connection = self.connection();
        let updated = Cycle {
            name,
            start_date: cycle.start_date,
            end_date: cycle.end_date,
            ..db::cycle(&connection, &cycle.id)?
        };
        db::upsert_cycle(&connection, &updated)?;
        Ok(updated)
    }

    /// Deletes the cycle; its tasks stay and leave the cycle.
    pub fn delete_cycle(&self, id: String) -> Result<(), CoreError> {
        let deleted = self.connection().execute("DELETE FROM cycle WHERE id = ?1", [&id])?;
        if deleted == 0 {
            return Err(CoreError::not_found(&id));
        }
        Ok(())
    }

    pub fn modules(&self, project_id: String) -> Result<Vec<Module>, CoreError> {
        db::modules(&self.connection(), Some(&project_id))
    }

    pub fn create_module(&self, project_id: String, name: String, description: String) -> Result<Module, CoreError> {
        let name = required_text(&name, "Module name")?;
        let connection = self.connection();
        if !db::project_exists(&connection, &project_id)? {
            return Err(CoreError::not_found(&project_id));
        }
        let module = Module {
            id: db::new_id(),
            sort_order: db::next_order(&connection, "module", &project_id)?,
            project_id,
            name,
            description: description.trim().to_string(),
        };
        db::upsert_module(&connection, &module)?;
        Ok(module)
    }

    /// Saves a module's name and description.
    pub fn update_module(&self, module: Module) -> Result<Module, CoreError> {
        let name = required_text(&module.name, "Module name")?;
        let connection = self.connection();
        let updated =
            Module { name, description: module.description.trim().to_string(), ..db::module(&connection, &module.id)? };
        db::upsert_module(&connection, &updated)?;
        Ok(updated)
    }

    /// Deletes the module; its tasks stay and leave the module.
    pub fn delete_module(&self, id: String) -> Result<(), CoreError> {
        let deleted = self.connection().execute("DELETE FROM module WHERE id = ?1", [&id])?;
        if deleted == 0 {
            return Err(CoreError::not_found(&id));
        }
        Ok(())
    }

    /// Puts the task at `index` in `lane_id` (counted without the task itself); its status follows the lane.
    pub fn move_task(&self, id: String, lane_id: String, index: u32) -> Result<TaskItem, CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let moved = move_task(&transaction, &id, &lane_id, index, &self.current_actor())?;
        transaction.commit()?;
        Ok(moved)
    }

    /// Moves the task to the top of the first lane with `status` in its project.
    pub fn set_task_status(&self, id: String, status: TaskStatus) -> Result<TaskItem, CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let task = db::task(&transaction, &id)?;
        let actor = self.current_actor();
        if task.status == status {
            // Already there; a claim left on a finished task still ends.
            let ended = end_claim_if_finished(&transaction, &task, &actor)?;
            transaction.commit()?;
            return if ended { db::task(&self.connection(), &id) } else { Ok(task) };
        }
        let lane = db::first_lane_with_status(&transaction, &task.project_id, status)?
            .ok_or_else(|| CoreError::invalid(format!("This project has no {} lane.", status.label())))?;
        let moved = move_task(&transaction, &id, &lane.id, 0, &actor)?;
        transaction.commit()?;
        Ok(moved)
    }

    pub fn delete_task(&self, id: String) -> Result<(), CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let task = db::task(&transaction, &id)?;
        if let Some(reminder) = db::reminder_for_task(&transaction, &id)? {
            if reminder.last_fired_at.is_none() {
                db::delete_reminder(&transaction, &reminder.id)?;
            } else {
                // It stays on Home with what the item was called, and never fires again.
                let kept = TaskReminder {
                    task_key: task_key(&transaction, &task),
                    title: task.title.clone(),
                    fired_at: reminder.fired_at.or(reminder.last_fired_at),
                    ..reminder
                };
                db::upsert_reminder(&transaction, &kept)?;
            }
        }
        transaction.execute("DELETE FROM task WHERE id = ?1", [&id])?;
        transaction.commit()?;
        Ok(())
    }

    /// Sets the item's reminder (one per item), replacing the one it has. It fires on `remind_on`.
    pub fn set_reminder(
        &self,
        task_id: String,
        remind_on: String,
        person: String,
        note: String,
        action: ReminderAction,
        repeat_months: u32,
    ) -> Result<TaskReminder, CoreError> {
        validate_date(&remind_on)?;
        let person = normalize_assignee(&person)?;
        if person.is_empty() {
            return Err(CoreError::invalid("Choose who the reminder is for."));
        }
        let note = note.trim().to_string();
        if note.chars().any(char::is_control) {
            return Err(CoreError::invalid("A reminder's note is one line."));
        }
        if note.chars().count() > MAX_REMINDER_NOTE {
            return Err(CoreError::invalid(format!("A reminder's note is at most {MAX_REMINDER_NOTE} characters.")));
        }
        if repeat_months > MAX_REPEAT_MONTHS {
            return Err(CoreError::invalid(format!("A reminder repeats every 1 to {MAX_REPEAT_MONTHS} months.")));
        }
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let task = db::task(&transaction, &task_id)?;
        let actor = self.current_actor();
        let existing = db::reminder_for_task(&transaction, &task_id)?;
        let reminder = TaskReminder {
            id: existing.as_ref().map_or_else(db::new_id, |existing| existing.id.clone()),
            task_id: Some(task_id.clone()),
            task_key: task_key(&transaction, &task),
            title: task.title.clone(),
            remind_on,
            person,
            note,
            action,
            repeat_months,
            fired_at: None,
            dismissed_at: None,
            dismissed_by: String::new(),
            last_error: None,
            created_by: actor.clone(),
            created_at: existing.as_ref().map_or_else(db::now_millis, |existing| existing.created_at),
            last_fired_at: None,
            last_fired_on: None,
            snoozed_from: None,
            notes: existing.as_ref().map(|existing| existing.notes.clone()).unwrap_or_default(),
        };
        db::upsert_reminder(&transaction, &reminder)?;
        let before = existing.as_ref().map(reminder_text).unwrap_or_default();
        let after = reminder_text(&reminder);
        if before != after {
            record(&transaction, &task_id, "reminder", &before, &after, &actor)?;
        }
        transaction.commit()?;
        Ok(reminder)
    }

    /// Adds a one-line note to the item's reminder, written by the current actor.
    pub fn add_reminder_note(&self, task_id: String, body: String) -> Result<ReminderNote, CoreError> {
        let body = body.trim().to_string();
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        db::task(&transaction, &task_id)?;
        let Some(reminder) = db::reminder_for_task(&transaction, &task_id)? else {
            return Err(CoreError::invalid("This item has no reminder."));
        };
        if body.is_empty() {
            return Err(CoreError::invalid("Write the note first."));
        }
        if body.chars().any(char::is_control) {
            return Err(CoreError::invalid("A reminder note is one line."));
        }
        if body.chars().count() > MAX_REMINDER_NOTE_BODY {
            return Err(CoreError::invalid(format!("A reminder note is at most {MAX_REMINDER_NOTE_BODY} characters.")));
        }
        let actor = self.current_actor();
        // Strictly later than the newest note, so newest-first is deterministic within a millisecond.
        let newest = db::newest_reminder_note_time(&transaction, &reminder.id)?;
        let created_at = newest.map_or_else(db::now_millis, |newest| db::now_millis().max(newest + 1));
        let note = ReminderNote { id: db::new_id(), author: actor.clone(), created_at, body };
        db::upsert_reminder_note(&transaction, &reminder.id, &note)?;
        record(&transaction, &task_id, "reminder", "", &format!("note added: {}", note.body), &actor)?;
        transaction.commit()?;
        Ok(note)
    }

    /// Deletes a reminder note. Only its author may, unless `any_author` (the server passes it for admins).
    pub fn delete_reminder_note(&self, id: String, any_author: bool) -> Result<(), CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let Some((reminder_id, note)) = db::reminder_note(&transaction, &id)? else {
            return Err(CoreError::not_found(&id));
        };
        let actor = self.current_actor();
        if !any_author && note.author != actor {
            return Err(CoreError::invalid("Only the person who wrote a note can delete it."));
        }
        db::delete_reminder_note(&transaction, &id)?;
        if let Some(item) = db::reminder_by_id(&transaction, &reminder_id)?.and_then(|reminder| reminder.task_id) {
            record(&transaction, &item, "reminder", "", &format!("note removed: {}", note.body), &actor)?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Removes the item's reminder. An item with none is left as it is.
    pub fn clear_reminder(&self, task_id: String) -> Result<(), CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        db::task(&transaction, &task_id)?;
        if let Some(reminder) = db::reminder_for_task(&transaction, &task_id)? {
            db::delete_reminder(&transaction, &reminder.id)?;
            record(&transaction, &task_id, "reminder", &reminder_text(&reminder), "", &self.current_actor())?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Every reminder, the newest date last.
    pub fn reminders(&self) -> Result<Vec<TaskReminder>, CoreError> {
        db::reminders(&self.connection())
    }

    /// Fires every reminder due on `today` (a `YYYY-MM-DD` date): each in its own transaction, as the
    /// actor `Reminder`. A reminder fires at most once per `today`. `dry_run` only lists them.
    pub fn fire_reminders(&self, today: String, dry_run: bool) -> Result<Vec<FiredReminder>, CoreError> {
        validate_date(&today)?;
        let mut connection = self.connection();
        let ids = db::due_reminder_ids(&connection, &today)?;
        let mut fired = Vec::new();
        for id in ids {
            if dry_run {
                if let Some(reminder) = db::reminder_by_id(&connection, &id)? {
                    fired.push(FiredReminder {
                        task_id: reminder.task_id.clone(),
                        task_key: reminder.task_key.clone(),
                        action: effective_action(&reminder),
                        new_task_id: None,
                        error: None,
                    });
                }
                continue;
            }
            let transaction = connection.transaction()?;
            let Some(reminder) = db::reminder_by_id(&transaction, &id)? else { continue };
            if !is_due(&reminder, &today) {
                continue;
            }
            let action = effective_action(&reminder);
            let task_key_before = reminder.task_key.clone();
            match fire_one(&transaction, &reminder, &today) {
                Ok(new_task_id) => {
                    transaction.commit()?;
                    fired.push(FiredReminder {
                        task_id: reminder.task_id,
                        task_key: task_key_before,
                        action,
                        new_task_id,
                        error: None,
                    });
                }
                Err(error) => {
                    drop(transaction);
                    let message = error.to_string();
                    let transaction = connection.transaction()?;
                    let Some(reminder) = db::reminder_by_id(&transaction, &id)? else { continue };
                    if !is_due(&reminder, &today) {
                        continue;
                    }
                    let state = fired_state(&transaction, &reminder, &today, Some(message.clone()), None)?;
                    db::upsert_reminder(&transaction, &state)?;
                    transaction.commit()?;
                    fired.push(FiredReminder {
                        task_id: reminder.task_id,
                        task_key: task_key_before,
                        action,
                        new_task_id: None,
                        error: Some(message),
                    });
                }
            }
        }
        Ok(fired)
    }

    /// Dismisses a fired reminder from Home. `task_id` is the item's id, or the reminder's own id
    /// when its item was deleted.
    pub fn dismiss_reminder(&self, task_id: String) -> Result<TaskReminder, CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let reminder = find_reminder(&transaction, &task_id)?;
        if reminder.last_fired_at.is_none() {
            return Err(CoreError::invalid("This reminder hasn't come yet."));
        }
        if reminder.dismissed_at.is_some() {
            return Ok(reminder);
        }
        let actor = self.current_actor();
        let dismissed = TaskReminder { dismissed_at: Some(db::now_millis()), dismissed_by: actor.clone(), ..reminder };
        db::upsert_reminder(&transaction, &dismissed)?;
        if let Some(item) = &dismissed.task_id {
            record(&transaction, item, "reminder dismissed", "", "", &actor)?;
        }
        transaction.commit()?;
        Ok(dismissed)
    }

    /// Moves a fired reminder to `until`, when it fires again as a plain reminder. `task_id` is the
    /// item's id, or the reminder's own id when its item was deleted.
    pub fn snooze_reminder(&self, task_id: String, until: String) -> Result<TaskReminder, CoreError> {
        validate_date(&until)?;
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let reminder = find_reminder(&transaction, &task_id)?;
        let Some(came_on) = reminder.last_fired_on.clone().filter(|_| reminder.last_fired_at.is_some()) else {
            return Err(CoreError::invalid("This reminder hasn't come yet."));
        };
        if until <= came_on {
            return Err(CoreError::invalid("Snooze to a later date."));
        }
        let snoozed = TaskReminder {
            snoozed_from: reminder.snoozed_from.clone().or_else(|| Some(reminder.remind_on.clone())),
            remind_on: until.clone(),
            fired_at: None,
            last_error: None,
            ..reminder
        };
        db::upsert_reminder(&transaction, &snoozed)?;
        if let Some(item) = &snoozed.task_id {
            record(&transaction, item, "reminder snoozed", "", &until, &self.current_actor())?;
        }
        transaction.commit()?;
        Ok(snoozed)
    }

    /// Renames a person everywhere the board keeps their name: items assigned to them, the projects
    /// they lead or are on, and History (who made each change, and assignee changes). For a team
    /// member whose name changed; the server checks the new name isn't someone else's. A name with
    /// nothing under it changes nothing. Returns how many work items were assigned to them.
    pub fn rename_person(&self, name: String, new_name: String) -> Result<u32, CoreError> {
        let person = |value: &str| {
            normalize_assignee(value).map_err(|_| CoreError::invalid("A person's name is one short line."))
        };
        let (old, new) = (person(&name)?, person(&new_name)?);
        if old.is_empty() || new.is_empty() {
            return Err(CoreError::invalid("A person needs a name."));
        }
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let assigned = db::rename_person(&transaction, &old, &new)?;
        transaction.commit()?;
        Ok(assigned)
    }

    /// Everyone on every project, each project's lead first. For organizing only: it grants nothing.
    pub fn project_people(&self) -> Result<Vec<ProjectPerson>, CoreError> {
        db::project_people(&self.connection(), None)
    }

    /// Sets who is on a project: its `lead` (empty for nobody) and its `members`, in order, replacing
    /// whoever was on it. A member who is also the lead, or named twice, counts once. Returns the
    /// project's people. Organizing only, like the assignee: nobody sees more or less for it.
    pub fn set_project_people(
        &self,
        project_id: String,
        lead: String,
        members: Vec<String>,
    ) -> Result<Vec<ProjectPerson>, CoreError> {
        let person =
            |name: &str| normalize_assignee(name).map_err(|_| CoreError::invalid("A person's name is one short line."));
        let lead = person(&lead)?;
        let mut people = Vec::new();
        if !lead.is_empty() {
            people.push(ProjectPerson {
                project_id: project_id.clone(),
                name: lead,
                role: ProjectRole::Lead,
                sort_order: 0,
            });
        }
        for member in members {
            let name = person(&member)?;
            if name.is_empty() {
                return Err(CoreError::invalid("A project member needs a name."));
            }
            if people.iter().all(|other: &ProjectPerson| other.name != name) {
                let sort_order = people.len() as i64;
                people.push(ProjectPerson {
                    project_id: project_id.clone(),
                    name,
                    role: ProjectRole::Member,
                    sort_order,
                });
            }
        }
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        if !db::project_exists(&transaction, &project_id)? {
            return Err(CoreError::not_found(&project_id));
        }
        db::set_project_people(&transaction, &project_id, &people)?;
        let saved = db::project_people(&transaction, Some(&project_id))?;
        transaction.commit()?;
        Ok(saved)
    }

    /// The project's pins, in sidebar order. Pins of archived tasks are left out.
    pub fn pins(&self, project_id: String) -> Result<Vec<Pin>, CoreError> {
        db::listed_pins(&self.connection(), &project_id)
    }

    /// Pins a task, cycle, or module to the end of its project's pins. Pinning twice keeps one pin.
    pub fn pin_item(&self, kind: PinKind, item_id: String) -> Result<Pin, CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        if let Some(pin) = db::pin_for_item(&transaction, kind, &item_id)? {
            return Ok(pin);
        }
        let project_id = db::project_of_item(&transaction, kind, &item_id)?;
        let sort_order =
            db::pins(&transaction, Some(&project_id))?.iter().map(|pin| pin.sort_order + 1).max().unwrap_or(0);
        let pin = Pin { id: db::new_id(), project_id, kind, item_id, sort_order };
        db::upsert_pin(&transaction, &pin)?;
        transaction.commit()?;
        Ok(pin)
    }

    pub fn unpin_item(&self, kind: PinKind, item_id: String) -> Result<(), CoreError> {
        db::delete_pin_for_item(&self.connection(), kind, &item_id)?;
        Ok(())
    }

    /// Moves a pin to `index` among its project's listed pins (those of archived tasks are hidden and
    /// don't count) and returns the listed pins in the new order. Hidden pins keep their relative order.
    pub fn move_pin(&self, id: String, index: u32) -> Result<Vec<Pin>, CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let all = db::pins(&transaction, None)?;
        let pin = all.iter().find(|pin| pin.id == id).cloned().ok_or_else(|| CoreError::not_found(&id))?;
        let listed: Vec<String> = db::listed_pins(&transaction, &pin.project_id)?.into_iter().map(|p| p.id).collect();
        let mut order: Vec<String> = all
            .iter()
            .filter(|other| other.project_id == pin.project_id && other.id != id)
            .map(|other| other.id.clone())
            .collect();
        let visible_rest: Vec<&String> = order.iter().filter(|other| listed.contains(other)).collect();
        let at = match visible_rest.get(index as usize) {
            Some(target) => order.iter().position(|other| other == *target).unwrap_or(order.len()),
            None => order.len(),
        };
        order.insert(at, id);
        db::set_pin_order(&transaction, &order)?;
        let pins = db::listed_pins(&transaction, &pin.project_id)?;
        transaction.commit()?;
        Ok(pins)
    }

    /// Hides a task from the board, lists, and search without deleting it. Its pin stays but is
    /// hidden until the task is restored; its history stays and notes the archive.
    pub fn archive_task(&self, id: String) -> Result<TaskItem, CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let task = db::task(&transaction, &id)?;
        if task.archived_at.is_some() {
            return Ok(task);
        }
        let archived = TaskItem { archived_at: Some(db::now_millis()), ..task };
        db::upsert_task(&transaction, &archived)?;
        let actor = self.current_actor();
        end_claim_if_finished(&transaction, &archived, &actor)?;
        let archived = db::task(&transaction, &id)?;
        record(&transaction, &id, "archived", "", "", &actor)?;
        transaction.commit()?;
        Ok(archived)
    }

    /// Puts an archived task back on the board, in the lane it left. Its pin, if it has one, shows
    /// again where it was.
    pub fn restore_task(&self, id: String) -> Result<TaskItem, CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let task = db::task(&transaction, &id)?;
        if task.archived_at.is_none() {
            return Ok(task);
        }
        let restored = TaskItem { archived_at: None, ..task };
        db::upsert_task(&transaction, &restored)?;
        record(&transaction, &id, "restored", "", "", &self.current_actor())?;
        transaction.commit()?;
        Ok(restored)
    }

    /// Gives the task to `agent` (`claude`, `codex`): its session becomes working and, unless it already
    /// sits in an In Progress lane, it moves to the top of the first one. Refused for an archived or
    /// done task, and while another agent holds it (working or blocked) unless `force` is set, for a
    /// claim an agent left behind. Claiming a task the same agent holds changes nothing.
    ///
    /// Each agent runs in its own process with its own connection, so the check and the write happen
    /// in one `BEGIN IMMEDIATE` transaction: it takes the file's write lock before reading, and a
    /// second claim waits for the first to commit, then sees it.
    ///
    /// A claim belongs to one agent session, not to a name: the claim gets a key, returned in
    /// `agent_claim` to the session that made it (`claim`, when given, is the key to use or to resume
    /// with). Claiming a task held under the same name but another key is refused like any other
    /// agent's claim, so two sessions both named `claude` can't both take it. Claiming it again with
    /// its own key sets it back to working in In Progress.
    pub fn claim_task(
        &self,
        id: String,
        agent: String,
        claim: Option<String>,
        force: bool,
    ) -> Result<TaskItem, CoreError> {
        let agent = normalize_agent(&agent)?;
        let claim = claim.map(|key| normalize_claim_key(&key)).transpose()?;
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let task = db::task(&transaction, &id)?;
        let name = task_name(&transaction, &task);
        if task.archived_at.is_some() {
            return Err(CoreError::invalid(format!("{name} is archived. Restore it before claiming it.")));
        }
        if task.status == TaskStatus::Done {
            return Err(CoreError::invalid(format!("{name} is done. Move it back to a lane before claiming it.")));
        }
        let own = task.agent_session.holds() && task.agent == agent && holds_key(&task, claim.as_deref());
        if task.agent_session.holds() && !own && !force {
            let holder = if task.agent == agent { format!("another {agent} session") } else { task.agent.clone() };
            return Err(CoreError::invalid(format!(
                "{name} is held by {holder} ({}). Pick another task, or pass force to take it over.",
                task.agent_session.as_str()
            )));
        }
        if own && task.agent_session == AgentSession::Working && task.status == TaskStatus::Doing {
            return Ok(task);
        }
        let key = match (own, claim) {
            (true, _) if !task.agent_claim.is_empty() => task.agent_claim.clone(),
            (_, Some(key)) => key,
            _ => db::new_id(),
        };
        let actor = self.current_actor();
        set_agent(&transaction, &task, &agent, AgentSession::Working, &key, &actor)?;
        if task.status != TaskStatus::Doing {
            let lane = db::first_lane_with_status(&transaction, &task.project_id, TaskStatus::Doing)?
                .ok_or_else(|| CoreError::invalid(format!("{name}'s project has no In Progress lane.")))?;
            move_task(&transaction, &id, &lane.id, 0, &actor)?;
        }
        let claimed = db::task(&transaction, &id)?;
        transaction.commit()?;
        Ok(claimed)
    }

    /// Hands the task back: its session becomes idle, so any agent can claim it, and `agent` stays to
    /// show who had it last. With `agent` and `claim`, only that agent's claim, and that session's,
    /// is released; without them (the app, a person), any claim is. The task stays in its lane.
    /// Releasing a task nobody holds changes nothing.
    pub fn release_task(
        &self,
        id: String,
        agent: Option<String>,
        claim: Option<String>,
    ) -> Result<TaskItem, CoreError> {
        let agent = agent.map(|agent| normalize_agent(&agent)).transpose()?;
        let claim = claim.map(|key| normalize_claim_key(&key)).transpose()?;
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let task = db::task(&transaction, &id)?;
        if !task.agent_session.holds() {
            return Ok(task);
        }
        check_holder(&transaction, &task, agent.as_deref(), claim.as_deref())?;
        set_agent(&transaction, &task, &task.agent.clone(), AgentSession::Idle, "", &self.current_actor())?;
        let released = db::task(&transaction, &id)?;
        transaction.commit()?;
        Ok(released)
    }

    /// Marks a held task blocked, or working again, keeping the agent that holds it. With `agent` and
    /// `claim`, only that session's claim changes, so one agent can't mark another's work.
    pub fn set_agent_session(
        &self,
        id: String,
        session: AgentSession,
        agent: Option<String>,
        claim: Option<String>,
    ) -> Result<TaskItem, CoreError> {
        if !session.holds() {
            return Err(CoreError::invalid("Only working or blocked can be set; release a task to hand it back."));
        }
        let agent = agent.map(|agent| normalize_agent(&agent)).transpose()?;
        let claim = claim.map(|key| normalize_claim_key(&key)).transpose()?;
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let task = db::task(&transaction, &id)?;
        if !task.agent_session.holds() {
            let name = task_name(&transaction, &task);
            return Err(CoreError::invalid(format!("No agent holds {name}. Claim it first.")));
        }
        check_holder(&transaction, &task, agent.as_deref(), claim.as_deref())?;
        if task.agent_session != session {
            set_agent(
                &transaction,
                &task,
                &task.agent.clone(),
                session,
                &task.agent_claim.clone(),
                &self.current_actor(),
            )?;
        }
        let saved = db::task(&transaction, &id)?;
        transaction.commit()?;
        Ok(saved)
    }

    /// The project's archived tasks, most recently archived first.
    pub fn archived_tasks(&self, project_id: String) -> Result<Vec<TaskItem>, CoreError> {
        db::archived_tasks_in_project(&self.connection(), &project_id)
    }

    /// Sets who the task is for (an empty name for nobody) and records the change in its history.
    pub fn set_task_assignee(&self, id: String, assignee: String) -> Result<TaskItem, CoreError> {
        let assignee = normalize_assignee(&assignee)?;
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let task = db::task(&transaction, &id)?;
        if task.assignee != assignee {
            db::set_task_assignee(&transaction, &id, &assignee)?;
            record(&transaction, &id, "assignee", &task.assignee, &assignee, &self.current_actor())?;
        }
        let saved = db::task(&transaction, &id)?;
        transaction.commit()?;
        Ok(saved)
    }

    /// Adds computers to the task, after the ones it has, each recorded in its history. Names are
    /// stored as `normalize_device` gives them; empty ones and ones already there are skipped. All or
    /// nothing: one bad name, or more than `MAX_TASK_DEVICES` in the end, refuses the whole call.
    pub fn add_task_devices(&self, id: String, devices: Vec<String>) -> Result<TaskItem, CoreError> {
        let names = devices.iter().map(|device| named_device(device)).collect::<Result<Vec<_>, _>>()?;
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let task = db::task(&transaction, &id)?;
        let mut list = task.devices.clone();
        for name in names {
            if !name.is_empty() && !list.contains(&name) {
                list.push(name);
            }
        }
        let added = &list[task.devices.len()..];
        if !added.is_empty() {
            if list.len() > MAX_TASK_DEVICES {
                return Err(too_many_devices());
            }
            db::set_task_devices(&transaction, &id, &list)?;
            let actor = self.current_actor();
            for name in added {
                record(&transaction, &id, "device", "", name, &actor)?;
            }
        }
        let saved = db::task(&transaction, &id)?;
        transaction.commit()?;
        Ok(saved)
    }

    /// Takes one computer off the task and records it. A name the task doesn't have changes nothing.
    pub fn remove_task_device(&self, id: String, device: String) -> Result<TaskItem, CoreError> {
        let device = named_device(&device)?;
        if device.is_empty() {
            return Err(CoreError::invalid("Name a device."));
        }
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let task = db::task(&transaction, &id)?;
        if task.devices.contains(&device) {
            let list: Vec<String> = task.devices.into_iter().filter(|name| *name != device).collect();
            db::set_task_devices(&transaction, &id, &list)?;
            record(&transaction, &id, "device", &device, "", &self.current_actor())?;
        }
        let saved = db::task(&transaction, &id)?;
        transaction.commit()?;
        Ok(saved)
    }

    /// For clients that know only one device: sets the task's first one, leaving the others, and
    /// records the change. An empty name removes the first; a name further down the list does too,
    /// which leaves that one.
    pub fn set_task_device(&self, id: String, device: String) -> Result<TaskItem, CoreError> {
        let device = normalize_device(&device)?;
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let task = db::task(&transaction, &id)?;
        if task.device != device {
            let mut list = task.devices;
            let listed = list.contains(&device);
            if device.is_empty() || listed {
                list.remove(0);
            } else if let Some(first) = list.first_mut() {
                first.clone_from(&device);
            } else {
                list.push(device.clone());
            }
            db::set_task_devices(&transaction, &id, &list)?;
            let new = if listed { "" } else { device.as_str() };
            record(&transaction, &id, "device", &task.device, new, &self.current_actor())?;
        }
        let saved = db::task(&transaction, &id)?;
        transaction.commit()?;
        Ok(saved)
    }

    /// Undo of a `device` History entry: takes off the name it added and puts back the one it
    /// removed, whatever else is on the task.
    fn revert_device(&self, id: String, old: &str, new: &str) -> Result<TaskItem, CoreError> {
        let old = normalize_device(old)?;
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let task = db::task(&transaction, &id)?;
        let mut list = task.devices;
        let added = list.iter().position(|name| name == new);
        if !new.is_empty() && added.is_none() {
            return Err(CoreError::invalid(format!("It changed again since; “{new}” is no longer on the item.")));
        }
        if list.contains(&old) {
            return Err(CoreError::invalid(format!("It changed again since; “{old}” is on the item again.")));
        }
        match added {
            Some(at) if old.is_empty() => {
                list.remove(at);
            }
            Some(at) => list[at].clone_from(&old),
            None if old.is_empty() => {}
            None if list.len() >= MAX_TASK_DEVICES => return Err(too_many_devices()),
            None => list.push(old.clone()),
        }
        db::set_task_devices(&transaction, &id, &list)?;
        record(&transaction, &id, "device", new, &old, &self.current_actor())?;
        let saved = db::task(&transaction, &id)?;
        transaction.commit()?;
        Ok(saved)
    }

    /// The items for `device` on the boards (archived tasks and projects left out), open and Done,
    /// newest first, with their counts. `except` is a task to leave out of both.
    pub fn device_tasks(&self, device: String, except: Option<String>) -> Result<DeviceTasks, CoreError> {
        let device = normalize_device(&device)?;
        if device.is_empty() {
            return Err(CoreError::invalid("Name a device."));
        }
        let tasks = db::device_tasks(&self.connection(), &device, except.as_deref())?;
        let done = tasks.iter().filter(|task| task.status == TaskStatus::Done).count();
        Ok(DeviceTasks { device, open: (tasks.len() - done) as u32, done: done as u32, tasks })
    }

    /// Every device named by an item on the boards, sorted, for suggestions.
    pub fn device_names(&self) -> Result<Vec<String>, CoreError> {
        db::device_names(&self.connection())
    }

    /// Ticks (`checked`) or unticks the checklist box on line `line` (from 0) of the task's notes, and
    /// records it in History as "checked" or "unchecked" with the item's text. `expected` is the line
    /// as the person saw it: when the notes changed under them the tick is refused, so it can't land
    /// on another item. A box that already reads `checked` changes nothing.
    pub fn set_checklist_item(
        &self,
        id: String,
        line: u32,
        expected: String,
        checked: bool,
    ) -> Result<TaskItem, CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let mut task = db::task(&transaction, &id)?;
        if task.archived_at.is_some() {
            return Err(CoreError::invalid("Restore this task before changing its checklist."));
        }
        if let Some(ticked) =
            checklist::tick(&task.notes, line as usize, &expected, checked).map_err(CoreError::invalid)?
        {
            task.notes = ticked.notes;
            db::upsert_task(&transaction, &task)?;
            let field = if checked { "checked" } else { "unchecked" };
            record(&transaction, &id, field, "", &ticked.item, &self.current_actor())?;
        }
        let saved = db::task(&transaction, &id)?;
        transaction.commit()?;
        Ok(saved)
    }

    /// Moves the task to another project: it takes that project's next number (so `OB-4` becomes
    /// `WEB-13`), lands at the top of the first lane there with its status (Backlog when there is
    /// none), and keeps its labels and module only where the new project has ones of the same name.
    /// Its cycle and pins stay behind; its history, assignee, and claim go with it. Archived tasks
    /// are refused: restore first.
    pub fn move_task_to_project(&self, id: String, project_id: String) -> Result<TaskItem, CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let task = db::task(&transaction, &id)?;
        if task.archived_at.is_some() {
            return Err(CoreError::invalid("Restore this task before moving it to another project."));
        }
        if task.project_id == project_id {
            transaction.commit()?;
            return Ok(task);
        }
        let target = db::project(&transaction, &project_id)?;
        if target.archived {
            return Err(CoreError::invalid("A task can't move to an archived project."));
        }
        let lane = match db::first_lane_with_status(&transaction, &target.id, task.status)? {
            Some(lane) => lane,
            None => db::first_lane_with_status(&transaction, &target.id, TaskStatus::Backlog)?
                .ok_or_else(|| CoreError::invalid("That project has no lanes."))?,
        };
        let same_name = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b.trim());
        let target_labels = db::labels(&transaction, &target.id)?;
        let mut label_ids = Vec::new();
        for label_id in &task.label_ids {
            let name = db::label(&transaction, label_id)?.name;
            if let Some(found) = target_labels.iter().find(|label| same_name(&label.name, &name))
                && !label_ids.contains(&found.id)
            {
                label_ids.push(found.id.clone());
            }
        }
        let module_id = match &task.module_id {
            Some(module_id) => {
                let name = db::module(&transaction, module_id)?.name;
                db::modules(&transaction, Some(&target.id))?
                    .into_iter()
                    .find(|module| same_name(&module.name, &name))
                    .map(|module| module.id)
            }
            None => None,
        };
        let from = task_name(&transaction, &task);
        let moved = TaskItem {
            project_id: target.id.clone(),
            lane_id: lane.id.clone(),
            number: db::take_task_number(&transaction, &target.id)?,
            cycle_id: None,
            module_id,
            ..task
        }
        .with_status(lane.status);
        db::upsert_task(&transaction, &moved)?;
        db::set_task_labels(&transaction, &id, &label_ids)?;
        let mut order = db::task_ids_in_lane(&transaction, &lane.id)?;
        order.retain(|other| other != &id);
        order.insert(0, id.clone());
        db::set_task_order(&transaction, &order)?;
        db::delete_pin_for_item(&transaction, PinKind::Task, &id)?;
        let to = task_name(&transaction, &moved);
        record(&transaction, &id, "project", &from, &to, &self.current_actor())?;
        let saved = db::task(&transaction, &id)?;
        transaction.commit()?;
        Ok(saved)
    }

    /// The task's changes, newest first.
    pub fn task_history(&self, task_id: String) -> Result<Vec<TaskChange>, CoreError> {
        db::task_changes(&self.connection(), Some(&task_id))
    }

    /// Links from or to `task_id`, oldest first.
    pub fn item_links(&self, task_id: String) -> Result<Vec<ItemLink>, CoreError> {
        db::item_links(&self.connection(), Some(&task_id))
    }

    /// Links `source_item` to `target_item` (`blocks`, `relates`) or to `target_ref` (`evidence`: a web
    /// address or file path). Refuses a link to itself, the same link twice (`relates` either way
    /// round), and a `blocks` link that would close a loop. Both items' History records it.
    pub fn create_item_link(
        &self,
        source_item: String,
        kind: LinkKind,
        target_item: Option<String>,
        target_ref: Option<String>,
    ) -> Result<ItemLink, CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let source = db::task(&transaction, &source_item)?;
        let actor = self.current_actor();
        let (target_item, target_ref) = match kind {
            LinkKind::Blocks | LinkKind::Relates => {
                if target_ref.as_deref().is_some_and(|reference| !reference.trim().is_empty()) {
                    return Err(CoreError::invalid(format!("A “{}” link points to a work item.", kind.as_str())));
                }
                let target_id = target_item
                    .filter(|id| !id.trim().is_empty())
                    .ok_or_else(|| CoreError::invalid("Choose the work item to link to."))?;
                let link = link_items(&transaction, &source, kind, &target_id, &actor)?;
                transaction.commit()?;
                return Ok(link);
            }
            LinkKind::Evidence => {
                if target_item.as_deref().is_some_and(|id| !id.trim().is_empty()) {
                    return Err(CoreError::invalid("Evidence is a web address or a file path, not a work item."));
                }
                let reference = required_text(target_ref.as_deref().unwrap_or(""), "Evidence")?;
                if reference.contains('\n') || reference.chars().count() > 2000 {
                    return Err(CoreError::invalid("Evidence is one line, at most 2000 characters."));
                }
                if db::item_link_exists(&transaction, &source_item, kind, None, Some(&reference))? {
                    return Err(CoreError::invalid("That evidence is linked already."));
                }
                record(&transaction, &source.id, "links", "", &format!("evidence {reference}"), &actor)?;
                (None, Some(reference))
            }
        };
        let link =
            ItemLink { id: db::new_id(), source_item, kind, target_item, target_ref, created_at: db::now_millis() };
        db::upsert_item_link(&transaction, &link)?;
        transaction.commit()?;
        Ok(link)
    }

    /// Removes a link, recorded in the History of each item it joined.
    pub fn delete_item_link(&self, id: String) -> Result<(), CoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let link = db::item_link(&transaction, &id)?;
        let source = db::task(&transaction, &link.source_item)?;
        let actor = self.current_actor();
        match (&link.target_item, &link.target_ref) {
            (Some(target_id), _) => {
                let target = db::task(&transaction, target_id)?;
                let (forward, back) = link_words(link.kind);
                record(
                    &transaction,
                    &source.id,
                    "links",
                    &format!("{forward} {}", task_key(&transaction, &target)),
                    "",
                    &actor,
                )?;
                record(
                    &transaction,
                    &target.id,
                    "links",
                    &format!("{back} {}", task_key(&transaction, &source)),
                    "",
                    &actor,
                )?;
            }
            (None, reference) => {
                let reference = reference.as_deref().unwrap_or("");
                record(&transaction, &source.id, "links", &format!("evidence {reference}"), "", &actor)?;
            }
        }
        db::delete_item_link(&transaction, &id)?;
        transaction.commit()?;
        Ok(())
    }

    /// Open items in `project_id` held up by an open item that blocks them.
    pub fn blocked_task_ids(&self, project_id: String) -> Result<Vec<String>, CoreError> {
        db::blocked_task_ids(&self.connection(), Some(&project_id))
    }

    /// Puts back what one History entry changed (Undo): the title, notes, type, priority, due date,
    /// module, labels, lane (`status`), assignee or device goes back to the entry's old value, recorded as a
    /// new change by whoever undoes it. Refused when that field changed again since (it no longer
    /// reads as the entry left it), when what it named (a lane, module or label) is gone, and for
    /// entries that can't be undone (created, moved between projects, checklist ticks).
    pub fn revert_change(&self, task_id: String, seq: i64) -> Result<TaskItem, CoreError> {
        let (task, change) = {
            let connection = self.connection();
            (db::task(&connection, &task_id)?, db::task_change(&connection, seq)?)
        };
        if change.task_id != task.id {
            return Err(CoreError::not_found(&format!("History entry {seq}")));
        }
        let (old, new) = (change.old_value.as_str(), change.new_value.as_str());
        let check = |now: &str| {
            if now == new {
                Ok(())
            } else if now.is_empty() {
                Err(CoreError::invalid("It changed again since; it's empty now."))
            } else {
                Err(CoreError::invalid(format!("It changed again since; it's now “{now}”.")))
            }
        };
        let gone = |what: &str| CoreError::invalid(format!("The {what} “{old}” is gone, so this can't be undone."));
        let mut edited = task.clone();
        match change.field.as_str() {
            "title" => {
                check(&task.title)?;
                edited.title = old.to_string();
            }
            "notes" => {
                check(&task.notes)?;
                edited.notes = old.to_string();
            }
            "type" => {
                check(task.kind.display())?;
                let kinds = [TaskKind::Task, TaskKind::Bug, TaskKind::Feature, TaskKind::Improvement];
                edited.kind = kinds.into_iter().find(|kind| kind.display() == old).ok_or_else(|| gone("type"))?;
            }
            "priority" => {
                check(task.priority.display())?;
                let priorities =
                    [Priority::NoPriority, Priority::Low, Priority::Medium, Priority::High, Priority::Urgent];
                edited.priority = priorities
                    .into_iter()
                    .find(|priority| priority.display() == old)
                    .ok_or_else(|| gone("priority"))?;
            }
            "due date" => {
                check(task.due_date.as_deref().unwrap_or(""))?;
                edited.due_date = (!old.is_empty()).then(|| old.to_string());
            }
            "module" => {
                let modules = self.modules(task.project_id.clone())?;
                let name_of =
                    |id: &str| modules.iter().find(|module| module.id == id).map(|module| module.name.clone());
                check(&task.module_id.as_deref().and_then(name_of).unwrap_or_default())?;
                edited.module_id = if old.is_empty() {
                    None
                } else {
                    Some(modules.iter().find(|module| module.name == old).ok_or_else(|| gone("module"))?.id.clone())
                };
            }
            "labels" => {
                let labels = self.labels(task.project_id.clone())?;
                let mut names: Vec<String> = task
                    .label_ids
                    .iter()
                    .filter_map(|id| labels.iter().find(|label| &label.id == id).map(|label| label.name.clone()))
                    .collect();
                names.sort();
                check(&names.join(", "))?;
                let ids = old
                    .split(", ")
                    .filter(|name| !name.is_empty())
                    .map(|name| {
                        labels.iter().find(|label| label.name == name).map(|label| label.id.clone()).ok_or_else(|| {
                            CoreError::invalid(format!("The label “{name}” is gone, so this can't be undone."))
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                return self.set_task_labels(task.id, ids);
            }
            "status" => {
                let lanes = self.lanes(task.project_id.clone())?;
                let now =
                    lanes.iter().find(|lane| lane.id == task.lane_id).map(|lane| lane.name.as_str()).unwrap_or("");
                check(now)?;
                let target = lanes.iter().find(|lane| lane.name == old).ok_or_else(|| gone("lane"))?;
                let index =
                    self.tasks(task.project_id.clone())?.iter().filter(|other| other.lane_id == target.id).count();
                return self.move_task(task.id, target.id.clone(), index as u32);
            }
            "assignee" => {
                check(&task.assignee)?;
                return self.set_task_assignee(task.id, old.to_string());
            }
            "device" => return self.revert_device(task.id, old, new),
            _ => return Err(CoreError::invalid("This change can't be undone.")),
        }
        self.update_task_from(task, edited)
    }

    /// Changes whenever another connection (the `openboard` command, an agent) commits to the store,
    /// so the app knows to reload. Its own writes don't change it.
    pub fn data_version(&self) -> Result<i64, CoreError> {
        Ok(self.connection().query_row("PRAGMA data_version", [], |row| row.get(0))?)
    }

    pub fn export_json(&self) -> Result<String, CoreError> {
        transfer::export(&self.connection())
    }

    /// One project with its lanes, labels, cycles, modules, and tasks, in the export file format.
    pub fn export_project_json(&self, project_id: String) -> Result<String, CoreError> {
        transfer::export_project(&self.connection(), &project_id)
    }

    pub fn import_json(&self, json: String, mode: ImportMode) -> Result<ImportSummary, CoreError> {
        transfer::import(&mut self.connection(), &json, mode)
    }
}

impl ProjectStore {
    pub(crate) fn update_task_fields(&self, task: TaskItem, update_commit: bool) -> Result<TaskItem, CoreError> {
        let mut handle = self.connection();
        let transaction = handle.transaction()?;
        let saved = db::task(&transaction, &task.id)?;
        let edited = write_task_edit(&transaction, &saved, task, update_commit, &self.current_actor())?;
        transaction.commit()?;
        Ok(edited)
    }

    /// Each open (not archived) task in the project, by id: when it last changed, in milliseconds since
    /// 1970: its newest History entry, or its creation time if that is later or it has no History.
    pub fn task_activity(&self, project_id: String) -> Result<std::collections::HashMap<String, i64>, CoreError> {
        db::task_activity(&self.connection(), &project_id)
    }

    /// Each open task that arrived in the project (was created there, or moved in) at `since` or
    /// later, in milliseconds since 1970, by id: when it last arrived and who brought it.
    pub fn task_arrivals(
        &self,
        project_id: String,
        since: i64,
    ) -> Result<std::collections::HashMap<String, TaskArrival>, CoreError> {
        db::task_arrivals(&self.connection(), &project_id, since)
    }

    /// Each open task whose current assignee got it at `since` or later, by id: when, who assigned
    /// it, and to whom. For highlighting items newly assigned to someone.
    pub fn task_assignments(
        &self,
        project_id: String,
        since: i64,
    ) -> Result<std::collections::HashMap<String, TaskAssignment>, CoreError> {
        db::task_assignments(&self.connection(), &project_id, since)
    }

    pub fn set_actor(&self, actor: impl Into<String>) {
        *self.actor.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = actor.into().trim().to_string();
    }

    fn current_actor(&self) -> String {
        self.actor.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    fn connection(&self) -> MutexGuard<'_, Connection> {
        self.connection.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// `normalize_device`, naming the refused name in the message.
fn named_device(device: &str) -> Result<String, CoreError> {
    normalize_device(device).map_err(|error| CoreError::invalid(format!("“{}”: {error}", device.trim())))
}

fn too_many_devices() -> CoreError {
    CoreError::invalid(format!("An item can have at most {MAX_TASK_DEVICES} devices."))
}

/// `WEB-12`, as History names an item.
fn task_key(connection: &Connection, task: &TaskItem) -> String {
    db::project(connection, &task.project_id)
        .map(|project| format!("{}-{}", project.key, task.number))
        .unwrap_or_else(|_| task.title.clone())
}

/// Links `source` to the work item `target_id` (`blocks` or `relates`) and records it in both items'
/// History: the checks and the insert behind `create_item_link`.
fn link_items(
    connection: &Connection,
    source: &TaskItem,
    kind: LinkKind,
    target_id: &str,
    actor: &str,
) -> Result<ItemLink, CoreError> {
    if target_id == source.id {
        return Err(CoreError::invalid("A work item can't link to itself."));
    }
    let target = db::task(connection, target_id)?;
    if db::item_link_exists(connection, &source.id, kind, Some(target_id), None)? {
        return Err(CoreError::invalid("Those items are linked that way already."));
    }
    if kind == LinkKind::Blocks && creates_blocks_cycle(connection, &source.id, target_id)? {
        return Err(CoreError::invalid(format!(
            "{} already waits on {}, so it can't block it.",
            task_key(connection, source),
            task_key(connection, &target)
        )));
    }
    let (forward, back) = link_words(kind);
    record(connection, &source.id, "links", "", &format!("{forward} {}", task_key(connection, &target)), actor)?;
    record(connection, &target.id, "links", "", &format!("{back} {}", task_key(connection, source)), actor)?;
    let link = ItemLink {
        id: db::new_id(),
        source_item: source.id.clone(),
        kind,
        target_item: Some(target_id.to_string()),
        target_ref: None,
        created_at: db::now_millis(),
    };
    db::upsert_item_link(connection, &link)?;
    Ok(link)
}

/// Adds a new task to the top or the bottom of `lane` with the project's next number, and records it.
/// `fill` can set more fields on the new task before it is first saved.
fn insert_task_in_lane(
    connection: &Connection,
    lane: &Lane,
    title: String,
    at_top: bool,
    actor: &str,
    fill: impl FnOnce(TaskItem) -> TaskItem,
) -> Result<TaskItem, CoreError> {
    let mut order = db::task_ids_in_lane(connection, &lane.id)?;
    let task = TaskItem {
        id: db::new_id(),
        number: db::take_task_number(connection, &lane.project_id)?,
        project_id: lane.project_id.clone(),
        lane_id: lane.id.clone(),
        title,
        notes: String::new(),
        status: TaskStatus::Todo,
        priority: Priority::NoPriority,
        due_date: None,
        sort_order: 0,
        created_at: db::now_millis(),
        completed_at: None,
        commit_id: None,
        commit_date: None,
        label_ids: Vec::new(),
        kind: TaskKind::Task,
        cycle_id: None,
        module_id: None,
        archived_at: None,
        agent: String::new(),
        agent_session: AgentSession::None,
        agent_claim: String::new(),
        assignee: String::new(),
        device: String::new(),
        devices: Vec::new(),
    }
    .with_status(lane.status);
    let task = fill(task);
    if at_top {
        order.insert(0, task.id.clone());
    } else {
        order.push(task.id.clone());
    }
    db::upsert_task(connection, &task)?;
    db::set_task_order(connection, &order)?;
    record(connection, &task.id, "created", "", &lane.name, actor)?;
    Ok(task)
}

/// The reminder as History reads it.
fn reminder_text(reminder: &TaskReminder) -> String {
    reminder_summary(&reminder.remind_on, &reminder.person, &reminder.note, reminder.action, reminder.repeat_months)
}

/// The reminder for an item's id, else the one with that id (for an item that was deleted).
fn find_reminder(connection: &Connection, key: &str) -> Result<TaskReminder, CoreError> {
    match db::reminder_for_task(connection, key)? {
        Some(reminder) => Ok(reminder),
        None => db::reminder_by_id(connection, key)?.ok_or_else(|| CoreError::not_found(key)),
    }
}

fn is_due(reminder: &TaskReminder, today: &str) -> bool {
    reminder.remind_on.as_str() <= today
        && reminder.fired_at.is_none()
        && reminder.last_fired_on.as_deref().is_none_or(|on| on < today)
}

/// A snoozed reminder only reminds again, whatever it was set to do.
fn effective_action(reminder: &TaskReminder) -> ReminderAction {
    if reminder.snoozed_from.is_some() { ReminderAction::Remind } else { reminder.action }
}

/// Runs one due reminder's action inside `connection`'s transaction and saves its new state. Returns
/// the id of the item a copy created. An error here means the caller rolls back and records it.
fn fire_one(connection: &Connection, reminder: &TaskReminder, today: &str) -> Result<Option<String>, CoreError> {
    let actor = REMINDER_ACTOR;
    let summary = reminder_text(reminder);
    let task = reminder.task_id.as_deref().map(|id| db::task(connection, id)).transpose()?;
    let mut created: Option<TaskItem> = None;
    match (effective_action(reminder), &task) {
        (ReminderAction::Remind, Some(task)) => {
            record(connection, &task.id, "reminder fired", "", &summary, actor)?;
        }
        (ReminderAction::Remind, None) => {}
        (_, None) => return Err(CoreError::invalid("The item was deleted.")),
        (ReminderAction::Reopen, Some(task)) => {
            let mut task = task.clone();
            if task.archived_at.is_some() {
                task = TaskItem { archived_at: None, ..task };
                db::upsert_task(connection, &task)?;
                record(connection, &task.id, "restored", "", "", actor)?;
            }
            let name = task_name(connection, &task);
            let result = if task.status == TaskStatus::Done {
                let lane = db::first_lane_with_status(connection, &task.project_id, TaskStatus::Todo)?
                    .ok_or_else(|| CoreError::invalid("This project has no To Do lane."))?;
                move_task(connection, &task.id, &lane.id, 0, actor)?;
                format!("Brought back to {}", lane.name)
            } else {
                let lane = db::lane(connection, &task.lane_id)?;
                format!("{name} is open; it stays in {}", lane.name)
            };
            record(connection, &task.id, "reminder fired", "", &result, actor)?;
        }
        (ReminderAction::Copy, Some(task)) => {
            let lane = db::first_lane_with_status(connection, &task.project_id, TaskStatus::Todo)?
                .ok_or_else(|| CoreError::invalid("This project has no To Do lane."))?;
            let copy = insert_task_in_lane(connection, &lane, task.title.clone(), true, actor, |copy| TaskItem {
                notes: unticked(&task.notes),
                kind: task.kind,
                priority: task.priority,
                module_id: task.module_id.clone(),
                assignee: task.assignee.clone(),
                ..copy
            })?;
            db::set_task_labels(connection, &copy.id, &task.label_ids)?;
            db::set_task_devices(connection, &copy.id, &task.devices)?;
            let (old_name, new_name) = (task_name(connection, task), task_name(connection, &copy));
            record(connection, &copy.id, "reminder fired", "", &format!("Created from {old_name}"), actor)?;
            record(connection, &task.id, "reminder fired", "", &format!("Created {new_name}"), actor)?;
            link_items(connection, task, LinkKind::Relates, &copy.id, actor)?;
            created = Some(copy);
        }
    }
    let state = fired_state(connection, reminder, today, None, created.as_ref())?;
    db::upsert_reminder(connection, &state)?;
    Ok(created.map(|copy| copy.id))
}

/// `notes` with every ticked checklist line (`- [x]`, `* [X]`, indented or not) unticked.
fn unticked(notes: &str) -> String {
    notes
        .split('\n')
        .map(|line| {
            let body = line.trim_start();
            let indent = line.len() - body.len();
            let marker = body.strip_prefix("- ").or_else(|| body.strip_prefix("* "));
            match marker {
                Some(rest) if rest.starts_with("[x]") || rest.starts_with("[X]") => {
                    format!("{}{} [ ]{}", &line[..indent], &body[..1], &rest[3..])
                }
                _ => line.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The reminder as it stands right after firing on `today`: `error` is what went wrong (nothing moved),
/// `created` the item a successful copy made.
fn fired_state(
    connection: &Connection,
    reminder: &TaskReminder,
    today: &str,
    error: Option<String>,
    created: Option<&TaskItem>,
) -> Result<TaskReminder, CoreError> {
    let now = db::now_millis();
    let mut state = TaskReminder {
        last_fired_at: Some(now),
        last_fired_on: Some(today.to_string()),
        dismissed_at: None,
        dismissed_by: String::new(),
        snoozed_from: None,
        last_error: error,
        ..reminder.clone()
    };
    let item = reminder.task_id.as_deref().and_then(|id| db::task(connection, id).ok());
    let deleted = item.is_none();
    if reminder.repeat_months == 0 || deleted {
        state.fired_at = Some(now);
    } else {
        let next = match reminder.snoozed_from.as_deref() {
            Some(from) if from > today => Some(from.to_string()),
            Some(from) => add_months(from, reminder.repeat_months),
            None => add_months(&reminder.remind_on, reminder.repeat_months),
        };
        match next {
            Some(next) => state.remind_on = next,
            None => state.fired_at = Some(now),
        }
    }
    // A repeating copy hands the reminder on to the new item.
    let shown = match (created, reminder.repeat_months > 0) {
        (Some(copy), true) => {
            state.task_id = Some(copy.id.clone());
            Some(copy.clone())
        }
        _ => item,
    };
    if let Some(shown) = shown {
        state.task_key = task_key(connection, &shown);
        state.title = shown.title.clone();
    }
    Ok(state)
}

/// How History reads a link from each side: `blocks WEB-3` on one item, `blocked by WEB-1` on the other.
fn link_words(kind: LinkKind) -> (&'static str, &'static str) {
    match kind {
        LinkKind::Blocks => ("blocks", "blocked by"),
        LinkKind::Relates | LinkKind::Evidence => ("relates to", "relates to"),
    }
}

/// Whether `source` blocking `target` would close a loop: `target` already blocks `source`, directly
/// or through other items.
fn creates_blocks_cycle(connection: &Connection, source: &str, target: &str) -> Result<bool, CoreError> {
    let mut seen = std::collections::HashSet::new();
    let mut queue = std::collections::VecDeque::from([target.to_string()]);
    while let Some(current) = queue.pop_front() {
        if current == source {
            return Ok(true);
        }
        if seen.insert(current.clone()) {
            queue.extend(db::blocks_targets(connection, &current)?);
        }
    }
    Ok(false)
}

fn record(
    connection: &Connection,
    task_id: &str,
    field: &str,
    old: &str,
    new: &str,
    actor: &str,
) -> Result<(), CoreError> {
    db::record_change(
        connection,
        &TaskChange {
            task_id: task_id.into(),
            at: db::now_millis(),
            field: field.into(),
            old_value: old.into(),
            new_value: new.into(),
            actor: actor.into(),
            seq: 0,
        },
    )
}

/// One history entry per field that changed.
/// How long after a title or notes change the next one to the same field still counts as the same edit.
const TEXT_EDIT_WINDOW_MS: i64 = 60_000;

/// Typing reaches the store as several saves. A title or notes change that follows the task's latest
/// change, to the same field, within `TEXT_EDIT_WINDOW_MS` extends that entry instead of adding one,
/// so History shows "before → after" once. Typed back to where it began, the entry goes away.
fn record_text(
    connection: &Connection,
    task_id: &str,
    field: &str,
    old: &str,
    new: &str,
    actor: &str,
) -> Result<(), CoreError> {
    let now = db::now_millis();
    if let Some(last) = db::latest_change(connection, task_id)?
        && last.field == field
        && last.actor == actor
        && now - last.at < TEXT_EDIT_WINDOW_MS
    {
        return if last.old_value == new {
            db::delete_change(connection, last.seq)
        } else {
            db::extend_change(connection, last.seq, new, now)
        };
    }
    record(connection, task_id, field, old, new, actor)
}

/// Checks and saves the editable fields of `task` over `saved`, and records what changed. Without
/// `update_commit` the stored commit link stays as it is.
fn write_task_edit(
    connection: &Connection,
    saved: &TaskItem,
    task: TaskItem,
    update_commit: bool,
    actor: &str,
) -> Result<TaskItem, CoreError> {
    let title = required_text(&task.title, "Task title")?;
    if let Some(due_date) = &task.due_date {
        validate_date(due_date)?;
    }
    let (commit_id, commit_date) = if !update_commit {
        (saved.commit_id.clone(), saved.commit_date.clone())
    } else if task.commit_id == saved.commit_id {
        // A timestamp is derived from Git, never edited independently.
        if task.commit_date != saved.commit_date {
            return Err(CoreError::invalid(
                "Commit timestamps are read-only; change the commit ID to link another commit.",
            ));
        }
        (saved.commit_id.clone(), saved.commit_date.clone())
    } else if let Some(id) = task.commit_id.as_deref().filter(|id| !id.is_empty()) {
        let path: String = connection
            .query_row("SELECT path FROM project_repository WHERE project_id = ?1", [&saved.project_id], |row| {
                row.get(0)
            })
            .map_err(|_| CoreError::invalid("Link a local Git repository in Project Settings first."))?;
        let commit = crate::git::resolve(&path, id)?;
        (Some(commit.id), Some(commit.timestamp))
    } else {
        (None, None)
    };

    if let Some(cycle_id) = &task.cycle_id
        && db::cycle(connection, cycle_id)?.project_id != saved.project_id
    {
        return Err(CoreError::invalid("A task can only join a cycle of its own project."));
    }
    if let Some(module_id) = &task.module_id
        && db::module(connection, module_id)?.project_id != saved.project_id
    {
        return Err(CoreError::invalid("A task can only join a module of its own project."));
    }
    let edited = TaskItem {
        title,
        notes: task.notes,
        kind: task.kind,
        priority: task.priority,
        due_date: task.due_date,
        commit_id,
        commit_date,
        cycle_id: task.cycle_id,
        module_id: task.module_id,
        ..saved.clone()
    };
    db::upsert_task(connection, &edited)?;
    record_edits(connection, saved, &edited, actor)?;
    Ok(edited)
}

fn record_edits(connection: &Connection, saved: &TaskItem, edited: &TaskItem, actor: &str) -> Result<(), CoreError> {
    let id = &edited.id;
    if saved.title != edited.title {
        record_text(connection, id, "title", &saved.title, &edited.title, actor)?;
    }
    if saved.notes != edited.notes {
        record_text(connection, id, "notes", &saved.notes, &edited.notes, actor)?;
    }
    if saved.kind != edited.kind {
        record(connection, id, "type", saved.kind.display(), edited.kind.display(), actor)?;
    }
    if saved.priority != edited.priority {
        record(connection, id, "priority", saved.priority.display(), edited.priority.display(), actor)?;
    }
    if saved.due_date != edited.due_date {
        record(
            connection,
            id,
            "due date",
            saved.due_date.as_deref().unwrap_or(""),
            edited.due_date.as_deref().unwrap_or(""),
            actor,
        )?;
    }
    for (field, old, new) in
        [("commit ID", &saved.commit_id, &edited.commit_id), ("commit date", &saved.commit_date, &edited.commit_date)]
    {
        if old != new {
            record(connection, id, field, old.as_deref().unwrap_or(""), new.as_deref().unwrap_or(""), actor)?;
        }
    }
    if saved.module_id != edited.module_id {
        let name = |id: &Option<String>| {
            id.as_deref().and_then(|id| db::module(connection, id).ok()).map(|m| m.name).unwrap_or_default()
        };
        record(connection, id, "module", &name(&saved.module_id), &name(&edited.module_id), actor)?;
    }
    if saved.cycle_id != edited.cycle_id {
        let name = |id: &Option<String>| {
            id.as_deref().and_then(|id| db::cycle(connection, id).ok()).map(|c| c.name).unwrap_or_default()
        };
        record(connection, id, "cycle", &name(&saved.cycle_id), &name(&edited.cycle_id), actor)?;
    }
    Ok(())
}

/// How History shows who holds a task: `claude · Working`.
fn agent_value(agent: &str, session: AgentSession) -> String {
    match (agent.is_empty(), session) {
        (true, _) => String::new(),
        (false, AgentSession::None) => agent.to_string(),
        (false, session) => {
            let word = session.as_str();
            format!("{agent} · {}{}", word[..1].to_uppercase(), &word[1..])
        }
    }
}

/// Writes who holds the task and records the change in its history.
fn set_agent(
    connection: &Connection,
    task: &TaskItem,
    agent: &str,
    session: AgentSession,
    claim: &str,
    actor: &str,
) -> Result<(), CoreError> {
    if task.agent == agent && task.agent_session == session && task.agent_claim == claim {
        return Ok(());
    }
    db::set_task_agent(connection, &task.id, agent, session, claim)?;
    if task.agent == agent && task.agent_session == session {
        // A new key alone (a forced take-over by the same name) is no change people see.
        return Ok(());
    }
    record(
        connection,
        &task.id,
        "agent",
        &agent_value(&task.agent, task.agent_session),
        &agent_value(agent, session),
        actor,
    )
}

/// Whether `claim` is the key of the claim on `task`. A claim made before keys existed has none, and
/// any key of the same agent stands for it.
fn holds_key(task: &TaskItem, claim: Option<&str>) -> bool {
    task.agent_claim.is_empty() || claim == Some(task.agent_claim.as_str())
}

/// Refuses a change to a claim from anyone but its holder: another agent, or another session of the
/// same agent. Each check applies only when its value is given.
fn check_holder(
    connection: &Connection,
    task: &TaskItem,
    agent: Option<&str>,
    claim: Option<&str>,
) -> Result<(), CoreError> {
    let name = task_name(connection, task);
    if let Some(agent) = agent
        && agent != task.agent
    {
        return Err(CoreError::invalid(format!("{name} is held by {}, not {agent}.", task.agent)));
    }
    if claim.is_some() && !holds_key(task, claim) {
        return Err(CoreError::invalid(format!(
            "{name} is held by another {} session: pass the claim that claim_task returned.",
            task.agent
        )));
    }
    Ok(())
}

/// A done or archived task has no one working on it: its claim ends, and the agent stays as the one
/// who had it. Every path that finishes or archives a task calls this. Returns whether it ended one.
fn end_claim_if_finished(connection: &Connection, task: &TaskItem, actor: &str) -> Result<bool, CoreError> {
    let finished = task.status == TaskStatus::Done || task.archived_at.is_some();
    if !finished || task.agent_session == AgentSession::None {
        return Ok(false);
    }
    set_agent(connection, task, &task.agent, AgentSession::None, "", actor)?;
    Ok(true)
}

/// The task's id as people see it, like `WEB-12`.
fn task_name(connection: &Connection, task: &TaskItem) -> String {
    match db::project(connection, &task.project_id) {
        Ok(project) if !project.key.is_empty() => format!("{}-{}", project.key, task.number),
        _ => format!("'{}'", task.title),
    }
}

fn move_task(connection: &Connection, id: &str, lane_id: &str, index: u32, actor: &str) -> Result<TaskItem, CoreError> {
    let task = db::task(connection, id)?;
    let lane = db::lane(connection, lane_id)?;
    if lane.project_id != task.project_id {
        return Err(CoreError::invalid("A task can only move to a lane in its own project."));
    }
    let mut order: Vec<String> =
        db::task_ids_in_lane(connection, &lane.id)?.into_iter().filter(|other| other != id).collect();
    order.insert((index as usize).min(order.len()), id.to_string());
    let from = task.lane_id.clone();
    let moved = TaskItem { lane_id: lane.id.clone(), ..task }.with_status(lane.status);
    db::upsert_task(connection, &moved)?;
    db::set_task_order(connection, &order)?;
    if from != lane.id {
        let old = db::lane(connection, &from).map(|lane| lane.name).unwrap_or_default();
        record(connection, id, "status", &old, &lane.name, actor)?;
    }
    end_claim_if_finished(connection, &moved, actor)?;
    db::task(connection, id)
}

/// Saves name, notes, key, icon, color, and theme (`ProjectStore::update_project`).
fn updated_project(connection: &Connection, project: Project) -> Result<Project, CoreError> {
    let name = required_text(&project.name, "Project name")?;
    let key = normalized_key(&project.key)?;
    let saved = db::project(connection, &project.id)?;
    if db::key_is_taken(connection, &key, &project.id)? {
        return Err(CoreError::invalid(format!("Another project already uses the key {key}.")));
    }
    let updated = Project {
        name,
        key,
        notes: project.notes,
        // An empty icon is no icon: the app shows a dot, like Arc's spaces without one.
        icon: project.icon.trim().to_string(),
        color: if project.color.trim().is_empty() { saved.color.clone() } else { project.color },
        theme_colors: normalized_theme_colors(&project.theme_colors)?,
        theme_mode: project.theme_mode,
        theme_intensity: project.theme_intensity.clamp(0, 100),
        theme_grain: project.theme_grain.clamp(0, 100),
        ..saved
    };
    db::upsert_project(connection, &updated)?;
    Ok(updated)
}

/// A repository path as typed, checked to be a Git repository; empty is none.
fn repository_path(path: Option<String>) -> Result<Option<String>, CoreError> {
    path.filter(|p| !p.trim().is_empty()).map(|p| crate::git::repository(p.trim())).transpose()
}

/// Links a project to a checked repository path, or unlinks it when there is none.
fn linked_repository(connection: &Connection, project_id: &str, path: Option<String>) -> Result<(), CoreError> {
    if let Some(path) = path {
        connection.execute("INSERT INTO project_repository(project_id, path) VALUES (?1, ?2) ON CONFLICT(project_id) DO UPDATE SET path=excluded.path", [project_id, path.as_str()])?;
    } else {
        connection.execute("DELETE FROM project_repository WHERE project_id = ?1", [project_id])?;
    }
    Ok(())
}

fn new_label(connection: &Connection, project_id: String, name: &str, color: String) -> Result<TaskLabel, CoreError> {
    let name = required_text(name, "Label name")?;
    if !db::project_exists(connection, &project_id)? {
        return Err(CoreError::not_found(&project_id));
    }
    let label = TaskLabel {
        id: db::new_id(),
        sort_order: db::next_label_order(connection, &project_id)?,
        project_id,
        name,
        color,
    };
    db::upsert_label(connection, &label)?;
    Ok(label)
}

fn updated_label(connection: &Connection, label: TaskLabel) -> Result<TaskLabel, CoreError> {
    let name = required_text(&label.name, "Label name")?;
    let updated = TaskLabel { name, color: label.color, ..db::label(connection, &label.id)? };
    db::upsert_label(connection, &updated)?;
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MAX_ASSIGNEE_NAME, ThemeMode};

    fn store() -> Arc<ProjectStore> {
        ProjectStore::open(IN_MEMORY.into()).unwrap()
    }

    fn lane(store: &ProjectStore, project: &Project, status: TaskStatus) -> Lane {
        store.lanes(project.id.clone()).unwrap().into_iter().find(|lane| lane.status == status).unwrap()
    }

    fn titles_in(store: &ProjectStore, lane: &Lane) -> Vec<String> {
        store
            .tasks(lane.project_id.clone())
            .unwrap()
            .into_iter()
            .filter(|task| task.lane_id == lane.id)
            .map(|task| task.title)
            .collect()
    }

    fn lane_names(store: &ProjectStore, project: &Project) -> Vec<String> {
        store.lanes(project.id.clone()).unwrap().into_iter().map(|lane| lane.name).collect()
    }

    #[test]
    fn git_reference_is_immutable_offline_and_survives_export() {
        let store = store();
        let project = store.create_project("Test".into()).unwrap();
        let (path, id) = crate::git::test_repository();
        store.set_project_repository(project.id.clone(), Some(path.clone())).unwrap();
        let mut task = store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Ship".into(), false).unwrap();
        let claimed = store.claim_task(task.id.clone(), "agent".into(), None, false).unwrap();
        task.commit_id = Some(id[..7].into());
        task = store.update_task(task).unwrap();
        assert_eq!(task.agent_claim, claimed.agent_claim);
        assert_eq!(store.tasks(project.id.clone()).unwrap()[0].agent_claim, claimed.agent_claim);
        store.release_task(task.id.clone(), Some(claimed.agent), Some(claimed.agent_claim)).unwrap();
        assert_eq!(task.commit_id.as_deref(), Some(id.as_str()));
        assert_eq!(task.commit_date.as_deref(), Some("2026-12-06T12:34:56+05:30"));
        let mut legacy: serde_json::Value = serde_json::from_str(&store.export_json().unwrap()).unwrap();
        legacy["version"] = 9.into();
        let old_task = legacy["tasks"][0].as_object_mut().unwrap();
        old_task.remove("commit_id");
        old_task.remove("commit_date");
        store.import_json(legacy.to_string(), ImportMode::Merge).unwrap();
        let merged = store.tasks(project.id.clone()).unwrap().remove(0);
        assert_eq!(merged.commit_id, task.commit_id);
        assert_eq!(merged.commit_date, task.commit_date);
        let mut forged = task.clone();
        forged.commit_date = Some("2020-01-01T00:00:00+00:00".into());
        assert!(store.update_task(forged).is_err());
        store.set_project_repository(project.id.clone(), None).unwrap();
        std::fs::remove_dir_all(path).unwrap();
        task.title = "Still editable offline".into();
        task = store.update_task(task).unwrap();
        let done = store.set_task_status(task.id.clone(), TaskStatus::Done).unwrap();
        assert_eq!(done.commit_date, task.commit_date);
        let imported = ProjectStore::open(IN_MEMORY.into()).unwrap();
        imported.import_json(store.export_json().unwrap(), ImportMode::Replace).unwrap();
        assert_eq!(imported.tasks(project.id.clone()).unwrap()[0], done);
        assert!(imported.project_repository(project.id).unwrap().is_none());
        let mut cleared = done;
        cleared.commit_id = None;
        let cleared = store.update_task(cleared).unwrap();
        assert!(cleared.commit_date.is_none());
        let history = store.task_history(task.id).unwrap();
        assert_eq!(history.iter().filter(|change| change.field == "commit ID").count(), 2);
    }

    /// A project with one To Do task.
    fn project_with_task(store: &ProjectStore, name: &str) -> (Project, TaskItem) {
        let project = store.create_project(name.into()).unwrap();
        let todo = lane(store, &project, TaskStatus::Todo);
        let task = store.create_task(todo.id, "Ship".into(), false).unwrap();
        (project, task)
    }

    /// Rewrites when the task was created and when each of its changes happened.
    fn set_times(store: &ProjectStore, task_id: &str, created_at: i64, changed_at: i64) {
        let connection = store.connection();
        let task = "UPDATE task SET created_at = ?1 WHERE id = ?2";
        let changes = "UPDATE task_change SET at = ?1 WHERE task_id = ?2";
        connection.execute(task, rusqlite::params![created_at, task_id]).unwrap();
        assert_ne!(connection.execute(changes, rusqlite::params![changed_at, task_id]).unwrap(), 0);
    }

    #[test]
    fn task_activity_leaves_out_archived_tasks_and_other_projects() {
        let store = store();
        let (project, task) = project_with_task(&store, "Website");
        let todo = lane(&store, &project, TaskStatus::Todo);
        let archived = store.create_task(todo.id, "Old".into(), false).unwrap();
        store.archive_task(archived.id).unwrap();
        project_with_task(&store, "Book");

        let activity = store.task_activity(project.id).unwrap();

        assert_eq!(activity.into_keys().collect::<Vec<_>>(), [task.id]);
    }

    #[test]
    fn task_activity_is_the_newest_change() {
        let store = store();
        let (project, task) = project_with_task(&store, "Website");
        store.set_task_status(task.id.clone(), TaskStatus::Doing).unwrap();
        set_times(&store, &task.id, 1_000, 2_000);
        let newest = "UPDATE task_change SET at = 3000 WHERE task_id = ?1 AND field <> 'created'";
        assert_ne!(store.connection().execute(newest, [&task.id]).unwrap(), 0);

        assert_eq!(store.task_activity(project.id).unwrap()[&task.id], 3_000);
    }

    #[test]
    fn task_activity_falls_back_to_the_creation_time_without_history() {
        let store = store();
        let (project, task) = project_with_task(&store, "Website");
        set_times(&store, &task.id, 5_000, 6_000);
        store.connection().execute("DELETE FROM task_change WHERE task_id = ?1", [&task.id]).unwrap();

        assert_eq!(store.task_activity(project.id).unwrap()[&task.id], 5_000);
    }

    #[test]
    fn task_activity_is_never_before_the_creation_time() {
        let store = store();
        let (project, task) = project_with_task(&store, "Website");
        set_times(&store, &task.id, 5_000, 4_000);

        assert_eq!(store.task_activity(project.id).unwrap()[&task.id], 5_000);
    }

    #[test]
    fn task_activity_of_an_unknown_project_is_empty() {
        let store = store();
        project_with_task(&store, "Website");

        assert!(store.task_activity("missing".into()).unwrap().is_empty());
        assert!(store.task_activity(String::new()).unwrap().is_empty());
    }

    #[test]
    fn creates_and_lists_projects_in_order() {
        let store = store();
        store.create_project("  Website ".into()).unwrap();
        store.create_project("Book".into()).unwrap();
        let names: Vec<_> = store.projects(false).unwrap().into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["Website", "Book"]);
    }

    #[test]
    fn new_project_gets_default_lanes() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let lanes = store.lanes(project.id).unwrap();
        let shape: Vec<_> = lanes.iter().map(|lane| (lane.name.as_str(), lane.status)).collect();
        assert_eq!(
            shape,
            [
                ("Backlog", TaskStatus::Backlog),
                ("To Do", TaskStatus::Todo),
                ("In Progress", TaskStatus::Doing),
                ("Done", TaskStatus::Done)
            ]
        );
    }

    #[test]
    fn rejects_blank_names_and_titles() {
        let store = store();
        assert!(matches!(store.create_project("  ".into()), Err(CoreError::InvalidInput { .. })));
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        assert!(matches!(store.create_task(todo.id.clone(), "".into(), true), Err(CoreError::InvalidInput { .. })));
        assert!(matches!(store.rename_lane(todo.id, " ".into()), Err(CoreError::InvalidInput { .. })));
        assert!(matches!(store.rename_project(project.id, " ".into()), Err(CoreError::InvalidInput { .. })));
    }

    #[test]
    fn new_tasks_go_on_top_with_the_lane_status() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let backlog = lane(&store, &project, TaskStatus::Backlog);
        let first = store.create_task(backlog.id.clone(), "First".into(), true).unwrap();
        store.create_task(backlog.id.clone(), "Second".into(), true).unwrap();
        assert_eq!(first.status, TaskStatus::Backlog);
        assert_eq!(first.priority, Priority::NoPriority);
        assert_eq!(titles_in(&store, &backlog), ["Second", "First"]);
    }

    #[test]
    fn create_task_in_unknown_lane_fails() {
        let store = store();
        assert!(matches!(store.create_task("missing".into(), "Task".into(), true), Err(CoreError::NotFound { .. })));
    }

    #[test]
    fn moving_a_task_sets_status_order_and_completion() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let done = lane(&store, &project, TaskStatus::Done);
        let a = store.create_task(todo.id.clone(), "A".into(), true).unwrap();
        store.create_task(done.id.clone(), "Shipped".into(), true).unwrap();

        let moved = store.move_task(a.id.clone(), done.id.clone(), 1).unwrap();
        assert_eq!(moved.status, TaskStatus::Done);
        assert!(moved.completed_at.is_some());
        assert_eq!(titles_in(&store, &done), ["Shipped", "A"]);

        let back = store.move_task(a.id, todo.id.clone(), 0).unwrap();
        assert_eq!(back.status, TaskStatus::Todo);
        assert_eq!(back.completed_at, None);
        assert_eq!(titles_in(&store, &todo), ["A"]);
    }

    #[test]
    fn reorders_within_a_lane() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        for title in ["C", "B", "A"] {
            store.create_task(todo.id.clone(), title.into(), true).unwrap();
        }
        let a = store.tasks(project.id.clone()).unwrap().into_iter().find(|t| t.title == "A").unwrap();
        store.move_task(a.id.clone(), todo.id.clone(), 2).unwrap();
        assert_eq!(titles_in(&store, &todo), ["B", "C", "A"]);
        store.move_task(a.id, todo.id.clone(), 99).unwrap();
        assert_eq!(titles_in(&store, &todo), ["B", "C", "A"]);
    }

    #[test]
    fn tasks_cannot_move_to_another_projects_lane() {
        let store = store();
        let website = store.create_project("Website".into()).unwrap();
        let book = store.create_project("Book".into()).unwrap();
        let task = store.create_task(lane(&store, &website, TaskStatus::Todo).id, "A".into(), true).unwrap();
        let result = store.move_task(task.id, lane(&store, &book, TaskStatus::Todo).id, 0);
        assert!(matches!(result, Err(CoreError::InvalidInput { .. })));
    }

    #[test]
    fn set_task_status_moves_to_the_first_matching_lane() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let task = store.create_task(lane(&store, &project, TaskStatus::Backlog).id, "A".into(), true).unwrap();
        let done = store.set_task_status(task.id.clone(), TaskStatus::Done).unwrap();
        assert_eq!(done.lane_id, lane(&store, &project, TaskStatus::Done).id);
        assert!(done.completed_at.is_some());

        let in_progress = lane(&store, &project, TaskStatus::Doing);
        store.delete_lane(in_progress.id, lane(&store, &project, TaskStatus::Todo).id).unwrap();
        let result = store.set_task_status(task.id, TaskStatus::Doing);
        assert!(matches!(result, Err(CoreError::InvalidInput { .. })));
    }

    #[test]
    fn new_lanes_go_before_done_and_never_become_a_second_backlog() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        store.create_lane(project.id.clone(), "Review".into(), TaskStatus::Doing).unwrap();
        store.create_lane(project.id.clone(), "Released".into(), TaskStatus::Done).unwrap();
        assert_eq!(lane_names(&store, &project), ["Backlog", "To Do", "In Progress", "Review", "Done", "Released"]);
        let result = store.create_lane(project.id.clone(), "Ideas".into(), TaskStatus::Backlog);
        assert!(matches!(result, Err(CoreError::InvalidInput { .. })));
        let backlog = lane(&store, &project, TaskStatus::Backlog);
        assert!(matches!(store.set_lane_status(backlog.id, TaskStatus::Todo), Err(CoreError::InvalidInput { .. })));
    }

    #[test]
    fn moving_a_lane_keeps_the_backlog_first() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let done = lane(&store, &project, TaskStatus::Done);
        store.move_lane(done.id, 0).unwrap();
        assert_eq!(lane_names(&store, &project), ["Backlog", "Done", "To Do", "In Progress"]);
        let backlog = lane(&store, &project, TaskStatus::Backlog);
        assert!(matches!(store.move_lane(backlog.id, 2), Err(CoreError::InvalidInput { .. })));
    }

    #[test]
    fn lane_status_change_updates_its_tasks() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let review = store.create_lane(project.id.clone(), "Review".into(), TaskStatus::Doing).unwrap();
        let task = store.create_task(review.id.clone(), "A".into(), true).unwrap();
        assert_eq!(task.status, TaskStatus::Doing);
        store.set_lane_status(review.id, TaskStatus::Done).unwrap();
        let updated = store.tasks(project.id).unwrap().remove(0);
        assert_eq!(updated.status, TaskStatus::Done);
        assert!(updated.completed_at.is_some());
    }

    #[test]
    fn deleting_a_lane_moves_its_tasks() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let doing = lane(&store, &project, TaskStatus::Doing);
        store.create_task(todo.id.clone(), "Planned".into(), true).unwrap();
        store.create_task(doing.id.clone(), "Started".into(), true).unwrap();

        store.delete_lane(doing.id.clone(), todo.id.clone()).unwrap();

        assert_eq!(titles_in(&store, &todo), ["Planned", "Started"]);
        assert!(store.tasks(project.id.clone()).unwrap().iter().all(|t| t.status == TaskStatus::Todo));
        assert_eq!(lane_names(&store, &project), ["Backlog", "To Do", "Done"]);
        let backlog = lane(&store, &project, TaskStatus::Backlog);
        assert!(matches!(store.delete_lane(backlog.id.clone(), todo.id.clone()), Err(CoreError::InvalidInput { .. })));
        assert!(matches!(store.delete_lane(todo.id.clone(), todo.id), Err(CoreError::InvalidInput { .. })));
    }

    #[test]
    fn deleting_a_project_deletes_its_lanes_and_tasks() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let task = store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Draft".into(), true).unwrap();
        store.delete_project(project.id.clone()).unwrap();
        assert!(store.projects(true).unwrap().is_empty());
        assert!(store.lanes(project.id).unwrap().is_empty());
        assert!(matches!(store.delete_task(task.id), Err(CoreError::NotFound { .. })));
    }

    #[test]
    fn update_task_saves_edits_but_not_lane_or_status() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let task = store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Draft".into(), true).unwrap();
        let edited = TaskItem {
            title: " Final copy ".into(),
            notes: "Two pages".into(),
            priority: Priority::High,
            due_date: Some("2026-11-20".into()),
            status: TaskStatus::Done,
            lane_id: "elsewhere".into(),
            ..task.clone()
        };
        let saved = store.update_task(edited).unwrap();
        assert_eq!(saved.title, "Final copy");
        assert_eq!(saved.priority, Priority::High);
        assert_eq!((saved.status, saved.lane_id.as_str()), (TaskStatus::Todo, task.lane_id.as_str()));
        let invalid = TaskItem { due_date: Some("2026-02-30".into()), ..task };
        assert!(matches!(store.update_task(invalid), Err(CoreError::InvalidInput { .. })));
    }

    #[test]
    fn archived_projects_are_listed_only_when_asked() {
        let store = store();
        store.create_project("Active".into()).unwrap();
        let archived = store.create_project("Archived".into()).unwrap();
        store.set_project_archived(archived.id, true).unwrap();
        assert_eq!(store.projects(false).unwrap().len(), 1);
        assert_eq!(store.projects(true).unwrap().len(), 2);
    }

    #[test]
    fn data_survives_reopening_the_file() {
        let dir = std::env::temp_dir().join(format!("openboard-test-{}", db::new_id()));
        let path = dir.join("store.sqlite").to_string_lossy().into_owned();
        let task = {
            let store = ProjectStore::open(path.clone()).unwrap();
            let project = store.create_project("Website".into()).unwrap();
            store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Draft".into(), true).unwrap()
        };
        let reopened = ProjectStore::open(path).unwrap();
        let project = reopened.projects(false).unwrap().remove(0);
        assert_eq!(reopened.tasks(project.id).unwrap(), vec![task]);
        // Windows can't delete a file that's still open.
        drop(reopened);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn upgrading_a_version_one_store_puts_tasks_in_matching_lanes() {
        let dir = std::env::temp_dir().join(format!("openboard-test-{}", db::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("store.sqlite").to_string_lossy().into_owned();
        {
            let connection = Connection::open(&path).unwrap();
            db::create_version_one_schema(&connection).unwrap();
            connection
                .execute_batch(
                    "INSERT INTO project VALUES ('p1', 'Old', '', 0, 1, 1);
                     INSERT INTO task VALUES ('t1', 'p1', 'Plan', '', 'todo', 'normal', NULL, 1, 1, NULL);
                     INSERT INTO task VALUES ('t2', 'p1', 'Build', '', 'doing', 'high', '2026-11-20', 2, 1, NULL);
                     INSERT INTO task VALUES ('t3', 'p1', 'Ship', '', 'done', 'low', NULL, 3, 1, 5);",
                )
                .unwrap();
        }
        let store = ProjectStore::open(path).unwrap();
        let project = store.projects(false).unwrap().remove(0);
        assert_eq!(lane_names(&store, &project), ["Backlog", "To Do", "In Progress", "Done"]);
        assert_eq!(titles_in(&store, &lane(&store, &project, TaskStatus::Todo)), ["Plan"]);
        assert_eq!(titles_in(&store, &lane(&store, &project, TaskStatus::Doing)), ["Build"]);
        let shipped = store.tasks(project.id.clone()).unwrap().into_iter().find(|t| t.id == "t3").unwrap();
        assert_eq!((shipped.status, shipped.completed_at), (TaskStatus::Done, Some(5)));

        assert_eq!((project.key.as_str(), project.icon.as_str()), ("OLD", crate::model::DEFAULT_PROJECT_ICON));
        let tasks = store.tasks(project.id.clone()).unwrap();
        let by_id = |id: &str| tasks.iter().find(|t| t.id == id).unwrap().clone();
        assert_eq!([by_id("t1").number, by_id("t2").number, by_id("t3").number], [1, 2, 3]);
        assert_eq!(by_id("t1").priority, Priority::NoPriority);
        assert_eq!(by_id("t2").priority, Priority::High);
        let next = store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Next".into(), true).unwrap();
        assert_eq!(next.number, 4);
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn projects_get_unique_keys_and_task_numbers_are_never_reused() {
        let store = store();
        let first = store.create_project("Website".into()).unwrap();
        let second = store.create_project("Web".into()).unwrap();
        assert_eq!((first.key.as_str(), second.key.as_str()), ("WEB", "WEB2"));
        assert_ne!(first.color, second.color);

        let todo = lane(&store, &first, TaskStatus::Todo);
        let one = store.create_task(todo.id.clone(), "One".into(), false).unwrap();
        let two = store.create_task(todo.id.clone(), "Two".into(), false).unwrap();
        assert_eq!((one.number, two.number), (1, 2));
        assert_eq!(titles_in(&store, &todo), ["One", "Two"]);
        store.delete_task(two.id).unwrap();
        assert_eq!(store.create_task(todo.id, "Three".into(), true).unwrap().number, 3);
    }

    #[test]
    fn update_project_validates_and_normalizes_the_key() {
        let store = store();
        let website = store.create_project("Website".into()).unwrap();
        let book = store.create_project("Book".into()).unwrap();
        let updated = store
            .update_project(Project {
                key: " site ".into(),
                icon: "globe".into(),
                color: "teal".into(),
                ..website.clone()
            })
            .unwrap();
        assert_eq!((updated.key.as_str(), updated.icon.as_str(), updated.color.as_str()), ("SITE", "globe", "teal"));
        assert!(store.update_project(Project { key: "boo".into(), ..book.clone() }).is_ok());
        assert!(matches!(
            store.update_project(Project { key: "SITE".into(), ..book }),
            Err(CoreError::InvalidInput { .. })
        ));
        assert!(matches!(
            store.update_project(Project { key: "1X".into(), ..website }),
            Err(CoreError::InvalidInput { .. })
        ));
    }

    #[test]
    fn project_theme_is_saved_and_clamped() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        assert!(project.theme_colors.is_empty());
        assert_eq!((project.theme_mode, project.theme_intensity, project.theme_grain), (ThemeMode::Auto, 50, 0));
        let updated = store
            .update_project(Project {
                theme_colors: vec![" #a1b2c3 ".into(), "#000000".into()],
                theme_mode: ThemeMode::Dark,
                theme_intensity: 140,
                theme_grain: -3,
                ..project.clone()
            })
            .unwrap();
        assert_eq!(updated.theme_colors, ["#A1B2C3", "#000000"]);
        assert_eq!((updated.theme_mode, updated.theme_intensity, updated.theme_grain), (ThemeMode::Dark, 100, 0));
        let listed = store.projects(false).unwrap().remove(0);
        assert_eq!((listed.theme_colors, listed.theme_mode), (updated.theme_colors, ThemeMode::Dark));
    }

    #[test]
    fn theme_colors_must_be_hex_and_at_most_three() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let with = |colors: &[&str]| Project {
            theme_colors: colors.iter().map(|c| c.to_string()).collect(),
            ..project.clone()
        };
        for bad in [&["red"][..], &["#12345"], &["#12345G"], &["#111111", "#222222", "#333333", "#444444"]] {
            assert!(matches!(store.update_project(with(bad)), Err(CoreError::InvalidInput { .. })), "{bad:?}");
        }
        assert!(store.update_project(with(&["#111111", "#222222", "#333333"])).is_ok());
    }

    #[test]
    fn projects_move_among_active_projects() {
        let store = store();
        let a = store.create_project("A".into()).unwrap();
        let b = store.create_project("B".into()).unwrap();
        let c = store.create_project("C".into()).unwrap();
        let archived = store.create_project("Old".into()).unwrap();
        store.set_project_archived(archived.id.clone(), true).unwrap();

        let names = |projects: Vec<Project>| projects.into_iter().map(|p| p.name).collect::<Vec<_>>();
        assert_eq!(names(store.move_project(c.id.clone(), 0).unwrap()), ["C", "A", "B"]);
        assert_eq!(names(store.move_project(c.id.clone(), 9).unwrap()), ["A", "B", "C"]);
        assert_eq!(names(store.move_project(a.id.clone(), 1).unwrap()), ["B", "A", "C"]);
        assert_eq!(names(store.projects(true).unwrap()), ["B", "A", "C", "Old"]);
        assert!(matches!(store.move_project(archived.id, 0), Err(CoreError::InvalidInput { .. })));
        let _ = b;
    }

    #[test]
    fn labels_belong_to_one_project() {
        let store = store();
        let website = store.create_project("Website".into()).unwrap();
        let book = store.create_project("Book".into()).unwrap();
        let bug = store.create_label(website.id.clone(), "Bug".into(), "red".into()).unwrap();
        let idea = store.create_label(website.id.clone(), "Idea".into(), "yellow".into()).unwrap();
        let other = store.create_label(book.id.clone(), "Chapter".into(), "blue".into()).unwrap();
        let task = store.create_task(lane(&store, &website, TaskStatus::Todo).id, "Fix".into(), true).unwrap();

        let labeled = store.set_task_labels(task.id.clone(), vec![idea.id.clone(), bug.id.clone()]).unwrap();
        let mut expected = vec![bug.id.clone(), idea.id.clone()];
        expected.sort();
        assert_eq!(labeled.label_ids, expected);
        assert!(matches!(store.set_task_labels(task.id.clone(), vec![other.id]), Err(CoreError::InvalidInput { .. })));

        let renamed = store.update_label(TaskLabel { name: "Defect".into(), ..bug.clone() }).unwrap();
        assert_eq!(renamed.name, "Defect");
        store.delete_label(bug.id).unwrap();
        assert_eq!(store.tasks(website.id.clone()).unwrap()[0].label_ids, vec![idea.id]);
        assert_eq!(store.labels(website.id).unwrap().len(), 1);
    }

    #[test]
    fn update_task_keeps_labels() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let label = store.create_label(project.id.clone(), "Bug".into(), "red".into()).unwrap();
        let task = store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Fix".into(), true).unwrap();
        let labeled = store.set_task_labels(task.id, vec![label.id.clone()]).unwrap();
        let saved = store.update_task(TaskItem { priority: Priority::Urgent, label_ids: vec![], ..labeled }).unwrap();
        assert_eq!((saved.priority, saved.label_ids), (Priority::Urgent, vec![label.id]));
    }

    #[test]
    fn tasks_join_cycles_and_modules_of_their_own_project() {
        let store = store();
        let website = store.create_project("Website".into()).unwrap();
        let book = store.create_project("Book".into()).unwrap();
        let sprint = store
            .create_cycle(website.id.clone(), "Sprint 1".into(), "2026-11-16".into(), "2026-11-29".into())
            .unwrap();
        let launch = store.create_module(website.id.clone(), " Launch ".into(), "First release".into()).unwrap();
        let other = store.create_module(book.id.clone(), "Draft".into(), String::new()).unwrap();
        let task = store.create_task(lane(&store, &website, TaskStatus::Todo).id, "Copy".into(), true).unwrap();
        assert_eq!(launch.name, "Launch");

        let planned = store
            .update_task(TaskItem {
                kind: TaskKind::Feature,
                cycle_id: Some(sprint.id.clone()),
                module_id: Some(launch.id.clone()),
                ..task.clone()
            })
            .unwrap();
        assert_eq!((planned.kind, planned.cycle_id.clone()), (TaskKind::Feature, Some(sprint.id.clone())));
        let wrong = store.update_task(TaskItem { module_id: Some(other.id), ..planned.clone() });
        assert!(matches!(wrong, Err(CoreError::InvalidInput { .. })));

        store.delete_cycle(sprint.id).unwrap();
        store.delete_module(launch.id).unwrap();
        let kept = store.tasks(website.id).unwrap().remove(0);
        assert_eq!((kept.cycle_id, kept.module_id, kept.kind), (None, None, TaskKind::Feature));
    }

    #[test]
    fn cycles_need_a_name_and_ordered_dates() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let backwards =
            store.create_cycle(project.id.clone(), "Sprint".into(), "2026-11-20".into(), "2026-11-10".into());
        assert!(matches!(backwards, Err(CoreError::InvalidInput { .. })));
        let cycle =
            store.create_cycle(project.id.clone(), "Sprint".into(), "2026-11-10".into(), "2026-11-10".into()).unwrap();
        let renamed =
            store.update_cycle(Cycle { name: "Week 46".into(), end_date: "2026-11-16".into(), ..cycle }).unwrap();
        assert_eq!((renamed.name.as_str(), renamed.end_date.as_str()), ("Week 46", "2026-11-16"));
        assert_eq!(store.cycles(project.id).unwrap(), vec![renamed]);
    }

    #[test]
    fn search_finds_titles_and_ids_in_active_projects() {
        let store = store();
        let website = store.create_project("Website".into()).unwrap();
        let archived = store.create_project("Old".into()).unwrap();
        let todo = lane(&store, &website, TaskStatus::Todo);
        store.create_task(todo.id.clone(), "Write 100% better copy".into(), true).unwrap();
        store.create_task(todo.id.clone(), "Fix the header".into(), true).unwrap();
        store.create_task(lane(&store, &archived, TaskStatus::Todo).id, "Fix old header".into(), true).unwrap();
        store.set_project_archived(archived.id, true).unwrap();

        let titles = |query: &str| -> Vec<String> {
            store.search_tasks(query.into(), 10).unwrap().into_iter().map(|t| t.title).collect()
        };
        assert_eq!(titles("header"), ["Fix the header"]);
        assert_eq!(titles("web-2"), ["Fix the header"]);
        assert_eq!(titles("100%"), ["Write 100% better copy"]);
        assert!(titles("  ").is_empty());
    }

    #[test]
    fn search_index_refreshes_after_local_and_external_edits() {
        let path = std::env::temp_dir().join(format!("openboard-search-{}.sqlite", uuid::Uuid::new_v4()));
        let path = path.to_string_lossy().into_owned();
        let reader = ProjectStore::open(path.clone()).unwrap();
        let project = reader.create_project("Website".into()).unwrap();
        let todo = lane(&reader, &project, TaskStatus::Todo);
        let task = reader.create_task(todo.id, "First title".into(), false).unwrap();
        assert_eq!(reader.search_tasks("first title".into(), 10).unwrap(), vec![task.clone()]);

        let task = reader.update_task(TaskItem { title: "Local edit".into(), ..task }).unwrap();
        assert!(reader.search_tasks("first title".into(), 10).unwrap().is_empty());
        assert_eq!(reader.search_tasks("local edit".into(), 10).unwrap(), vec![task.clone()]);

        let writer = ProjectStore::open(path.clone()).unwrap();
        let task = writer.update_task(TaskItem { title: "External edit".into(), ..task }).unwrap();
        assert!(reader.search_tasks("local edit".into(), 10).unwrap().is_empty());
        assert_eq!(reader.search_tasks("external edit".into(), 10).unwrap(), vec![task]);
        drop(writer);
        drop(reader);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn an_editor_saves_only_what_it_changed() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let task =
            store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Contact page".into(), false).unwrap();
        // An agent (or the board) sets the priority while the panel still shows the old one.
        store.update_task(TaskItem { priority: Priority::High, ..task.clone() }).unwrap();
        let draft = TaskItem { title: "Contact page copy".into(), ..task.clone() };
        let saved = store.update_task_from(task.clone(), draft).unwrap();
        assert_eq!((saved.title.as_str(), saved.priority), ("Contact page copy", Priority::High));
        let history = store.task_history(task.id).unwrap();
        assert_eq!(history.iter().filter(|c| c.field == "priority").count(), 1, "the priority isn't put back");
    }

    #[test]
    fn quick_text_edits_make_one_history_entry() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let task =
            store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Contact page".into(), false).unwrap();
        let mut edited = task.clone();
        for title in ["Contact page c", "Contact page co", "Contact page copy"] {
            edited = store.update_task(TaskItem { title: title.into(), ..edited }).unwrap();
        }
        edited = store.update_task(TaskItem { priority: Priority::High, ..edited }).unwrap();
        edited = store.update_task(TaskItem { notes: "Short".into(), ..edited }).unwrap();
        store.update_task(TaskItem { notes: "".into(), ..edited }).unwrap();

        let history: Vec<(String, String, String)> =
            store.task_history(task.id).unwrap().into_iter().map(|c| (c.field, c.old_value, c.new_value)).collect();
        let row = |f: &str, o: &str, n: &str| (f.to_string(), o.to_string(), n.to_string());
        // Newest first: the notes typed and erased leave nothing; the title is one change.
        assert_eq!(history[0], row("priority", "No priority", "High"));
        assert_eq!(history[1], row("title", "Contact page", "Contact page copy"));
        assert_eq!(history[2].0, "created");
        assert_eq!(history.len(), 3);
    }

    #[test]
    fn search_matches_every_word_anywhere_and_ranks_ids_and_titles_first() {
        let store = store();
        let website = store.create_project("Website".into()).unwrap();
        let book = store.create_project("Book".into()).unwrap();
        let todo = lane(&store, &website, TaskStatus::Todo);
        let about = store.create_task(todo.id.clone(), "Write the About page".into(), false).unwrap();
        let post = store.create_task(todo.id.clone(), "Post about the move".into(), false).unwrap();
        let notes = store.create_task(todo.id.clone(), "Polish".into(), false).unwrap();
        store.update_task(TaskItem { notes: "Mention the about page".into(), ..notes }).unwrap();
        let label = store.create_label(website.id.clone(), "Design".into(), "pink".into()).unwrap();
        store.set_task_labels(post.id.clone(), vec![label.id]).unwrap();
        let chapter =
            store.create_task(lane(&store, &book, TaskStatus::Todo).id, "Пишу главу о Токио".into(), false).unwrap();
        store.create_module(book.id.clone(), "Draft".into(), "First pass".into()).unwrap();

        let titles = |query: &str| -> Vec<String> {
            store.search(query.into(), 10).unwrap().tasks.into_iter().map(|t| t.title).collect()
        };
        // Word order doesn't matter; titles beat notes.
        assert_eq!(titles("page about"), ["Write the About page", "Polish"]);
        // A word may match a label or the project name, but one has to hit the task itself.
        assert_eq!(titles("design move"), ["Post about the move"]);
        // Equal matches: newer first.
        assert_eq!(titles("website about"), ["Post about the move", "Write the About page", "Polish"]);
        assert!(titles("website").is_empty());
        // Case-insensitive beyond ASCII, across projects.
        assert_eq!(titles("токио"), [chapter.title.as_str()]);
        // Exact ids win.
        assert_eq!(titles(&format!("{}-{}", website.key.to_lowercase(), about.number))[0], "Write the About page");

        let results = store.search("book".into(), 10).unwrap();
        assert_eq!(results.projects.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Book"]);
        assert_eq!(store.search("draft".into(), 10).unwrap().modules.len(), 1);
        assert_eq!(store.search("book draft".into(), 10).unwrap().modules.len(), 1);
        assert!(store.search("website draft".into(), 10).unwrap().modules.is_empty());
    }

    #[test]
    fn new_project_form_creates_everything_at_once() {
        let store = store();
        let first = store.create_project("Website".into()).unwrap();
        assert_eq!(store.suggest_project_key("Web stuff".into()).unwrap(), "WS");
        assert_eq!(store.suggest_project_key("Website".into()).unwrap(), "WEB2");

        let draft = NewProject {
            name: "  Garden  ".into(),
            key: "grd".into(),
            icon: "leaf".into(),
            color: "green".into(),
            theme_colors: vec!["#aabbcc".into(), "#112233".into()],
            theme_mode: ThemeMode::Dark,
            theme_intensity: 140,
            theme_grain: -3,
        };
        let project = store.create_project_from(draft.clone()).unwrap();
        assert_eq!(
            (project.name.as_str(), project.key.as_str(), project.icon.as_str(), project.color.as_str()),
            ("Garden", "GRD", "leaf", "green")
        );
        assert_eq!(project.theme_colors, vec!["#AABBCC".to_string(), "#112233".to_string()]);
        assert_eq!((project.theme_mode, project.theme_intensity, project.theme_grain), (ThemeMode::Dark, 100, 0));
        assert_eq!(store.lanes(project.id.clone()).unwrap().len(), store.lanes(first.id.clone()).unwrap().len());

        // A taken key, a bad key, a bad theme, or no name is refused and creates nothing.
        let count = store.projects(true).unwrap().len();
        assert!(store.create_project_from(NewProject { name: "Other".into(), ..draft.clone() }).is_err());
        assert!(store.create_project_from(NewProject { key: "9X".into(), ..draft.clone() }).is_err());
        assert!(
            store
                .create_project_from(NewProject {
                    key: String::new(),
                    theme_colors: vec!["red".into()],
                    ..draft.clone()
                })
                .is_err()
        );
        assert!(
            store.create_project_from(NewProject { name: " ".into(), key: String::new(), ..draft.clone() }).is_err()
        );
        assert_eq!(store.projects(true).unwrap().len(), count);

        // An emoji is a fine icon and survives a round trip.
        let rocket = store
            .create_project_from(NewProject {
                name: "Rockets".into(),
                icon: "🚀".into(),
                key: String::new(),
                ..draft.clone()
            })
            .unwrap();
        assert_eq!(store.projects(false).unwrap().iter().find(|p| p.id == rocket.id).unwrap().icon, "🚀");

        // An empty key and color fall back to the defaults; an empty icon means no icon.
        let plain = store.create_project_from(NewProject::named("Garden".into())).unwrap();
        assert_eq!((plain.key.as_str(), plain.icon.as_str()), ("GAR", ""));
        assert!(!plain.color.is_empty());
    }

    #[test]
    fn removing_a_project_icon_leaves_none_and_survives_export() {
        let store = store();
        let mut project = store.create_project_from(NewProject::named("Garden".into())).unwrap();
        project.icon = String::new();
        assert_eq!(store.update_project(project.clone()).unwrap().icon, "");
        let exported = store.export_json().unwrap();
        store.import_json(exported, ImportMode::Replace).unwrap();
        assert_eq!(store.projects(false).unwrap().iter().find(|p| p.id == project.id).unwrap().icon, "");
    }

    #[test]
    fn pins_keep_their_order_and_go_with_their_items() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let other = store.create_project("Book".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let task = store.create_task(todo.id.clone(), "Fix the header".into(), false).unwrap();
        let cycle = store
            .create_cycle(project.id.clone(), "Sprint 1".into(), "2026-12-01".into(), "2026-12-14".into())
            .unwrap();
        let module = store.create_module(project.id.clone(), "Launch".into(), String::new()).unwrap();

        let task_pin = store.pin_item(PinKind::Task, task.id.clone()).unwrap();
        assert_eq!(store.pin_item(PinKind::Task, task.id.clone()).unwrap().id, task_pin.id);
        store.pin_item(PinKind::Cycle, cycle.id.clone()).unwrap();
        let module_pin = store.pin_item(PinKind::Module, module.id.clone()).unwrap();
        assert!(store.pin_item(PinKind::Task, "missing".into()).is_err());
        assert_eq!(store.pins(other.id.clone()).unwrap(), vec![]);

        let kinds = |pins: Vec<Pin>| pins.into_iter().map(|pin| pin.kind).collect::<Vec<_>>();
        assert_eq!(kinds(store.pins(project.id.clone()).unwrap()), [PinKind::Task, PinKind::Cycle, PinKind::Module]);
        assert_eq!(
            kinds(store.move_pin(module_pin.id.clone(), 0).unwrap()),
            [PinKind::Module, PinKind::Task, PinKind::Cycle]
        );

        store.unpin_item(PinKind::Cycle, cycle.id.clone()).unwrap();
        store.delete_task(task.id.clone()).unwrap();
        assert_eq!(kinds(store.pins(project.id.clone()).unwrap()), [PinKind::Module]);

        // Pins travel in the export file and land back in place.
        let json = store.export_json().unwrap();
        let copy = ProjectStore::open(IN_MEMORY.into()).unwrap();
        copy.import_json(json, ImportMode::Replace).unwrap();
        assert_eq!(copy.pins(project.id.clone()).unwrap(), store.pins(project.id.clone()).unwrap());
        store.delete_module(module.id.clone()).unwrap();
        assert!(store.pins(project.id.clone()).unwrap().is_empty());
    }

    #[test]
    fn archiving_hides_a_pin_and_restoring_brings_it_back() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let a = store.create_task(todo.id.clone(), "A".into(), false).unwrap();
        let t = store.create_task(todo.id.clone(), "T".into(), false).unwrap();
        let cycle = store
            .create_cycle(project.id.clone(), "Sprint 1".into(), "2026-12-01".into(), "2026-12-14".into())
            .unwrap();
        let module = store.create_module(project.id.clone(), "Launch".into(), String::new()).unwrap();
        store.pin_item(PinKind::Task, a.id.clone()).unwrap();
        let t_pin = store.pin_item(PinKind::Task, t.id.clone()).unwrap();
        store.pin_item(PinKind::Cycle, cycle.id.clone()).unwrap();
        store.pin_item(PinKind::Module, module.id.clone()).unwrap();
        let before = store.pins(project.id.clone()).unwrap();
        assert_eq!(before.len(), 4);
        let history_before = store.task_history(t.id.clone()).unwrap().len();

        store.archive_task(t.id.clone()).unwrap();
        let hidden = store.pins(project.id.clone()).unwrap();
        let kinds: Vec<PinKind> = hidden.iter().map(|pin| pin.kind).collect();
        assert_eq!(kinds, [PinKind::Task, PinKind::Cycle, PinKind::Module]);
        assert!(hidden.iter().all(|pin| pin.id != t_pin.id));
        assert_eq!(store.pin_item(PinKind::Task, t.id.clone()).unwrap().id, t_pin.id);
        assert_eq!(store.pins(project.id.clone()).unwrap(), hidden);

        store.restore_task(t.id.clone()).unwrap();
        let after = store.pins(project.id.clone()).unwrap();
        assert_eq!(after, before);
        let restored = after.iter().find(|pin| pin.id == t_pin.id).unwrap();
        assert_eq!(restored.sort_order, t_pin.sort_order);

        let fields: Vec<String> = store.task_history(t.id.clone()).unwrap().into_iter().map(|c| c.field).collect();
        assert_eq!(fields.len(), history_before + 2);
        assert_eq!(&fields[..2], ["restored", "archived"]);
    }

    #[test]
    fn unpin_and_delete_still_remove_a_pin() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let live = store.create_task(todo.id.clone(), "Live".into(), false).unwrap();
        let shelved = store.create_task(todo.id.clone(), "Shelved".into(), false).unwrap();
        let gone = store.create_task(todo.id.clone(), "Gone".into(), false).unwrap();
        let gone_archived = store.create_task(todo.id.clone(), "Gone archived".into(), false).unwrap();
        let pins: Vec<Pin> = [&live, &shelved, &gone, &gone_archived]
            .iter()
            .map(|task| store.pin_item(PinKind::Task, task.id.clone()).unwrap())
            .collect();

        store.unpin_item(PinKind::Task, live.id.clone()).unwrap();
        assert!(store.pins(project.id.clone()).unwrap().iter().all(|pin| pin.id != pins[0].id));

        store.archive_task(shelved.id.clone()).unwrap();
        store.unpin_item(PinKind::Task, shelved.id.clone()).unwrap();
        store.restore_task(shelved.id.clone()).unwrap();
        assert!(store.pins(project.id.clone()).unwrap().iter().all(|pin| pin.id != pins[1].id));
        store.unpin_item(PinKind::Task, shelved.id.clone()).unwrap();

        store.archive_task(gone_archived.id.clone()).unwrap();
        store.delete_task(gone.id.clone()).unwrap();
        store.delete_task(gone_archived.id.clone()).unwrap();
        assert!(store.pins(project.id.clone()).unwrap().is_empty());
        let json = store.export_json().unwrap();
        for pin in &pins {
            assert!(!json.contains(&pin.id));
        }
    }

    #[test]
    fn a_new_pin_goes_after_a_hidden_one() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let t = store.create_task(todo.id.clone(), "T".into(), false).unwrap();
        let n = store.create_task(todo.id.clone(), "New".into(), false).unwrap();
        let t_pin = store.pin_item(PinKind::Task, t.id.clone()).unwrap();
        store.archive_task(t.id.clone()).unwrap();

        let new_pin = store.pin_item(PinKind::Task, n.id.clone()).unwrap();
        assert!(new_pin.sort_order > t_pin.sort_order);
        assert_eq!(store.pins(project.id.clone()).unwrap(), std::slice::from_ref(&new_pin));
        store.restore_task(t.id.clone()).unwrap();
        assert_eq!(store.pins(project.id.clone()).unwrap(), [t_pin, new_pin]);
    }

    #[test]
    fn moving_a_pin_with_a_hidden_pin_present_keeps_orders_distinct() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let [a, t, b] = ["A", "T", "B"].map(|title| store.create_task(todo.id.clone(), title.into(), false).unwrap());
        let a_pin = store.pin_item(PinKind::Task, a.id.clone()).unwrap();
        let t_pin = store.pin_item(PinKind::Task, t.id.clone()).unwrap();
        let b_pin = store.pin_item(PinKind::Task, b.id.clone()).unwrap();
        store.archive_task(t.id.clone()).unwrap();

        let moved = store.move_pin(b_pin.id.clone(), 0).unwrap();
        assert_eq!(moved.iter().map(|pin| pin.id.clone()).collect::<Vec<_>>(), [b_pin.id.clone(), a_pin.id.clone()]);

        store.restore_task(t.id.clone()).unwrap();
        let all = store.pins(project.id.clone()).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].id, b_pin.id);
        assert!(all.iter().any(|pin| pin.id == t_pin.id));
        let mut orders: Vec<i64> = all.iter().map(|pin| pin.sort_order).collect();
        orders.dedup();
        assert_eq!(orders.len(), 3);
    }

    #[test]
    fn export_keeps_a_hidden_pin_and_import_restores_it_hidden() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let [a, t, b] = ["A", "T", "B"].map(|title| store.create_task(todo.id.clone(), title.into(), false).unwrap());
        for task in [&a, &t, &b] {
            store.pin_item(PinKind::Task, task.id.clone()).unwrap();
        }
        let before = store.pins(project.id.clone()).unwrap();
        store.archive_task(t.id.clone()).unwrap();

        let json = store.export_json().unwrap();
        assert!(json.contains(&before[1].id));
        let copy = ProjectStore::open(IN_MEMORY.into()).unwrap();
        copy.import_json(json, ImportMode::Replace).unwrap();
        assert_eq!(copy.pins(project.id.clone()).unwrap().len(), 2);
        copy.restore_task(t.id.clone()).unwrap();
        assert_eq!(copy.pins(project.id.clone()).unwrap(), before);
    }

    #[test]
    fn task_history_lists_each_change_newest_first() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let doing = lane(&store, &project, TaskStatus::Doing);
        let label = store.create_label(project.id.clone(), "Bug".into(), "red".into()).unwrap();
        let task = store.create_task(todo.id.clone(), "Fix header".into(), false).unwrap();

        store
            .update_task(TaskItem { title: "Fix the header".into(), priority: Priority::High, ..task.clone() })
            .unwrap();
        store.move_task(task.id.clone(), doing.id.clone(), 0).unwrap();
        store.move_task(task.id.clone(), doing.id.clone(), 0).unwrap();
        store.set_task_labels(task.id.clone(), vec![label.id.clone()]).unwrap();
        let unchanged = store.tasks(project.id.clone()).unwrap().into_iter().find(|t| t.id == task.id).unwrap();
        store.update_task(unchanged).unwrap();

        let history = store.task_history(task.id.clone()).unwrap();
        let rows: Vec<(String, String, String)> =
            history.iter().map(|c| (c.field.clone(), c.old_value.clone(), c.new_value.clone())).collect();
        let row = |f: &str, o: &str, n: &str| (f.to_string(), o.to_string(), n.to_string());
        let mut expected = [
            row("created", "", &todo.name),
            row("title", "Fix header", "Fix the header"),
            row("priority", "No priority", "High"),
            row("status", &todo.name, &doing.name),
            row("labels", "", "Bug"),
        ];
        expected.reverse();
        // Same-millisecond entries keep their order; the newest comes first.
        assert_eq!(rows.len(), expected.len());
        assert_eq!(rows.first(), expected.first());
        assert!(expected.iter().all(|e| rows.contains(e)));

        // History travels in the export file and goes with the task.
        let copy = ProjectStore::open(IN_MEMORY.into()).unwrap();
        copy.import_json(store.export_json().unwrap(), ImportMode::Replace).unwrap();
        assert_eq!(copy.task_history(task.id.clone()).unwrap(), history);
        store.delete_task(task.id.clone()).unwrap();
        assert!(store.task_history(task.id.clone()).unwrap().is_empty());
    }

    #[test]
    fn archived_tasks_leave_the_board_and_come_back() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let task = store.create_task(todo.id.clone(), "Old idea".into(), false).unwrap();
        store.create_task(todo.id.clone(), "Keep".into(), false).unwrap();
        let pin = store.pin_item(PinKind::Task, task.id.clone()).unwrap();

        let archived = store.archive_task(task.id.clone()).unwrap();
        assert!(archived.archived_at.is_some());
        assert_eq!(store.archive_task(task.id.clone()).unwrap().archived_at, archived.archived_at);
        let titles = |tasks: Vec<TaskItem>| tasks.into_iter().map(|t| t.title).collect::<Vec<_>>();
        assert_eq!(titles(store.tasks(project.id.clone()).unwrap()), ["Keep"]);
        assert_eq!(titles(store.archived_tasks(project.id.clone()).unwrap()), ["Old idea"]);
        assert!(store.search("old idea".into(), 10).unwrap().tasks.is_empty());
        assert!(store.pins(project.id.clone()).unwrap().is_empty());

        // Archived tasks travel in the export file.
        let copy = ProjectStore::open(IN_MEMORY.into()).unwrap();
        copy.import_json(store.export_json().unwrap(), ImportMode::Replace).unwrap();
        assert_eq!(titles(copy.archived_tasks(project.id.clone()).unwrap()), ["Old idea"]);

        let restored = store.restore_task(task.id.clone()).unwrap();
        assert_eq!((restored.archived_at, restored.lane_id.clone()), (None, todo.id.clone()));
        assert_eq!(titles(store.tasks(project.id.clone()).unwrap()), ["Old idea", "Keep"]);
        let fields: Vec<String> = store.task_history(task.id.clone()).unwrap().into_iter().map(|c| c.field).collect();
        assert_eq!(&fields[..2], ["restored", "archived"]);
        assert_eq!(store.pins(project.id.clone()).unwrap(), [pin]);
    }

    #[test]
    fn an_agent_claims_a_task_and_others_are_refused() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let doing = lane(&store, &project, TaskStatus::Doing);
        let task = store.create_task(todo.id.clone(), "Header".into(), false).unwrap();

        let claimed = store.claim_task(task.id.clone(), " Claude ".into(), None, false).unwrap();
        assert_eq!((claimed.agent.as_str(), claimed.agent_session), ("claude", AgentSession::Working));
        assert_eq!((claimed.lane_id.clone(), claimed.status), (doing.id.clone(), TaskStatus::Doing));
        assert!(!claimed.agent_claim.is_empty());
        // The same claim again changes nothing; another agent is refused and changes nothing.
        let key = Some(claimed.agent_claim.clone());
        assert_eq!(store.claim_task(task.id.clone(), "claude".into(), key, false).unwrap(), claimed);
        let error = store.claim_task(task.id.clone(), "codex".into(), None, false).unwrap_err().to_string();
        assert!(error.contains("held by claude (working)"), "{error}");
        assert_eq!(db::task(&store.connection(), &task.id).unwrap(), claimed);

        // Blocked still holds it; force takes it over.
        store.set_agent_session(task.id.clone(), AgentSession::Blocked, None, None).unwrap();
        assert!(store.claim_task(task.id.clone(), "codex".into(), None, false).is_err());
        let forced = store.claim_task(task.id.clone(), "codex".into(), None, true).unwrap();
        assert_eq!((forced.agent.as_str(), forced.agent_session), ("codex", AgentSession::Working));

        let history: Vec<(String, String, String)> = store
            .task_history(task.id.clone())
            .unwrap()
            .into_iter()
            .filter(|change| change.field == "agent")
            .map(|change| (change.field, change.old_value, change.new_value))
            .collect();
        assert_eq!(
            history,
            [
                ("agent".into(), "claude · Blocked".into(), "codex · Working".into()),
                ("agent".into(), "claude · Working".into(), "claude · Blocked".into()),
                ("agent".into(), "".into(), "claude · Working".into()),
            ]
        );
    }

    #[test]
    fn two_sessions_of_one_agent_dont_share_a_claim() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let task = store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Header".into(), false).unwrap();
        let first = store.claim_task(task.id.clone(), "claude".into(), None, false).unwrap();
        let key = first.agent_claim.clone();

        // A second session with the same name has no key, or another one: refused like another agent.
        let error = store.claim_task(task.id.clone(), "claude".into(), None, false).unwrap_err().to_string();
        assert!(error.contains("held by another claude session (working)"), "{error}");
        assert!(store.claim_task(task.id.clone(), "claude".into(), Some("other-key".into()), false).is_err());
        let wrong = || Some("other-key".to_string());
        let error = store
            .set_agent_session(task.id.clone(), AgentSession::Blocked, Some("claude".into()), wrong())
            .unwrap_err()
            .to_string();
        assert!(error.contains("another claude session"), "{error}");
        assert!(store.release_task(task.id.clone(), Some("claude".into()), wrong()).is_err());
        assert!(store.claim_task(task.id.clone(), "claude".into(), Some("bad key!".into()), false).is_err());

        // The first session goes on with its key; force gives the other one a new key.
        store
            .set_agent_session(task.id.clone(), AgentSession::Blocked, Some("claude".into()), Some(key.clone()))
            .unwrap();
        let resumed = store.claim_task(task.id.clone(), "claude".into(), Some(key.clone()), false).unwrap();
        assert_eq!((resumed.agent_session, resumed.agent_claim.as_str()), (AgentSession::Working, key.as_str()));
        let taken = store.claim_task(task.id.clone(), "claude".into(), None, true).unwrap();
        assert_ne!(taken.agent_claim, key);
        assert!(store.release_task(task.id.clone(), Some("claude".into()), Some(key)).is_err());
        let released =
            store.release_task(task.id.clone(), Some("claude".into()), Some(taken.agent_claim.clone())).unwrap();
        assert_eq!((released.agent_session, released.agent_claim.as_str()), (AgentSession::Idle, ""));
    }

    #[test]
    fn claims_need_a_valid_name_and_an_open_task() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let task = store.create_task(todo.id.clone(), "Header".into(), false).unwrap();
        for bad in ["", "  ", "two words", "ação", &"x".repeat(33)] {
            assert!(store.claim_task(task.id.clone(), bad.into(), None, false).is_err(), "{bad:?}");
        }
        assert!(store.claim_task("missing".into(), "claude".into(), None, false).is_err());
        assert!(store.set_agent_session(task.id.clone(), AgentSession::Blocked, None, None).is_err());
        assert!(store.set_agent_session(task.id.clone(), AgentSession::Idle, None, None).is_err());

        store.set_task_status(task.id.clone(), TaskStatus::Done).unwrap();
        let error = store.claim_task(task.id.clone(), "claude".into(), None, false).unwrap_err().to_string();
        assert!(error.contains("is done"), "{error}");
        store.set_task_status(task.id.clone(), TaskStatus::Todo).unwrap();
        store.archive_task(task.id.clone()).unwrap();
        let error = store.claim_task(task.id.clone(), "claude".into(), None, false).unwrap_err().to_string();
        assert!(error.contains("is archived"), "{error}");
    }

    #[test]
    fn releasing_done_and_archive_end_a_claim() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let doing = lane(&store, &project, TaskStatus::Doing);
        let task = store.create_task(todo.id.clone(), "Header".into(), false).unwrap();

        // Releasing an unclaimed task changes nothing.
        assert_eq!(store.release_task(task.id.clone(), None, None).unwrap(), task);
        store.claim_task(task.id.clone(), "claude".into(), None, false).unwrap();
        assert!(store.release_task(task.id.clone(), Some("codex".into()), None).is_err());
        let released = store.release_task(task.id.clone(), Some("claude".into()), None).unwrap();
        assert_eq!((released.agent.as_str(), released.agent_session), ("claude", AgentSession::Idle));
        assert_eq!(released.lane_id, doing.id);
        assert!(store.set_agent_session(task.id.clone(), AgentSession::Blocked, None, None).is_err());

        // The app releases without naming the agent.
        store.claim_task(task.id.clone(), "codex".into(), None, false).unwrap();
        assert_eq!(store.release_task(task.id.clone(), None, None).unwrap().agent_session, AgentSession::Idle);

        store.claim_task(task.id.clone(), "codex".into(), None, false).unwrap();
        let done = store.set_task_status(task.id.clone(), TaskStatus::Done).unwrap();
        assert_eq!((done.agent.as_str(), done.agent_session), ("codex", AgentSession::None));

        store.set_task_status(task.id.clone(), TaskStatus::Todo).unwrap();
        store.claim_task(task.id.clone(), "codex".into(), None, false).unwrap();
        let archived = store.archive_task(task.id.clone()).unwrap();
        assert_eq!((archived.agent.as_str(), archived.agent_session), ("codex", AgentSession::None));
    }

    #[test]
    fn a_save_from_an_older_copy_keeps_the_claim() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let task = store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Header".into(), false).unwrap();
        // The app read the task, then an agent claimed it, then the app saves its copy.
        let stale = store.tasks(project.id.clone()).unwrap().remove(0);
        store.claim_task(task.id.clone(), "claude".into(), None, false).unwrap();
        let saved = store.update_task(TaskItem { title: "Header bar".into(), ..stale }).unwrap();
        assert_eq!((saved.agent.as_str(), saved.agent_session), ("claude", AgentSession::Working));
        let stored = db::task(&store.connection(), &task.id).unwrap();
        assert_eq!((stored.title.as_str(), stored.agent_session), ("Header bar", AgentSession::Working));
    }

    #[test]
    fn claims_travel_in_the_export_file() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let task = store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Header".into(), false).unwrap();
        store.claim_task(task.id.clone(), "claude".into(), None, false).unwrap();
        let exported = store.export_json().unwrap();

        let copy = ProjectStore::open(IN_MEMORY.into()).unwrap();
        copy.import_json(exported.clone(), ImportMode::Replace).unwrap();
        // A claim in a file is stale: it arrives handed back, keeping who had it.
        let imported = copy.tasks(project.id.clone()).unwrap().remove(0);
        assert_eq!((imported.agent.as_str(), imported.agent_session), ("claude", AgentSession::Idle));
        // Merging keeps a claim live in the store, even from a file that has none (version 8).
        copy.claim_task(task.id.clone(), "codex".into(), None, false).unwrap();
        let mut old: serde_json::Value = serde_json::from_str(&exported).unwrap();
        old["version"] = 8.into();
        for task in old["tasks"].as_array_mut().unwrap() {
            let task = task.as_object_mut().unwrap();
            task.remove("agent");
            task.remove("agent_session");
        }
        copy.import_json(old.to_string(), ImportMode::Merge).unwrap();
        let merged = copy.tasks(project.id.clone()).unwrap().remove(0);
        assert_eq!((merged.agent.as_str(), merged.agent_session), ("codex", AgentSession::Working));
        // A file from before agents leaves who had a task alone, held or not.
        copy.release_task(task.id.clone(), Some("codex".into()), None).unwrap();
        copy.import_json(old.to_string(), ImportMode::Merge).unwrap();
        let merged = copy.tasks(project.id.clone()).unwrap().remove(0);
        assert_eq!((merged.agent.as_str(), merged.agent_session), ("codex", AgentSession::Idle));
    }

    #[test]
    fn a_file_cannot_bring_a_bad_or_finished_claim() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let task = store.create_task(todo.id.clone(), "Header".into(), false).unwrap();
        let done = store.create_task(todo.id.clone(), "Footer".into(), false).unwrap();
        store.set_task_status(done.id.clone(), TaskStatus::Done).unwrap();
        let mut file: serde_json::Value = serde_json::from_str(&store.export_json().unwrap()).unwrap();
        for item in file["tasks"].as_array_mut().unwrap() {
            let bad = item["id"] == task.id.as_str();
            item["agent"] = serde_json::json!(if bad { "Two Words" } else { "Claude" });
            item["agent_session"] = serde_json::json!("working");
        }
        let copy = ProjectStore::open(IN_MEMORY.into()).unwrap();
        copy.import_json(file.to_string(), ImportMode::Replace).unwrap();
        let bad = db::task(&copy.connection(), &task.id).unwrap();
        assert_eq!((bad.agent.as_str(), bad.agent_session), ("", AgentSession::None));
        let finished = db::task(&copy.connection(), &done.id).unwrap();
        assert_eq!((finished.agent.as_str(), finished.agent_session), ("claude", AgentSession::None));
    }

    #[test]
    fn every_way_to_finish_a_task_ends_its_claim() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let doing = lane(&store, &project, TaskStatus::Doing);
        let done = lane(&store, &project, TaskStatus::Done);
        let session = |id: &str| db::task(&store.connection(), id).unwrap().agent_session;

        // Retyping the In Progress lane to Done.
        let first = store.create_task(todo.id.clone(), "First".into(), false).unwrap();
        store.claim_task(first.id.clone(), "claude".into(), None, false).unwrap();
        store.set_lane_status(doing.id.clone(), TaskStatus::Done).unwrap();
        assert_eq!(session(&first.id), AgentSession::None);
        store.set_lane_status(doing.id.clone(), TaskStatus::Doing).unwrap();

        // Deleting a lane into the Done lane.
        let second = store.create_task(todo.id.clone(), "Second".into(), false).unwrap();
        store.claim_task(second.id.clone(), "codex".into(), None, false).unwrap();
        store.set_agent_session(second.id.clone(), AgentSession::Blocked, Some("codex".into()), None).unwrap();
        store.delete_lane(doing.id.clone(), done.id.clone()).unwrap();
        assert_eq!(session(&second.id), AgentSession::None);
        let history = store.task_history(second.id.clone()).unwrap();
        assert_eq!((history[0].field.as_str(), history[0].new_value.as_str()), ("agent", "codex"));

        // A done task can't be marked blocked, and archive leaves nothing held to restore.
        assert!(store.set_agent_session(second.id.clone(), AgentSession::Blocked, None, None).is_err());
    }

    #[test]
    fn only_the_holder_changes_its_claim() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let task = store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Header".into(), false).unwrap();
        store.claim_task(task.id.clone(), "claude".into(), None, false).unwrap();
        store.claim_task(task.id.clone(), "codex".into(), None, true).unwrap();
        // claude's stale actions touch nothing of codex's.
        let error = store
            .set_agent_session(task.id.clone(), AgentSession::Blocked, Some("claude".into()), None)
            .unwrap_err()
            .to_string();
        assert!(error.contains("held by codex, not claude"), "{error}");
        assert!(store.release_task(task.id.clone(), Some("claude".into()), None).is_err());
        assert!(store.release_task(task.id.clone(), Some(" ".into()), None).is_err());
        let held = db::task(&store.connection(), &task.id).unwrap();
        assert_eq!((held.agent.as_str(), held.agent_session), ("codex", AgentSession::Working));
    }

    #[test]
    fn a_title_save_keeps_the_lane_a_claim_moved_to() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let doing = lane(&store, &project, TaskStatus::Doing);
        let task = store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Header".into(), false).unwrap();
        let stale = store.tasks(project.id.clone()).unwrap().remove(0);
        store.claim_task(task.id.clone(), "claude".into(), None, false).unwrap();
        let saved = store.update_task(TaskItem { title: "Header bar".into(), ..stale }).unwrap();
        // update_task moves nothing: the lane it read under the lock wins over the stale copy.
        let stored = db::task(&store.connection(), &task.id).unwrap();
        assert_eq!(saved, stored);
        assert_eq!((stored.lane_id, stored.status), (doing.id, TaskStatus::Doing));
    }

    #[test]
    fn only_one_of_many_processes_wins_a_claim() {
        let dir = std::env::temp_dir().join(format!("openboard-test-{}", db::new_id()));
        let path = dir.join("store.sqlite").to_string_lossy().into_owned();
        let task_id = {
            let store = ProjectStore::open(path.clone()).unwrap();
            let project = store.create_project("Website".into()).unwrap();
            store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Header".into(), false).unwrap().id
        };
        // Each agent is its own process with its own connection, so each thread opens its own store.
        let barrier = Arc::new(std::sync::Barrier::new(8));
        let threads: Vec<_> = (0..8)
            .map(|n| {
                let (path, task_id, barrier) = (path.clone(), task_id.clone(), barrier.clone());
                std::thread::spawn(move || {
                    let store = ProjectStore::open(path).unwrap();
                    barrier.wait();
                    // Half share one name: a name alone doesn't make two sessions one claimant.
                    let agent = if n % 2 == 0 { "claude".to_string() } else { format!("agent-{n}") };
                    store.claim_task(task_id, agent, None, false)
                })
            })
            .collect();
        let results: Vec<_> = threads.into_iter().map(|thread| thread.join().unwrap()).collect();
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        // Each loser waited for the winner and saw its claim, rather than failing on the lock.
        for error in results.iter().filter_map(|result| result.as_ref().err()) {
            assert!(error.to_string().contains("held by"), "{error}");
        }
        let store = ProjectStore::open(path).unwrap();
        let claims = store.task_history(task_id).unwrap().into_iter().filter(|c| c.field == "agent").count();
        assert_eq!(claims, 1);
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn project_settings_save_whole_or_not_at_all() {
        let store = store();
        let web = store.create_project("Website".into()).unwrap();
        let web = store.update_project(Project { key: "WEB".into(), ..web }).unwrap();
        let book = store.create_project("Book".into()).unwrap();
        let book = store.update_project(Project { key: "BOOK".into(), ..book }).unwrap();
        let bug = store.create_label(web.id.clone(), "Bug".into(), "red".into()).unwrap();
        let label_names = |project: &Project| -> Vec<String> {
            store.labels(project.id.clone()).unwrap().into_iter().map(|label| label.name).collect()
        };

        // A clashing key refuses the whole save: the rename and the new label wait too.
        let renamed = TaskLabel { name: "Defect".into(), ..bug.clone() };
        let clash = Project { key: "BOOK".into(), ..web.clone() };
        let error = store.save_project_settings(clash, vec![renamed.clone()], "Design".into(), "pink".into(), None);
        assert!(error.is_err());
        assert_eq!(label_names(&web), ["Bug"]);

        // An empty name is refused, not skipped.
        let empty = TaskLabel { name: "  ".into(), ..bug.clone() };
        let error =
            store.save_project_settings(web.clone(), vec![empty], String::new(), "blue".into(), None).unwrap_err();
        assert_eq!(error.to_string(), "Label name cannot be empty.");

        // A label of another project can't ride along.
        let other = store.create_label(book.id.clone(), "Draft".into(), "blue".into()).unwrap();
        let foreign = TaskLabel { name: "Mine".into(), ..other };
        assert!(store.save_project_settings(web.clone(), vec![foreign], String::new(), "blue".into(), None).is_err());
        assert_eq!(label_names(&book), ["Draft"]);

        // A folder that isn't a Git repository refuses the whole save too.
        let not_git = std::env::temp_dir().join(format!("openboard-test-{}", db::new_id()));
        std::fs::create_dir_all(&not_git).unwrap();
        let folder = Some(not_git.to_string_lossy().into_owned());
        let error =
            store.save_project_settings(web.clone(), vec![renamed.clone()], String::new(), "blue".into(), folder);
        assert!(error.is_err());
        assert_eq!(label_names(&web), ["Bug"]);
        std::fs::remove_dir_all(not_git).unwrap();

        let saved = store
            .save_project_settings(
                Project { name: "Site".into(), ..web.clone() },
                vec![renamed],
                " Design ".into(),
                "pink".into(),
                None,
            )
            .unwrap();
        assert_eq!(saved.name, "Site");
        assert_eq!(label_names(&web), ["Defect", "Design"]);
    }

    fn todo_task(store: &ProjectStore) -> TaskItem {
        let project = store.create_project("Help Desk".into()).unwrap();
        store.create_task(lane(store, &project, TaskStatus::Todo).id, "Reset printer".into(), false).unwrap()
    }

    #[test]
    fn assignee_is_set_trimmed_and_recorded_with_the_actor() {
        let store = store();
        let task = todo_task(&store);
        store.set_actor("Ian");

        let assigned = store.set_task_assignee(task.id.clone(), "  Sam ".into()).unwrap();

        assert_eq!(assigned.assignee, "Sam");
        assert_eq!(store.tasks(task.project_id.clone()).unwrap()[0].assignee, "Sam");
        let change = &store.task_history(task.id).unwrap()[0];
        assert_eq!(
            (change.field.as_str(), change.old_value.as_str(), change.new_value.as_str(), change.actor.as_str()),
            ("assignee", "", "Sam", "Ian")
        );
    }

    #[test]
    fn assignee_clears_with_an_empty_name() {
        let store = store();
        let task = todo_task(&store);
        store.set_task_assignee(task.id.clone(), "Sam".into()).unwrap();

        let cleared = store.set_task_assignee(task.id.clone(), " ".into()).unwrap();

        assert_eq!(cleared.assignee, "");
        let change = &store.task_history(task.id).unwrap()[0];
        assert_eq!((change.old_value.as_str(), change.new_value.as_str()), ("Sam", ""));
    }

    #[test]
    fn assigning_the_same_person_again_records_nothing() {
        let store = store();
        let task = todo_task(&store);
        store.set_task_assignee(task.id.clone(), "Sam".into()).unwrap();
        let before = store.task_history(task.id.clone()).unwrap().len();

        store.set_task_assignee(task.id.clone(), "Sam".into()).unwrap();

        assert_eq!(store.task_history(task.id).unwrap().len(), before);
    }

    #[test]
    fn assignee_names_must_be_short_single_lines() {
        let store = store();
        let task = todo_task(&store);

        let control = store.set_task_assignee(task.id.clone(), "Sam\nIan".into()).unwrap_err();
        let long = store.set_task_assignee(task.id.clone(), "x".repeat(MAX_ASSIGNEE_NAME + 1)).unwrap_err();

        assert_eq!(control.to_string(), CoreError::invalid("An assignee is a name on one line.").to_string());
        assert_eq!(
            long.to_string(),
            CoreError::invalid(format!("An assignee's name is at most {MAX_ASSIGNEE_NAME} characters.")).to_string()
        );
        assert_eq!(
            store.set_task_assignee(task.id, "x".repeat(MAX_ASSIGNEE_NAME)).unwrap().assignee.len(),
            MAX_ASSIGNEE_NAME
        );
    }

    #[test]
    fn assigning_a_missing_task_is_not_found() {
        let store = store();

        let error = store.set_task_assignee("missing".into(), "Sam".into()).unwrap_err();

        assert!(matches!(error, CoreError::NotFound { .. }), "{error}");
    }

    #[test]
    fn saving_a_task_whole_keeps_its_assignee() {
        let store = store();
        let task = todo_task(&store);
        let assigned = store.set_task_assignee(task.id.clone(), "Sam".into()).unwrap();

        let saved = store
            .update_task(TaskItem { title: "Reset the printer".into(), assignee: String::new(), ..assigned })
            .unwrap();

        assert_eq!(saved.assignee, "Sam");
        assert_eq!(saved.title, "Reset the printer");
    }

    #[test]
    fn moving_to_another_project_renumbers_and_keeps_matching_labels_and_module() {
        let store = store();
        let from = store.create_project("Management".into()).unwrap();
        let to = store.create_project("Servers".into()).unwrap();
        store.create_task(lane(&store, &to, TaskStatus::Todo).id, "Already there".into(), false).unwrap();
        let urgent = store.create_label(from.id.clone(), "Urgent".into(), "red".into()).unwrap();
        let only_here = store.create_label(from.id.clone(), "Budget".into(), "blue".into()).unwrap();
        let urgent_there = store.create_label(to.id.clone(), "urgent".into(), "red".into()).unwrap();
        let patching = store.create_module(from.id.clone(), "Patching".into(), String::new()).unwrap();
        let patching_there = store.create_module(to.id.clone(), "Patching".into(), String::new()).unwrap();
        let mut task =
            store.create_task(lane(&store, &from, TaskStatus::Todo).id, "Patch the server".into(), false).unwrap();
        task.module_id = Some(patching.id.clone());
        store.update_task(task.clone()).unwrap();
        store.set_task_labels(task.id.clone(), vec![urgent.id, only_here.id]).unwrap();
        store.set_task_assignee(task.id.clone(), "Sam".into()).unwrap();
        store.pin_item(PinKind::Task, task.id.clone()).unwrap();
        store.set_actor("Ian");

        let moved = store.move_task_to_project(task.id.clone(), to.id.clone()).unwrap();

        assert_eq!(moved.project_id, to.id);
        assert_eq!(moved.number, 2);
        assert_eq!(moved.lane_id, lane(&store, &to, TaskStatus::Todo).id);
        assert_eq!(moved.status, TaskStatus::Todo);
        assert_eq!(moved.label_ids, vec![urgent_there.id]);
        assert_eq!(moved.module_id, Some(patching_there.id));
        assert_eq!(moved.assignee, "Sam");
        assert_eq!(titles_in(&store, &lane(&store, &to, TaskStatus::Todo)), ["Patch the server", "Already there"]);
        assert!(store.tasks(from.id.clone()).unwrap().is_empty());
        assert!(store.pins(from.id.clone()).unwrap().is_empty());
        let change = &store.task_history(task.id).unwrap()[0];
        assert_eq!(
            (change.field.as_str(), change.old_value.as_str(), change.new_value.as_str(), change.actor.as_str()),
            ("project", format!("{}-1", from.key).as_str(), format!("{}-2", to.key).as_str(), "Ian")
        );
    }

    #[test]
    fn moving_to_another_project_drops_a_module_it_lacks_and_falls_back_to_backlog() {
        let store = store();
        let from = store.create_project("Management".into()).unwrap();
        let to = store.create_project("Servers".into()).unwrap();
        for lane in store.lanes(to.id.clone()).unwrap() {
            if lane.status == TaskStatus::Doing {
                store.delete_lane(lane.id, lane_of(&store, &to, TaskStatus::Todo)).unwrap();
            }
        }
        let module = store.create_module(from.id.clone(), "Vendors".into(), String::new()).unwrap();
        let mut task =
            store.create_task(lane(&store, &from, TaskStatus::Doing).id, "Call the vendor".into(), false).unwrap();
        task.module_id = Some(module.id);
        store.update_task(task.clone()).unwrap();

        let moved = store.move_task_to_project(task.id, to.id.clone()).unwrap();

        assert_eq!(moved.module_id, None);
        assert_eq!(moved.status, TaskStatus::Backlog);
        assert_eq!(moved.lane_id, lane(&store, &to, TaskStatus::Backlog).id);
    }

    fn lane_of(store: &ProjectStore, project: &Project, status: TaskStatus) -> String {
        lane(store, project, status).id
    }

    #[test]
    fn moving_to_another_project_refuses_archived_tasks_and_projects() {
        let store = store();
        let from = store.create_project("Management".into()).unwrap();
        let to = store.create_project("Servers".into()).unwrap();
        let task = store.create_task(lane(&store, &from, TaskStatus::Todo).id, "Old".into(), false).unwrap();
        store.archive_task(task.id.clone()).unwrap();
        assert!(store.move_task_to_project(task.id.clone(), to.id.clone()).is_err());
        store.restore_task(task.id.clone()).unwrap();
        store.set_project_archived(to.id.clone(), true).unwrap();
        assert!(store.move_task_to_project(task.id.clone(), to.id).is_err());
        let same = store.move_task_to_project(task.id.clone(), from.id).unwrap();
        assert_eq!(same.number, 1);
        assert!(store.task_history(task.id).unwrap().iter().all(|change| change.field != "project"));
    }

    #[test]
    fn links_refuse_loops_and_repeats_and_mark_blocked_items() {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let done = lane(&store, &project, TaskStatus::Done);
        let a = store.create_task(todo.id.clone(), "A".into(), false).unwrap();
        let b = store.create_task(todo.id.clone(), "B".into(), false).unwrap();
        let c = store.create_task(todo.id.clone(), "C".into(), false).unwrap();
        let link = |source: &TaskItem, kind, target: &TaskItem| {
            store.create_item_link(source.id.clone(), kind, Some(target.id.clone()), None)
        };

        assert!(link(&a, LinkKind::Blocks, &a).is_err());
        link(&a, LinkKind::Blocks, &b).unwrap();
        link(&b, LinkKind::Blocks, &c).unwrap();
        let related = link(&a, LinkKind::Relates, &c).unwrap();
        assert!(link(&a, LinkKind::Blocks, &b).is_err());
        assert!(link(&c, LinkKind::Relates, &a).is_err());
        let error = link(&c, LinkKind::Blocks, &a).unwrap_err();
        assert!(error.to_string().contains("already waits on"), "{error}");
        assert!(store.create_item_link(a.id.clone(), LinkKind::Evidence, None, Some(" ".into())).is_err());
        let evidence = store
            .create_item_link(a.id.clone(), LinkKind::Evidence, None, Some("https://example.com/7".into()))
            .unwrap();

        assert_eq!(store.blocked_task_ids(project.id.clone()).unwrap().len(), 2);
        store.move_task(a.id.clone(), done.id, 0).unwrap();
        assert_eq!(store.blocked_task_ids(project.id.clone()).unwrap(), std::slice::from_ref(&c.id));

        let latest = |task: &TaskItem| store.task_history(task.id.clone()).unwrap().remove(0);
        assert_eq!((latest(&c).field.as_str(), latest(&c).new_value.as_str()), ("links", "relates to WEB-1"));
        let blocked_by = store.task_history(b.id.clone()).unwrap();
        assert!(blocked_by.iter().any(|change| change.new_value == "blocked by WEB-1"));

        store.delete_item_link(related.id).unwrap();
        store.delete_item_link(evidence.id).unwrap();
        assert_eq!(latest(&c).old_value, "relates to WEB-1");
        assert_eq!(store.item_links(a.id.clone()).unwrap().len(), 1);
        store.delete_task(b.id).unwrap();
        assert!(store.item_links(a.id).unwrap().is_empty());
    }

    #[test]
    fn undo_puts_one_history_entry_back_unless_it_changed_since() {
        let store = store();
        let project = store.create_project("Support".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let doing = lane(&store, &project, TaskStatus::Doing);
        let urgent = store.create_label(project.id.clone(), "Urgent".into(), "red".into()).unwrap();
        let task = store.create_task(todo.id.clone(), "Printer".into(), false).unwrap();
        store.set_actor("Sam");
        let mut edited = task.clone();
        edited.title = "Printer jam".into();
        edited.priority = Priority::High;
        let task = store.update_task_from(task.clone(), edited).unwrap();
        store.set_task_labels(task.id.clone(), vec![urgent.id.clone()]).unwrap();
        store.set_task_assignee(task.id.clone(), "Lee".into()).unwrap();
        store.move_task(task.id.clone(), doing.id.clone(), 0).unwrap();
        let seq_of = |field: &str| {
            store.task_history(task.id.clone()).unwrap().into_iter().find(|change| change.field == field).unwrap().seq
        };
        let sams_title = seq_of("title");
        store.set_actor("Ana");

        for field in ["title", "priority", "labels", "assignee", "status"] {
            store.revert_change(task.id.clone(), seq_of(field)).unwrap();
        }

        let now = store.tasks(project.id.clone()).unwrap().remove(0);
        assert_eq!((now.title.as_str(), now.priority, now.assignee.as_str()), ("Printer", Priority::NoPriority, ""));
        assert!(now.label_ids.is_empty());
        assert_eq!(now.lane_id, todo.id);
        assert_eq!(store.task_history(task.id.clone()).unwrap()[0].actor, "Ana");

        // The title moved on since Sam's entry: undoing it again is refused.
        let error = store.revert_change(task.id.clone(), sams_title).unwrap_err();
        assert!(error.to_string().contains("changed again since"), "{error}");
        let created =
            store.task_history(task.id.clone()).unwrap().into_iter().find(|change| change.field == "created").unwrap();
        assert!(store.revert_change(task.id.clone(), created.seq).is_err());
        let other = store.create_task(todo.id, "Other".into(), false).unwrap();
        assert!(store.revert_change(other.id, sams_title).is_err());
    }

    #[test]
    fn assignments_list_who_gave_each_task_to_its_current_assignee() {
        let store = store();
        let project = store.create_project("Support".into()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo).id;
        let given = store.create_task(todo.clone(), "Given".into(), false).unwrap();
        let passed_on = store.create_task(todo.clone(), "Passed on".into(), false).unwrap();
        let dropped = store.create_task(todo, "Dropped".into(), false).unwrap();
        store.set_actor("Sam");
        store.set_task_assignee(given.id.clone(), "Lee".into()).unwrap();
        store.set_task_assignee(passed_on.id.clone(), "Lee".into()).unwrap();
        store.set_task_assignee(dropped.id.clone(), "Lee".into()).unwrap();
        store.set_actor("Ana");
        store.set_task_assignee(passed_on.id.clone(), "Ana".into()).unwrap();
        store.set_task_assignee(dropped.id.clone(), "".into()).unwrap();

        let assignments = store.task_assignments(project.id.clone(), 0).unwrap();

        assert_eq!(assignments.len(), 2);
        assert_eq!((assignments[&given.id].actor.as_str(), assignments[&given.id].assignee.as_str()), ("Sam", "Lee"));
        assert_eq!(
            (assignments[&passed_on.id].actor.as_str(), assignments[&passed_on.id].assignee.as_str()),
            ("Ana", "Ana")
        );
        assert!(store.task_assignments(project.id, db::now_millis() + 60_000).unwrap().is_empty());
    }

    #[test]
    fn arrivals_list_new_and_moved_in_tasks_with_who_brought_them() {
        let store = store();
        let from = store.create_project("Management".into()).unwrap();
        let to = store.create_project("Servers".into()).unwrap();
        store.set_actor("Sam");
        let made_here = store.create_task(lane(&store, &to, TaskStatus::Todo).id, "Made here".into(), false).unwrap();
        let moved_in = store.create_task(lane(&store, &from, TaskStatus::Todo).id, "Moved in".into(), false).unwrap();
        let archived = store.create_task(lane(&store, &to, TaskStatus::Todo).id, "Archived".into(), false).unwrap();
        store.archive_task(archived.id).unwrap();
        store.set_actor("Ian");
        store.move_task_to_project(moved_in.id.clone(), to.id.clone()).unwrap();

        let arrivals = store.task_arrivals(to.id.clone(), 0).unwrap();

        assert_eq!(arrivals.len(), 2);
        assert_eq!(arrivals[&made_here.id].actor, "Sam");
        assert_eq!(arrivals[&moved_in.id].actor, "Ian");
        assert!(store.task_arrivals(from.id, 0).unwrap().is_empty());
        assert!(store.task_arrivals(to.id, db::now_millis() + 60_000).unwrap().is_empty());
    }

    #[test]
    fn project_people_have_one_lead_then_members_in_order() {
        let store = store();
        let project = store.create_project("Support".into()).unwrap();
        let other = store.create_project("Security".into()).unwrap();

        let people = store
            .set_project_people(
                project.id.clone(),
                " Sam ".into(),
                vec!["Lee".into(), "Sam".into(), "Lee".into(), "Ana".into()],
            )
            .unwrap();
        store.set_project_people(other.id.clone(), "".into(), vec!["Lee".into()]).unwrap();

        let shown: Vec<(&str, ProjectRole, i64)> =
            people.iter().map(|person| (person.name.as_str(), person.role, person.sort_order)).collect();
        assert_eq!(
            shown,
            [("Sam", ProjectRole::Lead, 0), ("Lee", ProjectRole::Member, 1), ("Ana", ProjectRole::Member, 2)]
        );
        assert_eq!(store.project_people().unwrap().len(), 4);

        let replaced = store.set_project_people(project.id.clone(), "Lee".into(), vec![]).unwrap();
        assert_eq!(
            replaced.iter().map(|person| (person.name.as_str(), person.role)).collect::<Vec<_>>(),
            [("Lee", ProjectRole::Lead)]
        );
        assert!(store.set_project_people(project.id.clone(), "".into(), vec!["  ".into()]).is_err());
        assert!(store.set_project_people(project.id.clone(), "Two\nlines".into(), vec![]).is_err());
        assert!(store.set_project_people("missing".into(), "Sam".into(), vec![]).is_err());

        store.delete_project(project.id).unwrap();
        assert_eq!(store.project_people().unwrap().len(), 1);
    }

    #[test]
    fn renaming_a_person_follows_them_through_items_projects_and_history() {
        let store = store();
        let project = store.create_project("Support".into()).unwrap();
        let other = store.create_project("Security".into()).unwrap();
        let task = store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Port".into(), false).unwrap();
        store.set_actor("Sam");
        store.set_task_assignee(task.id.clone(), "Sam".into()).unwrap();
        store.set_project_people(project.id.clone(), "Sam".into(), vec!["Lee".into()]).unwrap();
        // A stale row for the new name already on a project: the renamed person takes its place.
        store.set_project_people(other.id.clone(), "Samuel".into(), vec!["Sam".into()]).unwrap();

        let assigned = store.rename_person("Sam".into(), " Samuel ".into()).unwrap();

        assert_eq!(assigned, 1);
        assert_eq!(store.tasks(project.id.clone()).unwrap()[0].assignee, "Samuel");
        let people: Vec<(String, ProjectRole)> = store
            .project_people()
            .unwrap()
            .into_iter()
            .filter(|person| person.project_id == project.id)
            .map(|person| (person.name, person.role))
            .collect();
        assert_eq!(people, [("Samuel".into(), ProjectRole::Lead), ("Lee".into(), ProjectRole::Member)]);
        assert_eq!(store.project_people().unwrap().iter().filter(|person| person.project_id == other.id).count(), 1);
        let change = store.task_history(task.id).unwrap().remove(0);
        assert_eq!((change.actor.as_str(), change.new_value.as_str()), ("Samuel", "Samuel"));
        assert!(store.rename_person("".into(), "Ana".into()).is_err());
        assert_eq!(store.rename_person("Nobody".into(), "Ana".into()).unwrap(), 0);
    }

    #[test]
    fn saving_a_project_keeps_its_people() {
        let store = store();
        let project = store.create_project("Support".into()).unwrap();
        store.set_project_people(project.id.clone(), "Sam".into(), vec!["Lee".into()]).unwrap();

        store.update_project(Project { name: "Systems Support".into(), ..project }).unwrap();

        assert_eq!(store.project_people().unwrap().len(), 2);
    }

    #[test]
    fn checklist_ticks_change_one_line_and_each_shows_in_history() {
        let store = store();
        let project = store.create_project("Management".into()).unwrap();
        let mut task = store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Rollout".into(), false).unwrap();
        task.notes = "Steps\n- [ ] Backup\n- [ ] Restore".into();
        store.update_task(task.clone()).unwrap();
        store.set_actor("Sam");

        let ticked = store.set_checklist_item(task.id.clone(), 1, "- [ ] Backup".into(), true).unwrap();
        store.set_checklist_item(task.id.clone(), 1, "- [x] Backup".into(), false).unwrap();
        let again = store.set_checklist_item(task.id.clone(), 2, "- [ ] Restore".into(), false).unwrap();

        assert_eq!(ticked.notes, "Steps\n- [x] Backup\n- [ ] Restore");
        assert_eq!(again.notes, "Steps\n- [ ] Backup\n- [ ] Restore");
        let ticks: Vec<(String, String, String)> = store
            .task_history(task.id.clone())
            .unwrap()
            .into_iter()
            .filter(|change| change.field.ends_with("checked"))
            .map(|change| (change.field, change.new_value, change.actor))
            .collect();
        assert_eq!(
            ticks,
            vec![
                ("unchecked".into(), "Backup".into(), "Sam".into()),
                ("checked".into(), "Backup".into(), "Sam".into()),
            ]
        );
        assert!(store.set_checklist_item(task.id.clone(), 1, "- [ ] Restore".into(), true).is_err());
        store.archive_task(task.id.clone()).unwrap();
        assert!(store.set_checklist_item(task.id, 1, "- [ ] Backup".into(), true).is_err());
    }

    fn reminder_fixture() -> (Arc<ProjectStore>, Project, TaskItem) {
        let store = store();
        let project = store.create_project("Website".into()).unwrap();
        let task = store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Renew cert".into(), false).unwrap();
        (store, project, task)
    }

    fn remind(store: &ProjectStore, task: &TaskItem, on: &str, action: ReminderAction, repeat: u32) -> TaskReminder {
        store.set_reminder(task.id.clone(), on.into(), "Sam Lee".into(), "Renew".into(), action, repeat).unwrap()
    }

    #[test]
    fn sets_replaces_validates_and_clears_a_reminder() {
        let (store, _, task) = reminder_fixture();
        let first = store
            .set_reminder(
                task.id.clone(),
                "2027-12-01".into(),
                " Sam Lee ".into(),
                "Renew the cert".into(),
                ReminderAction::Copy,
                12,
            )
            .unwrap();
        let history = store.task_history(task.id.clone()).unwrap();
        assert_eq!(history[0].field, "reminder");
        assert_eq!(history[0].new_value, "2027-12-01 for Sam Lee: Renew the cert (create a new item, every 12 months)");
        assert_eq!(store.reminders().unwrap(), vec![first.clone()]);

        let second = remind(&store, &task, "2028-01-01", ReminderAction::Remind, 0);
        assert_eq!((second.id.clone(), store.reminders().unwrap().len()), (first.id, 1));

        let set = |on: &str, person: &str, note: &str, repeat: u32| {
            store.set_reminder(task.id.clone(), on.into(), person.into(), note.into(), ReminderAction::Remind, repeat)
        };
        for result in [
            set("2020-02-30", "Sam", "", 0),
            set("2028-01-01", "  ", "", 0),
            set("2028-01-01", "Sam", "a\nb", 0),
            set("2028-01-01", "Sam", &"x".repeat(201), 0),
            set("2028-01-01", "Sam", "", 121),
        ] {
            assert!(matches!(result, Err(CoreError::InvalidInput { .. })));
        }
        assert_eq!(store.reminders().unwrap(), vec![second]);

        store.clear_reminder(task.id.clone()).unwrap();
        assert!(store.reminders().unwrap().is_empty());
        assert_eq!(store.task_history(task.id.clone()).unwrap()[0].new_value, "");
        store.clear_reminder(task.id).unwrap();
    }

    #[test]
    fn reopen_brings_back_a_done_item_and_leaves_an_open_one() {
        let (store, project, task) = reminder_fixture();
        let done = store.create_task(lane(&store, &project, TaskStatus::Done).id, "Old".into(), false).unwrap();
        store.archive_task(done.id.clone()).unwrap();
        remind(&store, &done, "2020-01-01", ReminderAction::Reopen, 0);
        remind(&store, &task, "2020-01-01", ReminderAction::Reopen, 0);

        let fired = store.fire_reminders("2020-03-01".into(), false).unwrap();

        assert_eq!(fired.len(), 2);
        let back = store.tasks(project.id.clone()).unwrap();
        let todo = lane(&store, &project, TaskStatus::Todo);
        let in_todo: Vec<&str> = back.iter().filter(|t| t.lane_id == todo.id).map(|t| t.title.as_str()).collect();
        assert_eq!(in_todo, ["Old", "Renew cert"]);
        let notes: Vec<String> = store.task_history(task.id).unwrap().into_iter().map(|c| c.new_value).collect();
        assert!(notes.iter().any(|note| note == "WEB-1 is open; it stays in To Do"), "{notes:?}");
        let restored = store.task_history(done.id).unwrap().into_iter().find(|c| c.field == "restored").unwrap();
        assert_eq!(restored.actor, "Reminder");
    }

    #[test]
    fn copy_makes_a_linked_item_and_a_repeat_moves_the_reminder_to_it() {
        let (store, project, task) = reminder_fixture();
        let label = store.create_label(project.id.clone(), "Ops".into(), "red".into()).unwrap();
        store.set_task_labels(task.id.clone(), vec![label.id.clone()]).unwrap();
        let task = store.get_task_for_test(&task.id);
        store.update_task(TaskItem { notes: "- [x] Ask\n  * [X] More".into(), ..task.clone() }).unwrap();
        remind(&store, &task, "2020-01-31", ReminderAction::Copy, 1);

        let fired = store.fire_reminders("2020-03-01".into(), false).unwrap();

        let new_id = fired[0].new_task_id.clone().unwrap();
        let copy = store.get_task_for_test(&new_id);
        assert_eq!((copy.title.as_str(), copy.notes.as_str()), ("Renew cert", "- [ ] Ask\n  * [ ] More"));
        assert_eq!(copy.label_ids, vec![label.id]);
        assert_eq!(store.item_links(task.id.clone()).unwrap().len(), 1);
        let reminder = store.reminders().unwrap().remove(0);
        assert_eq!(reminder.task_id.as_deref(), Some(new_id.as_str()));
        assert_eq!((reminder.remind_on.as_str(), reminder.fired_at), ("2020-02-29", None));
        assert!(reminder.last_fired_at.is_some());
        assert!(store.fire_reminders("2020-03-01".into(), false).unwrap().is_empty());
        assert_eq!(store.tasks(project.id).unwrap().len(), 2);
    }

    #[test]
    fn a_new_reminder_after_a_firing_starts_clean_with_the_same_id() {
        let (store, _, task) = reminder_fixture();
        let first = remind(&store, &task, "2020-01-01", ReminderAction::Remind, 0);
        store.fire_reminders("2020-03-01".into(), false).unwrap();
        store.dismiss_reminder(task.id.clone()).unwrap();

        let again = remind(&store, &task, "2030-01-01", ReminderAction::Remind, 0);

        assert_eq!(again.id, first.id);
        assert_eq!((again.fired_at, again.dismissed_at, again.last_fired_at), (None, None, None));
        assert_eq!((again.last_error, again.dismissed_by.as_str()), (None, ""));
        assert_eq!(store.reminders().unwrap().len(), 1);
    }

    #[test]
    fn reopen_puts_a_done_item_first_in_to_do_with_its_ticks_and_writes_as_reminder() {
        let (store, project, task) = reminder_fixture();
        let done = store.create_task(lane(&store, &project, TaskStatus::Done).id, "Old".into(), false).unwrap();
        store.update_task(TaskItem { notes: "- [x] Ask".into(), ..done.clone() }).unwrap();
        remind(&store, &done, "2020-01-01", ReminderAction::Reopen, 0);
        store.set_actor("Sam");

        store.fire_reminders("2020-03-01".into(), false).unwrap();

        let todo = lane(&store, &project, TaskStatus::Todo);
        let moved = store.get_task_for_test(&done.id);
        assert_eq!(moved.status, TaskStatus::Todo);
        assert_eq!(moved.lane_id, todo.id);
        assert_eq!(moved.notes, "- [x] Ask");
        assert_eq!(titles_in(&store, &todo), ["Old", "Renew cert"]);
        assert_eq!(store.get_task_for_test(&task.id).lane_id, todo.id);
        let history = store.task_history(done.id).unwrap();
        for field in ["status", "reminder fired"] {
            let entry = history.iter().find(|change| change.field == field).unwrap();
            assert_eq!(entry.actor, "Reminder", "{field}");
        }
    }

    #[test]
    fn copy_keeps_the_details_drops_the_due_date_and_writes_as_reminder() {
        let (store, project, task) = reminder_fixture();
        let module = store.create_module(project.id.clone(), "Launch".into(), "".into()).unwrap();
        let source = store.get_task_for_test(&task.id);
        let due = Some("2026-12-01".to_string());
        let edited = TaskItem {
            module_id: Some(module.id.clone()),
            priority: Priority::High,
            kind: TaskKind::Bug,
            due_date: due,
            ..source
        };
        store.update_task(edited).unwrap();
        store.set_task_assignee(task.id.clone(), "Alex Kim".into()).unwrap();
        remind(&store, &task, "2020-01-01", ReminderAction::Copy, 0);
        store.set_actor("Sam");

        let fired = store.fire_reminders("2020-03-01".into(), false).unwrap();

        let new_id = fired[0].new_task_id.clone().unwrap();
        let copy = store.get_task_for_test(&new_id);
        assert_eq!((copy.kind, copy.priority, copy.status), (TaskKind::Bug, Priority::High, TaskStatus::Todo));
        assert_eq!(copy.module_id, Some(module.id));
        assert_eq!((copy.assignee.as_str(), copy.due_date), ("Alex Kim", None));
        let todo = lane(&store, &project, TaskStatus::Todo);
        let first = store.tasks(project.id).unwrap().into_iter().find(|t| t.lane_id == todo.id).unwrap();
        assert_eq!(first.id, new_id);
        for id in [&task.id, &new_id] {
            let history = store.task_history(id.clone()).unwrap();
            assert_eq!(history.iter().filter(|change| change.field == "links").count(), 1);
            for change in history.iter().filter(|c| c.field == "links" || c.field == "reminder fired") {
                assert_eq!(change.actor, "Reminder", "{}", change.field);
            }
        }
        let created = store.task_history(new_id).unwrap().into_iter().find(|c| c.field == "created").unwrap();
        assert_eq!(created.actor, "Reminder");
    }

    #[test]
    fn a_failed_firing_is_recorded_and_does_not_stop_the_others() {
        let (store, _, task) = reminder_fixture();
        let other = store.create_project("Other".into()).unwrap();
        let broken = store.create_task(lane(&store, &other, TaskStatus::Todo).id, "Stuck".into(), false).unwrap();
        let todo = lane(&store, &other, TaskStatus::Todo);
        store.delete_lane(todo.id, lane(&store, &other, TaskStatus::Backlog).id).unwrap();
        remind(&store, &broken, "2020-01-01", ReminderAction::Copy, 0);
        remind(&store, &task, "2020-01-02", ReminderAction::Remind, 0);

        let fired = store.fire_reminders("2020-03-01".into(), false).unwrap();

        assert_eq!(fired[0].error.as_deref(), Some("This project has no To Do lane."));
        assert!(fired[1].error.is_none());
        let rows = store.reminders().unwrap();
        assert!(rows.iter().all(|row| row.last_fired_at.is_some()));
        assert_eq!(rows[0].last_error.as_deref(), Some("This project has no To Do lane."));
    }

    #[test]
    fn dry_runs_change_nothing_and_future_reminders_wait() {
        let (store, _, task) = reminder_fixture();
        remind(&store, &task, "2030-01-01", ReminderAction::Remind, 0);
        let before = store.reminders().unwrap();
        assert!(store.fire_reminders("2020-03-01".into(), false).unwrap().is_empty());
        assert_eq!(store.reminders().unwrap(), before);
        assert_eq!(store.fire_reminders("2030-01-01".into(), true).unwrap().len(), 1);
        assert_eq!(store.reminders().unwrap(), before);
        assert!(store.fire_reminders("nope".into(), false).is_err());
    }

    #[test]
    fn dismissing_and_snoozing_need_a_firing_and_a_snoozed_copy_only_reminds() {
        let (store, project, task) = reminder_fixture();
        remind(&store, &task, "2020-01-01", ReminderAction::Copy, 0);
        assert!(store.dismiss_reminder(task.id.clone()).is_err());
        store.fire_reminders("2020-03-01".into(), false).unwrap();
        assert!(store.snooze_reminder(task.id.clone(), "2020-03-01".into()).is_err());
        let snoozed = store.snooze_reminder(task.id.clone(), "2020-03-08".into()).unwrap();
        assert_eq!((snoozed.remind_on.as_str(), snoozed.fired_at), ("2020-03-08", None));

        let fired = store.fire_reminders("2020-03-08".into(), false).unwrap();

        assert_eq!((fired[0].action, fired[0].new_task_id.clone()), (ReminderAction::Remind, None));
        assert_eq!(store.tasks(project.id).unwrap().len(), 2);
        store.set_actor("Alex Kim");
        let dismissed = store.dismiss_reminder(task.id).unwrap();
        assert_eq!(dismissed.dismissed_by, "Alex Kim");
    }

    #[test]
    fn deleting_an_item_keeps_a_fired_reminder_and_drops_one_that_never_fired() {
        let (store, project, task) = reminder_fixture();
        let other = store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Other".into(), false).unwrap();
        remind(&store, &task, "2020-01-01", ReminderAction::Remind, 0);
        remind(&store, &other, "2030-01-01", ReminderAction::Remind, 0);
        store.fire_reminders("2020-03-01".into(), false).unwrap();

        store.delete_task(task.id).unwrap();
        store.delete_task(other.id).unwrap();

        let rows = store.reminders().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].task_id, None);
        assert_eq!((rows[0].task_key.as_str(), rows[0].title.as_str()), ("WEB-1", "Renew cert"));
        assert!(store.dismiss_reminder(rows[0].id.clone()).is_ok());
    }

    fn note_history(store: &ProjectStore, task: &TaskItem) -> Vec<String> {
        let history = store.task_history(task.id.clone()).unwrap();
        history.into_iter().filter(|c| c.field == "reminder").map(|c| c.new_value).collect()
    }

    #[test]
    fn adds_reminder_notes_newest_first_with_history_and_refuses_bad_ones() {
        let (store, _, task) = reminder_fixture();
        assert!(store.add_reminder_note(task.id.clone(), "Early".into()).is_err());
        assert!(matches!(store.add_reminder_note("missing".into(), "x".into()), Err(CoreError::NotFound { .. })));
        remind(&store, &task, "2030-01-01", ReminderAction::Remind, 0);
        store.set_actor("Sam Lee");
        let first = store.add_reminder_note(task.id.clone(), "  Called the vendor  ".into()).unwrap();
        assert!(!first.id.is_empty() && first.created_at > 0);
        assert_eq!((first.author.as_str(), first.body.as_str()), ("Sam Lee", "Called the vendor"));
        let second = store.add_reminder_note(task.id.clone(), "Second".into()).unwrap();
        let third = store.add_reminder_note(task.id.clone(), "Third".into()).unwrap();
        assert!(first.created_at < second.created_at && second.created_at < third.created_at);
        let notes = store.reminders().unwrap().remove(0).notes;
        assert_eq!(notes, vec![third, second, first]);
        assert!(note_history(&store, &task).contains(&"note added: Called the vendor".to_string()));

        let before = note_history(&store, &task).len();
        let long = "x".repeat(MAX_REMINDER_NOTE_BODY);
        let too_long = "x".repeat(MAX_REMINDER_NOTE_BODY + 1);
        for bad in ["", "   ", "a\nb", "a\rb", "a\tb", too_long.as_str()] {
            let refused = store.add_reminder_note(task.id.clone(), bad.into());
            assert!(matches!(refused, Err(CoreError::InvalidInput { .. })), "{bad:?}");
        }
        assert_eq!(note_history(&store, &task).len(), before);
        assert_eq!(store.reminders().unwrap()[0].notes.len(), 3);
        assert!(store.add_reminder_note(task.id.clone(), long).is_ok());
    }

    #[test]
    fn only_the_author_deletes_a_note_unless_any_author() {
        let (store, _, task) = reminder_fixture();
        remind(&store, &task, "2030-01-01", ReminderAction::Remind, 0);
        store.set_actor("Sam Lee");
        let mine = store.add_reminder_note(task.id.clone(), "Mine".into()).unwrap();
        store.set_actor("Alex Kim");
        assert!(matches!(store.delete_reminder_note(mine.id.clone(), false), Err(CoreError::InvalidInput { .. })));
        assert_eq!(store.reminders().unwrap()[0].notes.len(), 1);
        store.delete_reminder_note(mine.id.clone(), true).unwrap();
        assert!(store.reminders().unwrap()[0].notes.is_empty());
        assert!(note_history(&store, &task).contains(&"note removed: Mine".to_string()));
        assert!(matches!(store.delete_reminder_note(mine.id, true), Err(CoreError::NotFound { .. })));
        let own = store.add_reminder_note(task.id.clone(), "Own".into()).unwrap();
        store.delete_reminder_note(own.id, false).unwrap();
    }

    #[test]
    fn notes_survive_set_reminder_and_go_with_clear_reminder() {
        let (store, _, task) = reminder_fixture();
        remind(&store, &task, "2030-01-01", ReminderAction::Remind, 0);
        let note = store.add_reminder_note(task.id.clone(), "Keep".into()).unwrap();
        let again = remind(&store, &task, "2031-01-01", ReminderAction::Remind, 0);
        assert_eq!(again.notes, vec![note]);
        assert_eq!(store.reminders().unwrap()[0].notes, again.notes);
        store.clear_reminder(task.id.clone()).unwrap();
        assert!(remind(&store, &task, "2031-01-01", ReminderAction::Remind, 0).notes.is_empty());
    }

    #[test]
    fn notes_follow_a_repeating_copy_and_stay_after_a_plain_copy() {
        let (store, project, task) = reminder_fixture();
        remind(&store, &task, "2020-01-31", ReminderAction::Copy, 1);
        let note = store.add_reminder_note(task.id.clone(), "Carry".into()).unwrap();
        let fired = store.fire_reminders("2020-03-01".into(), false).unwrap();
        let new_id = fired[0].new_task_id.clone().unwrap();
        let moved = store.reminders().unwrap().remove(0);
        assert_eq!((moved.task_id.as_deref(), moved.notes), (Some(new_id.as_str()), vec![note]));

        let other = store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Other".into(), false).unwrap();
        remind(&store, &other, "2020-01-01", ReminderAction::Copy, 0);
        let kept = store.add_reminder_note(other.id.clone(), "Stay".into()).unwrap();
        let fired = store.fire_reminders("2020-03-02".into(), false).unwrap();
        assert!(fired.iter().any(|f| f.new_task_id.is_some()));
        let all = store.reminders().unwrap();
        let stayed = all.into_iter().find(|r| r.task_id.as_deref() == Some(other.id.as_str())).unwrap();
        assert_eq!(stayed.notes, vec![kept]);
    }

    #[test]
    fn deleting_an_item_drops_notes_of_an_unfired_reminder_and_keeps_a_fired_ones() {
        let (store, project, task) = reminder_fixture();
        let other = store.create_task(lane(&store, &project, TaskStatus::Todo).id, "Other".into(), false).unwrap();
        remind(&store, &task, "2020-01-01", ReminderAction::Remind, 0);
        remind(&store, &other, "2030-01-01", ReminderAction::Remind, 0);
        store.add_reminder_note(task.id.clone(), "Fired".into()).unwrap();
        store.add_reminder_note(other.id.clone(), "Unfired".into()).unwrap();
        store.fire_reminders("2020-03-01".into(), false).unwrap();
        store.delete_task(task.id).unwrap();
        store.delete_task(other.id).unwrap();
        let rows = store.reminders().unwrap();
        assert_eq!(rows.len(), 1);
        let bodies: Vec<_> = rows[0].notes.iter().map(|n| n.body.as_str()).collect();
        assert_eq!(bodies, ["Fired"]);
        store.delete_reminder_note(rows[0].notes[0].id.clone(), true).unwrap();
        assert!(store.reminders().unwrap()[0].notes.is_empty());
    }

    #[test]
    fn rename_person_renames_note_authors() {
        let (store, _, task) = reminder_fixture();
        remind(&store, &task, "2030-01-01", ReminderAction::Remind, 0);
        store.set_actor("Sam Lee");
        store.add_reminder_note(task.id, "Hi".into()).unwrap();
        store.rename_person("Sam Lee".into(), "Sam Lee-Kim".into()).unwrap();
        assert_eq!(store.reminders().unwrap()[0].notes[0].author, "Sam Lee-Kim");
    }

    impl ProjectStore {
        fn get_task_for_test(&self, id: &str) -> TaskItem {
            db::task(&self.connection(), id).unwrap()
        }
    }
}
