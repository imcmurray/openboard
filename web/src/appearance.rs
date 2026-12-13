//! 🪟 How this browser likes the page: glass or solid surfaces, and light or dark.

pub const SURFACE_KEY: &str = "openboard.appearance.surface";
pub const SCHEME_KEY: &str = "openboard.appearance.scheme";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Surface {
    #[default]
    Glass,
    Solid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Scheme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Appearance {
    pub surface: Surface,
    pub scheme: Scheme,
}

impl Surface {
    pub const ALL: [Surface; 2] = [Surface::Glass, Surface::Solid];

    pub fn word(self) -> &'static str {
        match self {
            Surface::Glass => "glass",
            Surface::Solid => "solid",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Surface::Glass => "Glass",
            Surface::Solid => "Solid",
        }
    }

    pub fn from_stored(stored: Option<&str>) -> Surface {
        Self::ALL.into_iter().find(|surface| stored == Some(surface.word())).unwrap_or_default()
    }
}

impl Scheme {
    pub const ALL: [Scheme; 3] = [Scheme::System, Scheme::Light, Scheme::Dark];

    pub fn word(self) -> &'static str {
        match self {
            Scheme::System => "system",
            Scheme::Light => "light",
            Scheme::Dark => "dark",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Scheme::System => "System",
            Scheme::Light => "Light",
            Scheme::Dark => "Dark",
        }
    }

    pub fn from_stored(stored: Option<&str>) -> Scheme {
        Self::ALL.into_iter().find(|scheme| stored == Some(scheme.word())).unwrap_or_default()
    }

    /// The value of `<html data-theme>`; None, to remove it, follows the system.
    pub fn data_theme(self) -> Option<&'static str> {
        match self {
            Scheme::System => None,
            Scheme::Light | Scheme::Dark => Some(self.word()),
        }
    }
}

/// The class on `<html>`.
pub fn html_class(surface: Surface) -> Option<&'static str> {
    match surface {
        Surface::Glass => None,
        Surface::Solid => Some("solid"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_read_stored_appearance_and_default_to_glass_and_system() {
        assert_eq!(Surface::from_stored(Some("solid")), Surface::Solid);
        for stored in [Some("glass"), Some("x"), Some(""), None] {
            assert_eq!(Surface::from_stored(stored), Surface::Glass, "{stored:?}");
        }
        assert_eq!(Scheme::from_stored(Some("light")), Scheme::Light);
        assert_eq!(Scheme::from_stored(Some("dark")), Scheme::Dark);
        for stored in [Some("system"), Some("x"), Some(""), None] {
            assert_eq!(Scheme::from_stored(stored), Scheme::System, "{stored:?}");
        }
        assert_eq!(Appearance::default(), Appearance { surface: Surface::Glass, scheme: Scheme::System });
    }

    #[test]
    fn should_name_each_choice_and_round_trip_its_word() {
        assert_eq!(Surface::ALL.map(Surface::word), ["glass", "solid"]);
        assert_eq!(Surface::ALL.map(Surface::title), ["Glass", "Solid"]);
        assert_eq!(Scheme::ALL.map(Scheme::word), ["system", "light", "dark"]);
        assert_eq!(Scheme::ALL.map(Scheme::title), ["System", "Light", "Dark"]);
        for surface in Surface::ALL {
            assert_eq!(Surface::from_stored(Some(surface.word())), surface);
        }
        for scheme in Scheme::ALL {
            assert_eq!(Scheme::from_stored(Some(scheme.word())), scheme);
        }
    }

    #[test]
    fn should_say_what_each_choice_sets_on_the_page() {
        assert_eq!(SURFACE_KEY, "openboard.appearance.surface");
        assert_eq!(SCHEME_KEY, "openboard.appearance.scheme");
        assert_eq!(html_class(Surface::Solid), Some("solid"));
        assert_eq!(html_class(Surface::Glass), None);
        assert_eq!(Scheme::System.data_theme(), None);
        assert_eq!(Scheme::Light.data_theme(), Some("light"));
        assert_eq!(Scheme::Dark.data_theme(), Some("dark"));
    }
}
