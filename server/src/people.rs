//! ✏️ What admins change about people on the Organization page, kept beside the store
//! (`OPENBOARD_PEOPLE`, default `people.json` in the store's folder) so it lasts over restarts. The
//! team file stays as it is.
//!
//! - `names`: renames. Each names a person by a SHA-256 fingerprint of their link's token, never the
//!   token itself, and is laid over the team file's name when the server starts.
//! - `levels`: how much of the web app each person sees (`basics` or `everyday`; Basics when not
//!   listed), by name, so replacing someone's link keeps their level. A rename carries it along.
//!
//! One entry per line, so the deploy script can read the names without a JSON tool:
//!
//! ```json
//! {
//!   "names": [
//!     { "link_sha256": "3f2a…", "name": "Sam" }
//!   ],
//!   "levels": [
//!     { "name": "Sam", "level": "everyday" }
//!   ]
//! }
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::team::{Person, TeamError};

/// The longest name, as the deploy script allows.
pub const MAX_NAME: usize = 60;

/// How much of the web app someone sees. It hides controls; it grants and takes away nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Home, My work, Team, and each project's board: where new people start.
    #[default]
    Basics,
    /// Everything else: project tabs, labels and modules, filters, History, linked items.
    Everyday,
}

/// The fingerprint a token is known by in the people file: SHA-256, as 64 lowercase hex digits.
pub fn fingerprint(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A name as a rename stores it: trimmed, 1 to `MAX_NAME` characters, one line, with no `"` or `\`
/// (the deploy script writes names into JSON and a tab-separated file by hand).
pub fn checked_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("A name can't be empty.".into());
    }
    if name.chars().count() > MAX_NAME {
        return Err(format!("A name is at most {MAX_NAME} characters."));
    }
    if name.chars().any(|letter| letter.is_control() || letter == '"' || letter == '\\') {
        return Err("A name is one line, without \" or \\.".into());
    }
    Ok(name.to_string())
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    names: Vec<NameEntry>,
    #[serde(default)]
    levels: Vec<LevelEntry>,
}

#[derive(Deserialize)]
struct NameEntry {
    link_sha256: String,
    name: String,
}

#[derive(Deserialize)]
struct LevelEntry {
    name: String,
    level: Level,
}

/// The people file: renames by token fingerprint, levels by name.
#[derive(Debug, Default)]
pub struct People {
    path: Option<PathBuf>,
    renamed: BTreeMap<String, String>,
    /// By lowercased name, keeping the name as written.
    levels: BTreeMap<String, (String, Level)>,
}

impl People {
    /// No file: changes are refused (`save` fails).
    pub fn none() -> Self {
        Self::default()
    }

    /// Reads `path`; a missing file is no changes yet.
    pub fn load(path: &Path) -> Result<Self, TeamError> {
        let mut people = People { path: Some(path.to_path_buf()), ..Self::default() };
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(people),
            Err(error) => return Err(TeamError(format!("Can't read the people file {}: {error}", path.display()))),
        };
        let invalid =
            |message: String| TeamError(format!("The people file {} is not valid: {message}", path.display()));
        let file: File = serde_json::from_str(&text).map_err(|error| invalid(error.to_string()))?;
        for entry in file.names {
            people.renamed.insert(entry.link_sha256, checked_name(&entry.name).map_err(invalid)?);
        }
        for entry in file.levels {
            let name = checked_name(&entry.name).map_err(invalid)?;
            people.levels.insert(name.to_lowercase(), (name, entry.level));
        }
        Ok(people)
    }

    /// The name `person` goes by: their rename, or the team file's.
    pub fn name_of(&self, person: &Person) -> String {
        self.renamed.get(&fingerprint(&person.token)).cloned().unwrap_or_else(|| person.name.clone())
    }

    /// Records `name` for `person`; their team file name drops the entry. Their level follows.
    pub fn rename(&mut self, person: &Person, name: &str) {
        let before = self.name_of(person);
        let key = fingerprint(&person.token);
        if name == person.name {
            self.renamed.remove(&key);
        } else {
            self.renamed.insert(key, name.to_string());
        }
        if let Some((_, level)) = self.levels.remove(&before.to_lowercase()) {
            self.levels.insert(name.to_lowercase(), (name.to_string(), level));
        }
    }

    /// The level of whoever is called `name`; Basics when none was set.
    pub fn level_of(&self, name: &str) -> Level {
        self.levels.get(&name.to_lowercase()).map(|(_, level)| *level).unwrap_or_default()
    }

    pub fn set_level(&mut self, name: &str, level: Level) {
        self.levels.insert(name.to_lowercase(), (name.to_string(), level));
    }

    /// Writes the file whole, through a temporary file beside it, so a crash leaves the old one.
    pub fn save(&self) -> Result<(), String> {
        let Some(path) = &self.path else { return Err("This server keeps no people file.".into()) };
        let names: Vec<String> = self
            .renamed
            .iter()
            .map(|(key, name)| format!("    {{ \"link_sha256\": \"{key}\", \"name\": {} }}", serde_json::json!(name)))
            .collect();
        let levels: Vec<String> = self
            .levels
            .values()
            .map(|(name, level)| {
                format!("    {{ \"name\": {}, \"level\": {} }}", serde_json::json!(name), serde_json::json!(level))
            })
            .collect();
        let list = |lines: &[String]| {
            if lines.is_empty() { "[]".to_string() } else { format!("[\n{}\n  ]", lines.join(",\n")) }
        };
        let text = format!("{{\n  \"names\": {},\n  \"levels\": {}\n}}\n", list(&names), list(&levels));
        let temporary = path.with_extension("json.new");
        std::fs::write(&temporary, text)
            .and_then(|()| std::fs::rename(&temporary, path))
            .map_err(|error| format!("Can't write the people file {}: {error}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::team::Role;

    fn person(name: &str, token: &str) -> Person {
        Person { name: name.into(), token: token.into(), role: Role::Member }
    }

    #[test]
    fn should_know_a_token_by_its_sha256() {
        assert_eq!(fingerprint("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn should_keep_names_simple_enough_for_the_deploy_script() {
        assert_eq!(checked_name("  Sam  "), Ok("Sam".into()));
        assert!(checked_name("").is_err());
        assert!(checked_name("Sam \"S\"").is_err());
        assert!(checked_name("a\\b").is_err());
        assert!(checked_name("two\nlines").is_err());
        assert!(checked_name(&"x".repeat(61)).is_err());
    }

    #[test]
    fn should_save_and_read_back_renames_without_tokens() {
        let directory = tempfile::TempDir::new().unwrap();
        let path = directory.path().join("people.json");
        let sam = person("Sam Lee", "token-of-sam-0000000000000000000000");
        let ada = person("Ada", "token-of-ada-0000000000000000000000");
        assert_eq!(People::load(&path).unwrap().name_of(&sam), "Sam Lee");

        let mut people = People::load(&path).unwrap();
        people.rename(&sam, "Sam");
        people.rename(&ada, "Ada");
        people.save().unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("token-of"), "{text}");
        assert_eq!(text.lines().filter(|line| line.contains("link_sha256")).count(), 1);
        let again = People::load(&path).unwrap();
        assert_eq!((again.name_of(&sam), again.name_of(&ada)), ("Sam".into(), "Ada".into()));

        let mut back = again;
        back.rename(&sam, "Sam Lee");
        back.save().unwrap();
        assert_eq!(People::load(&path).unwrap().name_of(&sam), "Sam Lee");
        assert!(People::none().save().is_err());
    }

    #[test]
    fn should_keep_levels_by_name_through_renames_and_new_links() {
        let directory = tempfile::TempDir::new().unwrap();
        let path = directory.path().join("people.json");
        let sam = person("Sam", "token-of-sam-0000000000000000000000");
        let mut people = People::load(&path).unwrap();
        assert_eq!(people.level_of("Sam"), Level::Basics);

        people.set_level("Sam", Level::Everyday);
        people.rename(&sam, "Samuel");
        people.save().unwrap();

        let again = People::load(&path).unwrap();
        assert_eq!((again.level_of("samuel"), again.level_of("Sam")), (Level::Everyday, Level::Basics));
        // A new link for the same person (the deploy script copies the name first) keeps it.
        let replaced = person("Samuel", "new-token-of-sam-000000000000000000");
        assert_eq!(again.level_of(&again.name_of(&replaced)), Level::Everyday);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("{ \"name\": \"Samuel\", \"level\": \"everyday\" }"), "{text}");
    }

    #[test]
    fn should_read_a_file_with_only_names() {
        let directory = tempfile::TempDir::new().unwrap();
        let path = directory.path().join("people.json");
        std::fs::write(&path, r#"{ "names": [] }"#).unwrap();
        assert_eq!(People::load(&path).unwrap().level_of("Ada"), Level::Basics);
        std::fs::write(&path, r#"{ "levels": [{ "name": "Ada", "level": "expert" }] }"#).unwrap();
        assert!(People::load(&path).is_err());
    }
}
