//! 👥 The people who can open the board, read from `team.json`:
//!
//! ```json
//! { "people": [{ "name": "Ada", "token": "…", "role": "admin" }] }
//! ```

use std::collections::HashSet;
use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Shortest token accepted, so a link can't be guessed.
pub const MINIMUM_TOKEN_LENGTH: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Works on items; can't change a project's setup, delete, or import.
    Member,
    /// Everything the store offers.
    Admin,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    pub name: String,
    pub token: String,
    pub role: Role,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TeamFile {
    people: Vec<Person>,
}

#[derive(Clone, Debug)]
pub struct Team {
    people: Vec<Person>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TeamError(pub String);

impl fmt::Display for TeamError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for TeamError {}

impl Team {
    pub fn load(path: &Path) -> Result<Self, TeamError> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| TeamError(format!("Can't read the team file {}: {error}", path.display())))?;
        Self::from_json(&text)
    }

    pub fn from_json(text: &str) -> Result<Self, TeamError> {
        let file: TeamFile =
            serde_json::from_str(text).map_err(|error| TeamError(format!("The team file is not valid: {error}")))?;
        if file.people.is_empty() {
            return Err(TeamError("The team file lists no people.".to_string()));
        }
        let mut names = HashSet::new();
        let mut tokens = HashSet::new();
        for person in &file.people {
            let name = person.name.trim();
            if name.is_empty() {
                return Err(TeamError("Every person needs a name.".to_string()));
            }
            if name != person.name {
                return Err(TeamError(format!("The name '{}' has spaces around it.", person.name)));
            }
            if !names.insert(name.to_lowercase()) {
                return Err(TeamError(format!("The name '{name}' is listed twice.")));
            }
            validate_token(name, &person.token)?;
            if !tokens.insert(person.token.as_str()) {
                return Err(TeamError(format!("{name}'s token is also someone else's.")));
            }
        }
        Ok(Self { people: file.people })
    }

    pub fn people(&self) -> &[Person] {
        &self.people
    }
}

fn validate_token(name: &str, token: &str) -> Result<(), TeamError> {
    if token.len() < MINIMUM_TOKEN_LENGTH {
        return Err(TeamError(format!(
            "{name}'s token is {} characters; use at least {MINIMUM_TOKEN_LENGTH} (`openboard-server new-token`).",
            token.len()
        )));
    }
    if !token.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_') {
        return Err(TeamError(format!("{name}'s token may use only letters, digits, '-' and '_'.")));
    }
    Ok(())
}

/// A new random token: 32 bytes from the system's random source, as 64 hex digits.
pub fn new_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("The system's random source is unavailable.");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const TOKEN_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const TOKEN_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn team(people: serde_json::Value) -> Result<Team, TeamError> {
        Team::from_json(&json!({ "people": people }).to_string())
    }

    #[test]
    fn should_read_people_with_their_roles() {
        let team = team(json!([
            { "name": "Ada", "token": TOKEN_A, "role": "admin" },
            { "name": "Grace", "token": TOKEN_B, "role": "member" },
        ]))
        .unwrap();

        assert_eq!(
            team.people(),
            &[
                Person { name: "Ada".into(), token: TOKEN_A.into(), role: Role::Admin },
                Person { name: "Grace".into(), token: TOKEN_B.into(), role: Role::Member },
            ]
        );
    }

    #[test]
    fn should_refuse_a_team_with_no_people() {
        assert_eq!(team(json!([])).unwrap_err(), TeamError("The team file lists no people.".into()));
    }

    #[test]
    fn should_refuse_a_short_token() {
        let error = team(json!([{ "name": "Ada", "token": "short", "role": "admin" }])).unwrap_err();

        assert_eq!(
            error,
            TeamError("Ada's token is 5 characters; use at least 32 (`openboard-server new-token`).".into())
        );
    }

    #[test]
    fn should_refuse_a_token_with_characters_unsafe_in_a_link() {
        let token = format!("{TOKEN_A}/../");

        let error = team(json!([{ "name": "Ada", "token": token, "role": "admin" }])).unwrap_err();

        assert_eq!(error, TeamError("Ada's token may use only letters, digits, '-' and '_'.".into()));
    }

    #[test]
    fn should_refuse_a_token_shared_by_two_people() {
        let error = team(json!([
            { "name": "Ada", "token": TOKEN_A, "role": "admin" },
            { "name": "Grace", "token": TOKEN_A, "role": "member" },
        ]))
        .unwrap_err();

        assert_eq!(error, TeamError("Grace's token is also someone else's.".into()));
    }

    #[test]
    fn should_refuse_a_name_listed_twice_in_any_case() {
        let error = team(json!([
            { "name": "Ada", "token": TOKEN_A, "role": "admin" },
            { "name": "ada", "token": TOKEN_B, "role": "member" },
        ]))
        .unwrap_err();

        assert_eq!(error, TeamError("The name 'ada' is listed twice.".into()));
    }

    #[test]
    fn should_refuse_a_blank_name() {
        let error = team(json!([{ "name": " ", "token": TOKEN_A, "role": "admin" }])).unwrap_err();

        assert_eq!(error, TeamError("Every person needs a name.".into()));
    }

    #[test]
    fn should_refuse_an_unknown_role() {
        let error = team(json!([{ "name": "Ada", "token": TOKEN_A, "role": "owner" }])).unwrap_err();

        assert!(error.0.starts_with("The team file is not valid: unknown variant `owner`"), "{error}");
    }

    #[test]
    fn should_refuse_an_unknown_field() {
        let error = team(json!([{ "name": "Ada", "token": TOKEN_A, "role": "admin", "password": "x" }])).unwrap_err();

        assert!(error.0.starts_with("The team file is not valid: unknown field `password`"), "{error}");
    }

    #[test]
    fn should_make_distinct_tokens_that_the_team_file_accepts() {
        let first = new_token();
        let second = new_token();

        assert_eq!(first.len(), 64);
        assert_ne!(first, second);
        assert!(validate_token("Ada", &first).is_ok());
    }
}
