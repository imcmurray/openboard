//! 🖥️ The Display menu: what cards show, the Backlog lane, density, and how far back Done lanes go.

use serde_json::{Value, json};

use crate::model::Task;

/// The localStorage key of the choices.
pub const DISPLAY_KEY: &str = "openboard.display";

const DAY_MS: i64 = 86_400_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Density {
    Comfortable,
    Compact,
}

impl Density {
    pub const ALL: [Density; 2] = [Density::Comfortable, Density::Compact];

    pub fn title(self) -> &'static str {
        match self {
            Density::Comfortable => "Comfortable",
            Density::Compact => "Compact",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Density::Comfortable => "comfortable",
            Density::Compact => "compact",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoneWindow {
    All,
    Week,
    Month,
}

impl DoneWindow {
    pub const ALL: [DoneWindow; 3] = [DoneWindow::All, DoneWindow::Week, DoneWindow::Month];

    pub fn days(self) -> Option<i64> {
        match self {
            DoneWindow::All => None,
            DoneWindow::Week => Some(7),
            DoneWindow::Month => Some(30),
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            DoneWindow::All => "All",
            DoneWindow::Week => "Last 7 days",
            DoneWindow::Month => "Last 30 days",
        }
    }

    fn word(self) -> &'static str {
        match self {
            DoneWindow::All => "all",
            DoneWindow::Week => "week",
            DoneWindow::Month => "month",
        }
    }
}

/// How the board groups its cards into rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rows {
    None,
    Assignee,
    Module,
    Priority,
}

impl Rows {
    pub const ALL: [Rows; 4] = [Rows::None, Rows::Assignee, Rows::Module, Rows::Priority];

    pub fn title(self) -> &'static str {
        match self {
            Rows::None => "No rows",
            Rows::Assignee => "By assignee",
            Rows::Module => "By module",
            Rows::Priority => "By priority",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Rows::None => "none",
            Rows::Assignee => "assignee",
            Rows::Module => "module",
            Rows::Priority => "priority",
        }
    }
}

/// How the board shows its Done lanes: in full, as a narrow strip that opens on a click, or not at
/// all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoneLanes {
    Shown,
    Collapsed,
    Hidden,
}

impl DoneLanes {
    pub const ALL: [DoneLanes; 3] = [DoneLanes::Shown, DoneLanes::Collapsed, DoneLanes::Hidden];

    pub fn title(self) -> &'static str {
        match self {
            DoneLanes::Shown => "Shown",
            DoneLanes::Collapsed => "Collapsed",
            DoneLanes::Hidden => "Hidden",
        }
    }

    fn word(self) -> &'static str {
        match self {
            DoneLanes::Shown => "shown",
            DoneLanes::Collapsed => "collapsed",
            DoneLanes::Hidden => "hidden",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    pub show_id: bool,
    pub show_priority: bool,
    pub show_due: bool,
    pub show_labels: bool,
    pub show_module: bool,
    pub show_assignee: bool,
    pub show_backlog: bool,
    /// Items others added in the last day get a fading accent border.
    pub highlight_new: bool,
    pub density: Density,
    pub done_window: DoneWindow,
    pub rows: Rows,
    pub done_lanes: DoneLanes,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            show_id: true,
            show_priority: true,
            show_due: true,
            show_labels: true,
            show_module: true,
            show_assignee: true,
            show_backlog: true,
            highlight_new: true,
            density: Density::Comfortable,
            done_window: DoneWindow::All,
            rows: Rows::None,
            done_lanes: DoneLanes::Shown,
        }
    }
}

impl Display {
    pub fn to_stored(&self) -> String {
        json!({
            "show_id": self.show_id,
            "show_priority": self.show_priority,
            "show_due": self.show_due,
            "show_labels": self.show_labels,
            "show_module": self.show_module,
            "show_assignee": self.show_assignee,
            "show_backlog": self.show_backlog,
            "highlight_new": self.highlight_new,
            "density": self.density.word(),
            "done_window": self.done_window.word(),
            "rows": self.rows.word(),
            "done_lanes": self.done_lanes.word(),
        })
        .to_string()
    }

    /// Missing or invalid fields keep their defaults.
    pub fn from_stored(text: Option<&str>) -> Display {
        let stored: Value = text.and_then(|text| serde_json::from_str(text).ok()).unwrap_or(Value::Null);
        let base = Display::default();
        let flag = |name: &str, default: bool| stored.get(name).and_then(Value::as_bool).unwrap_or(default);
        let word = |name: &str| stored.get(name).and_then(Value::as_str);
        Display {
            show_id: flag("show_id", base.show_id),
            show_priority: flag("show_priority", base.show_priority),
            show_due: flag("show_due", base.show_due),
            show_labels: flag("show_labels", base.show_labels),
            show_module: flag("show_module", base.show_module),
            show_assignee: flag("show_assignee", base.show_assignee),
            show_backlog: flag("show_backlog", base.show_backlog),
            highlight_new: flag("highlight_new", base.highlight_new),
            density: Density::ALL
                .into_iter()
                .find(|density| word("density") == Some(density.word()))
                .unwrap_or(base.density),
            done_window: DoneWindow::ALL
                .into_iter()
                .find(|window| word("done_window") == Some(window.word()))
                .unwrap_or(base.done_window),
            rows: Rows::ALL.into_iter().find(|rows| word("rows") == Some(rows.word())).unwrap_or(base.rows),
            done_lanes: DoneLanes::ALL
                .into_iter()
                .find(|lanes| word("done_lanes") == Some(lanes.word()))
                .unwrap_or(base.done_lanes),
        }
    }
}

/// ms since 1970 before which a finished task is hidden; None for All.
pub fn done_cutoff(window: DoneWindow, now_ms: i64) -> Option<i64> {
    window.days().map(|days| now_ms - days * DAY_MS)
}

/// Splits a Done lane's tasks into (shown, hidden count). Tasks with no `completed_at` are shown, as
/// are those completed at the cutoff or later.
pub fn split_done(tasks: Vec<Task>, cutoff: Option<i64>) -> (Vec<Task>, usize) {
    let Some(cutoff) = cutoff else { return (tasks, 0) };
    let total = tasks.len();
    let shown: Vec<Task> =
        tasks.into_iter().filter(|task| task.data.completed_at.is_none_or(|at| at >= cutoff)).collect();
    let hidden = total - shown.len();
    (shown, hidden)
}

/// "3 older hidden · last 30 days shown".
pub fn hidden_text(count: usize, window: DoneWindow) -> String {
    format!("{count} older hidden · {} shown", window.title().to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::task_with;

    #[test]
    fn should_keep_the_defaults_for_what_it_cannot_read() {
        assert_eq!(Display::from_stored(None), Display::default());
        assert_eq!(Display::from_stored(Some("{")), Display::default());

        let partial = Display::from_stored(Some(r#"{"show_labels":false,"density":"huge"}"#));

        assert_eq!(partial, Display { show_labels: false, ..Display::default() });
        assert_eq!(Display::from_stored(Some(&partial.to_stored())), partial);
    }

    #[test]
    fn should_hide_only_what_was_finished_before_the_cutoff() {
        let done = |id: &str, at: Value| task_with(id, 1, json!({ "completed_at": at }));
        let tasks = vec![done("old", json!(99)), done("edge", json!(100)), done("unknown", Value::Null)];

        let (shown, hidden) = split_done(tasks, Some(100));

        assert_eq!(shown.iter().map(|task| task.data.id.as_str()).collect::<Vec<_>>(), ["edge", "unknown"]);
        assert_eq!(hidden, 1);
        assert_eq!(hidden_text(3, DoneWindow::Month), "3 older hidden · last 30 days shown");
    }

    #[test]
    fn should_load_the_module_and_priority_rows_words() {
        assert_eq!(Display::from_stored(Some(r#"{"rows":"module"}"#)).rows, Rows::Module);
        assert_eq!(Display::from_stored(Some(r#"{"rows":"priority"}"#)).rows, Rows::Priority);
        assert_eq!(Display::from_stored(Some(r#"{"rows":"bogus"}"#)).rows, Rows::None);
        assert_eq!(Rows::Module.title(), "By module");
        assert_eq!(Rows::Priority.title(), "By priority");
    }

    #[test]
    fn should_load_every_choice_it_stored() {
        for (index, rows) in Rows::ALL.into_iter().enumerate() {
            let done_window = DoneWindow::ALL[index % DoneWindow::ALL.len()];
            let done_lanes = DoneLanes::ALL[index % DoneLanes::ALL.len()];
            let chosen = Display {
                show_id: false,
                show_priority: false,
                show_due: false,
                show_labels: false,
                show_module: false,
                show_assignee: false,
                show_backlog: false,
                highlight_new: false,
                density: Density::Compact,
                done_window,
                rows,
                done_lanes,
            };

            assert_eq!(Display::from_stored(Some(&chosen.to_stored())), chosen);
        }
    }

    #[test]
    fn should_count_the_cutoff_back_from_now_in_days() {
        let now = 40 * 86_400_000;

        assert_eq!(done_cutoff(DoneWindow::All, now), None);
        assert_eq!(done_cutoff(DoneWindow::Week, now), Some(33 * 86_400_000));
        assert_eq!(done_cutoff(DoneWindow::Month, now), Some(10 * 86_400_000));
    }

    #[test]
    fn should_hide_nothing_without_a_cutoff() {
        let tasks = vec![task_with("old", 1, json!({ "completed_at": 1 }))];

        assert_eq!(split_done(tasks.clone(), None), (tasks, 0));
    }
}
