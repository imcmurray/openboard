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

/// The name as the store keeps it, or the message to show.
pub fn checked(typed: &str) -> Result<String, &'static str> {
    let name = typed.trim();
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("A device name can use only letters (A to Z), digits and hyphens.");
    }
    if name.len() > MAX_DEVICE_NAME {
        return Err("A device name is at most 63 characters.");
    }
    Ok(name.to_ascii_uppercase())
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
