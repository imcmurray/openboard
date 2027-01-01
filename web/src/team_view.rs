//! 👥 The Team page's choices: the Done period, collapsed sections and rows shown, for everybody and
//! for one card, as stored in the browser; and the texts that follow from them.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

/// How many rows a section shows before "and N more".
pub const SHOWN: usize = 5;

const DAY: i64 = 24 * 60 * 60 * 1000;

/// The localStorage key of a person's choices.
pub fn storage_key(person: &str) -> String {
    format!("openboard.team.{person}")
}

/// How far back the Done sections look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DonePeriod {
    #[default]
    Week,
    Fortnight,
    Month,
    ThisMonth,
}

impl DonePeriod {
    pub const ALL: [DonePeriod; 4] =
        [DonePeriod::Week, DonePeriod::Fortnight, DonePeriod::Month, DonePeriod::ThisMonth];

    pub fn title(self) -> &'static str {
        match self {
            DonePeriod::Week => "Last 7 days",
            DonePeriod::Fortnight => "Last 14 days",
            DonePeriod::Month => "Last 30 days",
            DonePeriod::ThisMonth => "This month",
        }
    }

    /// The period as it ends a sentence.
    pub fn phrase(self) -> &'static str {
        match self {
            DonePeriod::Week => "in the last 7 days",
            DonePeriod::Fortnight => "in the last 14 days",
            DonePeriod::Month => "in the last 30 days",
            DonePeriod::ThisMonth => "this month",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            DonePeriod::Week => "7",
            DonePeriod::Fortnight => "14",
            DonePeriod::Month => "30",
            DonePeriod::ThisMonth => "month",
        }
    }

    pub fn from_word(word: &str) -> Option<DonePeriod> {
        DonePeriod::ALL.into_iter().find(|period| period.word() == word)
    }

    /// The start of the period (ms). `month_start` is local midnight on the 1st of the current month.
    pub fn since(self, now: i64, month_start: i64) -> i64 {
        match self {
            DonePeriod::Week => now - 7 * DAY,
            DonePeriod::Fortnight => now - 14 * DAY,
            DonePeriod::Month => now - 30 * DAY,
            DonePeriod::ThisMonth => month_start,
        }
    }
}

/// A section of a card. `Open` is the Unassigned card's list of open items.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    Doing,
    Next,
    Open,
    Done,
}

impl Part {
    /// The sections with a switch at the top of the page.
    pub const SWITCHES: [Part; 3] = [Part::Doing, Part::Next, Part::Done];

    pub fn title(self) -> &'static str {
        match self {
            Part::Doing => "In progress",
            Part::Next => "Up next",
            Part::Open => "Open",
            Part::Done => "Done",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Part::Doing => "doing",
            Part::Next => "next",
            Part::Open => "open",
            Part::Done => "done",
        }
    }

    fn from_word(word: &str) -> Option<Part> {
        [Part::Doing, Part::Next, Part::Open, Part::Done].into_iter().find(|part| part.word() == word)
    }
}

/// Cards' own choices, by card name and section.
type Exceptions = BTreeMap<(String, Part), bool>;

/// A person's choices on the Team page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TeamView {
    pub period: DonePeriod,
    /// Sections collapsed on every card.
    collapsed: BTreeSet<Part>,
    /// Whether every section shows all its rows.
    all: bool,
    /// Cards that differ from `collapsed`: whether the section is open.
    open: Exceptions,
    /// Cards that differ from `all`: whether the section shows all its rows.
    rows: Exceptions,
}

/// Sets one card's choice, keeping it only when it differs from the page-wide one.
fn set_exception(exceptions: &mut Exceptions, person: &str, part: Part, value: bool, page_wide: bool) {
    let key = (person.to_string(), part);
    if value == page_wide {
        exceptions.remove(&key);
    } else {
        exceptions.insert(key, value);
    }
}

fn exceptions_to_json(exceptions: &Exceptions) -> Vec<Value> {
    exceptions
        .iter()
        .map(|((person, part), value)| json!({ "person": person, "part": part.word(), "value": value }))
        .collect()
}

/// The entries that can be read; the others are left out.
fn exceptions_from_json(stored: Option<&Value>) -> Exceptions {
    let entry = |entry: &Value| {
        let person = entry.get("person")?.as_str()?.to_string();
        let part = Part::from_word(entry.get("part")?.as_str()?)?;
        Some(((person, part), entry.get("value")?.as_bool()?))
    };
    stored.and_then(Value::as_array).into_iter().flatten().filter_map(entry).collect()
}

impl TeamView {
    /// Whether a section is open on a card that has no choice of its own. The Unassigned card's Open
    /// section is open while either kind of open work is.
    fn open_by_default(&self, part: Part) -> bool {
        match part {
            Part::Open => !self.collapsed.contains(&Part::Doing) || !self.collapsed.contains(&Part::Next),
            part => !self.collapsed.contains(&part),
        }
    }

    // `person` is the card's name, empty for Unassigned.
    pub fn is_open(&self, person: &str, part: Part) -> bool {
        self.open.get(&(person.to_string(), part)).copied().unwrap_or_else(|| self.open_by_default(part))
    }

    pub fn toggle(&mut self, person: &str, part: Part) {
        let open = !self.is_open(person, part);
        let page_wide = self.open_by_default(part);
        set_exception(&mut self.open, person, part, open, page_wide);
    }

    /// Whether a section is open on every card.
    pub fn all_open(&self, part: Part) -> bool {
        self.open_by_default(part) && !self.open.iter().any(|((_, other), open)| *other == part && !open)
    }

    /// Collapses a section on every card when it is open on all of them, else opens it on all.
    pub fn toggle_all(&mut self, part: Part) {
        let opening = !self.all_open(part);
        if opening {
            self.collapsed.remove(&part);
        } else {
            self.collapsed.insert(part);
        }
        let clears_open = matches!(part, Part::Doing | Part::Next) && (opening || !self.open_by_default(Part::Open));
        self.open.retain(|(_, other), _| *other != part && !(clears_open && *other == Part::Open));
    }

    pub fn shows_all(&self, person: &str, part: Part) -> bool {
        self.rows.get(&(person.to_string(), part)).copied().unwrap_or(self.all)
    }

    pub fn toggle_rows(&mut self, person: &str, part: Part) {
        let all = !self.shows_all(person, part);
        set_exception(&mut self.rows, person, part, all, self.all);
    }

    /// Whether every section shows all its rows.
    pub fn all_rows(&self) -> bool {
        self.all && self.rows.values().all(|all| *all)
    }

    pub fn toggle_all_rows(&mut self) {
        self.all = !self.all_rows();
        self.rows.clear();
    }

    pub fn to_stored(&self) -> String {
        json!({
            "period": self.period.word(),
            "collapsed": self.collapsed.iter().map(|part| part.word()).collect::<Vec<_>>(),
            "all_rows": self.all,
            "open": exceptions_to_json(&self.open),
            "rows": exceptions_to_json(&self.rows),
        })
        .to_string()
    }

    /// Missing or invalid fields keep their defaults.
    pub fn from_stored(text: Option<&str>) -> TeamView {
        let stored: Value = text.and_then(|text| serde_json::from_str(text).ok()).unwrap_or(Value::Null);
        TeamView {
            period: stored.get("period").and_then(Value::as_str).and_then(DonePeriod::from_word).unwrap_or_default(),
            collapsed: stored
                .get("collapsed")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|word| word.as_str().and_then(Part::from_word))
                .filter(|part| Part::SWITCHES.contains(part))
                .collect(),
            all: stored.get("all_rows").and_then(Value::as_bool).unwrap_or_default(),
            open: exceptions_from_json(stored.get("open")),
            rows: exceptions_from_json(stored.get("rows")),
        }
    }
}

/// How many of `total` rows to draw.
pub fn rows_shown(total: usize, all: bool) -> usize {
    if all { total } else { total.min(SHOWN) }
}

/// The rows button's (visible text, accessible name), or None when `total <= SHOWN`.
pub fn rows_button(total: usize, all: bool, part: Part, who: &str) -> Option<(String, String)> {
    if total <= SHOWN {
        return None;
    }
    let text = if all { "Show fewer".to_string() } else { format!("and {} more", total - SHOWN) };
    let name = format!("{text}: {}, {who}", part.title());
    Some((text, name))
}

/// A section's heading; Done's names its period.
pub fn heading(part: Part, period: DonePeriod) -> String {
    match part {
        Part::Done => format!("{} · {}", part.title(), period.title()),
        part => part.title().to_string(),
    }
}

pub fn done_empty(period: DonePeriod) -> String {
    format!("Nothing finished {}.", period.phrase())
}

pub fn done_note(period: DonePeriod) -> String {
    format!("“Done” counts items finished {}, by assignee.", period.phrase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_collapse_one_card_or_all_of_them() {
        let mut view = TeamView::default();

        view.toggle("Sam Lee", Part::Done);
        assert!(!view.is_open("Sam Lee", Part::Done) && view.is_open("Alex Kim", Part::Done));
        assert!(!view.all_open(Part::Done));

        view.toggle_all(Part::Done);
        assert_eq!(view, TeamView::default());
    }

    #[test]
    fn should_keep_unassigned_open_until_both_kinds_of_open_work_are_off() {
        let mut view = TeamView::default();

        view.toggle_all(Part::Doing);
        assert!(view.is_open("", Part::Open));
        view.toggle_all(Part::Next);
        assert!(!view.is_open("", Part::Open) && view.is_open("", Part::Done));
    }

    #[test]
    fn should_load_what_it_stored_and_default_what_it_cannot_read() {
        let mut view = TeamView { period: DonePeriod::ThisMonth, ..TeamView::default() };
        view.toggle_all(Part::Next);
        view.toggle("Élodie \"El\" Ünal", Part::Done);
        view.toggle_rows("", Part::Open);

        assert_eq!(TeamView::from_stored(Some(&view.to_stored())), view);
        assert_eq!(TeamView::from_stored(Some("{")), TeamView::default());
        assert_eq!(TeamView::from_stored(Some(r#"{"period":"9","all_rows":true}"#)).period, DonePeriod::Week);
        assert!(TeamView::from_stored(Some(r#"{"period":"9","all_rows":true}"#)).all_rows());
    }
}
