use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::error::CoreError;
use crate::model::{
    AgentSession, Cycle, DEFAULT_PROJECT_ICON, ItemLink, Lane, LinkKind, Module, PROJECT_COLORS, Pin, PinKind, Project,
    ProjectPerson, ProjectRole, ReminderNote, TaskArrival, TaskAssignment, TaskChange, TaskItem, TaskLabel,
    TaskReminder, TaskStatus, suggested_key,
};

type Migration = fn(&Connection) -> Result<(), CoreError>;

const MIGRATIONS: &[Migration] = &[
    create_projects_and_tasks,
    add_lanes,
    add_keys_numbers_and_labels,
    add_kinds_cycles_and_modules,
    add_project_themes,
    add_pins,
    add_task_history,
    add_task_archive,
    add_task_agent,
    add_task_agent_claim,
    add_task_commit_metadata,
    add_project_repository,
    add_history_actor,
    add_task_assignee,
    add_project_people,
    add_item_links,
    add_task_reminders,
    add_reminder_notes,
    add_task_device,
    add_task_devices,
];

pub(crate) const DEFAULT_LANES: [(&str, TaskStatus); 4] = [
    ("Backlog", TaskStatus::Backlog),
    ("To Do", TaskStatus::Todo),
    ("In Progress", TaskStatus::Doing),
    ("Done", TaskStatus::Done),
];

const PROJECT_COLUMNS: &str = "id, name, notes, archived, sort_order, created_at, key, icon, color, theme_colors, theme_mode, theme_intensity, theme_grain";
const LABEL_COLUMNS: &str = "id, project_id, name, color, sort_order";
const CYCLE_COLUMNS: &str = "id, project_id, name, start_date, end_date, sort_order";
const MODULE_COLUMNS: &str = "id, project_id, name, description, sort_order";
const LANE_COLUMNS: &str = "id, project_id, name, status, sort_order";
const TASK_COLUMNS: &str = "t.id, t.project_id, t.lane_id, t.title, t.notes, t.status, t.priority, t.due_date, \
     t.sort_order, t.created_at, t.completed_at, t.number, \
     (SELECT group_concat(tl.label_id, ',') FROM task_label tl WHERE tl.task_id = t.id), \
     t.kind, t.cycle_id, t.module_id, t.archived_at, t.agent, t.agent_session, t.agent_claim, t.commit_id, t.commit_date, t.assignee, \
     (SELECT group_concat(td.position || ':' || td.device, ',') FROM task_device td WHERE td.task_id = t.id)";

/// The tasks people can see on the boards, as a condition on `task t`: not archived, in a project
/// that isn't archived either.
const VISIBLE_TASK: &str = "t.archived_at IS NULL AND t.project_id IN (SELECT id FROM project WHERE archived = 0)";

pub(crate) fn prepare(conn: &Connection) -> Result<(), CoreError> {
    // The app and the `openboard` command can write at once; wait for the other instead of failing.
    // A 512 KB page cache instead of SQLite's 2 MB: a store is small, and the system's file cache
    // holds the rest.
    conn.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000; PRAGMA cache_size = -512;",
    )?;
    // One migration per transaction, each reading the version inside it: the store opens its
    // connection with BEGIN IMMEDIATE, so a second process opening the file at the same moment waits
    // for the first one's migration and then sees it done, instead of running it again.
    loop {
        let transaction = conn.unchecked_transaction()?;
        let applied: i64 = transaction.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        let applied = usize::try_from(applied).unwrap_or(usize::MAX);
        if applied > MIGRATIONS.len() {
            return Err(CoreError::Storage {
                message: format!("The data file was written by a newer OpenBoard (schema {applied})."),
            });
        }
        let Some(migrate) = MIGRATIONS.get(applied) else {
            transaction.commit()?;
            return Ok(());
        };
        migrate(&transaction)?;
        transaction.pragma_update(None, "user_version", applied as i64 + 1)?;
        transaction.commit()?;
    }
}

fn create_projects_and_tasks(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        r"
        CREATE TABLE project (
            id          TEXT PRIMARY KEY,
            name        TEXT NOT NULL,
            notes       TEXT NOT NULL DEFAULT '',
            archived    INTEGER NOT NULL DEFAULT 0,
            sort_order  INTEGER NOT NULL,
            created_at  INTEGER NOT NULL
        );
        CREATE TABLE task (
            id            TEXT PRIMARY KEY,
            project_id    TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
            title         TEXT NOT NULL,
            notes         TEXT NOT NULL DEFAULT '',
            status        TEXT NOT NULL CHECK (status IN ('todo', 'doing', 'done')),
            priority      TEXT NOT NULL CHECK (priority IN ('low', 'normal', 'high')),
            due_date      TEXT,
            sort_order    INTEGER NOT NULL,
            created_at    INTEGER NOT NULL,
            completed_at  INTEGER
        );
        CREATE INDEX task_by_project ON task (project_id, sort_order);
        CREATE INDEX task_by_due_date ON task (due_date) WHERE status != 'done';
        ",
    )?;
    Ok(())
}

/// SQLite cannot change a CHECK constraint in place, so the task table is rebuilt with `lane_id`.
fn add_lanes(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        r"
        CREATE TABLE lane (
            id          TEXT PRIMARY KEY,
            project_id  TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
            name        TEXT NOT NULL,
            status      TEXT NOT NULL CHECK (status IN ('backlog', 'todo', 'doing', 'done')),
            sort_order  INTEGER NOT NULL
        );
        CREATE INDEX lane_by_project ON lane (project_id, sort_order);
        ",
    )?;
    let project_ids: Vec<String> =
        conn.prepare("SELECT id FROM project")?.query_map([], |row| row.get(0))?.collect::<Result<_, _>>()?;
    for project_id in project_ids {
        insert_default_lanes(conn, &project_id)?;
    }
    conn.execute_batch(
        r"
        CREATE TABLE task_with_lane (
            id            TEXT PRIMARY KEY,
            project_id    TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
            lane_id       TEXT NOT NULL REFERENCES lane(id) ON DELETE CASCADE,
            title         TEXT NOT NULL,
            notes         TEXT NOT NULL DEFAULT '',
            status        TEXT NOT NULL CHECK (status IN ('backlog', 'todo', 'doing', 'done')),
            priority      TEXT NOT NULL CHECK (priority IN ('low', 'normal', 'high')),
            due_date      TEXT,
            sort_order    INTEGER NOT NULL,
            created_at    INTEGER NOT NULL,
            completed_at  INTEGER
        );
        INSERT INTO task_with_lane
            SELECT t.id, t.project_id,
                   (SELECT l.id FROM lane l
                     WHERE l.project_id = t.project_id AND l.status = t.status
                     ORDER BY l.sort_order LIMIT 1),
                   t.title, t.notes, t.status, t.priority, t.due_date, t.sort_order, t.created_at, t.completed_at
              FROM task t;
        DROP TABLE task;
        ALTER TABLE task_with_lane RENAME TO task;
        CREATE INDEX task_by_lane ON task (lane_id, sort_order);
        CREATE INDEX task_by_due_date ON task (due_date) WHERE status != 'done';
        ",
    )?;
    Ok(())
}

/// Adds project keys, icons, colors, per-project task numbers, labels, and the five
/// priorities. The task table is rebuilt once more, this time without CHECK constraints on enums:
/// Rust already rejects unknown values, and future enum cases then need no table rebuild.
fn add_keys_numbers_and_labels(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        r"
        ALTER TABLE project ADD COLUMN key TEXT NOT NULL DEFAULT '';
        ALTER TABLE project ADD COLUMN icon TEXT NOT NULL DEFAULT '';
        ALTER TABLE project ADD COLUMN color TEXT NOT NULL DEFAULT '';
        ALTER TABLE project ADD COLUMN next_number INTEGER NOT NULL DEFAULT 1;
        CREATE TABLE label (
            id          TEXT PRIMARY KEY,
            project_id  TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
            name        TEXT NOT NULL,
            color       TEXT NOT NULL,
            sort_order  INTEGER NOT NULL
        );
        CREATE INDEX label_by_project ON label (project_id, sort_order);
        CREATE TABLE task_numbered (
            id            TEXT PRIMARY KEY,
            project_id    TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
            lane_id       TEXT NOT NULL REFERENCES lane(id) ON DELETE CASCADE,
            number        INTEGER NOT NULL DEFAULT 0,
            title         TEXT NOT NULL,
            notes         TEXT NOT NULL DEFAULT '',
            status        TEXT NOT NULL,
            priority      TEXT NOT NULL,
            due_date      TEXT,
            sort_order    INTEGER NOT NULL,
            created_at    INTEGER NOT NULL,
            completed_at  INTEGER
        );
        INSERT INTO task_numbered
            SELECT id, project_id, lane_id, 0, title, notes, status,
                   CASE priority WHEN 'normal' THEN 'none' ELSE priority END,
                   due_date, sort_order, created_at, completed_at
              FROM task;
        DROP TABLE task;
        ALTER TABLE task_numbered RENAME TO task;
        CREATE INDEX task_by_lane ON task (lane_id, sort_order);
        CREATE INDEX task_by_due_date ON task (due_date) WHERE status != 'done';
        CREATE TABLE task_label (
            task_id   TEXT NOT NULL REFERENCES task(id) ON DELETE CASCADE,
            label_id  TEXT NOT NULL REFERENCES label(id) ON DELETE CASCADE,
            PRIMARY KEY (task_id, label_id)
        );
        CREATE INDEX task_label_by_label ON task_label (label_id);
        ",
    )?;
    let projects: Vec<(String, String)> = conn
        .prepare("SELECT id, name FROM project ORDER BY sort_order, created_at")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (index, (id, name)) in projects.iter().enumerate() {
        let key = unique_key(conn, &suggested_key(name), id)?;
        conn.execute(
            "UPDATE project SET key = ?2, icon = ?3, color = ?4 WHERE id = ?1",
            params![id, key, DEFAULT_PROJECT_ICON, PROJECT_COLORS[index % PROJECT_COLORS.len()]],
        )?;
        conn.execute(
            "UPDATE task SET number = (
                 SELECT COUNT(*) FROM task earlier
                  WHERE earlier.project_id = task.project_id
                    AND (earlier.created_at, earlier.sort_order, earlier.id) <= (task.created_at, task.sort_order, task.id))
             WHERE project_id = ?1",
            [id],
        )?;
        sync_next_number(conn, id)?;
    }
    Ok(())
}

fn add_kinds_cycles_and_modules(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        r"
        CREATE TABLE cycle (
            id          TEXT PRIMARY KEY,
            project_id  TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
            name        TEXT NOT NULL,
            start_date  TEXT NOT NULL,
            end_date    TEXT NOT NULL,
            sort_order  INTEGER NOT NULL
        );
        CREATE INDEX cycle_by_project ON cycle (project_id, start_date);
        CREATE TABLE module (
            id           TEXT PRIMARY KEY,
            project_id   TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
            name         TEXT NOT NULL,
            description  TEXT NOT NULL DEFAULT '',
            sort_order   INTEGER NOT NULL
        );
        CREATE INDEX module_by_project ON module (project_id, sort_order);
        ALTER TABLE task ADD COLUMN kind TEXT NOT NULL DEFAULT 'task';
        ALTER TABLE task ADD COLUMN cycle_id TEXT REFERENCES cycle(id) ON DELETE SET NULL;
        ALTER TABLE task ADD COLUMN module_id TEXT REFERENCES module(id) ON DELETE SET NULL;
        ",
    )?;
    Ok(())
}

/// Adds the window theme of a project: gradient colors (comma separated), light or dark mode,
/// intensity, and grain.
fn add_project_themes(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        r"
        ALTER TABLE project ADD COLUMN theme_colors TEXT NOT NULL DEFAULT '';
        ALTER TABLE project ADD COLUMN theme_mode TEXT NOT NULL DEFAULT 'auto';
        ALTER TABLE project ADD COLUMN theme_intensity INTEGER NOT NULL DEFAULT 50;
        ALTER TABLE project ADD COLUMN theme_grain INTEGER NOT NULL DEFAULT 0;
        ",
    )?;
    Ok(())
}

/// Archived tasks leave the board but stay in the store, ready to restore.
fn add_project_repository(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch("CREATE TABLE project_repository (project_id TEXT PRIMARY KEY REFERENCES project(id) ON DELETE CASCADE, path TEXT NOT NULL);")?;
    Ok(())
}

fn add_task_commit_metadata(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch("ALTER TABLE task ADD COLUMN commit_id TEXT; ALTER TABLE task ADD COLUMN commit_date TEXT;")?;
    Ok(())
}

fn add_task_archive(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch("ALTER TABLE task ADD COLUMN archived_at INTEGER;")?;
    Ok(())
}

/// The agent that holds a task, and what it's doing with it.
fn add_task_agent(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        r"
        ALTER TABLE task ADD COLUMN agent TEXT NOT NULL DEFAULT '';
        ALTER TABLE task ADD COLUMN agent_session TEXT NOT NULL DEFAULT '';
        ",
    )?;
    Ok(())
}

/// The key of the claim that holds a task, so two sessions of one agent don't share a claim.
fn add_task_agent_claim(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch("ALTER TABLE task ADD COLUMN agent_claim TEXT NOT NULL DEFAULT '';")?;
    Ok(())
}

/// Each task keeps a list of its changes.
fn add_task_history(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        r"
        CREATE TABLE task_change (
            seq        INTEGER PRIMARY KEY AUTOINCREMENT,
            task_id    TEXT NOT NULL REFERENCES task(id) ON DELETE CASCADE,
            at         INTEGER NOT NULL,
            field      TEXT NOT NULL,
            old_value  TEXT NOT NULL DEFAULT '',
            new_value  TEXT NOT NULL DEFAULT ''
        );
        CREATE INDEX task_change_by_task ON task_change (task_id, at);
        ",
    )?;
    Ok(())
}

fn add_history_actor(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch("ALTER TABLE task_change ADD COLUMN actor TEXT NOT NULL DEFAULT '';")?;
    Ok(())
}

fn add_task_assignee(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch("ALTER TABLE task ADD COLUMN assignee TEXT NOT NULL DEFAULT '';")?;
    Ok(())
}

/// The computer a task is about, indexed for the list of a device's items.
fn add_task_device(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        r"
        ALTER TABLE task ADD COLUMN device TEXT NOT NULL DEFAULT '';
        CREATE INDEX task_by_device ON task (device) WHERE device != '';
        ",
    )?;
    Ok(())
}

/// A task can be about several computers, kept in order in a table of their own. The single column
/// goes, so there is one source of truth.
fn add_task_devices(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        r"
        CREATE TABLE task_device (
            task_id   TEXT NOT NULL REFERENCES task(id) ON DELETE CASCADE,
            device    TEXT NOT NULL,
            position  INTEGER NOT NULL,
            PRIMARY KEY (task_id, device)
        );
        CREATE INDEX task_device_by_device ON task_device (device);
        INSERT INTO task_device (task_id, device, position)
            SELECT id, upper(trim(device)), 0 FROM task WHERE trim(device) != '';
        DROP INDEX task_by_device;
        ALTER TABLE task DROP COLUMN device;
        ",
    )?;
    Ok(())
}

fn add_project_people(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        r"
        CREATE TABLE project_person (
            project_id  TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
            name        TEXT NOT NULL,
            role        TEXT NOT NULL CHECK (role IN ('lead', 'member')),
            sort_order  INTEGER NOT NULL,
            PRIMARY KEY (project_id, name)
        );
        CREATE UNIQUE INDEX project_lead ON project_person (project_id) WHERE role = 'lead';
        ",
    )?;
    Ok(())
}

/// Links between work items: `blocks` and `relates` point at another item, `evidence` at a web
/// address or file path. A link goes when either item is deleted.
fn add_item_links(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        r"
        CREATE TABLE item_link (
            id          TEXT PRIMARY KEY,
            source_item TEXT NOT NULL REFERENCES task(id) ON DELETE CASCADE,
            kind        TEXT NOT NULL CHECK (kind IN ('blocks', 'relates', 'evidence')),
            target_item TEXT REFERENCES task(id) ON DELETE CASCADE,
            target_ref  TEXT,
            created_at  INTEGER NOT NULL,
            CHECK (
                (kind IN ('blocks', 'relates') AND target_item IS NOT NULL AND target_ref IS NULL) OR
                (kind = 'evidence' AND target_item IS NULL AND target_ref IS NOT NULL)
            )
        );
        CREATE INDEX item_link_by_source ON item_link (source_item);
        CREATE INDEX item_link_by_target ON item_link (target_item);
        ",
    )?;
    Ok(())
}

/// One reminder per work item. It outlives a fired item's deletion (the item column goes NULL).
fn add_task_reminders(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        r"
        CREATE TABLE task_reminder (
            id            TEXT PRIMARY KEY,
            task_id       TEXT UNIQUE REFERENCES task(id) ON DELETE SET NULL,
            task_key      TEXT NOT NULL DEFAULT '',
            title         TEXT NOT NULL DEFAULT '',
            remind_on     TEXT NOT NULL,
            person        TEXT NOT NULL,
            note          TEXT NOT NULL DEFAULT '',
            action        TEXT NOT NULL CHECK (action IN ('remind', 'reopen', 'copy')),
            repeat_months INTEGER NOT NULL DEFAULT 0,
            fired_at      INTEGER,
            dismissed_at  INTEGER,
            dismissed_by  TEXT NOT NULL DEFAULT '',
            last_error    TEXT,
            created_by    TEXT NOT NULL DEFAULT '',
            created_at    INTEGER NOT NULL,
            last_fired_at INTEGER,
            last_fired_on TEXT,
            snoozed_from  TEXT
        );
        CREATE INDEX task_reminder_by_date ON task_reminder (remind_on);
        ",
    )?;
    Ok(())
}

/// A dated note log per reminder; the notes go when the reminder row does.
fn add_reminder_notes(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        r"
        CREATE TABLE task_reminder_note (
            id          TEXT PRIMARY KEY,
            reminder_id TEXT NOT NULL REFERENCES task_reminder(id) ON DELETE CASCADE,
            author      TEXT NOT NULL DEFAULT '',
            created_at  INTEGER NOT NULL,
            body        TEXT NOT NULL
        );
        CREATE INDEX task_reminder_note_by_reminder ON task_reminder_note (reminder_id, created_at);
        ",
    )?;
    Ok(())
}

const REMINDER_COLUMNS: &str = "id, task_id, task_key, title, remind_on, person, note, action, repeat_months, \
     fired_at, dismissed_at, dismissed_by, last_error, created_by, created_at, last_fired_at, last_fired_on, \
     snoozed_from";

fn reminder_from_row(row: &Row<'_>) -> rusqlite::Result<TaskReminder> {
    Ok(TaskReminder {
        id: row.get(0)?,
        task_id: row.get(1)?,
        task_key: row.get(2)?,
        title: row.get(3)?,
        remind_on: row.get(4)?,
        person: row.get(5)?,
        note: row.get(6)?,
        action: row.get(7)?,
        repeat_months: row.get(8)?,
        fired_at: row.get(9)?,
        dismissed_at: row.get(10)?,
        dismissed_by: row.get(11)?,
        last_error: row.get(12)?,
        created_by: row.get(13)?,
        created_at: row.get(14)?,
        last_fired_at: row.get(15)?,
        last_fired_on: row.get(16)?,
        snoozed_from: row.get(17)?,
        notes: Vec::new(),
    })
}

fn reminder_note_from_row(row: &Row<'_>) -> rusqlite::Result<ReminderNote> {
    Ok(ReminderNote { id: row.get(0)?, author: row.get(1)?, created_at: row.get(2)?, body: row.get(3)? })
}

/// Every reminder, the newest date last, each with its notes (newest first).
pub(crate) fn reminders(conn: &Connection) -> Result<Vec<TaskReminder>, CoreError> {
    let mut statement = conn
        .prepare_cached(&format!("SELECT {REMINDER_COLUMNS} FROM task_reminder ORDER BY remind_on, created_at, id"))?;
    let rows = statement.query_map([], reminder_from_row)?;
    let mut reminders: Vec<TaskReminder> = rows.collect::<Result<_, _>>()?;
    let mut notes: HashMap<String, Vec<ReminderNote>> = HashMap::new();
    let mut statement = conn.prepare_cached(
        "SELECT id, author, created_at, body, reminder_id FROM task_reminder_note ORDER BY created_at DESC, id DESC",
    )?;
    let rows = statement.query_map([], |row| Ok((row.get::<_, String>(4)?, reminder_note_from_row(row)?)))?;
    for row in rows {
        let (reminder_id, note) = row?;
        notes.entry(reminder_id).or_default().push(note);
    }
    for reminder in &mut reminders {
        reminder.notes = notes.remove(&reminder.id).unwrap_or_default();
    }
    Ok(reminders)
}

/// The reminder's notes, newest first.
pub(crate) fn reminder_notes(conn: &Connection, reminder_id: &str) -> Result<Vec<ReminderNote>, CoreError> {
    let mut statement = conn.prepare_cached(
        "SELECT id, author, created_at, body FROM task_reminder_note WHERE reminder_id = ?1
         ORDER BY created_at DESC, id DESC",
    )?;
    let rows = statement.query_map([reminder_id], reminder_note_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn with_notes(conn: &Connection, reminder: Option<TaskReminder>) -> Result<Option<TaskReminder>, CoreError> {
    match reminder {
        Some(mut reminder) => {
            reminder.notes = reminder_notes(conn, &reminder.id)?;
            Ok(Some(reminder))
        }
        None => Ok(None),
    }
}

pub(crate) fn reminder_for_task(conn: &Connection, task_id: &str) -> Result<Option<TaskReminder>, CoreError> {
    let reminder = conn
        .prepare_cached(&format!("SELECT {REMINDER_COLUMNS} FROM task_reminder WHERE task_id = ?1"))?
        .query_row([task_id], reminder_from_row)
        .optional()?;
    with_notes(conn, reminder)
}

pub(crate) fn reminder_by_id(conn: &Connection, id: &str) -> Result<Option<TaskReminder>, CoreError> {
    let reminder = conn
        .prepare_cached(&format!("SELECT {REMINDER_COLUMNS} FROM task_reminder WHERE id = ?1"))?
        .query_row([id], reminder_from_row)
        .optional()?;
    with_notes(conn, reminder)
}

/// Adds or replaces (by id) one note on a reminder.
pub(crate) fn upsert_reminder_note(conn: &Connection, reminder_id: &str, note: &ReminderNote) -> Result<(), CoreError> {
    conn.prepare_cached(
        "INSERT INTO task_reminder_note (id, reminder_id, author, created_at, body) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (id) DO UPDATE SET reminder_id = excluded.reminder_id, author = excluded.author,
             created_at = excluded.created_at, body = excluded.body",
    )?
    .execute(params![note.id, reminder_id, note.author, note.created_at, note.body])?;
    Ok(())
}

/// The note with `id` and the id of the reminder it is on.
pub(crate) fn reminder_note(conn: &Connection, id: &str) -> Result<Option<(String, ReminderNote)>, CoreError> {
    Ok(conn
        .prepare_cached("SELECT id, author, created_at, body, reminder_id FROM task_reminder_note WHERE id = ?1")?
        .query_row([id], |row| Ok((row.get::<_, String>(4)?, reminder_note_from_row(row)?)))
        .optional()?)
}

pub(crate) fn delete_reminder_note(conn: &Connection, id: &str) -> Result<(), CoreError> {
    conn.prepare_cached("DELETE FROM task_reminder_note WHERE id = ?1")?.execute([id])?;
    Ok(())
}

/// The newest `created_at` among a reminder's notes.
pub(crate) fn newest_reminder_note_time(conn: &Connection, reminder_id: &str) -> Result<Option<i64>, CoreError> {
    Ok(conn
        .prepare_cached("SELECT MAX(created_at) FROM task_reminder_note WHERE reminder_id = ?1")?
        .query_row([reminder_id], |row| row.get(0))?)
}

pub(crate) fn upsert_reminder(conn: &Connection, reminder: &TaskReminder) -> Result<(), CoreError> {
    conn.prepare_cached(
        "INSERT INTO task_reminder (id, task_id, task_key, title, remind_on, person, note, action, repeat_months,
             fired_at, dismissed_at, dismissed_by, last_error, created_by, created_at, last_fired_at,
             last_fired_on, snoozed_from)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
         ON CONFLICT (id) DO UPDATE SET
             task_id = excluded.task_id, task_key = excluded.task_key, title = excluded.title,
             remind_on = excluded.remind_on, person = excluded.person, note = excluded.note,
             action = excluded.action, repeat_months = excluded.repeat_months, fired_at = excluded.fired_at,
             dismissed_at = excluded.dismissed_at, dismissed_by = excluded.dismissed_by,
             last_error = excluded.last_error, created_by = excluded.created_by, created_at = excluded.created_at,
             last_fired_at = excluded.last_fired_at, last_fired_on = excluded.last_fired_on,
             snoozed_from = excluded.snoozed_from",
    )?
    .execute(params![
        reminder.id,
        reminder.task_id,
        reminder.task_key,
        reminder.title,
        reminder.remind_on,
        reminder.person,
        reminder.note,
        reminder.action,
        reminder.repeat_months,
        reminder.fired_at,
        reminder.dismissed_at,
        reminder.dismissed_by,
        reminder.last_error,
        reminder.created_by,
        reminder.created_at,
        reminder.last_fired_at,
        reminder.last_fired_on,
        reminder.snoozed_from,
    ])?;
    Ok(())
}

pub(crate) fn delete_reminder(conn: &Connection, id: &str) -> Result<(), CoreError> {
    conn.prepare_cached("DELETE FROM task_reminder WHERE id = ?1")?.execute([id])?;
    Ok(())
}

/// Ids of the reminders that are due on `today`, in `reminders` order.
pub(crate) fn due_reminder_ids(conn: &Connection, today: &str) -> Result<Vec<String>, CoreError> {
    let mut statement = conn.prepare_cached(
        "SELECT id FROM task_reminder
         WHERE remind_on <= ?1 AND fired_at IS NULL AND (last_fired_on IS NULL OR last_fired_on < ?1)
         ORDER BY remind_on, created_at, id",
    )?;
    let rows = statement.query_map([today], |row| row.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn item_link_from_row(row: &Row<'_>) -> rusqlite::Result<ItemLink> {
    Ok(ItemLink {
        id: row.get(0)?,
        source_item: row.get(1)?,
        kind: row.get(2)?,
        target_item: row.get(3)?,
        target_ref: row.get(4)?,
        created_at: row.get(5)?,
    })
}

/// Links from or to `task_id`, or every link when `None`, oldest first.
pub(crate) fn item_links(conn: &Connection, task_id: Option<&str>) -> Result<Vec<ItemLink>, CoreError> {
    let mut statement = conn.prepare_cached(
        "SELECT id, source_item, kind, target_item, target_ref, created_at FROM item_link
         WHERE ?1 IS NULL OR source_item = ?1 OR target_item = ?1
         ORDER BY created_at, id",
    )?;
    let rows = statement.query_map([task_id], item_link_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn item_link(conn: &Connection, id: &str) -> Result<ItemLink, CoreError> {
    conn.query_row(
        "SELECT id, source_item, kind, target_item, target_ref, created_at FROM item_link WHERE id = ?1",
        [id],
        item_link_from_row,
    )
    .optional()?
    .ok_or_else(|| CoreError::not_found(id))
}

pub(crate) fn upsert_item_link(conn: &Connection, link: &ItemLink) -> Result<(), CoreError> {
    conn.prepare_cached(
        "INSERT INTO item_link (id, source_item, kind, target_item, target_ref, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (id) DO UPDATE SET
             source_item = excluded.source_item, kind = excluded.kind,
             target_item = excluded.target_item, target_ref = excluded.target_ref,
             created_at = excluded.created_at",
    )?
    .execute(params![link.id, link.source_item, link.kind, link.target_item, link.target_ref, link.created_at])?;
    Ok(())
}

pub(crate) fn delete_item_link(conn: &Connection, id: &str) -> Result<(), CoreError> {
    conn.prepare_cached("DELETE FROM item_link WHERE id = ?1")?.execute([id])?;
    Ok(())
}

/// The items `source_item` blocks.
pub(crate) fn blocks_targets(conn: &Connection, source_item: &str) -> Result<Vec<String>, CoreError> {
    let mut statement = conn.prepare_cached(
        "SELECT target_item FROM item_link WHERE source_item = ?1 AND kind = 'blocks' AND target_item IS NOT NULL",
    )?;
    let rows = statement.query_map([source_item], |row| row.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Whether the same link is there already. `relates` counts either way round.
pub(crate) fn item_link_exists(
    conn: &Connection,
    source_item: &str,
    kind: LinkKind,
    target_item: Option<&str>,
    target_ref: Option<&str>,
) -> Result<bool, CoreError> {
    let sql = match kind {
        LinkKind::Blocks => {
            "SELECT COUNT(*) FROM item_link WHERE source_item = ?1 AND kind = 'blocks' AND target_item = ?2"
        }
        LinkKind::Relates => {
            "SELECT COUNT(*) FROM item_link WHERE kind = 'relates'
               AND ((source_item = ?1 AND target_item = ?2) OR (source_item = ?2 AND target_item = ?1))"
        }
        LinkKind::Evidence => {
            "SELECT COUNT(*) FROM item_link WHERE source_item = ?1 AND kind = 'evidence' AND target_ref = ?2"
        }
    };
    let other = if kind == LinkKind::Evidence { target_ref } else { target_item };
    let count: i64 = conn.query_row(sql, params![source_item, other], |row| row.get(0))?;
    Ok(count > 0)
}

/// Open items (not Done, not archived) in `project_id`, or anywhere, held up by an open item that
/// blocks them.
pub(crate) fn blocked_task_ids(conn: &Connection, project_id: Option<&str>) -> Result<Vec<String>, CoreError> {
    let mut statement = conn.prepare_cached(
        "SELECT DISTINCT l.target_item
           FROM item_link l
           JOIN task blocker ON blocker.id = l.source_item
           JOIN task target ON target.id = l.target_item
          WHERE l.kind = 'blocks'
            AND blocker.status != 'done' AND blocker.archived_at IS NULL
            AND target.status != 'done' AND target.archived_at IS NULL
            AND (?1 IS NULL OR target.project_id = ?1)
          ORDER BY l.target_item",
    )?;
    let rows = statement.query_map([project_id], |row| row.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Everyone on every project (or on `project_id` only), each project's lead first.
pub(crate) fn project_people(conn: &Connection, project_id: Option<&str>) -> Result<Vec<ProjectPerson>, CoreError> {
    let mut statement = conn.prepare_cached(
        "SELECT project_id, name, role, sort_order FROM project_person
         WHERE ?1 IS NULL OR project_id = ?1 ORDER BY project_id, sort_order, name",
    )?;
    let rows = statement.query_map([project_id], |row| {
        let role: String = row.get(2)?;
        Ok(ProjectPerson {
            project_id: row.get(0)?,
            name: row.get(1)?,
            role: if role == "lead" { ProjectRole::Lead } else { ProjectRole::Member },
            sort_order: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Puts `new` wherever `old` is a person's name: assignees, project people (a project that already
/// lists `new` keeps that row and drops `old`'s), History actors and assignee changes. Returns how
/// many tasks were assigned to `old`.
pub(crate) fn rename_person(conn: &Connection, old: &str, new: &str) -> Result<u32, CoreError> {
    if old == new {
        return Ok(0);
    }
    let assigned = conn.execute("UPDATE task SET assignee = ?2 WHERE assignee = ?1", [old, new])?;
    conn.execute(
        "DELETE FROM project_person WHERE name = ?1
           AND project_id IN (SELECT project_id FROM project_person WHERE name = ?2)",
        [old, new],
    )?;
    conn.execute("UPDATE project_person SET name = ?2 WHERE name = ?1", [old, new])?;
    conn.execute("UPDATE task_reminder SET person = ?2 WHERE person = ?1", [old, new])?;
    conn.execute("UPDATE task_reminder SET created_by = ?2 WHERE created_by = ?1", [old, new])?;
    conn.execute("UPDATE task_reminder SET dismissed_by = ?2 WHERE dismissed_by = ?1", [old, new])?;
    conn.execute("UPDATE task_reminder_note SET author = ?2 WHERE author = ?1", [old, new])?;
    conn.execute("UPDATE task_change SET actor = ?2 WHERE actor = ?1", [old, new])?;
    conn.execute("UPDATE task_change SET old_value = ?2 WHERE field = 'assignee' AND old_value = ?1", [old, new])?;
    conn.execute("UPDATE task_change SET new_value = ?2 WHERE field = 'assignee' AND new_value = ?1", [old, new])?;
    Ok(assigned as u32)
}

/// Replaces the project's people with `people`, in order.
pub(crate) fn set_project_people(
    conn: &Connection,
    project_id: &str,
    people: &[ProjectPerson],
) -> Result<(), CoreError> {
    conn.execute("DELETE FROM project_person WHERE project_id = ?1", [project_id])?;
    let mut insert =
        conn.prepare_cached("INSERT INTO project_person (project_id, name, role, sort_order) VALUES (?1, ?2, ?3, ?4)")?;
    for person in people {
        let role = match person.role {
            ProjectRole::Lead => "lead",
            ProjectRole::Member => "member",
        };
        insert.execute(params![project_id, person.name, role, person.sort_order])?;
    }
    Ok(())
}

pub(crate) fn record_change(conn: &Connection, change: &TaskChange) -> Result<(), CoreError> {
    conn.prepare_cached(
        "INSERT INTO task_change (task_id, at, field, old_value, new_value, actor) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?
    .execute(params![
        change.task_id,
        change.at,
        change.field,
        change.old_value,
        change.new_value,
        change.actor
    ])?;
    Ok(())
}

/// One History entry, by its number.
pub(crate) fn task_change(conn: &Connection, seq: i64) -> Result<TaskChange, CoreError> {
    conn.prepare_cached("SELECT task_id, at, field, old_value, new_value, actor, seq FROM task_change WHERE seq = ?1")?
        .query_row([seq], |row| {
            Ok(TaskChange {
                task_id: row.get(0)?,
                at: row.get(1)?,
                field: row.get(2)?,
                old_value: row.get(3)?,
                new_value: row.get(4)?,
                actor: row.get(5)?,
                seq: row.get(6)?,
            })
        })
        .optional()?
        .ok_or_else(|| CoreError::not_found(&format!("History entry {seq}")))
}

pub(crate) struct LatestChange {
    pub seq: i64,
    pub at: i64,
    pub field: String,
    pub old_value: String,
    pub actor: String,
}

/// The task's most recent change: its row number, time, field, old value, and actor.
pub(crate) fn latest_change(conn: &Connection, task_id: &str) -> Result<Option<LatestChange>, CoreError> {
    let mut statement = conn.prepare_cached(
        "SELECT seq, at, field, old_value, actor FROM task_change WHERE task_id = ?1 ORDER BY at DESC, seq DESC LIMIT 1",
    )?;
    let mut rows = statement.query([task_id])?;
    Ok(match rows.next()? {
        Some(row) => Some(LatestChange {
            seq: row.get(0)?,
            at: row.get(1)?,
            field: row.get(2)?,
            old_value: row.get(3)?,
            actor: row.get(4)?,
        }),
        None => None,
    })
}

/// Gives an existing change a new value and time.
pub(crate) fn extend_change(conn: &Connection, seq: i64, new_value: &str, at: i64) -> Result<(), CoreError> {
    conn.prepare_cached("UPDATE task_change SET new_value = ?2, at = ?3 WHERE seq = ?1")?
        .execute(params![seq, new_value, at])?;
    Ok(())
}

pub(crate) fn delete_change(conn: &Connection, seq: i64) -> Result<(), CoreError> {
    conn.prepare_cached("DELETE FROM task_change WHERE seq = ?1")?.execute([seq])?;
    Ok(())
}

/// A task's changes, newest first; `None` gives every task's, oldest first, for export.
pub(crate) fn task_changes(conn: &Connection, task_id: Option<&str>) -> Result<Vec<TaskChange>, CoreError> {
    let order = if task_id.is_some() { "DESC" } else { "ASC" };
    let sql = format!(
        "SELECT task_id, at, field, old_value, new_value, actor, seq FROM task_change
         WHERE ?1 IS NULL OR task_id = ?1 ORDER BY at {order}, seq {order}"
    );
    let changes = conn
        .prepare_cached(&sql)?
        .query_map([task_id], |row| {
            Ok(TaskChange {
                task_id: row.get(0)?,
                at: row.get(1)?,
                field: row.get(2)?,
                old_value: row.get(3)?,
                new_value: row.get(4)?,
                actor: row.get(5)?,
                // Only a task's own History carries entry numbers; exports don't.
                seq: if task_id.is_some() { row.get(6)? } else { 0 },
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(changes)
}

/// Each open task in the project, by id: its newest change time, or its creation time if that is
/// later or nothing has changed it.
pub(crate) fn task_activity(conn: &Connection, project_id: &str) -> Result<HashMap<String, i64>, CoreError> {
    let activity = conn
        .prepare_cached(
            "SELECT t.id, MAX(t.created_at, COALESCE(MAX(c.at), t.created_at))
             FROM task t LEFT JOIN task_change c ON c.task_id = t.id
             WHERE t.project_id = ?1 AND t.archived_at IS NULL GROUP BY t.id",
        )?
        .query_map([project_id], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(activity)
}

/// Each open task in the project that arrived there (created, or moved in) at `since` or later, by
/// id: its latest arrival and who made it.
pub(crate) fn task_arrivals(
    conn: &Connection,
    project_id: &str,
    since: i64,
) -> Result<HashMap<String, TaskArrival>, CoreError> {
    let mut arrivals = HashMap::new();
    let mut statement = conn.prepare_cached(
        "SELECT c.task_id, c.at, c.actor FROM task_change c JOIN task t ON t.id = c.task_id
         WHERE t.project_id = ?1 AND t.archived_at IS NULL AND c.field IN ('created', 'project') AND c.at >= ?2
         ORDER BY c.at, c.seq",
    )?;
    let rows = statement.query_map(params![project_id, since], |row| {
        Ok((row.get::<_, String>(0)?, TaskArrival { at: row.get(1)?, actor: row.get(2)? }))
    })?;
    for row in rows {
        let (id, arrival) = row?;
        arrivals.insert(id, arrival);
    }
    Ok(arrivals)
}

/// Each open task in the project with an assignee who got it at `since` or later, by id: their latest
/// assignment (the History entry that set the current assignee) and who made it.
pub(crate) fn task_assignments(
    conn: &Connection,
    project_id: &str,
    since: i64,
) -> Result<HashMap<String, TaskAssignment>, CoreError> {
    let mut assignments = HashMap::new();
    let mut statement = conn.prepare_cached(
        "SELECT c.task_id, c.at, c.actor, t.assignee FROM task_change c JOIN task t ON t.id = c.task_id
         WHERE t.project_id = ?1 AND t.archived_at IS NULL AND t.assignee <> ''
           AND c.field = 'assignee' AND c.new_value = t.assignee AND c.at >= ?2
         ORDER BY c.at, c.seq",
    )?;
    let rows = statement.query_map(params![project_id, since], |row| {
        Ok((row.get::<_, String>(0)?, TaskAssignment { at: row.get(1)?, actor: row.get(2)?, assignee: row.get(3)? }))
    })?;
    for row in rows {
        let (id, assignment) = row?;
        assignments.insert(id, assignment);
    }
    Ok(assignments)
}

/// Sidebar pins. One column per kind of item, so deleting the item deletes its pin.
fn add_pins(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        r"
        CREATE TABLE pin (
            id          TEXT PRIMARY KEY,
            project_id  TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
            task_id     TEXT REFERENCES task(id) ON DELETE CASCADE,
            cycle_id    TEXT REFERENCES cycle(id) ON DELETE CASCADE,
            module_id   TEXT REFERENCES module(id) ON DELETE CASCADE,
            sort_order  INTEGER NOT NULL,
            CHECK ((task_id IS NOT NULL) + (cycle_id IS NOT NULL) + (module_id IS NOT NULL) = 1)
        );
        CREATE UNIQUE INDEX pin_by_item ON pin (coalesce(task_id, cycle_id, module_id));
        CREATE INDEX pin_by_project ON pin (project_id, sort_order);
        ",
    )?;
    Ok(())
}

const PIN_COLUMNS: &str = "id, project_id, task_id, cycle_id, module_id, sort_order";

fn pin_from_row(row: &Row<'_>) -> rusqlite::Result<Pin> {
    let task: Option<String> = row.get(2)?;
    let cycle: Option<String> = row.get(3)?;
    let module: Option<String> = row.get(4)?;
    let (kind, item_id) = match (task, cycle, module) {
        (Some(id), _, _) => (PinKind::Task, id),
        (_, Some(id), _) => (PinKind::Cycle, id),
        (_, _, Some(id)) => (PinKind::Module, id),
        _ => (PinKind::Task, String::new()),
    };
    Ok(Pin { id: row.get(0)?, project_id: row.get(1)?, kind, item_id, sort_order: row.get(5)? })
}

pub(crate) fn pins(conn: &Connection, project_id: Option<&str>) -> Result<Vec<Pin>, CoreError> {
    let sql = format!(
        "SELECT {PIN_COLUMNS} FROM pin WHERE ?1 IS NULL OR project_id = ?1 ORDER BY project_id, sort_order, id"
    );
    let pins = conn.prepare_cached(&sql)?.query_map([project_id], pin_from_row)?.collect::<Result<_, _>>()?;
    Ok(pins)
}

/// A project's pins in sidebar order, leaving out pins of archived tasks.
pub(crate) fn listed_pins(conn: &Connection, project_id: &str) -> Result<Vec<Pin>, CoreError> {
    let sql = format!(
        "SELECT {PIN_COLUMNS} FROM pin WHERE project_id = ?1
         AND (task_id IS NULL OR task_id NOT IN (SELECT id FROM task WHERE archived_at IS NOT NULL))
         ORDER BY sort_order, id"
    );
    let pins = conn.prepare_cached(&sql)?.query_map([project_id], pin_from_row)?.collect::<Result<_, _>>()?;
    Ok(pins)
}

pub(crate) fn pin_for_item(conn: &Connection, kind: PinKind, item_id: &str) -> Result<Option<Pin>, CoreError> {
    let column = pin_column(kind);
    let sql = format!("SELECT {PIN_COLUMNS} FROM pin WHERE {column} = ?1");
    Ok(conn.query_row(&sql, [item_id], pin_from_row).optional()?)
}

pub(crate) fn upsert_pin(conn: &Connection, pin: &Pin) -> Result<(), CoreError> {
    let id = |kind: PinKind| (pin.kind == kind).then_some(pin.item_id.as_str());
    conn.prepare_cached(
        "INSERT INTO pin (id, project_id, task_id, cycle_id, module_id, sort_order) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (id) DO UPDATE SET
            project_id = excluded.project_id, task_id = excluded.task_id, cycle_id = excluded.cycle_id,
            module_id = excluded.module_id, sort_order = excluded.sort_order",
    )?
    .execute(params![
        pin.id,
        pin.project_id,
        id(PinKind::Task),
        id(PinKind::Cycle),
        id(PinKind::Module),
        pin.sort_order
    ])?;
    Ok(())
}

pub(crate) fn delete_pin_for_item(conn: &Connection, kind: PinKind, item_id: &str) -> Result<usize, CoreError> {
    let column = pin_column(kind);
    Ok(conn.execute(&format!("DELETE FROM pin WHERE {column} = ?1"), [item_id])?)
}

pub(crate) fn set_pin_order(conn: &Connection, ordered_ids: &[String]) -> Result<(), CoreError> {
    let mut statement = conn.prepare_cached("UPDATE pin SET sort_order = ?2 WHERE id = ?1")?;
    for (order, id) in ordered_ids.iter().enumerate() {
        statement.execute(params![id, order as i64])?;
    }
    Ok(())
}

/// The project a task, cycle, or module belongs to.
pub(crate) fn project_of_item(conn: &Connection, kind: PinKind, item_id: &str) -> Result<String, CoreError> {
    Ok(match kind {
        PinKind::Task => task(conn, item_id)?.project_id,
        PinKind::Cycle => cycle(conn, item_id)?.project_id,
        PinKind::Module => module(conn, item_id)?.project_id,
    })
}

fn pin_column(kind: PinKind) -> &'static str {
    match kind {
        PinKind::Task => "task_id",
        PinKind::Cycle => "cycle_id",
        PinKind::Module => "module_id",
    }
}

pub(crate) fn now_millis() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or_default()
}

pub(crate) fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn split_colors(joined: &str) -> Vec<String> {
    joined.split(',').filter(|color| !color.is_empty()).map(str::to_string).collect()
}

fn project_from_row(row: &Row) -> rusqlite::Result<Project> {
    Ok(Project {
        id: row.get(0)?,
        name: row.get(1)?,
        notes: row.get(2)?,
        archived: row.get(3)?,
        sort_order: row.get(4)?,
        created_at: row.get(5)?,
        key: row.get(6)?,
        icon: row.get(7)?,
        color: row.get(8)?,
        theme_colors: split_colors(&row.get::<_, String>(9)?),
        theme_mode: row.get(10)?,
        theme_intensity: row.get(11)?,
        theme_grain: row.get(12)?,
    })
}

fn label_from_row(row: &Row) -> rusqlite::Result<TaskLabel> {
    Ok(TaskLabel {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        color: row.get(3)?,
        sort_order: row.get(4)?,
    })
}

fn lane_from_row(row: &Row) -> rusqlite::Result<Lane> {
    Ok(Lane {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        status: row.get(3)?,
        sort_order: row.get(4)?,
    })
}

/// The `position:device` pairs of a task, comma separated in no set order, as its devices in order.
fn devices_in_order(joined: Option<String>) -> Vec<String> {
    let mut numbered: Vec<(i64, &str)> = joined
        .as_deref()
        .unwrap_or_default()
        .split(',')
        .filter_map(|entry| entry.split_once(':'))
        .map(|(position, device)| (position.parse().unwrap_or_default(), device))
        .collect();
    numbered.sort_unstable();
    numbered.into_iter().map(|(_, device)| device.to_string()).collect()
}

fn task_from_row(row: &Row) -> rusqlite::Result<TaskItem> {
    let devices = devices_in_order(row.get(23)?);
    Ok(TaskItem {
        id: row.get(0)?,
        project_id: row.get(1)?,
        lane_id: row.get(2)?,
        title: row.get(3)?,
        notes: row.get(4)?,
        status: row.get(5)?,
        priority: row.get(6)?,
        due_date: row.get(7)?,
        sort_order: row.get(8)?,
        created_at: row.get(9)?,
        completed_at: row.get(10)?,
        number: row.get(11)?,
        label_ids: row
            .get::<_, Option<String>>(12)?
            .map(|joined| {
                let mut ids: Vec<String> = joined.split(',').map(str::to_string).collect();
                ids.sort();
                ids
            })
            .unwrap_or_default(),
        kind: row.get(13)?,
        cycle_id: row.get(14)?,
        module_id: row.get(15)?,
        archived_at: row.get(16)?,
        agent: row.get(17)?,
        agent_session: row.get(18)?,
        agent_claim: row.get(19)?,
        commit_id: row.get(20)?,
        commit_date: row.get(21)?,
        assignee: row.get(22)?,
        device: devices.first().cloned().unwrap_or_default(),
        devices,
    })
}

fn cycle_from_row(row: &Row) -> rusqlite::Result<Cycle> {
    Ok(Cycle {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        start_date: row.get(3)?,
        end_date: row.get(4)?,
        sort_order: row.get(5)?,
    })
}

fn module_from_row(row: &Row) -> rusqlite::Result<Module> {
    Ok(Module {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        description: row.get(3)?,
        sort_order: row.get(4)?,
    })
}

pub(crate) fn cycles(conn: &Connection, project_id: Option<&str>) -> Result<Vec<Cycle>, CoreError> {
    let sql = format!(
        "SELECT {CYCLE_COLUMNS} FROM cycle WHERE ?1 IS NULL OR project_id = ?1 ORDER BY project_id, start_date, sort_order"
    );
    let mut statement = conn.prepare_cached(&sql)?;
    let rows = statement.query_map([project_id], cycle_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn cycle(conn: &Connection, id: &str) -> Result<Cycle, CoreError> {
    let sql = format!("SELECT {CYCLE_COLUMNS} FROM cycle WHERE id = ?1");
    conn.query_row(&sql, [id], cycle_from_row).optional()?.ok_or_else(|| CoreError::not_found(id))
}

pub(crate) fn upsert_cycle(conn: &Connection, cycle: &Cycle) -> Result<(), CoreError> {
    conn.prepare_cached(
        "INSERT INTO cycle (id, project_id, name, start_date, end_date, sort_order) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (id) DO UPDATE SET
             project_id = excluded.project_id, name = excluded.name, start_date = excluded.start_date,
             end_date = excluded.end_date, sort_order = excluded.sort_order",
    )?
    .execute(params![
        cycle.id,
        cycle.project_id,
        cycle.name,
        cycle.start_date,
        cycle.end_date,
        cycle.sort_order
    ])?;
    Ok(())
}

pub(crate) fn modules(conn: &Connection, project_id: Option<&str>) -> Result<Vec<Module>, CoreError> {
    let sql = format!(
        "SELECT {MODULE_COLUMNS} FROM module WHERE ?1 IS NULL OR project_id = ?1 ORDER BY project_id, sort_order, name"
    );
    let mut statement = conn.prepare_cached(&sql)?;
    let rows = statement.query_map([project_id], module_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn module(conn: &Connection, id: &str) -> Result<Module, CoreError> {
    let sql = format!("SELECT {MODULE_COLUMNS} FROM module WHERE id = ?1");
    conn.query_row(&sql, [id], module_from_row).optional()?.ok_or_else(|| CoreError::not_found(id))
}

pub(crate) fn upsert_module(conn: &Connection, module: &Module) -> Result<(), CoreError> {
    conn.prepare_cached(
        "INSERT INTO module (id, project_id, name, description, sort_order) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (id) DO UPDATE SET
             project_id = excluded.project_id, name = excluded.name,
             description = excluded.description, sort_order = excluded.sort_order",
    )?
    .execute(params![module.id, module.project_id, module.name, module.description, module.sort_order])?;
    Ok(())
}

pub(crate) fn next_order(conn: &Connection, table: &str, project_id: &str) -> Result<i64, CoreError> {
    let sql = format!("SELECT COALESCE(MAX(sort_order), 0) + 1 FROM {table} WHERE project_id = ?1");
    Ok(conn.query_row(&sql, [project_id], |row| row.get(0))?)
}

pub(crate) fn projects(conn: &Connection, include_archived: bool) -> Result<Vec<Project>, CoreError> {
    let sql = format!("SELECT {PROJECT_COLUMNS} FROM project WHERE archived = 0 OR ?1 ORDER BY sort_order, created_at");
    let mut statement = conn.prepare_cached(&sql)?;
    let rows = statement.query_map([include_archived], project_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn project(conn: &Connection, id: &str) -> Result<Project, CoreError> {
    let sql = format!("SELECT {PROJECT_COLUMNS} FROM project WHERE id = ?1");
    conn.query_row(&sql, [id], project_from_row).optional()?.ok_or_else(|| CoreError::not_found(id))
}

pub(crate) fn project_exists(conn: &Connection, id: &str) -> Result<bool, CoreError> {
    Ok(conn.query_row("SELECT 1 FROM project WHERE id = ?1", [id], |_| Ok(())).optional()?.is_some())
}

pub(crate) fn next_project_order(conn: &Connection) -> Result<i64, CoreError> {
    Ok(conn.query_row("SELECT COALESCE(MAX(sort_order), 0) + 1 FROM project", [], |row| row.get(0))?)
}

pub(crate) fn upsert_project(conn: &Connection, project: &Project) -> Result<(), CoreError> {
    conn.prepare_cached(
        "INSERT INTO project (id, name, notes, archived, sort_order, created_at, key, icon, color,
                              theme_colors, theme_mode, theme_intensity, theme_grain)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
         ON CONFLICT (id) DO UPDATE SET
             name = excluded.name, notes = excluded.notes, archived = excluded.archived,
             sort_order = excluded.sort_order, created_at = excluded.created_at,
             key = excluded.key, icon = excluded.icon, color = excluded.color,
             theme_colors = excluded.theme_colors, theme_mode = excluded.theme_mode,
             theme_intensity = excluded.theme_intensity,
             theme_grain = excluded.theme_grain",
    )?
    .execute(params![
        project.id,
        project.name,
        project.notes,
        project.archived,
        project.sort_order,
        project.created_at,
        project.key,
        project.icon,
        project.color,
        project.theme_colors.join(","),
        project.theme_mode,
        project.theme_intensity,
        project.theme_grain
    ])?;
    Ok(())
}

pub(crate) fn project_count(conn: &Connection) -> Result<usize, CoreError> {
    Ok(conn.query_row("SELECT COUNT(*) FROM project", [], |row| row.get::<_, i64>(0))? as usize)
}

/// `base`, or `base` with a number when another project already uses it.
pub(crate) fn unique_key(conn: &Connection, base: &str, project_id: &str) -> Result<String, CoreError> {
    if !key_is_taken(conn, base, project_id)? {
        return Ok(base.to_string());
    }
    for suffix in 2.. {
        let digits = suffix.to_string();
        let candidate = format!("{}{digits}", &base[..base.len().min(5 - digits.len())]);
        if !key_is_taken(conn, &candidate, project_id)? {
            return Ok(candidate);
        }
    }
    unreachable!("an unused key always exists")
}

pub(crate) fn key_is_taken(conn: &Connection, key: &str, project_id: &str) -> Result<bool, CoreError> {
    Ok(conn
        .query_row("SELECT 1 FROM project WHERE key = ?1 AND id != ?2", params![key, project_id], |_| Ok(()))
        .optional()?
        .is_some())
}

/// Hands out the project's next task number and advances the counter.
pub(crate) fn take_task_number(conn: &Connection, project_id: &str) -> Result<i64, CoreError> {
    let number: i64 =
        conn.query_row("SELECT next_number FROM project WHERE id = ?1", [project_id], |row| row.get(0))?;
    conn.execute("UPDATE project SET next_number = ?2 WHERE id = ?1", params![project_id, number + 1])?;
    Ok(number)
}

/// Keeps the counter above every number in use, for example after an import.
pub(crate) fn sync_next_number(conn: &Connection, project_id: &str) -> Result<(), CoreError> {
    conn.execute(
        "UPDATE project SET next_number = MAX(next_number,
             (SELECT COALESCE(MAX(number), 0) + 1 FROM task WHERE project_id = ?1))
         WHERE id = ?1",
        [project_id],
    )?;
    Ok(())
}

pub(crate) fn labels(conn: &Connection, project_id: &str) -> Result<Vec<TaskLabel>, CoreError> {
    let sql = format!("SELECT {LABEL_COLUMNS} FROM label WHERE project_id = ?1 ORDER BY sort_order, name");
    let mut statement = conn.prepare_cached(&sql)?;
    let rows = statement.query_map([project_id], label_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn all_labels(conn: &Connection) -> Result<Vec<TaskLabel>, CoreError> {
    let sql = format!("SELECT {LABEL_COLUMNS} FROM label ORDER BY project_id, sort_order, name");
    let mut statement = conn.prepare_cached(&sql)?;
    let rows = statement.query_map([], label_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn label(conn: &Connection, id: &str) -> Result<TaskLabel, CoreError> {
    let sql = format!("SELECT {LABEL_COLUMNS} FROM label WHERE id = ?1");
    conn.query_row(&sql, [id], label_from_row).optional()?.ok_or_else(|| CoreError::not_found(id))
}

pub(crate) fn upsert_label(conn: &Connection, label: &TaskLabel) -> Result<(), CoreError> {
    conn.prepare_cached(
        "INSERT INTO label (id, project_id, name, color, sort_order) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (id) DO UPDATE SET
             project_id = excluded.project_id, name = excluded.name,
             color = excluded.color, sort_order = excluded.sort_order",
    )?
    .execute(params![label.id, label.project_id, label.name, label.color, label.sort_order])?;
    Ok(())
}

pub(crate) fn next_label_order(conn: &Connection, project_id: &str) -> Result<i64, CoreError> {
    Ok(conn.query_row(
        "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM label WHERE project_id = ?1",
        [project_id],
        |row| row.get(0),
    )?)
}

pub(crate) fn set_task_labels(conn: &Connection, task_id: &str, label_ids: &[String]) -> Result<(), CoreError> {
    conn.execute("DELETE FROM task_label WHERE task_id = ?1", [task_id])?;
    let mut statement = conn.prepare_cached("INSERT OR IGNORE INTO task_label (task_id, label_id) VALUES (?1, ?2)")?;
    for label_id in label_ids {
        statement.execute(params![task_id, label_id])?;
    }
    Ok(())
}

pub(crate) fn insert_default_lanes(conn: &Connection, project_id: &str) -> Result<Vec<Lane>, CoreError> {
    let mut lanes = Vec::with_capacity(DEFAULT_LANES.len());
    for (order, (name, status)) in DEFAULT_LANES.into_iter().enumerate() {
        let lane = Lane {
            id: new_id(),
            project_id: project_id.to_string(),
            name: name.to_string(),
            status,
            sort_order: order as i64,
        };
        upsert_lane(conn, &lane)?;
        lanes.push(lane);
    }
    Ok(lanes)
}

pub(crate) fn lanes(conn: &Connection, project_id: &str) -> Result<Vec<Lane>, CoreError> {
    let sql = format!("SELECT {LANE_COLUMNS} FROM lane WHERE project_id = ?1 ORDER BY sort_order");
    let mut statement = conn.prepare_cached(&sql)?;
    let rows = statement.query_map([project_id], lane_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn all_lanes(conn: &Connection) -> Result<Vec<Lane>, CoreError> {
    let sql = format!("SELECT {LANE_COLUMNS} FROM lane ORDER BY project_id, sort_order");
    let mut statement = conn.prepare_cached(&sql)?;
    let rows = statement.query_map([], lane_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn lane(conn: &Connection, id: &str) -> Result<Lane, CoreError> {
    let sql = format!("SELECT {LANE_COLUMNS} FROM lane WHERE id = ?1");
    conn.query_row(&sql, [id], lane_from_row).optional()?.ok_or_else(|| CoreError::not_found(id))
}

pub(crate) fn first_lane_with_status(
    conn: &Connection,
    project_id: &str,
    status: TaskStatus,
) -> Result<Option<Lane>, CoreError> {
    let sql =
        format!("SELECT {LANE_COLUMNS} FROM lane WHERE project_id = ?1 AND status = ?2 ORDER BY sort_order LIMIT 1");
    Ok(conn.query_row(&sql, params![project_id, status], lane_from_row).optional()?)
}

pub(crate) fn upsert_lane(conn: &Connection, lane: &Lane) -> Result<(), CoreError> {
    conn.prepare_cached(
        "INSERT INTO lane (id, project_id, name, status, sort_order) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (id) DO UPDATE SET
             project_id = excluded.project_id, name = excluded.name,
             status = excluded.status, sort_order = excluded.sort_order",
    )?
    .execute(params![lane.id, lane.project_id, lane.name, lane.status, lane.sort_order])?;
    Ok(())
}

pub(crate) fn set_project_order(conn: &Connection, ordered_ids: &[String]) -> Result<(), CoreError> {
    let mut statement = conn.prepare_cached("UPDATE project SET sort_order = ?2 WHERE id = ?1")?;
    for (order, id) in ordered_ids.iter().enumerate() {
        statement.execute(params![id, order as i64])?;
    }
    Ok(())
}

pub(crate) fn set_lane_order(conn: &Connection, ordered_ids: &[String]) -> Result<(), CoreError> {
    let mut statement = conn.prepare_cached("UPDATE lane SET sort_order = ?2 WHERE id = ?1")?;
    for (order, id) in ordered_ids.iter().enumerate() {
        statement.execute(params![id, order as i64])?;
    }
    Ok(())
}

pub(crate) fn tasks_in_project(conn: &Connection, project_id: &str) -> Result<Vec<TaskItem>, CoreError> {
    let sql = format!(
        "SELECT {TASK_COLUMNS} FROM task t WHERE t.project_id = ?1 AND t.archived_at IS NULL ORDER BY t.sort_order"
    );
    let mut statement = conn.prepare_cached(&sql)?;
    let rows = statement.query_map([project_id], task_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// What the Team page shows: every visible task that isn't Done, and those finished at `done_since` or later.
pub(crate) fn team_tasks(conn: &Connection, done_since: i64) -> Result<Vec<TaskItem>, CoreError> {
    let sql = format!(
        "SELECT {TASK_COLUMNS} FROM task t
         WHERE {VISIBLE_TASK} AND (t.status != 'done' OR t.completed_at >= ?1)
         ORDER BY (SELECT p.sort_order FROM project p WHERE p.id = t.project_id),
                  (SELECT p.created_at FROM project p WHERE p.id = t.project_id), t.project_id, t.sort_order"
    );
    let mut statement = conn.prepare_cached(&sql)?;
    let rows = statement.query_map([done_since], task_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The project's archived tasks, most recently archived first.
pub(crate) fn archived_tasks_in_project(conn: &Connection, project_id: &str) -> Result<Vec<TaskItem>, CoreError> {
    let sql = format!(
        "SELECT {TASK_COLUMNS} FROM task t WHERE t.project_id = ?1 AND t.archived_at IS NOT NULL ORDER BY t.archived_at DESC"
    );
    let mut statement = conn.prepare_cached(&sql)?;
    let rows = statement.query_map([project_id], task_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn task_ids_in_lane(conn: &Connection, lane_id: &str) -> Result<Vec<String>, CoreError> {
    let mut statement = conn.prepare_cached("SELECT id FROM task WHERE lane_id = ?1 ORDER BY sort_order")?;
    let rows = statement.query_map([lane_id], |row| row.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn set_task_order(conn: &Connection, ordered_ids: &[String]) -> Result<(), CoreError> {
    let mut statement = conn.prepare_cached("UPDATE task SET sort_order = ?2 WHERE id = ?1")?;
    for (order, id) in ordered_ids.iter().enumerate() {
        statement.execute(params![id, order as i64 + 1])?;
    }
    Ok(())
}

pub(crate) fn all_tasks(conn: &Connection) -> Result<Vec<TaskItem>, CoreError> {
    let sql = format!("SELECT {TASK_COLUMNS} FROM task t ORDER BY t.project_id, t.lane_id, t.sort_order");
    let mut statement = conn.prepare_cached(&sql)?;
    let rows = statement.query_map([], task_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn task(conn: &Connection, id: &str) -> Result<TaskItem, CoreError> {
    let sql = format!("SELECT {TASK_COLUMNS} FROM task t WHERE t.id = ?1");
    conn.query_row(&sql, [id], task_from_row).optional()?.ok_or_else(|| CoreError::not_found(id))
}

pub(crate) fn upsert_task(conn: &Connection, task: &TaskItem) -> Result<(), CoreError> {
    conn.prepare_cached(
        "INSERT INTO task (id, project_id, lane_id, title, notes, status, priority, due_date, sort_order,
                           created_at, completed_at, number, kind, cycle_id, module_id, archived_at,
                           agent, agent_session, commit_id, commit_date, assignee)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)
         ON CONFLICT (id) DO UPDATE SET
             project_id = excluded.project_id, lane_id = excluded.lane_id, title = excluded.title,
             notes = excluded.notes, status = excluded.status, priority = excluded.priority,
             due_date = excluded.due_date, sort_order = excluded.sort_order,
             created_at = excluded.created_at, completed_at = excluded.completed_at,
             number = excluded.number, kind = excluded.kind, cycle_id = excluded.cycle_id,
             module_id = excluded.module_id, archived_at = excluded.archived_at,
             commit_id = excluded.commit_id, commit_date = excluded.commit_date",
    )?
    .execute(params![
        task.id,
        task.project_id,
        task.lane_id,
        task.title,
        task.notes,
        task.status,
        task.priority,
        task.due_date,
        task.sort_order,
        task.created_at,
        task.completed_at,
        task.number,
        task.kind,
        task.cycle_id,
        task.module_id,
        task.archived_at,
        task.agent,
        task.agent_session,
        task.commit_id,
        task.commit_date,
        task.assignee
    ])?;
    Ok(())
}

/// Replaces the computers a task is about with `devices`, in this order. They change only here:
/// `upsert_task` never writes them.
pub(crate) fn set_task_devices(conn: &Connection, id: &str, devices: &[String]) -> Result<(), CoreError> {
    conn.prepare_cached("DELETE FROM task_device WHERE task_id = ?1")?.execute([id])?;
    let mut statement =
        conn.prepare_cached("INSERT INTO task_device (task_id, device, position) VALUES (?1, ?2, ?3)")?;
    for (position, device) in devices.iter().enumerate() {
        statement.execute(params![id, device, position as i64])?;
    }
    Ok(())
}

/// The visible tasks for `device` (as stored), newest first, leaving out `except`.
pub(crate) fn device_tasks(conn: &Connection, device: &str, except: Option<&str>) -> Result<Vec<TaskItem>, CoreError> {
    let sql = format!(
        "SELECT {TASK_COLUMNS} FROM task t
         WHERE t.id IN (SELECT task_id FROM task_device WHERE device = ?1) AND {VISIBLE_TASK}
         AND (?2 IS NULL OR t.id != ?2) ORDER BY t.created_at DESC, t.number DESC"
    );
    let mut statement = conn.prepare_cached(&sql)?;
    let rows = statement.query_map(params![device, except], task_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Each device named by a visible task, once, sorted.
pub(crate) fn device_names(conn: &Connection) -> Result<Vec<String>, CoreError> {
    let sql = format!(
        "SELECT DISTINCT d.device FROM task_device d JOIN task t ON t.id = d.task_id
         WHERE {VISIBLE_TASK} ORDER BY d.device"
    );
    let mut statement = conn.prepare_cached(&sql)?;
    let rows = statement.query_map([], |row| row.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Sets who a task is for. Like the agent fields, the assignee changes only here: `upsert_task`
/// writes it for a new row and leaves it alone on an existing one.
pub(crate) fn set_task_assignee(conn: &Connection, id: &str, assignee: &str) -> Result<(), CoreError> {
    conn.prepare_cached("UPDATE task SET assignee = ?2 WHERE id = ?1")?.execute(params![id, assignee])?;
    Ok(())
}

/// Sets who holds a task. The agent fields change only here: `upsert_task` writes them for a new
/// row and leaves them alone on an existing one, so a save from a copy read before a claim can't
/// undo that claim.
pub(crate) fn set_task_agent(
    conn: &Connection,
    id: &str,
    agent: &str,
    session: AgentSession,
    claim: &str,
) -> Result<(), CoreError> {
    conn.prepare_cached("UPDATE task SET agent = ?2, agent_session = ?3, agent_claim = ?4 WHERE id = ?1")?
        .execute(params![id, agent, session, claim])?;
    Ok(())
}

#[cfg(test)]
pub(crate) fn create_version_one_schema(conn: &Connection) -> Result<(), CoreError> {
    create_projects_and_tasks(conn)?;
    conn.pragma_update(None, "user_version", 1)?;
    Ok(())
}
