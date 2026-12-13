//! Nightly backups, tested against the contract in the spec: naming, parsing, pruning, due times,
//! settings, the file operations on a real store, and the background task.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use openboard_core::{ImportMode, ProjectStore, ffi};
use openboard_server::backup::{
    ACTOR, DEFAULT_KEEP, INTERVAL, Settings, file_name, first_delay, is_due, newest, parse_file_name, prune, run_once,
    settings_from, spawn, to_prune, write_backup,
};
use serde_json::{Value, json};
use tempfile::TempDir;

const DAY: u64 = 86_400;
/// 2025-12-13T00:00:00Z.
const NOW: u64 = 1_765_584_000;

fn ok(answer: Value) -> Value {
    assert!(answer.get("error").is_none(), "{answer}");
    answer["ok"].clone()
}

fn open_store(path: &Path) -> Arc<ProjectStore> {
    ProjectStore::open(path.to_str().unwrap().to_string()).unwrap()
}

fn seeded_store(path: &Path) -> Arc<ProjectStore> {
    let store = open_store(path);
    let project = ok(ffi::call(&store, "create_project", &json!({ "name": "Help Desk" })));
    let lanes = ok(ffi::call(&store, "lanes", &json!({ "project_id": project["id"] })));
    ok(ffi::call(&store, "create_task", &json!({ "lane_id": lanes[1]["id"], "title": "Ship", "at_top": false })));
    store
}

/// A seeded store and an empty backups folder.
fn fixture() -> (TempDir, Arc<ProjectStore>, PathBuf) {
    let root = TempDir::new().unwrap();
    let store = seeded_store(&root.path().join("OpenBoard.sqlite"));
    let backups = root.path().join("backups");
    fs::create_dir(&backups).unwrap();
    (root, store, backups)
}

fn names_in(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(directory).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

// Settings

#[test]
fn should_expose_the_documented_constants() {
    assert_eq!(DEFAULT_KEEP, 14);
    assert_eq!(INTERVAL, Duration::from_secs(DAY));
    assert_eq!(ACTOR, "backup");
}

#[test]
fn should_leave_backups_off_without_a_folder() {
    for backups in [None, Some(""), Some("  "), Some("\t\n")] {
        assert_eq!(settings_from(backups, None), Ok(None), "{backups:?}");
        assert_eq!(settings_from(backups, Some("3")), Ok(None), "{backups:?}");
    }
}

#[test]
fn should_keep_fourteen_by_default() {
    let expected = Some(Settings { directory: "/backups".into(), keep: 14 });

    for keep in [None, Some(""), Some("   ")] {
        assert_eq!(settings_from(Some("/backups"), keep), Ok(expected.clone()), "{keep:?}");
    }
}

#[test]
fn should_trim_both_settings() {
    assert_eq!(settings_from(Some("  /b \n"), Some(" 3 ")), Ok(Some(Settings { directory: "/b".into(), keep: 3 })));
    assert_eq!(settings_from(Some("/b"), Some("1")).unwrap().unwrap().keep, 1);
}

#[test]
fn should_refuse_a_bad_keep_whether_or_not_backups_are_on() {
    for bad in ["0", "-1", "abc", "1.5", "3x", "99999999999999999999999"] {
        for backups in [Some("/b"), None, Some("")] {
            let message = settings_from(backups, Some(bad)).unwrap_err();

            assert!(message.contains("OPENBOARD_BACKUP_KEEP"), "{message}");
            assert!(message.contains("whole number of 1 or more"), "{message}");
            assert!(message.contains(&format!("'{bad}'")), "{message}");
        }
    }
}

// Names

#[test]
fn should_name_files_by_their_utc_time() {
    assert_eq!(file_name(0), "openboard-19700101T000000Z.json");
    assert_eq!(file_name(NOW), "openboard-20251213T000000Z.json");
    assert_eq!(file_name(1_835_481_599), "openboard-20280229T235959Z.json");
    assert_eq!(file_name(946_684_799), "openboard-19991231T235959Z.json");
    assert_eq!(file_name(951_782_400), "openboard-20000229T000000Z.json");
    assert_eq!(file_name(4_107_542_399), "openboard-21000228T235959Z.json");
    assert_eq!(file_name(4_107_542_400), "openboard-21000301T000000Z.json");
}

/// Walks an independently counted calendar, day by day, from 1970 to the end of 9999.
#[test]
fn should_agree_with_the_calendar_on_every_day_up_to_year_9999() {
    let (mut year, mut month, mut day) = (1970_u32, 1_u32, 1_u32);
    let mut time = 12 * 3600 + 34 * 60 + 56;
    let mut previous = String::new();
    while year <= 9999 {
        let name = file_name(time);
        assert_eq!(name, format!("openboard-{year:04}{month:02}{day:02}T123456Z.json"), "{time}");
        assert_eq!(parse_file_name(&name), Some(time), "{name}");
        assert!(previous < name, "{previous} sorts after {name}");
        previous = name;

        let leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
        let length = match month {
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => 31,
        };
        day += 1;
        if day > length {
            (day, month) = (1, month + 1);
        }
        if month > 12 {
            (month, year) = (1, year + 1);
        }
        time += DAY;
    }
}

#[test]
fn should_round_trip_times_to_the_second() {
    for time in [0, 1, 59, 60, 3599, 3600, DAY - 1, DAY, NOW + 45_296, 946_684_799, 1_835_481_599, 253_402_300_799] {
        assert_eq!(parse_file_name(&file_name(time)), Some(time), "{time}");
    }
}

#[test]
fn should_reject_everything_that_is_not_exactly_a_backup_name() {
    let look_alikes = [
        "",
        "openboard-x.json",
        "openboard-.json",
        "openboard-Z.json",
        ".openboard-20261213T000000Z.json",
        ".openboard-20261213T000000Z.json.tmp",
        "openboard-20261213T000000Z.json.tmp",
        "openboard-20261301T000000Z.json",
        "openboard-20260001T000000Z.json",
        "openboard-20261200T000000Z.json",
        "openboard-20261232T000000Z.json",
        "openboard-20260431T000000Z.json",
        "openboard-20260229T000000Z.json",
        "openboard-21000229T000000Z.json",
        "openboard-19691231T235959Z.json",
        "openboard-00000101T000000Z.json",
        "openboard-20261213T240000Z.json",
        "openboard-20261213T006000Z.json",
        "openboard-20261213T000060Z.json",
        "openboard-20261213t000000Z.json",
        "openboard-20261213T000000z.json",
        "openboard-20261213T000000.json",
        "openboard-20261213 000000Z.json",
        "openboard-2026121T0000000Z.json",
        "openboard-20261213T00000Z.json",
        "openboard-20261213T0000000Z.json",
        "openboard-+0261213T000000Z.json",
        "xopenboard-20261213T000000Z.json",
        " openboard-20261213T000000Z.json",
        "openboard-20261213T000000Z.json ",
        "openboard-20261213T000000Z.json\n",
        "openboard-20261213T000000Z.json.bak",
        "openboard-20261213T000000Z.json~",
        "OpenBoard-20261213T000000Z.json",
        "openboard-20261213T000000Z.JSON",
        "backups/openboard-20261213T000000Z.json",
        "openboard-2026/213T000000Z.json",
        "openboard-２０２６１２１３T000000Z.json",
        "openboard-2026121٣T000000Z.json",
        "openboard-202612éT000000Z.json",
    ];

    for name in look_alikes {
        assert_eq!(parse_file_name(name), None, "{name:?}");
    }
    assert!(parse_file_name("openboard-20280229T000000Z.json").is_some());
    assert!(parse_file_name("openboard-20000229T000000Z.json").is_some());
}

// Choosing

#[test]
fn should_pick_the_newest_valid_name_in_any_order() {
    let names = strings(&[
        "openboard-20250101T000000Z.json",
        "openboard-x.json",
        "openboard-20261213T000001Z.json",
        "zzz.txt",
        ".openboard-20990101T000000Z.json.tmp",
        "openboard-20261213T000000Z.json",
    ]);
    let reversed: Vec<String> = names.iter().rev().cloned().collect();

    assert_eq!(newest(&names), Some("openboard-20261213T000001Z.json"));
    assert_eq!(newest(&reversed), Some("openboard-20261213T000001Z.json"));
    assert_eq!(newest(&[]), None);
    assert_eq!(newest(&strings(&["openboard-x.json", "notes.txt"])), None);
}

fn five_and_some_junk() -> Vec<String> {
    strings(&[
        "openboard-20260103T000000Z.json",
        "notes.txt",
        "openboard-20260101T000000Z.json",
        "openboard-20260105T000000Z.json",
        ".openboard-20200101T000000Z.json.tmp",
        "openboard-20260102T000000Z.json",
        "openboard-x.json",
        "openboard-20260104T000000Z.json",
    ])
}

#[test]
fn should_prune_the_oldest_valid_names_first() {
    assert_eq!(
        to_prune(&five_and_some_junk(), 3),
        strings(&["openboard-20260101T000000Z.json", "openboard-20260102T000000Z.json"])
    );
}

#[test]
fn should_prune_nothing_when_keep_covers_every_backup() {
    for keep in [5, 6, DEFAULT_KEEP, usize::MAX] {
        assert!(to_prune(&five_and_some_junk(), keep).is_empty(), "{keep}");
    }
    assert!(to_prune(&[], 1).is_empty());
}

#[test]
fn should_count_a_repeated_name_once() {
    let names = strings(&[
        "openboard-20260102T000000Z.json",
        "openboard-20260102T000000Z.json",
        "openboard-20260101T000000Z.json",
    ]);

    assert!(to_prune(&names, 2).is_empty());
    assert_eq!(to_prune(&names, 1), strings(&["openboard-20260101T000000Z.json"]));
}

#[test]
fn should_return_every_valid_name_when_keep_is_zero() {
    let pruned = to_prune(&five_and_some_junk(), 0);

    assert_eq!(pruned.len(), 5);
    assert!(pruned.iter().all(|name| parse_file_name(name).is_some()), "{pruned:?}");
}

// Due times

#[test]
fn should_be_due_after_exactly_a_day() {
    let last = file_name(NOW);

    assert!(is_due(None, NOW));
    assert!(is_due(Some("openboard-x.json"), NOW));
    assert!(!is_due(Some(&last), NOW));
    assert!(!is_due(Some(&last), NOW + DAY - 1));
    assert!(is_due(Some(&last), NOW + DAY));
    assert!(is_due(Some(&last), NOW + 40 * DAY));
}

#[test]
fn should_be_due_when_the_newest_backup_is_in_the_future() {
    let future = file_name(NOW + 1);

    assert!(is_due(Some(&future), NOW));
    assert_eq!(first_delay(Some(&future), NOW), Duration::ZERO);
}

#[test]
fn should_wait_only_for_the_rest_of_the_day() {
    let last = file_name(NOW);

    assert_eq!(first_delay(None, NOW), Duration::ZERO);
    assert_eq!(first_delay(Some("nonsense"), NOW), Duration::ZERO);
    assert_eq!(first_delay(Some(&last), NOW + 2 * 3600), Duration::from_secs(22 * 3600));
    assert_eq!(first_delay(Some(&last), NOW), Duration::from_secs(DAY));
    assert_eq!(first_delay(Some(&last), NOW + DAY - 1), Duration::from_secs(1));
    assert_eq!(first_delay(Some(&last), NOW + DAY), Duration::ZERO);
}

// Files

#[test]
fn should_keep_the_two_newest_backups_and_leave_everything_else_alone() {
    let (_root, store, backups) = fixture();
    let others = [
        ("notes.txt", "keep me"),
        ("openboard-x.json", "not a backup"),
        (".openboard-20200101T000000Z.json.tmp", "half"),
    ];
    for (name, contents) in others {
        fs::write(backups.join(name), contents).unwrap();
    }
    fs::create_dir(backups.join("archive")).unwrap();
    fs::write(backups.join("archive/openboard-20190101T000000Z.json"), "old").unwrap();
    let settings = Settings { directory: backups.clone(), keep: 2 };

    for day in 0..3 {
        let path = run_once(&store, &settings, NOW + day * DAY).unwrap();
        assert_eq!(path, backups.join(file_name(NOW + day * DAY)));
    }

    let mut expected = strings(&["archive", &file_name(NOW + DAY), &file_name(NOW + 2 * DAY)]);
    expected.extend(others.iter().map(|(name, _)| name.to_string()));
    expected.sort();
    assert_eq!(names_in(&backups), expected);
    for (name, contents) in others {
        assert_eq!(fs::read_to_string(backups.join(name)).unwrap(), contents, "{name}");
    }
    assert_eq!(fs::read_to_string(backups.join("archive/openboard-20190101T000000Z.json")).unwrap(), "old");
}

#[test]
fn should_write_the_export_unchanged_and_import_it_elsewhere() {
    let (root, store, backups) = fixture();

    let path = write_backup(&store, &backups, NOW).unwrap();

    let written = fs::read_to_string(&path).unwrap();
    let exported = ok(ffi::call(&store, "export_json", &Value::Null));
    // The export stamps the time it was made, so compare everything but that.
    let without_stamp = |text: &str| {
        let mut value: BTreeMap<String, Value> = serde_json::from_str(text).unwrap();
        value.retain(|key, _| !key.ends_with("_at"));
        value
    };
    assert_eq!(without_stamp(&written), without_stamp(exported.as_str().unwrap()));
    assert_eq!(written.lines().count(), exported.as_str().unwrap().lines().count());

    let copy = open_store(&root.path().join("copy.sqlite"));
    copy.import_json(written, ImportMode::Replace).unwrap();
    let listed = |store: &ProjectStore| -> Vec<(String, String)> {
        store.projects(true).unwrap().into_iter().map(|project| (project.id, project.name)).collect()
    };
    assert_eq!(listed(&copy), listed(&store));
    assert_eq!(listed(&copy).len(), 1);
}

#[test]
fn should_back_up_what_another_connection_wrote() {
    let (root, store, backups) = fixture();
    let reader = open_store(&root.path().join("OpenBoard.sqlite"));
    reader.set_actor(ACTOR);
    store.create_project("Later".to_string()).unwrap();

    let path = write_backup(&reader, &backups, NOW).unwrap();

    assert!(fs::read_to_string(path).unwrap().contains("Later"));
}

#[test]
fn should_write_backups_only_the_owner_can_read() {
    let (_root, store, backups) = fixture();

    let path = write_backup(&store, &backups, NOW).unwrap();

    assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn should_replace_a_leftover_temp_file_and_tighten_its_mode() {
    let (_root, store, backups) = fixture();
    let temporary = backups.join(format!(".{}.tmp", file_name(NOW)));
    fs::write(&temporary, "x".repeat(1 << 20)).unwrap();
    fs::set_permissions(&temporary, fs::Permissions::from_mode(0o644)).unwrap();

    let path = write_backup(&store, &backups, NOW).unwrap();

    assert_eq!(names_in(&backups), [file_name(NOW)]);
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    serde_json::from_str::<Value>(&fs::read_to_string(path).unwrap()).unwrap();
}

#[test]
fn should_replace_a_backup_with_the_same_name() {
    let (_root, store, backups) = fixture();
    fs::write(backups.join(file_name(NOW)), "stale").unwrap();

    let path = write_backup(&store, &backups, NOW).unwrap();

    assert_eq!(names_in(&backups), [file_name(NOW)]);
    assert_ne!(fs::read_to_string(path).unwrap(), "stale");
}

#[test]
fn should_fail_without_creating_a_missing_folder() {
    let (root, store, _) = fixture();
    let missing = root.path().join("absent/deeper");

    let message = write_backup(&store, &missing, NOW).unwrap_err();

    assert!(message.contains(&file_name(NOW)), "{message}");
    assert!(!root.path().join("absent").exists());
}

#[test]
fn should_remove_the_temp_file_when_the_rename_fails() {
    let (_root, store, backups) = fixture();
    let target = backups.join(file_name(NOW));
    fs::create_dir(&target).unwrap();
    fs::write(target.join("inside"), "keep").unwrap();

    let message = write_backup(&store, &backups, NOW).unwrap_err();

    assert!(message.contains("rename"), "{message}");
    assert!(message.contains(target.to_str().unwrap()), "{message}");
    assert_eq!(names_in(&backups), [file_name(NOW)]);
    assert_eq!(fs::read_to_string(target.join("inside")).unwrap(), "keep");
}

#[test]
fn should_not_prune_when_the_write_fails() {
    let (_root, store, backups) = fixture();
    for day in 1..=3 {
        fs::write(backups.join(file_name(NOW - day * DAY)), "old").unwrap();
    }
    fs::create_dir(backups.join(file_name(NOW))).unwrap();
    let before = names_in(&backups);

    run_once(&store, &Settings { directory: backups.clone(), keep: 1 }, NOW).unwrap_err();

    assert_eq!(names_in(&backups), before);
}

/// A folder that can be written but not listed makes the write succeed and the prune fail.
#[test]
fn should_keep_the_new_backup_when_pruning_fails() {
    let (_root, store, backups) = fixture();
    fs::set_permissions(&backups, fs::Permissions::from_mode(0o300)).unwrap();
    if fs::read_dir(&backups).is_ok() {
        // Root ignores the mode, so there is no failure to provoke.
        return;
    }

    let outcome = run_once(&store, &Settings { directory: backups.clone(), keep: 1 }, NOW);

    fs::set_permissions(&backups, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(outcome.is_err(), "{outcome:?}");
    assert_eq!(names_in(&backups), [file_name(NOW)]);
}

#[test]
fn should_prune_only_regular_backup_files_and_report_what_it_deleted() {
    let root = TempDir::new().unwrap();
    let backups = root.path().join("backups");
    fs::create_dir(&backups).unwrap();
    let outside = root.path().join("outside");
    fs::write(&outside, "precious").unwrap();
    for day in 1..=3 {
        fs::write(backups.join(file_name(NOW + day * DAY)), "backup").unwrap();
    }
    // Older than every real backup, so they would go first if they counted.
    symlink(&outside, backups.join(file_name(1))).unwrap();
    fs::create_dir(backups.join(file_name(2))).unwrap();
    // Newer than every real backup, so it would push one out if it counted.
    symlink(&outside, backups.join(file_name(NOW + 9 * DAY))).unwrap();

    let removed = prune(&backups, 2).unwrap();

    assert_eq!(removed, [backups.join(file_name(NOW + DAY))]);
    let mut expected = [1, 2, NOW + 2 * DAY, NOW + 3 * DAY, NOW + 9 * DAY].map(file_name);
    expected.sort();
    assert_eq!(names_in(&backups), expected);
    assert_eq!(fs::read_to_string(outside).unwrap(), "precious");
}

#[test]
fn should_report_a_folder_that_cannot_be_listed() {
    let root = TempDir::new().unwrap();

    assert!(prune(&root.path().join("absent"), 1).is_err());
}

// The background task

async fn wait_for(what: &str, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

#[tokio::test(flavor = "multi_thread")]
async fn should_back_up_at_startup_when_none_exists() {
    let (root, _store, backups) = fixture();
    let store_path = root.path().join("OpenBoard.sqlite");
    let before = unix_now();

    let task = spawn(store_path.to_str().unwrap(), Settings { directory: backups.clone(), keep: 14 }).unwrap();

    wait_for("the first backup", || names_in(&backups).iter().any(|name| parse_file_name(name).is_some())).await;
    let names = names_in(&backups);
    assert_eq!(names.len(), 1, "{names:?}");
    let time = parse_file_name(&names[0]).unwrap();
    assert!((before..=unix_now()).contains(&time), "{time}");
    assert!(!task.is_finished());
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn should_prune_at_startup_when_the_newest_backup_is_a_day_old() {
    let (root, _store, backups) = fixture();
    let old = file_name(unix_now() - 2 * DAY);
    fs::write(backups.join(&old), "old").unwrap();
    let store_path = root.path().join("OpenBoard.sqlite");

    let task = spawn(store_path.to_str().unwrap(), Settings { directory: backups.clone(), keep: 1 }).unwrap();

    wait_for("the old backup to be replaced", || {
        let names = names_in(&backups);
        names.len() == 1 && names[0] != old && parse_file_name(&names[0]).is_some()
    })
    .await;
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn should_not_back_up_at_startup_when_the_newest_backup_is_recent() {
    let (root, _store, backups) = fixture();
    let recent = file_name(unix_now() - 3600);
    fs::write(backups.join(&recent), "recent").unwrap();
    let store_path = root.path().join("OpenBoard.sqlite");

    let task = spawn(store_path.to_str().unwrap(), Settings { directory: backups.clone(), keep: 14 }).unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;

    assert_eq!(names_in(&backups), [recent]);
    assert!(!task.is_finished());
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn should_outlive_a_failed_backup() {
    let (root, _store, _) = fixture();
    let store_path = root.path().join("OpenBoard.sqlite");
    let missing = root.path().join("absent");

    let task = spawn(store_path.to_str().unwrap(), Settings { directory: missing.clone(), keep: 14 }).unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;

    assert!(!task.is_finished());
    assert!(!missing.exists());
    task.abort();
}

#[tokio::test]
async fn should_refuse_to_start_on_a_store_that_cannot_be_opened() {
    let root = TempDir::new().unwrap();
    fs::write(root.path().join("file"), "").unwrap();
    let store_path = root.path().join("file/OpenBoard.sqlite");
    let store_path = store_path.to_str().unwrap();

    let message = spawn(store_path, Settings { directory: root.path().into(), keep: 1 }).unwrap_err();

    assert!(message.starts_with(&format!("Can't open the store at {store_path} for backups: ")), "{message}");
}

#[test]
fn should_wait_a_day_after_a_backup_and_an_hour_after_a_failure() {
    use openboard_server::backup::{INTERVAL, RETRY, next_delay};
    assert_eq!(next_delay(true), INTERVAL);
    assert_eq!(next_delay(false), RETRY);
    assert!(RETRY < INTERVAL);
}
