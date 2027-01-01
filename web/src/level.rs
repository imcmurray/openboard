//! 🪜 How much of the app someone sees. An admin sets each member's level on the Organization page
//! (`basics`, where new people start, or `everyday`); admins always see Everyday. Power tools are a
//! switch each person turns on for themselves in the Appearance menu. Both only hide controls: what
//! someone may do is the same either way.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Basics,
    Everyday,
}

impl Level {
    pub const ALL: [Level; 2] = [Level::Basics, Level::Everyday];

    pub fn word(self) -> &'static str {
        match self {
            Level::Basics => "basics",
            Level::Everyday => "everyday",
        }
    }

    pub fn from_word(word: &str) -> Option<Level> {
        Level::ALL.into_iter().find(|level| level.word() == word)
    }

    pub fn title(self) -> &'static str {
        match self {
            Level::Basics => "Basics",
            Level::Everyday => "Everyday",
        }
    }
}

/// Something shown only from a level up, or only with power tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    /// Overview, Modules and Labels tabs; Pinned, Modules and Labels in the sidebar.
    ProjectTabs,
    /// Labels, module and type on cards, in the item panel and in New Work Item.
    Details,
    /// Filters, Mine, Sort, and the Board/List switch.
    Filters,
    /// The item panel's History tab.
    History,
    /// Create Linked Item.
    LinkedItems,
    /// Archived Items.
    Archived,
    /// The Display menu.
    Display,
    /// Single-key shortcuts and their "?" list.
    Shortcuts,
    /// Commands in the Ctrl K palette (it always finds work items).
    Commands,
    /// Swiping and Alt+Shift+arrows between projects.
    Swipes,
    /// Setting a reminder on an item (everyone still sees fired reminders on Home).
    Reminders,
}

impl Feature {
    /// Power tools, which follow the person's own switch rather than their level.
    pub fn is_power_tool(self) -> bool {
        matches!(self, Feature::Display | Feature::Shortcuts | Feature::Commands | Feature::Swipes)
    }
}

/// What one person sees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub level: Level,
    pub power_tools: bool,
}

impl View {
    pub fn shows(self, feature: Feature) -> bool {
        if feature.is_power_tool() { self.power_tools } else { self.level >= Level::Everyday }
    }
}

/// Whether to tell someone what their level added: only when it went up since they last looked.
pub fn announce(seen: Option<Level>, now: Level) -> bool {
    seen.is_some_and(|seen| now > seen)
}

/// What a level shows, a line each, for the "Your view" note.
pub fn lines(level: Level) -> &'static [(&'static str, &'static str)] {
    match level {
        Level::Basics => &[
            (
                "Home",
                "Reminders that came, what's overdue, due this week and in progress, and each project's progress.",
            ),
            ("My work", "Everything assigned to you."),
            ("Team", "Everyone's open work, by person. Drag an item to someone to give it to them."),
            ("Boards", "Each project's board. Click an item to change its status, assignee, priority or due date."),
        ],
        Level::Everyday => &[
            (
                "Project tabs",
                "Overview, Modules and Labels, and the project's pins, modules and labels in the sidebar.",
            ),
            ("Labels, modules and type", "On cards, in the item panel and in New Work Item."),
            (
                "Filters, Mine, Sort and List",
                "Narrow a board, show only your items, sort the cards, or see it as a list.",
            ),
            ("History", "Every change to an item, and who made it."),
            ("Linked items and Archived Items", "Create an item linked to another, and find archived ones."),
            ("Reminders", "Set a reminder on an item, to bring it back or create a new one on a date."),
        ],
    }
}

/// The power tools, for the note and the Appearance menu.
pub const POWER_TOOLS: &[(&str, &str)] = &[
    ("Display", "Choose what cards show, and how tightly they're packed."),
    ("Keyboard shortcuts", "Single keys like N for a new item; press ? for the list."),
    ("Commands in Search", "Ctrl K runs commands as well as finding items."),
    ("Switching projects", "Swipe sideways or press Alt+Shift+←/→."),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_show_everyday_features_from_everyday_and_power_tools_by_the_switch() {
        let basics = View { level: Level::Basics, power_tools: false };
        let everyday = View { level: Level::Everyday, power_tools: false };
        let power = View { level: Level::Basics, power_tools: true };

        assert!(!basics.shows(Feature::ProjectTabs) && !basics.shows(Feature::Display));
        assert!(everyday.shows(Feature::History) && everyday.shows(Feature::Archived));
        assert!(!everyday.shows(Feature::Shortcuts));
        assert!(power.shows(Feature::Commands) && !power.shows(Feature::Filters));
    }

    #[test]
    fn should_show_reminders_from_everyday_whatever_the_power_tools() {
        let basics = View { level: Level::Basics, power_tools: true };
        let everyday = View { level: Level::Everyday, power_tools: false };

        assert!(!Feature::Reminders.is_power_tool());
        assert!(!basics.shows(Feature::Reminders));
        assert!(everyday.shows(Feature::Reminders));
    }

    #[test]
    fn should_announce_only_a_level_that_went_up() {
        assert!(announce(Some(Level::Basics), Level::Everyday));
        assert!(!announce(None, Level::Everyday));
        assert!(!announce(Some(Level::Everyday), Level::Basics));
        assert!(!announce(Some(Level::Everyday), Level::Everyday));
    }

    #[test]
    fn should_read_back_its_words() {
        for level in Level::ALL {
            assert_eq!(Level::from_word(level.word()), Some(level));
        }
        assert_eq!(Level::from_word("expert"), None);
    }
}
