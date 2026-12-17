//! Backups as the `openboard-server` binary shows them: startup, log lines, refusal, shutdown, and
//! the deployment files that turn them on.

use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;
use tempfile::TempDir;

const TOKEN: &str = "admin-token-0123456789abcdefghijklmnop";
const PATIENCE: Duration = Duration::from_secs(30);

/// A running server, killed when dropped. Each output line arrives tagged with whether it was stderr.
struct Running {
    child: Child,
    lines: Receiver<(bool, String)>,
    seen: Vec<(bool, String)>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Running {
    fn wait_for(&mut self, start: &str) -> (bool, String) {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some(line) = self.seen.iter().find(|(_, line)| line.starts_with(start)) {
                return line.clone();
            }
            let left = deadline.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(line) => self.seen.push(line),
                Err(error) => panic!("no line starting {start:?} ({error}): {:?}", self.seen),
            }
        }
    }

    /// Gives stray output a moment to arrive, then returns everything printed so far.
    fn all_output(&mut self) -> &[(bool, String)] {
        while let Ok(line) = self.lines.recv_timeout(Duration::from_millis(500)) {
            self.seen.push(line);
        }
        &self.seen
    }
}

fn command(root: &Path, environment: &[(&str, &str)]) -> Command {
    let team = json!({ "people": [{ "name": "Ada", "token": TOKEN, "role": "admin" }] });
    fs::write(root.join("team.json"), team.to_string()).unwrap();
    fs::create_dir_all(root.join("web")).unwrap();
    fs::write(root.join("web/index.html"), "<title>OpenBoard</title>").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_openboard-server"));
    command
        .env_remove("OPENBOARD_BACKUPS")
        .env_remove("OPENBOARD_BACKUP_KEEP")
        .env("OPENBOARD_STORE", root.join("OpenBoard.sqlite"))
        .env("OPENBOARD_TEAM", root.join("team.json"))
        .env("OPENBOARD_WEB", root.join("web"))
        .env("OPENBOARD_LISTEN", "127.0.0.1:0")
        .envs(environment.iter().copied())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn start(root: &Path, environment: &[(&str, &str)]) -> Running {
    let mut child = command(root, environment).spawn().unwrap();
    let (sender, lines) = channel();
    let streams: [(bool, Box<dyn Read + Send>); 2] =
        [(false, Box::new(child.stdout.take().unwrap())), (true, Box::new(child.stderr.take().unwrap()))];
    for (is_error, stream) in streams {
        let sender = sender.clone();
        thread::spawn(move || {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                let _ = sender.send((is_error, line));
            }
        });
    }
    Running { child, lines, seen: Vec::new() }
}

#[test]
fn should_refuse_to_start_on_a_bad_keep_before_opening_the_store() {
    for backups in ["", "/nowhere"] {
        let root = TempDir::new().unwrap();

        let mut running = start(root.path(), &[("OPENBOARD_BACKUPS", backups), ("OPENBOARD_BACKUP_KEEP", "0")]);
        let (is_error, line) = running.wait_for("OPENBOARD_BACKUP_KEEP");
        let status = running.child.wait().unwrap();

        assert!(is_error);
        assert_eq!(line, "OPENBOARD_BACKUP_KEEP must be a whole number of 1 or more (got '0').");
        assert!(!status.success());
        assert!(!root.path().join("OpenBoard.sqlite").exists());
    }
}

#[test]
fn should_announce_backups_write_one_and_still_stop_on_sigterm() {
    let root = TempDir::new().unwrap();
    let backups = root.path().join("backups");
    fs::create_dir(&backups).unwrap();
    let directory = backups.to_str().unwrap();

    let mut running = start(root.path(), &[("OPENBOARD_BACKUPS", directory)]);
    let (_, announced) = running.wait_for("Backups: ");
    let (is_error, written) = running.wait_for("Backup written: ");

    assert_eq!(announced, format!("Backups: every 24 h to {directory}, keeping 14"));
    assert!(!is_error);
    let name = fs::read_dir(&backups).unwrap().next().unwrap().unwrap().file_name().into_string().unwrap();
    assert!(openboard_server::backup::parse_file_name(&name).is_some(), "{name}");
    assert_eq!(written, format!("Backup written: {name}"));
    assert!(!fs::read_to_string(backups.join(name)).unwrap().contains(TOKEN));
    let output = running.all_output();
    assert!(output[0].1.starts_with("OpenBoard is serving "), "{output:?}");
    assert!(output.iter().all(|(_, line)| !line.contains(TOKEN) && !line.contains("/u/")), "{output:?}");

    let pid = running.child.id().to_string();
    assert!(Command::new("kill").args(["-TERM", &pid]).status().unwrap().success());
    let deadline = Instant::now() + PATIENCE;
    let status = loop {
        if let Some(status) = running.child.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "the server did not stop");
        thread::sleep(Duration::from_millis(20));
    };
    assert!(status.success(), "{status}");
}

#[test]
fn should_print_one_line_for_a_failed_backup_and_keep_serving() {
    let root = TempDir::new().unwrap();
    let missing = root.path().join("absent");

    let mut running = start(root.path(), &[("OPENBOARD_BACKUPS", missing.to_str().unwrap())]);
    running.wait_for("Backup failed: ");
    let errors: Vec<String> =
        running.all_output().iter().filter(|(is_error, _)| *is_error).map(|(_, line)| line.clone()).collect();

    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(!errors[0].contains(TOKEN), "{errors:?}");
    assert!(running.child.try_wait().unwrap().is_none(), "the server stopped");
    assert!(!missing.exists());
}

#[test]
fn should_say_nothing_about_backups_when_they_are_off() {
    for environment in [&[][..], &[("OPENBOARD_BACKUPS", "  ")][..]] {
        let root = TempDir::new().unwrap();

        let mut running = start(root.path(), environment);
        running.wait_for("OpenBoard is serving ");
        let output = running.all_output();

        // The reminders line may follow; nothing else may.
        let others: Vec<_> = output.iter().filter(|(_, line)| !line.starts_with("Reminders")).collect();
        assert_eq!(others.len(), 1, "{output:?}");
        assert!(output.iter().all(|(_, line)| !line.to_lowercase().contains("backup")), "{output:?}");
    }
}

fn repository_file(path: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(path)).unwrap()
}

#[test]
fn should_turn_backups_on_in_the_office_stack_only() {
    let office = repository_file("deploy/office/compose.yaml");
    let openboard = office.split("\n  caddy:").next().unwrap();
    assert!(openboard.contains("\n      - ./backups:/backups\n"), "{openboard}");
    assert!(openboard.contains("\n    environment:\n      OPENBOARD_BACKUPS: /backups\n"), "{openboard}");

    assert!(repository_file(".gitignore").lines().any(|line| line == "/deploy/office/backups/"));

    let root = repository_file("docker-compose.yml");
    assert!(root.contains("OPENBOARD_BACKUPS: /backups") && root.contains("10001"), "{root}");
    let active: Vec<&str> = root.lines().filter(|line| !line.trim_start().starts_with('#')).collect();
    assert!(active.iter().all(|line| !line.to_lowercase().contains("backup")), "{active:?}");
    assert!(!active.iter().any(|line| line.trim() == "environment:"), "{active:?}");
}

#[test]
fn should_document_both_settings_with_their_defaults() {
    let readme = repository_file("server/README.md");
    let main = repository_file("server/src/main.rs");
    let comment: Vec<&str> = main.lines().take_while(|line| line.starts_with("//!")).collect();
    for (name, default) in [("OPENBOARD_BACKUPS", "unset"), ("OPENBOARD_BACKUP_KEEP", "14")] {
        let row = format!("| `{name}` |");
        assert!(readme.lines().any(|line| line.starts_with(&row) && line.contains(default)), "{name}");
        assert!(comment.iter().any(|line| line.contains(name) && line.contains(default)), "{name}");
    }
}
