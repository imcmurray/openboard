//! Reminders: every `INTERVAL` the server asks the store to fire the reminders that are due today.
//!
//! "Today" is the date in the server's time zone. The zone is a fixed offset from UTC, read from
//! `OPENBOARD_TZ_OFFSET_MINUTES`, or else from a `TZ` that names one (`Etc/GMT-2`). Nothing here logs more
//! than a count or the store's error text.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use openboard_core::ProjectStore;

pub const INTERVAL: Duration = Duration::from_secs(15 * 60);
pub const ACTOR: &str = "Reminder";

const SECONDS_PER_DAY: i64 = 24 * 60 * 60;
const MAX_OFFSET_MINUTES: i32 = 840;

/// Minutes east of UTC. `offset`: the raw `OPENBOARD_TZ_OFFSET_MINUTES`; `tz`: the raw `TZ`.
/// Err(message) = refuse to start (a bad `OPENBOARD_TZ_OFFSET_MINUTES`).
pub fn offset_minutes(offset: Option<&str>, tz: Option<&str>) -> Result<i32, String> {
    if let Some(value) = offset.map(str::trim).filter(|value| !value.is_empty()) {
        return match value.parse::<i32>() {
            Ok(minutes) if (-MAX_OFFSET_MINUTES..=MAX_OFFSET_MINUTES).contains(&minutes) => Ok(minutes),
            _ => Err(format!(
                "OPENBOARD_TZ_OFFSET_MINUTES must be a whole number of minutes from -{MAX_OFFSET_MINUTES} to \
                 {MAX_OFFSET_MINUTES} (got '{value}')."
            )),
        };
    }
    Ok(tz_offset(tz).unwrap_or(0))
}

/// Whether `TZ` is something other than UTC or a fixed `Etc/GMT±N` zone, so the server can't read its offset.
pub fn tz_needs_hint(tz: Option<&str>) -> bool {
    tz_offset(tz).is_none()
}

/// The offset a `TZ` value names, or None for a zone this can't read without a time-zone database.
fn tz_offset(tz: Option<&str>) -> Option<i32> {
    let tz = tz.map(str::trim).unwrap_or("");
    let tz = tz.strip_prefix(':').unwrap_or(tz);
    if matches!(tz, "" | "UTC" | "GMT" | "Etc/UTC" | "Etc/GMT") {
        return Some(0);
    }
    let rest = tz.strip_prefix("Etc/GMT")?;
    let (sign, digits) = match rest.as_bytes().first().copied()? {
        b'+' => (-1, &rest[1..]),
        b'-' => (1, &rest[1..]),
        _ => return None,
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let hours: i32 = digits.parse().ok().filter(|hours| (0..=14).contains(hours))?;
    Some(sign * hours * 60)
}

/// The civil date "YYYY-MM-DD" at `unix_seconds` shifted by `offset_minutes`.
pub fn civil_today(unix_seconds: i64, offset_minutes: i32) -> String {
    let local = unix_seconds + i64::from(offset_minutes) * 60;
    let (year, month, day) = civil_from_days(local.div_euclid(SECONDS_PER_DAY));
    format!("{year:04}-{month:02}-{day:02}")
}

/// The Gregorian (year, month, day) that is `days` after 1970-01-01 (before it when negative).
/// Howard Hinnant's algorithm, which counts years from 1 March so the leap day comes last.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    (era * 400 + year_of_era + i64::from(month <= 2), month, day)
}

/// Opens its own `ProjectStore` on `store_path` (actor "Reminder"), fires what is due at once and then
/// every `INTERVAL`. Err only if the store can't be opened (main then refuses to start).
pub fn spawn(store_path: &str, offset_minutes: i32) -> Result<tokio::task::JoinHandle<()>, String> {
    let store = ProjectStore::open(store_path.to_string())
        .map_err(|error| format!("Can't open the store for reminders: {error}"))?;
    store.set_actor(ACTOR);
    Ok(tokio::spawn(keep_firing(store, offset_minutes)))
}

async fn keep_firing(store: Arc<ProjectStore>, offset_minutes: i32) {
    loop {
        let store = store.clone();
        let outcome = tokio::task::spawn_blocking(move || {
            let today = civil_today(unix_now(), offset_minutes);
            store.fire_reminders(today, false).map_err(|error| error.to_string())
        })
        .await
        .unwrap_or_else(|_| Err("the reminder run panicked".to_string()));
        match outcome {
            Ok(fired) if !fired.is_empty() => println!("Reminders fired: {}", fired.len()),
            Ok(_) => {}
            Err(message) => eprintln!("Reminders failed: {}", message.replace(['\r', '\n'], " ")),
        }
        tokio::time::sleep(INTERVAL).await;
    }
}

fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_read_the_offset_setting_first() {
        assert_eq!(offset_minutes(Some("120"), Some("Etc/GMT+5")), Ok(120));
        assert_eq!(offset_minutes(Some(" -840 "), None), Ok(-840));
        assert_eq!(offset_minutes(Some("840"), None), Ok(840));
        assert_eq!(offset_minutes(Some(""), Some("Etc/GMT-2")), Ok(120));
    }

    #[test]
    fn should_refuse_a_bad_offset_setting() {
        for bad in ["841", "-841", "abc", "1.5", "2h"] {
            assert!(offset_minutes(Some(bad), None).is_err(), "{bad}");
        }
    }

    #[test]
    fn should_read_fixed_zone_names_with_the_posix_sign() {
        for utc in [None, Some(""), Some("UTC"), Some("GMT"), Some("Etc/UTC"), Some("Etc/GMT")] {
            assert_eq!(offset_minutes(None, utc), Ok(0), "{utc:?}");
        }
        assert_eq!(offset_minutes(None, Some("Etc/GMT+5")), Ok(-300));
        assert_eq!(offset_minutes(None, Some("Etc/GMT-2")), Ok(120));
        assert_eq!(offset_minutes(None, Some("Etc/GMT-14")), Ok(840));
        assert_eq!(offset_minutes(None, Some("Etc/GMT+15")), Ok(0));
        assert_eq!(offset_minutes(None, Some("Europe/Paris")), Ok(0));
        assert!(tz_needs_hint(Some("Europe/Paris")));
        assert!(!tz_needs_hint(Some("Etc/GMT-2")));
        assert!(!tz_needs_hint(None));
    }

    #[test]
    fn should_name_the_civil_date_with_a_signed_offset() {
        assert_eq!(civil_today(0, 0), "1970-01-01");
        assert_eq!(civil_today(86_399, 1), "1970-01-02");
        assert_eq!(civil_today(0, -1), "1969-12-31");
        assert_eq!(civil_today(1_582_934_400, 0), "2020-02-29");
        assert_eq!(civil_today(1_609_459_199, 0), "2020-12-31");
    }
}
