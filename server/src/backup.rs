//! Nightly backups: the board's `export_json`, written to the folder named by `OPENBOARD_BACKUPS`.
//!
//! Times are whole seconds since the Unix epoch, in UTC. The export holds no tokens, and nothing here
//! logs more than the folder, file names and error text.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use openboard_core::ProjectStore;

pub const DEFAULT_KEEP: usize = 14;
pub const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// How long to wait after a failed backup before trying again, so a full disk or a wrong folder owner
/// costs an hour of backups, not a day.
pub const RETRY: Duration = Duration::from_secs(60 * 60);
pub const ACTOR: &str = "backup";

const PREFIX: &str = "openboard-";
const SUFFIX: &str = "Z.json";
const SECONDS_PER_DAY: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub directory: PathBuf,
    pub keep: usize,
}

/// Reads the two settings from their raw values (None = unset).
/// Ok(None) = backups off. Err(message) = refuse to start.
pub fn settings_from(backups: Option<&str>, keep: Option<&str>) -> Result<Option<Settings>, String> {
    // KEEP is checked even when backups are off, so a typo is never silently ignored.
    let keep = match keep.map(str::trim).filter(|value| !value.is_empty()) {
        None => DEFAULT_KEEP,
        Some(value) => match value.parse() {
            Ok(keep) if keep >= 1 => keep,
            _ => return Err(format!("OPENBOARD_BACKUP_KEEP must be a whole number of 1 or more (got '{value}').")),
        },
    };
    let directory = backups.map(str::trim).filter(|value| !value.is_empty());
    Ok(directory.map(|directory| Settings { directory: PathBuf::from(directory), keep }))
}

/// "openboard-YYYYMMDDTHHMMSSZ.json" for the UTC time `unix_seconds`.
pub fn file_name(unix_seconds: u64) -> String {
    let (year, month, day) = civil_from_days(unix_seconds / SECONDS_PER_DAY);
    let seconds = unix_seconds % SECONDS_PER_DAY;
    let (hour, minute, second) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    format!("{PREFIX}{year:04}{month:02}{day:02}T{hour:02}{minute:02}{second:02}{SUFFIX}")
}

/// The time a backup file name stands for, or None if it isn't exactly a backup name.
pub fn parse_file_name(name: &str) -> Option<u64> {
    let stamp = name.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?.as_bytes();
    let well_formed = stamp.len() == 15
        && stamp.iter().enumerate().all(|(i, byte)| if i == 8 { *byte == b'T' } else { byte.is_ascii_digit() });
    if !well_formed {
        return None;
    }
    let number =
        |from: usize, to: usize| stamp[from..to].iter().fold(0u64, |sum, byte| sum * 10 + u64::from(byte - b'0'));
    let (year, month, day) = (number(0, 4), number(4, 6), number(6, 8));
    let (hour, minute, second) = (number(9, 11), number(11, 13), number(13, 15));
    let valid = year >= 1970
        && (1..=12).contains(&month)
        && (1..=days_in_month(year, month)).contains(&day)
        && hour < 24
        && minute < 60
        && second < 60;
    valid.then(|| days_from_civil(year, month, day) * SECONDS_PER_DAY + hour * 3600 + minute * 60 + second)
}

/// The newest valid backup name among `names` (other names are ignored).
pub fn newest(names: &[String]) -> Option<&str> {
    names
        .iter()
        .filter_map(|name| parse_file_name(name).map(|time| (time, name.as_str())))
        .max_by_key(|(time, _)| *time)
        .map(|(_, name)| name)
}

/// The valid backup names to delete so that only the newest `keep` remain, oldest first.
/// Names that aren't backup names are never returned.
pub fn to_prune(names: &[String], keep: usize) -> Vec<String> {
    // Keyed by time: sorted oldest first, without duplicates.
    let backups: BTreeMap<u64, &String> =
        names.iter().filter_map(|name| parse_file_name(name).map(|time| (time, name))).collect();
    let excess = backups.len().saturating_sub(keep);
    backups.into_values().take(excess).cloned().collect()
}

/// Whether a backup is due at `now`, given the newest existing backup's name.
pub fn is_due(newest: Option<&str>, now: u64) -> bool {
    match newest.and_then(parse_file_name) {
        // A backup dated in the future (the clock went back) must not hold backups back.
        Some(time) => time > now || now - time >= INTERVAL.as_secs(),
        None => true,
    }
}

/// How long to wait before the first backup: zero if due, else the time until newest + 24 h.
pub fn first_delay(newest: Option<&str>, now: u64) -> Duration {
    match newest.and_then(parse_file_name) {
        Some(time) if !is_due(newest, now) => Duration::from_secs(time + INTERVAL.as_secs() - now),
        _ => Duration::ZERO,
    }
}

/// Writes one backup of `store` into `directory`, named for `now`, atomically. Returns its path.
pub fn write_backup(store: &ProjectStore, directory: &Path, now: u64) -> Result<PathBuf, String> {
    let json = store.export_json().map_err(|error| format!("Can't export the board: {error}"))?;
    let name = file_name(now);
    let target = directory.join(&name);
    let temporary = directory.join(format!(".{name}.tmp"));
    let failed = |step: &str, error: io::Error| format!("Can't {step} the backup {}: {error}", target.display());

    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(&temporary).map_err(|error| failed("create", error))?;

    let written = fill(file, json.as_bytes())
        .map_err(|error| failed("write", error))
        .and_then(|()| fs::rename(&temporary, &target).map_err(|error| failed("rename", error)));
    if let Err(message) = written {
        let _ = fs::remove_file(&temporary);
        return Err(message);
    }
    // Makes the rename itself durable, where the file system allows it.
    let _ = File::open(directory).and_then(|directory| directory.sync_all());
    Ok(target)
}

fn fill(mut file: File, contents: &[u8]) -> io::Result<()> {
    // A temporary file left by a crash keeps its old mode, and backups hold every work item.
    #[cfg(unix)]
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    file.write_all(contents)?;
    file.sync_all()
}

/// The UTF-8 names of the regular files in `directory` (symlinks and subdirectories are left out).
fn file_names(directory: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else { continue };
        if fs::symlink_metadata(entry.path()).is_ok_and(|metadata| metadata.is_file()) {
            names.push(name);
        }
    }
    Ok(names)
}

/// Deletes the backups beyond the newest `keep` in `directory`. Returns the deleted paths.
pub fn prune(directory: &Path, keep: usize) -> Result<Vec<PathBuf>, String> {
    let names = file_names(directory).map_err(|error| format!("Can't list {}: {error}", directory.display()))?;
    let mut removed = Vec::new();
    let mut first_failure = None;
    for name in to_prune(&names, keep) {
        let path = directory.join(name);
        match fs::remove_file(&path) {
            Ok(()) => removed.push(path),
            Err(error) => {
                first_failure.get_or_insert_with(|| format!("Can't remove {}: {error}", path.display()));
            }
        }
    }
    match first_failure {
        Some(message) => Err(message),
        None => Ok(removed),
    }
}

/// write_backup, then prune (only if the write succeeded). Returns the new backup's path.
pub fn run_once(store: &ProjectStore, settings: &Settings, now: u64) -> Result<PathBuf, String> {
    let path = write_backup(store, &settings.directory, now)?;
    prune(&settings.directory, settings.keep)?;
    Ok(path)
}

/// Opens a ProjectStore on `store_path` with actor "backup" and spawns the tokio task.
/// Err only if the store can't be opened (main then refuses to start).
pub fn spawn(store_path: &str, settings: Settings) -> Result<tokio::task::JoinHandle<()>, String> {
    let store = ProjectStore::open(store_path.to_string())
        .map_err(|error| format!("Can't open the store at {store_path} for backups: {error}"))?;
    store.set_actor(ACTOR);
    Ok(tokio::spawn(keep_backing_up(store, settings)))
}

/// Backs up when due, then every `INTERVAL`. A failure is logged and retried at the next tick.
async fn keep_backing_up(store: Arc<ProjectStore>, settings: Settings) {
    let directory = settings.directory.clone();
    let names = tokio::task::spawn_blocking(move || file_names(&directory).unwrap_or_default()).await;
    let names = names.unwrap_or_default();
    tokio::time::sleep(first_delay(newest(&names), unix_now())).await;
    loop {
        let (store, settings) = (store.clone(), settings.clone());
        let outcome = tokio::task::spawn_blocking(move || run_once(&store, &settings, unix_now()))
            .await
            .unwrap_or_else(|_| Err("the backup panicked".to_string()));
        match &outcome {
            Ok(path) => println!("Backup written: {}", path.file_name().unwrap_or_default().to_string_lossy()),
            Err(message) => eprintln!("Backup failed: {}", message.replace(['\r', '\n'], " ")),
        }
        tokio::time::sleep(next_delay(outcome.is_ok())).await;
    }
}

/// How long to wait before the next try: a day after a backup, an hour after a failure.
pub fn next_delay(succeeded: bool) -> Duration {
    if succeeded { INTERVAL } else { RETRY }
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs())
}

fn is_leap(year: u64) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

fn days_in_month(year: u64, month: u64) -> u64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 for a Gregorian date in 1970 or later.
/// Both conversions are Howard Hinnant's, which count years from 1 March so the leap day comes last.
fn days_from_civil(year: u64, month: u64, day: u64) -> u64 {
    let year = if month <= 2 { year - 1 } else { year };
    let (era, year_of_era) = (year / 400, year % 400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The Gregorian (year, month, day) that is `days` after 1970-01-01.
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let days = days + 719_468;
    let (era, day_of_era) = (days / 146_097, days % 146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    (era * 400 + year_of_era + u64::from(month <= 2), month, day)
}
