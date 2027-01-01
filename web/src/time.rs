//! 🕒 Times in History: "5 min ago", then a date.

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// How long before `now` the moment `at` was (both milliseconds since 1970, UTC).
pub fn relative(now: i64, at: i64) -> String {
    relative_local(now, at, 0)
}

/// As `relative`, but a date after a week is the local one: `offset_minutes` is the browser's
/// `getTimezoneOffset()` at `at` (minutes behind UTC, so positive west of Greenwich).
pub fn relative_local(now: i64, at: i64, offset_minutes: i64) -> String {
    let elapsed = now - at;
    match elapsed {
        _ if elapsed < MINUTE => "just now".to_string(),
        _ if elapsed < HOUR => format!("{} min ago", elapsed / MINUTE),
        _ if elapsed < DAY => format!("{} h ago", elapsed / HOUR),
        _ if elapsed < 7 * DAY => format!("{} d ago", elapsed / DAY),
        _ => local_date(at, offset_minutes),
    }
}

/// How long ago, always as a duration: `relative` within a week, then "12 d ago" (never a date).
pub fn ago(now: i64, at: i64) -> String {
    let elapsed = now - at;
    if elapsed < 7 * DAY { relative(now, at) } else { format!("{} d ago", elapsed / DAY) }
}

/// `YYYY-MM-DD` of `at` where the clock is `offset_minutes` behind UTC (see `relative_local`).
pub fn local_date(at: i64, offset_minutes: i64) -> String {
    date(at - offset_minutes * MINUTE)
}

/// `YYYY-MM-DD` of `at` (milliseconds since 1970, UTC).
pub fn date(at: i64) -> String {
    let (year, month, day) = civil_from_days(at.div_euclid(DAY));
    format!("{year:04}-{month:02}-{day:02}")
}

/// Howard Hinnant's `civil_from_days`: days since 1970-01-01 to a calendar date.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_797_105_339_621;

    #[test]
    fn should_say_just_now_within_a_minute() {
        assert_eq!(relative(NOW, NOW - 59_000), "just now");
        assert_eq!(relative(NOW, NOW + 5_000), "just now");
    }

    #[test]
    fn should_count_minutes_hours_and_days() {
        assert_eq!(relative(NOW, NOW - 5 * MINUTE), "5 min ago");
        assert_eq!(relative(NOW, NOW - 3 * HOUR - 1), "3 h ago");
        assert_eq!(relative(NOW, NOW - 6 * DAY), "6 d ago");
    }

    #[test]
    fn should_stay_a_duration_past_a_week() {
        assert_eq!(ago(NOW, NOW - 3 * HOUR), "3 h ago");
        assert_eq!(ago(NOW, NOW - 7 * DAY), "7 d ago");
        assert_eq!(ago(NOW, NOW - 30 * DAY), "30 d ago");
        assert_eq!(ago(NOW, NOW + 5_000), "just now");
    }

    #[test]
    fn should_give_the_local_date() {
        // 2026-12-14 03:00 UTC is still the 13th in Utah (UTC-7, offset +420).
        let at = 1_797_217_200_000;
        assert_eq!(date(at), "2026-12-14");
        assert_eq!(local_date(at, 420), "2026-12-13");
        assert_eq!(local_date(at, -60), "2026-12-14");
        assert_eq!(relative_local(at + 8 * DAY, at, 420), "2026-12-13");
    }

    #[test]
    fn should_give_a_date_after_a_week() {
        assert_eq!(relative(NOW, 1_765_000_000_000), "2025-12-06");
    }

    #[test]
    fn should_read_dates_across_leap_years_and_the_epoch() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(951_782_400_000), "2000-02-29");
        assert_eq!(date(-DAY), "1969-12-31");
        assert_eq!(date(1_798_675_200_000), "2026-12-31");
    }
}
