//! 💻 Device types: which kind of computer a device name's prefix stands for, as set in
//! `OPENBOARD_DEVICE_TYPES`. The server reads it once at start and hands it to the web app.

use openboard_core::normalize_device;

/// The longest type label, in characters.
const MAX_LABEL: usize = 40;

/// Device names that start with `prefix` are of the type `label`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct DeviceType {
    pub prefix: String,
    pub label: String,
}

/// Reads OPENBOARD_DEVICE_TYPES, e.g. "ACME-LT-=Laptop,ACME-PC-=Desktop,ACME-SR-=Server".
pub fn settings_from(value: Option<&str>) -> Result<Vec<DeviceType>, String> {
    let mut types: Vec<DeviceType> = Vec::new();
    for entry in value.unwrap_or("").split(',').map(str::trim).filter(|entry| !entry.is_empty()) {
        let refused = |why: &str| format!("OPENBOARD_DEVICE_TYPES: the entry '{entry}' {why}");
        let (prefix, label) = entry.split_once('=').ok_or_else(|| refused("has no '='. Write PREFIX=Label."))?;
        let prefix = normalize_device(prefix).map_err(|error| refused(&format!("has a bad prefix. {error}")))?;
        if prefix.is_empty() {
            return Err(refused("has an empty prefix."));
        }
        let label = label.trim();
        if label.is_empty() {
            return Err(refused("has an empty label."));
        }
        if label.chars().count() > MAX_LABEL {
            return Err(refused(&format!("has a label over {MAX_LABEL} characters.")));
        }
        if label.chars().any(char::is_control) {
            return Err(refused("has a control character in its label."));
        }
        if types.iter().any(|other| other.prefix == prefix) {
            return Err(refused("lists a prefix a second time."));
        }
        types.push(DeviceType { prefix, label: label.to_string() });
    }
    Ok(types)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(prefix: &str, label: &str) -> DeviceType {
        DeviceType { prefix: prefix.into(), label: label.into() }
    }

    #[test]
    fn no_setting_means_no_types() {
        for value in [None, Some(""), Some("  ")] {
            assert_eq!(settings_from(value), Ok(Vec::new()), "{value:?}");
        }
    }

    #[test]
    fn reads_prefixes_and_labels() {
        let read = settings_from(Some(" acme-lt- = Laptop , ACME-PC-=Desktop,ACME-SR-=Server, ")).unwrap();

        assert_eq!(read, [kind("ACME-LT-", "Laptop"), kind("ACME-PC-", "Desktop"), kind("ACME-SR-", "Server")]);
    }

    #[test]
    fn refuses_a_bad_entry_and_names_it() {
        let long = format!("ACME-={}", "x".repeat(41));
        for value in [
            "ACME-LT-",
            "=Laptop",
            "ACME_LT=Laptop",
            "ACME-LT-=",
            long.as_str(),
            "ACME-=Lap\u{7}top",
            "ACME-=Laptop,acme-=Desktop",
        ] {
            let message = settings_from(Some(value)).unwrap_err();
            let entry = value.rsplit(',').next().unwrap();
            assert!(message.contains("OPENBOARD_DEVICE_TYPES") && message.contains(entry), "{message}");
        }
    }
}
