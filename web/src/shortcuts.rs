//! ⌨️ The single-key and "g" shortcuts: which key does what, and when it may.

use crate::address::Tab;

/// How long "g" waits for its second key.
pub const SEQUENCE_MS: f64 = 1500.0;
/// localStorage key for the sidebar choice; the stored value is "true" when hidden.
pub const SIDEBAR_KEY: &str = "openboard.sidebar.hidden";

/// True only for Some("true").
pub fn sidebar_hidden_from_stored(stored: Option<&str>) -> bool {
    stored == Some("true")
}

/// "true" / "false".
pub fn sidebar_to_stored(hidden: bool) -> &'static str {
    if hidden { "true" } else { "false" }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    NewWorkItem,
    Search,
    AllProjects,
    GoHome,
    GoMyWork,
    GoTeam,
    GoArchived,
    OpenTab(Tab),
    NextLane,
    PreviousLane,
    MarkDone,
    Rename,
    ToggleSidebar,
    ShowShortcuts,
}

/// One key press, as the browser reports it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Press {
    /// KeyboardEvent.key
    pub key: String,
    pub ctrl: bool,
    pub meta: bool,
    pub alt: bool,
    pub shift: bool,
}

/// What the page is doing when the key comes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Situation {
    /// The press went to an input, textarea, select or contenteditable.
    pub typing: bool,
    /// The press went to something inside the task panel.
    pub in_panel: bool,
    /// Another handler already called preventDefault.
    pub handled: bool,
    /// A menu, dialog, the palette, the All projects popover or a name field is open.
    pub busy: bool,
    /// `me` has loaded.
    pub signed_in: bool,
    pub has_projects: bool,
    /// The page is a project page (any tab).
    pub project_page: bool,
    /// A current project exists.
    pub has_project: bool,
    /// A work item is open in the panel.
    pub item_open: bool,
}

/// The "g" sequence: when "g" was pressed (ms), if it is waiting.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sequence {
    pub started: Option<f64>,
}

/// Keys that only modify others; they neither do anything nor end a sequence.
const MODIFIERS: [&str; 6] = ["Shift", "Control", "Alt", "Meta", "CapsLock", "OS"];

/// Decides what a press does, updating `sequence`. `now` is ms (js Date.now()).
pub fn decide(press: &Press, situation: &Situation, sequence: &mut Sequence, now: f64) -> Option<Shortcut> {
    if MODIFIERS.contains(&press.key.as_str()) {
        return None;
    }
    // Every other press ends a waiting "g".
    let waiting = sequence.started.take().is_some_and(|started| now - started <= SEQUENCE_MS);
    let free = situation.signed_in && !situation.busy && !situation.handled;
    if press.key == "Enter" && (press.ctrl || press.meta) {
        // Also from the panel's fields.
        let may = free && !press.alt && !press.shift && (!situation.typing || situation.in_panel);
        return (may && situation.item_open).then_some(Shortcut::MarkDone);
    }
    if !free || situation.typing || press.ctrl || press.meta || press.alt {
        return None;
    }
    let key = press.key.to_ascii_lowercase();
    if waiting {
        return match key.as_str() {
            "h" => Some(Shortcut::GoHome),
            "m" => Some(Shortcut::GoMyWork),
            "t" => Some(Shortcut::GoTeam),
            "a" => situation.has_project.then_some(Shortcut::GoArchived),
            _ => None,
        };
    }
    let tab = |tab| situation.project_page.then_some(Shortcut::OpenTab(tab));
    match key.as_str() {
        "n" => situation.has_projects.then_some(Shortcut::NewWorkItem),
        "/" => Some(Shortcut::Search),
        "p" => situation.has_projects.then_some(Shortcut::AllProjects),
        "\\" => Some(Shortcut::ToggleSidebar),
        "?" => Some(Shortcut::ShowShortcuts),
        "1" => tab(Tab::Overview),
        "2" => tab(Tab::Board),
        "3" => tab(Tab::Modules),
        "4" => tab(Tab::Labels),
        "]" => situation.item_open.then_some(Shortcut::NextLane),
        "[" => situation.item_open.then_some(Shortcut::PreviousLane),
        "r" => situation.item_open.then_some(Shortcut::Rename),
        "g" => {
            sequence.started = Some(now);
            None
        }
        _ => None,
    }
}

/// One of the "?" dialog's rows.
pub struct Listed {
    pub group: &'static str,
    pub keys: &'static [&'static str],
    pub what: &'static str,
}

pub const GROUPS: [&str; 3] = ["General", "Go to", "Work item"];

const fn row(group: &'static str, keys: &'static [&'static str], what: &'static str) -> Listed {
    Listed { group, keys, what }
}

const GENERAL: &str = GROUPS[0];
const GO_TO: &str = GROUPS[1];
const WORK_ITEM: &str = GROUPS[2];

/// The "?" dialog's rows, grouped in the order of [`GROUPS`].
pub const LIST: &[Listed] = &[
    row(GENERAL, &["N"], "New Work Item"),
    row(GENERAL, &["/"], "Search"),
    row(GENERAL, &["Ctrl", "K"], "Search"),
    row(GENERAL, &["P"], "All projects"),
    row(GENERAL, &["Alt", "Shift", "←"], "Previous project"),
    row(GENERAL, &["Alt", "Shift", "→"], "Next project"),
    row(GENERAL, &["\\"], "Hide or show the sidebar"),
    row(GENERAL, &["?"], "Keyboard shortcuts"),
    row(GO_TO, &["G", "H"], "Home"),
    row(GO_TO, &["G", "M"], "My work"),
    row(GO_TO, &["G", "T"], "Team"),
    row(GO_TO, &["G", "A"], "Archived Items"),
    row(GO_TO, &["1"], "Overview"),
    row(GO_TO, &["2"], "Board"),
    row(GO_TO, &["3"], "Modules"),
    row(GO_TO, &["4"], "Labels"),
    row(WORK_ITEM, &["]"], "Move to next lane"),
    row(WORK_ITEM, &["["], "Move to previous lane"),
    row(WORK_ITEM, &["Ctrl", "Enter"], "Mark as Done"),
    row(WORK_ITEM, &["R"], "Rename"),
    row(WORK_ITEM, &["Esc"], "Close the panel"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: &str) -> Press {
        Press { key: key.to_string(), ..Press::default() }
    }

    #[test]
    fn should_follow_g_with_its_second_key() {
        let situation = Situation { signed_in: true, ..Situation::default() };
        let mut sequence = Sequence::default();

        assert_eq!(decide(&press("g"), &situation, &mut sequence, 0.0), None);
        assert_eq!(decide(&press("h"), &situation, &mut sequence, 1000.0), Some(Shortcut::GoHome));
        assert_eq!(sequence, Sequence::default());
    }

    #[test]
    fn should_not_fire_while_typing() {
        let situation = Situation { signed_in: true, typing: true, ..Situation::default() };

        assert_eq!(decide(&press("/"), &situation, &mut Sequence::default(), 0.0), None);
    }
}
