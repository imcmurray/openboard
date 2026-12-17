//! 🔗 The address: what `location.hash` says the page shows, and the project's tabs.

/// A page of a project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    Overview,
    Board,
    Modules,
    Labels,
    Archived,
}

impl Tab {
    /// The tabs in the sidebar, in order. Archived is reached from the project menu only.
    pub const SHOWN: [Tab; 4] = [Tab::Overview, Tab::Board, Tab::Modules, Tab::Labels];

    /// "Overview", "Board", "Modules", "Labels", "Archived Items".
    pub fn title(self) -> &'static str {
        match self {
            Tab::Overview => "Overview",
            Tab::Board => "Board",
            Tab::Modules => "Modules",
            Tab::Labels => "Labels",
            Tab::Archived => "Archived Items",
        }
    }

    /// The part after `KEY/`: None for Board.
    pub fn slug(self) -> Option<&'static str> {
        match self {
            Tab::Overview => Some("overview"),
            Tab::Board => None,
            Tab::Modules => Some("modules"),
            Tab::Labels => Some("labels"),
            Tab::Archived => Some("archived"),
        }
    }

    /// The tab for a slug, ASCII case-insensitive; "" is Board; unknown is None.
    pub fn from_slug(slug: &str) -> Option<Tab> {
        if slug.is_empty() {
            return Some(Tab::Board);
        }
        [Tab::Overview, Tab::Modules, Tab::Labels, Tab::Archived]
            .into_iter()
            .find(|tab| tab.slug().is_some_and(|own| own.eq_ignore_ascii_case(slug)))
    }

    /// The tab kept when switching project: Archived becomes Board, every other tab stays.
    pub fn kept_on_switch(self) -> Tab {
        if self == Tab::Archived { Tab::Board } else { self }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Address {
    /// No hash (or nothing usable).
    Home,
    MyWork,
    Team,
    /// Who is on each project (`#org`).
    Organization,
    /// Every reminder, for admins (`#org/reminders`).
    OrganizationReminders,
    /// `key` is upper-cased.
    Project {
        key: String,
        tab: Tab,
    },
}

/// Reads `location.hash`, with or without the leading '#'.
pub fn parse(hash: &str) -> Address {
    match hash.strip_prefix('#').unwrap_or(hash).trim() {
        "" => Address::Home,
        "me" => Address::MyWork,
        "team" => Address::Team,
        "org" => Address::Organization,
        rest if rest.starts_with("org/") => {
            if rest["org/".len()..].trim_end_matches('/').eq_ignore_ascii_case("reminders") {
                Address::OrganizationReminders
            } else {
                Address::Organization
            }
        }
        rest => {
            let (key, slug) = rest.split_once('/').unwrap_or((rest, ""));
            if key.is_empty() {
                return Address::Home;
            }
            let tab = Tab::from_slug(slug.trim_end_matches('/')).unwrap_or(Tab::Board);
            Address::Project { key: key.to_uppercase(), tab }
        }
    }
}

/// A tab of the Organization page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum OrgTab {
    #[default]
    People,
    Reminders,
}

impl OrgTab {
    /// The hash (without '#'): "org", "org/reminders".
    pub fn hash(self) -> &'static str {
        match self {
            OrgTab::People => "org",
            OrgTab::Reminders => "org/reminders",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            OrgTab::People => "People",
            OrgTab::Reminders => "Reminders",
        }
    }
}

/// The hash (without '#') for a project tab: "OB", "OB/overview".
pub fn format(key: &str, tab: Tab) -> String {
    match tab.slug() {
        Some(slug) => format!("{key}/{slug}"),
        None => key.to_string(),
    }
}

/// Which tab a key press on the tab list moves to (`current` is the selected tab, None when the page
/// isn't a project tab); None for keys the tab list doesn't handle.
pub fn tab_key(current: Option<Tab>, key: &str) -> Option<Tab> {
    let shown = Tab::SHOWN;
    let count = shown.len();
    let at = current.and_then(|current| shown.iter().position(|tab| *tab == current));
    let index = match key {
        "ArrowRight" | "ArrowDown" => at.map_or(0, |at| (at + 1) % count),
        "ArrowLeft" | "ArrowUp" => at.map_or(count - 1, |at| (at + count - 1) % count),
        "Home" => 0,
        "End" => count - 1,
        _ => return None,
    };
    Some(shown[index])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_read_the_organization_tabs() {
        assert_eq!(parse("#org"), Address::Organization);
        assert_eq!(parse("#org/reminders"), Address::OrganizationReminders);
        assert_eq!(parse("#org/Reminders/"), Address::OrganizationReminders);
        assert_eq!(parse("#org/other"), Address::Organization);
        assert_eq!(parse("#org/"), Address::Organization);
        assert_eq!(parse("#ORG"), Address::Project { key: "ORG".into(), tab: Tab::Board });
        assert_eq!(OrgTab::Reminders.hash(), "org/reminders");
        assert_eq!(
            (OrgTab::People.hash(), OrgTab::People.title(), OrgTab::Reminders.title()),
            ("org", "People", "Reminders")
        );
        assert_eq!(OrgTab::default(), OrgTab::People);
    }
}
