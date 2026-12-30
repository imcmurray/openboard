//! 💻 Device names: the rules the store applies (checked here before sending), the types the server's
//! prefixes stand for, and the texts of a device's list of items.

use serde::Deserialize;

use crate::model::Task;

/// Device names that start with `prefix` are of the type `label`, as `/api/me` sends them.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DeviceType {
    pub prefix: String,
    pub label: String,
}

/// The items for one device, as `device_tasks` sends them.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DeviceTasks {
    pub device: String,
    pub open: u32,
    pub done: u32,
    pub tasks: Vec<Task>,
}

pub const MAX_DEVICE_NAME: usize = 63;
/// The most devices one item can have.
pub const MAX_TASK_DEVICES: usize = 50;

const BAD_CHARACTERS: &str = "A device name can use only letters (A to Z), digits and hyphens.";
const TOO_LONG: &str = "A device name is at most 63 characters.";
const TOO_MANY: &str = "An item can have at most 50 devices.";

/// The name as the store keeps it, or the message to show.
pub fn checked(typed: &str) -> Result<String, &'static str> {
    let name = typed.trim();
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(BAD_CHARACTERS);
    }
    if name.len() > MAX_DEVICE_NAME {
        return Err(TOO_LONG);
    }
    Ok(name.to_ascii_uppercase())
}

/// What the Add device box holds, sorted into what to send and what was refused.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TypedNames {
    /// Valid names not on the item yet: normalized, no duplicates, in the order typed.
    pub add: Vec<String>,
    /// The message to show, naming every refused name; None when nothing was refused.
    pub refusal: Option<String>,
    /// The refused names as typed, joined with ", ", to leave in the box.
    pub left: String,
}

/// The pieces between commas and white space (spaces, tabs, new lines), empty ones left out.
pub fn split_names(text: &str) -> Vec<&str> {
    text.split(|c: char| c == ',' || c.is_whitespace()).filter(|name| !name.is_empty()).collect()
}

/// Sorts the typed names for an item that has the `saved` ones.
pub fn read_typed(text: &str, saved: &[String]) -> TypedNames {
    let mut add: Vec<String> = Vec::new();
    let mut refused: Vec<(&str, &str)> = Vec::new();
    for piece in split_names(text) {
        let reason = match checked(piece) {
            Ok(name) if saved.contains(&name) || add.contains(&name) => continue,
            Ok(name) if saved.len() + add.len() < MAX_TASK_DEVICES => {
                add.push(name);
                continue;
            }
            Ok(_) => TOO_MANY,
            Err(message) => message,
        };
        if !refused.iter().any(|(_, name)| name.to_uppercase() == piece.to_uppercase()) {
            refused.push((reason, piece));
        }
    }
    let sentences: Vec<String> = [BAD_CHARACTERS, TOO_LONG, TOO_MANY]
        .into_iter()
        .filter_map(|reason| {
            let names: Vec<String> =
                refused.iter().filter(|(why, _)| *why == reason).map(|(_, name)| shortened(name)).collect();
            (!names.is_empty()).then(|| format!("Not added: {}. {reason}", names.join(", ")))
        })
        .collect();
    let left: Vec<&str> = refused.iter().map(|(_, name)| *name).collect();
    TypedNames { add, refusal: (!sentences.is_empty()).then(|| sentences.join(" ")), left: left.join(", ") }
}

/// A refused name as the message shows it: one too long to be a name is cut off.
fn shortened(name: &str) -> String {
    match name.char_indices().nth(MAX_DEVICE_NAME) {
        Some((end, _)) => format!("{}…", &name[..end]),
        None => name.to_string(),
    }
}

/// The label of the longest matching prefix, in any case.
pub fn type_of<'a>(types: &'a [DeviceType], device: &str) -> Option<&'a str> {
    types
        .iter()
        .filter(|kind| device.get(..kind.prefix.len()).is_some_and(|start| start.eq_ignore_ascii_case(&kind.prefix)))
        .max_by_key(|kind| kind.prefix.len())
        .map(|kind| kind.label.as_str())
}

/// Each label once, in setting order.
pub fn labels(types: &[DeviceType]) -> Vec<String> {
    let mut labels: Vec<String> = Vec::new();
    for kind in types {
        if !labels.contains(&kind.label) {
            labels.push(kind.label.clone());
        }
    }
    labels
}

/// "3 open · 5 closed".
pub fn counts_text(open: u32, done: u32) -> String {
    format!("{open} open · {done} closed")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(prefix: &str, label: &str) -> DeviceType {
        DeviceType { prefix: prefix.into(), label: label.into() }
    }

    #[test]
    fn should_check_a_name_as_the_store_does() {
        assert_eq!(checked("  acme-lt-042 "), Ok("ACME-LT-042".to_string()));
        assert_eq!(checked(" "), Ok(String::new()));
        assert_eq!(checked(&"a".repeat(63)), Ok("A".repeat(63)));
        assert_eq!(checked(&"a".repeat(64)), Err("A device name is at most 63 characters."));
        for bad in ["ACME LT", "ACME_LT", "ACME.LT", "ÄCME"] {
            assert_eq!(checked(bad), Err("A device name can use only letters (A to Z), digits and hyphens."));
        }
    }

    #[test]
    fn should_take_the_longest_prefix_and_list_a_shared_label_once() {
        let types = [kind("ACME-", "Desktop"), kind("ACME-LT-", "Laptop"), kind("ACME-PC-", "Desktop")];

        assert_eq!(type_of(&types, "acme-lt-042"), Some("Laptop"));
        assert_eq!(type_of(&types, "ACME-X"), Some("Desktop"));
        assert_eq!(type_of(&types, "OTHER-1"), None);
        assert_eq!(labels(&types), ["Desktop", "Laptop"]);
        assert_eq!(counts_text(3, 5), "3 open · 5 closed");
    }
}
