//! 🌈 A project's theme: the color stops, intensity, grain, and mode that tint its space.

use crate::model::Project;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Auto,
    Light,
    Dark,
}

impl ThemeMode {
    /// "light" or "dark" (trimmed, any case); anything else is Auto.
    pub fn from_word(word: &str) -> ThemeMode {
        match word.trim().to_ascii_lowercase().as_str() {
            "light" => ThemeMode::Light,
            "dark" => ThemeMode::Dark,
            _ => ThemeMode::Auto,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            ThemeMode::Auto => "auto",
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpaceTheme {
    /// Lowercase "#rrggbb".
    pub stops: [String; 3],
    pub mode: ThemeMode,
    /// 0 to 1.
    pub intensity: f64,
    /// 0 to 1.
    pub grain: f64,
}

/// Light-mode hex of a color token as style.css defines it; unknown or empty is gray.
pub fn token_hex(token: &str) -> &'static str {
    match token {
        "indigo" => "#5856d6",
        "blue" => "#0a66d8",
        "teal" => "#12858f",
        "green" => "#2f9e44",
        "orange" => "#d9480f",
        "pink" => "#d6336c",
        "purple" => "#9c36b5",
        "red" => "#e03131",
        "yellow" => "#b08800",
        _ => "#6e6e73",
    }
}

/// `color` as lowercase "#rrggbb", or None when it isn't one.
fn hex(color: &str) -> Option<String> {
    let color = color.trim();
    let digits = color.strip_prefix('#')?;
    let valid = digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
    valid.then(|| color.to_ascii_lowercase())
}

/// The first three valid colors, the last repeated to fill three; with none valid, the color of
/// `fallback_token` three times.
pub fn color_stops(colors: &[String], fallback_token: &str) -> [String; 3] {
    let valid: Vec<String> = colors.iter().filter_map(|color| hex(color)).take(3).collect();
    let last = valid.last().cloned().unwrap_or_else(|| token_hex(fallback_token).to_string());
    std::array::from_fn(|index| valid.get(index).unwrap_or(&last).clone())
}

/// 0–100 as 0–1, clamped; 0 when not a finite number.
pub fn unit(value: f64) -> f64 {
    if value.is_finite() { value.clamp(0.0, 100.0) / 100.0 } else { 0.0 }
}

pub fn space_theme(project: &Project) -> SpaceTheme {
    SpaceTheme {
        stops: color_stops(&project.theme_colors, &project.color),
        mode: ThemeMode::from_word(&project.theme_mode),
        intensity: unit(project.theme_intensity),
        grain: unit(project.theme_grain),
    }
}

/// The theme with no project: gray, following the page, and untinted.
pub fn neutral() -> SpaceTheme {
    SpaceTheme { stops: color_stops(&[], ""), mode: ThemeMode::Auto, intensity: 0.0, grain: 0.0 }
}

/// A stored 0–100 as a whole number, clamped; 0 when not a finite number.
pub fn percent(value: f64) -> i64 {
    if value.is_finite() { value.round().clamp(0.0, 100.0) as i64 } else { 0 }
}

/// The vivid row of the Mac editor's presets.
pub const PRESETS: [&str; 9] =
    ["#E5484D", "#F76B15", "#FFC53D", "#46A758", "#12A594", "#0090FF", "#3E63DD", "#8E4EC6", "#D6409F"];

/// The theme editor's working copy.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeDraft {
    /// One to three lowercase "#rrggbb".
    pub colors: Vec<String>,
    pub mode: ThemeMode,
    /// 0 to 100.
    pub intensity: i64,
    /// 0 to 100.
    pub grain: i64,
}

impl ThemeDraft {
    /// The project's valid colors, at most three; with none, the one the page shows now.
    pub fn from_project(project: &Project) -> ThemeDraft {
        let mut colors: Vec<String> = project.theme_colors.iter().filter_map(|color| hex(color)).take(3).collect();
        if colors.is_empty() {
            let [first, ..] = color_stops(&[], &project.color);
            colors.push(first);
        }
        ThemeDraft {
            colors,
            mode: ThemeMode::from_word(&project.theme_mode),
            intensity: percent(project.theme_intensity),
            grain: percent(project.theme_grain),
        }
    }

    /// The draft as the page draws it, by the same rules as [`space_theme`].
    pub fn space_theme(&self, fallback_token: &str) -> SpaceTheme {
        SpaceTheme {
            stops: color_stops(&self.colors, fallback_token),
            mode: self.mode,
            intensity: unit(self.intensity as f64),
            grain: unit(self.grain as f64),
        }
    }

    pub fn can_add(&self) -> bool {
        self.colors.len() < 3
    }

    /// Adds a copy of the last color.
    pub fn add_color(&mut self) {
        if self.can_add()
            && let Some(last) = self.colors.last().cloned()
        {
            self.colors.push(last);
        }
    }

    pub fn can_remove(&self) -> bool {
        self.colors.len() > 1
    }

    pub fn remove_color(&mut self, index: usize) {
        if self.can_remove() && index < self.colors.len() {
            self.colors.remove(index);
        }
    }
}

/// `value` rounded to 2 places, as short as it can be written: "0.6", "0", "1".
pub fn number(value: f64) -> String {
    // Adding zero turns -0.0 into 0.0.
    let fixed = format!("{:.2}", value + 0.0);
    fixed.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The `style` of the shell: the variables style.css tints the space with.
pub fn css_variables(theme: &SpaceTheme) -> String {
    let [first, second, third] = &theme.stops;
    format!(
        "--space-color-1: {first}; --space-color-2: {second}; --space-color-3: {third}; \
         --space-intensity: {}; --space-grain: {}",
        number(theme.intensity),
        number(theme.grain)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::sample;

    fn stops(colors: &[&str], token: &str) -> [String; 3] {
        let colors: Vec<String> = colors.iter().map(|color| color.to_string()).collect();
        color_stops(&colors, token)
    }

    #[test]
    fn should_fill_three_stops_from_the_valid_colors() {
        assert_eq!(stops(&["#6E5BF0", "#C45BD8"], "gray"), ["#6e5bf0", "#c45bd8", "#c45bd8"]);
        assert_eq!(stops(&["#E86FA8"], "gray"), ["#e86fa8", "#e86fa8", "#e86fa8"]);
        assert_eq!(stops(&["#F2A65A", "#F2D16B", "#E8736B"], "gray"), ["#f2a65a", "#f2d16b", "#e8736b"]);
        assert_eq!(stops(&["#111111", "#222222", "#333333", "#444444"], ""), ["#111111", "#222222", "#333333"]);
        assert_eq!(stops(&["nope", " #F2A65A "], "gray"), ["#f2a65a", "#f2a65a", "#f2a65a"]);
    }

    #[test]
    fn should_skip_colors_that_are_not_six_hex_digits() {
        let invalid = ["#fff", "#1234567", "123456", "#12345g", "##12345", "", "#ééé"];

        assert_eq!(stops(&invalid, "blue"), ["#0a66d8", "#0a66d8", "#0a66d8"]);
    }

    #[test]
    fn should_fall_back_to_the_project_color_token() {
        assert_eq!(stops(&[], "indigo"), ["#5856d6", "#5856d6", "#5856d6"]);
        assert_eq!(stops(&[], ""), ["#6e6e73", "#6e6e73", "#6e6e73"]);
        assert_eq!(stops(&[], "mauve"), ["#6e6e73", "#6e6e73", "#6e6e73"]);
    }

    #[test]
    fn should_map_percentages_to_a_clamped_unit() {
        let cases = [(60.0, 0.6), (0.0, 0.0), (100.0, 1.0), (-5.0, 0.0), (150.0, 1.0), (f64::NAN, 0.0)];
        for (value, expected) in cases {
            assert_eq!(unit(value), expected, "unit({value})");
        }
        assert_eq!(unit(f64::INFINITY), 0.0);
        assert_eq!(unit(f64::NEG_INFINITY), 0.0);
    }

    #[test]
    fn should_read_the_theme_mode_and_write_it_back() {
        assert_eq!(ThemeMode::from_word("light"), ThemeMode::Light);
        assert_eq!(ThemeMode::from_word("DARK"), ThemeMode::Dark);
        assert_eq!(ThemeMode::from_word(" Light "), ThemeMode::Light);
        for word in ["auto", "", "sepia"] {
            assert_eq!(ThemeMode::from_word(word), ThemeMode::Auto, "from_word({word:?})");
        }
        for mode in [ThemeMode::Auto, ThemeMode::Light, ThemeMode::Dark] {
            assert_eq!(ThemeMode::from_word(mode.word()), mode);
        }
    }

    #[test]
    fn should_write_numbers_as_short_as_possible() {
        for (value, expected) in [(0.6, "0.6"), (0.0, "0"), (1.0, "1"), (0.45, "0.45")] {
            assert_eq!(number(value), expected);
        }
        assert!(["0.55", "0.56"].contains(&number(0.555).as_str()));
    }

    #[test]
    fn should_write_exactly_the_ob_shell_variables() {
        assert_eq!(
            css_variables(&space_theme(&sample("OB"))),
            "--space-color-1: #6e5bf0; --space-color-2: #c45bd8; --space-color-3: #c45bd8; \
             --space-intensity: 0.6; --space-grain: 0.2"
        );
    }

    #[test]
    fn should_give_each_sample_project_its_theme() {
        let cases = [
            ("OB", "#6e5bf0", ThemeMode::Auto, 0.6, 0.2),
            ("WEB", "#3d8bf2", ThemeMode::Auto, 0.5, 0.0),
            ("HOME", "#f2a65a", ThemeMode::Light, 0.45, 0.3),
            ("JP", "#e86fa8", ThemeMode::Auto, 0.55, 0.0),
        ];
        for (key, first, mode, intensity, grain) in cases {
            let theme = space_theme(&sample(key));

            assert_eq!(theme.stops[0], first, "{key}");
            assert_eq!(theme.mode, mode, "{key}");
            assert_eq!(theme.intensity, intensity, "{key}");
            assert_eq!(theme.grain, grain, "{key}");
        }
    }

    #[test]
    fn should_keep_a_draft_between_one_and_three_colors() {
        let mut draft = ThemeDraft::from_project(&sample("OB"));
        assert_eq!(draft.colors, ["#6e5bf0", "#c45bd8"]);

        draft.add_color();
        draft.add_color();
        assert_eq!(draft.colors, ["#6e5bf0", "#c45bd8", "#c45bd8"]);

        for _ in 0..3 {
            draft.remove_color(0);
        }
        assert_eq!(draft.colors, ["#c45bd8"]);
    }

    /// The OB sample with other theme colors.
    fn with_colors(colors: &[&str]) -> Project {
        let mut project = sample("OB");
        project.theme_colors = colors.iter().map(|color| color.to_string()).collect();
        project
    }

    #[test]
    fn should_start_a_draft_from_the_valid_colors() {
        let draft = ThemeDraft::from_project(&with_colors(&["nope", "#AAAAAA", "#bbbbbb", "#CcCcCc", "#dddddd"]));

        assert_eq!(draft.colors, ["#aaaaaa", "#bbbbbb", "#cccccc"]);
        assert_eq!((draft.mode, draft.intensity, draft.grain), (ThemeMode::Auto, 60, 20));
        assert_eq!(draft.space_theme("teal").stops, ["#aaaaaa", "#bbbbbb", "#cccccc"]);
    }

    #[test]
    fn should_start_a_draft_without_colors_from_the_one_the_page_shows() {
        let mut project = with_colors(&[]);
        project.color = "teal".to_string();

        let draft = ThemeDraft::from_project(&project);

        assert_eq!(draft.colors, ["#12858f"]);
        assert_eq!(draft.space_theme(&project.color), space_theme(&project));
    }

    #[test]
    fn should_stop_adding_and_removing_at_the_limits() {
        let mut draft = ThemeDraft::from_project(&with_colors(&["#111111"]));
        assert!(draft.can_add());
        assert!(!draft.can_remove());
        draft.remove_color(0);
        assert_eq!(draft.colors, ["#111111"]);

        draft.add_color();
        draft.add_color();
        assert!(!draft.can_add());
        assert!(draft.can_remove());
        draft.remove_color(3);
        assert_eq!(draft.colors.len(), 3);
    }

    #[test]
    fn should_be_untinted_gray_with_no_project() {
        let neutral = neutral();

        assert_eq!(neutral.stops, ["#6e6e73", "#6e6e73", "#6e6e73"]);
        assert_eq!(neutral.mode, ThemeMode::Auto);
        assert_eq!(neutral.intensity, 0.0);
        assert_eq!(neutral.grain, 0.0);
    }
}
